//! Lo que hace la app por debajo de la ventana (set A de la fase 1), sin Tauri.
//!
//! Cada comando de la ventana (`lib.rs`) llama a un método de [`Nucleo`] y nada más. Así la
//! batería de integración de cada set (`D-74`, `tests/fase1_set_<letra>.rs`) recorre
//! exactamente el mismo camino que la ventana, con el chip, el disco y las bases de verdad.
//!
//! ARQ 9.8: lo que sale de aquí hacia la ventana son datos simples (textos, números); nunca
//! rutas que la ventana pueda usar para tocar el disco.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use atmosphere_core::db::{self, DbKind};
use atmosphere_core::equipo::{self, Equipo, Identidad, Modo, Paso, Ventana};
use atmosphere_core::identidad;
use atmosphere_platform::claves::identidad::{self as clave_identidad};
use atmosphere_platform::volumen::{self, Cifrado, EstadoVolumen};
use serde::Serialize;

mod abrir;
mod actividad;
mod anadir;
mod analisis;
mod arranque;
mod buscar;
mod coherencia;
mod compartir;
mod deshacer;
mod discos;
mod espacios;
mod fondo;
mod freno;
mod grandes;
mod historial;
mod inactividad;
mod marco;
mod organizar;
mod papelera;
mod pasado;
mod proteger;
mod puntos;
mod restaurar;
mod ritmo;
mod segundo_plano;
mod vigilancia;

pub use abrir::{AbiertoVista, ComoAbrir};
pub use actividad::{ActividadVista, EntradaVista, FiltroVista, UbicacionVista};
pub use anadir::{
    ChoqueVista, CorregidoVista, InfoAnadir, LadoChoque, OmitidoVista, PlanVista, ResultadoAnadir,
};
pub use analisis::{
    AnalisisVista, AntivirusVista, CambioVista, PreviaVista, ReglaVista, ReglasVista,
};
pub use buscar::{BusquedaVista, Hallado};
pub use coherencia::{DanadaVista, DiferenciaVista, InfoCoherencia, ResultadoCoherencia};
pub use compartir::ReanudarVista;
pub use deshacer::{PorDeshacer, MAXIMO as MAXIMO_DESHACER};
pub use discos::FaltaVista;
pub use espacios::{
    AvisoNombre, Candidatura, DetalleVista, Fila, InfoEspacio, InfoOcupacion, InfoPreparar, Tramo,
    Vista, MAX_PAGINA, POR_LOTE,
};
pub use freno::{
    AprobacionesVista, CambioFreno, CambiosFreno, InfoFreno, RestauradoFreno, TarjetaFreno,
};
pub use grandes::{AjustesVista, CambioAjustes, GrandeVista};
pub use historial::{
    nombre_de_version, ComparacionVista, EventoVista, FilaVista, HistorialVista, LadoVista,
    LineaVista, VersionVista, CARPETA_ABIERTAS,
};
pub use inactividad::{Inactividad, InactividadVista, PasoInactividad};
pub use marco::{marco, AlDia, DiscoMarco, Marco, Novedad, TareaMarco, VersionGuardada};
pub use organizar::{NombreVista, OrganizadoVista};
pub use papelera::{FilaPapelera, PapeleraVista, ParaEnviar, RestauradoVista};
pub use pasado::{
    CambioEntre, CarpetaPasadoVista, ComoEstabaVista, CopiaVista, Cuando, DiferenciasVista,
    FilaPasado, LineaDelTiempoVista, MomentoVista, PasadoVista,
};
pub use proteger::ProtegidoVista;
pub use puntos::{Comprobacion, ComprobacionVista, InfoRegistro};
pub use restaurar::{PendienteVista, RestauracionVista};
pub use segundo_plano::{icono, EstadoIcono, Icono, SegundoPlanoVista};
pub use vigilancia::{AvisoSinRecuperar, InfoArranque, InfoVigilancia};

/// Resultado de una operación, con el error como texto para mostrarlo.
pub type Resultado<T> = Result<T, String>;

fn texto<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

// ── Lo que recibe la ventana ────────────────────────────────────────────────────────────

/// Estado al abrir la ventana.
#[derive(Debug, Clone, Serialize)]
pub struct Inicio {
    /// Paso del asistente (`terminado` si ya se hizo).
    pub paso: &'static str,
    /// Nombre del equipo en el sistema, para proponerlo (V-11-E02).
    pub nombre_propuesto: String,
    /// Versión de la app.
    pub version_app: &'static str,
    /// Error al arrancar, si lo hubo.
    pub error: Option<String>,
}

/// La identidad, como se muestra (V-11-E03, V-13-E08).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InfoIdentidad {
    /// Nombre del equipo.
    pub nombre: String,
    /// Huella corta.
    pub huella: String,
    /// Los 64 caracteres del ID.
    pub id_completo: String,
    /// Dónde se guarda la clave privada, en palabras.
    pub almacen: &'static str,
    /// Modo, en palabras.
    pub modo: &'static str,
    /// Estado de la clave de administración, en palabras (`D-71`).
    pub clave_admin: &'static str,
}

impl From<&Identidad> for InfoIdentidad {
    fn from(i: &Identidad) -> Self {
        InfoIdentidad {
            nombre: i.nombre.clone(),
            huella: i.huella(),
            id_completo: identidad::hex(&i.device_id),
            almacen: i.almacen.describir(),
            modo: i.modo.describir(),
            clave_admin: if i.tiene_clave_admin {
                "Creada"
            } else {
                "Se creará al emparejar el primer equipo"
            },
        }
    }
}

/// Un volumen y su estado (V-11-E05, V-13-E02 y E03).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InfoVolumen {
    /// `C:` en Windows.
    pub raiz: String,
    /// `activado`, `sin_cifrar` o `no_se_puede`.
    pub cifrado: &'static str,
    /// Bytes libres.
    pub libre: Option<u64>,
    /// Tamaño total.
    pub total: Option<u64>,
    /// Tiene alguna carpeta compartida (set I).
    pub con_carpetas: bool,
    /// La reserva de espacio libre (ARQ 6.1), si se sabe el tamaño.
    pub reserva: Option<u64>,
    /// Con carpetas compartidas y por debajo de la reserva: historial en pausa (A-11).
    pub poco_espacio: bool,
}

impl From<EstadoVolumen> for InfoVolumen {
    fn from(v: EstadoVolumen) -> Self {
        InfoVolumen {
            raiz: v.raiz,
            cifrado: match v.cifrado {
                Cifrado::Activado => "activado",
                Cifrado::SinCifrar => "sin_cifrar",
                Cifrado::NoSePuedeComprobar => "no_se_puede",
            },
            libre: v.libre,
            total: v.total,
            con_carpetas: false,
            reserva: v.total.map(atmosphere_core::comprobar::reserva),
            poco_espacio: false,
        }
    }
}

/// Versiones de esquema (V-13-E08, HU-1.03).
#[derive(Debug, Clone, Serialize)]
pub struct Esquemas {
    /// Versión de `device.sqlite` en disco.
    pub device: u32,
    /// Versión que crea esta app para `space.sqlite`.
    pub space: u32,
    /// Versión que crea esta app para las réplicas.
    pub replica: u32,
    /// SQLite incluido.
    pub sqlite: &'static str,
}

/// Todo lo de Ajustes y estado (V-13).
#[derive(Debug, Clone, Serialize)]
pub struct Ajustes {
    /// Versión de la app.
    pub version_app: &'static str,
    /// Versiones de esquema.
    pub esquemas: Esquemas,
    /// La identidad, si ya existe.
    pub identidad: Option<InfoIdentidad>,
    /// Volúmenes comprobados.
    pub volumenes: Vec<InfoVolumen>,
    /// El número del freno de cambios masivos (0: desactivado; HU-1.39).
    pub freno: u32,
    /// Error al arrancar, si lo hubo.
    pub error: Option<String>,
}

/// Un aviso de la franja global (V-15-E04).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Aviso {
    /// `A-10`, o `error` para un fallo al arrancar.
    pub id: &'static str,
    /// `peligro` o `aviso`.
    pub nivel: &'static str,
    /// Primera frase, en negrita.
    pub titulo: String,
    /// El resto.
    pub texto: String,
    /// Si lleva «Cómo activarlo».
    pub ayuda_cifrado: bool,
    /// Si se puede posponer, y con qué botón («Recordármelo más tarde», «Entendido»).
    pub posponer: bool,
    /// El texto del botón de posponer.
    pub texto_posponer: &'static str,
    /// Si lleva «Ver qué ocupa espacio» (A-11).
    pub ver_espacio: bool,
    /// Si lleva «Ver la lista» (A-39), y de qué carpeta.
    pub ver_lista: Option<String>,
    /// Lleva a esta carpeta compartida (A-17).
    pub ver_carpeta: Option<String>,
}

// ── El núcleo ───────────────────────────────────────────────────────────────────────────

/// Lo que la app guarda mientras está abierta.
#[derive(Debug)]
pub struct Nucleo {
    carpeta: PathBuf,
    nombre_clave: String,
    equipo: Mutex<Option<Equipo>>,
    /// Compartida con el hilo que firma los puntos de control (set I).
    identidad: puntos::Identidad,
    /// El identificador de este equipo, ya leído.
    device_id: std::sync::OnceLock<[u8; 32]>,
    /// Lo que enseña la ventana cada segundo de `device.sqlite`, ya leído.
    comprobaciones: Comprobaciones,
    /// Error al arrancar (no se pudo abrir `device.sqlite`, o la clave del chip falta o no
    /// coincide). Se muestra en la franja de aviso y en Ajustes.
    error_inicio: Mutex<Option<String>>,
    /// A-10 pospuesto en esta sesión: vuelve al reiniciar mientras siga sin cifrar.
    cifrado_pospuesto: AtomicBool,
    /// A-11 con «Entendido»: no vuelve mientras dure esta vez la falta de espacio.
    espacio_pospuesto: AtomicBool,
    /// A-39 con «Entendido»: no vuelve en esta sesión.
    danado_pospuesto: AtomicBool,
    /// Turno para crear la identidad: dos llamadas a la vez no crean dos claves (HU-1.54).
    creando: Mutex<()>,
    /// Carpetas compartidas (set B).
    espacios: espacios::Espacios,
    /// Las últimas acciones de esta sesión, para «Deshacer» (HU-1.47). Compartida con el hilo
    /// que añade archivos.
    deshacer: Arc<deshacer::Deshacer>,
    /// Lo que se va a añadir, a la espera de las respuestas (set M).
    anadir: anadir::Espera,
    /// Discos desconectados y carpetas que cambian de sitio (HU-1.41).
    guardian: Arc<discos::Guardian>,
    /// A-17: de qué carpetas que faltan se ha dicho «Entendido», y por qué faltaban.
    falta_vista: Mutex<Vec<(String, &'static str)>>,
    /// Lo que se ha abierto desde la app (HU-1.46).
    abiertos_aqui: marco::Abiertos,
    /// Lo que ya se ha contado con una notificación del sistema (HU-1.46).
    contadas: marco::Contadas,
}

/// La última comprobación de cada carpeta (del registro o de la carpeta), como se guarda en
/// `device.sqlite`. Leerla allí puede esperar al disco si a la vez se está firmando (`D-94`).
type Comprobaciones =
    Arc<Mutex<std::collections::HashMap<(&'static str, [u8; 16]), Option<String>>>>;

impl Nucleo {
    /// La guardada o, la primera vez, la que da `leer`.
    fn comprobacion(
        &self,
        cual: &'static str,
        id: &[u8; 16],
        leer: impl FnOnce(&Equipo) -> Resultado<Option<String>>,
    ) -> Option<String> {
        if let Some(x) = self
            .comprobaciones
            .lock()
            .ok()
            .and_then(|c| c.get(&(cual, *id)).cloned())
        {
            return x;
        }
        let x = self.con_equipo(leer).ok()?;
        if let Ok(mut c) = self.comprobaciones.lock() {
            // Si mientras se leía se ha guardado una, vale esa.
            return c.entry((cual, *id)).or_insert(x).clone();
        }
        x
    }
}

impl Drop for Nucleo {
    /// Para las lecturas en curso y las espera: al volver a abrir, continúan (set B).
    fn drop(&mut self) {
        self.espacios.cerrar();
    }
}

impl Nucleo {
    /// Arranca con la carpeta de datos y la clave de identidad de verdad del equipo. La
    /// carpeta se pide a Windows (HU-1.54).
    pub fn arrancar() -> Self {
        match Self::carpeta_del_equipo() {
            Ok(c) => {
                let clave = equipo::ACEPTA_VARIABLE_CARPETA
                    .then(|| std::env::var(equipo::VARIABLE_CLAVE).ok())
                    .flatten()
                    .filter(|x| !x.is_empty());
                Self::arrancar_en(
                    &c,
                    clave.as_deref().unwrap_or(clave_identidad::NOMBRE_CLAVE),
                )
            }
            Err(e) => Self::sin_datos(e),
        }
    }

    /// La carpeta de datos de verdad de este equipo.
    ///
    /// # Errors
    ///
    /// Si el sistema no la da.
    pub fn carpeta_del_equipo() -> Resultado<PathBuf> {
        let base = atmosphere_platform::sistema::carpeta_local_de_aplicaciones();
        equipo::carpeta_de_datos(base.as_deref()).map_err(texto)
    }

    /// Arranca con otra carpeta de datos y otro nombre de clave (en Windows). Es lo que usan
    /// las baterías para no tocar la identidad real del equipo; el camino es el mismo.
    pub fn arrancar_en(carpeta: &Path, nombre_clave: &str) -> Self {
        let (equipo, error) = match Equipo::abrir(carpeta) {
            Ok(e) => (Some(e), None),
            Err(e) => (
                None,
                Some(format!("No se pueden abrir los datos de este equipo: {e}")),
            ),
        };
        let espacios = espacios::Espacios::default();
        let guardian = Arc::new(discos::Guardian::nuevo(
            espacios.lista.clone(),
            carpeta.to_path_buf(),
            espacios.cerrando.clone(),
            Arc::default(),
            Arc::default(),
        ));
        let n = Nucleo {
            carpeta: carpeta.to_path_buf(),
            nombre_clave: nombre_clave.to_string(),
            equipo: Mutex::new(equipo),
            identidad: Arc::new(Mutex::new(None)),
            device_id: std::sync::OnceLock::new(),
            comprobaciones: Arc::default(),
            error_inicio: Mutex::new(error),
            cifrado_pospuesto: AtomicBool::new(false),
            espacio_pospuesto: AtomicBool::new(false),
            danado_pospuesto: AtomicBool::new(false),
            creando: Mutex::new(()),
            espacios,
            deshacer: Arc::default(),
            anadir: anadir::Espera::default(),
            guardian,
            falta_vista: Mutex::default(),
            abiertos_aqui: marco::Abiertos::default(),
            contadas: marco::Contadas::default(),
        };
        n.comprobar_identidad_guardada();
        n.limpiar_abiertas();
        n.cargar_freno();
        n.abrir_espacios();
        n.empezar_puntos();
        n.empezar_discos();
        n
    }

    /// El hilo que firma los puntos de control del registro (set I, HU-1.37).
    fn empezar_puntos(&self) {
        match puntos::empezar(
            self.espacios.lista.clone(),
            self.identidad.clone(),
            self.carpeta.clone(),
            self.espacios.cerrando.clone(),
            self.guardian.vueltas_puntos.clone(),
        ) {
            Ok(h) => {
                if let Ok(mut x) = self.espacios.puntos.lock() {
                    *x = Some(h);
                }
            }
            Err(e) => {
                if let Ok(mut err) = self.error_inicio.lock() {
                    *err = Some(format!("No se ha podido empezar a firmar el registro: {e}"));
                }
            }
        }
    }

    /// Arranca el hilo que mira los discos (HU-1.41).
    fn empezar_discos(&self) {
        match discos::empezar(self.guardian.clone()) {
            Ok(h) => {
                if let Ok(mut x) = self.espacios.discos.lock() {
                    *x = Some(h);
                }
            }
            Err(e) => {
                if let Ok(mut err) = self.error_inicio.lock() {
                    *err = Some(format!("No se ha podido empezar a mirar los discos: {e}"));
                }
            }
        }
    }

    /// La identidad, compartida con el hilo de los puntos.
    pub(super) fn identidad_compartida(&self) -> &puntos::Identidad {
        &self.identidad
    }

    fn sin_datos(error: String) -> Self {
        let espacios = espacios::Espacios::default();
        let guardian = Arc::new(discos::Guardian::nuevo(
            espacios.lista.clone(),
            PathBuf::new(),
            espacios.cerrando.clone(),
            Arc::default(),
            Arc::default(),
        ));
        Nucleo {
            carpeta: PathBuf::new(),
            nombre_clave: clave_identidad::NOMBRE_CLAVE.to_string(),
            equipo: Mutex::new(None),
            identidad: Arc::new(Mutex::new(None)),
            device_id: std::sync::OnceLock::new(),
            comprobaciones: Arc::default(),
            error_inicio: Mutex::new(Some(error)),
            cifrado_pospuesto: AtomicBool::new(false),
            espacio_pospuesto: AtomicBool::new(false),
            danado_pospuesto: AtomicBool::new(false),
            creando: Mutex::new(()),
            espacios,
            deshacer: Arc::default(),
            anadir: anadir::Espera::default(),
            guardian,
            falta_vista: Mutex::default(),
            abiertos_aqui: marco::Abiertos::default(),
            contadas: marco::Contadas::default(),
        }
    }

    /// Si ya hay identidad guardada, abre su clave y comprueba que es la misma y que firma.
    fn comprobar_identidad_guardada(&self) {
        let Ok(equipo) = self.equipo.lock() else {
            return;
        };
        let Some(equipo) = equipo.as_ref() else {
            return;
        };
        let Ok(Some(guardada)) = equipo.identidad() else {
            return;
        };
        // Solo donde se registró: si era el chip, no vale una clave del almacén (HU-1.54).
        let problema = match clave_identidad::abrir_con_nombre(
            &self.carpeta,
            &self.nombre_clave,
            Some(guardada.almacen),
        ) {
            Ok(Some(clave)) => match equipo.comprobar_firmante(&clave) {
                Ok(()) => {
                    if let Ok(mut i) = self.identidad.lock() {
                        *i = Some(Arc::new(clave));
                    }
                    None
                }
                Err(e) => Some(e.to_string()),
            },
            Ok(None) => Some(format!(
                "No se encuentra la clave de identidad de este equipo (huella {}). ¿Se ha \
                 borrado el chip de seguridad?",
                guardada.huella()
            )),
            Err(e) => Some(format!("No se puede abrir la clave de identidad: {e}")),
        };
        if let (Some(p), Ok(mut err)) = (problema, self.error_inicio.lock()) {
            *err = Some(p);
        }
    }

    fn con_equipo<T>(&self, f: impl FnOnce(&Equipo) -> Resultado<T>) -> Resultado<T> {
        let guarda = self.equipo.lock().map_err(texto)?;
        let equipo = guarda.as_ref().ok_or_else(|| {
            self.error()
                .unwrap_or_else(|| "Los datos de este equipo no están abiertos.".to_string())
        })?;
        f(equipo)
    }

    /// Error al arrancar, si lo hubo.
    pub fn error(&self) -> Option<String> {
        self.error_inicio.lock().ok().and_then(|e| e.clone())
    }

    /// Estado al abrir: en qué paso está el asistente.
    pub fn inicio(&self) -> Inicio {
        let paso = self
            .con_equipo(|e| e.paso().map_err(texto))
            .unwrap_or(Paso::Bienvenida);
        Inicio {
            paso: paso.nombre(),
            nombre_propuesto: equipo::nombre_propuesto(),
            version_app: env!("CARGO_PKG_VERSION"),
            error: self.error(),
        }
    }

    /// Guarda el paso del asistente y devuelve el que queda: sin identidad no se pasa de
    /// «Este equipo».
    pub fn poner_paso(&self, paso: &str) -> Resultado<&'static str> {
        let paso = Paso::de_nombre(paso).ok_or_else(|| format!("paso desconocido: {paso}"))?;
        self.con_equipo(|e| e.poner_paso(paso).map(Paso::nombre).map_err(texto))
    }

    /// V-11-E03: crea la clave de identidad en el chip y la guarda, o devuelve la que ya hay.
    ///
    /// Reglas (HU-1.54):
    /// - El nombre se comprueba antes de tocar el chip.
    /// - Sin `device.sqlite` abierta, no se toca el chip.
    /// - Con una identidad ya registrada, **solo se abre** su clave, donde se registró, y se
    ///   comprueba que es la misma. Nunca se crea otra.
    /// - Una llamada a la vez: el resto espera su turno y recibe la misma identidad.
    pub fn crear_identidad(&self, nombre: &str) -> Resultado<InfoIdentidad> {
        let nombre = equipo::validar_nombre(nombre).map_err(texto)?;
        let _turno = self.creando.lock().map_err(texto)?;
        let registrada = self.con_equipo(|e| e.identidad().map_err(texto))?;
        let clave = match &registrada {
            Some(g) => clave_identidad::abrir_con_nombre(
                &self.carpeta,
                &self.nombre_clave,
                Some(g.almacen),
            )
            .map_err(|e| format!("No se puede abrir la clave de identidad: {e}"))?
            .ok_or_else(|| {
                format!(
                    "No se encuentra la clave de identidad de este equipo (huella {}); no se \
                     crea otra.",
                    g.huella()
                )
            })?,
            None => clave_identidad::abrir_o_crear_con_nombre(&self.carpeta, &self.nombre_clave)
                .map_err(|e| format!("No se ha podido crear la identidad de este equipo: {e}"))?,
        };
        let guardada = self.con_equipo(|e| {
            let i = e
                .registrar_identidad(&clave, clave.almacen(), &nombre)
                .map_err(texto)?;
            if e.paso().map_err(texto)? <= Paso::EsteEquipo {
                e.poner_paso(Paso::Modo).map_err(texto)?;
            }
            Ok(i)
        })?;
        *self.identidad.lock().map_err(texto)? = Some(Arc::new(clave));
        Ok(InfoIdentidad::from(&guardada))
    }

    /// V-11-E04: solo «Entre mis equipos» está disponible.
    pub fn elegir_modo(&self, modo: &str) -> Resultado<()> {
        let modo = match modo {
            "p2p" => Modo::EntreMisEquipos,
            "nodo" => Modo::ConNodo,
            otro => return Err(format!("modo desconocido: {otro}")),
        };
        self.con_equipo(|e| e.elegir_modo(modo).map_err(texto))
    }

    /// V-11-E05 y V-13-E02/E03: estado del volumen del sistema y de los discos de las
    /// carpetas compartidas (set B), sin repetir.
    pub fn volumenes(&self) -> Vec<InfoVolumen> {
        let mut raices = vec![(volumen::raiz_del_sistema(), false)];
        for r in self
            .con_equipo(|e| e.espacios().map_err(texto))
            .unwrap_or_default()
            .into_iter()
            .filter(|r| r.estado != "archivado")
        {
            if let Ok(v) = atmosphere_platform::carpetas::volumen_de(&r.raiz) {
                let ya = raices.iter().position(|x| {
                    x.0.to_string_lossy()
                        .eq_ignore_ascii_case(&v.raiz.to_string_lossy())
                });
                match ya {
                    Some(i) => raices[i].1 = true,
                    None => raices.push((v.raiz, true)),
                }
            }
        }
        raices
            .iter()
            .map(|(r, con)| {
                let mut i: InfoVolumen = volumen::estado(r).into();
                i.con_carpetas = *con;
                i.poco_espacio =
                    *con && matches!((i.libre, i.reserva), (Some(l), Some(r)) if l < r);
                i
            })
            .collect()
    }

    /// V-13: todo lo de Ajustes y estado.
    pub fn ajustes(&self) -> Ajustes {
        let (identidad, device) = self
            .con_equipo(|e| {
                Ok((
                    e.identidad().map_err(texto)?,
                    e.version_esquema().map_err(texto)?,
                ))
            })
            .unwrap_or((None, 0));
        Ajustes {
            version_app: env!("CARGO_PKG_VERSION"),
            esquemas: Esquemas {
                device,
                space: DbKind::Space.latest_version(),
                replica: DbKind::Replica.latest_version(),
                sqlite: db::sqlite_version(),
            },
            identidad: identidad.as_ref().map(InfoIdentidad::from),
            volumenes: self.volumenes(),
            freno: self.numero_freno(),
            error: self.error(),
        }
    }

    /// V-13-E08: cambia el nombre del equipo.
    pub fn cambiar_nombre(&self, nombre: &str) -> Resultado<String> {
        self.con_equipo(|e| e.cambiar_nombre(nombre).map_err(texto))
    }

    /// V-15-E04: avisos de nivel de app, el más grave primero.
    pub fn avisos(&self) -> Vec<Aviso> {
        let mut lista = Vec::new();
        if let Some(e) = self.error() {
            lista.push(Aviso {
                id: "error",
                nivel: "peligro",
                titulo: "Atmosphere no puede funcionar con normalidad.".into(),
                texto: e,
                ayuda_cifrado: false,
                posponer: false,
                texto_posponer: "",
                ver_espacio: false,
                ver_lista: None,
                ver_carpeta: None,
            });
        }
        if !self.cifrado_pospuesto.load(Ordering::Relaxed) {
            // A-10, con el texto de INTERFAZ 6: el disco del sistema y los de las carpetas
            // compartidas (set B).
            let sin_cifrar: Vec<String> = self
                .volumenes()
                .into_iter()
                .filter(|v| v.cifrado == "sin_cifrar")
                .map(|v| v.raiz)
                .collect();
            if !sin_cifrar.is_empty() {
                let titulo = match sin_cifrar.as_slice() {
                    [uno] => format!("El disco {uno} no está cifrado."),
                    [resto @ .., ultimo] => {
                        format!(
                            "Los discos {} y {ultimo} no están cifrados.",
                            resto.join(", ")
                        )
                    }
                    [] => String::new(),
                };
                lista.push(Aviso {
                    id: "A-10",
                    nivel: "aviso",
                    titulo,
                    texto: "Si alguien se lleva el equipo o el disco, podrá leer tus carpetas \
                            compartidas y todo su historial. Activa BitLocker para protegerlo."
                        .into(),
                    ayuda_cifrado: true,
                    posponer: true,
                    texto_posponer: "Recordármelo más tarde",
                    ver_espacio: false,
                    ver_lista: None,
                    ver_carpeta: None,
                });
            }
        }
        // A-11 (HU-1.40): por cada disco con carpetas compartidas sin espacio por encima de la
        // reserva. Va antes que A-10: es peligro.
        let poco = self.poco_espacio();
        if poco.is_empty() {
            self.espacio_pospuesto.store(false, Ordering::Relaxed);
        } else if !self.espacio_pospuesto.load(Ordering::Relaxed) {
            for (disco, libre, reserva) in poco {
                let aviso = Aviso {
                    id: "A-11",
                    nivel: "peligro",
                    titulo: format!("Queda poco espacio en {disco}."),
                    texto: format!(
                        "Quedan {} libres y Atmosphere reserva {}. Seguimos registrando los \
                         cambios, pero no podemos guardar las versiones anteriores de lo que \
                         cambies fuera de Atmosphere hasta que liberes espacio. Aparecerán como \
                         «contenido no conservado».",
                        espacios::tamano_legible(libre),
                        espacios::tamano_legible(reserva)
                    ),
                    ayuda_cifrado: false,
                    posponer: true,
                    texto_posponer: "Entendido",
                    ver_espacio: true,
                    ver_lista: None,
                    ver_carpeta: None,
                };
                let i = usize::from(lista.first().is_some_and(|a| a.id == "error"));
                lista.insert(i, aviso);
            }
        }
        // A-17 (HU-1.41): el disco o la carpeta de una carpeta compartida no está.
        for (id, f) in self.faltan() {
            let aviso = Aviso {
                id: "A-17",
                nivel: "peligro",
                titulo: f.titulo,
                texto: f.texto,
                ayuda_cifrado: false,
                posponer: true,
                texto_posponer: "Entendido",
                ver_espacio: false,
                ver_lista: None,
                ver_carpeta: Some(id),
            };
            let i = usize::from(lista.first().is_some_and(|a| a.id == "error"));
            lista.insert(i, aviso);
        }
        // A-39 (HU-1.42): la última comprobación encontró versiones que no se pueden
        // recuperar. Peligro, detrás de los errores.
        if !self.danado_pospuesto.load(Ordering::Relaxed) {
            for (nombre, id, interna, versiones, archivos) in self.historial_danado() {
                let aviso = Aviso {
                    id: "A-39",
                    nivel: "peligro",
                    titulo: format!("Parte del historial de {nombre} está dañado."),
                    texto: format!(
                        "Afecta a {versiones} {} de {archivos} {}. Los archivos actuales no \
                         están afectados. Si tienes copia de seguridad, recupera de ella {interna}.",
                        if versiones == 1 { "versión" } else { "versiones" },
                        if archivos == 1 { "archivo" } else { "archivos" },
                    ),
                    ayuda_cifrado: false,
                    posponer: true,
                    texto_posponer: "Entendido",
                    ver_espacio: false,
                    ver_lista: Some(id),
                    ver_carpeta: None,
                };
                let i = usize::from(lista.first().is_some_and(|a| a.id == "error"));
                lista.insert(i, aviso);
            }
        }
        lista
    }

    /// Discos con carpetas compartidas por debajo de la reserva: (disco, libre, reserva).
    fn poco_espacio(&self) -> Vec<(String, u64, u64)> {
        let mut v: Vec<(String, u64, u64)> = Vec::new();
        for a in self.abiertos() {
            let est = a.vigilancia();
            if !est.sin_espacio.load(Ordering::SeqCst) {
                continue;
            }
            let disco = atmosphere_platform::carpetas::volumen_de(a.raiz()).map_or_else(
                |_| a.raiz().display().to_string(),
                |vol| {
                    let s = vol.raiz.display().to_string();
                    s.trim_end_matches(['\\', '/']).to_string()
                },
            );
            if !v.iter().any(|x| x.0 == disco) {
                v.push((
                    disco,
                    est.libre.load(Ordering::SeqCst),
                    est.reserva.load(Ordering::SeqCst),
                ));
            }
        }
        v
    }

    /// A-10: «Recordármelo más tarde». Vale para esta sesión.
    pub fn posponer_aviso(&self, id: &str) {
        match id {
            "A-10" => self.cifrado_pospuesto.store(true, Ordering::Relaxed),
            // «Entendido» en A-11: hasta que vuelva a faltar espacio otra vez.
            "A-11" => self.espacio_pospuesto.store(true, Ordering::Relaxed),
            // «Entendido» en A-39: en esta sesión (la lista sigue en Ajustes de la carpeta).
            // «Entendido» en A-17: mientras falten por lo mismo.
            "A-17" => self.entendido_que_faltan(),
            "A-39" => self.danado_pospuesto.store(true, Ordering::Relaxed),
            _ => {}
        }
    }

    /// Tamaño de la ventana guardado (HU-1.01).
    pub fn ventana(&self) -> Option<Ventana> {
        self.con_equipo(|e| e.ventana().map_err(texto))
            .ok()
            .flatten()
    }

    /// Guarda el tamaño de la ventana. `false` si está fuera de rango y no se guardó.
    pub fn guardar_ventana(&self, v: Ventana) -> Resultado<bool> {
        self.con_equipo(|e| e.guardar_ventana(v).map_err(texto))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_volumen_se_traduce_para_la_ventana() {
        let v = InfoVolumen::from(EstadoVolumen {
            raiz: "C:".into(),
            cifrado: Cifrado::SinCifrar,
            libre: Some(1),
            total: Some(2),
        });
        assert_eq!((v.raiz.as_str(), v.cifrado), ("C:", "sin_cifrar"));
        let v = InfoVolumen::from(EstadoVolumen {
            raiz: "D:".into(),
            cifrado: Cifrado::NoSePuedeComprobar,
            libre: None,
            total: None,
        });
        assert_eq!(v.cifrado, "no_se_puede");
    }

    #[test]
    fn la_identidad_se_muestra_con_huella_y_sin_clave_de_administracion() {
        use atmosphere_core::equipo::AlmacenIdentidad;
        use atmosphere_core::identidad::{FirmanteIdentidad, IdentidadEnMemoria};
        let dir = atmosphere_core::pruebas::CarpetaDePrueba::nueva("app-identidad").unwrap();
        let e = Equipo::abrir(dir.ruta()).unwrap();
        let chip = IdentidadEnMemoria::nueva().unwrap();
        let i = e
            .registrar_identidad(&chip, AlmacenIdentidad::Hardware, "PC")
            .unwrap();
        let info = InfoIdentidad::from(&i);
        assert_eq!(info.huella.len(), 19);
        assert_eq!(info.id_completo.len(), 64);
        assert_eq!(
            info.id_completo,
            identidad::hex(&identidad::id_de_publica(&chip.publica()))
        );
        assert!(info.clave_admin.contains("emparejar"));
        assert_eq!(info.modo, "Entre mis equipos");
    }

    /// Una carpeta de datos que no se puede abrir: la app arranca con el error a la vista y
    /// no deja crear la identidad.
    #[test]
    fn sin_datos_del_equipo_no_se_crea_la_identidad() {
        let dir = atmosphere_core::pruebas::CarpetaDePrueba::nueva("app-sin-datos").unwrap();
        // Un archivo donde debería ir la carpeta de datos.
        let falsa = dir.ruta().join("no-es-carpeta");
        std::fs::write(&falsa, b"x").unwrap();
        let n = Nucleo::arrancar_en(&falsa, "Atmosphere-test-sin-datos");
        assert!(n.error().is_some());
        assert_eq!(n.inicio().paso, "bienvenida");
        assert!(n.crear_identidad("PC").is_err());
        assert_eq!(n.avisos()[0].id, "error");
    }
}
