//! Medición del almacén con una carpeta de archivos (TT-0.05). Lo comparten la herramienta
//! (`examples/almacen.rs`) y la batería larga (`tests/fase0_set_d.rs`), con `#[path]`.
//!
//! Para cada archivo: guarda la versión 1 tal cual está en disco (leyéndola en streaming,
//! como hará la app) y después dos versiones con un cambio pequeño simulado, distinto según
//! el tipo. **Los archivos de la carpeta nunca se modifican**: los cambios se hacen en
//! memoria. Al final reconstruye cada contenido guardado y compara su huella.
//!
//! Cambios simulados:
//!
//! - **Texto y código**: v2 inserta una línea hacia la mitad; v3 inserta otra hacia el
//!   primer cuarto y cambia unas letras hacia el final.
//! - **Office y OpenDocument** (`.docx`, `.xlsx`, `.pptx`, `.odt`…): se abre el `.zip`, se
//!   inserta un texto en el XML principal (`word/document.xml`, la hoja 1…) y se vuelve a
//!   comprimir **entero**, como hace Office al guardar. Por eso v2 cambia también la forma de
//!   comprimir respecto al original; **v3 frente a v2** es la medida justa ("el mismo
//!   programa guarda dos veces").
//! - **PDF**: actualización incremental (se añade al final), que es como guardan las
//!   anotaciones y los formularios la mayoría de visores.
//! - **Otros binarios** (PSD, bases de datos, etc.): se sobrescriben 4 KB en un punto (v2) y
//!   en otro (v3), sin cambiar el tamaño, como al retocar una zona de una imagen.
//! - **Fotos, vídeo, audio, imágenes de disco y archivos comprimidos**: no se versionan
//!   (son assets, ARQ 6.3); se cuentan pero no entran en el almacén.

#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use atmosphere_core::almacen::{
    variantes::Azar, Almacen, ErrorAlmacen, Estadisticas, Huella, Parametros,
};

/// Clase de archivo para la medición.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clase {
    /// Texto y código.
    Texto,
    /// Office y OpenDocument (zip con XML).
    Zip,
    /// PDF.
    Pdf,
    /// Otros binarios versionables.
    Binario,
    /// No se versiona.
    Asset,
}

/// Clase por extensión.
pub fn clase(ruta: &Path) -> Clase {
    let ext = extension(ruta);
    const TEXTO: &[&str] = &[
        "txt",
        "md",
        "csv",
        "tsv",
        "json",
        "xml",
        "html",
        "htm",
        "css",
        "js",
        "mjs",
        "ts",
        "tsx",
        "jsx",
        "rs",
        "py",
        "c",
        "h",
        "cpp",
        "hpp",
        "cs",
        "java",
        "go",
        "kt",
        "swift",
        "sql",
        "yml",
        "yaml",
        "toml",
        "ini",
        "cfg",
        "conf",
        "log",
        "svg",
        "ps1",
        "psm1",
        "sh",
        "bat",
        "cmd",
        "tex",
        "rtf",
        "php",
        "rb",
        "lua",
        "vue",
        "scss",
        "less",
        "gradle",
        "properties",
        "srt",
        "vtt",
    ];
    const ZIP: &[&str] = &[
        "docx", "xlsx", "pptx", "docm", "xlsm", "pptm", "odt", "ods", "odp",
    ];
    const ASSET: &[&str] = &[
        "jpg", "jpeg", "png", "gif", "webp", "heic", "heif", "bmp", "tif", "tiff", "raw", "cr2",
        "nef", "arw", "dng", "mp4", "mov", "avi", "mkv", "wmv", "m4v", "webm", "mp3", "wav",
        "flac", "m4a", "aac", "ogg", "opus", "iso", "img", "dmg", "vhd", "vhdx", "zip", "7z",
        "rar", "gz", "xz", "bz2", "zst",
    ];
    if TEXTO.contains(&ext.as_str()) {
        Clase::Texto
    } else if ZIP.contains(&ext.as_str()) {
        Clase::Zip
    } else if ext == "pdf" {
        Clase::Pdf
    } else if ASSET.contains(&ext.as_str()) {
        Clase::Asset
    } else {
        Clase::Binario
    }
}

/// Extensión en minúsculas, o `(sin extensión)`.
pub fn extension(ruta: &Path) -> String {
    ruta.extension()
        .and_then(|e| e.to_str())
        .map(str::to_lowercase)
        .unwrap_or_else(|| "(sin extensión)".into())
}

/// Posición del siguiente salto de línea a partir de `desde` (o el final).
fn tras_linea(d: &[u8], desde: usize) -> usize {
    d[desde.min(d.len())..]
        .iter()
        .position(|&b| b == b'\n')
        .map_or(d.len(), |p| desde + p + 1)
}

fn cambio_texto(d: &[u8], paso: u32) -> Vec<u8> {
    let linea = format!("Línea añadida por la prueba de Atmosphere (cambio {paso}).\n");
    let mut v = d.to_vec();
    let donde = if paso == 1 { d.len() / 2 } else { d.len() / 4 };
    let p = tras_linea(&v, donde);
    v.splice(p..p, linea.bytes());
    if paso >= 2 {
        // Unas letras cambiadas hacia el final.
        let inicio = v.len() * 3 / 4;
        for b in v
            .iter_mut()
            .skip(inicio)
            .filter(|b| b.is_ascii_lowercase())
            .take(6)
        {
            *b = b'x';
        }
    }
    v
}

/// Inserta un texto tras el primer `>` de la segunda mitad del XML.
fn cambio_xml(x: &[u8], paso: u32) -> Vec<u8> {
    let mut v = x.to_vec();
    let mitad = v.len() / 2;
    let p = v[mitad..]
        .iter()
        .position(|&b| b == b'>')
        .map_or(v.len(), |q| mitad + q + 1);
    let t = format!("Texto añadido por Atmosphere ({paso})");
    v.splice(p..p, t.bytes());
    v
}

fn cambio_zip(d: &[u8], paso: u32) -> Option<Vec<u8>> {
    let mut ar = zip::ZipArchive::new(Cursor::new(d)).ok()?;
    let mut entradas: Vec<(String, Vec<u8>)> = Vec::new();
    for i in 0..ar.len() {
        let mut f = ar.by_index(i).ok()?;
        if f.is_dir() {
            continue;
        }
        let mut b = Vec::new();
        f.read_to_end(&mut b).ok()?;
        entradas.push((f.name().ok()?.to_string(), b));
    }
    const PREFERIDAS: &[&str] = &[
        "word/document.xml",
        "xl/sharedStrings.xml",
        "xl/worksheets/sheet1.xml",
        "ppt/slides/slide1.xml",
        "content.xml",
    ];
    let elegida = PREFERIDAS
        .iter()
        .find_map(|n| entradas.iter().position(|(m, _)| m == n))
        .or_else(|| {
            entradas
                .iter()
                .enumerate()
                .filter(|(_, (n, _))| n.ends_with(".xml"))
                .max_by_key(|(_, (_, b))| b.len())
                .map(|(i, _)| i)
        })?;
    entradas[elegida].1 = cambio_xml(&entradas[elegida].1, paso);
    let mut sal = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let op = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default());
    for (n, b) in &entradas {
        sal.start_file(n.as_str(), op).ok()?;
        sal.write_all(b).ok()?;
    }
    Some(sal.finish().ok()?.into_inner())
}

fn cambio_pdf(d: &[u8], paso: u32) -> Vec<u8> {
    let mut v = d.to_vec();
    let mut az = Azar::new(u64::from(paso) * 7919);
    v.extend_from_slice(
        format!("\n% Actualización incremental de Atmosphere ({paso})\n").as_bytes(),
    );
    v.extend_from_slice(format!("{} 0 obj\n<< /Type /Annot /Contents (", 90_000 + paso).as_bytes());
    for _ in 0..1500 {
        v.push(b'a' + (az.siguiente() % 26) as u8);
    }
    v.extend_from_slice(b") >>\nendobj\nstartxref\n0\n%%EOF\n");
    v
}

fn cambio_binario(d: &[u8], paso: u32) -> Vec<u8> {
    let mut v = d.to_vec();
    if v.is_empty() {
        v.push(paso as u8);
        return v;
    }
    let n = 4096.min(v.len());
    let inicio = (v.len() * paso as usize / 3).min(v.len() - n);
    let mut az = Azar::new(u64::from(paso) * 104_729);
    az.rellenar(&mut v[inicio..inicio + n]);
    v
}

/// Versión `paso` (1 o 2) a partir de la anterior. Los zip que no se pueden abrir se tratan
/// como binarios.
pub fn cambiar(c: Clase, d: &[u8], paso: u32) -> Vec<u8> {
    match c {
        Clase::Texto => cambio_texto(d, paso),
        Clase::Zip => cambio_zip(d, paso).unwrap_or_else(|| cambio_binario(d, paso)),
        Clase::Pdf => cambio_pdf(d, paso),
        Clase::Binario | Clase::Asset => cambio_binario(d, paso),
    }
}

/// Cifras de un tipo de archivo.
#[derive(Debug, Clone, Default)]
pub struct Fila {
    /// Archivos.
    pub archivos: u64,
    /// Bytes originales (v1).
    pub bytes: u64,
    /// Lo que creció el almacén al guardar v1.
    pub v1: u64,
    /// Lo que creció al guardar v2.
    pub v2: u64,
    /// Lo que creció al guardar v3.
    pub v3: u64,
    /// Tamaño de v2 y v3 (para el porcentaje).
    pub bytes_v2: u64,
    /// Tamaño de v3.
    pub bytes_v3: u64,
    /// No se versiona.
    pub asset: bool,
}

/// Resultado de medir una carpeta con unos parámetros.
#[derive(Debug, Clone)]
pub struct Informe {
    /// Parámetros usados.
    pub param: Parametros,
    /// Cifras por extensión.
    pub filas: BTreeMap<String, Fila>,
    /// Bytes guardados en la fase v1 (archivos versionables).
    pub bytes_v1: u64,
    /// Tiempo de la fase v1 (leer, trocear, huella, comprimir, escribir y `fsync`).
    pub tiempo_v1: Duration,
    /// Contenidos reconstruidos y comprobados.
    pub comprobados: u64,
    /// Contenidos guardados (de todas las versiones).
    pub contenidos: u64,
    /// Fallos de la comprobación de ida y vuelta.
    pub fallos: Vec<String>,
    /// Archivos por encima del umbral de archivo grande, que no se miden.
    pub grandes: Vec<PathBuf>,
    /// Archivos que no se pudieron leer.
    pub ilegibles: Vec<(PathBuf, String)>,
    /// Cifras finales del almacén.
    pub estadisticas: Estadisticas,
}

/// Todos los archivos de `dir`, sin seguir enlaces, en orden.
pub fn archivos(dir: &Path) -> std::io::Result<Vec<PathBuf>> {
    let mut v = Vec::new();
    let mut pila = vec![dir.to_path_buf()];
    while let Some(d) = pila.pop() {
        for e in fs::read_dir(&d)? {
            let e = e?;
            let t = e.file_type()?;
            if t.is_dir() {
                pila.push(e.path());
            } else if t.is_file() {
                v.push(e.path());
            }
        }
    }
    v.sort();
    Ok(v)
}

/// Lote nuevo cada 64 MB escritos o 1000 archivos.
const LOTE_BYTES: u64 = 64 * 1024 * 1024;
const LOTE_ARCHIVOS: u64 = 1000;

/// Mide `carpeta` con un almacén nuevo en `dir_almacen` (que debe no existir o estar vacía).
/// `aviso` recibe mensajes de progreso.
pub fn medir(
    carpeta: &Path,
    dir_almacen: &Path,
    param: Parametros,
    umbral_grande: u64,
    mut aviso: impl FnMut(&str),
) -> Result<Informe, ErrorAlmacen> {
    let lista = archivos(carpeta)?;
    let mut alm = Almacen::crear(dir_almacen, param)?;
    let mut inf = Informe {
        param,
        filas: BTreeMap::new(),
        bytes_v1: 0,
        tiempo_v1: Duration::ZERO,
        comprobados: 0,
        contenidos: 0,
        fallos: Vec::new(),
        grandes: Vec::new(),
        ilegibles: Vec::new(),
        estadisticas: Estadisticas::default(),
    };
    // Qué contenidos hay que poder reconstruir: (huella esperada, descripción).
    let mut esperados: Vec<(Huella, String)> = Vec::new();
    let mut versionables: Vec<PathBuf> = Vec::new();

    for f in &lista {
        let tam = match fs::metadata(f) {
            Ok(m) => m.len(),
            Err(e) => {
                inf.ilegibles.push((f.clone(), e.to_string()));
                continue;
            }
        };
        let fila = inf.filas.entry(extension(f)).or_default();
        if clase(f) == Clase::Asset {
            fila.asset = true;
            fila.archivos += 1;
            fila.bytes += tam;
        } else if tam > umbral_grande {
            inf.grandes.push(f.clone());
        } else {
            versionables.push(f.clone());
        }
    }
    aviso(&format!(
        "{} archivos: {} se versionan, {} grandes, el resto assets",
        lista.len(),
        versionables.len(),
        inf.grandes.len()
    ));

    // Fase 1: versión 1, leída del disco en streaming. Es la que se cronometra.
    let inicio = Instant::now();
    let mut lote = alm.lote();
    let mut en_lote = 0;
    let mut v1: Vec<(PathBuf, Huella)> = Vec::new();
    for f in &versionables {
        match lote.guardar_archivo(f) {
            Ok(g) => {
                let fila = inf.filas.entry(extension(f)).or_default();
                fila.archivos += 1;
                fila.bytes += g.tamano;
                fila.v1 += g.bytes_nuevos;
                inf.bytes_v1 += g.tamano;
                v1.push((f.clone(), g.huella));
            }
            Err(ErrorAlmacen::Io(e)) => inf.ilegibles.push((f.clone(), e.to_string())),
            Err(e) => return Err(e),
        }
        en_lote += 1;
        if lote.bytes_pendientes() >= LOTE_BYTES || en_lote >= LOTE_ARCHIVOS {
            lote.confirmar()?;
            lote = alm.lote();
            en_lote = 0;
        }
    }
    lote.confirmar()?;
    inf.tiempo_v1 = inicio.elapsed();
    aviso(&format!(
        "versión 1: {:.1} MB en {:.1} s",
        inf.bytes_v1 as f64 / 1e6,
        inf.tiempo_v1.as_secs_f64()
    ));

    // Fase 2: dos versiones con un cambio pequeño, hechas en memoria.
    let mut lote = alm.lote();
    let mut en_lote = 0;
    for (f, h1) in &v1 {
        let Ok(d1) = fs::read(f) else {
            inf.ilegibles
                .push((f.clone(), "no se pudo volver a leer".into()));
            continue;
        };
        let real = *blake3::hash(&d1).as_bytes();
        if &real != h1 {
            // Cambió mientras se medía: se descarta de la comprobación.
            inf.ilegibles
                .push((f.clone(), "cambió durante la medición".into()));
            continue;
        }
        esperados.push((*h1, format!("{} (v1)", f.display())));
        let c = clase(f);
        let d2 = cambiar(c, &d1, 1);
        let d3 = cambiar(c, &d2, 2);
        let g2 = lote.guardar_bytes(&d2)?;
        let g3 = lote.guardar_bytes(&d3)?;
        for (g, d, n) in [(&g2, &d2, 2), (&g3, &d3, 3)] {
            if &g.huella != blake3::hash(d).as_bytes() {
                inf.fallos.push(format!(
                    "{} (v{n}): huella al guardar distinta",
                    f.display()
                ));
            }
            esperados.push((g.huella, format!("{} (v{n})", f.display())));
        }
        let fila = inf.filas.entry(extension(f)).or_default();
        fila.v2 += g2.bytes_nuevos;
        fila.v3 += g3.bytes_nuevos;
        fila.bytes_v2 += g2.tamano;
        fila.bytes_v3 += g3.tamano;
        en_lote += 1;
        if lote.bytes_pendientes() >= LOTE_BYTES || en_lote >= LOTE_ARCHIVOS {
            lote.confirmar()?;
            lote = alm.lote();
            en_lote = 0;
        }
    }
    lote.confirmar()?;
    drop(alm);

    // Ida y vuelta, con el almacén reabierto desde el disco.
    let (mut alm, _) = Almacen::abrir(dir_almacen)?;
    let mut vistos = std::collections::HashSet::new();
    for (h, quien) in &esperados {
        if !vistos.insert(*h) {
            continue;
        }
        match alm.huella_reconstruida(h) {
            Ok(r) if &r == h => inf.comprobados += 1,
            Ok(_) => inf
                .fallos
                .push(format!("{quien}: la reconstrucción no coincide")),
            Err(e) => inf.fallos.push(format!("{quien}: {e}")),
        }
    }
    inf.contenidos = vistos.len() as u64;
    inf.estadisticas = alm.estadisticas()?;
    aviso(&format!(
        "ida y vuelta: {} de {} contenidos comprobados, {} fallos",
        inf.comprobados,
        inf.contenidos,
        inf.fallos.len()
    ));
    Ok(inf)
}

fn kb(b: u64) -> String {
    if b >= 10 * 1024 * 1024 {
        format!("{:.1} MB", b as f64 / 1_048_576.0)
    } else {
        format!("{:.1} KB", b as f64 / 1024.0)
    }
}

fn pct(a: u64, b: u64) -> String {
    if b == 0 {
        "-".into()
    } else {
        format!("{:.1} %", a as f64 * 100.0 / b as f64)
    }
}

/// Tabla Markdown por tipo de archivo.
pub fn tabla(inf: &Informe) -> String {
    let p = inf.param;
    let mut t = format!(
        "**Bloques {}/{}/{} KB** (mín./medio/máx.), zstd {}, paquetes de {} MB\n\n\
         | Tipo | Archivos | Tamaño | Almacén v1 | v1 / tamaño | Crece v2 | v2 / tamaño | Crece v3 | v3 / tamaño |\n\
         |---|---|---|---|---|---|---|---|---|\n",
        p.minimo / 1024,
        p.medio / 1024,
        p.maximo / 1024,
        p.nivel_zstd,
        p.tam_paquete / 1_048_576,
    );
    for (ext, f) in &inf.filas {
        if f.asset {
            t.push_str(&format!(
                "| .{ext} | {} | {} | no se versiona | | | | | |\n",
                f.archivos,
                kb(f.bytes)
            ));
        } else if f.archivos > 0 {
            t.push_str(&format!(
                "| .{ext} | {} | {} | {} | {} | {} | {} | {} | {} |\n",
                f.archivos,
                kb(f.bytes),
                kb(f.v1),
                pct(f.v1, f.bytes),
                kb(f.v2),
                pct(f.v2, f.bytes_v2),
                kb(f.v3),
                pct(f.v3, f.bytes_v3),
            ));
        }
    }
    let e = &inf.estadisticas;
    let mbs = inf.bytes_v1 as f64 / 1_048_576.0 / inf.tiempo_v1.as_secs_f64().max(1e-9);
    t.push_str(&format!(
        "\nVelocidad de guardado de la versión 1: **{mbs:.1} MB/s** ({} en {:.1} s). \
         Almacén final: {} bloques, {} contenidos, paquetes {} ({} paquetes), índice {}. \
         Ida y vuelta: **{} de {}** contenidos comprobados, {} fallos.\n",
        kb(inf.bytes_v1),
        inf.tiempo_v1.as_secs_f64(),
        e.bloques,
        e.contenidos,
        kb(e.bytes_paquetes),
        e.paquetes,
        kb(e.bytes_indice),
        inf.comprobados,
        inf.contenidos,
        inf.fallos.len(),
    ));
    if !inf.grandes.is_empty() {
        t.push_str(&format!(
            "{} archivos por encima del umbral de archivo grande no se han medido.\n",
            inf.grandes.len()
        ));
    }
    t
}

/// Crea en `dir` un corpus sintético de varios tipos, por si no hay archivos reales a mano:
/// código, texto, CSV, JSON, `.docx` y `.xlsx` (zip con XML), PDF con flujos comprimidos,
/// un binario tipo PSD (píxeles sin comprimir) y una "foto" (asset).
/// `escala` multiplica los tamaños (1 = unos 25 MB en total).
pub fn generar_corpus(dir: &Path, escala: usize) -> std::io::Result<()> {
    fs::create_dir_all(dir)?;
    let mut az = Azar::new(2026);
    let palabras = [
        "atmosphere",
        "carpeta",
        "versión",
        "bloque",
        "paquete",
        "equipo",
        "archivo",
        "datos",
        "cambio",
        "historial",
        "seguridad",
        "red",
        "casa",
        "documento",
        "informe",
        "lista",
    ];
    let frase = |az: &mut Azar, n: usize| -> String {
        (0..n)
            .map(|_| palabras[(az.siguiente() % palabras.len() as u64) as usize])
            .collect::<Vec<_>>()
            .join(" ")
    };
    // Código.
    for i in 0..(20 * escala) {
        let mut s = String::new();
        for l in 0..(200 + i * 37 % 400) {
            s.push_str(&format!(
                "    let valor_{l} = calcular(\"{}\", {});\n",
                frase(&mut az, 3),
                az.siguiente() % 1000
            ));
        }
        fs::write(dir.join(format!("codigo_{i}.rs")), s)?;
    }
    // Texto.
    for i in 0..(5 * escala) {
        let s: String = (0..3000).map(|_| frase(&mut az, 12) + ".\n").collect();
        fs::write(dir.join(format!("notas_{i}.md")), s)?;
    }
    // CSV grande.
    let mut s = String::from("fecha,equipo,archivo,bytes,estado\n");
    for k in 0..(60_000 * escala) {
        s.push_str(&format!(
            "2026-11-{:02},{},{}_{}.txt,{},{}\n",
            k % 28 + 1,
            palabras[k % 16],
            palabras[(k / 7) % 16],
            k,
            az.siguiente() % 100_000,
            if k % 3 == 0 { "ok" } else { "pendiente" }
        ));
    }
    fs::write(dir.join("registro.csv"), s)?;
    // JSON.
    let mut s = String::from("[\n");
    for k in 0..(8_000 * escala) {
        s.push_str(&format!(
            "  {{\"id\": {k}, \"nombre\": \"{}\", \"valor\": {}}},\n",
            frase(&mut az, 2),
            az.siguiente() % 9999
        ));
    }
    s.push_str("  {}\n]\n");
    fs::write(dir.join("datos.json"), s)?;
    // .docx y .xlsx: zip con XML, como Office.
    let zip_con = |entradas: &[(&str, String)]| -> std::io::Result<Vec<u8>> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let op = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        for (n, c) in entradas {
            z.start_file(*n, op).map_err(std::io::Error::other)?;
            z.write_all(c.as_bytes())?;
        }
        Ok(z.finish().map_err(std::io::Error::other)?.into_inner())
    };
    for i in 0..(3 * escala) {
        let cuerpo: String = (0..(2000 + i * 500))
            .map(|_| format!("<w:p><w:r><w:t>{}</w:t></w:r></w:p>", frase(&mut az, 10)))
            .collect();
        let doc =
            format!("<?xml version=\"1.0\"?><w:document><w:body>{cuerpo}</w:body></w:document>");
        let estilos = "<w:styles>".to_string() + &"<w:style/>".repeat(500) + "</w:styles>";
        fs::write(
            dir.join(format!("documento_{i}.docx")),
            zip_con(&[
                ("[Content_Types].xml", "<Types/>".into()),
                ("word/document.xml", doc),
                ("word/styles.xml", estilos),
            ])?,
        )?;
    }
    for i in 0..(2 * escala) {
        let filas: String = (0..(3000 + i * 1000))
            .map(|r| {
                format!(
                    "<row r=\"{r}\"><c><v>{}</v></c><c><v>{}</v></c></row>",
                    az.siguiente() % 100_000,
                    az.siguiente() % 7
                )
            })
            .collect();
        fs::write(
            dir.join(format!("hoja_{i}.xlsx")),
            zip_con(&[
                ("[Content_Types].xml", "<Types/>".into()),
                (
                    "xl/worksheets/sheet1.xml",
                    format!("<worksheet><sheetData>{filas}</sheetData></worksheet>"),
                ),
                (
                    "xl/sharedStrings.xml",
                    format!("<sst>{}</sst>", frase(&mut az, 400)),
                ),
            ])?,
        )?;
    }
    // PDF con flujos comprimidos (deflate), como los habituales.
    for i in 0..(2 * escala) {
        let mut v = b"%PDF-1.7\n".to_vec();
        for o in 0..40 {
            let texto: String = (0..400).map(|_| frase(&mut az, 8) + "\n").collect();
            let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
            z.write_all(texto.as_bytes())?;
            let c = z.finish()?;
            v.extend_from_slice(
                format!(
                    "{} 0 obj\n<< /Length {} /Filter /FlateDecode >>\nstream\n",
                    o + 1,
                    c.len()
                )
                .as_bytes(),
            );
            v.extend_from_slice(&c);
            v.extend_from_slice(b"\nendstream\nendobj\n");
        }
        v.extend_from_slice(format!("trailer\n<< /Size {i} >>\n%%EOF\n").as_bytes());
        fs::write(dir.join(format!("manual_{i}.pdf")), v)?;
    }
    // "PSD": cabecera y píxeles sin comprimir (degradados con algo de ruido).
    let (ancho, alto) = (1600, 1200 * escala);
    let mut psd = b"8BPS".to_vec();
    psd.resize(64, 0);
    for y in 0..alto {
        for x in 0..ancho {
            let ruido = (az.siguiente() % 8) as u8;
            psd.extend_from_slice(&[(x / 7) as u8 ^ ruido, (y / 5) as u8, ((x + y) / 9) as u8]);
        }
    }
    fs::write(dir.join("diseno.psd"), psd)?;
    // Una "foto": bytes al azar (no se versiona).
    let mut foto = vec![0u8; 2 * 1024 * 1024];
    az.rellenar(&mut foto);
    foto[..3].copy_from_slice(&[0xFF, 0xD8, 0xFF]);
    fs::write(dir.join("foto.jpg"), foto)?;
    Ok(())
}
