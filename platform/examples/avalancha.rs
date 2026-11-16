//! Programa de prueba de TT-0.04: vigilar una carpeta mientras cambian 200 000 archivos.
//!
//! ```text
//! cargo run --release -p atmosphere-platform --example avalancha -- <carpeta-nueva>
//!     [--operaciones 200000] [--segundos 60] [--bufer-kb 64] [--carpetas 200] [--conservar]
//! ```
//!
//! La carpeta no debe existir o debe estar vacía. El programa:
//!
//! 1. Empieza a vigilarla con `ReadDirectoryChangesW` y el búfer indicado.
//! 2. Lanza el generador: crea, modifica y borra archivos hasta sumar las operaciones, en
//!    el tiempo indicado.
//! 3. Espera a que dejen de llegar avisos y para el vigilante.
//! 4. Corrige su lista solo con las rutas avisadas y la compara con la carpeta: las
//!    diferencias son lo que se habría perdido sin reescanear.
//! 5. Si Windows avisó de un desbordamiento, reescanea la carpeta y vuelve a comparar.
//!
//! Al final borra la carpeta, salvo con `--conservar`. Termina con código 0 si la lista
//! final coincide exactamente con la carpeta.

use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    imp::ejecutar(&args)
}

#[cfg(not(windows))] // comprobar-no
mod imp {
    use std::process::ExitCode;

    pub fn ejecutar(_: &[String]) -> ExitCode {
        eprintln!("Esta prueba usa ReadDirectoryChangesW y solo funciona en Windows.");
        ExitCode::FAILURE
    }
}

#[cfg(windows)] // comprobar
mod imp {
    use std::path::PathBuf;
    use std::process::ExitCode;
    use std::time::{Duration, Instant};

    use atmosphere_platform::vigilancia::generador::Plan;
    use atmosphere_platform::vigilancia::windows::medir_avalancha;

    fn numero(args: &[String], nombre: &str, defecto: u64) -> u64 {
        args.iter()
            .position(|a| a == nombre)
            .and_then(|i| args.get(i + 1))
            .and_then(|v| v.parse().ok())
            .unwrap_or(defecto)
    }

    pub fn ejecutar(args: &[String]) -> ExitCode {
        let Some(carpeta) = args.first().filter(|a| !a.starts_with("--")) else {
            eprintln!(
                "Uso: avalancha <carpeta-nueva> [--operaciones 200000] [--segundos 60] \
                 [--bufer-kb 64] [--carpetas 200] [--conservar]"
            );
            return ExitCode::from(64);
        };
        let carpeta = PathBuf::from(carpeta);
        let plan = Plan {
            operaciones: numero(args, "--operaciones", 200_000),
            duracion: Duration::from_secs(numero(args, "--segundos", 60)),
            carpetas: u32::try_from(numero(args, "--carpetas", 200)).unwrap_or(200),
            semilla: 2026,
            tam_max: 4096,
        };
        let bufer = usize::try_from(numero(args, "--bufer-kb", 64) * 1024).unwrap_or(64 * 1024);
        println!(
            "== Avalancha: {} operaciones en {} s sobre {} ==",
            plan.operaciones,
            plan.duracion.as_secs(),
            carpeta.display()
        );
        let resultado = medir_avalancha(&carpeta, &plan, bufer);
        if !args.iter().any(|a| a == "--conservar") && carpeta.exists() {
            let t = Instant::now();
            match std::fs::remove_dir_all(&carpeta) {
                Ok(()) => println!(
                    "(Carpeta de prueba borrada en {:.1} s.)",
                    t.elapsed().as_secs_f64()
                ),
                Err(e) => println!("No se pudo borrar la carpeta de prueba: {e}"),
            }
        }
        match resultado {
            Ok(m) => {
                println!("{m}");
                if m.correcta() {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                }
            }
            Err(e) => {
                println!("La prueba no pudo completarse: {e}");
                ExitCode::FAILURE
            }
        }
    }
}
