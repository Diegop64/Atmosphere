//! Batería de integración del set M de la fase 1 (`D-74`, `D-87`): añadir archivos y fotos.
//!
//! - **HU-1.29**: varios archivos y una carpeta entera (con subcarpetas, nombres que no valen
//!   y cosas que no se añaden) llegan al disco y a la lista **idénticos**, con su fecha, y los
//!   originales no se tocan; una carpeta nueva es una sola entrada en la actividad; más de 1 GB
//!   avisa; cancelar a mitad no deja nada; no se puede añadir una carpeta dentro de sí misma.
//! - **HU-1.30**: una foto distinta con un nombre ya usado se pregunta: cancelar no cambia
//!   nada, conservar deja `IMG_0001 (2).jpg` y sustituir manda la que había a la papelera, de
//!   donde vuelve idéntica. Un texto o un documento se sustituye con una versión nueva
//!   (`D-87`), sin perder un cambio que la app aún no había guardado.
//! - **HU-1.31**: la misma foto con otro nombre se dice y se pregunta: no añadirla, renombrar
//!   la que está o conservar las dos; con el mismo nombre, ni pregunta. Veinte fotos con varios
//!   choques. Los textos repetidos y lo que está en la papelera no se preguntan.
//! - Un proceso hijo con la app muere **en cada paso** de añadir y de sustituir: al volver a
//!   abrir, coherente, sin nada a medias, sin temporales y con el original intacto; el sitio de
//!   lo sustituido nunca se queda vacío.
//!
//! **Sin atajos:** la app es la de verdad (`atmosphere_app::nucleo`, identidad en el chip, la
//! papelera del sistema); los originales están en otra carpeta del mismo disco; lo que hace la
//! app se contrasta con una verificación hecha aparte (`std::fs`, SQL propio, cada huella y
//! cada versión reconstruida). Al terminar se borra todo, también lo enviado a la papelera del
//! sistema, también si el test falla.
//!
//! El selector de archivos, arrastrar desde el Explorador y los diálogos son de la ventana: se
//! revisan a mano. Si hay imágenes en `target/fotos-set-m`, también se añaden.
//!
//! ```text
//! .\pruebas -Completas 1m
//! cargo test --release -p atmosphere-app --test fase1_set_m -- --ignored --nocapture --test-threads=1
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::too_many_lines)]

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use atmosphere_app::nucleo::{
    FiltroVista, InfoEspacio, Nucleo, PlanVista, ResultadoAnadir, ResultadoCoherencia,
};
use atmosphere_core::almacen::Almacen;
use atmosphere_core::db::rusqlite::{params, Connection, OpenFlags};
use atmosphere_core::espacio::{self, Lector};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_platform::{carpetas, papelera as sistema};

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
    /// Lo enviado a la papelera del sistema (por su ruta original): se saca al terminar.
    en_la_papelera: Arc<Mutex<Vec<PathBuf>>>,
    /// Lo que enviaron los procesos hijos (una ruta original por línea).
    enviados_por_hijos: PathBuf,
}

impl Drop for Limpieza {
    fn drop(&mut self) {
        let mut originales = self
            .en_la_papelera
            .lock()
            .map(|v| v.clone())
            .unwrap_or_default();
        if let Ok(t) = std::fs::read_to_string(&self.enviados_por_hijos) {
            originales.extend(t.lines().filter(|l| !l.is_empty()).map(PathBuf::from));
        }
        for o in originales {
            while let Some(p) = sistema::donde_esta(&o) {
                if quitar_de_la_papelera(&p).is_err() {
                    break;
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

/// Saca de la papelera del sistema algo enviado (con su `$I` o su `.trashinfo`).
fn quitar_de_la_papelera(en_papelera: &Path) -> std::io::Result<()> {
    let m = std::fs::symlink_metadata(en_papelera)?;
    if m.is_dir() {
        std::fs::remove_dir_all(en_papelera)?;
    } else {
        std::fs::remove_file(en_papelera)?;
    }
    let nombre = en_papelera
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    if let Some(dir) = en_papelera.parent() {
        if let Some(resto) = nombre.strip_prefix("$R") {
            let _ = std::fs::remove_file(dir.join(format!("$I{resto}")));
        } else if dir.file_name().is_some_and(|n| n == "files") {
            if let Some(t) = dir.parent() {
                let _ = std::fs::remove_file(t.join("info").join(format!("{nombre}.trashinfo")));
            }
        }
    }
    Ok(())
}

// ── Ayudas ──────────────────────────────────────────────────────────────────────────────

fn nombre_clave() -> String {
    format!("Atmosphere-test-set-m-{}", std::process::id())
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

/// Nada pendiente en la vigilancia y, durante la ventana de estabilidad y un poco más, nada
/// nuevo: lo que tuviera que avisar el sistema ya se ha mirado.
fn esperar_quieta(n: &Nucleo, id: &str) {
    let mut grupos = None;
    let mut desde = Instant::now();
    esperar(
        Duration::from_secs(300),
        "nada pendiente en la vigilancia",
        || {
            let i = info(n, id);
            let v = i.vigilancia;
            if !(v.activa && v.pendientes == 0 && i.por_preparar == 0) || grupos != Some(v.grupos) {
                grupos = Some(v.grupos);
                desde = Instant::now();
                return None;
            }
            (desde.elapsed() > Duration::from_millis(3500)).then_some(())
        },
    );
}

fn esperar_arranque(n: &Nucleo, id: &str) -> atmosphere_app::nucleo::InfoArranque {
    esperar(
        Duration::from_secs(300),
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

/// «Comprobar carpeta» desde la app, esperando a que termine.
fn comprobar(n: &Nucleo, id: &str) -> (ResultadoCoherencia, Duration) {
    let antes = info(n, id).coherencia.hechas;
    let t = Instant::now();
    n.comprobar_coherencia(Some(id)).unwrap();
    let (r, _) = esperar(
        Duration::from_secs(1200),
        "la comprobación termina",
        || {
            let c = info(n, id).coherencia;
            (!c.en_curso && c.hechas > antes).then_some(c)
        },
    );
    assert!(r.error.is_none(), "la comprobación falló: {:?}", r.error);
    (r.ultima.expect("resultado guardado"), t.elapsed())
}

fn escribir(ruta: &Path, datos: &[u8]) {
    std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    std::fs::write(ruta, datos).unwrap();
}

/// Un texto que lleva al final la huella de lo anterior: si queda a medias, se nota.
fn texto_integro(etiqueta: &str, lineas: usize, semilla: u64) -> Vec<u8> {
    let mut v = Vec::with_capacity(lineas * 48 + 80);
    let mut x = semilla | 1;
    for i in 0..lineas {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        v.extend(format!("{etiqueta} · línea {i:06} · {x:016x}\n").as_bytes());
    }
    let h = blake3::hash(&v);
    v.extend(format!("#atm-integro {}\n", h.to_hex()).as_bytes());
    v
}

/// Si un texto escrito con [`texto_integro`] está entero.
fn integro(d: &[u8]) -> bool {
    let Some(fin) = d.strip_suffix(b"\n") else {
        return false;
    };
    let Some(i) = fin
        .iter()
        .rposition(|&b| b == b'\n')
        .map(|i| i + 1)
        .or(Some(0))
    else {
        return false;
    };
    let (cuerpo, ultima) = d.split_at(i);
    let Ok(ultima) = std::str::from_utf8(ultima) else {
        return false;
    };
    ultima.trim_end() == format!("#atm-integro {}", blake3::hash(cuerpo).to_hex())
}

/// Un JPEG de verdad (cabecera, relleno y fin): multimedia, sin copia previa.
fn jpeg(n: usize, semilla: u8) -> Vec<u8> {
    let mut v = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0];
    v.extend((0..n).map(|i| (i as u8).wrapping_mul(31).wrapping_add(semilla) ^ (i >> 9) as u8));
    v.extend([0xFF, 0xD9]);
    v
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

/// Lo que la app nunca mira (igual que sus exclusiones fijas y sus temporales).
fn no_se_mira(nombre: &str) -> bool {
    let n = nombre.to_lowercase();
    n.ends_with(".tmp")
        || n.starts_with("~$")
        || n == "thumbs.db"
        || n == ".ds_store"
        || n == "desktop.ini"
        || n == ".atmosphere"
        || n.starts_with(".atm-")
}

/// El disco, recorrido con `std::fs`: ruta relativa → si es carpeta. Sin enlaces.
fn disco(raiz: &Path) -> BTreeMap<String, bool> {
    fn bajar(raiz: &Path, rel: &str, out: &mut BTreeMap<String, bool>) {
        let dir = if rel.is_empty() {
            raiz.to_path_buf()
        } else {
            raiz.join(rel)
        };
        let Ok(leer) = std::fs::read_dir(&dir) else {
            return;
        };
        for e in leer.flatten() {
            let nombre = e.file_name().to_string_lossy().into_owned();
            if no_se_mira(&nombre) {
                continue;
            }
            let Ok(t) = e.file_type() else { continue };
            if t.is_symlink() {
                continue;
            }
            let r = if rel.is_empty() {
                nombre
            } else {
                format!("{rel}/{nombre}")
            };
            out.insert(r.clone(), t.is_dir());
            if t.is_dir() {
                bajar(raiz, &r, out);
            }
        }
    }
    let mut v = BTreeMap::new();
    bajar(raiz, "", &mut v);
    v
}

/// Temporales de la app que hay en el disco.
fn temporales_en(raiz: &Path) -> Vec<String> {
    fn bajar(d: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n.contains(".atm-sust-")
                || n.contains(".atm-apartado-")
                || n.starts_with(".atm-restaurar-")
                || n.starts_with(".atm-despertar-")
            {
                out.push(e.path().display().to_string());
            }
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                bajar(&e.path(), out);
            }
        }
    }
    let mut v = Vec::new();
    bajar(raiz, &mut v);
    v
}

/// Lo que dice la lista, leído con SQL propio (sin `core::coherencia` ni el lector de la
/// app): entradas vivas (sin `deleted` ni madre borrada, sin lo ignorado) por ruta, con
/// `(file_id, carpeta, huella de la versión actual)`.
type Vivas = BTreeMap<String, Viva>;
/// `(file_id, carpeta, huella de la versión actual)`.
type Viva = (Vec<u8>, bool, Option<Vec<u8>>);

fn conexion(interna: &Path) -> Connection {
    Connection::open_with_flags(
        interna.join("space.sqlite"),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .unwrap()
}

fn lista_viva(interna: &Path) -> Vivas {
    lista_con_ignorados(interna).0
}

/// Como [`lista_viva`], y además las rutas de lo ignorado por una regla (entradas vivas con
/// `excluded`): en el disco, eso y lo de dentro no se compara.
fn lista_con_ignorados(interna: &Path) -> (Vivas, Vec<String>) {
    let c = conexion(interna);
    let raiz: Vec<u8> = c
        .query_row("SELECT root_file_id FROM space", [], |f| f.get(0))
        .unwrap();
    let mut st = c
        .prepare(
            "SELECT e.file_id, e.parent_id, e.name, e.kind = 'carpeta', e.deleted, e.excluded,
                    v.content_hash
               FROM entries e LEFT JOIN versions v ON v.version_id = e.current_version_id",
        )
        .unwrap();
    type Fila = (
        Vec<u8>,
        Option<Vec<u8>>,
        String,
        bool,
        bool,
        bool,
        Option<Vec<u8>>,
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
                f.get(6)?,
            ))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let por_id: HashMap<&[u8], &Fila> = filas.iter().map(|f| (f.0.as_slice(), f)).collect();
    let mut v = BTreeMap::new();
    let mut ignorados = Vec::new();
    'filas: for f in &filas {
        if f.1.is_none() || f.4 {
            continue;
        }
        let mut partes = vec![f.2.as_str()];
        let mut madre = f.1.clone().unwrap();
        while madre != raiz {
            let Some(m) = por_id.get(madre.as_slice()) else {
                continue 'filas;
            };
            if m.4 || m.5 {
                continue 'filas;
            }
            partes.push(m.2.as_str());
            madre = m.1.clone().unwrap();
        }
        partes.reverse();
        if f.5 {
            ignorados.push(partes.join("/"));
        } else {
            v.insert(partes.join("/"), (f.0.clone(), f.3, f.6.clone()));
        }
    }
    (v, ignorados)
}

/// Lo que comprueba la verificación aparte.
#[derive(Debug, Default)]
struct Aparte {
    archivos: usize,
    carpetas: usize,
    versiones: usize,
}

/// La verificación hecha aparte: el disco con `std::fs` contra la lista con SQL propio, la
/// huella de cada archivo contra la de su versión actual, cada versión guardada
/// reconstruida, y cada texto de la prueba entero. `conocidos`: huellas de los contenidos
/// que no son texto íntegro (las fotos que escribe la prueba).
fn verificar_aparte(raiz: &Path, interna: &Path, conocidos: &HashSet<[u8; 32]>) -> Aparte {
    let (l, ignorados) = lista_con_ignorados(interna);
    let mut d = disco(raiz);
    d.retain(|r, _| {
        !ignorados
            .iter()
            .any(|i| r == i || (r.starts_with(i.as_str()) && r[i.len()..].starts_with('/')))
    });
    let en_disco: BTreeSet<(&str, bool)> = d.iter().map(|(r, c)| (r.as_str(), *c)).collect();
    let en_lista: BTreeSet<(&str, bool)> = l.iter().map(|(r, x)| (r.as_str(), x.1)).collect();
    let solo_disco: Vec<_> = en_disco.difference(&en_lista).collect();
    let solo_lista: Vec<_> = en_lista.difference(&en_disco).collect();
    assert!(
        solo_disco.is_empty() && solo_lista.is_empty(),
        "la lista no coincide con el disco: solo en el disco {solo_disco:?}; solo en la lista {solo_lista:?}"
    );
    let mut a = Aparte::default();
    for (r, (_, carpeta, huella)) in &l {
        if *carpeta {
            a.carpetas += 1;
            continue;
        }
        a.archivos += 1;
        let datos = std::fs::read(raiz.join(r)).unwrap();
        let h = *blake3::hash(&datos).as_bytes();
        assert_eq!(
            huella.as_deref(),
            Some(&h[..]),
            "«{r}»: el disco no es su versión actual"
        );
        assert!(
            integro(&datos) || conocidos.contains(&h),
            "«{r}» está a medias o no es nada que escribiera la prueba"
        );
    }
    let c = conexion(interna);
    let guardadas: Vec<(Vec<u8>, String)> = c
        .prepare(
            "SELECT DISTINCT content_hash, storage FROM versions
              WHERE content_hash IS NOT NULL AND storage IN ('chunks', 'whole')",
        )
        .unwrap()
        .query_map([], |f| Ok((f.get(0)?, f.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let mut lect = Almacen::para_leer(interna).unwrap();
    for (h, s) in &guardadas {
        let h: [u8; 32] = h.as_slice().try_into().unwrap();
        let datos = lect
            .contenido(&h, s)
            .unwrap_or_else(|e| panic!("una versión no se recupera ({s}): {e}"));
        assert_eq!(blake3::hash(&datos).as_bytes(), &h);
        a.versiones += 1;
    }
    let abiertos: i64 = c
        .query_row(
            "SELECT count(*) FROM packs WHERE sealed = 0 AND pack_id < (SELECT max(pack_id) FROM packs)",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(abiertos, 0, "paquetes sin sellar que no son el último");
    a
}

/// Las entradas que estaban vivas siguen vivas, o están en la papelera y se pueden
/// recuperar: no desaparece nada.
fn nada_desaparece(interna: &Path, antes: &Vivas) {
    let ahora = lista_viva(interna);
    let vivas: HashSet<&[u8]> = ahora.values().map(|x| x.0.as_slice()).collect();
    let c = conexion(interna);
    for (r, (id, carpeta, _)) in antes {
        if *carpeta || vivas.contains(id.as_slice()) {
            continue;
        }
        let recuperable: bool = c
            .query_row(
                "SELECT v.content_hash IS NOT NULL AND v.storage IN ('chunks', 'whole')
                   FROM entries e JOIN versions v ON v.version_id = e.current_version_id
                  WHERE e.file_id = ?1",
                params![id],
                |f| f.get(0),
            )
            .unwrap_or(false);
        assert!(
            recuperable,
            "«{r}» ya no está vivo y no se puede recuperar de la papelera"
        );
    }
}

// ── El proceso hijo (HU-1.30) ───────────────────────────────────────────────────────────

/// Lanza este mismo binario como hijo, con la app abierta sobre los mismos datos, para que
/// haga `obra` y muera en `punto`.
fn hijo(base: &Hijo, obra: &str, punto: &str) -> std::process::Child {
    let _ = std::fs::remove_file(base.dir.join("hijo-listo"));
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args(["--exact", "hijo_set_m", "--nocapture", "--test-threads=1"])
        .env("ATM_HIJO_DATOS", &base.datos)
        .env("ATM_HIJO_CLAVE", &base.clave)
        .env("ATM_HIJO_ESPACIO", &base.espacio)
        .env("ATM_HIJO_RAIZ", &base.raiz)
        .env("ATM_HIJO_DIR", &base.dir)
        .env("ATM_HIJO_OBRA", obra)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    c.env(atmosphere_core::fallos::VARIABLE, punto);
    c.spawn().unwrap()
}

/// Lo que necesita un hijo.
struct Hijo {
    datos: PathBuf,
    clave: String,
    espacio: String,
    raiz: PathBuf,
    dir: PathBuf,
}

/// Espera a que el hijo muera en `punto` y lo comprueba en lo que escribió.
fn morir_en(base: &Hijo, obra: &str, punto: &str) -> Duration {
    let t = Instant::now();
    let h = hijo(base, obra, punto);
    let salida = h.wait_with_output().unwrap();
    let err = String::from_utf8_lossy(&salida.stderr);
    assert!(
        !salida.status.success(),
        "«{punto}»: el hijo tenía que morir y terminó bien\n{err}"
    );
    assert!(
        err.contains(&format!("el proceso muere a propósito en «{punto}»")),
        "«{punto}»: el hijo murió, pero no en ese punto:\n{}\n{err}",
        String::from_utf8_lossy(&salida.stdout)
    );
    t.elapsed()
}

/// Un PDF pequeño: un documento.
fn pdf(semilla: u8) -> Vec<u8> {
    b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n1 0 obj << >> endobj\n"
        .iter()
        .copied()
        .chain((0..40_000u32).map(|i| (i % 251) as u8 ^ semilla))
        .chain(*b"\n%%EOF\n")
        .collect()
}

fn huella(d: &[u8]) -> [u8; 32] {
    *blake3::hash(d).as_bytes()
}

/// Escribe un original con fecha de hace unos años (la copia la tiene que conservar).
fn original(ruta: &Path, datos: &[u8], hace_dias: u64) -> SystemTime {
    escribir(ruta, datos);
    let f = SystemTime::UNIX_EPOCH + Duration::from_secs(1_600_000_000 + hace_dias * 86_400);
    std::fs::File::options()
        .write(true)
        .open(ruta)
        .unwrap()
        .set_modified(f)
        .unwrap();
    f
}

/// Todo lo que hay bajo `dir` (ruta → huella y fecha), para comprobar que no se toca.
fn foto_fija(dir: &Path) -> BTreeMap<PathBuf, ([u8; 32], SystemTime)> {
    let mut v = BTreeMap::new();
    let mut p = vec![dir.to_path_buf()];
    while let Some(d) = p.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let t = e.file_type().unwrap();
            if t.is_dir() {
                p.push(e.path());
            } else if t.is_file() {
                let mut h = blake3::Hasher::new();
                let mut f = std::fs::File::open(e.path()).unwrap();
                std::io::copy(&mut f, &mut h).unwrap();
                let m = e.metadata().unwrap().modified().unwrap();
                v.insert(e.path(), (*h.finalize().as_bytes(), m));
            }
        }
    }
    v
}

/// Confirma un plan y espera a que termine la tanda y quede preparado su historial.
fn anadir(n: &Nucleo, p: &PlanVista, respuestas: &[&str]) -> ResultadoAnadir {
    let antes = info(n, &p.espacio).anadir.tandas;
    let r: Vec<String> = respuestas.iter().map(|x| (*x).to_string()).collect();
    n.confirmar_anadir(p.n, &r, false).unwrap();
    let u = esperar(Duration::from_secs(600), "la tanda termina", || {
        let a = info(n, &p.espacio).anadir;
        (a.tandas > antes && !a.en_curso).then(|| a.ultima.unwrap())
    })
    .0;
    esperar_listo(n, &p.espacio, Duration::from_secs(300));
    u
}

fn versiones(interna: &Path, id: &str) -> Vec<atmosphere_core::espacio::VersionHistorial> {
    let mut v = Lector::abrir(interna)
        .unwrap()
        .versiones(&espacio::id_de_hex(id).unwrap())
        .unwrap();
    v.sort_by_key(|v| v.numero);
    v
}

fn entradas_del_registro(interna: &Path) -> i64 {
    conexion(interna)
        .query_row("SELECT count(*) FROM log", [], |f| f.get(0))
        .unwrap()
}

fn intenciones(interna: &Path) -> i64 {
    conexion(interna)
        .query_row(
            "SELECT count(*) FROM intents WHERE kind = 'anadir'",
            [],
            |f| f.get(0),
        )
        .unwrap()
}

/// El hijo: con la app abierta, añade lo que diga `ATM_HIJO_OBRA` y muere donde toque. Sin
/// las variables, no hace nada.
#[test]
fn hijo_set_m() {
    let (Ok(datos), Ok(clave), Ok(id), Ok(raiz), Ok(dir), Ok(obra)) = (
        std::env::var("ATM_HIJO_DATOS"),
        std::env::var("ATM_HIJO_CLAVE"),
        std::env::var("ATM_HIJO_ESPACIO"),
        std::env::var("ATM_HIJO_RAIZ"),
        std::env::var("ATM_HIJO_DIR"),
        std::env::var("ATM_HIJO_OBRA"),
    ) else {
        return;
    };
    let (raiz, dir) = (PathBuf::from(raiz), PathBuf::from(dir));
    let n = Nucleo::arrancar_en(Path::new(&datos), &clave);
    esperar_listo(&n, &id, Duration::from_secs(300));
    esperar_quieta(&n, &id);
    let fuera = dir.join("hijo-fuera");
    let (que, respuestas): (&str, &[&str]) = match obra.as_str() {
        "nuevo" => ("nuevo.txt", &[]),
        "carpeta" => ("Montaje", &[]),
        "sustituir-foto" => ("muerte.jpg", &["sustituir"]),
        "sustituir-texto" => ("muerte.txt", &["sustituir"]),
        otra => panic!("obra desconocida: {otra}"),
    };
    if obra == "sustituir-foto" {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("enviados.txt"))
            .unwrap();
        writeln!(f, "{}", raiz.join(que).display()).unwrap();
    }
    let p = n.preparar_anadir(&id, "", &[fuera.join(que)]).unwrap();
    assert_eq!(p.choques.len(), respuestas.len(), "{p:?}");
    let r: Vec<String> = respuestas.iter().map(|x| (*x).to_string()).collect();
    n.confirmar_anadir(p.n, &r, false).unwrap();
    std::thread::sleep(Duration::from_secs(20));
    panic!("el hijo tenía que morir antes de llegar aquí (obra «{obra}»)");
}

#[test]
#[ignore = "batería del set M de la fase 1 (D-74): .\\pruebas -Completas 1m"]
fn fase1_set_m_anadir_archivos_y_fotos() {
    let mut r = Relato::empezar(
        "Set M",
        "Set M de la fase 1 · añadir archivos y fotos (HU-1.29, HU-1.30, HU-1.31)",
    );
    let dir = CarpetaDePrueba::nueva("fase1-set-m").unwrap();
    let datos = dir.ruta().join("datos");
    let raiz = dir.ruta().join("Casa");
    let fuera = dir.ruta().join("fuera");
    std::fs::create_dir_all(&datos).unwrap();
    let vol = carpetas::volumen_de(dir.ruta()).unwrap();
    let atm = vol.raiz.join(carpetas::CARPETA_INTERNA);
    let clave = nombre_clave();
    let internas = Arc::new(Mutex::new(Vec::new()));
    let en_la_papelera = Arc::new(Mutex::new(Vec::new()));
    let _limpieza = Limpieza {
        datos: datos.clone(),
        clave: clave.clone(),
        internas: internas.clone(),
        atmosphere_nueva: (!atm.exists()).then(|| atm.clone()),
        en_la_papelera: en_la_papelera.clone(),
        enviados_por_hijos: dir.ruta().join("enviados.txt"),
    };
    let apuntar = |rel: &str| en_la_papelera.lock().unwrap().push(raiz.join(rel));
    r.dato("carpeta de prueba", dir.ruta().display());
    let mut conocidos: HashSet<[u8; 32]> = HashSet::new();

    // 1 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Arrancar la app con datos de prueba y crear la identidad");
    let n = Nucleo::arrancar_en(&datos, &clave);
    match n.crear_identidad("Equipo de prueba · set M") {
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
    r.paso("Crear «Casa»: dos fotos, un texto, un PDF y una regla para ignorar «*.log»");
    let img1 = jpeg(300_000, 1);
    let playa = jpeg(400_000, 2);
    let informe = texto_integro("informe", 200, 1);
    let plano = pdf(0);
    escribir(&raiz.join("fotos/IMG_0001.jpg"), &img1);
    escribir(&raiz.join("fotos/2025/playa.jpg"), &playa);
    escribir(&raiz.join("docs/informe.txt"), &informe);
    escribir(&raiz.join("docs/plano.pdf"), &plano);
    for d in [&img1, &playa, &plano] {
        conocidos.insert(huella(d));
    }
    assert!(n.comprobar_carpeta(&raiz).unwrap().se_puede);
    let e = n
        .crear_carpeta_compartida_con("Casa", &[("*.log".into(), "excluir".into())])
        .unwrap();
    let id = e.id.clone();
    let interna = espacio::carpeta_interna(&vol.raiz, &espacio::id_de_hex(&id).unwrap());
    internas.lock().unwrap().push(interna.clone());
    esperar_listo(&n, &id, Duration::from_secs(300));
    esperar_quieta(&n, &id);
    let carpeta = |rel: &str| id_de(&interna, rel).unwrap();
    let ap = verificar_aparte(&raiz, &interna, &conocidos);
    assert_eq!((ap.archivos, ap.carpetas), (4, 3));
    r.ok("4 archivos y 3 carpetas; la verificación aparte cuadra");

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.29: añadir tres archivos a la carpeta que se está viendo");
    let nota = texto_integro("nota", 100, 9);
    let gato = jpeg(250_000, 7);
    let acta = pdf(3);
    conocidos.extend([huella(&gato), huella(&acta)]);
    let fechas = [
        original(&fuera.join("nota.txt"), &nota, 1),
        original(&fuera.join("gato.jpg"), &gato, 2),
        original(&fuera.join("acta.pdf"), &acta, 3),
    ];
    #[cfg(windows)]
    std::fs::write(
        format!("{}:Zone.Identifier", fuera.join("acta.pdf").display()),
        b"[ZoneTransfer]\r\nZoneId=3\r\n",
    )
    .unwrap();
    // Escribir la marca cambia la fecha del original: se le vuelve a poner la suya.
    #[cfg(windows)]
    std::fs::File::options()
        .write(true)
        .open(fuera.join("acta.pdf"))
        .unwrap()
        .set_modified(fechas[2])
        .unwrap();
    let antes_fuera = foto_fija(&fuera);
    let nombres = ["nota.txt", "gato.jpg", "acta.pdf"];
    let p = n
        .preparar_anadir(&id, &carpeta("docs"), &nombres.map(|x| fuera.join(x)))
        .unwrap();
    assert_eq!(
        (p.archivos, p.choques.len(), p.destino.as_str()),
        (3, 0, "docs")
    );
    assert!(p.corregidos.is_empty() && p.omitidos.is_empty() && !p.avisar && !p.nada);
    assert!(
        !raiz.join("docs/nota.txt").exists(),
        "preparar no copia nada"
    );
    let u = anadir(&n, &p, &[]);
    assert_eq!((u.anadidos, u.fallidos.len(), u.cancelado), (3, 0, false));
    assert_eq!(u.aviso, "3 archivos añadidos");
    for (x, f) in nombres.iter().zip(fechas) {
        let a = raiz.join("docs").join(x);
        assert_eq!(
            std::fs::read(&a).unwrap(),
            std::fs::read(fuera.join(x)).unwrap()
        );
        assert_eq!(
            std::fs::metadata(&a).unwrap().modified().unwrap(),
            f,
            "«{x}» conserva su fecha"
        );
    }
    #[cfg(windows)]
    {
        let m = std::fs::read(format!(
            "{}:Zone.Identifier",
            raiz.join("docs/acta.pdf").display()
        ))
        .unwrap();
        assert!(m.starts_with(b"[ZoneTransfer]"));
        r.ok("la marca «descargado de Internet» va con la copia");
    }
    assert_eq!(foto_fija(&fuera), antes_fuera, "los originales no se tocan");
    let v = versiones(&interna, &carpeta("docs/nota.txt"));
    assert_eq!(
        (
            v.len(),
            v[0].origen.as_str(),
            v[0].categoria.as_str(),
            v[0].guardado.as_str()
        ),
        (1, "interfaz", "texto", "chunks")
    );
    assert_eq!(
        versiones(&interna, &carpeta("docs/gato.jpg"))[0].guardado,
        "none"
    );
    assert_eq!(
        versiones(&interna, &carpeta("docs/acta.pdf"))[0].guardado,
        "whole"
    );
    esperar_quieta(&n, &id);
    let filtro = FiltroVista {
        tipos: vec!["anadir".into()],
        ..FiltroVista::default()
    };
    let act = n.actividad(Some(&id), &filtro, None).unwrap();
    assert_eq!(act.total, 3, "una entrada por archivo: {act:?}");
    assert!(temporales_en(&raiz).is_empty());
    r.ok("en el disco y en la lista, idénticos y con su fecha; los originales, intactos; texto con historial, foto sin él");

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso(
        "HU-1.29: una carpeta entera con 300 archivos, nombres que no valen y cosas que no entran",
    );
    let viaje = fuera.join("Viaje");
    for i in 0..290u32 {
        original(
            &viaje.join(format!("día {}/n{i:03}.txt", i % 7)),
            &texto_integro(&format!("n{i}"), 10, u64::from(i)),
            10,
        );
    }
    for i in 0..10u8 {
        let d = jpeg(60_000 + usize::from(i), 40 + i);
        conocidos.insert(huella(&d));
        original(&viaje.join(format!("fotos/v{i}.jpg")), &d, 11);
    }
    std::fs::create_dir_all(viaje.join("vacía")).unwrap();
    escribir(&viaje.join("Thumbs.db"), b"x");
    escribir(&viaje.join("traza.log"), b"registro\n");
    // Un nombre que Windows no deja escribir por la vía normal.
    let malo = atmosphere_core::nombres::ruta_en_disco(&viaje, "CON.txt");
    std::fs::write(&malo, texto_integro("con", 5, 5)).unwrap();
    #[cfg(unix)]
    {
        escribir(&viaje.join("a:b.txt"), &texto_integro("ab", 5, 6));
        std::os::unix::fs::symlink(fuera.join("nota.txt"), viaje.join("enlace.txt")).unwrap();
    }
    let antes_reg = entradas_del_registro(&interna);
    let p = n
        .preparar_anadir(&id, "", std::slice::from_ref(&viaje))
        .unwrap();
    assert_eq!(p.nombre.as_deref(), Some("Viaje"));
    assert!(p.choques.is_empty(), "{:?}", p.choques);
    assert_eq!(p.corregidos[0].original.rsplit('/').next(), Some("CON.txt"));
    assert_eq!(p.corregidos[0].nombre, "CON_.txt");
    assert!(
        p.omitidos.iter().any(|o| o.ruta == "Viaje/Thumbs.db"),
        "{:?}",
        p.omitidos
    );
    // A-12: el usuario escribe otro nombre; uno que no vale se rechaza.
    let mut otros: BTreeMap<String, String> = p
        .corregidos
        .iter()
        .map(|c| (c.original.clone(), c.nombre.clone()))
        .collect();
    otros.insert("Viaje/CON.txt".into(), "PRN".into());
    let err = n.cambiar_nombres_anadir(p.n, &otros).unwrap_err();
    assert!(err.contains("«PRN» no vale"), "{err}");
    otros.insert("Viaje/CON.txt".into(), "consola.txt".into());
    let p = n.cambiar_nombres_anadir(p.n, &otros).unwrap();
    let t = Instant::now();
    let u = anadir(&n, &p, &[]);
    let tarda = t.elapsed();
    let extra = u64::from(cfg!(unix));
    assert_eq!((u.anadidos, u.fallidos.len()), (302 + extra, 0), "{u:?}");
    assert!(raiz.join("Viaje/consola.txt").is_file());
    assert!(raiz.join("Viaje/vacía").is_dir());
    assert!(!raiz.join("Viaje/Thumbs.db").exists());
    esperar_quieta(&n, &id);
    assert_eq!(
        entradas_del_registro(&interna) - antes_reg,
        1,
        "la carpeta entera, una sola entrada"
    );
    let ap = verificar_aparte(&raiz, &interna, &conocidos);
    assert_eq!(ap.archivos as u64, 4 + 3 + 301 + extra);
    assert!(temporales_en(&raiz).is_empty());
    r.ok(&format!(
        "{} archivos en {}: idénticos, una sola entrada en la actividad; «CON.txt» entró como «consola.txt»; «traza.log», copiado e ignorado por la regla",
        u.anadidos,
        segundos(tarda)
    ));
    // Otra vez la misma carpeta: se junta, y no hay nada nuevo.
    let p = n
        .cambiar_nombres_anadir(
            n.preparar_anadir(&id, "", std::slice::from_ref(&viaje))
                .unwrap()
                .n,
            &otros,
        )
        .unwrap();
    assert!(p.nada && p.choques.is_empty(), "{p:?}");
    assert_eq!(p.iguales, 302 + extra);
    original(
        &viaje.join("día 0/nuevo.txt"),
        &texto_integro("nuevo", 9, 77),
        12,
    );
    let p = n
        .preparar_anadir(&id, "", std::slice::from_ref(&viaje))
        .unwrap();
    let p = n.cambiar_nombres_anadir(p.n, &otros).unwrap();
    assert_eq!((p.archivos, p.nada), (1, false));
    let u = anadir(&n, &p, &[]);
    assert_eq!((u.anadidos, u.carpetas), (1, 0));
    assert!(raiz.join("Viaje/día 0/nuevo.txt").is_file());
    r.ok("la misma carpeta otra vez se junta con la que hay: solo entra el archivo nuevo");

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.29: lo que no se puede: dentro de sí misma, los datos internos, dos a la vez");
    let err = n
        .preparar_anadir(&id, &carpeta("fotos"), std::slice::from_ref(&raiz))
        .unwrap_err();
    assert!(err.contains("dentro de sí misma"), "{err}");
    let err = n
        .preparar_anadir(&id, "", std::slice::from_ref(&interna))
        .unwrap_err();
    assert!(err.contains("datos internos"), "{err}");
    let p = n
        .preparar_anadir(&id, "", &[fuera.join("nota.txt")])
        .unwrap();
    n.olvidar_anadir();
    assert!(n.confirmar_anadir(p.n, &[], false).is_err());
    assert!(!raiz.join("nota.txt").exists());
    r.ok("rechazado con su motivo; un plan cancelado no se puede confirmar");

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.29: más de 1 GB: avisa, se cancela a mitad sin dejar nada, y se completa");
    let grande = fuera.join("vídeo.mp4");
    {
        use std::io::Write;
        let mut f = std::io::BufWriter::new(std::fs::File::create(&grande).unwrap());
        let trozo: Vec<u8> = b"\0\0\0\x18ftypmp42"
            .iter()
            .copied()
            .chain((0..(1u32 << 20) - 12).map(|i| (i ^ (i >> 7)) as u8))
            .collect();
        for i in 0..1_100u32 {
            f.write_all(&trozo[..trozo.len() - 4]).unwrap();
            f.write_all(&i.to_le_bytes()).unwrap();
        }
        f.flush().unwrap();
    }
    let p = n
        .preparar_anadir(&id, "", std::slice::from_ref(&grande))
        .unwrap();
    assert!(p.avisar && p.cabe, "{p:?}");
    assert_eq!(p.bytes, 1_100 << 20);
    #[cfg(windows)]
    assert!(p.libre.is_some_and(|l| l > p.bytes));
    r.dato(
        "aviso A-01",
        format!(
            "{} bytes, unos {} s, libres {:?}",
            p.bytes, p.segundos, p.libre
        ),
    );
    n.confirmar_anadir(p.n, &[], false).unwrap();
    let err = n
        .preparar_anadir(&id, "", &[fuera.join("nota.txt")])
        .unwrap_err();
    assert!(err.contains("Ya se está añadiendo"), "{err}");
    esperar(Duration::from_secs(60), "va por algún sitio", || {
        let a = info(&n, &id).anadir;
        assert!(a.en_curso, "terminó antes de poder cancelarla");
        (a.hechos > 50 << 20).then_some(())
    });
    n.cancelar_anadir(&id).unwrap();
    let u = esperar(Duration::from_secs(60), "se cancela", || {
        let a = info(&n, &id).anadir;
        (!a.en_curso).then(|| a.ultima.unwrap())
    })
    .0;
    assert!(u.cancelado && u.anadidos == 0, "{u:?}");
    assert!(!raiz.join("vídeo.mp4").exists() && temporales_en(&raiz).is_empty());
    r.ok("cancelado a mitad: ni archivo ni temporal");
    let p = n
        .preparar_anadir(&id, "", std::slice::from_ref(&grande))
        .unwrap();
    let t = Instant::now();
    let u = anadir(&n, &p, &[]);
    assert_eq!(u.anadidos, 1);
    let (a, b) = (
        foto_fija(&fuera)[&grande].0,
        foto_fija(&raiz)[&raiz.join("vídeo.mp4")].0,
    );
    assert_eq!(a, b);
    conocidos.insert(a);
    r.ok(&format!("completo e idéntico en {}", segundos(t.elapsed())));
    // «No volver a avisar en esta carpeta».
    let p = n
        .preparar_anadir(&id, &carpeta("docs"), std::slice::from_ref(&grande))
        .unwrap();
    assert!(p.avisar);
    assert_eq!(
        p.choques.len(),
        1,
        "ya está en la raíz con el mismo contenido"
    );
    n.confirmar_anadir(p.n, &["omitir".into()], true).unwrap();
    esperar(Duration::from_secs(60), "termina", || {
        (!info(&n, &id).anadir.en_curso).then_some(())
    });
    let p = n
        .preparar_anadir(&id, &carpeta("docs"), std::slice::from_ref(&grande))
        .unwrap();
    assert!(!p.avisar, "no vuelve a avisar en esta carpeta");
    n.olvidar_anadir();
    r.ok("«No volver a avisar en esta carpeta» se recuerda");

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.30: `IMG_0001.jpg` distinta de la que ya hay: cancelar, conservar y sustituir");
    let otra = jpeg(310_000, 50);
    conocidos.insert(huella(&otra));
    original(&fuera.join("IMG_0001.jpg"), &otra, 20);
    let fotos = carpeta("fotos");
    let pedir = || {
        n.preparar_anadir(&id, &fotos, &[fuera.join("IMG_0001.jpg")])
            .unwrap()
    };
    let p = pedir();
    assert_eq!(p.choques.len(), 1);
    let c = &p.choques[0];
    assert_eq!(
        (c.tipo, c.propuesta.as_str()),
        ("nombre", "IMG_0001 (2).jpg")
    );
    assert!(!c.como_version && c.opciones.contains(&"sustituir"));
    assert_eq!(
        (c.nuevo.tamano, c.actual.tamano),
        (otra.len() as u64, img1.len() as u64)
    );
    let mini = n.miniatura_anadir(p.n, 0, true).unwrap().unwrap();
    assert!(mini.starts_with("data:image/jpeg;base64,/9j/"));
    assert_ne!(Some(mini), n.miniatura_anadir(p.n, 0, false).unwrap());
    assert!(
        n.confirmar_anadir(p.n, &[], false).is_err(),
        "sin respuesta no se hace"
    );
    assert!(n
        .confirmar_anadir(p.n, &["renombrar".into()], false)
        .is_err());
    let antes = lista_viva(&interna);
    let reg = entradas_del_registro(&interna);
    n.olvidar_anadir();
    assert_eq!(
        (lista_viva(&interna), entradas_del_registro(&interna)),
        (antes, reg)
    );
    assert_eq!(
        std::fs::read(raiz.join("fotos/IMG_0001.jpg")).unwrap(),
        img1
    );
    r.ok("«Cancelar»: no cambia nada, ni en el disco, ni en la lista, ni en el registro");
    let u = anadir(&n, &pedir(), &["conservar"]);
    assert_eq!(u.anadidos, 1);
    assert_eq!(
        std::fs::read(raiz.join("fotos/IMG_0001.jpg")).unwrap(),
        img1
    );
    assert_eq!(
        std::fs::read(raiz.join("fotos/IMG_0001 (2).jpg")).unwrap(),
        otra
    );
    r.ok("«Conservar ambas»: quedan `IMG_0001.jpg` e `IMG_0001 (2).jpg`");
    let vieja = carpeta("fotos/IMG_0001.jpg");
    apuntar("fotos/IMG_0001.jpg");
    let u = anadir(&n, &pedir(), &["sustituir"]);
    assert_eq!(
        (u.sustituidos, u.anadidos, u.fallidos.len()),
        (1, 0, 0),
        "{u:?}"
    );
    assert_eq!(
        std::fs::read(raiz.join("fotos/IMG_0001.jpg")).unwrap(),
        otra
    );
    let nueva = carpeta("fotos/IMG_0001.jpg");
    assert_ne!(nueva, vieja, "la nueva es un archivo nuevo (ARQ 6.9)");
    let en_sistema = sistema::donde_esta(&raiz.join("fotos/IMG_0001.jpg"))
        .expect("la que había, en la papelera del sistema");
    assert_eq!(std::fs::read(&en_sistema).unwrap(), img1);
    let f = n
        .papelera(&id)
        .unwrap()
        .filas
        .into_iter()
        .find(|f| f.id == vieja)
        .expect("la que había, en la Papelera");
    assert!(f.restaurable, "{f:?}");
    assert_eq!(intenciones(&interna), 0);
    let res = n.restaurar_de_papelera(&id, &vieja).unwrap();
    assert_eq!(res.ruta, "fotos/IMG_0001 (restaurado).jpg");
    assert_eq!(std::fs::read(raiz.join(&res.ruta)).unwrap(), img1);
    esperar_quieta(&n, &id);
    verificar_aparte(&raiz, &interna, &conocidos);
    r.ok("«Sustituir»: la nueva ocupa el nombre; la que había, en las dos papeleras, y vuelve idéntica");

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("D-87: sustituir un texto y un documento crea una versión nueva");
    let informe2 = texto_integro("informe corregido", 220, 2);
    let plano2 = pdf(9);
    conocidos.insert(huella(&plano2));
    original(&fuera.join("informe.txt"), &informe2, 30);
    original(&fuera.join("plano.pdf"), &plano2, 31);
    let docs = carpeta("docs");
    let (fi, fp) = (carpeta("docs/informe.txt"), carpeta("docs/plano.pdf"));
    // Un cambio en el disco que la app todavía no ha guardado: no se puede perder.
    let sin_guardar = texto_integro("informe con prisa", 210, 3);
    let p = n
        .preparar_anadir(
            &id,
            &docs,
            &[fuera.join("informe.txt"), fuera.join("plano.pdf")],
        )
        .unwrap();
    assert!(p.choques.iter().all(|c| c.como_version), "{:?}", p.choques);
    escribir(&raiz.join("docs/informe.txt"), &sin_guardar);
    let u = anadir(&n, &p, &["sustituir", "sustituir"]);
    assert_eq!((u.sustituidos, u.fallidos.len()), (2, 0), "{u:?}");
    assert_eq!(
        std::fs::read(raiz.join("docs/informe.txt")).unwrap(),
        informe2
    );
    assert_eq!(std::fs::read(raiz.join("docs/plano.pdf")).unwrap(), plano2);
    assert_eq!(
        (carpeta("docs/informe.txt"), carpeta("docs/plano.pdf")),
        (fi.clone(), fp.clone())
    );
    let v = versiones(&interna, &fi);
    assert_eq!(
        v.iter()
            .map(|v| (v.huella.unwrap(), v.origen.as_str(), v.conservada))
            .collect::<Vec<_>>(),
        vec![
            (huella(&informe), "disco", true),
            (huella(&sin_guardar), "disco", true),
            (huella(&informe2), "interfaz", true)
        ]
    );
    let v = versiones(&interna, &fp);
    assert_eq!(v.len(), 2);
    assert!(v.iter().all(|v| v.conservada));
    let act = n
        .actividad(
            Some(&id),
            &FiltroVista {
                tipos: vec!["version_app".into()],
                ..FiltroVista::default()
            },
            None,
        )
        .unwrap();
    assert_eq!(act.total, 2, "{act:?}");
    n.restaurar(&id, &fp, 1).unwrap();
    assert_eq!(std::fs::read(raiz.join("docs/plano.pdf")).unwrap(), plano);
    esperar_quieta(&n, &id);
    verificar_aparte(&raiz, &interna, &conocidos);
    r.ok("mismo archivo con su historial; el cambio sin guardar quedó como v2 y lo añadido como v3; la v1 del PDF se restaura");
    // Un texto por encima del umbral no tiene copia previa: al sustituirlo, sí se guarda.
    n.cambiar_ajustes_carpeta(
        &id,
        atmosphere_app::nucleo::CambioAjustes {
            umbral_mb: Some(1),
            ..Default::default()
        },
    )
    .unwrap();
    let g1 = texto_integro("grande", 40_000, 4);
    let g2 = texto_integro("grande dos", 40_000, 5);
    assert!(g1.len() > 1 << 20);
    original(&fuera.join("datos.csv"), &g1, 32);
    anadir(
        &n,
        &n.preparar_anadir(&id, &docs, &[fuera.join("datos.csv")])
            .unwrap(),
        &[],
    );
    let fd = carpeta("docs/datos.csv");
    assert_eq!(versiones(&interna, &fd)[0].guardado, "none");
    original(&fuera.join("datos.csv"), &g2, 33);
    let p = n
        .preparar_anadir(&id, &docs, &[fuera.join("datos.csv")])
        .unwrap();
    let u = anadir(&n, &p, &["sustituir"]);
    assert_eq!(u.sustituidos, 1, "{u:?}");
    let v = versiones(&interna, &fd);
    assert!(v[0].conservada && v.len() == 2, "{v:?}");
    n.restaurar(&id, &fd, 1).unwrap();
    assert_eq!(std::fs::read(raiz.join("docs/datos.csv")).unwrap(), g1);
    r.ok("un texto grande sin copia previa se guarda entero antes de sustituirlo, y se restaura");

    // 9 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.31: la misma foto con otro nombre: no añadirla, renombrar la que está, conservar");
    esperar_quieta(&n, &id);
    original(&fuera.join("IMG_2041.jpg"), &playa, 40);
    let pedir = || {
        n.preparar_anadir(&id, &fotos, &[fuera.join("IMG_2041.jpg")])
            .unwrap()
    };
    let p = pedir();
    let c = &p.choques[0];
    assert_eq!(
        (c.tipo, c.actual.nombre.as_str(), c.actual.carpeta.as_str()),
        ("contenido", "playa.jpg", "Casa › fotos › 2025")
    );
    assert_eq!(c.opciones, ["omitir", "renombrar", "conservar"]);
    let antes = lista_viva(&interna);
    let u = anadir(&n, &p, &["omitir"]);
    assert_eq!((u.anadidos, u.aviso.as_str()), (0, "No se ha añadido nada"));
    assert_eq!(lista_viva(&interna), antes);
    r.ok("«No añadirla»: no cambia nada");
    let fpl = carpeta("fotos/2025/playa.jpg");
    let u = anadir(&n, &pedir(), &["renombrar"]);
    assert_eq!((u.renombrados, u.anadidos), (1, 0), "{u:?}");
    assert_eq!(carpeta("fotos/2025/IMG_2041.jpg"), fpl);
    assert!(
        !raiz.join("fotos/2025/playa.jpg").exists() && !raiz.join("fotos/IMG_2041.jpg").exists()
    );
    r.ok("«Renombrar la que está»: `playa.jpg` pasa a llamarse `IMG_2041.jpg`, sin moverse ni copiarse");
    // Con el mismo nombre en otra carpeta también se dice (no hay nada que renombrar).
    let p = pedir();
    assert_eq!(p.choques[0].opciones, ["omitir", "conservar"]);
    let u = anadir(&n, &p, &["conservar"]);
    assert_eq!(u.anadidos, 1);
    assert_eq!(
        std::fs::read(raiz.join("fotos/IMG_2041.jpg")).unwrap(),
        playa
    );
    let reg = entradas_del_registro(&interna);
    let p = pedir();
    assert!(p.nada && p.choques.is_empty() && p.iguales == 1);
    n.olvidar_anadir();
    assert_eq!(entradas_del_registro(&interna), reg);
    r.ok(
        "«Conservar ambas»: dos copias; la misma foto con el mismo nombre ni pregunta ni hace nada",
    );
    // Lo que está en la papelera no cuenta, y los textos repetidos no se preguntan.
    original(&fuera.join("otro gato.jpg"), &gato, 41);
    apuntar("docs/gato.jpg");
    n.enviar_a_papelera(&id, &[carpeta("docs/gato.jpg")])
        .unwrap();
    original(&fuera.join("copia de nota.txt"), &nota, 42);
    let p = n
        .preparar_anadir(
            &id,
            &fotos,
            &[fuera.join("otro gato.jpg"), fuera.join("copia de nota.txt")],
        )
        .unwrap();
    assert!(p.choques.is_empty(), "{:?}", p.choques);
    assert_eq!(anadir(&n, &p, &[]).anadidos, 2);
    r.ok("lo de la papelera no cuenta como repetido; un texto repetido no se pregunta");

    // 10 ────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.31: 20 fotos de una vez con 5 nombres ocupados, 4 repetidas y 1 igual");
    let tanda = fuera.join("tanda");
    std::fs::create_dir_all(raiz.join("álbum")).unwrap();
    let mut fuentes = Vec::new();
    for i in 0..20u8 {
        let d = jpeg(80_000 + usize::from(i) * 10, 100 + i);
        conocidos.insert(huella(&d));
        let f = tanda.join(format!("DSC_{i:04}.jpg"));
        original(&f, &d, 50);
        fuentes.push(f);
        if i < 5 {
            let otra = jpeg(70_000, 200 + i);
            conocidos.insert(huella(&otra));
            escribir(&raiz.join(format!("álbum/DSC_{i:04}.jpg")), &otra);
        } else if i < 9 {
            escribir(&raiz.join(format!("álbum/vieja {i}.jpg")), &d);
        } else if i == 9 {
            escribir(&raiz.join(format!("álbum/DSC_{i:04}.jpg")), &d);
        }
    }
    // Dos iguales entre sí, dentro de la misma tanda.
    let gemela = tanda.join("gemela.jpg");
    std::fs::copy(&fuentes[19], &gemela).unwrap();
    fuentes.push(gemela);
    esperar(Duration::from_secs(60), "el álbum en la lista", || {
        id_de(&interna, "álbum/DSC_0009.jpg")
    });
    esperar_quieta(&n, &id);
    let p = n.preparar_anadir(&id, &carpeta("álbum"), &fuentes).unwrap();
    let tipos: Vec<&str> = p.choques.iter().map(|c| c.tipo).collect();
    assert_eq!(tipos.iter().filter(|t| **t == "nombre").count(), 5);
    assert_eq!(tipos.iter().filter(|t| **t == "contenido").count(), 5);
    assert_eq!(p.iguales, 1);
    assert!(p.choques.last().unwrap().de_esta_tanda);
    // «Aplicar a todas»: una respuesta por tipo.
    let resp: Vec<&str> = tipos
        .iter()
        .map(|t| {
            if *t == "nombre" {
                "conservar"
            } else {
                "omitir"
            }
        })
        .collect();
    let u = anadir(&n, &p, &resp);
    assert_eq!((u.anadidos, u.fallidos.len()), (15, 0), "{u:?}");
    esperar_quieta(&n, &id);
    let album = disco(&raiz.join("álbum"));
    assert_eq!(album.len(), 5 + 4 + 1 + 15);
    for i in 0..5 {
        assert!(album.contains_key(&format!("DSC_{i:04} (2).jpg")));
    }
    verificar_aparte(&raiz, &interna, &conocidos);
    r.ok(
        "5 con «(2)», 5 repetidas sin añadir (una, de la misma tanda), 1 que ya estaba y 10 nuevas",
    );

    // 11 ────────────────────────────────────────────────────────────────────────────────
    r.paso("ARQ 6.9: si aparece otra con ese nombre después de preguntar, se conservan las dos");
    let tardia = jpeg(90_000, 60);
    let intrusa = jpeg(91_000, 61);
    conocidos.extend([huella(&tardia), huella(&intrusa)]);
    original(&fuera.join("tardía.jpg"), &tardia, 60);
    let p = n
        .preparar_anadir(&id, &fotos, &[fuera.join("tardía.jpg")])
        .unwrap();
    assert!(p.choques.is_empty());
    escribir(&raiz.join("fotos/tardía.jpg"), &intrusa);
    let u = anadir(&n, &p, &[]);
    assert_eq!(u.con_otro_nombre[0].nombre, "tardía (2).jpg", "{u:?}");
    assert_eq!(
        std::fs::read(raiz.join("fotos/tardía.jpg")).unwrap(),
        intrusa
    );
    assert_eq!(
        std::fs::read(raiz.join("fotos/tardía (2).jpg")).unwrap(),
        tardia
    );
    // Y si el original cambia después de preguntar, no se añade algo que no se enseñó.
    let p = n
        .preparar_anadir(&id, "", &[fuera.join("nota.txt")])
        .unwrap();
    escribir(&fuera.join("nota.txt"), &texto_integro("cambiada", 120, 1));
    let u = anadir(&n, &p, &[]);
    assert_eq!((u.anadidos, u.fallidos.len()), (0, 1), "{u:?}");
    assert!(!raiz.join("nota.txt").exists());
    r.ok("nada se pisa, y se dice; un original que cambia entre medias no se añade");

    // 12 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Las capturas del usuario (`target/fotos-set-m`)");
    let suyas = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("target")
        .join("fotos-set-m");
    let mut fs: Vec<PathBuf> = std::fs::read_dir(&suyas)
        .map(|it| {
            it.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file())
                .collect()
        })
        .unwrap_or_default();
    fs.sort();
    if fs.is_empty() {
        r.dato("sin capturas", suyas.display());
    } else {
        for f in &fs {
            conocidos.insert(huella(&std::fs::read(f).unwrap()));
        }
        let antes = foto_fija(&suyas);
        let p = n.preparar_anadir(&id, &fotos, &fs).unwrap();
        let resp = vec!["conservar"; p.choques.len()];
        let u = anadir(&n, &p, &resp);
        assert_eq!(u.anadidos as usize, fs.len(), "{u:?}");
        assert_eq!(foto_fija(&suyas), antes);
        // Otra vez, con otro nombre: se reconocen todas.
        let copias = fuera.join("renombradas");
        std::fs::create_dir_all(&copias).unwrap();
        let mut otras = Vec::new();
        for (i, f) in fs.iter().enumerate() {
            let c = copias.join(format!(
                "copia {i}.{}",
                f.extension().unwrap().to_string_lossy()
            ));
            std::fs::copy(f, &c).unwrap();
            otras.push(c);
        }
        let p = n.preparar_anadir(&id, "", &otras).unwrap();
        assert_eq!(p.choques.len(), fs.len(), "{:?}", p.choques);
        for i in 0..p.choques.len() {
            let m = n.miniatura_anadir(p.n, i, false).unwrap();
            assert!(m.is_none_or(|m| m.starts_with("data:image/")));
        }
        n.olvidar_anadir();
        r.ok(&format!(
            "{} añadidas idénticas y reconocidas con otro nombre",
            fs.len()
        ));
    }
    esperar_quieta(&n, &id);
    let (c, _) = comprobar(&n, &id);
    assert!(c.correcta, "{c:?}");
    r.ok(&format!(
        "«Comprobar carpeta»: correcto, {} archivos",
        c.archivos
    ));
    drop(n);

    // 13 ────────────────────────────────────────────────────────────────────────────────
    r.paso("El proceso muere en cada paso de añadir y de sustituir; al abrir, todo en orden");
    let hf = dir.ruta().join("hijo-fuera");
    let base = Hijo {
        datos: datos.clone(),
        clave: clave.clone(),
        espacio: id.clone(),
        raiz: raiz.clone(),
        dir: dir.ruta().to_path_buf(),
    };
    let puntos: &[(&str, &str)] = &[
        ("nuevo", "anadir-copiado"),
        ("nuevo", "anadir-puesto"),
        ("carpeta", "anadir-copiado"),
        ("carpeta", "anadir-montada"),
        ("carpeta", "anadir-carpeta-puesta"),
        ("sustituir-texto", "anadir-copiado"),
        ("sustituir-texto", "anadir-apartado"),
        ("sustituir-texto", "anadir-colocado"),
        ("sustituir-texto", "anadir-version"),
        ("sustituir-foto", "anadir-copiado"),
        ("sustituir-foto", "anadir-apuntado"),
        ("sustituir-foto", "papelera-enlazados"),
        ("sustituir-foto", "papelera-enviados"),
        ("sustituir-foto", "anadir-hueco"),
        ("sustituir-foto", "anadir-sustituido"),
    ];
    for (k, (obra, punto)) in puntos.iter().enumerate() {
        let k8 = k as u8;
        let _ = std::fs::remove_dir_all(&hf);
        // Cada vez, contenido nuevo; lo que se va a sustituir, puesto antes con la app abierta.
        let (que, viejo, nuevo): (&str, Option<Vec<u8>>, Vec<u8>) = match *obra {
            "nuevo" => (
                "nuevo.txt",
                None,
                texto_integro(&format!("nuevo {k}"), 80, k as u64),
            ),
            "carpeta" => (
                "Montaje",
                None,
                texto_integro(&format!("montaje {k}"), 80, k as u64),
            ),
            "sustituir-texto" => (
                "muerte.txt",
                Some(texto_integro(&format!("antes {k}"), 90, k as u64)),
                texto_integro(&format!("después {k}"), 95, k as u64),
            ),
            _ => (
                "muerte.jpg",
                Some(jpeg(120_000 + k, 150 + k8)),
                jpeg(130_000 + k, 170 + k8),
            ),
        };
        for p in [
            raiz.join("nuevo.txt"),
            raiz.join("muerte.txt"),
            raiz.join("muerte.jpg"),
        ] {
            let _ = std::fs::remove_file(p);
        }
        let _ = std::fs::remove_dir_all(raiz.join("Montaje"));
        if let Some(v) = &viejo {
            conocidos.insert(huella(v));
            escribir(&raiz.join(que), v);
        }
        conocidos.insert(huella(&nuevo));
        if *obra == "carpeta" {
            for i in 0..5 {
                original(&hf.join(format!("Montaje/sub/m{i}.txt")), &nuevo, 70);
            }
        } else {
            original(&hf.join(que), &nuevo, 70);
        }
        let n = Nucleo::arrancar_en(&datos, &clave);
        esperar_listo(&n, &id, Duration::from_secs(300));
        esperar_arranque(&n, &id);
        esperar_quieta(&n, &id);
        drop(n);
        let antes = lista_viva(&interna);
        let originales = foto_fija(&hf);
        let vida = morir_en(&base, obra, punto);
        let n = Nucleo::arrancar_en(&datos, &clave);
        let t = Instant::now();
        esperar_listo(&n, &id, Duration::from_secs(600));
        esperar_arranque(&n, &id);
        esperar_quieta(&n, &id);
        let (c, _) = comprobar(&n, &id);
        assert!(c.correcta, "«{obra}/{punto}»: {c:?}");
        let ap = verificar_aparte(&raiz, &interna, &conocidos);
        nada_desaparece(&interna, &antes);
        assert_eq!(
            foto_fija(&hf),
            originales,
            "«{punto}»: el original no se toca"
        );
        assert_eq!(intenciones(&interna), 0, "«{punto}»: queda una intención");
        let tmp = temporales_en(&raiz);
        assert!(
            tmp.iter()
                .all(|t| t.contains(&format!("-{}", std::process::id()))),
            "«{obra}/{punto}»: quedan temporales: {tmp:?}"
        );
        let queda = std::fs::read(raiz.join(que)).ok();
        let como = match (*obra, *punto) {
            ("nuevo" | "carpeta", "anadir-copiado") | ("carpeta", "anadir-montada") => {
                assert!(!raiz.join(que).exists(), "«{punto}»: no se llegó a colocar");
                "no llegó a entrar"
            }
            ("nuevo", _) => {
                assert_eq!(queda.as_ref(), Some(&nuevo));
                "entró entero"
            }
            ("carpeta", _) => {
                assert_eq!(disco(&raiz.join("Montaje")).len(), 6, "la carpeta entera");
                "la carpeta entró entera"
            }
            (_, p) => {
                let viejo = viejo.as_ref().unwrap();
                let esta_el_nuevo = queda.as_ref() == Some(&nuevo);
                assert!(
                    esta_el_nuevo || queda.as_ref() == Some(viejo),
                    "«{p}»: el sitio tiene lo de antes o lo nuevo, entero"
                );
                let debe = matches!(
                    p,
                    "anadir-version" | "papelera-enviados" | "anadir-hueco" | "anadir-sustituido"
                );
                assert_eq!(esta_el_nuevo, debe, "«{obra}/{p}»");
                let ahora = carpeta(que);
                let antes_id = espacio::hex_id(&antes[que].0.as_slice().try_into().unwrap());
                if *obra == "sustituir-texto" {
                    assert_eq!(ahora, antes_id, "es el mismo archivo");
                    assert_eq!(
                        versiones(&interna, &ahora).last().unwrap().huella.unwrap(),
                        huella(if debe { &nuevo } else { viejo })
                    );
                } else if debe {
                    let f = n
                        .papelera(&id)
                        .unwrap()
                        .filas
                        .into_iter()
                        .find(|f| f.id == antes_id)
                        .expect("la que había, en la papelera");
                    assert!(f.restaurable, "«{p}»: {f:?}");
                } else {
                    assert_eq!(ahora, antes_id);
                }
                if debe {
                    "terminó de sustituirse; lo de antes se puede recuperar"
                } else {
                    "sigue lo de antes, como estaba"
                }
            }
        };
        r.ok(&format!(
            "{obra} · {punto}: murió a los {}; al abrir, en {}: correcto, {} archivos; {como}",
            segundos(vida),
            segundos(t.elapsed()),
            ap.archivos
        ));
        drop(n);
    }

    // 14 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Al final: la carpeta correcta y el registro firmado, sin alterar");
    let n = Nucleo::arrancar_en(&datos, &clave);
    esperar_listo(&n, &id, Duration::from_secs(300));
    esperar_quieta(&n, &id);
    let (c, _) = comprobar(&n, &id);
    assert!(c.correcta, "{c:?}");
    let reg = n.comprobar_registro(Some(&id)).unwrap();
    assert!(reg[0].resultado.correcta, "{:?}", reg[0].resultado);
    r.ok(&format!(
        "{} archivos y {} versiones, correctos; el registro ({} entradas), correcto",
        c.archivos, c.versiones, reg[0].resultado.entradas
    ));
    drop(n);
    r.fin();
}
