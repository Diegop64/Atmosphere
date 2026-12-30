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
//! - Si Windows dice que perdió avisos, al abrir la app y cada 6 horas, **lectura completa**:
//!   se recorre la carpeta con las reglas y se compara con la lista
//!   ([`reconciliar::comparar_con_disco`]); lo que no cuadra se revisa igual que lo avisado.
//! - **Al abrir la app** (set H, HU-1.21), antes de la lectura completa, se mira lo que dice
//!   el **diario USN** desde la marca guardada ([`super::arranque`]); la lectura completa
//!   espera a que eso se haya mirado (como mucho 10 s). Mientras la app está abierta, la marca
//!   se guarda cada 30 s y al cerrar, solo con todo lo anterior ya mirado.
//! - Mientras se lee la carpeta (alta, o lo que vuelve al quitar una regla), solo junta.
//! - Si entran archivos nuevos, pide la preparación de su historial.
//!
//! - **El espacio libre** del disco (set I, HU-1.40): al empezar, cada 30 s y antes de cada
//!   grupo. Por debajo de la reserva (ARQ 6.1), la cola no copia los textos (A-11); al
//!   volver a haber espacio, recupera la copia de lo que sigue igual
//!   ([`atmosphere_core::cola::sin_espacio`]).
//!
//! Fuera de Windows (por ahora, el Mac usará FSEvents) no hay avisos: se hace una lectura
//! completa cada 3 s. Es lo que usan las pruebas en Linux.

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use atmosphere_core::cola::{self, Ajuste, Cola, ElementoDisco};
use atmosphere_core::espacio::Lector;
use atmosphere_core::reconciliar::{self, EnDisco, Observado};
use atmosphere_core::reglas::{self, Politica, Regla};
use atmosphere_core::temporales::{self, Limpieza};
use atmosphere_platform::{carpetas, usn};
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
/// Lectura completa periódica, la red de seguridad (ARQ 6.5).
#[cfg(windows)]
const LECTURA_PERIODICA: Duration = Duration::from_secs(6 * 3600);
/// Cada cuánto se guarda la marca del diario USN.
const MARCAR: Duration = Duration::from_secs(30);
/// Lo que espera la lectura completa del arranque a que se mire lo que dijo el diario.
const ESPERA_DIARIO: Duration = Duration::from_secs(10);
/// Cada cuánto se mira el espacio libre, además de antes de cada grupo (HU-1.40).
const MIRAR_ESPACIO: Duration = Duration::from_secs(30);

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
    /// Lo cambiado con la app cerrada (HU-1.21).
    pub arranque: Mutex<Option<InfoArranque>>,
    /// Veces que se ha guardado la marca del diario USN.
    pub marcas_usn: AtomicU64,
    /// Falta espacio por encima de la reserva en el disco de la carpeta (HU-1.40).
    pub sin_espacio: AtomicBool,
    /// Bytes libres en el disco la última vez que se miró (`u64::MAX`: no se sabe).
    pub libre: AtomicU64,
    /// La reserva de ese disco (ARQ 6.1).
    pub reserva: AtomicU64,
    /// Versiones que se quedaron sin copia por falta de espacio en esta sesión.
    pub sin_copia_por_espacio: AtomicU64,
    /// Copias recuperadas al volver el espacio, en esta sesión.
    pub recuperadas: AtomicU64,
    /// Archivos y carpetas borrados fuera de Atmosphere en esta sesión (van a la papelera,
    /// HU-1.27).
    pub borrados: AtomicU64,
    /// Lo borrado fuera de Atmosphere que no se puede recuperar (A-15), con un número que
    /// crece, para que la ventana avise de lo nuevo. Solo los últimos [`AVISOS_A15`].
    pub sin_recuperar: Mutex<Vec<AvisoSinRecuperar>>,
    /// Último error.
    pub error: Mutex<Option<String>>,
    /// Pide una lectura completa cuanto antes (la comprobación de coherencia, HU-1.42).
    pub leer_ya: AtomicBool,
    /// Rutas que hay que mirar cuanto antes, sin esperar avisos («Arreglar», HU-1.42).
    pub mirar_ya: Mutex<Vec<String>>,
    /// La tanda de cambios en marcha: cuántos se han mirado ya y cuántos son por ahora
    /// (V-12-E03). Se pone a cero al no quedar ninguno.
    pub tanda_hechas: AtomicU64,
    /// Ver [`Estado::tanda_hechas`].
    pub tanda_total: AtomicU64,
    /// Vueltas del bucle (para saber que lo de [`Estado::pendientes`] ya es de después de
    /// una lectura).
    pub vueltas: AtomicU64,
}

/// Cuántos avisos A-15 se guardan para la ventana.
pub const AVISOS_A15: usize = 50;

/// A-15: algo borrado fuera de Atmosphere cuyo contenido no se conservó.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AvisoSinRecuperar {
    /// Número creciente en esta sesión (para saber cuáles son nuevos).
    pub n: u64,
    /// Ruta relativa.
    pub ruta: String,
    /// Si es una carpeta.
    pub carpeta: bool,
    /// Archivos que no se pueden recuperar.
    pub archivos: u64,
}

/// Cómo se recogió lo cambiado con la app cerrada (HU-1.21; V-12).
#[derive(Debug, Clone, Default, Serialize)]
pub struct InfoArranque {
    /// `diario` (el diario USN, desde la marca), `sin_marca`, `diario_distinto`,
    /// `marca_fuera` (el diario ya descartó lo ocurrido) o `sin_diario`.
    pub via: &'static str,
    /// En palabras.
    pub texto: String,
    /// Rutas que mandó mirar el diario: de la lista, las que cambiaron; de sus carpetas, lo
    /// que no estaba en la lista.
    pub por_diario: Vec<String>,
    /// Lo que tardó el diario, en milisegundos.
    pub ms_diario: u64,
    /// Lo que tardó la lectura completa del arranque, en milisegundos (`None` mientras no
    /// termina).
    pub ms_lectura: Option<u64>,
    /// Rutas que encontró la lectura completa y no el diario (`None` mientras no termina).
    pub solo_lectura: Option<Vec<String>>,
    /// Temporales que la app dejó al cerrarse de golpe y se borraron al arrancar (HU-1.43).
    pub temporales_borrados: Vec<String>,
    /// Los que no se pudieron borrar, con el motivo (se intenta en el próximo arranque).
    pub temporales_fallidos: Vec<(String, String)>,
}

/// Para la ventana.
#[derive(Debug, Clone, Serialize)]
pub struct InfoVigilancia {
    /// Armada y en marcha.
    pub activa: bool,
    /// Cambios esperando.
    pub pendientes: u64,
    /// La tanda de cambios en marcha (V-12-E03): mirados y total por ahora, que crece mientras
    /// se siguen copiando archivos. `None` si no hay ninguna.
    pub tanda: Option<(u64, u64)>,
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
    /// Lo cambiado con la app cerrada, si se abrió la app con esta carpeta ya creada.
    pub arranque: Option<InfoArranque>,
    /// Veces que se ha guardado la marca del diario USN.
    pub marcas_usn: u64,
    /// Falta espacio por encima de la reserva (A-11, EE-06).
    pub sin_espacio: bool,
    /// Bytes libres en su disco (si se sabe).
    pub libre: Option<u64>,
    /// La reserva de su disco.
    pub reserva: u64,
    /// Versiones sin copia por falta de espacio en esta sesión.
    pub sin_copia_por_espacio: u64,
    /// Copias recuperadas al volver el espacio, en esta sesión.
    pub recuperadas: u64,
    /// Borrados fuera de Atmosphere en esta sesión (HU-1.27).
    pub borrados: u64,
    /// Lo borrado fuera de Atmosphere que no se puede recuperar (A-15), lo último.
    pub sin_recuperar: Vec<AvisoSinRecuperar>,
    /// Último error.
    pub error: Option<String>,
}

impl Estado {
    /// Lo que se manda a la ventana.
    pub fn info(&self) -> InfoVigilancia {
        InfoVigilancia {
            activa: self.activa.load(Ordering::SeqCst),
            pendientes: self.pendientes.load(Ordering::SeqCst),
            tanda: {
                let total = self.tanda_total.load(Ordering::SeqCst);
                let hechas = self.tanda_hechas.load(Ordering::SeqCst);
                (total > 0).then_some((hechas.min(total), total))
            },
            versiones: self.versiones.load(Ordering::SeqCst),
            sin_cambios: self.sin_cambios.load(Ordering::SeqCst),
            nuevos: self.nuevos.load(Ordering::SeqCst),
            grupos: self.grupos.load(Ordering::SeqCst),
            lecturas_completas: self.lecturas_completas.load(Ordering::SeqCst),
            desbordes: self.desbordes.load(Ordering::SeqCst),
            #[allow(clippy::cast_precision_loss)]
            max_ms_transaccion: self.max_us_transaccion.load(Ordering::SeqCst) as f64 / 1000.0,
            arranque: self.arranque.lock().ok().and_then(|a| a.clone()),
            marcas_usn: self.marcas_usn.load(Ordering::SeqCst),
            sin_espacio: self.sin_espacio.load(Ordering::SeqCst),
            libre: Some(self.libre.load(Ordering::SeqCst))
                .filter(|l| *l != u64::MAX && self.reserva.load(Ordering::SeqCst) > 0),
            reserva: self.reserva.load(Ordering::SeqCst),
            sin_copia_por_espacio: self.sin_copia_por_espacio.load(Ordering::SeqCst),
            recuperadas: self.recuperadas.load(Ordering::SeqCst),
            borrados: self.borrados.load(Ordering::SeqCst),
            sin_recuperar: self
                .sin_recuperar
                .lock()
                .map(|v| v.clone())
                .unwrap_or_default(),
            error: self.error.lock().ok().and_then(|e| e.clone()),
        }
    }

    /// Apunta lo que no se puede recuperar de un grupo (A-15).
    pub(super) fn apuntar_sin_recuperar(&self, lista: &[atmosphere_core::cola::SinRecuperar]) {
        if lista.is_empty() {
            return;
        }
        if let Ok(mut v) = self.sin_recuperar.lock() {
            let primero = v.last().map_or(0, |a| a.n) + 1;
            for (n, x) in (primero..).zip(lista.iter()) {
                v.push(AvisoSinRecuperar {
                    n,
                    ruta: x.ruta.clone(),
                    carpeta: x.carpeta,
                    archivos: x.archivos,
                });
            }
            let sobra = v.len().saturating_sub(AVISOS_A15);
            v.drain(..sobra);
        }
    }

    fn con_arranque(&self, f: impl FnOnce(&mut InfoArranque)) {
        if let Ok(mut a) = self.arranque.lock() {
            f(a.get_or_insert_with(InfoArranque::default));
        }
    }

    /// Cuántos cambios esperan, y con `hechas` más mirados, cómo va la tanda.
    fn apuntar_pendientes(&self, quedan: usize, hechas: usize) {
        let quedan = quedan as u64;
        let hechas = self.tanda_hechas.load(Ordering::SeqCst) + hechas as u64;
        let (hechas, total) = if quedan == 0 {
            (0, 0)
        } else {
            (hechas, hechas + quedan)
        };
        self.tanda_hechas.store(hechas, Ordering::SeqCst);
        self.tanda_total.store(total, Ordering::SeqCst);
        self.pendientes.store(quedan, Ordering::SeqCst);
    }

    pub(super) fn apuntar_error(&self, e: String) {
        if let Ok(mut x) = self.error.lock() {
            *x = Some(e);
        }
    }
}

/// Cómo está una ruta en el disco, como la ve el recorrido (sin seguir enlaces).
pub fn en_disco(raiz: &Path, rel: &str) -> Option<EnDisco> {
    let p = atmosphere_core::nombres::ruta_en_disco(raiz, rel);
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
pub(super) fn leer_nuevo(
    raiz: &Path,
    reglas: &[Regla],
    ruta: &str,
    d: &EnDisco,
) -> Vec<ElementoDisco> {
    let nombre = ruta.rsplit('/').next().unwrap_or(ruta);
    if atmosphere_core::nombres::excluido_fijo(nombre) {
        return Vec::new();
    }
    // La entrada más alta que falta puede ser una carpeta de más arriba de lo que se vio:
    // se mira tal como está, con su identificador, para reconocerla si se movió (HU-1.22).
    let mirado;
    let d = if d.fs_id.is_none() {
        match en_disco(raiz, ruta) {
            Some(x) => {
                mirado = x;
                &mirado
            }
            None => d,
        }
    } else {
        d
    };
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

/// Lectura completa: rutas que no cuadran con la lista. Con `limpiar` (la del arranque, set
/// L, HU-1.43), borra antes los temporales que la app dejó si se cerró de golpe
/// ([`atmosphere_core::temporales::limpiar`]) y devuelve lo borrado.
fn lectura_completa(
    raiz: &Path,
    interna: &Path,
    limpiar: bool,
) -> Result<(Vec<String>, Option<Limpieza>), String> {
    let l = Lector::abrir(interna).map_err(|e| e.to_string())?;
    let reglas = l.reglas().map_err(|e| e.to_string())?;
    let ignorar = ignorar_con(&reglas);
    let mut todo = Vec::new();
    let recorrido = carpetas::recorrer_con(raiz, "", 5_000, &ignorar, &mut |lote| {
        todo.extend(lote);
        true
    })
    .map_err(|e| format!("No se puede leer la carpeta: {e}"))?;
    let limpieza = if limpiar {
        Some(
            temporales::limpiar(
                l.conexion(),
                raiz,
                recorrido.temporales_app.iter().map(String::as_str),
            )
            .map_err(|e| e.to_string())?,
        )
    } else {
        None
    };
    let rutas = reconciliar::comparar_con_disco(l.conexion(), &todo).map_err(|e| e.to_string())?;
    Ok((rutas, limpieza))
}

/// Dónde está ahora el diario USN del disco de la carpeta (identificador, USN siguiente).
fn marca_ahora(raiz: &Path) -> Option<(u64, i64)> {
    usn::consultar(raiz).ok().map(|(d, _)| (d.id, d.siguiente))
}

/// Lo cambiado con la app cerrada según el diario USN, desde la marca guardada: qué rutas
/// mirar y cómo fue (HU-1.21).
fn desde_el_diario(raiz: &Path, interna: &Path) -> (InfoArranque, Vec<String>) {
    let mut info = InfoArranque {
        via: "sin_diario",
        ..InfoArranque::default()
    };
    let l = match Lector::abrir(interna) {
        Ok(l) => l,
        Err(e) => {
            info.texto = format!("No se ha podido abrir la lista: {e}");
            return (info, Vec::new());
        }
    };
    let Ok(Some((diario, desde))) = l.marca_usn() else {
        info.via = "sin_marca";
        info.texto = "Sin marca del diario USN guardada: lectura completa".into();
        return (info, Vec::new());
    };
    let marca = usn::Marca {
        id_diario: diario,
        usn: desde,
        carpetas: std::collections::BTreeSet::new(),
    };
    let cambios = match usn::todos_desde(raiz, &marca) {
        Ok((usn::Lectura::Cambios(c), _)) => c,
        Ok((usn::Lectura::DiarioDistinto, _)) => {
            info.via = "diario_distinto";
            info.texto = "El diario USN se ha vuelto a crear: lectura completa".into();
            return (info, Vec::new());
        }
        Ok((usn::Lectura::Recortado { .. }, _)) => {
            info.via = "marca_fuera";
            info.texto =
                "El diario USN ya no guarda lo ocurrido desde la marca: lectura completa".into();
            return (info, Vec::new());
        }
        Err(e) => {
            info.texto = format!("Sin diario USN en este disco ({e}): lectura completa");
            return (info, Vec::new());
        }
    };
    let conocidos = l.identificadores().unwrap_or_default();
    let reglas = l.reglas().unwrap_or_default();
    drop(l);
    let m = super::arranque::que_mirar(&cambios, &conocidos);
    let en_lista: HashSet<&str> = conocidos.iter().map(|c| c.1.as_str()).collect();
    let mut rutas: Vec<String> = m.rutas.iter().cloned().collect();
    for c in &m.carpetas {
        let dir = atmosphere_core::nombres::ruta_en_disco(raiz, c);
        let Ok(leer) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in leer.flatten() {
            let Some(nombre) = e.file_name().to_str().map(str::to_string) else {
                continue;
            };
            if atmosphere_core::nombres::excluido_fijo(&nombre) {
                continue;
            }
            let rel = if c.is_empty() {
                nombre
            } else {
                format!("{c}/{nombre}")
            };
            let carpeta = e.file_type().is_ok_and(|t| t.is_dir());
            if reglas::politica(&reglas, &rel, carpeta).0 == Politica::Excluir {
                continue;
            }
            if !en_lista.contains(rel.as_str()) {
                rutas.push(rel);
            }
        }
    }
    rutas.sort();
    rutas.dedup();
    info.via = "diario";
    info.texto = format!(
        "Diario USN: {} {} desde la marca",
        rutas.len(),
        if rutas.len() == 1 {
            "cambio"
        } else {
            "cambios"
        }
    );
    info.por_diario.clone_from(&rutas);
    (info, rutas)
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
    // El espacio libre, antes de nada; y lo que se quedó sin copia en otra sesión, si ya hay
    // espacio (HU-1.40).
    est.libre.store(u64::MAX, Ordering::SeqCst);
    mirar_espacio(&raiz, cola, est);
    if !cola.sin_espacio() {
        recuperar(&raiz, cola, est);
    }
    let mut espacio_mirado = Instant::now();
    // La marca del diario, tomada con la vigilancia ya armada: lo anterior lo recogen el
    // diario y la lectura del arranque; lo posterior, los avisos.
    let mut candidata = marca_ahora(&raiz);
    let mut ultima_marca = Instant::now();
    let mut ritmo = Ritmo::default();
    let mut reglas: Vec<Regla> = Vec::new();
    let mut umbral_carpeta = 5u32;
    let mut ahorro_carpeta: Option<Duration> = None;
    let mut reglas_leidas: Option<Instant> = None;
    let mut leer_todo = leer_al_empezar;
    let mut lectura_arranque = leer_al_empezar;
    let mut esperar_diario: Option<Instant> = None;
    let mut por_diario: HashSet<String> = HashSet::new();
    if leer_al_empezar {
        let t0 = Instant::now();
        let (mut info, rutas) = desde_el_diario(&raiz, &interna);
        info.ms_diario = u64::try_from(t0.elapsed().as_millis()).unwrap_or(u64::MAX);
        let ahora = Instant::now();
        for r in &rutas {
            ritmo.encontrada(r, ahora);
        }
        if !rutas.is_empty() {
            // Primero lo que dijo el diario; la lectura completa, después.
            leer_todo = false;
            esperar_diario = Some(ahora + ESPERA_DIARIO);
        }
        por_diario.extend(rutas);
        est.con_arranque(|a| *a = info);
    }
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
        if est.leer_ya.swap(false, Ordering::SeqCst) {
            leer_todo = true;
        }
        if let Ok(mut m) = est.mirar_ya.lock() {
            for r in m.drain(..) {
                ritmo.encontrada(&r, ahora);
            }
        }
        #[cfg(windows)]
        if ultima_completa.elapsed() >= LECTURA_PERIODICA {
            leer_todo = true;
        }
        if let Some(hasta) = esperar_diario {
            if ritmo.pendientes() == 0 || ahora >= hasta {
                esperar_diario = None;
                leer_todo = true;
            } else {
                leer_todo = false;
            }
        }
        if espacio_mirado.elapsed() >= MIRAR_ESPACIO {
            espacio_mirado = Instant::now();
            if mirar_espacio(&raiz, cola, est) {
                recuperar(&raiz, cola, est);
            }
        }
        // Mientras se lee la carpeta (alta, o lo que vuelve al quitar una regla), solo juntar.
        if a.leyendo() {
            est.apuntar_pendientes(ritmo.pendientes(), 0);
            continue;
        }
        // HU-1.41: si la carpeta no está en su sitio no hay nada que comparar; `discos` la
        // cerrará o, si vuelve antes, se lee entera.
        if leer_todo && !a.sigue_ahi() {
            continue;
        }
        if leer_todo {
            leer_todo = false;
            ultima_completa = Instant::now();
            match lectura_completa(&raiz, &interna, lectura_arranque) {
                Ok((rutas, limpieza)) => {
                    est.lecturas_completas.fetch_add(1, Ordering::SeqCst);
                    if let Some(lp) = limpieza {
                        est.con_arranque(|a| {
                            a.temporales_borrados = lp.borrados;
                            a.temporales_fallidos = lp.fallidos;
                        });
                    }
                    if lectura_arranque {
                        lectura_arranque = false;
                        let ms = u64::try_from(ultima_completa.elapsed().as_millis())
                            .unwrap_or(u64::MAX);
                        let solo: Vec<String> = rutas
                            .iter()
                            .filter(|r| !por_diario.contains(*r))
                            .cloned()
                            .collect();
                        est.con_arranque(|a| {
                            a.ms_lectura = Some(ms);
                            a.solo_lectura = Some(solo);
                        });
                    }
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
                if let Ok(aj) = l.ajustes() {
                    umbral_carpeta = aj.rafaga;
                    ahorro_carpeta = aj
                        .ahorrar_espacio
                        .then(|| Duration::from_secs(u64::from(aj.ventana_s)));
                }
            }
            reglas_leidas = Some(Instant::now());
        }
        let umbral = |ruta: &str| reglas::rafaga(&reglas, ruta, false, umbral_carpeta);
        // «Ahorrar espacio» (D-80), salvo en lo que tiene la regla «nunca agrupar».
        let ahorro = |ruta: &str| ahorro_carpeta.filter(|_| umbral(ruta) != 0);
        let escribiendo = |ruta: &str| escribiendo_ahora(&raiz, ruta);
        let listas = ritmo.listas(ahora, &umbral, &ahorro, &escribiendo);
        est.apuntar_pendientes(ritmo.pendientes(), 0);
        for grupo in listas.chunks(POR_GRUPO) {
            if cerrando.load(Ordering::SeqCst) || a.leyendo() {
                break;
            }
            // Antes de cada grupo, el espacio: decide si los textos llevan copia.
            if mirar_espacio(&raiz, cola, est) {
                recuperar(&raiz, cola, est);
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
                    let hechas = grupo.len() - en_uso.union(&otra_vez).count().min(grupo.len());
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
                    if ritmo.pendientes() > 0 {
                        est.apuntar_pendientes(ritmo.pendientes(), hechas);
                    }
                    est.grupos.fetch_add(1, Ordering::SeqCst);
                    est.versiones
                        .fetch_add(g.resumen.versiones, Ordering::SeqCst);
                    est.sin_cambios
                        .fetch_add(g.resumen.sin_cambios, Ordering::SeqCst);
                    est.nuevos.fetch_add(g.resumen.nuevos, Ordering::SeqCst);
                    est.borrados.fetch_add(g.resumen.borrados, Ordering::SeqCst);
                    est.apuntar_sin_recuperar(&g.resumen.sin_recuperar);
                    est.sin_copia_por_espacio
                        .fetch_add(g.resumen.sin_espacio, Ordering::SeqCst);
                    est.max_us_transaccion
                        .fetch_max(g.resumen.us_transaccion, Ordering::SeqCst);
                    if g.hay_nuevos {
                        hilos.retain(|h| !h.is_finished());
                        hilos.extend(preparar());
                    }
                }
                Err(e) => {
                    if e != cola::SIN_RAIZ {
                        est.apuntar_error(format!("No se han podido guardar los cambios: {e}"));
                    }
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
        est.apuntar_pendientes(ritmo.pendientes(), 0);
        est.vueltas.fetch_add(1, Ordering::SeqCst);
        // La marca del diario: la tomada hace 30 s vale si ya no queda nada por mirar.
        if ultima_marca.elapsed() >= MARCAR
            && !leer_todo
            && !lectura_arranque
            && esperar_diario.is_none()
        {
            ultima_marca = Instant::now();
            if let Some((diario, usn)) = candidata.take() {
                if ritmo.pendientes() == 0 {
                    guardar_marca(cola, est, diario, usn);
                }
            }
            candidata = marca_ahora(&raiz);
        }
    }
    // Al cerrar, la marca de ahora si no queda nada por mirar.
    #[cfg(windows)]
    let sin_avisos = vig.as_ref().is_none_or(|v| v.tomar_pendientes().is_empty());
    #[cfg(not(windows))]
    let sin_avisos = true;
    if sin_avisos
        && ritmo.pendientes() == 0
        && !leer_todo
        && !lectura_arranque
        && esperar_diario.is_none()
    {
        if let Some((diario, usn)) = marca_ahora(&raiz) {
            guardar_marca(cola, est, diario, usn);
        }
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

/// Mira el espacio libre del disco de la carpeta y se lo dice a la cola. Devuelve `true` si
/// acaba de volver a haber espacio. Si no se puede saber, no cambia nada.
fn mirar_espacio(raiz: &Path, cola: &Cola, est: &Estado) -> bool {
    let Some((libre, total)) = atmosphere_platform::volumen::espacio_libre(raiz) else {
        return false;
    };
    let reserva = atmosphere_core::comprobar::reserva(total);
    est.libre.store(libre, Ordering::SeqCst);
    est.reserva.store(reserva, Ordering::SeqCst);
    let falta = libre < reserva;
    est.sin_espacio.store(falta, Ordering::SeqCst);
    let antes = cola.poner_sin_espacio(falta);
    antes && !falta
}

/// Recupera la copia de lo que se quedó sin ella por falta de espacio (HU-1.40).
fn recuperar(raiz: &Path, cola: &Cola, est: &Estado) {
    match atmosphere_core::cola::sin_espacio::recuperar(cola, raiz) {
        Ok(r) => {
            est.recuperadas.fetch_add(r.recuperadas, Ordering::SeqCst);
        }
        Err(e) => est.apuntar_error(format!(
            "No se ha podido recuperar la copia de lo que cambió sin espacio: {e}"
        )),
    }
}

fn guardar_marca(cola: &Cola, est: &Estado, diario: u64, usn: i64) {
    match cola.ajustar(Ajuste::MarcaUsn { diario, usn }) {
        Ok(()) => {
            est.marcas_usn.fetch_add(1, Ordering::SeqCst);
        }
        Err(e) => est.apuntar_error(format!("No se ha podido guardar la marca del diario: {e}")),
    }
}
