//! Batería de integración del set E de la fase 1 (`D-74`): guardar una versión al cambiar un
//! archivo desde otro programa (HU-1.12) y no crear versiones sin cambios (HU-1.13), por la
//! misma capa que usa la ventana (`atmosphere_app::nucleo`).
//!
//! **Sin atajos:** la app vigila la carpeta de verdad (en Windows, `ReadDirectoryChangesW`;
//! en los demás, lecturas completas), y los cambios se hacen como los haría otro programa:
//! escribir encima, un guardado «seguro» como el de Word (temporal y renombrados), copiar
//! encima, crear y borrar. Lo que queda se comprueba en `space.sqlite`, en el almacén (cada
//! versión se reconstruye y se compara con lo que se escribió), en el registro encadenado y
//! tras cerrar y abrir la app. Se mide cuánto espera la interfaz mientras se guardan 5.000
//! cambios, con `synchronous=FULL` y con `NORMAL` (TT-0.11; lo decide el usuario).
//!
//! Si el equipo no puede guardar la identidad, se salta y lo dice. Al terminar se borra todo,
//! también si el test falla.
//!
//! ```text
//! .\pruebas -Completas 1e
//! cargo test --release -p atmosphere-app --test fase1_set_e -- --ignored --nocapture --test-threads=1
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

    fn nota(&self, que: &str) {
        println!("     ! {que}");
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

fn ms(d: Duration) -> String {
    format!("{:.0} ms", d.as_secs_f64() * 1000.0)
}

// ── Limpieza ────────────────────────────────────────────────────────────────────────────

fn nombre_clave() -> String {
    format!("Atmosphere-test-set-e-{}", std::process::id())
}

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

const TORMENTA: usize = 5_000;
const LIMITE_GUARDADO: Duration = Duration::from_secs(5);

fn info(n: &Nucleo, id: &str) -> InfoEspacio {
    n.espacios().into_iter().find(|e| e.id == id).unwrap()
}

fn identidad(n: &Nucleo) -> Result<String, String> {
    match n.crear_identidad("Equipo de prueba · set E") {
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

/// Deja pasar más que la ventana de estabilidad y lo que tarda la lectura completa fuera de
/// Windows, para comprobar que algo **no** ha pasado.
fn margen() {
    std::thread::sleep(Duration::from_secs(if cfg!(windows) { 4 } else { 7 }));
}

fn estado_disco(interna: &Path, nombre: &str) -> String {
    Lector::abrir(interna)
        .unwrap()
        .conexion()
        .query_row(
            "SELECT d.status FROM disk_state d JOIN entries e ON e.file_id = d.file_id
              WHERE e.name = ?1 AND e.deleted = 0",
            params![nombre],
            |f| f.get(0),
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

fn escribir(ruta: &Path, datos: &[u8]) {
    std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    std::fs::write(ruta, datos).unwrap();
}

/// Mide cuánto tarda la interfaz (listar, el estado de las carpetas y el panel) mientras se
/// hace `f`. Devuelve (máximo, p95, operaciones).
fn medir_interfaz(n: &Nucleo, id: &str, f: impl FnOnce()) -> (Duration, Duration, usize) {
    let parar = AtomicBool::new(false);
    let mut tiempos: Vec<Duration> = Vec::new();
    std::thread::scope(|s| {
        let h = s.spawn(|| {
            let mut v = Vec::new();
            while !parar.load(Ordering::SeqCst) {
                let t = Instant::now();
                let _ = n.listar(id, "", "nombre", false, 0, 200).unwrap();
                v.push(t.elapsed());
                let t = Instant::now();
                let _ = n.espacios();
                v.push(t.elapsed());
                let t = Instant::now();
                let _ = n.detalle(id, "").unwrap();
                v.push(t.elapsed());
                std::thread::sleep(Duration::from_millis(20));
            }
            v
        });
        f();
        parar.store(true, Ordering::SeqCst);
        tiempos = h.join().unwrap();
    });
    tiempos.sort();
    let max = tiempos.last().copied().unwrap_or_default();
    let p95 = tiempos
        .get(tiempos.len() * 95 / 100)
        .copied()
        .unwrap_or_default();
    (max, p95, tiempos.len())
}

/// Modifica los 5.000 archivos de `tormenta\` y espera a que tengan una versión más.
fn tormenta(
    r: &Relato,
    n: &Nucleo,
    id: &str,
    raiz: &Path,
    vuelta: u32,
) -> (Duration, Duration, Duration, f64, u64) {
    let antes = info(n, id).vigilancia;
    let t = Instant::now();
    let (max, p95, ops) = medir_interfaz(n, id, || {
        for i in 0..TORMENTA {
            escribir(
                &raiz.join(format!("tormenta/f{i:04}.txt")),
                format!("archivo {i}, vuelta {vuelta}\n").as_bytes(),
            );
        }
        esperar(Duration::from_secs(600), "las 5.000 versiones", || {
            let v = info(n, id).vigilancia;
            (v.versiones - antes.versiones >= TORMENTA as u64).then_some(())
        });
    });
    let total = t.elapsed();
    let despues = info(n, id).vigilancia;
    r.dato(
        "guardado",
        format!(
            "{} versiones en {} ({} grupos)",
            despues.versiones - antes.versiones,
            segundos(total),
            despues.grupos - antes.grupos
        ),
    );
    r.dato(
        "interfaz",
        format!("{ops} operaciones; p95 {}, máximo {}", ms(p95), ms(max)),
    );
    r.dato(
        "transacción más lenta de un grupo (desde que se abrió la app)",
        format!("{:.0} ms", despues.max_ms_transaccion),
    );
    (
        max,
        p95,
        total,
        despues.max_ms_transaccion,
        despues.grupos - antes.grupos,
    )
}

// ── La batería ──────────────────────────────────────────────────────────────────────────

/// HU-1.12 y HU-1.13 juntas: la app abierta vigila la carpeta y cada guardado desde otro
/// programa es una versión, con su contenido; sin cambios, ninguna.
#[test]
#[ignore = "batería del set E de la fase 1 (D-74): .\\pruebas -Completas 1e"]
#[allow(clippy::too_many_lines)]
fn fase1_set_e_versionar_lo_que_cambia_en_disco() {
    let mut r = Relato::empezar(
        "Set E",
        "Set E de la fase 1 · versionar lo que cambia en el disco (HU-1.12, HU-1.13)",
    );
    let dir = CarpetaDePrueba::nueva("fase1-set-e").unwrap();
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
    r.paso(
        "Crear una carpeta compartida con textos, un documento, un .git y 5.000 archivos pequeños",
    );
    escribir(&raiz.join("nota.txt"), b"version 0\n");
    let docx_v1: Vec<u8> = b"PK\x03\x04 informe version 1 (como lo guarda Word)".to_vec();
    escribir(&raiz.join("informe.docx"), &docx_v1);
    escribir(
        &raiz.join("plano.pdf"),
        b"%PDF-1.7 plano version 1\n%%EOF\n",
    );
    escribir(&raiz.join("proyecto/package.json"), b"{}");
    escribir(&raiz.join("proyecto/.git/HEAD"), b"ref: refs/heads/main\n");
    escribir(&raiz.join("borrame.txt"), b"me van a borrar\n");
    for i in 0..TORMENTA {
        escribir(
            &raiz.join(format!("tormenta/f{i:04}.txt")),
            format!("archivo {i}, vuelta 0\n").as_bytes(),
        );
    }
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
    let fin = esperar_listo(&n, &e.id, Duration::from_secs(300));
    // D-80 (set G): muchos guardados seguidos son una ráfaga y dejan una versión por minuto.
    // Esta batería comprueba que cada guardado es una versión, así que estos archivos no
    // agrupan (una regla «nunca agrupar», como la haría el usuario).
    let mut sin_agrupar: Vec<(String, String, Option<u32>)> = plantilla
        .iter()
        .map(|(p, q)| (p.clone(), q.clone(), None))
        .collect();
    sin_agrupar.push(("nota.txt".into(), "versionar".into(), Some(0)));
    n.cambiar_reglas_con_rafagas(&e.id, &sin_agrupar).unwrap();
    assert!(fin.vigilancia.activa, "la vigilancia está armada");
    r.ok(&format!(
        "leída y preparada: {} archivos; la vigilancia, armada desde antes de leerla",
        fin.archivos
    ));

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Diez guardados con cambios desde «otro programa»: diez versiones, cada una en menos de 5 s");
    let mut esperados: Vec<Vec<u8>> = vec![b"version 0\n".to_vec()];
    let mut peor = Duration::ZERO;
    for i in 1..=10 {
        let contenido = format!("version {i}\nlinea nueva {i}\n").into_bytes();
        escribir(&raiz.join("nota.txt"), &contenido);
        esperados.push(contenido);
        let t = esperar_versiones(&interna, "nota.txt", i + 1, LIMITE_GUARDADO * 3);
        assert!(t < LIMITE_GUARDADO, "guardado {i}: {}", segundos(t));
        peor = peor.max(t);
    }
    let v = versiones(&interna, "nota.txt");
    assert_eq!(v.len(), 11);
    assert!(v[1..].iter().all(|x| x.3 == "disco" && x.2 == "chunks"));
    let fila = n
        .listar(&e.id, "", "nombre", false, 0, 200)
        .unwrap()
        .filas
        .into_iter()
        .find(|f| f.nombre == "nota.txt")
        .unwrap();
    assert_eq!(fila.versiones, Some(11));
    r.ok(&format!(
        "11 versiones (la del alta y 10 de origen «disco»), la columna Versiones dice 11; el guardado más lento tardó {}",
        segundos(peor)
    ));

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Guardar sin cambiar nada no crea versión (HU-1.13)");
    let sin0 = info(&n, &e.id).vigilancia.sin_cambios;
    escribir(&raiz.join("nota.txt"), esperados.last().unwrap());
    esperar(
        Duration::from_secs(15),
        "el guardado sin cambios, revisado",
        || (info(&n, &e.id).vigilancia.sin_cambios > sin0).then_some(()),
    );
    margen();
    assert_eq!(versiones(&interna, "nota.txt").len(), 11);
    r.ok("el archivo se lee, tiene la misma huella y no hay versión 12");
    // Copiar el archivo sobre sí mismo (por otro archivo con el mismo contenido).
    let sin1 = info(&n, &e.id).vigilancia.sin_cambios;
    std::fs::copy(raiz.join("nota.txt"), raiz.join("nota (copia).txt")).unwrap();
    std::fs::rename(raiz.join("nota (copia).txt"), raiz.join("nota.txt")).unwrap();
    esperar(Duration::from_secs(15), "la copia encima, revisada", || {
        (info(&n, &e.id).vigilancia.sin_cambios > sin1).then_some(())
    });
    margen();
    assert_eq!(versiones(&interna, "nota.txt").len(), 11);
    let fantasma: i64 = Lector::abrir(&interna)
        .unwrap()
        .conexion()
        .query_row(
            "SELECT count(*) FROM entries WHERE name = 'nota (copia).txt' AND deleted = 0",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(fantasma, 0);
    r.ok("copiar el archivo sobre sí mismo tampoco crea versión (ni deja la copia en la lista)");
    // Cambiar y volver a dejarlo como estaba.
    escribir(&raiz.join("nota.txt"), b"un cambio pasajero\n");
    esperados.push(b"un cambio pasajero\n".to_vec());
    esperar_versiones(&interna, "nota.txt", 12, LIMITE_GUARDADO * 3);
    escribir(&raiz.join("nota.txt"), &esperados[10]);
    esperados.push(esperados[10].clone());
    esperar_versiones(&interna, "nota.txt", 13, LIMITE_GUARDADO * 3);
    let v = versiones(&interna, "nota.txt");
    assert_eq!(v[12].1, v[10].1);
    assert_ne!(v[11].1, v[10].1);
    r.ok("cambiar y volver a dejarlo como estaba: dos versiones, la última con la misma huella que la 11");

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Un .docx guardado como lo hace Word (temporal y renombrados) conserva su historial");
    let id_docx: Vec<u8> = Lector::abrir(&interna)
        .unwrap()
        .conexion()
        .query_row(
            "SELECT file_id FROM entries WHERE name = 'informe.docx'",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(versiones(&interna, "informe.docx")[0].2, "whole");
    let docx_v2: Vec<u8> = b"PK\x03\x04 informe version 2, con otro parrafo".to_vec();
    std::fs::write(raiz.join("~WRD0001.tmp"), &docx_v2).unwrap();
    std::fs::rename(raiz.join("informe.docx"), raiz.join("~WRL0002.tmp")).unwrap();
    std::fs::rename(raiz.join("~WRD0001.tmp"), raiz.join("informe.docx")).unwrap();
    std::fs::remove_file(raiz.join("~WRL0002.tmp")).unwrap();
    esperar_versiones(&interna, "informe.docx", 2, LIMITE_GUARDADO * 3);
    let v = versiones(&interna, "informe.docx");
    assert_eq!((v[0].2.as_str(), v[1].2.as_str()), ("whole", "whole"));
    let viejo = interna.join("whole").join(atmosphere_core::almacen::hex(
        &v[0].1.clone().unwrap().try_into().unwrap(),
    ));
    assert_eq!(std::fs::read(&viejo).unwrap(), docx_v1);
    let mismo: Vec<u8> = Lector::abrir(&interna)
        .unwrap()
        .conexion()
        .query_row(
            "SELECT file_id FROM entries WHERE name = 'informe.docx' AND deleted = 0",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(mismo, id_docx);
    r.ok("mismo archivo, versión 2; la versión 1 sigue guardada entera y se lee igual que antes");

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Un documento que un programa reescribe en el mismo archivo: la versión anterior no finge estar guardada");
    std::fs::OpenOptions::new()
        .write(true)
        .truncate(true)
        .open(raiz.join("plano.pdf"))
        .and_then(|mut f| std::io::Write::write_all(&mut f, b"%PDF-1.7 plano version 2\n%%EOF\n"))
        .unwrap();
    esperar_versiones(&interna, "plano.pdf", 2, LIMITE_GUARDADO * 3);
    let v = versiones(&interna, "plano.pdf");
    assert_eq!((v[0].2.as_str(), v[1].2.as_str()), ("none", "whole"));
    r.ok("versión 1 como «contenido no conservado» (compartía el archivo con su enlace); la 2, guardada");

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso(
        "Un archivo «sin historial» (.git) guarda su huella pero no acumula contenido (HU-1.09)",
    );
    for i in 0..3 {
        escribir(
            &raiz.join("proyecto/.git/HEAD"),
            format!("ref: refs/heads/rama-{i}\n").as_bytes(),
        );
        esperar_versiones(&interna, "HEAD", i + 2, LIMITE_GUARDADO * 3);
    }
    let v = versiones(&interna, "HEAD");
    assert!(v.iter().all(|x| x.2 == "none" && x.1.is_some()));
    let contenidos: i64 = Lector::abrir(&interna)
        .unwrap()
        .conexion()
        .query_row(
            "SELECT count(*) FROM contents WHERE content_hash IN
               (SELECT content_hash FROM versions v JOIN entries e ON e.file_id = v.file_id
                 WHERE e.name = 'HEAD')",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(contenidos, 0);
    r.ok("4 versiones con su huella y ningún contenido guardado");

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Lo nuevo entra con su historial; lo borrado queda «No está en el disco»; lo ignorado, no entra");
    escribir(&raiz.join("fotos/2026/viaje.txt"), b"apuntes del viaje\n");
    escribir(&raiz.join("fotos/2026/lista.txt"), b"lista\n");
    escribir(&raiz.join("proyecto/node_modules/lib/x.js"), b"ignorado");
    escribir(&raiz.join("~$borrador.docx"), b"temporal de Word");
    std::fs::remove_file(raiz.join("borrame.txt")).unwrap();
    esperar(
        Duration::from_secs(20),
        "lo nuevo preparado y lo borrado anotado",
        || {
            let i = info(&n, &e.id);
            let ok = versiones(&interna, "viaje.txt")
                .first()
                .is_some_and(|x| x.1.is_some())
                && estado_disco(&interna, "borrame.txt") == "ausente";
            (ok && i.por_preparar == 0).then_some(())
        },
    );
    let raiz_v = n.listar(&e.id, "", "nombre", false, 0, 200).unwrap();
    let borrado = raiz_v
        .filas
        .iter()
        .find(|f| f.nombre == "borrame.txt")
        .unwrap();
    assert_eq!(borrado.estado, "No está en el disco");
    let l = Lector::abrir(&interna).unwrap();
    for x in ["x.js", "~$borrador.docx", "node_modules"] {
        let hay: i64 = l
            .conexion()
            .query_row(
                "SELECT count(*) FROM entries WHERE name = ?1",
                params![x],
                |f| f.get(0),
            )
            .unwrap();
        assert_eq!(hay, 0, "{x}");
    }
    r.ok("fotos\\2026 entra con sus 2 textos preparados; borrame.txt sigue en la lista como «No está en el disco»");
    r.ok("node_modules (regla) y ~$borrador.docx (temporal) no entran");
    drop(l);

    // 9 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("5.000 cambios a la vez con synchronous=FULL: la interfaz sigue respondiendo");
    let (max_full, p95_full, t_full, tx_full, _) = tormenta(&r, &n, &e.id, &raiz, 1);

    // 10 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Los mismos 5.000 cambios con synchronous=NORMAL para los cambios de origen disco");
    n.sincronia_disco_normal(true);
    let (max_normal, p95_normal, t_normal, tx_normal, _) = tormenta(&r, &n, &e.id, &raiz, 2);
    n.sincronia_disco_normal(false);
    println!();
    println!("     ┌─────────────────────────┬──────────────┬──────────────┐");
    println!("     │ 5.000 cambios           │ FULL         │ NORMAL       │");
    println!("     ├─────────────────────────┼──────────────┼──────────────┤");
    println!(
        "     │ guardados en            │ {:>12} │ {:>12} │",
        segundos(t_full),
        segundos(t_normal)
    );
    println!(
        "     │ interfaz, p95           │ {:>12} │ {:>12} │",
        ms(p95_full),
        ms(p95_normal)
    );
    println!(
        "     │ interfaz, máximo        │ {:>12} │ {:>12} │",
        ms(max_full),
        ms(max_normal)
    );
    println!(
        "     │ grupo más lento (total) │ {:>9.0} ms │ {:>9.0} ms │",
        tx_full, tx_normal
    );
    println!("     └─────────────────────────┴──────────────┴──────────────┘");
    let mejor = max_full.min(max_normal);
    assert!(
        mejor < Duration::from_secs(1),
        "ninguna de las dos deja la interfaz por debajo de 1 s"
    );
    if max_full >= Duration::from_secs(1) {
        r.nota(&format!(
            "con FULL la interfaz llegó a esperar {}: decide si se usa NORMAL",
            ms(max_full)
        ));
    }
    r.ok("con al menos uno de los dos modos ninguna operación de la interfaz espera 1 s o más");

    // 11 ────────────────────────────────────────────────────────────────────────────────
    r.paso(
        "Cerrar la app; cambiar cosas con ella cerrada; reconstruir cada versión desde el almacén",
    );
    let versiones_nota = versiones(&interna, "nota.txt");
    drop(n);
    let (mut alm, _) = Almacen::abrir_espacio(&interna).unwrap();
    for (i, (no, huella, _, _)) in versiones_nota.iter().enumerate() {
        let mut v = Vec::new();
        alm.reconstruir(&huella.clone().unwrap().try_into().unwrap(), &mut v)
            .unwrap();
        assert_eq!(v, esperados[i], "versión {no}");
    }
    drop(alm);
    r.ok(&format!(
        "las {} versiones de nota.txt se reconstruyen idénticas a lo que se escribió",
        versiones_nota.len()
    ));
    escribir(&raiz.join("nota.txt"), b"cambiada con la app cerrada\n");
    esperados.push(b"cambiada con la app cerrada\n".to_vec());
    escribir(&raiz.join("cerrada.txt"), b"nueva con la app cerrada\n");

    // 12 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Abrir la app: lo cambiado con ella cerrada entra, y un cambio justo al arrancar no se pierde");
    let t = Instant::now();
    let n = Nucleo::arrancar_en(&datos, &clave);
    assert_eq!(n.error(), None);
    // Nada más volver `arrancar_en`, la vigilancia ya está armada.
    escribir(
        &raiz.join("informe.docx"),
        b"PK\x03\x04 cambiado al arrancar",
    );
    esperar_versiones(&interna, "nota.txt", 14, Duration::from_secs(30));
    esperar_versiones(&interna, "cerrada.txt", 1, Duration::from_secs(30));
    esperar_versiones(&interna, "informe.docx", 3, Duration::from_secs(30));
    esperar_listo(&n, &e.id, Duration::from_secs(60));
    r.dato("recogido en", segundos(t.elapsed()));
    r.ok("nota.txt tiene su versión 14, cerrada.txt entra y el .docx cambiado al arrancar tiene su versión 3");

    // 13 ────────────────────────────────────────────────────────────────────────────────
    r.paso("El registro y lo guardado cuadran tras cerrar y abrir");
    let l = Lector::abrir(&interna).unwrap();
    let entradas = comprobar_registro(&r, &l);
    let (de_disco, sin_contenido): (i64, i64) = l
        .conexion()
        .query_row(
            "SELECT count(*) FILTER (WHERE origin = 'disco' AND version_no > 1),
                    count(*) FILTER (WHERE content_hash IS NULL)
               FROM versions",
            [],
            |f| Ok((f.get(0)?, f.get(1)?)),
        )
        .unwrap();
    assert_eq!(sin_contenido, 0, "todas preparadas");
    r.dato("versiones de origen disco", de_disco);
    r.dato("entradas del registro", entradas);
    assert_eq!(estado_disco(&interna, "borrame.txt"), "ausente");
    r.ok("borrame.txt sigue «No está en el disco»; todo preparado");

    r.fin();
}
