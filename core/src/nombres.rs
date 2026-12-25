//! Nombres de archivo: clave para comparar sin distinguir mayúsculas (INV-11, P-14), nombres
//! que no valen en todos los sistemas (ARQ 9.7, `D-14`; set J de la fase 1, HU-1.24),
//! exclusiones fijas (ARQ 6.5) y categoría provisional por extensión (ARQ 6.3).
//!
//! - **La clave** ([`clave`]) es la de PROTOCOLO P-14: NFC, plegado completo de mayúsculas de
//!   **Unicode 15.1** (`CaseFolding.txt`, estados C y F; tabla en `plegado.rs`) y NFC otra
//!   vez. `Straße` y `STRASSE` tienen la misma; `Café` escrito con la «é» de una pieza o con
//!   el acento suelto, también. La normalización es la de `unicode-normalization` 0.1.23, que
//!   es la de Unicode 15.1 (comprobado en `tests`).
//! - **Nombre portable** ([`problema`]): uno que se puede crear en Windows, macOS e iPhone.
//!   Si no lo es, se explica por qué y se propone otro (`D-84`: los caracteres prohibidos
//!   pasan a «_»).
//!
//! La categoría por extensión la corrige el set C, que lee el contenido (ARQ 6.3).

use unicode_normalization::UnicodeNormalization;

/// Bytes de un nombre en UTF-8: el límite de APFS (macOS e iPhone), el más estricto.
pub const MAX_BYTES_NOMBRE: usize = 255;
/// Unidades UTF-16 de un nombre: el límite de NTFS.
pub const MAX_UTF16_NOMBRE: usize = 255;
/// Unidades UTF-16 de una ruta relativa a la carpeta compartida (DUD-41).
pub const MAX_UTF16_RUTA: usize = 200;

/// El nombre en NFC.
pub fn nfc(nombre: &str) -> String {
    nombre.nfc().collect()
}

/// Plegado completo de mayúsculas (estados C y F de Unicode 15.1).
fn plegar(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match crate::plegado::PLEGADO.binary_search_by(|(k, _)| k.cmp(&c)) {
            Ok(i) => out.push_str(crate::plegado::PLEGADO[i].1),
            Err(_) => out.push(c),
        }
    }
    out
}

/// Clave de comparación de un nombre dentro de su carpeta (`entries.name_key`, P-14): NFC,
/// plegado completo de mayúsculas de Unicode 15.1 y NFC otra vez.
pub fn clave(nombre: &str) -> String {
    plegar(&nfc(nombre)).nfc().collect()
}

/// Por qué un nombre no vale en todos los sistemas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motivo {
    /// Vacío, «.» o «..».
    Vacio,
    /// Tiene un carácter que Windows no admite (`< > : " / \ | ? *`) o de control.
    Caracter(char),
    /// Tiene caracteres invisibles o que cambian la dirección del texto.
    Invisibles,
    /// Termina en punto o en espacio.
    Final,
    /// Es un nombre reservado de Windows (`CON`, `NUL`, `COM1`…).
    Reservado,
    /// Parece un nombre corto de Windows (`ARCHIV~1.TXT`).
    Corto,
    /// Pasa de 255 bytes en UTF-8 o de 255 caracteres UTF-16.
    Largo,
}

impl Motivo {
    /// El código que se guarda en `entries.name_problem`.
    pub fn codigo(self) -> &'static str {
        match self {
            Self::Vacio => "vacio",
            Self::Caracter(_) => "caracter",
            Self::Invisibles => "invisibles",
            Self::Final => "final",
            Self::Reservado => "reservado",
            Self::Corto => "corto",
            Self::Largo => "largo",
        }
    }

    /// En palabras, para A-12 («Este nombre no vale en todos tus equipos: …»).
    pub fn en_palabras(self, nombre: &str) -> String {
        match self {
            Self::Vacio => "el nombre no puede estar vacío".into(),
            Self::Caracter(c) if c.is_control() => {
                "no puede tener saltos de línea ni caracteres de control".into()
            }
            Self::Caracter(c) => {
                let otros: Vec<String> = PROHIBIDOS
                    .iter()
                    .filter(|x| **x != c)
                    .map(char::to_string)
                    .collect();
                format!("no puede contener «{c}» (ni {})", otros.join(" "))
            }
            Self::Invisibles => "contiene caracteres invisibles".into(),
            Self::Final => "no puede terminar en punto o espacio".into(),
            Self::Reservado => format!(
                "«{}» es un nombre reservado de Windows",
                nombre.split('.').next().unwrap_or(nombre).trim_end()
            ),
            Self::Corto => "parece un nombre corto de Windows (con «~» y un número)".into(),
            Self::Largo => format!(
                "es demasiado largo ({} bytes; como mucho {MAX_BYTES_NOMBRE})",
                nombre.len()
            ),
        }
    }
}

/// Un nombre que no vale en todos los sistemas: el motivo y el nombre que se propone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problema {
    /// El primer motivo encontrado.
    pub motivo: Motivo,
    /// Un nombre corregido que sí vale.
    pub propuesta: String,
}

const PROHIBIDOS: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

fn invisible(c: char) -> bool {
    matches!(c,
        '\u{00AD}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}'
        | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{206F}' | '\u{FEFF}')
}

fn reservado(nombre: &str) -> bool {
    // Windows mira lo que hay antes del primer punto, sin espacios finales.
    let base = nombre
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(' ')
        .to_ascii_lowercase();
    if matches!(
        base.as_str(),
        "con" | "prn" | "aux" | "nul" | "conin$" | "conout$"
    ) {
        return true;
    }
    let mut cs = base.chars();
    let tres: String = cs.by_ref().take(3).collect();
    let resto: String = cs.collect();
    (tres == "com" || tres == "lpt")
        && matches!(
            resto.as_str(),
            "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
        )
}

fn corto(nombre: &str) -> bool {
    // ARCHIV~1.TXT: hasta 6 caracteres, «~», cifras y, si hay, una extensión de hasta 3.
    let (base, ext) = match nombre.rsplit_once('.') {
        Some((b, e)) => (b, Some(e)),
        None => (nombre, None),
    };
    let Some((antes, num)) = base.rsplit_once('~') else {
        return false;
    };
    !antes.is_empty()
        && antes.chars().count() <= 6
        && !num.is_empty()
        && num.chars().all(|c| c.is_ascii_digit())
        && ext.is_none_or(|e| e.chars().count() <= 3 && !e.is_empty())
}

fn largo(nombre: &str) -> bool {
    nombre.len() > MAX_BYTES_NOMBRE || nombre.encode_utf16().count() > MAX_UTF16_NOMBRE
}

/// El motivo por el que `nombre` no vale en todos los sistemas, si lo hay.
pub fn motivo(nombre: &str) -> Option<Motivo> {
    if nombre.is_empty() || nombre == "." || nombre == ".." {
        return Some(Motivo::Vacio);
    }
    if let Some(c) = nombre
        .chars()
        .find(|c| PROHIBIDOS.contains(c) || c.is_control())
    {
        return Some(Motivo::Caracter(c));
    }
    if nombre.chars().any(invisible) {
        return Some(Motivo::Invisibles);
    }
    if nombre.ends_with('.') || nombre.ends_with(' ') {
        return Some(Motivo::Final);
    }
    if reservado(nombre) {
        return Some(Motivo::Reservado);
    }
    if corto(nombre) {
        return Some(Motivo::Corto);
    }
    if largo(nombre) {
        return Some(Motivo::Largo);
    }
    None
}

/// Un nombre que vale en todos los sistemas a partir de `nombre` (`D-84`): los caracteres
/// prohibidos y de control pasan a «_», los invisibles se quitan, el punto o espacio final
/// se quita, a un reservado se le añade «_» antes de la extensión, en un nombre corto el «~»
/// pasa a «_» y uno largo se recorta por delante de la extensión.
pub fn proponer(nombre: &str) -> String {
    let mut s: String = nombre
        .chars()
        .filter(|c| !invisible(*c))
        .map(|c| {
            if PROHIBIDOS.contains(&c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    while s.ends_with('.') || s.ends_with(' ') {
        s.pop();
    }
    if s.is_empty() || s == "." || s == ".." {
        s = "sin nombre".into();
    }
    if reservado(&s) {
        s = match s.split_once('.') {
            Some((b, e)) => format!("{}_.{e}", b.trim_end()),
            None => format!("{}_", s.trim_end()),
        };
    }
    if corto(&s) {
        if let Some(i) = s.rfind('~') {
            s.replace_range(i..=i, "_");
        }
    }
    if largo(&s) {
        let (base, ext) = match s.rsplit_once('.') {
            Some((b, e)) if !b.is_empty() && e.len() <= 16 => (b.to_string(), format!(".{e}")),
            _ => (s.clone(), String::new()),
        };
        let mut b = String::new();
        for c in base.chars() {
            let prueba = format!("{b}{c}{ext}");
            if largo(&prueba) {
                break;
            }
            b.push(c);
        }
        s = format!("{}{ext}", b.trim_end_matches(['.', ' ']));
    }
    s
}

/// Si `nombre` no vale en todos los sistemas, por qué y qué se propone.
pub fn problema(nombre: &str) -> Option<Problema> {
    motivo(nombre).map(|motivo| Problema {
        motivo,
        propuesta: proponer(nombre),
    })
}

/// El código para `entries.name_problem` de un nombre (sin mirar choques): `None` si vale.
pub fn codigo_de_problema(nombre: &str) -> Option<&'static str> {
    motivo(nombre).map(Motivo::codigo)
}

/// Código de `entries.name_problem` cuando el nombre choca con otro de la carpeta (misma
/// [`clave`]) que llegó antes.
pub const CHOQUE: &str = "choque";

/// Un nombre que no choque con los de `ocupados` (claves): «nombre (2).ext», «(3)»…
pub fn libre(nombre: &str, ocupado: impl Fn(&str) -> bool) -> String {
    if !ocupado(&clave(nombre)) {
        return nombre.to_string();
    }
    let (base, ext) = match nombre.rsplit_once('.') {
        Some((b, e)) if !b.is_empty() => (b, format!(".{e}")),
        _ => (nombre, String::new()),
    };
    numerado(base, &ext, ocupado)
}

/// Como [`libre`], para una carpeta: un punto en su nombre no es una extensión («v1.2 (2)»).
pub fn libre_carpeta(nombre: &str, ocupado: impl Fn(&str) -> bool) -> String {
    if ocupado(&clave(nombre)) {
        numerado(nombre, "", ocupado)
    } else {
        nombre.to_string()
    }
}

fn numerado(base: &str, ext: &str, ocupado: impl Fn(&str) -> bool) -> String {
    (2..)
        .map(|n| format!("{base} ({n}){ext}"))
        .find(|c| !ocupado(&clave(c)))
        .unwrap_or_default()
}

/// La ruta en el disco de `rel` (relativa a `raiz`, con `/`). En Windows, con el prefijo
/// `\\?\` (o `\\?\UNC\`): así se abren tal cual los nombres que Windows no deja escribir
/// por la vía normal (`CON.txt`, `informe.`, con espacio final), que otro programa o una
/// copia de un Mac pueden haber creado (HU-1.24). Sin él, Windows quitaría el punto final y
/// abriría otro archivo, o ninguno.
pub fn ruta_en_disco(raiz: &std::path::Path, rel: &str) -> std::path::PathBuf {
    let mut p = literal(raiz);
    for c in rel.split('/').filter(|c| !c.is_empty()) {
        p.push(c);
    }
    p
}

#[cfg(windows)]
fn literal(raiz: &std::path::Path) -> std::path::PathBuf {
    let s = raiz.to_string_lossy().replace('/', "\\");
    if s.starts_with(r"\\?\") || s.starts_with(r"\\.\") {
        std::path::PathBuf::from(s)
    } else if let Some(unc) = s.strip_prefix(r"\\") {
        std::path::PathBuf::from(format!(r"\\?\UNC\{unc}"))
    } else if raiz.is_absolute() {
        std::path::PathBuf::from(format!(r"\\?\{s}"))
    } else {
        raiz.to_path_buf()
    }
}

#[cfg(not(windows))]
fn literal(raiz: &std::path::Path) -> std::path::PathBuf {
    raiz.to_path_buf()
}

/// Longitud de una ruta relativa en unidades UTF-16 (la medida de DUD-41).
pub fn largo_de_ruta(ruta: &str) -> usize {
    ruta.encode_utf16().count()
}

/// Las exclusiones fijas de [`excluido_fijo`] en palabras, para enseñarlas (V-07-E09).
pub const EXCLUIDOS_FIJOS: &[&str] = &["~$*", "*.tmp", "Thumbs.db", ".DS_Store", "desktop.ini"];

/// Exclusiones fijas de ARQ 6.5: temporales y basura del sistema, que nunca entran en el
/// catálogo. También los temporales de sustitución de la propia app (`*.atm-sust-*.tmp`,
/// ARQ 6.4).
pub fn excluido_fijo(nombre: &str) -> bool {
    let n = nombre.to_lowercase();
    n.starts_with("~$")
        || n.ends_with(".tmp")
        || n == "thumbs.db"
        || n == ".ds_store"
        || n == "desktop.ini"
}

/// Categoría de una versión (`versions.category`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Categoria {
    /// Texto y código: todas las versiones, copia anticipada.
    Texto,
    /// Documentos: las 10 últimas versiones, sin copia anticipada (`D-58`, `D-59`).
    Binario,
    /// Imagen, vídeo, audio, comprimidos: sin versiones.
    Asset,
}

impl Categoria {
    /// Valor de la columna.
    pub fn columna(self) -> &'static str {
        match self {
            Categoria::Texto => "texto",
            Categoria::Binario => "binario",
            Categoria::Asset => "asset",
        }
    }
}

const TEXTO: &[&str] = &[
    "txt",
    "md",
    "markdown",
    "rst",
    "csv",
    "tsv",
    "json",
    "jsonc",
    "toml",
    "yaml",
    "yml",
    "xml",
    "html",
    "htm",
    "css",
    "scss",
    "js",
    "mjs",
    "cjs",
    "ts",
    "tsx",
    "jsx",
    "rs",
    "py",
    "c",
    "h",
    "cpp",
    "hpp",
    "cc",
    "cs",
    "java",
    "kt",
    "go",
    "rb",
    "php",
    "swift",
    "sh",
    "bash",
    "ps1",
    "bat",
    "cmd",
    "sql",
    "ini",
    "cfg",
    "conf",
    "log",
    "tex",
    "bib",
    "svg",
    "vue",
    "lua",
    "r",
    "m",
    "pl",
    "gitignore",
    "gitattributes",
    "editorconfig",
    "lock",
];

const BINARIO: &[&str] = &[
    "doc", "docx", "xls", "xlsx", "xlsm", "ppt", "pptx", "odt", "ods", "odp", "pdf", "psd", "ai",
    "indd", "rtf", "pages", "numbers", "key", "sketch", "fig", "xd", "dwg", "blend",
];

const ASSET: &[&str] = &[
    "jpg", "jpeg", "png", "gif", "webp", "bmp", "tif", "tiff", "heic", "heif", "raw", "cr2", "nef",
    "arw", "dng", "mp4", "mov", "m4v", "mkv", "avi", "wmv", "webm", "mp3", "m4a", "aac", "wav",
    "flac", "ogg", "opus", "wma", "zip", "7z", "rar", "gz", "tgz", "bz2", "xz", "iso", "jar",
    "apk",
];

/// Si la extensión (en minúsculas, sin punto) es de un asset conocido.
pub fn extension_de_asset(ext: &str) -> bool {
    ASSET.contains(&ext)
}

/// Categoría por la extensión, sin mirar el contenido (la del alta, hasta que se indexa;
/// la de verdad la da `categoria::detectar`). Lo que no es texto ni documento es asset.
pub fn categoria_por_extension(nombre: &str) -> Categoria {
    let ext = nombre
        .rsplit_once('.')
        .map(|(_, e)| e.to_lowercase())
        .unwrap_or_default();
    if TEXTO.contains(&ext.as_str()) {
        Categoria::Texto
    } else if BINARIO.contains(&ext.as_str()) {
        Categoria::Binario
    } else {
        Categoria::Asset
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_punto_de_una_carpeta_no_es_extension() {
        let hay = ["fotos (10.30)", "fotos (10.30) (2)", "a.txt"].map(clave);
        let ocupado = |k: &str| hay.iter().any(|h| h == k);
        assert_eq!(libre_carpeta("fotos (10.30)", ocupado), "fotos (10.30) (3)");
        assert_eq!(libre_carpeta("otra.v2", ocupado), "otra.v2");
        assert_eq!(libre("a.txt", ocupado), "a (2).txt");
    }

    #[test]
    fn la_clave_es_la_de_p14_con_unicode_15_1() {
        // Los ejemplos de PROTOCOLO 4 (P-14).
        assert_eq!(clave("Informe FINAL.docx"), "informe final.docx");
        assert_eq!(clave("Straße.MD"), "strasse.md");
        assert_eq!(clave("Cafe\u{301}"), "caf\u{e9}");
        assert_eq!(clave("STRASSE.md"), clave("straße.md"));
        assert_eq!(clave("ẞ"), "ss", "la ß mayúscula también");
        assert_eq!(clave("ﬁchero"), "fichero", "ligaduras (estado F)");
        assert_eq!(clave("ΣΊΣΥΦΟΣ"), clave("σίσυφος"), "sigma final");
        assert_eq!(
            clave("İ"),
            "i\u{307}",
            "la I con punto turca, plegado completo"
        );
        assert_eq!(clave("Ǆ"), "ǆ");
        // La tabla es la de CaseFolding-15.1.0 entera (estados C y F) y la normalización
        // es la de Unicode 15.1.
        assert_eq!(crate::plegado::PLEGADO.len(), crate::plegado::FILAS);
        assert_eq!(crate::plegado::FILAS, 1530);
        assert!(crate::plegado::PLEGADO.windows(2).all(|w| w[0].0 < w[1].0));
        assert_eq!(unicode_normalization::UNICODE_VERSION, (15, 1, 0));
    }

    #[test]
    fn nombres_que_no_valen_y_su_propuesta() {
        let p = |n: &str| problema(n).map(|x| (x.motivo, x.propuesta));
        assert_eq!(p("informe.docx"), None);
        assert_eq!(p("Café ñandú (copia).txt"), None);
        assert_eq!(
            p("notas: final?.txt"),
            Some((Motivo::Caracter(':'), "notas_ final_.txt".into()))
        );
        assert_eq!(p("a<b>c|d*e\"f.txt").unwrap().1, "a_b_c_d_e_f.txt");
        assert_eq!(p("CON"), Some((Motivo::Reservado, "CON_".into())));
        assert_eq!(p("con.txt"), Some((Motivo::Reservado, "con_.txt".into())));
        assert_eq!(p("Nul .tar.gz").unwrap().1, "Nul_.tar.gz");
        assert_eq!(p("COM1.log").unwrap().0, Motivo::Reservado);
        assert_eq!(p("LPT¹"), Some((Motivo::Reservado, "LPT¹_".into())));
        assert_eq!(p("console.txt"), None, "solo el nombre exacto");
        assert_eq!(p("COM10.txt"), None);
        assert_eq!(p("informe."), Some((Motivo::Final, "informe".into())));
        assert_eq!(p("informe . "), Some((Motivo::Final, "informe".into())));
        assert_eq!(
            p("ARCHIV~1.TXT"),
            Some((Motivo::Corto, "ARCHIV_1.TXT".into()))
        );
        assert_eq!(p("mi~archivo.txt"), None);
        assert_eq!(
            p("a\u{202E}gpj.exe"),
            Some((Motivo::Invisibles, "agpj.exe".into()))
        );
        assert_eq!(p("línea\nnueva").unwrap().1, "línea_nueva");
        assert_eq!(p(""), Some((Motivo::Vacio, "sin nombre".into())));
        assert_eq!(p("..").unwrap().0, Motivo::Vacio);
        // 255 bytes en UTF-8 es el límite (APFS): 200 «ñ» son 400 bytes.
        let largo = "ñ".repeat(200) + ".txt";
        let (m, prop) = p(&largo).unwrap();
        assert_eq!(m, Motivo::Largo);
        assert!(
            prop.len() <= MAX_BYTES_NOMBRE && prop.ends_with(".txt"),
            "{}",
            prop.len()
        );
        assert_eq!(motivo(&prop), None);
        assert_eq!(motivo(&"a".repeat(255)), None);
        assert_eq!(motivo(&"a".repeat(256)), Some(Motivo::Largo));
        // La propuesta siempre vale.
        for n in [
            "a:b",
            "CON.",
            " .",
            "AUX . txt",
            "x~1",
            "\u{200B}",
            "PRN.txt.",
            "a?b~2.c",
        ] {
            let pr = proponer(n);
            assert_eq!(motivo(&pr), None, "{n} → {pr}");
        }
    }

    #[test]
    fn un_nombre_libre_sin_distinguir_mayusculas() {
        let ocupadas = [clave("Informe.txt"), clave("informe (2).TXT")];
        let ocupado = |k: &str| ocupadas.iter().any(|o| o == k);
        assert_eq!(libre("INFORME.txt", ocupado), "INFORME (3).txt");
        assert_eq!(libre("otro.txt", ocupado), "otro.txt");
        assert_eq!(largo_de_ruta("a/ñ/😀"), 6);
    }

    #[test]
    fn la_clave_no_distingue_mayusculas() {
        assert_eq!(clave("Informe.MD"), clave("informe.md"));
        assert_eq!(clave("ÁRBOL"), "árbol");
    }

    #[test]
    fn exclusiones_fijas() {
        for n in [
            "~$informe.docx",
            "a.tmp",
            "Thumbs.db",
            ".DS_Store",
            "desktop.ini",
            ".informe.md.atm-sust-12-3.tmp",
        ] {
            assert!(excluido_fijo(n), "{n}");
        }
        for n in ["informe.docx", "tmp", "notas.txt", "thumbs.dbx"] {
            assert!(!excluido_fijo(n), "{n}");
        }
    }

    #[test]
    fn categoria_por_extension_provisional() {
        assert_eq!(categoria_por_extension("a.MD"), Categoria::Texto);
        assert_eq!(categoria_por_extension("main.rs"), Categoria::Texto);
        assert_eq!(categoria_por_extension("x.docx"), Categoria::Binario);
        assert_eq!(categoria_por_extension("foto.jpg"), Categoria::Asset);
        assert_eq!(categoria_por_extension("sin_extension"), Categoria::Asset);
    }
}
