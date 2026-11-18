//! Prueba de concepto de D-58: conservar la versión anterior de un documento con un
//! **enlace duro** en vez de con una copia (set D de la fase 0).
//!
//! Un enlace duro es un segundo nombre para el mismo archivo en el mismo disco: no ocupa
//! espacio. Qué pasa con él cuando un programa guarda depende de **cómo** guarda:
//!
//! - Si el programa escribe un archivo nuevo y lo pone en el lugar del antiguo (lo que hacen
//!   Word, Excel y la mayoría de programas de documentos), el nombre original pasa a
//!   apuntar al archivo nuevo y el enlace sigue apuntando al antiguo: **la versión anterior
//!   se conserva sin haberla copiado**.
//! - Si el programa escribe encima del mismo archivo (lo que hace el Bloc de notas), el
//!   enlace ve el contenido nuevo: **la versión anterior se pierde**.
//!
//! Este módulo crea el enlace y dice cuál de los dos casos ha ocurrido. Solo usa funciones
//! estándar (sin `unsafe`). Las formas de guardar se simulan en los tests; con programas de
//! verdad se prueba a mano con `--example enlace`.

use std::fs;
use std::io;
use std::path::Path;

/// Qué pasó con la versión anterior tras guardar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resultado {
    /// El enlace conserva el contenido anterior y el archivo tiene contenido nuevo.
    Conservada,
    /// El enlace tiene el contenido nuevo: el programa escribió encima.
    Perdida,
    /// El archivo no ha cambiado desde que se creó el enlace.
    SinCambios,
    /// El enlace no tiene ni el contenido anterior ni el actual (guardado a medias u otro
    /// cambio intermedio).
    Otro,
}

/// Crea en `enlace` un enlace duro a `archivo`. Los dos deben estar en el mismo volumen.
pub fn crear(archivo: &Path, enlace: &Path) -> io::Result<()> {
    fs::hard_link(archivo, enlace)
}

/// Compara el enlace con el contenido que tenía el archivo al crearlo (`anterior`) y con el
/// archivo de ahora.
pub fn comprobar(archivo: &Path, enlace: &Path, anterior: &[u8]) -> io::Result<Resultado> {
    let en_enlace = fs::read(enlace)?;
    let actual = fs::read(archivo)?;
    Ok(if actual == anterior && en_enlace == anterior {
        Resultado::SinCambios
    } else if en_enlace == anterior {
        Resultado::Conservada
    } else if en_enlace == actual {
        Resultado::Perdida
    } else {
        Resultado::Otro
    })
}

/// Formas de guardar de los programas, para los tests.
pub mod guardar {
    use std::fs;
    use std::io::{self, Write};
    use std::path::Path;

    fn temporal(archivo: &Path, prefijo: &str) -> std::path::PathBuf {
        let nombre = archivo.file_name().unwrap_or_default().to_string_lossy();
        archivo.with_file_name(format!("{prefijo}{nombre}.tmp"))
    }

    /// Escribe encima del mismo archivo (Bloc de notas).
    pub fn encima(archivo: &Path, nuevo: &[u8]) -> io::Result<()> {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(archivo)?;
        f.write_all(nuevo)
    }

    /// Escribe un temporal y lo renombra sobre el original (muchos editores).
    pub fn temporal_y_renombrar(archivo: &Path, nuevo: &[u8]) -> io::Result<()> {
        let t = temporal(archivo, "~n-");
        fs::write(&t, nuevo)?;
        fs::rename(&t, archivo)
    }

    /// Como Word: escribe un temporal, aparta el original con otro nombre, pone el temporal
    /// en su sitio y borra el apartado.
    pub fn como_word(archivo: &Path, nuevo: &[u8]) -> io::Result<()> {
        let t = temporal(archivo, "~WRD-");
        let apartado = temporal(archivo, "~WRL-");
        fs::write(&t, nuevo)?;
        fs::rename(archivo, &apartado)?;
        fs::rename(&t, archivo)?;
        fs::remove_file(&apartado)
    }

    /// Borra el original y escribe uno nuevo con el mismo nombre.
    pub fn borrar_y_crear(archivo: &Path, nuevo: &[u8]) -> io::Result<()> {
        fs::remove_file(archivo)?;
        fs::write(archivo, nuevo)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atmosphere_core::pruebas::CarpetaDePrueba;

    type Guardar = fn(&Path, &[u8]) -> io::Result<()>;

    fn probar(nombre: &str, guardar: Guardar) -> Resultado {
        let d = CarpetaDePrueba::nueva(&format!("enlace-{nombre}")).unwrap();
        let archivo = d.join("informe.docx");
        let enlace = d.join("historial-informe");
        fs::write(&archivo, b"version 1").unwrap();
        crear(&archivo, &enlace).unwrap();
        assert_eq!(
            comprobar(&archivo, &enlace, b"version 1").unwrap(),
            Resultado::SinCambios
        );
        guardar(&archivo, b"version 2, mas larga").unwrap();
        assert_eq!(fs::read(&archivo).unwrap(), b"version 2, mas larga");
        comprobar(&archivo, &enlace, b"version 1").unwrap()
    }

    /// D-58: quien guarda con un archivo nuevo deja la versión anterior en el enlace.
    #[test]
    fn guardar_con_un_archivo_nuevo_conserva_la_version_anterior_en_el_enlace() {
        assert_eq!(
            probar("renombrar", guardar::temporal_y_renombrar),
            Resultado::Conservada
        );
        assert_eq!(probar("word", guardar::como_word), Resultado::Conservada);
        assert_eq!(
            probar("borrar", guardar::borrar_y_crear),
            Resultado::Conservada
        );
    }

    /// D-58: quien escribe encima se lleva también el enlace. Hay que saberlo y detectarlo.
    #[test]
    fn escribir_encima_pierde_la_version_anterior_y_se_detecta() {
        assert_eq!(probar("encima", guardar::encima), Resultado::Perdida);
    }

    /// Un segundo guardado no toca lo que conserva el primer enlace.
    #[test]
    fn el_enlace_no_cambia_con_guardados_posteriores() {
        let d = CarpetaDePrueba::nueva("enlace-dos").unwrap();
        let (archivo, enlace) = (d.join("hoja.xlsx"), d.join("historial-hoja"));
        fs::write(&archivo, b"uno").unwrap();
        crear(&archivo, &enlace).unwrap();
        guardar::como_word(&archivo, b"dos").unwrap();
        guardar::como_word(&archivo, b"tres").unwrap();
        guardar::encima(&archivo, b"cuatro").unwrap();
        assert_eq!(fs::read(&enlace).unwrap(), b"uno");
        assert_eq!(
            comprobar(&archivo, &enlace, b"uno").unwrap(),
            Resultado::Conservada
        );
    }
}
