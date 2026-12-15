//! Nombres de archivo: clave para comparar sin distinguir mayúsculas (INV-11), exclusiones
//! fijas (ARQ 6.5) y categoría provisional por extensión (ARQ 6.3).
//!
//! **Provisional (set B de la fase 1):** la clave es el nombre en minúsculas de Unicode. La
//! normalización NFC y el plegado de Unicode 15.1 que pide P-14 llegan en el set J (HU-1.24),
//! junto con los nombres que no valen en otros sistemas. La categoría por extensión la
//! corrige el set C, que lee el contenido (ARQ 6.3: manda el contenido real).

/// Clave de comparación de un nombre dentro de su carpeta (`entries.name_key`).
pub fn clave(nombre: &str) -> String {
    nombre.to_lowercase()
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
