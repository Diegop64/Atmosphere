//! La ventana, el icono de junto al reloj y salir (HU-1.48; ARQ 6.13; V-15-E07, A-20;
//! `D-48`, `D-96`).
//!
//! - **Cerrar la ventana la quita del todo** (libera su memoria, que es casi toda la de la
//!   app) y la app sigue. Al abrirla otra vez vuelve a donde se estaba ([`Volver`]).
//! - **El icono** dice si hay algo en marcha o algo que revisar, con dibujo y con texto, no
//!   solo con color. Su menú: Abrir, Tareas y transferencias y Salir.
//! - **Salir** pregunta si hay algo a medias, cierra en orden (el último punto de control de
//!   cada carpeta queda firmado) y termina.
//!
//! Lo que decide qué dice el icono y qué está a medias es [`crate::nucleo`]; aquí solo se
//! enseña.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use atmosphere_core::equipo::Ventana;
use serde::Serialize;
use tauri::image::Image;
use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Manager, WebviewWindow, WebviewWindowBuilder};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use crate::navegacion;
use crate::nucleo::{EstadoIcono, Icono, Nucleo};

const VENTANA: &str = "main";
const ICONO: &str = "principal";

/// Dónde ir al volver a abrir la ventana.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Volver {
    /// La carpeta compartida que se veía (vacía: ninguna).
    pub espacio: String,
    /// La carpeta de dentro (vacía: la compartida).
    pub carpeta: String,
    /// En vez de eso: `tareas`, o el tipo del aviso que se ha pulsado.
    pub ir: String,
    /// La carpeta compartida de ese aviso.
    pub ir_espacio: String,
    /// Ya hubo otra ventana desde que se abrió la app.
    pub reabierta: bool,
}

/// Lo que se recuerda con la ventana cerrada.
#[derive(Debug, Default)]
pub struct Bandeja {
    /// Hay icono: sin él, cerrar la ventana cierra la app (si no, no habría cómo volver).
    hay_icono: AtomicBool,
    /// Ya se ha preguntado al cerrar: si la ventana no contesta, la segunda vez se cierra.
    preguntado: AtomicBool,
    /// Saliendo de verdad.
    saliendo: AtomicBool,
    volver: Mutex<Volver>,
    /// Que dos avisos a la vez no creen dos ventanas.
    abriendo: Mutex<()>,
    /// Se ha pulsado «Seguir abierta» (A-41).
    seguir: AtomicBool,
    /// Si el sistema tiene notificaciones y si las enseña.
    hay_avisos: AtomicBool,
    avisos_permitidos: AtomicBool,
}

impl Bandeja {
    /// Dónde está la ventana.
    pub fn recordar(&self, espacio: String, carpeta: String) {
        if let Ok(mut v) = self.volver.lock() {
            v.espacio = espacio;
            v.carpeta = carpeta;
        }
    }

    /// Dónde estaba, para la ventana nueva. A dónde ir, solo una vez.
    pub fn volver(&self) -> Volver {
        let Ok(mut v) = self.volver.lock() else {
            return Volver::default();
        };
        let r = v.clone();
        v.ir.clear();
        v.ir_espacio.clear();
        v.reabierta = true;
        r
    }

    /// «Seguir abierta».
    pub fn pedir_seguir(&self) {
        self.seguir.store(true, Ordering::SeqCst);
    }

    /// Si se ha pulsado «Seguir abierta» desde la última vez que se preguntó.
    pub fn tomar_seguir(&self) -> bool {
        self.seguir.swap(false, Ordering::SeqCst)
    }

    /// Cómo están las notificaciones del sistema.
    pub fn poner_avisos(&self, hay: bool, permitidos: bool) {
        self.hay_avisos.store(hay, Ordering::SeqCst);
        self.avisos_permitidos.store(permitidos, Ordering::SeqCst);
    }

    /// `no_hay`, `apagados` o `si`.
    pub fn avisos(&self) -> &'static str {
        match (
            self.hay_avisos.load(Ordering::SeqCst),
            self.avisos_permitidos.load(Ordering::SeqCst),
        ) {
            (false, _) => "no_hay",
            (true, false) => "apagados",
            (true, true) => "si",
        }
    }
}

// ── La ventana ──────────────────────────────────────────────────────────────────────────

/// Crea la ventana principal desde su configuración (`tauri.conf.json`, con `create: false`)
/// y le pone los dos frenos de ARQ 9.8 en el núcleo, no en la página (HU-1.54):
/// - `on_navigation`: solo se cargan las páginas propias de la app ([`navegacion`]).
/// - `on_new_window`: no se abre ninguna ventana nueva.
fn crear_ventana(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == VENTANA)
        .cloned()
        .ok_or_else(|| tauri::Error::WindowNotFound)?;
    let ventana = WebviewWindowBuilder::from_config(app, &config)?
        .on_navigation(navegacion::permitida)
        .on_new_window(|_, _| NewWindowResponse::Deny)
        .build()?;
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
    Ok(ventana)
}

/// La ventana, delante: la que hay o una nueva. `ir`, a qué vista (vacío: donde estaba).
///
/// Va en otro hilo: en Windows, crear una ventana desde un aviso del sistema se queda
/// esperando a sí misma.
pub fn abrir(app: &AppHandle, ir: &str, ir_espacio: &str) {
    let (app, ir, ir_espacio) = (app.clone(), ir.to_string(), ir_espacio.to_string());
    let _ = std::thread::Builder::new()
        .name("atm-ventana".into())
        .spawn(move || {
            let b = app.state::<Bandeja>();
            let Ok(_turno) = b.abriendo.lock() else {
                return;
            };
            if let Some(v) = app.get_webview_window(VENTANA) {
                let _ = v.unminimize();
                let _ = v.show();
                let _ = v.set_focus();
                // Una palabra fija y un identificador hexadecimal: nada que venga de un nombre.
                if !ir.is_empty() && ir_espacio.chars().all(|c| c.is_ascii_hexdigit()) {
                    let _ = v.eval(format!("irDesdeAviso(\"{ir}\", \"{ir_espacio}\")"));
                }
                return;
            }
            if let Ok(mut v) = b.volver.lock() {
                v.ir = ir;
                v.ir_espacio = ir_espacio;
            }
            b.preguntado.store(false, Ordering::SeqCst);
            match crear_ventana(&app) {
                Ok(v) => {
                    let _ = v.set_focus();
                }
                Err(e) => eprintln!("no se pudo abrir la ventana: {e}"),
            }
        });
}

fn guardar_tamano(ventana: &tauri::Window, n: &Nucleo) {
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

/// Si al cerrar la ventana la app sigue: hay icono, el asistente está hecho y no se ha
/// apagado en Ajustes.
fn sigue(app: &AppHandle) -> bool {
    let n = app.state::<Nucleo>();
    app.state::<Bandeja>().hay_icono.load(Ordering::SeqCst)
        && n.inicio().paso == "terminado"
        && n.segundo_plano(NOMBRE_ARRANQUE).is_ok_and(|s| s.seguir)
}

/// Con el que la app se apunta en el arranque del equipo.
pub const NOMBRE_ARRANQUE: &str = atmosphere_platform::arranque::NOMBRE;

/// Se quiere cerrar la ventana (la X, `Alt+F4`). La primera vez se explica que la app sigue
/// (A-20); si no va a seguir, se pregunta por lo que haya a medias. Lo pregunta la ventana.
pub fn al_cerrar(ventana: &tauri::Window, api: &tauri::CloseRequestApi) {
    let app = ventana.app_handle();
    let n = app.state::<Nucleo>();
    guardar_tamano(ventana, &n);
    let b = app.state::<Bandeja>();
    if b.saliendo.load(Ordering::SeqCst) || n.inicio().paso != "terminado" {
        return;
    }
    let se_queda = sigue(app);
    let explicado = n.segundo_plano(NOMBRE_ARRANQUE).is_ok_and(|s| s.explicado);
    if (se_queda && explicado) || b.preguntado.swap(true, Ordering::SeqCst) {
        return;
    }
    let que = if se_queda {
        "explicarSegundoPlano()"
    } else {
        "salir()"
    };
    let preguntado = app
        .get_webview_window(VENTANA)
        .is_some_and(|v| v.eval(que).is_ok());
    if preguntado {
        api.prevent_close();
    }
}

/// Ya no queda ninguna ventana: `true` si la app sigue.
pub fn sin_ventanas(app: &AppHandle) -> bool {
    !app.state::<Bandeja>().saliendo.load(Ordering::SeqCst) && sigue(app)
}

/// Quita la ventana, sin más preguntas (A-20 «Entendido»).
pub fn quitar_ventana(app: &AppHandle) {
    if let Some(v) = app.get_webview_window(VENTANA) {
        guardar_tamano(&v.as_ref().window(), &app.state::<Nucleo>());
        let _ = v.destroy();
    }
}

/// La respuesta ha sido «no cerrar»: la próxima vez se vuelve a preguntar.
pub fn no_cerrar(app: &AppHandle) {
    app.state::<Bandeja>()
        .preguntado
        .store(false, Ordering::SeqCst);
}

/// Cierra la app del todo, sin preguntar.
pub fn salir(app: &AppHandle) {
    app.state::<Bandeja>()
        .saliendo
        .store(true, Ordering::SeqCst);
    if let Some(v) = app.get_webview_window(VENTANA) {
        guardar_tamano(&v.as_ref().window(), &app.state::<Nucleo>());
    }
    app.exit(0);
}

/// Lo que se dice antes de salir con algo a medias.
pub fn pregunta_al_salir(a_medias: &[String]) -> String {
    let lista: Vec<String> = a_medias.iter().take(5).map(|x| format!("• {x}")).collect();
    let mas = a_medias.len().saturating_sub(5);
    format!(
        "Hay algo a medias:\n\n{}{}\n\nSi sales ahora, sigue la próxima vez que abras \
         Atmosphere. Lo que se esté añadiendo se queda hasta donde haya llegado.",
        lista.join("\n"),
        if mas > 0 {
            format!("\n• y {mas} más")
        } else {
            String::new()
        }
    )
}

/// «Salir» en el icono: puede que no haya ventana, así que pregunta el sistema.
pub fn salir_desde_el_icono(app: &AppHandle) {
    let app = app.clone();
    let _ = std::thread::Builder::new()
        .name("atm-salir".into())
        .spawn(move || {
            let a_medias = app.state::<Nucleo>().a_medias();
            if a_medias.is_empty() {
                salir(&app);
                return;
            }
            let otra = app.clone();
            app.dialog()
                .message(pregunta_al_salir(&a_medias))
                .title("Salir de Atmosphere")
                .kind(MessageDialogKind::Warning)
                .buttons(MessageDialogButtons::OkCancelCustom(
                    "Salir".into(),
                    "Seguir abierta".into(),
                ))
                .show(move |si| {
                    if si {
                        salir(&otra);
                    }
                });
        });
}

// ── El icono ────────────────────────────────────────────────────────────────────────────

/// Pone el icono. Si el sistema no puede, la app funciona igual y cerrar la ventana la cierra.
pub fn poner_icono(app: &AppHandle) {
    let hecho = (|| -> tauri::Result<()> {
        let abrir_ = MenuItemBuilder::with_id("abrir", "Abrir Atmosphere").build(app)?;
        let tareas = MenuItemBuilder::with_id("tareas", "Tareas y transferencias").build(app)?;
        let salir_ = MenuItemBuilder::with_id("salir", "Salir").build(app)?;
        let menu = MenuBuilder::new(app)
            .items(&[&abrir_, &tareas])
            .separator()
            .item(&salir_)
            .build()?;
        let mut t = TrayIconBuilder::with_id(ICONO)
            .menu(&menu)
            .show_menu_on_left_click(false)
            .tooltip("Atmosphere")
            .on_menu_event(|app, e| match e.id().as_ref() {
                "abrir" => abrir(app, "", ""),
                "tareas" => abrir(app, "tareas", ""),
                "salir" => salir_desde_el_icono(app),
                _ => {}
            })
            .on_tray_icon_event(|t, e| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = e
                {
                    abrir(t.app_handle(), "", "");
                }
            });
        if let Some(i) = app.default_window_icon() {
            t = t.icon(dibujo(i, EstadoIcono::Normal));
        }
        t.build(app)?;
        Ok(())
    })();
    match hecho {
        Ok(()) => app
            .state::<Bandeja>()
            .hay_icono
            .store(true, Ordering::SeqCst),
        Err(e) => eprintln!("sin icono junto al reloj: {e}"),
    }
}

/// Cambia el icono si dice otra cosa que `antes`.
pub fn pintar_icono(app: &AppHandle, antes: &mut Option<Icono>, ahora: Icono) {
    if antes.as_ref() == Some(&ahora) {
        return;
    }
    let Some(t) = app.tray_by_id(ICONO) else {
        return;
    };
    if antes.as_ref().map(|a| a.estado) != Some(ahora.estado) {
        if let Some(i) = app.default_window_icon() {
            let _ = t.set_icon(Some(dibujo(i, ahora.estado)));
        }
    }
    let _ = t.set_tooltip(Some(&ahora.texto));
    *antes = Some(ahora);
}

/// El icono de la app a 32 puntos, con una marca abajo a la derecha: un aro si hay algo en
/// marcha y un disco con «!» si hay algo que revisar.
fn dibujo(base: &Image<'_>, estado: EstadoIcono) -> Image<'static> {
    let rgba = marcar(base.rgba(), base.width(), base.height(), estado);
    Image::new_owned(rgba, LADO, LADO)
}

const LADO: u32 = 32;

fn marcar(rgba: &[u8], ancho: u32, alto: u32, estado: EstadoIcono) -> Vec<u8> {
    let mut v = reducir(rgba, ancho, alto);
    // Centro y radio de la marca, en puntos.
    let (cx, cy, r) = (22.5f32, 22.5f32, 9.0f32);
    let color: [u8; 3] = match estado {
        EstadoIcono::Normal => return v,
        EstadoIcono::Tarea => [0x1a, 0x7f, 0x8c],
        EstadoIcono::Atencion => [0xf5, 0xa6, 0x23],
    };
    for y in 0..LADO {
        for x in 0..LADO {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            let d = dx.hypot(dy);
            // Lo que cubre un círculo de radio `q` de este punto, con el borde suave.
            let cubre = |q: f32| (q - d + 0.5).clamp(0.0, 1.0);
            // Un borde transparente, para que se distinga del icono.
            let i = ((y * LADO + x) * 4) as usize;
            let p = &mut v[i..i + 4];
            p[3] = (f32::from(p[3]) * (1.0 - cubre(r + 1.5))) as u8;
            let dentro = match estado {
                EstadoIcono::Tarea => {
                    pintar(p, [255, 255, 255], cubre(r));
                    cubre(r) - cubre(r - 3.5)
                }
                _ => cubre(r),
            };
            pintar(p, color, dentro);
            // El signo «!»: un palo y un punto.
            if estado == EstadoIcono::Atencion
                && dx.abs() <= 1.5
                && ((-5.5..=1.0).contains(&dy) || (2.5..=5.5).contains(&dy))
            {
                pintar(p, [0x22, 0x18, 0x00], 1.0);
            }
        }
    }
    v
}

/// Pone `color` encima de un punto, con esa opacidad.
fn pintar(p: &mut [u8], color: [u8; 3], a: f32) {
    if a <= 0.0 {
        return;
    }
    let debajo = f32::from(p[3]) / 255.0;
    let total = a + debajo * (1.0 - a);
    for (x, c) in p.iter_mut().zip(color) {
        *x = ((f32::from(c) * a + f32::from(*x) * debajo * (1.0 - a)) / total).round() as u8;
    }
    p[3] = (total * 255.0).round() as u8;
}

/// Una imagen a [`LADO`]×[`LADO`], promediando.
fn reducir(rgba: &[u8], ancho: u32, alto: u32) -> Vec<u8> {
    let mut v = Vec::with_capacity((LADO * LADO * 4) as usize);
    for y in 0..LADO {
        for x in 0..LADO {
            let tramo = |i: u32, n: u32| {
                let a = i * n / LADO;
                a..((i + 1) * n / LADO).max(a + 1).min(n)
            };
            // Con el color pesado por su opacidad: lo transparente no oscurece el borde.
            let (mut s, mut a, mut n) = ([0u32; 3], 0u32, 0u32);
            for j in tramo(y, alto) {
                for i in tramo(x, ancho) {
                    let k = ((j * ancho + i) * 4) as usize;
                    let Some(p) = rgba.get(k..k + 4) else {
                        continue;
                    };
                    for (t, c) in s.iter_mut().zip(p) {
                        *t += u32::from(*c) * u32::from(p[3]);
                    }
                    a += u32::from(p[3]);
                    n += 1;
                }
            }
            v.extend(s.map(|t| t.checked_div(a).unwrap_or(0) as u8));
            v.push(a.checked_div(n).unwrap_or(0) as u8);
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    /// HU-1.48: los tres iconos se distinguen, y no solo por el color.
    #[test]
    fn hu148_el_icono_dice_como_esta() {
        let base: Vec<u8> = [10u8, 20, 200, 255].repeat(256 * 256);
        let de = |e| marcar(&base, 256, 256, e);
        let punto = |v: &[u8], x: u32, y: u32| {
            let i = ((y * LADO + x) * 4) as usize;
            [v[i], v[i + 1], v[i + 2], v[i + 3]]
        };
        let (normal, tarea, atencion) = (
            de(EstadoIcono::Normal),
            de(EstadoIcono::Tarea),
            de(EstadoIcono::Atencion),
        );
        assert_eq!(normal.len(), 32 * 32 * 4);
        assert!(normal.chunks(4).all(|p| p == [10, 20, 200, 255]));
        for v in [&tarea, &atencion] {
            assert_eq!(punto(v, 2, 2), [10, 20, 200, 255], "lo demás, igual");
        }
        assert_eq!(punto(&tarea, 22, 22), [255, 255, 255, 255], "un aro");
        assert_eq!(punto(&atencion, 22, 20), [0x22, 0x18, 0, 255], "un «!»");
        assert_eq!(punto(&atencion, 27, 24)[..3], [0xf5, 0xa6, 0x23]);
        // Una imagen vacía o transparente no rompe nada.
        assert_eq!(reducir(&[], 0, 0).len(), 32 * 32 * 4);
        assert!(reducir(&[9, 9, 9, 0].repeat(64 * 64), 64, 64)
            .iter()
            .all(|x| *x == 0));
    }

    #[test]
    fn hu148_la_pregunta_al_salir() {
        let v: Vec<String> = (1..=7).map(|i| format!("tarea {i}")).collect();
        let t = pregunta_al_salir(&v);
        assert!(t.contains("• tarea 5\n• y 2 más\n"), "{t}");
        assert!(!t.contains("tarea 6"));
        assert!(!pregunta_al_salir(&v[..1]).contains("más\n"));
    }

    /// Dónde ir se dice una vez; dónde se estaba, siempre.
    #[test]
    fn hu148_volver_a_donde_se_estaba() {
        let b = Bandeja::default();
        b.recordar("ab".into(), "cd".into());
        b.volver.lock().unwrap().ir = "tareas".into();
        assert_eq!(b.volver().ir, "tareas");
        let v = b.volver();
        assert_eq!(
            (v.espacio.as_str(), v.carpeta.as_str(), v.ir.as_str()),
            ("ab", "cd", "")
        );
    }
}
