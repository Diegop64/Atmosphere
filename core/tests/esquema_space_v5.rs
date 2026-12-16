//! Esquema v1.7 (migración 5 de `space.sqlite`, set G de la fase 1): ráfagas de guardados
//! (`D-80`). Ver `docs/MODELO-DATOS.md`, sección 3.8.

#![allow(clippy::unwrap_used)]

use atmosphere_core::db::rusqlite::{params, Connection};
use atmosphere_core::db::{self, migrate, schema_version, DbKind};

/// Una base de la v4 con reglas pasa a la v5: la carpeta, con 5; las reglas, sin umbral
/// propio (usan el de la carpeta).
#[test]
fn una_space_v4_migra_a_la_v5() {
    let mut conn = Connection::open_in_memory().unwrap();
    db::configure(&conn).unwrap();
    migrate(&mut conn, &DbKind::Space.migrations()[..4]).unwrap();
    conn.execute(
        "INSERT INTO rules (position, pattern, policy, source) VALUES (0, '*.log', 'excluir', 'usuario')",
        [],
    )
    .unwrap();
    assert_eq!(schema_version(&conn).unwrap(), 4);
    assert_eq!(
        migrate(&mut conn, &DbKind::Space.migrations()[..5]).unwrap(),
        5
    );
    let (umbral, regla): (Option<i64>, Option<i64>) = conn
        .query_row(
            "SELECT (SELECT dflt_value FROM pragma_table_info('space') WHERE name = 'burst_threshold'),
                    burst_threshold FROM rules WHERE pattern = '*.log'",
            [],
            |f| Ok((f.get::<_, Option<String>>(0)?.and_then(|x| x.parse().ok()), f.get(1)?)),
        )
        .unwrap();
    assert_eq!((umbral, regla), (Some(5), None));
}

/// Los umbrales nunca son negativos; 0 (nunca agrupar) sí vale.
#[test]
fn los_umbrales_no_admiten_negativos() {
    let conn = db::open_in_memory(DbKind::Space).unwrap();
    for n in [0i64, 3] {
        conn.execute(
            "INSERT INTO rules (position, pattern, policy, source, burst_threshold)
             VALUES (?1, ?2, 'versionar', 'usuario', ?1)",
            params![n, format!("p{n}")],
        )
        .unwrap();
    }
    assert!(conn
        .execute(
            "INSERT INTO rules (position, pattern, policy, source, burst_threshold)
             VALUES (9, 'malo', 'versionar', 'usuario', -1)",
            [],
        )
        .is_err());
    let def: String = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE name = 'space'",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert!(def.contains("burst_threshold >= 0"), "{def}");
}
