//! Prueba a mano de D-58 con programas de verdad (Word, Excel, un lector de PDF…).
//!
//! ```text
//! cargo run -p atmosphere-platform --example enlace -- preparar <archivo>
//!     Crea junto al archivo un enlace duro (no ocupa espacio) y una copia de referencia.
//! (abrir el archivo con su programa, cambiar algo, guardar y cerrar)
//! cargo run -p atmosphere-platform --example enlace -- comprobar <archivo>
//!     Dice si el enlace conserva la versión anterior, y borra el enlace y la copia.
//! ```
//!
//! Usad una COPIA de un documento, no un original: es una prueba.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use atmosphere_platform::enlace::{self, Resultado};

fn auxiliar(archivo: &Path, que: &str) -> PathBuf {
    let nombre = archivo.file_name().unwrap_or_default().to_string_lossy();
    archivo.with_file_name(format!("atm-{que}-{nombre}"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(orden), Some(archivo)) = (args.first(), args.get(1).map(PathBuf::from)) else {
        eprintln!("uso: enlace preparar|comprobar <archivo>");
        return ExitCode::from(2);
    };
    let (en, copia) = (auxiliar(&archivo, "enlace"), auxiliar(&archivo, "copia"));
    let r = match orden.as_str() {
        "preparar" => fs::copy(&archivo, &copia)
            .and_then(|_| enlace::crear(&archivo, &en))
            .map(|()| {
                println!("Enlace creado: {}", en.display());
                println!("Ahora abre el archivo con su programa, cambia algo, guarda y cierra.");
                println!("Después: enlace comprobar \"{}\"", archivo.display());
            }),
        "comprobar" => fs::read(&copia)
            .and_then(|anterior| enlace::comprobar(&archivo, &en, &anterior))
            .map(|res| {
                match res {
                    Resultado::Conservada => println!(
                        "CONSERVADA: el programa guardó con un archivo nuevo y el enlace \
                         mantiene la versión anterior, sin haberla copiado."
                    ),
                    Resultado::Perdida => println!(
                        "PERDIDA: el programa escribió encima del mismo archivo; el enlace \
                         tiene ya el contenido nuevo."
                    ),
                    Resultado::SinCambios => {
                        println!("SIN CAMBIOS: el archivo es igual que al preparar. ¿Se guardó?")
                    }
                    Resultado::Otro => {
                        println!("OTRO: el enlace no tiene ni la versión anterior ni la actual.")
                    }
                }
                let _ = fs::remove_file(&en);
                let _ = fs::remove_file(&copia);
            }),
        _ => {
            eprintln!("orden desconocida: {orden}");
            return ExitCode::from(2);
        }
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
