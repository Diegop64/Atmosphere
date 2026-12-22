//! Los temporales que la app deja en la carpeta compartida si se cierra de golpe, y su
//! limpieza al arrancar (set L de la fase 1, HU-1.43; ARQ 6.4; TT-0.03; `D-86`).
//!
//! La app escribe sus temporales en la misma carpeta que su destino, siempre con un nombre que
//! lleva el número del proceso que los crea:
//!
//! - `.<nombre>.atm-sust-<proceso>-<n>.tmp`: el contenido que va a sustituir a un archivo
//!   (restaurar, `D-69`; `platform::sustitucion`, TT-0.03).
//! - `.<nombre>.atm-apartado-<proceso>-<n>.tmp`: el archivo apartado mientras se restaura.
//! - `.atm-restaurar-<proceso>-<n>`: la carpeta donde se monta lo que vuelve de la papelera
//!   (set K).
//! - `.atm-despertar-<proceso>`: el archivo vacío con el que la vigilancia de Windows se
//!   despierta al cerrar (se crea y se borra al momento).
//!
//! Al abrir la cola, el diario de intenciones termina o deshace lo que se cortó y quita sus
//! temporales. Lo que quede después es de un proceso que murió en un momento sin intención
//! apuntada (por ejemplo, con el temporal escrito y antes de apuntar la restauración, o con
//! todo hecho y antes de borrar el apartado). Eso es lo que borra [`limpiar`]: solo lo que
//! casa exactamente con esos nombres, de **otro** proceso, y que **ninguna intención
//! abierta** usa (una restauración que espera porque el archivo está en uso conserva el suyo
//! aunque se cierre la app).

use std::collections::HashSet;
use std::ffi::OsString;
use std::path::Path;

use rusqlite::Connection;

use crate::papelera::{self, Pendiente};

/// Si `nombre` es un temporal de la app, el número del proceso que lo creó.
pub fn de_la_app(nombre: &str) -> Option<u32> {
    // `<proceso>-<n>` con dígitos, y nada más.
    let numeros = |s: &str| -> Option<u32> {
        let (p, n) = s.split_once('-')?;
        let digitos = |x: &str| !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit());
        (digitos(p) && digitos(n)).then(|| p.parse().ok())?
    };
    if let Some(resto) = nombre.strip_prefix(papelera::PREFIJO_TEMPORAL) {
        return numeros(resto);
    }
    if let Some(resto) = nombre.strip_prefix(".atm-despertar-") {
        let digitos = !resto.is_empty() && resto.bytes().all(|b| b.is_ascii_digit());
        return if digitos { resto.parse().ok() } else { None };
    }
    if !nombre.starts_with('.') {
        return None;
    }
    let sin_tmp = nombre.strip_suffix(".tmp")?;
    for marca in [".atm-sust-", ".atm-apartado-"] {
        if let Some(i) = sin_tmp.rfind(marca) {
            // Antes de la marca, el nombre del archivo (`.` + al menos un carácter).
            if i >= 2 {
                return numeros(&sin_tmp[i + marca.len()..]);
            }
        }
    }
    None
}

/// Los nombres que usan las intenciones abiertas (restaurar y papelera).
///
/// # Errors
///
/// Los de SQLite.
pub fn en_intenciones(conn: &Connection) -> rusqlite::Result<HashSet<OsString>> {
    let mut v: HashSet<OsString> = crate::cola::nombres_en_intenciones(conn)?
        .into_iter()
        .collect();
    let cargas: Vec<Vec<u8>> = conn
        .prepare("SELECT payload FROM intents WHERE kind = ?1")?
        .query_map([papelera::INTENCION_PAPELERA], |f| f.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    for c in &cargas {
        if let Some(p) = Pendiente::leer(c) {
            if let Some(n) = p.temporal.file_name() {
                v.insert(n.to_os_string());
            }
        }
    }
    Ok(v)
}

/// Lo que se borró.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Limpieza {
    /// Rutas relativas de lo borrado.
    pub borrados: Vec<String>,
    /// Los que no se pudieron borrar, con el motivo (se intentará en el próximo arranque).
    pub fallidos: Vec<(String, String)>,
}

/// Borra, de las rutas relativas `rutas` (lo que encontró el recorrido de `raiz`), los
/// temporales de la app que no son de este proceso ni de una intención abierta. Una carpeta
/// de la papelera se borra con lo que tenga dentro; lo de dentro de ella no hace falta
/// mirarlo.
///
/// # Errors
///
/// Los de SQLite al leer las intenciones.
pub fn limpiar<'a>(
    conn: &Connection,
    raiz: &Path,
    rutas: impl IntoIterator<Item = &'a str>,
) -> rusqlite::Result<Limpieza> {
    let usados = en_intenciones(conn)?;
    let yo = std::process::id();
    let mut l = Limpieza::default();
    let mut carpetas_borradas: Vec<String> = Vec::new();
    for rel in rutas {
        if carpetas_borradas
            .iter()
            .any(|c| rel.starts_with(c.as_str()) && rel[c.len()..].starts_with('/'))
        {
            continue;
        }
        let nombre = rel.rsplit('/').next().unwrap_or(rel);
        let Some(proceso) = de_la_app(nombre) else {
            continue;
        };
        if proceso == yo || usados.contains(&OsString::from(nombre)) {
            continue;
        }
        let ruta = crate::nombres::ruta_en_disco(raiz, rel);
        let Ok(m) = std::fs::symlink_metadata(&ruta) else {
            continue;
        };
        let r = if m.is_dir() {
            std::fs::remove_dir_all(&ruta)
        } else {
            std::fs::remove_file(&ruta)
        };
        match r {
            Ok(()) => {
                if m.is_dir() {
                    carpetas_borradas.push(rel.to_string());
                }
                l.borrados.push(rel.to_string());
            }
            Err(e) => l.fallidos.push((rel.to_string(), e.to_string())),
        }
    }
    Ok(l)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reconoce_solo_los_nombres_de_la_app() {
        assert_eq!(de_la_app(".informe.md.atm-sust-1234-7.tmp"), Some(1234));
        assert_eq!(de_la_app(".a.atm-apartado-9-0.tmp"), Some(9));
        assert_eq!(de_la_app(".atm-restaurar-55-2"), Some(55));
        assert_eq!(de_la_app(".con espacios .docx.atm-sust-1-2.tmp"), Some(1));
        assert_eq!(de_la_app(".atm-despertar-4321"), Some(4321));
        for no in [
            "informe.md.atm-sust-1-2.tmp",  // sin el punto inicial
            ".informe.md.atm-sust-1-2",     // sin .tmp
            ".informe.md.atm-sust-x-2.tmp", // proceso no numérico
            ".informe.md.atm-sust-1.tmp",   // sin contador
            ".informe.md.atm-sust-1-2-3.tmp",
            ".atm-sust-1-2.tmp", // sin nombre delante
            ".atm-restaurar-1",
            ".atm-restaurar-1-2-x",
            "notas.tmp",
            ".atm-despertar-",
            ".atm-despertar-12-3",
        ] {
            assert_eq!(de_la_app(no), None, "{no}");
        }
    }
}
