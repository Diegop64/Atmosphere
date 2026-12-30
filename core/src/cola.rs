//! La cola de operaciones de un espacio, con **un único escritor** (ARQ 6.4, principio P2;
//! set B de la fase 1).
//!
//! Todo cambio de un espacio pasa por aquí: un hilo por espacio, dueño de la única conexión
//! que escribe en `space.sqlite`, aplica las operaciones de una en una. Cada operación lleva
//! su `op_id` (UUIDv7), el equipo que la hizo (`device_no`), la revisión que crea (`seq`) y
//! queda en `applied_ops` y en el registro encadenado ([`crate::registro`]), en la misma
//! transacción que el cambio. La época está en `space.epoch`.
//!
//! En el set B la única operación es el **alta inicial**: el contenido que ya tenía la
//! carpeta entra como una sola revisión (la 1), por lotes, para que la carpeta se pueda
//! explorar mientras tanto. Leer el disco no ocurre aquí: quien llama recorre la carpeta en
//! otro hilo y manda lotes por un canal (la «fase larga» va fuera del escritor, ARQ 6.4.1).
//! Si el alta se corta (cierre de la app, error de disco), la intención sigue abierta y la
//! siguiente vez se repite entera.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;

use rusqlite::{params, Connection, OptionalExtension};

use crate::almacen::{self, Almacen, ErrorAlmacen};
use crate::cbor::{Mapa, Valor};
use crate::espacio::{self, ahora_ms, uuid7, INTENCION_ALTA};
use crate::identidad::sha256;
use crate::indexar::{Guardar, HechoLote, Indexado};
use crate::nombres::{self, categoria_por_extension};
use crate::puntos::PuntoFirmado;
use crate::reconciliar::CambioDisco;
use crate::registro;
use crate::reglas::{self, Politica, Regla};

mod ajustes;
mod anadir;
mod freno;
mod papelera;
mod preparados;
mod proteger;
mod restaurar;
pub mod sin_espacio;
mod volcado;

pub use ajustes::{Ajuste, UMBRAL_GRANDE_MAX, UMBRAL_GRANDE_MIN};
pub use anadir::{Datos as DatosAnadir, Sustituido, INTENCION_ANADIR};
pub use freno::Decision;
pub use papelera::SinRecuperar;
pub(crate) use restaurar::nombres_en_intenciones;
pub use restaurar::{
    pendientes as restauraciones_pendientes, preparar_temporal, ruta_en, Pendiente, Restauracion,
    INTENCION_RESTAURAR,
};

/// Un elemento leído del disco durante el alta inicial.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementoDisco {
    /// Ruta relativa a la raíz del espacio, con `/` y sin barra inicial. La de la carpeta que
    /// lo contiene es la de su padre; una carpeta llega **antes** que su contenido.
    pub ruta: String,
    /// Si es carpeta.
    pub carpeta: bool,
    /// Tamaño en bytes (0 en carpetas).
    pub tamano: u64,
    /// Fecha de modificación, en nanosegundos desde 1970.
    pub mtime_ns: i64,
    /// Identificador en el sistema de archivos (referencia NTFS, inodo).
    pub fs_id: Option<u64>,
    /// Ignorado por una regla «excluir» (`D-34`): entra en la lista marcado como ignorado,
    /// y si es carpeta, sin su contenido.
    pub excluida: bool,
}

impl ElementoDisco {
    /// Nombre (el último componente de la ruta).
    pub fn nombre(&self) -> &str {
        self.ruta.rsplit('/').next().unwrap_or(&self.ruta)
    }

    /// Ruta de la carpeta que lo contiene (`""` para la raíz).
    pub fn ruta_padre(&self) -> &str {
        self.ruta.rsplit_once('/').map_or("", |(p, _)| p)
    }
}

/// Un lote de elementos, o el error que impidió leer el disco.
pub type Lote = Result<Vec<ElementoDisco>, String>;

/// Lo que dejó el alta inicial.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumenAlta {
    /// Archivos dados de alta.
    pub archivos: u64,
    /// Carpetas dadas de alta (sin la raíz).
    pub carpetas: u64,
    /// Suma de tamaños.
    pub bytes: u64,
    /// Nombres que no valen en todos los sistemas o que chocan con otro de la misma carpeta
    /// (misma clave de P-14): quedan marcados y solo locales (`shareable = 0`,
    /// `name_problem`) hasta que se renombren (HU-1.24, `D-84`).
    pub nombres_repetidos: u64,
    /// Revisión que creó (1).
    pub seq: i64,
    /// Identificador de la operación.
    pub op_id: [u8; 16],
    /// Lotes confirmados.
    pub lotes: u64,
}

enum Peticion {
    AltaInicial {
        lotes: Receiver<Lote>,
        respuesta: Sender<Result<ResumenAlta, String>>,
    },
    /// Parte de un lote de lo preparado: se escribe, pero no se confirma.
    Indexados {
        lote: Vec<Indexado>,
        respuesta: Sender<Result<preparados::Escrito, String>>,
    },
    /// Confirma lo escrito con [`Peticion::Indexados`]. `forzado`: lo que ya está en el disco.
    ConfirmarIndexados {
        forzado: Option<u64>,
        respuesta: Sender<Result<(), String>>,
    },
    Reglas {
        reglas: Vec<Regla>,
        respuesta: Sender<Result<CambioReglas, String>>,
    },
    Incorporar {
        desde: String,
        lotes: Receiver<Lote>,
        respuesta: Sender<Result<u64, String>>,
    },
    Disco {
        cambios: Vec<CambioDisco>,
        /// Lo ha pedido alguien en la ventana y está esperando.
        usuario: bool,
        respuesta: Sender<Result<ResumenDisco, String>>,
    },
    Sincronia {
        normal: bool,
    },
    /// Devolver al disco lo que ocupa el diario de la base ([`volcado`]), si no se ha escrito
    /// nada desde que se volcó.
    Recortar {
        marca: u64,
    },
    Cifras {
        cifras: Vec<(i64, u64, u64)>,
        respuesta: Sender<Result<(), String>>,
    },
    QuitarCarpeta {
        file_id: [u8; 16],
        ruta: String,
        respuesta: Sender<Result<i64, String>>,
    },
    Restaurar {
        file_id: [u8; 16],
        desde: i64,
        raiz: PathBuf,
        temporal: PathBuf,
        respuesta: Sender<Result<Restauracion, String>>,
    },
    CancelarRestauracion {
        file_id: [u8; 16],
        respuesta: Sender<Result<bool, String>>,
    },
    Estados {
        estados: Vec<([u8; 16], &'static str)>,
        respuesta: Sender<Result<(), String>>,
    },
    Ajuste {
        ajuste: Ajuste,
        respuesta: Sender<Result<(), String>>,
    },
    Punto {
        punto: Box<PuntoFirmado>,
        respuesta: Sender<Result<i64, String>>,
    },
    Recuperar {
        lote: Vec<sin_espacio::Recuperar>,
        respuesta: Sender<Result<u64, String>>,
    },
    /// Algo que se hace con el escritor (la papelera, set K): se ejecuta en su hilo.
    Ejecutar(Box<dyn FnOnce(&mut Escritor) + Send>),
}

impl Peticion {
    /// Si es trabajo de fondo: lo que pide alguien desde la ventana va delante (`D-94`).
    fn de_fondo(&self) -> bool {
        match self {
            Peticion::AltaInicial { .. }
            | Peticion::Indexados { .. }
            | Peticion::ConfirmarIndexados { .. }
            | Peticion::Incorporar { .. }
            | Peticion::Sincronia { .. }
            | Peticion::Recortar { .. }
            | Peticion::Cifras { .. }
            | Peticion::Estados { .. }
            | Peticion::Punto { .. }
            | Peticion::Recuperar { .. } => true,
            Peticion::Disco { usuario, .. } => !usuario,
            Peticion::Reglas { .. }
            | Peticion::QuitarCarpeta { .. }
            | Peticion::Restaurar { .. }
            | Peticion::CancelarRestauracion { .. }
            | Peticion::Ajuste { .. }
            | Peticion::Ejecutar(_) => false,
        }
    }

    /// Para decir a qué se espera ([`crate::esperas`]).
    fn nombre(&self) -> &'static str {
        match self {
            Peticion::AltaInicial { .. } => "alta",
            Peticion::Indexados { .. } => "escribir lo preparado",
            Peticion::ConfirmarIndexados { .. } => "confirmar lo preparado",
            Peticion::Disco {
                cambios, usuario, ..
            } => match (usuario, releible(cambios)) {
                (true, _) => "organizar",
                (_, true) => "disco, releíble",
                _ => "disco, con versiones o borrados",
            },
            Peticion::Punto { .. } => "punto firmado",
            Peticion::Recortar { .. } => "recortar el diario",
            _ => "otra",
        }
    }

    /// Si se puede atender con lo preparado escrito y sin confirmar: no toca los paquetes.
    fn respeta_lo_escrito(&self) -> bool {
        match self {
            Peticion::Indexados { .. }
            | Peticion::ConfirmarIndexados { .. }
            | Peticion::Sincronia { .. }
            | Peticion::Recortar { .. }
            | Peticion::Cifras { .. }
            | Peticion::Estados { .. }
            | Peticion::Ajuste { .. } => true,
            Peticion::Disco { cambios, .. } => releible(cambios),
            _ => false,
        }
    }
}

/// Si todo el grupo se puede volver a leer de la carpeta compartida: lo nuevo, lo renombrado o
/// movido y lo que se sabe del disco. No lo son las versiones (el contenido de antes ya no está)
/// ni lo borrado. Se confirma sin esperar al disco: si se va la luz, la lectura al abrir lo
/// vuelve a encontrar (HU-1.44, `D-94`).
fn releible(cambios: &[CambioDisco]) -> bool {
    cambios.iter().all(|c| {
        matches!(
            c,
            CambioDisco::Nuevos(_) | CambioDisco::Mover { .. } | CambioDisco::Estado { .. }
        )
    })
}

/// Por dónde llegan las peticiones: las de la ventana y las de fondo. Cada petición manda
/// también un aviso, después de ella: por cada aviso hay al menos una esperando.
#[derive(Debug, Clone)]
struct Buzon {
    usuario: Sender<Peticion>,
    fondo: Sender<Peticion>,
    aviso: Sender<()>,
}

struct Llegadas {
    usuario: Receiver<Peticion>,
    fondo: Receiver<Peticion>,
    aviso: Receiver<()>,
}

impl Buzon {
    fn nuevo() -> (Self, Llegadas) {
        let (usuario, u) = mpsc::channel();
        let (fondo, f) = mpsc::channel();
        let (aviso, a) = mpsc::channel();
        (
            Self {
                usuario,
                fondo,
                aviso,
            },
            Llegadas {
                usuario: u,
                fondo: f,
                aviso: a,
            },
        )
    }

    fn send(&self, p: Peticion) -> Result<(), ()> {
        let a = if p.de_fondo() {
            &self.fondo
        } else {
            &self.usuario
        };
        a.send(p).map_err(|_| ())?;
        self.aviso.send(()).map_err(|_| ())
    }
}

/// Lo que se está moviendo, hasta que se suelta ([`Cola::organizando`]).
#[derive(Debug)]
pub struct Organizando<'a> {
    cola: &'a Cola,
    rutas: Vec<String>,
}

impl Drop for Organizando<'_> {
    fn drop(&mut self) {
        if let Ok(mut o) = self.cola.organizando.lock() {
            for r in &self.rutas {
                if let Some(i) = o.iter().position(|x| x == r) {
                    o.swap_remove(i);
                }
            }
        }
    }
}

impl Iterator for Llegadas {
    type Item = Peticion;

    /// La siguiente, con las de la ventana delante. `None` cuando la cola se cierra y no queda
    /// ninguna.
    fn next(&mut self) -> Option<Peticion> {
        self.aviso.recv().ok()?;
        self.usuario
            .try_recv()
            .or_else(|_| self.fondo.try_recv())
            .ok()
    }
}

/// Lo que hizo un grupo de cambios de origen `disco` (set E, `D-78`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResumenDisco {
    /// Versiones nuevas.
    pub versiones: u64,
    /// Archivos que se leyeron y tenían la misma huella: sin versión (HU-1.13).
    pub sin_cambios: u64,
    /// Entradas nuevas (con lo que tengan dentro).
    pub nuevos: u64,
    /// Archivos que ya no están en el disco sin haberse borrado (un archivo que desaparece
    /// mientras se prepara su historial; lo borrado va a la papelera, `borrados`).
    pub ausentes: u64,
    /// Archivos y carpetas borrados fuera de Atmosphere: van a la papelera (HU-1.27).
    pub borrados: u64,
    /// De lo borrado fuera de Atmosphere, lo que no se puede recuperar (A-15).
    pub sin_recuperar: Vec<SinRecuperar>,
    /// Archivos y carpetas renombrados o movidos dentro de la carpeta compartida (HU-1.22).
    pub movidos: u64,
    /// Versiones anteriores que se perdieron al escribir encima de su enlace duro.
    pub no_conservadas: u64,
    /// Versiones de documentos que dejaron de conservarse por pasar del límite (`D-59`).
    pub purgadas: u64,
    /// Bytes nuevos en los paquetes.
    pub bytes_en_paquetes: u64,
    /// Versiones de texto que se quedaron sin copia porque falta espacio (HU-1.40).
    pub sin_espacio: u64,
    /// Archivos cuyo «preparando» llegó tarde: la preparación terminó entre la decisión y
    /// este grupo, y el archivo ya no es como lo leyó. No se tocan; hay que volver a
    /// mirarlos (set I: antes se quedaban «indexando» para siempre).
    pub reintentar: Vec<[u8; 16]>,
    /// Revisión creada, si cambió algo de lo que se comparte.
    pub seq: Option<i64>,
    /// Lo que tardó la transacción (con su confirmación en disco), en microsegundos.
    pub us_transaccion: u64,
}

/// Lo que cambió al guardar las reglas.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CambioReglas {
    /// Elementos que salen de la lista (los de más arriba; lo de dentro va con ellos).
    pub retirados: u64,
    /// Elementos que vuelven.
    pub devueltos: u64,
    /// Elementos afectados en total (con lo de dentro).
    pub afectados: u64,
    /// Carpetas que vuelven y hay que leer del disco, por si tienen contenido que no se llegó
    /// a leer (se ignoraron al crear la carpeta): rutas relativas con `/`.
    pub por_leer: Vec<String>,
    /// Revisión que creó (si cambió algo en la lista).
    pub seq: Option<i64>,
}

/// Por qué no se anota nada como borrado o desaparecido: la carpeta compartida entera no está
/// donde estaba (disco desconectado, carpeta movida; HU-1.41, INV-04).
pub const SIN_RAIZ: &str = "la carpeta compartida no está en su sitio";

/// Dice si la carpeta compartida sigue en su sitio y es la misma.
#[derive(Default)]
struct Raiz(std::sync::OnceLock<Box<dyn Fn() -> bool + Send + Sync>>);

impl std::fmt::Debug for Raiz {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Raiz({})", self.0.get().is_some())
    }
}

/// La cola de un espacio. Al soltarla, el escritor termina lo que tenga entre manos y se
/// cierra.
#[derive(Debug)]
pub struct Cola {
    tx: Option<Buzon>,
    hilo: Option<JoinHandle<()>>,
    volcado: Option<volcado::Volcado>,
    carpeta_interna: PathBuf,
    /// Falta espacio en el disco por encima de la reserva (HU-1.40): lo dice la app.
    sin_espacio: std::sync::atomic::AtomicBool,
    /// Cómo saber si la carpeta compartida sigue en su sitio (HU-1.41): lo dice la app.
    raiz: Raiz,
    /// Lo que la app está moviendo ahora mismo ([`Cola::organizando`]).
    organizando: std::sync::Mutex<Vec<String>>,
    /// Ver [`Cola::marca`].
    marca: std::sync::Arc<std::sync::atomic::AtomicU64>,
}

/// Las marcas de cada cola empiezan en un número distinto: nunca se confunden las de una con
/// las de otra abierta después en la misma carpeta.
static COLAS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

impl Cola {
    /// Abre el escritor del espacio de `carpeta_interna`. `equipo` es el ID de quien hace las
    /// operaciones locales (este equipo).
    pub fn abrir(carpeta_interna: &Path, equipo: [u8; 32]) -> Result<Self, espacio::ErrorEspacio> {
        let (alm, _apertura) = Almacen::abrir_espacio(carpeta_interna)?;
        let mut escritor = Escritor::nuevo(alm, equipo)?;
        // D-69: las restauraciones cortadas entre apartar y colocar, antes de que nadie lea
        // la carpeta.
        escritor.recuperar_restauraciones()?;
        // Set K: las restauraciones de la papelera cortadas.
        escritor.recuperar_papelera()?;
        // Set L: lo que vuelve al quitar una regla, cortado a mitad (HU-1.43).
        escritor.recuperar_incorporar()?;
        // Set M: las sustituciones al añadir, cortadas a mitad (HU-1.30).
        escritor.recuperar_anadir()?;
        let (tx, rx) = Buzon::nuevo();
        let marca = std::sync::Arc::new(std::sync::atomic::AtomicU64::new(
            COLAS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) << 40,
        ));
        let marca2 = marca.clone();
        let volcado = {
            let tx = tx.clone();
            volcado::Volcado::iniciar(
                &carpeta_interna.join("space.sqlite"),
                &marca,
                move |marca| {
                    let _ = tx.send(Peticion::Recortar { marca });
                },
            )?
        };
        let hilo = std::thread::Builder::new()
            .name("atm-escritor".into())
            .spawn(move || {
                for p in rx {
                    // Impar mientras escribe (ver `Cola::marca`).
                    marca2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    if !p.respeta_lo_escrito() {
                        escritor.cerrar_escrito();
                    }
                    let que = p.nombre();
                    crate::esperas::medir(format_args!("escritor: petición «{que}»"), || match p
                    {
                        Peticion::AltaInicial { lotes, respuesta } => {
                            let r = escritor.alta_inicial(&lotes).map_err(|e| e.to_string());
                            let _ = respuesta.send(r);
                        }
                        Peticion::Indexados { lote, respuesta } => {
                            let r = escritor.escribir_indexados(lote).map_err(|e| e.to_string());
                            let _ = respuesta.send(r);
                        }
                        Peticion::ConfirmarIndexados { forzado, respuesta } => {
                            let _ = respuesta.send(escritor.confirmar_indexados(forzado));
                        }
                        Peticion::Reglas { reglas, respuesta } => {
                            let r = escritor.cambiar_reglas(&reglas).map_err(|e| e.to_string());
                            let _ = respuesta.send(r);
                        }
                        Peticion::Incorporar {
                            desde,
                            lotes,
                            respuesta,
                        } => {
                            let r = escritor
                                .incorporar(&desde, &lotes)
                                .map_err(|e| e.to_string());
                            let _ = respuesta.send(r);
                        }
                        Peticion::Disco {
                            cambios, respuesta, ..
                        } => {
                            let r = escritor.aplicar_disco(cambios).map_err(|e| e.to_string());
                            let _ = respuesta.send(r);
                        }
                        Peticion::Recortar { marca } => {
                            // La de ahora ya cuenta esta petición.
                            let ahora = marca2.load(std::sync::atomic::Ordering::SeqCst);
                            if ahora == marca + 1 {
                                let _ = volcado::recortar(escritor.alm.conexion());
                            }
                        }
                        Peticion::Sincronia { normal } => escritor.sincronia_normal = normal,
                        Peticion::Cifras { cifras, respuesta } => {
                            let r = escritor.anotar_cifras(&cifras).map_err(|e| e.to_string());
                            let _ = respuesta.send(r);
                        }
                        Peticion::QuitarCarpeta {
                            file_id,
                            ruta,
                            respuesta,
                        } => {
                            let r = escritor
                                .quitar_carpeta_nueva(&file_id, &ruta)
                                .map_err(|e| e.to_string());
                            let _ = respuesta.send(r);
                        }
                        Peticion::Restaurar {
                            file_id,
                            desde,
                            raiz,
                            temporal,
                            respuesta,
                        } => {
                            let r = escritor
                                .restaurar(&file_id, desde, &raiz, &temporal)
                                .map_err(|e| e.to_string());
                            let _ = respuesta.send(r);
                        }
                        Peticion::CancelarRestauracion { file_id, respuesta } => {
                            let r = escritor
                                .cancelar_restauracion(&file_id)
                                .map_err(|e| e.to_string());
                            let _ = respuesta.send(r);
                        }
                        Peticion::Estados { estados, respuesta } => {
                            let r = escritor.marcar_estado(&estados).map_err(|e| e.to_string());
                            let _ = respuesta.send(r);
                        }
                        Peticion::Ajuste { ajuste, respuesta } => {
                            let r = escritor.ajustar(&ajuste).map_err(|e| e.to_string());
                            let _ = respuesta.send(r);
                        }
                        Peticion::Recuperar { lote, respuesta } => {
                            let r = escritor.recuperar_copias(lote).map_err(|e| e.to_string());
                            let _ = respuesta.send(r);
                        }
                        Peticion::Punto { punto, respuesta } => {
                            let r = escritor.guardar_punto(&punto).map_err(|e| e.to_string());
                            let _ = respuesta.send(r);
                        }
                        Peticion::Ejecutar(f) => f(&mut escritor),
                    });
                    // HU-1.39: lo que se acaba de anotar puede hacer saltar el freno. Un fallo
                    // aquí no estropea nada: se vuelve a mirar con lo siguiente.
                    let _ = escritor.mirar_freno();
                    marca2.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                }
                escritor.cerrar_escrito();
            })?;
        Ok(Self {
            tx: Some(tx),
            hilo: Some(hilo),
            volcado: Some(volcado),
            carpeta_interna: carpeta_interna.to_path_buf(),
            sin_espacio: std::sync::atomic::AtomicBool::new(false),
            raiz: Raiz::default(),
            organizando: std::sync::Mutex::default(),
            marca,
        })
    }

    /// Cambia cada vez que el escritor hace algo: con la misma marca, y si es par, la base
    /// está igual (es el único que escribe en ella). Impar: está escribiendo. Sirve para no
    /// repetir cuentas que recorren toda la lista (HU-1.44, `D-92`).
    pub fn marca(&self) -> u64 {
        self.marca.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Cómo saber si la carpeta compartida sigue en su sitio. Sin esto, se da por hecho.
    pub fn con_raiz(&self, presente: Box<dyn Fn() -> bool + Send + Sync>) {
        let _ = self.raiz.0.set(presente);
    }

    /// Si la carpeta compartida sigue en su sitio. Se pregunta después de mirar el disco y
    /// antes de anotar que algo falta: si no está ella, lo que falta no es un borrado.
    pub(crate) fn raiz_presente(&self) -> bool {
        self.raiz.0.get().is_none_or(|f| f())
    }

    /// Avisa de que la app va a renombrar, mover o quitar esas rutas del disco: mientras vive lo
    /// que devuelve, quien reconcilia no las toca. Entre el disco y la lista pueden pasar
    /// segundos si el disco está ocupado, y en ese rato lo que falta en su sitio de antes no se
    /// ha borrado (HU-1.44, `D-94`).
    pub fn organizando(&self, rutas: Vec<String>) -> Organizando<'_> {
        if let Ok(mut o) = self.organizando.lock() {
            o.extend(rutas.iter().cloned());
        }
        Organizando { cola: self, rutas }
    }

    /// Si la app está moviendo esa ruta, o una carpeta que la contiene.
    pub(crate) fn se_esta_organizando(&self, ruta: &str) -> bool {
        self.organizando.lock().is_ok_and(|o| {
            o.iter().any(|r| {
                ruta.strip_prefix(r.as_str())
                    .is_some_and(|x| x.is_empty() || x.starts_with('/'))
            })
        })
    }

    /// Carpeta interna del espacio.
    pub fn carpeta_interna(&self) -> &Path {
        &self.carpeta_interna
    }

    /// Da de alta el contenido inicial con los lotes que lleguen por `lotes`, hasta que el
    /// emisor se cierre. Bloquea hasta terminar.
    pub fn alta_inicial(&self, lotes: Receiver<Lote>) -> Result<ResumenAlta, String> {
        let (respuesta, rx) = mpsc::channel();
        self.tx
            .as_ref()
            .ok_or("la cola está cerrada")?
            .send(Peticion::AltaInicial { lotes, respuesta })
            .map_err(|_| "el escritor del espacio no responde".to_string())?;
        rx.recv()
            .map_err(|_| "el escritor del espacio se detuvo".to_string())?
    }
}

impl Cola {
    /// Guarda las reglas del espacio (sustituyen a las que había) y aplica lo que cambie en
    /// la lista (`D-54`): lo que pasa a ignorarse sale sin ir a la papelera y conservando su
    /// historial; lo que deja de ignorarse vuelve. Si cambia algo, es una operación con su
    /// revisión, su `op_id` y su registro.
    pub fn cambiar_reglas(&self, reglas: Vec<Regla>) -> Result<CambioReglas, String> {
        let (respuesta, rx) = mpsc::channel();
        self.tx
            .as_ref()
            .ok_or("la cola está cerrada")?
            .send(Peticion::Reglas { reglas, respuesta })
            .map_err(|_| "el escritor del espacio no responde".to_string())?;
        rx.recv()
            .map_err(|_| "el escritor del espacio se detuvo".to_string())?
    }

    /// Añade a la lista lo que llegue por `lotes` (leído del disco bajo la carpeta `desde`,
    /// que ya está en la lista) y no estuviera: lo de una carpeta que deja de ignorarse.
    /// Devuelve cuántos elementos entraron.
    pub fn incorporar(&self, desde: &str, lotes: Receiver<Lote>) -> Result<u64, String> {
        let (respuesta, rx) = mpsc::channel();
        self.tx
            .as_ref()
            .ok_or("la cola está cerrada")?
            .send(Peticion::Incorporar {
                desde: desde.to_string(),
                lotes,
                respuesta,
            })
            .map_err(|_| "el escritor del espacio no responde".to_string())?;
        rx.recv()
            .map_err(|_| "el escritor del espacio se detuvo".to_string())?
    }
}

impl Cola {
    /// Aplica un grupo de cambios vistos en el disco (hasta 500, ARQ 6.4.1): una revisión y
    /// una transacción. Ver [`crate::reconciliar`].
    ///
    /// # Errors
    ///
    /// Si el escritor no responde, o los de SQLite y el almacén.
    pub fn aplicar_disco(&self, cambios: Vec<CambioDisco>) -> Result<ResumenDisco, String> {
        self.aplicar_con(cambios, false)
    }

    /// Como [`Cola::aplicar_disco`], para lo que alguien acaba de hacer en la ventana y está
    /// esperando (renombrar, mover, carpeta nueva): va delante del trabajo de fondo (`D-94`).
    ///
    /// # Errors
    ///
    /// Los de [`Cola::aplicar_disco`].
    pub fn organizar(&self, cambios: Vec<CambioDisco>) -> Result<ResumenDisco, String> {
        self.aplicar_con(cambios, true)
    }

    fn aplicar_con(
        &self,
        cambios: Vec<CambioDisco>,
        usuario: bool,
    ) -> Result<ResumenDisco, String> {
        // Ni lo que falta es un borrado ni lo distinto es una versión, si es otra carpeta.
        if !cambios.is_empty() && !self.raiz_presente() {
            return Err(SIN_RAIZ.into());
        }
        let (respuesta, rx) = mpsc::channel();
        self.tx
            .as_ref()
            .ok_or("la cola está cerrada")?
            .send(Peticion::Disco {
                cambios,
                usuario,
                respuesta,
            })
            .map_err(|_| "el escritor del espacio no responde".to_string())?;
        rx.recv()
            .map_err(|_| "el escritor del espacio se detuvo".to_string())?
    }

    /// Deshacer una carpeta nueva (HU-1.23, `D-84`): ya se quitó del disco, vacía; aquí se
    /// envía a la papelera de la lista (`deleted = 1`), con su revisión y una entrada
    /// «borrar» en el registro. Devuelve la revisión.
    ///
    /// # Errors
    ///
    /// Si el escritor no responde, la carpeta no está vacía en la lista, o los de SQLite.
    pub fn quitar_carpeta_nueva(&self, file_id: [u8; 16], ruta: &str) -> Result<i64, String> {
        let (respuesta, rx) = mpsc::channel();
        self.tx
            .as_ref()
            .ok_or("la cola está cerrada")?
            .send(Peticion::QuitarCarpeta {
                file_id,
                ruta: ruta.to_string(),
                respuesta,
            })
            .map_err(|_| "el escritor del espacio no responde".to_string())?;
        rx.recv()
            .map_err(|_| "el escritor del espacio se detuvo".to_string())?
    }

    /// Guarda las líneas añadidas y quitadas de unas versiones de texto (`version_id`, más,
    /// menos), calculadas fuera de la cola al abrir el historial (ARQ 6.3, ESC-23). No es una
    /// revisión: es un dato derivado que se podría volver a calcular.
    ///
    /// # Errors
    ///
    /// Si el escritor no responde, o los de SQLite.
    pub fn anotar_cifras(&self, cifras: Vec<(i64, u64, u64)>) -> Result<(), String> {
        if cifras.is_empty() {
            return Ok(());
        }
        let (respuesta, rx) = mpsc::channel();
        self.tx
            .as_ref()
            .ok_or("la cola está cerrada")?
            .send(Peticion::Cifras { cifras, respuesta })
            .map_err(|_| "el escritor del espacio no responde".to_string())?;
        rx.recv()
            .map_err(|_| "el escritor del espacio se detuvo".to_string())?
    }

    /// Con `true`, los grupos de cambios de origen `disco` se confirman con
    /// `synchronous=NORMAL` (sin forzar el WAL a disco en cada transacción): si se va la luz
    /// se pueden perder los últimos, pero la base queda bien y la siguiente lectura de la
    /// carpeta los vuelve a ver (ARQ 6.4.1). El resto, siempre con `FULL`. Lo decide el
    /// usuario con las medidas del set E (TT-0.11).
    /// Restaura la v`desde` de un archivo (HU-1.17, `D-69`): `temporal` ya tiene su contenido
    /// ([`preparar_temporal`]) junto al archivo, en la carpeta compartida de raíz `raiz`. Si
    /// el archivo está en uso, queda pendiente en el diario ([`Restauracion::EnUso`]).
    ///
    /// # Errors
    ///
    /// Si la versión no se conserva, el archivo ya no existe o falla el disco o SQLite.
    pub fn restaurar(
        &self,
        file_id: [u8; 16],
        desde: i64,
        raiz: &Path,
        temporal: &Path,
    ) -> Result<Restauracion, String> {
        let (respuesta, rx) = mpsc::channel();
        self.tx
            .as_ref()
            .ok_or("la cola está cerrada")?
            .send(Peticion::Restaurar {
                file_id,
                desde,
                raiz: raiz.to_path_buf(),
                temporal: temporal.to_path_buf(),
                respuesta,
            })
            .map_err(|_| "el escritor del espacio no responde".to_string())?;
        rx.recv()
            .map_err(|_| "el escritor del espacio se detuvo".to_string())?
    }

    /// Cancela la restauración pendiente de un archivo (A-13). `false` si no había.
    ///
    /// # Errors
    ///
    /// Si el escritor no responde, o los de SQLite.
    pub fn cancelar_restauracion(&self, file_id: [u8; 16]) -> Result<bool, String> {
        let (respuesta, rx) = mpsc::channel();
        self.tx
            .as_ref()
            .ok_or("la cola está cerrada")?
            .send(Peticion::CancelarRestauracion { file_id, respuesta })
            .map_err(|_| "el escritor del espacio no responde".to_string())?;
        rx.recv()
            .map_err(|_| "el escritor del espacio se detuvo".to_string())?
    }

    /// Pone el estado en el disco de unos archivos (`en_uso`, `cambia_sin_parar`, `ok`) sin
    /// tocar lo demás (HU-1.25). No es una revisión.
    ///
    /// # Errors
    ///
    /// Si el escritor no responde, o los de SQLite.
    pub fn marcar_estado(&self, estados: Vec<([u8; 16], &'static str)>) -> Result<(), String> {
        if estados.is_empty() {
            return Ok(());
        }
        let (respuesta, rx) = mpsc::channel();
        self.tx
            .as_ref()
            .ok_or("la cola está cerrada")?
            .send(Peticion::Estados { estados, respuesta })
            .map_err(|_| "el escritor del espacio no responde".to_string())?;
        rx.recv()
            .map_err(|_| "el escritor del espacio se detuvo".to_string())?
    }

    /// Guarda un ajuste de la carpeta que no cambia la lista ([`Ajuste`]; set H). No es una
    /// revisión.
    ///
    /// # Errors
    ///
    /// Si el escritor no responde, si el valor está fuera de sus límites, o los de SQLite.
    pub fn ajustar(&self, ajuste: Ajuste) -> Result<(), String> {
        let (respuesta, rx) = mpsc::channel();
        self.tx
            .as_ref()
            .ok_or("la cola está cerrada")?
            .send(Peticion::Ajuste { ajuste, respuesta })
            .map_err(|_| "el escritor del espacio no responde".to_string())?;
        rx.recv()
            .map_err(|_| "el escritor del espacio se detuvo".to_string())?
    }

    /// Guarda un punto de control ya firmado ([`crate::puntos`]; set I, HU-1.37). No es una
    /// revisión. Devuelve su `checkpoint_id` (el que ya había, si cubría lo mismo).
    ///
    /// # Errors
    ///
    /// Si el escritor no responde, si el punto ya no corresponde al registro, o los de
    /// SQLite.
    pub fn guardar_punto(&self, punto: PuntoFirmado) -> Result<i64, String> {
        let (respuesta, rx) = mpsc::channel();
        self.tx
            .as_ref()
            .ok_or("la cola está cerrada")?
            .send(Peticion::Punto {
                punto: Box::new(punto),
                respuesta,
            })
            .map_err(|_| "el escritor del espacio no responde".to_string())?;
        rx.recv()
            .map_err(|_| "el escritor del espacio se detuvo".to_string())?
    }

    fn ejecutar<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Escritor) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let (respuesta, rx) = mpsc::channel();
        self.tx
            .as_ref()
            .ok_or("la cola está cerrada")?
            .send(Peticion::Ejecutar(Box::new(move |e| {
                let _ = respuesta.send(f(e));
            })))
            .map_err(|_| "el escritor del espacio no responde".to_string())?;
        rx.recv()
            .map_err(|_| "el escritor del espacio se detuvo".to_string())?
    }

    /// «Arreglar» de la comprobación de coherencia (HU-1.42): olvida lo que se sabía del
    /// disco de estos archivos (su fecha pasa a -1), para que el reconciliador los vuelva a
    /// leer aunque su tamaño y su fecha digan que no cambiaron: lo que hay en el disco manda.
    /// No crea revisión.
    ///
    /// # Errors
    ///
    /// Si el escritor no responde, o los de SQLite.
    pub fn olvidar_disco(&self, ids: Vec<[u8; 16]>) -> Result<(), String> {
        self.ejecutar(move |e| {
            let t = e.alm.conexion().transaction().map_err(|x| x.to_string())?;
            for id in &ids {
                t.execute(
                    "UPDATE disk_state SET mtime_ns = -1, status = 'ok' WHERE file_id = ?1",
                    params![&id[..]],
                )
                .map_err(|x| x.to_string())?;
            }
            t.commit().map_err(|x| x.to_string())
        })
    }

    /// Aplica cambios que ha hecho el usuario desde la app (añadir, set M): como
    /// [`Cola::aplicar_disco`], pero de origen `interfaz`.
    ///
    /// # Errors
    ///
    /// Los del almacén o si el escritor no responde.
    pub fn aplicar_local(&self, cambios: Vec<CambioDisco>) -> Result<ResumenDisco, String> {
        self.ejecutar(move |e| e.aplicar_local(cambios).map_err(|x| x.to_string()))
    }

    /// Sustituye un texto o documento por lo que hay en `temporal` (en su misma carpeta, ya
    /// leído: `hecho`), como su versión siguiente (`D-87`). El temporal se usa o se borra.
    ///
    /// # Errors
    ///
    /// Si el archivo ya no está en la lista, no se puede conservar la versión que había, o los
    /// del disco y el almacén. Lo que había queda como estaba.
    pub fn sustituir_version(
        &self,
        file_id: [u8; 16],
        raiz: &Path,
        temporal: &Path,
        hecho: Indexado,
        fs_id: Option<u64>,
    ) -> Result<Sustituido, String> {
        let (raiz, temporal) = (raiz.to_path_buf(), temporal.to_path_buf());
        self.ejecutar(move |e| {
            e.sustituir_version(&file_id, &raiz, &temporal, hecho, fs_id)
                .map_err(|x| x.to_string())
        })
    }

    /// Apunta una intención en el diario (`intents`, paso 0). Devuelve su número.
    ///
    /// # Errors
    ///
    /// Si el escritor no responde, o los de SQLite.
    pub fn apuntar_intencion(
        &self,
        kind: &str,
        file_id: Option<[u8; 16]>,
        payload: Vec<u8>,
    ) -> Result<i64, String> {
        let kind = kind.to_string();
        self.ejecutar(move |e| {
            e.apuntar_intencion(&kind, file_id, &payload)
                .map_err(|x| x.to_string())
        })
    }

    /// Quita una intención del diario.
    ///
    /// # Errors
    ///
    /// Si el escritor no responde, o los de SQLite.
    pub fn quitar_intencion(&self, intento: i64) -> Result<(), String> {
        self.ejecutar(move |e| {
            e.alm
                .conexion()
                .execute("DELETE FROM intents WHERE intent_id = ?1", params![intento])
                .map(|_| ())
                .map_err(|x| x.to_string())
        })
    }

    /// Envía a la papelera desde la app (set K, HU-1.26): `cuales` (archivo o carpeta y su
    /// ruta) ya están en la papelera del sistema; `enlazados`, los archivos sin copia a los
    /// que se hizo un enlace en `whole\` para poder recuperarlos. Una revisión; devuelve cuál.
    ///
    /// # Errors
    ///
    /// Si ninguno sigue en la carpeta, el escritor no responde o los de SQLite.
    pub fn enviar_a_papelera(
        &self,
        cuales: Vec<([u8; 16], String)>,
        enlazados: Vec<crate::papelera::SinCopia>,
    ) -> Result<i64, String> {
        self.ejecutar(move |e| {
            e.enviar_a_papelera(&cuales, &enlazados)
                .map_err(|x| x.to_string())
        })
    }

    /// Anota una restauración de la papelera ([`crate::papelera::restaurar`]). Devuelve la
    /// revisión.
    ///
    /// # Errors
    ///
    /// Si ya no está en la papelera, el escritor no responde o los de SQLite.
    pub fn restaurar_de_papelera(&self, a: crate::papelera::Anotar) -> Result<i64, String> {
        self.ejecutar(move |e| e.restaurar_de_papelera(&a).map_err(|x| x.to_string()))
    }

    /// Lo restaurado no se pudo colocar en el disco: vuelve a la papelera.
    ///
    /// # Errors
    ///
    /// Si el escritor no responde, o los de SQLite.
    pub fn deshacer_restauracion(
        &self,
        file_id: [u8; 16],
        ruta: String,
        nuevas: Vec<([u8; 16], String)>,
    ) -> Result<i64, String> {
        self.ejecutar(move |e| {
            e.deshacer_restauracion(&file_id, &ruta, &nuevas)
                .map_err(|x| x.to_string())
        })
    }

    /// Lo restaurado ya está en su sitio: cierra la intención (ver
    /// [`crate::papelera::restaurar`]).
    ///
    /// # Errors
    ///
    /// Si el escritor no responde, o los de SQLite.
    pub fn terminar_restauracion(&self, intento: i64, file_id: [u8; 16]) -> Result<(), String> {
        self.ejecutar(move |e| {
            e.terminar_restauracion(intento, &file_id)
                .map_err(|x| x.to_string())
        })
    }

    /// Protege unos archivos o carpetas, o les quita la protección (HU-1.38;
    /// [`crate::proteccion`]). Devuelve cuántos cambian.
    ///
    /// # Errors
    ///
    /// Si alguno ya no está, el escritor no responde o los de SQLite.
    pub fn proteger(&self, cuales: Vec<[u8; 16]>, si: bool) -> Result<u64, String> {
        self.ejecutar(move |e| e.proteger(&cuales, si).map_err(|x| x.to_string()))
    }

    /// Marca la carpeta compartida como archivada («dejar de compartir», HU-1.11) o la vuelve
    /// a poner en marcha, con su entrada en el registro. No toca los archivos ni el historial.
    ///
    /// # Errors
    ///
    /// Si el escritor no responde, o los de SQLite.
    pub fn archivar(&self, si: bool) -> Result<(), String> {
        self.ejecutar(move |e| e.archivar(si).map_err(|x| x.to_string()))
    }

    /// Al volver a compartirla o al cambiar de sitio: su nombre visible, la ruta donde está
    /// ahora, el identificador de esa carpeta en el sistema de archivos y el de su disco.
    ///
    /// # Errors
    ///
    /// Si el escritor no responde, o los de SQLite.
    pub fn situar(
        &self,
        nombre: &str,
        raiz: &Path,
        fs_id: Option<u64>,
        volumen: Option<&str>,
    ) -> Result<(), String> {
        let (nombre, raiz) = (nombre.to_string(), raiz.display().to_string());
        let volumen = volumen.map(str::to_string);
        self.ejecutar(move |e| {
            e.alm
                .conexion()
                .execute(
                    "UPDATE space SET name = ?1, root_path_last = ?2,
                            root_folder_fs_id = coalesce(?3, root_folder_fs_id),
                            root_volume_id = coalesce(?4, root_volume_id)",
                    params![
                        nombre,
                        raiz,
                        fs_id.map(|f| f.to_be_bytes().to_vec()),
                        volumen
                    ],
                )
                .map(|_| ())
                .map_err(|x| x.to_string())
        })
    }

    /// Activa el freno de cambios masivos con `numero` archivos en 5 minutos, contando desde
    /// `desde_ms`; con 0, lo desactiva (HU-1.39, `D-44`).
    ///
    /// # Errors
    ///
    /// Si el escritor no responde, o los de SQLite.
    pub fn poner_freno(&self, numero: u32, desde_ms: i64) -> Result<(), String> {
        self.ejecutar(move |e| e.poner_freno(numero, desde_ms).map_err(|x| x.to_string()))
    }

    /// Cierra una ráfaga del freno. `false` si ya estaba decidida.
    ///
    /// # Errors
    ///
    /// Si el escritor no responde, o los de SQLite.
    pub fn decidir_freno(&self, evento: i64, d: Decision) -> Result<bool, String> {
        self.ejecutar(move |e| e.decidir_freno(evento, d).map_err(|x| x.to_string()))
    }

    /// Con `true`, los cambios de origen disco se confirman con `synchronous=NORMAL`.
    pub fn sincronia_disco_normal(&self, normal: bool) {
        if let Some(tx) = self.tx.as_ref() {
            let _ = tx.send(Peticion::Sincronia { normal });
        }
    }
}

impl Drop for Cola {
    fn drop(&mut self) {
        // Antes que el escritor: así es él quien cierra la base.
        self.volcado.take();
        self.tx.take();
        if let Some(h) = self.hilo.take() {
            let _ = h.join();
        }
    }
}

/// Archivo, tamaño, fecha, identificador y estado, para `disk_state`.
type EstadoDisco = ([u8; 16], i64, i64, Option<u64>, &'static str);

/// La carpeta de la lista en `ruta` (relativa, con `/`; `""` es la raíz), buscando cada
/// nombre primero tal cual y si no por su clave (P-14).
pub(crate) fn carpeta_de_ruta(
    t: &Connection,
    raiz: [u8; 16],
    ruta: &str,
) -> rusqlite::Result<Option<[u8; 16]>> {
    let mut actual = raiz;
    for c in ruta.split('/').filter(|c| !c.is_empty()) {
        let id: Option<Vec<u8>> = t
            .query_row(
                "SELECT file_id FROM entries
                  WHERE parent_id = ?1 AND name_key = ?2 AND deleted = 0 AND kind = 'carpeta'
                  ORDER BY name = ?3 DESC, shareable DESC LIMIT 1",
                params![&actual[..], nombres::clave(c), c],
                |f| f.get(0),
            )
            .optional()?;
        match id {
            Some(id) => actual = id16(id)?,
            None => return Ok(None),
        }
    }
    Ok(Some(actual))
}

/// El motivo por el que `nombre` no vale en la carpeta `padre` (sin contar a `yo`): el del
/// nombre, o un choque con otro compartible de la misma clave (`D-84`).
pub(crate) fn problema_en(
    t: &Connection,
    padre: &[u8; 16],
    nombre: &str,
    yo: &[u8; 16],
) -> rusqlite::Result<Option<&'static str>> {
    if let Some(p) = nombres::codigo_de_problema(nombre) {
        return Ok(Some(p));
    }
    let otro: bool = t.query_row(
        "SELECT EXISTS (SELECT 1 FROM entries
                         WHERE parent_id = ?1 AND name_key = ?2 AND deleted = 0
                           AND shareable = 1 AND file_id <> ?3)",
        params![&padre[..], nombres::clave(nombre), &yo[..]],
        |f| f.get(0),
    )?;
    Ok(otro.then_some(nombres::CHOQUE))
}

/// Si en `padre` quedan entradas marcadas como choque con la clave `clave` y ya no hay
/// ninguna compartible con ella (se fue la que lo era), la más antigua deja de chocar.
pub(crate) fn revisar_choques(
    t: &Connection,
    padre: &[u8; 16],
    clave: &str,
) -> rusqlite::Result<()> {
    let hay: bool = t.query_row(
        "SELECT EXISTS (SELECT 1 FROM entries
                         WHERE parent_id = ?1 AND name_key = ?2 AND deleted = 0 AND shareable = 1)",
        params![&padre[..], clave],
        |f| f.get(0),
    )?;
    if hay {
        return Ok(());
    }
    let primera: Option<(Vec<u8>, String)> = t
        .query_row(
            "SELECT file_id, name FROM entries
              WHERE parent_id = ?1 AND name_key = ?2 AND deleted = 0 AND name_problem = 'choque'
              ORDER BY file_id LIMIT 1",
            params![&padre[..], clave],
            |f| Ok((f.get(0)?, f.get(1)?)),
        )
        .optional()?;
    if let Some((id, nombre)) = primera {
        let p = nombres::codigo_de_problema(&nombre);
        t.execute(
            "UPDATE entries SET name_problem = ?2, shareable = ?2 IS NULL WHERE file_id = ?1",
            params![id, p],
        )?;
    }
    Ok(())
}

/// Cambia de carpeta o de nombre una entrada (HU-1.22, HU-1.23) en la revisión `seq`: la
/// lista, su historia (`entry_revs`) y la marca de cambios de las dos carpetas. `hacia` es la
/// ruta nueva, relativa. `false` si la carpeta de destino no está en la lista o si ya estaba
/// ahí con ese nombre.
pub(crate) fn mover_en(
    t: &Connection,
    raiz: [u8; 16],
    file_id: &[u8; 16],
    hacia: &str,
    seq: i64,
) -> rusqlite::Result<bool> {
    let (ruta_padre, nombre) = hacia.rsplit_once('/').unwrap_or(("", hacia));
    let Some(padre) = carpeta_de_ruta(t, raiz, ruta_padre)? else {
        return Ok(false);
    };
    let (padre_antes, nombre_antes, clave_antes, version, borrada): (
        Vec<u8>,
        String,
        String,
        Option<i64>,
        bool,
    ) = t.query_row(
        "SELECT parent_id, name, name_key, current_version_id, deleted FROM entries
          WHERE file_id = ?1",
        params![&file_id[..]],
        |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?, f.get(4)?)),
    )?;
    let padre_antes = id16(padre_antes)?;
    // Lo que estaba en la papelera y vuelve a aparecer en su sitio sale de ella (set K).
    if padre_antes == padre && nombre_antes == nombre && !borrada {
        return Ok(false);
    }
    // Una carpeta no puede ir dentro de sí misma.
    let mut a = padre;
    for _ in 0..4096 {
        if a == *file_id {
            return Ok(false);
        }
        if a == raiz {
            break;
        }
        match t
            .query_row(
                "SELECT parent_id FROM entries WHERE file_id = ?1",
                params![&a[..]],
                |f| f.get::<_, Option<Vec<u8>>>(0),
            )
            .optional()?
            .flatten()
        {
            Some(p) => a = id16(p)?,
            None => break,
        }
    }
    let problema = problema_en(t, &padre, nombre, file_id)?;
    t.execute(
        "UPDATE entries SET parent_id = ?2, name = ?3, name_key = ?4, name_problem = ?5,
                            shareable = ?5 IS NULL, changed_seq = ?6, deleted = 0
          WHERE file_id = ?1",
        params![
            &file_id[..],
            &padre[..],
            nombre,
            nombres::clave(nombre),
            problema,
            seq
        ],
    )?;
    t.execute(
        "UPDATE entries SET children_seq = ?2 WHERE file_id IN (?1, ?3)",
        params![&padre[..], seq, &padre_antes[..]],
    )?;
    t.execute(
        "UPDATE entry_revs SET seq_to = ?2 WHERE file_id = ?1 AND seq_to IS NULL",
        params![&file_id[..], seq],
    )?;
    t.execute(
        "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, version_id, deleted)
         VALUES (?1, ?2, ?3, ?4, ?5, 0)",
        params![&file_id[..], seq, &padre[..], nombre, version],
    )?;
    // Lo que chocaba con el nombre que se fue puede dejar de chocar.
    revisar_choques(t, &padre_antes, &clave_antes)?;
    Ok(true)
}

/// Id, padre, ruta relativa, si es carpeta y si está ignorada.
type EntradaConRuta = ([u8; 16], [u8; 16], String, bool, bool);

/// Quién hace una operación, para el registro.
struct Autor<'a> {
    space_id: &'a [u8; 16],
    equipo: &'a [u8; 32],
    device_no: i64,
}

/// D-59: de un documento, las `space.binary_versions_kept` últimas versiones con contenido.
/// Las anteriores pasan a `storage = 'none'` (con su entrada «purgar») y se quitan sus filas
/// de `contents` que ya nadie usa. Devuelve cuántas y las huellas cuyo archivo de `whole\`
/// hay que borrar después de confirmar.
fn purgar_d59(
    t: &rusqlite::Connection,
    autor: &Autor<'_>,
    file_id: &[u8; 16],
    ruta: &str,
    ahora: i64,
    seq: Option<i64>,
) -> rusqlite::Result<(u64, Vec<[u8; 32]>)> {
    let mut purgadas = 0;
    let mut borrar_whole = Vec::new();
    let quedan: i64 = t.query_row("SELECT binary_versions_kept FROM space", [], |f| f.get(0))?;
    if quedan <= 0 {
        return Ok((0, borrar_whole));
    }
    let mut st = t.prepare_cached(
        "SELECT version_id, content_hash, version_no FROM versions
          WHERE file_id = ?1 AND category = 'binario' AND storage <> 'none'
          ORDER BY version_no DESC LIMIT -1 OFFSET ?2",
    )?;
    let viejas: Vec<(i64, Vec<u8>, i64)> = st
        .query_map(params![&file_id[..], quedan], |f| {
            Ok((f.get(0)?, f.get(1)?, f.get(2)?))
        })?
        .collect::<rusqlite::Result<_>>()?;
    drop(st);
    for (vid, huella, no) in viejas {
        t.execute(
            "UPDATE versions SET storage = 'none' WHERE version_id = ?1",
            params![vid],
        )?;
        let otras: i64 = t.query_row(
            "SELECT count(*) FROM versions WHERE content_hash = ?1 AND storage <> 'none'",
            params![&huella[..]],
            |f| f.get(0),
        )?;
        if otras == 0 {
            let antes: Option<String> = t
                .query_row(
                    "SELECT storage FROM contents WHERE content_hash = ?1",
                    params![&huella[..]],
                    |f| f.get(0),
                )
                .optional()?;
            t.execute(
                "DELETE FROM contents WHERE content_hash = ?1",
                params![&huella[..]],
            )?;
            if antes.as_deref() == Some("whole") {
                if let Ok(h) = <[u8; 32]>::try_from(huella.as_slice()) {
                    borrar_whole.push(h);
                }
            }
        }
        purgadas += 1;
        registro::anotar(
            t,
            autor.space_id,
            &registro::Nueva {
                fecha: ahora,
                device_no: autor.device_no,
                equipo: autor.equipo,
                accion: "purgar",
                file_id: Some(file_id),
                ruta: Some(&format!("{ruta} (v{no})")),
                resultado: "aplicada",
                seq,
            },
        )?;
    }
    Ok((purgadas, borrar_whole))
}

/// `intents.kind` de una incorporación (lo que vuelve al quitar una regla): `step` es la
/// revisión con la que entra y `payload`, la ruta de su carpeta (set L, HU-1.43).
pub const INTENCION_INCORPORAR: &str = "incorporar";

/// Marca de las entradas «purgar» del registro cuyo contenido se cambió fuera de la app sin
/// copia previa: «ruta (vN, sobrescrita)» (HU-1.20).
pub const SOBRESCRITA: &str = "sobrescrita";

/// El único que escribe en `space.sqlite`.
struct Escritor {
    /// El almacén de bloques, dueño de la única conexión que escribe en `space.sqlite`.
    alm: Almacen,
    space_id: [u8; 16],
    raiz: [u8; 16],
    equipo: [u8; 32],
    device_no: i64,
    /// `synchronous=NORMAL` también para las versiones y lo borrado fuera
    /// ([`Cola::sincronia_disco_normal`]); lo que se puede volver a leer va siempre así.
    sincronia_normal: bool,
    /// Lo preparado que está en los paquetes y no en el índice ([`preparados`]).
    escrito: Option<preparados::EnElAire>,
    /// Por qué no se pudo confirmar al tener que atender otra cosa: se dice a quien lo preparó.
    fallo_escrito: Option<String>,
    escritos: u64,
    /// `versions.origin` de lo que entra: `disco`, o `interfaz` mientras dura
    /// [`Escritor::aplicar_local`] (set M).
    origen_nuevo: &'static str,
    /// El freno de cambios masivos (set P, HU-1.39); `None`, desactivado.
    freno: Option<crate::freno::Vigilante>,
    numero_freno: u32,
}

/// Un error con su explicación, para devolverlo por el mismo camino que los de SQLite.
fn fallo(m: &str) -> rusqlite::Error {
    rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_ABORT),
        Some(m.to_string()),
    )
}

fn id16(v: Vec<u8>) -> rusqlite::Result<[u8; 16]> {
    v.try_into().map_err(|_| {
        rusqlite::Error::InvalidColumnType(0, "id".into(), rusqlite::types::Type::Blob)
    })
}

impl Escritor {
    fn nuevo(mut alm: Almacen, equipo: [u8; 32]) -> Result<Self, espacio::ErrorEspacio> {
        let conn = alm.conexion();
        // Del diario se encarga `volcado`.
        conn.query_row("PRAGMA wal_autocheckpoint = 0", [], |_| Ok(()))?;
        conn.query_row(
            &format!("PRAGMA journal_size_limit = {}", volcado::LIMITE),
            [],
            |_| Ok(()),
        )?;
        let (space_id, raiz): ([u8; 16], [u8; 16]) =
            conn.query_row("SELECT space_id, root_file_id FROM space", [], |r| {
                Ok((id16(r.get(0)?)?, id16(r.get(1)?)?))
            })?;
        // Este equipo en la tabla de dispositivos del espacio (lo pone `crear` como el 1).
        let device_no: i64 = match conn
            .query_row(
                "SELECT device_no FROM devices WHERE device_id = ?1",
                params![&equipo[..]],
                |r| r.get(0),
            )
            .optional()?
        {
            Some(n) => n,
            None => {
                conn.execute(
                    "INSERT INTO devices (device_id) VALUES (?1)",
                    params![&equipo[..]],
                )?;
                conn.last_insert_rowid()
            }
        };
        Ok(Self {
            alm,
            space_id,
            raiz,
            equipo,
            device_no,
            sincronia_normal: false,
            escrito: None,
            fallo_escrito: None,
            escritos: 0,
            origen_nuevo: "disco",
            freno: None,
            numero_freno: 0,
        })
    }

    fn alta_inicial(&mut self, lotes: &Receiver<Lote>) -> rusqlite::Result<ResumenAlta> {
        let abierta: Option<i64> = self
            .alm
            .conexion()
            .query_row(
                "SELECT intent_id FROM intents WHERE kind = ?1",
                params![INTENCION_ALTA],
                |r| r.get(0),
            )
            .optional()?;
        let Some(intencion) = abierta else {
            return Err(fallo("el alta inicial de este espacio ya terminó"));
        };
        let op_id = uuid7();
        // Si un alta anterior se cortó, se continúa: lo que ya entró (lotes completos, cada
        // uno en su transacción) se reconoce por carpeta y nombre y no se duplica. No se
        // puede borrar: `versions` y `entry_revs` son de solo añadir (esquema).
        let mut rutas = self.rutas_ya_dadas_de_alta()?;
        let mut r = ResumenAlta {
            archivos: 0,
            carpetas: 0,
            bytes: 0,
            nombres_repetidos: 0,
            seq: 1,
            op_id,
            lotes: 0,
        };
        for lote in lotes {
            let lote = lote.map_err(|e| fallo(&format!("no se pudo leer la carpeta: {e}")))?;
            self.lote_de_alta(&lote, &mut rutas, &mut r, 1)?;
            r.lotes += 1;
            crate::fallos::punto("alta-lote");
        }
        crate::fallos::punto("alta-antes-de-cerrar");
        // Cierre: una sola revisión, la 1, con su operación y su entrada en el registro.
        // Los recuentos salen de la base: incluyen lo que entró antes de un corte.
        let (archivos, carpetas, bytes): (i64, i64, i64) = self.alm.conexion().query_row(
            "SELECT coalesce(sum(e.kind = 'archivo'), 0),
                    coalesce(sum(e.kind = 'carpeta' AND e.parent_id IS NOT NULL), 0),
                    coalesce(sum(v.size), 0)
               FROM entries e LEFT JOIN versions v ON v.version_id = e.current_version_id
              WHERE e.deleted = 0 AND e.excluded = 0",
            [],
            |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)),
        )?;
        r.archivos = u64::try_from(archivos).unwrap_or(0);
        r.carpetas = u64::try_from(carpetas).unwrap_or(0);
        r.bytes = u64::try_from(bytes).unwrap_or(0);
        r.nombres_repetidos = u64::try_from(self.alm.conexion().query_row(
            "SELECT count(*) FROM entries WHERE shareable = 0",
            [],
            |f| f.get::<_, i64>(0),
        )?)
        .unwrap_or(0);
        let t = self.alm.conexion().transaction()?;
        t.execute(
            "UPDATE entries SET children_seq = 1
              WHERE file_id IN (SELECT DISTINCT parent_id FROM entries WHERE parent_id IS NOT NULL)",
            [],
        )?;
        t.execute("UPDATE space SET seq = 1", [])?;
        let contador: i64 = t.query_row(
            "SELECT coalesce(max(author_counter), 0) + 1 FROM applied_ops WHERE device_no = ?1",
            params![self.device_no],
            |f| f.get(0),
        )?;
        let propuesta = Mapa::nuevo()
            .con(0, Valor::Texto("atmosphere-op-local-v1".into()))
            .con(1, Valor::Texto("alta_inicial".into()))
            .con(2, Valor::Bytes(self.space_id.to_vec()))
            .con(3, Valor::Bytes(op_id.to_vec()))
            .con(4, Valor::Entero(r.archivos))
            .con(5, Valor::Entero(r.carpetas))
            .codificar();
        let ahora = ahora_ms();
        t.execute(
            "INSERT INTO applied_ops (device_no, op_id, author_counter, proposal_hash, result,
                                      result_detail, assigned_file_id, seq, applied_at)
             VALUES (?1, ?2, ?3, ?4, 'aplicada', ?5, ?6, 1, ?7)",
            params![
                self.device_no,
                &op_id[..],
                contador,
                &sha256(&propuesta)[..],
                format!(
                    "alta inicial: {} archivos, {} carpetas",
                    r.archivos, r.carpetas
                ),
                &self.raiz[..],
                ahora
            ],
        )?;
        let nombre: String = t.query_row("SELECT name FROM space", [], |f| f.get(0))?;
        registro::anotar(
            &t,
            &self.space_id,
            &registro::Nueva {
                fecha: ahora,
                device_no: self.device_no,
                equipo: &self.equipo,
                accion: "crear",
                file_id: Some(&self.raiz),
                ruta: Some(&nombre),
                resultado: "aplicada",
                seq: Some(1),
            },
        )?;
        t.execute(
            "DELETE FROM intents WHERE intent_id = ?1",
            params![intencion],
        )?;
        t.commit()?;
        Ok(r)
    }

    /// Lo preparado por la indexación, en un lote del almacén y una transacción.
    /// Todas las entradas activas (sin la raíz): id, padre, ruta, si es carpeta y si está
    /// ignorada.
    fn entradas_con_ruta(&mut self) -> rusqlite::Result<Vec<EntradaConRuta>> {
        let raiz = self.raiz;
        let conn = self.alm.conexion();
        let mut st = conn.prepare(&format!(
            "{}
             SELECT file_id, parent_id, name, kind = 'carpeta', excluded FROM entries
              WHERE file_id NOT IN ocultas AND parent_id IS NOT NULL",
            crate::papelera::VIVAS
        ))?;
        let filas = st
            .query_map([], |f| {
                Ok((
                    id16(f.get(0)?)?,
                    id16(f.get(1)?)?,
                    f.get::<_, String>(2)?,
                    f.get::<_, bool>(3)?,
                    f.get::<_, bool>(4)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let por_id: HashMap<[u8; 16], (&[u8; 16], &str)> =
            filas.iter().map(|f| (f.0, (&f.1, f.2.as_str()))).collect();
        let ruta_de = |id: [u8; 16]| -> String {
            let mut partes = Vec::new();
            let mut actual = id;
            while actual != raiz {
                let Some((padre, nombre)) = por_id.get(&actual) else {
                    break;
                };
                partes.push(*nombre);
                actual = **padre;
            }
            partes.reverse();
            partes.join("/")
        };
        Ok(filas
            .iter()
            .map(|f| (f.0, f.1, ruta_de(f.0), f.3, f.4))
            .collect())
    }

    /// Sustituye las reglas y aplica lo que cambie en la lista (`D-54`).
    fn cambiar_reglas(&mut self, nuevas: &[Regla]) -> Result<CambioReglas, ErrorAlmacen> {
        let mut vistos = std::collections::HashSet::new();
        for r in nuevas {
            reglas::validar_patron(&r.patron).map_err(ErrorAlmacen::Parametros)?;
            if !vistos.insert(r.patron.to_lowercase()) {
                return Err(ErrorAlmacen::Parametros(format!(
                    "La regla «{}» está repetida.",
                    r.patron
                )));
            }
        }
        let entradas = self.entradas_con_ruta()?;
        let raiz = self.raiz;
        // Antes y después: ignorada o no.
        let antes: HashMap<[u8; 16], bool> = entradas.iter().map(|e| (e.0, e.4)).collect();
        let despues: HashMap<[u8; 16], bool> = entradas
            .iter()
            .map(|e| {
                (
                    e.0,
                    reglas::politica(nuevas, &e.2, e.3).0 == Politica::Excluir,
                )
            })
            .collect();
        let tope = |estado: &HashMap<[u8; 16], bool>, id: &[u8; 16], padre: &[u8; 16]| {
            estado[id] && (*padre == raiz || !estado.get(padre).copied().unwrap_or(false))
        };
        let mut cambio = CambioReglas::default();
        let mut retirar = Vec::new();
        let mut devolver = Vec::new();
        for (id, padre, ruta, carpeta, _) in &entradas {
            if antes[id] != despues[id] {
                cambio.afectados += 1;
            }
            let era = tope(&antes, id, padre);
            let sera = tope(&despues, id, padre);
            if sera && !era {
                retirar.push((*id, ruta.clone()));
            } else if era && !sera {
                devolver.push((*id, ruta.clone(), *carpeta));
            }
        }
        let seq_actual: i64 = self
            .alm
            .conexion()
            .query_row("SELECT seq FROM space", [], |f| f.get(0))?;
        let seq = seq_actual + 1;
        let hay_cambios = cambio.afectados > 0 || !retirar.is_empty() || !devolver.is_empty();
        let op_id = uuid7();
        let ahora = ahora_ms();
        let space_id = self.space_id;
        let equipo = self.equipo;
        let device_no = self.device_no;
        let t = self.alm.conexion().transaction()?;
        t.execute("DELETE FROM rules", [])?;
        {
            let mut ins = t.prepare(
                "INSERT INTO rules (position, pattern, policy, source, burst_threshold)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for (i, r) in nuevas.iter().enumerate() {
                ins.execute(params![
                    i64::try_from(i).unwrap_or(i64::MAX),
                    r.patron,
                    r.politica.columna(),
                    r.origen.columna(),
                    r.rafaga
                ])?;
            }
        }
        if hay_cambios {
            let mut marcar = t.prepare("UPDATE entries SET excluded = ?2 WHERE file_id = ?1")?;
            for (id, ..) in &entradas {
                if antes[id] != despues[id] {
                    marcar.execute(params![&id[..], i64::from(despues[id])])?;
                }
            }
            // En la historia y para los miembros, solo cambian las de más arriba.
            let mut cerrar = t.prepare(
                "UPDATE entry_revs SET seq_to = ?2 WHERE file_id = ?1 AND seq_to IS NULL",
            )?;
            let mut abrir = t.prepare(
                "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, version_id, deleted)
                 SELECT file_id, ?2, parent_id, name, current_version_id, ?3 FROM entries
                  WHERE file_id = ?1",
            )?;
            let mut tocar = t.prepare("UPDATE entries SET changed_seq = ?2 WHERE file_id = ?1")?;
            let mut padre = t.prepare(
                "UPDATE entries SET children_seq = ?2
                  WHERE file_id = (SELECT parent_id FROM entries WHERE file_id = ?1)",
            )?;
            for (id, ruta, deleted) in retirar
                .iter()
                .map(|(i, r)| (i, r, 1))
                .chain(devolver.iter().map(|(i, r, _)| (i, r, 0)))
            {
                cerrar.execute(params![&id[..], seq])?;
                abrir.execute(params![&id[..], seq, deleted])?;
                tocar.execute(params![&id[..], seq])?;
                padre.execute(params![&id[..], seq])?;
                registro::anotar(
                    &t,
                    &space_id,
                    &registro::Nueva {
                        fecha: ahora,
                        device_no,
                        equipo: &equipo,
                        accion: if deleted == 1 { "retirar" } else { "restaurar" },
                        file_id: Some(id),
                        ruta: Some(ruta),
                        resultado: "aplicada",
                        seq: Some(seq),
                    },
                )?;
            }
            // Lo que vuelve y nunca se llegó a leer (ignorado al crear) queda por preparar.
            t.execute(
                &format!(
                    "{}
                 UPDATE disk_state SET status = 'indexando'
                  WHERE file_id IN (SELECT e.file_id FROM entries e
                                      JOIN versions v ON v.version_id = e.current_version_id
                                     WHERE e.excluded = 0 AND e.deleted = 0
                                       AND v.content_hash IS NULL
                                       AND e.file_id NOT IN ocultas)
                    AND status = 'ok'",
                    crate::papelera::VIVAS
                ),
                [],
            )?;
            let hash = sha256(
                &Mapa::nuevo()
                    .con(0, Valor::Texto("atmosphere-op-local-v1".into()))
                    .con(1, Valor::Texto("reglas".into()))
                    .con(2, Valor::Bytes(space_id.to_vec()))
                    .con(3, Valor::Bytes(op_id.to_vec()))
                    .codificar(),
            );
            t.execute(
                "INSERT INTO applied_ops (device_no, op_id, author_counter, proposal_hash,
                                          result, seq, applied_at)
                 VALUES (?1, ?2, 0, ?3, 'aplicada', ?4, ?5)",
                params![device_no, &op_id[..], &hash[..], seq, ahora],
            )?;
            t.execute("UPDATE space SET seq = ?1", params![seq])?;
            cambio.seq = Some(seq);
        }
        t.commit()?;
        crate::fallos::punto("reglas-confirmadas");
        cambio.retirados = retirar.len() as u64;
        cambio.devueltos = devolver.len() as u64;
        cambio.por_leer = devolver
            .into_iter()
            .filter(|(_, _, carpeta)| *carpeta)
            .map(|(_, r, _)| r)
            .collect();
        Ok(cambio)
    }

    /// Añade lo que llegue de una carpeta que vuelve (ver [`Cola::incorporar`]).
    fn incorporar(&mut self, desde: &str, lotes: &Receiver<Lote>) -> Result<u64, ErrorAlmacen> {
        let mut rutas = self.rutas_ya_dadas_de_alta()?;
        if !rutas.contains_key(desde) {
            return Err(ErrorAlmacen::Parametros(format!(
                "la carpeta «{desde}» no está en la lista"
            )));
        }
        let seq: i64 = self
            .alm
            .conexion()
            .query_row("SELECT seq FROM space", [], |f| f.get(0))?;
        let seq = seq + 1;
        // HU-1.43: cada lote entra en su transacción con la revisión `seq`, que se cierra al
        // final. Si el proceso muere entre medias, al abrir la cola se cierra con lo que entró
        // (`recuperar_incorporar`): la revisión del espacio nunca se queda por detrás.
        self.alm.conexion().execute(
            "INSERT INTO intents (kind, file_id, step, payload, created_at)
             VALUES (?1, NULL, ?2, ?3, ?4)",
            params![INTENCION_INCORPORAR, seq, desde.as_bytes(), ahora_ms()],
        )?;
        let intento = self.alm.conexion().last_insert_rowid();
        let antes: i64 =
            self.alm
                .conexion()
                .query_row("SELECT count(*) FROM entries", [], |f| f.get(0))?;
        let mut r = ResumenAlta {
            archivos: 0,
            carpetas: 0,
            bytes: 0,
            nombres_repetidos: 0,
            seq,
            op_id: uuid7(),
            lotes: 0,
        };
        for lote in lotes {
            let lote = lote.map_err(ErrorAlmacen::Parametros)?;
            self.lote_de_alta(&lote, &mut rutas, &mut r, seq)?;
            // HU-1.43: un lote dentro, sin la revisión que lo cierra.
            crate::fallos::punto("incorporar-lote");
        }
        let despues: i64 =
            self.alm
                .conexion()
                .query_row("SELECT count(*) FROM entries", [], |f| f.get(0))?;
        let nuevos = u64::try_from(despues - antes).unwrap_or(0);
        self.cerrar_incorporar(intento, desde, seq, nuevos > 0)?;
        Ok(nuevos)
    }

    /// Cierra una incorporación (lo que vuelve al quitar una regla): con algo nuevo, su
    /// revisión (`applied_ops`, `children_seq` de la carpeta, `crear` en el registro y
    /// `space.seq`); y quita la intención.
    fn cerrar_incorporar(
        &mut self,
        intento: i64,
        desde: &str,
        seq: i64,
        hubo: bool,
    ) -> Result<(), ErrorAlmacen> {
        let carpeta = if hubo {
            self.rutas_ya_dadas_de_alta()?.get(desde).copied()
        } else {
            None
        };
        let (space_id, equipo, device_no, op_id) =
            (self.space_id, self.equipo, self.device_no, uuid7());
        let ahora = ahora_ms();
        let t = self.alm.conexion().transaction()?;
        if hubo {
            let hash = sha256(
                &Mapa::nuevo()
                    .con(0, Valor::Texto("atmosphere-op-local-v1".into()))
                    .con(1, Valor::Texto("incorporar".into()))
                    .con(2, Valor::Bytes(space_id.to_vec()))
                    .con(3, Valor::Bytes(op_id.to_vec()))
                    .codificar(),
            );
            t.execute(
                "INSERT INTO applied_ops (device_no, op_id, author_counter, proposal_hash,
                                          result, seq, applied_at)
                 VALUES (?1, ?2, 0, ?3, 'aplicada', ?4, ?5)",
                params![device_no, &op_id[..], &hash[..], seq, ahora],
            )?;
            if let Some(c) = carpeta {
                t.execute(
                    "UPDATE entries SET children_seq = ?2 WHERE file_id = ?1",
                    params![&c[..], seq],
                )?;
            }
            registro::anotar(
                &t,
                &space_id,
                &registro::Nueva {
                    fecha: ahora,
                    device_no,
                    equipo: &equipo,
                    accion: "crear",
                    file_id: carpeta.as_ref(),
                    ruta: Some(desde),
                    resultado: "aplicada",
                    seq: Some(seq),
                },
            )?;
            t.execute("UPDATE space SET seq = ?1", params![seq])?;
        }
        t.execute("DELETE FROM intents WHERE intent_id = ?1", params![intento])?;
        t.commit()?;
        Ok(())
    }

    /// Al abrir: las incorporaciones cortadas (HU-1.43). Lo que entró con la revisión
    /// apuntada se cierra; lo que no llegó a entrar lo encontrará la lectura completa.
    fn recuperar_incorporar(&mut self) -> Result<u64, ErrorAlmacen> {
        let abiertas: Vec<(i64, i64, Vec<u8>)> = self
            .alm
            .conexion()
            .prepare("SELECT intent_id, step, payload FROM intents WHERE kind = ?1")?
            .query_map(params![INTENCION_INCORPORAR], |f| {
                Ok((f.get(0)?, f.get(1)?, f.get(2)?))
            })?
            .collect::<rusqlite::Result<_>>()?;
        let n = abiertas.len() as u64;
        for (intento, seq, desde) in abiertas {
            let desde = String::from_utf8_lossy(&desde).into_owned();
            let (actual, entraron): (i64, i64) = self.alm.conexion().query_row(
                "SELECT (SELECT seq FROM space),
                        (SELECT count(*) FROM entries WHERE created_seq = ?1)",
                params![seq],
                |f| Ok((f.get(0)?, f.get(1)?)),
            )?;
            // Solo si nada ha usado esa revisión después (siempre, al abrir la cola).
            let hubo = entraron > 0 && actual < seq;
            self.cerrar_incorporar(intento, &desde, seq, hubo)?;
        }
        Ok(n)
    }

    fn quitar_carpeta_nueva(&mut self, file_id: &[u8; 16], ruta: &str) -> rusqlite::Result<i64> {
        let (space_id, equipo, device_no) = (self.space_id, self.equipo, self.device_no);
        let t = self.alm.conexion().transaction()?;
        let hijos: i64 = t.query_row(
            "SELECT count(*) FROM entries WHERE parent_id = ?1 AND deleted = 0",
            params![&file_id[..]],
            |f| f.get(0),
        )?;
        let padre: Vec<u8> = t.query_row(
            "SELECT parent_id FROM entries WHERE file_id = ?1 AND kind = 'carpeta' AND deleted = 0",
            params![&file_id[..]],
            |f| f.get(0),
        )?;
        if hijos > 0 {
            return Err(rusqlite::Error::InvalidQuery);
        }
        let seq: i64 = t.query_row("SELECT seq + 1 FROM space", [], |f| f.get(0))?;
        let ahora = ahora_ms();
        t.execute(
            "UPDATE entries SET deleted = 1, changed_seq = ?2 WHERE file_id = ?1",
            params![&file_id[..], seq],
        )?;
        t.execute(
            "UPDATE entries SET children_seq = ?2 WHERE file_id = ?1",
            params![padre, seq],
        )?;
        t.execute(
            "UPDATE entry_revs SET seq_to = ?2 WHERE file_id = ?1 AND seq_to IS NULL",
            params![&file_id[..], seq],
        )?;
        let nombre = ruta.rsplit('/').next().unwrap_or(ruta);
        t.execute(
            "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, deleted)
             VALUES (?1, ?2, ?3, ?4, 1)",
            params![&file_id[..], seq, padre, nombre],
        )?;
        t.execute(
            "UPDATE disk_state SET status = 'ausente', checked_at = ?2 WHERE file_id = ?1",
            params![&file_id[..], ahora],
        )?;
        registro::anotar(
            &t,
            &space_id,
            &registro::Nueva {
                fecha: ahora,
                device_no,
                equipo: &equipo,
                accion: "borrar",
                file_id: Some(file_id),
                ruta: Some(&format!("{ruta} ({})", crate::actividad::DESHECHA)),
                resultado: "aplicada",
                seq: Some(seq),
            },
        )?;
        let op_id = uuid7();
        let hash = sha256(
            &Mapa::nuevo()
                .con(0, Valor::Texto("atmosphere-op-local-v1".into()))
                .con(1, Valor::Texto("deshacer".into()))
                .con(2, Valor::Bytes(space_id.to_vec()))
                .con(3, Valor::Bytes(op_id.to_vec()))
                .codificar(),
        );
        t.execute(
            "INSERT INTO applied_ops (device_no, op_id, author_counter, proposal_hash,
                                      result, seq, applied_at)
             VALUES (?1, ?2, 0, ?3, 'aplicada', ?4, ?5)",
            params![device_no, &op_id[..], &hash[..], seq, ahora],
        )?;
        t.execute("UPDATE space SET seq = ?1", params![seq])?;
        t.commit()?;
        Ok(seq)
    }

    fn anotar_cifras(&mut self, cifras: &[(i64, u64, u64)]) -> rusqlite::Result<()> {
        let t = self.alm.conexion().transaction()?;
        {
            let mut st = t.prepare_cached(
                "UPDATE versions SET lines_added = ?2, lines_removed = ?3
                  WHERE version_id = ?1 AND category = 'texto'",
            )?;
            for (v, mas, menos) in cifras {
                st.execute(params![
                    v,
                    i64::try_from(*mas).unwrap_or(i64::MAX),
                    i64::try_from(*menos).unwrap_or(i64::MAX)
                ])?;
            }
        }
        t.commit()
    }

    #[allow(clippy::too_many_lines)]
    fn aplicar_disco(&mut self, cambios: Vec<CambioDisco>) -> Result<ResumenDisco, ErrorAlmacen> {
        let mut r = ResumenDisco::default();
        let comparte = cambios.iter().any(|c| {
            matches!(
                c,
                CambioDisco::Version { .. }
                    | CambioDisco::Nuevos(_)
                    | CambioDisco::Mover { .. }
                    | CambioDisco::Borrado { .. }
            )
        });
        if cambios.is_empty() {
            return Ok(r);
        }
        let normal = self.sincronia_normal || releible(&cambios);
        if normal {
            self.alm
                .conexion()
                .pragma_update(None, "synchronous", "NORMAL")?;
        }
        let resultado = self.aplicar_disco_con(cambios, comparte, &mut r);
        if normal {
            self.alm
                .conexion()
                .pragma_update(None, "synchronous", "FULL")?;
        }
        resultado?;
        Ok(r)
    }

    #[allow(clippy::too_many_lines)]
    fn aplicar_disco_con(
        &mut self,
        cambios: Vec<CambioDisco>,
        comparte: bool,
        r: &mut ResumenDisco,
    ) -> Result<(), ErrorAlmacen> {
        let seq_actual: i64 = self
            .alm
            .conexion()
            .query_row("SELECT seq FROM space", [], |f| f.get(0))?;
        let seq = seq_actual + 1;
        // Lo nuevo entra en la misma transacción que lo demás (HU-1.44, `D-92`): una sola espera
        // al disco por grupo, aunque sean 500 archivos sueltos.
        let mut altas: Vec<Vec<ElementoDisco>> = Vec::new();
        let mut rutas: HashMap<String, [u8; 16]> = HashMap::new();
        rutas.insert(String::new(), self.raiz);
        let mut resto = Vec::new();
        for c in cambios {
            if let CambioDisco::Nuevos(lote) = c {
                if let Some(top) = lote.first() {
                    self.ruta_de_carpeta(top.ruta_padre(), &mut rutas)?;
                    altas.push(lote);
                }
            } else {
                resto.push(c);
            }
        }
        let whole = self.alm.dir().join("whole");
        std::fs::create_dir_all(&whole)?;
        struct Nueva {
            file_id: [u8; 16],
            ruta: String,
            huella: [u8; 32],
            tamano: i64,
            mtime_ns: i64,
            fs_id: Option<u64>,
            categoria: &'static str,
            mime: String,
            storage: &'static str,
            perdida: Option<(i64, [u8; 32])>,
            sin_copia: bool,
            sin_espacio: bool,
        }
        let a_i64 = |x: u64| i64::try_from(x).unwrap_or(i64::MAX);
        let mut nuevas: Vec<Nueva> = Vec::new();
        let mut estados: Vec<EstadoDisco> = Vec::new();
        let mut movidos: Vec<([u8; 16], String, String, Option<u64>)> = Vec::new();
        let mut borrados: Vec<([u8; 16], String)> = Vec::new();
        // Qué contenidos ya están guardados por bloques (un documento igual a un texto ya
        // guardado no necesita enlace).
        let mut por_bloques: std::collections::HashSet<[u8; 32]> = std::collections::HashSet::new();
        for c in &resto {
            if let CambioDisco::Version {
                hecho:
                    Indexado::Hecho {
                        huella,
                        guardar: Guardar::Enlace(_),
                        ..
                    },
                ..
            } = c
            {
                let ya: Option<String> = self
                    .alm
                    .conexion()
                    .query_row(
                        "SELECT storage FROM contents WHERE content_hash = ?1",
                        params![&huella[..]],
                        |f| f.get(0),
                    )
                    .optional()?;
                if ya.as_deref() == Some("chunks") {
                    por_bloques.insert(*huella);
                }
            }
        }
        let reglas_espacio = if resto
            .iter()
            .any(|c| matches!(c, CambioDisco::Borrado { .. }))
        {
            espacio::reglas_de(self.alm.conexion()).unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut l = self.alm.lote();
        for c in resto {
            match c {
                CambioDisco::Version {
                    file_id,
                    ruta,
                    hecho:
                        Indexado::Hecho {
                            huella,
                            tamano,
                            mtime_ns,
                            deteccion,
                            guardar,
                            ..
                        },
                    fs_id,
                    perdida,
                    sin_copia,
                    sin_espacio,
                } => {
                    let storage = match &guardar {
                        Guardar::Bloques(p) => {
                            r.bytes_en_paquetes += l.guardar_preparado(p)?.bytes_nuevos;
                            "chunks"
                        }
                        Guardar::Enlace(origen) => {
                            if por_bloques.contains(&huella) {
                                "chunks"
                            } else {
                                let destino = whole.join(almacen::hex(&huella));
                                if destino.exists() || std::fs::hard_link(origen, &destino).is_ok()
                                {
                                    "whole"
                                } else {
                                    "none"
                                }
                            }
                        }
                        Guardar::Nada => "none",
                    };
                    nuevas.push(Nueva {
                        file_id,
                        ruta,
                        huella,
                        tamano: a_i64(tamano),
                        mtime_ns,
                        fs_id,
                        categoria: deteccion.categoria.columna(),
                        mime: if deteccion.sospechoso {
                            format!("sospechoso:{}", deteccion.tipo)
                        } else {
                            deteccion.tipo.to_string()
                        },
                        storage,
                        perdida,
                        sin_copia,
                        sin_espacio,
                    });
                }
                CambioDisco::Mover {
                    file_id,
                    hacia,
                    desde,
                    fs_id,
                } => movidos.push((file_id, desde, hacia, fs_id)),
                CambioDisco::Borrado { file_id, ruta } => borrados.push((file_id, ruta)),
                CambioDisco::Version { .. } | CambioDisco::Nuevos(_) => {}
                CambioDisco::Estado {
                    file_id,
                    tamano,
                    mtime_ns,
                    fs_id,
                    status,
                } => {
                    match status {
                        "ausente" => r.ausentes += 1,
                        "ok" => r.sin_cambios += 1,
                        _ => {}
                    }
                    estados.push((file_id, a_i64(tamano), mtime_ns, fs_id, status));
                }
            }
        }
        let hay_mas = !nuevas.is_empty() || !movidos.is_empty() || !borrados.is_empty();
        let mut con_revision = false;

        let raiz = self.raiz;
        let origen = self.origen_nuevo;
        let (space_id, equipo, device_no) = (self.space_id, self.equipo, self.device_no);
        let op_id = uuid7();
        let mut ra = ResumenAlta {
            archivos: 0,
            carpetas: 0,
            bytes: 0,
            nombres_repetidos: 0,
            seq,
            op_id,
            lotes: 0,
        };
        let ahora = ahora_ms();
        let mut borrar_whole: Vec<[u8; 32]> = Vec::new();
        let inicio = std::time::Instant::now();
        l.confirmar_con(|t| {
            let fs = |x: Option<u64>| x.map(|f| f.to_be_bytes().to_vec());
            // Antes que nada, lo nuevo: lo que se mueve puede ir a una carpeta recién creada.
            let mut creados: Vec<(&str, [u8; 16])> = Vec::new();
            for lote in &altas {
                let (entraron, id) = lote_en(t, device_no, origen, lote, &mut rutas, &mut ra, seq)?;
                r.nuevos += entraron;
                if let (Some(id), true) = (id, entraron > 0) {
                    creados.push((&lote[0].ruta, id));
                }
            }
            // HU-1.44: lo nuevo escrito y sin confirmar: al morir aquí no queda nada a medias.
            crate::fallos::punto("disco-dentro");
            let hay_revision = comparte && (hay_mas || !creados.is_empty());
            con_revision = hay_revision;
            // Primero lo que se movió o renombró (HU-1.22): es el mismo archivo, con su
            // historial; una versión nueva del mismo grupo ya lo encuentra en su sitio.
            for (file_id, desde, hacia, fs_id) in &movidos {
                if mover_en(t, raiz, file_id, hacia, seq)? {
                    t.execute(
                        "UPDATE disk_state SET status = 'ok', fs_id = coalesce(?2, fs_id),
                                checked_at = ?3
                          WHERE file_id = ?1",
                        params![&file_id[..], fs(*fs_id), ahora],
                    )?;
                    // En su mismo sitio: volvió de la papelera del sistema (set K).
                    let (accion, texto) = if desde == hacia {
                        (
                            "restaurar",
                            format!("{hacia} ({})", crate::actividad::DE_LA_PAPELERA),
                        )
                    } else {
                        (
                            "mover",
                            format!("{desde}{}{hacia}", crate::actividad::FLECHA),
                        )
                    };
                    registro::anotar(
                        t,
                        &space_id,
                        &registro::Nueva {
                            fecha: ahora,
                            device_no,
                            equipo: &equipo,
                            accion,
                            file_id: Some(file_id),
                            ruta: Some(&texto),
                            resultado: "aplicada",
                            seq: Some(seq),
                        },
                    )?;
                    r.movidos += 1;
                }
            }
            // Lo borrado fuera de Atmosphere va a la papelera (HU-1.27, `D-85`).
            for (file_id, ruta) in &borrados {
                let autor = Autor {
                    space_id: &space_id,
                    equipo: &equipo,
                    device_no,
                };
                let (hecho, sin) = papelera::borrado_fuera(
                    t,
                    &autor,
                    &whole,
                    &reglas_espacio,
                    file_id,
                    ruta,
                    seq,
                    ahora,
                )?;
                if hecho {
                    r.borrados += 1;
                }
                r.sin_recuperar.extend(sin);
            }
            for n in &nuevas {
                let (no, padre, nombre): (i64, Vec<u8>, String) = t.query_row(
                    "SELECT (SELECT max(version_no) FROM versions WHERE file_id = ?1),
                            parent_id, name FROM entries WHERE file_id = ?1",
                    params![&n.file_id[..]],
                    |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)),
                )?;
                t.execute(
                    "INSERT INTO versions (file_id, version_no, content_hash, size, mime, category,
                                           storage, seq, author_device_no, origin, created_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?11, ?10)",
                    params![
                        &n.file_id[..],
                        no + 1,
                        &n.huella[..],
                        n.tamano,
                        n.mime,
                        n.categoria,
                        n.storage,
                        seq,
                        device_no,
                        ahora,
                        origen
                    ],
                )?;
                let version_id = t.last_insert_rowid();
                if n.storage == "whole" {
                    t.execute(
                        "INSERT OR IGNORE INTO contents
                             (content_hash, size, storage, chunk_count, manifest, stored_at)
                         VALUES (?1, ?2, 'whole', 0, NULL, ?3)",
                        params![&n.huella[..], n.tamano, ahora],
                    )?;
                }
                t.execute(
                    "UPDATE entries SET current_version_id = ?2, changed_seq = ?3 WHERE file_id = ?1",
                    params![&n.file_id[..], version_id, seq],
                )?;
                t.execute(
                    "UPDATE entries SET children_seq = ?2 WHERE file_id = ?1",
                    params![&padre[..], seq],
                )?;
                t.execute(
                    "UPDATE entry_revs SET seq_to = ?2 WHERE file_id = ?1 AND seq_to IS NULL",
                    params![&n.file_id[..], seq],
                )?;
                t.execute(
                    "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, version_id, deleted)
                     VALUES (?1, ?2, ?3, ?4, ?5, 0)",
                    params![&n.file_id[..], seq, &padre[..], nombre, version_id],
                )?;
                t.execute(
                    "UPDATE disk_state SET status = 'ok', size = ?2, mtime_ns = ?3, fs_id = ?4,
                            checked_at = ?5
                      WHERE file_id = ?1",
                    params![&n.file_id[..], n.tamano, n.mtime_ns, fs(n.fs_id), ahora],
                )?;
                if let Some((vieja_id, vieja)) = n.perdida {
                    // El contenido de la versión anterior lo ha sobrescrito el programa: ya no
                    // está (ARQ 6.1: `none`, contenido no conservado).
                    t.execute(
                        "UPDATE versions SET storage = 'none' WHERE version_id = ?1",
                        params![vieja_id],
                    )?;
                    let otras: i64 = t.query_row(
                        "SELECT count(*) FROM versions WHERE content_hash = ?1 AND storage = 'whole'",
                        params![&vieja[..]],
                        |f| f.get(0),
                    )?;
                    if otras == 0 && vieja != n.huella {
                        t.execute(
                            "DELETE FROM contents WHERE content_hash = ?1 AND storage = 'whole'",
                            params![&vieja[..]],
                        )?;
                        borrar_whole.push(vieja);
                    }
                    r.no_conservadas += 1;
                } else if n.sin_copia {
                    r.no_conservadas += 1;
                }
                if n.perdida.is_some() || n.sin_copia {
                    // ARQ 6.5: el contenido anterior se cambió fuera de la app sin copia
                    // previa. Queda en el registro (HU-1.20; V-03-E07).
                    registro::anotar(
                        t,
                        &space_id,
                        &registro::Nueva {
                            fecha: ahora,
                            device_no,
                            equipo: &equipo,
                            accion: "purgar",
                            file_id: Some(&n.file_id),
                            ruta: Some(&format!("{} (v{no}, {SOBRESCRITA})", n.ruta)),
                            resultado: "aplicada",
                            seq: if hay_revision { Some(seq) } else { None },
                        },
                    )?;
                }
                r.versiones += 1;
                if n.categoria == "binario" {
                    let (purgadas, quitar) = purgar_d59(
                        t,
                        &Autor {
                            space_id: &space_id,
                            equipo: &equipo,
                            device_no,
                        },
                        &n.file_id,
                        &n.ruta,
                        ahora,
                        if hay_revision { Some(seq) } else { None },
                    )?;
                    r.purgadas += purgadas;
                    borrar_whole.extend(quitar);
                }
                if n.sin_espacio {
                    r.sin_espacio += 1;
                }
                if hay_revision {
                    // Sin copia por falta de espacio: queda marcado en el registro (HU-1.40;
                    // V-05-E04 «Contenido no conservado: falta espacio»).
                    let ruta = if n.sin_espacio {
                        format!("{} ({})", n.ruta, crate::actividad::SIN_ESPACIO)
                    } else if origen == "interfaz" {
                        // Sustituido al añadir desde la app (`D-87`).
                        format!("{} ({})", n.ruta, crate::actividad::DESDE_LA_APP)
                    } else {
                        n.ruta.clone()
                    };
                    registro::anotar(
                        t,
                        &space_id,
                        &registro::Nueva {
                            fecha: ahora,
                            device_no,
                            equipo: &equipo,
                            accion: "nueva_version",
                            file_id: Some(&n.file_id),
                            ruta: Some(&ruta),
                            resultado: "aplicada",
                            seq: Some(seq),
                        },
                    )?;
                }
            }
            let mut est = t.prepare_cached(
                "UPDATE disk_state SET status = ?2, size = ?3, mtime_ns = ?4,
                        fs_id = coalesce(?5, fs_id), checked_at = ?6
                  WHERE file_id = ?1",
            )?;
            let mut actual = t.prepare_cached(
                "SELECT status, size, mtime_ns FROM disk_state WHERE file_id = ?1",
            )?;
            let mut aus = t.prepare_cached(
                "UPDATE disk_state SET status = 'ausente', checked_at = ?2 WHERE file_id = ?1",
            )?;
            for (id, tam, mtime, f, status) in &estados {
                // «indexando» se decide fuera del escritor: si mientras tanto la preparación
                // ya lo dejó «ok», no se vuelve atrás (nadie lo volvería a preparar).
                if *status == "indexando" {
                    let hoy: Option<(String, i64, i64)> = actual
                        .query_row(params![&id[..]], |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)))
                        .optional()?;
                    if let Some((s, t2, m2)) = hoy {
                        if s == "ok" {
                            if (t2, m2) != (*tam, *mtime) {
                                r.reintentar.push(*id);
                            }
                            continue;
                        }
                    }
                }
                if *status == "ausente" {
                    // Se conservan tamaño, fecha e identificador de cuando estaba: si vuelve
                    // igual (o se encuentra en otro sitio, HU-1.22) se reconoce sin leerlo.
                    aus.execute(params![&id[..], ahora])?;
                    continue;
                }
                est.execute(params![&id[..], status, tam, mtime, fs(*f), ahora])?;
            }
            if hay_revision {
                for (ruta, id) in &creados {
                    registro::anotar(
                        t,
                        &space_id,
                        &registro::Nueva {
                            fecha: ahora,
                            device_no,
                            equipo: &equipo,
                            accion: "crear",
                            file_id: Some(id),
                            ruta: Some(ruta),
                            resultado: "aplicada",
                            seq: Some(seq),
                        },
                    )?;
                }
                let hash = sha256(
                    &Mapa::nuevo()
                        .con(0, Valor::Texto("atmosphere-op-local-v1".into()))
                        .con(1, Valor::Texto("disco".into()))
                        .con(2, Valor::Bytes(space_id.to_vec()))
                        .con(3, Valor::Bytes(op_id.to_vec()))
                        .codificar(),
                );
                t.execute(
                    "INSERT INTO applied_ops (device_no, op_id, author_counter, proposal_hash,
                                              result, seq, applied_at)
                     VALUES (?1, ?2, 0, ?3, 'aplicada', ?4, ?5)",
                    params![device_no, &op_id[..], &hash[..], seq, ahora],
                )?;
                t.execute("UPDATE space SET seq = ?1", params![seq])?;
            }
            Ok(())
        })?;
        r.us_transaccion = u64::try_from(inicio.elapsed().as_micros()).unwrap_or(u64::MAX);
        crate::fallos::punto("disco-confirmado");
        if con_revision {
            r.seq = Some(seq);
        }
        for h in borrar_whole {
            let _ = std::fs::remove_file(whole.join(almacen::hex(&h)));
        }
        Ok(())
    }

    /// Rutas relativas de las carpetas ya dadas de alta (la raíz es `""`), para continuar un
    /// alta cortada.
    fn rutas_ya_dadas_de_alta(&mut self) -> rusqlite::Result<HashMap<String, [u8; 16]>> {
        let mut rutas = HashMap::new();
        rutas.insert(String::new(), self.raiz);
        let mut pendientes = vec![(String::new(), self.raiz)];
        let mut st = self.alm.conexion().prepare(
            "SELECT file_id, name FROM entries WHERE parent_id = ?1 AND kind = 'carpeta' AND deleted = 0",
        )?;
        while let Some((ruta, id)) = pendientes.pop() {
            let hijos = st
                .query_map(params![&id[..]], |f| {
                    Ok((f.get::<_, Vec<u8>>(0)?, f.get::<_, String>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for (hid, nombre) in hijos {
                let hid = id16(hid)?;
                let r = if ruta.is_empty() {
                    nombre
                } else {
                    format!("{ruta}/{nombre}")
                };
                rutas.insert(r.clone(), hid);
                pendientes.push((r, hid));
            }
        }
        Ok(rutas)
    }

    /// Deja en `rutas` el identificador de una carpeta de la lista (y los de las que la
    /// contienen), buscándola por su nombre exacto: sin recorrer las demás. Si no está, no la
    /// pone.
    fn ruta_de_carpeta(
        &mut self,
        ruta: &str,
        rutas: &mut HashMap<String, [u8; 16]>,
    ) -> rusqlite::Result<()> {
        if rutas.contains_key(ruta) {
            return Ok(());
        }
        let mut st = self.alm.conexion().prepare_cached(
            "SELECT file_id FROM entries
              WHERE parent_id = ?1 AND name_key = ?3 AND name = ?2 AND kind = 'carpeta'
                AND deleted = 0",
        )?;
        let mut id = self.raiz;
        let mut hasta = 0;
        for nombre in ruta.split('/') {
            hasta += nombre.len() + usize::from(hasta > 0);
            let parcial = &ruta[..hasta];
            if let Some(x) = rutas.get(parcial) {
                id = *x;
                continue;
            }
            let Some(x) = st
                .query_row(params![&id[..], nombre, nombres::clave(nombre)], |f| {
                    f.get::<_, Vec<u8>>(0)
                })
                .optional()?
            else {
                return Ok(());
            };
            id = id16(x)?;
            rutas.insert(parcial.to_string(), id);
        }
        Ok(())
    }

    fn lote_de_alta(
        &mut self,
        lote: &[ElementoDisco],
        rutas: &mut HashMap<String, [u8; 16]>,
        r: &mut ResumenAlta,
        seq: i64,
    ) -> rusqlite::Result<()> {
        let origen = self.origen_nuevo;
        let device_no = self.device_no;
        let t = self.alm.conexion().transaction()?;
        lote_en(&t, device_no, origen, lote, rutas, r, seq)?;
        t.commit()
    }
}

/// Da de alta un lote (cada carpeta antes que lo suyo) en la transacción `t`. Devuelve cuántas
/// entradas ha creado y el identificador de la primera del lote, nueva o ya presente.
fn lote_en(
    t: &rusqlite::Transaction<'_>,
    device_no: i64,
    origen: &'static str,
    lote: &[ElementoDisco],
    rutas: &mut HashMap<String, [u8; 16]>,
    r: &mut ResumenAlta,
    seq: i64,
) -> rusqlite::Result<(u64, Option<[u8; 16]>)> {
    let ahora = ahora_ms();
    let mut entraron = 0;
    let mut primera = None;
    {
        let mut entrada = t.prepare_cached(
            "INSERT INTO entries (file_id, parent_id, name, name_key, kind, current_version_id,
                                      shareable, created_seq, changed_seq, excluded, name_problem)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?9 IS NULL, ?7, ?7, ?8, ?9)",
        )?;
        let mut version = t.prepare_cached(
            "INSERT INTO versions (file_id, version_no, size, category, storage, seq,
                                       author_device_no, origin, created_at)
                 VALUES (?1, 1, ?2, ?3, 'none', ?6, ?4, ?7, ?5)",
        )?;
        let mut rev = t.prepare_cached(
            "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, version_id, deleted)
                 VALUES (?1, ?5, ?2, ?3, ?4, ?6)",
        )?;
        let mut disco = t.prepare_cached(
            "INSERT INTO disk_state (file_id, fs_id, size, mtime_ns, checked_at, status)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )?;
        let mut existe = t.prepare_cached(
            "SELECT 1 FROM entries
                  WHERE parent_id = ?1 AND name_key = ?2 AND deleted = 0 AND shareable = 1",
        )?;
        let mut ya = t.prepare_cached(
            "SELECT file_id FROM entries
              WHERE parent_id = ?1 AND name_key = ?3 AND name = ?2 AND deleted = 0",
        )?;
        for (i, e) in lote.iter().enumerate() {
            let Some(padre) = rutas.get(e.ruta_padre()).copied() else {
                // El padre no se dio de alta (excluido o ilegible): tampoco su contenido.
                continue;
            };
            let nombre = e.nombre();
            let clave = nombres::clave(nombre);
            // Ya entró antes de un corte: se reconoce y no se duplica.
            if let Some(id) = ya
                .query_row(params![&padre[..], nombre, &clave], |f| {
                    f.get::<_, Vec<u8>>(0)
                })
                .optional()?
            {
                let id = id16(id)?;
                if i == 0 {
                    primera = Some(id);
                }
                if e.carpeta {
                    rutas.insert(e.ruta.clone(), id);
                }
                continue;
            }
            let file_id = uuid7();
            entraron += 1;
            if i == 0 {
                primera = Some(file_id);
            }
            // Un nombre que no vale en todos los sistemas, o que choca con otro de la
            // carpeta (Straße y STRASSE, o dos que solo se distinguen por mayúsculas en
            // una carpeta que las distingue): se marca y queda solo local (`D-84`).
            let problema = match nombres::codigo_de_problema(nombre) {
                Some(p) => Some(p),
                None if existe.exists(params![&padre[..], &clave])? => Some(nombres::CHOQUE),
                None => None,
            };
            if problema.is_some() {
                r.nombres_repetidos += 1;
            }
            let tamano = i64::try_from(e.tamano).unwrap_or(i64::MAX);
            let version_id = if e.carpeta {
                None
            } else {
                version.execute(params![
                    &file_id[..],
                    tamano,
                    categoria_por_extension(nombre).columna(),
                    device_no,
                    ahora,
                    seq,
                    origen
                ])?;
                Some(t.last_insert_rowid())
            };
            entrada.execute(params![
                &file_id[..],
                &padre[..],
                nombre,
                clave,
                if e.carpeta { "carpeta" } else { "archivo" },
                version_id,
                seq,
                i64::from(e.excluida),
                problema
            ])?;
            // Para los miembros, lo ignorado no existe (una retirada, `D-54`).
            rev.execute(params![
                &file_id[..],
                &padre[..],
                nombre,
                version_id,
                seq,
                i64::from(e.excluida)
            ])?;
            disco.execute(params![
                &file_id[..],
                e.fs_id.map(|f| f.to_be_bytes().to_vec()),
                tamano,
                e.mtime_ns,
                ahora,
                if e.carpeta || e.excluida {
                    "ok"
                } else {
                    "indexando"
                }
            ])?;
            if e.excluida {
                continue;
            }
            if e.carpeta {
                rutas.insert(e.ruta.clone(), file_id);
                r.carpetas += 1;
            } else {
                r.archivos += 1;
                r.bytes += e.tamano;
            }
        }
    }
    Ok((entraron, primera))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nombre_y_padre_de_una_ruta() {
        let e = ElementoDisco {
            ruta: "a/b/c.txt".into(),
            carpeta: false,
            tamano: 1,
            mtime_ns: 0,
            fs_id: None,
            excluida: false,
        };
        assert_eq!(e.nombre(), "c.txt");
        assert_eq!(e.ruta_padre(), "a/b");
        let r = ElementoDisco {
            ruta: "raiz.txt".into(),
            ..e
        };
        assert_eq!((r.nombre(), r.ruta_padre()), ("raiz.txt", ""));
    }

    #[test]
    fn lo_de_la_ventana_va_delante_del_trabajo_de_fondo() {
        let (tx, rx) = Buzon::nuevo();
        let disco = |usuario| {
            let (respuesta, _) = mpsc::channel();
            Peticion::Disco {
                cambios: Vec::new(),
                usuario,
                respuesta,
            }
        };
        tx.send(disco(false)).unwrap();
        tx.send(Peticion::Sincronia { normal: true }).unwrap();
        tx.send(disco(true)).unwrap();
        tx.send(Peticion::Ejecutar(Box::new(|_| {}))).unwrap();
        drop(tx);
        let orden: Vec<&str> = rx
            .map(|p| match p {
                Peticion::Disco { usuario: true, .. } => "renombrar",
                Peticion::Disco { .. } => "grupo",
                Peticion::Sincronia { .. } => "sincronía",
                Peticion::Ejecutar(_) => "papelera",
                _ => "otra",
            })
            .collect();
        // Y dentro de cada una, en el orden en que llegaron.
        assert_eq!(orden, ["renombrar", "papelera", "grupo", "sincronía"]);
    }

    #[test]
    fn solo_no_espera_al_disco_lo_que_se_puede_volver_a_leer() {
        let id = [1u8; 16];
        let mover = || CambioDisco::Mover {
            file_id: id,
            desde: "a".into(),
            hacia: "b".into(),
            fs_id: None,
        };
        let borrado = CambioDisco::Borrado {
            file_id: id,
            ruta: "a".into(),
        };
        assert!(releible(&[CambioDisco::Nuevos(Vec::new()), mover()]));
        assert!(!releible(&[mover(), borrado]));
    }
}
