-- space.sqlite — una por espacio, en <volumen>\.atmosphere\<space_id>\
-- Convenciones: identificadores UUIDv7 como BLOB de 16 bytes; hashes e ID de dispositivo como BLOB de 32 bytes;
-- fechas como INTEGER en milisegundos desde 1970 (UTC); booleanos como INTEGER 0/1.

PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
PRAGMA user_version = 1;               -- versión del esquema (migraciones)

-- 1. El espacio y su configuración (una sola fila)
CREATE TABLE space (
  id                    INTEGER PRIMARY KEY CHECK (id = 1),
  space_id              BLOB    NOT NULL CHECK (length(space_id) = 16),
  name                  TEXT    NOT NULL,
  host_device_id        BLOB    NOT NULL CHECK (length(host_device_id) = 32),
  epoch                 BLOB    NOT NULL CHECK (length(epoch) = 16),
  generation            INTEGER NOT NULL DEFAULT 0,      -- crece con cada traspaso de anfitrión
  seq                   INTEGER NOT NULL DEFAULT 0,      -- revisión actual del espacio
  tombstone_floor_seq   INTEGER NOT NULL DEFAULT 0,      -- lápidas anteriores ya retiradas
  root_file_id          BLOB    NOT NULL CHECK (length(root_file_id) = 16),
  root_volume_id        TEXT    NOT NULL,                -- identidad del volumen
  root_folder_fs_id     BLOB,                            -- identidad de la carpeta raíz en el sistema de archivos
  root_path_last        TEXT    NOT NULL,                -- última ruta conocida (informativa)
  state                 TEXT    NOT NULL DEFAULT 'activo'
                        CHECK (state IN ('activo','congelado','no_disponible','archivado')),
  large_file_threshold  INTEGER NOT NULL DEFAULT 52428800,   -- 50 MB
  text_threshold        INTEGER NOT NULL DEFAULT 5242880,    -- 5 MB
  autosave_window_s     INTEGER NOT NULL DEFAULT 600,        -- 0 = desactivado
  brake_count           INTEGER,                             -- NULL = usa el ajuste de la app (100 por defecto); 0 = freno desactivado
  brake_window_s        INTEGER NOT NULL DEFAULT 300,
  history_since_join    INTEGER NOT NULL DEFAULT 0 CHECK (history_since_join IN (0,1)),
  created_at            INTEGER NOT NULL
);

-- 2. Reglas por patrón de ruta
CREATE TABLE rules (
  rule_id   INTEGER PRIMARY KEY,
  position  INTEGER NOT NULL,                             -- orden de evaluación; gana la primera que casa
  pattern   TEXT    NOT NULL,
  policy    TEXT    NOT NULL CHECK (policy IN ('versionar','sin_historial','excluir')),
  source    TEXT    NOT NULL CHECK (source IN ('fija','plantilla','usuario')),
  UNIQUE (pattern)
);

-- 3. Dispositivos que aparecen en este espacio (para no repetir 32 bytes en cada fila)
CREATE TABLE devices (
  device_no  INTEGER PRIMARY KEY,
  device_id  BLOB NOT NULL UNIQUE CHECK (length(device_id) = 32)
);

-- 4. Catálogo: estado actual de cada archivo y carpeta
CREATE TABLE entries (
  file_id             BLOB    PRIMARY KEY CHECK (length(file_id) = 16),
  parent_id           BLOB    REFERENCES entries(file_id),   -- NULL solo en la raíz
  name                TEXT    NOT NULL,
  name_key            TEXT    NOT NULL,                      -- NFC + plegado de mayúsculas
  kind                TEXT    NOT NULL CHECK (kind IN ('archivo','carpeta')),
  current_version_id  INTEGER,                               -- NULL en carpetas
  protected           INTEGER NOT NULL DEFAULT 0 CHECK (protected IN (0,1)),
  shareable           INTEGER NOT NULL DEFAULT 1 CHECK (shareable IN (0,1)),  -- 0 = nombre no válido, solo local
  deleted             INTEGER NOT NULL DEFAULT 0 CHECK (deleted IN (0,1)),
  created_seq         INTEGER NOT NULL,
  changed_seq         INTEGER NOT NULL,                      -- seq del último cambio de esta entrada
  children_seq        INTEGER NOT NULL DEFAULT 0,            -- seq del último cambio entre sus hijos directos
  CHECK ((kind = 'carpeta') = (current_version_id IS NULL))
) WITHOUT ROWID;

CREATE UNIQUE INDEX entries_name   ON entries (parent_id, name_key) WHERE deleted = 0;  -- INV-11
CREATE INDEX        entries_parent ON entries (parent_id);
CREATE INDEX        entries_seq    ON entries (changed_seq);                            -- "cambios desde N"
CREATE INDEX        entries_trash  ON entries (changed_seq) WHERE deleted = 1;          -- papelera

-- 5. Historia de entradas: dónde estaba y cómo se llamaba cada entrada en cada revisión
CREATE TABLE entry_revs (
  file_id     BLOB    NOT NULL REFERENCES entries(file_id),
  seq_from    INTEGER NOT NULL,
  seq_to      INTEGER,                                       -- NULL = fila vigente
  parent_id   BLOB,
  name        TEXT    NOT NULL,
  version_id  INTEGER,
  deleted     INTEGER NOT NULL CHECK (deleted IN (0,1)),
  PRIMARY KEY (file_id, seq_from)
) WITHOUT ROWID;

CREATE INDEX entry_revs_parent ON entry_revs (parent_id, seq_from);

-- 6. Lo último observado en disco para cada archivo (no se comparte con nadie)
CREATE TABLE disk_state (
  file_id     BLOB    PRIMARY KEY REFERENCES entries(file_id),
  fs_id       BLOB,                                          -- referencia de archivo NTFS / inodo APFS
  size        INTEGER NOT NULL,
  mtime_ns    INTEGER NOT NULL,
  checked_at  INTEGER NOT NULL,
  status      TEXT    NOT NULL DEFAULT 'ok'
              CHECK (status IN ('ok','indexando','en_uso','cambia_sin_parar','ausente'))
) WITHOUT ROWID;

CREATE INDEX disk_state_fs ON disk_state (fs_id);

-- 7. Versiones (solo añadir)
CREATE TABLE versions (
  version_id                INTEGER PRIMARY KEY AUTOINCREMENT,
  file_id                   BLOB    NOT NULL REFERENCES entries(file_id) DEFERRABLE INITIALLY DEFERRED,
                            -- diferida: la entrada y su primera versión se crean en la misma transacción
  version_no                INTEGER NOT NULL,                -- 1, 2, 3… dentro del archivo
  content_hash              BLOB    CHECK (content_hash IS NULL OR length(content_hash) = 32),  -- NULL mientras se indexa
  hash_algo                 TEXT    NOT NULL DEFAULT 'blake3',
  size                      INTEGER NOT NULL,
  mime                      TEXT,
  category                  TEXT    NOT NULL CHECK (category IN ('texto','binario','asset')),
  storage                   TEXT    NOT NULL CHECK (storage IN ('chunks','whole','none')),
  seq                       INTEGER NOT NULL,                -- revisión del espacio en que se creó
  author_device_no          INTEGER NOT NULL REFERENCES devices(device_no),
  origin                    TEXT    NOT NULL CHECK (origin IN ('interfaz','disco','miembro','restauracion')),
  op_id                     BLOB,                            -- propuesta que la creó, si vino de un miembro
  restored_from_version_id  INTEGER REFERENCES versions(version_id),
  lines_added               INTEGER,
  lines_removed             INTEGER,
  created_at                INTEGER NOT NULL,
  UNIQUE (file_id, version_no)
);

CREATE INDEX versions_file_seq ON versions (file_id, seq);
CREATE INDEX versions_hash     ON versions (content_hash);   -- duplicados y búsqueda de contenido conservado

-- 8. Almacén de contenido
CREATE TABLE contents (                                       -- un contenido completo
  content_hash  BLOB    PRIMARY KEY CHECK (length(content_hash) = 32),
  size          INTEGER NOT NULL,
  storage       TEXT    NOT NULL CHECK (storage IN ('chunks','whole')),
  chunk_count   INTEGER NOT NULL DEFAULT 0,
  manifest      BLOB,                                         -- lista empaquetada (hash 32 B + longitud); NULL si es un solo bloque o 'whole'
  tile_hashes   BLOB,                                         -- hashes por tramos de 1 MiB, para reanudar transferencias (> 16 MB)
  stored_at     INTEGER NOT NULL
) WITHOUT ROWID;

CREATE TABLE packs (
  pack_id     INTEGER PRIMARY KEY,
  size        INTEGER NOT NULL DEFAULT 0,                     -- bytes confirmados; al arrancar se recorta a este valor
  sealed      INTEGER NOT NULL DEFAULT 0 CHECK (sealed IN (0,1)),
  created_at  INTEGER NOT NULL
);

CREATE TABLE chunks (
  chunk_hash  BLOB    PRIMARY KEY CHECK (length(chunk_hash) = 32),
  pack_id     INTEGER NOT NULL REFERENCES packs(pack_id),
  offset      INTEGER NOT NULL,
  stored_len  INTEGER NOT NULL,                               -- comprimido
  raw_len     INTEGER NOT NULL
) WITHOUT ROWID;

-- 9. Miembros: estado de sincronización (los permisos viven firmados en device.sqlite)
CREATE TABLE member_state (
  device_no           INTEGER PRIMARY KEY REFERENCES devices(device_no),
  acked_seq           INTEGER NOT NULL DEFAULT 0,
  max_author_counter  INTEGER NOT NULL DEFAULT 0,             -- mayor contador de propuesta visto: defensa de repetición
  min_outbox_counter  INTEGER NOT NULL DEFAULT 0,             -- lo anterior ya no se puede reenviar
  staging_bytes       INTEGER NOT NULL DEFAULT 0,
  last_seen_at        INTEGER
);

-- 10. Propuestas aplicadas (idempotencia)
CREATE TABLE applied_ops (
  device_no       INTEGER NOT NULL REFERENCES devices(device_no),
  op_id           BLOB    NOT NULL CHECK (length(op_id) = 16),
  author_counter  INTEGER NOT NULL,
  proposal_hash   BLOB    NOT NULL CHECK (length(proposal_hash) = 32),
  result          TEXT    NOT NULL CHECK (result IN ('aplicada','sin_cambios','conflicto','rechazada')),
  result_detail   TEXT,
  assigned_file_id BLOB,                                      -- file_id definitivo en un alta
  seq             INTEGER,
  applied_at      INTEGER NOT NULL,
  PRIMARY KEY (device_no, op_id)
) WITHOUT ROWID;

CREATE INDEX applied_ops_counter ON applied_ops (device_no, author_counter);

-- 11. Propuestas en espera de aprobación o retenidas por el freno
CREATE TABLE approvals (
  device_no        INTEGER NOT NULL REFERENCES devices(device_no),
  op_id            BLOB    NOT NULL CHECK (length(op_id) = 16),
  signed_bytes     BLOB    NOT NULL,                          -- la propuesta tal como se firmó
  signature        BLOB    NOT NULL,
  reason           TEXT    NOT NULL CHECK (reason IN ('protegido','freno')),
  state            TEXT    NOT NULL DEFAULT 'pendiente'
                   CHECK (state IN ('pendiente','aprobada','rechazada','caducada','retirada')),
  seen_version_id  INTEGER,                                   -- versión que vio el propietario al aprobar
  brake_event_id   INTEGER REFERENCES brake_events(event_id),
  received_at      INTEGER NOT NULL,
  expires_at       INTEGER NOT NULL,
  decided_at       INTEGER,
  PRIMARY KEY (device_no, op_id)
) WITHOUT ROWID;

CREATE INDEX approvals_state ON approvals (state, received_at);

-- 12. Freno de cambios masivos
CREATE TABLE brake_events (
  event_id     INTEGER PRIMARY KEY,
  origin_kind  TEXT    NOT NULL CHECK (origin_kind IN ('miembro','disco','interfaz')),
  device_no    INTEGER REFERENCES devices(device_no),
  period       TEXT    NOT NULL CHECK (period IN ('rafaga','dia','semana')),
  start_seq    INTEGER NOT NULL,                              -- desde aquí actúa "Revertir ráfaga"
  counted      INTEGER NOT NULL,
  state        TEXT    NOT NULL DEFAULT 'activo' CHECK (state IN ('activo','aceptado','revertido')),
  started_at   INTEGER NOT NULL,
  decided_at   INTEGER
);

-- 13. Diario de intenciones (recuperación tras un apagado)
CREATE TABLE intents (
  intent_id   INTEGER PRIMARY KEY,
  kind        TEXT    NOT NULL,
  file_id     BLOB,
  step        INTEGER NOT NULL,
  payload     BLOB    NOT NULL,
  created_at  INTEGER NOT NULL
);

-- 14. Transferencias en curso con otros equipos
CREATE TABLE transfers (
  transfer_id   BLOB    PRIMARY KEY CHECK (length(transfer_id) = 16),
  direction     TEXT    NOT NULL CHECK (direction IN ('entrada','salida')),
  device_no     INTEGER NOT NULL REFERENCES devices(device_no),
  file_id       BLOB,
  content_hash  BLOB    NOT NULL CHECK (length(content_hash) = 32),
  size          INTEGER NOT NULL,
  bitmap        BLOB,                                         -- tramos de 1 MiB ya verificados
  bytes_done    INTEGER NOT NULL DEFAULT 0,
  updated_at    INTEGER NOT NULL,
  expires_at    INTEGER NOT NULL
) WITHOUT ROWID;

-- 15. Registro de actividad (solo añadir, encadenado por hash)
CREATE TABLE log (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  ts            INTEGER NOT NULL,
  device_no     INTEGER NOT NULL REFERENCES devices(device_no),
  action        TEXT    NOT NULL,
  file_id       BLOB,
  target        TEXT,                                         -- ruta legible en ese momento
  result        TEXT    NOT NULL,
  seq           INTEGER,
  signed_bytes  BLOB,                                         -- propuesta original firmada, si la hubo
  signature     BLOB,
  prev_hash     BLOB    NOT NULL CHECK (length(prev_hash) = 32),
  entry_hash    BLOB    NOT NULL CHECK (length(entry_hash) = 32)
);

CREATE INDEX log_file ON log (file_id, id);
CREATE INDEX log_seq  ON log (seq);

-- 16. Descargas y exportaciones, agrupadas (fuera de la cola de operaciones)
CREATE TABLE access_log (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  ts_from    INTEGER NOT NULL,
  ts_to      INTEGER NOT NULL,
  device_no  INTEGER NOT NULL REFERENCES devices(device_no),
  kind       TEXT    NOT NULL CHECK (kind IN ('descarga','exportacion','historial','papelera')),
  items      INTEGER NOT NULL,
  bytes      INTEGER NOT NULL,
  detail     TEXT                                             -- carpeta o archivo de referencia
);

-- 17. Puntos de control firmados
CREATE TABLE checkpoints (
  checkpoint_id  INTEGER PRIMARY KEY AUTOINCREMENT,
  log_id         INTEGER NOT NULL REFERENCES log(id),
  epoch          BLOB    NOT NULL,
  seq            INTEGER NOT NULL,
  log_head       BLOB    NOT NULL CHECK (length(log_head) = 32),
  catalog_hash   BLOB    NOT NULL CHECK (length(catalog_hash) = 32),
  signed_bytes   BLOB    NOT NULL,
  signature      BLOB    NOT NULL,
  created_at     INTEGER NOT NULL
);

-- 18. Justificantes firmados por otros equipos
CREATE TABLE receipts (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  device_no     INTEGER NOT NULL REFERENCES devices(device_no),
  kind          TEXT    NOT NULL CHECK (kind IN ('sincronizado','descargado','exportado')),
  seq           INTEGER,
  signed_bytes  BLOB    NOT NULL,
  signature     BLOB    NOT NULL,
  received_at   INTEGER NOT NULL
);

-- 19. Tablas de solo añadir: se impide modificar o borrar
CREATE TRIGGER log_no_update         BEFORE UPDATE ON log         BEGIN SELECT RAISE(ABORT, 'log es de solo añadir'); END;
CREATE TRIGGER log_no_delete         BEFORE DELETE ON log         BEGIN SELECT RAISE(ABORT, 'log es de solo añadir'); END;
CREATE TRIGGER checkpoints_no_update BEFORE UPDATE ON checkpoints BEGIN SELECT RAISE(ABORT, 'checkpoints es de solo añadir'); END;
CREATE TRIGGER checkpoints_no_delete BEFORE DELETE ON checkpoints BEGIN SELECT RAISE(ABORT, 'checkpoints es de solo añadir'); END;
CREATE TRIGGER versions_no_delete    BEFORE DELETE ON versions    BEGIN SELECT RAISE(ABORT, 'versions es de solo añadir'); END;
CREATE TRIGGER versions_immutable    BEFORE UPDATE OF file_id, version_no, seq, author_device_no, origin, created_at ON versions
                                     BEGIN SELECT RAISE(ABORT, 'una versión no cambia de identidad'); END;
CREATE TRIGGER entry_revs_no_delete  BEFORE DELETE ON entry_revs  BEGIN SELECT RAISE(ABORT, 'entry_revs es de solo añadir'); END;
CREATE TRIGGER entry_revs_close_only BEFORE UPDATE ON entry_revs
                                     WHEN OLD.seq_to IS NOT NULL OR NEW.file_id IS NOT OLD.file_id OR NEW.seq_from IS NOT OLD.seq_from
                                       OR NEW.parent_id IS NOT OLD.parent_id OR NEW.name IS NOT OLD.name
                                       OR NEW.version_id IS NOT OLD.version_id OR NEW.deleted IS NOT OLD.deleted
                                     BEGIN SELECT RAISE(ABORT, 'en entry_revs solo se puede cerrar la fila vigente'); END;
