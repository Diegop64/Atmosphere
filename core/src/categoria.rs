//! Categoría de un contenido por lo que tiene dentro (ARQ 6.3; set C de la fase 1, HU-1.06).
//!
//! Se miran los primeros bytes ([`CABEZA`]) y se contrastan con la extensión:
//!
//! - **Firmas conocidas:** PDF, Office (zip y el formato antiguo OLE), PSD y otros documentos
//!   son `binario`; imágenes, vídeo, audio y comprimidos son `asset`.
//! - **Texto:** con marca de UTF-8 o UTF-16, o UTF-8 válido sin bytes de control (salvo
//!   tabulador, saltos de línea, avance de página y escape). Un archivo vacío es texto.
//! - **Lo demás** (binario sin firma conocida) es `binario`: no se copia (`D-58`) y conserva
//!   sus versiones con el enlace duro, que no cuesta nada.
//!
//! Si la extensión es conocida y dice otra cosa que el contenido, el archivo es **sospechoso**
//! y se trata como `binario` (ARQ 6.3): ni se pierde su historial como si fuera un asset ni se
//! copia como si fuera texto. La detección es una comodidad, no un control de seguridad.
//!
//! Los umbrales de tamaño no se deciden aquí: un texto de más de 50 MB sigue siendo texto,
//! pero sin copia anticipada (lo decide quien guarda, con `space.large_file_threshold`), y
//! por encima de 5 MB (`space.text_threshold`) no se calculan diferencias línea a línea
//! (`D-76`).

use crate::nombres::{categoria_por_extension, Categoria};

/// Bytes del principio del archivo que se miran.
pub const CABEZA: usize = 8 * 1024;

/// Lo que se ha decidido de un contenido.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Deteccion {
    /// Categoría con la que se guarda.
    pub categoria: Categoria,
    /// Tipo detectado, en palabras cortas (`texto`, `pdf`, `office`, `jpeg`…), para
    /// `versions.mime` y el panel de detalles.
    pub tipo: &'static str,
    /// Si la extensión decía otra cosa que el contenido.
    pub sospechoso: bool,
}

/// Lo que dice la firma de los primeros bytes, si la hay.
fn por_firma(c: &[u8]) -> Option<(Categoria, &'static str)> {
    let empieza = |p: &[u8]| c.starts_with(p);
    let en = |pos: usize, p: &[u8]| c.len() >= pos + p.len() && &c[pos..pos + p.len()] == p;
    use Categoria::{Asset, Binario};
    Some(if empieza(b"%PDF-") {
        (Binario, "pdf")
    } else if empieza(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]) {
        (Binario, "office-antiguo")
    } else if empieza(b"8BPS") {
        (Binario, "psd")
    } else if empieza(b"{\\rtf") {
        (Binario, "rtf")
    } else if empieza(b"PK\x03\x04") || empieza(b"PK\x05\x06") {
        // Zip: lo que haya dentro decide (Office, OpenDocument, epub…). La extensión dice
        // si es un comprimido o un documento; ver `detectar`.
        (Binario, "zip")
    } else if empieza(&[0xFF, 0xD8, 0xFF]) {
        (Asset, "jpeg")
    } else if empieza(b"\x89PNG\r\n\x1a\n") {
        (Asset, "png")
    } else if empieza(b"GIF87a") || empieza(b"GIF89a") {
        (Asset, "gif")
    } else if empieza(b"RIFF") && en(8, b"WEBP") {
        (Asset, "webp")
    } else if empieza(b"RIFF") && en(8, b"WAVE") {
        (Asset, "wav")
    } else if empieza(b"RIFF") && en(8, b"AVI ") {
        (Asset, "avi")
    } else if empieza(b"II*\0") || empieza(b"MM\0*") {
        (Asset, "tiff")
    } else if en(4, b"ftyp") {
        // MP4, MOV, HEIC, M4A…
        (Asset, "mp4")
    } else if empieza(&[0x1A, 0x45, 0xDF, 0xA3]) {
        (Asset, "mkv")
    } else if empieza(b"ID3") || empieza(b"fLaC") || empieza(b"OggS") {
        (Asset, "audio")
    } else if c.len() >= 2 && c[0] == 0xFF && (c[1] & 0xE0) == 0xE0 && c[1] < 0xFE {
        (Asset, "mp3")
    } else if empieza(b"7z\xBC\xAF\x27\x1C") {
        (Asset, "7z")
    } else if empieza(b"Rar!\x1A\x07") {
        (Asset, "rar")
    } else if empieza(&[0x1F, 0x8B]) {
        (Asset, "gzip")
    } else {
        return None;
    })
}

/// ¿Parece texto?
fn es_texto(c: &[u8], completo: bool) -> bool {
    if c.is_empty()
        || c.starts_with(&[0xEF, 0xBB, 0xBF])
        || c.starts_with(&[0xFF, 0xFE])
        || c.starts_with(&[0xFE, 0xFF])
    {
        return true;
    }
    let valido = match std::str::from_utf8(c) {
        Ok(_) => true,
        // Si se ha cortado a mitad de un carácter al final de la cabeza, vale.
        Err(e) => !completo && e.error_len().is_none() && c.len() - e.valid_up_to() < 4,
    };
    valido
        && !c
            .iter()
            .any(|&b| b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r' | 0x0C | 0x1B))
}

const ZIP_COMPRIMIDOS: &[&str] = &["zip", "jar", "apk", "nupkg", "whl"];

/// Decide la categoría de un contenido por su cabeza (los primeros [`CABEZA`] bytes o
/// menos; `completo` dice si la cabeza es el archivo entero) y su nombre.
pub fn detectar(nombre: &str, cabeza: &[u8], completo: bool) -> Deteccion {
    let ext = nombre
        .rsplit_once('.')
        .map(|(_, e)| e.to_lowercase())
        .unwrap_or_default();
    let por_ext = categoria_por_extension(nombre);
    // `categoria_por_extension` da asset a lo desconocido: aquí importa si la extensión es
    // conocida de verdad.
    let conocida = |c: Categoria| match c {
        Categoria::Asset => crate::nombres::extension_de_asset(&ext),
        _ => true,
    };
    let marca_de_texto = cabeza.starts_with(&[0xEF, 0xBB, 0xBF])
        || cabeza.starts_with(&[0xFF, 0xFE])
        || cabeza.starts_with(&[0xFE, 0xFF]);
    let firma = if marca_de_texto {
        None
    } else {
        por_firma(cabeza)
    };
    let (categoria, tipo) = match firma {
        Some((_, "zip")) if ZIP_COMPRIMIDOS.contains(&ext.as_str()) => (Categoria::Asset, "zip"),
        Some((_, "zip")) if por_ext == Categoria::Binario => (Categoria::Binario, "office"),
        Some(f) => f,
        None if es_texto(cabeza, completo) => (Categoria::Texto, "texto"),
        None => (Categoria::Binario, "binario"),
    };
    let sospechoso = conocida(por_ext) && por_ext != categoria;
    Deteccion {
        categoria: if sospechoso {
            Categoria::Binario
        } else {
            categoria
        },
        tipo,
        sospechoso,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(n: &str, c: &[u8]) -> Deteccion {
        detectar(n, c, true)
    }

    #[test]
    fn textos() {
        assert_eq!(d("a.md", b"# Hola\n\nmundo").categoria, Categoria::Texto);
        assert_eq!(
            d("sin-extension", "año ñu\r\n".as_bytes()).categoria,
            Categoria::Texto
        );
        assert_eq!(d("vacio.txt", b"").categoria, Categoria::Texto);
        let utf16 = [0xFF, 0xFE, b'h', 0, b'o', 0];
        assert_eq!(d("a.txt", &utf16).categoria, Categoria::Texto);
        // Cortado a mitad de una «ñ» al final de la cabeza.
        let mut c = "año ñ".as_bytes().to_vec();
        c.pop();
        assert_eq!(detectar("a.txt", &c, false).categoria, Categoria::Texto);
        assert_eq!(detectar("a.txt", &c, true).categoria, Categoria::Binario);
    }

    #[test]
    fn documentos_y_assets_por_firma() {
        assert_eq!(d("x.pdf", b"%PDF-1.7\n...").categoria, Categoria::Binario);
        assert_eq!(d("x.docx", b"PK\x03\x04resto").tipo, "office");
        assert_eq!(
            d("x.docx", b"PK\x03\x04resto").categoria,
            Categoria::Binario
        );
        assert_eq!(d("x.zip", b"PK\x03\x04resto").categoria, Categoria::Asset);
        assert_eq!(
            d("foto.jpg", &[0xFF, 0xD8, 0xFF, 0xE0]).categoria,
            Categoria::Asset
        );
        assert_eq!(
            d("v.mp4", b"\0\0\0\x18ftypisom").categoria,
            Categoria::Asset
        );
        assert_eq!(d("p.psd", b"8BPS\0\x01").categoria, Categoria::Binario);
    }

    #[test]
    fn binario_sin_firma_es_documento() {
        let x = d("datos.dat", &[0, 1, 2, 3, 0xFF, 0x00]);
        assert_eq!((x.categoria, x.sospechoso), (Categoria::Binario, false));
    }

    #[test]
    fn extension_que_miente() {
        // Un .txt que es un ejecutable, una foto que es texto, un .docx que es un JPEG.
        for (n, c) in [
            ("leeme.txt", &b"MZ\x90\0\x03\0\0\0"[..]),
            ("foto.jpg", &b"hola, soy texto"[..]),
            ("informe.docx", &[0xFF, 0xD8, 0xFF, 0xE0][..]),
        ] {
            let x = d(n, c);
            assert!(x.sospechoso, "{n}");
            assert_eq!(x.categoria, Categoria::Binario, "{n}");
        }
        // Extensión desconocida: no hay nada que contrastar.
        assert!(!d("x.qwe", b"texto").sospechoso);
        assert!(!d("x.qwe", &[0xFF, 0xD8, 0xFF]).sospechoso);
    }
}
