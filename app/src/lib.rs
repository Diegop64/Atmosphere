//! Interfaz de la aplicación (Tauri 2).
//!
//! Desde el set A de la fase 1, la ventana principal (HU-1.01), el asistente del primer
//! arranque con la identidad del equipo (HU-1.02) y Ajustes y estado (HU-1.03). Desde el
//! set B, crear una carpeta compartida (HU-1.04) y explorarla (HU-1.05). Desde el set C,
//! preparar su historial (HU-1.06) y el panel de detalles (HU-1.10). La lógica
//! vive en `atmosphere-core` (datos del equipo) y en `atmosphere-platform` (la clave en el
//! chip, el cifrado del disco); [`nucleo`] la junta sin depender de Tauri, y este archivo
//! solo la expone a la ventana con comandos.
//!
//! ARQ 9.8: la ventana no recibe rutas ni toca el disco; llama a comandos con datos simples y
//! muestra los textos como texto, nunca como HTML.

mod bandeja;
pub mod navegacion;
pub mod nucleo;

use std::collections::BTreeMap;

use atmosphere_platform::instancia::{self, Orden, Unica};
use atmosphere_platform::notificaciones::{Avisador, Boton, NOMBRE};
use bandeja::{Bandeja, Volver, NOMBRE_ARRANQUE};
use nucleo::{
    AbiertoVista, ActividadVista, Ajustes, AjustesVista, AlDia, AnalisisVista, AntivirusVista,
    AprobacionesVista, Aviso, BusquedaVista, CambioAjustes, CambioVista, CambiosFreno, Candidatura,
    CarpetaPasadoVista, ComoAbrir, ComoEstabaVista, ComparacionVista, ComprobacionVista, Cuando,
    DetalleVista, DiferenciasVista, FilaPapelera, FiltroVista, GrandeVista, HistorialVista,
    Inactividad, InactividadVista, InfoCoherencia, InfoEspacio, InfoIdentidad, InfoVolumen, Inicio,
    LineaDelTiempoVista, NombreVista, Nucleo, OrganizadoVista, PapeleraVista, ParaEnviar,
    PasadoVista, PasoInactividad, PlanVista, PreviaVista, ProtegidoVista, ReglasVista,
    RestauracionVista, RestauradoFreno, RestauradoVista, Resultado, SegundoPlanoVista,
    UbicacionVista, Vista,
};
use tauri::{AppHandle, Manager, State};

// ── Comandos: cada uno llama a un método de `Nucleo` y nada más ─────────────────────────
//
// Los que pueden tardar (el chip, el disco, el estado del volumen) van en un hilo aparte con
// `spawn_blocking`, para no frenar el resto de la app (HU-1.54).

/// Ejecuta `f` con el núcleo en un hilo del grupo de tareas bloqueantes.
async fn en_segundo_plano<T: Send + 'static>(
    app: AppHandle,
    f: impl FnOnce(&Nucleo) -> T + Send + 'static,
) -> Resultado<T> {
    tauri::async_runtime::spawn_blocking(move || f(&app.state::<Nucleo>()))
        .await
        .map_err(|e| format!("La tarea se interrumpió: {e}"))
}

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

/// V-11-E03. Crear la clave en el TPM tarda: en segundo plano y, dentro de `Nucleo`, de una
/// en una.
#[tauri::command]
async fn crear_identidad(app: AppHandle, nombre: String) -> Resultado<InfoIdentidad> {
    en_segundo_plano(app, move |n| n.crear_identidad(&nombre)).await?
}

/// V-11-E04.
#[tauri::command]
fn elegir_modo(n: State<'_, Nucleo>, modo: String) -> Resultado<()> {
    n.elegir_modo(&modo)
}

/// V-11-E05.
#[tauri::command]
async fn volumenes(app: AppHandle) -> Resultado<Vec<InfoVolumen>> {
    en_segundo_plano(app, Nucleo::volumenes).await
}

/// V-13.
#[tauri::command]
async fn ajustes(app: AppHandle) -> Resultado<Ajustes> {
    en_segundo_plano(app, Nucleo::ajustes).await
}

/// V-13-E08.
#[tauri::command]
fn cambiar_nombre(n: State<'_, Nucleo>, nombre: String) -> Resultado<String> {
    n.cambiar_nombre(&nombre)
}

/// V-15-E04.
#[tauri::command]
async fn avisos(app: AppHandle) -> Resultado<Vec<Aviso>> {
    en_segundo_plano(app, Nucleo::avisos).await
}

/// A-10: «Recordármelo más tarde».
#[tauri::command]
fn posponer_aviso(n: State<'_, Nucleo>, id: String) {
    n.posponer_aviso(&id);
}

/// A-10: «Cómo activarlo». Abre el panel de BitLocker de Windows o, en las ediciones Home, el
/// cifrado de dispositivo de Configuración. Los programas se lanzan con su ruta completa en
/// la carpeta de Windows, que se pide a la API: un `control.exe` en la carpeta de trabajo o
/// en el `PATH` no se ejecuta (HU-1.54). Sin abrir páginas web desde la ventana (ARQ 9.8).
#[tauri::command]
fn ayuda_cifrado() -> Resultado<()> {
    use atmosphere_platform::sistema::{programa_de_windows, CONTROL, EXPLORADOR};
    use std::process::Command;
    let lanzado = programa_de_windows(CONTROL).is_some_and(|control| {
        Command::new(control)
            .args(["/name", "Microsoft.BitLockerDriveEncryption"])
            .spawn()
            .is_ok()
    });
    if lanzado {
        return Ok(());
    }
    let explorador = programa_de_windows(EXPLORADOR)
        .ok_or_else(|| "No se encuentra el Explorador de Windows.".to_string())?;
    Command::new(explorador)
        .arg("ms-settings:deviceencryption")
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("No se pudo abrir la ayuda de BitLocker: {e}"))
}

/// V-06-E10: «Abrir Seguridad de Windows» (protección contra virus y amenazas), con el
/// Explorador de la carpeta de Windows, como [`ayuda_cifrado`].
#[tauri::command]
fn abrir_seguridad_windows() -> Resultado<()> {
    use atmosphere_platform::sistema::{programa_de_windows, EXPLORADOR};
    let explorador = programa_de_windows(EXPLORADOR)
        .ok_or_else(|| "No se encuentra el Explorador de Windows.".to_string())?;
    std::process::Command::new(explorador)
        .arg("windowsdefender://threat/")
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("No se pudo abrir Seguridad de Windows: {e}"))
}

// ── Carpetas compartidas (set B) ────────────────────────────────────────────────────────

/// V-06-E01: abre el selector de carpetas de Windows **desde aquí**, no desde la ventana: la
/// ruta elegida se queda en el núcleo y la ventana solo recibe su texto y las comprobaciones
/// (ARQ 9.8). `None` si se cierra el selector sin elegir.
#[tauri::command]
async fn elegir_carpeta(app: AppHandle) -> Resultado<Option<Candidatura>> {
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        let mut selector = app
            .dialog()
            .file()
            .set_title("Elige la carpeta que quieres compartir");
        if let Some(v) = app.get_webview_window("main") {
            selector = selector.set_parent(&v);
        }
        let Some(elegida) = selector.blocking_pick_folder() else {
            return Ok(None);
        };
        let ruta = elegida
            .into_path()
            .map_err(|e| format!("No se puede usar esa carpeta: {e}"))?;
        app.state::<Nucleo>().comprobar_carpeta(&ruta).map(Some)
    })
    .await
    .map_err(|e| format!("La tarea se interrumpió: {e}"))?
}

/// V-06-E15: Cancelar.
#[tauri::command]
fn cancelar_carpeta(n: State<'_, Nucleo>) {
    n.cancelar_carpeta();
}

/// V-06-E14, con las reglas aceptadas en el análisis (`[patrón, política]`).
#[tauri::command]
async fn crear_carpeta_compartida(
    app: AppHandle,
    nombre: String,
    reglas: Option<Vec<(String, String)>>,
) -> Resultado<InfoEspacio> {
    en_segundo_plano(app, move |n| {
        n.crear_carpeta_compartida_con(&nombre, &reglas.unwrap_or_default())
    })
    .await?
}

// ── Añadir archivos y carpetas (set M) ──────────────────────────────────────────────────

/// V-01-E12 «Añadir ▾» (`Ctrl+U`): abre el selector de Windows **desde aquí** (varios
/// archivos, o varias carpetas con `carpetas`) y prepara lo elegido. La ventana recibe lo que
/// hay que preguntar, no las rutas (ARQ 9.8). `None` si se cierra sin elegir.
#[tauri::command]
async fn anadir_elegir(
    app: AppHandle,
    espacio: String,
    carpeta: String,
    carpetas: bool,
) -> Resultado<Option<PlanVista>> {
    use tauri_plugin_dialog::DialogExt;
    tauri::async_runtime::spawn_blocking(move || {
        let mut selector = app.dialog().file().set_title(if carpetas {
            "Elige las carpetas que quieres añadir"
        } else {
            "Elige los archivos que quieres añadir"
        });
        if let Some(v) = app.get_webview_window("main") {
            selector = selector.set_parent(&v);
        }
        let elegidas = if carpetas {
            selector.blocking_pick_folders()
        } else {
            selector.blocking_pick_files()
        };
        let Some(elegidas) = elegidas else {
            return Ok(None);
        };
        let rutas = elegidas
            .into_iter()
            .map(|r| {
                r.into_path()
                    .map_err(|e| format!("No se puede añadir: {e}"))
            })
            .collect::<Resultado<Vec<_>>>()?;
        app.state::<Nucleo>()
            .preparar_anadir(&espacio, &carpeta, &rutas)
            .map(Some)
    })
    .await
    .map_err(|e| format!("La tarea se interrumpió: {e}"))?
}

/// V-01-E18: prepara lo que se acaba de soltar sobre `carpeta` (las rutas las tiene el
/// núcleo, ver [`al_arrastrar`]).
#[tauri::command]
async fn anadir_soltado(app: AppHandle, espacio: String, carpeta: String) -> Resultado<PlanVista> {
    en_segundo_plano(app, move |n| n.anadir_soltado(&espacio, &carpeta)).await?
}

/// A-12 al añadir: otros nombres para lo que se corrige.
#[tauri::command]
async fn anadir_nombres(
    app: AppHandle,
    plan: u64,
    nombres: BTreeMap<String, String>,
) -> Resultado<PlanVista> {
    en_segundo_plano(app, move |n| n.cambiar_nombres_anadir(plan, &nombres)).await?
}

/// La miniatura de uno de los dos archivos de un choque (A-04, A-05).
#[tauri::command]
async fn anadir_miniatura(
    app: AppHandle,
    plan: u64,
    choque: usize,
    nuevo: bool,
) -> Resultado<Option<String>> {
    en_segundo_plano(app, move |n| n.miniatura_anadir(plan, choque, nuevo)).await?
}

/// Empieza a añadir, con la respuesta a cada choque.
#[tauri::command]
async fn anadir_confirmar(
    app: AppHandle,
    plan: u64,
    respuestas: Vec<String>,
    no_avisar: bool,
    protegidos: Option<bool>,
) -> Resultado<()> {
    en_segundo_plano(app, move |n| {
        n.confirmar_anadir_con(plan, &respuestas, no_avisar, protegidos.unwrap_or(false))
    })
    .await?
}

/// «Cancelar» antes de empezar.
#[tauri::command]
fn anadir_olvidar(n: State<'_, Nucleo>) {
    n.olvidar_anadir();
}

/// «Cancelar» mientras se copia.
#[tauri::command]
fn anadir_cancelar(n: State<'_, Nucleo>, espacio: String) -> Resultado<()> {
    n.cancelar_anadir(&espacio)
}

/// Lo que se arrastra desde el Explorador sobre la ventana (V-01-E18). Las rutas se quedan en
/// el núcleo; a la ventana solo se le dice dónde está el puntero y cuántos elementos son, con
/// una llamada a su función `arrastreDeFuera`.
fn al_arrastrar(ventana: &tauri::Window, evento: &tauri::DragDropEvent) {
    use tauri::DragDropEvent as E;
    let Some(web) = ventana.get_webview_window("main") else {
        return;
    };
    let escala = ventana.scale_factor().unwrap_or(1.0);
    let (que, x, y, cuantos) = match evento {
        E::Enter { paths, position } => ("entra", position.x, position.y, paths.len()),
        E::Over { position } => ("encima", position.x, position.y, 0),
        E::Drop { paths, position } => {
            ventana.state::<Nucleo>().soltar(paths.clone());
            ("suelta", position.x, position.y, paths.len())
        }
        _ => ("sale", 0.0, 0.0, 0),
    };
    // Solo números y una palabra fija: nada que venga de fuera entra en el texto.
    let _ = web.eval(format!(
        "arrastreDeFuera(\"{que}\", {:.1}, {:.1}, {cuantos})",
        x / escala,
        y / escala
    ));
}

// ── Análisis y reglas (set D) ───────────────────────────────────────────────────────────

/// V-06.b: empieza el análisis de la carpeta elegida.
#[tauri::command]
fn analizar_carpeta(n: State<'_, Nucleo>) -> Resultado<()> {
    n.analizar_carpeta()
}

/// V-06.b: cómo va.
#[tauri::command]
fn analisis(n: State<'_, Nucleo>) -> Resultado<Option<AnalisisVista>> {
    n.analisis()
}

/// V-06-E10 después de crear (panel y Tareas).
#[tauri::command]
fn antivirus(n: State<'_, Nucleo>, espacio: String) -> Resultado<Option<AntivirusVista>> {
    n.antivirus(&espacio)
}

/// V-07.b.
#[tauri::command]
async fn reglas(app: AppHandle, espacio: String) -> Resultado<ReglasVista> {
    en_segundo_plano(app, move |n| n.reglas(&espacio)).await?
}

/// V-07-E08.
#[tauri::command]
async fn vista_previa_reglas(
    app: AppHandle,
    espacio: String,
    reglas: Vec<(String, String, Option<u32>)>,
) -> Resultado<PreviaVista> {
    en_segundo_plano(app, move |n| {
        n.vista_previa_reglas_con_rafagas(&espacio, &reglas)
    })
    .await?
}

/// V-07-E08, Guardar.
#[tauri::command]
async fn cambiar_reglas(
    app: AppHandle,
    espacio: String,
    reglas: Vec<(String, String, Option<u32>)>,
) -> Resultado<CambioVista> {
    en_segundo_plano(app, move |n| {
        n.cambiar_reglas_con_rafagas(&espacio, &reglas)
    })
    .await?
}

/// V-01-E01.
#[tauri::command]
async fn espacios(app: AppHandle) -> Resultado<Vec<InfoEspacio>> {
    en_segundo_plano(app, Nucleo::espacios).await
}

/// Lo que la ventana pregunta cada poco: las carpetas compartidas y el marco (V-15, HU-1.46).
#[tauri::command]
async fn al_dia(app: AppHandle, abierta: Option<String>) -> Resultado<AlDia> {
    en_segundo_plano(app, move |n| n.al_dia(abierta.as_deref())).await
}

/// V-01-E10 y V-01.c (HU-1.45).
#[tauri::command]
async fn buscar(
    app: AppHandle,
    espacio: String,
    carpeta: String,
    texto: String,
    desde: u64,
    cuantos: u64,
) -> Resultado<BusquedaVista> {
    en_segundo_plano(app, move |n| {
        n.buscar(&espacio, &carpeta, &texto, desde, cuantos)
    })
    .await?
}

/// V-01-E13.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
async fn listar(
    app: AppHandle,
    espacio: String,
    carpeta: String,
    orden: String,
    descendente: bool,
    desde: u64,
    cuantos: u64,
    ignorados: Option<bool>,
) -> Resultado<Vista> {
    en_segundo_plano(app, move |n| {
        n.listar_con(
            &espacio,
            &carpeta,
            &orden,
            descendente,
            desde,
            cuantos,
            ignorados.unwrap_or(false),
        )
    })
    .await?
}

/// V-12-E05: Pausar la preparación del historial.
#[tauri::command]
fn pausar(n: State<'_, Nucleo>, espacio: String) -> Resultado<()> {
    n.pausar(&espacio)
}

/// V-12-E05: Reanudar.
#[tauri::command]
fn reanudar(n: State<'_, Nucleo>, espacio: String) -> Resultado<()> {
    n.reanudar(&espacio)
}

/// V-02: detalles de lo seleccionado (`id` vacío: la carpeta compartida).
#[tauri::command]
async fn detalle(app: AppHandle, espacio: String, id: String) -> Resultado<DetalleVista> {
    en_segundo_plano(app, move |n| n.detalle(&espacio, &id)).await?
}

// ── Historial y diferencias (set F) ─────────────────────────────────────────────────────

/// V-03.a: el historial de un archivo (HU-1.14, HU-1.16).
#[tauri::command]
async fn historial(app: AppHandle, espacio: String, id: String) -> Resultado<HistorialVista> {
    en_segundo_plano(app, move |n| n.historial(&espacio, &id)).await?
}

/// V-03.b: dos versiones comparadas (HU-1.15).
#[tauri::command]
async fn comparar(
    app: AppHandle,
    espacio: String,
    id: String,
    izquierda: i64,
    derecha: i64,
) -> Resultado<ComparacionVista> {
    en_segundo_plano(app, move |n| n.comparar(&espacio, &id, izquierda, derecha)).await?
}

/// V-03-E06 «Abrir esta versión»: una copia temporal de solo lectura, abierta con su
/// programa por el Explorador de la carpeta de Windows (como al hacer doble clic). La
/// ventana no recibe la ruta (ARQ 9.8).
#[tauri::command]
async fn abrir_version(app: AppHandle, espacio: String, id: String, version: i64) -> Resultado<()> {
    let copia =
        en_segundo_plano(app, move |n| n.copia_de_version(&espacio, &id, version)).await??;
    abrir_copia(&copia)
}

/// Abre una copia de solo lectura con su programa.
fn abrir_copia(copia: &std::path::Path) -> Resultado<()> {
    atmosphere_platform::abrir::abrir(copia).map_err(|e| format!("No se pudo abrir la copia: {e}"))
}

/// V-01 «Abrir» (`con`: «Abrir con…»): el archivo real con su programa (HU-1.53). Si antes hay
/// que avisar de que es grande y no tiene copia previa (A-02), vuelve sin abrirlo.
#[tauri::command]
async fn abrir_archivo(
    app: AppHandle,
    espacio: String,
    id: String,
    con: bool,
    visto: bool,
    no_volver: bool,
) -> Resultado<AbiertoVista> {
    let modo = if con {
        ComoAbrir::Con
    } else {
        ComoAbrir::Abrir
    };
    en_segundo_plano(app, move |n| {
        n.abrir_archivo(&espacio, &id, modo, visto, no_volver)
    })
    .await?
}

/// «Mostrar en el Explorador»: su carpeta con el elemento seleccionado (`id` vacío: la carpeta
/// compartida).
#[tauri::command]
async fn mostrar_en_el_explorador(app: AppHandle, espacio: String, id: String) -> Resultado<()> {
    en_segundo_plano(app, move |n| n.mostrar_en_el_explorador(&espacio, &id)).await?
}

/// V-03-E06 «Guardar una copia…»: el diálogo de guardar de Windows, abierto **desde aquí**
/// (la ruta elegida no pasa por la ventana), con el nombre «informe (v3).md». `false` si se
/// cierra el diálogo sin elegir.
#[tauri::command]
async fn guardar_version(
    app: AppHandle,
    espacio: String,
    id: String,
    version: i64,
) -> Resultado<bool> {
    tauri::async_runtime::spawn_blocking(move || {
        let n = app.state::<Nucleo>();
        let nombre = n.nombre_para_guardar(&espacio, &id, version)?;
        let Some(destino) = elegir_destino(&app, "Guardar una copia de esta versión", &nombre)?
        else {
            return Ok(false);
        };
        n.guardar_version(&espacio, &id, version, &destino)?;
        Ok(true)
    })
    .await
    .map_err(|e| format!("La tarea se interrumpió: {e}"))?
}

/// El diálogo de guardar de Windows. `None` si se cierra sin elegir. Bloquea: fuera del hilo de
/// la ventana.
fn elegir_destino(
    app: &AppHandle,
    titulo: &str,
    nombre: &str,
) -> Resultado<Option<std::path::PathBuf>> {
    use tauri_plugin_dialog::DialogExt;
    let mut dialogo = app.dialog().file().set_title(titulo).set_file_name(nombre);
    if let Some(v) = app.get_webview_window("main") {
        dialogo = dialogo.set_parent(&v);
    }
    dialogo
        .blocking_save_file()
        .map(|d| {
            d.into_path()
                .map_err(|e| format!("No se puede guardar ahí: {e}"))
        })
        .transpose()
}

// ── Organizar (set J) ───────────────────────────────────────────────────────────────────

/// A-12 mientras se escribe un nombre: `None` si se puede usar.
#[tauri::command]
async fn comprobar_nombre(
    app: AppHandle,
    espacio: String,
    carpeta: String,
    elemento: String,
    nombre: String,
) -> Resultado<Option<NombreVista>> {
    en_segundo_plano(app, move |n| {
        n.comprobar_nombre(&espacio, &carpeta, &elemento, &nombre)
    })
    .await?
}

/// «Nueva carpeta» (HU-1.23).
#[tauri::command]
async fn nueva_carpeta(
    app: AppHandle,
    espacio: String,
    carpeta: String,
    nombre: String,
) -> Resultado<OrganizadoVista> {
    en_segundo_plano(app, move |n| n.nueva_carpeta(&espacio, &carpeta, &nombre)).await?
}

/// Renombrar (`F2`, HU-1.23).
#[tauri::command]
async fn renombrar(
    app: AppHandle,
    espacio: String,
    id: String,
    nombre: String,
) -> Resultado<OrganizadoVista> {
    en_segundo_plano(app, move |n| n.renombrar(&espacio, &id, &nombre)).await?
}

/// Mover (arrastrar, cortar y pegar, «Mover a…»; HU-1.23).
#[tauri::command]
async fn mover(
    app: AppHandle,
    espacio: String,
    ids: Vec<String>,
    destino: String,
    protegidos: Option<bool>,
) -> Resultado<OrganizadoVista> {
    en_segundo_plano(app, move |n| {
        n.mover_con(&espacio, &ids, &destino, protegidos.unwrap_or(false))
    })
    .await?
}

// ── Protegidos (set O, HU-1.38) ─────────────────────────────────────────────────────────

/// Antes de mover: lo protegido a lo que afecta (vacío: no hay que confirmar).
#[tauri::command]
async fn para_mover(
    app: AppHandle,
    espacio: String,
    ids: Vec<String>,
    destino: String,
) -> Resultado<Vec<String>> {
    en_segundo_plano(app, move |n| n.para_mover(&espacio, &ids, &destino)).await?
}

/// V-02-E07: protege o quita la protección.
#[tauri::command]
async fn proteger(
    app: AppHandle,
    espacio: String,
    ids: Vec<String>,
    si: bool,
) -> Resultado<OrganizadoVista> {
    en_segundo_plano(app, move |n| n.proteger(&espacio, &ids, si)).await?
}

/// V-07-E14: lo protegido de una carpeta compartida.
#[tauri::command]
async fn protegidos(app: AppHandle, espacio: String) -> Resultado<Vec<ProtegidoVista>> {
    en_segundo_plano(app, move |n| n.protegidos(&espacio)).await?
}

// ── Ver como estaba (sets N y O; V-14) ──────────────────────────────────────────────────

/// V-14-E02: la línea de tiempo.
#[tauri::command]
async fn linea_del_tiempo(app: AppHandle, espacio: String) -> Resultado<LineaDelTiempoVista> {
    en_segundo_plano(app, move |n| n.linea_del_tiempo(&espacio)).await?
}

/// V-14.a: una carpeta tal como estaba (HU-1.33).
#[tauri::command]
async fn ver_como_estaba(
    app: AppHandle,
    espacio: String,
    carpeta: String,
    cuando: Cuando,
    desde: u64,
    cuantos: u64,
) -> Resultado<PasadoVista> {
    en_segundo_plano(app, move |n| {
        n.ver_como_estaba(&espacio, &carpeta, cuando, desde, cuantos)
    })
    .await?
}

/// V-14.b: dos momentos comparados (HU-1.34).
#[tauri::command]
async fn comparar_momentos(
    app: AppHandle,
    espacio: String,
    a: Cuando,
    b: Cuando,
    tipo: String,
    desde: u64,
    cuantos: u64,
) -> Resultado<DiferenciasVista> {
    en_segundo_plano(app, move |n| {
        n.comparar_momentos(&espacio, a, b, &tipo, desde, cuantos)
    })
    .await?
}

/// V-14-E05 «Abrir»: una copia de solo lectura del contenido de entonces.
#[tauri::command]
async fn abrir_como_estaba(app: AppHandle, espacio: String, id: String, seq: i64) -> Resultado<()> {
    let copia = en_segundo_plano(app, move |n| n.copia_como_estaba(&espacio, &id, seq)).await??;
    abrir_copia(&copia)
}

/// V-14-E05 «Guardar una copia…», con el diálogo de Windows abierto **desde aquí**. `false` si
/// se cierra sin elegir.
#[tauri::command]
async fn guardar_como_estaba(
    app: AppHandle,
    espacio: String,
    id: String,
    seq: i64,
) -> Resultado<bool> {
    tauri::async_runtime::spawn_blocking(move || {
        let n = app.state::<Nucleo>();
        let nombre = n.nombre_como_estaba(&espacio, &id, seq)?;
        let Some(destino) = elegir_destino(&app, "Guardar una copia de como estaba", &nombre)?
        else {
            return Ok(false);
        };
        n.guardar_como_estaba(&espacio, &id, seq, &destino)?;
        Ok(true)
    })
    .await
    .map_err(|e| format!("La tarea se interrumpió: {e}"))?
}

/// V-14-E05 «Restaurar como estaba» un archivo (A-07).
#[tauri::command]
async fn restaurar_como_estaba(
    app: AppHandle,
    espacio: String,
    id: String,
    seq: i64,
) -> Resultado<ComoEstabaVista> {
    en_segundo_plano(app, move |n| n.restaurar_como_estaba(&espacio, &id, seq)).await?
}

/// Lo que se restauraría de una carpeta del pasado (A-14, HU-1.35).
#[tauri::command]
async fn carpeta_como_estaba(
    app: AppHandle,
    espacio: String,
    id: String,
    seq: i64,
) -> Resultado<CarpetaPasadoVista> {
    en_segundo_plano(app, move |n| n.carpeta_como_estaba(&espacio, &id, seq)).await?
}

/// Restaura una carpeta del pasado como carpeta aparte.
#[tauri::command]
async fn restaurar_carpeta_como_estaba(
    app: AppHandle,
    espacio: String,
    id: String,
    seq: i64,
    nombre: String,
) -> Resultado<()> {
    en_segundo_plano(app, move |n| {
        n.restaurar_carpeta_como_estaba(&espacio, &id, seq, &nombre)
    })
    .await?
}

// ── Dejar de compartir (set O, HU-1.11) ─────────────────────────────────────────────────

/// A-19 «Quitar»: deja de compartir una carpeta, sin tocar sus archivos ni su historial.
#[tauri::command]
async fn quitar_carpeta_compartida(app: AppHandle, espacio: String) -> Resultado<String> {
    en_segundo_plano(app, move |n| n.dejar_de_compartir(&espacio)).await?
}

/// Reanuda la carpeta elegida con el historial que tenía.
#[tauri::command]
async fn reanudar_carpeta_compartida(app: AppHandle, nombre: String) -> Resultado<InfoEspacio> {
    en_segundo_plano(app, move |n| n.reanudar_carpeta_compartida(&nombre)).await?
}

/// A-17 «Buscar otra vez»: mira ya dónde están las carpetas que faltan (HU-1.41).
#[tauri::command]
async fn buscar_carpetas(app: AppHandle) -> Resultado<()> {
    en_segundo_plano(app, Nucleo::buscar_carpetas).await
}

/// A-17 «Actualizar la ruta»: sigue con la carpeta donde está ahora (HU-1.41).
#[tauri::command]
async fn actualizar_ruta(app: AppHandle, espacio: String) -> Resultado<InfoEspacio> {
    en_segundo_plano(app, move |n| n.actualizar_ruta(&espacio)).await?
}

// ── Aprobaciones y freno de seguridad (set P; V-10, HU-1.39) ────────────────────────────

/// V-10: lo que espera una decisión y lo último resuelto.
#[tauri::command]
async fn aprobaciones(app: AppHandle) -> Resultado<AprobacionesVista> {
    en_segundo_plano(app, Nucleo::aprobaciones).await
}

/// V-10-E03 «Ver los cambios».
#[tauri::command]
async fn cambios_del_freno(
    app: AppHandle,
    espacio: String,
    evento: i64,
) -> Resultado<CambiosFreno> {
    en_segundo_plano(app, move |n| n.cambios_del_freno(&espacio, evento)).await?
}

/// V-10-E04 «Entendido».
#[tauri::command]
async fn aceptar_freno(app: AppHandle, espacio: String, evento: i64) -> Resultado<()> {
    en_segundo_plano(app, move |n| n.aceptar_freno(&espacio, evento)).await?
}

/// V-10-E04 «Restaurar lo eliminado».
#[tauri::command]
async fn restaurar_freno(
    app: AppHandle,
    espacio: String,
    evento: i64,
) -> Resultado<RestauradoFreno> {
    en_segundo_plano(app, move |n| n.restaurar_freno(&espacio, evento)).await?
}

/// V-13: cambia el número del freno (0: desactivado).
#[tauri::command]
async fn cambiar_numero_freno(app: AppHandle, numero: u32) -> Resultado<u32> {
    en_segundo_plano(app, move |n| n.cambiar_numero_freno(numero)).await?
}

/// `Ctrl+Z`: deshace la última acción de organizar de esta sesión.
#[tauri::command]
async fn deshacer(app: AppHandle, numero: Option<u64>) -> Resultado<Option<OrganizadoVista>> {
    en_segundo_plano(app, move |n| match numero {
        Some(x) => n.deshacer_la(x),
        None => n.deshacer(),
    })
    .await?
}

// ── Papelera (set K) ────────────────────────────────────────────────────────────────────

/// A-06: cuánto se va a enviar a la papelera y si hay que confirmar.
#[tauri::command]
async fn para_enviar(app: AppHandle, espacio: String, ids: Vec<String>) -> Resultado<ParaEnviar> {
    en_segundo_plano(app, move |n| n.para_enviar(&espacio, &ids)).await?
}

/// «Enviar a la papelera» (`Supr`; HU-1.26, HU-1.28).
#[tauri::command]
async fn enviar_a_papelera(
    app: AppHandle,
    espacio: String,
    ids: Vec<String>,
    protegidos: Option<bool>,
) -> Resultado<OrganizadoVista> {
    en_segundo_plano(app, move |n| {
        n.enviar_a_papelera_con(&espacio, &ids, protegidos.unwrap_or(false))
    })
    .await?
}

/// V-04: la papelera (`espacio` vacío: de todas las carpetas).
#[tauri::command]
async fn papelera(app: AppHandle, espacio: String) -> Resultado<PapeleraVista> {
    en_segundo_plano(app, move |n| n.papelera(&espacio)).await?
}

/// V-04-E04: lo que tenía dentro una carpeta de la papelera.
#[tauri::command]
async fn contenido_papelera(
    app: AppHandle,
    espacio: String,
    id: String,
) -> Resultado<Vec<FilaPapelera>> {
    en_segundo_plano(app, move |n| n.contenido_papelera(&espacio, &id)).await?
}

/// V-04 «Restaurar» (HU-1.26, HU-1.28).
#[tauri::command]
async fn restaurar_de_papelera(
    app: AppHandle,
    espacio: String,
    id: String,
) -> Resultado<RestauradoVista> {
    en_segundo_plano(app, move |n| n.restaurar_de_papelera(&espacio, &id)).await?
}

// ── Restaurar (set G) ───────────────────────────────────────────────────────────────────

/// A-07 «Restaurar» (HU-1.17). Si el archivo está en uso, queda pendiente (A-13).
#[tauri::command]
async fn restaurar(
    app: AppHandle,
    espacio: String,
    id: String,
    version: i64,
) -> Resultado<RestauracionVista> {
    en_segundo_plano(app, move |n| n.restaurar(&espacio, &id, version)).await?
}

/// A-13 «Cancelar la restauración».
#[tauri::command]
async fn cancelar_restauracion(app: AppHandle, espacio: String, id: String) -> Resultado<bool> {
    en_segundo_plano(app, move |n| n.cancelar_restauracion(&espacio, &id)).await?
}

/// V-07-E11 y E12: «Ahorrar espacio» y el umbral de archivo grande (set H).
#[tauri::command]
async fn ajustes_carpeta(app: AppHandle, espacio: String) -> Resultado<AjustesVista> {
    en_segundo_plano(app, move |n| n.ajustes_carpeta(&espacio)).await?
}

/// Cambia «Ahorrar espacio» o el umbral de archivo grande (en MB).
#[tauri::command]
async fn cambiar_ajustes_carpeta(
    app: AppHandle,
    espacio: String,
    ahorrar_espacio: Option<bool>,
    umbral_mb: Option<u64>,
    avisar_grandes: Option<bool>,
) -> Resultado<AjustesVista> {
    en_segundo_plano(app, move |n| {
        n.cambiar_ajustes_carpeta(
            &espacio,
            CambioAjustes {
                ahorrar_espacio,
                ventana_s: None,
                umbral_mb,
                avisar_grandes,
            },
        )
    })
    .await?
}

/// A-02 «Ver los archivos grandes».
#[tauri::command]
async fn grandes(app: AppHandle, espacio: String) -> Resultado<Vec<GrandeVista>> {
    en_segundo_plano(app, move |n| n.grandes(&espacio)).await?
}

/// A-02 «Entendido» (y «No volver a avisar»).
#[tauri::command]
async fn grandes_vistos(
    app: AppHandle,
    espacio: String,
    ids: Vec<String>,
    no_volver: bool,
) -> Resultado<()> {
    en_segundo_plano(app, move |n| n.grandes_vistos(&espacio, &ids, no_volver)).await?
}

/// V-05: una página de la actividad (`espacio` vacío: todas las carpetas; HU-1.36).
#[tauri::command]
async fn actividad(
    app: AppHandle,
    espacio: String,
    filtro: FiltroVista,
    desde: Option<BTreeMap<String, i64>>,
) -> Resultado<ActividadVista> {
    en_segundo_plano(app, move |n| {
        n.actividad(
            (!espacio.is_empty()).then_some(espacio.as_str()),
            &filtro,
            desde.as_ref(),
        )
    })
    .await?
}

/// V-05-E05: dónde está ahora el elemento de una entrada.
#[tauri::command]
async fn ubicar(app: AppHandle, espacio: String, id: String) -> Resultado<UbicacionVista> {
    en_segundo_plano(app, move |n| n.ubicar(&espacio, &id)).await?
}

/// V-05-E06 y V-13-E05: comprobar el registro (`espacio` vacío: todas; HU-1.37).
#[tauri::command]
async fn comprobar_registro(app: AppHandle, espacio: String) -> Resultado<Vec<ComprobacionVista>> {
    en_segundo_plano(app, move |n| {
        n.comprobar_registro((!espacio.is_empty()).then_some(espacio.as_str()))
    })
    .await?
}

/// V-07 › General «Comprobar carpeta» y V-13 › Estado «Comprobar todas» (HU-1.42; `espacio`
/// vacío: todas). Vuelve enseguida: el avance llega con `espacios`.
#[tauri::command]
async fn comprobar_coherencia(app: AppHandle, espacio: String) -> Resultado<()> {
    en_segundo_plano(app, move |n| {
        n.comprobar_coherencia((!espacio.is_empty()).then_some(espacio.as_str()))
    })
    .await?
}

/// «Cancelar» la comprobación de una carpeta.
#[tauri::command]
fn cancelar_coherencia(n: State<'_, Nucleo>, espacio: String) -> Resultado<()> {
    n.cancelar_coherencia(&espacio)
}

/// La comprobación de una carpeta: si va, cómo va y la última (con su lista).
#[tauri::command]
async fn coherencia(app: AppHandle, espacio: String) -> Resultado<InfoCoherencia> {
    en_segundo_plano(app, move |n| n.coherencia(&espacio)).await?
}

/// «Arreglar»: lo que hay en el disco manda; vuelve a comprobar.
#[tauri::command]
async fn arreglar_coherencia(app: AppHandle, espacio: String) -> Resultado<u64> {
    en_segundo_plano(app, move |n| n.arreglar_coherencia(&espacio)).await?
}

/// Archivo › Salir (`Ctrl+Q`): cierra la app del todo. La ventana ya ha preguntado.
#[tauri::command]
fn salir(app: AppHandle) {
    bandeja::salir(&app);
}

/// Lo que se quedaría a medias al salir ahora: el texto de la pregunta, o nada.
#[tauri::command]
async fn a_medias(app: AppHandle) -> Resultado<Option<String>> {
    en_segundo_plano(app, |n| {
        let v = n.a_medias();
        (!v.is_empty()).then(|| bandeja::pregunta_al_salir(&v))
    })
    .await
}

/// A-20 «Entendido»: la ventana se cierra y la app sigue.
#[tauri::command]
fn cerrar_ventana(app: AppHandle, n: State<'_, Nucleo>) -> Resultado<()> {
    n.segundo_plano_explicado()?;
    bandeja::quitar_ventana(&app);
    Ok(())
}

/// Se ha decidido no cerrar.
#[tauri::command]
fn no_cerrar(app: AppHandle) {
    bandeja::no_cerrar(&app);
}

/// Dónde está la ventana, para volver ahí al abrirla otra vez.
#[tauri::command]
fn recordar_sitio(b: State<'_, Bandeja>, espacio: String, carpeta: String) {
    b.recordar(espacio, carpeta);
}

/// A dónde va una ventana recién abierta.
#[tauri::command]
fn volver(b: State<'_, Bandeja>) -> Volver {
    b.volver()
}

/// V-13-E11: cómo está el segundo plano y el arranque con el equipo.
#[tauri::command]
async fn segundo_plano(app: AppHandle) -> Resultado<SegundoPlanoVista> {
    en_segundo_plano(app, |n| n.segundo_plano(NOMBRE_ARRANQUE)).await?
}

#[tauri::command]
async fn poner_segundo_plano(app: AppHandle, seguir: bool) -> Resultado<SegundoPlanoVista> {
    en_segundo_plano(app, move |n| {
        n.poner_segundo_plano(seguir)?;
        n.segundo_plano(NOMBRE_ARRANQUE)
    })
    .await?
}

#[tauri::command]
async fn poner_arranque(app: AppHandle, si: bool) -> Resultado<SegundoPlanoVista> {
    en_segundo_plano(app, move |n| {
        n.poner_arranque(NOMBRE_ARRANQUE, si)?;
        n.segundo_plano(NOMBRE_ARRANQUE)
    })
    .await?
}

/// Ajustes › General: el cierre por inactividad y si se puede avisar.
#[derive(serde::Serialize)]
struct InactividadAjustes {
    #[serde(flatten)]
    vista: InactividadVista,
    /// `no_hay`, `apagados` o `si`.
    avisos: &'static str,
}

#[tauri::command]
async fn inactividad(app: AppHandle) -> Resultado<InactividadAjustes> {
    let avisos = app.state::<Bandeja>().avisos();
    let vista = en_segundo_plano(app, |n| n.inactividad()).await??;
    Ok(InactividadAjustes { vista, avisos })
}

#[tauri::command]
async fn poner_inactividad(
    app: AppHandle,
    activo: bool,
    avisar: u32,
    cerrar: u32,
) -> Resultado<InactividadVista> {
    en_segundo_plano(app, move |n| n.poner_inactividad(activo, avisar, cerrar)).await?
}

/// Cuándo se cerró sola por inactividad, una vez.
#[tauri::command]
async fn cierre_por_inactividad(app: AppHandle) -> Resultado<Option<i64>> {
    en_segundo_plano(app, |n| n.tomar_cierre_por_inactividad()).await?
}

/// A-41: la etiqueta de la notificación y sus botones.
const INACTIVA: &str = "inactiva";
const BOTONES_INACTIVA: [Boton; 2] = [
    Boton {
        nombre: "seguir",
        texto: "Seguir abierta",
    },
    Boton {
        nombre: "cerrar",
        texto: "Cerrar ahora",
    },
];

/// Cuenta la inactividad y hace lo que toque (HU-1.49, `D-97`).
fn atender_inactividad(
    app: &AppHandle,
    cuenta: &mut Inactividad,
    avisador: Option<&mut Avisador>,
    espacios: &[nucleo::InfoEspacio],
) {
    let b = app.state::<Bandeja>();
    let n = app.state::<Nucleo>();
    if b.tomar_seguir() {
        cuenta.seguir();
    }
    let hay_ventana = app.get_webview_window("main").is_some();
    let puede = b.avisos() == "si";
    match n.mirar_inactividad(cuenta, hay_ventana, espacios, puede) {
        PasoInactividad::Nada => {}
        PasoInactividad::Avisar { titulo, texto } => {
            let Some(avisador) = avisador else { return };
            let otra = app.clone();
            let al_pulsar = Box::new(move |cual: &str| match cual {
                "cerrar" => bandeja::salir_desde_el_icono(&otra),
                "seguir" => otra.state::<Bandeja>().pedir_seguir(),
                _ => bandeja::abrir(&otra, "", ""),
            });
            // Si no se puede enseñar, no cuenta como avisado y no se cierra.
            if avisador
                .preguntar(INACTIVA, &titulo, &texto, &BOTONES_INACTIVA, al_pulsar)
                .is_ok()
            {
                cuenta.avisado();
            }
        }
        PasoInactividad::Retirar => {
            if let Some(a) = avisador {
                a.quitar(INACTIVA);
            }
        }
        PasoInactividad::Cerrar => {
            if let Some(a) = avisador {
                a.quitar(INACTIVA);
            }
            n.cerrada_por_inactividad();
            bandeja::salir(app);
            cuenta.seguir();
        }
    }
}

/// Cada cuánto se mira si hay algo que avisar.
const MIRAR_NOVEDADES: std::time::Duration = std::time::Duration::from_secs(2);

/// El icono de junto al reloj y las notificaciones del sistema (V-15-E07, `D-95`, `D-96`): lo
/// importante, si la ventana no está delante. Con ella delante, lo mismo sale dentro.
fn empezar_avisos(app: AppHandle) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("atm-avisos".into())
        .spawn(move || {
            // Donde todavía no hay (macOS), todo se ve dentro de la ventana.
            let mut avisador = Avisador::nuevo(NOMBRE, "Atmosphere").ok();
            let mut pintado = None;
            let mut cuenta = Inactividad::default();
            loop {
                let permitidas = avisador.as_ref().is_some_and(Avisador::permitidas);
                app.state::<Bandeja>()
                    .poner_avisos(avisador.is_some(), permitidas);
                std::thread::sleep(MIRAR_NOVEDADES);
                let Some(n) = app.try_state::<Nucleo>() else {
                    return;
                };
                let espacios = n.espacios();
                atender_inactividad(&app, &mut cuenta, avisador.as_mut(), &espacios);
                let mut ahora = nucleo::icono(&espacios, n.error().is_some());
                if let (Some(t), nucleo::EstadoIcono::Normal) = (cuenta.texto_icono(), ahora.estado)
                {
                    ahora.texto = t;
                }
                bandeja::pintar_icono(&app, &mut pintado, ahora);
                let nuevas = n.novedades();
                let delante = app.get_webview_window("main").is_some_and(|v| {
                    v.is_focused().unwrap_or(false) && !v.is_minimized().unwrap_or(false)
                });
                let Some(avisador) = avisador.as_mut().filter(|_| !delante) else {
                    continue;
                };
                for x in nuevas {
                    let (app, tipo, espacio) = (app.clone(), x.tipo, x.espacio.clone());
                    let etiqueta = format!("{}-{}", x.tipo, x.espacio);
                    // Si no se puede enseñar, sigue estando en la ventana.
                    let _ = avisador.mostrar(
                        &etiqueta,
                        &x.titulo,
                        &x.texto,
                        Box::new(move || bandeja::abrir(&app, tipo, &espacio)),
                    );
                }
            }
        })
        .map(|_| ())
}

/// Lo que se espera a que termine de cerrarse otra Atmosphere.
const ESPERAR_A_LA_OTRA: std::time::Duration = std::time::Duration::from_secs(60);
/// La orden que cierra la que esté abierta (`atmosphere --cerrar`).
const CERRAR: &str = "--cerrar";

/// Una sola Atmosphere a la vez (HU-1.48). Con otra abierta, le deja el recado y este proceso
/// termina; si la otra se está cerrando, espera. Sin poder saberlo (no hay carpeta de datos),
/// sigue: el error sale en la ventana.
fn ser_la_unica(sin_ventana: bool, cerrar: bool) -> Option<(Unica, std::path::PathBuf)> {
    let carpeta = Nucleo::carpeta_del_equipo().ok()?;
    let limite = std::time::Instant::now() + ESPERAR_A_LA_OTRA;
    loop {
        match instancia::tomar(&carpeta) {
            Ok(Some(_)) if cerrar => std::process::exit(0),
            Ok(Some(u)) => return Some((u, carpeta)),
            Ok(None) => {}
            Err(_) if cerrar => std::process::exit(1),
            Err(_) => return None,
        }
        // Ya está en segundo plano, que es lo que se quería.
        if sin_ventana {
            std::process::exit(0);
        }
        let orden = if cerrar { Orden::Cerrar } else { Orden::Abrir };
        let oida = instancia::pedir(&carpeta, orden).unwrap_or(false);
        if oida && !cerrar {
            std::process::exit(0);
        }
        if std::time::Instant::now() > limite {
            eprintln!("Atmosphere ya está abierta y no contesta.");
            std::process::exit(1);
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
    }
}

/// Arranca la app. En escritorio lo llama `main`.
///
/// Con `--segundo-plano` arranca sin ventana (lo usa el arranque con el equipo); con
/// `--cerrar` cierra la que esté abierta y termina.
///
/// # Panics
///
/// Si Tauri no puede arrancar (por ejemplo, falta WebView2 en Windows).
#[allow(clippy::expect_used)]
pub fn run() {
    let pide = |x: &str| std::env::args().skip(1).any(|a| a == x);
    let sin_ventana = pide(atmosphere_platform::arranque::SIN_VENTANA);
    let unica = ser_la_unica(sin_ventana, pide(CERRAR));
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Nucleo::arrancar())
        .manage(Bandeja::default())
        .setup(move |app| {
            let app = app.handle();
            bandeja::poner_icono(app);
            let n = app.state::<Nucleo>();
            // Sin ventana, solo si hay cómo abrirla y ya se terminó el asistente.
            if !(sin_ventana && bandeja::sin_ventanas(app)) {
                bandeja::abrir(app, "", "");
            }
            n.arranque_al_dia(NOMBRE_ARRANQUE);
            if let Some((unica, carpeta)) = unica {
                let otra = app.clone();
                let _ = unica.escuchar(&carpeta, move |o| match o {
                    Orden::Abrir => bandeja::abrir(&otra, "", ""),
                    Orden::Cerrar => bandeja::salir(&otra),
                });
                // Hasta que el proceso termine.
                app.manage(unica);
            }
            empezar_avisos(app.clone())?;
            Ok(())
        })
        .on_window_event(|ventana, evento| match evento {
            tauri::WindowEvent::CloseRequested { api, .. } => bandeja::al_cerrar(ventana, api),
            tauri::WindowEvent::DragDrop(e) => al_arrastrar(ventana, e),
            _ => {}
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
            elegir_carpeta,
            cancelar_carpeta,
            crear_carpeta_compartida,
            anadir_elegir,
            anadir_soltado,
            anadir_nombres,
            anadir_miniatura,
            anadir_confirmar,
            anadir_olvidar,
            anadir_cancelar,
            analizar_carpeta,
            abrir_seguridad_windows,
            analisis,
            antivirus,
            reglas,
            vista_previa_reglas,
            cambiar_reglas,
            espacios,
            al_dia,
            buscar,
            listar,
            pausar,
            reanudar,
            detalle,
            historial,
            comparar,
            abrir_version,
            guardar_version,
            restaurar,
            cancelar_restauracion,
            comprobar_nombre,
            nueva_carpeta,
            renombrar,
            mover,
            para_mover,
            proteger,
            protegidos,
            linea_del_tiempo,
            ver_como_estaba,
            comparar_momentos,
            abrir_como_estaba,
            guardar_como_estaba,
            restaurar_como_estaba,
            carpeta_como_estaba,
            restaurar_carpeta_como_estaba,
            quitar_carpeta_compartida,
            reanudar_carpeta_compartida,
            buscar_carpetas,
            actualizar_ruta,
            aprobaciones,
            cambios_del_freno,
            aceptar_freno,
            restaurar_freno,
            cambiar_numero_freno,
            deshacer,
            para_enviar,
            enviar_a_papelera,
            papelera,
            contenido_papelera,
            restaurar_de_papelera,
            ajustes_carpeta,
            cambiar_ajustes_carpeta,
            grandes,
            grandes_vistos,
            abrir_archivo,
            mostrar_en_el_explorador,
            actividad,
            ubicar,
            comprobar_registro,
            comprobar_coherencia,
            cancelar_coherencia,
            coherencia,
            arreglar_coherencia,
            salir,
            a_medias,
            cerrar_ventana,
            no_cerrar,
            recordar_sitio,
            volver,
            segundo_plano,
            poner_segundo_plano,
            poner_arranque,
            inactividad,
            poner_inactividad,
            cierre_por_inactividad
        ])
        .build(tauri::generate_context!())
        .expect("no se pudo iniciar Atmosphere")
        .run(|app, evento| match evento {
            // Se ha cerrado la ventana: la app sigue, si es lo que se quiere (`D-48`).
            tauri::RunEvent::ExitRequested {
                code: None, api, ..
            } if bandeja::sin_ventanas(app) => api.prevent_exit(),
            // El proceso termina aquí sin soltar nada: se cierra en orden antes.
            tauri::RunEvent::Exit => app.state::<Nucleo>().cerrar(),
            // El clic en el Dock.
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => bandeja::abrir(app, "", ""),
            _ => {}
        });
}
