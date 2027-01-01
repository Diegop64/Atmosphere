//! Batería de integración del set J de la fase 1 (`D-74`): renombrar y mover.
//!
//! - **HU-1.22**: renombrar y mover desde fuera de la app (como el Explorador, con
//!   `MoveFileEx`/`rename`) conserva el historial; una carpeta con 1 000 archivos se mueve
//!   en menos de 5 s como **un** cambio; con la app cerrada también se reconoce.
//! - **HU-1.23**: crear carpetas, renombrar y mover desde la app, que lo hace en el disco y
//!   lo ve el Explorador; nombres repetidos sin distinguir mayúsculas (P-14: `Straße` y
//!   `STRASSE`); rutas de más de 200; una carpeta dentro de sí misma; «Deshacer».
//! - **HU-1.24**: nombres que no valen en otros sistemas: al escribirlos en la app se
//!   rechazan con una propuesta (A-12); creados fuera (con `\\?\` en Windows: `CON.txt`,
//!   `informe.`, 200 «ñ»), quedan marcados y solo locales, y aceptar la propuesta los
//!   corrige en el disco.
//! - La **migración 7** de una carpeta compartida antigua, de verdad: se lleva la base a la
//!   forma de la versión 6 con la app cerrada y, al abrirla, la clave de cada nombre y las
//!   marcas se rehacen.
//!
//! **Sin atajos:** los cambios «de fuera» los hace este test en el disco y la app los recoge
//! con su vigilancia; los de la app, por los mismos comandos que usa la ventana
//! (`atmosphere_app::nucleo`), y se comprueban en el disco. La identidad es la del chip.
//! Al terminar se borra todo, también si el test falla.
//!
//! ```text
//! .\pruebas -Completas 1j
//! cargo test --release -p atmosphere-app --test fase1_set_j -- --ignored --nocapture --test-threads=1
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::too_many_lines)]

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atmosphere_app::nucleo::{EntradaVista, FiltroVista, InfoArranque, InfoEspacio, Nucleo};
use atmosphere_core::db::rusqlite::{params, Connection};
use atmosphere_core::espacio::{self, Lector};
use atmosphere_core::nombres;
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_platform::carpetas;

// ── Relato en la consola ────────────────────────────────────────────────────────────────

struct Relato {
    paso: u32,
    inicio_paso: Instant,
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
            inicio_paso: Instant::now(),
            nombre,
        }
    }

    fn paso(&mut self, que: &str) {
        self.tiempo_del_paso();
        self.paso += 1;
        self.inicio_paso = Instant::now();
        println!();
        println!("[{:>2}] {que}", self.paso);
    }

    fn ok(&self, que: &str) {
        println!("     ✓ {que}");
    }

    fn dato(&self, clave: &str, valor: impl std::fmt::Display) {
        println!("     · {clave}: {valor}");
    }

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
        println!(" {}: {} pasos, todo correcto.", self.nombre, self.paso);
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

fn nombre_clave() -> String {
    format!("Atmosphere-test-set-j-{}", std::process::id())
}

fn info(n: &Nucleo, id: &str) -> InfoEspacio {
    n.espacios().into_iter().find(|e| e.id == id).unwrap()
}

fn esperar<T>(limite: Duration, que: &str, mut f: impl FnMut() -> Option<T>) -> (T, Duration) {
    let t = Instant::now();
    loop {
        if let Some(x) = f() {
            return (x, t.elapsed());
        }
        assert!(t.elapsed() < limite, "no llega: {que}");
        std::thread::sleep(Duration::from_millis(25));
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
        Duration::from_secs(120),
        "nada pendiente en la vigilancia",
        || {
            let v = info(n, id).vigilancia;
            (v.activa && v.pendientes == 0).then_some(())
        },
    );
}

fn esperar_arranque(n: &Nucleo, id: &str) -> InfoArranque {
    esperar(
        Duration::from_secs(120),
        "lectura completa del arranque",
        || {
            info(n, id)
                .vigilancia
                .arranque
                .filter(|a| a.ms_lectura.is_some())
        },
    )
    .0
}

/// La ruta con `\\?\` en Windows: así se crean nombres que Windows no deja crear por la vía
/// normal (`CON.txt`, `informe.`), como hacen otros programas, el WSL o una copia de un Mac.
fn literal(p: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let s = p.to_string_lossy().replace('/', "\\");
        if s.starts_with(r"\\?\") {
            PathBuf::from(s)
        } else {
            PathBuf::from(format!(r"\\?\{s}"))
        }
    }
    #[cfg(not(windows))]
    {
        p.to_path_buf()
    }
}

fn escribir(ruta: &Path, datos: &[u8]) {
    std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    std::fs::write(literal(ruta), datos).unwrap();
}

/// Renombra como el Explorador (`MoveFileEx` en Windows, `rename` en los demás).
fn renombrar_fuera(raiz: &Path, desde: &str, hacia: &str) {
    std::fs::rename(literal(&raiz.join(desde)), literal(&raiz.join(hacia))).unwrap();
}

fn existe(raiz: &Path, rel: &str) -> bool {
    std::fs::symlink_metadata(literal(&raiz.join(rel))).is_ok()
}

/// Si el nombre exacto está en el disco (en Windows y macOS, abrir «A» encuentra «a»).
fn existe_tal_cual(raiz: &Path, rel: &str) -> bool {
    let (padre, nombre) = rel.rsplit_once('/').unwrap_or(("", rel));
    std::fs::read_dir(literal(&raiz.join(padre)))
        .unwrap()
        .flatten()
        .any(|e| e.file_name().to_string_lossy() == nombre)
}

fn segundos(d: Duration) -> String {
    format!("{:.2} s", d.as_secs_f64())
}

fn id_de(interna: &Path, ruta: &str) -> Option<String> {
    Lector::abrir(interna)
        .unwrap()
        .id_de_ruta(ruta)
        .unwrap()
        .map(|i| espacio::hex_id(&i))
}

fn esperar_en(interna: &Path, ruta: &str, id: &str, limite: Duration) -> Duration {
    esperar(limite, &format!("{ruta} con su file_id de antes"), || {
        (id_de(interna, ruta).as_deref() == Some(id)).then_some(())
    })
    .1
}

fn versiones(interna: &Path, ruta: &str) -> usize {
    let l = Lector::abrir(interna).unwrap();
    let id = l.id_de_ruta(ruta).unwrap().unwrap();
    l.versiones(&id).unwrap().len()
}

/// file_id de todo lo que hay dentro de una carpeta, por nombre.
fn ids_dentro(interna: &Path, carpeta: &str) -> BTreeMap<String, String> {
    let l = Lector::abrir(interna).unwrap();
    let c = l.id_de_ruta(carpeta).unwrap().unwrap();
    let mut st = l
        .conexion()
        .prepare("SELECT name, file_id FROM entries WHERE parent_id = ?1 AND deleted = 0")
        .unwrap();
    st.query_map(params![&c[..]], |f| {
        Ok((f.get::<_, String>(0)?, f.get::<_, Vec<u8>>(1)?))
    })
    .unwrap()
    .map(|x| {
        let (n, id) = x.unwrap();
        (n, espacio::hex_id(&id.try_into().unwrap()))
    })
    .collect()
}

fn registro(interna: &Path, accion: &str) -> Vec<String> {
    let l = Lector::abrir(interna).unwrap();
    let mut st = l
        .conexion()
        .prepare("SELECT coalesce(target, '') FROM log WHERE action = ?1 ORDER BY id")
        .unwrap();
    st.query_map(params![accion], |f| f.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn actividad(n: &Nucleo, espacio: &str) -> Vec<EntradaVista> {
    let mut v = Vec::new();
    let mut desde: Option<BTreeMap<String, i64>> = None;
    loop {
        let p = n
            .actividad(Some(espacio), &FiltroVista::default(), desde.as_ref())
            .unwrap();
        v.extend(p.entradas);
        match p.siguiente {
            Some(s) => desde = Some(s),
            None => break,
        }
    }
    v
}

fn hay_en_actividad(v: &[EntradaVista], tipo: &str, elemento: &str, marca: &str) -> bool {
    v.iter()
        .any(|x| x.tipo == tipo && x.elemento == elemento && x.marca.as_deref() == Some(marca))
}

/// Las filas de una carpeta, por nombre: (estado, versiones, nombre no válido).
fn filas(
    n: &Nucleo,
    espacio: &str,
    interna: &Path,
    carpeta: &str,
) -> HashMap<String, (String, Option<u64>, bool, String)> {
    let c = if carpeta.is_empty() {
        String::new()
    } else {
        id_de(interna, carpeta).unwrap()
    };
    n.listar(espacio, &c, "nombre", false, 0, 2000)
        .unwrap()
        .filas
        .into_iter()
        .map(|f| {
            (
                f.nombre.clone(),
                (f.estado.to_string(), f.versiones, f.nombre_no_valido, f.id),
            )
        })
        .collect()
}

/// Lo que la lista tiene por problema de cada nombre (`name_problem`, `shareable`).
fn marca(interna: &Path, ruta: &str) -> (Option<String>, bool) {
    let l = Lector::abrir(interna).unwrap();
    let id = l.id_de_ruta(ruta).unwrap().unwrap();
    l.conexion()
        .query_row(
            "SELECT name_problem, shareable FROM entries WHERE file_id = ?1",
            params![&id[..]],
            |f| Ok((f.get(0)?, f.get(1)?)),
        )
        .unwrap()
}

/// Todo el catálogo cuadra con las reglas del set J: la clave de cada nombre es la de P-14,
/// el motivo es el del nombre o un choque con otro más antiguo de su carpeta, y lo marcado
/// es solo local. Devuelve (entradas, marcadas).
fn catalogo_coherente(interna: &Path) -> (usize, usize) {
    let l = Lector::abrir(interna).unwrap();
    let mut st = l
        .conexion()
        .prepare(
            "SELECT file_id, parent_id, name, name_key, name_problem, shareable FROM entries
              WHERE deleted = 0 ORDER BY file_id",
        )
        .unwrap();
    type Fila = (
        Vec<u8>,
        Option<Vec<u8>>,
        String,
        String,
        Option<String>,
        bool,
    );
    let filas: Vec<Fila> = st
        .query_map([], |f| {
            Ok((
                f.get(0)?,
                f.get(1)?,
                f.get(2)?,
                f.get(3)?,
                f.get(4)?,
                f.get(5)?,
            ))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let mut ganadoras: HashMap<(Vec<u8>, String), Vec<u8>> = HashMap::new();
    let mut marcadas = 0;
    for (id, padre, nombre, clave, problema, compartible) in &filas {
        assert_eq!(*clave, nombres::clave(nombre), "clave de «{nombre}»");
        let Some(padre) = padre else { continue };
        assert_eq!(
            *compartible,
            problema.is_none(),
            "«{nombre}»: compartible ⇔ sin motivo"
        );
        match nombres::codigo_de_problema(nombre) {
            Some(c) => assert_eq!(problema.as_deref(), Some(c), "motivo de «{nombre}»"),
            None => {
                let k = (padre.clone(), clave.clone());
                match ganadoras.get(&k) {
                    // Hay otro compartible más antiguo con su clave: choca.
                    Some(_) => assert_eq!(problema.as_deref(), Some("choque"), "«{nombre}»"),
                    None => {
                        if problema.is_none() {
                            ganadoras.insert(k, id.clone());
                        } else {
                            // Marcado como choque: tiene que haber uno compartible con su
                            // clave (el que lo era cuando llegó).
                            assert_eq!(problema.as_deref(), Some("choque"), "«{nombre}»");
                            let otro = filas.iter().any(|o| {
                                o.1.as_ref() == Some(padre) && o.3 == *clave && o.4.is_none()
                            });
                            assert!(otro, "«{nombre}» choca, pero con nadie");
                        }
                    }
                }
            }
        }
        if problema.is_some() {
            marcadas += 1;
        }
    }
    (filas.len(), marcadas)
}

// ── La batería ──────────────────────────────────────────────────────────────────────────

#[test]
#[ignore = "batería del set J de la fase 1 (D-74): .\\pruebas -Completas 1j"]
fn fase1_set_j_renombrar_y_mover() {
    let mut r = Relato::empezar(
        "Set J",
        "Set J de la fase 1 · renombrar y mover (HU-1.22, HU-1.23, HU-1.24)",
    );
    let dir = CarpetaDePrueba::nueva("fase1-set-j").unwrap();
    let datos = dir.ruta().join("datos");
    let raiz = dir.ruta().join("Proyectos");
    std::fs::create_dir_all(&datos).unwrap();
    let vol = carpetas::volumen_de(dir.ruta()).unwrap();
    let atm = vol.raiz.join(carpetas::CARPETA_INTERNA);
    let clave = nombre_clave();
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
    match n.crear_identidad("Equipo de prueba · set J") {
        Ok(i) => r.dato("identidad", format!("{} ({})", i.huella, i.almacen)),
        Err(e) if e.contains("no compatible") => {
            println!();
            println!("     ▲▲▲ SALTADO ▲▲▲ este equipo no puede guardar la identidad: {e}");
            println!("     Esta batería NO cuenta como pasada en este equipo.");
            return;
        }
        Err(e) => panic!("no se pudo crear la identidad: {e}"),
    }

    // 2 ─────────────────────────────────────────────────────────────────────────────────
    r.paso(
        "Crear una carpeta compartida con un texto, una carpeta «docs» y 1 000 archivos en «lote»",
    );
    escribir(&raiz.join("informe.txt"), b"informe v1\n");
    escribir(&raiz.join("nota.txt"), b"nota\n");
    escribir(&raiz.join("docs/leeme.txt"), b"leeme\n");
    for i in 0..1000 {
        escribir(
            &raiz.join(format!("lote/f{i:04}.txt")),
            format!("archivo {i}\n").as_bytes(),
        );
    }
    assert!(n.comprobar_carpeta(&raiz).unwrap().se_puede);
    let e = n.crear_carpeta_compartida_con("Proyectos", &[]).unwrap();
    let interna = espacio::carpeta_interna(&vol.raiz, &espacio::id_de_hex(&e.id).unwrap());
    internas.lock().unwrap().push(interna.clone());
    let i = esperar_listo(&n, &e.id, Duration::from_secs(300));
    assert_eq!(i.archivos, 1003);
    r.ok(&format!(
        "leída y preparada: {} archivos, {} carpetas",
        i.archivos, i.carpetas
    ));
    let version: i64 = Lector::abrir(&interna)
        .unwrap()
        .conexion()
        .query_row("PRAGMA user_version", [], |f| f.get(0))
        .unwrap();
    assert_eq!(version, 9);
    r.ok("la lista nace con el esquema 9 (clave de P-14 y motivo de cada nombre)");

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Tres versiones de «informe.txt» guardadas desde fuera");
    for v in 2..=3 {
        std::thread::sleep(Duration::from_millis(30));
        escribir(
            &raiz.join("informe.txt"),
            format!("informe v{v}\n").as_bytes(),
        );
        esperar(Duration::from_secs(60), "versión nueva", || {
            (versiones(&interna, "informe.txt") == v).then_some(())
        });
    }
    let id_informe = id_de(&interna, "informe.txt").unwrap();
    r.ok("«informe.txt» con 3 versiones");

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.22: renombrarlo como el Explorador conserva sus 3 versiones");
    let crear_antes = registro(&interna, "crear").len();
    renombrar_fuera(&raiz, "informe.txt", "informe final.txt");
    let t = esperar_en(
        &interna,
        "informe final.txt",
        &id_informe,
        Duration::from_secs(30),
    );
    esperar_quieta(&n, &e.id);
    assert_eq!(versiones(&interna, "informe final.txt"), 3);
    assert_eq!(id_de(&interna, "informe.txt"), None);
    let f = filas(&n, &e.id, &interna, "");
    assert_eq!(f["informe final.txt"].1, Some(3));
    assert_eq!(f["informe final.txt"].0, "Al día");
    assert_eq!(
        registro(&interna, "crear").len(),
        crear_antes,
        "sin altas nuevas"
    );
    let act = actividad(&n, &e.id);
    assert!(hay_en_actividad(
        &act,
        "renombrado",
        "informe final.txt",
        "informe.txt"
    ));
    let h = n.historial(&e.id, &id_informe).unwrap();
    assert_eq!(h.versiones.len(), 3);
    assert!(
        h.eventos
            .iter()
            .any(|x| x.texto == "Renombrado de «informe.txt» a «informe final.txt»"),
        "{:?}",
        h.eventos
    );
    r.ok(&format!(
        "mismo archivo con su nombre nuevo en {} y sus 3 versiones; actividad «renombrado» (no un borrado y un alta); historial: «Renombrado de \"informe.txt\" a \"informe final.txt\"»",
        segundos(t)
    ));

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.22: moverlo a otra carpeta conserva el historial");
    renombrar_fuera(&raiz, "informe final.txt", "docs/informe final.txt");
    let t = esperar_en(
        &interna,
        "docs/informe final.txt",
        &id_informe,
        Duration::from_secs(30),
    );
    esperar_quieta(&n, &e.id);
    assert_eq!(versiones(&interna, "docs/informe final.txt"), 3);
    let act = actividad(&n, &e.id);
    assert!(hay_en_actividad(
        &act,
        "movido",
        "docs/informe final.txt",
        "informe final.txt"
    ));
    let h = n.historial(&e.id, &id_informe).unwrap();
    assert!(h
        .eventos
        .iter()
        .any(|x| x.texto == "Movido de la carpeta compartida a «docs»"));
    r.ok(&format!(
        "en «docs» en {}, con sus 3 versiones; actividad «movido»; historial «Movido de la carpeta compartida a \"docs\"»",
        segundos(t)
    ));

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.22: mover «lote» (1 000 archivos) a una carpeta nueva, «archivo/lote 2026»");
    let antes = ids_dentro(&interna, "lote");
    assert_eq!(antes.len(), 1000);
    let id_lote = id_de(&interna, "lote").unwrap();
    let mover_antes = registro(&interna, "mover").len();
    let crear_antes = registro(&interna, "crear").len();
    let t0 = Instant::now();
    std::fs::create_dir(raiz.join("archivo")).unwrap();
    renombrar_fuera(&raiz, "lote", "archivo/lote 2026");
    esperar_en(
        &interna,
        "archivo/lote 2026",
        &id_lote,
        Duration::from_secs(30),
    );
    let tarda = t0.elapsed();
    r.dato(
        "desde el renombrado hasta verla en su sitio",
        segundos(tarda),
    );
    assert!(tarda < Duration::from_secs(5), "{tarda:?}");
    esperar_quieta(&n, &e.id);
    let despues = ids_dentro(&interna, "archivo/lote 2026");
    assert_eq!(
        despues, antes,
        "los mismos 1 000 archivos, con los mismos file_id"
    );
    let mal: i64 = Lector::abrir(&interna)
        .unwrap()
        .conexion()
        .query_row(
            "SELECT count(*) FROM disk_state WHERE status <> 'ok'",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(mal, 0, "nada «no está en el disco»");
    let movidos = registro(&interna, "mover");
    assert_eq!(movidos.len(), mover_antes + 1, "{movidos:?}");
    assert_eq!(movidos.last().unwrap(), "lote → archivo/lote 2026");
    let creados = registro(&interna, "crear");
    assert_eq!(creados[crear_antes..], ["archivo"], "solo la carpeta nueva");
    assert_eq!(versiones(&interna, "archivo/lote 2026/f0500.txt"), 1);
    r.ok(&format!(
        "en su sitio en {} (< 5 s); un solo cambio en el registro («lote → archivo/lote 2026»), los 1 000 con su file_id y su historial, ninguno «no está en el disco»",
        segundos(tarda)
    ));

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.22 con la app cerrada: renombrar «docs», cambiar mayúsculas de «nota.txt» y sacar un archivo del lote");
    let id_docs = id_de(&interna, "docs").unwrap();
    let id_nota = id_de(&interna, "nota.txt").unwrap();
    let id_f0 = id_de(&interna, "archivo/lote 2026/f0000.txt").unwrap();
    drop(n);
    renombrar_fuera(&raiz, "docs", "Documentos");
    renombrar_fuera(&raiz, "nota.txt", "Nota.txt");
    renombrar_fuera(&raiz, "archivo/lote 2026/f0000.txt", "f0000.txt");
    n = Nucleo::arrancar_en(&datos, &clave);
    let a = esperar_arranque(&n, &e.id);
    r.dato("cómo se recogió", &a.texto);
    esperar_listo(&n, &e.id, Duration::from_secs(120));
    esperar_quieta(&n, &e.id);
    assert_eq!(
        id_de(&interna, "Documentos").as_deref(),
        Some(id_docs.as_str())
    );
    assert_eq!(
        id_de(&interna, "Nota.txt").as_deref(),
        Some(id_nota.as_str())
    );
    assert_eq!(
        id_de(&interna, "f0000.txt").as_deref(),
        Some(id_f0.as_str())
    );
    assert_eq!(
        id_de(&interna, "Documentos/informe final.txt").as_deref(),
        Some(id_informe.as_str())
    );
    let act = actividad(&n, &e.id);
    assert!(hay_en_actividad(&act, "renombrado", "Documentos", "docs"));
    assert!(hay_en_actividad(&act, "renombrado", "Nota.txt", "nota.txt"));
    assert!(hay_en_actividad(
        &act,
        "movido",
        "f0000.txt",
        "archivo/lote 2026/f0000.txt"
    ));
    r.ok("los tres se reconocen al abrir: «docs» → «Documentos» (con lo de dentro), «nota.txt» → «Nota.txt», y f0000.txt sacado del lote");

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.23: crear una carpeta, renombrar y mover desde la app (y verlo en el disco)");
    let nueva = n.nueva_carpeta(&e.id, "", "Entregas").unwrap();
    assert!(raiz.join("Entregas").is_dir());
    let id_entregas = nueva.ids[0].clone();
    assert_eq!(
        id_de(&interna, "Entregas").as_deref(),
        Some(id_entregas.as_str())
    );
    r.ok(&format!(
        "«Entregas» creada en el disco; aviso «{}»",
        nueva.aviso
    ));
    let id_f1 = id_de(&interna, "archivo/lote 2026/f0001.txt").unwrap();
    let ren = n.renombrar(&e.id, &id_f1, "primero.txt").unwrap();
    assert!(existe_tal_cual(&raiz, "archivo/lote 2026/primero.txt"));
    assert!(!existe(&raiz, "archivo/lote 2026/f0001.txt"));
    r.ok(&format!("renombrado en el disco; aviso «{}»", ren.aviso));
    let mov = n
        .mover(&e.id, std::slice::from_ref(&id_f1), &id_entregas)
        .unwrap();
    assert!(existe_tal_cual(&raiz, "Entregas/primero.txt"));
    assert_eq!(
        id_de(&interna, "Entregas/primero.txt").as_deref(),
        Some(id_f1.as_str())
    );
    r.ok(&format!("movido en el disco; aviso «{}»", mov.aviso));
    // Lo que avisa la vigilancia de los propios cambios ya cuadra: nada más en el registro.
    std::thread::sleep(Duration::from_secs(3));
    esperar_quieta(&n, &e.id);
    let suyos: Vec<String> = registro(&interna, "mover")
        .into_iter()
        .filter(|t| t.contains("primero.txt"))
        .collect();
    assert_eq!(
        suyos,
        [
            "archivo/lote 2026/f0001.txt → archivo/lote 2026/primero.txt",
            "archivo/lote 2026/primero.txt → Entregas/primero.txt"
        ]
    );
    assert!(!registro(&interna, "crear")
        .iter()
        .any(|t| t.contains("primero")));
    r.ok("en el registro, una entrada por acción; la vigilancia no repite nada ni da altas");
    assert_eq!(versiones(&interna, "Entregas/primero.txt"), 1);
    r.ok("el historial se conserva");

    // 9 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.23: lo que no se puede (nombre repetido sin distinguir mayúsculas, dentro de sí misma, ruta larga)");
    let id_f2 = id_de(&interna, "f0000.txt").unwrap();
    let e1 = n.renombrar(&e.id, &id_f2, "NOTA.TXT").unwrap_err();
    assert_eq!(e1, "Ya hay un elemento llamado «Nota.txt» aquí.");
    r.ok(&format!("«NOTA.TXT» junto a «Nota.txt»: «{e1}»"));
    n.renombrar(&e.id, &id_f2, "Straße.txt").unwrap();
    let e2 = n.renombrar(&e.id, &id_nota, "STRASSE.TXT").unwrap_err();
    assert_eq!(e2, "Ya hay un elemento llamado «Straße.txt» aquí.");
    r.ok(&format!(
        "«STRASSE.TXT» junto a «Straße.txt» (P-14, plegado completo): «{e2}»"
    ));
    let cafe_nfd = "Cafe\u{301}.txt";
    n.renombrar(&e.id, &id_f2, "Caf\u{e9}.txt").unwrap();
    let e3 = n.renombrar(&e.id, &id_nota, cafe_nfd).unwrap_err();
    assert!(e3.starts_with("Ya hay un elemento llamado «Caf"), "{e3}");
    r.ok("«Café» con el acento suelto (NFD) junto a «Café» de una pieza (NFC): rechazado");
    let id_archivo = id_de(&interna, "archivo").unwrap();
    let id_lote2 = id_de(&interna, "archivo/lote 2026").unwrap();
    let e4 = n
        .mover(&e.id, std::slice::from_ref(&id_archivo), &id_lote2)
        .unwrap_err();
    assert_eq!(e4, "Una carpeta no se puede mover dentro de sí misma.");
    r.ok(&format!("«archivo» dentro de «archivo/lote 2026»: «{e4}»"));
    let id_f3 = id_de(&interna, "archivo/lote 2026/f0003.txt").unwrap();
    let largo = format!("{}.txt", "a".repeat(190));
    let e5 = n.renombrar(&e.id, &id_f3, &largo).unwrap_err();
    assert!(
        e5.starts_with("La ruta quedaría demasiado larga (212 caracteres"),
        "{e5}"
    );
    r.ok(&format!("un nombre de 194 en «archivo/lote 2026»: «{e5}»"));
    let id_doc = id_de(&interna, "Documentos").unwrap();
    let e6 = n
        .mover(&e.id, std::slice::from_ref(&id_doc), &id_lote2)
        .err();
    assert!(e6.is_none(), "«Documentos» cabe: {e6:?}");
    n.mover(&e.id, std::slice::from_ref(&id_doc), "").unwrap();
    assert!(raiz.join("Documentos").is_dir());
    r.ok("y lo que sí cabe se mueve (y vuelve)");
    for (que, ruta) in [
        ("Nota.txt", "Nota.txt"),
        ("f0003.txt", "archivo/lote 2026/f0003.txt"),
    ] {
        assert!(existe_tal_cual(&raiz, ruta), "{que} sigue en el disco");
    }

    // 10 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Deshacer (Ctrl+Z): un renombrado y una carpeta nueva, como cambios nuevos");
    let antes_seq = info(&n, &e.id).vigilancia.grupos;
    let _ = antes_seq;
    n.renombrar(&e.id, &id_nota, "Notas de la reunión.txt")
        .unwrap();
    assert!(existe_tal_cual(&raiz, "Notas de la reunión.txt"));
    let d = n.deshacer().unwrap().unwrap();
    assert!(existe_tal_cual(&raiz, "Nota.txt"));
    assert!(!existe(&raiz, "Notas de la reunión.txt"));
    assert_eq!(
        id_de(&interna, "Nota.txt").as_deref(),
        Some(id_nota.as_str())
    );
    assert_eq!(
        registro(&interna, "mover").last().unwrap(),
        "Notas de la reunión.txt → Nota.txt"
    );
    r.ok(&format!(
        "«{}»: vuelve a «Nota.txt» en el disco, y queda en el registro",
        d.aviso
    ));
    // Desde el set S (HU-1.47) se recuerdan las 20 últimas: lo siguiente es lo de antes.
    assert_eq!(n.por_deshacer().unwrap().que, "mover «Documentos»");
    let v = n.nueva_carpeta(&e.id, &id_entregas, "Vacía").unwrap();
    assert!(raiz.join("Entregas/Vacía").is_dir());
    let d = n.deshacer().unwrap().unwrap();
    assert!(!existe(&raiz, "Entregas/Vacía"));
    assert_eq!(id_de(&interna, "Entregas/Vacía"), None);
    // Desde el set K, con la marca «(deshecha)»: no sale en la papelera (D-85).
    assert_eq!(
        registro(&interna, "borrar").last().unwrap(),
        "Entregas/Vacía (deshecha)"
    );
    assert!(!n
        .papelera(&e.id)
        .unwrap()
        .filas
        .iter()
        .any(|f| f.nombre == "Vacía"));
    r.ok(&format!(
        "«{}»: la carpeta {} se quita del disco y de la lista (en el registro, «borrar» «(deshecha)», sin ir a la papelera)",
        d.aviso, v.ids[0]
    ));
    let v = n.nueva_carpeta(&e.id, &id_entregas, "Con algo").unwrap();
    escribir(&raiz.join("Entregas/Con algo/dentro.txt"), b"x\n");
    let e7 = n.deshacer().unwrap_err();
    assert_eq!(e7, "La carpeta ya tiene algo dentro: no se deshace.");
    assert!(raiz.join("Entregas/Con algo/dentro.txt").exists());
    r.ok(&format!(
        "una carpeta nueva que ya tiene algo no se deshace: «{e7}» ({})",
        v.ids[0]
    ));
    esperar_quieta(&n, &e.id);

    // 11 ────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.24: un nombre no válido escrito en la app se rechaza con una propuesta (A-12)");
    for (nombre, propuesta) in [
        ("acta: final.txt", "acta_ final.txt"),
        ("¿qué?.txt", "¿qué_.txt"),
        ("CON", "CON_"),
        ("nul.txt", "nul_.txt"),
        ("informe.", "informe"),
        ("ARCHIV~1.TXT", "ARCHIV_1.TXT"),
    ] {
        let c = n
            .comprobar_nombre(&e.id, "", &id_nota, nombre)
            .unwrap()
            .expect("no vale");
        assert_eq!(c.propuesta.as_deref(), Some(propuesta), "{nombre}");
        let err = n.renombrar(&e.id, &id_nota, nombre).unwrap_err();
        assert!(
            err.starts_with("Este nombre no vale en todos tus equipos: "),
            "{err}"
        );
        assert!(
            err.ends_with(&format!("Propuesta: «{propuesta}».")),
            "{err}"
        );
        r.ok(&format!("«{nombre}» → {err}"));
        assert!(existe_tal_cual(&raiz, "Nota.txt"), "no se toca");
    }
    assert!(n
        .comprobar_nombre(&e.id, "", &id_nota, "Acta final.txt")
        .unwrap()
        .is_none());

    // 12 ────────────────────────────────────────────────────────────────────────────────
    r.paso(
        "HU-1.24: nombres no válidos creados fuera quedan marcados, solo locales y con propuesta",
    );
    let mut fuera: Vec<(&str, String, &str)> = vec![
        ("CON.txt", "CON_.txt".into(), "reservado"),
        ("informe.", "informe".into(), "final"),
        (
            "vacaciones\u{202E}gpj.exe",
            "vacacionesgpj.exe".into(),
            "invisibles",
        ),
        ("raros/Straße.txt", "Straße.txt".into(), ""),
        ("raros/STRASSE.txt", "STRASSE (2).txt".into(), "choque"),
    ];
    let largo_nombre = format!("{}.txt", "ñ".repeat(200));
    if cfg!(windows) {
        // NTFS admite 255 UTF-16: 200 «ñ» caben (404 bytes en UTF-8, que APFS no admite).
        fuera.push((&largo_nombre, String::new(), "largo"));
    } else {
        fuera.push(("acta: final.txt", "acta_ final.txt".into(), "caracter"));
    }
    for (ruta, _, _) in &fuera {
        escribir(&raiz.join(ruta), b"creado fuera\n");
        // Uno a uno: el que choca llega después del que ya estaba.
        esperar(
            Duration::from_secs(60),
            &format!("{ruta} en la lista"),
            || id_de(&interna, ruta).map(|_| ()),
        );
    }
    esperar_quieta(&n, &e.id);
    let raiz_f = filas(&n, &e.id, &interna, "");
    let raros_f = filas(&n, &e.id, &interna, "raros");
    for (ruta, propuesta, codigo) in &fuera {
        let (carpeta, nombre) = ruta.rsplit_once('/').unwrap_or(("", ruta));
        let f = if carpeta.is_empty() {
            &raiz_f
        } else {
            &raros_f
        };
        let (estado, _, no_valido, id) = &f[nombre];
        let (motivo, compartible) = marca(&interna, ruta);
        if codigo.is_empty() {
            assert!(!no_valido && compartible && motivo.is_none(), "{ruta}");
            r.ok(&format!("«{ruta}»: vale ({estado})"));
            continue;
        }
        assert!(no_valido, "{ruta}");
        assert_eq!(estado, "Nombre no válido en otros equipos");
        assert_eq!(
            (motivo.as_deref(), compartible),
            (Some(*codigo), false),
            "{ruta}"
        );
        let d = n.detalle(&e.id, id).unwrap();
        let aviso = d.nombre_no_valido.expect("V-02-E18");
        if propuesta.is_empty() {
            assert!(aviso.propuesta.len() <= 255 && aviso.propuesta.ends_with(".txt"));
            assert_eq!(nombres::motivo(&aviso.propuesta), None);
        } else {
            assert_eq!(aviso.propuesta, *propuesta, "{ruta}");
        }
        r.ok(&format!(
            "«{}»: marcado ({codigo}), solo local; «{}» → propone «{}»",
            nombre.chars().take(40).collect::<String>(),
            aviso.motivo,
            aviso.propuesta.chars().take(40).collect::<String>()
        ));
    }

    // 13 ────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.24: aceptar la propuesta lo renombra en el disco y quita la marca");
    for (ruta, _, codigo) in &fuera {
        if codigo.is_empty() {
            continue;
        }
        let id = id_de(&interna, ruta).unwrap();
        let aviso = n.detalle(&e.id, &id).unwrap().nombre_no_valido.unwrap();
        let (carpeta, nombre) = ruta.rsplit_once('/').unwrap_or(("", ruta));
        let hecho = n.renombrar(&e.id, &id, &aviso.propuesta).unwrap();
        let nueva_ruta = if carpeta.is_empty() {
            aviso.propuesta.clone()
        } else {
            format!("{carpeta}/{}", aviso.propuesta)
        };
        assert!(existe_tal_cual(&raiz, &nueva_ruta), "{nueva_ruta}");
        assert!(!existe_tal_cual(&raiz, ruta), "{ruta}");
        assert_eq!(
            (
                marca(&interna, &nueva_ruta).0,
                marca(&interna, &nueva_ruta).1
            ),
            (None, true)
        );
        assert_eq!(id_de(&interna, &nueva_ruta).as_deref(), Some(id.as_str()));
        r.ok(&format!(
            "«{}» → «{}» en el disco; ya vale en todos los equipos ({})",
            nombre.chars().take(30).collect::<String>(),
            aviso.propuesta.chars().take(30).collect::<String>(),
            hecho.aviso.chars().take(60).collect::<String>()
        ));
    }
    esperar_quieta(&n, &e.id);
    // Un choque que queda sin corregir (para la migración): Café en NFC y en NFD.
    escribir(&raiz.join("raros/Caf\u{e9}.txt"), b"nfc\n");
    esperar(Duration::from_secs(60), "Café (NFC)", || {
        id_de(&interna, "raros/Caf\u{e9}.txt").map(|_| ())
    });
    escribir(&raiz.join("raros/Cafe\u{301}.txt"), b"nfd\n");
    esperar(Duration::from_secs(60), "los dos Café", || {
        id_de(&interna, "raros/Cafe\u{301}.txt").map(|_| ())
    });
    esperar_quieta(&n, &e.id);
    assert_eq!(marca(&interna, "raros/Caf\u{e9}.txt"), (None, true));
    assert_eq!(
        marca(&interna, "raros/Cafe\u{301}.txt"),
        (Some("choque".into()), false)
    );
    r.ok("«Café» (NFC) y «Café» (NFD): el segundo queda marcado como choque, sin tocarlo");

    // 14 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Todo el catálogo cuadra: clave de P-14, motivos, choques, y la lectura completa no ve nada pendiente");
    let (entradas, marcadas) = catalogo_coherente(&interna);
    assert_eq!(marcadas, 1);
    r.ok(&format!("{entradas} entradas: la clave de cada una es la de P-14 y {marcadas} marcada (el Café NFD)"));
    let mut el = Vec::new();
    carpetas::recorrer_con(&raiz, "", 5_000, &|_, _| false, &mut |l| {
        el.extend(l);
        true
    })
    .unwrap();
    let elementos: Vec<_> = el
        .into_iter()
        .map(|x| atmosphere_core::cola::ElementoDisco {
            ruta: x.ruta,
            carpeta: x.carpeta,
            tamano: x.tamano,
            mtime_ns: x.mtime_ns,
            fs_id: x.fs_id,
            excluida: x.excluida,
        })
        .collect();
    let revisar = atmosphere_core::reconciliar::comparar_con_disco(
        Lector::abrir(&interna).unwrap().conexion(),
        &elementos,
    )
    .unwrap();
    assert!(revisar.is_empty(), "{revisar:?}");
    r.ok(&format!(
        "lectura completa: {} elementos en el disco, todos como en la lista",
        elementos.len()
    ));
    let c = n.comprobar_registro(Some(&e.id)).unwrap();
    assert!(c[0].resultado.correcta, "{:?}", c[0].resultado);
    r.ok(&format!(
        "registro correcto: {} entradas",
        c[0].resultado.entradas
    ));

    // 15 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Migración 7 de una carpeta compartida antigua: la base vuelve a la forma de la v6 con la app cerrada y se abre");
    drop(n);
    {
        let c = Connection::open(interna.join("space.sqlite")).unwrap();
        // Lo que hacía la v6: clave en minúsculas, sin motivo, todo compartible.
        c.create_scalar_function(
            "minusculas",
            1,
            atmosphere_core::db::rusqlite::functions::FunctionFlags::SQLITE_UTF8,
            |ctx| Ok(ctx.get::<String>(0)?.to_lowercase()),
        )
        .unwrap();
        c.execute_batch(
            "BEGIN;
             DROP INDEX entries_name;
             ALTER TABLE entries DROP COLUMN name_problem;
             UPDATE entries SET name_key = minusculas(name), shareable = 1;
             CREATE UNIQUE INDEX entries_name ON entries (parent_id, name_key) WHERE deleted = 0;
             ALTER TABLE brake_events DROP COLUMN start_log;
             ALTER TABLE brake_events DROP COLUMN end_log;
             ALTER TABLE brake_events DROP COLUMN ended_at;
             ALTER TABLE brake_events DROP COLUMN deleted;
             ALTER TABLE brake_events DROP COLUMN modified;
             ALTER TABLE brake_events DROP COLUMN recovered;
             ALTER TABLE brake_events DROP COLUMN lost;
             ALTER TABLE large_notified DROP COLUMN opened_at;
             DROP INDEX disk_state_indexando;
             PRAGMA user_version = 6;
             COMMIT;",
        )
        .unwrap();
        let k: String = c
            .query_row(
                "SELECT name_key FROM entries WHERE name = 'Straße.txt'",
                [],
                |f| f.get(0),
            )
            .unwrap();
        assert_eq!(k, "straße.txt", "como la dejaba la v6");
    }
    r.ok("base en la v6: claves en minúsculas («straße.txt»), sin motivos, todo compartible");
    n = Nucleo::arrancar_en(&datos, &clave);
    esperar_arranque(&n, &e.id);
    esperar_listo(&n, &e.id, Duration::from_secs(120));
    esperar_quieta(&n, &e.id);
    let l = Lector::abrir(&interna).unwrap();
    let version: i64 = l
        .conexion()
        .query_row("PRAGMA user_version", [], |f| f.get(0))
        .unwrap();
    assert_eq!(version, 9);
    drop(l);
    let (entradas2, marcadas2) = catalogo_coherente(&interna);
    assert_eq!((entradas2, marcadas2), (entradas, 1));
    assert_eq!(
        marca(&interna, "raros/Cafe\u{301}.txt"),
        (Some("choque".into()), false),
        "el mismo, el más reciente"
    );
    let f = filas(&n, &e.id, &interna, "raros");
    assert!(f["Cafe\u{301}.txt"].2 && !f["Caf\u{e9}.txt"].2);
    let c = n.comprobar_registro(Some(&e.id)).unwrap();
    assert!(c[0].resultado.correcta);
    r.ok(&format!(
        "al abrir, migrada a la 9: {entradas2} claves rehechas con P-14, el choque de Café vuelve a marcarse en el mismo, y el registro sigue correcto"
    ));
    r.fin();
}
