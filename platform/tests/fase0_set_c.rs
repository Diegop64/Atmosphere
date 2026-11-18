//! Batería completa del set C de la fase 0, con las cifras del plan (TT-0.03 y TT-0.04).
//!
//! Son pruebas largas (varios minutos en total), así que están marcadas `#[ignore]` y no
//! corren con `cargo test`. Se lanzan así, de una en una para que no se estorben:
//!
//! ```text
//! cargo test --release -p atmosphere-platform --test fase0_set_c -- --ignored --nocapture --test-threads=1
//! ```
//!
//! O con el script, que además deja un registro:
//! `.\scripts\pruebas.ps1 -Modo Completas -Fase 0 -Set c`.
//!
//! Las carpetas de prueba se crean en `atm-pruebas\temporales\` (ver `atmosphere_core::pruebas`)
//! y se borran al terminar. Con `--nocapture` cada prueba imprime lo que ha medido.
//!
//! La prueba con un archivo abierto en Word de verdad no se puede automatizar; la simula
//! `un_archivo_abierto_sin_permitir_borrar_no_se_sustituye` (en `cargo test` normal) y se
//! hace a mano con `--example sustituir -- abierto`.

// Los fallos de preparación de una prueba deben detenerla: aquí `unwrap` es lo correcto.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use atmosphere_platform::sustitucion::{self, muerte, versiones};

const VAR_DESTINO: &str = "ATM_SET_C_HIJO_DESTINO";
const VAR_DESDE: &str = "ATM_SET_C_HIJO_DESDE";
const BASE_MUERTE: usize = 4 * 1024 * 1024;

/// Carpeta nueva y vacía para una prueba.
/// Carpeta de prueba que se borra sola al terminar, aunque el test falle.
fn carpeta(nombre: &str) -> atmosphere_core::pruebas::CarpetaDePrueba {
    atmosphere_core::pruebas::CarpetaDePrueba::nueva(&format!("set-c-{nombre}")).unwrap()
}

/// TT-0.03, verificación 1: mil sustituciones seguidas dejan la última versión entera.
#[test]
#[ignore = "prueba larga del set C"]
fn tt003_mil_sustituciones_de_64_kb() {
    let d = carpeta("mil");
    let f = d.join("mil.bin");
    let base = 64 * 1024;
    let inicio = Instant::now();
    let mut peor = Duration::ZERO;
    for k in 1..=1000 {
        let t = Instant::now();
        sustitucion::sustituir(&f, &versiones::contenido(k, base)).unwrap();
        peor = peor.max(t.elapsed());
    }
    let total = inicio.elapsed();
    println!(
        "TT-0.03 mil: {:.2} ms de media, la más lenta {:.2} ms",
        total.as_secs_f64(),
        peor.as_secs_f64() * 1000.0
    );
    assert_eq!(
        versiones::comprobar(&f, base).unwrap(),
        versiones::Estado::Completa(1000)
    );
    assert!(sustitucion::temporales_huerfanos(&d).unwrap().is_empty());
}

/// Proceso hijo de la prueba de muerte: no hace nada salvo que lo lance esa prueba.
#[test]
fn hijo_set_c() {
    let (Ok(destino), Ok(desde)) = (std::env::var(VAR_DESTINO), std::env::var(VAR_DESDE)) else {
        return;
    };
    muerte::hijo(&PathBuf::from(destino), desde.parse().unwrap(), BASE_MUERTE).unwrap();
}

/// TT-0.03, verificación 3: 500 muertes a mitad de sustituir un archivo de 4 MB; el
/// archivo es siempre una versión completa.
#[test]
#[ignore = "prueba larga del set C"]
fn tt003_muerte_a_mitad_500_veces_de_4_mb() {
    let d = carpeta("muerte");
    let f = d.join("muerte.bin");
    let t = Instant::now();
    sustitucion::sustituir(&f, &versiones::contenido(0, BASE_MUERTE)).unwrap();
    let espera_max = Duration::from_millis(60) + t.elapsed() * 3;
    let exe = std::env::current_exe().unwrap();
    let inf = muerte::bucle(
        &f,
        500,
        BASE_MUERTE,
        Duration::from_millis(5),
        espera_max,
        |desde| {
            Command::new(&exe)
                .args(["hijo_set_c", "--exact", "--test-threads=1"])
                .env(VAR_DESTINO, &f)
                .env(VAR_DESDE, desde.to_string())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
        },
    )
    .unwrap();
    println!(
        "TT-0.03 muerte: {} muertes, {} completas, {} con avance, {} a medias, {} temporales \
         sobrantes, {:.1} s",
        inf.muertes,
        inf.completas,
        inf.avanzo,
        inf.fallos,
        inf.temporales_sobrantes,
        inf.duracion.as_secs_f64()
    );
    assert_eq!(inf.fallos, 0, "{:?}", inf.detalle_fallos);
    assert_eq!(inf.completas, 500);
    assert!(
        inf.avanzo > 0,
        "el hijo nunca llegó a sustituir: la prueba no prueba nada"
    );
}

#[cfg(windows)] // comprobar
mod windows {
    use super::carpeta;
    use std::time::Duration;

    use atmosphere_platform::usn::{self, Lectura};
    use atmosphere_platform::vigilancia::generador::Plan;
    use atmosphere_platform::vigilancia::windows::medir_avalancha;

    /// Cubre: S-07, ESC-10.
    /// TT-0.04, verificaciones 4 y 5: 200 000 cambios en un minuto; se informa de lo
    /// perdido y la lista final coincide exactamente con la carpeta.
    fn avalancha(bufer_kb: usize) {
        let base = carpeta(&format!("avalancha-{bufer_kb}"));
        let d = base.join("carpeta");
        let m = medir_avalancha(&d, &Plan::default(), bufer_kb * 1024);
        let m = m.unwrap();
        println!("TT-0.04 avalancha:\n{m}");
        assert!(
            !m.perdida_silenciosa(),
            "se perdieron avisos sin que Windows lo dijera"
        );
        assert!(m.correcta(), "la lista final no coincide con la carpeta");
    }

    #[test]
    #[ignore = "prueba larga del set C"]
    fn tt004_avalancha_200000_cambios_bufer_64_kb() {
        avalancha(64);
    }

    #[test]
    #[ignore = "prueba larga del set C"]
    fn tt004_avalancha_200000_cambios_bufer_1024_kb() {
        avalancha(1024);
    }

    /// `ERROR_ACCESS_DENIED`: sin administrador.
    const ACCESO_DENEGADO: i32 = 5;
    /// `ERROR_JOURNAL_NOT_ACTIVE`: el volumen no tiene diario USN activado.
    const DIARIO_NO_ACTIVO: i32 = 1179;

    /// Prepara una carpeta dentro de `base`, lanza la prueba automática del diario y la
    /// borra.
    fn prueba_usn(base: &std::path::Path) -> std::io::Result<usn::PruebaUsn> {
        let d = base.join(format!("atm-set-c-usn-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d)?;
        let r = usn::prueba_automatica(&d);
        let _ = std::fs::remove_dir_all(&d);
        // Margen para que Windows suelte la carpeta antes de la siguiente prueba.
        std::thread::sleep(Duration::from_millis(100));
        r
    }

    fn exigir_cuatro_cambios(donde: &str, p: &usn::PruebaUsn) {
        println!(
            "TT-0.04 USN ({donde}): leído con acceso {:?}; {} registros desde la marca, {} de los \
             archivos de la prueba; traen nombre: {}; traen carpeta: {}; comprobaciones (por \
             identificador de archivo) {:?}",
            p.acceso, p.leidos, p.de_la_prueba, p.con_nombre, p.con_carpeta, p.comprobaciones
        );
        assert!(
            matches!(p.lectura, Lectura::Cambios(_)),
            "el diario no conservaba lo ocurrido: {:?}",
            p.lectura
        );
        assert!(p.correcta(), "faltan cambios: {:?}", p.comprobaciones);
    }

    /// TT-0.04, verificación 6, en el disco de pruebas y tal como lo vería la app. Hay
    /// tres resultados válidos, y el test imprime cuál salió: se lee y recoge los cuatro
    /// cambios; Windows niega el acceso (sin administrador); o el volumen no tiene el
    /// diario activado (Windows solo lo activa de serie en algunos volúmenes, y activarlo
    /// exige administrador). Cualquier otro error, no.
    #[test]
    #[ignore = "prueba larga del set C"]
    fn tt004_diario_usn() {
        let base = carpeta("usn-base");
        let r = prueba_usn(&base);
        match r {
            Ok(p) => exigir_cuatro_cambios("disco de pruebas", &p),
            Err(e) if e.raw_os_error() == Some(ACCESO_DENEGADO) => {
                println!("TT-0.04 USN (disco de pruebas): ACCESO DENEGADO sin administrador ({e}).")
            }
            Err(e) if e.raw_os_error() == Some(DIARIO_NO_ACTIVO) => println!(
                "TT-0.04 USN (disco de pruebas): ESTE VOLUMEN NO TIENE EL DIARIO ACTIVADO ({e}). \
                 Con la app cerrada, sus cambios solo se recuperan con el escaneo completo."
            ),
            Err(e) => panic!("la prueba del diario falló: {e}"),
        }
    }

    /// TT-0.04, verificación 6, con administrador y en la carpeta temporal (volumen del
    /// sistema, donde Windows tiene el diario activado de serie): tiene que recoger
    /// creación, modificación, renombrado y borrado. Lleva `admin` en el nombre: el script
    /// la salta si no sois administradores.
    #[test]
    #[ignore = "prueba larga del set C; necesita administrador"]
    fn tt004_admin_diario_usn() {
        // Esta va a propósito a la carpeta temporal de Windows, que está en el volumen del
        // sistema: allí el diario está activado de serie.
        match prueba_usn(&std::env::temp_dir()) {
            Ok(p) => exigir_cuatro_cambios("volumen del sistema", &p),
            Err(e) => panic!(
                "con administrador, en el volumen del sistema, el diario debería poder leerse: {e}"
            ),
        }
    }
}
