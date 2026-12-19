//! Esquema v2.0 (migración 7 de `space.sqlite`, set J de la fase 1): la clave de nombre pasa
//! a la de PROTOCOLO P-14 y los nombres que no valen en todos los sistemas quedan marcados
//! (`D-84`, HU-1.24). Ver `docs/MODELO-DATOS.md`, sección 3.10.

#![allow(clippy::unwrap_used)]

use atmosphere_core::db::rusqlite::{params, Connection};
use atmosphere_core::db::{self, migrate, schema_version, DbKind};
use atmosphere_core::nombres;

fn h(n: u8) -> Vec<u8> {
    let mut v = vec![0u8; 16];
    v[15] = n;
    v
}

fn entrada(conn: &Connection, id: u8, padre: Option<u8>, nombre: &str, clave: &str, borrada: bool) {
    conn.execute(
        "INSERT INTO entries (file_id, parent_id, name, name_key, kind, created_seq, changed_seq,
                              deleted)
         VALUES (?1, ?2, ?3, ?4, 'carpeta', 1, 1, ?5)",
        params![h(id), padre.map(h), nombre, clave, borrada],
    )
    .unwrap();
}

/// Una base de la v6, con claves en minúsculas como las dejaba la v6 (y el sufijo de los
/// repetidos del set B), pasa a la v7: claves de P-14, nombres no portables marcados con su
/// motivo y solo locales, y de cada choque nuevo se queda el más antiguo.
#[test]
fn una_space_v6_migra_a_la_v7() {
    let mut conn = Connection::open_in_memory().unwrap();
    db::configure(&conn).unwrap();
    migrate(&mut conn, &DbKind::Space.migrations()[..6]).unwrap();
    assert_eq!(schema_version(&conn).unwrap(), 6);
    println!("[1/3] Base v6 con 9 entradas: raíz «CON», Straße/STRASSE, Café NFC/NFD, …");
    entrada(&conn, 1, None, "CON", "con", false); // la raíz no se mira
    entrada(&conn, 2, Some(1), "Straße", "straße", false);
    entrada(&conn, 3, Some(1), "STRASSE", "strasse", false);
    entrada(&conn, 4, Some(1), "Caf\u{e9}", "caf\u{e9}", false);
    entrada(&conn, 5, Some(1), "Cafe\u{301}", "cafe\u{301}", false);
    entrada(&conn, 6, Some(1), "informe.", "informe.", false);
    entrada(&conn, 7, Some(1), "Notas", "notas", false);
    entrada(&conn, 8, Some(1), "NOTAS", "notas\u{1}08", false); // repetido del set B
    entrada(&conn, 9, Some(1), "strasse", "strasse", true); // borrada: no choca
    conn.execute(
        "UPDATE entries SET shareable = 0 WHERE file_id = ?1",
        params![h(8)],
    )
    .unwrap();

    println!("[2/3] Migración a la v7");
    assert_eq!(migrate(&mut conn, DbKind::Space.migrations()).unwrap(), 7);
    let mut st = conn
        .prepare("SELECT name, name_key, name_problem, shareable FROM entries ORDER BY file_id")
        .unwrap();
    let filas: Vec<(String, String, Option<String>, bool)> = st
        .query_map([], |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let esperado = [
        ("CON", "con", None, true),
        ("Straße", "strasse", None, true),
        ("STRASSE", "strasse", Some("choque"), false),
        ("Caf\u{e9}", "caf\u{e9}", None, true),
        ("Cafe\u{301}", "caf\u{e9}", Some("choque"), false),
        ("informe.", "informe.", Some("final"), false),
        ("Notas", "notas", None, true),
        ("NOTAS", "notas", Some("choque"), false),
        ("strasse", "strasse", None, true),
    ];
    for (f, e) in filas.iter().zip(esperado) {
        println!("      {:<10} → clave {:<9} problema {:?}", f.0, f.1, f.2);
        assert_eq!(
            (f.0.as_str(), f.1.as_str(), f.2.as_deref(), f.3),
            e,
            "{}",
            f.0
        );
        assert_eq!(f.1, nombres::clave(&f.0));
    }
    assert_eq!(filas.len(), esperado.len());

    println!("[3/3] El índice INV-11 sigue valiendo entre los compartibles");
    let r = conn.execute(
        "INSERT INTO entries (file_id, parent_id, name, name_key, kind, created_seq, changed_seq)
         VALUES (?1, ?2, 'NOTAS 2', 'notas', 'carpeta', 1, 1)",
        params![h(10), h(1)],
    );
    assert!(r.is_err(), "otra «notas» compartible en la misma carpeta");
    conn.execute(
        "INSERT INTO entries (file_id, parent_id, name, name_key, kind, created_seq, changed_seq,
                              shareable, name_problem)
         VALUES (?1, ?2, 'nOtAs', 'notas', 'carpeta', 1, 1, 0, 'choque')",
        params![h(11), h(1)],
    )
    .unwrap();
    let r = conn.execute(
        "UPDATE entries SET name_problem = 'raro' WHERE file_id = ?1",
        params![h(11)],
    );
    assert!(r.is_err(), "solo motivos conocidos");
}

/// Las funciones de la migración son las de `nombres`.
#[test]
fn funciones_registradas() {
    let conn = db::open_in_memory(DbKind::Space).unwrap();
    let (k, p, q): (String, Option<String>, Option<String>) = conn
        .query_row(
            "SELECT atm_clave('ẞtraße'), atm_problema_nombre('a:b'), atm_problema_nombre('ok')",
            [],
            |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)),
        )
        .unwrap();
    assert_eq!(
        (k.as_str(), p.as_deref(), q),
        ("sstrasse", Some("caracter"), None)
    );
}
