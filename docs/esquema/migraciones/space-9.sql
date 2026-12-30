-- space.sqlite — migración 9 (esquema v2.5, set Q de la fase 1, 2026-12-27)
-- Lleva una base de la versión 8 a la 9. Se aplica en una transacción, con las claves foráneas
-- desactivadas mientras dura y comprobadas antes de confirmar (core/src/db/migrate.rs). Ver
-- MODELO-DATOS.md, sección 3.12, y D-92.

PRAGMA user_version = 9;

-- Buscar un elemento por su nombre en su carpeta. `entries_name` solo tiene lo compartible
-- (INV-11, migración 7), así que las búsquedas que quieren también lo marcado repasaban todos
-- los hermanos: en una carpeta con 50 000 archivos, 50 000 filas por cada archivo que cambia.
-- Sirve igual para lo que ya usaba el índice de antes (todo lo de una carpeta).
DROP INDEX IF EXISTS entries_parent;
CREATE INDEX entries_parent ON entries (parent_id, name_key);

-- Lo que falta por preparar (casi siempre, nada), sin repasar la lista entera.
CREATE INDEX disk_state_indexando ON disk_state (file_id) WHERE status = 'indexando';

-- Cuándo se avisó de un archivo grande al abrirlo desde la app (A-02, HU-1.53, D-93). Es aparte
-- del aviso de cuando apareció: ese puede haber sido uno para muchos a la vez.
ALTER TABLE large_notified ADD COLUMN opened_at INTEGER;
