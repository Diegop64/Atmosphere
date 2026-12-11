//! Esquema v1.3 (migración 3 de `device.sqlite`, set A de la fase 1): la clave de
//! administración se crea al emparejar (D-71), así que `identity.admin_public_key` admite
//! `NULL`. Ver `docs/MODELO-DATOS.md`, sección 4.5.

#![allow(clippy::unwrap_used)]

use atmosphere_core::db::rusqlite::{params, Connection};
use atmosphere_core::db::{self, migrate, schema_version, DbKind};

fn base_v2() -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    db::configure(&conn).unwrap();
    migrate(&mut conn, &DbKind::Device.migrations()[..2]).unwrap();
    assert_eq!(schema_version(&conn).unwrap(), 2);
    conn
}

fn publica(n: u8) -> Vec<u8> {
    let mut v = vec![n; 65];
    v[0] = 0x04;
    v
}

/// Una `device.sqlite` de la v2 con su identidad pasa a la v3 sin perderla.
#[test]
fn una_device_v2_con_identidad_migra_a_la_v3_sin_perderla() {
    let mut conn = base_v2();
    conn.execute(
        "INSERT INTO identity (id, device_id, public_key, admin_public_key, key_storage, name, created_at)
         VALUES (1, ?1, ?2, ?3, 'hardware', 'PC del salón', 1234)",
        params![vec![7u8; 32], publica(7), vec![9u8; 270]],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO settings (key, value) VALUES ('asistente_paso', 'modo')",
        [],
    )
    .unwrap();

    assert_eq!(migrate(&mut conn, DbKind::Device.migrations()).unwrap(), 3);
    assert_eq!(schema_version(&conn).unwrap(), 3);

    let (id, nombre, admin, almacen, modo, creada): (
        Vec<u8>,
        String,
        Vec<u8>,
        String,
        String,
        i64,
    ) = conn
        .query_row(
            "SELECT device_id, name, admin_public_key, key_storage, mode, created_at FROM identity",
            [],
            |r| {
                Ok((
                    r.get(0)?,
                    r.get(1)?,
                    r.get(2)?,
                    r.get(3)?,
                    r.get(4)?,
                    r.get(5)?,
                ))
            },
        )
        .unwrap();
    assert_eq!(id, vec![7u8; 32]);
    assert_eq!(nombre, "PC del salón");
    assert_eq!(admin, vec![9u8; 270]);
    assert_eq!(
        (almacen.as_str(), modo.as_str(), creada),
        ("hardware", "p2p", 1234)
    );
    let paso: String = conn
        .query_row(
            "SELECT value FROM settings WHERE key = 'asistente_paso'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(paso, "modo", "los ajustes no se tocan");
    let fk: i64 = conn
        .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fk, 1);
}

/// Una base de la v2 sin identidad (lo normal: nadie la creó en la fase 0) también migra.
#[test]
fn una_device_v2_vacia_migra() {
    let mut conn = base_v2();
    assert_eq!(migrate(&mut conn, DbKind::Device.migrations()).unwrap(), 3);
    let n: i64 = conn
        .query_row("SELECT count(*) FROM identity", [], |r| r.get(0))
        .unwrap();
    assert_eq!(n, 0);
}

/// En la v3 se puede guardar la identidad sin clave de administración (D-71), y el esquema
/// sigue rechazando lo que no cuadra.
#[test]
fn la_v3_admite_identidad_sin_clave_de_administracion_y_rechaza_lo_que_no_cuadra() {
    let conn = db::open_in_memory(DbKind::Device).unwrap();
    let insertar = |id: Vec<u8>, publica: Vec<u8>, nombre: &str, almacen: &str| {
        conn.execute(
            "INSERT OR REPLACE INTO identity (id, device_id, public_key, admin_public_key, key_storage, name, created_at)
             VALUES (1, ?1, ?2, NULL, ?3, ?4, 0)",
            params![id, publica, almacen, nombre],
        )
    };
    insertar(vec![1u8; 32], publica(1), "PC", "sistema").unwrap();
    // ID que no es un SHA-256, clave que no es de 65 bytes, nombre vacío o demasiado largo,
    // almacén desconocido.
    assert!(insertar(vec![1u8; 31], publica(1), "PC", "hardware").is_err());
    assert!(insertar(vec![1u8; 32], vec![4u8; 33], "PC", "hardware").is_err());
    assert!(insertar(vec![1u8; 32], publica(1), "", "hardware").is_err());
    assert!(insertar(vec![1u8; 32], publica(1), &"x".repeat(65), "hardware").is_err());
    assert!(insertar(vec![1u8; 32], publica(1), &"ñ".repeat(64), "hardware").is_ok());
    assert!(insertar(vec![1u8; 32], publica(1), "PC", "nube").is_err());
    // Una sola fila.
    assert!(conn
        .execute(
            "INSERT INTO identity (id, device_id, public_key, key_storage, name, created_at)
             VALUES (2, ?1, ?2, 'hardware', 'otro', 0)",
            params![vec![2u8; 32], publica(2)],
        )
        .is_err());
}
