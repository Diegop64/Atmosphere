//! Puntos de control del registro de cada carpeta compartida y «Comprobar el registro»
//! (PROTOCOLO 5.3; ARQ 9.5; set I de la fase 1, HU-1.37, `D-83`).
//!
//! Un hilo (`atm-puntos`) mira cada 250 ms lo que hay sin cubrir en el registro de cada
//! carpeta y, cuando toca ([`puntos::toca`]: carpeta sin puntos, 1 000 entradas, 60 s), toma
//! la foto, la **firma con la identidad** (el chip; fuera del escritor, que no espera) y se
//! la da a la cola para guardarla. El último punto se apunta también en `device.sqlite`
//! (el testigo). Al cerrar la app, cuando ya han parado la vigilancia y las lecturas, hace
//! una última pasada que cubre todo.
//!
//! [`Nucleo::comprobar_registro`] recorre el registro entero ([`puntos::verificar`]) y deja
//! el resultado en `device.sqlite`, para mostrarlo en Actividad (V-05-E07) y en Ajustes y
//! estado (V-13-E05).

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use atmosphere_core::cola::Cola;
use atmosphere_core::equipo::Equipo;
use atmosphere_core::espacio::{ahora_ms, Lector};
use atmosphere_core::identidad::{self, FirmanteIdentidad};
use atmosphere_core::puntos::{self, PuntoFirmado, SinCubrir, Testigo, Verificacion};
use atmosphere_platform::claves::identidad::IdentidadDelEquipo;
use serde::{Deserialize, Serialize};

use super::espacios::{hex, Abierto};
use super::{texto, Nucleo, Resultado};

/// Cada cuánto se mira lo que hay sin cubrir.
const TICK: Duration = Duration::from_millis(250);
/// Tras un error en una carpeta, lo que se espera antes de volver a intentarlo.
const TRAS_ERROR: Duration = Duration::from_secs(10);
/// Si la comprobación dura más que esto, se ve como tarea (V-05-E06).
pub const COMPROBAR_COMO_TAREA: Duration = Duration::from_secs(2);

/// Lo compartido con el hilo de los puntos.
pub(super) type Identidad = Arc<Mutex<Option<Arc<IdentidadDelEquipo>>>>;
/// La lista de carpetas abiertas, compartida con el hilo.
pub(super) type Lista = Arc<Mutex<Vec<Arc<Abierto>>>>;

/// Lo que se ve de los puntos y las comprobaciones de una carpeta.
#[derive(Debug, Default)]
pub struct Estado {
    /// Puntos creados en esta sesión.
    pub creados: AtomicU64,
    /// Última entrada cubierta por un punto en esta sesión.
    pub cubierta: AtomicU64,
    /// Hay una comprobación en curso, y desde cuándo (ms).
    pub comprobando_desde: AtomicU64,
    /// Último error al crear un punto.
    pub error: Mutex<Option<String>>,
    /// Uno a la vez: el hilo, o la última firma al dejar de compartirla (HU-1.11).
    turno: Mutex<()>,
}

/// Resultado de una comprobación del registro, como se guarda y se muestra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Comprobacion {
    /// Todo cuadra.
    pub correcta: bool,
    /// Entradas comprobadas.
    pub entradas: u64,
    /// Puntos de control comprobados.
    pub puntos: u64,
    /// Entradas recientes aún sin punto.
    pub sin_cubrir: u64,
    /// Fecha de la última entrada (ms).
    pub ultima_ms: Option<i64>,
    /// Si no cuadra: primera y última entrada que pueden estar alteradas.
    pub desde: Option<i64>,
    /// Ídem.
    pub hasta: Option<i64>,
    /// Fecha de `desde`.
    pub fecha_ms: Option<i64>,
    /// Qué se encontró.
    pub motivo: Option<String>,
    /// Cuándo se comprobó (ms).
    pub comprobada_ms: i64,
    /// Lo que tardó (ms).
    pub ms: u64,
}

/// Para la ventana (`InfoEspacio.registro`).
#[derive(Debug, Clone, Serialize)]
pub struct InfoRegistro {
    /// Puntos creados en esta sesión.
    pub puntos_creados: u64,
    /// Última entrada cubierta en esta sesión.
    pub cubierta: u64,
    /// Una comprobación en curso desde hace más de [`COMPROBAR_COMO_TAREA`]: es una tarea.
    pub comprobando: bool,
    /// La última comprobación (de esta sesión o de antes).
    pub ultima: Option<Comprobacion>,
    /// Error al crear puntos.
    pub error: Option<String>,
}

impl Estado {
    pub(super) fn info(&self, ultima: Option<Comprobacion>) -> InfoRegistro {
        let desde = self.comprobando_desde.load(Ordering::SeqCst);
        let ahora = u64::try_from(ahora_ms()).unwrap_or(0);
        InfoRegistro {
            puntos_creados: self.creados.load(Ordering::SeqCst),
            cubierta: self.cubierta.load(Ordering::SeqCst),
            comprobando: desde != 0
                && ahora.saturating_sub(desde) >= COMPROBAR_COMO_TAREA.as_millis() as u64,
            ultima,
            error: self.error.lock().ok().and_then(|e| e.clone()),
        }
    }

    fn apuntar_error(&self, e: Option<String>) {
        if let Ok(mut x) = self.error.lock() {
            *x = e;
        }
    }
}

/// El hilo de los puntos.
#[derive(Debug)]
pub(super) struct Hilo {
    fin: Arc<AtomicBool>,
    hilo: JoinHandle<()>,
}

impl Hilo {
    /// Pide la última pasada (todo lo que quede sin cubrir) y espera a que termine. Se llama
    /// con la vigilancia y las lecturas ya paradas.
    pub(super) fn terminar(self) {
        self.fin.store(true, Ordering::SeqCst);
        let _ = self.hilo.join();
    }
}

/// Arranca el hilo. `cerrando` es la señal de la app: con ella deja de hacer pasadas
/// normales y espera a [`Hilo::terminar`].
pub(super) fn empezar(
    lista: Lista,
    identidad: Identidad,
    carpeta: PathBuf,
    cerrando: Arc<AtomicBool>,
    vueltas: Arc<AtomicU64>,
) -> std::io::Result<Hilo> {
    let fin = Arc::new(AtomicBool::new(false));
    let fin2 = fin.clone();
    let hilo = std::thread::Builder::new()
        .name("atm-puntos".into())
        .spawn(move || {
            let equipo = Equipo::abrir(&carpeta).ok();
            let mut lectores: HashMap<[u8; 16], Lector> = HashMap::new();
            let mut esperar: HashMap<[u8; 16], Instant> = HashMap::new();
            while !fin2.load(Ordering::SeqCst) {
                std::thread::sleep(TICK);
                if cerrando.load(Ordering::SeqCst) {
                    continue;
                }
                pasada(
                    &lista,
                    &identidad,
                    equipo.as_ref(),
                    &mut lectores,
                    &mut esperar,
                    false,
                );
                vueltas.fetch_add(1, Ordering::SeqCst);
            }
            esperar.clear();
            pasada(
                &lista,
                &identidad,
                equipo.as_ref(),
                &mut lectores,
                &mut esperar,
                true,
            );
        })?;
    Ok(Hilo { fin, hilo })
}

/// Firma lo que quede sin cubrir de esas carpetas (la que se deja de compartir, HU-1.11).
pub(super) fn ultima_pasada(lista: &Lista, identidad: &Identidad, carpeta: &std::path::Path) {
    let equipo = Equipo::abrir(carpeta).ok();
    pasada(
        lista,
        identidad,
        equipo.as_ref(),
        &mut HashMap::new(),
        &mut HashMap::new(),
        true,
    );
}

fn pasada(
    lista: &Lista,
    identidad: &Identidad,
    equipo: Option<&Equipo>,
    lectores: &mut HashMap<[u8; 16], Lector>,
    esperar: &mut HashMap<[u8; 16], Instant>,
    cierre: bool,
) {
    let Some(firmante) = identidad.lock().ok().and_then(|i| i.clone()) else {
        return;
    };
    let abiertas: Vec<Arc<Abierto>> = lista.lock().map(|l| l.clone()).unwrap_or_default();
    let ahora = Instant::now();
    // De las que se dejaron de compartir no se queda nada abierto (HU-1.11).
    // Tampoco de las que no están disponibles: su disco se tiene que poder quitar (HU-1.41).
    lectores.retain(|id, _| {
        abiertas
            .iter()
            .any(|a| a.space_id() == *id && a.interna().is_some())
    });
    for a in abiertas {
        let Some(interna) = a.interna() else {
            continue;
        };
        let Ok(_turno) = a.puntos().turno.lock() else {
            continue;
        };
        if a.parada() && !cierre {
            continue;
        }
        if esperar.get(&a.space_id()).is_some_and(|t| ahora < *t) {
            continue;
        }
        let l = match lectores.entry(a.space_id()) {
            std::collections::hash_map::Entry::Occupied(o) => o.into_mut(),
            std::collections::hash_map::Entry::Vacant(v) => match Lector::abrir(interna) {
                Ok(l) => v.insert(l),
                Err(_) => continue,
            },
        };
        let s = match l.sin_cubrir() {
            Ok(Some(s)) => s,
            Ok(None) => continue,
            Err(e) => {
                a.puntos().apuntar_error(Some(e.to_string()));
                esperar.insert(a.space_id(), ahora + TRAS_ERROR);
                continue;
            }
        };
        if !puntos::toca(&s, ahora_ms(), cierre) {
            continue;
        }
        // Nunca se firma encima de un registro que no sigue al que firmó este equipo.
        if let Some(w) = equipo.and_then(|e| e.testigo_registro(&a.space_id()).ok().flatten()) {
            match puntos::sigue_el_testigo(l.conexion(), &w) {
                Ok(Ok(())) => {}
                Ok(Err(m)) => {
                    a.puntos().apuntar_error(Some(format!(
                        "No se firma el registro: {m}. Compruébalo en Actividad."
                    )));
                    esperar.insert(a.space_id(), ahora + TRAS_ERROR);
                    continue;
                }
                Err(e) => {
                    a.puntos().apuntar_error(Some(e.to_string()));
                    esperar.insert(a.space_id(), ahora + TRAS_ERROR);
                    continue;
                }
            }
        }
        match hacer(&a, l, s, firmante.as_ref(), equipo) {
            Ok(()) => a.puntos().apuntar_error(None),
            Err(e) => {
                a.puntos()
                    .apuntar_error(Some(format!("No se ha podido firmar el registro: {e}")));
                esperar.insert(a.space_id(), ahora + TRAS_ERROR);
            }
        }
    }
}

/// Firma y guarda el punto de `s`, y apunta el testigo.
fn hacer(
    a: &Abierto,
    l: &Lector,
    s: SinCubrir,
    firmante: &dyn FirmanteIdentidad,
    equipo: Option<&Equipo>,
) -> Result<(), String> {
    let id = identidad::id_de_publica(&firmante.publica());
    let mut p = s.punto;
    if p.anfitrion != id {
        return Err("la carpeta es de otro equipo".into());
    }
    p.creado = ahora_ms();
    let cola: Arc<Cola> = a.cola(id)?;
    let signed_bytes = p.signed_bytes();
    let firma =
        atmosphere_core::esperas::medir("firmar con el chip", || firmante.firmar(&signed_bytes))
            .map_err(texto)?;
    let (log_id, log_head) = (p.log_id, p.log_head);
    cola.guardar_punto(PuntoFirmado {
        punto: p,
        signed_bytes,
        firma,
    })?;
    let cuantos: i64 = l
        .conexion()
        .query_row("SELECT count(*) FROM checkpoints", [], |r| r.get(0))
        .map_err(texto)?;
    let testigo = Testigo {
        log_id,
        log_head,
        puntos: u64::try_from(cuantos).unwrap_or(0),
    };
    a.puntos().creados.fetch_add(1, Ordering::SeqCst);
    a.puntos().cubierta.store(testigo.log_id, Ordering::SeqCst);
    if let Some(e) = equipo {
        e.guardar_testigo_registro(&a.space_id(), &testigo)
            .map_err(texto)?;
    }
    Ok(())
}

impl Comprobacion {
    fn de(v: &Verificacion, comprobada_ms: i64, ms: u64) -> Self {
        match v {
            Verificacion::Correcta {
                entradas,
                puntos,
                ultima_ms,
                sin_cubrir,
            } => Self {
                correcta: true,
                entradas: *entradas,
                puntos: *puntos,
                sin_cubrir: *sin_cubrir,
                ultima_ms: *ultima_ms,
                desde: None,
                hasta: None,
                fecha_ms: None,
                motivo: None,
                comprobada_ms,
                ms,
            },
            Verificacion::Alterada {
                desde,
                hasta,
                fecha_ms,
                motivo,
            } => Self {
                correcta: false,
                entradas: 0,
                puntos: 0,
                sin_cubrir: 0,
                ultima_ms: None,
                desde: Some(*desde),
                hasta: Some(*hasta),
                fecha_ms: *fecha_ms,
                motivo: Some(motivo.clone()),
                comprobada_ms,
                ms,
            },
        }
    }
}

/// Lo que devuelve «Comprobar el registro» por cada carpeta.
#[derive(Debug, Clone, Serialize)]
pub struct ComprobacionVista {
    /// Carpeta (hexadecimal).
    pub id: String,
    /// Su nombre.
    pub nombre: String,
    /// El resultado.
    pub resultado: Comprobacion,
}

impl Nucleo {
    /// V-05-E06 y V-13-E05: comprueba el registro de una carpeta (`Some`) o de todas
    /// (`None`), de una pasada cada una. Guarda el resultado en `device.sqlite`.
    pub fn comprobar_registro(
        &self,
        espacio_id: Option<&str>,
    ) -> Resultado<Vec<ComprobacionVista>> {
        let firmante = self
            .identidad_compartida()
            .lock()
            .map_err(texto)?
            .clone()
            .ok_or_else(|| "Primero hay que crear la identidad de este equipo.".to_string())?;
        let publica = firmante.publica();
        let abiertas: Vec<Arc<Abierto>> = match espacio_id {
            Some(id) => vec![self.abierto(id)?],
            None => self.abiertos(),
        };
        let mut out = Vec::new();
        for a in abiertas {
            let Some(interna) = a.interna() else {
                continue;
            };
            let testigo = self.con_equipo(|e| e.testigo_registro(&a.space_id()).map_err(texto))?;
            let t0 = Instant::now();
            a.puntos().comprobando_desde.store(
                u64::try_from(ahora_ms()).unwrap_or(1).max(1),
                Ordering::SeqCst,
            );
            let r = Lector::abrir(interna)
                .map_err(texto)
                .and_then(|l| l.verificar_registro(&publica, testigo).map_err(texto));
            a.puntos().comprobando_desde.store(0, Ordering::SeqCst);
            let v = r?;
            let c = Comprobacion::de(
                &v,
                ahora_ms(),
                u64::try_from(t0.elapsed().as_millis()).unwrap_or(u64::MAX),
            );
            let json = serde_json::to_string(&c).map_err(texto)?;
            self.con_equipo(|e| {
                e.guardar_comprobacion_registro(&a.space_id(), &json)
                    .map_err(texto)
            })?;
            if let Ok(mut x) = self.comprobaciones.lock() {
                x.insert(("registro", a.space_id()), Some(json));
            }
            out.push(ComprobacionVista {
                id: hex(&a.space_id()),
                nombre: a.nombre().to_string(),
                resultado: c,
            });
        }
        Ok(out)
    }

    /// La última comprobación guardada de una carpeta.
    pub(super) fn ultima_comprobacion(&self, space_id: &[u8; 16]) -> Option<Comprobacion> {
        self.comprobacion("registro", space_id, |e| {
            e.comprobacion_registro(space_id).map_err(texto)
        })
        .and_then(|j| serde_json::from_str(&j).ok())
    }
}
