//! Vigilante de carpetas en Windows con `ReadDirectoryChangesW` (D-56).
//!
//! # Llamadas y opciones
//!
//! - `CreateFileW` sobre la carpeta, con acceso `FILE_LIST_DIRECTORY`, compartiendo
//!   lectura, escritura y borrado (para no estorbar a nadie), `OPEN_EXISTING` y
//!   `FILE_FLAG_BACKUP_SEMANTICS` (obligatorio para abrir una carpeta).
//! - `ReadDirectoryChangesW` **asíncrona** (`FILE_FLAG_OVERLAPPED`, con un evento y
//!   `GetOverlappedResult`), en un hilo dedicado, con subcarpetas
//!   (`bWatchSubtree = TRUE`) y el filtro `FILE_NOTIFY_CHANGE_FILE_NAME | DIR_NAME | SIZE |
//!   LAST_WRITE`. El búfer es de tamaño elegible y está alineado a 4 bytes, como pide la
//!   API. Mientras el hilo procesa una lectura, Windows sigue acumulando avisos en su
//!   propio búfer interno, del mismo tamaño, que reserva en la primera llamada.
//! - **Windows no guarda nada antes de la primera llamada.** Por eso es asíncrona: el
//!   hilo pide la primera lectura y solo entonces [`Vigilante::iniciar`] vuelve. Con una
//!   llamada síncrona, los cambios entre abrir la carpeta y la primera lectura se perdían
//!   sin aviso (lo destapó la prueba del lector parado).
//!
//! # Cómo avisa Windows de que perdió avisos
//!
//! Microsoft documenta dos formas, y se cuentan por separado:
//!
//! - La llamada **tiene éxito pero devuelve 0 bytes**: el búfer interno se desbordó y se
//!   descartó entero.
//! - La llamada **falla con `ERROR_NOTIFY_ENUM_DIR`** (1022): hay que enumerar la carpeta.
//!
//! En los dos casos la respuesta es la misma: reescanear la carpeta vigilada.
//!
//! # Pausar (solo para pruebas)
//!
//! [`Vigilante::pausar`] hace que el hilo deje de pedir avisos hasta
//! [`Vigilante::reanudar`]. Mientras tanto Windows los sigue acumulando en su búfer
//! interno, así que una avalancha durante la pausa lo desborda con seguridad. Sirve para
//! simular un lector lento y probar el camino del desbordamiento sin depender de la
//! velocidad del equipo.
//!
//! # Recoger mientras vigila (TT-0.11)
//!
//! El hilo deja las rutas en una bandeja compartida, con un solo bloqueo por lectura (no
//! por aviso). [`Vigilante::tomar_pendientes`] la vacía sin parar la vigilancia: es lo que
//! hace el reconciliador en marcha. Lo que no se haya tomado lo devuelve [`Vigilante::parar`].
//!
//! # Parar
//!
//! La lectura pendiente no termina hasta que hay algún cambio. Para parar se marca una señal
//! y se crea y borra un archivo `.atm-despertar-<proceso>` en la carpeta; el hilo ve la
//! señal en cuanto vuelve la llamada, después de todo lo anterior.
//!
//! Eso solo vale si la carpeta sigue en su ruta. Si se movió (set P, HU-1.41), el archivo
//! caería en otro sitio o en ninguno y el hilo esperaría para siempre a que alguien tocara la
//! carpeta donde esté ahora: entonces, o si no despierta en [`ESPERA_DESPERTAR`], se cancela
//! la lectura pendiente (`CancelIoEx`).

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, ERROR_NOTIFY_ENUM_DIR, ERROR_OPERATION_ABORTED, HANDLE,
    INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, ReadDirectoryChangesW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED,
    FILE_LIST_DIRECTORY, FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME,
    FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE, FILE_SHARE_DELETE, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING,
};

use windows_sys::Win32::System::Threading::{CreateEventW, ResetEvent};
use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};

use super::interpretar_avisos;

/// Contadores que se pueden leer mientras el vigilante funciona.
#[derive(Debug, Default)]
pub struct Contadores {
    /// Avisos individuales recibidos (cada `FILE_NOTIFY_INFORMATION`).
    pub avisos: AtomicU64,
    /// Llamadas a `ReadDirectoryChangesW` que volvieron.
    pub lecturas: AtomicU64,
    /// Desbordamientos señalados con una lectura de 0 bytes.
    pub desbordes_vacios: AtomicU64,
    /// Desbordamientos señalados con `ERROR_NOTIFY_ENUM_DIR`.
    pub desbordes_enum: AtomicU64,
}

/// Lo que recogió el vigilante al pararlo.
#[derive(Debug, Default)]
pub struct Recogida {
    /// Rutas relativas pendientes de revisar, sin duplicados.
    pub pendientes: HashSet<PathBuf>,
    /// Avisos por tipo: añadido, quitado, modificado, renombrado (antes), renombrado
    /// (después). La posición 0 cuenta tipos desconocidos.
    pub por_tipo: [u64; 6],
    /// Error que paró el hilo antes de tiempo, si lo hubo.
    pub error: Option<String>,
}

/// Vigila una carpeta y sus subcarpetas en un hilo propio.
#[derive(Debug)]
pub struct Vigilante {
    raiz: PathBuf,
    /// Qué carpeta es: si se mueve, la vigilancia se va con ella y la ruta ya no vale.
    id: Option<u64>,
    /// La carpeta abierta, la misma que usa el hilo.
    carpeta: Arc<Manejador>,
    parar: Arc<AtomicBool>,
    pausa: Arc<AtomicBool>,
    contadores: Arc<Contadores>,
    bandeja: Arc<Mutex<HashSet<PathBuf>>>,
    hilo: Option<JoinHandle<Recogida>>,
}

/// Lo que se espera a que el hilo despierte con el archivo antes de cancelar su lectura.
const ESPERA_DESPERTAR: Duration = Duration::from_secs(2);

/// Cierra el manejador cuando ya nadie lo usa, pase lo que pase.
#[derive(Debug)]
struct Manejador(HANDLE);

// SEGURIDAD: un HANDLE de Windows se puede usar desde cualquier hilo, también a la vez.
unsafe impl Send for Manejador {}
// SEGURIDAD: ver arriba.
unsafe impl Sync for Manejador {}

impl Drop for Manejador {
    fn drop(&mut self) {
        // SEGURIDAD: el manejador lo abrió CreateFileW, no es INVALID_HANDLE_VALUE y solo
        // se cierra aquí, una vez.
        unsafe {
            CloseHandle(self.0);
        }
    }
}

impl Vigilante {
    /// Empieza a vigilar `raiz` con un búfer de `bufer` bytes. Vuelve cuando la primera
    /// lectura ya está pedida a Windows, así que todo cambio posterior a esta llamada se
    /// ve (o, si se pierde, Windows lo avisa).
    pub fn iniciar(raiz: &Path, bufer: usize) -> io::Result<Self> {
        let raiz = std::fs::canonicalize(raiz)?;
        let ancho = a_ancho(&raiz)?;
        let parar = Arc::new(AtomicBool::new(false));
        let pausa = Arc::new(AtomicBool::new(false));
        let contadores = Arc::new(Contadores::default());
        let bandeja = Arc::new(Mutex::new(HashSet::new()));
        let (listo_tx, listo_rx) = mpsc::channel::<io::Result<Arc<Manejador>>>();
        let palabras = bufer.max(4096).div_ceil(4);

        let p = Arc::clone(&parar);
        let z = Arc::clone(&pausa);
        let c = Arc::clone(&contadores);
        let b = Arc::clone(&bandeja);
        let hilo = std::thread::Builder::new()
            .name("atm-vigilante".into())
            .spawn(move || hilo_vigilante(&ancho, palabras, &p, &z, &c, &b, &listo_tx))?;

        match listo_rx.recv() {
            Ok(Ok(carpeta)) => Ok(Self {
                id: crate::discos::id_de_carpeta(&raiz).ok(),
                carpeta,
                raiz,
                parar,
                pausa,
                contadores,
                bandeja,
                hilo: Some(hilo),
            }),
            Ok(Err(e)) => {
                let _ = hilo.join();
                Err(e)
            }
            Err(_) => Err(io::Error::other(
                "el hilo vigilante terminó sin abrir la carpeta",
            )),
        }
    }

    /// Contadores en vivo.
    pub fn contadores(&self) -> &Contadores {
        &self.contadores
    }

    /// Vacía las rutas recogidas hasta ahora y las devuelve, sin parar la vigilancia.
    pub fn tomar_pendientes(&self) -> HashSet<PathBuf> {
        let mut b = self
            .bandeja
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut r = std::mem::take(&mut *b);
        drop(b);
        r.retain(|p| !p.to_string_lossy().starts_with(".atm-despertar-"));
        r
    }

    /// Deja de pedir avisos a Windows (después de la lectura en curso) hasta
    /// [`Vigilante::reanudar`]. Solo para pruebas: simula un lector lento.
    pub fn pausar(&self) {
        self.pausa.store(true, Ordering::SeqCst);
    }

    /// Vuelve a pedir avisos tras [`Vigilante::pausar`].
    pub fn reanudar(&self) {
        self.pausa.store(false, Ordering::SeqCst);
    }

    /// Para el hilo y devuelve lo recogido.
    pub fn parar(mut self) -> Recogida {
        self.parar.store(true, Ordering::SeqCst);
        // Solo si en su ruta sigue estando ella: en otra carpeta no se escribe nada.
        let en_su_sitio =
            self.id.is_some() && crate::discos::id_de_carpeta(&self.raiz).ok() == self.id;
        if en_su_sitio {
            let despertar = self
                .raiz
                .join(format!(".atm-despertar-{}", std::process::id()));
            let _ = std::fs::write(&despertar, b"");
            let _ = std::fs::remove_file(&despertar);
        }
        let desde = Instant::now();
        let mut r = self
            .hilo
            .take()
            .and_then(|h| {
                while !h.is_finished() {
                    if !en_su_sitio || desde.elapsed() >= ESPERA_DESPERTAR {
                        // Se repite por si el hilo estaba a punto de pedir otra lectura.
                        // SEGURIDAD: carpeta abierta mientras viva `self`; sin `OVERLAPPED`,
                        // cancela lo que haya pendiente en ella. El hilo espera a que termine
                        // antes de soltar el búfer.
                        unsafe {
                            CancelIoEx(self.carpeta.0, std::ptr::null());
                        }
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
                h.join().ok()
            })
            .unwrap_or_default();
        let resto = std::mem::take(
            &mut *self
                .bandeja
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        r.pendientes.extend(resto);
        r.pendientes
            .retain(|p| !p.to_string_lossy().starts_with(".atm-despertar-"));
        r
    }
}

fn hilo_vigilante(
    ancho: &[u16],
    palabras: usize,
    parar: &AtomicBool,
    pausa: &AtomicBool,
    c: &Contadores,
    bandeja: &Mutex<HashSet<PathBuf>>,
    listo: &mpsc::Sender<io::Result<Arc<Manejador>>>,
) -> Recogida {
    let mut r = Recogida::default();
    // SEGURIDAD: `ancho` termina en cero y vive durante toda la llamada; el resto de
    // argumentos son constantes, o nulos donde la API lo admite.
    let h = unsafe {
        CreateFileW(
            ancho.as_ptr(),
            FILE_LIST_DIRECTORY,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
            std::ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        let _ = listo.send(Err(io::Error::last_os_error()));
        return r;
    }
    let h = Arc::new(Manejador(h));
    // Evento de reinicio manual que Windows señala al completar cada lectura.
    // SEGURIDAD: sin nombre ni atributos; devuelve un manejador nuevo o nulo.
    let evento = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
    if evento.is_null() {
        let _ = listo.send(Err(io::Error::last_os_error()));
        return r;
    }
    let evento = Manejador(evento);

    let mut bufer: Vec<u32> = vec![0; palabras];
    let bytes_bufer = u32::try_from(palabras * 4).unwrap_or(u32::MAX - 3);
    let filtro = FILE_NOTIFY_CHANGE_FILE_NAME
        | FILE_NOTIFY_CHANGE_DIR_NAME
        | FILE_NOTIFY_CHANGE_SIZE
        | FILE_NOTIFY_CHANGE_LAST_WRITE;
    let mut ov = OVERLAPPED {
        hEvent: evento.0,
        ..Default::default()
    };

    // Pide una lectura asíncrona. Devuelve Ok(true) si quedó pedida, Ok(false) si Windows
    // dijo ERROR_NOTIFY_ENUM_DIR al pedirla (desbordamiento; hay que volver a pedir).
    let pedir = |ov: &mut OVERLAPPED, bufer: &mut [u32]| -> io::Result<bool> {
        *ov = OVERLAPPED {
            hEvent: evento.0,
            ..Default::default()
        };
        // SEGURIDAD: evento válido, propiedad de este hilo.
        unsafe { ResetEvent(evento.0) };
        // SEGURIDAD: `h.0` es una carpeta abierta con FILE_LIST_DIRECTORY y
        // FILE_FLAG_OVERLAPPED; el búfer y `ov` son de este hilo, no se mueven ni se
        // liberan mientras la lectura está pendiente (se espera siempre a que termine
        // con GetOverlappedResult antes de reutilizarlos o salir).
        let ok = unsafe {
            ReadDirectoryChangesW(
                h.0,
                bufer.as_mut_ptr().cast(),
                bytes_bufer,
                1,
                filtro,
                std::ptr::null_mut(),
                ov,
                None,
            )
        };
        if ok != 0 {
            return Ok(true);
        }
        // SEGURIDAD: sin argumentos; último error de este hilo.
        let e = unsafe { GetLastError() };
        if e == ERROR_NOTIFY_ENUM_DIR {
            Ok(false)
        } else {
            Err(io::Error::from_raw_os_error(e as i32))
        }
    };

    // La primera lectura se pide ANTES de avisar de que el vigilante está listo: Windows
    // solo guarda avisos a partir de ella. Así ningún cambio posterior a `iniciar` se
    // pierde.
    let mut pendiente = match pedir(&mut ov, &mut bufer) {
        Ok(p) => p,
        Err(e) => {
            let _ = listo.send(Err(e));
            return r;
        }
    };
    if !pendiente {
        c.desbordes_enum.fetch_add(1, Ordering::Relaxed);
    }
    let _ = listo.send(Ok(Arc::clone(&h)));

    loop {
        if pendiente {
            let mut leidos: u32 = 0;
            // SEGURIDAD: `ov` es el de la lectura pendiente; con bWait = TRUE espera a
            // que termine, así que después el búfer es nuestro otra vez.
            let ok = unsafe { GetOverlappedResult(h.0, &ov, &mut leidos, 1) };
            pendiente = false;
            c.lecturas.fetch_add(1, Ordering::Relaxed);
            if ok == 0 {
                // SEGURIDAD: sin argumentos; último error de este hilo.
                let e = unsafe { GetLastError() };
                if e == ERROR_NOTIFY_ENUM_DIR {
                    c.desbordes_enum.fetch_add(1, Ordering::Relaxed);
                } else if e == ERROR_OPERATION_ABORTED && parar.load(Ordering::SeqCst) {
                    // La ha cancelado `parar`: no es un error.
                    break;
                } else {
                    r.error = Some(format!(
                        "ReadDirectoryChangesW falló: {}",
                        io::Error::from_raw_os_error(e as i32)
                    ));
                    break;
                }
            } else if leidos == 0 {
                c.desbordes_vacios.fetch_add(1, Ordering::Relaxed);
            } else {
                let n = (leidos as usize).min(bufer.len() * 4);
                // SEGURIDAD: la lectura ya terminó; se ve el mismo búfer de u32 como
                // bytes (u8 no tiene requisitos de alineación) y `n` no pasa de su
                // longitud en bytes.
                let datos = unsafe { std::slice::from_raw_parts(bufer.as_ptr().cast::<u8>(), n) };
                let mut nuevas: Vec<PathBuf> = Vec::new();
                let resultado = interpretar_avisos(datos, |accion, nombre| {
                    c.avisos.fetch_add(1, Ordering::Relaxed);
                    let i = usize::try_from(accion).ok().filter(|i| *i < 6).unwrap_or(0);
                    r.por_tipo[i] += 1;
                    nuevas.push(PathBuf::from(nombre));
                });
                // Un solo bloqueo por lectura; el reconciliador solo lo retiene lo que
                // tarda en cambiar el conjunto por uno vacío.
                bandeja
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .extend(nuevas);
                if let Err(e) = resultado {
                    r.error = Some(format!("búfer de avisos mal formado: {e}"));
                    break;
                }
            }
        }
        // Pausa (solo pruebas): no se pide la siguiente lectura, pero Windows sigue
        // guardando avisos en su búfer interno porque la primera ya se pidió.
        while pausa.load(Ordering::SeqCst) && !parar.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if parar.load(Ordering::SeqCst) {
            break;
        }
        match pedir(&mut ov, &mut bufer) {
            Ok(true) => pendiente = true,
            Ok(false) => {
                c.desbordes_enum.fetch_add(1, Ordering::Relaxed);
            }
            Err(e) => {
                r.error = Some(format!("ReadDirectoryChangesW falló: {e}"));
                break;
            }
        }
    }

    if pendiente {
        // SEGURIDAD: cancela la lectura pendiente de este hilo y espera a que termine
        // antes de liberar el búfer y `ov`.
        unsafe {
            CancelIoEx(h.0, &ov);
            let mut n = 0u32;
            GetOverlappedResult(h.0, &ov, &mut n, 1);
        }
    }
    r
}

/// Ruta en UTF-16 terminada en cero, como la quiere `CreateFileW`.
fn a_ancho(ruta: &Path) -> io::Result<Vec<u16>> {
    let s = ruta.to_str().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "la ruta tiene caracteres que no son Unicode válido",
        )
    })?;
    Ok(s.encode_utf16().chain(std::iter::once(0)).collect())
}

/// Lo medido en una avalancha completa (TT-0.04): ver [`medir_avalancha`].
#[derive(Debug, Clone)]
pub struct Medicion {
    /// Tamaño del búfer de avisos, en bytes.
    pub bufer: usize,
    /// Lo que hizo el generador.
    pub generador: super::generador::Informe,
    /// Avisos recibidos.
    pub avisos: u64,
    /// Lecturas de `ReadDirectoryChangesW`.
    pub lecturas: u64,
    /// Avisos por tipo (ver [`Recogida::por_tipo`]).
    pub por_tipo: [u64; 6],
    /// Rutas tocadas por el generador que no recibieron ningún aviso.
    pub sin_aviso: usize,
    /// Desbordamientos señalados con una lectura vacía.
    pub desbordes_vacios: u64,
    /// Desbordamientos señalados con `ERROR_NOTIFY_ENUM_DIR`.
    pub desbordes_enum: u64,
    /// Error que paró al vigilante, si lo hubo.
    pub error: Option<String>,
    /// Rutas pendientes revisadas.
    pub revisadas: usize,
    /// Tiempo en revisarlas.
    pub t_revisar: std::time::Duration,
    /// Diferencias con la carpeta si solo se usaran los avisos.
    pub solo_avisos: super::Diferencias,
    /// Tiempo del reescaneo, si se hizo (solo cuando Windows avisó de pérdida).
    pub reescaneo: Option<std::time::Duration>,
    /// Diferencias de la lista final del programa con la carpeta.
    pub finales: super::Diferencias,
    /// Diferencias de la carpeta con lo que dice el generador que dejó.
    pub contra_generador: super::Diferencias,
    /// Archivos, carpetas y bytes de la carpeta.
    pub disco: (usize, usize, u64),
    /// Archivos, carpetas y bytes de la lista final.
    pub lista: (usize, usize, u64),
    /// Tiempo de un escaneo completo de la carpeta.
    pub t_escaneo: std::time::Duration,
}

impl Medicion {
    /// Desbordamientos señalados por Windows, de los dos tipos.
    pub fn desbordes(&self) -> u64 {
        self.desbordes_vacios + self.desbordes_enum
    }

    /// La lista final coincide exactamente con la carpeta y con lo que dejó el generador.
    pub fn correcta(&self) -> bool {
        self.finales.total() == 0 && self.contra_generador.total() == 0
    }

    /// Se perdieron avisos sin que Windows lo dijera. Si pasa, el diseño tiene que cambiar.
    pub fn perdida_silenciosa(&self) -> bool {
        self.desbordes() == 0 && self.error.is_none() && self.solo_avisos.total() > 0
    }
}

impl std::fmt::Display for Medicion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let g = &self.generador;
        let [otros, anadidos, quitados, modificados, ren_viejo, ren_nuevo] = self.por_tipo;
        let tocadas = g.tocadas.len();
        writeln!(f, "Búfer de avisos: {} KB", self.bufer / 1024)?;
        writeln!(
            f,
            "Generador: {} operaciones en {:.1} s (creados {}, modificados {}, borrados {}; \
             además {} carpetas nuevas)",
            g.creados + g.modificados + g.borrados,
            g.duracion.as_secs_f64(),
            g.creados,
            g.modificados,
            g.borrados,
            g.carpetas_creadas
        )?;
        writeln!(
            f,
            "Avisos recibidos: {} en {} lecturas (añadido {anadidos}, quitado {quitados}, \
             modificado {modificados}, renombrado {ren_viejo}/{ren_nuevo}, otros {otros})",
            self.avisos, self.lecturas
        )?;
        writeln!(
            f,
            "Rutas tocadas por el generador: {tocadas}; sin ningún aviso: {} ({:.1} %)",
            self.sin_aviso,
            100.0 * self.sin_aviso as f64 / tocadas.max(1) as f64
        )?;
        writeln!(
            f,
            "Desbordamientos avisados por Windows: {} (lectura vacía: {}; ERROR_NOTIFY_ENUM_DIR: {})",
            self.desbordes(),
            self.desbordes_vacios,
            self.desbordes_enum
        )?;
        if let Some(e) = &self.error {
            writeln!(f, "AVISO: el vigilante se paró por un error: {e}")?;
        }
        writeln!(
            f,
            "Lista corregida solo con avisos ({} rutas revisadas en {:.2} s): {}",
            self.revisadas,
            self.t_revisar.as_secs_f64(),
            self.solo_avisos
        )?;
        match self.reescaneo {
            Some(t) => writeln!(
                f,
                "Reescaneo de la carpeta (porque Windows avisó de pérdida): {:.2} s",
                t.as_secs_f64()
            )?,
            None => writeln!(f, "Sin desbordamientos: no se reescanea.")?,
        }
        let (a, c, b) = self.disco;
        writeln!(
            f,
            "Carpeta: {a} archivos, {c} carpetas, {b} bytes (escaneo completo: {:.2} s)",
            self.t_escaneo.as_secs_f64()
        )?;
        let (a, c, b) = self.lista;
        writeln!(
            f,
            "Lista del programa: {a} archivos, {c} carpetas, {b} bytes"
        )?;
        writeln!(f, "Diferencias finales: {}", self.finales)?;
        writeln!(
            f,
            "Carpeta frente a lo que dejó el generador: {}",
            self.contra_generador
        )?;
        let veredicto = if self.correcta() {
            "la lista coincide exactamente con la carpeta"
        } else if self.perdida_silenciosa() {
            "se perdieron avisos SIN que Windows lo dijera (contradice la documentación y \
             cambia el diseño)"
        } else {
            "no coincide"
        };
        write!(f, "RESULTADO: {veredicto}")
    }
}

/// Avalancha completa sobre `carpeta` (que debe no existir o estar vacía): vigila, lanza el
/// generador, espera a que dejen de llegar avisos, corrige la lista con los avisos y, si
/// Windows avisó de pérdida, reescanea. No borra la carpeta al terminar.
pub fn medir_avalancha(
    carpeta: &Path,
    plan: &super::generador::Plan,
    bufer: usize,
) -> io::Result<Medicion> {
    use super::{aplicar_pendientes, comparar, escanear, resumen};
    use std::time::{Duration, Instant};

    if carpeta.exists() && std::fs::read_dir(carpeta)?.next().is_some() {
        return Err(io::Error::other(
            "la carpeta de la avalancha no está vacía; usad una carpeta nueva",
        ));
    }
    std::fs::create_dir_all(carpeta)?;
    let mut lista = escanear(carpeta)?;
    let vig = Vigilante::iniciar(carpeta, bufer)?;
    let generador = super::generador::Generador::new(carpeta, plan.clone()).ejecutar()?;

    // Esperar a que no lleguen avisos durante 2 s (como mucho 2 minutos).
    let t_espera = Instant::now();
    let mut ultimo = vig.contadores().avisos.load(Ordering::Relaxed);
    let mut quieto = Instant::now();
    while quieto.elapsed() < Duration::from_secs(2) && t_espera.elapsed() < Duration::from_secs(120)
    {
        std::thread::sleep(Duration::from_millis(200));
        let ahora = vig.contadores().avisos.load(Ordering::Relaxed);
        if ahora != ultimo {
            ultimo = ahora;
            quieto = Instant::now();
        }
    }
    let c = vig.contadores();
    let avisos = c.avisos.load(Ordering::Relaxed);
    let lecturas = c.lecturas.load(Ordering::Relaxed);
    let desbordes_vacios = c.desbordes_vacios.load(Ordering::Relaxed);
    let desbordes_enum = c.desbordes_enum.load(Ordering::Relaxed);
    let recogida = vig.parar();

    let sin_aviso = generador
        .tocadas
        .iter()
        .filter(|p| !recogida.pendientes.contains(*p))
        .count();
    let t = Instant::now();
    let revisadas = aplicar_pendientes(&mut lista, carpeta, &recogida.pendientes)?;
    let t_revisar = t.elapsed();
    let t = Instant::now();
    let disco = escanear(carpeta)?;
    let t_escaneo = t.elapsed();
    let solo_avisos = comparar(&lista, &disco);

    let (final_, reescaneo) = if desbordes_vacios + desbordes_enum > 0 || recogida.error.is_some() {
        let t = Instant::now();
        let l = escanear(carpeta)?;
        (l, Some(t.elapsed()))
    } else {
        (lista, None)
    };
    Ok(Medicion {
        bufer,
        avisos,
        lecturas,
        por_tipo: recogida.por_tipo,
        sin_aviso,
        desbordes_vacios,
        desbordes_enum,
        error: recogida.error,
        revisadas,
        t_revisar,
        solo_avisos,
        reescaneo,
        finales: comparar(&final_, &disco),
        contra_generador: comparar(&disco, &generador.esperado),
        disco: resumen(&disco),
        lista: resumen(&final_),
        t_escaneo,
        generador,
    })
}
