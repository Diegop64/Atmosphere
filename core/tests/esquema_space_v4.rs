//! Esquema v1.6 (migración 4 de `space.sqlite`, set F de la fase 1): cuántas versiones de
//! cada documento se conservan (`D-59`). Ver `docs/MODELO-DATOS.md`, sección 3.7.

#![allow(clippy::unwrap_used)]

use atmosphere_core::db::rusqlite::Connection;
use atmosphere_core::db::{self, migrate, schema_version, DbKind};

/// Una base de la v3 pasa a la v4 con el límite de 10 y sin tocar lo demás.
#[test]
fn una_space_v3_migra_a_la_v4_con_10() {
    let mut conn = Connection::open_in_memory().unwrap();
    db::configure(&conn).unwrap();
    migrate(&mut conn, &DbKind::Space.migrations()[..3]).unwrap();
    assert_eq!(schema_version(&conn).unwrap(), 3);
    assert_eq!(
        migrate(&mut conn, &DbKind::Space.migrations()[..4]).unwrap(),
        4
    );
    let col: i64 = conn
        .query_row(
            "SELECT count(*) FROM pragma_table_info('space') WHERE name = 'binary_versions_kept'
                AND dflt_value = '10' AND \"notnull\" = 1",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(col, 1);
}

/// La restricción (0 = sin límite; nunca negativo) está en el esquema; que se aplique con una
/// fila de verdad lo prueba `core/tests/historial.rs`.
#[test]
fn binary_versions_kept_no_admite_negativos() {
    let conn = db::open_in_memory(DbKind::Space).unwrap();
    let def: String = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE name = 'space'",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert!(def.contains("binary_versions_kept >= 0"), "{def}");
}

/// Leer no migra: `open_lectura` abre una v3 tal cual (y no puede escribir), y una base más
/// nueva que el programa se rechaza.
#[test]
fn abrir_para_leer_no_migra() {
    let dir = atmosphere_core::pruebas::CarpetaDePrueba::nueva("leer-sin-migrar").unwrap();
    let ruta = dir.ruta().join("space.sqlite");
    {
        let mut conn = Connection::open(&ruta).unwrap();
        db::configure(&conn).unwrap();
        migrate(&mut conn, &DbKind::Space.migrations()[..3]).unwrap();
    }
    let l = db::open_lectura(&ruta, DbKind::Space).unwrap();
    assert_eq!(schema_version(&l).unwrap(), 3, "sigue en la v3");
    assert!(
        l.execute("UPDATE space SET name = 'x'", []).is_err(),
        "en modo lectura no se escribe"
    );
    drop(l);
    Connection::open(&ruta)
        .unwrap()
        .pragma_update(None, "user_version", 99)
        .unwrap();
    assert!(matches!(
        db::open_lectura(&ruta, DbKind::Space),
        Err(db::DbError::TooNew { found: 99, .. })
    ));
}
