//! Batería de integración del set K de la fase 1 (`D-74`, `D-85`): la papelera.
//!
//! - **HU-1.26**: borrar desde la app manda el archivo a la papelera del sistema (se busca
//!   allí de verdad: `$Recycle.Bin` en Windows, `Trash` en Linux) y a la de Atmosphere; se
//!   restaura con el mismo contenido y todo su historial; con el nombre ocupado, como
//!   «(restaurado)»; una foto de 20 MB igual que un texto; `Ctrl+Z` lo devuelve.
//! - **HU-1.27**: borrar en el Explorador: un texto va a la papelera y se restaura idéntico;
//!   una foto queda «No: está en la Papelera de Windows», con el aviso A-15; lo que vuelve
//!   con su identificador sale de la papelera.
//! - **HU-1.28**: una carpeta de 500 archivos es una sola entrada; un archivo suelto vuelve
//!   con solo las carpetas necesarias; la carpeta vuelve entera, cada archivo con su
//!   historial; una carpeta con fotos borrada fuera vuelve con lo que se puede.
//! - A-06 (confirmar más de 20 elementos o una carpeta con más de 100), la actividad, el
//!   historial y, al volver a abrir la app, que todo sigue en su sitio sin cambios.
//!
//! **Sin atajos:** lo «de fuera» lo hace este test en el disco y la app lo recoge con su
//! vigilancia; lo de la app, por los mismos comandos que usa la ventana
//! (`atmosphere_app::nucleo`), y se comprueba en el disco y en la papelera del sistema. La
//! identidad es la del chip. Al terminar se borra todo (también de la papelera del sistema),
//! también si el test falla.
//!
//! ```text
//! .\pruebas -Completas 1k
//! cargo test --release -p atmosphere-app --test fase1_set_k -- --ignored --nocapture --test-threads=1
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::too_many_lines)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atmosphere_app::nucleo::{EntradaVista, FilaPapelera, FiltroVista, InfoEspacio, Nucleo};
use atmosphere_core::db::rusqlite::params;
use atmosphere_core::espacio::{self, Lector};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_core::reconciliar;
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
}

impl Drop for Limpieza {
    fn drop(&mut self) {
        for o in self
            .en_la_papelera
            .lock()
            .map(|v| v.clone())
            .unwrap_or_default()
        {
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
    format!("Atmosphere-test-set-k-{}", std::process::id())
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
        Duration::from_secs(180),
        "nada pendiente en la vigilancia",
        || {
            let v = info(n, id).vigilancia;
            if !(v.activa && v.pendientes == 0) || grupos != Some(v.grupos) {
                grupos = Some(v.grupos);
                desde = Instant::now();
                return None;
            }
            (desde.elapsed() > Duration::from_millis(3500)).then_some(())
        },
    );
}

fn esperar_arranque(n: &Nucleo, id: &str) {
    esperar(
        Duration::from_secs(180),
        "lectura completa del arranque",
        || {
            info(n, id)
                .vigilancia
                .arranque
                .filter(|a| a.ms_lectura.is_some())
        },
    );
}

fn escribir(ruta: &Path, datos: &[u8]) {
    std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    std::fs::write(ruta, datos).unwrap();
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

fn seq(interna: &Path) -> i64 {
    Lector::abrir(interna).unwrap().resumen().unwrap().seq
}

fn versiones(interna: &Path, id: &str) -> usize {
    Lector::abrir(interna)
        .unwrap()
        .versiones(&espacio::id_de_hex(id).unwrap())
        .unwrap()
        .len()
}

fn storage(interna: &Path, id: &str) -> String {
    Lector::abrir(interna)
        .unwrap()
        .conexion()
        .query_row(
            "SELECT v.storage FROM entries e JOIN versions v ON v.version_id = e.current_version_id
              WHERE e.file_id = ?1",
            params![&espacio::id_de_hex(id).unwrap()[..]],
            |f| f.get(0),
        )
        .unwrap()
}

/// file_id de todo lo de dentro de una carpeta (en todos sus niveles), por ruta relativa.
fn ids_dentro(interna: &Path, carpeta: &str) -> BTreeMap<String, String> {
    let l = Lector::abrir(interna).unwrap();
    let c = l.id_de_ruta(carpeta).unwrap().unwrap();
    let mut st = l
        .conexion()
        .prepare("SELECT name, file_id FROM entries WHERE parent_id = ?1 AND deleted = 0")
        .unwrap();
    let mut v = BTreeMap::new();
    let mut pendientes = vec![(c.to_vec(), String::new())];
    while let Some((p, base)) = pendientes.pop() {
        let hijos: Vec<(String, Vec<u8>)> = st
            .query_map(params![&p], |f| Ok((f.get(0)?, f.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        for (n, id) in hijos {
            let r = if base.is_empty() {
                n
            } else {
                format!("{base}/{n}")
            };
            pendientes.push((id.clone(), r.clone()));
            v.insert(r, espacio::hex_id(&id.try_into().unwrap()));
        }
    }
    v
}

fn papelera(n: &Nucleo, id: &str) -> Vec<FilaPapelera> {
    n.papelera(id).unwrap().filas
}

fn fila<'a>(p: &'a [FilaPapelera], nombre: &str) -> &'a FilaPapelera {
    p.iter()
        .find(|f| f.nombre == nombre)
        .unwrap_or_else(|| panic!("«{nombre}» no está en la papelera: {p:?}"))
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

fn hay_en_actividad(v: &[EntradaVista], tipo: &str, elemento: &str) -> bool {
    v.iter().any(|x| x.tipo == tipo && x.elemento == elemento)
}

/// En la papelera del sistema, con su contenido. En macOS no se busca (el Finder renombra
/// lo repetido): basta con que ya no esté en su sitio, que se comprueba aparte.
fn en_la_papelera_del_sistema(original: &Path) -> Option<PathBuf> {
    if !cfg!(any(windows, target_os = "linux")) {
        return None;
    }
    let (p, _) = esperar(
        Duration::from_secs(10),
        &format!("«{}» en la papelera del sistema", original.display()),
        || sistema::donde_esta(original),
    );
    Some(p)
}

fn sin_temporales(raiz: &Path) {
    fn mirar(d: &Path) {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            assert!(!n.contains(".atm-restaurar-"), "temporal sin quitar: {n}");
            if e.file_type().unwrap().is_dir() {
                mirar(&e.path());
            }
        }
    }
    mirar(raiz);
}

/// La lista cuadra con el disco (lo que haría la lectura completa: nada que revisar).
fn cuadra_con_el_disco(raiz: &Path, interna: &Path) {
    let l = Lector::abrir(interna).unwrap();
    let reglas = l.reglas().unwrap();
    let ignorar = |r: &str, c: bool| {
        atmosphere_core::reglas::politica(&reglas, r, c).0
            == atmosphere_core::reglas::Politica::Excluir
    };
    let mut el = Vec::new();
    carpetas::recorrer_con(raiz, "", 5_000, &ignorar, &mut |lote| {
        el.extend(lote);
        true
    })
    .unwrap();
    let revisar = reconciliar::comparar_con_disco(l.conexion(), &el).unwrap();
    assert!(revisar.is_empty(), "no cuadra: {revisar:?}");
}

// ── La batería ──────────────────────────────────────────────────────────────────────────

#[test]
#[ignore = "batería del set K de la fase 1 (D-74): .\\pruebas -Completas 1k"]
fn fase1_set_k_papelera() {
    let mut r = Relato::empezar(
        "Set K",
        "Set K de la fase 1 · la papelera (HU-1.26, HU-1.27, HU-1.28)",
    );
    let dir = CarpetaDePrueba::nueva("fase1-set-k").unwrap();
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
    };
    let apuntar = |rel: &str| en_la_papelera.lock().unwrap().push(raiz.join(rel));
    r.dato("carpeta de prueba", dir.ruta().display());
    let papelera_sistema = if cfg!(target_os = "macos") {
        "la Papelera"
    } else {
        "la Papelera de Windows"
    };

    // 1 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Arrancar la app con datos de prueba y crear la identidad");
    let mut n = Nucleo::arrancar_en(&datos, &clave);
    match n.crear_identidad("Equipo de prueba · set K") {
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
    r.paso("Crear «Casa»: textos, un PDF, fotos (una de 20 MB) y «lote» con 500 archivos");
    let foto_grande = jpeg(20 * 1024 * 1024, 3);
    let pdf: Vec<u8> = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n1 0 obj << >> endobj\n"
        .iter()
        .copied()
        .chain((0..40_000u32).map(|i| (i % 251) as u8))
        .chain(*b"\n%%EOF\n")
        .collect();
    escribir(&raiz.join("informe.md"), b"informe v1\n");
    escribir(&raiz.join("documento.pdf"), &pdf);
    escribir(&raiz.join("carta.txt"), b"querida familia\n");
    escribir(&raiz.join("notas/hoja.txt"), b"hoja de notas\n");
    escribir(&raiz.join("fotos/playa.jpg"), &foto_grande);
    escribir(
        &raiz.join("fotos/2026/viaje.jpg"),
        &jpeg(2 * 1024 * 1024, 5),
    );
    escribir(&raiz.join("mixta/pie.txt"), b"pie de foto\n");
    escribir(&raiz.join("mixta/foto.jpg"), &jpeg(1024 * 1024, 9));
    for i in 0..500 {
        let sub = if i < 250 { "a" } else { "b" };
        escribir(
            &raiz.join(format!("lote/{sub}/f{i:04}.txt")),
            format!("archivo {i}\n").as_bytes(),
        );
    }
    assert!(n.comprobar_carpeta(&raiz).unwrap().se_puede);
    let e = n.crear_carpeta_compartida_con("Casa", &[]).unwrap();
    let interna = espacio::carpeta_interna(&vol.raiz, &espacio::id_de_hex(&e.id).unwrap());
    internas.lock().unwrap().push(interna.clone());
    let i = esperar_listo(&n, &e.id, Duration::from_secs(300));
    assert_eq!(i.archivos, 508);
    assert!(papelera(&n, &e.id).is_empty());
    r.ok(&format!(
        "leída y preparada: {} archivos, {} carpetas; la papelera está vacía",
        i.archivos, i.carpetas
    ));

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Una segunda versión de «informe.md», guardada desde fuera");
    std::thread::sleep(Duration::from_millis(30));
    escribir(&raiz.join("informe.md"), b"informe v2, con mas texto\n");
    let id_informe = id_de(&interna, "informe.md").unwrap();
    esperar(Duration::from_secs(60), "versión nueva", || {
        (versiones(&interna, &id_informe) == 2).then_some(())
    });
    esperar_quieta(&n, &e.id);
    r.ok("«informe.md» con 2 versiones");

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.26: enviarlo a la papelera desde la app (Supr)");
    let seq0 = seq(&interna);
    let t = Instant::now();
    let o = n
        .enviar_a_papelera(&e.id, std::slice::from_ref(&id_informe))
        .unwrap();
    let tarda = t.elapsed();
    apuntar("informe.md");
    assert_eq!(
        (o.aviso.as_str(), o.deshacer),
        ("Enviado a la papelera", true)
    );
    assert!(
        !raiz.join("informe.md").exists(),
        "ya no está en la carpeta"
    );
    if let Some(p) = en_la_papelera_del_sistema(&raiz.join("informe.md")) {
        assert_eq!(std::fs::read(&p).unwrap(), b"informe v2, con mas texto\n");
        r.ok(&format!("está en la papelera del sistema: {}", p.display()));
    }
    let p = papelera(&n, &e.id);
    assert_eq!(p.len(), 1);
    let f = fila(&p, "informe.md");
    assert_eq!(
        (
            f.por.as_str(),
            f.recuperable.as_str(),
            f.restaurable,
            f.ubicacion.as_str(),
            f.tamano
        ),
        ("desde Atmosphere", "Sí", true, "", 26)
    );
    assert_eq!(seq(&interna), seq0 + 1, "una revisión");
    esperar_quieta(&n, &e.id);
    assert_eq!(seq(&interna), seq0 + 1, "la vigilancia no añade nada");
    let h = n.historial(&e.id, &id_informe).unwrap();
    assert_eq!(h.versiones.len(), 2);
    assert!(h.eventos.iter().any(|x| x.texto == "Enviado a la papelera"));
    assert!(hay_en_actividad(
        &actividad(&n, &e.id),
        "papelera",
        "informe.md"
    ));
    r.ok(&format!(
        "en {}: fuera de la carpeta, en la papelera de Atmosphere («desde Atmosphere», «Sí»), una revisión; su historial (2 versiones) se ve desde la papelera",
        segundos(tarda)
    ));

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.26: restaurarlo: mismo contenido, mismo archivo y sus 2 versiones");
    let t = Instant::now();
    let rv = n.restaurar_de_papelera(&e.id, &id_informe).unwrap();
    let tarda = t.elapsed();
    assert_eq!(rv.aviso, "«informe.md» restaurado");
    assert_eq!((rv.ruta.as_str(), rv.carpeta.as_str()), ("informe.md", ""));
    assert_eq!(
        std::fs::read(raiz.join("informe.md")).unwrap(),
        b"informe v2, con mas texto\n"
    );
    assert_eq!(
        id_de(&interna, "informe.md").as_deref(),
        Some(id_informe.as_str())
    );
    assert_eq!(versiones(&interna, &id_informe), 2);
    assert!(papelera(&n, &e.id).is_empty());
    let s = seq(&interna);
    esperar_quieta(&n, &e.id);
    assert_eq!(seq(&interna), s, "la vigilancia no ve cambios");
    assert_eq!(versiones(&interna, &id_informe), 2, "sin versión nueva");
    let h = n.historial(&e.id, &id_informe).unwrap();
    assert!(h
        .eventos
        .iter()
        .any(|x| x.texto == "Restaurado de la papelera"));
    assert!(hay_en_actividad(
        &actividad(&n, &e.id),
        "restaurada",
        "informe.md"
    ));
    sin_temporales(&raiz);
    r.ok(&format!(
        "restaurado en {}; el historial dice «Restaurado de la papelera» y la vigilancia no ve nada nuevo",
        segundos(tarda)
    ));

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("PA-05: con el nombre ocupado se restaura como «informe (restaurado).md»");
    n.enviar_a_papelera(&e.id, std::slice::from_ref(&id_informe))
        .unwrap();
    escribir(&raiz.join("informe.md"), b"otro informe\n");
    let (id_otro, _) = esperar(Duration::from_secs(30), "el «informe.md» nuevo", || {
        id_de(&interna, "informe.md")
    });
    assert_ne!(id_otro, id_informe);
    esperar_quieta(&n, &e.id);
    let rv = n.restaurar_de_papelera(&e.id, &id_informe).unwrap();
    assert_eq!(
        rv.aviso,
        "Restaurado como «informe (restaurado).md» porque ya había otro con ese nombre"
    );
    assert_eq!(
        std::fs::read(raiz.join("informe (restaurado).md")).unwrap(),
        b"informe v2, con mas texto\n"
    );
    assert_eq!(
        std::fs::read(raiz.join("informe.md")).unwrap(),
        b"otro informe\n"
    );
    assert_eq!(
        id_de(&interna, "informe (restaurado).md").as_deref(),
        Some(id_informe.as_str())
    );
    esperar_quieta(&n, &e.id);
    r.ok("el nuevo no se toca; el restaurado conserva su historial y la notificación lo dice");

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.26: una foto de 20 MB (multimedia, sin copia previa) desde la app");
    let id_playa = id_de(&interna, "fotos/playa.jpg").unwrap();
    assert_eq!(storage(&interna, &id_playa), "none");
    let papelera_antes = info(&n, &e.id).ocupacion.papelera;
    let t = Instant::now();
    n.enviar_a_papelera(&e.id, std::slice::from_ref(&id_playa))
        .unwrap();
    let tarda_enviar = t.elapsed();
    apuntar("fotos/playa.jpg");
    assert!(!raiz.join("fotos/playa.jpg").exists());
    if let Some(p) = en_la_papelera_del_sistema(&raiz.join("fotos/playa.jpg")) {
        assert_eq!(
            std::fs::metadata(p).unwrap().len(),
            foto_grande.len() as u64
        );
    }
    assert_eq!(
        storage(&interna, &id_playa),
        "whole",
        "con su enlace en whole\\"
    );
    let f = papelera(&n, &e.id);
    let f = fila(&f, "playa.jpg");
    assert_eq!(
        (f.recuperable.as_str(), f.tamano),
        ("Sí", foto_grande.len() as u64)
    );
    let o = info(&n, &e.id).ocupacion;
    assert_eq!(o.papelera, papelera_antes + foto_grande.len() as u64);
    let t = Instant::now();
    n.restaurar_de_papelera(&e.id, &id_playa).unwrap();
    let tarda_restaurar = t.elapsed();
    assert!(
        std::fs::read(raiz.join("fotos/playa.jpg")).unwrap() == foto_grande,
        "idéntica"
    );
    assert_eq!(
        storage(&interna, &id_playa),
        "none",
        "vuelve a ser sin copia"
    );
    assert_eq!(info(&n, &e.id).ocupacion.papelera, papelera_antes);
    let whole = std::fs::read_dir(interna.join("whole"))
        .unwrap()
        .flatten()
        .filter(|x| x.metadata().unwrap().len() == foto_grande.len() as u64)
        .count();
    assert_eq!(whole, 0, "el enlace de la papelera ya no hace falta");
    esperar_quieta(&n, &e.id);
    r.ok(&format!(
        "enviada en {} (con un enlace en whole\\: la papelera ocupa {} MB) y restaurada idéntica en {}; después ya no ocupa nada",
        segundos(tarda_enviar),
        foto_grande.len() / (1024 * 1024),
        segundos(tarda_restaurar)
    ));

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Ctrl+Z justo después de enviar «documento.pdf» a la papelera lo restaura");
    let id_pdf = id_de(&interna, "documento.pdf").unwrap();
    n.enviar_a_papelera(&e.id, std::slice::from_ref(&id_pdf))
        .unwrap();
    apuntar("documento.pdf");
    assert!(!raiz.join("documento.pdf").exists());
    let o = n.deshacer().unwrap().expect("hay algo que deshacer");
    assert_eq!(o.aviso, "Restaurado de la papelera");
    assert_eq!(std::fs::read(raiz.join("documento.pdf")).unwrap(), pdf);
    assert_eq!(
        id_de(&interna, "documento.pdf").as_deref(),
        Some(id_pdf.as_str())
    );
    assert!(papelera(&n, &e.id).is_empty());
    esperar_quieta(&n, &e.id);
    r.ok("«Restaurado de la papelera»: vuelve idéntico, el mismo archivo");

    // 9 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("A-06: enviar «lote» (más de 100 dentro) pide confirmar; un archivo no");
    let id_lote = id_de(&interna, "lote").unwrap();
    let pe = n
        .para_enviar(&e.id, std::slice::from_ref(&id_lote))
        .unwrap();
    assert_eq!(
        (pe.elementos, pe.confirmar, pe.desde.as_str()),
        (503, true, "")
    );
    let pe = n
        .para_enviar(&e.id, std::slice::from_ref(&id_informe))
        .unwrap();
    assert_eq!((pe.elementos, pe.confirmar), (1, false));
    r.ok("«lote»: 503 elementos, se confirma; «informe (restaurado).md»: 1, sin preguntar");

    // 10 ────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.28: enviar «lote» (500 archivos) a la papelera desde la app");
    let ids_lote = ids_dentro(&interna, "lote");
    assert_eq!(ids_lote.len(), 502);
    let s0 = seq(&interna);
    let t = Instant::now();
    n.enviar_a_papelera(&e.id, std::slice::from_ref(&id_lote))
        .unwrap();
    let tarda = t.elapsed();
    apuntar("lote");
    assert!(!raiz.join("lote").exists());
    if let Some(p) = en_la_papelera_del_sistema(&raiz.join("lote")) {
        assert_eq!(
            std::fs::read(p.join("b/f0300.txt")).unwrap(),
            b"archivo 300\n"
        );
        r.ok(&format!(
            "está entera en la papelera del sistema: {}",
            p.display()
        ));
    }
    let p = papelera(&n, &e.id);
    assert_eq!(p.len(), 1, "una sola entrada");
    let f = fila(&p, "lote");
    assert_eq!(
        (f.carpeta, f.elementos, f.recuperable.as_str()),
        (true, 502, "Sí (502 elementos)")
    );
    esperar_quieta(&n, &e.id);
    assert_eq!(
        seq(&interna),
        s0 + 1,
        "un solo cambio, y la vigilancia no añade nada"
    );
    // 508 del principio, más el «informe.md» nuevo del paso 6, menos los 500 de «lote».
    let i = info(&n, &e.id);
    assert_eq!(i.archivos, 509 - 500);
    r.ok(&format!(
        "en {}: una sola entrada «lote» («Sí (502 elementos)»), una revisión; la carpeta ya no cuenta sus 500 archivos",
        segundos(tarda)
    ));

    // 11 ────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.28: restaurar un solo archivo de «lote»: se recrean solo las carpetas necesarias");
    let dentro = n.contenido_papelera(&e.id, &id_lote).unwrap();
    let b = dentro.iter().find(|x| x.nombre == "b").unwrap();
    assert_eq!((b.carpeta, b.elementos), (true, 250));
    let en_b = n.contenido_papelera(&e.id, &b.id).unwrap();
    assert_eq!(en_b.len(), 250);
    let f300 = en_b.iter().find(|x| x.nombre == "f0300.txt").unwrap();
    assert_eq!(f300.id, ids_lote["b/f0300.txt"]);
    let rv = n.restaurar_de_papelera(&e.id, &f300.id).unwrap();
    assert_eq!(rv.ruta, "lote/b/f0300.txt");
    assert_eq!(rv.aviso, "«f0300.txt» restaurado");
    assert_eq!(
        std::fs::read(raiz.join("lote/b/f0300.txt")).unwrap(),
        b"archivo 300\n"
    );
    assert!(!raiz.join("lote/a").exists(), "«a» no hace falta");
    assert_eq!(std::fs::read_dir(raiz.join("lote/b")).unwrap().count(), 1);
    assert_eq!(rv.carpeta, id_de(&interna, "lote/b").unwrap());
    assert_ne!(
        id_de(&interna, "lote").unwrap(),
        id_lote,
        "«lote» es una carpeta nueva"
    );
    let p = papelera(&n, &e.id);
    assert_eq!(fila(&p, "lote").elementos, 501, "la borrada sigue, sin él");
    let h = n.historial(&e.id, &f300.id).unwrap();
    assert_eq!(h.versiones.len(), 1);
    esperar_quieta(&n, &e.id);
    r.ok("vuelven «lote/b» y él (con su historial); «lote» sigue en la papelera con 501 elementos");

    // 12 ────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.28: restaurar «lote» entera: su sitio está ocupado → «lote (restaurado)»");
    let t = Instant::now();
    let rv = n.restaurar_de_papelera(&e.id, &id_lote).unwrap();
    let tarda = t.elapsed();
    assert_eq!(
        rv.aviso,
        "Restaurado como «lote (restaurado)» porque ya había otro con ese nombre"
    );
    assert_eq!(
        std::fs::read_dir(raiz.join("lote (restaurado)/a"))
            .unwrap()
            .count(),
        250
    );
    assert_eq!(
        std::fs::read_dir(raiz.join("lote (restaurado)/b"))
            .unwrap()
            .count(),
        249
    );
    assert_eq!(
        std::fs::read(raiz.join("lote (restaurado)/a/f0007.txt")).unwrap(),
        b"archivo 7\n"
    );
    let despues = ids_dentro(&interna, "lote (restaurado)");
    assert_eq!(despues.len(), 501);
    for (ruta, id) in &despues {
        assert_eq!(&ids_lote[ruta], id, "«{ruta}» es el mismo archivo");
    }
    assert!(papelera(&n, &e.id).is_empty());
    esperar_quieta(&n, &e.id);
    let i = info(&n, &e.id);
    assert_eq!(i.archivos, 509);
    cuadra_con_el_disco(&raiz, &interna);
    sin_temporales(&raiz);
    r.ok(&format!(
        "en {}: 499 archivos, cada uno el mismo de antes (mismo file_id y su historial); la lista cuadra con el disco",
        segundos(tarda)
    ));

    // 13 ────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.27: un texto borrado en el Explorador va a la papelera y se restaura idéntico");
    let id_hoja = id_de(&interna, "notas/hoja.txt").unwrap();
    let borrados0 = info(&n, &e.id).vigilancia.borrados;
    std::fs::remove_file(raiz.join("notas/hoja.txt")).unwrap();
    let (_, t) = esperar(
        Duration::from_secs(30),
        "«hoja.txt» en la papelera",
        || {
            papelera(&n, &e.id)
                .into_iter()
                .find(|f| f.nombre == "hoja.txt")
        },
    );
    let p = papelera(&n, &e.id);
    let f = fila(&p, "hoja.txt");
    assert_eq!(
        (f.por.as_str(), f.recuperable.as_str(), f.ubicacion.as_str()),
        ("fuera de Atmosphere", "Sí", "notas")
    );
    assert_eq!(info(&n, &e.id).vigilancia.borrados, borrados0 + 1);
    assert!(hay_en_actividad(
        &actividad(&n, &e.id),
        "eliminado_fuera",
        "notas/hoja.txt"
    ));
    esperar_quieta(&n, &e.id);
    n.restaurar_de_papelera(&e.id, &id_hoja).unwrap();
    assert_eq!(
        std::fs::read(raiz.join("notas/hoja.txt")).unwrap(),
        b"hoja de notas\n"
    );
    assert_eq!(
        id_de(&interna, "notas/hoja.txt").as_deref(),
        Some(id_hoja.as_str())
    );
    esperar_quieta(&n, &e.id);
    r.ok(&format!(
        "en la papelera en {} («fuera de Atmosphere», «Sí»); restaurado idéntico",
        segundos(t)
    ));

    // 14 ────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.27 y A-15: una foto borrada en el Explorador no se puede recuperar");
    let id_viaje = id_de(&interna, "fotos/2026/viaje.jpg").unwrap();
    let avisos0 = info(&n, &e.id).vigilancia.sin_recuperar.len();
    std::fs::remove_file(raiz.join("fotos/2026/viaje.jpg")).unwrap();
    esperar(
        Duration::from_secs(30),
        "«viaje.jpg» en la papelera",
        || {
            papelera(&n, &e.id)
                .into_iter()
                .find(|f| f.nombre == "viaje.jpg")
        },
    );
    let p = papelera(&n, &e.id);
    let f = fila(&p, "viaje.jpg");
    assert_eq!(
        (f.recuperable.clone(), f.restaurable, f.por.as_str()),
        (
            format!("No: está en {papelera_sistema}"),
            false,
            "fuera de Atmosphere"
        )
    );
    let v = info(&n, &e.id).vigilancia;
    assert_eq!(v.sin_recuperar.len(), avisos0 + 1);
    let a = v.sin_recuperar.last().unwrap();
    assert_eq!(
        (a.ruta.as_str(), a.carpeta, a.archivos),
        ("fotos/2026/viaje.jpg", false, 1)
    );
    let err = n.restaurar_de_papelera(&e.id, &id_viaje).unwrap_err();
    assert!(
        err.contains(&format!("Búscalo en {papelera_sistema}")),
        "{err}"
    );
    let act = actividad(&n, &e.id);
    let x = act
        .iter()
        .find(|x| x.tipo == "eliminado_sin_copia" && x.elemento == "fotos/2026/viaje.jpg")
        .expect("en la actividad");
    assert!(x.aviso, "es un aviso");
    esperar_quieta(&n, &e.id);
    r.ok(&format!(
        "«No: está en {papelera_sistema}», sin «Restaurar»; aviso A-15 y aviso en la actividad"
    ));

    // 15 ────────────────────────────────────────────────────────────────────────────────
    r.paso(
        "Una carpeta con una foto y un texto borrada en el Explorador vuelve con lo que se puede",
    );
    let id_pie = id_de(&interna, "mixta/pie.txt").unwrap();
    let id_mixta = id_de(&interna, "mixta").unwrap();
    std::fs::remove_dir_all(raiz.join("mixta")).unwrap();
    esperar(Duration::from_secs(30), "«mixta» en la papelera", || {
        papelera(&n, &e.id)
            .into_iter()
            .find(|f| f.nombre == "mixta")
    });
    let p = papelera(&n, &e.id);
    let f = fila(&p, "mixta");
    assert_eq!(
        (f.recuperable.as_str(), f.restaurable, f.elementos),
        ("En parte: 1 de 2 archivos se pueden recuperar", true, 2)
    );
    let a = info(&n, &e.id)
        .vigilancia
        .sin_recuperar
        .last()
        .cloned()
        .unwrap();
    assert_eq!((a.ruta.as_str(), a.carpeta, a.archivos), ("mixta", true, 1));
    esperar_quieta(&n, &e.id);
    let rv = n.restaurar_de_papelera(&e.id, &id_mixta).unwrap();
    assert_eq!(
        rv.aviso,
        "«mixta» restaurado. 1 archivo no se puede recuperar y sigue en la papelera"
    );
    assert_eq!(
        std::fs::read(raiz.join("mixta/pie.txt")).unwrap(),
        b"pie de foto\n"
    );
    assert!(!raiz.join("mixta/foto.jpg").exists());
    assert_eq!(
        id_de(&interna, "mixta/pie.txt").as_deref(),
        Some(id_pie.as_str())
    );
    let p = papelera(&n, &e.id);
    let foto = fila(&p, "foto.jpg");
    assert_eq!(
        (foto.ubicacion.as_str(), foto.restaurable),
        ("mixta", false)
    );
    esperar_quieta(&n, &e.id);
    cuadra_con_el_disco(&raiz, &interna);
    r.ok("vuelve «mixta» con «pie.txt»; «foto.jpg» sigue en la papelera (en «mixta», no recuperable)");

    // 16 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Lo que se saca de la carpeta y vuelve con su identificador sale de la papelera");
    let id_carta = id_de(&interna, "carta.txt").unwrap();
    let fuera = dir.ruta().join("fuera-de-casa.txt");
    std::fs::rename(raiz.join("carta.txt"), &fuera).unwrap();
    esperar(
        Duration::from_secs(30),
        "«carta.txt» en la papelera",
        || {
            papelera(&n, &e.id)
                .into_iter()
                .find(|f| f.nombre == "carta.txt")
        },
    );
    esperar_quieta(&n, &e.id);
    std::fs::rename(&fuera, raiz.join("carta.txt")).unwrap();
    esperar(
        Duration::from_secs(30),
        "«carta.txt» fuera de la papelera",
        || (id_de(&interna, "carta.txt").as_deref() == Some(id_carta.as_str())).then_some(()),
    );
    assert!(!papelera(&n, &e.id).iter().any(|f| f.nombre == "carta.txt"));
    assert!(hay_en_actividad(
        &actividad(&n, &e.id),
        "restaurada",
        "carta.txt"
    ));
    esperar_quieta(&n, &e.id);
    r.ok("vuelve como el mismo archivo, con su historial (como al sacarlo de la papelera del sistema)");

    // 17 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Cerrar y volver a abrir la app: la papelera sigue igual y nada cambia");
    let s_antes = seq(&interna);
    let p_antes: Vec<String> = papelera(&n, &e.id).iter().map(|f| f.id.clone()).collect();
    drop(n);
    n = Nucleo::arrancar_en(&datos, &clave);
    esperar_arranque(&n, &e.id);
    esperar_quieta(&n, &e.id);
    let p_despues: Vec<String> = papelera(&n, &e.id).iter().map(|f| f.id.clone()).collect();
    assert_eq!(p_despues, p_antes);
    assert_eq!(p_despues.len(), 2, "«viaje.jpg» y «foto.jpg»");
    assert_eq!(
        seq(&interna),
        s_antes,
        "la lectura completa del arranque no cambia nada"
    );
    cuadra_con_el_disco(&raiz, &interna);
    let c = n.comprobar_registro(Some(&e.id)).unwrap();
    assert!(c[0].resultado.correcta, "{:?}", c[0].resultado);
    r.ok(&format!(
        "2 elementos en la papelera, revisión {s_antes} sin cambios; el registro ({} entradas) es correcto",
        c[0].resultado.entradas
    ));

    r.fin();
}
