//! «Comprobar carpeta» (set L de la fase 1, HU-1.42; V-07 › General y V-13 › Estado; A-39;
//! `D-86`).
//!
//! La comprobación va en su propio hilo (`atm-coherencia`), con avance y «Cancelar":
//!
//! 1. Espera a que la vigilancia esté al día: le pide una lectura completa y que se mire lo
//!    que encuentre (como mucho [`ESPERA_AL_DIA`]).
//! 2. Recorre la carpeta con sus reglas y llama a [`coherencia::comprobar`]: la lista con el
//!    disco (leyendo cada archivo entero), cada contenido del historial y la lista por
//!    dentro.
//! 3. Si algo no coincide, vuelve a esperar a la vigilancia y a mirarlo (hasta
//!    [`REPASOS`] veces): lo que estaba cambiando mientras se comprobaba no es un fallo.
//! 4. Guarda el resultado en `device.sqlite` (como la comprobación del registro). Las
//!    versiones dañadas salen en su historial y en A-39.
//!
//! «Arreglar» trata las diferencias entre la lista y el disco como cambios hechos fuera de
//! la app (lo que hay en el disco manda): olvida lo que se sabía de esos archivos, le pide a
//! la vigilancia que los mire y vuelve a comprobar. Lo dañado del historial no se arregla
//! (no se borra nada): se dice.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atmosphere_core::coherencia::{self, Avance, Fase, Informe};
use atmosphere_core::cola::{Cola, ElementoDisco};
use atmosphere_core::espacio::{ahora_ms, Lector};
use atmosphere_core::reglas::{self, Politica};
use atmosphere_platform::carpetas;
use serde::{Deserialize, Serialize};

use super::espacios::{hex, Abierto};
use super::{texto, Nucleo, Resultado};

/// Guarda el resultado de una carpeta (su id y el JSON) en `device.sqlite`.
type Guardar = Arc<dyn Fn(&[u8; 16], &str) + Send + Sync>;

/// Lo más que se espera a que la vigilancia esté al día.
pub const ESPERA_AL_DIA: Duration = Duration::from_secs(120);
/// Cuántas veces se vuelve a mirar lo que no coincide.
pub const REPASOS: usize = 3;
/// Cuántas diferencias y versiones dañadas se guardan con su detalle.
pub const DETALLE_MAX: usize = 2_000;

/// Lo que se ve de la comprobación de una carpeta mientras va.
#[derive(Debug, Default)]
pub struct Estado {
    /// En curso.
    pub en_curso: AtomicBool,
    /// Que pare.
    pub cancelar: AtomicBool,
    /// 0 esperando a la vigilancia, 1 disco, 2 historial, 3 lista, 4 repasando.
    pub fase: AtomicU64,
    /// Bytes leídos.
    pub leidos: AtomicU64,
    /// Bytes por leer.
    pub total: AtomicU64,
    /// Comprobaciones terminadas en esta sesión (para esperar a una en las pruebas).
    pub hechas: AtomicU64,
    /// Error de la última, si falló.
    pub error: Mutex<Option<String>>,
}

/// Una diferencia, como se guarda y se muestra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiferenciaVista {
    /// Ruta relativa.
    pub ruta: String,
    /// `falta_en_disco`, `no_en_lista`, `tipo`, `contenido` o `ausente`.
    pub tipo: String,
    /// En palabras.
    pub texto: String,
    /// La entrada, si la hay.
    pub id: Option<String>,
}

/// Una versión dañada, como se guarda y se muestra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DanadaVista {
    /// El archivo.
    pub id: String,
    /// Su ruta.
    pub ruta: String,
    /// Id de la versión.
    pub version_id: i64,
    /// Número (v3).
    pub numero: i64,
    /// Qué falló.
    pub motivo: String,
}

/// El resultado de una comprobación, como se guarda y se muestra.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultadoCoherencia {
    /// Todo coincide.
    pub correcta: bool,
    /// Cuándo terminó (ms).
    pub comprobada_ms: i64,
    /// Lo que tardó (ms).
    pub ms: u64,
    /// Archivos comparados con el disco.
    pub archivos: u64,
    /// Carpetas.
    pub carpetas: u64,
    /// Versiones con contenido comprobadas.
    pub versiones: u64,
    /// Contenidos reconstruidos.
    pub contenidos: u64,
    /// Bytes leídos.
    pub bytes: u64,
    /// Diferencias entre la lista y el disco (las primeras [`DETALLE_MAX`]).
    pub diferencias: Vec<DiferenciaVista>,
    /// Cuántas en total.
    pub total_diferencias: u64,
    /// Versiones dañadas (las primeras [`DETALLE_MAX`]).
    pub danadas: Vec<DanadaVista>,
    /// Versiones dañadas en total.
    pub versiones_afectadas: u64,
    /// Archivos con alguna versión dañada.
    pub archivos_afectados: u64,
    /// Problemas de la lista por dentro.
    pub lista: Vec<String>,
    /// Archivos que no se pudieron leer (en uso), con el motivo.
    pub sin_leer: Vec<(String, String)>,
    /// Archivos aún sin preparar.
    pub sin_preparar: u64,
    /// Operaciones esperando (restauraciones pendientes).
    pub en_espera: u64,
    /// Se canceló.
    pub cancelada: bool,
    /// Veces que se volvió a mirar lo que no coincidía.
    pub repasos: u64,
}

/// Para la ventana (en `InfoEspacio`).
#[derive(Debug, Clone, Serialize)]
pub struct InfoCoherencia {
    /// En curso.
    pub en_curso: bool,
    /// `esperando`, `disco`, `historial`, `lista` o `repasando`.
    pub fase: &'static str,
    /// Bytes leídos.
    pub leidos: u64,
    /// Bytes por leer.
    pub total: u64,
    /// Comprobaciones terminadas en esta sesión.
    pub hechas: u64,
    /// La última (de esta sesión o de antes).
    pub ultima: Option<ResultadoCoherencia>,
    /// Error de la última, si falló.
    pub error: Option<String>,
}

impl Estado {
    pub(super) fn info(&self, ultima: Option<ResultadoCoherencia>) -> InfoCoherencia {
        InfoCoherencia {
            en_curso: self.en_curso.load(Ordering::SeqCst),
            fase: match self.fase.load(Ordering::SeqCst) {
                1 => "disco",
                2 => "historial",
                3 => "lista",
                4 => "repasando",
                _ => "esperando",
            },
            leidos: self.leidos.load(Ordering::SeqCst),
            total: self.total.load(Ordering::SeqCst),
            hechas: self.hechas.load(Ordering::SeqCst),
            ultima,
            error: self.error.lock().ok().and_then(|e| e.clone()),
        }
    }
}

impl ResultadoCoherencia {
    fn de(inf: &Informe, comprobada_ms: i64, ms: u64, repasos: u64) -> Self {
        let (versiones_afectadas, archivos_afectados) = inf.afectados();
        ResultadoCoherencia {
            correcta: inf.correcta(),
            comprobada_ms,
            ms,
            archivos: inf.archivos,
            carpetas: inf.carpetas,
            versiones: inf.versiones,
            contenidos: inf.contenidos,
            bytes: inf.bytes,
            diferencias: inf
                .diferencias
                .iter()
                .take(DETALLE_MAX)
                .map(|d| DiferenciaVista {
                    ruta: d.ruta.clone(),
                    tipo: d.tipo.nombre().into(),
                    texto: d.tipo.texto().into(),
                    id: d.file_id.as_ref().map(hex),
                })
                .collect(),
            total_diferencias: inf.diferencias.len() as u64,
            danadas: inf
                .danadas
                .iter()
                .take(DETALLE_MAX)
                .map(|d| DanadaVista {
                    id: hex(&d.file_id),
                    ruta: d.ruta.clone(),
                    version_id: d.version_id,
                    numero: d.numero,
                    motivo: d.motivo.clone(),
                })
                .collect(),
            versiones_afectadas,
            archivos_afectados,
            lista: inf.lista.clone(),
            sin_leer: inf.sin_leer.iter().take(DETALLE_MAX).cloned().collect(),
            sin_preparar: inf.sin_preparar,
            en_espera: inf.en_espera,
            cancelada: inf.cancelada,
            repasos,
        }
    }

    /// El motivo, si la versión `version_id` está dañada.
    pub fn danada(&self, version_id: i64) -> Option<&str> {
        self.danadas
            .iter()
            .find(|d| d.version_id == version_id)
            .map(|d| d.motivo.as_str())
    }
}

/// Espera a que la vigilancia haya hecho una lectura completa pedida ahora y mirado todo lo
/// que encontró (y a que se prepare lo que falte). `false` si se canceló o se cierra la app.
fn esperar_al_dia(a: &Abierto, interna: &Path, parar: &dyn Fn() -> bool) -> bool {
    let est = a.vigilancia();
    let t0 = Instant::now();
    let lecturas = est.lecturas_completas.load(Ordering::SeqCst);
    est.leer_ya.store(true, Ordering::SeqCst);
    let mut desde_vuelta: Option<u64> = None;
    while t0.elapsed() < ESPERA_AL_DIA {
        if parar() {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
        if !est.activa.load(Ordering::SeqCst) {
            // Sin vigilancia (no se pudo armar o la carpeta no está): no hay a quién esperar.
            return true;
        }
        if a.leyendo() || est.lecturas_completas.load(Ordering::SeqCst) <= lecturas {
            continue;
        }
        let vuelta = est.vueltas.load(Ordering::SeqCst);
        let inicio = *desde_vuelta.get_or_insert(vuelta);
        let sin_pendientes = est.pendientes.load(Ordering::SeqCst) == 0;
        let preparado = Lector::abrir(interna)
            .and_then(|l| l.por_indexar())
            .is_ok_and(|(n, _)| n == 0);
        if vuelta > inicio + 1 && sin_pendientes && preparado {
            return true;
        }
    }
    true
}

/// El recorrido de la carpeta con sus reglas (como la lectura completa).
fn recorrer(raiz: &Path, interna: &Path) -> Resultado<Vec<ElementoDisco>> {
    let reglas = Lector::abrir(interna)
        .map_err(texto)?
        .reglas()
        .map_err(texto)?;
    let ignorar =
        |ruta: &str, carpeta: bool| reglas::politica(&reglas, ruta, carpeta).0 == Politica::Excluir;
    let mut todo = Vec::new();
    carpetas::recorrer_con(raiz, "", 5_000, &ignorar, &mut |l| {
        todo.extend(l);
        true
    })
    .map_err(|e| format!("No se puede leer la carpeta: {e}"))?;
    Ok(todo)
}

/// Una comprobación entera de una carpeta (lo que hace el hilo).
fn comprobar_una(a: &Abierto, cerrando: &AtomicBool) -> Resultado<ResultadoCoherencia> {
    let est = a.coherencia();
    let interna = a
        .interna()
        .ok_or_else(|| "La carpeta compartida no está disponible.".to_string())?
        .to_path_buf();
    let raiz = a.raiz().to_path_buf();
    let parar = || est.cancelar.load(Ordering::SeqCst) || cerrando.load(Ordering::SeqCst);
    let t0 = Instant::now();
    est.fase.store(0, Ordering::SeqCst);
    est.leidos.store(0, Ordering::SeqCst);
    est.total.store(0, Ordering::SeqCst);
    let al_dia = esperar_al_dia(a, &interna, &parar);
    let mut inf = if al_dia {
        let elementos = recorrer(&raiz, &interna)?;
        let mut avance = |x: Avance| {
            est.fase.store(
                match x.fase {
                    Fase::Disco => 1,
                    Fase::Historial => 2,
                    Fase::Lista => 3,
                },
                Ordering::SeqCst,
            );
            est.leidos.store(x.leidos, Ordering::SeqCst);
            est.total.store(x.total, Ordering::SeqCst);
            !parar()
        };
        coherencia::comprobar(&interna, &raiz, &elementos, &mut avance).map_err(texto)?
    } else {
        Informe {
            cancelada: true,
            ..Informe::default()
        }
    };
    let mut repasos = 0u64;
    while !inf.cancelada && !inf.correcta() && (repasos as usize) < REPASOS {
        est.fase.store(4, Ordering::SeqCst);
        if !esperar_al_dia(a, &interna, &parar) {
            inf.cancelada = true;
            break;
        }
        repasos += 1;
        let elementos = recorrer(&raiz, &interna)?;
        let nuevo = coherencia::volver_a_mirar(&interna, &raiz, &elementos, &inf).map_err(texto)?;
        let igual = nuevo == inf;
        inf = nuevo;
        if igual {
            break;
        }
    }
    let ms = u64::try_from(t0.elapsed().as_millis()).unwrap_or(u64::MAX);
    Ok(ResultadoCoherencia::de(&inf, ahora_ms(), ms, repasos))
}

impl Abierto {
    /// Lanza la comprobación en su hilo (si no hay otra en curso). `antes`: lo que hay que
    /// hacer al empezar, dentro del hilo («Arreglar»).
    fn lanzar_coherencia(
        self: &Arc<Self>,
        nucleo_guardar: Guardar,
        cerrando: Arc<AtomicBool>,
        antes: Option<Box<dyn FnOnce() + Send>>,
    ) -> Resultado<std::thread::JoinHandle<()>> {
        let est = self.coherencia();
        if est.en_curso.swap(true, Ordering::SeqCst) {
            return Err("Ya se está comprobando esta carpeta.".into());
        }
        est.cancelar.store(false, Ordering::SeqCst);
        let a = self.clone();
        std::thread::Builder::new()
            .name("atm-coherencia".into())
            .spawn(move || {
                if let Some(f) = antes {
                    f();
                }
                let est = a.coherencia();
                match comprobar_una(&a, &cerrando) {
                    Ok(r) => {
                        if let Ok(json) = serde_json::to_string(&r) {
                            nucleo_guardar(&a.space_id(), &json);
                        }
                        if let Ok(mut e) = est.error.lock() {
                            *e = None;
                        }
                    }
                    Err(e) => {
                        if let Ok(mut x) = est.error.lock() {
                            *x = Some(e);
                        }
                    }
                }
                est.hechas.fetch_add(1, Ordering::SeqCst);
                est.en_curso.store(false, Ordering::SeqCst);
            })
            .map_err(texto)
    }
}

impl Nucleo {
    fn guardar_coherencia(&self) -> Guardar {
        let (carpeta, guardadas) = (self.carpeta.clone(), self.comprobaciones.clone());
        Arc::new(move |id: &[u8; 16], json: &str| {
            // Una conexión propia: el hilo no comparte la del núcleo.
            if let Ok(e) = atmosphere_core::equipo::Equipo::abrir(&carpeta) {
                let _ = e.guardar_comprobacion_coherencia(id, json);
            }
            if let Ok(mut x) = guardadas.lock() {
                x.insert(("carpeta", *id), Some(json.to_string()));
            }
        })
    }

    /// «Comprobar carpeta» (V-07 › General) o «Comprobar todas» (V-13 › Estado): lanza la
    /// comprobación de una carpeta (`Some`) o de todas (`None`), cada una en su hilo. Vuelve
    /// enseguida; el avance y el resultado llegan con [`Nucleo::espacios`].
    ///
    /// # Errors
    ///
    /// Si la carpeta no está disponible o ya se está comprobando.
    pub fn comprobar_coherencia(&self, espacio_id: Option<&str>) -> Resultado<()> {
        let abiertas: Vec<Arc<Abierto>> = match espacio_id {
            Some(id) => vec![self.abierto(id)?],
            None => self
                .abiertos()
                .into_iter()
                .filter(|a| a.interna().is_some())
                .collect(),
        };
        for a in abiertas {
            if a.interna().is_none() {
                return Err("La carpeta compartida no está disponible.".into());
            }
            let h = a.lanzar_coherencia(self.guardar_coherencia(), a.parar().clone(), None);
            match h {
                Ok(h) => a.apuntar_hilo(h),
                Err(e) if espacio_id.is_some() => return Err(e),
                Err(_) => {}
            }
        }
        Ok(())
    }

    /// «Cancelar» la comprobación en curso.
    ///
    /// # Errors
    ///
    /// Si no existe la carpeta.
    pub fn cancelar_coherencia(&self, espacio_id: &str) -> Resultado<()> {
        self.abierto(espacio_id)?
            .coherencia()
            .cancelar
            .store(true, Ordering::SeqCst);
        Ok(())
    }

    /// La última comprobación guardada de una carpeta.
    pub(super) fn ultima_coherencia(&self, space_id: &[u8; 16]) -> Option<ResultadoCoherencia> {
        self.comprobacion("carpeta", space_id, |e| {
            e.comprobacion_coherencia(space_id).map_err(texto)
        })
        .and_then(|j| serde_json::from_str(&j).ok())
    }

    /// La comprobación de una carpeta: si va, cómo va, y la última.
    ///
    /// # Errors
    ///
    /// Si no existe la carpeta.
    pub fn coherencia(&self, espacio_id: &str) -> Resultado<InfoCoherencia> {
        let a = self.abierto(espacio_id)?;
        Ok(a.coherencia().info(self.ultima_coherencia(&a.space_id())))
    }

    /// «Arreglar»: lo que hay en el disco manda. Olvida lo que se sabía de los archivos con
    /// diferencias, le pide a la vigilancia que mire esas rutas y vuelve a comprobar.
    /// Devuelve cuántas rutas se van a mirar.
    ///
    /// # Errors
    ///
    /// Si no hay una comprobación con diferencias, o la cola no responde.
    pub fn arreglar_coherencia(&self, espacio_id: &str) -> Resultado<u64> {
        let a = self.abierto(espacio_id)?;
        let ultima = self
            .ultima_coherencia(&a.space_id())
            .ok_or("Primero hay que comprobar la carpeta.")?;
        if ultima.diferencias.is_empty() {
            return Err("No hay diferencias entre la lista y el disco que arreglar.".into());
        }
        let cola: Arc<Cola> = a.cola(self.id_del_equipo()?)?;
        let olvidar: Vec<[u8; 16]> = ultima
            .diferencias
            .iter()
            .filter(|d| d.tipo == "contenido" || d.tipo == "ausente")
            .filter_map(|d| {
                d.id.as_deref()
                    .and_then(atmosphere_core::espacio::id_de_hex)
            })
            .collect();
        let rutas: Vec<String> = ultima.diferencias.iter().map(|d| d.ruta.clone()).collect();
        let n = rutas.len() as u64;
        let a2 = a.clone();
        let antes: Box<dyn FnOnce() + Send> = Box::new(move || {
            let _ = cola.olvidar_disco(olvidar);
            if let Ok(mut m) = a2.vigilancia().mirar_ya.lock() {
                m.extend(rutas);
            }
        });
        let h = a.lanzar_coherencia(self.guardar_coherencia(), a.parar().clone(), Some(antes))?;
        a.apuntar_hilo(h);
        Ok(n)
    }

    /// A-39: las carpetas con versiones dañadas (nombre, id, carpeta interna de su disco,
    /// versiones, archivos).
    pub(super) fn historial_danado(&self) -> Vec<(String, String, String, u64, u64)> {
        self.abiertos()
            .iter()
            .filter_map(|a| {
                let r = self.ultima_coherencia(&a.space_id())?;
                (r.versiones_afectadas > 0).then(|| {
                    let interna = a
                        .interna()
                        .and_then(Path::parent)
                        .map(|p| p.display().to_string())
                        .unwrap_or_default();
                    (
                        a.nombre().to_string(),
                        hex(&a.space_id()),
                        interna,
                        r.versiones_afectadas,
                        r.archivos_afectados,
                    )
                })
            })
            .collect()
    }
}
