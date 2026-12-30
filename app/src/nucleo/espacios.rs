//! Carpetas compartidas (set B de la fase 1: HU-1.04 crear, HU-1.05 explorar).
//!
//! Camino de crear (V-06): [`Nucleo::comprobar_carpeta`] (o el selector de Windows, que
//! acaba en él) guarda la carpeta elegida **aquí**, no en la ventana; la ventana solo ve su
//! ruta como texto (ARQ 9.8). [`Nucleo::crear_carpeta_compartida`] vuelve a comprobarla, crea
//! la carpeta interna y `space.sqlite`, la registra en `device.sqlite` y lanza el alta
//! inicial en segundo plano: un hilo recorre el disco (`platform::carpetas`) y entrega lotes a
//! la cola de escritura (`core::cola`), que los guarda como **una sola revisión**.
//!
//! Mientras se lee, la carpeta ya se puede explorar: cada lote entra en su transacción
//! (ESC-09). Si la app se cierra a mitad, al abrirla el alta continúa donde iba, sin
//! duplicados.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use atmosphere_core::cola::{Cola, Lote};
use atmosphere_core::comprobar::{self, Candidata, Contexto};
use atmosphere_core::equipo::EspacioRegistrado;
use atmosphere_core::espacio::{self, Lector, NuevoEspacio, Orden};
use atmosphere_core::indexar;
use atmosphere_core::proteccion::{self, Proteccion};
use atmosphere_core::reglas;
use atmosphere_platform::carpetas::{self, Recorrido, Volumen};
use serde::Serialize;

use super::discos::{AjusteFreno, Falta};
use super::{texto, Nucleo, Resultado};

/// Elementos por lote del alta inicial: pocos lotes grandes, porque cada lote es una
/// transacción y el disco del PC hace las confirmaciones lentas (TT-0.11).
pub const POR_LOTE: usize = 5_000;
/// Máximo de filas por página de la lista.
pub const MAX_PAGINA: u64 = 1_000;

// ── Lo que recibe la ventana ────────────────────────────────────────────────────────────

/// La carpeta elegida y sus comprobaciones (V-06-E01, E02; A-18).
#[derive(Debug, Clone, Serialize)]
pub struct Candidatura {
    /// Ruta, solo para mostrarla.
    pub ruta: String,
    /// Nombre propuesto: el de la carpeta (V-06-E11).
    pub nombre_propuesto: String,
    /// Disco (`F:`).
    pub disco: String,
    /// Sistema de archivos.
    pub sistema_archivos: String,
    /// Bytes libres en el disco, si se sabe.
    pub libre: Option<u64>,
    /// Motivos por los que no se puede compartir (A-18); vacío si se puede.
    pub motivos: Vec<String>,
    /// Si se puede compartir.
    pub se_puede: bool,
    /// Ya se compartió antes y se dejó de compartir: se puede reanudar con su historial
    /// (HU-1.11).
    pub reanudar: Option<super::ReanudarVista>,
}

/// Una carpeta compartida, para la barra lateral (V-01-E02).
#[derive(Debug, Clone, Serialize)]
pub struct InfoEspacio {
    /// Identificador (hexadecimal).
    pub id: String,
    /// Nombre visible.
    pub nombre: String,
    /// Ruta, solo para mostrarla.
    pub ruta: String,
    /// El freno de seguridad (HU-1.39).
    pub freno: super::InfoFreno,
    /// Por qué no está disponible y qué se puede hacer (EE-08, A-17).
    pub falta: Option<super::FaltaVista>,
    /// `leyendo`, `preparando`, `en_pausa`, `listo`, `error` o `no_disponible`.
    pub estado: &'static str,
    /// Elementos leídos del disco en esta lectura.
    pub leidos: u64,
    /// Archivos en el catálogo.
    pub archivos: u64,
    /// Carpetas en el catálogo (sin la raíz).
    pub carpetas: u64,
    /// Bytes.
    pub bytes: u64,
    /// Qué no se leyó y por qué (enlaces, archivos solo en la nube, temporales, carpetas
    /// sin permiso), en palabras.
    pub omitidos: Vec<String>,
    /// El error, si lo hay.
    pub error: Option<String>,
    /// Milisegundos que tardó la última lectura, si terminó.
    pub duracion_ms: Option<u64>,
    /// La preparación del historial (fase B), si está en curso o terminó en esta sesión.
    pub preparar: Option<InfoPreparar>,
    /// Archivos que siguen sin historial preparado (en `indexando`).
    pub por_preparar: u64,
    /// Lo que ocupa (`D-70`).
    pub ocupacion: InfoOcupacion,
    /// El antivirus de Windows que se lanzó al crearla (V-06-E10), si fue en esta sesión.
    pub antivirus: Option<super::analisis::AntivirusVista>,
    /// Los cambios en el disco (set E).
    pub vigilancia: super::vigilancia::InfoVigilancia,
    /// Restauraciones esperando a que otro programa suelte el archivo (set G, A-13).
    pub restauraciones: Vec<super::restaurar::PendienteVista>,
    /// Restauraciones pendientes que se han completado solas en esta sesión.
    pub restauradas: u64,
    /// Archivos grandes de los que aún no se ha avisado (A-02; set H, HU-1.20). Vacía
    /// mientras se lee la carpeta o se prepara su historial.
    pub grandes: Vec<super::grandes::GrandeVista>,
    /// Umbral de archivo grande, en MB (V-07-E11).
    pub umbral_grande_mb: u64,
    /// «Ahorrar espacio» encendido (`D-80`) y los minutos de su ventana.
    pub ahorrar_espacio: bool,
    /// Minutos de la ventana de «Ahorrar espacio».
    pub ventana_ahorro_min: u32,
    /// Puntos de control y última comprobación del registro (set I, HU-1.37).
    pub registro: super::puntos::InfoRegistro,
    /// «Comprobar carpeta»: si va, cómo va y la última (set L, HU-1.42).
    pub coherencia: super::coherencia::InfoCoherencia,
    /// Lo que se está añadiendo desde la app, o lo último que se añadió (set M, HU-1.29).
    pub anadir: super::anadir::InfoAnadir,
}

/// El avance de la preparación del historial (V-12-E03).
#[derive(Debug, Clone, Serialize)]
pub struct InfoPreparar {
    /// Archivos por preparar al empezar.
    pub total_archivos: u64,
    /// Bytes por preparar al empezar.
    pub total_bytes: u64,
    /// Archivos ya preparados.
    pub hechos_archivos: u64,
    /// Bytes ya preparados.
    pub hechos_bytes: u64,
    /// Archivos que no se pudieron leer (en uso, desaparecidos…).
    pub con_problemas: u64,
    /// Segundos que quedan, estimados (`None` los primeros 5 s: «calculando…»).
    pub quedan_s: Option<u64>,
    /// Si terminó.
    pub terminada: bool,
    /// Milisegundos que tardó, si terminó.
    pub duracion_ms: Option<u64>,
}

/// Lo que ocupa una carpeta compartida (`D-70`, V-02-E16, V-15-E03).
#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct InfoOcupacion {
    /// Lo que ocupan los archivos.
    pub archivos: u64,
    /// Lo que cuesta gestionarlos (la suma de lo siguiente).
    pub gestion: u64,
    /// Historial.
    pub historial: u64,
    /// Papelera.
    pub papelera: u64,
    /// La lista y el registro.
    pub lista_y_registro: u64,
    /// Temporales.
    pub temporales: u64,
}

/// Detalles de lo seleccionado (V-02-E05, E06, E10, E13; HU-1.10).
#[derive(Debug, Clone, Serialize)]
pub struct DetalleVista {
    /// Identificador (hexadecimal).
    pub id: String,
    /// Nombre.
    pub nombre: String,
    /// Si es carpeta.
    pub carpeta: bool,
    /// «Texto», «Documento», «Multimedia o comprimido» o «Carpeta».
    pub tipo: &'static str,
    /// Tamaño (archivos) o suma de lo que hay dentro (carpetas).
    pub tamano: Option<u64>,
    /// Fecha en disco.
    pub fecha_ms: Option<i64>,
    /// Estado en palabras.
    pub estado: &'static str,
    /// Versiones con contenido conservado.
    pub versiones: u64,
    /// Número de la versión actual.
    pub version_actual: Option<i64>,
    /// Lo que ocupa su historial.
    pub historial: u64,
    /// Cómo está guardada la versión actual: «bloques», «archivo entero» o «no conservado».
    pub guardado: Option<&'static str>,
    /// Huella de la versión actual.
    pub huella: Option<String>,
    /// El contenido no coincide con la extensión.
    pub sospechoso: bool,
    /// «Cómo se protege» (V-02-E06).
    pub proteccion: Option<&'static str>,
    /// En carpetas: archivos dentro, en todos los niveles.
    pub archivos: Option<u64>,
    /// En carpetas: carpetas dentro.
    pub carpetas: Option<u64>,
    /// V-02-E18 (HU-1.24): su nombre no vale en otros equipos: por qué y qué se propone.
    pub nombre_no_valido: Option<AvisoNombre>,
    /// V-02-E07 (HU-1.38): tiene la marca «Protegido».
    pub protegido: bool,
    /// Lo protege una carpeta de encima: su nombre.
    pub protegido_por: Option<String>,
}

/// Un nombre que no vale en otros equipos (V-02-E18).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AvisoNombre {
    /// Por qué, en palabras.
    pub motivo: String,
    /// El nombre que se propone (botón «Renombrar a "x"»).
    pub propuesta: String,
}

/// Una fila de la lista (V-01-E13).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Fila {
    /// Identificador (hexadecimal).
    pub id: String,
    /// Nombre.
    pub nombre: String,
    /// Si es carpeta.
    pub carpeta: bool,
    /// Tamaño (archivos).
    pub tamano: Option<u64>,
    /// Fecha de modificación en el disco, en milisegundos desde 1970.
    pub fecha_ms: Option<i64>,
    /// Estado en palabras (V-01-E14).
    pub estado: &'static str,
    /// Versiones guardadas (V-01-E15); `None` en carpetas y en lo que no tiene historial.
    pub versiones: Option<u64>,
    /// Si está ignorado por una regla (solo con «Mostrar elementos ignorados»).
    pub ignorado: bool,
    /// La regla que decide qué se hace con él, si hay alguna (`node_modules/`).
    pub regla: Option<String>,
    /// Su nombre no vale en otros equipos (EA-07, HU-1.24): solo es de este equipo.
    pub nombre_no_valido: bool,
    /// Protegido, por él o por una carpeta de encima (EA-06, HU-1.38).
    pub protegido: bool,
}

/// Un tramo de la ruta (V-01-E09).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Tramo {
    /// Identificador de la carpeta (hexadecimal).
    pub id: String,
    /// Nombre.
    pub nombre: String,
}

/// Una página de una carpeta (V-01).
#[derive(Debug, Clone, Serialize)]
pub struct Vista {
    /// Carpeta compartida.
    pub espacio: String,
    /// Carpeta que se lista (hexadecimal).
    pub carpeta: String,
    /// Ruta desde la raíz de la carpeta compartida (la raíz lleva su nombre visible).
    pub camino: Vec<Tramo>,
    /// Filas de esta página.
    pub filas: Vec<Fila>,
    /// Total de elementos en la carpeta.
    pub total: u64,
    /// Posición de la primera fila.
    pub desde: u64,
}

// ── Estado interno ──────────────────────────────────────────────────────────────────────

/// Progreso de la lectura del disco y de la preparación del historial.
#[derive(Debug, Default)]
struct Progreso {
    leyendo: AtomicBool,
    leidos: AtomicU64,
    error: Mutex<Option<String>>,
    recorrido: Mutex<Option<Recorrido>>,
    duracion: Mutex<Option<Duration>>,
    preparando: AtomicBool,
    pausa: AtomicBool,
    repetir: AtomicBool,
    indexado: indexar::Progreso,
    inicio_preparar: Mutex<Option<Instant>>,
    preparado: Mutex<Option<(indexar::Resumen, Duration)>>,
}

/// Una carpeta compartida abierta.
#[derive(Debug)]
pub struct Abierto {
    space_id: [u8; 16],
    nombre: String,
    raiz: PathBuf,
    /// `None` si no se encuentra (disco desconectado, carpeta movida…).
    interna: Option<PathBuf>,
    /// Por qué no está disponible (HU-1.41).
    falta: Option<Falta>,
    /// Qué carpeta es, por su identificador en el sistema de archivos (HU-1.41).
    fs_id: Option<u64>,
    /// El disco donde está.
    volumen_id: String,
    /// La ruta y el disco que hay que apuntar en su historial al ponerla en marcha.
    por_situar: Option<(PathBuf, String)>,
    /// El número del freno (HU-1.39).
    ajuste_freno: Arc<AjusteFreno>,
    /// «Restaurar lo eliminado» en marcha (HU-1.39).
    freno: super::freno::Estado,
    progreso: Progreso,
    /// La cola de escritura del espacio, una sola mientras la app esté abierta (la comparten
    /// el alta, la preparación del historial y los cambios de reglas).
    cola: Mutex<Option<Arc<Cola>>>,
    /// El análisis del antivirus que se lanzó al crearla (set D), si lo hay. Solo en esta
    /// sesión; el registro de actividad llega en el set I.
    pub(super) antivirus: Option<Arc<Mutex<super::analisis::Antivirus>>>,
    /// La vigilancia de los cambios en el disco (set E).
    vigilancia: super::vigilancia::Estado,
    /// Hay un hilo reintentando restauraciones pendientes (set G).
    pub(super) restaurando: AtomicBool,
    /// Restauraciones pendientes que se han completado solas en esta sesión.
    pub(super) restauradas: AtomicU64,
    /// Puntos de control y comprobaciones del registro (set I).
    puntos: super::puntos::Estado,
    /// «Comprobar carpeta» (set L, HU-1.42).
    coherencia: super::coherencia::Estado,
    /// Lo que se está añadiendo (set M).
    anadir: super::anadir::Estado,
    /// Sus hilos tienen que parar: se cierra la app o se deja de compartir (HU-1.11).
    parar: Arc<AtomicBool>,
    /// Los hilos que trabajan en ella, para esperarlos.
    hilos: Mutex<Vec<JoinHandle<()>>>,
    /// Las últimas cuentas de toda la lista ([`Abierto::cifras`]).
    cifras: Arc<Cuentas>,
    rapidas: Arc<super::fondo::Fondo<Rapidas>>,
}

/// Las cuentas que recorren toda la lista, para la ventana.
#[derive(Debug, Clone, Default)]
struct Cifras {
    resumen: Option<atmosphere_core::espacio::Resumen>,
    por_preparar: u64,
    grandes: Vec<super::grandes::GrandeVista>,
    ocupacion: Option<atmosphere_core::espacio::Ocupacion>,
}

/// Lo que la ventana pregunta cada segundo y cuesta poco, pero sale del disco.
#[derive(Debug, Clone, Default)]
struct Rapidas {
    restauraciones: Vec<super::restaurar::PendienteVista>,
    ajustes: Option<atmosphere_core::espacio::Ajustes>,
    /// Lo que ocupan la lista con su registro y los temporales.
    en_disco: atmosphere_core::espacio::Ocupacion,
    freno: (u64, i64),
}

impl Rapidas {
    fn leer(interna: &Path) -> Self {
        let Ok(l) = Lector::abrir(interna) else {
            return Self::default();
        };
        let mut en_disco = atmosphere_core::espacio::Ocupacion::default();
        l.ocupacion_en_disco(&mut en_disco);
        Self {
            restauraciones: super::restaurar::pendientes_vista(&l),
            ajustes: l.ajustes().ok(),
            en_disco,
            freno: super::freno::Estado::pendientes(&l).unwrap_or_default(),
        }
    }
}

/// Las últimas cuentas y si hay alguien contando.
#[derive(Debug, Default)]
struct Cuentas {
    ultimas: Mutex<Option<CifrasGuardadas>>,
    contando: AtomicBool,
    /// Avisa al terminar de contar.
    lista: std::sync::Condvar,
}

#[derive(Debug)]
struct CifrasGuardadas {
    /// Cuántas se han hecho ya.
    vez: u64,
    /// [`Cola::marca`] justo antes de contar.
    marca: Option<u64>,
    /// Si se estaba leyendo o preparando.
    estado: (bool, bool),
    cuando: Instant,
    tardo: Duration,
    cifras: Cifras,
}

/// Por debajo de esto, contar de nuevo no molesta.
const CONTAR_BARATO: Duration = Duration::from_millis(50);
/// Mientras no deja de cambiar, contar ocupa como mucho una de cada tantas partes del tiempo.
const CONTAR_CADA: u32 = 5;
/// Lo más viejas que pueden ser las cuentas mientras cambia.
const CONTAR_MAX: Duration = Duration::from_secs(3);
/// Lo que espera la ventana por unas cuentas nuevas. Si tardan más, enseña las anteriores y las
/// nuevas salen al refrescarse (HU-1.44: con el disco ocupado, contar puede tardar segundos).
const CONTAR_ESPERA: Duration = Duration::from_millis(250);

impl CifrasGuardadas {
    fn contar(interna: &Path, marca: Option<u64>, estado: (bool, bool), vez: u64) -> Self {
        let t = Instant::now();
        let cifras = Lector::abrir(interna).map_or_else(
            |_| Cifras::default(),
            |l| Cifras {
                resumen: l.resumen().ok(),
                por_preparar: l.por_indexar().map_or(0, |(n, _)| n),
                grandes: if estado.0 || estado.1 {
                    Vec::new()
                } else {
                    super::grandes::por_avisar(&l)
                },
                ocupacion: l.ocupacion().ok(),
            },
        );
        Self {
            vez,
            marca,
            estado,
            cuando: Instant::now(),
            tardo: t.elapsed(),
            cifras,
        }
    }
}

impl Abierto {
    fn nuevo(
        space_id: [u8; 16],
        nombre: String,
        volumen_id: String,
        raiz: PathBuf,
        sitio: Result<(PathBuf, Option<u64>), Falta>,
        freno: Arc<AjusteFreno>,
    ) -> Self {
        let (interna, fs_id, falta) = match sitio {
            Ok((i, f)) => (Some(i), f, None),
            Err(f) => (None, None, Some(f)),
        };
        Abierto {
            space_id,
            nombre,
            raiz,
            interna,
            falta,
            fs_id,
            volumen_id,
            por_situar: None,
            ajuste_freno: freno,
            freno: super::freno::Estado::default(),
            progreso: Progreso::default(),
            cola: Mutex::new(None),
            antivirus: None,
            vigilancia: super::vigilancia::Estado::default(),
            restaurando: AtomicBool::new(false),
            restauradas: AtomicU64::new(0),
            puntos: super::puntos::Estado::default(),
            coherencia: super::coherencia::Estado::default(),
            anadir: super::anadir::Estado::default(),
            cifras: Arc::default(),
            rapidas: Arc::default(),
            parar: Arc::new(AtomicBool::new(false)),
            hilos: Mutex::new(Vec::new()),
        }
    }

    /// La misma carpeta, no disponible.
    pub(super) fn sin_ella(&self, falta: Falta) -> Self {
        Self::nuevo(
            self.space_id,
            self.nombre.clone(),
            self.volumen_id.clone(),
            self.raiz.clone(),
            Err(falta),
            self.ajuste_freno.clone(),
        )
    }

    /// Por qué no está disponible, si no lo está.
    pub(super) fn falta(&self) -> Option<&Falta> {
        self.falta.as_ref()
    }

    pub(super) fn freno(&self) -> &super::freno::Estado {
        &self.freno
    }

    pub(super) fn volumen_id(&self) -> &str {
        &self.volumen_id
    }

    /// Si la carpeta y su historial siguen donde estaban.
    pub(super) fn sigue_ahi(&self) -> bool {
        super::discos::en_su_sitio(&self.raiz, self.fs_id)
            && self
                .interna
                .as_deref()
                .is_some_and(|i| espacio::archivo_existente(i).is_ok())
    }

    /// Abre su cola: con ella va cómo saber si la carpeta sigue en su sitio y el freno.
    fn abrir_cola(&self, interna: &Path, equipo: [u8; 32]) -> Resultado<Arc<Cola>> {
        let c = Cola::abrir(interna, equipo).map_err(texto)?;
        let (raiz, fs_id) = (self.raiz.clone(), self.fs_id);
        c.con_raiz(Box::new(move || super::discos::en_su_sitio(&raiz, fs_id)));
        let f = &self.ajuste_freno;
        let _ = c.poner_freno(
            f.numero.load(Ordering::SeqCst),
            f.desde.load(Ordering::SeqCst),
        );
        Ok(Arc::new(c))
    }

    /// La señal de parar de sus hilos.
    pub(super) fn parar(&self) -> &Arc<AtomicBool> {
        &self.parar
    }

    /// Apunta un hilo que trabaja en ella, para esperarlo al cerrar o al dejar de compartirla.
    pub(super) fn apuntar_hilo(&self, h: JoinHandle<()>) {
        if let Ok(mut l) = self.hilos.lock() {
            l.retain(|x| !x.is_finished());
            l.push(h);
        }
    }

    /// Para sus hilos y los espera. Lo ya guardado queda; lo demás sigue al volver a abrirla.
    pub(super) fn detener(&self) {
        self.parar.store(true, Ordering::SeqCst);
        // Un hilo puede apuntar otro mientras se espera: hasta que no quede ninguno.
        loop {
            let hilos = self
                .hilos
                .lock()
                .map(|mut h| std::mem::take(&mut *h))
                .unwrap_or_default();
            if hilos.is_empty() {
                return;
            }
            for h in hilos {
                let _ = h.join();
            }
        }
    }

    pub(super) fn space_id(&self) -> [u8; 16] {
        self.space_id
    }

    pub(super) fn puntos(&self) -> &super::puntos::Estado {
        &self.puntos
    }

    pub(super) fn coherencia(&self) -> &super::coherencia::Estado {
        &self.coherencia
    }

    pub(super) fn anadir(&self) -> &super::anadir::Estado {
        &self.anadir
    }

    /// Las cuentas de toda la lista, y si se estaba leyendo o preparando según ellas. No se
    /// repiten si no ha cambiado nada; mientras cambia, no más a menudo de lo que cuestan
    /// (HU-1.44, `D-92`). La ventana nunca las espera más de [`CONTAR_ESPERA`]: si tardan, valen
    /// las anteriores, y no dice que ha terminado hasta tener las del final (`D-94`).
    fn cifras(&self, interna: &Path, leyendo: bool, preparando: bool) -> (Cifras, bool, bool) {
        let marca = self
            .cola
            .try_lock()
            .ok()
            .and_then(|c| c.as_ref().map(|c| c.marca()));
        let estado = (leyendo, preparando);
        let c = &self.cifras;
        let Ok(mut g) = c.ultimas.lock() else {
            return (Cifras::default(), leyendo, preparando);
        };
        let Some(x) = g.as_ref() else {
            // La primera vez no hay otras que enseñar.
            let n = CifrasGuardadas::contar(interna, marca, estado, 1);
            let cifras = n.cifras.clone();
            *g = Some(n);
            return (cifras, leyendo, preparando);
        };
        if x.estado == estado {
            let igual = marca.is_some_and(|m| m % 2 == 0) && marca == x.marca;
            let valen = x.tardo > CONTAR_BARATO
                && x.cuando.elapsed() < (x.tardo * CONTAR_CADA).min(CONTAR_MAX);
            if igual || valen {
                return (x.cifras.clone(), leyendo, preparando);
            }
        }
        // Si ya hay una cuenta en marcha, puede ser de antes de lo que se pregunta: hace falta
        // la siguiente.
        let hasta = Instant::now() + CONTAR_ESPERA;
        let mut falta = x.vez + 1;
        if c.contando.load(Ordering::SeqCst) {
            falta += 1;
        }
        loop {
            let vez = g.as_ref().map_or(0, |x| x.vez);
            if vez >= falta {
                break;
            }
            if !c.contando.swap(true, Ordering::SeqCst) {
                let (c2, interna) = (c.clone(), interna.to_path_buf());
                let hilo = std::thread::Builder::new()
                    .name("atm-contar".into())
                    .spawn(move || {
                        let contada = std::panic::catch_unwind(|| {
                            atmosphere_core::esperas::medir("ventana: contar la lista", || {
                                CifrasGuardadas::contar(&interna, marca, estado, vez + 1)
                            })
                        });
                        let g = c2.ultimas.lock();
                        // Con el turno cogido: quien mire ve las dos cosas a la vez.
                        c2.contando.store(false, Ordering::SeqCst);
                        if let (Ok(mut g), Ok(n)) = (g, contada) {
                            *g = Some(n);
                        }
                        c2.lista.notify_all();
                    });
                if hilo.is_err() {
                    c.contando.store(false, Ordering::SeqCst);
                    break;
                }
            }
            let queda = hasta.saturating_duration_since(Instant::now());
            if queda.is_zero() {
                break;
            }
            let Ok((g2, _)) = c.lista.wait_timeout(g, queda) else {
                return (Cifras::default(), leyendo, preparando);
            };
            g = g2;
        }
        let Some(x) = g.as_ref() else {
            return (Cifras::default(), leyendo, preparando);
        };
        // Mientras trabaja, lo que dice ahora; al acabar, lo de las cuentas que se enseñan: no
        // puede salir «terminada» con cifras de a medias.
        let (l, p) = if leyendo || preparando {
            estado
        } else {
            x.estado
        };
        (x.cifras.clone(), l, p)
    }

    /// La cola del espacio (se abre la primera vez).
    pub(super) fn cola(&self, equipo: [u8; 32]) -> Resultado<Arc<Cola>> {
        let interna = self
            .interna
            .as_deref()
            .ok_or_else(|| "La carpeta compartida no está disponible.".to_string())?;
        let mut c = self.cola.lock().map_err(texto)?;
        if let Some(x) = c.as_ref() {
            return Ok(x.clone());
        }
        if self.parada() {
            return Err("La carpeta compartida no está disponible.".into());
        }
        let nueva = self.abrir_cola(interna, equipo)?;
        *c = Some(nueva.clone());
        Ok(nueva)
    }

    /// La cola aunque ya se haya parado todo (para lo último, al dejar de compartirla).
    pub(super) fn cola_abierta(&self, equipo: [u8; 32]) -> Resultado<Arc<Cola>> {
        if let Some(c) = self.cola.lock().map_err(texto)?.as_ref() {
            return Ok(c.clone());
        }
        let interna = self
            .interna
            .as_deref()
            .ok_or_else(|| "La carpeta compartida no está disponible.".to_string())?;
        let nueva = self.abrir_cola(interna, equipo)?;
        *self.cola.lock().map_err(texto)? = Some(nueva.clone());
        Ok(nueva)
    }

    /// Saca la cola para cerrarla.
    pub(super) fn quitar_cola(&self) -> Option<Arc<Cola>> {
        self.cola.lock().ok().and_then(|mut c| c.take())
    }

    pub(super) fn interna(&self) -> Option<&Path> {
        self.interna.as_deref()
    }

    /// La carpeta interna o, si no está disponible, por qué.
    pub(super) fn interna_o_por_que(&self) -> Resultado<&Path> {
        self.interna.as_deref().ok_or_else(|| {
            self.falta.as_ref().map_or_else(
                || "La carpeta compartida no está disponible.".into(),
                |f| f.vista(&self.nombre, &self.raiz).titulo,
            )
        })
    }

    /// [`Cola::marca`], si ya está en marcha.
    pub(super) fn marca(&self) -> Option<u64> {
        self.cola.lock().ok()?.as_ref().map(|c| c.marca())
    }

    pub(super) fn nombre(&self) -> &str {
        &self.nombre
    }

    pub(super) fn raiz(&self) -> &Path {
        &self.raiz
    }

    pub(super) fn vigilancia(&self) -> &super::vigilancia::Estado {
        &self.vigilancia
    }

    pub(super) fn leyendo(&self) -> bool {
        self.progreso.leyendo.load(Ordering::SeqCst)
    }
}

/// Las carpetas compartidas de esta sesión y la carpeta elegida en V-06.
#[derive(Debug, Default)]
pub(super) struct Espacios {
    /// Compartida con el hilo de los puntos de control.
    pub(super) lista: super::puntos::Lista,
    pub(super) candidata: Mutex<Option<(PathBuf, Volumen)>>,
    /// El análisis de la carpeta elegida (V-06.b, set D).
    pub(super) analisis: Mutex<Option<Arc<super::analisis::EnCurso>>>,
    hilos: Mutex<Vec<JoinHandle<()>>>,
    pub(super) cerrando: Arc<AtomicBool>,
    /// El hilo que mira los discos (HU-1.41): al cerrar, el primero en parar.
    pub(super) discos: Mutex<Option<super::discos::Hilo>>,
    /// El hilo que firma los puntos de control (set I); para el último, al cerrar.
    pub(super) puntos: Mutex<Option<super::puntos::Hilo>>,
}

impl Espacios {
    /// Pide a las lecturas en curso que paren y las espera. Lo que ya se guardó queda; el
    /// alta continúa al volver a abrir.
    /// Apunta un hilo para esperarlo al cerrar.
    pub(super) fn apuntar_hilo(&self, h: JoinHandle<()>) {
        if let Ok(mut l) = self.hilos.lock() {
            l.retain(|x| !x.is_finished());
            l.push(h);
        }
    }

    pub(super) fn cerrar(&self) {
        self.cerrando.store(true, Ordering::SeqCst);
        // Que nadie abra ni cierre carpetas mientras se cierra todo.
        if let Some(h) = self.discos.lock().ok().and_then(|mut d| d.take()) {
            h.terminar();
        }
        // Los análisis de Defender en curso (procesos aparte) también paran.
        if let Ok(mut a) = self.analisis.lock() {
            if let Some(x) = a.take() {
                x.parar();
            }
        }
        if let Ok(l) = self.lista.lock() {
            for a in l.iter() {
                a.parar.store(true, Ordering::SeqCst);
                if let Some(av) = &a.antivirus {
                    if let Ok(av) = av.lock() {
                        av.parar();
                    }
                }
            }
        }
        let hilos = self
            .hilos
            .lock()
            .map(|mut h| std::mem::take(&mut *h))
            .unwrap_or_default();
        for h in hilos {
            let _ = h.join();
        }
        let abiertas = self.lista.lock().map(|l| l.clone()).unwrap_or_default();
        for a in &abiertas {
            a.detener();
        }
        // Con todo parado, el último punto de control de cada carpeta (PROTOCOLO 5.3).
        let puntos = self.puntos.lock().ok().and_then(|mut p| p.take());
        if let Some(p) = puntos {
            p.terminar();
        }
    }
}

pub(super) fn mostrar(p: &Path) -> String {
    p.display().to_string()
}

pub(super) fn disco(raiz: &Path) -> String {
    let s = mostrar(raiz);
    let r = s.trim_end_matches(['\\', '/']);
    if r.is_empty() {
        s
    } else {
        r.to_string()
    }
}

pub(super) fn hex(id: &[u8; 16]) -> String {
    espacio::hex_id(id)
}

pub(super) fn id(s: &str) -> Resultado<[u8; 16]> {
    espacio::id_de_hex(s).ok_or_else(|| format!("identificador no válido: {s}"))
}

/// Un tamaño como lo lee una persona: «12,4 GB» (decimales con coma, como la ventana).
pub(super) fn tamano_legible(b: u64) -> String {
    const UNIDADES: [&str; 5] = ["bytes", "KB", "MB", "GB", "TB"];
    #[allow(clippy::cast_precision_loss)]
    let mut x = b as f64;
    let mut u = 0;
    while x >= 1024.0 && u < UNIDADES.len() - 1 {
        x /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{b} bytes")
    } else if x >= 100.0 || (x - x.round()).abs() < 0.05 {
        format!("{x:.0} {}", UNIDADES[u])
    } else {
        format!("{x:.1} {}", UNIDADES[u]).replace('.', ",")
    }
}

fn plural(n: u64, uno: &str, varios: &str) -> String {
    format!("{n} {}", if n == 1 { uno } else { varios })
}

fn omitidos(r: &Recorrido) -> Vec<String> {
    let mut v = Vec::new();
    if r.enlaces > 0 {
        v.push(format!(
            "{} que apuntan a otro sitio",
            plural(r.enlaces, "enlace o acceso", "enlaces o accesos")
        ));
    }
    if r.solo_en_la_nube > 0 {
        v.push(format!(
            "{} solo en la nube, sin descargar",
            plural(r.solo_en_la_nube, "archivo", "archivos")
        ));
    }
    if r.excluidos > 0 {
        v.push(format!(
            "{} temporales o del sistema",
            plural(r.excluidos, "archivo", "archivos")
        ));
    }
    for (ruta, e) in &r.sin_leer {
        v.push(format!("No se ha podido leer «{ruta}»: {e}"));
    }
    v
}

impl Nucleo {
    pub(super) fn id_del_equipo(&self) -> Resultado<[u8; 32]> {
        // No cambia una vez creada, y se pide en cada acción: se lee una vez (`D-94`).
        if let Some(id) = self.device_id.get() {
            return Ok(*id);
        }
        let id = self
            .con_equipo(|e| e.identidad().map_err(texto))?
            .map(|i| i.device_id)
            .ok_or_else(|| "Primero hay que crear la identidad de este equipo.".to_string())?;
        Ok(*self.device_id.get_or_init(|| id))
    }

    /// Abre las carpetas compartidas registradas y continúa las altas que se cortaron. Se
    /// llama al arrancar.
    pub(super) fn abrir_espacios(&self) {
        let Ok(registrados) = self.con_equipo(|e| e.espacios().map_err(texto)) else {
            return;
        };
        let equipo = self.id_del_equipo().ok();
        for r in registrados {
            // Lo que se dejó de compartir sigue en su sitio, sin abrir (HU-1.11).
            if r.estado == "archivado" {
                continue;
            }
            self.abrir_registrada(r, equipo);
        }
    }

    /// Abre una carpeta compartida registrada: la añade a la lista, arma su vigilancia y sigue
    /// con lo que quedó a medias. La primera lectura es completa, para ver lo que cambió sin que
    /// la app mirara. Si no está en su sitio, queda como no disponible (HU-1.41).
    pub(super) fn abrir_registrada(
        &self,
        r: EspacioRegistrado,
        equipo: Option<[u8; 32]>,
    ) -> Arc<Abierto> {
        let a = match super::discos::localizar(&r, equipo, true) {
            Ok(s) => {
                if s.apuntar {
                    let _ = self.con_equipo(|e| {
                        e.situar_espacio(&r.space_id, &s.raiz, &s.volumen_id)
                            .map_err(texto)
                    });
                }
                abierto_en(&r, s, &self.guardian.freno)
            }
            Err(f) => Arc::new(Abierto::nuevo(
                r.space_id,
                r.nombre.clone(),
                r.volumen_id.clone(),
                r.raiz.clone(),
                Err(f),
                self.guardian.freno.clone(),
            )),
        };
        if let Ok(mut l) = self.espacios.lista.lock() {
            l.push(a.clone());
        }
        poner_en_marcha(&a, equipo);
        a
    }

    /// V-06-E02: comprueba una carpeta y, si se puede compartir, la deja elegida. Lo usa el
    /// selector de Windows (comando `elegir_carpeta`) y la batería.
    pub fn comprobar_carpeta(&self, ruta: &Path) -> Resultado<Candidatura> {
        let (c, vol) = self.candidata(ruta);
        let ctx = self.contexto(None);
        let motivos: Vec<String> = comprobar::comprobar(&c, &ctx)
            .iter()
            .map(comprobar::Motivo::texto)
            .collect();
        let se_puede = motivos.is_empty();
        let cand = Candidatura {
            ruta: mostrar(&c.ruta),
            nombre_propuesto: c
                .ruta
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            disco: disco(&c.raiz_volumen),
            sistema_archivos: c.sistema_archivos.clone(),
            libre: c.espacio.map(|(l, _)| l),
            motivos,
            se_puede,
            reanudar: match (&vol, se_puede) {
                (Some(v), true) => self.se_puede_reanudar(&c.ruta, v),
                _ => None,
            },
        };
        *self.espacios.candidata.lock().map_err(texto)? = match (se_puede, vol) {
            (true, Some(v)) => Some((c.ruta, v)),
            _ => None,
        };
        Ok(cand)
    }

    /// Con qué se compara una carpeta para saber si se puede compartir (A-18). `menos`: sin
    /// contar esa carpeta compartida.
    pub(super) fn contexto(&self, menos: Option<&[u8; 16]>) -> Contexto {
        let mut ctx = Contexto {
            compartidas: self
                .con_equipo(|e| e.espacios().map_err(texto))
                .unwrap_or_default()
                .into_iter()
                .filter(|r| r.estado != "archivado" && Some(&r.space_id) != menos)
                .map(|r| (r.nombre, r.raiz))
                .collect(),
            prohibidas: carpetas::carpetas_del_sistema(),
            sistemas_admitidos: carpetas::sistemas_admitidos(),
            sin_mayusculas: cfg!(windows),
        };
        if !self.carpeta.as_os_str().is_empty() {
            let datos = carpetas::canonica(&self.carpeta).unwrap_or_else(|_| self.carpeta.clone());
            ctx.prohibidas
                .push((datos, "la carpeta de datos de Atmosphere".into()));
        }
        ctx
    }

    /// Reúne lo que hace falta para las comprobaciones, sin decidir nada.
    pub(super) fn candidata(&self, ruta: &Path) -> (Candidata, Option<Volumen>) {
        let canonica = carpetas::canonica(ruta);
        let es_carpeta = canonica.as_ref().is_ok_and(|c| c.is_dir());
        let c = canonica.unwrap_or_else(|_| ruta.to_path_buf());
        let error_lectura = if es_carpeta {
            std::fs::read_dir(&c).err().map(|e| e.to_string())
        } else {
            None
        };
        let vol = es_carpeta.then(|| carpetas::volumen_de(&c).ok()).flatten();
        let cand = Candidata {
            ruta: c.clone(),
            es_carpeta,
            error_lectura,
            raiz_volumen: vol.as_ref().map_or_else(|| c.clone(), |v| v.raiz.clone()),
            sistema_archivos: vol
                .as_ref()
                .map_or_else(|| "desconocido".into(), |v| v.sistema_archivos.clone()),
            de_red: vol.as_ref().is_some_and(|v| v.de_red),
            espacio: vol.as_ref().and_then(|v| v.espacio),
        };
        (cand, vol)
    }

    /// V-06-E15: Cancelar. No queda nada elegido.
    pub fn cancelar_carpeta(&self) {
        if let Ok(mut c) = self.espacios.candidata.lock() {
            *c = None;
        }
        self.parar_analisis();
    }

    /// V-06-E14: crea la carpeta compartida sobre la carpeta elegida y empieza a leerla.
    ///
    /// Vuelve a comprobar la carpeta justo antes (puede haber cambiado desde que se eligió).
    /// Si algo falla después de crear la carpeta interna, la borra: no queda nada a medias.
    pub fn crear_carpeta_compartida(&self, nombre: &str) -> Resultado<InfoEspacio> {
        self.crear_carpeta_compartida_con(nombre, &[])
    }

    /// Como [`Nucleo::crear_carpeta_compartida`], con las reglas aceptadas en el análisis
    /// (V-06.b, set D): patrón y política.
    pub fn crear_carpeta_compartida_con(
        &self,
        nombre: &str,
        aceptadas: &[(String, String)],
    ) -> Resultado<InfoEspacio> {
        let reglas = super::analisis::reglas_de_vista(aceptadas)?;
        let nombre = espacio::validar_nombre(nombre)?;
        let equipo = self.id_del_equipo()?;
        let (ruta, _) = self
            .espacios
            .candidata
            .lock()
            .map_err(texto)?
            .clone()
            .ok_or_else(|| "Elige primero una carpeta.".to_string())?;
        let otra_vez = self.comprobar_carpeta(&ruta)?;
        if !otra_vez.se_puede {
            return Err(otra_vez.motivos.join(" "));
        }
        let (ruta, vol) = self
            .espacios
            .candidata
            .lock()
            .map_err(texto)?
            .take()
            .ok_or_else(|| "Elige primero una carpeta.".to_string())?;
        carpetas::preparar_carpeta_interna(&vol.raiz).map_err(|e| {
            format!(
                "No se ha podido preparar {}: {e}",
                mostrar(&vol.raiz.join(carpetas::CARPETA_INTERNA))
            )
        })?;
        let raiz_fs_id = atmosphere_platform::discos::id_de_carpeta(&ruta).ok();
        let creado = espacio::crear(&NuevoEspacio {
            raiz: &ruta,
            nombre: &nombre,
            raiz_volumen: &vol.raiz,
            volumen_id: &vol.id,
            raiz_fs_id,
            equipo: &equipo,
            reglas: &reglas,
        })
        .map_err(|e| format!("No se ha podido crear la carpeta compartida: {e}"))?;
        let registro = EspacioRegistrado {
            space_id: creado.space_id,
            nombre: nombre.clone(),
            volumen_id: vol.id.clone(),
            raiz: ruta.clone(),
            epoch: creado.epoch,
            estado: "activo".into(),
        };
        if let Err(e) = self.con_equipo(|e| e.registrar_espacio(&registro).map_err(texto)) {
            let _ = std::fs::remove_dir_all(&creado.carpeta_interna);
            return Err(format!(
                "No se ha podido registrar la carpeta compartida: {e}"
            ));
        }
        // El antivirus que empezó en el análisis sigue y su resultado va con la carpeta.
        let antivirus = self.terminar_analisis(&ruta);
        let mut abierto = Abierto::nuevo(
            creado.space_id,
            nombre,
            vol.id.clone(),
            ruta,
            Ok((creado.carpeta_interna, raiz_fs_id)),
            self.guardian.freno.clone(),
        );
        abierto.antivirus = antivirus;
        let a = Arc::new(abierto);
        self.espacios.lista.lock().map_err(texto)?.push(a.clone());
        // La vigilancia, armada antes de leer la carpeta (TT-0.04); espera al alta.
        a.progreso.leyendo.store(true, Ordering::SeqCst);
        vigilar(&a, equipo, false);
        lanzar(&a, equipo, true);
        Ok(self.info(&a))
    }

    /// Con `true`, los cambios de origen disco se confirman con `synchronous=NORMAL`
    /// (medida del set E; lo decide el usuario).
    pub fn sincronia_disco_normal(&self, normal: bool) {
        if let Ok(l) = self.espacios.lista.lock() {
            for a in l.iter() {
                if let Ok(c) = a.cola.lock() {
                    if let Some(c) = c.as_ref() {
                        c.sincronia_disco_normal(normal);
                    }
                }
            }
        }
    }

    pub(super) fn info(&self, a: &Abierto) -> InfoEspacio {
        let p = &a.progreso;
        // Los estados, antes que las cifras: si la lectura termina mientras se cuentan, que
        // no salga «terminada» con cifras de a medias.
        let leyendo = p.leyendo.load(Ordering::SeqCst);
        let preparando = p.preparando.load(Ordering::SeqCst);
        let pausa = p.pausa.load(Ordering::SeqCst);
        let (cifras, leyendo, preparando) = match a.interna.as_deref() {
            Some(i) => a.cifras(i, leyendo, preparando),
            None => (Cifras::default(), leyendo, preparando),
        };
        let rapidas = a
            .interna
            .clone()
            .and_then(|i| {
                a.rapidas.pedir(CONTAR_ESPERA, move || {
                    atmosphere_core::esperas::medir("ventana: leer lo rápido", || {
                        Rapidas::leer(&i)
                    })
                })
            })
            .unwrap_or_default();
        let resumen = cifras.resumen;
        let por_preparar = cifras.por_preparar;
        let restauraciones = rapidas.restauraciones;
        let ajustes = rapidas.ajustes;
        let umbral_grande_mb = ajustes.map_or(50, |a| a.umbral_grande.div_ceil(1024 * 1024));
        let grandes = cifras.grandes;
        let ocupacion = cifras
            .ocupacion
            .map(|mut o| {
                o.lista_y_registro = rapidas.en_disco.lista_y_registro;
                o.temporales = rapidas.en_disco.temporales;
                InfoOcupacion {
                    archivos: o.archivos,
                    gestion: o.gestion(),
                    historial: o.historial,
                    papelera: o.papelera,
                    lista_y_registro: o.lista_y_registro,
                    temporales: o.temporales,
                }
            })
            .unwrap_or_default();
        let freno = a.freno.info(rapidas.freno);
        let error = p.error.lock().ok().and_then(|e| e.clone());
        let estado = if a.falta.is_some() {
            "no_disponible"
        } else if leyendo {
            "leyendo"
        } else if preparando && pausa {
            "en_pausa"
        } else if preparando {
            "preparando"
        } else if error.is_some() || resumen.as_ref().is_some_and(|r| !r.alta_terminada) {
            "error"
        } else {
            "listo"
        };
        InfoEspacio {
            id: hex(&a.space_id),
            nombre: a.nombre.clone(),
            ruta: mostrar(&a.raiz),
            estado,
            leidos: p.leidos.load(Ordering::SeqCst),
            archivos: resumen.as_ref().map_or(0, |r| r.archivos),
            carpetas: resumen.as_ref().map_or(0, |r| r.carpetas),
            bytes: resumen.as_ref().map_or(0, |r| r.bytes),
            omitidos: p
                .recorrido
                .lock()
                .ok()
                .and_then(|r| r.as_ref().map(omitidos))
                .unwrap_or_default(),
            error: a
                .falta
                .as_ref()
                .map(|f| f.vista(&a.nombre, &a.raiz).titulo)
                .or(error),
            falta: a.falta.as_ref().map(|f| f.vista(&a.nombre, &a.raiz)),
            duracion_ms: p
                .duracion
                .lock()
                .ok()
                .and_then(|d| d.map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))),
            preparar: info_preparar(p),
            por_preparar,
            vigilancia: a.vigilancia.info(),
            restauraciones,
            grandes,
            umbral_grande_mb,
            ahorrar_espacio: ajustes.is_some_and(|a| a.ahorrar_espacio),
            ventana_ahorro_min: ajustes.map_or(10, |a| a.ventana_s.div_ceil(60)),
            restauradas: a.restauradas.load(Ordering::SeqCst),
            antivirus: a
                .antivirus
                .as_ref()
                .and_then(|x| x.lock().ok().map(|x| x.vista())),
            ocupacion,
            registro: a.puntos.info(self.ultima_comprobacion(&a.space_id)),
            coherencia: a.coherencia.info(self.ultima_coherencia(&a.space_id)),
            anadir: a.anadir.info(),
            freno,
        }
    }

    /// V-12-E05: Pausar la preparación del historial de una carpeta compartida.
    pub fn pausar(&self, espacio_id: &str) -> Resultado<()> {
        self.abierto(espacio_id)?
            .progreso
            .pausa
            .store(true, Ordering::SeqCst);
        Ok(())
    }

    /// V-12-E05: Reanudar.
    pub fn reanudar(&self, espacio_id: &str) -> Resultado<()> {
        self.abierto(espacio_id)?
            .progreso
            .pausa
            .store(false, Ordering::SeqCst);
        Ok(())
    }

    /// V-02: detalles de un archivo o carpeta (`id` vacío: la raíz). HU-1.10.
    pub fn detalle(&self, espacio_id: &str, id_elemento: &str) -> Resultado<DetalleVista> {
        let a = self.abierto(espacio_id)?;
        let interna = a
            .interna
            .as_deref()
            .ok_or_else(|| "La carpeta compartida no está disponible.".to_string())?;
        let l = Lector::abrir(interna).map_err(texto)?;
        let raiz = l.datos().map_err(texto)?.raiz_file_id;
        let fid = if id_elemento.is_empty() {
            raiz
        } else {
            id(id_elemento)?
        };
        let d = l
            .detalle(&fid)
            .map_err(texto)?
            .ok_or_else(|| "Ese elemento ya no existe.".to_string())?;
        let (archivos, carpetas, tamano) = if d.carpeta {
            let r = l.resumen_carpeta(&fid).map_err(texto)?;
            (Some(r.archivos), Some(r.carpetas), Some(r.bytes))
        } else {
            (None, None, d.tamano)
        };
        let sospechoso = d
            .tipo
            .as_deref()
            .is_some_and(|t| t.starts_with("sospechoso:"));
        let tipo = if d.carpeta {
            "Carpeta"
        } else {
            match d.categoria.as_deref() {
                Some("texto") => "Texto",
                Some("asset") => "Multimedia o comprimido",
                _ => "Documento",
            }
        };
        let marca = proteccion::de(l.conexion(), &fid).map_err(texto)?;
        let estado = d.estado.as_deref();
        let proteccion = if d.carpeta {
            None
        } else {
            Some(proteccion(
                d.categoria.as_deref(),
                d.storage.as_deref(),
                estado,
                d.tamano.unwrap_or(0),
            ))
        };
        Ok(DetalleVista {
            id: if fid == raiz {
                String::new()
            } else {
                hex(&fid)
            },
            nombre: if fid == raiz {
                a.nombre.clone()
            } else {
                d.nombre
            },
            carpeta: d.carpeta,
            tipo,
            tamano,
            fecha_ms: d.mtime_ns.map(|n| n.div_euclid(1_000_000)),
            estado: estado_fila(d.carpeta, estado),
            versiones: d.versiones,
            version_actual: d.version_actual,
            historial: d.historial,
            guardado: d.storage.as_deref().map(|s| match s {
                "chunks" => "bloques",
                "whole" => "archivo entero",
                _ => "no conservado",
            }),
            huella: d.huella.map(|h| atmosphere_core::almacen::hex(&h)),
            sospechoso,
            proteccion,
            archivos,
            carpetas,
            nombre_no_valido: if fid == raiz {
                None
            } else {
                l.problema_de_nombre(&fid)
                    .map_err(texto)?
                    .map(|(motivo, propuesta)| AvisoNombre { motivo, propuesta })
            },
            protegido: marca == Proteccion::Propia,
            protegido_por: match marca {
                Proteccion::Heredada(_, n) => Some(n),
                _ => None,
            },
        })
    }

    /// V-01-E01: las carpetas compartidas de este equipo, en el orden en que se crearon.
    pub fn espacios(&self) -> Vec<InfoEspacio> {
        let lista = self
            .espacios
            .lista
            .lock()
            .map(|l| l.clone())
            .unwrap_or_default();
        lista.iter().map(|a| self.info(a)).collect()
    }

    /// Las carpetas abiertas.
    pub(super) fn abiertos(&self) -> Vec<Arc<Abierto>> {
        self.espacios
            .lista
            .lock()
            .map(|l| l.clone())
            .unwrap_or_default()
    }

    pub(super) fn abierto(&self, espacio_id: &str) -> Resultado<Arc<Abierto>> {
        let sid = id(espacio_id)?;
        self.espacios
            .lista
            .lock()
            .map_err(texto)?
            .iter()
            .find(|a| a.space_id == sid)
            .cloned()
            .ok_or_else(|| "Esa carpeta compartida no existe.".to_string())
    }

    /// V-01-E13: una página de una carpeta. `carpeta` vacía es la raíz. `orden` es
    /// `nombre`, `tamano`, `fecha` o `estado`; las carpetas van siempre primero.
    pub fn listar(
        &self,
        espacio_id: &str,
        carpeta: &str,
        orden: &str,
        descendente: bool,
        desde: u64,
        cuantos: u64,
    ) -> Resultado<Vista> {
        self.listar_con(
            espacio_id,
            carpeta,
            orden,
            descendente,
            desde,
            cuantos,
            false,
        )
    }

    /// Como [`Nucleo::listar`]; con `ignorados`, también lo que excluyen las reglas
    /// (V-01-E19, «Mostrar elementos ignorados»).
    #[allow(clippy::too_many_arguments)]
    pub fn listar_con(
        &self,
        espacio_id: &str,
        carpeta: &str,
        orden: &str,
        descendente: bool,
        desde: u64,
        cuantos: u64,
        ignorados: bool,
    ) -> Resultado<Vista> {
        let a = self.abierto(espacio_id)?;
        let interna = a.interna_o_por_que()?;
        let l = Lector::abrir(interna).map_err(texto)?;
        let raiz = l.datos().map_err(texto)?.raiz_file_id;
        let fid = if carpeta.is_empty() {
            raiz
        } else {
            id(carpeta)?
        };
        if !l.es_carpeta(&fid).map_err(texto)? {
            return Err("Esa carpeta ya no existe.".into());
        }
        let orden = Orden::de_nombre(orden).ok_or_else(|| format!("orden desconocido: {orden}"))?;
        let p = l
            .listar(
                &fid,
                orden,
                descendente,
                desde,
                cuantos.clamp(1, MAX_PAGINA),
                ignorados,
            )
            .map_err(texto)?;
        let tramos = l
            .camino(&fid)
            .map_err(texto)?
            .ok_or_else(|| "Esa carpeta ya no existe.".to_string())?;
        // Ruta relativa de la carpeta, para saber qué regla toca a cada fila.
        let base: Vec<&str> = tramos.iter().skip(1).map(|(_, n)| n.as_str()).collect();
        let base = base.join("/");
        let reglas = l.reglas().map_err(texto)?;
        let dentro_de_protegida = proteccion::de(l.conexion(), &fid).map_err(texto)?.si();
        let camino = tramos
            .iter()
            .cloned()
            .enumerate()
            .map(|(i, (f, n))| Tramo {
                id: if i == 0 { String::new() } else { hex(&f) },
                // La raíz se muestra con el nombre visible de la carpeta compartida.
                nombre: if i == 0 { a.nombre.clone() } else { n },
            })
            .collect();
        Ok(Vista {
            espacio: hex(&a.space_id),
            carpeta: if fid == raiz {
                String::new()
            } else {
                hex(&fid)
            },
            camino,
            filas: p
                .elementos
                .into_iter()
                .map(|e| {
                    let ruta = if base.is_empty() {
                        e.nombre.clone()
                    } else {
                        format!("{base}/{}", e.nombre)
                    };
                    fila(e, &ruta, &reglas, dentro_de_protegida)
                })
                .collect(),
            total: p.total,
            desde,
        })
    }
}

/// Una fila de la lista. `ruta`, la del elemento desde la raíz; `en_protegida`, si está dentro
/// de una carpeta protegida.
pub(super) fn fila(
    e: atmosphere_core::espacio::Elemento,
    ruta: &str,
    reglas: &[reglas::Regla],
    en_protegida: bool,
) -> Fila {
    let (pol, regla) = reglas::politica(reglas, ruta, e.carpeta);
    let sin_historial = pol == reglas::Politica::SinHistorial && !e.carpeta;
    let no_valido = e.nombre_problema.is_some() && !e.excluida;
    let estado = if e.excluida {
        "Ignorado"
    } else if no_valido && !matches!(e.estado.as_deref(), Some("ausente" | "en_uso")) {
        // EA-07 (HU-1.24): lo más importante que decir de él.
        "Nombre no válido en otros equipos"
    } else if sin_historial && e.estado.as_deref() == Some("ok") {
        "Sin historial"
    } else {
        estado_fila(e.carpeta, e.estado.as_deref())
    };
    Fila {
        id: hex(&e.file_id),
        tamano: e.tamano.and_then(|t| u64::try_from(t).ok()),
        fecha_ms: e.mtime_ns.map(|n| n.div_euclid(1_000_000)),
        estado,
        versiones: (!e.carpeta && !e.excluida && !sin_historial && e.versiones > 0)
            .then_some(e.versiones),
        ignorado: e.excluida,
        regla: regla.map(|r| r.patron.clone()),
        nombre_no_valido: no_valido,
        protegido: (en_protegida || e.protegida) && !e.excluida,
        nombre: e.nombre,
        carpeta: e.carpeta,
    }
}

/// V-01-E14 en la fase 1, set B: los archivos están «Preparando historial» (EA-02) hasta que
/// el set C calcula su contenido; las carpetas, «Al día».
fn estado_fila(carpeta: bool, estado: Option<&str>) -> &'static str {
    match (carpeta, estado) {
        (true, _) => "Al día",
        (false, Some("indexando")) => "Preparando historial",
        (false, Some("ok")) => "Al día",
        (false, Some("en_uso")) => "En uso",
        (false, Some("cambia_sin_parar")) => "Cambia sin parar",
        (false, Some("ausente")) => "No está en el disco",
        (false, _) => "Desconocido",
    }
}

/// V-02-E06: «Cómo se protege», según la categoría, cómo está guardado y el estado.
pub(super) fn proteccion(
    categoria: Option<&str>,
    storage: Option<&str>,
    estado: Option<&str>,
    tamano: u64,
) -> &'static str {
    if estado == Some("indexando") {
        return "Todavía se está preparando su historial. Hasta que termine, un cambio hecho \
                fuera de Atmosphere no se podría deshacer.";
    }
    match (categoria, storage) {
        (Some("asset"), _) => {
            "Sin historial de versiones. Si lo sustituyes desde Atmosphere, el anterior va a la \
             papelera. Si lo sobrescribes o lo borras en el Explorador, no se puede recuperar \
             desde Atmosphere."
        }
        (Some("texto"), Some("chunks")) if tamano <= UMBRAL_DIFERENCIAS => {
            "Historial completo, con diferencias línea a línea. También se guardan los cambios \
             hechos fuera de Atmosphere."
        }
        (_, Some("chunks" | "whole")) => {
            "Historial completo. También se guardan los cambios hechos fuera de Atmosphere."
        }
        _ => {
            "Archivo grande (más de 50 MB). Sus versiones se guardan si lo cambias desde \
             Atmosphere. Si lo cambias directamente en el Explorador, la versión anterior no se \
             puede recuperar."
        }
    }
}

/// Por encima, un texto no tiene diferencias línea a línea (`space.text_threshold`, 5 MB;
/// `D-76`).
pub(super) const UMBRAL_DIFERENCIAS: u64 = 5 * 1024 * 1024;

fn info_preparar(p: &Progreso) -> Option<InfoPreparar> {
    let inicio = p.inicio_preparar.lock().ok().and_then(|x| *x)?;
    let i = &p.indexado;
    let total_bytes = i.total_bytes.load(Ordering::SeqCst);
    let hechos_bytes = i.hechos_bytes.load(Ordering::SeqCst);
    let terminado = p.preparado.lock().ok().and_then(|x| x.clone());
    let pasado = inicio.elapsed();
    let quedan_s = (terminado.is_none() && pasado >= Duration::from_secs(5) && hechos_bytes > 0)
        .then(|| {
            let ritmo = hechos_bytes as f64 / pasado.as_secs_f64();
            (total_bytes.saturating_sub(hechos_bytes) as f64 / ritmo).ceil() as u64
        });
    Some(InfoPreparar {
        total_archivos: i.total_archivos.load(Ordering::SeqCst),
        total_bytes,
        hechos_archivos: i.hechos_archivos.load(Ordering::SeqCst),
        hechos_bytes,
        con_problemas: i.con_problemas.load(Ordering::SeqCst),
        quedan_s,
        terminada: terminado.is_some(),
        duracion_ms: terminado.map(|(_, d)| u64::try_from(d.as_millis()).unwrap_or(u64::MAX)),
    })
}

/// La preparación del historial (fase B) con la cola ya abierta.
fn preparar(a: &Arc<Abierto>, cola: &Cola, cerrando: &Arc<AtomicBool>) {
    let p = &a.progreso;
    loop {
        p.preparando.store(true, Ordering::SeqCst);
        p.repetir.store(false, Ordering::SeqCst);
        let inicio = Instant::now();
        if let Ok(mut x) = p.inicio_preparar.lock() {
            *x = Some(inicio);
        }
        if let Ok(mut x) = p.preparado.lock() {
            *x = None;
        }
        let r = indexar::indexar(
            cola,
            &a.raiz,
            indexar::Opciones::default(),
            &p.indexado,
            &p.pausa,
            cerrando,
        );
        let seguir = match r {
            Ok(res) if !res.parado => {
                if let Ok(mut x) = p.preparado.lock() {
                    *x = Some((res, inicio.elapsed()));
                }
                true
            }
            Ok(_) => false,
            Err(e) => {
                if let Ok(mut x) = p.error.lock() {
                    *x = Some(format!("No se ha podido preparar el historial: {e}"));
                }
                false
            }
        };
        if seguir && p.repetir.load(Ordering::SeqCst) {
            continue;
        }
        p.preparando.store(false, Ordering::SeqCst);
        // Llegó trabajo justo al terminar y nadie más lo ha cogido: otra vuelta.
        if seguir
            && p.repetir.load(Ordering::SeqCst)
            && p.preparando
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_ok()
        {
            continue;
        }
        return;
    }
}

impl Nucleo {
    /// Lee lo que vuelve al quitar una regla y no estaba en el catálogo (se ignoró al crear)
    /// y lo añade; después prepara su historial. En segundo plano, como el alta.
    pub(super) fn incorporar(
        &self,
        a: &Arc<Abierto>,
        cola: Arc<Cola>,
        carpetas_por_leer: Vec<String>,
        reglas: Vec<reglas::Regla>,
        _equipo: [u8; 32],
    ) -> Resultado<()> {
        a.progreso.leidos.store(0, Ordering::SeqCst);
        a.progreso.leyendo.store(true, Ordering::SeqCst);
        let en = a.clone();
        let a = a.clone();
        let cerrando = a.parar.clone();
        let hilo = std::thread::Builder::new()
            .name("atm-incorporar".into())
            .spawn(move || {
                for desde in carpetas_por_leer {
                    if cerrando.load(Ordering::SeqCst) {
                        break;
                    }
                    let (tx, rx) = mpsc::sync_channel::<Lote>(4);
                    let raiz = a.raiz.clone();
                    let reglas = reglas.clone();
                    let a2 = a.clone();
                    let cerrando2 = cerrando.clone();
                    let desde2 = desde.clone();
                    let lector = std::thread::spawn(move || {
                        let ignorar = |ruta: &str, carpeta: bool| {
                            reglas::politica(&reglas, ruta, carpeta).0 == reglas::Politica::Excluir
                        };
                        let r =
                            carpetas::recorrer_con(&raiz, &desde2, POR_LOTE, &ignorar, &mut |l| {
                                if cerrando2.load(Ordering::SeqCst) {
                                    return false;
                                }
                                a2.progreso
                                    .leidos
                                    .fetch_add(l.len() as u64, Ordering::SeqCst);
                                tx.send(Ok(l)).is_ok()
                            });
                        if let Err(e) = &r {
                            let _ = tx.send(Err(format!("No se puede leer {desde2}: {e}")));
                        }
                    });
                    let r = cola.incorporar(&desde, rx);
                    let _ = lector.join();
                    if let Err(e) = r {
                        if let Ok(mut x) = a.progreso.error.lock() {
                            *x = Some(e);
                        }
                    }
                }
                a.progreso.leyendo.store(false, Ordering::SeqCst);
                if cerrando.load(Ordering::SeqCst) {
                    return;
                }
                a.progreso.repetir.store(true, Ordering::SeqCst);
                if a.progreso
                    .preparando
                    .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                    .is_ok()
                {
                    preparar(&a, &cola, &cerrando);
                }
            })
            .map_err(texto)?;
        en.apuntar_hilo(hilo);
        Ok(())
    }
}

/// Pide la preparación del historial de lo que acaba de entrar: si ya hay una en marcha, que
/// dé otra vuelta; si no, se lanza en otro hilo (que devuelve).
pub(super) fn pedir_preparacion(
    a: &Arc<Abierto>,
    cola: &Arc<Cola>,
    cerrando: &Arc<AtomicBool>,
) -> Option<JoinHandle<()>> {
    a.progreso.repetir.store(true, Ordering::SeqCst);
    if a.progreso
        .preparando
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return None;
    }
    let (a, cola, cerrando) = (a.clone(), cola.clone(), cerrando.clone());
    std::thread::Builder::new()
        .name("atm-preparar".into())
        .spawn(move || preparar(&a, &cola, &cerrando))
        .ok()
}

/// Una carpeta compartida registrada, encontrada en `s`.
pub(super) fn abierto_en(
    r: &EspacioRegistrado,
    s: super::discos::Sitio,
    freno: &Arc<AjusteFreno>,
) -> Arc<Abierto> {
    let apuntar = s.apuntar.then(|| (s.raiz.clone(), s.volumen_id.clone()));
    let mut a = Abierto::nuevo(
        r.space_id,
        r.nombre.clone(),
        s.volumen_id,
        s.raiz,
        Ok((s.interna, s.fs_id)),
        freno.clone(),
    );
    a.por_situar = apuntar;
    Arc::new(a)
}

/// Pone en marcha una carpeta recién abierta: apunta dónde está si ha cambiado, arma su
/// vigilancia y sigue con lo que quedó a medias.
pub(super) fn poner_en_marcha(a: &Arc<Abierto>, equipo: Option<[u8; 32]>) {
    let Some(eq) = equipo else { return };
    let Some(interna) = a.interna.as_deref() else {
        return;
    };
    let lector = Lector::abrir(interna).ok();
    let alta = lector
        .as_ref()
        .and_then(|l| l.resumen().ok())
        .is_some_and(|res| !res.alta_terminada);
    let preparar = lector
        .as_ref()
        .and_then(|l| l.por_indexar().ok())
        .is_some_and(|(n, _)| n > 0);
    let archivada = lector
        .as_ref()
        .and_then(|l| l.archivada().ok())
        .unwrap_or(false);
    drop(lector);
    // Antes de nada, la vigilancia armada (TT-0.04); con el alta sin terminar, que espere a que
    // acabe; si no, lectura completa para ver lo que cambió con la app cerrada.
    if alta {
        a.progreso.leyendo.store(true, Ordering::SeqCst);
    }
    if let Ok(c) = a.cola(eq) {
        // La app murió mientras dejaba de compartirla: para este equipo sigue compartida.
        if archivada {
            let _ = c.archivar(false);
        }
        // HU-1.41: está en otro sitio, o no constaba su identificador.
        if let Some((raiz, volumen)) = &a.por_situar {
            let _ = c.situar(&a.nombre, raiz, a.fs_id, Some(volumen));
        }
    }
    vigilar(a, eq, !alta);
    if alta || preparar {
        lanzar(a, eq, alta);
    }
    // Restauraciones que quedaron esperando (set G): siguen solas.
    super::restaurar::reintentar_restauraciones(a, eq);
}

/// Arma la vigilancia de una carpeta (vuelve cuando está armada) y deja su hilo apuntado.
fn vigilar(a: &Arc<Abierto>, equipo: [u8; 32], leer_al_empezar: bool) {
    let cola = match a.cola(equipo) {
        Ok(c) => c,
        Err(e) => {
            a.vigilancia.apuntar_error(e);
            return;
        }
    };
    let cerrando = a.parar.clone();
    let (a2, cola2, cerrando2) = (a.clone(), cola.clone(), cerrando.clone());
    let preparar = Box::new(move || pedir_preparacion(&a2, &cola2, &cerrando2));
    match super::vigilancia::vigilar(a.clone(), cola, cerrando, leer_al_empezar, preparar) {
        Ok(h) => a.apuntar_hilo(h),
        Err(e) => a
            .vigilancia
            .apuntar_error(format!("No se puede vigilar la carpeta: {e}")),
    }
}

/// En un hilo: el alta, si hace falta (`alta`), y después la preparación del historial.
/// La lectura del disco va en otro hilo y entrega lotes a la cola de escritura.
fn lanzar(a: &Arc<Abierto>, equipo: [u8; 32], alta: bool) {
    let Some(interna) = a.interna.clone() else {
        return;
    };
    // Solo una preparación a la vez: si ya hay una, que dé otra vuelta al terminar
    // (han llegado archivos nuevos, por ejemplo al quitar una regla).
    if !alta {
        a.progreso.repetir.store(true, Ordering::SeqCst);
        if a.progreso
            .preparando
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            return;
        }
    } else {
        a.progreso.leidos.store(0, Ordering::SeqCst);
    }
    a.progreso.leyendo.store(alta, Ordering::SeqCst);
    if let Ok(mut e) = a.progreso.error.lock() {
        *e = None;
    }
    let h = a.clone();
    let cerrando = a.parar.clone();
    let hilo = std::thread::Builder::new()
        .name("atm-alta".into())
        .spawn(move || {
            let a = h;
            let apuntar_error = |e: String| {
                if let Ok(mut x) = a.progreso.error.lock() {
                    *x = Some(e);
                }
            };
            let _ = &interna;
            let cola = match a.cola(equipo) {
                Ok(c) => c,
                Err(e) => {
                    apuntar_error(e);
                    a.progreso.leyendo.store(false, Ordering::SeqCst);
                    a.progreso.preparando.store(false, Ordering::SeqCst);
                    return;
                }
            };
            if alta {
                let inicio = Instant::now();
                let r = leer_y_guardar(&a, &cola, &cerrando);
                if let Ok(mut d) = a.progreso.duracion.lock() {
                    *d = Some(inicio.elapsed());
                }
                let bien = r.is_ok();
                match r {
                    Ok(rec) => {
                        if let Ok(mut x) = a.progreso.recorrido.lock() {
                            *x = Some(rec);
                        }
                    }
                    Err(e) => apuntar_error(e),
                }
                // Sin hueco entre «leyendo» y «preparando»: la ventana no debe ver
                // «al día» un instante.
                if bien && !cerrando.load(Ordering::SeqCst) {
                    a.progreso.preparando.store(true, Ordering::SeqCst);
                }
                a.progreso.leyendo.store(false, Ordering::SeqCst);
                if !bien {
                    return;
                }
            }
            if cerrando.load(Ordering::SeqCst) {
                a.progreso.preparando.store(false, Ordering::SeqCst);
                return;
            }
            preparar(&a, &cola, &cerrando);
        });
    match hilo {
        Ok(h) => a.apuntar_hilo(h),
        Err(e) => {
            if let Ok(mut x) = a.progreso.error.lock() {
                *x = Some(format!("No se ha podido empezar a leer la carpeta: {e}"));
            }
            a.progreso.leyendo.store(false, Ordering::SeqCst);
        }
    }
}

/// El alta: un hilo recorre el disco y la cola guarda. Devuelve el resumen del recorrido.
fn leer_y_guardar(
    a: &Arc<Abierto>,
    cola: &Cola,
    cerrando: &Arc<AtomicBool>,
) -> Result<Recorrido, String> {
    let (tx, rx) = mpsc::sync_channel::<Lote>(4);
    let raiz = a.raiz.clone();
    let a2 = a.clone();
    let cerrando2 = cerrando.clone();
    let reglas = a
        .interna
        .as_deref()
        .and_then(|i| Lector::abrir(i).ok())
        .and_then(|l| l.reglas().ok())
        .unwrap_or_default();
    let lector = std::thread::Builder::new()
        .name("atm-recorrido".into())
        .spawn(move || {
            let ignorar = |ruta: &str, carpeta: bool| {
                atmosphere_core::reglas::politica(&reglas, ruta, carpeta).0
                    == atmosphere_core::reglas::Politica::Excluir
            };
            let r = carpetas::recorrer_con(&raiz, "", POR_LOTE, &ignorar, &mut |lote| {
                if cerrando2.load(Ordering::SeqCst) {
                    return false;
                }
                a2.progreso
                    .leidos
                    .fetch_add(lote.len() as u64, Ordering::SeqCst);
                tx.send(Ok(lote)).is_ok()
            });
            match &r {
                Ok(rec) if rec.cancelado => {
                    let _ = tx.send(Err("Se ha cerrado Atmosphere; seguirá al abrirlo.".into()));
                }
                Err(e) => {
                    let _ = tx.send(Err(format!("No se puede leer la carpeta: {e}")));
                }
                Ok(_) => {}
            }
            r
        })
        .map_err(texto)?;
    let alta = cola.alta_inicial(rx);
    let rec = lector
        .join()
        .map_err(|_| "La lectura de la carpeta se interrumpió.".to_string())?
        .map_err(|e| format!("No se puede leer la carpeta: {e}"))?;
    alta?;
    Ok(rec)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// HU-1.44 (`D-94`): con el disco ocupado, contar puede tardar segundos. La ventana no lo
    /// espera, y no dice que la carpeta ha terminado con cifras de cuando trabajaba.
    #[test]
    fn la_ventana_no_espera_a_unas_cuentas_que_no_acaban() {
        let a = Abierto::nuevo(
            [1; 16],
            "Casa".into(),
            "v".into(),
            PathBuf::from("x"),
            Ok((PathBuf::from("x"), None)),
            Arc::default(),
        );
        let de_antes = Cifras {
            por_preparar: 7,
            ..Cifras::default()
        };
        *a.cifras.ultimas.lock().unwrap() = Some(CifrasGuardadas {
            vez: 1,
            marca: None,
            estado: (false, true),
            cuando: Instant::now(),
            tardo: Duration::ZERO,
            cifras: de_antes,
        });
        // Alguien está contando y no termina.
        a.cifras.contando.store(true, Ordering::SeqCst);
        let t = Instant::now();
        let (c, leyendo, preparando) = a.cifras(Path::new("x"), false, false);
        assert!(t.elapsed() < Duration::from_secs(1), "{:?}", t.elapsed());
        assert_eq!((c.por_preparar, leyendo, preparando), (7, false, true));
        // Cuando termina, se cuenta otra vez y ya vale.
        a.cifras.contando.store(false, Ordering::SeqCst);
        let (c, leyendo, preparando) = a.cifras(Path::new("x"), false, false);
        assert_eq!((c.por_preparar, leyendo, preparando), (0, false, false));
    }
}
