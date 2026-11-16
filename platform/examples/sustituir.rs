//! Programa de prueba de TT-0.03: sustituir un archivo de forma atómica.
//!
//! ```text
//! cargo run -p atmosphere-platform --example sustituir -- mil <archivo> [--kb 64]
//! cargo run -p atmosphere-platform --example sustituir -- abierto <archivo>
//! cargo run -p atmosphere-platform --example sustituir -- muerte <archivo> [--veces 500] [--kb 4096]
//! ```
//!
//! - `mil`: sustituye el archivo mil veces seguidas y comprueba que queda la última versión.
//!   **Sobrescribe el archivo**: usad uno de prueba.
//! - `abierto`: intenta sustituir el archivo por **su mismo contenido** (no lo cambia aunque
//!   lo consiga). Abridlo antes en Word: debe fallar con "abierto en otro programa".
//! - `muerte`: un proceso hijo sustituye el archivo sin parar y este lo mata a un momento al
//!   azar, las veces indicadas. Tras cada muerte el archivo debe ser una versión completa.
//!   **Sobrescribe el archivo**: usad uno de prueba.
//!
//! Termina con código 0 si la prueba sale bien y 1 si no.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

use atmosphere_platform::sustitucion::{self, muerte, versiones, ErrorSustitucion};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let numero = |nombre: &str, defecto: u64| -> u64 {
        args.iter()
            .position(|a| a == nombre)
            .and_then(|i| args.get(i + 1))
            .and_then(|v| v.parse().ok())
            .unwrap_or(defecto)
    };
    let posicionales: Vec<&str> = {
        let mut v = Vec::new();
        let mut saltar = false;
        for a in &args {
            if saltar {
                saltar = false;
            } else if a.starts_with("--") {
                saltar = true;
            } else {
                v.push(a.as_str());
            }
        }
        v
    };
    match posicionales.as_slice() {
        ["mil", archivo] => mil(Path::new(archivo), kb(numero("--kb", 64))),
        ["abierto", archivo] => abierto(Path::new(archivo)),
        ["muerte", archivo] => prueba_muerte(
            Path::new(archivo),
            numero("--veces", 500),
            kb(numero("--kb", 4096)),
        ),
        ["hijo", archivo, desde, base] => {
            let (Ok(desde), Ok(base)) = (desde.parse(), base.parse()) else {
                return ExitCode::from(64);
            };
            match muerte::hijo(Path::new(archivo), desde, base) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("hijo: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        _ => {
            eprintln!(
                "Uso:\n  sustituir mil <archivo> [--kb 64]\n  sustituir abierto <archivo>\n  \
                 sustituir muerte <archivo> [--veces 500] [--kb 4096]"
            );
            ExitCode::from(64)
        }
    }
}

fn kb(n: u64) -> usize {
    usize::try_from(n.saturating_mul(1024)).unwrap_or(usize::MAX)
}

fn mil(archivo: &Path, base: usize) -> ExitCode {
    println!(
        "== Mil sustituciones de {} ({} KB) ==",
        archivo.display(),
        base / 1024
    );
    let inicio = Instant::now();
    let mut peor = Duration::ZERO;
    for k in 1..=1000u64 {
        let t = Instant::now();
        if let Err(e) = sustitucion::sustituir(archivo, &versiones::contenido(k, base)) {
            println!("FALLO en la sustitución {k}: {e}");
            return ExitCode::FAILURE;
        }
        peor = peor.max(t.elapsed());
    }
    let total = inicio.elapsed();
    let estado = versiones::comprobar(archivo, base);
    let huerfanos = carpeta_de(archivo)
        .and_then(|c| sustitucion::temporales_huerfanos(&c).ok())
        .map_or(0, |v| v.len());
    println!(
        "Tiempo total: {:.2} s; media {:.2} ms por sustitución; la más lenta {:.2} ms",
        total.as_secs_f64(),
        total.as_secs_f64() * 1000.0 / 1000.0,
        peor.as_secs_f64() * 1000.0
    );
    println!("Contenido final: {estado:?} (se espera Completa(1000))");
    println!("Temporales sobrantes: {huerfanos} (se espera 0)");
    if matches!(estado, Ok(versiones::Estado::Completa(1000))) && huerfanos == 0 {
        println!("RESULTADO: correcto");
        ExitCode::SUCCESS
    } else {
        println!("RESULTADO: incorrecto");
        ExitCode::FAILURE
    }
}

fn abierto(archivo: &Path) -> ExitCode {
    println!(
        "== Sustituir {} por su mismo contenido ==",
        archivo.display()
    );
    let antes = match std::fs::read(archivo) {
        Ok(d) => d,
        Err(e) => {
            println!("No se puede leer el archivo: {e}");
            return ExitCode::FAILURE;
        }
    };
    let resultado = sustitucion::sustituir(archivo, &antes);
    let despues = std::fs::read(archivo).ok();
    let intacto = despues.as_deref() == Some(antes.as_slice());
    let huerfanos = carpeta_de(archivo)
        .and_then(|c| sustitucion::temporales_huerfanos(&c).ok())
        .map_or(0, |v| v.len());
    match &resultado {
        Ok(()) => println!(
            "Se ha podido sustituir: ningún programa lo tenía bloqueado. \
             (Si estaba abierto en Word, eso es lo inesperado.)"
        ),
        Err(e) => {
            let tipo = match e {
                ErrorSustitucion::EnUso { .. } => "EN USO",
                ErrorSustitucion::SoloLectura => "SOLO LECTURA",
                ErrorSustitucion::SinCarpeta => "SIN CARPETA",
                ErrorSustitucion::Otro(_) => "OTRO",
            };
            println!("Error [{tipo}]: {e}");
        }
    }
    println!(
        "El archivo sigue intacto: {} · temporales sobrantes: {huerfanos}",
        if intacto { "sí" } else { "NO" }
    );
    if intacto && huerfanos == 0 && matches!(resultado, Err(ErrorSustitucion::EnUso { .. })) {
        println!("RESULTADO: correcto (bloqueado, error reconocible, sin pérdida)");
        ExitCode::SUCCESS
    } else if intacto && huerfanos == 0 && resultado.is_ok() {
        println!("RESULTADO: no estaba bloqueado; abridlo en Word y repetid");
        ExitCode::FAILURE
    } else {
        println!("RESULTADO: incorrecto");
        ExitCode::FAILURE
    }
}

fn prueba_muerte(archivo: &Path, veces: u64, base: usize) -> ExitCode {
    println!(
        "== Muerte a mitad: {veces} veces sobre {} ({} KB) ==",
        archivo.display(),
        base / 1024
    );
    // Cuánto tarda una sustitución, para que las muertes caigan dentro.
    let t = Instant::now();
    if let Err(e) = sustitucion::sustituir(archivo, &versiones::contenido(0, base)) {
        println!("No se puede escribir el archivo: {e}");
        return ExitCode::FAILURE;
    }
    let una = t.elapsed();
    let espera_max = Duration::from_millis(60) + una * 3;
    println!(
        "Una sustitución tarda {:.1} ms; se mata al hijo entre 5 y {} ms después de lanzarlo",
        una.as_secs_f64() * 1000.0,
        espera_max.as_millis()
    );
    let exe = match std::env::current_exe() {
        Ok(e) => e,
        Err(e) => {
            println!("No se encuentra el propio programa: {e}");
            return ExitCode::FAILURE;
        }
    };
    let ruta = archivo.to_path_buf();
    let inf = muerte::bucle(
        archivo,
        veces,
        base,
        Duration::from_millis(5),
        espera_max,
        |desde| {
            Command::new(&exe)
                .arg("hijo")
                .arg(&ruta)
                .arg(desde.to_string())
                .arg(base.to_string())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
        },
    );
    let inf = match inf {
        Ok(i) => i,
        Err(e) => {
            println!("La prueba no pudo completarse: {e}");
            return ExitCode::FAILURE;
        }
    };
    println!("Muertes: {}", inf.muertes);
    println!(
        "Versión completa tras la muerte: {} · de ellas, el hijo había llegado a sustituir: {}",
        inf.completas, inf.avanzo
    );
    println!(
        "Archivo vacío, ausente o a medias: {} (se espera 0)",
        inf.fallos
    );
    for d in inf.detalle_fallos.iter().take(20) {
        println!("  {d}");
    }
    println!(
        "Temporales que quedaron tras alguna muerte: {} (esperable: el hijo murió antes de \
         renombrar; se borran)",
        inf.temporales_sobrantes
    );
    println!("Tiempo total: {:.1} s", inf.duracion.as_secs_f64());
    if inf.fallos == 0 && inf.completas == veces && inf.avanzo > 0 {
        println!("RESULTADO: correcto");
        ExitCode::SUCCESS
    } else if inf.avanzo == 0 {
        println!("RESULTADO: no concluyente (el hijo nunca llegó a sustituir; subid las esperas)");
        ExitCode::FAILURE
    } else {
        println!("RESULTADO: incorrecto");
        ExitCode::FAILURE
    }
}

fn carpeta_de(archivo: &Path) -> Option<PathBuf> {
    let p = archivo.parent()?;
    Some(if p.as_os_str().is_empty() {
        PathBuf::from(".")
    } else {
        p.to_path_buf()
    })
}
