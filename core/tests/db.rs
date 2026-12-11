//! Pruebas de la tarea TT-0.12: las tres bases se crean desde `docs/esquema/*.sql`,
//! el esquema impone sus reglas, las migraciones conservan los datos y las consultas
//! de referencia de `docs/MODELO-DATOS.md` (sección 6) usan índice.

// Los fallos de preparación de una prueba deben detenerla: aquí `unwrap` es lo correcto.
#![allow(clippy::unwrap_used)]

use atmosphere_core::db::{self, migrate, schema_version, DbError, DbKind, Migration};
use rusqlite::{params, Connection};

// ── Utilidades ──────────────────────────────────────────────────────────────

/// Identificador de 16 bytes distinto para cada `n`.
fn id(n: u8) -> Vec<u8> {
    let mut v = vec![0u8; 16];
    v[15] = n;
    v
}

/// Valor de 32 bytes (huella o identificador de equipo) distinto para cada `n`.
fn h(n: u8) -> Vec<u8> {
    vec![n; 32]
}

fn table_count(conn: &Connection) -> i64 {
    conn.query_row(
        "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'",
        [],
        |r| r.get(0),
    )
    .unwrap()
}

/// Crea una carpeta compartida con su raíz (id 0) y un equipo (número 1).
fn space() -> Connection {
    let conn = db::open_in_memory(DbKind::Space).unwrap();
    conn.execute(
        "INSERT INTO devices (device_no, device_id) VALUES (1, ?1)",
        params![h(1)],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO space (id, space_id, name, host_device_id, epoch, root_file_id,
                            root_volume_id, root_path_last, created_at)
         VALUES (1, ?1, 'Proyectos', ?2, ?3, ?4, 'vol', 'F:\\Proyectos', 0)",
        params![id(200), h(1), id(201), id(0)],
    )
    .unwrap();
    add_folder(&conn, 0, None, "", 0);
    conn
}

fn add_folder(conn: &Connection, file: u8, parent: Option<u8>, name: &str, seq: i64) {
    conn.execute(
        "INSERT INTO entries (file_id, parent_id, name, name_key, kind, created_seq, changed_seq)
         VALUES (?1, ?2, ?3, ?4, 'carpeta', ?5, ?5)",
        params![id(file), parent.map(id), name, name.to_lowercase(), seq],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, version_id, deleted)
         VALUES (?1, ?2, ?3, ?4, NULL, 0)",
        params![id(file), seq, parent.map(id), name],
    )
    .unwrap();
}

/// Añade un archivo con su primera versión, en una sola transacción. Devuelve el
/// identificador de la versión.
fn add_file(conn: &mut Connection, file: u8, parent: u8, name: &str, seq: i64) -> i64 {
    let tx = conn.transaction().unwrap();
    tx.execute(
        "INSERT INTO versions (file_id, version_no, content_hash, size, category, storage, seq,
                               author_device_no, origin, created_at)
         VALUES (?1, 1, ?2, 10, 'texto', 'chunks', ?3, 1, 'disco', 0)",
        params![id(file), h(file), seq],
    )
    .unwrap();
    let version = tx.last_insert_rowid();
    tx.execute(
        "INSERT INTO entries (file_id, parent_id, name, name_key, kind, current_version_id,
                              created_seq, changed_seq)
         VALUES (?1, ?2, ?3, ?4, 'archivo', ?5, ?6, ?6)",
        params![
            id(file),
            id(parent),
            name,
            name.to_lowercase(),
            version,
            seq
        ],
    )
    .unwrap();
    tx.execute(
        "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, version_id, deleted)
         VALUES (?1, ?2, ?3, ?4, ?5, 0)",
        params![id(file), seq, id(parent), name, version],
    )
    .unwrap();
    tx.commit().unwrap();
    version
}

fn add_log(conn: &Connection) {
    conn.execute(
        "INSERT INTO log (ts, device_no, action, result, prev_hash, entry_hash)
         VALUES (0, 1, 'crear', 'ok', ?1, ?2)",
        params![h(7), h(8)],
    )
    .unwrap();
}

/// Comprueba que SQLite rechaza la sentencia.
fn rejected(conn: &Connection, sql: &str) {
    assert!(
        conn.execute_batch(sql).is_err(),
        "debería rechazarse: {sql}"
    );
}

// ── Creación ────────────────────────────────────────────────────────────────

#[test]
fn crea_las_tres_bases_desde_el_esquema() {
    for (kind, tables, version) in [
        (DbKind::Space, 21, 2),
        (DbKind::Device, 20, 3),
        (DbKind::Replica, 2, 2),
    ] {
        let conn = db::open_in_memory(kind).unwrap();
        assert_eq!(table_count(&conn), tables, "{kind:?}");
        assert_eq!(schema_version(&conn).unwrap(), version, "{kind:?}");
        assert_eq!(kind.latest_version(), version, "{kind:?}");
        let ok: String = conn
            .query_row("PRAGMA integrity_check", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ok, "ok", "{kind:?}");
    }
}

#[test]
fn en_disco_usa_wal_y_reabrir_no_cambia_nada() {
    let dir = atmosphere_core::pruebas::CarpetaDePrueba::nueva("db-wal").unwrap();
    let path = dir.ruta().join("space.sqlite");
    {
        let conn = db::open(&path, DbKind::Space).unwrap();
        let mode: String = conn
            .query_row("PRAGMA journal_mode", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode, "wal");
        let fk: i64 = conn
            .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);
        conn.execute(
            "INSERT INTO devices (device_no, device_id) VALUES (1, ?1)",
            params![h(1)],
        )
        .unwrap();
    }
    let conn = db::open(&path, DbKind::Space).unwrap();
    assert_eq!(schema_version(&conn).unwrap(), 2);
    assert_eq!(table_count(&conn), 21);
    let devices: i64 = conn
        .query_row("SELECT count(*) FROM devices", [], |r| r.get(0))
        .unwrap();
    assert_eq!(devices, 1, "los datos siguen ahí al reabrir");
}

// ── Reglas que impone el esquema ────────────────────────────────────────────

#[test]
fn no_admite_dos_nombres_iguales_en_una_carpeta() {
    let mut conn = space();
    add_file(&mut conn, 1, 0, "Informe.md", 1);
    // Mismo nombre salvo mayúsculas, misma carpeta: rechazado (INV-11).
    let dup = conn.execute(
        "INSERT INTO entries (file_id, parent_id, name, name_key, kind, current_version_id,
                              created_seq, changed_seq)
         VALUES (?1, ?2, 'INFORME.md', 'informe.md', 'archivo', 1, 2, 2)",
        params![id(2), id(0)],
    );
    assert!(dup.is_err());
    // En otra carpeta sí cabe.
    add_folder(&conn, 3, Some(0), "Docs", 2);
    add_file(&mut conn, 4, 3, "Informe.md", 3);
    // Y si el primero está en la papelera, su nombre queda libre.
    conn.execute(
        "UPDATE entries SET deleted = 1 WHERE file_id = ?1",
        params![id(1)],
    )
    .unwrap();
    add_file(&mut conn, 5, 0, "informe.md", 4);
}

#[test]
fn una_carpeta_no_tiene_version_y_un_archivo_siempre_tiene() {
    let conn = space();
    let carpeta_con_version = conn.execute(
        "INSERT INTO entries (file_id, parent_id, name, name_key, kind, current_version_id,
                              created_seq, changed_seq)
         VALUES (?1, ?2, 'x', 'x', 'carpeta', 1, 1, 1)",
        params![id(1), id(0)],
    );
    assert!(carpeta_con_version.is_err());
    let archivo_sin_version = conn.execute(
        "INSERT INTO entries (file_id, parent_id, name, name_key, kind, created_seq, changed_seq)
         VALUES (?1, ?2, 'y', 'y', 'archivo', 1, 1)",
        params![id(2), id(0)],
    );
    assert!(archivo_sin_version.is_err());
}

#[test]
fn una_version_sin_su_entrada_no_se_puede_confirmar() {
    let mut conn = space();
    let tx = conn.transaction().unwrap();
    tx.execute(
        "INSERT INTO versions (file_id, version_no, content_hash, size, category, storage, seq,
                               author_device_no, origin, created_at)
         VALUES (?1, 1, ?2, 10, 'texto', 'chunks', 1, 1, 'disco', 0)",
        params![id(9), h(9)],
    )
    .unwrap(); // dentro de la transacción se admite: la entrada puede llegar después
    assert!(
        tx.commit().is_err(),
        "al confirmar, la versión huérfana se rechaza"
    );
}

#[test]
fn el_registro_las_versiones_y_la_historia_son_de_solo_anadir() {
    let mut conn = space();
    add_file(&mut conn, 1, 0, "a.txt", 1);
    add_log(&conn);

    rejected(&conn, "UPDATE log SET action = 'otra'");
    rejected(&conn, "DELETE FROM log");
    rejected(&conn, "DELETE FROM versions");
    rejected(&conn, "UPDATE versions SET seq = 99");
    rejected(&conn, "DELETE FROM entry_revs");
    rejected(&conn, "UPDATE entry_revs SET name = 'otro'");

    // Lo único permitido en la historia: cerrar la fila vigente.
    conn.execute_batch("UPDATE entry_revs SET seq_to = 5 WHERE seq_to IS NULL")
        .unwrap();
    // Una fila ya cerrada no se vuelve a tocar.
    rejected(&conn, "UPDATE entry_revs SET seq_to = 6");

    let log: i64 = conn
        .query_row("SELECT count(*) FROM log", [], |r| r.get(0))
        .unwrap();
    assert_eq!(log, 1);
}

#[test]
fn los_valores_de_lista_cerrada_se_comprueban() {
    let conn = space();
    rejected(&conn, "UPDATE space SET state = 'inventado'");
    rejected(&conn, "INSERT INTO rules (position, pattern, policy, source) VALUES (1, 'a', 'borrar', 'usuario')");
    conn.execute_batch(
        "INSERT INTO rules (position, pattern, policy, source) VALUES (1, 'node_modules/', 'excluir', 'plantilla')",
    )
    .unwrap();
}

// ── Migraciones ─────────────────────────────────────────────────────────────

const V2_DE_PRUEBA: &str = "ALTER TABLE rules ADD COLUMN note TEXT;
                            CREATE TABLE prueba (a INTEGER PRIMARY KEY);";

#[test]
fn una_migracion_conserva_los_datos() {
    let v1 = DbKind::Space.migrations()[0];
    let mut conn = Connection::open_in_memory().unwrap();
    db::configure(&conn).unwrap();
    assert_eq!(migrate(&mut conn, &[v1]).unwrap(), 1);
    conn.execute_batch(
        "INSERT INTO rules (position, pattern, policy, source) VALUES (1, '*.tmp', 'excluir', 'fija')",
    )
    .unwrap();

    let v2 = Migration {
        version: 2,
        sql: V2_DE_PRUEBA,
    };
    assert_eq!(migrate(&mut conn, &[v1, v2]).unwrap(), 2);
    assert_eq!(schema_version(&conn).unwrap(), 2);

    let (pattern, note): (String, Option<String>) = conn
        .query_row("SELECT pattern, note FROM rules", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(pattern, "*.tmp", "la fila anterior sigue ahí");
    assert_eq!(note, None, "la columna nueva existe");

    // Volver a migrar no hace nada.
    assert_eq!(migrate(&mut conn, &[v1, v2]).unwrap(), 2);
    assert_eq!(table_count(&conn), 21);
}

#[test]
fn una_migracion_que_falla_no_deja_nada_a_medias() {
    let v1 = DbKind::Space.migrations()[0];
    let mut conn = Connection::open_in_memory().unwrap();
    db::configure(&conn).unwrap();
    migrate(&mut conn, &[v1]).unwrap();

    let rota = Migration {
        version: 2,
        sql: "CREATE TABLE a_medias (a INTEGER); ESTO NO ES SQL;",
    };
    assert!(migrate(&mut conn, &[v1, rota]).is_err());
    assert_eq!(schema_version(&conn).unwrap(), 1, "la versión no avanza");
    assert_eq!(
        table_count(&conn),
        20,
        "la tabla creada antes del fallo se deshace"
    );
}

#[test]
fn una_base_mas_nueva_que_el_programa_no_se_toca() {
    let mut conn = db::open_in_memory(DbKind::Device).unwrap();
    conn.pragma_update(None, "user_version", 99).unwrap();
    let err = migrate(&mut conn, DbKind::Device.migrations()).unwrap_err();
    assert!(
        matches!(
            err,
            DbError::TooNew {
                found: 99,
                supported: 3
            }
        ),
        "{err}"
    );
    assert_eq!(table_count(&conn), 20);
}

// ── Consultas de referencia (MODELO-DATOS, sección 6) ───────────────────────

/// Plan de ejecución de una consulta, una línea por paso.
fn plan(conn: &Connection, sql: &str) -> Vec<String> {
    let mut stmt = conn.prepare(&format!("EXPLAIN QUERY PLAN {sql}")).unwrap();
    let rows = stmt.query_map([], |r| r.get::<_, String>(3)).unwrap();
    rows.map(Result::unwrap).collect()
}

/// Comprueba que la consulta localiza sus filas por índice.
///
/// SQLite marca con `SEARCH` los pasos que van directos a las filas y con `SCAN` los que
/// recorren una tabla o un índice de principio a fin. Un `SCAN` solo se admite sobre el
/// índice parcial indicado en `full_scan_of`, que por construcción contiene únicamente
/// las filas buscadas.
fn uses_index(conn: &Connection, name: &str, sql: &str, full_scan_of: Option<&str>) {
    let steps = plan(conn, sql);
    assert!(
        steps
            .iter()
            .any(|s| s.starts_with("SEARCH") || s.starts_with("SCAN")),
        "{steps:?}"
    );
    for step in steps.iter().filter(|s| s.starts_with("SCAN")) {
        let allowed = full_scan_of.is_some_and(|index| step.ends_with(&format!("INDEX {index}")));
        assert!(allowed, "«{name}» recorre una tabla entera: {steps:?}");
    }
}

#[test]
fn las_consultas_de_referencia_usan_indice() {
    let conn = space();
    let folder = "x'00000000000000000000000000000000'";
    let hash = "x'0101010101010101010101010101010101010101010101010101010101010101'";

    uses_index(
        &conn,
        "listar una carpeta",
        &format!(
            "SELECT file_id, name, kind, current_version_id FROM entries
             WHERE parent_id = {folder} AND deleted = 0 ORDER BY kind DESC, name_key"
        ),
        None,
    );
    uses_index(
        &conn,
        "cambios desde la revisión N",
        "SELECT * FROM entries WHERE changed_seq > 5 AND shareable = 1
         ORDER BY changed_seq LIMIT 1000",
        None,
    );
    uses_index(
        &conn,
        "carpeta en la revisión N",
        &format!(
            "SELECT file_id, name, version_id FROM entry_revs
             WHERE parent_id = {folder} AND seq_from <= 5
               AND (seq_to IS NULL OR seq_to > 5) AND deleted = 0"
        ),
        None,
    );
    uses_index(
        &conn,
        "qué cambió entre dos revisiones",
        "SELECT file_id, seq_from, parent_id, name, version_id, deleted FROM entry_revs
         WHERE seq_from > 5 AND seq_from <= 9 ORDER BY seq_from",
        None,
    );
    uses_index(
        &conn,
        "historial de un archivo",
        &format!(
            "SELECT version_no, size, storage, origin FROM versions
             WHERE file_id = {folder} ORDER BY version_no DESC"
        ),
        None,
    );
    uses_index(
        &conn,
        "papelera",
        "SELECT file_id, name, parent_id, changed_seq FROM entries
         WHERE deleted = 1 ORDER BY changed_seq DESC",
        Some("entries_trash"),
    );
    uses_index(
        &conn,
        "contenido ya existente",
        &format!(
            "SELECT e.file_id, e.name FROM versions v
             JOIN entries e ON e.file_id = v.file_id AND e.current_version_id = v.version_id
             WHERE v.content_hash = {hash} AND e.deleted = 0"
        ),
        None,
    );
}

#[test]
fn el_viaje_en_el_tiempo_devuelve_cada_revision() {
    let mut conn = space();
    add_folder(&conn, 1, Some(0), "Docs", 1);
    let v1 = add_file(&mut conn, 2, 1, "informe.md", 2);
    // Revisión 3: renombrado.
    conn.execute(
        "UPDATE entry_revs SET seq_to = 3 WHERE file_id = ?1 AND seq_to IS NULL",
        params![id(2)],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, version_id, deleted)
         VALUES (?1, 3, ?2, 'informe-final.md', ?3, 0)",
        params![id(2), id(1), v1],
    )
    .unwrap();

    let name_at = |seq: i64| -> Option<String> {
        conn.query_row(
            "SELECT name FROM entry_revs
             WHERE parent_id = ?1 AND seq_from <= ?2 AND (seq_to IS NULL OR seq_to > ?2)
               AND deleted = 0",
            params![id(1), seq],
            |r| r.get(0),
        )
        .ok()
    };
    assert_eq!(name_at(1), None, "en la revisión 1 la carpeta estaba vacía");
    assert_eq!(name_at(2).as_deref(), Some("informe.md"));
    assert_eq!(name_at(3).as_deref(), Some("informe-final.md"));
}
