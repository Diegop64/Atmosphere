//! Lo común de las baterías N y O de la fase 1 (`D-74`): el relato en la consola, la limpieza,
//! las esperas, los archivos de muestra, el proceso hijo que muere a propósito y la
//! verificación hecha aparte (el disco con `std::fs` y la lista con SQL propio).

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used)]

pub mod app;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use atmosphere_app::nucleo::{
    InfoEspacio, Nucleo, PlanVista, ResultadoAnadir, ResultadoCoherencia,
};
use atmosphere_core::almacen::Almacen;
use atmosphere_core::db::rusqlite::{params, Connection, OpenFlags};
use atmosphere_core::espacio::{self, Lector};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_platform::{carpetas, papelera as sistema};

// ── Relato en la consola ────────────────────────────────────────────────────────────────

pub struct Relato {
    pub paso: u32,
    pub inicio_paso: Instant,
    pub nombre: &'static str,
}

impl Relato {
    pub fn empezar(nombre: &'static str, titulo: &str) -> Self {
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

    pub fn paso(&mut self, que: &str) {
        self.tiempo_del_paso();
        self.paso += 1;
        self.inicio_paso = Instant::now();
        println!();
        println!("[{:>2}] {que}", self.paso);
    }

    pub fn ok(&self, que: &str) {
        println!("     ✓ {que}");
    }

    pub fn dato(&self, clave: &str, valor: impl std::fmt::Display) {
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

    pub fn fin(&self) {
        self.tiempo_del_paso();
        println!();
        println!(" {}: {} pasos, todo correcto.", self.nombre, self.paso);
        println!("══════════════════════════════════════════════════════════════════════");
    }
}

// ── Limpieza ────────────────────────────────────────────────────────────────────────────

pub struct Limpieza {
    pub datos: PathBuf,
    pub clave: String,
    pub internas: Arc<Mutex<Vec<PathBuf>>>,
    pub atmosphere_nueva: Option<PathBuf>,
    /// Lo enviado a la papelera del sistema (por su ruta original): se saca al terminar.
    pub en_la_papelera: Arc<Mutex<Vec<PathBuf>>>,
    /// Lo que enviaron los procesos hijos (una ruta original por línea).
    pub enviados_por_hijos: PathBuf,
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
pub fn quitar_de_la_papelera(en_papelera: &Path) -> std::io::Result<()> {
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

pub fn info(n: &Nucleo, id: &str) -> InfoEspacio {
    n.espacios().into_iter().find(|e| e.id == id).unwrap()
}

pub fn esperar<T>(limite: Duration, que: &str, mut f: impl FnMut() -> Option<T>) -> (T, Duration) {
    let t = Instant::now();
    loop {
        if let Some(x) = f() {
            return (x, t.elapsed());
        }
        assert!(t.elapsed() < limite, "no llega: {que}");
        std::thread::sleep(Duration::from_millis(25));
    }
}

pub fn esperar_listo(n: &Nucleo, id: &str, limite: Duration) -> InfoEspacio {
    esperar(limite, "carpeta leída y preparada", || {
        let i = info(n, id);
        assert!(i.error.is_none(), "{:?}", i.error);
        (i.estado == "listo" && i.por_preparar == 0).then_some(i)
    })
    .0
}

/// Nada pendiente en la vigilancia y, durante la ventana de estabilidad y un poco más, nada
/// nuevo: lo que tuviera que avisar el sistema ya se ha mirado.
pub fn esperar_quieta(n: &Nucleo, id: &str) {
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

pub fn esperar_arranque(n: &Nucleo, id: &str) -> atmosphere_app::nucleo::InfoArranque {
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
pub fn comprobar(n: &Nucleo, id: &str) -> (ResultadoCoherencia, Duration) {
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

pub fn escribir(ruta: &Path, datos: &[u8]) {
    std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    std::fs::write(ruta, datos).unwrap();
}

/// Un texto que lleva al final la huella de lo anterior: si queda a medias, se nota.
pub fn texto_integro(etiqueta: &str, lineas: usize, semilla: u64) -> Vec<u8> {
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
pub fn integro(d: &[u8]) -> bool {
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
pub fn jpeg(n: usize, semilla: u8) -> Vec<u8> {
    let mut v = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0];
    v.extend((0..n).map(|i| (i as u8).wrapping_mul(31).wrapping_add(semilla) ^ (i >> 9) as u8));
    v.extend([0xFF, 0xD9]);
    v
}

pub fn segundos(d: Duration) -> String {
    format!("{:.2} s", d.as_secs_f64())
}

pub fn id_de(interna: &Path, ruta: &str) -> Option<String> {
    Lector::abrir(interna)
        .unwrap()
        .id_de_ruta(ruta)
        .unwrap()
        .map(|i| espacio::hex_id(&i))
}

/// Lo que la app nunca mira (igual que sus exclusiones fijas y sus temporales).
pub fn no_se_mira(nombre: &str) -> bool {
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
pub fn disco(raiz: &Path) -> BTreeMap<String, bool> {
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
pub fn temporales_en(raiz: &Path) -> Vec<String> {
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
pub type Vivas = BTreeMap<String, Viva>;
/// `(file_id, carpeta, huella de la versión actual)`.
pub type Viva = (Vec<u8>, bool, Option<Vec<u8>>);

pub fn conexion(interna: &Path) -> Connection {
    Connection::open_with_flags(
        interna.join("space.sqlite"),
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .unwrap()
}

pub fn lista_viva(interna: &Path) -> Vivas {
    lista_con_ignorados(interna).0
}

/// Como [`lista_viva`], y además las rutas de lo ignorado por una regla (entradas vivas con
/// `excluded`): en el disco, eso y lo de dentro no se compara.
pub fn lista_con_ignorados(interna: &Path) -> (Vivas, Vec<String>) {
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
pub struct Aparte {
    pub archivos: usize,
    pub carpetas: usize,
    pub versiones: usize,
}

/// La verificación hecha aparte: el disco con `std::fs` contra la lista con SQL propio, la
/// huella de cada archivo contra la de su versión actual, cada versión guardada
/// reconstruida, y cada texto de la prueba entero. `conocidos`: huellas de los contenidos
/// que no son texto íntegro (las fotos que escribe la prueba).
pub fn verificar_aparte(raiz: &Path, interna: &Path, conocidos: &HashSet<[u8; 32]>) -> Aparte {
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
pub fn nada_desaparece(interna: &Path, antes: &Vivas) {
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

/// Un PDF pequeño: un documento.
pub fn pdf(semilla: u8) -> Vec<u8> {
    b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n1 0 obj << >> endobj\n"
        .iter()
        .copied()
        .chain((0..40_000u32).map(|i| (i % 251) as u8 ^ semilla))
        .chain(*b"\n%%EOF\n")
        .collect()
}

pub fn huella(d: &[u8]) -> [u8; 32] {
    *blake3::hash(d).as_bytes()
}

/// Escribe un original con fecha de hace unos años (la copia la tiene que conservar).
pub fn original(ruta: &Path, datos: &[u8], hace_dias: u64) -> SystemTime {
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
pub fn foto_fija(dir: &Path) -> BTreeMap<PathBuf, ([u8; 32], SystemTime)> {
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
pub fn anadir(n: &Nucleo, p: &PlanVista, respuestas: &[&str]) -> ResultadoAnadir {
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

pub fn versiones(interna: &Path, id: &str) -> Vec<atmosphere_core::espacio::VersionHistorial> {
    let mut v = Lector::abrir(interna)
        .unwrap()
        .versiones(&espacio::id_de_hex(id).unwrap())
        .unwrap();
    v.sort_by_key(|v| v.numero);
    v
}

pub fn entradas_del_registro(interna: &Path) -> i64 {
    conexion(interna)
        .query_row("SELECT count(*) FROM log", [], |f| f.get(0))
        .unwrap()
}

// ── El proceso hijo ─────────────────────────────────────────────────────────────────────

/// Lo que necesita un hijo: la app abierta sobre los mismos datos.
pub struct Hijo {
    /// El nombre del test que hace de hijo.
    pub test: &'static str,
    pub datos: PathBuf,
    pub clave: String,
    pub espacio: String,
    pub raiz: PathBuf,
    pub dir: PathBuf,
}

/// Lanza este mismo binario como hijo para que haga `obra` y muera en `punto`, y comprueba que
/// murió ahí.
pub fn morir_en(base: &Hijo, obra: &str, punto: &str) -> Duration {
    let t = Instant::now();
    let salida = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", base.test, "--nocapture", "--test-threads=1"])
        .env("ATM_HIJO_DATOS", &base.datos)
        .env("ATM_HIJO_CLAVE", &base.clave)
        .env("ATM_HIJO_ESPACIO", &base.espacio)
        .env("ATM_HIJO_RAIZ", &base.raiz)
        .env("ATM_HIJO_DIR", &base.dir)
        .env("ATM_HIJO_OBRA", obra)
        .env(atmosphere_core::fallos::VARIABLE, punto)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
        .wait_with_output()
        .unwrap();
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

/// En el hijo: la obra y dónde hacerla. `None` si no es un hijo.
pub fn soy_hijo() -> Option<(Hijo, String)> {
    let v = |x: &str| std::env::var(x).ok();
    Some((
        Hijo {
            test: "",
            datos: v("ATM_HIJO_DATOS")?.into(),
            clave: v("ATM_HIJO_CLAVE")?,
            espacio: v("ATM_HIJO_ESPACIO")?,
            raiz: v("ATM_HIJO_RAIZ")?.into(),
            dir: v("ATM_HIJO_DIR")?.into(),
        },
        v("ATM_HIJO_OBRA")?,
    ))
}

// ── Preparar una batería ────────────────────────────────────────────────────────────────

/// Una batería en marcha: su carpeta, la app y lo que hay que limpiar.
pub struct Bateria {
    pub dir: CarpetaDePrueba,
    pub datos: PathBuf,
    pub clave: String,
    pub raiz_del_disco: PathBuf,
    pub internas: Arc<Mutex<Vec<PathBuf>>>,
    pub en_la_papelera: Arc<Mutex<Vec<PathBuf>>>,
    pub limpieza: Limpieza,
}

impl Bateria {
    pub fn nueva(set: &str) -> Self {
        let dir = CarpetaDePrueba::nueva(&format!("fase1-set-{set}")).unwrap();
        let datos = dir.ruta().join("datos");
        std::fs::create_dir_all(&datos).unwrap();
        let vol = carpetas::volumen_de(dir.ruta()).unwrap();
        let atm = vol.raiz.join(carpetas::CARPETA_INTERNA);
        let clave = format!("Atmosphere-test-set-{set}-{}", std::process::id());
        let internas = Arc::new(Mutex::new(Vec::new()));
        let en_la_papelera = Arc::new(Mutex::new(Vec::new()));
        let limpieza = Limpieza {
            datos: datos.clone(),
            clave: clave.clone(),
            internas: internas.clone(),
            atmosphere_nueva: (!atm.exists()).then_some(atm),
            en_la_papelera: en_la_papelera.clone(),
            enviados_por_hijos: dir.ruta().join("enviados.txt"),
        };
        Self {
            dir,
            datos,
            clave,
            raiz_del_disco: vol.raiz,
            internas,
            en_la_papelera,
            limpieza,
        }
    }

    pub fn arrancar(&self) -> Nucleo {
        Nucleo::arrancar_en(&self.datos, &self.clave)
    }

    /// Crea la identidad; `false` si este equipo no puede (y se dice en grande).
    pub fn identidad(&self, n: &Nucleo, r: &Relato, nombre: &str) -> bool {
        match n.crear_identidad(nombre) {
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

    /// Comparte `raiz` y espera a que esté al día. Devuelve su identificador y su carpeta
    /// interna.
    pub fn compartir(
        &self,
        n: &Nucleo,
        raiz: &Path,
        nombre: &str,
        reglas: &[(String, String)],
    ) -> (String, PathBuf) {
        let c = n.comprobar_carpeta(raiz).unwrap();
        assert!(c.se_puede, "{:?}", c.motivos);
        let e = n.crear_carpeta_compartida_con(nombre, reglas).unwrap();
        let interna =
            espacio::carpeta_interna(&self.raiz_del_disco, &espacio::id_de_hex(&e.id).unwrap());
        self.internas.lock().unwrap().push(interna.clone());
        esperar_listo(n, &e.id, Duration::from_secs(300));
        esperar_quieta(n, &e.id);
        (e.id, interna)
    }
}

/// El registro entero, comprobado desde la app.
pub fn registro_correcto(n: &Nucleo, id: &str) {
    for c in n.comprobar_registro(Some(id)).unwrap() {
        assert!(c.resultado.correcta, "registro: {:?}", c.resultado);
    }
}

pub fn seq_de(interna: &Path) -> i64 {
    conexion(interna)
        .query_row("SELECT seq FROM space", [], |f| f.get(0))
        .unwrap()
}
