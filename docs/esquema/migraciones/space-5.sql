-- space.sqlite — migración 5 (esquema v1.7, set G de la fase 1, 2026-12-15)
-- Lleva una base de la versión 4 a la 5. Se aplica en una transacción, con las claves foráneas
-- desactivadas mientras dura y comprobadas antes de confirmar (core/src/db/migrate.rs). Ver
-- MODELO-DATOS.md, sección 3.8.

PRAGMA user_version = 5;

-- D-80: ráfagas de guardados hechos fuera de la app. Si un archivo se guarda más de
-- `burst_threshold` veces en un minuto, mientras dure la ráfaga queda una versión por minuto
-- (la última de ese minuto). 0 = nunca agrupar.
ALTER TABLE space ADD COLUMN burst_threshold INTEGER NOT NULL DEFAULT 5
  CHECK (burst_threshold >= 0);

-- Lo mismo por regla (por archivo o carpeta, con su patrón): NULL = el de la carpeta.
ALTER TABLE rules ADD COLUMN burst_threshold INTEGER
  CHECK (burst_threshold IS NULL OR burst_threshold >= 0);
