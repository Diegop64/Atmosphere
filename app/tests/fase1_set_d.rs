//! Batería de integración del set D de la fase 1 (`D-74`): el análisis al compartir
//! (HU-1.07), el antivirus del sistema (HU-1.08) y las reglas con la plantilla para carpetas
//! de código (HU-1.09), recorridos juntos por la misma capa que usa la ventana
//! (`atmosphere_app::nucleo`).
//!
//! **Sin atajos:** un proyecto de código de verdad en el disco de las pruebas (con
//! `node_modules` de 3.000 archivos, `.git`, `dist`, claves, credenciales, un enlace que
//! apunta fuera, temporales, un nombre que no vale en otros equipos y el archivo de prueba
//! EICAR), el chip de seguridad, Microsoft Defender de verdad, `space.sqlite` y la app
//! cerrada y vuelta a abrir. Lo que dice el análisis se compara con lo que se escribió en el
//! disco; lo que dicen las reglas, con el catálogo (`space.sqlite`), el registro encadenado y
//! los archivos, que no se tocan.
//!
//! Si el equipo no puede guardar la identidad, se salta y lo dice. Si Defender no está o no
//! deja el EICAR en su sitio, ese paso se salta y lo dice. Al terminar se borra todo, también
//! si el test falla.
//!
//! Cada paso escribe en la consola qué hace y qué comprueba.
//!
//! ```text
//! .\pruebas -Completas 1d
//! cargo test --release -p atmosphere-app --test fase1_set_d -- --ignored --nocapture --test-threads=1
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atmosphere_app::nucleo::{AnalisisVista, InfoEspacio, Nucleo, Vista};
use atmosphere_core::espacio::{self, Lector};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_core::registro;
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

fn segundos(d: Duration) -> String {
    format!("{:.2} s", d.as_secs_f64())
}

// ── Limpieza ────────────────────────────────────────────────────────────────────────────

/// Nombre de la clave de prueba (Windows). Único por ejecución.
fn nombre_clave() -> String {
    format!("Atmosphere-test-set-d-{}", std::process::id())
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

// ── El proyecto ─────────────────────────────────────────────────────────────────────────

const PAQUETES: u32 = 300;
const POR_PAQUETE: u32 = 10;
const FUENTES: u32 = 200;
const REGISTROS: u32 = 20;
const EN_DIST: u32 = 50;

/// Lo que se escribió en el disco (rutas relativas con `/`).
#[derive(Default)]
struct Proyecto {
    archivos: BTreeSet<String>,
    carpetas: BTreeSet<String>,
    bytes: u64,
    /// Nombre que no vale en otros equipos.
    nombre_raro: String,
}

impl Proyecto {
    fn carpeta(&mut self, raiz: &Path, rel: &str) {
        std::fs::create_dir_all(raiz.join(rel)).unwrap();
        let mut r = rel.to_string();
        loop {
            self.carpetas.insert(r.clone());
            match r.rsplit_once('/') {
                Some((p, _)) => r = p.to_string(),
                None => break,
            }
        }
    }

    fn archivo(&mut self, raiz: &Path, rel: &str, datos: &[u8]) {
        if let Some((p, _)) = rel.rsplit_once('/') {
            self.carpeta(raiz, p);
        }
        std::fs::write(raiz.join(rel), datos).unwrap();
        self.archivos.insert(rel.to_string());
        self.bytes += datos.len() as u64;
    }

    /// Archivos de dentro de `prefijo/` (o que se llaman así).
    fn dentro(&self, prefijo: &str) -> usize {
        let p = format!("{prefijo}/");
        self.archivos.iter().filter(|a| a.starts_with(&p)).count()
    }

    fn carpetas_dentro(&self, prefijo: &str) -> usize {
        let p = format!("{prefijo}/");
        self.carpetas
            .iter()
            .filter(|a| *a == prefijo || a.starts_with(&p))
            .count()
    }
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

fn crear_proyecto(raiz: &Path, fuera: &Path) -> Proyecto {
    let mut p = Proyecto::default();
    std::fs::create_dir_all(raiz).unwrap();
    p.archivo(
        raiz,
        "package.json",
        br#"{ "name": "web", "version": "1.0.0" }"#,
    );
    for i in 0..FUENTES {
        p.archivo(
            raiz,
            &format!("src/modulo{i:03}.js"),
            format!("export const m{i} = {i};\n").as_bytes(),
        );
    }
    for i in 0..REGISTROS {
        p.archivo(
            raiz,
            &format!("logs/servidor-{i:02}.log"),
            format!("2026-12-13 arranque {i}\n").as_bytes(),
        );
    }
    p.archivo(
        raiz,
        "docs/guia.md",
        "# Guía\n\nCómo arrancar.\n".as_bytes(),
    );
    // En Windows, más de 255 bytes en UTF-8 (cada «ñ» son dos): NTFS lo admite, pero no vale
    // en macOS ni en el iPhone. Fuera de Windows (donde ese nombre no cabe), uno con «:».
    let raro = if cfg!(windows) {
        format!("{}.txt", "ñ".repeat(130))
    } else {
        "notas: final.txt".to_string()
    };
    p.archivo(raiz, &format!("docs/{raro}"), b"nombre raro");
    p.nombre_raro = raro;
    for k in 0..PAQUETES {
        for j in 0..POR_PAQUETE {
            p.archivo(
                raiz,
                &format!("node_modules/paquete-{k:03}/f{j}.js"),
                format!("module.exports = {k}{j};\n").as_bytes(),
            );
        }
    }
    for i in 0..EN_DIST {
        p.archivo(
            raiz,
            &format!("dist/bundle-{i:02}.js"),
            format!("!function(){{{i}}}();\n").as_bytes(),
        );
    }
    p.archivo(raiz, ".git/HEAD", b"ref: refs/heads/main\n");
    p.archivo(raiz, ".git/config", b"[core]\n\tbare = false\n");
    for d in 0..16 {
        for j in 0..5 {
            p.archivo(
                raiz,
                &format!(".git/objects/{d:02x}/obj{j}"),
                &[d as u8, j as u8, 0, 0xFF, 7],
            );
        }
    }
    p.archivo(
        raiz,
        ".ssh/id_ed25519",
        b"-----BEGIN OPENSSH PRIVATE KEY-----\n",
    );
    p.archivo(raiz, ".ssh/id_ed25519.pub", b"ssh-ed25519 AAAA prueba\n");
    p.archivo(raiz, ".env", b"CLAVE_API=no-es-de-verdad\n");
    p.archivo(
        raiz,
        "claves/servidor.pem",
        b"-----BEGIN PRIVATE KEY-----\n",
    );
    // Temporales: nunca entran (no cuentan en el inventario).
    std::fs::write(raiz.join("~$informe.docx"), b"temporal de Word").unwrap();
    std::fs::write(raiz.join("Thumbs.db"), b"miniaturas").unwrap();
    // Un enlace que apunta fuera, con cosas dentro que no deben aparecer.
    std::fs::create_dir_all(fuera).unwrap();
    for i in 0..5 {
        std::fs::write(fuera.join(format!("de-fuera-{i}.txt")), b"fuera").unwrap();
    }
    crear_enlace(&raiz.join("enlace-fuera"), fuera);
    p
}

// ── Ayudas ──────────────────────────────────────────────────────────────────────────────

fn info(n: &Nucleo, id: &str) -> InfoEspacio {
    n.espacios().into_iter().find(|e| e.id == id).unwrap()
}

/// Crea la identidad en el chip de seguridad. Si este equipo no puede guardarla, la batería
/// no se puede hacer: lo dice en grande y no cuenta como pasada (`D-74`).
fn identidad(r: &Relato, n: &Nucleo) -> bool {
    match n.crear_identidad("Equipo de prueba · set D") {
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

/// Espera a que el recorrido del análisis termine (como mucho `limite`).
fn esperar_analisis(n: &Nucleo, limite: Duration) -> AnalisisVista {
    let t = Instant::now();
    loop {
        let a = n.analisis().unwrap().expect("hay un análisis en marcha");
        if a.terminado {
            return a;
        }
        assert!(t.elapsed() < limite, "el análisis no termina");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Espera a que la carpeta compartida esté leída y con el historial preparado.
fn esperar_listo(n: &Nucleo, id: &str, limite: Duration) -> InfoEspacio {
    let t = Instant::now();
    loop {
        let i = info(n, id);
        assert!(i.error.is_none(), "{:?}", i.error);
        if i.estado == "listo" && i.por_preparar == 0 {
            return i;
        }
        assert!(t.elapsed() < limite, "no termina: {}", i.estado);
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn listar(n: &Nucleo, espacio: &str, carpeta: &str, ignorados: bool) -> Vista {
    n.listar_con(espacio, carpeta, "nombre", false, 0, 500, ignorados)
        .unwrap()
}

fn nombres(v: &Vista) -> Vec<String> {
    v.filas.iter().map(|f| f.nombre.clone()).collect()
}

/// Id (hexadecimal) de una fila de la raíz por su nombre.
fn id_en(v: &Vista, nombre: &str) -> String {
    v.filas
        .iter()
        .find(|f| f.nombre == nombre)
        .unwrap_or_else(|| panic!("no está «{nombre}»"))
        .id
        .clone()
}

fn sin_barras(s: &str) -> String {
    s.replace('\\', "/")
}

/// Cuántas entradas activas hay con `excluded = 1` y cuántas versiones tienen.
fn ignoradas(l: &Lector) -> (i64, i64) {
    l.conexion()
        .query_row(
            "SELECT (SELECT count(*) FROM entries WHERE excluded = 1 AND deleted = 0),
                    (SELECT count(*) FROM versions v JOIN entries e ON e.file_id = v.file_id
                      WHERE e.excluded = 1)",
            [],
            |f| Ok((f.get(0)?, f.get(1)?)),
        )
        .unwrap()
}

fn comprobar_registro(r: &Relato, l: &Lector) -> u64 {
    let id = l.datos().unwrap().space_id;
    match registro::comprobar(l.conexion(), &id).unwrap() {
        registro::Comprobacion::Correcta { entradas, .. } => {
            r.ok(&format!(
                "el registro encadenado cuadra ({entradas} entradas)"
            ));
            entradas
        }
        otra => panic!("el registro no cuadra: {otra:?}"),
    }
}

/// Las reglas actuales como `[patrón, política]`.
fn actuales(n: &Nucleo, id: &str) -> Vec<(String, String)> {
    n.reglas(id)
        .unwrap()
        .reglas
        .into_iter()
        .map(|r| (r.patron, r.politica.to_string()))
        .collect()
}

// ── La batería ──────────────────────────────────────────────────────────────────────────

/// HU-1.07, HU-1.08 y HU-1.09 juntas: analizar un proyecto de código con todo lo que
/// conviene ver antes de compartir, crear la carpeta con las reglas aceptadas y cambiarlas
/// después (`D-54`), comprobándolo todo contra el disco, el catálogo y el registro.
#[test]
#[ignore = "batería del set D de la fase 1 (D-74): .\\pruebas -Completas 1d"]
fn fase1_set_d_analisis_y_reglas() {
    let mut r = Relato::empezar(
        "Set D",
        "Set D de la fase 1 · análisis al compartir, antivirus y reglas (HU-1.07, HU-1.08, HU-1.09)",
    );
    let dir = CarpetaDePrueba::nueva("fase1-set-d").unwrap();
    let datos = dir.ruta().join("datos");
    let raiz = dir.ruta().join("Proyecto Web");
    let fuera = dir.ruta().join("Fuera");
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
    let n = Nucleo::arrancar_en(&datos, &clave);
    if !identidad(&r, &n) {
        return;
    }

    // 2 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Escribir un proyecto de código: node_modules, dist, .git, claves, credenciales, un enlace hacia fuera, temporales, un nombre raro y EICAR");
    let mut p = crear_proyecto(&raiz, &fuera);
    let mut eicar = false;
    if cfg!(windows) {
        let ruta = raiz.join("descargas").join("eicar.com");
        std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
        let escrito = std::fs::write(&ruta, atmosphere_platform::defender::contenido_eicar());
        // La protección en tiempo real puede borrarlo al momento: se da margen y se mira.
        std::thread::sleep(Duration::from_secs(3));
        eicar = escrito.is_ok() && ruta.exists();
        if eicar {
            p.archivos.insert("descargas/eicar.com".into());
            p.carpetas.insert("descargas".into());
            p.bytes += 68;
            r.ok("el archivo de prueba EICAR sigue en su sitio 3 s después");
        } else {
            r.nota("la protección en tiempo real ha quitado el EICAR al escribirlo");
            p.carpetas.insert("descargas".into());
        }
    }
    r.dato(
        "escrito",
        format!(
            "{} archivos y {} carpetas ({} bytes), 2 temporales y 1 enlace",
            p.archivos.len(),
            p.carpetas.len(),
            p.bytes
        ),
    );

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Elegir la carpeta y analizarla (V-06.b): el inventario cuadra con lo escrito");
    assert!(n.comprobar_carpeta(&raiz).unwrap().se_puede);
    let t0 = Instant::now();
    n.analizar_carpeta().unwrap();
    let a = esperar_analisis(&n, Duration::from_secs(120));
    let t_recorrido = t0.elapsed();
    r.dato("recorrido del análisis", segundos(t_recorrido));
    assert_eq!(a.error, None);
    assert_eq!(a.archivos, p.archivos.len() as u64, "archivos");
    assert_eq!(a.carpetas, p.carpetas.len() as u64, "carpetas");
    assert_eq!(a.bytes, p.bytes, "bytes");
    assert_eq!(a.extensiones[0].0, ".js", "{:?}", a.extensiones);
    r.ok(&format!(
        "{} archivos · {} carpetas · {} bytes; más frecuentes: {:?}",
        a.archivos, a.carpetas, a.bytes, a.extensiones
    ));
    assert_eq!(a.temporales, 2, "temporales y del sistema");
    r.ok("los 2 temporales (~$informe.docx, Thumbs.db) se cuentan aparte, sin entrar");

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Los avisos del análisis (HU-1.07): sensibles, proyecto de código, enlaces, nombres y ubicación");
    let sensibles: Vec<String> = a.sensibles.iter().map(|s| sin_barras(&s.ruta)).collect();
    for esperado in [".ssh", ".env", "claves/servidor.pem"] {
        assert!(
            sensibles.iter().any(|s| s == esperado),
            "falta {esperado} en {sensibles:?}"
        );
    }
    for s in &a.sensibles {
        r.dato(
            "sensible",
            format!("{} ({}) → regla {}", s.ruta, s.tipo, s.patron),
        );
    }
    r.ok("la clave SSH, las credenciales y la clave privada aparecen, con su regla «Ignorar»");
    assert!(
        a.codigo.iter().any(|c| c == "package.json"),
        "{:?}",
        a.codigo
    );
    assert!(a.codigo.iter().any(|c| c == ".git"), "{:?}", a.codigo);
    let plantilla = |pat: &str| {
        a.plantilla
            .iter()
            .find(|x| x.patron == pat)
            .unwrap_or_else(|| panic!("falta {pat} en {:?}", a.plantilla))
    };
    let nm = plantilla("node_modules/");
    assert_eq!(
        nm.elementos,
        (p.dentro("node_modules") + p.carpetas_dentro("node_modules")) as u64
    );
    assert_eq!(nm.politica, "excluir");
    assert_eq!(plantilla("dist/").elementos, (p.dentro("dist") + 1) as u64);
    let git = plantilla(".git/");
    assert_eq!(git.politica, "sin_historial");
    assert_eq!(
        git.elementos,
        (p.dentro(".git") + p.carpetas_dentro(".git")) as u64
    );
    r.ok(&format!(
        "parece un proyecto de código (por {}); la plantilla ignoraría node_modules/ ({} elementos) y dist/ ({}) y dejaría .git/ sin historial ({})",
        a.codigo.join(", "),
        nm.elementos,
        plantilla("dist/").elementos,
        git.elementos
    ));
    assert_eq!(a.total_enlaces, 1);
    let enl = &a.enlaces[0];
    assert_eq!(enl.ruta, "enlace-fuera");
    assert!(enl.fuera, "apunta fuera de la carpeta");
    r.ok(&format!(
        "el enlace «{}» → {} aparece como que apunta fuera, y lo de dentro no se cuenta",
        enl.ruta,
        enl.destino.as_deref().unwrap_or("?")
    ));
    assert!(
        a.nombres.iter().any(|x| x.ruta.ends_with(&p.nombre_raro)),
        "{:?}",
        a.nombres
    );
    for x in &a.nombres {
        r.dato(
            "nombre",
            format!(
                "{}…: {} → {}…",
                x.ruta.chars().take(20).collect::<String>(),
                x.motivo,
                x.propuesta.chars().take(12).collect::<String>()
            ),
        );
    }
    r.ok("el nombre que no vale en otros equipos aparece con su motivo y un nombre propuesto (corregirlo llega en el set J)");
    assert_eq!(a.nube, None);
    r.ok("no está dentro de OneDrive, Dropbox ni iCloud");

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Antivirus de Windows (HU-1.08): Defender analiza la carpeta en segundo plano");
    if cfg!(windows) {
        r.dato(
            "estado del antivirus al terminar el recorrido",
            a.antivirus.estado,
        );
        let t = Instant::now();
        let av = loop {
            let x = n.analisis().unwrap().unwrap().antivirus;
            if x.estado != "analizando" {
                break x;
            }
            assert!(
                t.elapsed() < Duration::from_secs(600),
                "Defender no termina"
            );
            std::thread::sleep(Duration::from_millis(200));
        };
        r.dato(
            "Defender",
            format!("{} ({:.1} s)", av.texto, av.segundos.unwrap_or(0.0)),
        );
        match av.estado {
            "no_analizado" => r.saltar_paso(&format!(
                "Defender no ha podido analizar en este equipo: {}",
                av.texto
            )),
            "detecciones" => {
                assert!(eicar, "detecciones sin EICAR: {:?}", av.detecciones);
                let d = &av.detecciones[0];
                assert!(d.amenaza.contains("EICAR"), "{d:?}");
                assert!(
                    d.archivos
                        .iter()
                        .any(|f| f.to_lowercase().contains("eicar.com")),
                    "{d:?}"
                );
                r.ok(&format!(
                    "detecta el EICAR: {} en {}",
                    d.amenaza,
                    d.archivos.join(", ")
                ));
            }
            "sin_detecciones" if !eicar => {
                r.ok("sin amenazas (el EICAR ya lo había quitado la protección en tiempo real)");
                r.saltar_paso("no se ha podido comprobar la detección: el EICAR no llegó a quedarse en la carpeta");
            }
            otro => panic!("con EICAR en la carpeta, Defender dice «{otro}»: {av:?}"),
        }
        // El archivo de prueba no se comparte.
        let _ = std::fs::remove_file(raiz.join("descargas").join("eicar.com"));
        if eicar {
            p.archivos.remove("descargas/eicar.com");
            p.bytes -= 68;
        }
    } else {
        assert_eq!(a.antivirus.estado, "no_aplica");
        r.ok("fuera de Windows la línea del antivirus no aparece");
    }

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Una carpeta dentro de OneDrive muestra el aviso de ubicación (V-06-E09)");
    let en_onedrive = dir.ruta().join("OneDrive - Pruebas").join("Notas");
    std::fs::create_dir_all(&en_onedrive).unwrap();
    std::fs::write(en_onedrive.join("nota.md"), b"hola").unwrap();
    assert!(n.comprobar_carpeta(&en_onedrive).unwrap().se_puede);
    n.analizar_carpeta().unwrap();
    let b = esperar_analisis(&n, Duration::from_secs(30));
    assert_eq!(b.nube, Some("OneDrive"));
    assert_eq!((b.archivos, b.carpetas), (1, 0));
    r.ok("«OneDrive - Pruebas\\Notas»: aviso de que también la sincroniza OneDrive");
    n.cancelar_carpeta();
    assert!(n.analisis().unwrap().is_none());
    r.ok("Cancelar para el análisis (y el antivirus) y no deja nada");

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Crear la carpeta compartida con lo aceptado: la plantilla y los sensibles (V-06.d)");
    assert!(n.comprobar_carpeta(&raiz).unwrap().se_puede);
    n.analizar_carpeta().unwrap();
    let a = esperar_analisis(&n, Duration::from_secs(120));
    let mut aceptadas: Vec<(String, String)> = a
        .reglas_plantilla
        .iter()
        .map(|(x, y)| (x.clone(), (*y).to_string()))
        .collect();
    for s in &a.sensibles {
        if !aceptadas
            .iter()
            .any(|(x, _)| x.eq_ignore_ascii_case(&s.patron))
        {
            aceptadas.push((s.patron.clone(), "excluir".into()));
        }
    }
    r.dato(
        "reglas",
        aceptadas
            .iter()
            .map(|(x, y)| format!("{x} ({y})"))
            .collect::<Vec<_>>()
            .join(", "),
    );
    let e = n
        .crear_carpeta_compartida_con("Proyecto Web", &aceptadas)
        .unwrap();
    let interna = espacio::carpeta_interna(&vol.raiz, &espacio::id_de_hex(&e.id).unwrap());
    internas.lock().unwrap().push(interna.clone());
    let fin = esperar_listo(&n, &e.id, Duration::from_secs(300));
    let compartidos = |p: &Proyecto| {
        p.archivos
            .iter()
            .filter(|f| {
                !f.starts_with("node_modules/")
                    && !f.starts_with("dist/")
                    && !f.starts_with(".ssh/")
                    && *f != ".env"
                    && *f != "claves/servidor.pem"
            })
            .count() as u64
    };
    assert_eq!(fin.archivos, compartidos(&p));
    r.ok(&format!(
        "leída y preparada: {} archivos en la lista (los de node_modules, dist, .ssh, .env y la clave no)",
        fin.archivos
    ));
    let reglas = n.reglas(&e.id).unwrap();
    assert_eq!(reglas.reglas.len(), aceptadas.len());
    assert!(reglas
        .reglas
        .iter()
        .all(|x| x.origen == "plantilla" || x.patron.starts_with('/')));
    assert_eq!(reglas.bloqueadas, None);
    r.ok(&format!(
        "{} reglas guardadas, en el mismo orden",
        reglas.reglas.len()
    ));

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso(
        "En el explorador, lo ignorado no se ve; con «Mostrar elementos ignorados», sí y atenuado",
    );
    let normal = listar(&n, &e.id, "", false);
    let con = listar(&n, &e.id, "", true);
    for x in ["node_modules", "dist", ".ssh", ".env"] {
        assert!(!nombres(&normal).contains(&x.to_string()), "{x} se ve");
        let f = con.filas.iter().find(|f| f.nombre == x).unwrap();
        assert!(f.ignorado && f.estado == "Ignorado", "{f:?}");
        assert!(f.regla.is_some(), "{f:?}");
    }
    assert!(!nombres(&normal).contains(&"enlace-fuera".to_string()));
    assert!(!nombres(&con).contains(&"enlace-fuera".to_string()));
    assert_eq!(con.total, normal.total + 4);
    r.ok(&format!(
        "raíz: {} elementos; con los ignorados, {} (node_modules, dist, .ssh y .env, con su regla)",
        normal.total, con.total
    ));
    let l = Lector::abrir(&interna).unwrap();
    let dentro_nm: i64 = l
        .conexion()
        .query_row(
            "SELECT count(*) FROM entries e JOIN entries p ON p.file_id = e.parent_id
              WHERE p.name = 'node_modules'",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(dentro_nm, 0);
    r.ok("de node_modules solo está la carpeta: sus 3.000 archivos no se han leído ni guardado");
    let claves = listar(&n, &e.id, &id_en(&normal, "claves"), true);
    assert_eq!(nombres(&claves), ["servidor.pem"]);
    assert!(claves.filas[0].ignorado);
    assert_eq!(listar(&n, &e.id, &id_en(&normal, "claves"), false).total, 0);
    r.ok("claves\\servidor.pem, ignorada por su ruta; la carpeta claves sí se comparte");

    // 9 ─────────────────────────────────────────────────────────────────────────────────
    r.paso(".git sin historial: se ve y se comparte, con su huella, pero sin guardar su contenido");
    let git = listar(&n, &e.id, &id_en(&normal, ".git"), false);
    let head = git.filas.iter().find(|f| f.nombre == "HEAD").unwrap();
    assert_eq!(head.estado, "Sin historial");
    assert_eq!(head.versiones, None);
    assert_eq!(head.regla.as_deref(), Some(".git/"));
    let (con_copia, sin_huella): (i64, i64) = l
        .conexion()
        .query_row(
            "WITH RECURSIVE g(id) AS (SELECT file_id FROM entries WHERE name = '.git'
               UNION ALL SELECT e.file_id FROM entries e JOIN g ON e.parent_id = g.id)
             SELECT count(*) FILTER (WHERE v.storage <> 'none'),
                    count(*) FILTER (WHERE v.content_hash IS NULL)
               FROM g JOIN entries e ON e.file_id = g.id
               JOIN versions v ON v.version_id = e.current_version_id
              WHERE e.kind <> 'carpeta'",
            [],
            |f| Ok((f.get(0)?, f.get(1)?)),
        )
        .unwrap();
    assert_eq!((con_copia, sin_huella), (0, 0));
    let huella: Vec<u8> = l
        .conexion()
        .query_row(
            "SELECT v.content_hash FROM entries e JOIN versions v
                ON v.version_id = e.current_version_id WHERE e.name = 'HEAD'",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(
        huella,
        blake3::hash(&std::fs::read(raiz.join(".git/HEAD")).unwrap()).as_bytes()
    );
    r.ok(&format!(
        "los {} archivos de .git: estado «Sin historial», sin copia guardada y con la huella correcta",
        p.dentro(".git")
    ));

    // 10 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Añadir una regla sobre lo que ya estaba (D-54): «*.log» → Ignorar");
    let entradas0 = comprobar_registro(&r, &l);
    let mut con_log = actuales(&n, &e.id);
    con_log.push(("*.log".into(), "excluir".into()));
    let previa = n.vista_previa_reglas(&e.id, &con_log).unwrap();
    assert_eq!(
        (previa.salen, previa.vuelven, previa.cambian_historial),
        (u64::from(REGISTROS), 0, 0)
    );
    r.ok(&format!(
        "vista previa: dejarían de compartirse {} (p. ej. {})",
        previa.salen,
        previa.ejemplos.first().map_or("", String::as_str)
    ));
    let (ig0, _) = ignoradas(&l);
    let c = n.cambiar_reglas(&e.id, &con_log).unwrap();
    assert_eq!(
        (c.salen, c.vuelven, c.afectados, c.por_leer),
        (u64::from(REGISTROS), 0, u64::from(REGISTROS), 0)
    );
    let logs = id_en(&normal, "logs");
    assert_eq!(listar(&n, &e.id, &logs, false).total, 0);
    assert_eq!(listar(&n, &e.id, &logs, true).total, u64::from(REGISTROS));
    assert_eq!(
        info(&n, &e.id).archivos,
        compartidos(&p) - u64::from(REGISTROS)
    );
    let (ig1, versiones_ig) = ignoradas(&l);
    assert_eq!(ig1 - ig0, i64::from(REGISTROS));
    assert!(
        versiones_ig >= i64::from(REGISTROS),
        "conservan su historial"
    );
    let borrados: i64 = l
        .conexion()
        .query_row("SELECT count(*) FROM entries WHERE deleted = 1", [], |f| {
            f.get(0)
        })
        .unwrap();
    assert_eq!(borrados, 0, "no van a la papelera");
    assert!(raiz.join("logs/servidor-00.log").exists());
    let entradas1 = comprobar_registro(&r, &l);
    assert_eq!(
        entradas1,
        entradas0 + u64::from(REGISTROS),
        "una revisión con una entrada «retirar» por registro"
    );
    r.ok("salen de la lista sin ir a la papelera, con su historial; los archivos del disco no se tocan");

    // 11 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Quitar «*.log»: vuelven, con el mismo historial");
    let sin_log: Vec<(String, String)> = con_log
        .iter()
        .filter(|(x, _)| x != "*.log")
        .cloned()
        .collect();
    let c = n.cambiar_reglas(&e.id, &sin_log).unwrap();
    assert_eq!(
        (c.salen, c.vuelven, c.por_leer),
        (0, u64::from(REGISTROS), 0)
    );
    assert_eq!(listar(&n, &e.id, &logs, false).total, u64::from(REGISTROS));
    assert_eq!(info(&n, &e.id).archivos, compartidos(&p));
    let vuelto = listar(&n, &e.id, &logs, false);
    assert!(vuelto
        .filas
        .iter()
        .all(|f| f.versiones == Some(1) && !f.ignorado));
    assert_eq!(comprobar_registro(&r, &l), entradas1 + u64::from(REGISTROS));
    r.ok("los 20 registros vuelven a la lista, cada uno con su versión de antes");

    // 12 ────────────────────────────────────────────────────────────────────────────────
    r.paso(
        "Quitar node_modules/: se lee ahora lo que se ignoró al crear y se prepara su historial",
    );
    let sin_nm: Vec<(String, String)> = sin_log
        .iter()
        .filter(|(x, _)| x != "node_modules/")
        .cloned()
        .collect();
    let t = Instant::now();
    let c = n.cambiar_reglas(&e.id, &sin_nm).unwrap();
    assert_eq!((c.vuelven, c.por_leer), (1, 1));
    let fin = esperar_listo(&n, &e.id, Duration::from_secs(300));
    let nuevos = p.dentro("node_modules") as u64;
    assert_eq!(fin.archivos, compartidos(&p) + nuevos);
    r.dato(
        "leídos y preparados",
        format!("{nuevos} archivos en {}", segundos(t.elapsed())),
    );
    let nm = listar(&n, &e.id, "", false);
    let paquetes = listar(&n, &e.id, &id_en(&nm, "node_modules"), false);
    assert_eq!(paquetes.total, u64::from(PAQUETES));
    let uno = listar(&n, &e.id, &id_en(&paquetes, "paquete-007"), false);
    assert_eq!(uno.total, u64::from(POR_PAQUETE));
    assert!(uno.filas.iter().all(|f| f.versiones == Some(1)));
    let sin_version: i64 = l
        .conexion()
        .query_row(
            "SELECT count(*) FROM entries WHERE kind <> 'carpeta' AND deleted = 0
                AND excluded = 0 AND current_version_id IS NULL",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(sin_version, 0);
    comprobar_registro(&r, &l);
    r.ok(&format!(
        "node_modules entra entero: {} paquetes de {} archivos, todos con su versión",
        PAQUETES, POR_PAQUETE
    ));

    // 13 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Editar una regla: dist/ pasa de Ignorar a Sin historial");
    let editadas: Vec<(String, String)> = sin_nm
        .iter()
        .map(|(x, y)| {
            if x == "dist/" {
                (x.clone(), "sin_historial".into())
            } else {
                (x.clone(), y.clone())
            }
        })
        .collect();
    let c = n.cambiar_reglas(&e.id, &editadas).unwrap();
    assert_eq!((c.vuelven, c.por_leer), (1, 1));
    let fin = esperar_listo(&n, &e.id, Duration::from_secs(120));
    assert_eq!(fin.archivos, compartidos(&p) + nuevos + u64::from(EN_DIST));
    let raiz_v = listar(&n, &e.id, "", false);
    let dist = listar(&n, &e.id, &id_en(&raiz_v, "dist"), false);
    assert_eq!(dist.total, u64::from(EN_DIST));
    assert!(dist
        .filas
        .iter()
        .all(|f| f.estado == "Sin historial" && f.versiones.is_none()));
    r.ok("dist vuelve con sus 50 archivos, sin historial");

    // 14 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Volver a ignorar node_modules/ (ya leído): sale entero, con lo de dentro");
    let mut otra_vez = editadas.clone();
    otra_vez.insert(0, ("node_modules/".into(), "excluir".into()));
    let previa = n.vista_previa_reglas(&e.id, &otra_vez).unwrap();
    let entradas_antes = comprobar_registro(&r, &l);
    let todo_nm = nuevos + u64::from(PAQUETES) + 1;
    assert_eq!(previa.salen, todo_nm);
    let c = n.cambiar_reglas(&e.id, &otra_vez).unwrap();
    assert_eq!((c.salen, c.afectados), (1, todo_nm));
    assert_eq!(
        info(&n, &e.id).archivos,
        compartidos(&p) + u64::from(EN_DIST)
    );
    assert_eq!(info(&n, &e.id).por_preparar, 0);
    assert_eq!(comprobar_registro(&r, &l), entradas_antes + 1);
    r.ok(&format!(
        "afecta a {todo_nm} elementos; en el registro, una sola retirada (la carpeta)"
    ));

    // 15 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Patrones que no valen se rechazan sin cambiar nada");
    let antes = actuales(&n, &e.id);
    for (mal, motivo) in [
        ("", "vacío"),
        ("NODE_MODULES/", "repetida"),
        ("a/../b", "con .."),
    ] {
        let mut v = antes.clone();
        v.push((mal.into(), "excluir".into()));
        let err = n.cambiar_reglas(&e.id, &v).unwrap_err();
        r.dato(&format!("«{mal}» ({motivo})"), &err);
    }
    assert_eq!(actuales(&n, &e.id), antes);
    r.ok("los tres se rechazan con su motivo; las reglas siguen igual");

    // 16 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Cerrar la app y volver a abrirla: reglas, lista y registro, igual");
    let total_antes = listar(&n, &e.id, "", true).total;
    drop(l);
    drop(n);
    let n = Nucleo::arrancar_en(&datos, &clave);
    assert_eq!(n.error(), None);
    let fin = esperar_listo(&n, &e.id, Duration::from_secs(60));
    assert_eq!(fin.archivos, compartidos(&p) + u64::from(EN_DIST));
    assert_eq!(actuales(&n, &e.id), antes);
    assert_eq!(listar(&n, &e.id, "", true).total, total_antes);
    let l = Lector::abrir(&interna).unwrap();
    comprobar_registro(&r, &l);
    r.dato("última revisión", l.resumen().unwrap().seq);
    r.ok("todo sigue como estaba");

    r.fin();
}
