//! Batería de integración del set B de la fase 1 (`D-74`): crear una carpeta compartida
//! (HU-1.04) y explorarla (HU-1.05), recorridas juntas por la misma capa que usa la ventana
//! (`atmosphere_app::nucleo`).
//!
//! **Sin atajos:** 100 002 archivos de verdad en un disco de verdad (el de las pruebas, que
//! es NTFS), la identidad del equipo en el chip de seguridad, `device.sqlite` y
//! `space.sqlite` de verdad, el recorrido rápido de Windows y la cola de escritura, y la app
//! cerrada y abierta de nuevo (también a mitad de leer una carpeta). El catálogo se compara
//! con el disco leído **por otro camino** (`std::fs`), elemento a elemento.
//!
//! Lo único aislado es lo necesario para no tocar los datos reales del equipo: una carpeta de
//! datos de prueba y una clave con otro nombre. Al terminar se borran la clave, las carpetas
//! de prueba y las carpetas internas creadas en `<disco>\.atmosphere`, aunque el test falle.
//!
//! Si el equipo no puede guardar la identidad (Linux, o un Mac sin Secure Enclave), la
//! batería se salta entera y lo dice: no cuenta como pasada.
//!
//! El test con «admin» en el nombre crea un disco virtual FAT32 con `diskpart` (necesita
//! administrador) para comprobar que se rechaza.
//!
//! Cada paso escribe en la consola qué hace y qué comprueba.
//!
//! ```text
//! .\pruebas -Modo Completas -Fase 1 -Set b
//! cargo test --release -p atmosphere-app --test fase1_set_b -- --ignored --nocapture --test-threads=1
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atmosphere_app::nucleo::{Nucleo, Vista, POR_LOTE};
use atmosphere_core::equipo::Equipo;
use atmosphere_core::espacio::{self, Lector};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_core::registro::{self, Comprobacion};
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
    format!("Atmosphere-test-set-b-{}", std::process::id())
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

// ── El disco, leído por otro camino ─────────────────────────────────────────────────────

/// Lo que se sabe de un elemento del disco: si es carpeta, tamaño y fecha (ms).
type Instantanea = BTreeMap<String, (bool, u64, i64)>;

/// Lee `raiz` con `std::fs`, sin seguir enlaces (las uniones de Windows cuentan como
/// enlaces) y sin entrar en los nombres de `fuera`. Independiente de `platform::carpetas`.
fn instantanea(raiz: &Path, fuera: &BTreeSet<&str>) -> Instantanea {
    let mut m = Instantanea::new();
    let mut pendientes = vec![(raiz.to_path_buf(), String::new())];
    while let Some((dir, rel)) = pendientes.pop() {
        for e in std::fs::read_dir(&dir).unwrap() {
            let e = e.unwrap();
            let nombre = e.file_name().to_string_lossy().into_owned();
            let md = std::fs::symlink_metadata(e.path()).unwrap();
            if md.file_type().is_symlink() || fuera.contains(nombre.as_str()) {
                continue;
            }
            let r = if rel.is_empty() {
                nombre
            } else {
                format!("{rel}/{nombre}")
            };
            let ms = md
                .modified()
                .unwrap()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_millis() as i64;
            m.insert(
                r.clone(),
                (md.is_dir(), if md.is_dir() { 0 } else { md.len() }, ms),
            );
            if md.is_dir() {
                pendientes.push((e.path(), r));
            }
        }
    }
    m
}

/// Huella del contenido de todos los archivos (para ver que nada se ha tocado).
fn huella_contenido(raiz: &Path, inst: &Instantanea) -> u64 {
    let mut h = DefaultHasher::new();
    for (r, (carpeta, _, _)) in inst {
        h.write(r.as_bytes());
        if !carpeta {
            h.write(&std::fs::read(raiz.join(r)).unwrap());
        }
    }
    h.finish()
}

/// El catálogo entero, recorrido por la misma orden que usa la ventana (`listar`).
fn catalogo(n: &Nucleo, espacio: &str) -> Instantanea {
    let mut m = Instantanea::new();
    let mut pendientes = vec![(String::new(), String::new())];
    while let Some((id, rel)) = pendientes.pop() {
        let mut desde = 0;
        loop {
            let v = n
                .listar(espacio, &id, "nombre", false, desde, 1_000)
                .unwrap();
            for f in &v.filas {
                let r = if rel.is_empty() {
                    f.nombre.clone()
                } else {
                    format!("{rel}/{}", f.nombre)
                };
                let previo = m.insert(
                    r.clone(),
                    (f.carpeta, f.tamano.unwrap_or(0), f.fecha_ms.unwrap()),
                );
                assert!(previo.is_none(), "«{r}» aparece dos veces en el catálogo");
                if f.carpeta {
                    pendientes.push((f.id.clone(), r));
                }
            }
            desde += v.filas.len() as u64;
            if v.filas.is_empty() || desde >= v.total {
                break;
            }
        }
    }
    m
}

fn diferencias(a: &Instantanea, b: &Instantanea) -> Vec<String> {
    let mut d = Vec::new();
    for (k, v) in a {
        match b.get(k) {
            None => d.push(format!("solo en el disco: {k}")),
            Some(w) if w != v => d.push(format!("distinto: {k}: disco {v:?}, catálogo {w:?}")),
            _ => {}
        }
    }
    for k in b.keys() {
        if !a.contains_key(k) {
            d.push(format!("solo en el catálogo: {k}"));
        }
    }
    d
}

// ── Preparar los archivos ───────────────────────────────────────────────────────────────

const CLIENTES: u32 = 100;
const PROYECTOS: u32 = 10;
const DOCUMENTOS: u32 = 100;
const EXTENSIONES: [&str; 5] = ["txt", "md", "docx", "jpg", "csv"];
/// Temporales y del sistema que deben quedar fuera (ARQ 6.5).
const TEMPORALES: [&str; 4] = ["~$informe.docx", "copia.tmp", "Thumbs.db", "desktop.ini"];
const ENLACE: &str = "Atajo a Fuera";

fn tamano_de(i: u32) -> usize {
    ((i * 7) % 997) as usize
}

/// 100 clientes × 10 proyectos × 100 documentos, en paralelo para no eternizarse.
fn crear_arbol(raiz: &Path) {
    let hilos: Vec<_> = (0..4)
        .map(|h| {
            let raiz = raiz.to_path_buf();
            std::thread::spawn(move || {
                for c in (h..CLIENTES).step_by(4) {
                    for p in 0..PROYECTOS {
                        let d = raiz.join(format!("Cliente {c:03}/Proyecto {p}"));
                        std::fs::create_dir_all(&d).unwrap();
                        for i in 0..DOCUMENTOS {
                            let n = (c * PROYECTOS + p) * DOCUMENTOS + i;
                            let ext = EXTENSIONES[(i % 5) as usize];
                            std::fs::write(
                                d.join(format!("documento {i:03}.{ext}")),
                                vec![b'a' + (n % 26) as u8; tamano_de(n)],
                            )
                            .unwrap();
                        }
                    }
                }
            })
        })
        .collect();
    for h in hilos {
        h.join().unwrap();
    }
    for v in 1..=5 {
        std::fs::create_dir_all(raiz.join(format!("Vacía {v}"))).unwrap();
    }
    std::fs::create_dir_all(raiz.join("Cliente 000/Proyecto 0/Sin nada")).unwrap();
    std::fs::create_dir_all(raiz.join("Años y ñandúes")).unwrap();
    std::fs::write(raiz.join("Años y ñandúes/Canción ü é.txt"), "ñ".repeat(50)).unwrap();
    std::fs::write(raiz.join("日本語のファイル.txt"), "こんにちは").unwrap();
    std::fs::write(raiz.join(TEMPORALES[0]), b"x").unwrap();
    std::fs::write(raiz.join("Cliente 001").join(TEMPORALES[1]), b"x").unwrap();
    std::fs::write(
        raiz.join("Cliente 002/Proyecto 3").join(TEMPORALES[2]),
        b"x",
    )
    .unwrap();
    std::fs::write(raiz.join(TEMPORALES[3]), b"x").unwrap();
}

/// Un enlace a una carpeta de fuera: unión (`mklink /J`) en Windows, que no necesita
/// permisos especiales; enlace simbólico en los demás.
fn crear_enlace(enlace: &Path, destino: &Path) {
    #[cfg(windows)]
    {
        let cmd = atmosphere_platform::sistema::programa_de_windows(r"System32\cmd.exe")
            .expect("cmd.exe en la carpeta de Windows");
        let s = std::process::Command::new(cmd)
            .args(["/d", "/c", "mklink", "/J"])
            .arg(enlace)
            .arg(destino)
            .output()
            .unwrap();
        assert!(s.status.success(), "mklink /J: {s:?}");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(destino, enlace).unwrap();
}

/// Espera a que termine la lectura de `espacio` (como mucho `limite`).
fn esperar_lectura(
    n: &Nucleo,
    espacio: &str,
    limite: Duration,
) -> atmosphere_app::nucleo::InfoEspacio {
    let t = Instant::now();
    loop {
        let e = n
            .espacios()
            .into_iter()
            .find(|e| e.id == espacio)
            .expect("la carpeta compartida está en la lista");
        if e.estado != "leyendo" {
            return e;
        }
        assert!(
            t.elapsed() < limite,
            "la lectura no ha terminado en {limite:?}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Crea la identidad en el chip de seguridad. Si este equipo no puede guardarla, la batería
/// no se puede hacer: lo dice en grande y no cuenta como pasada (`D-74`).
fn identidad(r: &Relato, n: &Nucleo) -> bool {
    match n.crear_identidad("Equipo de prueba · set B") {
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

/// Lo que hay dentro de una carpeta (vacío si no existe).
fn hijos(p: &Path) -> BTreeSet<String> {
    std::fs::read_dir(p)
        .map(|d| {
            d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

fn motivos(n: &Nucleo, ruta: &Path) -> Vec<String> {
    let c = n.comprobar_carpeta(ruta).unwrap();
    assert_eq!(c.se_puede, c.motivos.is_empty());
    c.motivos
}

fn rechazada(r: &Relato, n: &Nucleo, ruta: &Path, que: &str, espera: &str) {
    let m = motivos(n, ruta);
    assert!(
        m.iter().any(|x| x.contains(espera)),
        "{que} ({}): se esperaba un motivo con «{espera}», llegó {m:?}",
        ruta.display()
    );
    r.ok(&format!("{que}: rechazada — «{}»", m.join(" ")));
}

// ── La batería ──────────────────────────────────────────────────────────────────────────

/// HU-1.04 y HU-1.05 juntas: rechazos, crear sobre 100 002 archivos, navegar en segundos,
/// catálogo idéntico al disco, carpeta original intacta, carpeta interna oculta y privada,
/// una sola revisión con su registro, ordenar y paginar, reiniciar, y cortar la lectura a
/// mitad y continuar.
#[test]
#[ignore = "batería del set B de la fase 1 (D-74): .\\pruebas -Modo Completas -Fase 1 -Set b"]
fn fase1_set_b_carpetas_compartidas() {
    let mut r = Relato::empezar(
        "Set B",
        "Set B de la fase 1 · crear y explorar carpetas compartidas (HU-1.04, HU-1.05)",
    );
    let dir = CarpetaDePrueba::nueva("fase1-set-b").unwrap();
    let datos = dir.ruta().join("datos");
    let proyectos = dir.ruta().join("Proyectos de prueba");
    let fuera = dir.ruta().join("Fuera");
    let segunda = dir.ruta().join("Segunda");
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
        format!(
            "{} ({}, {})",
            vol.raiz.display(),
            vol.sistema_archivos,
            vol.id
        ),
    );
    r.dato("carpeta interna", atm.display());

    // 1 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Arrancar la app con datos de prueba y crear la identidad");
    let n = Nucleo::arrancar_en(&datos, &clave);
    if !identidad(&r, &n) {
        return;
    }
    assert!(n.espacios().is_empty());
    r.ok("ninguna carpeta compartida todavía");

    // 2 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Preparar 100 002 archivos de verdad, carpetas vacías, nombres con acentos, temporales y un enlace");
    let t = Instant::now();
    crear_arbol(&proyectos);
    std::fs::create_dir_all(&fuera).unwrap();
    for i in 0..3 {
        std::fs::write(fuera.join(format!("de fuera {i}.txt")), b"no entra").unwrap();
    }
    crear_enlace(&proyectos.join(ENLACE), &fuera);
    r.dato("tiempo en crearlos", segundos(t.elapsed()));
    let excluir: BTreeSet<&str> = TEMPORALES.iter().copied().collect();
    let disco = instantanea(&proyectos, &excluir);
    let archivos = disco.values().filter(|v| !v.0).count() as u64;
    let carpetas_n = disco.values().filter(|v| v.0).count() as u64;
    let bytes: u64 = disco.values().map(|v| v.1).sum();
    assert_eq!(archivos, 100_002);
    assert_eq!(carpetas_n, 100 + 1_000 + 5 + 1 + 1);
    r.ok(&format!(
        "{} archivos y {} carpetas ({} bytes), leídos con std::fs",
        miles(archivos),
        miles(carpetas_n),
        miles(bytes)
    ));
    let huella_antes = huella_contenido(&proyectos, &disco);
    r.dato("huella del contenido", format!("{huella_antes:016x}"));

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Carpetas que no se pueden compartir (V-06-E02, A-18)");
    let hijos_antes = hijos(&atm);
    rechazada(
        &r,
        &n,
        &vol.raiz,
        "la raíz del disco",
        "Es la raíz del disco",
    );
    rechazada(
        &r,
        &n,
        &datos,
        "la carpeta de datos de Atmosphere",
        "datos de Atmosphere",
    );
    rechazada(
        &r,
        &n,
        dir.ruta(),
        "una carpeta que contiene la de datos",
        "datos de Atmosphere",
    );
    rechazada(
        &r,
        &n,
        &proyectos.join("leeme-no-existe"),
        "una ruta que no existe",
        "no existe o no es una carpeta",
    );
    rechazada(
        &r,
        &n,
        &proyectos.join("日本語のファイル.txt"),
        "un archivo",
        "no existe o no es una carpeta",
    );
    if cfg!(windows) {
        for (p, que) in [
            (
                atmosphere_platform::sistema::carpeta_de_windows(),
                "la carpeta de Windows",
            ),
            (
                atmosphere_platform::sistema::carpeta_de_programas(),
                "la carpeta de programas",
            ),
        ] {
            let p = p.expect("Windows da la carpeta");
            rechazada(&r, &n, &p, que, "carpeta de");
            // Una subcarpeta que exista de verdad (System32, Common Files…).
            let dentro = std::fs::read_dir(&p)
                .unwrap()
                .filter_map(Result::ok)
                .map(|e| e.path())
                .find(|d| d.is_dir())
                .expect("una subcarpeta");
            rechazada(&r, &n, &dentro, &format!("dentro de {que}"), "carpeta de");
        }
    } else {
        r.saltar_paso("carpetas de Windows: solo en Windows");
    }
    assert_eq!(hijos(&atm), hijos_antes);
    r.ok("comprobar no ha creado nada en .atmosphere");

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Elegir «Proyectos de prueba»: se puede compartir");
    let c = n.comprobar_carpeta(&proyectos).unwrap();
    assert!(c.se_puede, "{:?}", c.motivos);
    assert_eq!(c.nombre_propuesto, "Proyectos de prueba");
    assert_eq!(
        c.ruta,
        proyectos
            .canonicalize()
            .map(|p| carpetas::sin_prefijo(&p))
            .unwrap()
            .display()
            .to_string()
    );
    r.ok(&format!(
        "se puede: {} en {} ({})",
        c.ruta, c.disco, c.sistema_archivos
    ));
    n.cancelar_carpeta();
    assert!(n
        .crear_carpeta_compartida("x")
        .unwrap_err()
        .contains("Elige primero"));
    r.ok("tras Cancelar no queda nada elegido: crear sin elegir se rechaza");
    n.comprobar_carpeta(&proyectos).unwrap();
    for (malo, que) in [("   ", "vacío"), ("a\nb", "con salto de línea")] {
        let e = n.crear_carpeta_compartida(malo).unwrap_err();
        r.ok(&format!("nombre {que}: rechazado («{e}»)"));
    }
    assert!(n.espacios().is_empty());

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Crear la carpeta compartida y navegarla mientras se lee (HU-1.05: < 60 s)");
    let t0 = Instant::now();
    let info = n.crear_carpeta_compartida("Proyectos de prueba").unwrap();
    // Desde el set C, al terminar de leer empieza a prepararse el historial. Aquí se deja en
    // pausa para comprobar justo lo del set B (lo comprueba entero la batería del set C).
    n.pausar(&info.id).unwrap();
    let creada = t0.elapsed();
    let interna = espacio::carpeta_interna(&vol.raiz, &espacio::id_de_hex(&info.id).unwrap());
    internas.lock().unwrap().push(interna.clone());
    r.dato("crear respondió en", segundos(creada));
    assert_eq!(info.nombre, "Proyectos de prueba");
    let (mut navegable, mut vista_leyendo): (Option<Duration>, Option<u64>) = (None, None);
    let fin = loop {
        let e = n.espacios().into_iter().find(|e| e.id == info.id).unwrap();
        if navegable.is_none() {
            if let Ok(v) = n.listar(&info.id, "", "nombre", false, 0, 50) {
                if v.total > 0 {
                    navegable = Some(t0.elapsed());
                    if e.estado == "leyendo" {
                        vista_leyendo = Some(e.leidos);
                    }
                }
            }
        }
        if e.estado != "leyendo" {
            break e;
        }
        assert!(
            t0.elapsed() < Duration::from_secs(120),
            "la lectura no termina"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    let total = t0.elapsed();
    let navegable = navegable.unwrap_or(total);
    r.dato("primera página de la raíz a los", segundos(navegable));
    r.dato("lectura completa en", segundos(total));
    if let Some(l) = vista_leyendo {
        r.ok(&format!(
            "se ha podido navegar mientras se leía (con {} elementos leídos)",
            miles(l)
        ));
    } else {
        r.nota("la lectura terminó antes de la primera consulta: no se vio a medias");
    }
    assert_eq!(fin.estado, "en_pausa", "{:?}", fin.error);
    r.ok("leída entera; la preparación del historial (set C) espera en pausa");
    assert!(total < Duration::from_secs(60), "más de 60 s: {total:?}");
    r.ok(&format!(
        "toda la carpeta navegable en {} (< 60 s)",
        segundos(total)
    ));
    assert_eq!(
        (fin.archivos, fin.carpetas, fin.bytes),
        (archivos, carpetas_n, bytes)
    );
    r.ok(&format!(
        "{} archivos, {} carpetas, {} bytes",
        miles(fin.archivos),
        miles(fin.carpetas),
        miles(fin.bytes)
    ));
    r.dato("no se ha leído", fin.omitidos.join(" · "));
    assert!(
        fin.omitidos.iter().any(|o| o.starts_with("1 enlace")),
        "{:?}",
        fin.omitidos
    );
    assert!(
        fin.omitidos
            .iter()
            .any(|o| o.starts_with("4 archivos temporales")),
        "{:?}",
        fin.omitidos
    );
    r.ok("el enlace y los 4 temporales se cuentan y no entran");

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("El catálogo coincide con el disco, elemento a elemento (leído por otro camino)");
    let t = Instant::now();
    let cat = catalogo(&n, &info.id);
    r.dato("recorrer el catálogo con «listar»", segundos(t.elapsed()));
    let d = diferencias(&disco, &cat);
    assert!(
        d.is_empty(),
        "{} diferencias, por ejemplo: {:?}",
        d.len(),
        &d[..d.len().min(10)]
    );
    r.ok(&format!(
        "{} elementos: mismos nombres, tipo, tamaño y fecha",
        miles(cat.len() as u64)
    ));
    for k in [
        "Vacía 3",
        "Cliente 000/Proyecto 0/Sin nada",
        "Años y ñandúes/Canción ü é.txt",
        "日本語のファイル.txt",
    ] {
        assert!(cat.contains_key(k), "{k}");
    }
    r.ok("aparecen las carpetas vacías y los nombres con acentos y en japonés");
    assert!(cat
        .keys()
        .all(|k| !k.starts_with(ENLACE) && !TEMPORALES.iter().any(|t| k.ends_with(t))));
    r.ok("no aparece nada del enlace ni los temporales");

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("La carpeta original no se ha tocado; la interna está oculta y es privada");
    let despues = instantanea(&proyectos, &excluir);
    assert_eq!(disco, despues);
    assert_eq!(huella_contenido(&proyectos, &despues), huella_antes);
    r.ok("mismos elementos, tamaños, fechas y contenido");
    assert!(!proyectos.join(carpetas::CARPETA_INTERNA).exists());
    r.ok("dentro de la carpeta compartida no se ha creado nada");
    assert!(interna.join(espacio::ARCHIVO_SPACE).is_file());
    for s in ["packs", "whole", "staging"] {
        assert!(interna.join(s).is_dir());
    }
    r.ok(&format!("historial en {}", interna.display()));
    assert!(carpetas::oculta(&atm).unwrap());
    r.ok(".atmosphere está oculta");
    let permisos = carpetas::permisos(&atm).unwrap();
    r.dato("permisos de .atmosphere", &permisos);
    if cfg!(windows) {
        let yo = carpetas::usuario_actual().unwrap();
        assert!(permisos.starts_with("D:P"), "no debe heredar de arriba");
        // Por su SID o por el alias que Windows da a algunas cuentas (`LA`, la de
        // Administrador integrada).
        for sddl in [permisos.clone(), carpetas::permisos(&interna).unwrap()] {
            let p = carpetas::permisos_sddl(&sddl);
            assert_eq!(p.len(), 2, "solo dos permisos: {sddl}");
            assert!(
                p.iter().all(|x| x.tipo == "A" && x.derechos == "FA"),
                "{sddl}"
            );
            assert!(
                p.iter().any(|x| carpetas::es_titular(&x.titular, &yo)),
                "{sddl}"
            );
            assert!(p.iter().any(|x| x.titular == "SY"), "{sddl}");
        }
        r.ok("solo este usuario y el sistema, también en lo de dentro");
    } else {
        assert_eq!(permisos, "700");
        r.ok("solo este usuario (700)");
    }

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Por dentro: una sola revisión, su operación y su registro encadenado");
    {
        let l = Lector::abrir(&interna).unwrap();
        let datos_esp = l.datos().unwrap();
        let res = l.resumen().unwrap();
        assert_eq!((res.seq, res.alta_terminada), (1, true));
        r.ok("revisión 1 y el alta terminada");
        let q = |sql: &str| -> i64 { l.conexion().query_row(sql, [], |f| f.get(0)).unwrap() };
        assert_eq!(q("SELECT count(*) FROM applied_ops"), 1);
        assert_eq!(q("SELECT seq FROM applied_ops"), 1);
        assert_eq!(q("SELECT count(*) FROM intents"), 0);
        r.ok("una operación aplicada con seq 1; ninguna intención abierta");
        let entradas = q("SELECT count(*) FROM entries");
        assert_eq!(entradas as u64, archivos + carpetas_n + 1);
        assert_eq!(q("SELECT count(*) FROM entry_revs"), entradas);
        assert_eq!(
            q("SELECT count(*) FROM entry_revs WHERE seq_from <> 1 OR seq_to IS NOT NULL"),
            0
        );
        r.ok(&format!(
            "{} entradas (con la raíz), cada una con su fila de historia en la revisión 1",
            miles(entradas as u64)
        ));
        assert_eq!(q("SELECT count(*) FROM versions") as u64, archivos);
        assert_eq!(q("SELECT count(*) FROM versions WHERE content_hash IS NULL AND storage = 'none' AND version_no = 1") as u64, archivos);
        r.ok("una versión por archivo, aún sin contenido (lo calcula el set C)");
        assert_eq!(
            q("SELECT count(*) FROM disk_state WHERE status = 'indexando'") as u64,
            archivos
        );
        if cfg!(windows) {
            assert_eq!(q("SELECT count(*) FROM disk_state WHERE fs_id IS NULL"), 0);
            r.ok("cada elemento con su identificador de NTFS");
        }
        match registro::comprobar(l.conexion(), &datos_esp.space_id).unwrap() {
            Comprobacion::Correcta { entradas, .. } => assert_eq!(entradas, 1),
            otra => panic!("registro: {otra:?}"),
        }
        let (accion, destino): (String, String) = l
            .conexion()
            .query_row("SELECT action, target FROM log", [], |f| {
                Ok((f.get(0)?, f.get(1)?))
            })
            .unwrap();
        assert_eq!(
            (accion.as_str(), destino.as_str()),
            ("crear", "Proyectos de prueba")
        );
        r.ok("el registro tiene una entrada («crear») y la cadena se verifica");
        let reg = Equipo::abrir(&datos).unwrap().espacios().unwrap();
        assert_eq!(reg.len(), 1);
        assert_eq!(reg[0].epoch, datos_esp.epoch);
        assert_eq!(reg[0].volumen_id, vol.id);
        r.ok("registrada en device.sqlite con su época y su disco");
    }

    // 9 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Ordenar por cada columna y paginar (V-01-E13)");
    let raiz_por = |orden: &str, desc: bool| -> Vista {
        n.listar(&info.id, "", orden, desc, 0, 1_000).unwrap()
    };
    for orden in ["nombre", "tamano", "fecha", "estado"] {
        for desc in [false, true] {
            let v = raiz_por(orden, desc);
            let primera_no_carpeta = v.filas.iter().position(|f| !f.carpeta).unwrap();
            assert!(v.filas[primera_no_carpeta..].iter().all(|f| !f.carpeta));
            assert!(v.filas[..primera_no_carpeta].iter().all(|f| f.carpeta));
        }
    }
    r.ok("con cualquier orden, las carpetas van primero");
    let cliente = |nombre: &str| -> String {
        let v = n.listar(&info.id, "", "nombre", false, 0, 1_000).unwrap();
        v.filas.into_iter().find(|f| f.nombre == nombre).unwrap().id
    };
    let c5 = cliente("Cliente 005");
    let p1 = n
        .listar(&info.id, &c5, "nombre", false, 0, 100)
        .unwrap()
        .filas
        .into_iter()
        .find(|f| f.nombre == "Proyecto 1")
        .unwrap()
        .id;
    let todo = |orden: &str, desc: bool| {
        n.listar(&info.id, &p1, orden, desc, 0, 1_000)
            .unwrap()
            .filas
    };
    let por_tamano = todo("tamano", true);
    assert!(por_tamano.windows(2).all(|w| w[0].tamano >= w[1].tamano));
    let por_nombre = todo("nombre", false);
    assert!(por_nombre
        .windows(2)
        .all(|w| w[0].nombre.to_lowercase() <= w[1].nombre.to_lowercase()));
    let por_fecha = todo("fecha", false);
    assert!(por_fecha.windows(2).all(|w| w[0].fecha_ms <= w[1].fecha_ms));
    r.ok("por tamaño (de mayor a menor), por nombre y por fecha, en orden");
    let mut cosido = Vec::new();
    let mut desde = 0;
    loop {
        let v = n.listar(&info.id, &p1, "tamano", true, desde, 7).unwrap();
        assert_eq!(v.total, 100);
        if v.filas.is_empty() {
            break;
        }
        desde += v.filas.len() as u64;
        cosido.extend(v.filas);
    }
    assert_eq!(cosido, por_tamano);
    r.ok("100 elementos en páginas de 7: la misma lista, sin huecos ni repetidos");

    // 10 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Entrar y salir de carpetas por la ruta (V-01-E09)");
    let v = n.listar(&info.id, &p1, "nombre", false, 0, 1).unwrap();
    let nombres: Vec<_> = v.camino.iter().map(|t| t.nombre.as_str()).collect();
    assert_eq!(
        nombres,
        ["Proyectos de prueba", "Cliente 005", "Proyecto 1"]
    );
    assert_eq!(v.camino[0].id, "");
    let arriba = n
        .listar(&info.id, &v.camino[1].id, "nombre", false, 0, 100)
        .unwrap();
    assert_eq!(arriba.total, 10);
    assert!(arriba.filas.iter().any(|f| f.id == p1));
    r.ok("ruta «Proyectos de prueba › Cliente 005 › Proyecto 1»; subir lleva a Cliente 005");
    let un_archivo = &v.filas[0];
    assert!(!un_archivo.carpeta);
    assert!(n
        .listar(&info.id, &un_archivo.id, "nombre", false, 0, 10)
        .is_err());
    assert!(n
        .listar(
            &info.id,
            "00000000000000000000000000000000",
            "nombre",
            false,
            0,
            10
        )
        .is_err());
    assert!(n
        .listar(&info.id, "no-es-un-id", "nombre", false, 0, 10)
        .is_err());
    assert!(n.listar(&info.id, "", "inventado", false, 0, 10).is_err());
    r.ok("abrir un archivo como carpeta, un id que no existe o un orden inventado: error");
    assert_eq!(un_archivo.estado, "Preparando historial");
    r.ok("los archivos muestran «Preparando historial» hasta el set C");

    // 11 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Ya compartida, dentro de otra y conteniendo otra (A-18)");
    rechazada(
        &r,
        &n,
        &proyectos,
        "la misma carpeta",
        "Ya es una carpeta compartida",
    );
    rechazada(
        &r,
        &n,
        &proyectos.join("Cliente 010"),
        "una subcarpeta",
        "Está dentro de la carpeta compartida «Proyectos de prueba»",
    );
    std::fs::create_dir_all(dir.ruta().join("Contenedor")).unwrap();
    rechazada(
        &r,
        &n,
        dir.ruta(),
        "una carpeta que la contiene",
        "Contiene la carpeta compartida «Proyectos de prueba»",
    );
    rechazada(&r, &n, &interna, "la carpeta interna", ".atmosphere");

    // 12 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Cerrar y abrir la app: la carpeta compartida sigue ahí, igual");
    drop(n);
    let n = Nucleo::arrancar_en(&datos, &clave);
    assert_eq!(n.error(), None);
    r.ok("arranca sin errores, con la misma identidad");
    let lista = n.espacios();
    assert_eq!(lista.len(), 1);
    assert_eq!(lista[0].id, info.id);
    assert!(
        ["preparando", "listo"].contains(&lista[0].estado),
        "{}",
        lista[0].estado
    );
    assert_eq!(lista[0].error, None);
    assert_eq!(
        (lista[0].archivos, lista[0].carpetas),
        (archivos, carpetas_n)
    );
    r.ok("en la lista, con los mismos recuentos (y preparando el historial, que sigue solo)");
    assert!(diferencias(&disco, &catalogo(&n, &info.id)).is_empty());
    r.ok("y el catálogo sigue idéntico al disco");

    // 13 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Cerrar la app a mitad de leer otra carpeta y abrirla: continúa sin duplicados");
    for c in 0..50 {
        let d = segunda.join(format!("Lote {c:02}"));
        std::fs::create_dir_all(&d).unwrap();
        for i in 0..1_000 {
            std::fs::write(d.join(format!("f{i:04}.bin")), [c as u8; 16]).unwrap();
        }
    }
    let disco2 = instantanea(&segunda, &BTreeSet::new());
    assert!(n.comprobar_carpeta(&segunda).unwrap().se_puede);
    let info2 = n.crear_carpeta_compartida("Segunda").unwrap();
    let sid2 = espacio::id_de_hex(&info2.id).unwrap();
    let interna2 = espacio::carpeta_interna(&vol.raiz, &sid2);
    internas.lock().unwrap().push(interna2.clone());
    let t = Instant::now();
    while n
        .espacios()
        .iter()
        .find(|e| e.id == info2.id)
        .unwrap()
        .leidos
        < POR_LOTE as u64
    {
        assert!(t.elapsed() < Duration::from_secs(30));
        std::thread::sleep(Duration::from_millis(1));
    }
    drop(n); // Como cerrar la app: para la lectura y espera a que se pare.
    let antes: BTreeMap<String, String> = {
        let l = Lector::abrir(&interna2).unwrap();
        let res = l.resumen().unwrap();
        r.dato(
            "al cerrar se habían guardado",
            format!(
                "{} archivos, {} carpetas",
                miles(res.archivos),
                miles(res.carpetas)
            ),
        );
        if res.alta_terminada {
            r.nota("la lectura terminó antes de que se cerrara: no se ha podido cortar a mitad");
        } else {
            assert_eq!(res.seq, 0);
            r.ok("cortada a mitad: revisión 0, intención abierta");
        }
        let mut st = l
            .conexion()
            .prepare("SELECT name, hex(file_id) FROM entries WHERE parent_id IS NOT NULL AND name LIKE 'Lote %'")
            .unwrap();
        st.query_map([], |f| Ok((f.get(0)?, f.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    let n = Nucleo::arrancar_en(&datos, &clave);
    let fin2 = esperar_lectura(&n, &info2.id, Duration::from_secs(120));
    assert!(
        ["preparando", "listo"].contains(&fin2.estado),
        "{} {:?}",
        fin2.estado,
        fin2.error
    );
    let cat2 = catalogo(&n, &info2.id);
    let d = diferencias(&disco2, &cat2);
    assert!(d.is_empty(), "{:?}", &d[..d.len().min(10)]);
    r.ok(&format!(
        "al abrir, la lectura continúa y el catálogo coincide con el disco ({} elementos)",
        miles(cat2.len() as u64)
    ));
    {
        let l = Lector::abrir(&interna2).unwrap();
        let q = |sql: &str| -> i64 { l.conexion().query_row(sql, [], |f| f.get(0)).unwrap() };
        assert_eq!(q("SELECT count(*) FROM entries") as usize, disco2.len() + 1);
        assert_eq!(q("SELECT count(*) FROM versions"), 50_000);
        assert_eq!(q("SELECT seq FROM space"), 1);
        assert_eq!(q("SELECT count(*) FROM applied_ops"), 1);
        r.ok("sin duplicados: 50.000 versiones, una revisión, una operación");
        let mut st = l.conexion().prepare("SELECT name, hex(file_id) FROM entries WHERE parent_id IS NOT NULL AND name LIKE 'Lote %'").unwrap();
        let ahora: BTreeMap<String, String> = st
            .query_map([], |f| Ok((f.get(0)?, f.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        for (k, v) in &antes {
            assert_eq!(ahora.get(k), Some(v), "{k} cambió de identificador");
        }
        r.ok(&format!(
            "las {} carpetas guardadas antes del corte conservan su identificador",
            antes.len()
        ));
        match registro::comprobar(l.conexion(), &sid2).unwrap() {
            Comprobacion::Correcta { entradas, .. } => assert_eq!(entradas, 1),
            otra => panic!("registro: {otra:?}"),
        }
        r.ok("el registro tiene una sola entrada y se verifica");
    }
    assert_eq!(disco2, instantanea(&segunda, &BTreeSet::new()));
    r.ok("la carpeta original sigue intacta");
    let lista = n.espacios();
    let nombres: Vec<_> = lista.iter().map(|e| e.nombre.as_str()).collect();
    assert_eq!(nombres, ["Proyectos de prueba", "Segunda"]);
    r.ok("la barra lateral las muestra en el orden en que se crearon");

    // 14 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Los discos de las carpetas compartidas aparecen en Ajustes y estado");
    let vols = n.volumenes();
    let raiz_txt = vol.raiz.display().to_string();
    let raiz_txt = raiz_txt.trim_end_matches(['\\', '/']);
    let raiz_txt = if raiz_txt.is_empty() { "/" } else { raiz_txt };
    for v in &vols {
        r.dato(&format!("disco {}", v.raiz), v.cifrado);
    }
    assert!(
        vols.iter().any(|v| v.raiz.eq_ignore_ascii_case(raiz_txt)),
        "{vols:?}"
    );
    let unicos: BTreeSet<String> = vols.iter().map(|v| v.raiz.to_lowercase()).collect();
    assert_eq!(unicos.len(), vols.len());
    r.ok("el disco de las pruebas está en la lista, sin repetir");

    drop(n);
    r.fin();
}

// ── Disco FAT32 (administrador) ─────────────────────────────────────────────────────────

/// Un disco que no es NTFS se rechaza (D-33, D-35, A-18). Crea un disco virtual FAT32 de
/// 64 MB con `diskpart`, lo monta con una letra libre, comprueba una carpeta dentro y lo
/// desmonta y borra al terminar (aunque el test falle).
#[test]
#[ignore = "batería del set B de la fase 1 (D-74); necesita administrador"]
fn fase1_set_b_admin_disco_fat32() {
    let mut r = Relato::empezar(
        "Set B (administrador)",
        "Set B de la fase 1 · un disco FAT32 se rechaza (A-18)",
    );
    #[cfg(not(windows))]
    {
        r.paso("Crear un disco virtual FAT32");
        r.saltar_paso("diskpart solo existe en Windows");
        r.fin();
    }
    #[cfg(windows)]
    {
        let dir = CarpetaDePrueba::nueva("fase1-set-b-fat32").unwrap();
        let vhd = dir.ruta().join("fat32.vhdx");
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
        let exigir = |texto: &str| {
            let (ok, salida) = ejecutar(texto);
            assert!(ok, "diskpart falló:\n{salida}");
        };

        /// Desmonta el disco virtual al terminar, también si el test falla.
        struct Desmontar<'a> {
            ejecutar: &'a dyn Fn(&str) -> (bool, String),
            vhd: PathBuf,
            montado: std::cell::Cell<bool>,
        }
        impl Drop for Desmontar<'_> {
            fn drop(&mut self) {
                if self.montado.get() {
                    let _ = (self.ejecutar)(&format!(
                        "select vdisk file=\"{}\"\ndetach vdisk\n",
                        self.vhd.display()
                    ));
                }
            }
        }

        r.paso("Crear y montar un disco virtual FAT32 de 64 MB");
        let letra = ('G'..='Z')
            .rev()
            .find(|l| !Path::new(&format!("{l}:\\")).exists())
            .expect("una letra libre");
        r.dato("archivo", vhd.display());
        r.dato("letra", format!("{letra}:"));
        let desmontar = Desmontar {
            ejecutar: &ejecutar,
            vhd: vhd.clone(),
            montado: std::cell::Cell::new(true),
        };
        exigir(&format!(
            "create vdisk file=\"{}\" maximum=64 type=expandable\nselect vdisk file=\"{}\"\nattach vdisk\ncreate partition primary\nformat fs=fat32 quick label=ATMFAT32\nassign letter={letra}\n",
            vhd.display(),
            vhd.display()
        ));
        let raiz = PathBuf::from(format!("{letra}:\\"));
        let t = Instant::now();
        while !raiz.exists() {
            assert!(t.elapsed() < Duration::from_secs(20), "la letra no aparece");
            std::thread::sleep(Duration::from_millis(100));
        }
        let v = carpetas::volumen_de(&raiz).unwrap();
        assert_eq!(v.sistema_archivos, "FAT32");
        r.ok(&format!("montado en {letra}: con {}", v.sistema_archivos));

        r.paso("Una carpeta en ese disco no se puede compartir");
        let carpeta = raiz.join("Fotos");
        std::fs::create_dir_all(&carpeta).unwrap();
        std::fs::write(carpeta.join("foto.jpg"), b"x").unwrap();
        let datos = dir.ruta().join("datos");
        std::fs::create_dir_all(&datos).unwrap();
        let n = Nucleo::arrancar_en(&datos, &nombre_clave());
        let c = n.comprobar_carpeta(&carpeta).unwrap();
        assert!(!c.se_puede);
        assert!(
            c.motivos
                .iter()
                .any(|m| m.contains("FAT32") && m.contains("NTFS")),
            "{:?}",
            c.motivos
        );
        r.ok(&format!("rechazada — «{}»", c.motivos.join(" ")));
        assert!(n.crear_carpeta_compartida("Fotos").is_err());
        assert!(!raiz.join(carpetas::CARPETA_INTERNA).exists());
        r.ok("no se puede crear y no aparece .atmosphere en el disco");
        drop(n);

        r.paso("Desmontar y borrar el disco virtual");
        exigir(&format!(
            "select vdisk file=\"{}\"\ndetach vdisk\n",
            vhd.display()
        ));
        desmontar.montado.set(false);
        assert!(!raiz.exists());
        r.ok("desmontado");
        r.fin();
    }
}
