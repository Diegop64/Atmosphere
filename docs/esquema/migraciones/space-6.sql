-- space.sqlite — migración 6 (esquema v1.8, set H de la fase 1, 2026-12-16)
-- Lleva una base de la versión 5 a la 6. Se aplica en una transacción, con las claves foráneas
-- desactivadas mientras dura y comprobadas antes de confirmar (core/src/db/migrate.rs). Ver
-- MODELO-DATOS.md, sección 3.9.

PRAGMA user_version = 6;

-- D-80 (revisa D-36): «Ahorrar espacio». Encendido, lo que cambia fuera de la app deja como
-- mucho una versión por ventana de `autosave_window_s` (600 s), la última. Apagado por
-- defecto; las ráfagas (`burst_threshold`) se agrupan siempre.
ALTER TABLE space ADD COLUMN autosave INTEGER NOT NULL DEFAULT 0
  CHECK (autosave IN (0, 1));

-- HU-1.20: aviso de archivo grande (A-02). 0 = «No volver a avisar» en esta carpeta.
ALTER TABLE space ADD COLUMN large_notices INTEGER NOT NULL DEFAULT 1
  CHECK (large_notices IN (0, 1));

-- Archivos por encima del umbral de los que ya se avisó (una vez por archivo).
CREATE TABLE large_notified (
  file_id      BLOB    PRIMARY KEY REFERENCES entries(file_id),
  size         INTEGER NOT NULL,                              -- tamaño cuando se avisó
  notified_at  INTEGER NOT NULL
) WITHOUT ROWID;

-- HU-1.21: marca del diario USN (Windows) para recoger lo que cambió con la app cerrada.
-- Hasta `usn_next` todo está recogido. `usn_journal_id` cambia si se recrea el diario.
ALTER TABLE space ADD COLUMN usn_journal_id INTEGER;
ALTER TABLE space ADD COLUMN usn_next INTEGER;
ALTER TABLE space ADD COLUMN usn_marked_at INTEGER;
