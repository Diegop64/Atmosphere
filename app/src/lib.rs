//! Interfaz de la aplicación (Tauri 2).
//!
//! Por ahora es la prueba de concepto de la tarea TT-0.02: una ventana mínima que pide un
//! dato al núcleo en Rust y lo muestra. La lógica vive en `atmosphere-core`; este módulo
//! solo la expone a la ventana mediante comandos.

use std::sync::OnceLock;
use std::time::Instant;

use atmosphere_core::db::{self, DbKind};
use serde::Serialize;

/// Momento en que arrancó el proceso, para medir el tiempo hasta la primera respuesta.
static ARRANQUE: OnceLock<Instant> = OnceLock::new();

/// Versión de esquema de una clase de base de datos.
#[derive(Debug, Serialize)]
pub struct Esquema {
    /// `space`, `device` o `replica`.
    pub base: &'static str,
    /// Versión leída de una base recién creada en memoria por el núcleo.
    pub version: u32,
}

/// Lo que la ventana muestra: datos que solo el núcleo conoce.
#[derive(Debug, Serialize)]
pub struct InfoNucleo {
    /// Versión del programa.
    pub version_app: &'static str,
    /// Versión del SQLite incluido.
    pub version_sqlite: &'static str,
    /// Una entrada por clase de base.
    pub esquemas: Vec<Esquema>,
    /// Milisegundos desde que arrancó el proceso hasta que la ventana pidió este dato.
    pub ms_desde_arranque: u128,
}

/// Crea cada base en memoria con las migraciones del núcleo y lee su versión.
///
/// Es una ida y vuelta real al núcleo: si el esquema de `docs/esquema/` cambia de versión,
/// el número de la ventana cambia sin tocar la interfaz.
pub fn info_nucleo() -> Result<InfoNucleo, String> {
    let mut esquemas = Vec::new();
    for (base, clase) in [
        ("space", DbKind::Space),
        ("device", DbKind::Device),
        ("replica", DbKind::Replica),
    ] {
        let conn = db::open_in_memory(clase).map_err(|e| e.to_string())?;
        let version = db::schema_version(&conn).map_err(|e| e.to_string())?;
        esquemas.push(Esquema { base, version });
    }
    let ms_desde_arranque = ARRANQUE.get().map_or(0, |t| t.elapsed().as_millis());
    Ok(InfoNucleo {
        version_app: env!("CARGO_PKG_VERSION"),
        version_sqlite: db::sqlite_version(),
        esquemas,
        ms_desde_arranque,
    })
}

/// Comando que la ventana llama con `invoke("info_nucleo")`.
#[tauri::command]
fn cmd_info_nucleo() -> Result<InfoNucleo, String> {
    info_nucleo()
}

/// Arranca la app. En escritorio lo llama `main`; en iPhone (set G) será el punto de entrada.
///
/// # Panics
///
/// Si Tauri no puede crear la ventana (por ejemplo, falta WebView2 en Windows).
#[allow(clippy::expect_used)]
pub fn run() {
    let _ = ARRANQUE.set(Instant::now());
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![cmd_info_nucleo])
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar la ventana de Atmosphere");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_nucleo_devuelve_las_tres_versiones_de_esquema() {
        let info = info_nucleo().unwrap();
        let bases: Vec<_> = info.esquemas.iter().map(|e| e.base).collect();
        assert_eq!(bases, ["space", "device", "replica"]);
        for e in &info.esquemas {
            let esperada = match e.base {
                "space" => DbKind::Space.latest_version(),
                "device" => DbKind::Device.latest_version(),
                _ => DbKind::Replica.latest_version(),
            };
            assert_eq!(e.version, esperada, "base {}", e.base);
            assert!(e.version >= 1);
        }
        assert!(!info.version_sqlite.is_empty());
    }
}
