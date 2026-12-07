-- space.sqlite — migración 2 (esquema v1.2, set I de la fase 0, 2026-11-28)
-- Lleva una base de la versión 1 a la 2. Se aplica en una transacción, con las claves foráneas
-- desactivadas mientras dura y comprobadas (PRAGMA foreign_key_check) antes de confirmar
-- (core/src/db/migrate.rs). Ver MODELO-DATOS.md, sección 3.5.

PRAGMA user_version = 2;

-- 1. Parámetros del almacén (TT-0.05, decidido en el set I: dejan de estar en parametros.txt).
--    NULL solo en bases anteriores a esta versión: la app los copia de parametros.txt la primera
--    vez que abre el almacén. Una vez puestos, no cambian (disparador space_params_inmutables):
--    el tamaño máximo de bloque es también el límite de descompresión (SEC-31).
ALTER TABLE space ADD COLUMN chunk_min INTEGER
  CHECK (chunk_min IS NULL OR chunk_min BETWEEN 64 AND 1048576);
ALTER TABLE space ADD COLUMN chunk_avg INTEGER
  CHECK (chunk_avg IS NULL OR chunk_avg BETWEEN 256 AND 4194304);
ALTER TABLE space ADD COLUMN chunk_max INTEGER
  CHECK (chunk_max IS NULL OR chunk_max BETWEEN 1024 AND 16777216);
ALTER TABLE space ADD COLUMN chunk_large_avg INTEGER             -- media por encima del umbral de archivo grande
  CHECK (chunk_large_avg IS NULL OR chunk_large_avg BETWEEN 65536 AND 16777216);
ALTER TABLE space ADD COLUMN pack_size INTEGER
  CHECK (pack_size IS NULL OR pack_size BETWEEN 1048576 AND 1073741824);
ALTER TABLE space ADD COLUMN zstd_level INTEGER
  CHECK (zstd_level IS NULL OR zstd_level BETWEEN 1 AND 19);

-- Los seis van juntos (todos o ninguno) y mínimo <= medio <= máximo.
CREATE TRIGGER space_params_coherentes_alta BEFORE INSERT ON space
  WHEN (NEW.chunk_min IS NOT NULL OR NEW.chunk_avg IS NOT NULL OR NEW.chunk_max IS NOT NULL
       OR NEW.chunk_large_avg IS NOT NULL OR NEW.pack_size IS NOT NULL OR NEW.zstd_level IS NOT NULL)
  AND NOT coalesce(NEW.chunk_min <= NEW.chunk_avg AND NEW.chunk_avg <= NEW.chunk_max
       AND NEW.chunk_large_avg IS NOT NULL AND NEW.pack_size IS NOT NULL AND NEW.zstd_level IS NOT NULL, 0)
BEGIN SELECT RAISE(ABORT, 'parámetros del almacén incompletos o incoherentes'); END;

CREATE TRIGGER space_params_coherentes BEFORE UPDATE OF chunk_min, chunk_avg, chunk_max,
                                                       chunk_large_avg, pack_size, zstd_level ON space
  WHEN (NEW.chunk_min IS NOT NULL OR NEW.chunk_avg IS NOT NULL OR NEW.chunk_max IS NOT NULL
       OR NEW.chunk_large_avg IS NOT NULL OR NEW.pack_size IS NOT NULL OR NEW.zstd_level IS NOT NULL)
  AND NOT coalesce(NEW.chunk_min <= NEW.chunk_avg AND NEW.chunk_avg <= NEW.chunk_max
       AND NEW.chunk_large_avg IS NOT NULL AND NEW.pack_size IS NOT NULL AND NEW.zstd_level IS NOT NULL, 0)
BEGIN SELECT RAISE(ABORT, 'parámetros del almacén incompletos o incoherentes'); END;

CREATE TRIGGER space_params_inmutables BEFORE UPDATE OF chunk_min, chunk_avg, chunk_max,
                                                       chunk_large_avg, pack_size, zstd_level ON space
  WHEN OLD.chunk_min IS NOT NULL AND (
       NEW.chunk_min IS NOT OLD.chunk_min OR NEW.chunk_avg IS NOT OLD.chunk_avg
    OR NEW.chunk_max IS NOT OLD.chunk_max OR NEW.chunk_large_avg IS NOT OLD.chunk_large_avg
    OR NEW.pack_size IS NOT OLD.pack_size OR NEW.zstd_level IS NOT OLD.zstd_level)
BEGIN SELECT RAISE(ABORT, 'los parámetros del almacén no se cambian después de crearlo'); END;

-- 2. Estado de la huella del catálogo (P-2, PROTOCOLO 5.3.2): 1 024 carriles de 16 bits.
--    NULL = no calculado (bases anteriores): se calcula al abrir el espacio.
ALTER TABLE space ADD COLUMN catalog_lthash BLOB
  CHECK (catalog_lthash IS NULL OR length(catalog_lthash) = 2048);

-- 3. Por miembro: cuándo llegó su último ACK y el contador de sus NOTICE (P-9, PROTOCOLO 4.2 y 4.6).
ALTER TABLE member_state ADD COLUMN acked_at INTEGER;
ALTER TABLE member_state ADD COLUMN next_notice_no INTEGER NOT NULL DEFAULT 1;

-- 4. Avisos para cada miembro, que se reenvían al conectar los que tengan aviso_no > last_notice.
CREATE TABLE notices (
  device_no   INTEGER NOT NULL REFERENCES devices(device_no),
  aviso_no    INTEGER NOT NULL,
  tipo        INTEGER NOT NULL CHECK (tipo BETWEEN 1 AND 7),         -- PROTOCOLO 4.6
  op_id       BLOB    CHECK (op_id IS NULL OR length(op_id) = 16),
  file_id     BLOB    CHECK (file_id IS NULL OR length(file_id) = 16),
  seq         INTEGER,
  created_at  INTEGER NOT NULL,
  PRIMARY KEY (device_no, aviso_no)
) WITHOUT ROWID;

-- 5. Propuestas en espera: también por la revisión de cambios del miembro (D-66).
CREATE TABLE approvals_v2 (
  device_no        INTEGER NOT NULL REFERENCES devices(device_no),
  op_id            BLOB    NOT NULL CHECK (length(op_id) = 16),
  signed_bytes     BLOB    NOT NULL,
  signature        BLOB    NOT NULL,
  reason           TEXT    NOT NULL CHECK (reason IN ('protegido','freno','revision')),
  state            TEXT    NOT NULL DEFAULT 'pendiente'
                   CHECK (state IN ('pendiente','aprobada','rechazada','caducada','retirada')),
  seen_version_id  INTEGER,
  brake_event_id   INTEGER REFERENCES brake_events(event_id),
  received_at      INTEGER NOT NULL,
  expires_at       INTEGER NOT NULL,
  decided_at       INTEGER,
  PRIMARY KEY (device_no, op_id)
) WITHOUT ROWID;
INSERT INTO approvals_v2 SELECT device_no, op_id, signed_bytes, signature, reason, state,
       seen_version_id, brake_event_id, received_at, expires_at, decided_at FROM approvals;
DROP TABLE approvals;
ALTER TABLE approvals_v2 RENAME TO approvals;
CREATE INDEX approvals_state ON approvals (state, received_at);

-- 6. Justificantes: los mismos cuatro tipos en las dos bases (P-9; "servido" no se usaba).
CREATE TABLE receipts_v2 (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  device_no     INTEGER NOT NULL REFERENCES devices(device_no),
  kind          TEXT    NOT NULL CHECK (kind IN ('resultado','sincronizado','descargado','exportado')),
  seq           INTEGER,
  signed_bytes  BLOB    NOT NULL,
  signature     BLOB    NOT NULL,
  received_at   INTEGER NOT NULL
);
INSERT INTO receipts_v2 (id, device_no, kind, seq, signed_bytes, signature, received_at)
  SELECT id, device_no, kind, seq, signed_bytes, signature, received_at FROM receipts;
DROP TABLE receipts;
ALTER TABLE receipts_v2 RENAME TO receipts;

-- 7. "Qué cambió entre dos revisiones" (MODELO-DATOS 6): sin este índice recorre toda la
--    historia (TT-0.11: 62-112 ms con 600 000 filas; ~1 s con 5 M). Decidido en el set I.
CREATE INDEX entry_revs_seq ON entry_revs (seq_from);
