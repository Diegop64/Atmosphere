-- device.sqlite — migración 3 (esquema v1.3, set A de la fase 1, 2026-12-10)
-- Lleva una base de la versión 2 a la 3. Se aplica en una transacción, con las claves foráneas
-- desactivadas mientras dura y comprobadas antes de confirmar (core/src/db/migrate.rs). Ver
-- MODELO-DATOS.md, sección 4.5.

PRAGMA user_version = 3;

-- 1. La clave de administración se crea al emparejar por primera vez, no en el primer
--    arranque (D-71): admin_public_key pasa a admitir NULL mientras no exista. SQLite no
--    cambia una columna de NOT NULL a NULL, así que la tabla se rehace. De paso, el nombre
--    del equipo queda limitado a 1-64 caracteres, como lo valida la app.
CREATE TABLE identity_v3 (
  id                INTEGER PRIMARY KEY CHECK (id = 1),
  device_id         BLOB    NOT NULL CHECK (length(device_id) = 32),    -- SHA-256 de la clave pública de identidad
  public_key        BLOB    NOT NULL CHECK (length(public_key) = 65),   -- 04 ‖ X ‖ Y
  admin_public_key  BLOB,                                               -- NULL hasta el primer emparejamiento (D-71)
  key_algo          TEXT    NOT NULL DEFAULT 'ecdsa-p256',
  key_storage       TEXT    NOT NULL CHECK (key_storage IN ('hardware','sistema')),
  name              TEXT    NOT NULL CHECK (length(name) BETWEEN 1 AND 64),  -- nombre que este equipo propone a los demás
  mode              TEXT    NOT NULL DEFAULT 'p2p' CHECK (mode IN ('p2p','nodo')),
  created_at        INTEGER NOT NULL
);

INSERT INTO identity_v3 (id, device_id, public_key, admin_public_key, key_algo, key_storage, name, mode, created_at)
  SELECT id, device_id, public_key, admin_public_key, key_algo, key_storage, name, mode, created_at FROM identity;

DROP TABLE identity;
ALTER TABLE identity_v3 RENAME TO identity;
