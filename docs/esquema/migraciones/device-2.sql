-- device.sqlite — migración 2 (esquema v1.2, set I de la fase 0, 2026-11-28)
-- Lleva una base de la versión 1 a la 2. Se aplica en una transacción, con las claves foráneas
-- desactivadas mientras dura y comprobadas (PRAGMA foreign_key_check) antes de confirmar
-- (core/src/db/migrate.rs). Las tablas que cambian de clave se rehacen: se crea la nueva
-- (`_v2`), se copian las filas, se borra la vieja y se renombra la nueva. Ver MODELO-DATOS.md,
-- sección 4.4.

PRAGMA user_version = 2;

-- 1. Registros firmados por la clave de administración: su número y su algoritmo (P-9,
--    PROTOCOLO 5.6 y 5.7). numero = 0 en filas anteriores a esta versión: se vuelven a firmar.
ALTER TABLE peers ADD COLUMN admin_numero INTEGER NOT NULL DEFAULT 0 CHECK (admin_numero >= 0);
ALTER TABLE peers ADD COLUMN admin_alg INTEGER NOT NULL DEFAULT 1 CHECK (admin_alg IN (1,2));   -- 1 ECDSA P-256, 2 RSA-2048 (D-60)

-- 2. Miembros: número y algoritmo de su registro, revisión de cambios (D-66) y las
--    implicaciones de los permisos (P-19): todo permiso exige ver (1); auditar (64) exige leer (2).
CREATE TABLE members_v2 (
  space_id           BLOB    NOT NULL REFERENCES hosted_spaces(space_id),
  device_id          BLOB    NOT NULL REFERENCES peers(device_id),
  permissions        INTEGER NOT NULL CHECK (permissions BETWEEN 0 AND 127
                                             AND (permissions = 0 OR (permissions & 1) = 1)
                                             AND ((permissions & 64) = 0 OR (permissions & 2) = 2)),
  review_changes     INTEGER NOT NULL DEFAULT 0 CHECK (review_changes IN (0,1)),  -- 1 = revisar antes de aplicar
  quota_bytes        INTEGER,
  rate_ops_per_min   INTEGER,
  added_at           INTEGER NOT NULL,
  revoked_at         INTEGER,
  admin_numero       INTEGER NOT NULL DEFAULT 0 CHECK (admin_numero >= 0),
  admin_alg          INTEGER NOT NULL DEFAULT 1 CHECK (admin_alg IN (1,2)),
  admin_signed_bytes BLOB    NOT NULL,
  admin_signature    BLOB    NOT NULL,
  PRIMARY KEY (space_id, device_id)
) WITHOUT ROWID;
INSERT INTO members_v2 (space_id, device_id, permissions, quota_bytes, rate_ops_per_min, added_at,
                        revoked_at, admin_signed_bytes, admin_signature)
  SELECT space_id, device_id, permissions, quota_bytes, rate_ops_per_min, added_at,
         revoked_at, admin_signed_bytes, admin_signature FROM members;
DROP TABLE members;
ALTER TABLE members_v2 RENAME TO members;

-- 3. Avisos de revocación con su identificador y fecha de emisión (P-8, P-9, RP-24).
--    Únicos por aviso_id: un emisor puede revocar, anular y volver a revocar al mismo equipo.
CREATE TABLE revocations_v2 (
  id                 INTEGER PRIMARY KEY,
  aviso_id           BLOB    NOT NULL UNIQUE CHECK (length(aviso_id) = 16),
  revoked_device_id  BLOB    NOT NULL CHECK (length(revoked_device_id) = 32),
  by_device_id       BLOB    NOT NULL CHECK (length(by_device_id) = 32),
  motivo             INTEGER NOT NULL DEFAULT 3 CHECK (motivo BETWEEN 1 AND 4),  -- 4 = anulación
  sustituto          BLOB    CHECK (sustituto IS NULL OR length(sustituto) = 32),
  anula              BLOB    CHECK (anula IS NULL OR length(anula) = 16),
  emitido            INTEGER NOT NULL,
  reason             TEXT,
  signed_bytes       BLOB    NOT NULL,
  signature          BLOB    NOT NULL,
  state              TEXT    NOT NULL DEFAULT 'pendiente'
                     CHECK (state IN ('pendiente','confirmada','descartada','propia','anulada')),
  received_at        INTEGER NOT NULL
);
INSERT INTO revocations_v2 (id, aviso_id, revoked_device_id, by_device_id, emitido, reason,
                            signed_bytes, signature, state, received_at)
  SELECT id, randomblob(16), revoked_device_id, by_device_id, received_at, reason,
         signed_bytes, signature, state, received_at FROM revocations;
DROP TABLE revocations;
ALTER TABLE revocations_v2 RENAME TO revocations;
CREATE INDEX revocations_revoked ON revocations (revoked_device_id, by_device_id);

-- 4. Carpetas de otros equipos por (anfitrión, space_id) (D-65, P-18). Estados nuevos:
--    'ofrecida' (anunciada, sin aceptar: no se sincroniza nada) y 'rechazada'.
--    last_notice: último NOTICE recibido (PROTOCOLO 4.2).
CREATE TABLE remote_spaces_v2 (
  host_device_id  BLOB    NOT NULL REFERENCES peers(device_id),
  space_id        BLOB    NOT NULL CHECK (length(space_id) = 16),
  name            TEXT    NOT NULL,
  epoch           BLOB    NOT NULL,
  generation      INTEGER NOT NULL DEFAULT 0,
  last_seq        INTEGER NOT NULL DEFAULT 0,
  last_notice     INTEGER NOT NULL DEFAULT 0,
  permissions     INTEGER NOT NULL,
  review_changes  INTEGER NOT NULL DEFAULT 0 CHECK (review_changes IN (0,1)),     -- lo que dice SPACE_STATE
  state           TEXT    NOT NULL DEFAULT 'ofrecida'
                  CHECK (state IN ('ofrecida','rechazada','activo','congelado','no_disponible','retirado')),
  replica_mode    TEXT    NOT NULL DEFAULT 'completa' CHECK (replica_mode IN ('completa','perezosa')),
  next_author_counter INTEGER NOT NULL DEFAULT 1,
  joined_at       INTEGER NOT NULL,
  PRIMARY KEY (host_device_id, space_id)
) WITHOUT ROWID;
INSERT INTO remote_spaces_v2 (host_device_id, space_id, name, epoch, generation, last_seq, permissions,
                              state, replica_mode, next_author_counter, joined_at)
  SELECT host_device_id, space_id, name, epoch, generation, last_seq, permissions,
         state, replica_mode, next_author_counter, joined_at FROM remote_spaces;

-- 5. Testigo: por (anfitrión, space_id) y con el log_id del punto de control (P-3, P-9).
--    log_id = 0 en filas anteriores: el siguiente punto de control lo sustituye entero.
CREATE TABLE witness_v2 (
  host_device_id BLOB    NOT NULL,
  space_id       BLOB    NOT NULL,
  epoch          BLOB    NOT NULL,
  seq            INTEGER NOT NULL,
  log_id         INTEGER NOT NULL DEFAULT 0,
  log_head       BLOB    NOT NULL,
  catalog_hash   BLOB    NOT NULL,
  signed_bytes   BLOB    NOT NULL,
  signature      BLOB    NOT NULL,
  seen_at        INTEGER NOT NULL,
  PRIMARY KEY (host_device_id, space_id),
  FOREIGN KEY (host_device_id, space_id) REFERENCES remote_spaces (host_device_id, space_id)
) WITHOUT ROWID;
INSERT INTO witness_v2 (host_device_id, space_id, epoch, seq, log_head, catalog_hash,
                        signed_bytes, signature, seen_at)
  SELECT r.host_device_id, w.space_id, w.epoch, w.seq, w.log_head, w.catalog_hash,
         w.signed_bytes, w.signature, w.seen_at
  FROM witness w JOIN remote_spaces r ON r.space_id = w.space_id;

-- 6. Bandeja de salida: por (anfitrión, space_id).
CREATE TABLE outbox_v2 (
  op_id               BLOB    PRIMARY KEY CHECK (length(op_id) = 16),
  host_device_id      BLOB    NOT NULL,
  space_id            BLOB    NOT NULL,
  author_counter      INTEGER NOT NULL,
  epoch               BLOB    NOT NULL,
  type                TEXT    NOT NULL CHECK (type IN ('create','put_version','move','delete','restore')),
  file_id             BLOB    NOT NULL,
  target_parent_id    BLOB,
  target_name         TEXT,
  base_version_id     INTEGER,
  restore_version_id  INTEGER,
  content_hash        BLOB,
  size                INTEGER,
  on_collision        TEXT    CHECK (on_collision IN ('replace','keep_both','skip')),
  depends_on          BLOB    REFERENCES outbox(op_id),
  state               TEXT    NOT NULL DEFAULT 'en_cola'
                      CHECK (state IN ('en_cola','enviando','retenida','pendiente_aprobacion','conflicto','rechazada')),
  reason              TEXT,
  signed_bytes        BLOB,
  signature           BLOB,
  created_at          INTEGER NOT NULL,
  updated_at          INTEGER NOT NULL,
  UNIQUE (host_device_id, space_id, author_counter),
  FOREIGN KEY (host_device_id, space_id) REFERENCES remote_spaces (host_device_id, space_id)
) WITHOUT ROWID;
INSERT INTO outbox_v2 (op_id, host_device_id, space_id, author_counter, epoch, type, file_id,
                       target_parent_id, target_name, base_version_id, restore_version_id,
                       content_hash, size, on_collision, depends_on, state, reason,
                       signed_bytes, signature, created_at, updated_at)
  SELECT o.op_id, r.host_device_id, o.space_id, o.author_counter, o.epoch, o.type, o.file_id,
         o.target_parent_id, o.target_name, o.base_version_id, o.restore_version_id,
         o.content_hash, o.size, o.on_collision, o.depends_on, o.state, o.reason,
         o.signed_bytes, o.signature, o.created_at, o.updated_at
  FROM outbox o JOIN remote_spaces r ON r.space_id = o.space_id;

-- 7. Enviados y papeles de los contenidos guardados: también por (anfitrión, space_id).
CREATE TABLE sent_v2 (
  op_id           BLOB    PRIMARY KEY CHECK (length(op_id) = 16),
  host_device_id  BLOB    NOT NULL CHECK (length(host_device_id) = 32),
  space_id        BLOB    NOT NULL,
  file_id         BLOB    NOT NULL,
  path_at_send    TEXT    NOT NULL,
  content_hash    BLOB,
  applied_seq     INTEGER NOT NULL,
  epoch           BLOB    NOT NULL,
  sent_at         INTEGER NOT NULL
) WITHOUT ROWID;
INSERT INTO sent_v2 SELECT s.op_id, r.host_device_id, s.space_id, s.file_id, s.path_at_send,
       s.content_hash, s.applied_seq, s.epoch, s.sent_at
  FROM sent s JOIN remote_spaces r ON r.space_id = s.space_id;

CREATE TABLE blob_roles_v2 (
  content_hash    BLOB    NOT NULL REFERENCES blobs(content_hash),
  role            TEXT    NOT NULL CHECK (role IN ('cache','fijado','pendiente','enviado')),
  host_device_id  BLOB    NOT NULL CHECK (length(host_device_id) = 32),
  space_id        BLOB    NOT NULL,
  file_id         BLOB    NOT NULL,
  op_id           BLOB,
  PRIMARY KEY (content_hash, role, host_device_id, space_id, file_id)
) WITHOUT ROWID;
INSERT INTO blob_roles_v2 SELECT b.content_hash, b.role, r.host_device_id, b.space_id, b.file_id, b.op_id
  FROM blob_roles b JOIN remote_spaces r ON r.space_id = b.space_id;

-- Las filas cuyo espacio no esté en remote_spaces (no debería haberlas) se pierden con el JOIN;
-- las cuenta el test de migración. Ahora se cambian las tablas viejas por las nuevas.
DROP TABLE witness;
DROP TABLE outbox;
DROP TABLE sent;
DROP TABLE blob_roles;
DROP TABLE remote_spaces;
ALTER TABLE remote_spaces_v2 RENAME TO remote_spaces;
ALTER TABLE witness_v2 RENAME TO witness;
ALTER TABLE outbox_v2 RENAME TO outbox;
ALTER TABLE sent_v2 RENAME TO sent;
ALTER TABLE blob_roles_v2 RENAME TO blob_roles;
CREATE INDEX outbox_file ON outbox (host_device_id, space_id, file_id);
CREATE INDEX sent_space ON sent (host_device_id, space_id, applied_seq);
CREATE INDEX blob_roles_file ON blob_roles (host_device_id, space_id, file_id);

-- 8. Justificantes: los mismos cuatro tipos en las dos bases (P-9).
CREATE TABLE receipts_v2 (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  peer_id       BLOB    NOT NULL,
  space_id      BLOB,
  kind          TEXT    NOT NULL CHECK (kind IN ('resultado','sincronizado','descargado','exportado')),
  op_id         BLOB,
  signed_bytes  BLOB    NOT NULL,
  signature     BLOB    NOT NULL,
  received_at   INTEGER NOT NULL
);
INSERT INTO receipts_v2 (id, peer_id, space_id, kind, op_id, signed_bytes, signature, received_at)
  SELECT id, peer_id, space_id,
         CASE kind WHEN 'aplicada' THEN 'resultado' WHEN 'servido' THEN 'descargado' ELSE kind END,
         op_id, signed_bytes, signature, received_at FROM receipts;
DROP TABLE receipts;
ALTER TABLE receipts_v2 RENAME TO receipts;
