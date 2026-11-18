//! Herramienta de prueba del almacén por bloques (TT-0.05, set D de la fase 0).
//!
//! ```text
//! cargo run --release -p atmosphere-core --example almacen -- <orden> …
//!
//!   medir <carpeta> [--almacen DIR] [--medios 16,64,256] [--nivel 3] [--paquete-mb 128]
//!         [--umbral-mb 50] [--conservar] [--salida informe.md]
//!       Guarda cada archivo de <carpeta> (versión 1), le aplica en memoria dos cambios
//!       pequeños simulados (versiones 2 y 3), mide cuánto crece el almacén por tipo de
//!       archivo y la velocidad, y reconstruye todo comprobando las huellas. Una pasada por
//!       cada tamaño medio de bloque (en KB). La carpeta NO se modifica.
//!       --almacen elige dónde crear los almacenes (otro disco, p. ej. uno mecánico).
//!
//!   corpus <carpeta> [--escala 1]
//!       Crea archivos sintéticos de varios tipos (código, texto, CSV, JSON, .docx, .xlsx,
//!       PDF, PSD, una foto) para medir sin archivos reales.
//!
//!   millon [--almacen DIR] [--bloques 1000000] [--min 512] [--max 4096]
//!       Compara paquetes, un archivo por bloque y BLOB en SQLite con los mismos bloques.
//!
//!   crear <almacen> [--medio 64]           Crea un almacén vacío.
//!   guardar <almacen> <archivo|carpeta>…    Guarda (en lotes de 64 MB) y apunta los nombres.
//!   verificar <almacen>                     Lee todos los bloques; dice qué está dañado y a
//!                                           qué archivos afecta. Sale con 3 si hay daños.
//!   reconstruir <almacen> <huella> <destino>
//!   estropear <almacen> [--bloque N]        Cambia un byte de un bloque (para la prueba 4).
//!   info <almacen>                          Cifras del almacén.
//! ```

#![allow(clippy::unwrap_used)]

#[path = "../tests/comun/medicion.rs"]
mod medicion;

use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use atmosphere_core::almacen::{
    de_hex, hex, variantes, Almacen, Huella, Parametros, CABECERA_REGISTRO,
};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match ejecutar(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Argumentos: posicionales y `--opción valor` / `--bandera`.
struct Args {
    pos: Vec<String>,
    op: HashMap<String, String>,
}

impl Args {
    fn de(v: &[String], banderas: &[&str]) -> Args {
        let mut a = Args {
            pos: Vec::new(),
            op: HashMap::new(),
        };
        let mut i = 0;
        while i < v.len() {
            if let Some(k) = v[i].strip_prefix("--") {
                if banderas.contains(&k) {
                    a.op.insert(k.into(), "sí".into());
                } else {
                    a.op.insert(k.into(), v.get(i + 1).cloned().unwrap_or_default());
                    i += 1;
                }
            } else {
                a.pos.push(v[i].clone());
            }
            i += 1;
        }
        a
    }
    fn num<T: std::str::FromStr>(&self, k: &str, def: T) -> Result<T, String> {
        match self.op.get(k) {
            None => Ok(def),
            Some(v) => v
                .parse()
                .map_err(|_| format!("--{k}: valor no válido '{v}'")),
        }
    }
    fn ruta(&self, k: &str, def: PathBuf) -> PathBuf {
        self.op.get(k).map_or(def, PathBuf::from)
    }
    fn pos(&self, i: usize, que: &str) -> Result<&str, String> {
        self.pos
            .get(i)
            .map(String::as_str)
            .ok_or_else(|| format!("falta {que}"))
    }
}

fn ejecutar(v: &[String]) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let Some(orden) = v.first() else {
        println!(
            "{}",
            include_str!("almacen.rs")
                .lines()
                .take(30)
                .collect::<Vec<_>>()
                .join("\n")
        );
        return Ok(ExitCode::from(2));
    };
    let a = Args::de(&v[1..], &["conservar"]);
    match orden.as_str() {
        "medir" => medir(&a),
        "corpus" => {
            let dir = PathBuf::from(a.pos(0, "la carpeta")?);
            medicion::generar_corpus(&dir, a.num("escala", 1)?)?;
            println!("Corpus creado en {}", dir.display());
            Ok(ExitCode::SUCCESS)
        }
        "millon" => millon(&a),
        "crear" => {
            let p = Parametros::con_medio(a.num::<usize>("medio", 64)? * 1024);
            Almacen::crear(Path::new(a.pos(0, "el almacén")?), p)?;
            println!("Almacén creado: {p:?}");
            Ok(ExitCode::SUCCESS)
        }
        "guardar" => guardar(&a),
        "verificar" => verificar(&a),
        "reconstruir" => {
            let (mut alm, _) = Almacen::abrir(Path::new(a.pos(0, "el almacén")?))?;
            let h = de_hex(a.pos(1, "la huella")?).ok_or("huella no válida")?;
            let mut f = fs::File::create(a.pos(2, "el destino")?)?;
            let n = alm.reconstruir(&h, &mut f)?;
            println!("{n} bytes reconstruidos y comprobados");
            Ok(ExitCode::SUCCESS)
        }
        "estropear" => estropear(&a),
        "info" => {
            let (alm, ap) = Almacen::abrir(Path::new(a.pos(0, "el almacén")?))?;
            informar_apertura(&ap);
            println!("{:?}\n{:#?}", alm.parametros(), alm.estadisticas()?);
            Ok(ExitCode::SUCCESS)
        }
        otra => Err(format!("orden desconocida: {otra}").into()),
    }
}

fn informar_apertura(ap: &atmosphere_core::almacen::Apertura) {
    for (p, b) in &ap.recortes {
        println!(
            "Paquete {p} recortado al último punto confirmado: {b} bytes sin confirmar quitados"
        );
    }
}

fn por_defecto(nombre: &str) -> PathBuf {
    atmosphere_core::pruebas::raiz().join(format!("{nombre}-{}", std::process::id()))
}

fn medir(a: &Args) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let carpeta = PathBuf::from(a.pos(0, "la carpeta")?);
    let base = a.ruta("almacen", por_defecto("set-d-medir"));
    let medios: Vec<usize> =
        a.op.get("medios")
            .map_or("16,64,256", String::as_str)
            .split(',')
            .map(|x| x.trim().parse::<usize>().map(|k| k * 1024))
            .collect::<Result<_, _>>()?;
    let umbral = a.num::<u64>("umbral-mb", 50)? * 1024 * 1024;
    let mut salida = format!(
        "# Medición del almacén\n\nCarpeta: `{}` · almacenes en `{}`\n\n",
        carpeta.display(),
        base.display()
    );
    let mut resumen = String::from(
        "| Medio | v1 almacén | Crece v2 | Crece v3 | Bloques | Índice | MB/s v1 | Ida y vuelta |\n|---|---|---|---|---|---|---|---|\n",
    );
    let mut fallos = 0;
    for medio in medios {
        let p = Parametros {
            nivel_zstd: a.num("nivel", 3)?,
            tam_paquete: a.num::<u64>("paquete-mb", 128)? * 1024 * 1024,
            ..Parametros::con_medio(medio)
        };
        let dir = base.join(format!("medio-{}k", medio / 1024));
        println!("\n== Tamaño medio {} KB ==", medio / 1024);
        let inf = medicion::medir(&carpeta, &dir, p, umbral, |m| println!("  {m}"))?;
        let t = medicion::tabla(&inf);
        println!("\n{t}");
        for f in &inf.fallos {
            println!("  FALLO: {f}");
        }
        for (f, e) in &inf.ilegibles {
            println!("  no se pudo leer {}: {e}", f.display());
        }
        fallos += inf.fallos.len();
        salida.push_str(&t);
        salida.push('\n');
        let (v1, v2, v3) = inf
            .filas
            .values()
            .fold((0, 0, 0), |(a, b, c), f| (a + f.v1, b + f.v2, c + f.v3));
        resumen.push_str(&format!(
            "| {} KB | {:.1} MB | {:.2} MB | {:.2} MB | {} | {:.1} MB | {:.1} | {}/{} |\n",
            medio / 1024,
            v1 as f64 / 1_048_576.0,
            v2 as f64 / 1_048_576.0,
            v3 as f64 / 1_048_576.0,
            inf.estadisticas.bloques,
            inf.estadisticas.bytes_indice as f64 / 1_048_576.0,
            inf.bytes_v1 as f64 / 1_048_576.0 / inf.tiempo_v1.as_secs_f64().max(1e-9),
            inf.comprobados,
            inf.contenidos,
        ));
        if !a.op.contains_key("conservar") {
            fs::remove_dir_all(&dir)?;
        }
    }
    println!("\n== Resumen ==\n\n{resumen}");
    salida.push_str("## Resumen\n\n");
    salida.push_str(&resumen);
    if let Some(f) = a.op.get("salida") {
        fs::write(f, &salida)?;
        println!("Informe escrito en {f}");
    }
    if !a.op.contains_key("conservar") {
        let _ = fs::remove_dir(&base);
    }
    Ok(if fallos == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

fn millon(a: &Args) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let dir = a.ruta("almacen", por_defecto("set-d-millon"));
    let e = variantes::Encargo {
        bloques: a.num("bloques", 1_000_000)?,
        min: a.num("min", 512)?,
        max: a.num("max", 4096)?,
        ..variantes::Encargo::default()
    };
    println!(
        "{} bloques de {}-{} bytes en {}",
        e.bloques,
        e.min,
        e.max,
        dir.display()
    );
    let m = variantes::comparar(&dir, &e, |m| {
        println!(
            "  {}: escritos en {:.1} s, {} archivos",
            m.variante,
            m.escribir.as_secs_f64(),
            m.archivos
        )
    })?;
    let _ = fs::remove_dir(&dir);
    println!("\n{}", variantes::tabla(&m));
    Ok(ExitCode::SUCCESS)
}

fn nombres(dir: &Path) -> HashMap<Huella, Vec<String>> {
    let mut m: HashMap<Huella, Vec<String>> = HashMap::new();
    for l in fs::read_to_string(dir.join("nombres.tsv"))
        .unwrap_or_default()
        .lines()
    {
        if let Some((h, n)) = l.split_once('\t') {
            if let Some(h) = de_hex(h) {
                m.entry(h).or_default().push(n.to_string());
            }
        }
    }
    m
}

fn guardar(a: &Args) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let dir = PathBuf::from(a.pos(0, "el almacén")?);
    let (mut alm, ap) = Almacen::abrir(&dir)?;
    informar_apertura(&ap);
    let mut lista = Vec::new();
    for r in &a.pos[1..] {
        let r = PathBuf::from(r);
        if r.is_dir() {
            lista.extend(medicion::archivos(&r)?);
        } else {
            lista.push(r);
        }
    }
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("nombres.tsv"))?;
    let inicio = Instant::now();
    let (mut bytes, mut nuevos, mut n) = (0u64, 0u64, 0u64);
    let mut lote = alm.lote();
    let mut apuntes = String::new();
    for f in &lista {
        let g = lote.guardar_archivo(f)?;
        bytes += g.tamano;
        nuevos += g.bytes_nuevos;
        n += 1;
        apuntes.push_str(&format!("{}\t{}\n", hex(&g.huella), f.display()));
        if lote.bytes_pendientes() >= 64 * 1024 * 1024 {
            lote.confirmar()?;
            log.write_all(apuntes.as_bytes())?;
            apuntes.clear();
            println!(
                "  confirmado: {n} archivos, {:.1} MB, {:.1} s",
                bytes as f64 / 1e6,
                inicio.elapsed().as_secs_f64()
            );
            lote = alm.lote();
        }
    }
    lote.confirmar()?;
    log.write_all(apuntes.as_bytes())?;
    let s = inicio.elapsed().as_secs_f64();
    println!(
        "{n} archivos, {:.1} MB leídos, {:.1} MB nuevos en el almacén, {:.1} s ({:.1} MB/s)",
        bytes as f64 / 1e6,
        nuevos as f64 / 1e6,
        s,
        bytes as f64 / 1_048_576.0 / s.max(1e-9)
    );
    Ok(ExitCode::SUCCESS)
}

fn verificar(a: &Args) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let dir = PathBuf::from(a.pos(0, "el almacén")?);
    let (mut alm, ap) = Almacen::abrir(&dir)?;
    informar_apertura(&ap);
    let t = Instant::now();
    let v = alm.verificar()?;
    let nom = nombres(&dir);
    // Ida y vuelta de cada contenido sano.
    let (mut ok, mut mal) = (0, 0);
    for h in alm.contenidos()? {
        if v.contenidos_afectados.contains(&h) {
            continue;
        }
        match alm.huella_reconstruida(&h) {
            Ok(r) if r == h => ok += 1,
            _ => mal += 1,
        }
    }
    println!(
        "{} bloques comprobados en {:.1} s; {} contenidos reconstruidos con su huella correcta, {} mal",
        v.bloques_comprobados,
        t.elapsed().as_secs_f64(),
        ok,
        mal
    );
    if v.bloques_danados.is_empty() && mal == 0 {
        println!("Todo bien.");
        return Ok(ExitCode::SUCCESS);
    }
    for (h, m) in &v.bloques_danados {
        println!("BLOQUE DAÑADO {}: {m}", hex(h));
    }
    println!("Archivos afectados ({}):", v.contenidos_afectados.len());
    for h in &v.contenidos_afectados {
        match nom.get(h) {
            Some(ns) => ns.iter().for_each(|n| println!("  {n}")),
            None => println!("  (contenido {})", hex(h)),
        }
    }
    Ok(ExitCode::from(3))
}

fn estropear(a: &Args) -> Result<ExitCode, Box<dyn std::error::Error>> {
    let dir = PathBuf::from(a.pos(0, "el almacén")?);
    let (alm, _) = Almacen::abrir(&dir)?;
    let pos = alm.posiciones()?;
    if pos.is_empty() {
        return Err("el almacén no tiene bloques".into());
    }
    let i = a.num("bloque", pos.len() / 2)?.min(pos.len() - 1);
    let (h, pack, off, stored) = pos[i];
    let ruta = alm.ruta_paquete(pack);
    drop(alm);
    let donde = off + CABECERA_REGISTRO as u64 + (stored - CABECERA_REGISTRO as u64) / 2;
    let mut b = fs::read(&ruta)?;
    let idx = usize::try_from(donde)?;
    b[idx] ^= 0x01;
    fs::write(&ruta, b)?;
    println!(
        "Cambiado el byte {donde} de {} (bloque n.º {i}, {})",
        ruta.display(),
        hex(&h)
    );
    Ok(ExitCode::SUCCESS)
}
