//! Batería de integración del set G de la fase 1 (`D-74`): restaurar una versión anterior
//! (HU-1.17), lo que ocupa el historial (HU-1.18) y los archivos en uso o que no dejan de
//! cambiar (HU-1.25), con las ráfagas de guardados (`D-80`), por los mismos comandos que usa
//! la ventana (`atmosphere_app::nucleo`).
//!
//! **Sin atajos:** la app vigila la carpeta de verdad y los cambios se hacen como los haría
//! otro programa; los tiempos son los de verdad (un minuto por ráfaga, cinco para «cambia sin
//! parar»). En Windows, un archivo abierto sin dejar borrarlo (como hace Word) da «en uso» y
//! la restauración espera, también tras cerrar y abrir la app. Para morir a mitad de una
//! restauración, un proceso hijo (este mismo ejecutable) la hace con el núcleo y muere de
//! verdad en el punto pedido (`core::fallos`); al abrir la app se recupera (`D-69`). Lo que se
//! espera se calcula aparte y se compara con el disco, el almacén y `space.sqlite`.
//!
//! Si el equipo no puede guardar la identidad, se salta y lo dice. Al terminar se borra todo,
//! también si el test falla. Tarda unos 9 minutos.
//!
//! ```text
//! .\pruebas -Completas 1g
//! cargo test --release -p atmosphere-app --test fase1_set_g -- --ignored --nocapture --test-threads=1
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atmosphere_app::nucleo::{InfoEspacio, Nucleo};
use atmosphere_core::almacen::Almacen;
use atmosphere_core::db::rusqlite::params;
use atmosphere_core::espacio::{self, Lector};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_core::registro;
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
    format!("Atmosphere-test-set-g-{}", std::process::id())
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
    match n.crear_identidad("Equipo de prueba · set G") {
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

/// Versiones de un archivo (por su ruta en la raíz o en una subcarpeta): número, huella,
/// guardado y origen.
fn versiones(interna: &Path, nombre: &str) -> Vec<(i64, Option<Vec<u8>>, String, String)> {
    let l = Lector::abrir(interna).unwrap();
    let mut st = l
        .conexion()
        .prepare(
            "SELECT v.version_no, v.content_hash, v.storage, v.origin FROM versions v
               JOIN entries e ON e.file_id = v.file_id
              WHERE e.name = ?1 AND e.deleted = 0 ORDER BY v.version_no",
        )
        .unwrap();
    st.query_map(params![nombre], |f| {
        Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?))
    })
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

fn escribir(ruta: &Path, datos: &[u8]) {
    std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    std::fs::write(ruta, datos).unwrap();
}

/// Guarda como Word: archivo nuevo al lado y renombrado encima (el enlace de `whole\` se
/// queda con el contenido anterior).
fn guardar_como_word(ruta: &Path, datos: &[u8]) {
    let tmp = ruta.with_file_name("~WRL0001.tmp");
    std::fs::write(&tmp, datos).unwrap();
    std::fs::rename(&tmp, ruta).unwrap();
}

fn segundos(d: Duration) -> String {
    format!("{:.1} s", d.as_secs_f64())
}

/// Estado de un archivo en la lista (V-01-E14), como lo ve la ventana.
fn estado_en_lista(n: &Nucleo, espacio: &str, carpeta: &str, nombre: &str) -> String {
    n.listar(espacio, carpeta, "nombre", false, 0, 1_000)
        .unwrap()
        .filas
        .into_iter()
        .find(|f| f.nombre == nombre)
        .map(|f| f.estado.to_string())
        .unwrap_or_default()
}

/// Las versiones de un archivo como las ve la ventana (V-03.a).
fn historial(
    n: &Nucleo,
    espacio: &str,
    interna: &Path,
    nombre: &str,
) -> atmosphere_app::nucleo::HistorialVista {
    n.historial(espacio, &file_id(interna, nombre)).unwrap()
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

fn mb(b: u64) -> String {
    format!("{:.2} MB", b as f64 / 1_048_576.0)
}

/// Un texto de unos 40 MB con la línea `i` marcada en la vuelta `k`.
fn grande(k: usize) -> Vec<u8> {
    let mut s = String::with_capacity(41 << 20);
    for i in 0..600_000usize {
        if k > 0 && i % 30_000 == k {
            s.push_str(&format!(
                "linea {i:07} CAMBIADA en la vuelta {k}, con texto distinto\n"
            ));
        } else {
            s.push_str(&format!(
                "linea {i:07} de un texto grande que casi no cambia entre vers.\n"
            ));
        }
    }
    s.into_bytes()
}

/// Pide al núcleo restaurar y comprueba que se hace.
fn restaurar_hecha(n: &Nucleo, espacio: &str, interna: &Path, nombre: &str, version: i64) -> i64 {
    let r = n
        .restaurar(espacio, &file_id(interna, nombre), version)
        .unwrap();
    assert_eq!(r.estado, "hecha", "{nombre} v{version}: {r:?}");
    r.version.unwrap()
}

// ── La batería ──────────────────────────────────────────────────────────────────────────

/// HU-1.17, HU-1.18 y HU-1.25 juntas, con las ráfagas (`D-80`).
#[test]
#[ignore = "batería del set G de la fase 1 (D-74): .\\pruebas -Completas 1g"]
#[allow(clippy::too_many_lines)]
fn fase1_set_g_restaurar_y_lo_que_ocupa() {
    let mut r = Relato::empezar(
        "Set G",
        "Set G de la fase 1 · restaurar y lo que ocupa el historial (HU-1.17, HU-1.18, HU-1.25)",
    );
    let dir = CarpetaDePrueba::nueva("fase1-set-g").unwrap();
    let datos = dir.ruta().join("datos");
    let raiz = dir.ruta().join("Documentos");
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
    r.paso("Crear una carpeta compartida con textos, un documento, un texto de 40 MB y dos copias de un archivo");
    let notas: Vec<Vec<u8>> = (1..=5)
        .map(|i| format!("nota, version {i}\n{}", "linea\n".repeat(i)).into_bytes())
        .collect();
    escribir(&raiz.join("nota.txt"), &notas[0]);
    let doc = |k: u8| -> Vec<u8> {
        let mut v = b"PK\x03\x04".to_vec();
        v.extend(std::iter::repeat_n(k, 8192));
        v
    };
    escribir(&raiz.join("informe.docx"), &doc(1));
    let g0 = grande(0);
    escribir(&raiz.join("grande.txt"), &g0);
    let copia: Vec<u8> = (0..120_000u32)
        .flat_map(|i| format!("{i:08} {}\n", i.wrapping_mul(2_654_435_761)).into_bytes())
        .collect();
    escribir(&raiz.join("copias/a/datos.csv"), &copia);
    escribir(&raiz.join("otro.txt"), b"otro 0\n");
    // Para el paso 8: existen desde el principio (más de un minuto antes de las ráfagas).
    escribir(&raiz.join("rafaga.txt"), b"guardado 0\n");
    escribir(&raiz.join("apuntes.md"), b"guardado 0\n");
    escribir(&raiz.join("descarga.txt"), b"bloque 0\n");
    assert!(n.comprobar_carpeta(&raiz).unwrap().se_puede);
    let plantilla: Vec<(String, String)> = atmosphere_core::reglas::plantilla()
        .into_iter()
        .map(|x| (x.patron, x.politica.columna().to_string()))
        .collect();
    let e = n
        .crear_carpeta_compartida_con("Documentos", &plantilla)
        .unwrap();
    let interna = espacio::carpeta_interna(&vol.raiz, &espacio::id_de_hex(&e.id).unwrap());
    internas.lock().unwrap().push(interna.clone());
    let fin = esperar_listo(&n, &e.id, Duration::from_secs(180));
    r.ok(&format!("leída y preparada: {} archivos", fin.archivos));

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.17: restaurar la v3 de un archivo con 5 versiones");
    for (k, c) in notas.iter().enumerate().skip(1) {
        escribir(&raiz.join("nota.txt"), c);
        esperar_versiones(&interna, "nota.txt", k + 1, Duration::from_secs(20));
    }
    let v6 = restaurar_hecha(&n, &e.id, &interna, "nota.txt", 3);
    assert_eq!(v6, 6);
    assert_eq!(std::fs::read(raiz.join("nota.txt")).unwrap(), notas[2]);
    let h = historial(&n, &e.id, &interna, "nota.txt");
    assert_eq!(
        h.versiones.iter().map(|v| v.numero).collect::<Vec<_>>(),
        [6, 5, 4, 3, 2, 1]
    );
    assert_eq!(h.versiones[0].origen, "restaurada de la v3");
    assert!(h.versiones[0].actual);
    for k in 4..=5 {
        assert_eq!(
            contenido(&interna, "nota.txt", k),
            notas[k as usize - 1],
            "v{k} sigue"
        );
    }
    r.ok("el disco tiene la v3; v6 «restaurada de la v3», actual; la v4 y la v5 siguen con su contenido");
    std::thread::sleep(Duration::from_secs(if cfg!(windows) { 4 } else { 7 }));
    assert_eq!(versiones(&interna, "nota.txt").len(), 6);
    assert_eq!(estado_en_lista(&n, &e.id, "", "nota.txt"), "Al día");
    r.ok("la vigilancia ve el archivo restaurado y no crea otra versión; sigue «Al día»");

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("DUD-38: un cambio hecho en el disco y aún sin guardar no se pierde al restaurar");
    let sin_guardar = b"cambio hecho fuera, sin guardar todavia\n".to_vec();
    escribir(&raiz.join("nota.txt"), &sin_guardar);
    let v = restaurar_hecha(&n, &e.id, &interna, "nota.txt", 1);
    assert_eq!(std::fs::read(raiz.join("nota.txt")).unwrap(), notas[0]);
    assert_eq!(contenido(&interna, "nota.txt", v - 1), sin_guardar);
    let h = historial(&n, &e.id, &interna, "nota.txt");
    assert_eq!(h.versiones[1].origen, "fuera de Atmosphere");
    assert_eq!(h.versiones[0].origen, "restaurada de la v1");
    r.ok(&format!(
        "el cambio queda como v{} y la restauración como v{v}",
        v - 1
    ));

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Un documento restaurado es una copia: escribir encima no estropea la versión de la que viene");
    for k in 2..=3u8 {
        guardar_como_word(&raiz.join("informe.docx"), &doc(k));
        esperar_versiones(
            &interna,
            "informe.docx",
            usize::from(k),
            Duration::from_secs(20),
        );
    }
    let vd = restaurar_hecha(&n, &e.id, &interna, "informe.docx", 2);
    assert_eq!(std::fs::read(raiz.join("informe.docx")).unwrap(), doc(2));
    let huella2 = atmosphere_core::almacen::hex(blake3::hash(&doc(2)).as_bytes());
    let enlace = interna.join("whole").join(&huella2);
    assert_ne!(
        carpetas::identidad_de_archivo(&enlace).unwrap().indice,
        carpetas::identidad_de_archivo(&raiz.join("informe.docx"))
            .unwrap()
            .indice,
        "el restaurado no es el enlace de whole\\"
    );
    escribir(&raiz.join("informe.docx"), &doc(9));
    esperar_versiones(
        &interna,
        "informe.docx",
        usize::try_from(vd).unwrap() + 1,
        Duration::from_secs(20),
    );
    assert_eq!(contenido(&interna, "informe.docx", 2), doc(2));
    assert_eq!(contenido(&interna, "informe.docx", vd), doc(2));
    r.ok(&format!(
        "v{vd} = v2; tras escribir encima, la v2 y la v{vd} se siguen leyendo enteras"
    ));

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.25 y A-13: restaurar un archivo abierto en otro programa (sin dejar borrarlo, como Word)");
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_SHARE_READ: se deja leer, pero no escribir ni borrar (ni renombrar).
        let ocupado = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(raiz.join("nota.txt"))
            .unwrap();
        let res = n
            .restaurar(&e.id, &file_id(&interna, "nota.txt"), 2)
            .unwrap();
        assert_eq!(res.estado, "en_uso");
        assert_eq!(estado_en_lista(&n, &e.id, "", "nota.txt"), "En uso");
        let pend = info(&n, &e.id).restauraciones;
        assert_eq!((pend.len(), pend[0].desde), (1, 2));
        assert_eq!(std::fs::read(raiz.join("nota.txt")).unwrap(), notas[0]);
        r.ok("«en uso»: la restauración queda pendiente y el archivo no se toca");
        // Cerrar y abrir la app con el archivo todavía abierto: sigue pendiente.
        drop(n);
        let n2 = Nucleo::arrancar_en(&datos, &clave);
        esperar_listo(&n2, &e.id, Duration::from_secs(60));
        assert_eq!(info(&n2, &e.id).restauraciones.len(), 1);
        r.ok("tras cerrar y abrir la app, sigue pendiente");
        let t = Instant::now();
        drop(ocupado);
        esperar(
            Duration::from_secs(90),
            "la restauración pendiente",
            || info(&n2, &e.id).restauraciones.is_empty().then_some(()),
        );
        r.dato("completada al soltar el archivo en", segundos(t.elapsed()));
        assert_eq!(std::fs::read(raiz.join("nota.txt")).unwrap(), notas[1]);
        assert_eq!(
            historial(&n2, &e.id, &interna, "nota.txt").versiones[0].origen,
            "restaurada de la v2"
        );
        esperar(Duration::from_secs(20), "«Al día»", || {
            (estado_en_lista(&n2, &e.id, "", "nota.txt") == "Al día").then_some(())
        });
        r.ok("al soltarlo se completa sola: el disco tiene la v2 y el estado vuelve a «Al día»");
        // Cancelar (A-13).
        let ocupado = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(raiz.join("nota.txt"))
            .unwrap();
        assert_eq!(
            n2.restaurar(&e.id, &file_id(&interna, "nota.txt"), 4)
                .unwrap()
                .estado,
            "en_uso"
        );
        assert!(n2
            .cancelar_restauracion(&e.id, &file_id(&interna, "nota.txt"))
            .unwrap());
        assert!(info(&n2, &e.id).restauraciones.is_empty());
        assert_eq!(estado_en_lista(&n2, &e.id, "", "nota.txt"), "Al día");
        drop(ocupado);
        std::thread::sleep(Duration::from_secs(4));
        assert_eq!(std::fs::read(raiz.join("nota.txt")).unwrap(), notas[1]);
        r.ok("cancelada: el archivo se queda como estaba");
        // El reconciliador no puede leer un archivo que otro programa guarda y se queda
        // abierto en exclusiva: «en uso», y al soltarlo, su versión. (Mientras está abierto,
        // Windows no avisa de lo que se escribe por ese mismo manejador: se guarda, se cierra
        // y se vuelve a abrir en exclusiva antes de que pasen los 2 s de la ventana.)
        let antes = versiones(&interna, "nota.txt").len();
        escribir(&raiz.join("nota.txt"), b"guardado y luego bloqueado\n");
        let exclusivo = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(raiz.join("nota.txt"))
            .unwrap();
        esperar(Duration::from_secs(30), "«En uso» al leer", || {
            (estado_en_lista(&n2, &e.id, "", "nota.txt") == "En uso").then_some(())
        });
        r.ok("guardado y abierto en exclusiva: «En uso»");
        drop(exclusivo);
        esperar_versiones(&interna, "nota.txt", antes + 1, Duration::from_secs(60));
        esperar(Duration::from_secs(20), "«Al día»", || {
            (estado_en_lista(&n2, &e.id, "", "nota.txt") == "Al día").then_some(())
        });
        r.ok("al soltarlo, su versión y «Al día»");
        drop(n2);
    }
    #[cfg(not(windows))]
    {
        println!(
            "     ▲ PASO SALTADO: abrir un archivo sin dejar renombrarlo solo existe en Windows"
        );
        r.saltados += 1;
        drop(n);
    }

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso(
        "D-69: el proceso muere a mitad de restaurar (dos puntos) y al abrir la app se recupera",
    );
    let equipo: Vec<u8> = Lector::abrir(&interna)
        .unwrap()
        .conexion()
        .query_row(
            "SELECT device_id FROM devices WHERE device_no = 1",
            [],
            |f| f.get(0),
        )
        .unwrap();
    for (punto, colocado) in [("restaurar-apartado", false), ("restaurar-colocado", true)] {
        // Un contenido distinto de la v1, guardado, para que restaurarla cambie el archivo.
        let actual_nota = format!("antes de morir en {punto}\n").into_bytes();
        let antes = versiones(&interna, "nota.txt").len();
        {
            let n = Nucleo::arrancar_en(&datos, &clave);
            esperar_listo(&n, &e.id, Duration::from_secs(60));
            escribir(&raiz.join("nota.txt"), &actual_nota);
            esperar_versiones(&interna, "nota.txt", antes + 1, Duration::from_secs(30));
        }
        let antes = antes + 1;
        let estado = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "hijo_set_g", "--nocapture", "--test-threads=1"])
            .env(atmosphere_core::fallos::VARIABLE, punto)
            .env("ATM_HIJO_RAIZ", &raiz)
            .env("ATM_HIJO_INTERNA", &interna)
            .env(
                "ATM_HIJO_EQUIPO",
                espacio::hex_id(&equipo[..16].try_into().unwrap())
                    + &espacio::hex_id(&equipo[16..].try_into().unwrap()),
            )
            .status()
            .unwrap();
        assert!(!estado.success(), "{punto}: el hijo tenía que morir");
        let apartados = std::fs::read_dir(&raiz)
            .unwrap()
            .filter(|x| {
                x.as_ref()
                    .unwrap()
                    .file_name()
                    .to_string_lossy()
                    .contains("atm-apartado")
            })
            .count();
        assert_eq!(apartados, 1, "{punto}: el original apartado");
        assert_eq!(raiz.join("nota.txt").exists(), colocado, "{punto}");
        r.ok(&format!(
            "{punto}: el hijo murió con el archivo apartado y el restaurado {}",
            if colocado {
                "ya colocado"
            } else {
                "sin colocar (la ruta, vacía)"
            }
        ));
        let n = Nucleo::arrancar_en(&datos, &clave);
        esperar_listo(&n, &e.id, Duration::from_secs(60));
        esperar(Duration::from_secs(60), "la restauración termina", || {
            info(&n, &e.id).restauraciones.is_empty().then_some(())
        });
        assert_eq!(
            std::fs::read(raiz.join("nota.txt")).unwrap(),
            notas[0],
            "{punto}"
        );
        assert!(std::fs::read_dir(&raiz).unwrap().all(|x| !x
            .unwrap()
            .file_name()
            .to_string_lossy()
            .contains(".atm-")));
        assert_eq!(versiones(&interna, "nota.txt").len(), antes + 1, "{punto}");
        let h = historial(&n, &e.id, &interna, "nota.txt");
        assert_eq!(h.versiones[0].origen, "restaurada de la v1");
        let anterior = h.versiones[1].numero;
        assert_eq!(contenido(&interna, "nota.txt", anterior), actual_nota);
        r.ok(&format!(
            "{punto}: al abrir, {}; sin temporales, una sola versión nueva, la anterior intacta",
            if colocado {
                "se termina"
            } else {
                "el apartado vuelve y la restauración sigue sola"
            }
        ));
        drop(n);
    }
    let n = Nucleo::arrancar_en(&datos, &clave);
    esperar_listo(&n, &e.id, Duration::from_secs(60));

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("D-80 y HU-1.25, con los tiempos de verdad: una ráfaga, una regla «nunca agrupar» y un archivo que no deja de cambiar 5 minutos");
    let mut con_md = plantilla.clone();
    con_md.push(("*.md".into(), "versionar".into()));
    // grande.txt: el paso 9 guarda 19 versiones seguidas y quiere las 19 (HU-1.18).
    con_md.push(("grande.txt".into(), "versionar".into()));
    let reglas_g: Vec<(String, String, Option<u32>)> = con_md
        .iter()
        .map(|(p, q)| {
            (
                p.clone(),
                q.clone(),
                (p == "*.md" || p == "grande.txt").then_some(0),
            )
        })
        .collect();
    n.cambiar_reglas_con_rafagas(&e.id, &reglas_g).unwrap();
    let rs = n.reglas(&e.id).unwrap().reglas;
    assert_eq!(
        rs.iter()
            .rev()
            .take(2)
            .map(|x| (x.patron.clone(), x.rafaga))
            .collect::<Vec<_>>(),
        [
            ("grande.txt".to_string(), Some(0)),
            ("*.md".to_string(), Some(0))
        ]
    );
    assert_eq!(versiones(&interna, "rafaga.txt").len(), 1);
    assert_eq!(versiones(&interna, "apuntes.md").len(), 1);
    let parar = Arc::new(AtomicBool::new(false));
    let continuo = {
        let (raiz, parar) = (raiz.clone(), parar.clone());
        std::thread::spawn(move || {
            let mut k = 0u64;
            while !parar.load(Ordering::SeqCst) {
                k += 1;
                escribir(
                    &raiz.join("descarga.txt"),
                    format!("bloque {k}\n").repeat(50).as_bytes(),
                );
                std::thread::sleep(Duration::from_millis(500));
            }
            k
        })
    };
    let t0 = Instant::now();
    // Doce guardados, uno cada 5 s, en los dos archivos.
    for k in 1..=12 {
        let c = format!("guardado {k}\n").into_bytes();
        escribir(&raiz.join("rafaga.txt"), &c);
        escribir(&raiz.join("apuntes.md"), &c);
        std::thread::sleep(Duration::from_secs(5));
    }
    // La última de la ráfaga llega como mucho un minuto después de la quinta.
    esperar(
        Duration::from_secs(90),
        "la versión del minuto de la ráfaga",
        || (versiones(&interna, "rafaga.txt").len() >= 7).then_some(()),
    );
    std::thread::sleep(Duration::from_secs(5));
    let nr = versiones(&interna, "rafaga.txt").len() - 1;
    let na = versiones(&interna, "apuntes.md").len() - 1;
    r.dato(
        "rafaga.txt (más de 5 por minuto)",
        format!("12 guardados → {nr} versiones"),
    );
    r.dato(
        "apuntes.md (regla «nunca agrupar»)",
        format!("12 guardados → {na} versiones"),
    );
    assert_eq!(nr, 6, "5 sueltas y la del minuto");
    assert_eq!(na, 12, "sin agrupar, una por guardado");
    assert_eq!(
        contenido(&interna, "rafaga.txt", i64::try_from(nr + 1).unwrap()),
        b"guardado 12\n",
        "la del minuto es la última"
    );
    r.ok("la ráfaga deja 5 versiones sueltas y una por minuto con lo último; la regla «nunca agrupar», las 12");
    // Mientras tanto, el resto de la carpeta sigue funcionando.
    let antes_otro = versiones(&interna, "otro.txt").len();
    escribir(&raiz.join("otro.txt"), b"otro 1\n");
    esperar_versiones(
        &interna,
        "otro.txt",
        antes_otro + 1,
        Duration::from_secs(20),
    );
    r.ok("otro.txt guarda su versión normal mientras descarga.txt no para");
    esperar(SIN_PARAR_LIMITE, "«Cambia sin parar»", || {
        (estado_en_lista(&n, &e.id, "", "descarga.txt") == "Cambia sin parar").then_some(())
    });
    let a_los = t0.elapsed();
    r.dato("«Cambia sin parar» a los", segundos(a_los));
    assert!(
        a_los >= Duration::from_secs(295),
        "no antes de 5 minutos: {a_los:?}"
    );
    let nd = versiones(&interna, "descarga.txt").len();
    r.dato("versiones de descarga.txt en esos 5 minutos", nd);
    assert!(
        (5..=7).contains(&nd),
        "una por minuto (más la primera): {nd}"
    );
    parar.store(true, Ordering::SeqCst);
    let escritos = continuo.join().unwrap();
    esperar(Duration::from_secs(30), "«Al día» al calmarse", || {
        (estado_en_lista(&n, &e.id, "", "descarga.txt") == "Al día").then_some(())
    });
    let ultima = i64::try_from(versiones(&interna, "descarga.txt").len()).unwrap();
    assert_eq!(
        contenido(&interna, "descarga.txt", ultima),
        format!("bloque {escritos}\n").repeat(50).into_bytes()
    );
    r.ok(&format!("una versión por minuto; a los 5 minutos «Cambia sin parar»; al calmarse, «Al día» con lo último ({escritos} escrituras)"));

    // 9 ─────────────────────────────────────────────────────────────────────────────────
    r.paso(
        "HU-1.18: un texto de 40 MB con 19 versiones de pocas líneas, y dos copias de un archivo",
    );
    let antes = n
        .espacios()
        .into_iter()
        .find(|x| x.id == e.id)
        .unwrap()
        .ocupacion
        .historial;
    let t = Instant::now();
    for k in 1..=19 {
        escribir(&raiz.join("grande.txt"), &grande(k));
        esperar_versiones(&interna, "grande.txt", k + 1, Duration::from_secs(60));
    }
    let despues = info(&n, &e.id).ocupacion.historial;
    r.dato("19 versiones de 40 MB guardadas en", segundos(t.elapsed()));
    r.dato("el historial crece", mb(despues - antes));
    assert!(
        despues - antes < 5 << 20,
        "menos de 5 MB: {}",
        mb(despues - antes)
    );
    assert_eq!(contenido(&interna, "grande.txt", 11), grande(10));
    r.ok("menos de 5 MB, y la v11 se reconstruye igual a lo escrito");
    let antes = info(&n, &e.id).ocupacion.historial;
    escribir(&raiz.join("copias/b/datos.csv"), &copia);
    esperar_versiones(&interna, "datos.csv", 1, Duration::from_secs(30));
    esperar(
        Duration::from_secs(60),
        "las dos copias en la lista",
        || {
            (Lector::abrir(&interna)
            .unwrap()
            .conexion()
            .query_row(
                "SELECT count(*) FROM entries e JOIN versions v ON v.version_id = e.current_version_id
                  WHERE e.name = 'datos.csv' AND v.content_hash IS NOT NULL",
                [],
                |f| f.get::<_, i64>(0),
            )
            .unwrap()
            == 2)
            .then_some(())
        },
    );
    let crece = info(&n, &e.id).ocupacion.historial - antes;
    r.dato(
        &format!(
            "la segunda copia (de {}) añade al historial",
            mb(copia.len() as u64)
        ),
        mb(crece),
    );
    assert!(crece < 64 << 10, "la copia no duplica: {}", mb(crece));
    r.ok("la segunda copia no duplica el historial");

    // 10 ────────────────────────────────────────────────────────────────────────────────
    r.paso(
        "HU-1.18: el historial del panel coincide con lo que ocupa .atmosphere en el disco (±5 %)",
    );
    let panel = info(&n, &e.id).ocupacion.historial;
    let disco = historial_en_disco(&interna);
    r.dato("panel", mb(panel));
    r.dato(
        "en el disco (paquetes y archivos enteros sin otro nombre)",
        mb(disco),
    );
    let dif = panel.abs_diff(disco) as f64 / disco.max(1) as f64;
    assert!(dif <= 0.05, "difieren un {:.1} %", dif * 100.0);
    r.ok(&format!("difieren un {:.2} %", dif * 100.0));

    // 11 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Cerrar y abrir la app: todo sigue, y el registro cuadra");
    let antes = historial(&n, &e.id, &interna, "nota.txt").versiones;
    drop(n);
    let n = Nucleo::arrancar_en(&datos, &clave);
    esperar_listo(&n, &e.id, Duration::from_secs(60));
    assert_eq!(historial(&n, &e.id, &interna, "nota.txt").versiones, antes);
    let l = Lector::abrir(&interna).unwrap();
    comprobar_registro(&r, &l);
    let intenciones: i64 = l
        .conexion()
        .query_row(
            "SELECT count(*) FROM intents WHERE kind = 'restaurar'",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(intenciones, 0);
    r.ok("el historial igual, sin restauraciones a medias");

    r.fin();
}

/// Lo más que se espera a «Cambia sin parar» desde que empieza la escritura continua.
const SIN_PARAR_LIMITE: Duration = Duration::from_secs(420);

/// El hijo del paso 7: con el núcleo (la app está cerrada), restaura la v1 de `nota.txt` y
/// muere donde diga `ATM_MORIR_EN`. Sin esas variables, no hace nada.
#[test]
fn hijo_set_g() {
    let (Ok(raiz), Ok(interna), Ok(equipo)) = (
        std::env::var("ATM_HIJO_RAIZ"),
        std::env::var("ATM_HIJO_INTERNA"),
        std::env::var("ATM_HIJO_EQUIPO"),
    ) else {
        return;
    };
    let (raiz, interna) = (PathBuf::from(raiz), PathBuf::from(interna));
    let mut eq = [0u8; 32];
    eq[..16].copy_from_slice(&espacio::id_de_hex(&equipo[..32]).unwrap());
    eq[16..].copy_from_slice(&espacio::id_de_hex(&equipo[32..]).unwrap());
    let cola = atmosphere_core::cola::Cola::abrir(&interna, eq).unwrap();
    let id: [u8; 16] = espacio::id_de_hex(&file_id(&interna, "nota.txt")).unwrap();
    let l = Lector::abrir(&interna).unwrap();
    let v1 = l
        .versiones(&id)
        .unwrap()
        .into_iter()
        .find(|v| v.numero == 1)
        .unwrap();
    let destino = raiz.join("nota.txt");
    let tmp = atmosphere_core::cola::preparar_temporal(
        &interna,
        &destino,
        &v1.huella.unwrap(),
        &v1.guardado,
    )
    .unwrap();
    let _ = cola.restaurar(id, 1, &raiz, &tmp);
    panic!("el hijo tenía que morir antes de llegar aquí");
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
