-- space.sqlite — migración 4 (esquema v1.6, set F de la fase 1, 2026-12-15)
-- Lleva una base de la versión 3 a la 4. Se aplica en una transacción, con las claves foráneas
-- desactivadas mientras dura y comprobadas antes de confirmar (core/src/db/migrate.rs). Ver
-- MODELO-DATOS.md, sección 3.7.

PRAGMA user_version = 4;

-- D-59: de cada documento (categoría binario) se conservan las N últimas versiones con
-- contenido; al pasar de N, la más antigua pasa a «contenido no conservado» (storage = 'none')
-- y queda en el historial con su fecha, tamaño y huella. Por carpeta compartida; 0 = sin
-- límite. Cambiarlo desde la ventana llega con el set G (D-79).
ALTER TABLE space ADD COLUMN binary_versions_kept INTEGER NOT NULL DEFAULT 10
  CHECK (binary_versions_kept >= 0);
