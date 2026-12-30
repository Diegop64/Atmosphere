//! Batería de integración del set C de la fase 1 (`D-74`): preparar el historial (HU-1.06) y
//! el panel de detalles con el espacio a la vista (HU-1.10, `D-70`), recorridos juntos por la
//! misma capa que usa la ventana (`atmosphere_app::nucleo`).
//!
//! **Sin atajos:** 50 000 archivos y unos 20 GB de verdad en el disco de las pruebas (textos
//! que se parecen entre sí, documentos tipo Word y PDF, fotos y vídeos, registros de más de
//! 50 MB y archivos con la extensión cambiada), el chip de seguridad, `space.sqlite`, los
//! paquetes y los enlaces duros de verdad, y la app cerrada a mitad de preparar el historial.
//! Todo se comprueba por otro camino: las huellas se recalculan leyendo los archivos, los
//! textos se reconstruyen desde el almacén y se comparan con el disco, los enlaces se miran
//! en NTFS y lo que ocupa la gestión se mide en la carpeta interna.
//!
//! Necesita unos 25 GB libres en el disco de las pruebas; si no los hay, se salta y lo dice.
//! Si el equipo no puede guardar la identidad, también. Al terminar se borra todo, también
//! si el test falla.
//!
//! Cada paso escribe en la consola qué hace y qué comprueba.
//!
//! ```text
//! .\pruebas -Completas 1c
//! cargo test --release -p atmosphere-app --test fase1_set_c -- --ignored --nocapture --test-threads=1
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeMap, HashMap};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atmosphere_app::nucleo::{InfoEspacio, Nucleo};
use atmosphere_core::almacen::{self, Almacen};
use atmosphere_core::espacio::{self, Lector};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_platform::carpetas;

// ── Relato en la consola ────────────────────────────────────────────────────────────────

/// Escribe en la consola el paso en curso y cada comprobación.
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

    fn ok(&self, que: &str) {
        println!("     ✓ {que}");
    }

    fn dato(&self, clave: &str, valor: impl std::fmt::Display) {
        println!("     · {clave}: {valor}");
    }

    fn nota(&self, que: &str) {
        println!("     ! {que}");
    }

    fn saltar_paso(&mut self, por_que: &str) {
        self.saltados += 1;
        println!("     ▲ PASO SALTADO: {por_que}");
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

fn miles(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

fn segundos(d: Duration) -> String {
    format!("{:.2} s", d.as_secs_f64())
}

// ── Limpieza ────────────────────────────────────────────────────────────────────────────

/// Nombre de la clave de prueba (Windows). Único por ejecución.
fn nombre_clave() -> String {
    format!("Atmosphere-test-set-c-{}", std::process::id())
}

/// Borra al terminar, también si el test falla a mitad: la clave de prueba y las carpetas
/// internas creadas en `<disco>\.atmosphere` (y esta, si no existía antes y queda vacía).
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
            // Solo si quedó vacía: nunca se borra nada que no sea de la prueba.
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

// ── El corpus ───────────────────────────────────────────────────────────────────────────

const TEMAS: u32 = 400;
const NOTAS: u32 = 100;
const CARPETAS_DOC: u32 = 60;
const DOCS: u32 = 100;
const ALBUMES: u32 = 40;
const FOTOS: u32 = 100;
const GRANDES: u32 = 3;
const MB: u64 = 1024 * 1024;

/// Generador rápido y repetible (xorshift).
struct Azar(u64);

impl Azar {
    fn new(s: u64) -> Self {
        Azar(s.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn sig(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn entre(&mut self, a: u64, b: u64) -> u64 {
        a + self.sig() % (b - a + 1)
    }
}

/// Escribe `n` bytes al azar detrás de `cabecera`, por trozos (memoria constante).
fn escribir_azar(ruta: &Path, cabecera: &[u8], n: u64, semilla: u64) {
    let mut f = std::io::BufWriter::with_capacity(1 << 20, std::fs::File::create(ruta).unwrap());
    f.write_all(cabecera).unwrap();
    let mut a = Azar::new(semilla);
    let mut buf = vec![0u8; 1 << 20];
    let mut quedan = n.saturating_sub(cabecera.len() as u64);
    while quedan > 0 {
        let k = quedan.min(buf.len() as u64) as usize;
        for c in buf[..k].chunks_mut(8) {
            let x = a.sig().to_le_bytes();
            c.copy_from_slice(&x[..c.len()]);
        }
        f.write_all(&buf[..k]).unwrap();
        quedan -= k as u64;
    }
    f.flush().unwrap();
}

/// Un texto hecho de líneas de un repertorio común: se comprime y comparte bloques.
fn texto(semilla: u64, lineas: u64) -> String {
    const PALABRAS: [&str; 16] = [
        "año",
        "proyecto",
        "cliente",
        "informe",
        "ñandú",
        "reunión",
        "presupuesto",
        "revisión",
        "entrega",
        "café",
        "versión",
        "acuerdo",
        "página",
        "índice",
        "cambio",
        "archivo",
    ];
    let mut a = Azar::new(semilla);
    let mut s = String::new();
    for _ in 0..lineas {
        let l = a.entre(0, 1_999);
        let mut b = Azar::new(l + 7);
        s.push_str(&format!("{l:04} "));
        for _ in 0..b.entre(4, 9) {
            s.push_str(PALABRAS[(b.sig() % 16) as usize]);
            s.push(' ');
        }
        s.push('\n');
    }
    s
}

/// Lo que se espera de cada archivo, por cómo se creó.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Clase {
    Texto,
    Documento,
    Multimedia,
    TextoGrande,
    Sospechoso,
}

/// Crea los 50 000 archivos y devuelve la clase de cada uno (ruta relativa con `/`).
fn crear_corpus(raiz: &Path) -> BTreeMap<String, Clase> {
    let clases = Arc::new(Mutex::new(BTreeMap::new()));
    let poner = |c: &Mutex<BTreeMap<String, Clase>>, r: String, k: Clase| {
        c.lock().unwrap().insert(r, k);
    };
    let hilos: Vec<_> = (0..4u32)
        .map(|h| {
            let raiz = raiz.to_path_buf();
            let clases = clases.clone();
            std::thread::spawn(move || {
                for t in (h..TEMAS).step_by(4) {
                    let rel = format!("Textos/Tema {t:03}");
                    std::fs::create_dir_all(raiz.join(&rel)).unwrap();
                    for i in 0..NOTAS {
                        let n = u64::from(t * NOTAS + i);
                        let mut a = Azar::new(n);
                        let lineas = a.entre(50, 600);
                        let t = texto(n, lineas);
                        let (nombre, bytes) = if n % 97 == 0 {
                            let mut b = vec![0xFF, 0xFE];
                            b.extend(t.encode_utf16().flat_map(u16::to_le_bytes));
                            (format!("nota {i:03}.txt"), b)
                        } else {
                            (format!("nota {i:03}.md"), t.into_bytes())
                        };
                        std::fs::write(raiz.join(&rel).join(&nombre), bytes).unwrap();
                        poner(&clases, format!("{rel}/{nombre}"), Clase::Texto);
                    }
                }
                for c in (h..CARPETAS_DOC).step_by(4) {
                    let rel = format!("Documentos/Carpeta {c:02}");
                    std::fs::create_dir_all(raiz.join(&rel)).unwrap();
                    for i in 0..DOCS {
                        let n = u64::from(c * DOCS + i);
                        // Cada 50, una copia exacta del anterior (mismo contenido).
                        let semilla = if i % 50 == 49 { n - 1 } else { n };
                        let mut a = Azar::new(semilla + 1_000_000);
                        let tam = a.entre(100 * 1024, 700 * 1024);
                        let (nombre, cab): (String, &[u8]) = if semilla % 2 == 0 {
                            (format!("documento {i:03}.docx"), b"PK\x03\x04")
                        } else {
                            (format!("documento {i:03}.pdf"), b"%PDF-1.7\n")
                        };
                        let nombre = if i % 50 == 49 {
                            format!("copia de {nombre}")
                        } else {
                            nombre
                        };
                        // La copia lleva la extensión de su original (misma semilla).
                        escribir_azar(&raiz.join(&rel).join(&nombre), cab, tam, semilla);
                        poner(&clases, format!("{rel}/{nombre}"), Clase::Documento);
                    }
                }
                for al in (h..ALBUMES).step_by(4) {
                    let rel = format!("Fotos y vídeos/Álbum {al:02}");
                    std::fs::create_dir_all(raiz.join(&rel)).unwrap();
                    let fotos = if al == ALBUMES - 1 { FOTOS - 10 } else { FOTOS };
                    for i in 0..fotos {
                        let n = u64::from(al * FOTOS + i);
                        let mut a = Azar::new(n + 2_000_000);
                        let (nombre, cab, tam): (String, &[u8], u64) = if i % 10 == 9 {
                            (
                                format!("vídeo {i:03}.mp4"),
                                b"\0\0\0\x18ftypisom",
                                a.entre(5 * MB, 10 * MB),
                            )
                        } else {
                            (
                                format!("foto {i:03}.jpg"),
                                &[0xFF, 0xD8, 0xFF, 0xE0],
                                a.entre(3 * MB, 5 * MB),
                            )
                        };
                        escribir_azar(&raiz.join(&rel).join(&nombre), cab, tam, n + 3_000_000);
                        poner(&clases, format!("{rel}/{nombre}"), Clase::Multimedia);
                    }
                }
            })
        })
        .collect();
    for h in hilos {
        h.join().unwrap();
    }
    let mut c = Arc::try_unwrap(clases).unwrap().into_inner().unwrap();
    std::fs::create_dir_all(raiz.join("Registros")).unwrap();
    for g in 0..GRANDES {
        let n = format!("Registros/servidor {g}.log");
        let mut f = std::io::BufWriter::new(std::fs::File::create(raiz.join(&n)).unwrap());
        let mut k = 0u64;
        while k < 60 * MB {
            let t = texto(u64::from(g) * 1_000 + k, 1_000);
            f.write_all(t.as_bytes()).unwrap();
            k += t.len() as u64;
        }
        f.flush().unwrap();
        c.insert(n, Clase::TextoGrande);
    }
    std::fs::create_dir_all(raiz.join("Raros")).unwrap();
    for i in 0..3 {
        let n = format!("Raros/léeme {i}.txt");
        escribir_azar(&raiz.join(&n), b"MZ\x90\0\x03\0", 40_000, 9_000 + i);
        c.insert(n, Clase::Sospechoso);
    }
    for i in 0..2 {
        let n = format!("Raros/foto {i}.jpg");
        std::fs::write(raiz.join(&n), texto(9_100 + i, 300)).unwrap();
        c.insert(n, Clase::Sospechoso);
    }
    std::fs::write(raiz.join("Textos/vacío.txt"), b"").unwrap();
    c.insert("Textos/vacío.txt".into(), Clase::Texto);
    std::fs::write(raiz.join("Textos/léeme.md"), texto(42, 30)).unwrap();
    c.insert("Textos/léeme.md".into(), Clase::Texto);
    c
}

/// Tamaño y fecha de cada archivo, leídos del propio archivo.
fn instantanea(raiz: &Path, clases: &BTreeMap<String, Clase>) -> BTreeMap<String, (u64, i64)> {
    clases
        .keys()
        .map(|r| {
            let md = std::fs::metadata(raiz.join(r)).unwrap();
            let ms = md
                .modified()
                .unwrap()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos() as i64;
            (r.clone(), (md.len(), ms))
        })
        .collect()
}

/// Huellas BLAKE3 de todos los archivos, leyéndolos otra vez, en 4 hilos.
fn huellas(raiz: &Path, rutas: &[String]) -> HashMap<String, [u8; 32]> {
    let partes: Vec<Vec<String>> = (0..4)
        .map(|h| rutas.iter().skip(h).step_by(4).cloned().collect())
        .collect();
    let hilos: Vec<_> = partes
        .into_iter()
        .map(|p| {
            let raiz = raiz.to_path_buf();
            std::thread::spawn(move || {
                p.into_iter()
                    .map(|r| {
                        let mut h = blake3::Hasher::new();
                        h.update_reader(std::fs::File::open(raiz.join(&r)).unwrap())
                            .unwrap();
                        (r, *h.finalize().as_bytes())
                    })
                    .collect::<Vec<_>>()
            })
        })
        .collect();
    hilos.into_iter().flat_map(|h| h.join().unwrap()).collect()
}

/// Lo que ocupa de verdad la carpeta interna, sin los enlaces duros que comparten disco
/// con un archivo de la carpeta compartida (más de un nombre) ni el `-shm` de SQLite.
fn medir_interna(p: &Path) -> u64 {
    let mut t = 0;
    for x in std::fs::read_dir(p).unwrap() {
        let x = x.unwrap();
        let md = std::fs::symlink_metadata(x.path()).unwrap();
        if md.is_dir() {
            t += medir_interna(&x.path());
        } else if x.file_name().to_string_lossy().ends_with("-shm") {
            // Índice en memoria de SQLite: temporal, no es de Atmosphere.
        } else if carpetas::identidad_de_archivo(&x.path()).unwrap().enlaces == 1 {
            t += md.len();
        }
    }
    t
}

/// file_id, huella, categoría, guardado, tipo, tamaño y estado en disco.
type FilaVersion = (Vec<u8>, Vec<u8>, String, String, String, i64, String);

fn info(n: &Nucleo, id: &str) -> InfoEspacio {
    n.espacios().into_iter().find(|e| e.id == id).unwrap()
}

fn gb(b: u64) -> String {
    format!("{:.2} GB", b as f64 / 1e9)
}

/// Crea la identidad en el chip de seguridad. Si este equipo no puede guardarla, la batería
/// no se puede hacer: lo dice en grande y no cuenta como pasada (`D-74`).
fn identidad(r: &Relato, n: &Nucleo) -> bool {
    match n.crear_identidad("Equipo de prueba · set C") {
        Ok(i) => {
            r.dato("identidad", format!("{} ({})", i.huella, i.almacen));
            true
        }
        Err(e) if e.contains("no compatible") => {
            println!();
            println!("     ▲▲▲ SALTADO ▲▲▲ este equipo no puede guardar la identidad: {e}");
            println!("     Esta batería NO cuenta como pasada en este equipo.");
            false
        }
        Err(e) => panic!("no se pudo crear la identidad: {e}"),
    }
}

// ── La batería ──────────────────────────────────────────────────────────────────────────

/// HU-1.06 y HU-1.10 juntas: 50 000 archivos / 20 GB preparados en menos de 10 minutos,
/// con un cierre a mitad y una pausa; cada huella, cada texto, cada enlace y la gestión de
/// `D-70` comprobados por otro camino; y el panel de detalles.
#[test]
#[ignore = "batería del set C de la fase 1 (D-74): .\\pruebas -Completas 1c"]
fn fase1_set_c_preparar_el_historial() {
    let mut r = Relato::empezar(
        "Set C",
        "Set C de la fase 1 · preparar el historial y ver los detalles (HU-1.06, HU-1.10)",
    );
    let dir = CarpetaDePrueba::nueva("fase1-set-c").unwrap();
    let datos = dir.ruta().join("datos");
    let corpus = dir.ruta().join("Corpus");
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
    r.dato(
        "disco",
        format!("{} ({})", vol.raiz.display(), vol.sistema_archivos),
    );

    // 1 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Arrancar la app con datos de prueba y crear la identidad");
    let n = Nucleo::arrancar_en(&datos, &clave);
    if !identidad(&r, &n) {
        return;
    }
    let libre = vol.espacio.map(|(l, _)| l);
    r.dato("libre en el disco", libre.map_or("no se sabe".into(), gb));
    if libre.is_some_and(|l| l < 25_000_000_000) {
        r.saltar_paso("hacen falta 25 GB libres en el disco de las pruebas");
        println!("     Esta batería NO cuenta como pasada en este equipo.");
        return;
    }

    // 2 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Crear 50 000 archivos y unos 20 GB: textos, documentos, fotos, vídeos, registros grandes y extensiones engañosas");
    let t = Instant::now();
    let clases = crear_corpus(&corpus);
    r.dato("tiempo en crearlos", segundos(t.elapsed()));
    let antes = instantanea(&corpus, &clases);
    let total: u64 = antes.values().map(|v| v.0).sum();
    let cuenta = |k: Clase| clases.values().filter(|c| **c == k).count();
    assert_eq!(clases.len(), 50_000);
    assert!(total >= 20_000_000_000, "{total}");
    r.ok(&format!(
        "{} archivos, {}",
        miles(clases.len() as u64),
        gb(total)
    ));
    r.dato(
        "textos · documentos · multimedia · grandes · engañosos",
        format!(
            "{} · {} · {} · {} · {}",
            cuenta(Clase::Texto),
            cuenta(Clase::Documento),
            cuenta(Clase::Multimedia),
            cuenta(Clase::TextoGrande),
            cuenta(Clase::Sospechoso)
        ),
    );

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Crear la carpeta compartida: la lectura y la preparación del historial empiezan solas");
    assert!(n.comprobar_carpeta(&corpus).unwrap().se_puede);
    let t0 = Instant::now();
    let e = n.crear_carpeta_compartida("Corpus").unwrap();
    let interna = espacio::carpeta_interna(&vol.raiz, &espacio::id_de_hex(&e.id).unwrap());
    internas.lock().unwrap().push(interna.clone());
    let mut visto_preparando = false;
    loop {
        let i = info(&n, &e.id);
        if i.estado == "preparando" {
            visto_preparando = true;
            let p = i.preparar.as_ref().unwrap();
            // Los totales llegan en cuanto se ha hecho la lista de pendientes.
            if p.total_bytes > 0 && p.hechos_bytes * 4 >= p.total_bytes {
                r.dato(
                    "al cortar",
                    format!(
                        "{} de {} archivos, {} de {}",
                        miles(p.hechos_archivos),
                        miles(p.total_archivos),
                        gb(p.hechos_bytes),
                        gb(p.total_bytes)
                    ),
                );
                break;
            }
        }
        assert!(i.error.is_none(), "{:?}", i.error);
        assert!(
            i.estado != "listo" || !visto_preparando,
            "terminó antes de poder cortarla"
        );
        assert!(t0.elapsed() < Duration::from_secs(600), "más de 10 minutos");
        std::thread::sleep(Duration::from_millis(100));
    }
    r.ok("la carpeta se lee y el historial empieza a prepararse sin pedirlo");
    let antes_corte = Lector::abrir(&interna).unwrap().por_indexar().unwrap().0;

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Cerrar la app a mitad de preparar el historial y volver a abrirla");
    drop(n);
    let tras_corte = Lector::abrir(&interna).unwrap().por_indexar().unwrap().0;
    assert!(tras_corte <= antes_corte);
    r.dato("sin preparar al cerrar", miles(tras_corte));
    let n = Nucleo::arrancar_en(&datos, &clave);
    assert_eq!(n.error(), None);
    let mut i = info(&n, &e.id);
    let t = Instant::now();
    while i.estado != "preparando" || i.preparar.as_ref().is_none_or(|p| p.total_archivos == 0) {
        assert!(
            t.elapsed() < Duration::from_secs(30),
            "no se reanuda: {}",
            i.estado
        );
        std::thread::sleep(Duration::from_millis(50));
        i = info(&n, &e.id);
    }
    let p = i.preparar.as_ref().unwrap();
    assert_eq!(
        p.total_archivos, tras_corte,
        "continúa con los que faltaban, no desde cero"
    );
    r.ok(&format!(
        "continúa con los {} que faltaban",
        miles(tras_corte)
    ));

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Pausar y reanudar (V-12-E05)");
    n.pausar(&e.id).unwrap();
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(info(&n, &e.id).estado, "en_pausa");
    let a = Lector::abrir(&interna).unwrap().por_indexar().unwrap().0;
    std::thread::sleep(Duration::from_secs(3));
    let b = Lector::abrir(&interna).unwrap().por_indexar().unwrap().0;
    assert_eq!(a, b, "en pausa no avanza");
    r.ok(&format!(
        "en pausa: sigue en {} sin preparar durante 3 s",
        miles(b)
    ));
    n.reanudar(&e.id).unwrap();
    let fin = loop {
        let i = info(&n, &e.id);
        if i.estado == "listo" {
            break i;
        }
        assert!(i.error.is_none(), "{:?}", i.error);
        assert!(t0.elapsed() < Duration::from_secs(900), "no termina");
        std::thread::sleep(Duration::from_millis(200));
    };
    let total_t = t0.elapsed().saturating_sub(Duration::from_secs(6)); // sin la pausa
    r.dato(
        "desde crear hasta terminar (sin los 6 s de pausa)",
        segundos(total_t),
    );
    assert!(
        total_t < Duration::from_secs(600),
        "más de 10 minutos: {total_t:?}"
    );
    r.ok("50 000 archivos / 20 GB preparados en menos de 10 minutos, con el corte incluido");
    r.nota("los archivos se acaban de escribir: buena parte se lee de la memoria de Windows, no del disco en frío (eso lo mide tt011 con una carpeta real)");
    assert_eq!(fin.por_preparar, 0);
    let pr = fin.preparar.as_ref().unwrap();
    assert!(pr.terminada);
    assert_eq!(pr.con_problemas, 0);
    r.ok("ninguno queda sin preparar ni con problemas");

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("D-70: lo que dice la app frente a lo que ocupa de verdad");
    // Una conexión abierta mientras se compara: si la app cerrara la última, SQLite pasaría
    // el diario (-wal) a la base y lo borraría entre la cifra y la medida.
    // Y sin nada pendiente: un segundo después de quedarse quieta, la app vacía ese diario
    // (`D-94`), y podría hacerlo entre la cifra y la medida.
    let mut ocupaba = medir_interna(&interna);
    let mut desde = Instant::now();
    while desde.elapsed() < Duration::from_secs(3) {
        assert!(
            t0.elapsed() < Duration::from_secs(900),
            "no se queda quieta"
        );
        std::thread::sleep(Duration::from_millis(200));
        let ahora = medir_interna(&interna);
        if ahora != ocupaba {
            (ocupaba, desde) = (ahora, Instant::now());
        }
    }
    let guarda = Lector::abrir(&interna).unwrap();
    let o = info(&n, &e.id).ocupacion;
    let medido = medir_interna(&interna);
    drop(guarda);
    r.dato("archivos", gb(o.archivos));
    r.dato(
        "gestión",
        format!(
            "{} ({:.2} %)",
            gb(o.gestion),
            100.0 * o.gestion as f64 / o.archivos as f64
        ),
    );
    r.dato(
        "historial · lista y registro · temporales",
        format!(
            "{} · {} · {}",
            gb(o.historial),
            gb(o.lista_y_registro),
            gb(o.temporales)
        ),
    );
    r.dato("medido en la carpeta interna", gb(medido));
    assert_eq!(o.archivos, total);
    r.ok("archivos: la suma exacta de los tamaños en el disco");
    assert_eq!(o.gestion, medido);
    r.ok("gestión: exactamente lo que ocupa la carpeta interna (los enlaces a documentos no cuentan)");
    drop(n);

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Cada archivo: su huella, recalculada leyéndolo otra vez, y su categoría");
    let rutas: Vec<String> = clases.keys().cloned().collect();
    let t = Instant::now();
    let reales = huellas(&corpus, &rutas);
    r.dato("recalcular 20 GB de huellas", segundos(t.elapsed()));
    let l = Lector::abrir(&interna).unwrap();
    let mut st = l
        .conexion()
        .prepare(
            "SELECT e.file_id, v.content_hash, v.category, v.storage, v.mime, v.size, d.status
               FROM entries e
               JOIN versions v ON v.version_id = e.current_version_id
               JOIN disk_state d ON d.file_id = e.file_id
              WHERE e.kind = 'archivo' AND e.deleted = 0",
        )
        .unwrap();
    let filas: Vec<FilaVersion> = st
        .query_map([], |f| {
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
        .collect();
    drop(st);
    assert_eq!(filas.len(), 50_000);
    // De file_id a ruta, por el camino de la app.
    let ruta_de = |fid: &[u8]| -> String {
        let id: [u8; 16] = fid.try_into().unwrap();
        let c = l.camino(&id).unwrap().unwrap();
        c[1..]
            .iter()
            .map(|(_, n)| n.as_str())
            .collect::<Vec<_>>()
            .join("/")
    };
    let mut por_ruta = HashMap::new();
    for (fid, h, cat, sto, mime, tam, est) in &filas {
        let ruta = ruta_de(fid);
        assert_eq!(est, "ok", "{ruta}");
        assert_eq!(h.as_slice(), reales[&ruta].as_slice(), "huella de {ruta}");
        assert_eq!(*tam as u64, antes[&ruta].0, "{ruta}");
        let esperado = match clases[&ruta] {
            Clase::Texto => ("texto", "chunks"),
            Clase::Documento | Clase::Sospechoso => ("binario", "whole"),
            Clase::Multimedia => ("asset", "none"),
            Clase::TextoGrande => ("texto", "none"),
        };
        assert_eq!((cat.as_str(), sto.as_str()), esperado, "{ruta}");
        assert_eq!(
            clases[&ruta] == Clase::Sospechoso,
            mime.starts_with("sospechoso:"),
            "{ruta}"
        );
        por_ruta.insert(ruta, (fid.clone(), h.clone()));
    }
    r.ok("las 50 000 huellas coinciden y cada archivo tiene la categoría y el guardado que tocan");
    r.ok("los 5 con la extensión cambiada se notan y se tratan como documentos");
    r.ok("los registros de 60 MB son texto, sin copia anticipada (umbral de 50 MB)");

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Los textos se reconstruyen desde el almacén, idénticos al disco");
    let (mut alm, ap) = Almacen::abrir_espacio(&interna).unwrap();
    assert!(ap.recortes.is_empty(), "nada que recortar: {ap:?}");
    let t = Instant::now();
    let mut n_textos = 0;
    let mut bytes_textos = 0u64;
    for (ruta, c) in &clases {
        if *c != Clase::Texto {
            continue;
        }
        let h: [u8; 32] = por_ruta[ruta].1.clone().try_into().unwrap();
        let mut v = Vec::new();
        alm.reconstruir(&h, &mut v).unwrap();
        assert_eq!(v, std::fs::read(corpus.join(ruta)).unwrap(), "{ruta}");
        n_textos += 1;
        bytes_textos += v.len() as u64;
    }
    r.dato("reconstruir", segundos(t.elapsed()));
    let paquetes: i64 = l
        .conexion()
        .query_row("SELECT coalesce(sum(size), 0) FROM packs", [], |f| f.get(0))
        .unwrap();
    r.ok(&format!(
        "{} textos ({}) iguales byte a byte",
        miles(n_textos),
        gb(bytes_textos)
    ));
    r.dato(
        "ocupan en el almacén",
        format!(
            "{} ({:.0} % de su tamaño)",
            gb(paquetes as u64),
            100.0 * paquetes as f64 / bytes_textos as f64
        ),
    );
    assert!(
        (paquetes as u64) * 2 < bytes_textos,
        "comprimidos y sin repetir bloques"
    );
    r.ok("comprimidos y con los bloques repetidos guardados una sola vez");
    let v = alm.verificar().unwrap();
    assert!(v.bloques_danados.is_empty());
    r.ok(&format!(
        "verificación del almacén: {} bloques, ninguno dañado",
        miles(v.bloques_comprobados)
    ));
    drop(alm);

    // 9 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Cada documento tiene su enlace duro en whole\\, que es el mismo archivo");
    let mut por_huella: HashMap<Vec<u8>, Vec<&String>> = HashMap::new();
    for (k, (_, h)) in &por_ruta {
        por_huella.entry(h.clone()).or_default().push(k);
    }
    let mut enlaces = 0u64;
    for (ruta, c) in &clases {
        if !matches!(c, Clase::Documento | Clase::Sospechoso) {
            continue;
        }
        let h: [u8; 32] = por_ruta[ruta].1.clone().try_into().unwrap();
        let w = interna.join("whole").join(almacen::hex(&h));
        let iw = carpetas::identidad_de_archivo(&w).unwrap();
        assert!(
            iw.enlaces >= 2,
            "{ruta}: el enlace comparte disco con el archivo"
        );
        // Es el mismo archivo que este o que su copia exacta.
        let mismos: Vec<_> = por_huella[&por_ruta[ruta].1]
            .iter()
            .map(|k| carpetas::identidad_de_archivo(&corpus.join(k)).unwrap())
            .collect();
        assert!(
            mismos
                .iter()
                .any(|i| i.volumen == iw.volumen && i.indice == iw.indice),
            "{ruta}"
        );
        enlaces += 1;
    }
    let en_whole = std::fs::read_dir(interna.join("whole")).unwrap().count();
    r.ok(&format!(
        "{} documentos, {} enlaces (las copias exactas comparten uno)",
        miles(enlaces),
        miles(en_whole as u64)
    ));
    assert_eq!(en_whole as u64, enlaces - u64::from(CARPETAS_DOC * 2));

    // 10 ────────────────────────────────────────────────────────────────────────────────
    r.paso("La carpeta original no ha cambiado");
    assert_eq!(instantanea(&corpus, &clases), antes);
    r.ok("mismos tamaños y fechas; el contenido ya lo comprobaron las huellas");
    drop(l);

    // 11 ────────────────────────────────────────────────────────────────────────────────
    r.paso("El panel de detalles (HU-1.10)");
    let n = Nucleo::arrancar_en(&datos, &clave);
    std::thread::sleep(Duration::from_millis(300));
    let i = info(&n, &e.id);
    assert_eq!((i.estado, i.por_preparar), ("listo", 0));
    assert!(
        i.preparar.is_none(),
        "al abrir de nuevo no hay nada que preparar"
    );
    r.ok("al abrir de nuevo, nada que preparar");
    let id_de = |ruta: &str| espacio::hex_id(&por_ruta[ruta].0.clone().try_into().unwrap());
    let d = n
        .detalle(&e.id, &id_de("Textos/Tema 007/nota 042.md"))
        .unwrap();
    assert_eq!(
        (d.tipo, d.versiones, d.version_actual, d.guardado),
        ("Texto", 1, Some(1), Some("bloques"))
    );
    assert!(d.historial > 0 && d.historial < d.tamano.unwrap());
    assert!(d.proteccion.unwrap().contains("línea a línea"));
    r.ok(&format!(
        "texto: versión 1 de 1, su historial ocupa {} bytes de {}",
        d.historial,
        d.tamano.unwrap()
    ));
    let d = n
        .detalle(&e.id, &id_de("Documentos/Carpeta 03/documento 010.docx"))
        .unwrap();
    assert_eq!(
        (d.tipo, d.guardado, d.historial),
        ("Documento", Some("archivo entero"), 0)
    );
    r.ok("documento: archivo entero (enlace), no ocupa nada más");
    let d = n
        .detalle(&e.id, &id_de("Fotos y vídeos/Álbum 01/foto 000.jpg"))
        .unwrap();
    assert_eq!((d.tipo, d.versiones), ("Multimedia o comprimido", 0));
    assert!(d.proteccion.unwrap().starts_with("Sin historial"));
    r.ok("foto: sin historial");
    let d = n.detalle(&e.id, &id_de("Raros/léeme 0.txt")).unwrap();
    assert!(d.sospechoso);
    r.ok("archivo con la extensión cambiada: lo dice");
    let d = n
        .detalle(&e.id, &id_de("Registros/servidor 1.log"))
        .unwrap();
    assert!(d.proteccion.unwrap().starts_with("Archivo grande"));
    r.ok("registro de 60 MB: «Archivo grande»");
    let textos = n.listar(&e.id, "", "nombre", false, 0, 100).unwrap();
    let carpeta_textos = textos.filas.iter().find(|f| f.nombre == "Textos").unwrap();
    let d = n.detalle(&e.id, &carpeta_textos.id).unwrap();
    assert_eq!((d.archivos, d.carpetas), (Some(40_002), Some(400)));
    r.ok("carpeta «Textos»: 40 002 archivos en 400 carpetas");
    let raiz = n.detalle(&e.id, "").unwrap();
    assert_eq!(raiz.tamano, Some(total));
    r.ok("la carpeta compartida entera: el tamaño de los 50 000 archivos");
    let tema = n
        .listar(&e.id, &carpeta_textos.id, "nombre", false, 0, 1)
        .unwrap();
    let fila = &n
        .listar(&e.id, &tema.filas[0].id, "nombre", false, 0, 5)
        .unwrap()
        .filas[0];
    assert_eq!((fila.estado, fila.versiones), ("Al día", Some(1)));
    r.ok("en la lista: «Al día» y 1 versión");
    drop(n);
    r.fin();
}
