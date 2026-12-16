//! Vigilar cada carpeta compartida mientras la app está abierta y convertir lo que cambia en
//! el disco en versiones (ARQ 6.5; set E de la fase 1, HU-1.12, HU-1.13, `D-78`).
//!
//! Un hilo por carpeta (`atm-reconciliar`):
//!
//! - **Arma la vigilancia antes de nada** (TT-0.04): al crear la carpeta, antes del alta; al
//!   abrir la app, antes de la lectura completa. Quien la lanza espera a que esté armada.
//! - Cada 100 ms recoge las rutas que avisó Windows (`ReadDirectoryChangesW`, en su propio
//!   hilo que solo anota rutas) y les pone la hora del último aviso.
//! - Una ruta que lleva **2 s sin avisos** está lista. Se mandan en grupos de hasta **500**
//!   a [`reconciliar::aplicar`]: una revisión y una transacción por grupo (ARQ 6.4.1).
//!   Cuándo se mira cada ruta (ráfagas, lo que no deja de cambiar, lo que está en uso; set G,
//!   `D-80`, HU-1.25) lo decide [`super::ritmo`].
//! - Si Windows dice que perdió avisos, y al abrir la app, **lectura completa**: se recorre la
//!   carpeta con las reglas y se compara con la lista ([`reconciliar::comparar_con_disco`]);
//!   lo que no cuadra se revisa igual que lo avisado.
//! - Mientras se lee la carpeta (alta, o lo que vuelve al quitar una regla), solo junta.
//! - Si entran archivos nuevos, pide la preparación de su historial.
//!
//! Fuera de Windows (por ahora, el Mac usará FSEvents) no hay avisos: se hace una lectura
//! completa cada 3 s. Es lo que usan las pruebas en Linux.

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use atmosphere_core::cola::{Cola, ElementoDisco};
use atmosphere_core::espacio::Lector;
use atmosphere_core::reconciliar::{self, EnDisco, Observado};
use atmosphere_core::reglas::{self, Politica, Regla};
use atmosphere_platform::carpetas;
use serde::Serialize;

use super::espacios::Abierto;
use super::ritmo::{Mirada, Ritmo};

pub use super::ritmo::VENTANA;
/// Cada cuánto se recoge y se miran las rutas listas.
const TICK: Duration = Duration::from_millis(100);
/// Rutas por grupo (ARQ 6.4.1).
pub const POR_GRUPO: usize = 500;
/// Búfer de `ReadDirectoryChangesW` (TT-0.04: con 1 MB no desbordó con 200 000 cambios).
#[cfg(windows)]
const BUFER: usize = 1 << 20;
/// Lectura completa periódica donde no hay avisos del sistema.
#[cfg(not(windows))]
const SIN_AVISOS: Duration = Duration::from_secs(3);
/// Cada cuánto se vuelven a leer las reglas y el umbral de ráfagas.
const RELEER_REGLAS: Duration = Duration::from_secs(2);

/// Lo que se ve de la vigilancia de una carpeta.
#[derive(Debug, Default)]
pub struct Estado {
    /// Armada y en marcha.
    pub activa: AtomicBool,
    /// Rutas esperando su ventana o su turno.
    pub pendientes: AtomicU64,
    /// Grupos aplicados.
    pub grupos: AtomicU64,
    /// Versiones creadas desde que se abrió la app.
    pub versiones: AtomicU64,
    /// Archivos leídos sin cambios (sin versión).
    pub sin_cambios: AtomicU64,
    /// Entradas nuevas.
    pub nuevos: AtomicU64,
    /// Lecturas completas hechas (al abrir y por avisos perdidos).
    pub lecturas_completas: AtomicU64,
    /// Avisos perdidos que señaló Windows.
    pub desbordes: AtomicU64,
    /// La transacción más lenta de un grupo, en microsegundos.
    pub max_us_transaccion: AtomicU64,
    /// Último error.
    pub error: Mutex<Option<String>>,
}

/// Para la ventana.
#[derive(Debug, Clone, Serialize)]
pub struct InfoVigilancia {
    /// Armada y en marcha.
    pub activa: bool,
    /// Cambios esperando.
    pub pendientes: u64,
    /// Versiones guardadas desde que se abrió la app.
    pub versiones: u64,
    /// Guardados sin cambios (sin versión).
    pub sin_cambios: u64,
    /// Entradas nuevas.
    pub nuevos: u64,
    /// Grupos aplicados.
    pub grupos: u64,
    /// Lecturas completas.
    pub lecturas_completas: u64,
    /// Avisos perdidos.
    pub desbordes: u64,
    /// La transacción más lenta, en milisegundos.
    pub max_ms_transaccion: f64,
    /// Último error.
    pub error: Option<String>,
}

impl Estado {
    /// Lo que se manda a la ventana.
    pub fn info(&self) -> InfoVigilancia {
        InfoVigilancia {
            activa: self.activa.load(Ordering::SeqCst),
            pendientes: self.pendientes.load(Ordering::SeqCst),
            versiones: self.versiones.load(Ordering::SeqCst),
            sin_cambios: self.sin_cambios.load(Ordering::SeqCst),
            nuevos: self.nuevos.load(Ordering::SeqCst),
            grupos: self.grupos.load(Ordering::SeqCst),
            lecturas_completas: self.lecturas_completas.load(Ordering::SeqCst),
            desbordes: self.desbordes.load(Ordering::SeqCst),
            #[allow(clippy::cast_precision_loss)]
            max_ms_transaccion: self.max_us_transaccion.load(Ordering::SeqCst) as f64 / 1000.0,
            error: self.error.lock().ok().and_then(|e| e.clone()),
        }
    }

    pub(super) fn apuntar_error(&self, e: String) {
        if let Ok(mut x) = self.error.lock() {
            *x = Some(e);
        }
    }
}

/// Cómo está una ruta en el disco, como la ve el recorrido (sin seguir enlaces).
pub fn en_disco(raiz: &Path, rel: &str) -> Option<EnDisco> {
    let mut p = raiz.to_path_buf();
    for c in rel.split('/') {
        p.push(c);
    }
    let m = std::fs::symlink_metadata(&p).ok()?;
    if m.file_type().is_symlink() {
        return None;
    }
    let mtime_ns = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX));
    Some(EnDisco {
        carpeta: m.is_dir(),
        tamano: if m.is_dir() { 0 } else { m.len() },
        mtime_ns,
        fs_id: carpetas::identidad_de_archivo(&p).ok().map(|i| i.indice),
    })
}

/// Si la fecha de un archivo en el disco es de hace menos de [`VENTANA`]: se sigue
/// escribiendo aunque el sistema no avise (las lecturas completas). Una fecha en el futuro
/// (de otro equipo, o copiada) no cuenta.
fn escribiendo_ahora(raiz: &Path, rel: &str) -> bool {
    let Some(d) = en_disco(raiz, rel) else {
        return false;
    };
    let ahora = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |x| i64::try_from(x.as_nanos()).unwrap_or(i64::MAX));
    let hace = ahora.saturating_sub(d.mtime_ns);
    let ventana = i64::try_from(VENTANA.as_nanos()).unwrap_or(i64::MAX);
    (0..ventana).contains(&hace)
}

fn ignorar_con(reglas: &[Regla]) -> impl Fn(&str, bool) -> bool + '_ {
    move |ruta: &str, carpeta: bool| reglas::politica(reglas, ruta, carpeta).0 == Politica::Excluir
}

/// Lo nuevo: la entrada y, si es una carpeta, lo que tiene dentro (con las reglas).
fn leer_nuevo(raiz: &Path, reglas: &[Regla], ruta: &str, d: &EnDisco) -> Vec<ElementoDisco> {
    let nombre = ruta.rsplit('/').next().unwrap_or(ruta);
    if atmosphere_core::nombres::excluido_fijo(nombre) {
        return Vec::new();
    }
    let excluida = reglas::politica(reglas, ruta, d.carpeta).0 == Politica::Excluir;
    let mut v = vec![ElementoDisco {
        ruta: ruta.to_string(),
        carpeta: d.carpeta,
        tamano: d.tamano,
        mtime_ns: d.mtime_ns,
        fs_id: d.fs_id,
        excluida,
    }];
    if d.carpeta && !excluida {
        let ignorar = ignorar_con(reglas);
        let _ = carpetas::recorrer_con(raiz, ruta, 5_000, &ignorar, &mut |l| {
            v.extend(l);
            true
        });
    }
    v
}

/// Lectura completa: rutas que no cuadran con la lista.
fn lectura_completa(raiz: &Path, interna: &Path) -> Result<Vec<String>, String> {
    let l = Lector::abrir(interna).map_err(|e| e.to_string())?;
    let reglas = l.reglas().map_err(|e| e.to_string())?;
    let ignorar = ignorar_con(&reglas);
    let mut todo = Vec::new();
    carpetas::recorrer_con(raiz, "", 5_000, &ignorar, &mut |lote| {
        todo.extend(lote);
        true
    })
    .map_err(|e| format!("No se puede leer la carpeta: {e}"))?;
    reconciliar::comparar_con_disco(l.conexion(), &todo).map_err(|e| e.to_string())
}

/// Arranca la vigilancia de una carpeta y vuelve cuando está armada (o no se pudo armar: en
/// ese caso sigue con lecturas completas y lo apunta). `leer_al_empezar`: lectura completa
/// nada más armar (al abrir la app). `preparar` pide la preparación del historial de lo
/// nuevo.
pub(super) fn vigilar(
    a: Arc<Abierto>,
    cola: Arc<Cola>,
    cerrando: Arc<AtomicBool>,
    leer_al_empezar: bool,
    preparar: Box<dyn Fn() -> Option<std::thread::JoinHandle<()>> + Send>,
) -> std::io::Result<std::thread::JoinHandle<()>> {
    let (armada_tx, armada_rx) = mpsc::channel::<()>();
    let h = std::thread::Builder::new()
        .name("atm-reconciliar".into())
        .spawn(move || bucle(&a, &cola, &cerrando, leer_al_empezar, &preparar, &armada_tx))?;
    let _ = armada_rx.recv_timeout(Duration::from_secs(10));
    Ok(h)
}

#[allow(clippy::too_many_lines)]
fn bucle(
    a: &Abierto,
    cola: &Cola,
    cerrando: &AtomicBool,
    leer_al_empezar: bool,
    preparar: &(dyn Fn() -> Option<std::thread::JoinHandle<()>> + Send),
    armada: &mpsc::Sender<()>,
) {
    let mut hilos: Vec<std::thread::JoinHandle<()>> = Vec::new();
    let est = a.vigilancia();
    let raiz = a.raiz().to_path_buf();
    let Some(interna) = a.interna().map(Path::to_path_buf) else {
        let _ = armada.send(());
        return;
    };
    #[cfg(windows)]
    let vig = match atmosphere_platform::vigilancia::windows::Vigilante::iniciar(&raiz, BUFER) {
        Ok(v) => Some(v),
        Err(e) => {
            est.apuntar_error(format!(
                "No se puede vigilar la carpeta ({e}); se comprobará de vez en cuando."
            ));
            None
        }
    };
    est.activa.store(true, Ordering::SeqCst);
    let _ = armada.send(());
    let mut ritmo = Ritmo::default();
    let mut reglas: Vec<Regla> = Vec::new();
    let mut umbral_carpeta = 5u32;
    let mut reglas_leidas: Option<Instant> = None;
    let mut leer_todo = leer_al_empezar;
    #[cfg(windows)]
    let mut desbordes_vistos = 0u64;
    let mut ultima_completa = Instant::now();
    while !cerrando.load(Ordering::SeqCst) {
        std::thread::sleep(TICK);
        let ahora = Instant::now();
        #[cfg(windows)]
        {
            match &vig {
                Some(v) => {
                    for p in v.tomar_pendientes() {
                        let rel = p.to_string_lossy().replace('\\', "/");
                        ritmo.aviso(&rel, ahora);
                    }
                    let c = v.contadores();
                    let d = c.desbordes_vacios.load(Ordering::SeqCst)
                        + c.desbordes_enum.load(Ordering::SeqCst);
                    if d != desbordes_vistos {
                        est.desbordes.store(d, Ordering::SeqCst);
                        desbordes_vistos = d;
                        leer_todo = true;
                    }
                }
                None => {
                    if ultima_completa.elapsed() > Duration::from_secs(30) {
                        leer_todo = true;
                    }
                }
            }
        }
        #[cfg(not(windows))]
        if ultima_completa.elapsed() >= SIN_AVISOS {
            leer_todo = true;
        }
        // Mientras se lee la carpeta (alta, o lo que vuelve al quitar una regla), solo juntar.
        if a.leyendo() {
            est.pendientes
                .store(ritmo.pendientes() as u64, Ordering::SeqCst);
            continue;
        }
        if leer_todo {
            leer_todo = false;
            ultima_completa = Instant::now();
            match lectura_completa(&raiz, &interna) {
                Ok(rutas) => {
                    est.lecturas_completas.fetch_add(1, Ordering::SeqCst);
                    // Lo que encuentra se mira sin esperar la ventana, salvo que su fecha
                    // diga que se sigue escribiendo.
                    for r in rutas {
                        ritmo.encontrada(&r, ahora);
                    }
                }
                Err(e) => est.apuntar_error(e),
            }
        }
        if reglas_leidas.is_none_or(|t| t.elapsed() >= RELEER_REGLAS) {
            if let Ok(l) = Lector::abrir(&interna) {
                reglas = l.reglas().unwrap_or_default();
                umbral_carpeta = l.rafaga().unwrap_or(5);
            }
            reglas_leidas = Some(Instant::now());
        }
        let umbral = |ruta: &str| reglas::rafaga(&reglas, ruta, false, umbral_carpeta);
        let escribiendo = |ruta: &str| escribiendo_ahora(&raiz, ruta);
        let listas = ritmo.listas(ahora, &umbral, &escribiendo);
        est.pendientes
            .store(ritmo.pendientes() as u64, Ordering::SeqCst);
        for grupo in listas.chunks(POR_GRUPO) {
            if cerrando.load(Ordering::SeqCst) || a.leyendo() {
                break;
            }
            let obs: Vec<Observado> = grupo
                .iter()
                .map(|r| Observado {
                    ruta: r.clone(),
                    disco: en_disco(&raiz, r),
                })
                .collect();
            let r = reconciliar::aplicar(cola, &raiz, &obs, &mut |ruta, d| {
                leer_nuevo(&raiz, &reglas, ruta, d)
            });
            let fin = Instant::now();
            match r {
                Ok(g) => {
                    let versionadas: HashSet<&str> =
                        g.versionadas.iter().map(String::as_str).collect();
                    let en_uso: HashSet<&str> = g.en_uso.iter().map(|x| x.0.as_str()).collect();
                    let otra_vez: HashSet<&str> = g.reintentar.iter().map(String::as_str).collect();
                    for x in grupo {
                        let m = if en_uso.contains(x.as_str()) {
                            Mirada::EnUso
                        } else if otra_vez.contains(x.as_str()) {
                            Mirada::Reintentar
                        } else {
                            Mirada::Hecha(versionadas.contains(x.as_str()))
                        };
                        ritmo.mirada(x, m, fin);
                    }
                    est.grupos.fetch_add(1, Ordering::SeqCst);
                    est.versiones
                        .fetch_add(g.resumen.versiones, Ordering::SeqCst);
                    est.sin_cambios
                        .fetch_add(g.resumen.sin_cambios, Ordering::SeqCst);
                    est.nuevos.fetch_add(g.resumen.nuevos, Ordering::SeqCst);
                    est.max_us_transaccion
                        .fetch_max(g.resumen.us_transaccion, Ordering::SeqCst);
                    if g.hay_nuevos {
                        hilos.retain(|h| !h.is_finished());
                        hilos.extend(preparar());
                    }
                }
                Err(e) => {
                    est.apuntar_error(format!("No se han podido guardar los cambios: {e}"));
                    // Se vuelve a intentar con la próxima lectura completa.
                    for x in grupo {
                        ritmo.mirada(x, Mirada::Hecha(false), fin);
                    }
                    leer_todo = true;
                }
            }
        }
        // «En uso» y «cambia sin parar» (HU-1.25): solo el estado, sin revisión.
        let marcas = ritmo.marcas(Instant::now());
        if !marcas.is_empty() {
            if let Ok(l) = Lector::abrir(&interna) {
                let estados: Vec<([u8; 16], &'static str)> = marcas
                    .iter()
                    .filter_map(|(ruta, m)| l.id_de_ruta(ruta).ok().flatten().map(|id| (id, *m)))
                    .collect();
                drop(l);
                if let Err(e) = cola.marcar_estado(estados) {
                    est.apuntar_error(format!("No se ha podido anotar el estado: {e}"));
                }
            }
        }
        est.pendientes
            .store(ritmo.pendientes() as u64, Ordering::SeqCst);
    }
    est.activa.store(false, Ordering::SeqCst);
    #[cfg(windows)]
    if let Some(v) = vig {
        let _ = v.parar();
    }
    for h in hilos {
        let _ = h.join();
    }
}
