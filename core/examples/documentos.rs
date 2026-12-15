//! Medida de cómo guardar las versiones de los documentos (set F de la fase 1, HU-1.16, D-79).
//!
//! ```text
//! cargo run --release -p atmosphere-core --example documentos -- <carpeta> [--medios 16,64] [--salida informe.md]
//! ```
//!
//! `<carpeta>` puede ser la carpeta compartida, la raíz del disco o la carpeta interna de un
//! espacio: se busca `.atmosphere` hacia arriba y se miden todos sus espacios. Solo lee: abre
//! la base de datos en modo lectura y sin migrarla, así que se puede usar con la app abierta.
//!
//! Para cada documento (categoría `binario`, sin los sospechosos) lee las versiones que se
//! conservan y calcula cuánto ocuparían de tres formas:
//!
//! - **Enteros** (lo de ahora, `D-58`): la actual no cuesta nada (es el propio archivo, con
//!   un enlace duro); cada versión anterior ocupa su tamaño entero.
//! - **Bloques al llegar:** cada versión se trocea con FastCDC y se comprime con zstd en
//!   cuanto aparece; los bloques repetidos entre versiones se guardan una vez. La actual
//!   también ocupa, pero nada se pierde si un programa escribe encima del archivo.
//! - **Enlace y bloques al sustituirse:** la actual sigue siendo un enlace (gratis) y, cuando
//!   llega otra, la anterior pasa a bloques. Ocupa lo de las anteriores, pero se pierde igual
//!   que «Enteros» si el programa escribe encima.
//!
//! Además cuenta las versiones **perdidas** (el programa escribió encima del enlace) y las
//! **purgadas** (más de `binary_versions_kept`), que no se pueden medir.

#![allow(clippy::unwrap_used, clippy::print_stdout, clippy::print_stderr)]

use std::collections::{BTreeMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use atmosphere_core::almacen::{compresor, preparar, Almacen, Huella, Lectura, Parametros};
use atmosphere_core::espacio::{Lector, ARCHIVO_SPACE, CARPETA_INTERNA};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match ejecutar(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

type R<T> = Result<T, Box<dyn std::error::Error>>;

fn ejecutar(args: &[String]) -> R<()> {
    let mut carpeta: Option<PathBuf> = None;
    let mut medios: Option<Vec<usize>> = None;
    let mut salida: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--medios" => {
                i += 1;
                let v = args.get(i).ok_or("falta el valor de --medios")?;
                medios = Some(
                    v.split(',')
                        .map(|x| x.trim().parse::<usize>().map(|kb| kb * 1024))
                        .collect::<Result<_, _>>()
                        .map_err(|_| "--medios: tamaños en KB separados por comas")?,
                );
            }
            "--salida" => {
                i += 1;
                salida = Some(PathBuf::from(
                    args.get(i).ok_or("falta el valor de --salida")?,
                ));
            }
            "-h" | "--help" => {
                println!("uso: documentos <carpeta> [--medios 16,64] [--salida informe.md]");
                return Ok(());
            }
            otro if carpeta.is_none() => carpeta = Some(PathBuf::from(otro)),
            otro => return Err(format!("argumento de más: {otro}").into()),
        }
        i += 1;
    }
    let carpeta =
        carpeta.ok_or("uso: documentos <carpeta> [--medios 16,64] [--salida informe.md]")?;
    let espacios = buscar_espacios(&carpeta)?;
    if espacios.is_empty() {
        return Err(format!(
            "no encuentro ningún espacio en {} ni en un «{CARPETA_INTERNA}» por encima",
            carpeta.display()
        )
        .into());
    }

    let mut informe = String::new();
    writeln!(informe, "# Medida de versiones de documentos\n")?;
    writeln!(
        informe,
        "- **Enteros (ahora):** la actual no ocupa (es tu archivo); cada anterior, su tamaño entero.\n\
         - **Bloques al llegar:** cada versión en bloques comprimidos en cuanto aparece; lo repetido \
         entre versiones, una vez. Ocupa también la actual, pero no se pierde nada si el programa \
         escribe encima del archivo.\n\
         - **Enlace y bloques al sustituirse:** la actual no ocupa; al llegar otra, la anterior pasa \
         a bloques. Se pierde igual que «Enteros» si el programa escribe encima.\n\
         - **Perdidas al escribir encima:** versiones que el programa sobrescribió en el mismo \
         archivo; con «Enteros» no se pueden recuperar.\n"
    )?;
    for interna in &espacios {
        println!("== Espacio {}", interna.display());
        medir_espacio(interna, medios.as_deref(), &mut informe)?;
    }
    println!("\n{informe}");
    if let Some(s) = salida {
        std::fs::write(&s, &informe)?;
        println!("Informe guardado en {}", s.display());
    }
    Ok(())
}

/// Las carpetas internas de los espacios: la propia carpeta si es una, o las de
/// `.atmosphere` buscando hacia arriba desde `desde`.
fn buscar_espacios(desde: &Path) -> R<Vec<PathBuf>> {
    if desde.join(ARCHIVO_SPACE).is_file() {
        return Ok(vec![desde.to_path_buf()]);
    }
    let mut actual = Some(desde);
    while let Some(c) = actual {
        let raiz = c.join(CARPETA_INTERNA);
        if raiz.is_dir() {
            let mut v: Vec<PathBuf> = std::fs::read_dir(&raiz)?
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.join(ARCHIVO_SPACE).is_file())
                .collect();
            v.sort();
            return Ok(v);
        }
        actual = c.parent();
    }
    Ok(Vec::new())
}

/// Una versión que se conserva y se puede leer.
struct Conservada {
    numero: i64,
    huella: Huella,
    guardado: String,
    tamano: u64,
    actual: bool,
}

/// Lo de un documento.
struct Documento {
    ruta: String,
    tipo: String,
    total: usize,
    conservadas: Vec<Conservada>,
    perdidas: usize,
    purgadas: usize,
    ilegibles: usize,
}

fn medir_espacio(interna: &Path, medios: Option<&[usize]>, informe: &mut String) -> R<()> {
    let lector = Lector::solo_lectura(interna)?;
    let mut lectura = Almacen::para_leer(interna)?;
    let base = lectura.parametros();
    let medios: Vec<usize> = medios.map_or_else(|| vec![base.medio], <[usize]>::to_vec);

    let documentos = documentos(&lector, &mut lectura)?;
    writeln!(informe, "## Espacio `{}`\n", interna.display())?;
    if documentos.is_empty() {
        writeln!(
            informe,
            "Sin documentos con versiones (categoría binario, no sospechosos).\n"
        )?;
        return Ok(());
    }

    // Cada versión que se conserva, leída una vez y guardada en memoria (son documentos;
    // los de más de 50 MB no se leen).
    const MAXIMO: u64 = 50 * 1024 * 1024;
    let mut contenidos: BTreeMap<Huella, Vec<u8>> = BTreeMap::new();
    for d in &documentos {
        for v in &d.conservadas {
            if v.tamano <= MAXIMO && !contenidos.contains_key(&v.huella) {
                contenidos.insert(v.huella, lectura.contenido(&v.huella, &v.guardado)?);
            }
        }
    }

    writeln!(
        informe,
        "Bloques del espacio: medio {} KB (mín. {} KB, máx. {} KB), zstd nivel {}.\n",
        base.medio / 1024,
        base.minimo / 1024,
        base.maximo / 1024,
        base.nivel_zstd
    )?;
    writeln!(informe, "### Versiones\n")?;
    writeln!(
        informe,
        "| Documento | Tipo | Versiones | Se conservan | Perdidas al escribir encima | Purgadas | Ilegibles |"
    )?;
    writeln!(informe, "|---|---|--:|--:|--:|--:|--:|")?;
    for d in &documentos {
        writeln!(
            informe,
            "| {} | {} | {} | {} | {} | {} | {} |",
            d.ruta,
            d.tipo,
            d.total,
            d.conservadas.len(),
            d.perdidas,
            d.purgadas,
            d.ilegibles
        )?;
    }
    writeln!(informe)?;

    for medio in medios {
        let param = Parametros::con_medio(medio);
        param.validar()?;
        let param = Parametros {
            nivel_zstd: base.nivel_zstd,
            ..param
        };
        writeln!(informe, "### Bloques de {} KB de media\n", medio / 1024)?;
        writeln!(
            informe,
            "| Documento | Tamaño actual | Enteros (ahora) | Bloques al llegar | Enlace y bloques al sustituirse | Bloques nuevos por versión |"
        )?;
        writeln!(informe, "|---|--:|--:|--:|--:|---|")?;
        let mut tot = [0u64; 4];
        let mut bytes_leidos = 0u64;
        let empezo = Instant::now();
        let mut comp = compresor(&param)?;
        for d in &documentos {
            // De la más antigua a la más reciente, como llegarían.
            let mut vistos: HashSet<Huella> = HashSet::new();
            let mut vistos_anteriores: HashSet<Huella> = HashSet::new();
            let (mut enteros, mut bloques, mut mixto) = (0u64, 0u64, 0u64);
            let mut por_version = Vec::new();
            let mut tam_actual = 0u64;
            for v in d.conservadas.iter().rev() {
                let Some(datos) = contenidos.get(&v.huella) else {
                    por_version.push(format!("v{}: >50 MB", v.numero));
                    continue;
                };
                bytes_leidos += datos.len() as u64;
                let p = preparar(datos.as_slice(), &param, &mut comp)?;
                let mut nuevos = 0u64;
                let mut nuevos_anteriores = 0u64;
                for b in &p.bloques {
                    let bytes = b.bytes_en_paquete();
                    if bytes > 0 && vistos.insert(b.huella) {
                        nuevos += bytes;
                    }
                    if !v.actual && bytes > 0 && vistos_anteriores.insert(b.huella) {
                        nuevos_anteriores += bytes;
                    }
                }
                bloques += nuevos;
                mixto += nuevos_anteriores;
                if v.actual {
                    tam_actual = v.tamano;
                } else {
                    enteros += v.tamano;
                }
                por_version.push(format!("v{}: {}", v.numero, legible(nuevos)));
            }
            tot[0] += tam_actual;
            tot[1] += enteros;
            tot[2] += bloques;
            tot[3] += mixto;
            writeln!(
                informe,
                "| {} | {} | {} | {} | {} | {} |",
                d.ruta,
                legible(tam_actual),
                legible(enteros),
                legible(bloques),
                legible(mixto),
                por_version.join(", ")
            )?;
        }
        writeln!(
            informe,
            "| **Total** | **{}** | **{}** | **{}** | **{}** | |",
            legible(tot[0]),
            legible(tot[1]),
            legible(tot[2]),
            legible(tot[3])
        )?;
        let seg = empezo.elapsed().as_secs_f64().max(0.001);
        writeln!(
            informe,
            "\nTroceado y compresión: {} en {:.2} s ({:.0} MB/s).\n",
            legible(bytes_leidos),
            seg,
            bytes_leidos as f64 / 1_048_576.0 / seg
        )?;
        println!("   bloques de {} KB medidos", medio / 1024);
    }
    Ok(())
}

/// Los documentos del espacio con sus versiones.
fn documentos(lector: &Lector, lectura: &mut Lectura) -> R<Vec<Documento>> {
    let conn = lector.conexion();
    let mut st = conn.prepare(
        "SELECT DISTINCT v.file_id FROM versions v JOIN entries e ON e.file_id = v.file_id
          WHERE e.deleted = 0 AND e.kind = 'archivo' AND v.category = 'binario'
            AND (v.mime IS NULL OR v.mime NOT LIKE 'sospechoso:%')",
    )?;
    let ids: Vec<Vec<u8>> = st
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let mut out = Vec::new();
    for id in ids {
        let Ok(id16) = <[u8; 16]>::try_from(id.as_slice()) else {
            continue;
        };
        let ruta = lector
            .camino(&id16)?
            .map(|c| {
                c.iter()
                    .skip(1)
                    .map(|(_, n)| n.as_str())
                    .collect::<Vec<_>>()
                    .join("/")
            })
            .unwrap_or_else(|| "?".into());
        let tipo: String = conn
            .query_row(
                "SELECT coalesce(mime, '') FROM versions WHERE file_id = ?1
                  ORDER BY version_no DESC LIMIT 1",
                [&id],
                |r| r.get(0),
            )
            .unwrap_or_default();
        let versiones = lector.versiones(&id16)?;
        let purgadas = lector
            .eventos(&id16)?
            .iter()
            .filter(|e| e.accion == "purgar")
            .count();
        let ninguna = versiones.iter().filter(|v| v.guardado == "none").count();
        let mut d = Documento {
            ruta,
            tipo,
            total: versiones.len(),
            conservadas: Vec::new(),
            perdidas: ninguna.saturating_sub(purgadas),
            purgadas,
            ilegibles: 0,
        };
        for v in versiones {
            let Some(h) = v.huella else { continue };
            if !v.conservada || v.categoria != "binario" {
                continue;
            }
            // Un enlace de `whole\` reescrito fuera ya no es esa versión.
            let mut nada = std::io::sink();
            if lectura.escribir(&h, &v.guardado, &mut nada).is_err() {
                d.ilegibles += 1;
                continue;
            }
            d.conservadas.push(Conservada {
                numero: v.numero,
                huella: h,
                guardado: v.guardado,
                tamano: v.tamano,
                actual: v.actual,
            });
        }
        out.push(d);
    }
    out.sort_by(|a, b| a.ruta.cmp(&b.ruta));
    Ok(out)
}

fn legible(b: u64) -> String {
    let b = b as f64;
    if b >= 1_048_576.0 {
        format!("{:.1} MB", b / 1_048_576.0)
    } else if b >= 1024.0 {
        format!("{:.0} KB", b / 1024.0)
    } else {
        format!("{b:.0} B")
    }
}
