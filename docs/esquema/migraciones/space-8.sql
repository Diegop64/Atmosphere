-- space.sqlite — migración 8 (esquema v2.4, set P de la fase 1, 2026-12-25)
-- Lleva una base de la versión 7 a la 8. Se aplica en una transacción, con las claves foráneas
-- desactivadas mientras dura y comprobadas antes de confirmar (core/src/db/migrate.rs).
-- Ver MODELO-DATOS.md, sección 3.11, y D-91. `brake_events` estaba vacía hasta ahora.

PRAGMA user_version = 8;

-- HU-1.39: qué parte del registro es la ráfaga (de la primera entrada a la última que cuenta),
-- cuándo acabó y su resumen, para la tarjeta del freno (V-10-E02).
ALTER TABLE brake_events ADD COLUMN start_log INTEGER NOT NULL DEFAULT 0;
ALTER TABLE brake_events ADD COLUMN end_log   INTEGER NOT NULL DEFAULT 0;
ALTER TABLE brake_events ADD COLUMN ended_at  INTEGER NOT NULL DEFAULT 0;
ALTER TABLE brake_events ADD COLUMN deleted   INTEGER NOT NULL DEFAULT 0 CHECK (deleted  >= 0);
ALTER TABLE brake_events ADD COLUMN modified  INTEGER NOT NULL DEFAULT 0 CHECK (modified >= 0);

-- «Restaurar lo eliminado»: archivos recuperados y los que no se pudo. NULL = no se ha pedido.
ALTER TABLE brake_events ADD COLUMN recovered INTEGER;
ALTER TABLE brake_events ADD COLUMN lost      INTEGER;
