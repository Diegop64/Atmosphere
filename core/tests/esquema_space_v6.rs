//! Esquema v1.8 (migración 6 de `space.sqlite`, set H de la fase 1): «Ahorrar espacio»,
//! avisos de archivo grande y marca del diario USN (`D-80`, `D-81`). Ver
//! `docs/MODELO-DATOS.md`, sección 3.9.

#![allow(clippy::unwrap_used)]

use atmosphere_core::db::rusqlite::{params, Connection};
use atmosphere_core::db::{self, migrate, schema_version, DbKind};

fn h(n: u8) -> Vec<u8> {
    let mut v = vec![0u8; 16];
    v[15] = n;
    v
}

/// Una base de la v5 con su espacio pasa a la v6: «Ahorrar espacio» apagado (aunque la v1
/// dejara `autosave_window_s` en 600, que queda como la longitud de la ventana), avisos de
/// archivo grande encendidos, ningún archivo avisado y sin marca del diario.
#[test]
fn una_space_v5_migra_a_la_v6() {
    let mut conn = Connection::open_in_memory().unwrap();
    db::configure(&conn).unwrap();
    migrate(&mut conn, &DbKind::Space.migrations()[..5]).unwrap();
    conn.execute(
        "INSERT INTO space (id, space_id, name, host_device_id, epoch, seq, root_file_id,
                            root_volume_id, root_path_last, created_at, chunk_min, chunk_avg,
                            chunk_max, chunk_large_avg, pack_size, zstd_level)
         VALUES (1, ?1, 'Pruebas', ?2, ?1, 0, ?1, 'v', 'F:\\Pruebas', 0, 4096, 16384, 65536,
                 65536, 134217728, 3)",
        params![h(1), vec![7u8; 32]],
    )
    .unwrap();
    assert_eq!(schema_version(&conn).unwrap(), 5);
    assert_eq!(migrate(&mut conn, DbKind::Space.migrations()).unwrap(), 6);
    let fila: (i64, i64, i64, Option<i64>, Option<i64>) = conn
        .query_row(
            "SELECT autosave, autosave_window_s, large_notices, usn_journal_id, usn_next FROM space",
            [],
            |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?, f.get(4)?)),
        )
        .unwrap();
    assert_eq!(fila, (0, 600, 1, None, None));
    let avisados: i64 = conn
        .query_row("SELECT count(*) FROM large_notified", [], |f| f.get(0))
        .unwrap();
    assert_eq!(avisados, 0);
}

/// Los interruptores solo admiten 0 y 1, y un aviso necesita su entrada.
#[test]
fn interruptores_y_avisos_validados() {
    let conn = db::open_in_memory(DbKind::Space).unwrap();
    let def: String = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE name = 'space'",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert!(def.contains("autosave IN (0, 1)"), "{def}");
    assert!(def.contains("large_notices IN (0, 1)"), "{def}");
    let r = conn.execute(
        "INSERT INTO large_notified (file_id, size, notified_at) VALUES (?1, 1, 0)",
        params![h(9)],
    );
    assert!(r.is_err(), "sin la entrada, la clave foránea lo impide");
}
