//! Esquema v1.4 (migración 3 de `space.sqlite`, set D de la fase 1): entradas ignoradas
//! por una regla (`D-54`). Ver `docs/MODELO-DATOS.md`, sección 3.6.

#![allow(clippy::unwrap_used)]

use atmosphere_core::db::rusqlite::{params, Connection};
use atmosphere_core::db::{self, migrate, schema_version, DbKind};

fn base_v2() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    db::configure(&conn).unwrap();
    migrate(&mut conn, &DbKind::Space.migrations()[..2]).unwrap();
    assert_eq!(schema_version(&conn).unwrap(), 2);
    conn
}

/// Una `space.sqlite` de la v2 con entradas pasa a la v3 sin perderlas: todas quedan sin
/// ignorar.
#[test]
fn una_space_v2_migra_a_la_v3_sin_perder_entradas() {
    let mut conn = base_v2();
    conn.execute(
        "INSERT INTO entries (file_id, parent_id, name, name_key, kind, created_seq, changed_seq)
         VALUES (?1, NULL, 'raiz', 'raiz', 'carpeta', 1, 1)",
        params![vec![1u8; 16]],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO entries (file_id, parent_id, name, name_key, kind, created_seq, changed_seq)
         VALUES (?1, ?2, 'node_modules', 'node_modules', 'carpeta', 1, 1)",
        params![vec![2u8; 16], vec![1u8; 16]],
    )
    .unwrap();
    assert_eq!(migrate(&mut conn, DbKind::Space.migrations()).unwrap(), 7);
    let (n, ignoradas): (i64, i64) = conn
        .query_row("SELECT count(*), sum(excluded) FROM entries", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!((n, ignoradas), (2, 0));
}

/// `excluded` solo admite 0 y 1, y la consulta de las ignoradas de una carpeta usa índice.
#[test]
fn excluded_es_0_o_1_y_tiene_indice() {
    let conn = db::open_in_memory(DbKind::Space).unwrap();
    conn.execute(
        "INSERT INTO entries (file_id, parent_id, name, name_key, kind, created_seq, changed_seq)
         VALUES (?1, NULL, 'raiz', 'raiz', 'carpeta', 1, 1)",
        params![vec![1u8; 16]],
    )
    .unwrap();
    let mal = conn.execute(
        "INSERT INTO entries (file_id, parent_id, name, name_key, kind, created_seq, changed_seq,
                              excluded)
         VALUES (?1, ?2, 'x', 'x', 'carpeta', 1, 1, 2)",
        params![vec![2u8; 16], vec![1u8; 16]],
    );
    assert!(mal.is_err());
    let plan: String = conn
        .query_row(
            "EXPLAIN QUERY PLAN SELECT file_id FROM entries WHERE parent_id = ?1 AND excluded = 1",
            params![vec![1u8; 16]],
            |r| r.get(3),
        )
        .unwrap();
    assert!(plan.contains("entries_excluded"), "{plan}");
}
