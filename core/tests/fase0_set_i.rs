//! Batería del set I de la fase 0 (TT-0.11): medidas del catálogo y del almacén que
//! convierten en medidas tres estimaciones de la tabla de límites (`FASES-DESARROLLO.md`).
//!
//! | Prueba | Objetivo de la tabla |
//! |---|---|
//! | `tt011_viaje_en_el_tiempo` | Listar una carpeta de 1 000 hijos en cualquier revisión < 200 ms (100 000 entradas y 500 000 cambios en la fase 1); `space.sqlite` ≤ 1,6 GB con 1 M de entradas; verificar el registro de 1 M de entradas < 30 s |
//! | `tt011_diecinueve_versiones_de_40_mb` | 19 versiones de un archivo de 40 MB con cambios de pocas líneas < 5 MB (DUD-03) |
//! | `tt011_indexacion_de_una_carpeta` | Fase A: 100 000 archivos navegables < 60 s; fase B: 50 000 archivos / 20 GB < 10 min (ESC-09). Solo si `ATM_SET_I_INDEXAR` apunta a una carpeta |
//!
//! ```text
//! cargo test --release -p atmosphere-core --test fase0_set_i -- --ignored --nocapture --test-threads=1
//! .\pruebas -Modo Completas -Fase 0 -Set i
//! ```
//!
//! Variables: `ATM_SET_I_ENTRADAS` (100 000) y `ATM_SET_I_CAMBIOS` (500 000) para el viaje
//! en el tiempo; `ATM_SET_I_INDEXAR=<carpeta>` para la indexación (se lee, no se toca).
//! Cada prueba deja su tabla en `target\tt011-<prueba>.md` (en la raíz del proyecto).

// Los fallos de preparación de una prueba deben detenerla: aquí `unwrap` es lo correcto.
#![allow(clippy::unwrap_used)]

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use atmosphere_core::almacen::{self, Almacen, Parametros};
use atmosphere_core::db::rusqlite::{params, Connection};
use atmosphere_core::db::{self, DbKind};
use atmosphere_core::pruebas::CarpetaDePrueba;

// ── Utilidades ──────────────────────────────────────────────────────────────────

struct Azar(u64);

impl Azar {
    fn sig(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn hasta(&mut self, n: u64) -> u64 {
        self.sig() % n.max(1)
    }
}

fn var(nombre: &str, defecto: u64) -> u64 {
    std::env::var(nombre)
        .ok()
        .and_then(|v| v.replace(['_', '.'], "").parse().ok())
        .unwrap_or(defecto)
}

fn percentil(v: &[Duration], p: f64) -> Duration {
    if v.is_empty() {
        return Duration::ZERO;
    }
    let mut v = v.to_vec();
    v.sort();
    let i = ((v.len() - 1) as f64 * p).round() as usize;
    v[i.min(v.len() - 1)]
}

fn ms(d: Duration) -> String {
    format!("{:.1} ms", d.as_secs_f64() * 1000.0)
}

fn mb(b: u64) -> String {
    format!("{:.1} MB", b as f64 / 1_048_576.0)
}

fn cumple(ok: bool) -> &'static str {
    if ok {
        "cumple"
    } else {
        "NO CUMPLE"
    }
}

fn guardar_informe(nombre: &str, texto: &str) {
    println!("{texto}");
    // `<proyecto>\target`, como las baterías anteriores (carpeta_del_proyecto es atm-pruebas).
    let destino = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("target");
    if fs::create_dir_all(&destino).is_ok() {
        let _ = fs::write(destino.join(format!("tt011-{nombre}.md")), texto);
    }
}

fn id(n: u64) -> Vec<u8> {
    let mut v = vec![0u8; 16];
    v[8..].copy_from_slice(&n.to_be_bytes());
    v
}

fn tam_base(ruta: &Path) -> u64 {
    let wal = ruta.with_extension("sqlite-wal");
    fs::metadata(ruta).map(|m| m.len()).unwrap_or(0)
        + fs::metadata(wal).map(|m| m.len()).unwrap_or(0)
}

// ── Viaje en el tiempo, tamaño de la base y verificación del registro ─────────────

/// Escribe una entrada del registro encadenada por hash, como el escritor (ARQ 9.5).
struct Registro {
    cabeza: [u8; 32],
}

impl Registro {
    fn cuerpo(prev: &[u8], ts: i64, accion: &str, file: &[u8], seq: i64) -> Vec<u8> {
        let mut b = Vec::with_capacity(96);
        b.extend_from_slice(prev);
        b.extend_from_slice(&ts.to_be_bytes());
        b.extend_from_slice(accion.as_bytes());
        b.extend_from_slice(file);
        b.extend_from_slice(&seq.to_be_bytes());
        b
    }

    fn escribir(&mut self, conn: &Connection, accion: &str, file: &[u8], seq: i64) {
        let ts = seq;
        let h = almacen::huella_de_bytes(&Self::cuerpo(&self.cabeza, ts, accion, file, seq));
        conn.prepare_cached(
            "INSERT INTO log (ts, device_no, action, file_id, result, seq, prev_hash, entry_hash)
             VALUES (?1, 1, ?2, ?3, 'ok', ?4, ?5, ?6)",
        )
        .unwrap()
        .execute(params![
            ts,
            accion,
            file,
            seq,
            self.cabeza.to_vec(),
            h.to_vec()
        ])
        .unwrap();
        self.cabeza = h;
    }
}

/// Versión con su contenido: fila de `contents` y dos bloques en `chunks`, como un
/// archivo de texto de unos 20 KB con bloques de 16 KB.
fn version(tx: &Connection, file: &[u8], numero: i64, seq: i64) -> i64 {
    let h = almacen::huella_de_bytes(&seq.to_be_bytes()).to_vec();
    tx.prepare_cached(
        "INSERT INTO versions (file_id, version_no, content_hash, size, category, storage,
                               seq, author_device_no, origin, created_at)
         VALUES (?1, ?2, ?3, 20000, 'texto', 'chunks', ?4, 1, 'disco', ?4)",
    )
    .unwrap()
    .execute(params![file, numero, h, seq])
    .unwrap();
    let v = tx.last_insert_rowid();
    let mut manifiesto = Vec::with_capacity(72);
    for b in 0..2u8 {
        let mut bloque = h.clone();
        bloque[0] ^= b + 1;
        tx.prepare_cached(
            "INSERT INTO chunks (chunk_hash, pack_id, offset, stored_len, raw_len)
             VALUES (?1, 1, ?2, 4000, 10000)",
        )
        .unwrap()
        .execute(params![bloque, seq * 2 + i64::from(b)])
        .unwrap();
        manifiesto.extend_from_slice(&bloque);
        manifiesto.extend_from_slice(&10_000u32.to_be_bytes());
    }
    tx.prepare_cached(
        "INSERT INTO contents (content_hash, size, storage, chunk_count, manifest, stored_at)
         VALUES (?1, 20000, 'chunks', 2, ?2, ?3)",
    )
    .unwrap()
    .execute(params![h, manifiesto, seq])
    .unwrap();
    v
}

/// Carpeta compartida con `entradas` archivos en carpetas de 1 000 y `cambios` cambios
/// (70 % modificaciones con versión nueva, 30 % renombrados), con su historia de
/// entradas, sus contenidos y su registro. Devuelve el último `seq` y el tamaño de la
/// base antes de los cambios.
fn poblar(conn: &mut Connection, ruta: &Path, entradas: u64, cambios: u64) -> (i64, u64) {
    conn.execute(
        "INSERT INTO devices (device_no, device_id) VALUES (1, ?1)",
        params![vec![1u8; 32]],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO space (id, space_id, name, host_device_id, epoch, root_file_id,
                            root_volume_id, root_path_last, created_at)
         VALUES (1, ?1, 'Viaje', ?2, ?3, ?4, 'vol', 'viaje', 0)",
        params![vec![7u8; 16], vec![1u8; 32], vec![9u8; 16], id(0)],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO packs (pack_id, size, created_at) VALUES (1, 0, 0)",
        [],
    )
    .unwrap();
    let mut reg = Registro { cabeza: [0; 32] };
    let mut seq = 0i64;
    let carpetas = entradas.div_ceil(1000);
    let tx = conn.transaction().unwrap();
    tx.execute(
        "INSERT INTO entries (file_id, parent_id, name, name_key, kind, created_seq, changed_seq)
         VALUES (?1, NULL, '', '', 'carpeta', 0, 0)",
        params![id(0)],
    )
    .unwrap();
    for c in 1..=carpetas {
        seq += 1;
        let nombre = format!("carpeta{c:04}");
        tx.execute(
            "INSERT INTO entries (file_id, parent_id, name, name_key, kind, created_seq, changed_seq)
             VALUES (?1, ?2, ?3, ?3, 'carpeta', ?4, ?4)",
            params![id(c), id(0), nombre, seq],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, version_id, deleted)
             VALUES (?1, ?2, ?3, ?4, NULL, 0)",
            params![id(c), seq, id(0), nombre],
        )
        .unwrap();
        reg.escribir(&tx, "crear_carpeta", &id(c), seq);
    }
    tx.commit().unwrap();

    // Archivos: identificador 1_000_000 + k, en la carpeta 1 + k / 1000.
    let archivo = |k: u64| id(1_000_000 + k);
    let carpeta_de = |k: u64| id(1 + k / 1000);
    let mut version_no = vec![1i64; usize::try_from(entradas).unwrap()];
    let mut nombre_no = vec![0u32; usize::try_from(entradas).unwrap()];
    let mut version_actual = vec![0i64; usize::try_from(entradas).unwrap()];
    for bloque in (0..entradas).collect::<Vec<_>>().chunks(5000) {
        let tx = conn.transaction().unwrap();
        for &k in bloque {
            seq += 1;
            let nombre = format!("archivo{k:07}.txt");
            let v = version(&tx, &archivo(k), 1, seq);
            version_actual[usize::try_from(k).unwrap()] = v;
            tx.prepare_cached(
                "INSERT INTO entries (file_id, parent_id, name, name_key, kind, current_version_id,
                                      created_seq, changed_seq)
                 VALUES (?1, ?2, ?3, ?3, 'archivo', ?4, ?5, ?5)",
            )
            .unwrap()
            .execute(params![archivo(k), carpeta_de(k), nombre, v, seq])
            .unwrap();
            tx.prepare_cached(
                "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, version_id, deleted)
                 VALUES (?1, ?2, ?3, ?4, ?5, 0)",
            )
            .unwrap()
            .execute(params![archivo(k), seq, carpeta_de(k), nombre, v])
            .unwrap();
            reg.escribir(&tx, "crear", &archivo(k), seq);
        }
        tx.commit().unwrap();
    }

    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
        .unwrap();
    let tam_inicial = tam_base(ruta);
    let mut azar = Azar(0xA77A);
    let mut hechos = 0;
    while hechos < cambios {
        let tx = conn.transaction().unwrap();
        for _ in 0..5000.min(cambios - hechos) {
            hechos += 1;
            seq += 1;
            let k = azar.hasta(entradas);
            let i = usize::try_from(k).unwrap();
            let renombrar = azar.hasta(10) < 3;
            if renombrar {
                nombre_no[i] += 1;
            } else {
                version_no[i] += 1;
                version_actual[i] = version(&tx, &archivo(k), version_no[i], seq);
            }
            let nombre = if nombre_no[i] == 0 {
                format!("archivo{k:07}.txt")
            } else {
                format!("archivo{k:07}-r{}.txt", nombre_no[i])
            };
            tx.prepare_cached(
                "UPDATE entries SET name = ?1, name_key = ?1, current_version_id = ?2, changed_seq = ?3
                 WHERE file_id = ?4",
            )
            .unwrap()
            .execute(params![nombre, version_actual[i], seq, archivo(k)])
            .unwrap();
            tx.prepare_cached(
                "UPDATE entry_revs SET seq_to = ?1 WHERE file_id = ?2 AND seq_to IS NULL",
            )
            .unwrap()
            .execute(params![seq, archivo(k)])
            .unwrap();
            tx.prepare_cached(
                "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, version_id, deleted)
                 VALUES (?1, ?2, ?3, ?4, ?5, 0)",
            )
            .unwrap()
            .execute(params![
                archivo(k),
                seq,
                carpeta_de(k),
                nombre,
                version_actual[i]
            ])
            .unwrap();
            reg.escribir(
                &tx,
                if renombrar { "renombrar" } else { "modificar" },
                &archivo(k),
                seq,
            );
        }
        tx.commit().unwrap();
    }
    conn.execute("UPDATE space SET seq = ?1", params![seq])
        .unwrap();
    (seq, tam_inicial)
}

/// TT-0.11: viaje en el tiempo, tamaño de `space.sqlite` y verificación del registro.
#[test]
#[ignore = "prueba larga del set I"]
fn tt011_viaje_en_el_tiempo() {
    let entradas = var("ATM_SET_I_ENTRADAS", 100_000);
    let cambios = var("ATM_SET_I_CAMBIOS", 500_000);
    let d = CarpetaDePrueba::nueva("set-i-viaje").unwrap();
    let ruta = d.join("space.sqlite");
    let mut conn = db::open(&ruta, DbKind::Space).unwrap();

    let t = Instant::now();
    let (ultimo, tam_inicial) = poblar(&mut conn, &ruta, entradas, cambios);
    let t_poblar = t.elapsed();
    conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE)")
        .unwrap();
    let tam = tam_base(&ruta);

    // Listar una carpeta de 1 000 hijos en revisiones al azar (MODELO-DATOS 6).
    let carpetas = entradas.div_ceil(1000);
    let mut azar = Azar(0xBEEF);
    let mut tiempos = Vec::new();
    let mut hijos_vistos = 0usize;
    let mut consulta = conn
        .prepare(
            "SELECT file_id, name, version_id FROM entry_revs
             WHERE parent_id = ?1 AND seq_from <= ?2 AND (seq_to IS NULL OR seq_to > ?2)
               AND deleted = 0",
        )
        .unwrap();
    for _ in 0..200 {
        let c = 1 + azar.hasta(carpetas);
        let n = i64::try_from(azar.hasta(u64::try_from(ultimo).unwrap())).unwrap() + 1;
        let t = Instant::now();
        let filas = consulta
            .query_map(params![id(c), n], |r| r.get::<_, Vec<u8>>(0))
            .unwrap()
            .count();
        tiempos.push(t.elapsed());
        hijos_vistos = hijos_vistos.max(filas);
    }
    drop(consulta);

    // Qué cambió entre dos revisiones (MODELO-DATOS 6: sin índice sobre seq_from).
    let entre = |desde: i64, hasta: i64| -> (Duration, usize) {
        let t = Instant::now();
        let n = conn
            .prepare(
                "SELECT file_id, seq_from, parent_id, name, version_id, deleted FROM entry_revs
                 WHERE seq_from > ?1 AND seq_from <= ?2 ORDER BY seq_from",
            )
            .unwrap()
            .query_map(params![desde, hasta], |r| r.get::<_, i64>(1))
            .unwrap()
            .count();
        (t.elapsed(), n)
    };
    let (t_mil, n_mil) = entre(ultimo / 2, ultimo / 2 + 1000);
    let (t_cien_mil, n_cien_mil) = entre(ultimo / 2, ultimo / 2 + 100_000);
    let plan_entre: String = conn
        .prepare(
            "EXPLAIN QUERY PLAN SELECT file_id FROM entry_revs
             WHERE seq_from > 1 AND seq_from <= 2 ORDER BY seq_from",
        )
        .unwrap()
        .query_map([], |r| r.get::<_, String>(3))
        .unwrap()
        .map(Result::unwrap)
        .collect::<Vec<_>>()
        .join("; ");

    // Verificar el registro entero: rehacer la cadena de huellas.
    let t = Instant::now();
    let mut prev = [0u8; 32];
    let mut filas_log = 0u64;
    let mut rotas = 0u64;
    {
        let mut st = conn
            .prepare("SELECT ts, action, file_id, seq, prev_hash, entry_hash FROM log ORDER BY id")
            .unwrap();
        let mut filas = st.query([]).unwrap();
        while let Some(r) = filas.next().unwrap() {
            let ts: i64 = r.get(0).unwrap();
            let accion: String = r.get(1).unwrap();
            let file: Vec<u8> = r.get(2).unwrap();
            let seq: i64 = r.get(3).unwrap();
            let p: Vec<u8> = r.get(4).unwrap();
            let h: Vec<u8> = r.get(5).unwrap();
            let esperado =
                almacen::huella_de_bytes(&Registro::cuerpo(&prev, ts, &accion, &file, seq));
            if p != prev || h != esperado {
                rotas += 1;
            }
            prev = esperado;
            filas_log += 1;
        }
    }
    let t_verificar = t.elapsed();

    let filas_revs: i64 = conn
        .query_row("SELECT count(*) FROM entry_revs", [], |r| r.get(0))
        .unwrap();
    let filas_versions: i64 = conn
        .query_row("SELECT count(*) FROM versions", [], |r| r.get(0))
        .unwrap();
    let por_entrada = tam_inicial as f64 / entradas as f64;
    let por_cambio = tam.saturating_sub(tam_inicial) as f64 / cambios.max(1) as f64;
    // ESC-12 suponía 1,5 versiones por entrada: 1 M de entradas y 0,5 M de cambios.
    let esc12 = 1e6 * por_entrada + 0.5e6 * por_cambio;
    let limite = 1e6 * por_entrada + 5e6 * por_cambio;
    let p95 = percentil(&tiempos, 0.95);
    let por_millon_log = t_verificar.as_secs_f64() * 1_000_000.0 / filas_log.max(1) as f64;

    let mut s = String::new();
    let _ = writeln!(s, "# TT-0.11 — Viaje en el tiempo y tamaño del catálogo\n");
    let _ = writeln!(
        s,
        "{entradas} entradas en {carpetas} carpetas de 1 000; {cambios} cambios (70 % versión nueva, 30 % renombrado). \
         Filas: {filas_versions} en `versions`, {filas_revs} en `entry_revs`, {filas_log} en `log`. Poblar: {:.0} s.\n",
        t_poblar.as_secs_f64()
    );
    let _ = writeln!(s, "| Medida | Valor | Objetivo |\n|---|---|---|");
    let _ = writeln!(
        s,
        "| **Listar una carpeta de 1 000 hijos en una revisión al azar** | **p95 {}**, mediana {}, máx. {} (200 consultas; hasta {hijos_vistos} hijos) | < 200 ms: {} |",
        ms(p95),
        ms(percentil(&tiempos, 0.5)),
        ms(percentil(&tiempos, 1.0)),
        cumple(p95 < Duration::from_millis(200))
    );
    let _ = writeln!(
        s,
        "| Qué cambió entre dos revisiones | 1 000 revisiones: {} ({n_mil} filas); 100 000: {} ({n_cien_mil} filas). Plan: {plan_entre} | — |",
        ms(t_mil),
        ms(t_cien_mil)
    );
    let _ = writeln!(
        s,
        "| **`space.sqlite`** | **{}** en total: **{por_entrada:.0} bytes por entrada** (con su primera versión, 2 bloques, historia y registro) y **{por_cambio:.0} por cambio**. Con 1 M de entradas y 1,5 versiones cada una (supuesto de ESC-12): **{:.2} GB** | ≤ 1,6 GB: {} |",
        mb(tam),
        esc12 / 1e9,
        cumple(esc12 <= 1.6e9)
    );
    let _ = writeln!(
        s,
        "| `space.sqlite` en el límite soportado (1 M de entradas y 5 M de filas históricas) | {:.2} GB | — |",
        limite / 1e9
    );
    let _ = writeln!(
        s,
        "| **Verificar el registro** (rehacer la cadena de huellas) | **{:.2} s** para {filas_log} entradas: **{:.1} s por millón**; rotas: {rotas} | 1 M < 30 s: {} |",
        t_verificar.as_secs_f64(),
        por_millon_log,
        cumple(por_millon_log < 30.0 && rotas == 0)
    );
    guardar_informe("viaje-en-el-tiempo", &s);
    assert_eq!(rotas, 0, "la cadena del registro no se rehace igual");
    assert_eq!(
        hijos_vistos, 1000,
        "una carpeta debe tener 1 000 hijos en cualquier revisión posterior a su llenado"
    );
}

// ── Almacén: 19 versiones de un archivo de 40 MB ─────────────────────────────────

/// Texto tipo CSV de `n` bytes.
fn csv(n: usize, azar: &mut Azar) -> Vec<String> {
    let mut lineas = Vec::new();
    let mut total = 0;
    let mut k = 0u64;
    while total < n {
        let l = format!(
            "{k},{},{},cliente{:05},{}.{:02},{}\n",
            20_200_000 + azar.hasta(60_000),
            ["Madrid", "Murcia", "Sevilla", "Bilbao", "Valencia"][azar.hasta(5) as usize],
            azar.hasta(100_000),
            azar.hasta(10_000),
            azar.hasta(100),
            ["pagado", "pendiente", "devuelto"][azar.hasta(3) as usize]
        );
        total += l.len();
        lineas.push(l);
        k += 1;
    }
    lineas
}

/// TT-0.11, DUD-03: 19 versiones adicionales de un archivo de 40 MB con cambios de pocas
/// líneas (3 líneas insertadas y 2 cambiadas en sitios al azar), con los bloques fijados
/// (4/16/64 KB) y con los anteriores (16/64/256 KB) para comparar.
#[test]
#[ignore = "prueba larga del set I"]
fn tt011_diecinueve_versiones_de_40_mb() {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "# TT-0.11 — 19 versiones de un archivo de 40 MB (DUD-03)\n"
    );
    let _ = writeln!(
        s,
        "| Bloques (mín. / medio / máx.) | Versión 1 en el almacén | 19 versiones más | Por versión | Objetivo < 5 MB |\n|---|---|---|---|---|"
    );
    let mut crecimientos = Vec::new();
    for medio in [16 * 1024, 64 * 1024] {
        let d = CarpetaDePrueba::nueva(&format!("set-i-40mb-{medio}")).unwrap();
        let mut alm = Almacen::crear(&d.join("almacen"), Parametros::con_medio(medio)).unwrap();
        let mut azar = Azar(0x40);
        let mut lineas = csv(40 * 1024 * 1024, &mut azar);
        let mut huellas = Vec::new();
        let tam = |a: &Almacen| {
            let e = a.estadisticas().unwrap();
            e.bytes_paquetes + e.bytes_indice
        };
        let mut l = alm.lote();
        huellas.push(l.guardar_bytes(lineas.concat().as_bytes()).unwrap().huella);
        l.confirmar().unwrap();
        let v1 = tam(&alm);
        for v in 0..19 {
            for j in 0..3 {
                let at = azar.hasta(lineas.len() as u64) as usize;
                lineas.insert(at, format!("{v},{j},línea nueva insertada a mano\n"));
            }
            for _ in 0..2 {
                let at = azar.hasta(lineas.len() as u64) as usize;
                lineas[at] = format!("{v},corregida,{}\n", azar.sig());
            }
            let mut l = alm.lote();
            huellas.push(l.guardar_bytes(lineas.concat().as_bytes()).unwrap().huella);
            l.confirmar().unwrap();
        }
        let crece = tam(&alm) - v1;
        for h in &huellas {
            assert_eq!(
                alm.huella_reconstruida(h).unwrap(),
                *h,
                "una versión no se reconstruye"
            );
        }
        let _ = writeln!(
            s,
            "| {} / {} / {} KB | {} | **{}** | {} | {} |",
            medio / 4096,
            medio / 1024,
            medio * 4 / 1024,
            mb(v1),
            mb(crece),
            mb(crece / 19),
            cumple(crece < 5 * 1024 * 1024)
        );
        crecimientos.push(crece);
    }
    let _ = writeln!(
        s,
        "\nLas 20 versiones se reconstruyen con su huella en los dos casos."
    );
    guardar_informe("diecinueve-versiones", &s);
}

// ── Indexación de una carpeta real ───────────────────────────────────────────────

fn recorrer(dir: &Path, salida: &mut Vec<(PathBuf, u64)>, carpetas: &mut u64) {
    let Ok(leer) = fs::read_dir(dir) else { return };
    for e in leer.flatten() {
        let Ok(t) = e.file_type() else { continue };
        if t.is_symlink() {
            continue;
        }
        if t.is_dir() {
            *carpetas += 1;
            recorrer(&e.path(), salida, carpetas);
        } else if t.is_file() {
            if let Ok(m) = e.metadata() {
                salida.push((e.path(), m.len()));
            }
        }
    }
}

/// TT-0.11, ESC-09: indexación en dos pasos de una carpeta real (`ATM_SET_I_INDEXAR`), en
/// un solo hilo. Fase A: nombres, tamaños y fechas. Fase B: huella BLAKE3 de cada archivo,
/// leído una vez. Para medir el disco en frío, usad una carpeta que no se haya leído desde
/// que se encendió el equipo.
#[test]
#[ignore = "prueba larga del set I"]
fn tt011_indexacion_de_una_carpeta() {
    let Some(carpeta) = std::env::var_os("ATM_SET_I_INDEXAR").map(PathBuf::from) else {
        println!(
            "tt011_indexacion_de_una_carpeta: SALTADA. Para medirla, ATM_SET_I_INDEXAR=<carpeta> \
             (por ejemplo, una carpeta con 20 GB de documentos y fotos)."
        );
        return;
    };
    let t = Instant::now();
    let mut archivos = Vec::new();
    let mut carpetas = 0;
    recorrer(&carpeta, &mut archivos, &mut carpetas);
    let t_a = t.elapsed();
    let total: u64 = archivos.iter().map(|a| a.1).sum();

    let t = Instant::now();
    let mut grandes = (0u64, Duration::ZERO);
    let mut fallos = 0;
    for (ruta, tam) in &archivos {
        let t1 = Instant::now();
        if almacen::huella_de_archivo(ruta).is_err() {
            fallos += 1;
        }
        if *tam > 50 * 1024 * 1024 {
            grandes.0 += tam;
            grandes.1 += t1.elapsed();
        }
    }
    let t_b = t.elapsed();
    let mbs = |b: u64, d: Duration| b as f64 / 1_048_576.0 / d.as_secs_f64().max(1e-9);
    let por_cien_mil = t_a.as_secs_f64() * 100_000.0 / archivos.len().max(1) as f64;
    let veinte_gb = 20.0 * 1024.0 / mbs(total, t_b).max(1e-9);

    let mut s = String::new();
    let _ = writeln!(s, "# TT-0.11 — Indexación de una carpeta (ESC-09)\n");
    let _ = writeln!(
        s,
        "Carpeta: `{}`: {} archivos, {carpetas} carpetas, {}. Un solo hilo. Archivos que no se pudieron leer: {fallos}.\n",
        carpeta.display(),
        archivos.len(),
        mb(total)
    );
    let _ = writeln!(s, "| Medida | Valor | Objetivo |\n|---|---|---|");
    let _ = writeln!(
        s,
        "| **Fase A** (nombres, tamaños y fechas) | **{:.2} s**; {:.1} s por cada 100 000 archivos | 100 000 < 60 s: {} |",
        t_a.as_secs_f64(),
        por_cien_mil,
        cumple(por_cien_mil < 60.0)
    );
    let _ = writeln!(
        s,
        "| **Fase B** (huella de todo) | **{:.1} s, {:.0} MB/s**; a ese ritmo, 20 GB en {:.1} min | 20 GB < 10 min: {} |",
        t_b.as_secs_f64(),
        mbs(total, t_b),
        veinte_gb / 60.0,
        cumple(veinte_gb < 600.0)
    );
    let _ = writeln!(
        s,
        "| Fase B, archivos de más de 50 MB | {} a {:.0} MB/s | ≥ 70 % del caudal secuencial del disco |",
        mb(grandes.0),
        mbs(grandes.0, grandes.1)
    );
    guardar_informe("indexacion", &s);
}

/// Las dos funciones de huella nuevas (TT-0.11) dan lo mismo que el almacén.
#[test]
fn la_huella_de_un_archivo_es_la_de_sus_bytes_y_la_del_almacen() {
    let d = CarpetaDePrueba::nueva("set-i-huella").unwrap();
    let datos: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
    let f = d.join("a.bin");
    fs::write(&f, &datos).unwrap();
    let mut alm = Almacen::crear(&d.join("almacen"), Parametros::con_medio(16 * 1024)).unwrap();
    let mut l = alm.lote();
    let g = l.guardar_archivo(&f).unwrap();
    l.confirmar().unwrap();
    assert_eq!(
        almacen::huella_de_archivo(&f).unwrap(),
        almacen::huella_de_bytes(&datos)
    );
    assert_eq!(g.huella, almacen::huella_de_bytes(&datos));
    assert!(almacen::huella_de_archivo(&d.join("no-existe")).is_err());
}
