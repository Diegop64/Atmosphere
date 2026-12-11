//! Esquema v1.2 (migración 2, set I de la fase 0): lo que cambia respecto a la v1 y que la
//! migración conserva los datos. Ver `docs/MODELO-DATOS.md`, secciones 3.5, 4.4 y 5, y P-9 de
//! `docs/PROTOCOLO.md`.

// Los fallos de preparación de una prueba deben detenerla: aquí `unwrap` es lo correcto.
#![allow(clippy::unwrap_used)]

use atmosphere_core::db::rusqlite::{params, Connection};
use atmosphere_core::db::{self, migrate, schema_version, DbError, DbKind, Migration};

fn id(n: u8) -> Vec<u8> {
    let mut v = vec![0u8; 16];
    v[15] = n;
    v
}

fn h(n: u8) -> Vec<u8> {
    vec![n; 32]
}

fn count(conn: &Connection, sql: &str) -> i64 {
    conn.query_row(sql, [], |r| r.get(0)).unwrap()
}

fn rejected(conn: &Connection, sql: &str) {
    assert!(
        conn.execute_batch(sql).is_err(),
        "debería rechazarse: {sql}"
    );
}

/// Base en la versión 1, con las claves foráneas activadas, como la dejaba la v1.
fn base_v1(kind: DbKind) -> Connection {
    let mut conn = Connection::open_in_memory().unwrap();
    db::configure(&conn).unwrap();
    migrate(&mut conn, &kind.migrations()[..1]).unwrap();
    assert_eq!(schema_version(&conn).unwrap(), 1);
    conn
}

fn foreign_keys_ok(conn: &Connection) {
    let n = conn
        .prepare("PRAGMA foreign_key_check")
        .unwrap()
        .query_map([], |r| r.get::<_, String>(0))
        .unwrap()
        .count();
    assert_eq!(n, 0, "quedan filas sin su referencia");
}

fn peer(conn: &Connection, n: u8) {
    conn.execute(
        "INSERT INTO peers (device_id, public_key, alias, pair_secret_ref, paired_at,
                            admin_signed_bytes, admin_signature)
         VALUES (?1, x'00', ?2, 'ref', 0, x'00', x'00')",
        params![h(n), format!("equipo {n}")],
    )
    .unwrap();
}

// ── Migración de una base con datos ─────────────────────────────────────────

/// Una `device.sqlite` de la v1 con datos en todas las tablas que se rehacen pasa a la v2
/// sin perder filas, con el anfitrión rellenado (D-65) y los justificantes con su tipo nuevo.
#[test]
fn una_device_v1_con_datos_migra_a_la_v2_sin_perder_nada() {
    let mut conn = base_v1(DbKind::Device);
    peer(&conn, 1);
    peer(&conn, 2);
    conn.execute_batch(&format!(
        "INSERT INTO hosted_spaces (space_id, name, volume_id, root_path_last, epoch, added_at)
           VALUES (x'{s1}', 'Proyectos', 'vol', 'F:\\Proyectos', x'{e}', 0);
         INSERT INTO members (space_id, device_id, permissions, added_at, admin_signed_bytes, admin_signature)
           VALUES (x'{s1}', x'{p2}', 3, 0, x'00', x'00');
         INSERT INTO remote_spaces (space_id, host_device_id, name, epoch, permissions, joined_at)
           VALUES (x'{s2}', x'{p1}', 'Fotos', x'{e}', 3, 0);
         INSERT INTO witness (space_id, epoch, seq, log_head, catalog_hash, signed_bytes, signature, seen_at)
           VALUES (x'{s2}', x'{e}', 7, x'{p1}', x'{p1}', x'00', x'00', 0);
         INSERT INTO outbox (op_id, space_id, author_counter, epoch, type, file_id, created_at, updated_at)
           VALUES (x'{o1}', x'{s2}', 1, x'{e}', 'create', x'{f}', 0, 0);
         INSERT INTO outbox (op_id, space_id, author_counter, epoch, type, file_id, depends_on, created_at, updated_at)
           VALUES (x'{o2}', x'{s2}', 2, x'{e}', 'put_version', x'{f}', x'{o1}', 0, 0);
         INSERT INTO sent (op_id, space_id, file_id, path_at_send, applied_seq, epoch, sent_at)
           VALUES (x'{o3}', x'{s2}', x'{f}', 'a.txt', 5, x'{e}', 0);
         INSERT INTO blobs (content_hash, size, last_used_at) VALUES (x'{p1}', 10, 0);
         INSERT INTO blob_roles (content_hash, role, space_id, file_id) VALUES (x'{p1}', 'cache', x'{s2}', x'{f}');
         INSERT INTO revocations (revoked_device_id, by_device_id, signed_bytes, signature, received_at)
           VALUES (x'{p3}', x'{p1}', x'00', x'00', 1234);
         INSERT INTO receipts (peer_id, kind, signed_bytes, signature, received_at)
           VALUES (x'{p1}', 'aplicada', x'00', x'00', 0), (x'{p1}', 'servido', x'00', x'00', 0);",
        s1 = hex(&id(1)),
        s2 = hex(&id(2)),
        e = hex(&id(9)),
        f = hex(&id(20)),
        o1 = hex(&id(31)),
        o2 = hex(&id(32)),
        o3 = hex(&id(33)),
        p1 = hex(&h(1)),
        p2 = hex(&h(2)),
        p3 = hex(&h(3)),
    ))
    .unwrap();

    // Solo hasta la 2: la 3 (set A de la fase 1) se prueba en esquema_v3.rs.
    assert_eq!(
        migrate(&mut conn, &DbKind::Device.migrations()[..2]).unwrap(),
        2
    );
    assert_eq!(schema_version(&conn).unwrap(), 2);
    let fk: i64 = conn
        .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fk, 1, "las claves foráneas vuelven a estar activadas");
    foreign_keys_ok(&conn);

    for (tabla, filas) in [
        ("members", 1),
        ("remote_spaces", 1),
        ("witness", 1),
        ("outbox", 2),
        ("sent", 1),
        ("blob_roles", 1),
        ("revocations", 1),
        ("receipts", 2),
    ] {
        assert_eq!(
            count(&conn, &format!("SELECT count(*) FROM {tabla}")),
            filas,
            "{tabla}"
        );
    }
    for tabla in ["remote_spaces", "witness", "outbox", "sent", "blob_roles"] {
        let bien = count(
            &conn,
            &format!(
                "SELECT count(*) FROM {tabla} WHERE host_device_id = x'{}'",
                hex(&h(1))
            ),
        );
        let total = count(&conn, &format!("SELECT count(*) FROM {tabla}"));
        assert_eq!(bien, total, "{tabla}: anfitrión rellenado");
    }
    assert_eq!(
        count(
            &conn,
            "SELECT count(*) FROM outbox WHERE depends_on IS NOT NULL"
        ),
        1,
        "la dependencia entre propuestas se conserva"
    );
    assert_eq!(
        count(
            &conn,
            "SELECT count(*) FROM receipts WHERE kind IN ('resultado','descargado')"
        ),
        2,
        "'aplicada' pasa a 'resultado' y 'servido' a 'descargado'"
    );
    assert_eq!(
        count(
            &conn,
            "SELECT count(*) FROM revocations WHERE length(aviso_id) = 16 AND emitido = 1234 AND motivo = 3"
        ),
        1
    );
    assert_eq!(
        count(
            &conn,
            "SELECT count(*) FROM remote_spaces WHERE state = 'activo' AND last_notice = 0"
        ),
        1,
        "una carpeta que ya se usaba sigue activa: no hay que volver a aceptarla"
    );
    let ok: String = conn
        .query_row("PRAGMA integrity_check", [], |r| r.get(0))
        .unwrap();
    assert_eq!(ok, "ok");
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Una `space.sqlite` y una réplica de la v1 pasan a la v2 con sus columnas nuevas vacías.
#[test]
fn una_space_y_una_replica_v1_migran_a_la_v2() {
    let mut conn = base_v1(DbKind::Space);
    conn.execute_batch(&format!(
        "INSERT INTO devices (device_no, device_id) VALUES (1, x'{p1}');
         INSERT INTO space (id, space_id, name, host_device_id, epoch, root_file_id,
                            root_volume_id, root_path_last, created_at)
           VALUES (1, x'{s}', 'Proyectos', x'{p1}', x'{e}', x'{r}', 'vol', 'F:\\P', 0);
         INSERT INTO member_state (device_no, acked_seq) VALUES (1, 4);
         INSERT INTO receipts (device_no, kind, signed_bytes, signature, received_at)
           VALUES (1, 'sincronizado', x'00', x'00', 0);",
        p1 = hex(&h(1)),
        s = hex(&id(1)),
        e = hex(&id(9)),
        r = hex(&id(0)),
    ))
    .unwrap();
    migrate(&mut conn, DbKind::Space.migrations()).unwrap();
    foreign_keys_ok(&conn);
    assert_eq!(
        count(
            &conn,
            "SELECT count(*) FROM space WHERE chunk_min IS NULL AND catalog_lthash IS NULL"
        ),
        1,
        "los parámetros los copia la app de parametros.txt; la huella se calcula al abrir"
    );
    assert_eq!(
        count(
            &conn,
            "SELECT count(*) FROM member_state WHERE acked_seq = 4 AND next_notice_no = 1"
        ),
        1
    );
    assert_eq!(count(&conn, "SELECT count(*) FROM receipts"), 1);

    let mut rep = base_v1(DbKind::Replica);
    rep.execute(
        "INSERT INTO meta (id, space_id, epoch, seq) VALUES (1, ?1, ?2, 3)",
        params![id(1), id(9)],
    )
    .unwrap();
    migrate(&mut rep, DbKind::Replica.migrations()).unwrap();
    assert_eq!(
        count(
            &rep,
            "SELECT count(*) FROM meta WHERE seq = 3 AND host_device_id IS NULL"
        ),
        1
    );
}

/// Si una migración deja filas sin su referencia, se deshace entera y las claves foráneas
/// vuelven a quedar activadas.
#[test]
fn una_migracion_que_rompe_una_clave_foranea_se_deshace() {
    let mut conn = base_v1(DbKind::Device);
    let v1 = DbKind::Device.migrations()[0];
    let rota = Migration {
        version: 2,
        sql: "CREATE TABLE extra (a INTEGER);
              INSERT INTO members (space_id, device_id, permissions, added_at, admin_signed_bytes, admin_signature)
                VALUES (x'00000000000000000000000000000001', x'0101', 3, 0, x'00', x'00');",
    };
    let err = migrate(&mut conn, &[v1, rota]).unwrap_err();
    assert!(
        matches!(err, DbError::ForeignKeys { version: 2, ref table } if table == "members"),
        "{err}"
    );
    assert_eq!(schema_version(&conn).unwrap(), 1, "la versión no avanza");
    assert_eq!(
        count(
            &conn,
            "SELECT count(*) FROM sqlite_master WHERE name = 'extra'"
        ),
        0,
        "lo creado por la migración se deshace"
    );
    let fk: i64 = conn
        .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fk, 1);
}

// ── Reglas nuevas ───────────────────────────────────────────────────────────

/// D-65: dos equipos pueden anunciar el mismo `space_id`; son dos carpetas distintas, y lo que
/// cuelga de una (bandeja, testigo) no se confunde con la otra.
#[test]
fn d65_dos_anfitriones_pueden_usar_el_mismo_space_id() {
    let conn = db::open_in_memory(DbKind::Device).unwrap();
    peer(&conn, 1);
    peer(&conn, 2);
    for p in [1, 2] {
        conn.execute(
            "INSERT INTO remote_spaces (host_device_id, space_id, name, epoch, permissions, joined_at)
             VALUES (?1, ?2, 'Proyectos', ?3, 3, 0)",
            params![h(p), id(7), id(9)],
        )
        .unwrap();
    }
    assert_eq!(
        count(
            &conn,
            "SELECT count(*) FROM remote_spaces WHERE state = 'ofrecida'"
        ),
        2,
        "nada se usa hasta que el usuario la acepta"
    );
    let outbox = |host: u8, op: u8| {
        conn.execute(
            "INSERT INTO outbox (op_id, host_device_id, space_id, author_counter, epoch, type, file_id,
                                 created_at, updated_at)
             VALUES (?1, ?2, ?3, 1, ?4, 'create', ?5, 0, 0)",
            params![id(op), h(host), id(7), id(9), id(20)],
        )
    };
    outbox(1, 31).unwrap();
    outbox(2, 32).unwrap();
    assert!(
        outbox(3, 33).is_err(),
        "una carpeta de un equipo desconocido no existe"
    );
}

/// P-19: todo permiso exige `ver`; `auditar` exige `leer`. D-66: revisión de cambios 0 o 1.
#[test]
fn p19_los_permisos_cumplen_sus_implicaciones() {
    let conn = db::open_in_memory(DbKind::Device).unwrap();
    peer(&conn, 1);
    conn.execute(
        "INSERT INTO hosted_spaces (space_id, name, volume_id, root_path_last, epoch, added_at)
         VALUES (?1, 'P', 'vol', 'F:\\P', ?2, 0)",
        params![id(1), id(9)],
    )
    .unwrap();
    let member = |perm: i64, review: i64| {
        conn.execute(
            "INSERT OR REPLACE INTO members (space_id, device_id, permissions, review_changes, added_at,
                                             admin_signed_bytes, admin_signature)
             VALUES (?1, ?2, ?3, ?4, 0, x'00', x'00')",
            params![id(1), h(1), perm, review],
        )
    };
    for bien in [0, 1, 3, 7, 15, 63, 67, 127] {
        member(bien, 0).unwrap_or_else(|e| panic!("{bien}: {e}"));
    }
    for mal in [2, 4, 6, 65, 128] {
        assert!(member(mal, 0).is_err(), "{mal} no cumple las implicaciones");
    }
    member(7, 1).unwrap();
    assert!(member(7, 2).is_err());
}

/// P-8, RP-24: los avisos de revocación son únicos por `aviso_id`, no por pareja.
#[test]
fn p8_un_aviso_de_revocacion_es_unico_por_su_identificador() {
    let conn = db::open_in_memory(DbKind::Device).unwrap();
    let aviso = |aviso: u8, motivo: i64| {
        conn.execute(
            "INSERT INTO revocations (aviso_id, revoked_device_id, by_device_id, motivo, emitido,
                                      signed_bytes, signature, received_at)
             VALUES (?1, ?2, ?3, ?4, 0, x'00', x'00', 0)",
            params![id(aviso), h(3), h(1), motivo],
        )
    };
    aviso(1, 1).unwrap();
    aviso(2, 4).unwrap(); // anulación del anterior, mismo emisor y revocado
    assert!(aviso(2, 1).is_err(), "aviso_id repetido");
    assert!(aviso(3, 5).is_err(), "motivo fuera de la lista");
}

/// Punto 4 del set I: los parámetros del almacén van todos juntos, son coherentes y no cambian
/// una vez puestos (SEC-31).
#[test]
fn los_parametros_del_almacen_no_cambian_despues_de_crearlo() {
    let conn = db::open_in_memory(DbKind::Space).unwrap();
    conn.execute(
        "INSERT INTO devices (device_no, device_id) VALUES (1, ?1)",
        params![h(1)],
    )
    .unwrap();
    let alta = |params_sql: &str| {
        conn.execute_batch(&format!(
            "DELETE FROM space;
             INSERT INTO space (id, space_id, name, host_device_id, epoch, root_file_id, root_volume_id,
                                root_path_last, created_at {cols})
             VALUES (1, x'{s}', 'P', x'{p}', x'{e}', x'{r}', 'vol', 'F:\\P', 0 {vals});",
            cols = if params_sql.is_empty() {
                ""
            } else {
                ", chunk_min, chunk_avg, chunk_max, chunk_large_avg, pack_size, zstd_level"
            },
            vals = params_sql,
            s = hex(&id(1)),
            p = hex(&h(1)),
            e = hex(&id(9)),
            r = hex(&id(0)),
        ))
    };
    // Al crear: los seis juntos y coherentes.
    alta(", 4096, 16384, 65536, 1048576, 134217728, 3").unwrap();
    rejected(&conn, "UPDATE space SET chunk_max = 262144");
    rejected(&conn, "UPDATE space SET zstd_level = 1");
    rejected(&conn, "UPDATE space SET chunk_min = NULL");
    conn.execute_batch("UPDATE space SET name = 'Otra'")
        .unwrap();
    assert!(
        alta(", 65536, 16384, 4096, 1048576, 134217728, 3").is_err(),
        "mínimo > máximo"
    );
    assert!(
        alta(", 4096, 16384, 65536, NULL, 134217728, 3").is_err(),
        "incompletos"
    );
    assert!(
        alta(", 4096, 16384, 65536, 1048576, 134217728, 30").is_err(),
        "zstd fuera de rango"
    );
    // Una base migrada desde la v1: vacíos, se ponen una vez y ya no cambian.
    alta("").unwrap();
    conn.execute_batch(
        "UPDATE space SET chunk_min = 16384, chunk_avg = 65536, chunk_max = 262144,
                          chunk_large_avg = 1048576, pack_size = 134217728, zstd_level = 3",
    )
    .unwrap();
    rejected(&conn, "UPDATE space SET chunk_avg = 16384");
}

/// D-66 y P-9: la revisión de cambios tiene su motivo de espera, los avisos se guardan por
/// miembro y número, y los justificantes usan los cuatro tipos comunes.
#[test]
fn d66_y_p9_revision_avisos_y_justificantes() {
    let conn = db::open_in_memory(DbKind::Space).unwrap();
    conn.execute(
        "INSERT INTO devices (device_no, device_id) VALUES (1, ?1)",
        params![h(1)],
    )
    .unwrap();
    let espera = |motivo: &str| {
        conn.execute(
            "INSERT OR REPLACE INTO approvals (device_no, op_id, signed_bytes, signature, reason,
                                               received_at, expires_at)
             VALUES (1, ?1, x'00', x'00', ?2, 0, 1)",
            params![id(1), motivo],
        )
    };
    for bien in ["protegido", "freno", "revision"] {
        espera(bien).unwrap();
    }
    assert!(espera("otro").is_err());

    let aviso = |n: i64, tipo: i64| {
        conn.execute(
            "INSERT INTO notices (device_no, aviso_no, tipo, created_at) VALUES (1, ?1, ?2, 0)",
            params![n, tipo],
        )
    };
    aviso(1, 3).unwrap();
    assert!(
        aviso(1, 4).is_err(),
        "aviso_no repetido para el mismo miembro"
    );
    assert!(aviso(2, 8).is_err(), "tipo fuera de la lista");

    let recibo = |tipo: &str| {
        conn.execute(
            "INSERT INTO receipts (device_no, kind, signed_bytes, signature, received_at)
             VALUES (1, ?1, x'00', x'00', 0)",
            params![tipo],
        )
    };
    for bien in ["resultado", "sincronizado", "descargado", "exportado"] {
        recibo(bien).unwrap();
    }
    assert!(recibo("servido").is_err());

    let dev = db::open_in_memory(DbKind::Device).unwrap();
    for bien in ["resultado", "sincronizado", "descargado", "exportado"] {
        dev.execute(
            "INSERT INTO receipts (peer_id, kind, signed_bytes, signature, received_at)
             VALUES (x'01', ?1, x'00', x'00', 0)",
            params![bien],
        )
        .unwrap();
    }
    assert!(dev
        .execute(
            "INSERT INTO receipts (peer_id, kind, signed_bytes, signature, received_at)
             VALUES (x'01', 'aplicada', x'00', x'00', 0)",
            [],
        )
        .is_err());
}
