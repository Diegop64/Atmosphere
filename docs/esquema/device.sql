-- device.sqlite — una por equipo, en la carpeta de datos local de la app
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
PRAGMA user_version = 1;

-- 1. Este equipo (una sola fila). Las claves privadas viven en el chip o en el almacén del sistema.
CREATE TABLE identity (
  id                INTEGER PRIMARY KEY CHECK (id = 1),
  device_id         BLOB    NOT NULL CHECK (length(device_id) = 32),    -- SHA-256 de la clave pública de identidad
  public_key        BLOB    NOT NULL,
  admin_public_key  BLOB    NOT NULL,
  key_algo          TEXT    NOT NULL DEFAULT 'ecdsa-p256',
  key_storage       TEXT    NOT NULL CHECK (key_storage IN ('hardware','sistema')),
  name              TEXT    NOT NULL,                                   -- nombre que este equipo propone a los demás
  mode              TEXT    NOT NULL DEFAULT 'p2p' CHECK (mode IN ('p2p','nodo')),
  created_at        INTEGER NOT NULL
);

-- 2. Claves de operación (firman propuestas; se renuevan cada 24 h)
CREATE TABLE operation_keys (
  key_id        INTEGER PRIMARY KEY,
  public_key    BLOB    NOT NULL,
  certificate   BLOB    NOT NULL,                                       -- firmado por la clave de identidad
  not_before    INTEGER NOT NULL,
  not_after     INTEGER NOT NULL
);

-- 3. Equipos emparejados. Cada fila es un registro firmado con la clave de administración;
--    el núcleo ignora las filas cuya firma no valida.
CREATE TABLE peers (
  device_id         BLOB    PRIMARY KEY CHECK (length(device_id) = 32),
  public_key        BLOB    NOT NULL,
  alias             TEXT    NOT NULL,                                   -- nombre que le pone el usuario local
  declared_name     TEXT,                                               -- nombre que propone el otro equipo (solo sugerencia)
  pair_secret_ref   TEXT    NOT NULL,                                   -- referencia al secreto de pareja en el almacén del sistema
  state             TEXT    NOT NULL DEFAULT 'activo' CHECK (state IN ('activo','suspendido','revocado')),
  replaces          BLOB,                                               -- device_id del equipo al que sustituye
  paired_at         INTEGER NOT NULL,
  last_address      TEXT,
  last_seen_at      INTEGER,
  admin_signed_bytes BLOB   NOT NULL,
  admin_signature   BLOB    NOT NULL
) WITHOUT ROWID;

-- 4. Avisos de revocación recibidos o emitidos
CREATE TABLE revocations (
  id                 INTEGER PRIMARY KEY,
  revoked_device_id  BLOB    NOT NULL CHECK (length(revoked_device_id) = 32),
  by_device_id       BLOB    NOT NULL CHECK (length(by_device_id) = 32),
  reason             TEXT,
  signed_bytes       BLOB    NOT NULL,
  signature          BLOB    NOT NULL,
  state              TEXT    NOT NULL DEFAULT 'pendiente' CHECK (state IN ('pendiente','confirmada','descartada','propia')),
  received_at        INTEGER NOT NULL,
  UNIQUE (revoked_device_id, by_device_id)
);

-- 5. Redes marcadas como "casa"
CREATE TABLE home_networks (
  network_id   INTEGER PRIMARY KEY,
  label        TEXT    NOT NULL,
  gateway_mac  TEXT    NOT NULL,
  ssid         TEXT,
  added_at     INTEGER NOT NULL,
  UNIQUE (gateway_mac, ssid)
);

-- 6. Espacios que este equipo aloja (registro local y marca contra retrocesos)
CREATE TABLE hosted_spaces (
  space_id        BLOB    PRIMARY KEY CHECK (length(space_id) = 16),
  name            TEXT    NOT NULL,
  volume_id       TEXT    NOT NULL,
  root_path_last  TEXT    NOT NULL,
  epoch           BLOB    NOT NULL,
  max_seq_seen    INTEGER NOT NULL DEFAULT 0,                           -- si space.sqlite va por detrás: época nueva
  state           TEXT    NOT NULL DEFAULT 'activo' CHECK (state IN ('activo','no_disponible','archivado')),
  added_at        INTEGER NOT NULL
) WITHOUT ROWID;

-- 7. Miembros y permisos de los espacios alojados (registros firmados con la clave de administración)
--    permissions es una máscara: ver=1, leer=2, escribir=4, organizar=8, borrar=16, restaurar=32, auditar=64
CREATE TABLE members (
  space_id           BLOB    NOT NULL REFERENCES hosted_spaces(space_id),
  device_id          BLOB    NOT NULL REFERENCES peers(device_id),
  permissions        INTEGER NOT NULL CHECK (permissions BETWEEN 0 AND 127),
  quota_bytes        INTEGER,                                           -- NULL = sin cuota
  rate_ops_per_min   INTEGER,                                           -- NULL = sin límite
  added_at           INTEGER NOT NULL,
  revoked_at         INTEGER,
  admin_signed_bytes BLOB    NOT NULL,
  admin_signature    BLOB    NOT NULL,
  PRIMARY KEY (space_id, device_id)
) WITHOUT ROWID;

-- 8. Espacios de otros equipos a los que este tiene acceso
CREATE TABLE remote_spaces (
  space_id        BLOB    PRIMARY KEY CHECK (length(space_id) = 16),
  host_device_id  BLOB    NOT NULL REFERENCES peers(device_id),
  name            TEXT    NOT NULL,
  epoch           BLOB    NOT NULL,
  generation      INTEGER NOT NULL DEFAULT 0,
  last_seq        INTEGER NOT NULL DEFAULT 0,
  permissions     INTEGER NOT NULL,
  state           TEXT    NOT NULL DEFAULT 'activo'
                  CHECK (state IN ('activo','congelado','no_disponible','retirado')),
  replica_mode    TEXT    NOT NULL DEFAULT 'completa' CHECK (replica_mode IN ('completa','perezosa')),
  next_author_counter INTEGER NOT NULL DEFAULT 1,
  joined_at       INTEGER NOT NULL
) WITHOUT ROWID;

-- 9. Testigo: último punto de control visto de cada espacio remoto
CREATE TABLE witness (
  space_id      BLOB    PRIMARY KEY REFERENCES remote_spaces(space_id),
  epoch         BLOB    NOT NULL,
  seq           INTEGER NOT NULL,
  log_head      BLOB    NOT NULL,
  catalog_hash  BLOB    NOT NULL,
  signed_bytes  BLOB    NOT NULL,
  signature     BLOB    NOT NULL,
  seen_at       INTEGER NOT NULL
) WITHOUT ROWID;

-- 10. Almacén local de contenido de espacios ajenos y los papeles que cumple cada contenido
CREATE TABLE blobs (
  content_hash  BLOB    PRIMARY KEY CHECK (length(content_hash) = 32),
  size          INTEGER NOT NULL,
  last_used_at  INTEGER NOT NULL
) WITHOUT ROWID;

CREATE TABLE blob_roles (
  content_hash  BLOB    NOT NULL REFERENCES blobs(content_hash),
  role          TEXT    NOT NULL CHECK (role IN ('cache','fijado','pendiente','enviado')),
  space_id      BLOB    NOT NULL,
  file_id       BLOB    NOT NULL,
  op_id         BLOB,                                                   -- para 'pendiente' y 'enviado'
  PRIMARY KEY (content_hash, role, space_id, file_id)
) WITHOUT ROWID;

CREATE INDEX blob_roles_file ON blob_roles (space_id, file_id);

CREATE TABLE pin_rules (                                                -- "mantener disponible sin conexión"
  space_id  BLOB NOT NULL,
  file_id   BLOB NOT NULL,                                              -- archivo o carpeta
  added_at  INTEGER NOT NULL,
  PRIMARY KEY (space_id, file_id)
) WITHOUT ROWID;

-- 11. Copias de trabajo: archivos remotos abiertos para editar
CREATE TABLE work_copies (
  work_id          INTEGER PRIMARY KEY,
  space_id         BLOB    NOT NULL,
  file_id          BLOB    NOT NULL,
  base_version_id  INTEGER NOT NULL,
  base_hash        BLOB    NOT NULL,
  local_path       TEXT    NOT NULL UNIQUE,
  state            TEXT    NOT NULL DEFAULT 'abierta' CHECK (state IN ('abierta','con_cambios','cerrada')),
  opened_at        INTEGER NOT NULL
);

-- 12. Bandeja de salida: propuestas aún no resueltas por el anfitrión
CREATE TABLE outbox (
  op_id               BLOB    PRIMARY KEY CHECK (length(op_id) = 16),
  space_id            BLOB    NOT NULL REFERENCES remote_spaces(space_id),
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
  signed_bytes        BLOB,                                             -- se rellena al firmar
  signature           BLOB,
  created_at          INTEGER NOT NULL,
  updated_at          INTEGER NOT NULL,
  UNIQUE (space_id, author_counter)
) WITHOUT ROWID;

CREATE INDEX outbox_file ON outbox (space_id, file_id);

-- 13. Archivo de enviados: propuestas ya aplicadas cuyo contenido se conserva
CREATE TABLE sent (
  op_id         BLOB    PRIMARY KEY CHECK (length(op_id) = 16),
  space_id      BLOB    NOT NULL,
  file_id       BLOB    NOT NULL,
  path_at_send  TEXT    NOT NULL,
  content_hash  BLOB,
  applied_seq   INTEGER NOT NULL,
  epoch         BLOB    NOT NULL,                                       -- para detectar cambios perdidos tras un retroceso
  sent_at       INTEGER NOT NULL
) WITHOUT ROWID;

CREATE INDEX sent_space ON sent (space_id, applied_seq);

-- 14. Transferencias en curso (lado de este equipo)
CREATE TABLE transfers (
  transfer_id   BLOB    PRIMARY KEY CHECK (length(transfer_id) = 16),
  direction     TEXT    NOT NULL CHECK (direction IN ('descarga','subida','exportacion')),
  space_id      BLOB    NOT NULL,
  file_id       BLOB,
  content_hash  BLOB    NOT NULL,
  size          INTEGER NOT NULL,
  dest_path     TEXT,                                                   -- solo en exportaciones
  bitmap        BLOB,
  bytes_done    INTEGER NOT NULL DEFAULT 0,
  state         TEXT    NOT NULL DEFAULT 'en_curso' CHECK (state IN ('en_cola','en_curso','en_pausa','hecha','fallida')),
  updated_at    INTEGER NOT NULL
) WITHOUT ROWID;

-- 15. Registro del dispositivo (solo añadir), puntos de control y justificantes
CREATE TABLE log (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  ts          INTEGER NOT NULL,
  action      TEXT    NOT NULL,
  space_id    BLOB,
  peer_id     BLOB,
  target      TEXT,
  result      TEXT    NOT NULL,
  prev_hash   BLOB    NOT NULL CHECK (length(prev_hash) = 32),
  entry_hash  BLOB    NOT NULL CHECK (length(entry_hash) = 32)
);

CREATE TABLE checkpoints (
  checkpoint_id  INTEGER PRIMARY KEY AUTOINCREMENT,
  log_id         INTEGER NOT NULL REFERENCES log(id),
  log_head       BLOB    NOT NULL,
  signed_bytes   BLOB    NOT NULL,
  signature      BLOB    NOT NULL,
  created_at     INTEGER NOT NULL
);

CREATE TABLE receipts (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  peer_id       BLOB    NOT NULL,
  space_id      BLOB,
  kind          TEXT    NOT NULL CHECK (kind IN ('aplicada','servido','sincronizado')),
  op_id         BLOB,
  signed_bytes  BLOB    NOT NULL,
  signature     BLOB    NOT NULL,
  received_at   INTEGER NOT NULL
);

CREATE TRIGGER log_no_update BEFORE UPDATE ON log BEGIN SELECT RAISE(ABORT, 'log es de solo añadir'); END;
CREATE TRIGGER log_no_delete BEFORE DELETE ON log BEGIN SELECT RAISE(ABORT, 'log es de solo añadir'); END;

-- 16. Ajustes de la app
CREATE TABLE settings (
  key    TEXT PRIMARY KEY,
  value  TEXT NOT NULL
) WITHOUT ROWID;
