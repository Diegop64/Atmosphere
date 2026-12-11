//! Interfaz de la aplicación (Tauri 2).
//!
//! Desde el set A de la fase 1, la ventana principal (HU-1.01), el asistente del primer
//! arranque con la identidad del equipo (HU-1.02) y Ajustes y estado (HU-1.03). La lógica
//! vive en `atmosphere-core` (datos del equipo) y en `atmosphere-platform` (la clave en el
//! chip, el cifrado del disco); [`nucleo`] la junta sin depender de Tauri, y este archivo
//! solo la expone a la ventana con comandos.
//!
//! ARQ 9.8: la ventana no recibe rutas ni toca el disco; llama a comandos con datos simples y
//! muestra los textos como texto, nunca como HTML.

pub mod nucleo;

use atmosphere_core::equipo::Ventana;
use nucleo::{Ajustes, Aviso, InfoIdentidad, InfoVolumen, Inicio, Nucleo, Resultado};
use tauri::{Manager, State};

// ── Comandos: cada uno llama a un método de `Nucleo` y nada más ─────────────────────────

/// Estado al abrir: en qué paso está el asistente.
#[tauri::command]
fn inicio(n: State<'_, Nucleo>) -> Inicio {
    n.inicio()
}

/// Guarda el paso del asistente y devuelve el que queda.
#[tauri::command]
fn poner_paso(n: State<'_, Nucleo>, paso: String) -> Resultado<&'static str> {
    n.poner_paso(&paso)
}

/// V-11-E03. Asíncrono: crear la clave en el TPM tarda y la ventana no debe congelarse.
#[tauri::command]
async fn crear_identidad(n: State<'_, Nucleo>, nombre: String) -> Resultado<InfoIdentidad> {
    n.crear_identidad(&nombre)
}

/// V-11-E04.
#[tauri::command]
fn elegir_modo(n: State<'_, Nucleo>, modo: String) -> Resultado<()> {
    n.elegir_modo(&modo)
}

/// V-11-E05.
#[tauri::command]
async fn volumenes(n: State<'_, Nucleo>) -> Resultado<Vec<InfoVolumen>> {
    Ok(n.volumenes())
}

/// V-13.
#[tauri::command]
async fn ajustes(n: State<'_, Nucleo>) -> Resultado<Ajustes> {
    Ok(n.ajustes())
}

/// V-13-E08.
#[tauri::command]
fn cambiar_nombre(n: State<'_, Nucleo>, nombre: String) -> Resultado<String> {
    n.cambiar_nombre(&nombre)
}

/// V-15-E04.
#[tauri::command]
async fn avisos(n: State<'_, Nucleo>) -> Resultado<Vec<Aviso>> {
    Ok(n.avisos())
}

/// A-10: «Recordármelo más tarde».
#[tauri::command]
fn posponer_aviso(n: State<'_, Nucleo>, id: String) {
    n.posponer_aviso(&id);
}

/// A-10: «Cómo activarlo». Abre el panel de BitLocker de Windows (o, en las ediciones Home,
/// el cifrado de dispositivo de Configuración). Sin abrir páginas web desde la ventana
/// (ARQ 9.8).
#[tauri::command]
fn ayuda_cifrado() -> Resultado<()> {
    #[cfg(windows)]
    {
        use std::process::Command;
        let panel = Command::new("control.exe")
            .args(["/name", "Microsoft.BitLockerDriveEncryption"])
            .spawn();
        if panel.is_err() {
            Command::new("explorer.exe")
                .arg("ms-settings:deviceencryption")
                .spawn()
                .map_err(|e| format!("No se pudo abrir la ayuda de BitLocker: {e}"))?;
        }
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err("Esta ayuda solo existe en Windows.".into())
    }
}

/// Archivo › Salir (`Ctrl+Q`): guarda el tamaño de la ventana y cierra la app.
#[tauri::command]
fn salir(ventana: tauri::Window, n: State<'_, Nucleo>) {
    guardar_ventana(&ventana, &n);
    ventana.app_handle().exit(0);
}

// ── Tamaño de la ventana (HU-1.01) ──────────────────────────────────────────────────────

fn guardar_ventana(ventana: &tauri::Window, n: &Nucleo) {
    let maximizada = ventana.is_maximized().unwrap_or(false);
    // Maximizada: se guarda la marca y se conserva el tamaño normal que ya había.
    let (ancho, alto) = if maximizada {
        n.ventana().map_or((1200, 760), |v| (v.ancho, v.alto))
    } else {
        let escala = ventana.scale_factor().unwrap_or(1.0);
        let Ok(fisico) = ventana.inner_size() else {
            return;
        };
        let logico = fisico.to_logical::<f64>(escala);
        (logico.width.round() as u32, logico.height.round() as u32)
    };
    let _ = n.guardar_ventana(Ventana {
        ancho,
        alto,
        maximizada,
    });
}

fn restaurar_ventana(app: &tauri::App) {
    let Some(ventana) = app.get_webview_window("main") else {
        return;
    };
    if let Some(v) = app.state::<Nucleo>().ventana() {
        let _ = ventana.set_size(tauri::LogicalSize::new(
            f64::from(v.ancho),
            f64::from(v.alto),
        ));
        if v.maximizada {
            let _ = ventana.maximize();
        }
    }
    // La ventana arranca oculta (tauri.conf.json) para no verla cambiar de tamaño.
    let _ = ventana.show();
}

/// Arranca la app. En escritorio lo llama `main`.
///
/// # Panics
///
/// Si Tauri no puede crear la ventana (por ejemplo, falta WebView2 en Windows).
#[allow(clippy::expect_used)]
pub fn run() {
    tauri::Builder::default()
        .manage(Nucleo::arrancar())
        .setup(|app| {
            restaurar_ventana(app);
            Ok(())
        })
        .on_window_event(|ventana, evento| {
            if let tauri::WindowEvent::CloseRequested { .. } = evento {
                guardar_ventana(ventana, &ventana.state::<Nucleo>());
            }
        })
        .invoke_handler(tauri::generate_handler![
            inicio,
            poner_paso,
            crear_identidad,
            elegir_modo,
            volumenes,
            ajustes,
            cambiar_nombre,
            avisos,
            posponer_aviso,
            ayuda_cifrado,
            salir
        ])
        .run(tauri::generate_context!())
        .expect("no se pudo iniciar la ventana de Atmosphere");
}
