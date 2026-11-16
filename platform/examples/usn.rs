//! Programa de prueba de TT-0.04: ¿sirve el diario USN de NTFS para saber qué cambió con
//! la app cerrada?
//!
//! ```text
//! cargo run -p atmosphere-platform --example usn -- estado <carpeta>
//! cargo run -p atmosphere-platform --example usn -- marcar <carpeta>
//! cargo run -p atmosphere-platform --example usn -- cambios <carpeta>
//! cargo run -p atmosphere-platform --example usn -- prueba <carpeta>
//! ```
//!
//! - `estado`: si se puede leer el diario del volumen, con qué acceso, y sus datos.
//! - `marcar`: guarda el punto de partida en `%TEMP%\atm-usn-marca.txt`. Después se cierra
//!   el programa y se hacen cambios con el Explorador.
//! - `cambios`: lista lo ocurrido en la carpeta desde la marca.
//! - `prueba`: lo hace todo solo: marca, crea, modifica, renombra y borra en una subcarpeta
//!   `atm-usn-prueba`, y comprueba que el diario lo recoge.
//!
//! Probadlo dos veces: desde una consola normal y desde una "como administrador".

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use atmosphere_platform::usn::{self, Acceso, Lectura, Marca};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["estado", c] => estado(Path::new(c)),
        ["marcar", c] => marcar(Path::new(c)),
        ["cambios", c] => cambios(Path::new(c)),
        ["prueba", c] => prueba(Path::new(c)),
        _ => {
            eprintln!(
                "Uso:\n  usn estado <carpeta>\n  usn marcar <carpeta>\n  usn cambios <carpeta>\n  \
                 usn prueba <carpeta>"
            );
            ExitCode::from(64)
        }
    }
}

fn archivo_marca() -> PathBuf {
    std::env::temp_dir().join("atm-usn-marca.txt")
}

fn nombre_acceso(a: Acceso) -> &'static str {
    match a {
        Acceso::Volumen => "abriendo el volumen (con permisos de administrador)",
        Acceso::SinPrivilegios => "sin privilegios, a través de la carpeta",
    }
}

fn explicar(e: &std::io::Error) {
    println!("No se pudo leer el diario: {e}");
    if e.raw_os_error() == Some(1179) {
        println!(
            "  (Este volumen no tiene el diario USN activado. Windows solo lo activa de serie en \
             algunos volúmenes; activarlo exige administrador: fsutil usn createjournal.)"
        );
    }
    if e.raw_os_error() == Some(5) {
        println!(
            "  (Acceso denegado: sin permisos de administrador Windows no deja usar el diario \
             por esta vía.)"
        );
    }
}

fn estado(carpeta: &Path) -> ExitCode {
    match usn::consultar(carpeta) {
        Ok((d, a)) => {
            println!("Diario leído {}", nombre_acceso(a));
            println!("  Identificador: {}", d.id);
            println!("  Primer USN conservado: {}", d.primero);
            println!("  Siguiente USN: {}", d.siguiente);
            println!(
                "  Tamaño máximo: {:.1} MB · ocupado ahora: {:.1} MB aprox.",
                d.tamano_max as f64 / 1_048_576.0,
                (d.siguiente - d.primero) as f64 / 1_048_576.0
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            explicar(&e);
            ExitCode::FAILURE
        }
    }
}

fn marcar(carpeta: &Path) -> ExitCode {
    match usn::marcar(carpeta) {
        Ok(m) => match std::fs::write(archivo_marca(), m.a_texto()) {
            Ok(()) => {
                println!(
                    "Marca guardada en {} (USN {}, {} carpetas). Cerrad el programa, haced \
                     cambios y ejecutad `usn cambios`.",
                    archivo_marca().display(),
                    m.usn,
                    m.carpetas.len()
                );
                ExitCode::SUCCESS
            }
            Err(e) => {
                println!("No se pudo guardar la marca: {e}");
                ExitCode::FAILURE
            }
        },
        Err(e) => {
            explicar(&e);
            ExitCode::FAILURE
        }
    }
}

fn mostrar(lectura: &Lectura, acceso: Acceso, marca_usn: i64) -> bool {
    match lectura {
        Lectura::Cambios(v) => {
            println!(
                "Diario leído {}: {} registros en la carpeta",
                nombre_acceso(acceso),
                v.len()
            );
            for c in v.iter().take(200) {
                println!(
                    "  {:>12}  {}{}  [{}]",
                    c.usn,
                    c.nombre,
                    if c.es_carpeta { "\\" } else { "" },
                    usn::describir_motivos(c.motivos)
                );
            }
            if v.len() > 200 {
                println!("  … y {} más", v.len() - 200);
            }
            true
        }
        Lectura::DiarioDistinto => {
            println!(
                "El diario se ha recreado desde la marca: no se sabe qué pasó. Escaneo completo."
            );
            false
        }
        Lectura::Recortado { primero } => {
            println!(
                "El diario ya descartó parte de lo ocurrido (conserva desde el USN {primero}, la \
                 marca era {marca_usn}). Escaneo completo."
            );
            false
        }
    }
}

fn cambios(carpeta: &Path) -> ExitCode {
    let Some(marca) = std::fs::read_to_string(archivo_marca())
        .ok()
        .and_then(|t| Marca::de_texto(&t))
    else {
        println!("No hay marca guardada. Ejecutad antes `usn marcar`.");
        return ExitCode::FAILURE;
    };
    match usn::cambios_desde(carpeta, &marca) {
        Ok((lectura, acceso)) if mostrar(&lectura, acceso, marca.usn) => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(e) => {
            explicar(&e);
            ExitCode::FAILURE
        }
    }
}

fn prueba(carpeta: &Path) -> ExitCode {
    let p = match usn::prueba_automatica(carpeta) {
        Ok(p) => p,
        Err(e) => {
            explicar(&e);
            return ExitCode::FAILURE;
        }
    };
    mostrar(&p.lectura, p.acceso, 0);
    println!(
        "\n{} registros desde la marca; {} de los archivos de la prueba; traen nombre: {}; \
         traen carpeta: {}",
        p.leidos,
        p.de_la_prueba,
        if p.con_nombre { "sí" } else { "no" },
        if p.con_carpeta { "sí" } else { "no" }
    );
    println!("Comprobado por el identificador de cada archivo:");
    for (que, ok) in &p.comprobaciones {
        println!("  [{}] {que}", if *ok { "x" } else { " " });
    }
    println!(
        "RESULTADO: {}",
        if p.correcta() {
            "el diario recoge los cuatro cambios"
        } else {
            "faltan cambios"
        }
    );
    println!(
        "(La subcarpeta {} se puede borrar.)",
        carpeta.join(usn::SUBCARPETA_PRUEBA).display()
    );
    if p.correcta() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
