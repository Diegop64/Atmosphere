//! Lo que hay que saber antes de deshacer algo (HU-1.47, ARQ 6.15, `D-96`): si sigue como se
//! dejó.
//!
//! Se compara **cómo está** con **cómo estaba** en la revisión en que se hizo (la historia de
//! `entry_revs`), no si algo lo ha tocado: un cambio ya deshecho lo deja como estaba y no
//! impide deshacer lo anterior.

use rusqlite::{params, Connection, OptionalExtension};

/// La carpeta donde está y el nombre que tiene, si sigue en la lista (ni borrado ni dentro de
/// algo borrado).
///
/// # Errors
///
/// Los de SQLite.
pub fn sitio(conn: &Connection, id: &[u8; 16]) -> rusqlite::Result<Option<([u8; 16], String)>> {
    if !crate::papelera::viva(conn, id)? {
        return Ok(None);
    }
    conn.query_row(
        "SELECT parent_id, name FROM entries WHERE file_id = ?1 AND parent_id IS NOT NULL",
        params![&id[..]],
        |f| Ok((f.get(0)?, f.get(1)?)),
    )
    .optional()
}

/// Si está él mismo en la papelera (no solo la carpeta donde estaba).
///
/// # Errors
///
/// Los de SQLite.
pub fn en_la_papelera(conn: &Connection, id: &[u8; 16]) -> rusqlite::Result<bool> {
    conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM entries WHERE file_id = ?1 AND deleted = 1)",
        params![&id[..]],
        |f| f.get(0),
    )
}

/// Si `id`, o algo de dentro si es una carpeta, no está como en la revisión `seq`: otro
/// contenido, otro nombre, algo de más o algo de menos. Una versión nueva con el mismo
/// contenido no cuenta.
///
/// # Errors
///
/// Los de SQLite.
pub fn cambio_desde(conn: &Connection, id: &[u8; 16], seq: i64) -> rusqlite::Result<bool> {
    conn.query_row(
        "WITH RECURSIVE dentro(id) AS (
             SELECT ?1
             UNION
             SELECT e.file_id FROM entries e JOIN dentro d ON e.parent_id = d.id),
         ahora AS (
             SELECT e.* FROM entries e JOIN dentro d ON e.file_id = d.id
              WHERE e.changed_seq > ?2
                AND NOT (e.created_seq > ?2 AND e.deleted = 1))
         SELECT EXISTS (
             -- Lo que hay ahora y no estaba así.
             SELECT 1 FROM ahora e
              WHERE NOT EXISTS (
                 SELECT 1 FROM entry_revs r
                  WHERE r.file_id = e.file_id
                    AND r.seq_from <= ?2 AND (r.seq_to IS NULL OR r.seq_to > ?2)
                    AND r.parent_id IS e.parent_id AND r.name = e.name
                    AND r.deleted = e.deleted
                    AND (r.version_id IS e.current_version_id
                         OR (SELECT content_hash FROM versions WHERE version_id = r.version_id)
                          = (SELECT content_hash FROM versions
                              WHERE version_id = e.current_version_id))))
             OR EXISTS (
             -- Lo que estaba dentro y ahora está en otra parte.
             SELECT 1 FROM dentro d
              JOIN entry_revs r ON r.parent_id = d.id
              JOIN entries e ON e.file_id = r.file_id
              WHERE r.seq_from <= ?2 AND (r.seq_to IS NULL OR r.seq_to > ?2)
                AND r.deleted = 0 AND e.parent_id IS NOT r.parent_id)",
        params![&id[..], seq],
        |f| f.get(0),
    )
}

/// Lo último visto en el disco de un archivo: tamaño y fecha.
///
/// # Errors
///
/// Los de SQLite.
pub fn visto(conn: &Connection, id: &[u8; 16]) -> rusqlite::Result<Option<(u64, i64)>> {
    Ok(conn
        .query_row(
            "SELECT size, mtime_ns FROM disk_state WHERE file_id = ?1",
            params![&id[..]],
            |f| Ok((f.get::<_, i64>(0)?, f.get::<_, i64>(1)?)),
        )
        .optional()?
        .map(|(t, m)| (u64::try_from(t).unwrap_or(0), m)))
}
