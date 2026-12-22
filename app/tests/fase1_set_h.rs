//! Batería de integración del set H de la fase 1 (`D-74`): cambios hechos fuera de la app.
//! «Ahorrar espacio» (HU-1.19, `D-80`), archivos grandes con su aviso y su umbral (HU-1.20) y
//! lo cambiado con la app cerrada, con el diario USN y la lectura completa (HU-1.21), por los
//! mismos comandos que usa la ventana (`atmosphere_app::nucleo`).
//!
//! **Sin atajos:** la app vigila las carpetas de verdad y los cambios los hace este test como
//! los haría otro programa, con tiempos de verdad. Lo único a escala es la ventana de
//! «Ahorrar espacio»: 2 minutos en vez de 10 (decisión del usuario, 2026-12-16), guardando
//! cada 10 s durante 12 minutos; la hora entera con 10 minutos la comprueban los tests de
//! `app::nucleo::ritmo` con un reloj simulado. El diario USN es el del disco: si no está
//! activado (o fuera de Windows), esas comprobaciones salen como SALTADO y no cuentan; la
//! lectura completa se comprueba igual. Lo que se espera se calcula aparte y se compara con
//! el disco, el almacén y `space.sqlite`.
//!
//! Si el equipo no puede guardar la identidad, se salta y lo dice. Al terminar se borra todo,
//! también si el test falla. Tarda unos 20 minutos y necesita unos 2 GB libres.
//!
//! ```text
//! .\pruebas -Completas 1h
//! cargo test --release -p atmosphere-app --test fase1_set_h -- --ignored --nocapture --test-threads=1
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use atmosphere_app::nucleo::{CambioAjustes, InfoArranque, InfoEspacio, Nucleo};
use atmosphere_core::almacen::Almacen;
use atmosphere_core::cola::{Ajuste, Cola};
use atmosphere_core::db::rusqlite::params;
use atmosphere_core::espacio::{self, Lector};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_core::registro;
use atmosphere_platform::{carpetas, usn};

const MB: usize = 1024 * 1024;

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

fn nombre_clave() -> String {
    format!("Atmosphere-test-set-h-{}", std::process::id())
}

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

fn info(n: &Nucleo, id: &str) -> InfoEspacio {
    n.espacios().into_iter().find(|e| e.id == id).unwrap()
}

fn identidad(n: &Nucleo) -> Result<String, String> {
    match n.crear_identidad("Equipo de prueba · set H") {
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

fn ahora_ms() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}

/// Versiones de un archivo: número, fecha (ms), almacenamiento.
fn versiones(interna: &Path, nombre: &str) -> Vec<(i64, i64, String)> {
    let l = Lector::abrir(interna).unwrap();
    let mut st = l
        .conexion()
        .prepare(
            "SELECT v.version_no, v.created_at, v.storage FROM versions v
               JOIN entries e ON e.file_id = v.file_id
              WHERE e.name = ?1 AND e.deleted = 0 ORDER BY v.version_no",
        )
        .unwrap();
    st.query_map(params![nombre], |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn esperar_versiones(interna: &Path, nombre: &str, cuantas: usize, limite: Duration) -> Duration {
    esperar(limite, &format!("{cuantas} versiones de {nombre}"), || {
        (versiones(interna, nombre).len() >= cuantas).then_some(())
    })
    .1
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

/// Entradas del registro de una acción, en orden.
fn registro_de(interna: &Path, accion: &str) -> Vec<String> {
    let l = Lector::abrir(interna).unwrap();
    let mut st = l
        .conexion()
        .prepare("SELECT target FROM log WHERE action = ?1 ORDER BY id")
        .unwrap();
    st.query_map(params![accion], |f| f.get::<_, String>(0))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

fn escribir(ruta: &Path, datos: &[u8]) {
    std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    std::fs::write(ruta, datos).unwrap();
}

/// Escribe encima del mismo archivo, sin temporal (como el Bloc de notas o un lector de PDF).
fn escribir_encima(ruta: &Path, datos: &[u8]) {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(ruta)
        .unwrap();
    f.write_all(datos).unwrap();
}

/// Un texto de `n` bytes; `marca` cambia sus líneas.
fn texto(n: usize, marca: &str) -> Vec<u8> {
    let mut v = Vec::with_capacity(n + 128);
    let mut i = 0u64;
    while v.len() < n {
        v.extend_from_slice(
            format!("{marca};{i:09};una fila de un registro exportado con varios campos\n")
                .as_bytes(),
        );
        i += 1;
    }
    v.truncate(n);
    v
}

/// Un documento (cabecera ZIP) de `n` bytes.
fn documento(n: usize, semilla: u8) -> Vec<u8> {
    let mut v = b"PK\x03\x04".to_vec();
    v.extend((0..n - 4).map(|i| (i as u8).wrapping_mul(29).wrapping_add(semilla)));
    v
}

fn segundos(d: Duration) -> String {
    format!("{:.1} s", d.as_secs_f64())
}

fn mb(b: u64) -> String {
    format!("{:.2} MB", b as f64 / 1_048_576.0)
}

/// Estado de un archivo en la lista (V-01-E14), como lo ve la ventana; vacío si no está.
/// Si `nombre` está en la papelera, borrado fuera de Atmosphere (set K, `D-85`: lo que
/// desaparece del disco ya no se queda «No está en el disco»).
fn en_papelera_fuera(n: &Nucleo, espacio: &str, nombre: &str) -> bool {
    n.papelera(espacio)
        .unwrap()
        .filas
        .iter()
        .any(|f| f.nombre == nombre && f.por == "fuera de Atmosphere")
}

fn estado_en_lista(n: &Nucleo, espacio: &str, carpeta: &str, nombre: &str) -> Option<String> {
    n.listar(espacio, carpeta, "nombre", false, 0, 1_000)
        .unwrap()
        .filas
        .into_iter()
        .find(|f| f.nombre == nombre)
        .map(|f| f.estado.to_string())
}

/// Lo que ocupa de verdad el historial en el disco: los paquetes y los archivos de `whole\`
/// que no comparten su contenido con un archivo de la carpeta (un solo nombre).
fn historial_en_disco(interna: &Path) -> u64 {
    let mut total = 0;
    for e in std::fs::read_dir(interna.join("packs")).unwrap() {
        total += e.unwrap().metadata().unwrap().len();
    }
    for e in std::fs::read_dir(interna.join("whole")).unwrap() {
        let p = e.unwrap().path();
        if carpetas::identidad_de_archivo(&p).unwrap().enlaces <= 1 {
            total += std::fs::metadata(&p).unwrap().len();
        }
    }
    total
}

fn rutas_grandes(i: &InfoEspacio) -> Vec<String> {
    i.grandes.iter().map(|g| g.ruta.clone()).collect()
}

/// Espera a que la app haya mirado lo cambiado con la app cerrada (el diario y la lectura
/// completa del arranque).
fn esperar_arranque(n: &Nucleo, id: &str, limite: Duration) -> InfoArranque {
    esperar(limite, "lectura completa del arranque", || {
        info(n, id)
            .vigilancia
            .arranque
            .filter(|a| a.ms_lectura.is_some())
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

/// Si el disco de la carpeta tiene el diario USN y se puede leer sin administrador.
fn hay_diario(raiz: &Path) -> Result<(), String> {
    usn::consultar(raiz).map(|_| ()).map_err(|e| e.to_string())
}

fn saltado(r: &mut Relato, que: &str) {
    println!("     ▲ SALTADO: {que}");
    r.saltados += 1;
}
/// El contenido de la versión `numero`, leído del almacén.
fn contenido(interna: &Path, nombre: &str, numero: i64) -> Vec<u8> {
    let id: [u8; 16] = espacio::id_de_hex(&file_id(interna, nombre)).unwrap();
    let v = Lector::abrir(interna)
        .unwrap()
        .versiones(&id)
        .unwrap()
        .into_iter()
        .find(|v| v.numero == numero)
        .unwrap();
    Almacen::para_leer(interna)
        .unwrap()
        .contenido(&v.huella.unwrap(), &v.guardado)
        .unwrap()
}

// ── La batería ──────────────────────────────────────────────────────────────────────────

/// HU-1.19, HU-1.20 y HU-1.21 juntas.
#[test]
#[ignore = "batería del set H de la fase 1 (D-74): .\\pruebas -Completas 1h"]
#[allow(clippy::too_many_lines)]
fn fase1_set_h_cambios_hechos_fuera_de_la_app() {
    let mut r = Relato::empezar(
        "Set H",
        "Set H de la fase 1 · cambios hechos fuera de la app (HU-1.19, HU-1.20, HU-1.21)",
    );
    let dir = CarpetaDePrueba::nueva("fase1-set-h").unwrap();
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
    match identidad(&n) {
        Ok(i) => r.dato("identidad", i),
        Err(e) => {
            println!();
            println!("     ▲▲▲ SALTADO ▲▲▲ este equipo no puede guardar la identidad: {e}");
            println!("     Esta batería NO cuenta como pasada en este equipo.");
            return;
        }
    }

    // 2 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Crear una carpeta compartida con un texto de 60 MB, un documento de 60 MB y archivos pequeños");
    let registro0 = texto(60 * MB, "a");
    let plano0 = documento(60 * MB, 1);
    escribir(&raiz.join("datos/registro.csv"), &registro0);
    escribir(&raiz.join("planos/plano.docx"), &plano0);
    escribir(&raiz.join("nota.txt"), b"nota 0\n");
    escribir(
        &raiz.join("borrar.txt"),
        b"para borrar con la app cerrada\n",
    );
    escribir(&raiz.join("autoguardado.txt"), b"guardado inicial\n");
    escribir(&raiz.join("nunca.txt"), b"nunca 0\n");
    assert!(n.comprobar_carpeta(&raiz).unwrap().se_puede);
    let e = n.crear_carpeta_compartida_con("Proyectos", &[]).unwrap();
    let interna = espacio::carpeta_interna(&vol.raiz, &espacio::id_de_hex(&e.id).unwrap());
    internas.lock().unwrap().push(interna.clone());
    let fin = esperar_listo(&n, &e.id, Duration::from_secs(300));
    r.ok(&format!("leída y preparada: {} archivos", fin.archivos));
    let aj = n.ajustes_carpeta(&e.id).unwrap();
    assert!(
        !aj.ahorrar_espacio,
        "«Ahorrar espacio» apagado por defecto (D-80)"
    );
    assert_eq!(
        (
            aj.ventana_min,
            aj.umbral_mb,
            aj.por_encima,
            aj.avisar_grandes
        ),
        (10, 50, 2, true)
    );
    r.ok("ajustes: «Ahorrar espacio» apagado (ventana de 10 min), umbral 50 MB, 2 archivos por encima, avisos encendidos");
    let (i, t) = esperar(
        Duration::from_secs(10),
        "A-02 con los dos archivos grandes",
        || {
            let i = info(&n, &e.id);
            (!i.grandes.is_empty()).then_some(i)
        },
    );
    assert_eq!(
        rutas_grandes(&i),
        ["datos/registro.csv", "planos/plano.docx"]
    );
    assert_eq!(
        i.grandes.iter().map(|g| g.tipo).collect::<Vec<_>>(),
        ["Texto", "Documento"]
    );
    r.ok(&format!(
        "A-02 pendiente con los dos (texto y documento), {} después de terminar",
        segundos(t)
    ));
    assert_eq!(versiones(&interna, "registro.csv")[0].2, "none");
    assert_eq!(versiones(&interna, "plano.docx")[0].2, "whole");
    let h0 = historial_en_disco(&interna);
    assert!(h0 < MB as u64, "historial: {}", mb(h0));
    r.ok(&format!(
        "sin copia previa: el texto no se guarda (none) y el documento es un enlace al archivo (whole); historial en disco {}",
        mb(h0)
    ));

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("A-02 una vez por archivo: «Entendido», reiniciar, uno nuevo y «No volver a avisar»");
    let ids: Vec<String> = i.grandes.iter().map(|g| g.id.clone()).collect();
    n.grandes_vistos(&e.id, &ids, false).unwrap();
    assert!(info(&n, &e.id).grandes.is_empty());
    drop(n);
    n = Nucleo::arrancar_en(&datos, &clave);
    esperar_listo(&n, &e.id, Duration::from_secs(60));
    esperar_arranque(&n, &e.id, Duration::from_secs(60));
    assert!(info(&n, &e.id).grandes.is_empty());
    r.ok("tras «Entendido» y reiniciar la app, no vuelve a avisar de esos dos");
    escribir(&raiz.join("exportes/nuevo.csv"), &texto(55 * MB, "n"));
    let (i, t) = esperar(Duration::from_secs(180), "A-02 del archivo nuevo", || {
        let i = info(&n, &e.id);
        (!i.grandes.is_empty()).then_some(i)
    });
    assert_eq!(rutas_grandes(&i), ["exportes/nuevo.csv"]);
    r.ok(&format!(
        "un texto de 55 MB que aparece en la carpeta: A-02 solo con él, {}",
        segundos(t)
    ));
    n.grandes_vistos(&e.id, &[i.grandes[0].id.clone()], true)
        .unwrap();
    assert!(!n.ajustes_carpeta(&e.id).unwrap().avisar_grandes);
    escribir(&raiz.join("exportes/otro.csv"), &texto(52 * MB, "o"));
    esperar(Duration::from_secs(180), "otro.csv preparado", || {
        n.grandes(&e.id)
            .unwrap()
            .iter()
            .any(|g| g.ruta == "exportes/otro.csv")
            .then_some(())
    });
    assert!(info(&n, &e.id).grandes.is_empty());
    r.ok("con «No volver a avisar», otro de 52 MB no avisa (pero está en «Ver los archivos grandes»)");
    n.cambiar_ajustes_carpeta(
        &e.id,
        CambioAjustes {
            avisar_grandes: Some(true),
            ..CambioAjustes::default()
        },
    )
    .unwrap();
    let i = info(&n, &e.id);
    assert_eq!(rutas_grandes(&i), ["exportes/otro.csv"]);
    n.grandes_vistos(&e.id, &[i.grandes[0].id.clone()], false)
        .unwrap();
    r.ok("al volver a encender los avisos, sale solo el que no se avisó");

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.20: cambiar los archivos grandes desde fuera de la app");
    let purgar_antes = registro_de(&interna, "purgar").len();
    escribir(&raiz.join("datos/registro.csv"), &texto(60 * MB, "b"));
    escribir_encima(&raiz.join("planos/plano.docx"), &documento(60 * MB, 2));
    escribir(&raiz.join("nota.txt"), b"nota 1\n");
    esperar_versiones(&interna, "registro.csv", 2, Duration::from_secs(60));
    esperar_versiones(&interna, "plano.docx", 2, Duration::from_secs(60));
    esperar_versiones(&interna, "nota.txt", 2, Duration::from_secs(30));
    let st = |nombre: &str| -> Vec<String> {
        versiones(&interna, nombre)
            .into_iter()
            .map(|v| v.2)
            .collect()
    };
    assert_eq!(st("registro.csv"), ["none", "none"]);
    assert_eq!(st("plano.docx"), ["none", "whole"]);
    assert_eq!(st("nota.txt"), ["chunks", "chunks"]);
    let purgar = registro_de(&interna, "purgar");
    assert_eq!(
        purgar[purgar_antes..],
        [
            "datos/registro.csv (v1, sobrescrita)".to_string(),
            "planos/plano.docx (v1, sobrescrita)".to_string()
        ],
        "{purgar:?}"
    );
    let h = n
        .historial(&e.id, &file_id(&interna, "registro.csv"))
        .unwrap();
    assert!(
        h.eventos.iter().any(|x| x.texto
            == "Contenido de la v1 no conservado: se cambió fuera de Atmosphere sin copia previa"),
        "{:?}",
        h.eventos
    );
    assert_eq!(
        (h.versiones[1].conservada, h.versiones[1].perdida),
        (false, Some("sobrescrita"))
    );
    r.ok("v2 de cada uno; la v1 queda «no conservada» y el registro lo dice («se cambió fuera de Atmosphere sin copia previa»); la nota, con copia, no");
    let h1 = historial_en_disco(&interna);
    assert!(h1 < MB as u64, "historial: {}", mb(h1));
    r.ok(&format!(
        "el historial no crece con los archivos grandes: {} en disco",
        mb(h1)
    ));

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.20: bajar el umbral a 20 MB vale para lo nuevo, y avisa");
    let medio0 = texto(30 * MB, "m");
    escribir(&raiz.join("datos/medio.csv"), &medio0);
    esperar(Duration::from_secs(180), "medio.csv preparado", || {
        (versiones(&interna, "medio.csv")
            .first()
            .is_some_and(|v| v.2 == "chunks"))
        .then_some(())
    });
    r.ok("un texto de 30 MB con el umbral en 50: con copia previa (chunks)");
    let aj = n
        .cambiar_ajustes_carpeta(
            &e.id,
            CambioAjustes {
                umbral_mb: Some(20),
                ..CambioAjustes::default()
            },
        )
        .unwrap();
    assert_eq!((aj.umbral_mb, aj.por_encima), (20, 5));
    assert!(n
        .cambiar_ajustes_carpeta(
            &e.id,
            CambioAjustes {
                umbral_mb: Some(0),
                ..CambioAjustes::default()
            },
        )
        .is_err());
    let i = info(&n, &e.id);
    assert_eq!(rutas_grandes(&i), ["datos/medio.csv"]);
    r.ok("umbral 20 MB: 5 archivos por encima y A-02 solo con el que pasa a estarlo (0 MB no se admite)");
    escribir(&raiz.join("datos/nuevo30.csv"), &texto(30 * MB, "p"));
    escribir(&raiz.join("datos/medio.csv"), &texto(30 * MB, "q"));
    esperar_versiones(&interna, "medio.csv", 2, Duration::from_secs(60));
    esperar(Duration::from_secs(180), "nuevo30.csv preparado", || {
        (versiones(&interna, "nuevo30.csv")
            .first()
            .is_some_and(|v| v.2 == "none"))
        .then_some(())
    });
    assert_eq!(st("medio.csv"), ["chunks", "none"]);
    assert_eq!(contenido(&interna, "medio.csv", 1), medio0);
    assert_eq!(registro_de(&interna, "purgar").len(), purgar_antes + 2);
    r.ok("el nuevo de 30 MB, sin copia; medio.csv cambiado: v2 sin copia y la v1 (de antes) se sigue pudiendo abrir");
    let i = info(&n, &e.id);
    let ids: Vec<String> = i.grandes.iter().map(|g| g.id.clone()).collect();
    n.grandes_vistos(&e.id, &ids, false).unwrap();
    n.cambiar_ajustes_carpeta(
        &e.id,
        CambioAjustes {
            umbral_mb: Some(50),
            ..CambioAjustes::default()
        },
    )
    .unwrap();
    assert!(info(&n, &e.id).grandes.is_empty());
    r.ok("umbral de vuelta a 50 MB");

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.19, «Ahorrar espacio» apagado: tres guardados separados, tres versiones");
    let antes = versiones(&interna, "autoguardado.txt").len();
    for k in 1..=3 {
        let t = Instant::now();
        escribir(
            &raiz.join("autoguardado.txt"),
            format!("guardado suelto {k}\n").as_bytes(),
        );
        let d = esperar_versiones(
            &interna,
            "autoguardado.txt",
            antes + k,
            Duration::from_secs(15),
        );
        r.dato(
            &format!("guardado {k}"),
            format!("versión en {}", segundos(d)),
        );
        let resto = Duration::from_secs(10).saturating_sub(t.elapsed());
        std::thread::sleep(resto);
    }
    r.ok("cada guardado, su versión en segundos");

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.19, «Ahorrar espacio» encendido (ventana de 2 min): un programa guarda cada 10 s durante 12 min");
    let aj = n
        .cambiar_ajustes_carpeta(
            &e.id,
            CambioAjustes {
                ahorrar_espacio: Some(true),
                ventana_s: Some(120),
                ..CambioAjustes::default()
            },
        )
        .unwrap();
    assert!(aj.ahorrar_espacio);
    assert_eq!(aj.ventana_min, 2);
    n.cambiar_reglas_con_rafagas(&e.id, &[("nunca.txt".into(), "versionar".into(), Some(0))])
        .unwrap();
    std::thread::sleep(Duration::from_secs(3)); // la vigilancia relee los ajustes cada 2 s
    let base_auto = versiones(&interna, "autoguardado.txt").len();
    let base_nunca = versiones(&interna, "nunca.txt").len();
    let mut guardados: Vec<(i64, Vec<u8>)> = Vec::new();
    let mut nunca: Vec<i64> = Vec::new();
    let inicio = Instant::now();
    for k in 0..72u32 {
        let objetivo = Duration::from_secs(10 * u64::from(k));
        std::thread::sleep(objetivo.saturating_sub(inicio.elapsed()));
        let c = format!("autoguardado {k}\n{}", "texto\n".repeat(k as usize)).into_bytes();
        escribir(&raiz.join("autoguardado.txt"), &c);
        guardados.push((ahora_ms(), c));
        if k % 15 == 5 {
            escribir(&raiz.join("nunca.txt"), format!("nunca {k}\n").as_bytes());
            nunca.push(ahora_ms());
        }
        if k % 12 == 11 {
            r.dato(
                "minuto",
                format!(
                    "{} · guardados {} · versiones nuevas {}",
                    (k + 1) / 6,
                    k + 1,
                    versiones(&interna, "autoguardado.txt").len() - base_auto
                ),
            );
        }
    }
    // La última ventana se cierra como mucho 2 min después del último guardado.
    std::thread::sleep(Duration::from_secs(130));
    esperar_quieta(&n, &e.id);
    let nuevas: Vec<(i64, i64, String)> = versiones(&interna, "autoguardado.txt")
        .into_iter()
        .skip(base_auto)
        .collect();
    r.dato("versiones en 12 min", nuevas.len());
    assert!(
        (5..=6).contains(&nuevas.len()),
        "como mucho 6 en 12 minutos con ventana de 2: {nuevas:?}"
    );
    let primera = guardados[0].0;
    // La ventana empieza cuando la app ve el primer cambio, nunca antes de hacerlo.
    assert!(
        nuevas[0].1 - primera >= 119_500,
        "la primera espera a que se cierre la ventana: {} ms",
        nuevas[0].1 - primera
    );
    for w in nuevas.windows(2) {
        assert!(w[1].1 - w[0].1 >= 119_500, "una por ventana: {nuevas:?}");
    }
    for (no, fecha, _) in &nuevas {
        let esperado = &guardados.iter().rev().find(|(t, _)| t < fecha).unwrap().1;
        assert_eq!(
            &contenido(&interna, "autoguardado.txt", *no),
            esperado,
            "la v{no} es lo último guardado antes de ella"
        );
    }
    assert_eq!(
        contenido(&interna, "autoguardado.txt", nuevas.last().unwrap().0),
        guardados.last().unwrap().1
    );
    r.ok(&format!(
        "{} versiones de 72 guardados, la primera a los {} del primer guardado, cada una lo último de su ventana; la última, el último guardado",
        nuevas.len(),
        segundos(Duration::from_millis(
            u64::try_from(nuevas[0].1 - primera).unwrap()
        ))
    ));
    let vn: Vec<(i64, i64, String)> = versiones(&interna, "nunca.txt")
        .into_iter()
        .skip(base_nunca)
        .collect();
    assert_eq!(
        vn.len(),
        nunca.len(),
        "«nunca agrupar»: cada guardado: {vn:?}"
    );
    for (v, t) in vn.iter().zip(&nunca) {
        assert!(v.1 - t < 10_000, "nunca.txt, versión a los {} ms", v.1 - t);
    }
    r.ok(&format!(
        "nunca.txt (regla «nunca agrupar»): sus {} guardados, {} versiones en segundos",
        nunca.len(),
        vn.len()
    ));
    let total = versiones(&interna, "autoguardado.txt").len();
    let rv = n
        .restaurar(&e.id, &file_id(&interna, "autoguardado.txt"), 1)
        .unwrap();
    assert_eq!(rv.estado, "hecha");
    assert_eq!(versiones(&interna, "autoguardado.txt").len(), total + 1);
    r.ok("restaurar desde la app con «Ahorrar espacio» encendido: versión al momento");
    n.cambiar_ajustes_carpeta(
        &e.id,
        CambioAjustes {
            ahorrar_espacio: Some(false),
            ..CambioAjustes::default()
        },
    )
    .unwrap();

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.21: con la app cerrada, modificar un texto, crear uno y borrar otro");
    let diario = hay_diario(&raiz);
    match &diario {
        Ok(()) => r.dato(
            "diario USN",
            "activado en este disco; se lee sin administrador",
        ),
        Err(e) => r.dato("diario USN", format!("no disponible ({e})")),
    }
    esperar_quieta(&n, &e.id);
    if diario.is_ok() {
        let (_, t) = esperar(Duration::from_secs(90), "marca del diario guardada", || {
            (info(&n, &e.id).vigilancia.marcas_usn > 0).then_some(())
        });
        r.ok(&format!(
            "con la app abierta, la marca del diario se guarda sola ({})",
            segundos(t)
        ));
    }
    drop(n);
    let marca = Lector::abrir(&interna).unwrap().marca_usn().unwrap();
    if diario.is_ok() {
        assert!(marca.is_some(), "al cerrar queda la marca");
        r.ok("al cerrar la app queda la marca del diario");
    }
    let nota_antes = std::fs::read(raiz.join("nota.txt")).unwrap();
    let v_nota = versiones(&interna, "nota.txt").len();
    std::thread::sleep(Duration::from_secs(2));
    escribir(
        &raiz.join("nota.txt"),
        b"nota cambiada con la app cerrada\n",
    );
    escribir(&raiz.join("nueva.txt"), b"creada con la app cerrada\n");
    std::fs::remove_file(raiz.join("borrar.txt")).unwrap();
    r.ok("cambios hechos con la app cerrada");
    n = Nucleo::arrancar_en(&datos, &clave);
    let t0 = Instant::now();
    let (_, t) = esperar(
        Duration::from_secs(60),
        "los tres cambios en la lista",
        || {
            (versiones(&interna, "nota.txt").len() == v_nota + 1
                && estado_en_lista(&n, &e.id, "", "nueva.txt").is_some()
                && estado_en_lista(&n, &e.id, "", "borrar.txt").is_none()
                && en_papelera_fuera(&n, &e.id, "borrar.txt"))
            .then_some(())
        },
    );
    let _ = t0;
    r.ok(&format!(
        "al abrir: nota.txt con una versión más, nueva.txt en la lista y borrar.txt en la papelera («fuera de Atmosphere»), en {}",
        segundos(t)
    ));
    let a = esperar_arranque(&n, &e.id, Duration::from_secs(60));
    r.dato("cómo", &a.texto);
    let tres = ["borrar.txt", "nota.txt", "nueva.txt"];
    if diario.is_ok() {
        assert_eq!(a.via, "diario", "{a:?}");
        for x in tres {
            assert!(a.por_diario.iter().any(|p| p == x), "{x}: {a:?}");
        }
        assert_eq!(a.solo_lectura.as_deref(), Some(&[][..]), "{a:?}");
        r.ok(&format!(
            "recogidos con el diario USN en {} ms; la lectura completa ({} ms) no encontró nada más",
            a.ms_diario,
            a.ms_lectura.unwrap()
        ));
    } else {
        saltado(&mut r, "el diario USN (este disco no lo tiene o no es Windows); se comprueba la lectura completa");
        let solo = a.solo_lectura.clone().unwrap();
        for x in tres {
            assert!(solo.iter().any(|p| p == x), "{x}: {a:?}");
        }
        r.ok(&format!(
            "recogidos con la lectura completa ({} ms)",
            a.ms_lectura.unwrap()
        ));
    }
    let h = n.historial(&e.id, &file_id(&interna, "nota.txt")).unwrap();
    assert!(h.versiones[1].conservada);
    assert_eq!(
        contenido(&interna, "nota.txt", h.versiones[1].numero),
        nota_antes
    );
    r.ok("la versión anterior de nota.txt se puede abrir y es la de antes de cerrar");

    // 9 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.21: si el diario no sirve (se volvió a crear), lectura completa");
    esperar_quieta(&n, &e.id);
    drop(n);
    if diario.is_ok() {
        let equipo: [u8; 32] = Lector::abrir(&interna)
            .unwrap()
            .conexion()
            .query_row(
                "SELECT device_id FROM devices WHERE device_no = 1",
                [],
                |f| f.get::<_, Vec<u8>>(0),
            )
            .unwrap()
            .try_into()
            .unwrap();
        let (d, u) = Lector::abrir(&interna)
            .unwrap()
            .marca_usn()
            .unwrap()
            .unwrap();
        let cola = Cola::abrir(&interna, equipo).unwrap();
        cola.ajustar(Ajuste::MarcaUsn {
            diario: d ^ 0x5A5A,
            usn: u,
        })
        .unwrap();
        drop(cola);
        r.ok("marca con otro identificador de diario (como si se hubiera vuelto a crear)");
    }
    let v_nota = versiones(&interna, "nota.txt").len();
    std::thread::sleep(Duration::from_secs(2));
    escribir(
        &raiz.join("nota.txt"),
        b"nota cambiada otra vez con la app cerrada\n",
    );
    escribir(
        &raiz.join("nueva2.txt"),
        b"otra creada con la app cerrada\n",
    );
    std::fs::remove_file(raiz.join("nueva.txt")).unwrap();
    n = Nucleo::arrancar_en(&datos, &clave);
    let (_, t) = esperar(
        Duration::from_secs(60),
        "los tres cambios en la lista",
        || {
            (versiones(&interna, "nota.txt").len() == v_nota + 1
                && estado_en_lista(&n, &e.id, "", "nueva2.txt").is_some()
                && estado_en_lista(&n, &e.id, "", "nueva.txt").is_none()
                && en_papelera_fuera(&n, &e.id, "nueva.txt"))
            .then_some(())
        },
    );
    let a = esperar_arranque(&n, &e.id, Duration::from_secs(60));
    r.dato("cómo", &a.texto);
    if diario.is_ok() {
        assert_eq!(a.via, "diario_distinto", "{a:?}");
    } else {
        assert_ne!(a.via, "diario", "{a:?}");
    }
    assert!(a.por_diario.is_empty());
    let solo = a.solo_lectura.clone().unwrap();
    for x in ["nota.txt", "nueva.txt", "nueva2.txt"] {
        assert!(solo.iter().any(|p| p == x), "{x}: {a:?}");
    }
    r.ok(&format!(
        "la lectura completa los recoge: los tres en la lista en {}",
        segundos(t)
    ));

    // 10 ────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.21: con 100 000 archivos sin cambios, la comprobación al arrancar");
    let raiz2 = dir.ruta().join("Masivo");
    let t = Instant::now();
    for c in 0..100 {
        let sub = raiz2.join(format!("carpeta-{c:03}"));
        std::fs::create_dir_all(&sub).unwrap();
        for f in 0..1000 {
            std::fs::write(
                sub.join(format!("archivo-{f:04}.txt")),
                format!("{c} {f}\n"),
            )
            .unwrap();
        }
    }
    r.dato("100 000 archivos escritos en", segundos(t.elapsed()));
    assert!(n.comprobar_carpeta(&raiz2).unwrap().se_puede);
    let e2 = n.crear_carpeta_compartida_con("Masivo", &[]).unwrap();
    let interna2 = espacio::carpeta_interna(&vol.raiz, &espacio::id_de_hex(&e2.id).unwrap());
    internas.lock().unwrap().push(interna2.clone());
    let t = Instant::now();
    let fin = esperar_listo(&n, &e2.id, Duration::from_secs(1200));
    assert_eq!(fin.archivos, 100_000);
    r.ok(&format!("leída y preparada en {}", segundos(t.elapsed())));
    esperar_quieta(&n, &e2.id);
    esperar_quieta(&n, &e.id);
    drop(n);
    n = Nucleo::arrancar_en(&datos, &clave);
    let a = esperar_arranque(&n, &e2.id, Duration::from_secs(120));
    let ms = a.ms_lectura.unwrap();
    r.dato("lectura completa al arrancar", format!("{ms} ms"));
    assert!(ms < 10_000, "más de 10 s: {ms} ms");
    assert_eq!(a.solo_lectura.as_deref(), Some(&[][..]), "{a:?}");
    assert!(a.por_diario.is_empty(), "{a:?}");
    if diario.is_ok() {
        assert_eq!(a.via, "diario");
    }
    r.ok(&format!(
        "{ms} ms (menos de 10 s) y sin nada que recoger ({})",
        a.texto
    ));

    // 11 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Registros y estado final");
    esperar_quieta(&n, &e.id);
    for (i, nombre) in [(&interna, "Proyectos"), (&interna2, "Masivo")] {
        r.dato("carpeta", nombre);
        comprobar_registro(&r, &Lector::abrir(i).unwrap());
    }
    assert!(info(&n, &e.id).grandes.is_empty());
    assert!(info(&n, &e2.id).grandes.is_empty());
    let pend: i64 = Lector::abrir(&interna)
        .unwrap()
        .conexion()
        .query_row("SELECT count(*) FROM intents", [], |f| f.get(0))
        .unwrap();
    assert_eq!(pend, 0);
    r.ok("sin avisos pendientes ni intenciones a medias");
    drop(n);

    r.fin();
}

/// El identificador (hexadecimal) de un archivo por su nombre.
fn file_id(interna: &Path, nombre: &str) -> String {
    let id: Vec<u8> = Lector::abrir(interna)
        .unwrap()
        .conexion()
        .query_row(
            "SELECT file_id FROM entries WHERE name = ?1 AND deleted = 0",
            params![nombre],
            |f| f.get(0),
        )
        .unwrap();
    espacio::hex_id(&id.try_into().unwrap())
}
