//! Batería de integración del set I de la fase 1 (`D-74`): el registro de actividad.
//! La vista Actividad con todo lo que hacen las historias anteriores, sus filtros y sus
//! páginas (HU-1.36); los puntos de control firmados con la identidad del chip y la
//! comprobación del registro, también después de alterarlo a mano de tres maneras
//! (HU-1.37, `D-83`); y la comprobación de 100 000 entradas de verdad. Todo por los mismos
//! comandos que usa la ventana (`atmosphere_app::nucleo`).
//!
//! **Sin atajos:** los cambios los hace este test en el disco, como otro programa, y la
//! app los recoge con su vigilancia; las firmas son del chip. Las manipulaciones se hacen
//! con la app cerrada y con SQLite, quitando los disparadores de «solo añadir», como haría
//! alguien con acceso al archivo; después se deshacen y la comprobación vuelve a dar
//! «correcto».
//!
//! Tres tests:
//!
//! - `fase1_set_i_registro_de_actividad`: la batería (unos 10 minutos).
//! - `fase1_set_i_admin_poco_espacio` (HU-1.40): un disco virtual NTFS de 11 GB que solo
//!   ocupa lo que se escribe, con `diskpart` (administrador): se llena por debajo de la
//!   reserva y se vacía. Sin administrador, o fuera de Windows, SALTADO.
//! - `fase1_set_i_extensa_un_millon_de_entradas`: un millón de entradas de verdad (unos
//!   30 minutos). Solo con `-Extensas` (decisión del usuario, 2026-12-17).
//!
//! Si el equipo no puede guardar la identidad, se salta y lo dice. Al terminar se borra todo,
//! también si el test falla.
//!
//! ```text
//! .\pruebas -Completas 1i               (la batería; la de administrador, en otra ventana)
//! .\pruebas -Completas 1i -Extensas     (y además el millón)
//! cargo test --release -p atmosphere-app --test fase1_set_i -- --ignored --nocapture --test-threads=1
//! ```

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::too_many_arguments,
    clippy::type_complexity
)]

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use atmosphere_app::nucleo::{
    ActividadVista, CambioAjustes, EntradaVista, FiltroVista, InfoEspacio, Nucleo,
};
use atmosphere_core::db::rusqlite::{params, Connection};
use atmosphere_core::equipo::Equipo;
use atmosphere_core::espacio::{self, Lector};
use atmosphere_core::identidad;
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_core::puntos::{self, Testigo, Verificacion};
use atmosphere_core::registro::{self, Nueva};
use atmosphere_platform::carpetas;

// ── Relato en la consola ────────────────────────────────────────────────────────────────

struct Relato {
    paso: u32,
    /// Cuándo empezó el paso en curso, para contar cuánto tarda cada uno.
    inicio_paso: std::time::Instant,
    saltados: u32,
    nombre: &'static str,
}

impl Relato {
    fn empezar(nombre: &'static str, titulo: &str) -> Self {
        println!();
        println!("══════════════════════════════════════════════════════════════════════");
        println!(" {titulo}");
        println!("══════════════════════════════════════════════════════════════════════");
        Relato {
            paso: 0,
            inicio_paso: std::time::Instant::now(),
            saltados: 0,
            nombre,
        }
    }

    fn paso(&mut self, que: &str) {
        self.tiempo_del_paso();
        self.paso += 1;
        self.inicio_paso = std::time::Instant::now();
        println!();
        println!("[{:>2}] {que}", self.paso);
    }

    #[cfg_attr(windows, allow(dead_code))] // solo fuera de Windows (sin diskpart)
    fn saltar_paso(&mut self, por_que: &str) {
        println!("     ▲ SALTADO: {por_que}");
        self.saltados += 1;
    }

    fn ok(&self, que: &str) {
        println!("     ✓ {que}");
    }

    fn dato(&self, clave: &str, valor: impl std::fmt::Display) {
        println!("     · {clave}: {valor}");
    }

    /// Cuánto tardó el paso en curso (no hace nada antes del primero).
    fn tiempo_del_paso(&self) {
        if self.paso > 0 {
            println!(
                "     ⏱ paso {}: {:.1} s",
                self.paso,
                self.inicio_paso.elapsed().as_secs_f64()
            );
        }
    }

    fn fin(&self) {
        self.tiempo_del_paso();
        println!();
        if self.saltados == 0 {
            println!(" {}: {} pasos, todo correcto.", self.nombre, self.paso);
        } else {
            println!(
                " {}: {} pasos, {} saltados en este equipo; el resto, correcto.",
                self.nombre, self.paso, self.saltados
            );
        }
        println!("══════════════════════════════════════════════════════════════════════");
    }
}

// ── Limpieza ────────────────────────────────────────────────────────────────────────────

struct Limpieza {
    datos: PathBuf,
    clave: String,
    internas: Arc<Mutex<Vec<PathBuf>>>,
    atmosphere_nueva: Option<PathBuf>,
}

impl Drop for Limpieza {
    fn drop(&mut self) {
        // Las copias de «Abrir esta versión» son de solo lectura: se les quita la marca para
        // poder borrar la carpeta de prueba.
        let abiertas = self.datos.join(atmosphere_app::nucleo::CARPETA_ABIERTAS);
        for sub in std::fs::read_dir(&abiertas).into_iter().flatten().flatten() {
            for f in std::fs::read_dir(sub.path())
                .into_iter()
                .flatten()
                .flatten()
            {
                if let Ok(m) = f.metadata() {
                    let mut p = m.permissions();
                    #[allow(clippy::permissions_set_readonly_false)] // solo para borrarla
                    p.set_readonly(false);
                    let _ = std::fs::set_permissions(f.path(), p);
                }
            }
        }
        for i in self.internas.lock().map(|v| v.clone()).unwrap_or_default() {
            let _ = std::fs::remove_dir_all(&i);
        }
        if let Some(a) = &self.atmosphere_nueva {
            let _ = std::fs::remove_dir(a);
        }
        #[cfg(windows)]
        {
            use atmosphere_platform::claves::windows::ClaveGuardada;
            use atmosphere_platform::claves::Almacen;
            let _ = &self.datos;
            for a in [Almacen::Tpm, Almacen::Sistema] {
                if let Ok(c) = ClaveGuardada::abrir(a, &self.clave) {
                    let _ = c.borrar();
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = &self.clave;
            let _ = std::fs::remove_file(
                self.datos
                    .join(atmosphere_platform::claves::identidad::ARCHIVO_MAC),
            );
        }
    }
}

// ── Ayudas ──────────────────────────────────────────────────────────────────────────────

fn nombre_clave(que: &str) -> String {
    format!("Atmosphere-test-set-i-{que}-{}", std::process::id())
}

fn info(n: &Nucleo, id: &str) -> InfoEspacio {
    n.espacios().into_iter().find(|e| e.id == id).unwrap()
}

fn identidad_de_prueba(n: &Nucleo) -> Result<String, String> {
    match n.crear_identidad("Equipo de prueba · set I") {
        Ok(i) => Ok(format!("{} ({})", i.huella, i.almacen)),
        Err(e) if e.contains("no compatible") => Err(e),
        Err(e) => panic!("no se pudo crear la identidad: {e}"),
    }
}

fn esperar<T>(limite: Duration, que: &str, mut f: impl FnMut() -> Option<T>) -> (T, Duration) {
    let t = Instant::now();
    loop {
        if let Some(x) = f() {
            return (x, t.elapsed());
        }
        assert!(t.elapsed() < limite, "no llega: {que}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn esperar_listo(n: &Nucleo, id: &str, limite: Duration) -> InfoEspacio {
    esperar(limite, "carpeta leída y preparada", || {
        let i = info(n, id);
        assert!(i.error.is_none(), "{:?}", i.error);
        (i.estado == "listo" && i.por_preparar == 0).then_some(i)
    })
    .0
}

fn esperar_quieta(n: &Nucleo, id: &str) {
    esperar(
        Duration::from_secs(300),
        "nada pendiente en la vigilancia",
        || {
            let v = info(n, id).vigilancia;
            (v.activa && v.pendientes == 0).then_some(())
        },
    );
}

fn ahora_ms() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}

fn escribir(ruta: &Path, datos: &[u8]) {
    std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    std::fs::write(ruta, datos).unwrap();
}

/// Guarda como Word: escribe un temporal y lo pone en el sitio del archivo (el contenido
/// anterior sigue en su enlace del historial).
fn guardar_como_word(ruta: &Path, datos: &[u8]) {
    let tmp = ruta.with_extension("tmp");
    std::fs::write(&tmp, datos).unwrap();
    std::fs::rename(&tmp, ruta).unwrap();
}

fn segundos(d: Duration) -> String {
    format!("{:.1} s", d.as_secs_f64())
}

fn file_id(interna: &Path, ruta: &str) -> String {
    let l = Lector::abrir(interna).unwrap();
    let id = l.id_de_ruta(ruta).unwrap().unwrap();
    espacio::hex_id(&id)
}

fn versiones(interna: &Path, ruta: &str) -> Vec<(i64, String)> {
    let l = Lector::abrir(interna).unwrap();
    let id = l.id_de_ruta(ruta).unwrap().unwrap();
    let mut st = l
        .conexion()
        .prepare("SELECT version_no, storage FROM versions WHERE file_id = ?1 ORDER BY version_no")
        .unwrap();
    st.query_map(params![&id[..]], |f| Ok((f.get(0)?, f.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn esperar_versiones(interna: &Path, ruta: &str, cuantas: usize, limite: Duration) {
    esperar(limite, &format!("{cuantas} versiones de {ruta}"), || {
        (versiones(interna, ruta).len() >= cuantas).then_some(())
    });
}

/// Entradas del registro y la última (id, fecha).
fn registro_total(interna: &Path) -> (i64, i64) {
    Lector::abrir(interna)
        .unwrap()
        .conexion()
        .query_row(
            "SELECT count(*), coalesce((SELECT ts FROM log ORDER BY id DESC LIMIT 1), 0) FROM log",
            [],
            |f| Ok((f.get(0)?, f.get(1)?)),
        )
        .unwrap()
}

/// Puntos de control: (`checkpoint_id`, `log_id`, `created_at`, `signed_bytes`, firma,
/// `log_head`, `catalog_hash`).
#[allow(clippy::type_complexity)]
fn puntos_de(interna: &Path) -> Vec<(i64, i64, i64, Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>)> {
    let l = Lector::abrir(interna).unwrap();
    let mut st = l
        .conexion()
        .prepare(
            "SELECT checkpoint_id, log_id, created_at, signed_bytes, signature, log_head,
                    catalog_hash
               FROM checkpoints ORDER BY checkpoint_id",
        )
        .unwrap();
    st.query_map([], |f| {
        Ok((
            f.get(0)?,
            f.get(1)?,
            f.get(2)?,
            f.get(3)?,
            f.get(4)?,
            f.get(5)?,
            f.get(6)?,
        ))
    })
    .unwrap()
    .map(Result::unwrap)
    .collect()
}

/// La última entrada cubierta por un punto (0 si ninguna).
fn cubierta(interna: &Path) -> i64 {
    puntos_de(interna).iter().map(|p| p.1).max().unwrap_or(0)
}

fn publica(datos: &Path) -> [u8; identidad::TAM_PUBLICA] {
    Equipo::abrir(datos)
        .unwrap()
        .identidad()
        .unwrap()
        .unwrap()
        .publica
}

fn testigo(datos: &Path, space_id: &[u8; 16]) -> Option<Testigo> {
    Equipo::abrir(datos)
        .unwrap()
        .testigo_registro(space_id)
        .unwrap()
}

/// Cada punto: dominio, firma de la identidad (con `s` bajo), huella del catálogo a cero
/// (`D-83`) y cabeza igual a la de su entrada.
fn comprobar_firmas(interna: &Path, publica: &[u8; identidad::TAM_PUBLICA]) -> usize {
    let l = Lector::abrir(interna).unwrap();
    let ps = puntos_de(interna);
    for p in &ps {
        assert!(
            p.3.windows(puntos::PROTO.len())
                .any(|w| w == puntos::PROTO.as_bytes()),
            "dominio del punto {}",
            p.0
        );
        let firma: [u8; identidad::TAM_FIRMA] = p.4.clone().try_into().unwrap();
        assert!(
            identidad::es_s_bajo(&firma),
            "firma con s alto en el punto {}",
            p.0
        );
        assert!(
            identidad::verificar(publica, &p.3, &firma),
            "la firma del punto {} no es de la identidad",
            p.0
        );
        assert_eq!(
            p.6,
            puntos::HUELLA_PENDIENTE.to_vec(),
            "huella del catálogo"
        );
        let head: Vec<u8> = l
            .conexion()
            .query_row(
                "SELECT entry_hash FROM log WHERE id = ?1",
                params![p.1],
                |f| f.get(0),
            )
            .unwrap();
        assert_eq!(head, p.5, "cabeza del punto {}", p.0);
    }
    ps.len()
}

/// Toda la actividad de una carpeta (o de todas) con unos filtros, página a página.
fn actividad_entera(
    n: &Nucleo,
    espacio: Option<&str>,
    f: &FiltroVista,
) -> (Vec<EntradaVista>, u64, usize) {
    let mut v: Vec<EntradaVista> = Vec::new();
    let mut desde: Option<BTreeMap<String, i64>> = None;
    let mut paginas = 0;
    let mut total = None;
    loop {
        let p: ActividadVista = n.actividad(espacio, f, desde.as_ref()).unwrap();
        paginas += 1;
        assert!(p.entradas.len() <= 200, "una página tiene como mucho 200");
        if let Some(t) = total {
            assert_eq!(t, p.total, "el total no cambia entre páginas");
        }
        total = Some(p.total);
        v.extend(p.entradas);
        match p.siguiente {
            Some(s) => desde = Some(s),
            None => break,
        }
        assert!(paginas < 10_000);
    }
    (v, total.unwrap_or(0), paginas)
}

fn filtro() -> FiltroVista {
    FiltroVista::default()
}

/// Una conexión «a mano» a `space.sqlite`, sin los disparadores de solo añadir.
fn a_mano(interna: &Path) -> Connection {
    let c = Connection::open(interna.join("space.sqlite")).unwrap();
    c.execute_batch(
        "DROP TRIGGER IF EXISTS log_no_update;
         DROP TRIGGER IF EXISTS log_no_delete;
         DROP TRIGGER IF EXISTS checkpoints_no_update;
         DROP TRIGGER IF EXISTS checkpoints_no_delete;",
    )
    .unwrap();
    c
}

/// Vuelve a poner los disparadores (los mismos que crea el esquema).
fn reponer_disparadores(c: &Connection) {
    c.execute_batch(
        "CREATE TRIGGER log_no_update BEFORE UPDATE ON log BEGIN SELECT RAISE(ABORT, 'log es de solo añadir'); END;
         CREATE TRIGGER log_no_delete BEFORE DELETE ON log BEGIN SELECT RAISE(ABORT, 'log es de solo añadir'); END;
         CREATE TRIGGER checkpoints_no_update BEFORE UPDATE ON checkpoints BEGIN SELECT RAISE(ABORT, 'checkpoints es de solo añadir'); END;
         CREATE TRIGGER checkpoints_no_delete BEFORE DELETE ON checkpoints BEGIN SELECT RAISE(ABORT, 'checkpoints es de solo añadir'); END;",
    )
    .unwrap();
}

/// Recalcula la cadena desde `desde`, como lo haría quien conoce el formato pero no tiene
/// la clave.
fn rehacer_cadena(c: &Connection, space_id: &[u8; 16], desde: i64) {
    let prev: Vec<u8> = if desde == 1 {
        registro::genesis(space_id).to_vec()
    } else {
        c.query_row(
            "SELECT entry_hash FROM log WHERE id = ?1",
            params![desde - 1],
            |r| r.get(0),
        )
        .unwrap()
    };
    let mut prev: [u8; 32] = prev.try_into().unwrap();
    type Fila = (
        i64,
        i64,
        Vec<u8>,
        String,
        Option<Vec<u8>>,
        Option<String>,
        String,
        Option<i64>,
        i64,
    );
    let filas: Vec<Fila> = {
        let mut st = c
            .prepare(
                "SELECT l.id, l.ts, d.device_id, l.action, l.file_id, l.target, l.result, l.seq,
                        l.device_no
                   FROM log l JOIN devices d ON d.device_no = l.device_no
                  WHERE l.id >= ?1 ORDER BY l.id",
            )
            .unwrap();
        st.query_map(params![desde], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
            ))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect()
    };
    let t = c.unchecked_transaction().unwrap();
    for (id, ts, dev, accion, file_id, ruta, resultado, seq, device_no) in filas {
        let equipo: [u8; 32] = dev.try_into().unwrap();
        let fid: Option<[u8; 16]> = file_id.map(|f| f.try_into().unwrap());
        let e = Nueva {
            fecha: ts,
            device_no,
            equipo: &equipo,
            accion: &accion,
            file_id: fid.as_ref(),
            ruta: ruta.as_deref(),
            resultado: &resultado,
            seq,
        };
        let h = registro::encadenar(
            &prev,
            &identidad::sha256(&registro::cuerpo(u64::try_from(id).unwrap(), &e)),
        );
        t.execute(
            "UPDATE log SET prev_hash = ?1, entry_hash = ?2 WHERE id = ?3",
            params![&prev[..], &h[..], id],
        )
        .unwrap();
        prev = h;
    }
    t.commit().unwrap();
}

fn ruta_de_entrada(c: &Connection, id: i64) -> String {
    c.query_row("SELECT target FROM log WHERE id = ?1", params![id], |f| {
        f.get(0)
    })
    .unwrap()
}

/// Lo que dice «Comprobar el registro» de una carpeta.
fn comprobar(n: &Nucleo, id: &str) -> atmosphere_app::nucleo::Comprobacion {
    let v = n.comprobar_registro(Some(id)).unwrap();
    assert_eq!(v.len(), 1);
    v.into_iter().next().unwrap().resultado
}

/// `archivos` textos en `carpeta` cambiados `rondas` veces: una entrada del registro por
/// cada cambio (`nueva_version`). La carpeta tiene la regla «nunca agrupar».
fn generar_entradas(
    r: &Relato,
    n: &Nucleo,
    id: &str,
    raiz: &Path,
    interna: &Path,
    carpeta: &str,
    archivos: usize,
    rondas: usize,
) -> Duration {
    let t0 = Instant::now();
    let nombre = |i: usize| raiz.join(carpeta).join(format!("a{i:06}.txt"));
    for i in 0..archivos {
        escribir(&nombre(i), format!("archivo {i}, ronda 0\n").as_bytes());
    }
    // Primero, que estén todos en la lista (la vigilancia aún puede no haberlos visto).
    let ultimo = format!("{carpeta}/a{:06}.txt", archivos - 1);
    esperar(Duration::from_secs(600), "los archivos en la lista", || {
        Lector::abrir(interna)
            .unwrap()
            .id_de_ruta(&ultimo)
            .unwrap()
            .map(|_| ())
    });
    esperar_listo(n, id, Duration::from_secs(1800));
    esperar_quieta(n, id);
    let (base, _) = registro_total(interna);
    for ronda in 1..=rondas {
        for i in 0..archivos {
            std::fs::write(nombre(i), format!("archivo {i}, ronda {ronda}\n")).unwrap();
        }
        let objetivo = base + i64::try_from(archivos * ronda).unwrap();
        esperar(
            Duration::from_secs(900),
            "las versiones de la ronda",
            || (registro_total(interna).0 >= objetivo).then_some(()),
        );
        if ronda % (rondas / 10).max(1) == 0 || ronda == rondas {
            r.dato(
                "entradas",
                format!(
                    "ronda {ronda} de {rondas}: {} en el registro, {}",
                    registro_total(interna).0,
                    segundos(t0.elapsed())
                ),
            );
        }
    }
    esperar_quieta(n, id);
    t0.elapsed()
}

// ── La batería ──────────────────────────────────────────────────────────────────────────

/// HU-1.36 y HU-1.37 juntas.
#[test]
#[ignore = "batería del set I de la fase 1 (D-74): .\\pruebas -Completas 1i"]
#[allow(clippy::too_many_lines)]
fn fase1_set_i_registro_de_actividad() {
    let mut r = Relato::empezar(
        "Set I",
        "Set I de la fase 1 · registro de actividad (HU-1.36, HU-1.37)",
    );
    let dir = CarpetaDePrueba::nueva("fase1-set-i").unwrap();
    let datos = dir.ruta().join("datos");
    let raiz = dir.ruta().join("Proyectos");
    let raiz2 = dir.ruta().join("Notas");
    std::fs::create_dir_all(&datos).unwrap();
    let vol = carpetas::volumen_de(dir.ruta()).unwrap();
    let atm = vol.raiz.join(carpetas::CARPETA_INTERNA);
    let clave = nombre_clave("bateria");
    let internas = Arc::new(Mutex::new(Vec::new()));
    let _limpieza = Limpieza {
        datos: datos.clone(),
        clave: clave.clone(),
        internas: internas.clone(),
        atmosphere_nueva: (!atm.exists()).then(|| atm.clone()),
    };
    r.dato("carpeta de prueba", dir.ruta().display());

    // 1 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Arrancar la app con datos de prueba y crear la identidad");
    let mut n = Nucleo::arrancar_en(&datos, &clave);
    match identidad_de_prueba(&n) {
        Ok(i) => r.dato("identidad", i),
        Err(e) => {
            println!();
            println!("     ▲▲▲ SALTADO ▲▲▲ este equipo no puede guardar la identidad: {e}");
            println!("     Esta batería NO cuenta como pasada en este equipo.");
            return;
        }
    }
    let publica = publica(&datos);

    // 2 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Crear una carpeta compartida: su primer punto de control, firmado con el chip");
    escribir(&raiz.join("nota.txt"), b"nota 1\n");
    escribir(&raiz.join("informe.docx"), b"PK\x03\x04 informe 0");
    escribir(&raiz.join("docs/guia.txt"), b"guia 1\n");
    escribir(&raiz.join("docs/plano.docx"), b"PK\x03\x04 plano 0");
    escribir(&raiz.join("grande.csv"), &vec![b'x'; 2 * 1024 * 1024]);
    escribir(&raiz.join("tmp/cache.log"), b"cache\n");
    assert!(n.comprobar_carpeta(&raiz).unwrap().se_puede);
    let e = n.crear_carpeta_compartida_con("Proyectos", &[]).unwrap();
    let sid = espacio::id_de_hex(&e.id).unwrap();
    let interna = espacio::carpeta_interna(&vol.raiz, &sid);
    internas.lock().unwrap().push(interna.clone());
    esperar_listo(&n, &e.id, Duration::from_secs(120));
    let (_, t) = esperar(
        Duration::from_secs(10),
        "el primer punto de control",
        || (cubierta(&interna) >= 1).then_some(()),
    );
    assert_eq!(registro_total(&interna).0, 1, "el alta es una sola entrada");
    assert_eq!(comprobar_firmas(&interna, &publica), 1);
    let w = testigo(&datos, &sid).expect("el testigo en device.sqlite");
    assert_eq!((w.log_id, w.puntos), (1, 1));
    r.ok(&format!(
        "un punto que cubre el alta, {} después de terminar, firmado por la identidad (s bajo, huella del catálogo a cero, D-83) y apuntado en device.sqlite",
        segundos(t)
    ));

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.36: lo que hacen las historias anteriores aparece en la actividad");
    let reglas: Vec<(String, String, Option<u32>)> =
        vec![("*.docx".into(), "versionar".into(), Some(0))];
    n.cambiar_reglas_con_rafagas(&e.id, &reglas).unwrap();
    let t_inicio = ahora_ms();
    escribir(&raiz.join("nota.txt"), b"nota 2\n");
    escribir(&raiz.join("docs/guia.txt"), b"guia 2\n");
    escribir(&raiz.join("nuevo.txt"), b"nuevo\n");
    esperar_versiones(&interna, "nota.txt", 2, Duration::from_secs(60));
    esperar_versiones(&interna, "docs/guia.txt", 2, Duration::from_secs(60));
    // HU-1.14 (D-59): 12 versiones de un documento; las 2 más antiguas dejan de conservarse.
    for i in 1..=11 {
        guardar_como_word(
            &raiz.join("informe.docx"),
            format!("PK\x03\x04 informe {i}").as_bytes(),
        );
        esperar_versiones(&interna, "informe.docx", i + 1, Duration::from_secs(60));
    }
    // HU-1.20: un texto por encima del umbral cambiado dos veces (la v2 se pierde).
    n.cambiar_ajustes_carpeta(
        &e.id,
        CambioAjustes {
            umbral_mb: Some(1),
            ..CambioAjustes::default()
        },
    )
    .unwrap();
    escribir(&raiz.join("grande.csv"), &vec![b'y'; 2 * 1024 * 1024]);
    esperar_versiones(&interna, "grande.csv", 2, Duration::from_secs(60));
    escribir(&raiz.join("grande.csv"), &vec![b'z'; 2 * 1024 * 1024]);
    esperar_versiones(&interna, "grande.csv", 3, Duration::from_secs(60));
    n.cambiar_ajustes_carpeta(
        &e.id,
        CambioAjustes {
            umbral_mb: Some(50),
            ..CambioAjustes::default()
        },
    )
    .unwrap();
    esperar_quieta(&n, &e.id);
    let t_mitad = ahora_ms();
    std::thread::sleep(Duration::from_millis(20));
    // HU-1.17: restaurar la v1 de nota.txt.
    n.restaurar(&e.id, &file_id(&interna, "nota.txt"), 1)
        .unwrap();
    esperar_versiones(&interna, "nota.txt", 3, Duration::from_secs(60));
    // HU-1.08: ignorar tmp/ y dejar de ignorarlo.
    let mut con_tmp = reglas.clone();
    con_tmp.push(("tmp/".into(), "excluir".into(), None));
    n.cambiar_reglas_con_rafagas(&e.id, &con_tmp).unwrap();
    n.cambiar_reglas_con_rafagas(&e.id, &reglas).unwrap();
    esperar_listo(&n, &e.id, Duration::from_secs(60));
    esperar_quieta(&n, &e.id);
    let (todas, total, paginas) = actividad_entera(&n, Some(&e.id), &filtro());
    let (en_registro, _) = registro_total(&interna);
    assert_eq!(total, u64::try_from(en_registro).unwrap());
    assert_eq!(todas.len() as i64, en_registro);
    assert!(
        todas.windows(2).all(|w| w[0].log_id > w[1].log_id),
        "la más reciente primero"
    );
    let hay = |tipo: &str, elemento: &str, marca: Option<&str>| {
        todas
            .iter()
            .any(|x| x.tipo == tipo && x.elemento == elemento && x.marca.as_deref() == marca)
    };
    for (tipo, elemento, marca, historia) in [
        ("compartir", "Proyectos", None, "HU-1.04"),
        ("anadir", "nuevo.txt", None, "HU-1.12"),
        ("version", "nota.txt", None, "HU-1.12"),
        ("version", "docs/guia.txt", None, "HU-1.12"),
        ("purgada", "informe.docx", Some("v1"), "HU-1.14, D-59"),
        ("purgada", "informe.docx", Some("v2"), "HU-1.14, D-59"),
        (
            "sobrescrita",
            "grande.csv",
            Some("v2, sobrescrita"),
            "HU-1.20",
        ),
        ("restauracion", "nota.txt", Some("v1 → v3"), "HU-1.17"),
        ("ignorada", "tmp", None, "HU-1.08"),
        ("incluida", "tmp", None, "HU-1.08"),
    ] {
        assert!(
            hay(tipo, elemento, marca),
            "falta {tipo} {elemento} {marca:?}: {historia}"
        );
        r.ok(&format!(
            "{historia}: «{tipo}» de {elemento}{}",
            marca.map(|m| format!(" ({m})")).unwrap_or_default()
        ));
    }
    assert!(todas.iter().all(|x| x.equipo == "Este equipo"));
    assert_eq!(
        todas
            .iter()
            .filter(|x| x.aviso)
            .map(|x| x.tipo.as_str())
            .collect::<Vec<_>>(),
        ["sobrescrita"],
        "el único aviso"
    );
    r.ok(&format!(
        "{} entradas, todas las del registro, en {paginas} página(s), la más reciente primero, todas de «Este equipo»",
        todas.len()
    ));

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.36: filtros por tipo, fechas, carpeta y avisos; ir al elemento y a su historial");
    for t in ["version", "purgada", "anadir"] {
        let (v, total, _) = actividad_entera(
            &n,
            Some(&e.id),
            &FiltroVista {
                tipos: vec![t.into()],
                ..filtro()
            },
        );
        assert_eq!(v.len(), todas.iter().filter(|x| x.tipo == t).count(), "{t}");
        assert_eq!(total, v.len() as u64);
        assert!(v.iter().all(|x| x.tipo == t));
    }
    r.ok("por tipo: cada filtro da justo las suyas, con su total");
    let (antes, _, _) = actividad_entera(
        &n,
        Some(&e.id),
        &FiltroVista {
            hasta: Some(t_mitad),
            ..filtro()
        },
    );
    let (despues, _, _) = actividad_entera(
        &n,
        Some(&e.id),
        &FiltroVista {
            desde: Some(t_mitad),
            ..filtro()
        },
    );
    assert_eq!(antes.len() + despues.len(), todas.len());
    assert!(antes.iter().all(|x| x.fecha < t_mitad) && despues.iter().all(|x| x.fecha >= t_mitad));
    assert!(despues.iter().any(|x| x.tipo == "restauracion"));
    assert!(antes.iter().all(|x| x.tipo != "restauracion"));
    let (desde_el_principio, _, _) = actividad_entera(
        &n,
        Some(&e.id),
        &FiltroVista {
            desde: Some(t_inicio),
            hasta: Some(t_mitad),
            ..filtro()
        },
    );
    assert!(desde_el_principio.iter().all(|x| x.tipo != "compartir"));
    r.ok(&format!(
        "por fechas: {} antes y {} después de la restauración, sin repetir ni perder ninguna",
        antes.len(),
        despues.len()
    ));
    let (docs, _, _) = actividad_entera(
        &n,
        Some(&e.id),
        &FiltroVista {
            carpeta: "docs".into(),
            ..filtro()
        },
    );
    assert!(!docs.is_empty() && docs.iter().all(|x| x.elemento.starts_with("docs/")));
    assert_eq!(
        docs.len(),
        todas
            .iter()
            .filter(|x| x.elemento.starts_with("docs/"))
            .count()
    );
    r.ok(&format!(
        "por carpeta: «docs», {} de dentro y ninguna de fuera",
        docs.len()
    ));
    let (avisos, _, _) = actividad_entera(
        &n,
        Some(&e.id),
        &FiltroVista {
            solo_avisos: true,
            ..filtro()
        },
    );
    assert_eq!(avisos.len(), 1);
    assert_eq!(avisos[0].elemento, "grande.csv");
    r.ok("solo avisos: la versión sustituida sin poder recuperar");
    let g = todas
        .iter()
        .find(|x| x.elemento == "docs/guia.txt" && x.tipo == "version")
        .unwrap();
    let u = n.ubicar(&e.id, g.id.as_ref().unwrap()).unwrap();
    assert_eq!(u.ruta.as_deref(), Some("docs/guia.txt"));
    assert!(!u.carpeta);
    let padre = u.padre.unwrap();
    assert_eq!(padre, file_id(&interna, "docs"));
    let filas = n
        .listar(&e.id, &padre, "nombre", false, 0, 100)
        .unwrap()
        .filas;
    assert!(filas.iter().any(|f| Some(&f.id) == g.id.as_ref()));
    let h = n.historial(&e.id, g.id.as_ref().unwrap()).unwrap();
    assert_eq!(h.versiones.len(), 2);
    let raiz_e = todas.iter().find(|x| x.tipo == "compartir").unwrap();
    assert_eq!(
        n.ubicar(&e.id, raiz_e.id.as_ref().unwrap())
            .unwrap()
            .ruta
            .as_deref(),
        Some("")
    );
    r.ok("ir al elemento: docs/guia.txt está en «docs» (la lista lo tiene) y su historial tiene 2 versiones; la entrada del alta lleva a la raíz");

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.36: por páginas, y todas las carpetas compartidas juntas");
    escribir(&raiz2.join("a.txt"), b"a\n");
    escribir(&raiz2.join("b.txt"), b"b\n");
    assert!(n.comprobar_carpeta(&raiz2).unwrap().se_puede);
    let e2 = n.crear_carpeta_compartida_con("Notas", &[]).unwrap();
    let interna2 = espacio::carpeta_interna(&vol.raiz, &espacio::id_de_hex(&e2.id).unwrap());
    internas.lock().unwrap().push(interna2.clone());
    esperar_listo(&n, &e2.id, Duration::from_secs(60));
    for i in 0..250 {
        escribir(
            &raiz.join(format!("p{i:03}.txt")),
            format!("p {i}\n").as_bytes(),
        );
    }
    for i in 0..30 {
        escribir(
            &raiz2.join(format!("n{i:02}.txt")),
            format!("n {i}\n").as_bytes(),
        );
    }
    esperar(Duration::from_secs(120), "las 280 entradas nuevas", || {
        (registro_total(&interna).0 >= en_registro + 250 && registro_total(&interna2).0 >= 31)
            .then_some(())
    });
    esperar_listo(&n, &e.id, Duration::from_secs(120));
    esperar_listo(&n, &e2.id, Duration::from_secs(120));
    let (uno, total1, paginas1) = actividad_entera(&n, Some(&e.id), &filtro());
    assert_eq!(uno.len() as u64, total1);
    assert!(paginas1 >= 2);
    let ids: HashSet<i64> = uno.iter().map(|x| x.log_id).collect();
    assert_eq!(ids.len(), uno.len(), "sin repetidas");
    assert_eq!(
        *ids.iter().max().unwrap() as usize,
        uno.len(),
        "sin huecos: de la 1 a la última"
    );
    let (dos, total2, _) = actividad_entera(&n, Some(&e2.id), &filtro());
    let (juntas, total_j, paginas_j) = actividad_entera(&n, None, &filtro());
    assert_eq!(total_j, total1 + total2);
    assert_eq!(juntas.len(), uno.len() + dos.len());
    assert!(
        juntas.windows(2).all(|w| w[0].fecha >= w[1].fecha),
        "las dos carpetas, por fecha"
    );
    let claves: HashSet<(String, i64)> = juntas
        .iter()
        .map(|x| (x.espacio.clone(), x.log_id))
        .collect();
    assert_eq!(claves.len(), juntas.len());
    r.ok(&format!(
        "«Proyectos»: {} entradas en {paginas1} páginas de 200, sin repetir ni perder; con «Notas», {} en {paginas_j} páginas, ordenadas por fecha",
        uno.len(),
        juntas.len()
    ));

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.37: un punto con 1 000 entradas sin cubrir, otro a los 60 s y otro al cerrar");
    let (_, t) = esperar(Duration::from_secs(90), "todo cubierto", || {
        (cubierta(&interna) == registro_total(&interna).0).then_some(())
    });
    r.dato("todo cubierto tras", segundos(t));
    let base = registro_total(&interna).0;
    let t0 = Instant::now();
    for i in 0..1000 {
        escribir(
            &raiz.join(format!("c{i:04}.txt")),
            format!("c {i}\n").as_bytes(),
        );
    }
    let _ = esperar(
        Duration::from_secs(55),
        "un punto que cubra las 1 000",
        || (cubierta(&interna) >= base + 1000).then_some(()),
    );
    assert!(
        t0.elapsed() < Duration::from_secs(60),
        "llega antes del minuto"
    );
    r.ok(&format!(
        "1 000 entradas nuevas: punto en {} (antes de los 60 s, por las 1 000)",
        segundos(t0.elapsed())
    ));
    esperar_listo(&n, &e.id, Duration::from_secs(120));
    esperar(Duration::from_secs(90), "todo cubierto", || {
        (cubierta(&interna) == registro_total(&interna).0).then_some(())
    });
    escribir(&raiz.join("nota.txt"), b"nota para el minuto\n");
    esperar_versiones(&interna, "nota.txt", 4, Duration::from_secs(60));
    let (entrada, ts) = registro_total(&interna);
    std::thread::sleep(Duration::from_secs(30));
    assert!(cubierta(&interna) < entrada, "a los 30 s aún no hay punto");
    esperar(Duration::from_secs(60), "el punto del minuto", || {
        (cubierta(&interna) >= entrada).then_some(())
    });
    let creado = puntos_de(&interna).last().unwrap().2;
    let espera = creado - ts;
    assert!(
        (60_000..66_000).contains(&espera),
        "el punto llega a los 60 s de la entrada: {espera} ms"
    );
    r.ok(&format!(
        "una sola entrada: sin punto a los 30 s; punto a los {:.1} s",
        espera as f64 / 1000.0
    ));
    escribir(&raiz.join("nota.txt"), b"nota antes de cerrar\n");
    esperar_versiones(&interna, "nota.txt", 5, Duration::from_secs(60));
    let (ultima, _) = registro_total(&interna);
    assert!(cubierta(&interna) < ultima);
    drop(n);
    assert_eq!(cubierta(&interna), ultima, "al cerrar, todo cubierto");
    let w = testigo(&datos, &sid).unwrap();
    assert_eq!(w.log_id, u64::try_from(ultima).unwrap());
    let firmados = comprobar_firmas(&interna, &publica);
    assert_eq!(w.puntos, firmados as u64);
    r.ok(&format!(
        "al cerrar la app: punto con la última entrada ({ultima}); {firmados} puntos, todos firmados por la identidad; testigo al día"
    ));
    n = Nucleo::arrancar_en(&datos, &clave);
    esperar_listo(&n, &e.id, Duration::from_secs(120));

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.37: «Comprobar el registro» da «correcto» con el número de entradas");
    let c = comprobar(&n, &e.id);
    let (en_registro, ultima_ts) = registro_total(&interna);
    assert!(c.correcta, "{c:?}");
    assert_eq!(c.entradas, u64::try_from(en_registro).unwrap());
    assert_eq!(c.puntos, puntos_de(&interna).len() as u64);
    assert_eq!(c.ultima_ms, Some(ultima_ts));
    let guardada = info(&n, &e.id).registro.ultima.unwrap();
    assert_eq!(guardada, c);
    let todas_c = n.comprobar_registro(None).unwrap();
    assert_eq!(todas_c.len(), 2);
    assert!(todas_c.iter().all(|x| x.resultado.correcta));
    r.ok(&format!(
        "correcto: {} entradas y {} puntos en {} ms; queda guardado para Ajustes y estado; las dos carpetas, correctas",
        c.entradas, c.puntos, c.ms
    ));

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.37: una entrada cambiada a mano con SQLite (sin rehacer la cadena)");
    let k = todas
        .iter()
        .find(|x| x.tipo == "restauracion")
        .unwrap()
        .log_id;
    drop(n);
    let m = a_mano(&interna);
    let original = ruta_de_entrada(&m, k);
    let fecha_k: i64 = m
        .query_row("SELECT ts FROM log WHERE id = ?1", params![k], |f| f.get(0))
        .unwrap();
    m.execute(
        "UPDATE log SET target = 'nota.txt (v2 → v3)' WHERE id = ?1",
        params![k],
    )
    .unwrap();
    reponer_disparadores(&m);
    drop(m);
    n = Nucleo::arrancar_en(&datos, &clave);
    let c = comprobar(&n, &e.id);
    assert!(!c.correcta);
    assert_eq!((c.desde, c.hasta), (Some(k), Some(k)));
    assert_eq!(c.fecha_ms, Some(fecha_k));
    assert!(c.motivo.as_deref().unwrap().contains("cambiado"), "{c:?}");
    assert!(!info(&n, &e.id).registro.ultima.unwrap().correcta);
    r.ok(&format!(
        "señala la entrada {k} (la de la restauración) con su fecha: «{}»",
        c.motivo.unwrap()
    ));
    drop(n);
    let m = a_mano(&interna);
    m.execute(
        "UPDATE log SET target = ?1 WHERE id = ?2",
        params![original, k],
    )
    .unwrap();
    reponer_disparadores(&m);
    drop(m);
    n = Nucleo::arrancar_en(&datos, &clave);
    assert!(comprobar(&n, &e.id).correcta);
    r.ok("al devolverla a como estaba, vuelve a dar «correcto»");

    // 9 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.37: una entrada cambiada y la cadena recalculada (la delata el punto firmado)");
    let ps: Vec<i64> = puntos_de(&interna).iter().map(|p| p.1).collect();
    let antes_k = ps.iter().copied().filter(|x| *x < k).max().unwrap_or(0);
    let despues_k = ps.iter().copied().filter(|x| *x >= k).min().unwrap();
    drop(n);
    let m = a_mano(&interna);
    m.execute(
        "UPDATE log SET target = 'nota.txt (v2 → v3)' WHERE id = ?1",
        params![k],
    )
    .unwrap();
    rehacer_cadena(&m, &sid, k);
    assert!(matches!(
        registro::comprobar(&m, &sid).unwrap(),
        registro::Comprobacion::Correcta { .. }
    ));
    reponer_disparadores(&m);
    drop(m);
    n = Nucleo::arrancar_en(&datos, &clave);
    let c = comprobar(&n, &e.id);
    assert!(!c.correcta);
    assert_eq!((c.desde, c.hasta), (Some(antes_k + 1), Some(despues_k)));
    assert!(c.motivo.as_deref().unwrap().contains("rehecho"), "{c:?}");
    r.ok(&format!(
        "la cadena sola cuadra, pero no con lo firmado: «entre la {} y la {despues_k}» (la cambiada es la {k})",
        antes_k + 1
    ));
    // Y la app no firma nada encima mientras siga así.
    escribir(&raiz.join("nota.txt"), b"nota con el registro cambiado\n");
    esperar_versiones(&interna, "nota.txt", 6, Duration::from_secs(60));
    let cub = cubierta(&interna);
    let (_, t) = esperar(Duration::from_secs(90), "el error de firma", || {
        info(&n, &e.id).registro.error
    });
    std::thread::sleep(Duration::from_secs(65));
    assert_eq!(cubierta(&interna), cub, "no se firma encima");
    r.ok(&format!(
        "con el registro rehecho, la app no firma encima ({}): «{}»",
        segundos(t),
        info(&n, &e.id).registro.error.unwrap()
    ));
    drop(n);
    let m = a_mano(&interna);
    m.execute(
        "UPDATE log SET target = ?1 WHERE id = ?2",
        params![original, k],
    )
    .unwrap();
    rehacer_cadena(&m, &sid, k);
    reponer_disparadores(&m);
    drop(m);
    n = Nucleo::arrancar_en(&datos, &clave);
    esperar(Duration::from_secs(90), "todo cubierto otra vez", || {
        (cubierta(&interna) == registro_total(&interna).0).then_some(())
    });
    assert!(comprobar(&n, &e.id).correcta);
    assert!(info(&n, &e.id).registro.error.is_none());
    r.ok("al devolverla y recalcular la cadena, «correcto», y la app vuelve a firmar");

    // 10 ────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.37: los puntos de control borrados (los delata el testigo de device.sqlite)");
    drop(n);
    let m = a_mano(&interna);
    let guardados: Vec<(
        i64,
        i64,
        Vec<u8>,
        i64,
        Vec<u8>,
        Vec<u8>,
        Vec<u8>,
        Vec<u8>,
        i64,
    )> = {
        let mut st = m
            .prepare(
                "SELECT checkpoint_id, log_id, epoch, seq, log_head, catalog_hash, signed_bytes,
                        signature, created_at FROM checkpoints ORDER BY checkpoint_id",
            )
            .unwrap();
        st.query_map([], |f| {
            Ok((
                f.get(0)?,
                f.get(1)?,
                f.get(2)?,
                f.get(3)?,
                f.get(4)?,
                f.get(5)?,
                f.get(6)?,
                f.get(7)?,
                f.get(8)?,
            ))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect()
    };
    m.execute("DELETE FROM checkpoints", []).unwrap();
    reponer_disparadores(&m);
    drop(m);
    n = Nucleo::arrancar_en(&datos, &clave);
    let c = comprobar(&n, &e.id);
    assert!(!c.correcta);
    assert!(
        c.motivo
            .as_deref()
            .unwrap()
            .contains("faltan puntos de control"),
        "{c:?}"
    );
    std::thread::sleep(Duration::from_secs(2));
    assert!(puntos_de(&interna).is_empty(), "no se firma encima");
    assert!(info(&n, &e.id).registro.error.is_some());
    r.ok(&format!(
        "«{}»; la app no vuelve a firmar",
        c.motivo.unwrap()
    ));
    drop(n);
    let m = a_mano(&interna);
    for g in &guardados {
        m.execute(
            "INSERT INTO checkpoints (checkpoint_id, log_id, epoch, seq, log_head, catalog_hash,
                                      signed_bytes, signature, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![g.0, g.1, g.2, g.3, g.4, g.5, g.6, g.7, g.8],
        )
        .unwrap();
    }
    reponer_disparadores(&m);
    drop(m);
    n = Nucleo::arrancar_en(&datos, &clave);
    esperar_listo(&n, &e.id, Duration::from_secs(120));
    assert!(comprobar(&n, &e.id).correcta);
    r.ok("al devolverlos, «correcto»");

    // 11 ────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.37: comprobar 100 000 entradas de verdad (el millón en menos de 30 s, a escala)");
    let reglas_masivo: Vec<(String, String, Option<u32>)> = vec![
        ("*.docx".into(), "versionar".into(), Some(0)),
        ("masivo/".into(), "versionar".into(), Some(0)),
    ];
    n.cambiar_reglas_con_rafagas(&e.id, &reglas_masivo).unwrap();
    let antes = registro_total(&interna).0;
    let t = generar_entradas(&r, &n, &e.id, &raiz, &interna, "masivo", 10_000, 10);
    let (en_registro, _) = registro_total(&interna);
    assert!(en_registro - antes >= 100_000, "{en_registro}");
    r.ok(&format!(
        "{} entradas nuevas de verdad (10 000 textos cambiados 10 veces) en {}",
        en_registro - antes,
        segundos(t)
    ));
    esperar(Duration::from_secs(120), "todo cubierto", || {
        (cubierta(&interna) == registro_total(&interna).0).then_some(())
    });
    let c = comprobar(&n, &e.id);
    assert!(c.correcta, "{c:?}");
    assert_eq!(c.entradas, u64::try_from(en_registro).unwrap());
    let por_millon = c.ms as f64 * 1_000_000.0 / c.entradas as f64;
    assert!(
        c.ms < 3_000,
        "{} entradas en {} ms: el millón no bajaría de 30 s",
        c.entradas,
        c.ms
    );
    assert_eq!(comprobar_firmas(&interna, &publica) as u64, c.puntos);
    r.ok(&format!(
        "{} entradas y {} puntos comprobados en {} ms (≈ {:.1} s por millón, menos de 30 s)",
        c.entradas,
        c.puntos,
        c.ms,
        por_millon / 1000.0
    ));

    // 12 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Estado final");
    drop(n);
    for i in [&interna, &interna2] {
        let l = Lector::abrir(i).unwrap();
        match registro::comprobar(l.conexion(), &l.datos().unwrap().space_id).unwrap() {
            registro::Comprobacion::Correcta { entradas, .. } => {
                r.ok(&format!("la cadena cuadra ({entradas} entradas)"));
            }
            otra => panic!("{otra:?}"),
        }
        let w = testigo(&datos, &l.datos().unwrap().space_id);
        match puntos::verificar(l.conexion(), &publica, w).unwrap() {
            Verificacion::Correcta { sin_cubrir, .. } => assert_eq!(sin_cubrir, 0),
            v => panic!("{v:?}"),
        }
    }
    r.ok("los dos registros, correctos y cubiertos al cerrar");
    r.fin();
}

/// HU-1.40: con menos espacio libre que la reserva, aviso permanente, versiones sin copia y,
/// al liberar espacio, todo vuelve a guardarse.
#[test]
#[ignore = "batería del set I de la fase 1 (D-74); necesita administrador"]
#[allow(clippy::too_many_lines)]
fn fase1_set_i_admin_poco_espacio() {
    let mut r = Relato::empezar(
        "Set I (administrador)",
        "Set I de la fase 1 · poco espacio libre en el disco (HU-1.40)",
    );
    #[cfg(not(windows))]
    {
        r.paso("Crear un disco virtual NTFS de 11 GB");
        r.saltar_paso("diskpart solo existe en Windows");
        r.fin();
    }
    #[cfg(windows)]
    {
        let dir = CarpetaDePrueba::nueva("fase1-set-i-espacio").unwrap();
        let vhd = dir.ruta().join("poco.vhdx");
        let datos = dir.ruta().join("datos");
        std::fs::create_dir_all(&datos).unwrap();
        let diskpart = atmosphere_platform::sistema::programa_de_windows(r"System32\diskpart.exe")
            .expect("diskpart.exe en la carpeta de Windows");
        let guion = dir.ruta().join("guion.txt");
        let ejecutar = |texto: &str| -> (bool, String) {
            std::fs::write(&guion, texto).unwrap();
            let s = std::process::Command::new(&diskpart)
                .arg("/s")
                .arg(&guion)
                .output()
                .unwrap();
            (
                s.status.success(),
                String::from_utf8_lossy(&s.stdout).into_owned(),
            )
        };

        /// Desmonta el disco virtual al terminar, también si el test falla (después de
        /// cerrar la app, que se declara más abajo y se suelta antes).
        struct Desmontar<'a> {
            ejecutar: &'a dyn Fn(&str) -> (bool, String),
            vhd: PathBuf,
        }
        impl Drop for Desmontar<'_> {
            fn drop(&mut self) {
                let _ = (self.ejecutar)(&format!(
                    "select vdisk file=\"{}\"\ndetach vdisk\n",
                    self.vhd.display()
                ));
            }
        }

        r.paso("Crear y montar un disco virtual NTFS de 11 GB (reserva: 10 GB)");
        let letra = ('G'..='Z')
            .rev()
            .find(|l| !Path::new(&format!("{l}:\\")).exists())
            .expect("una letra libre");
        let _desmontar = Desmontar {
            ejecutar: &ejecutar,
            vhd: vhd.clone(),
        };
        let (ok, salida) = ejecutar(&format!(
            "create vdisk file=\"{}\" maximum=11264 type=expandable\nselect vdisk file=\"{}\"\nattach vdisk\ncreate partition primary\nformat fs=ntfs quick label=ATMPOCO\nassign letter={letra}\n",
            vhd.display(),
            vhd.display()
        ));
        assert!(ok, "diskpart falló:\n{salida}");
        let disco = PathBuf::from(format!("{letra}:\\"));
        let t = Instant::now();
        while !disco.exists() {
            assert!(t.elapsed() < Duration::from_secs(20), "la letra no aparece");
            std::thread::sleep(Duration::from_millis(100));
        }
        let (libre, total) = atmosphere_platform::volumen::espacio_libre(&disco).unwrap();
        let reserva = atmosphere_core::comprobar::reserva(total);
        assert!(libre > reserva, "recién creado hay espacio de sobra");
        r.ok(&format!(
            "{letra}: NTFS, {:.2} GB libres, reserva {:.2} GB",
            libre as f64 / 1e9,
            reserva as f64 / 1e9
        ));
        let raiz = disco.join("Datos");
        let clave = nombre_clave("espacio");
        let internas = Arc::new(Mutex::new(Vec::new()));
        let atm = disco.join(carpetas::CARPETA_INTERNA);
        let _limpieza = Limpieza {
            datos: datos.clone(),
            clave: clave.clone(),
            internas: internas.clone(),
            atmosphere_nueva: Some(atm),
        };

        r.paso("Una carpeta compartida en ese disco");
        let n = Nucleo::arrancar_en(&datos, &clave);
        match identidad_de_prueba(&n) {
            Ok(i) => r.dato("identidad", i),
            Err(e) => {
                println!("     ▲▲▲ SALTADO ▲▲▲ este equipo no puede guardar la identidad: {e}");
                return;
            }
        }
        escribir(&raiz.join("nota.txt"), b"nota 1\n");
        escribir(&raiz.join("informe.docx"), b"PK\x03\x04 informe 1");
        assert!(n.comprobar_carpeta(&raiz).unwrap().se_puede);
        let e = n.crear_carpeta_compartida_con("Datos", &[]).unwrap();
        let interna = espacio::carpeta_interna(&disco, &espacio::id_de_hex(&e.id).unwrap());
        internas.lock().unwrap().push(interna.clone());
        esperar_listo(&n, &e.id, Duration::from_secs(60));
        assert!(!info(&n, &e.id).vigilancia.sin_espacio);
        assert_eq!(n.novedades(), []);
        assert!(n.avisos().iter().all(|a| a.id != "A-11"));
        r.ok("leída y preparada; sin aviso de espacio");

        r.paso("Llenar el disco por debajo de la reserva (fuera de la carpeta compartida)");
        let (libre, _) = atmosphere_platform::volumen::espacio_libre(&disco).unwrap();
        let relleno = disco.join("relleno.bin");
        let cuanto = libre - reserva + 256 * 1024 * 1024;
        {
            let f = std::fs::File::create(&relleno).unwrap();
            f.set_len(cuanto).unwrap();
            // set_len en NTFS reserva sin escribir: se escribe el último MB para que cuente.
            use std::io::{Seek, SeekFrom, Write};
            let mut f = f;
            f.seek(SeekFrom::Start(cuanto - 1024 * 1024)).unwrap();
            f.write_all(&vec![1u8; 1024 * 1024]).unwrap();
            f.sync_all().unwrap();
        }
        let (libre, _) = atmosphere_platform::volumen::espacio_libre(&disco).unwrap();
        assert!(
            libre < reserva,
            "por debajo de la reserva: {libre} < {reserva}"
        );
        let (a11, t) = esperar(Duration::from_secs(40), "A-11", || {
            n.avisos().into_iter().find(|a| a.id == "A-11")
        });
        assert_eq!(a11.nivel, "peligro");
        assert!(a11.titulo.contains(&format!("{letra}:")), "{}", a11.titulo);
        assert!(a11.ver_espacio && a11.posponer && a11.texto_posponer == "Entendido");
        let i = info(&n, &e.id);
        assert!(i.vigilancia.sin_espacio);
        // Set R (HU-1.46): la barra de estado lo marca y se avisa una vez.
        let d = n.al_dia(Some(&e.id)).marco.disco.unwrap();
        assert_eq!((d.nombre, d.poco), (format!("{letra}:"), true));
        let v = n.novedades();
        assert_eq!(v.len(), 1, "{v:?}");
        assert_eq!(
            (v[0].tipo, v[0].titulo.clone()),
            ("poco_espacio", format!("Queda poco espacio en {letra}:"))
        );
        assert_eq!(n.novedades(), []);
        assert!(n
            .volumenes()
            .iter()
            .any(|v| v.raiz.starts_with(letra) && v.poco_espacio && v.con_carpetas));
        r.ok(&format!(
            "A-11 en {}: «{}»; la carpeta, «historial en pausa»; Ajustes › Discos lo marca",
            segundos(t),
            a11.titulo
        ));

        r.paso("Mientras falta espacio: los cambios se registran, sin copia");
        escribir(&raiz.join("nota.txt"), b"nota 2\n");
        guardar_como_word(&raiz.join("informe.docx"), b"PK\x03\x04 informe 2");
        escribir(&raiz.join("nuevo.txt"), b"nuevo\n");
        esperar_versiones(&interna, "nota.txt", 2, Duration::from_secs(60));
        esperar_versiones(&interna, "informe.docx", 2, Duration::from_secs(60));
        assert_eq!(versiones(&interna, "nota.txt")[1].1, "none");
        assert_eq!(
            versiones(&interna, "informe.docx")[1].1,
            "whole",
            "el enlace no ocupa"
        );
        let (avisos, _, _) = actividad_entera(
            &n,
            Some(&e.id),
            &FiltroVista {
                solo_avisos: true,
                ..filtro()
            },
        );
        assert_eq!(avisos.len(), 1);
        assert_eq!(
            (avisos[0].tipo.as_str(), avisos[0].elemento.as_str()),
            ("version_sin_copia", "nota.txt")
        );
        r.ok("nota.txt: v2 sin copia y en la actividad «contenido no conservado: falta espacio»; el documento, con su enlace");
        std::thread::sleep(Duration::from_secs(10));
        assert!(
            info(&n, &e.id).por_preparar >= 1,
            "la copia de nuevo.txt espera"
        );
        r.ok("nuevo.txt entra en la lista, y su primera copia espera a que haya espacio");
        n.posponer_aviso("A-11");
        assert!(n.avisos().iter().all(|a| a.id != "A-11"));
        r.ok("«Entendido» quita la franja mientras dure");

        r.paso("Liberar espacio: el aviso se va y se recupera la copia");
        std::fs::remove_file(&relleno).unwrap();
        let (_, t) = esperar(Duration::from_secs(40), "vuelve el espacio", || {
            (!info(&n, &e.id).vigilancia.sin_espacio).then_some(())
        });
        assert!(n.avisos().iter().all(|a| a.id != "A-11"));
        esperar(Duration::from_secs(30), "la copia recuperada", || {
            (versiones(&interna, "nota.txt")[1].1 == "chunks").then_some(())
        });
        esperar_listo(&n, &e.id, Duration::from_secs(60));
        assert_eq!(versiones(&interna, "nuevo.txt")[0].1, "chunks");
        assert_eq!(info(&n, &e.id).vigilancia.recuperadas, 1);
        r.ok(&format!(
            "en {}: sin aviso; la v2 de nota.txt (igual que el archivo) recupera su copia; nuevo.txt, preparado",
            segundos(t)
        ));
        escribir(&raiz.join("nota.txt"), b"nota 3\n");
        esperar_versiones(&interna, "nota.txt", 3, Duration::from_secs(60));
        assert_eq!(versiones(&interna, "nota.txt")[2].1, "chunks");
        assert!(comprobar(&n, &e.id).correcta);
        r.ok("los cambios siguientes vuelven a tener copia; el registro, correcto");
        drop(n);
        r.fin();
    }
}

/// Un millón de entradas de verdad (HU-1.37: «Verificar un millón de entradas tarda menos de
/// 30 segundos»). Solo con `-Extensas`.
#[test]
#[ignore = "prueba extensa del set I (D-74): .\\pruebas -Completas 1i -Extensas"]
fn fase1_set_i_extensa_un_millon_de_entradas() {
    let mut r = Relato::empezar(
        "Set I (extensa)",
        "Set I de la fase 1 · comprobar un millón de entradas del registro (HU-1.37)",
    );
    let dir = CarpetaDePrueba::nueva("fase1-set-i-millon").unwrap();
    let datos = dir.ruta().join("datos");
    let raiz = dir.ruta().join("Masivo");
    std::fs::create_dir_all(&datos).unwrap();
    std::fs::create_dir_all(&raiz).unwrap();
    let vol = carpetas::volumen_de(dir.ruta()).unwrap();
    let atm = vol.raiz.join(carpetas::CARPETA_INTERNA);
    let clave = nombre_clave("millon");
    let internas = Arc::new(Mutex::new(Vec::new()));
    let _limpieza = Limpieza {
        datos: datos.clone(),
        clave: clave.clone(),
        internas: internas.clone(),
        atmosphere_nueva: (!atm.exists()).then(|| atm.clone()),
    };
    r.paso("Arrancar la app y crear la carpeta");
    let n = Nucleo::arrancar_en(&datos, &clave);
    match identidad_de_prueba(&n) {
        Ok(i) => r.dato("identidad", i),
        Err(e) => {
            println!("     ▲▲▲ SALTADO ▲▲▲ este equipo no puede guardar la identidad: {e}");
            return;
        }
    }
    let publica = publica(&datos);
    escribir(&raiz.join("leeme.txt"), b"un millon\n");
    assert!(n.comprobar_carpeta(&raiz).unwrap().se_puede);
    let e = n.crear_carpeta_compartida_con("Masivo", &[]).unwrap();
    let interna = espacio::carpeta_interna(&vol.raiz, &espacio::id_de_hex(&e.id).unwrap());
    internas.lock().unwrap().push(interna.clone());
    esperar_listo(&n, &e.id, Duration::from_secs(60));
    n.cambiar_reglas_con_rafagas(&e.id, &[("lote/".into(), "versionar".into(), Some(0))])
        .unwrap();
    r.ok("carpeta creada, con «nunca agrupar» en lote/");

    r.paso("Un millón de entradas: 10 000 textos cambiados 100 veces");
    let t = generar_entradas(&r, &n, &e.id, &raiz, &interna, "lote", 10_000, 100);
    let (en_registro, _) = registro_total(&interna);
    assert!(en_registro >= 1_000_000, "{en_registro}");
    r.ok(&format!(
        "{en_registro} entradas de verdad en {}",
        segundos(t)
    ));

    r.paso("«Comprobar el registro»: menos de 30 s");
    esperar(Duration::from_secs(120), "todo cubierto", || {
        (cubierta(&interna) == registro_total(&interna).0).then_some(())
    });
    let c = comprobar(&n, &e.id);
    assert!(c.correcta, "{c:?}");
    assert_eq!(c.entradas, u64::try_from(en_registro).unwrap());
    assert!(c.ms < 30_000, "{} ms", c.ms);
    assert_eq!(comprobar_firmas(&interna, &publica) as u64, c.puntos);
    r.ok(&format!(
        "{} entradas y {} puntos firmados en {:.1} s",
        c.entradas,
        c.puntos,
        c.ms as f64 / 1000.0
    ));
    drop(n);
    r.fin();
}
