//! Programa de prueba de TT-0.09: análisis de una carpeta con Microsoft Defender.
//!
//! ```text
//! cargo run -p atmosphere-platform --example defender -- estado
//! cargo run -p atmosphere-platform --example defender -- analizar <carpeta> [--remediar]
//! cargo run -p atmosphere-platform --example defender -- eicar [<carpeta>] [--remediar]
//! ```
//!
//! - `estado`: modo de Defender, protección en tiempo real y antivirus registrados.
//! - `analizar`: analiza la carpeta y dice "sin detecciones", "detecciones" o "no se pudo
//!   analizar". Por defecto solo informa; con `--remediar` deja que Defender actúe.
//! - `eicar`: crea una carpeta con el archivo de prueba EICAR, comprueba si Defender lo
//!   borra al escribirlo y, si sigue ahí, la analiza.
//!
//! Termina con código 0 si no hubo detecciones, 2 si las hubo y 1 si no se pudo analizar.

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use atmosphere_platform::defender::{self, Informe, Modo, Resultado};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let modo = if args.iter().any(|a| a == "--remediar") {
        Modo::Remediar
    } else {
        Modo::SoloInformar
    };
    let posicionales: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|a| !a.starts_with("--"))
        .collect();

    match posicionales.as_slice() {
        ["estado"] => mostrar_estado(),
        ["analizar", carpeta] => {
            mostrar_estado();
            informar(&defender::analizar_carpeta(Path::new(carpeta), modo))
        }
        ["eicar", resto @ ..] => {
            mostrar_estado();
            let carpeta = resto.first().map_or_else(
                || std::env::temp_dir().join("atmosphere-prueba-eicar"),
                PathBuf::from,
            );
            prueba_eicar(&carpeta, modo)
        }
        _ => {
            eprintln!(
                "Uso:\n  defender estado\n  defender analizar <carpeta> [--remediar]\n  defender eicar [<carpeta>] [--remediar]"
            );
            ExitCode::from(64)
        }
    }
}

fn mostrar_estado() -> ExitCode {
    println!("== Estado de Microsoft Defender ==");
    match defender::estado() {
        Ok(e) => {
            println!(
                "  Modo:                        {}",
                e.modo.as_deref().unwrap_or("(desconocido)")
            );
            println!(
                "  Antivirus activo:            {}",
                si_no(e.antivirus_activo)
            );
            println!("  Protección en tiempo real:   {}", si_no(e.tiempo_real));
            println!(
                "  Versión:                     {}",
                e.version.as_deref().unwrap_or("(desconocida)")
            );
            println!(
                "  Antivirus registrados:       {}",
                if e.antivirus_registrados.is_empty() {
                    "(ninguno o no disponible)".to_string()
                } else {
                    e.antivirus_registrados.join(", ")
                }
            );
        }
        Err(e) => println!("  No se pudo consultar: {e}"),
    }
    println!(
        "  MpCmdRun.exe:                {}",
        defender::localizar_mpcmdrun()
            .map_or("(no encontrado)".to_string(), |p| p.display().to_string())
    );
    println!();
    ExitCode::SUCCESS
}

fn si_no(v: Option<bool>) -> &'static str {
    match v {
        Some(true) => "sí",
        Some(false) => "no",
        None => "(desconocido)",
    }
}

fn prueba_eicar(carpeta: &Path, modo: Modo) -> ExitCode {
    println!("== Prueba EICAR en {} ==", carpeta.display());
    if let Err(e) = std::fs::create_dir_all(carpeta) {
        println!("  No se pudo crear la carpeta: {e}");
        return ExitCode::from(1);
    }
    let archivo = carpeta.join("eicar.com");
    match std::fs::write(&archivo, defender::contenido_eicar()) {
        Ok(()) => println!("  Archivo EICAR escrito: {}", archivo.display()),
        Err(e) => println!("  Al escribir el archivo EICAR, el sistema lo impidió: {e}"),
    }
    // La protección en tiempo real suele actuar en milisegundos; se da margen.
    std::thread::sleep(Duration::from_secs(3));
    let sigue = archivo.exists();
    println!(
        "  Tres segundos después, el archivo {}",
        if sigue {
            "sigue ahí"
        } else {
            "ya NO existe (lo eliminó la protección en tiempo real)"
        }
    );
    if !sigue {
        println!("  Se analiza igualmente la carpeta, ahora sin el archivo:");
    }
    println!();
    let codigo = informar(&defender::analizar_carpeta(carpeta, modo));
    println!(
        "\nTras el análisis, el archivo EICAR {}.",
        if archivo.exists() {
            "sigue en la carpeta"
        } else {
            "ya no está en la carpeta"
        }
    );
    codigo
}

fn informar(inf: &Informe) -> ExitCode {
    println!("== Análisis ==");
    if let Some(p) = &inf.programa {
        println!("  Programa:       {}", p.display());
    }
    println!(
        "  Código salida:  {}",
        inf.codigo_salida
            .map_or("(ninguno)".to_string(), |c| format!("{c} ({c:#010x})"))
    );
    println!("  Duración:       {:.2} s", inf.duracion.as_secs_f64());
    if !inf.salida.trim().is_empty() {
        println!("  --- salida de MpCmdRun.exe ---");
        for l in inf.salida.lines().filter(|l| !l.trim().is_empty()) {
            println!("  | {l}");
        }
        println!("  ------------------------------");
    }
    match &inf.resultado {
        Resultado::SinDetecciones => {
            println!("RESULTADO: sin detecciones");
            ExitCode::SUCCESS
        }
        Resultado::Detecciones(lista) => {
            println!("RESULTADO: DETECCIONES ({})", lista.len());
            for d in lista {
                println!("  - {}", d.amenaza);
                for a in &d.archivos {
                    println!("      {a}");
                }
            }
            ExitCode::from(2)
        }
        Resultado::NoAnalizado { motivo } => {
            println!("RESULTADO: NO SE PUDO ANALIZAR — {motivo}");
            ExitCode::from(1)
        }
    }
}
