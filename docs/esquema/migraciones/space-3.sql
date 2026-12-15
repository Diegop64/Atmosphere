-- space.sqlite — migración 3 (esquema v1.4, set D de la fase 1, 2026-12-11)
-- Lleva una base de la versión 2 a la 3. Se aplica en una transacción, con las claves foráneas
-- desactivadas mientras dura y comprobadas antes de confirmar (core/src/db/migrate.rs). Ver
-- MODELO-DATOS.md, sección 3.6.

PRAGMA user_version = 3;

-- 1. Entradas ignoradas por una regla «excluir» (D-34, D-54). No es lo mismo que borrada:
--    sale de la lista y deja de compartirse, pero no va a la papelera y conserva su
--    historial; si se quita la regla, vuelve. Se marca la entrada que casa con la regla y
--    todo lo que tiene dentro (así los recuentos y la preparación del historial lo saltan
--    sin recorrer el árbol). Para los miembros es una retirada solo de la entrada más alta
--    (en entry_revs, una fila con deleted = 1), como al borrar una carpeta. Lo ignorado al
--    crear entra solo como su entrada más alta, sin su contenido (D-77).
ALTER TABLE entries ADD COLUMN excluded INTEGER NOT NULL DEFAULT 0 CHECK (excluded IN (0,1));

-- «Mostrar elementos ignorados» y quitar una regla: las ignoradas de una carpeta.
CREATE INDEX entries_excluded ON entries (parent_id) WHERE excluded = 1;
