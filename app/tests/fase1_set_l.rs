//! Batería de integración del set L de la fase 1 (`D-74`, `D-86`): coherencia y cierres
//! inesperados.
//!
//! - **HU-1.42**: «Comprobar carpeta» da correcto cuando la lista, el disco y el historial
//!   coinciden; un byte cambiado a mano en un paquete del historial señala exactamente las
//!   versiones que usan ese bloque (calculadas aparte), y solo esas, con A-39 y el historial
//!   marcado; una diferencia que la vigilancia no ve (mismo tamaño y fecha) sale y se arregla;
//!   tras **10 000 operaciones aleatorias** (crear, modificar, renombrar, mover, borrar y
//!   restaurar; desde la app y desde fuera) da correcto.
//! - **HU-1.43**: un proceso hijo con la app muere **en cada paso de cada operación**
//!   (`core::fallos`: el alta, guardar una versión, cambiar un paquete lleno, las reglas,
//!   restaurar —también **entre los dos renombrados de `D-69`**—, crear y deshacer una
//!   carpeta, mover, enviar a la papelera y devolver de ella). Al volver a abrir: coherente,
//!   ningún archivo a medias ni desaparecido, la ruta de `D-69` nunca vacía (el reconciliador
//!   no lo toma por un borrado), sin temporales (los `*.atm-sust-*.tmp` y demás se borran al
//!   arrancar) y los paquetes sin sellar, salvo el último, sellados. Después, el proceso se
//!   mata **a ciegas** desde fuera, en momentos al azar, mientras restaura, borra y añade.
//!
//! **Sin atajos:** la app es la de verdad (`atmosphere_app::nucleo`, identidad en el chip,
//! la vigilancia de Windows); lo «de fuera» lo hace este test en el disco; los hijos son
//! procesos de verdad que mueren de verdad (`abort` o `TerminateProcess`). Cada comprobación
//! de la app se contrasta con una verificación **hecha aparte** que no usa
//! `core::coherencia`: recorre el disco con `std::fs`, lee la lista con su propio SQL,
//! calcula cada huella y reconstruye cada versión. Cada archivo de texto que escribe la
//! prueba lleva al final la huella de lo anterior: uno a medias se nota. Al terminar se borra
//! todo, también lo enviado a la papelera del sistema, también si el test falla.
//!
//! La semilla de lo aleatorio sale en la consola; con `ATM_SEMILLA=<n>` se repite igual.
//!
//! ```text
//! .\pruebas -Completas 1l
//! cargo test --release -p atmosphere-app --test fase1_set_l -- --ignored --nocapture --test-threads=1
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::too_many_lines)]

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atmosphere_app::nucleo::{InfoEspacio, Nucleo, ResultadoCoherencia};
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
    format!("Atmosphere-test-set-l-{}", std::process::id())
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

/// Como un programa que guarda bien: un temporal en la misma carpeta y un renombrado (así,
/// si el proceso muere, el archivo queda como estaba o como debía quedar).
fn escribir_atomico(ruta: &Path, datos: &[u8]) {
    std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    let tmp = ruta.with_file_name(format!(
        "~${}.escribiendo",
        ruta.file_name().unwrap().to_string_lossy()
    ));
    std::fs::write(&tmp, datos).unwrap();
    std::fs::rename(&tmp, ruta).unwrap();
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

/// Texto de alta entropía (64 símbolos): se comprime poco y llena paquetes. Íntegro, como
/// [`texto_integro`].
fn texto_denso(bytes: usize, semilla: u64) -> Vec<u8> {
    const S: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    // splitmix64: cada carácter, 6 bits de azar de verdad (zstd apenas lo comprime).
    let mut x = semilla;
    let mut v = Vec::with_capacity(bytes + 80);
    while v.len() < bytes {
        for _ in 0..76 {
            x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = x;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            v.push(S[(z >> 58) as usize]);
        }
        v.push(b'\n');
    }
    let h = blake3::hash(&v);
    v.extend(format!("#atm-integro {}\n", h.to_hex()).as_bytes());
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

/// Azar repetible (xorshift).
struct Azar(u64);

impl Azar {
    fn siguiente(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn hasta(&mut self, n: usize) -> usize {
        (self.siguiente() % (n.max(1) as u64)) as usize
    }

    fn uno<'a, T>(&mut self, v: &'a [T]) -> Option<&'a T> {
        (!v.is_empty()).then(|| &v[self.hasta(v.len())])
    }
}

fn semilla() -> u64 {
    std::env::var("ATM_SEMILLA")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or_else(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos() as u64
                | 1
        })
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

// ── El proceso hijo (HU-1.43) ───────────────────────────────────────────────────────────

/// Lanza este mismo binario como hijo, con la app abierta sobre los mismos datos, para que
/// haga `obra` (y muera donde diga `punto`, si lo hay).
fn hijo(base: &Hijo, obra: &str, punto: Option<&str>, semilla: u64) -> std::process::Child {
    let _ = std::fs::remove_file(base.dir.join("hijo-listo"));
    let mut c = Command::new(std::env::current_exe().unwrap());
    c.args(["--exact", "hijo_set_l", "--nocapture", "--test-threads=1"])
        .env("ATM_HIJO_DATOS", &base.datos)
        .env("ATM_HIJO_CLAVE", &base.clave)
        .env("ATM_HIJO_ESPACIO", &base.espacio)
        .env("ATM_HIJO_RAIZ", &base.raiz)
        .env("ATM_HIJO_RAIZ2", &base.raiz2)
        .env("ATM_HIJO_DIR", &base.dir)
        .env("ATM_HIJO_OBRA", obra)
        .env("ATM_HIJO_SEMILLA", semilla.to_string())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    match punto {
        Some(p) => c.env(atmosphere_core::fallos::VARIABLE, p),
        None => c.env_remove(atmosphere_core::fallos::VARIABLE),
    };
    c.spawn().unwrap()
}

/// Lo que necesita un hijo.
struct Hijo {
    datos: PathBuf,
    clave: String,
    espacio: String,
    raiz: PathBuf,
    raiz2: PathBuf,
    dir: PathBuf,
}

/// Espera a que el hijo muera en `punto` y lo comprueba en lo que escribió.
fn morir_en(base: &Hijo, obra: &str, punto: &str) -> Duration {
    let t = Instant::now();
    let h = hijo(base, obra, Some(punto), 1);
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

/// El hijo: con la app abierta (como si fuera la ventana), hace su obra. Si llega al final
/// sin morir, falla: lo que se prueba es la muerte. Sin las variables, no hace nada.
#[test]
fn hijo_set_l() {
    let (Ok(datos), Ok(clave), Ok(espacio), Ok(raiz), Ok(dir), Ok(obra)) = (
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
    let id = espacio.as_str();
    // «arrancar» muere en lo que haga la app sola al abrir: no espera a que esté lista.
    if obra != "arrancar" {
        esperar_listo(&n, id, Duration::from_secs(300));
        esperar_quieta(&n, id);
    }
    let interna = espacio_interno(&n, id);
    let apuntar_envio = |rel: &str| {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("enviados.txt"))
            .unwrap();
        writeln!(f, "{}", raiz.join(rel).display()).unwrap();
    };
    std::fs::write(dir.join("hijo-listo"), b"").unwrap();
    match obra.as_str() {
        "arrancar" => {
            std::thread::sleep(Duration::from_secs(240));
        }
        "crear-otra" => {
            let raiz2 = PathBuf::from(std::env::var("ATM_HIJO_RAIZ2").unwrap());
            assert!(n.comprobar_carpeta(&raiz2).unwrap().se_puede);
            let nombre = raiz2.file_name().unwrap().to_string_lossy().into_owned();
            let _ = n.crear_carpeta_compartida_con(&nombre, &[]);
            std::thread::sleep(Duration::from_secs(240));
        }
        "quitar-regla" => {
            let _ = n.cambiar_reglas(id, &[]);
            std::thread::sleep(Duration::from_secs(240));
        }
        "restaurar" => {
            let h = id_de(&interna, "historia.txt").unwrap();
            let _ = n.restaurar(id, &h, 1);
        }
        "nueva-carpeta" => {
            let _ = n.nueva_carpeta(id, "", "Nueva del hijo");
        }
        "deshacer-carpeta" => {
            n.nueva_carpeta(id, "", "Para deshacer").unwrap();
            let _ = n.deshacer();
        }
        "mover" => {
            let a = id_de(&interna, "mover/uno.txt").unwrap();
            let b = id_de(&interna, "mover/dos.txt").unwrap();
            let destino = id_de(&interna, "destino").unwrap();
            let _ = n.mover(id, &[a, b], &destino);
        }
        "enviar" => {
            let foto = id_de(&interna, "fotos/para-enviar.jpg").unwrap();
            let txt = id_de(&interna, "enviar.txt").unwrap();
            apuntar_envio("fotos/para-enviar.jpg");
            apuntar_envio("enviar.txt");
            let _ = n.enviar_a_papelera(id, &[foto, txt]);
        }
        "devolver" => {
            let f = n
                .papelera(id)
                .unwrap()
                .filas
                .into_iter()
                .find(|f| f.nombre == "devolver")
                .expect("«devolver» en la papelera");
            let _ = n.restaurar_de_papelera(id, &f.id);
        }
        "carga" => carga(&n, id, &raiz, &interna, &apuntar_envio),
        otra => panic!("obra desconocida: {otra}"),
    }
    // Si sigue vivo, no murió donde debía (o la obra terminó antes de llegar al punto).
    std::thread::sleep(Duration::from_secs(5));
    panic!("el hijo tenía que morir antes de llegar aquí (obra «{obra}»)");
}

fn espacio_interno(n: &Nucleo, id: &str) -> PathBuf {
    let raiz = PathBuf::from(info(n, id).ruta);
    let v = carpetas::volumen_de(&raiz).unwrap();
    espacio::carpeta_interna(&v.raiz, &espacio::id_de_hex(id).unwrap())
}

/// La obra que se mata a ciegas: sin parar, restaurar, borrar (a la papelera) y añadir, con
/// algún cambio y renombrado, hasta que lo maten.
fn carga(n: &Nucleo, id: &str, raiz: &Path, interna: &Path, apuntar: &dyn Fn(&str)) {
    let mut az = Azar(
        std::env::var("ATM_HIJO_SEMILLA")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(7)
            | 1,
    );
    let mut k = 0u64;
    loop {
        k += 1;
        let vivos: Vec<(String, Viva)> = lista_viva(interna)
            .into_iter()
            .filter(|(r, x)| !x.1 && r.starts_with("carga/"))
            .collect();
        match az.hasta(6) {
            0 | 1 => {
                // Añadir (como lo guarda un programa: temporal y renombrado).
                let r = format!("carga/n{}-{k}.txt", az.siguiente() % 1000);
                escribir_atomico(&raiz.join(&r), &texto_integro(&r, 20 + az.hasta(400), k));
            }
            2 => {
                if let Some((r, _)) = az.uno(&vivos) {
                    escribir_atomico(&raiz.join(r), &texto_integro(r, 10 + az.hasta(300), k));
                }
            }
            3 => {
                if let Some((r, x)) = az.uno(&vivos) {
                    let fid = espacio::hex_id(&x.0.clone().try_into().unwrap());
                    let vs = Lector::abrir(interna)
                        .unwrap()
                        .versiones(&espacio::id_de_hex(&fid).unwrap())
                        .unwrap();
                    if let Some(v) = vs.iter().find(|v| v.conservada && !v.actual) {
                        let _ = n.restaurar(id, &fid, v.numero);
                    }
                    let _ = r;
                }
            }
            4 => {
                if let Some((r, x)) = az.uno(&vivos) {
                    apuntar(r);
                    let _ = n.enviar_a_papelera(
                        id,
                        &[espacio::hex_id(&x.0.clone().try_into().unwrap())],
                    );
                }
            }
            _ => {
                let filas = n.papelera(id).map(|p| p.filas).unwrap_or_default();
                if let Some(f) = az.uno(&filas) {
                    let _ = n.restaurar_de_papelera(id, &f.id);
                }
            }
        }
    }
}

// ── La batería ──────────────────────────────────────────────────────────────────────────

/// Las 10 000 operaciones aleatorias del paso 7 (HU-1.42): 50 vueltas de 180 desde fuera
/// (en el disco) y 20 desde la app. Devuelve el recuento por tipo.
#[allow(clippy::cognitive_complexity)]
fn diez_mil(
    r: &Relato,
    n: &Nucleo,
    id: &str,
    raiz: &Path,
    interna: &Path,
    az: &mut Azar,
    apuntar: &dyn Fn(&str),
) -> BTreeMap<&'static str, (u64, u64)> {
    let mut cuenta: BTreeMap<&'static str, (u64, u64)> = BTreeMap::new();
    let mut anotar = |que: &'static str, bien: bool| {
        let c = cuenta.entry(que).or_default();
        if bien {
            c.0 += 1;
        } else {
            c.1 += 1;
        }
    };
    let mut k = 0u64;
    let t0 = Instant::now();
    for vuelta in 0..50 {
        // 180 desde fuera.
        for _ in 0..180 {
            k += 1;
            let d = disco(raiz);
            let archivos: Vec<&String> = d
                .iter()
                .filter(|(p, c)| !**c && p.starts_with("azar/"))
                .map(|x| x.0)
                .collect();
            let mut carpetas_azar: Vec<String> = d
                .iter()
                .filter(|(p, c)| **c && p.starts_with("azar/"))
                .map(|x| x.0.clone())
                .collect();
            carpetas_azar.push("azar".into());
            let mucho = archivos.len() > 400;
            let tipo = match az.hasta(100) {
                x if x < 20 && !mucho => "crear",
                x if x < 50 => "modificar",
                x if x < 65 => "renombrar",
                x if x < 78 => "mover",
                x if x < 95 => "borrar",
                _ => "crear carpeta",
            };
            let hecho = match tipo {
                "crear" => {
                    let c = az.uno(&carpetas_azar).unwrap().clone();
                    let p = raiz.join(format!("{c}/f{k}.txt"));
                    escribir(&p, &texto_integro(&format!("f{k}"), 5 + az.hasta(600), k));
                    true
                }
                "modificar" => az.uno(&archivos).is_some_and(|a| {
                    std::fs::write(raiz.join(a), texto_integro(a, 5 + az.hasta(600), k)).is_ok()
                }),
                "renombrar" => az.uno(&archivos).is_some_and(|a| {
                    let p = raiz.join(a);
                    std::fs::rename(&p, p.with_file_name(format!("r{k}.txt"))).is_ok()
                }),
                "mover" => az.uno(&archivos).is_some_and(|a| {
                    let c = az.uno(&carpetas_azar).unwrap();
                    std::fs::rename(raiz.join(a), raiz.join(format!("{c}/m{k}.txt"))).is_ok()
                }),
                "borrar" => {
                    // De vez en cuando, una carpeta entera.
                    if az.hasta(20) == 0 && carpetas_azar.len() > 3 {
                        let c = az.uno(&carpetas_azar[..carpetas_azar.len() - 1]).unwrap();
                        std::fs::remove_dir_all(raiz.join(c)).is_ok()
                    } else {
                        az.uno(&archivos)
                            .is_some_and(|a| std::fs::remove_file(raiz.join(a)).is_ok())
                    }
                }
                _ => {
                    let c = az.uno(&carpetas_azar).unwrap().clone();
                    if c.matches('/').count() < 3 {
                        std::fs::create_dir(raiz.join(format!("{c}/d{k}"))).is_ok()
                    } else {
                        std::fs::create_dir(raiz.join(format!("azar/d{k}"))).is_ok()
                    }
                }
            };
            anotar(tipo, hecho);
        }
        esperar_quieta(n, id);
        // 20 desde la app.
        for _ in 0..20 {
            k += 1;
            let l = lista_viva(interna);
            let archivos: Vec<(&String, String)> = l
                .iter()
                .filter(|(p, x)| !x.1 && p.starts_with("azar/"))
                .map(|(p, x)| (p, espacio::hex_id(&x.0.clone().try_into().unwrap())))
                .collect();
            let carpetas_l: Vec<String> = l
                .iter()
                .filter(|(p, x)| x.1 && (p.starts_with("azar/") || p.as_str() == "azar"))
                .map(|(_, x)| espacio::hex_id(&x.0.clone().try_into().unwrap()))
                .collect();
            let tipo = match az.hasta(7) {
                0 => "app: renombrar",
                1 => "app: mover",
                2 => "app: nueva carpeta",
                3 => "app: a la papelera",
                4 => "app: devolver de la papelera",
                5 => "app: restaurar una versión",
                _ => "app: deshacer",
            };
            let hecho = match tipo {
                "app: renombrar" => az
                    .uno(&archivos)
                    .is_some_and(|(_, f)| n.renombrar(id, f, &format!("a{k}.txt")).is_ok()),
                "app: mover" => match (az.uno(&archivos).cloned(), az.uno(&carpetas_l).cloned()) {
                    (Some((_, f)), Some(c)) => n.mover(id, &[f], &c).is_ok(),
                    _ => false,
                },
                "app: nueva carpeta" => az
                    .uno(&carpetas_l)
                    .is_some_and(|c| n.nueva_carpeta(id, c, &format!("c{k}")).is_ok()),
                "app: a la papelera" => az.uno(&archivos).is_some_and(|(p, f)| {
                    apuntar(p);
                    n.enviar_a_papelera(id, std::slice::from_ref(f)).is_ok()
                }),
                "app: devolver de la papelera" => {
                    let filas: Vec<_> = n
                        .papelera(id)
                        .unwrap()
                        .filas
                        .into_iter()
                        .filter(|f| f.restaurable && f.ubicacion.starts_with("azar"))
                        .collect();
                    az.uno(&filas)
                        .is_some_and(|f| n.restaurar_de_papelera(id, &f.id).is_ok())
                }
                "app: restaurar una versión" => {
                    let con_varias: Vec<&(&String, String)> = archivos
                        .iter()
                        .filter(|(_, f)| {
                            Lector::abrir(interna)
                                .unwrap()
                                .versiones(&espacio::id_de_hex(f).unwrap())
                                .unwrap()
                                .iter()
                                .filter(|v| v.conservada)
                                .count()
                                >= 2
                        })
                        .collect();
                    az.uno(&con_varias).is_some_and(|(_, f)| {
                        let v = Lector::abrir(interna)
                            .unwrap()
                            .versiones(&espacio::id_de_hex(f).unwrap())
                            .unwrap();
                        let anterior = v.iter().find(|x| x.conservada && !x.actual).unwrap();
                        n.restaurar(id, f, anterior.numero).is_ok()
                    })
                }
                _ => n.deshacer().is_ok_and(|x| x.is_some()),
            };
            anotar(tipo, hecho);
        }
        if (vuelta + 1) % 10 == 0 {
            r.dato(
                "operaciones",
                format!(
                    "{} de 10 000 ({}; {} archivos en «azar»)",
                    (vuelta + 1) * 200,
                    segundos(t0.elapsed()),
                    disco(raiz)
                        .iter()
                        .filter(|(p, c)| !**c && p.starts_with("azar/"))
                        .count()
                ),
            );
        }
    }
    assert_eq!(k, 10_000);
    cuenta
}

#[test]
#[ignore = "batería del set L de la fase 1 (D-74): .\\pruebas -Completas 1l"]
fn fase1_set_l_coherencia_y_cierres_inesperados() {
    let mut r = Relato::empezar(
        "Set L",
        "Set L de la fase 1 · coherencia y cierres inesperados (HU-1.42, HU-1.43)",
    );
    let dir = CarpetaDePrueba::nueva("fase1-set-l").unwrap();
    let datos = dir.ruta().join("datos");
    let raiz = dir.ruta().join("Casa");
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
    let semilla = semilla();
    let mut az = Azar(semilla);
    r.dato("carpeta de prueba", dir.ruta().display());
    r.dato("semilla (ATM_SEMILLA)", semilla);
    let mut conocidos: HashSet<[u8; 32]> = HashSet::new();

    // 1 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Arrancar la app con datos de prueba y crear la identidad");
    let mut n = Nucleo::arrancar_en(&datos, &clave);
    match n.crear_identidad("Equipo de prueba · set L") {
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
    r.paso("Crear «Casa»: textos (uno con 3 versiones), un PDF, fotos y una carpeta ignorada");
    escribir(
        &raiz.join("historia.txt"),
        &texto_integro("historia", 3_000, 5),
    );
    for i in 0..30 {
        escribir(
            &raiz.join(format!("docs/d{i:02}.txt")),
            &texto_integro(&format!("d{i}"), 50 + i * 20, i as u64),
        );
    }
    escribir(&raiz.join("mover/uno.txt"), &texto_integro("uno", 30, 1));
    escribir(&raiz.join("mover/dos.txt"), &texto_integro("dos", 30, 2));
    std::fs::create_dir_all(raiz.join("destino")).unwrap();
    escribir(&raiz.join("enviar.txt"), &texto_integro("enviar", 40, 3));
    for i in 0..3 {
        escribir(
            &raiz.join(format!("devolver/t{i}.txt")),
            &texto_integro(&format!("t{i}"), 40, 10 + i),
        );
    }
    for i in 0..5 {
        escribir(
            &raiz.join(format!("excluida/x{i}.txt")),
            &texto_integro(&format!("x{i}"), 40, 20 + i),
        );
    }
    for i in 0..30 {
        escribir(
            &raiz.join(format!("carga/c{i:02}.txt")),
            &texto_integro(&format!("c{i}"), 40 + i, 30 + i as u64),
        );
    }
    std::fs::create_dir_all(raiz.join("azar")).unwrap();
    let mut fotos = vec![(
        "fotos/para-enviar.jpg".to_string(),
        jpeg(3 * 1024 * 1024, 1),
    )];
    for i in 0..5 {
        fotos.push((
            format!("fotos/f{i}.jpg"),
            jpeg(500_000 + i * 1000, 2 + i as u8),
        ));
    }
    for (p, d) in &fotos {
        escribir(&raiz.join(p), d);
        conocidos.insert(*blake3::hash(d).as_bytes());
    }
    let pdf: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n1 0 obj << >> endobj\n"
        .iter()
        .copied()
        .chain((0..60_000u32).map(|i| (i % 251) as u8))
        .chain(*b"\n%%EOF\n")
        .collect();
    escribir(&raiz.join("documento.pdf"), &pdf);
    conocidos.insert(*blake3::hash(&pdf).as_bytes());
    assert!(n.comprobar_carpeta(&raiz).unwrap().se_puede);
    let regla = [("excluida/".to_string(), "excluir".to_string())];
    let e = n.crear_carpeta_compartida_con("Casa", &regla).unwrap();
    let id = e.id.clone();
    let interna = espacio::carpeta_interna(&vol.raiz, &espacio::id_de_hex(&id).unwrap());
    internas.lock().unwrap().push(interna.clone());
    let i = esperar_listo(&n, &id, Duration::from_secs(300));
    for k in 1..=2 {
        std::thread::sleep(Duration::from_millis(30));
        escribir(
            &raiz.join("historia.txt"),
            &texto_integro("historia", 3_000 + 200 * k, 5),
        );
        let hid = id_de(&interna, "historia.txt").unwrap();
        esperar(
            Duration::from_secs(60),
            "versión nueva de historia.txt",
            || {
                (Lector::abrir(&interna)
                    .unwrap()
                    .versiones(&espacio::id_de_hex(&hid).unwrap())
                    .unwrap()
                    .len()
                    == k + 1)
                    .then_some(())
            },
        );
    }
    esperar_quieta(&n, &id);
    let ap = verificar_aparte(&raiz, &interna, &conocidos);
    assert_eq!(
        ap.archivos,
        1 + 30 + 2 + 1 + 3 + 30 + 6 + 1,
        "sin los 5 de «excluida/»"
    );
    r.ok(&format!(
        "{} archivos y {} carpetas en la lista ({} del recorrido inicial); «historia.txt» con 3 versiones; la verificación aparte cuadra ({} versiones reconstruidas)",
        ap.archivos, ap.carpetas, i.archivos, ap.versiones
    ));

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.42: «Comprobar carpeta» con todo en orden");
    let (c, tarda) = comprobar(&n, &id);
    assert!(c.correcta, "{c:?}");
    assert_eq!(c.archivos as usize, ap.archivos);
    assert_eq!(c.carpetas as usize, ap.carpetas);
    assert_eq!(c.contenidos as usize, ap.versiones);
    assert!(c.diferencias.is_empty() && c.danadas.is_empty() && c.lista.is_empty());
    assert_eq!((c.sin_preparar, c.total_diferencias), (0, 0));
    let total_disco: u64 = disco(&raiz)
        .iter()
        .filter(|(p, c)| !**c && !p.starts_with("excluida"))
        .map(|(p, _)| std::fs::metadata(raiz.join(p)).unwrap().len())
        .sum();
    assert!(c.bytes >= total_disco, "leyó cada archivo entero");
    assert!(
        n.avisos().iter().all(|a| a.id != "A-39"),
        "sin A-39 con el historial bien"
    );
    r.ok(&format!(
        "«correcto» en {}: {} archivos y {} carpetas iguales en el disco, {} versiones reconstruidas, {} leídos (lo mismo que la verificación aparte)",
        segundos(tarda),
        c.archivos,
        c.carpetas,
        c.versiones,
        c.bytes
    ));

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.42: dañar a mano un bloque de un paquete del historial");
    let hid = id_de(&interna, "historia.txt").unwrap();
    let hist = n.historial(&id, &hid).unwrap();
    assert_eq!(hist.versiones.len(), 3);
    // El último bloque de la v1: lleva su línea final, que no está en las demás.
    let cx = conexion(&interna);
    let (m1, vid1): (Vec<u8>, i64) = cx
        .query_row(
            "SELECT c.manifest, v.version_id FROM versions v JOIN contents c ON c.content_hash = v.content_hash
              WHERE v.file_id = ?1 AND v.version_no = 1",
            params![&espacio::id_de_hex(&hid).unwrap()[..]],
            |f| Ok((f.get(0)?, f.get(1)?)),
        )
        .unwrap();
    let bloque = m1.chunks_exact(36).last().unwrap()[..32].to_vec();
    // Calculado aparte: las versiones cuyo contenido lista ese bloque.
    let mut esperadas: BTreeSet<i64> = BTreeSet::new();
    let contenidos: Vec<(Vec<u8>, Option<Vec<u8>>)> = cx
        .prepare("SELECT content_hash, manifest FROM contents WHERE storage = 'chunks'")
        .unwrap()
        .query_map([], |f| Ok((f.get(0)?, f.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let usan: HashSet<Vec<u8>> = contenidos
        .into_iter()
        .filter(|(h, m)| match m {
            None => *h == bloque,
            Some(m) => m.chunks_exact(36).any(|e| e[..32] == bloque[..]),
        })
        .map(|(h, _)| h)
        .collect();
    let vs: Vec<(i64, Vec<u8>)> = cx
        .prepare("SELECT version_id, content_hash FROM versions WHERE storage = 'chunks'")
        .unwrap()
        .query_map([], |f| Ok((f.get(0)?, f.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    for (v, h) in vs {
        if usan.contains(&h) {
            esperadas.insert(v);
        }
    }
    assert_eq!(esperadas, BTreeSet::from([vid1]), "solo lo usa la v1");
    let (pack, offset): (i64, i64) = cx
        .query_row(
            "SELECT pack_id, offset FROM chunks WHERE chunk_hash = ?1",
            params![&bloque],
            |f| Ok((f.get(0)?, f.get(1)?)),
        )
        .unwrap();
    drop(cx);
    let archivo_paquete = interna.join("packs").join(format!("{pack:06}.pack"));
    let pos = u64::try_from(offset).unwrap() + 1 + 32 + 3;
    let cambiar_byte = |p: &Path, pos: u64| {
        use std::io::{Read, Seek, SeekFrom, Write};
        let mut f = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(p)
            .unwrap();
        f.seek(SeekFrom::Start(pos)).unwrap();
        let mut b = [0u8; 1];
        f.read_exact(&mut b).unwrap();
        f.seek(SeekFrom::Start(pos)).unwrap();
        f.write_all(&[b[0] ^ 0x5A]).unwrap();
        f.sync_all().unwrap();
    };
    cambiar_byte(&archivo_paquete, pos);
    r.dato(
        "dañado",
        format!("byte {pos} del paquete {pack} (el último bloque de la v1 de «historia.txt»)"),
    );
    let (c, tarda) = comprobar(&n, &id);
    assert!(!c.correcta);
    let halladas: BTreeSet<i64> = c.danadas.iter().map(|d| d.version_id).collect();
    assert_eq!(halladas, esperadas, "{c:?}");
    assert_eq!((c.versiones_afectadas, c.archivos_afectados), (1, 1));
    assert_eq!(c.danadas[0].ruta, "historia.txt");
    assert_eq!(c.danadas[0].numero, 1);
    assert!(c.diferencias.is_empty() && c.lista.is_empty(), "{c:?}");
    r.ok(&format!(
        "en {}: señala la v1 de «historia.txt» y solo esa (lo mismo que se calculó aparte); el disco, bien",
        segundos(tarda)
    ));
    let a39: Vec<_> = n.avisos().into_iter().filter(|a| a.id == "A-39").collect();
    assert_eq!(a39.len(), 1);
    assert_eq!(a39[0].titulo, "Parte del historial de Casa está dañado.");
    assert!(
        a39[0].texto.starts_with(
            "Afecta a 1 versión de 1 archivo. Los archivos actuales no están afectados."
        ),
        "{}",
        a39[0].texto
    );
    assert_eq!(a39[0].ver_lista.as_deref(), Some(id.as_str()));
    let hist = n.historial(&id, &hid).unwrap();
    for v in &hist.versiones {
        assert_eq!(v.danada.is_some(), v.numero == 1, "v{}", v.numero);
    }
    let antes = std::fs::read(raiz.join("historia.txt")).unwrap();
    assert!(
        n.restaurar(&id, &hid, 1).is_err(),
        "la v1 no se puede restaurar"
    );
    assert!(n.restaurar(&id, &hid, 2).is_ok(), "la v2 sí");
    esperar_quieta(&n, &id);
    assert_eq!(
        std::fs::read(raiz.join("historia.txt")).unwrap(),
        texto_integro("historia", 3_200, 5)
    );
    assert_ne!(antes, texto_integro("historia", 3_200, 5));
    r.ok("A-39 «Afecta a 1 versión de 1 archivo»; en su historial solo la v1 sale dañada; restaurarla falla y la v2 se restaura bien");
    cambiar_byte(&archivo_paquete, pos);
    let (c, _) = comprobar(&n, &id);
    assert!(c.correcta, "{c:?}");
    assert!(n.avisos().iter().all(|a| a.id != "A-39"));
    verificar_aparte(&raiz, &interna, &conocidos);
    r.ok("con el byte devuelto, «correcto» otra vez y A-39 desaparece");

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.42: un cambio que la vigilancia no ve (mismo tamaño y fecha) y «Arreglar»");
    let p = raiz.join("docs/d00.txt");
    let fecha = std::fs::metadata(&p).unwrap().modified().unwrap();
    let mut d = std::fs::read(&p).unwrap();
    d[0] = if d[0] == b'X' { b'Y' } else { b'X' };
    std::fs::write(&p, &d).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&p)
        .unwrap()
        .set_modified(fecha)
        .unwrap();
    conocidos.insert(*blake3::hash(&d).as_bytes());
    let did = id_de(&interna, "docs/d00.txt").unwrap();
    let versiones_d = |x: &str| {
        Lector::abrir(&interna)
            .unwrap()
            .versiones(&espacio::id_de_hex(x).unwrap())
            .unwrap()
            .len()
    };
    let v0 = versiones_d(&did);
    esperar_quieta(&n, &id);
    assert_eq!(versiones_d(&did), v0, "la vigilancia no lo ve");
    let (c, _) = comprobar(&n, &id);
    let difs: Vec<(String, String)> = c
        .diferencias
        .iter()
        .map(|d| (d.ruta.clone(), d.tipo.clone()))
        .collect();
    assert_eq!(
        difs,
        vec![("docs/d00.txt".to_string(), "contenido".to_string())]
    );
    assert_eq!(c.repasos, 1, "se volvió a mirar una vez y siguió");
    r.ok("sale exactamente «docs/d00.txt: el contenido no es el de su versión actual»");
    let hechas = info(&n, &id).coherencia.hechas;
    assert_eq!(n.arreglar_coherencia(&id).unwrap(), 1);
    let (c, _) = esperar(
        Duration::from_secs(300),
        "la comprobación tras arreglar",
        || {
            let x = info(&n, &id).coherencia;
            (!x.en_curso && x.hechas > hechas).then_some(x)
        },
    );
    assert!(c.ultima.as_ref().unwrap().correcta, "{c:?}");
    assert_eq!(
        versiones_d(&did),
        v0 + 1,
        "una versión con lo que hay en el disco"
    );
    verificar_aparte(&raiz, &interna, &conocidos);
    r.ok("«Arreglar»: una versión nueva con lo del disco y, al volver a comprobar, correcto");

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.43: temporales que dejó otro proceso, borrados al arrancar (TT-0.03)");
    let ajeno = 4_000_000_001u32;
    let plantados = [
        format!("docs/.d01.txt.atm-sust-{ajeno}-1.tmp"),
        format!(".historia.txt.atm-apartado-{ajeno}-2.tmp"),
        format!(".atm-restaurar-{ajeno}-3"),
        format!(".atm-despertar-{ajeno}"),
    ];
    drop(n);
    for t in &plantados {
        if t.starts_with(".atm-restaurar-") {
            escribir(&raiz.join(t).join("dentro.txt"), b"x");
        } else {
            escribir(&raiz.join(t), b"temporal");
        }
    }
    n = Nucleo::arrancar_en(&datos, &clave);
    esperar_listo(&n, &id, Duration::from_secs(300));
    let arr = esperar_arranque(&n, &id);
    let borrados: BTreeSet<String> = arr.temporales_borrados.iter().cloned().collect();
    assert_eq!(borrados, plantados.iter().cloned().collect::<BTreeSet<_>>());
    assert!(arr.temporales_fallidos.is_empty());
    assert!(temporales_en(&raiz)
        .iter()
        .all(|t| t.contains(&format!("-{}", std::process::id()))));
    esperar_quieta(&n, &id);
    verificar_aparte(&raiz, &interna, &conocidos);
    r.ok("al abrir se borran exactamente los cuatro; lo demás, igual");

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.42: 10 000 operaciones aleatorias, desde fuera y desde la app");
    let t = Instant::now();
    let cuenta = diez_mil(&r, &n, &id, &raiz, &interna, &mut az, &apuntar);
    esperar_quieta(&n, &id);
    for (que, (bien, no)) in &cuenta {
        r.dato(
            que,
            format!("{bien} hechas, {no} sin hacer (no había con qué o no se podía)"),
        );
    }
    let hechas_app: u64 = cuenta
        .iter()
        .filter(|(q, _)| q.starts_with("app:"))
        .map(|(_, c)| c.0)
        .sum();
    assert!(
        hechas_app >= 500,
        "la app hizo de verdad sus operaciones ({hechas_app} de 1 000)"
    );
    let (c, tarda) = comprobar(&n, &id);
    assert!(c.correcta, "{c:?}");
    let ap = verificar_aparte(&raiz, &interna, &conocidos);
    assert_eq!(c.archivos as usize, ap.archivos);
    r.ok(&format!(
        "en {}: tras las 10 000, «correcto» ({} archivos, {} versiones, en {}); la verificación aparte cuadra",
        segundos(t.elapsed()),
        c.archivos,
        c.versiones,
        segundos(tarda)
    ));

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.43: el proceso muere en cada paso de cada operación; al abrir, todo en orden");
    drop(n);
    let raiz_otra = dir.ruta().join("Otra");
    for i in 0..6_000 {
        escribir(
            &raiz_otra.join(format!("s{}/o{i:04}.txt", i / 500)),
            &texto_integro(&format!("o{i}"), 3, i as u64),
        );
    }
    let raiz_otra2 = dir.ruta().join("Otra2");
    for i in 0..10 {
        escribir(
            &raiz_otra2.join(format!("p{i}.txt")),
            &texto_integro("p", 3, i),
        );
    }
    let mut base = Hijo {
        datos: datos.clone(),
        clave: clave.clone(),
        espacio: id.clone(),
        raiz: raiz.clone(),
        raiz2: raiz_otra.clone(),
        dir: dir.ruta().to_path_buf(),
    };
    let puntos: [(&str, &str); 22] = [
        ("arrancar", "bloques-escritos"),
        ("arrancar", "bloques-confirmados"),
        ("crear-otra", "alta-lote"),
        ("crear-otra", "alta-antes-de-cerrar"),
        ("quitar-regla", "reglas-confirmadas"),
        ("quitar-regla", "incorporar-lote"),
        ("restaurar", "restaurar-temporal"),
        ("restaurar", "restaurar-apartado"),
        ("restaurar", "restaurar-colocado"),
        ("restaurar", "restaurar-confirmado"),
        ("nueva-carpeta", "carpeta-creada"),
        ("deshacer-carpeta", "deshacer-carpeta"),
        ("mover", "mover-uno"),
        ("mover", "mover-todo"),
        ("enviar", "papelera-enlazados"),
        ("enviar", "papelera-enviados"),
        ("devolver", "papelera-temporal-escrito"),
        ("devolver", "papelera-anotada"),
        ("devolver", "papelera-colocada"),
        ("devolver", "papelera-colocada"),
        ("arrancar", "bloques-escritos"),
        ("arrancar", "paquete-nuevo"),
    ];
    let mut otras: Vec<(String, PathBuf)> = Vec::new();
    for (k, (obra, punto)) in puntos.iter().enumerate() {
        // Lo que necesita cada obra, con la app abierta (y cerrada otra vez).
        {
            let n = Nucleo::arrancar_en(&datos, &clave);
            esperar_listo(&n, &id, Duration::from_secs(300));
            esperar_quieta(&n, &id);
            match *obra {
                "quitar-regla" => {
                    if n.reglas(&id).unwrap().reglas.is_empty() {
                        n.cambiar_reglas(&id, &regla).unwrap();
                        esperar_quieta(&n, &id);
                    }
                    // Algo nuevo dentro de lo ignorado: al quitar la regla hay que leerlo.
                    escribir(
                        &raiz.join(format!("excluida/nuevo-{k}.txt")),
                        &texto_integro(&format!("nuevo {k}"), 30, k as u64),
                    );
                    esperar_quieta(&n, &id);
                }
                "mover" => {
                    let destino = id_de(&interna, "destino").unwrap();
                    let carpeta = id_de(&interna, "mover").unwrap();
                    for nombre in ["uno.txt", "dos.txt"] {
                        if let Some(x) = id_de(&interna, &format!("destino/{nombre}")) {
                            n.mover(&id, &[x], &carpeta).unwrap();
                        }
                    }
                    let _ = destino;
                    esperar_quieta(&n, &id);
                }
                "devolver" => {
                    if let Some(x) = id_de(&interna, "devolver") {
                        apuntar("devolver");
                        n.enviar_a_papelera(&id, &[x]).unwrap();
                        esperar_quieta(&n, &id);
                    }
                }
                "enviar" => {
                    // Los dos, vivos y en su sitio (de un envío anterior vuelven de la papelera).
                    for nombre in ["para-enviar.jpg", "enviar.txt"] {
                        let filas = n.papelera(&id).unwrap().filas;
                        if let Some(f) = filas.iter().find(|f| f.nombre == nombre) {
                            n.restaurar_de_papelera(&id, &f.id).unwrap();
                        }
                    }
                    esperar_quieta(&n, &id);
                }
                _ => {}
            }
        }
        match (*obra, *punto) {
            ("arrancar", "paquete-nuevo") => {
                // Más de 128 MB de bloques nuevos: se llena un paquete y se abre otro.
                for i in 0..5 {
                    let d = texto_denso(45 * 1024 * 1024, 100 + i);
                    escribir(&raiz.join(format!("grandes/g{i}.txt")), &d);
                }
            }
            ("arrancar", _) => {
                let p = raiz.join(format!("docs/d{:02}.txt", 2 + k % 20));
                escribir(
                    &p,
                    &texto_integro(&format!("cambio {k}"), 200 + k, k as u64),
                );
            }
            ("crear-otra", "alta-lote") => base.raiz2.clone_from(&raiz_otra),
            ("crear-otra", _) => base.raiz2.clone_from(&raiz_otra2),
            _ => {}
        }
        let antes = lista_viva(&interna);
        let pendientes_antes = {
            let x = conexion(&interna);
            let n: i64 = x
                .query_row(
                    "SELECT count(*) FROM log WHERE action IN ('borrar') ",
                    [],
                    |f| f.get(0),
                )
                .unwrap_or(0);
            n
        };
        let vida = morir_en(&base, obra, punto);
        // Abrir otra vez.
        let n = Nucleo::arrancar_en(&datos, &clave);
        let t = Instant::now();
        esperar_listo(&n, &id, Duration::from_secs(600));
        let arr = esperar_arranque(&n, &id);
        esperar(
            Duration::from_secs(120),
            "restauraciones pendientes",
            || info(&n, &id).restauraciones.is_empty().then_some(()),
        );
        esperar_quieta(&n, &id);
        let (c, _) = comprobar(&n, &id);
        assert!(c.correcta, "«{punto}»: {c:?}");
        let ap = verificar_aparte(&raiz, &interna, &conocidos);
        nada_desaparece(&interna, &antes);
        let tmp = temporales_en(&raiz);
        assert!(
            tmp.iter()
                .all(|t| t.contains(&format!("-{}", std::process::id()))),
            "«{punto}»: quedan temporales: {tmp:?}"
        );
        let mut detalle = String::new();
        match *punto {
            "restaurar-temporal" | "restaurar-confirmado" => {
                assert_eq!(
                    arr.temporales_borrados.len(),
                    1,
                    "«{punto}»: el temporal sin intención se borra al arrancar: {arr:?}"
                );
                detalle = format!("; borrado al arrancar: {}", arr.temporales_borrados[0]);
            }
            "restaurar-apartado" | "restaurar-colocado" => {
                // D-69: la ruta nunca queda vacía para el reconciliador.
                let x = conexion(&interna);
                let borrados: i64 = x
                    .query_row(
                        "SELECT count(*) FROM log WHERE action IN ('borrar') ",
                        [],
                        |f| f.get(0),
                    )
                    .unwrap();
                assert_eq!(
                    borrados, pendientes_antes,
                    "«{punto}»: nada se tomó por borrado"
                );
                assert_eq!(
                    id_de(&interna, "historia.txt").as_deref(),
                    Some(hid.as_str()),
                    "«{punto}»: el mismo archivo, vivo"
                );
                assert_eq!(
                    std::fs::read(raiz.join("historia.txt")).unwrap(),
                    texto_integro("historia", 3_000, 5),
                    "«{punto}»: la restauración se completa"
                );
                detalle =
                    "; «historia.txt» nunca se tomó por borrado y la restauración terminó".into();
            }
            "alta-lote" | "alta-antes-de-cerrar" => {
                let nombre = if *punto == "alta-lote" {
                    "Otra"
                } else {
                    "Otra2"
                };
                let raiz_x = if *punto == "alta-lote" {
                    &raiz_otra
                } else {
                    &raiz_otra2
                };
                let o = n
                    .espacios()
                    .into_iter()
                    .find(|e| e.nombre == nombre)
                    .expect("la carpeta del alta cortada sigue registrada");
                let io = espacio::carpeta_interna(&vol.raiz, &espacio::id_de_hex(&o.id).unwrap());
                internas.lock().unwrap().push(io.clone());
                let o = esperar_listo(&n, &o.id, Duration::from_secs(600));
                let (co, _) = comprobar(&n, &o.id);
                assert!(co.correcta, "{co:?}");
                let apo = verificar_aparte(raiz_x, &io, &conocidos);
                let esperado = if *punto == "alta-lote" { 6_000 } else { 10 };
                assert_eq!((o.archivos, apo.archivos), (esperado, esperado as usize));
                detalle =
                    format!("; «{nombre}» termina su alta al abrir: {esperado} archivos, correcta");
                otras.push((o.id.clone(), raiz_x.clone()));
            }
            "paquete-nuevo" => {
                let x = conexion(&interna);
                let (paquetes, abiertos): (i64, i64) = x
                    .query_row(
                        "SELECT count(*), coalesce(sum(sealed = 0), 0) FROM packs",
                        [],
                        |f| Ok((f.get(0)?, f.get(1)?)),
                    )
                    .unwrap();
                assert!(
                    paquetes >= 2 && abiertos <= 1,
                    "{paquetes} paquetes, {abiertos} abiertos"
                );
                detalle = format!("; {paquetes} paquetes, solo el último abierto");
            }
            _ => {}
        }
        r.ok(&format!(
            "{punto} ({obra}): murió a los {}; al abrir, en {}: correcto, {} archivos verificados aparte, nada desaparecido, sin temporales{detalle}",
            segundos(vida),
            segundos(t.elapsed()),
            ap.archivos
        ));
        drop(n);
    }

    // 9 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.43: matar el proceso a ciegas mientras restaura, borra y añade (25 veces)");
    for vez in 1..=25 {
        let antes = lista_viva(&interna);
        let h = hijo(&base, "carga", None, az.siguiente());
        let mut h = h;
        esperar(Duration::from_secs(300), "el hijo arranca", || {
            if let Ok(Some(s)) = h.try_wait() {
                let mut err = String::new();
                if let Some(mut e) = h.stderr.take() {
                    use std::io::Read;
                    let _ = e.read_to_string(&mut err);
                }
                panic!("el hijo terminó antes de tiempo ({s}):\n{err}");
            }
            dir.ruta().join("hijo-listo").exists().then_some(())
        });
        let espera = Duration::from_millis(300 + (az.siguiente() % 3_700));
        std::thread::sleep(espera);
        h.kill().unwrap();
        let _ = h.wait();
        let n = Nucleo::arrancar_en(&datos, &clave);
        let t = Instant::now();
        esperar_listo(&n, &id, Duration::from_secs(600));
        esperar_arranque(&n, &id);
        esperar(
            Duration::from_secs(120),
            "restauraciones pendientes",
            || info(&n, &id).restauraciones.is_empty().then_some(()),
        );
        esperar_quieta(&n, &id);
        let (c, _) = comprobar(&n, &id);
        assert!(c.correcta, "vez {vez}: {c:?}");
        let ap = verificar_aparte(&raiz, &interna, &conocidos);
        nada_desaparece(&interna, &antes);
        let tmp = temporales_en(&raiz);
        assert!(
            tmp.iter()
                .all(|t| t.contains(&format!("-{}", std::process::id()))),
            "vez {vez}: quedan temporales: {tmp:?}"
        );
        r.ok(&format!(
            "vez {vez}: muerto a los {} de trabajar; al abrir, en {}: correcto, {} archivos verificados aparte, nada desaparecido",
            segundos(espera),
            segundos(t.elapsed()),
            ap.archivos
        ));
        drop(n);
    }

    // 10 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Al final: todas las carpetas correctas y el registro firmado, sin alterar");
    let n = Nucleo::arrancar_en(&datos, &clave);
    esperar_listo(&n, &id, Duration::from_secs(600));
    esperar_quieta(&n, &id);
    let (c, _) = comprobar(&n, &id);
    assert!(c.correcta, "{c:?}");
    for (o, raiz_x) in &otras {
        let (co, _) = comprobar(&n, o);
        assert!(co.correcta, "{co:?}");
        let io = espacio::carpeta_interna(&vol.raiz, &espacio::id_de_hex(o).unwrap());
        verificar_aparte(raiz_x, &io, &conocidos);
    }
    let reg = n.comprobar_registro(Some(&id)).unwrap();
    assert!(reg[0].resultado.correcta, "{:?}", reg[0].resultado);
    r.ok(&format!(
        "«Casa» y las {} carpetas del alta cortada, correctas; el registro de «Casa» ({} entradas), correcto",
        otras.len(),
        reg[0].resultado.entradas
    ));
    drop(n);
    r.fin();
}
