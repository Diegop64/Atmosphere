-- space.sqlite — migración 7 (esquema v2.0, set J de la fase 1, 2026-12-18)
-- Lleva una base de la versión 6 a la 7. Se aplica en una transacción, con las claves foráneas
-- desactivadas mientras dura y comprobadas antes de confirmar (core/src/db/migrate.rs). Usa
-- dos funciones que registra core/src/db/mod.rs (configure): atm_clave(nombre), la clave de
-- PROTOCOLO P-14, y atm_problema_nombre(nombre), el motivo por el que un nombre no vale en
-- todos los sistemas (o NULL). Ver MODELO-DATOS.md, sección 3.10, y D-84.

PRAGMA user_version = 7;

-- El índice de nombres únicos (INV-11) pasa a cubrir solo los nombres compartibles: uno que
-- choca con otro de la misma carpeta queda marcado, sin tocarlo, hasta que se renombre (D-84).
DROP INDEX entries_name;

-- HU-1.24: por qué un nombre no vale en otros equipos. NULL = vale. Con motivo, la entrada es
-- solo local (shareable = 0) y la app propone otro nombre (V-02-E18, A-12).
ALTER TABLE entries ADD COLUMN name_problem TEXT
  CHECK (name_problem IN ('vacio','caracter','invisibles','final','reservado','corto','largo','choque'));

-- La clave provisional (minúsculas) pasa a la de P-14: NFC, plegado completo de Unicode 15.1 y
-- NFC. Quita también el sufijo que el set B ponía a los nombres repetidos.
UPDATE entries SET name_key = atm_clave(name);

-- La raíz se llama como la carpeta compartida, que se valida aparte (espacio.rs).
UPDATE entries SET name_problem = atm_problema_nombre(name) WHERE parent_id IS NOT NULL;

-- Choques con la clave nueva (Straße y STRASSE, Café en NFC y NFD): se queda el más antiguo
-- (el file_id es un UUIDv7, ordenado por fecha); los demás se marcan.
UPDATE entries SET name_problem = 'choque'
 WHERE deleted = 0 AND parent_id IS NOT NULL AND name_problem IS NULL
   AND EXISTS (SELECT 1 FROM entries o
                WHERE o.parent_id = entries.parent_id AND o.name_key = entries.name_key
                  AND o.deleted = 0 AND o.name_problem IS NULL AND o.file_id < entries.file_id);

UPDATE entries SET shareable = (name_problem IS NULL);

CREATE UNIQUE INDEX entries_name ON entries (parent_id, name_key)
  WHERE deleted = 0 AND shareable = 1;                                                  -- INV-11
