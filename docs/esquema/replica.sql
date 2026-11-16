-- replicas/<space_id>.sqlite — una por espacio remoto, en el miembro.
-- Solo contiene entradas activas. Una resincronización completa construye un archivo nuevo y lo cambia por este.
PRAGMA journal_mode = WAL;
PRAGMA user_version = 1;

CREATE TABLE meta (
  id        INTEGER PRIMARY KEY CHECK (id = 1),
  space_id  BLOB    NOT NULL CHECK (length(space_id) = 16),
  epoch     BLOB    NOT NULL,
  seq       INTEGER NOT NULL                                  -- revisión del anfitrión que refleja esta réplica
);

CREATE TABLE remote_entries (
  file_id       BLOB    PRIMARY KEY CHECK (length(file_id) = 16),
  parent_id     BLOB,
  name          TEXT    NOT NULL,
  name_key      TEXT    NOT NULL,
  kind          TEXT    NOT NULL CHECK (kind IN ('archivo','carpeta')),
  category      TEXT    CHECK (category IN ('texto','binario','asset')),
  version_id    INTEGER,
  version_no    INTEGER,
  content_hash  BLOB,                                         -- NULL si el miembro no tiene permiso de lectura
  size          INTEGER,
  modified_at   INTEGER,
  protected     INTEGER NOT NULL DEFAULT 0,
  has_content   INTEGER NOT NULL DEFAULT 1,                   -- 0 = contenido no conservado en el anfitrión
  changed_seq   INTEGER NOT NULL,
  children_seq  INTEGER NOT NULL DEFAULT 0,
  children_loaded_seq INTEGER                                 -- réplica perezosa: hasta dónde se cargaron sus hijos
) WITHOUT ROWID;

CREATE UNIQUE INDEX remote_entries_name   ON remote_entries (parent_id, name_key);
CREATE INDEX        remote_entries_parent ON remote_entries (parent_id);
