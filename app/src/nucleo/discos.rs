//! Discos que se desconectan y carpetas compartidas que cambian de sitio (set P de la fase 1,
//! HU-1.41; ARQ 6.5, DUD-26, PA-10, `D-90`; A-17, EE-08).
//!
//! **La regla.** La carpeta compartida es la que tiene su identificador, en su disco; la ruta
//! es solo el último sitio donde se vio. Si no está ahí, pasa a «no disponible» y nada de lo
//! que falta se anota como borrado: lo comprueba la propia cola justo antes de anotarlo
//! ([`Cola::con_raiz`]), así que vale para cualquier camino.
//!
//! Un hilo (`atm-discos`) mira cada 2 s:
//!
//! - las que están abiertas: si alguna ya no está en su sitio, para su trabajo y la cierra;
//! - las que faltan: si vuelven, aunque sea con otra letra, las abre como al arrancar la app
//!   (diario USN y lectura completa). Si la carpeta aparece en otro sitio de su disco, lo
//!   ofrece ([`Nucleo::actualizar_ruta`]); no la sigue sola, porque puede estar moviéndose algo
//!   a propósito.
//!
//! **Quitar el disco.** Mientras Atmosphere tiene una carpeta abierta, Windows no deja quitar
//! su disco. [`Vigia`] avisa cuando alguien lo pide: se para y se cierra todo lo de ese disco,
//! y entonces se responde que sí. Si al final no se quita, se vuelve a abrir.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use atmosphere_core::cola::Cola;
use atmosphere_core::comprobar;
use atmosphere_core::equipo::{Equipo, EspacioRegistrado};
use atmosphere_core::espacio::{self, Lector};
use atmosphere_platform::carpetas;
use atmosphere_platform::discos::{self, AvisoDisco, Vigia};
use serde::Serialize;

use super::espacios::{self, disco, mostrar, Abierto, InfoEspacio};
use super::{texto, Nucleo, Resultado};

/// Cada cuánto se mira si cada carpeta sigue en su sitio.
const MIRAR: Duration = Duration::from_secs(2);
/// Cada cuánto se atienden las peticiones de quitar un disco.
const TICK: Duration = Duration::from_millis(100);
/// Cada cuánto se busca por todo el disco una carpeta que falta.
const BUSCAR: Duration = Duration::from_secs(10);
/// Lo que se espera a soltar un disco antes de decir que no se puede quitar.
const ESPERA_SOLTAR: Duration = Duration::from_secs(15);
/// Si se soltó un disco y no se quitó, cuándo se vuelve a usar.
const SOLTADO: Duration = Duration::from_secs(30);
/// Lo mismo si el sistema dice que al final no se quitó.
const NO_SE_QUITO: Duration = Duration::from_secs(3);
/// Cada cuánto se reintenta escuchar un disco que no lo admitió.
const REINTENTAR_VIGIA: Duration = Duration::from_secs(60);

/// Lo que comparten las carpetas abiertas: el número del freno (HU-1.39).
#[derive(Debug, Default)]
pub(super) struct AjusteFreno {
    /// Archivos en 5 minutos; 0, desactivado.
    pub(super) numero: AtomicU32,
    /// Desde cuándo cuenta (ms).
    pub(super) desde: AtomicI64,
}

/// Por qué no está disponible una carpeta compartida.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Falta {
    /// Su disco no está conectado (`F:`).
    Disco(String),
    /// Se soltó su disco porque alguien lo quiere quitar.
    Soltado(String),
    /// Está en otro sitio de su disco.
    Movida(PathBuf),
    /// Está en la papelera del sistema.
    Papelera,
    /// Ya no existe en su disco.
    Carpeta,
    /// En su sitio hay otra carpeta con el mismo nombre.
    Distinta(PathBuf),
    /// Falta su historial (`.atmosphere`).
    Historial(PathBuf),
    /// Su historial es de otro equipo.
    Ajena,
    /// No se puede leer.
    Error(String),
}

/// Para la ventana: por qué falta y qué se puede hacer (EE-08, A-17).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FaltaVista {
    /// `disco`, `soltado`, `movida`, `papelera`, `carpeta`, `distinta`, `historial`, `ajena` o
    /// `error`.
    pub tipo: &'static str,
    /// Una frase.
    pub titulo: String,
    /// Qué hacer.
    pub texto: String,
    /// Dónde está ahora (solo para mostrarla): se puede actualizar la ruta.
    pub ruta_nueva: Option<String>,
}

impl Falta {
    pub(super) fn vista(&self, nombre: &str, raiz: &Path) -> FaltaVista {
        let sistema = if cfg!(windows) {
            "la Papelera de reciclaje"
        } else {
            "la Papelera"
        };
        let antes = mostrar(raiz);
        let (tipo, titulo, texto, nueva) = match self {
            Falta::Disco(d) => (
                "disco",
                format!("No se encuentra el disco {d}, donde está {nombre}."),
                "Conéctalo para seguir guardando su historial. Mientras tanto no se puede abrir."
                    .to_string(),
                None,
            ),
            Falta::Soltado(d) => (
                "soltado",
                format!("Atmosphere ha soltado el disco {d}, donde está {nombre}."),
                "Ya puedes quitarlo. Si lo dejas conectado, Atmosphere volverá a usarlo en unos \
                 segundos."
                    .to_string(),
                None,
            ),
            Falta::Movida(p) => (
                "movida",
                format!("La carpeta de {nombre} ha cambiado de sitio."),
                format!(
                    "Estaba en {antes} y ahora está en {}. Actualiza la ruta para seguir \
                     guardando su historial.",
                    mostrar(p)
                ),
                Some(mostrar(p)),
            ),
            Falta::Papelera => (
                "papelera",
                format!("La carpeta de {nombre} está en {sistema}."),
                format!(
                    "Restáurala desde {sistema} y Atmosphere seguirá solo. Su historial se \
                     conserva."
                ),
                None,
            ),
            Falta::Carpeta => (
                "carpeta",
                format!("No se encuentra la carpeta de {nombre}."),
                format!(
                    "Estaba en {antes} y ya no está en ese disco. Si la has llevado a otro \
                     disco, vuelve a ponerla ahí. Su historial se conserva."
                ),
                None,
            ),
            Falta::Distinta(p) => (
                "distinta",
                format!("En el sitio de {nombre} hay otra carpeta."),
                format!(
                    "{} no es la misma carpeta que compartiste, aunque se llame igual (por \
                     ejemplo, una copia). Si quieres seguir con esta, Atmosphere anotará como \
                     cambios lo que sea distinto.",
                    mostrar(p)
                ),
                Some(mostrar(p)),
            ),
            Falta::Historial(p) => (
                "historial",
                format!("Falta el historial de {nombre}."),
                format!(
                    "No está en {}. Tus archivos siguen en su carpeta.",
                    mostrar(p)
                ),
                None,
            ),
            Falta::Ajena => (
                "ajena",
                format!("El historial de {nombre} es de otro equipo."),
                "Solo puede guardarlo el equipo que la compartió.".to_string(),
                None,
            ),
            Falta::Error(e) => (
                "error",
                format!("No se puede leer la carpeta de {nombre}."),
                e.clone(),
                None,
            ),
        };
        FaltaVista {
            tipo,
            titulo,
            texto,
            ruta_nueva: nueva,
        }
    }
}

/// Dónde está una carpeta compartida.
#[derive(Debug, Clone)]
pub(super) struct Sitio {
    /// La carpeta.
    pub(super) raiz: PathBuf,
    /// Su carpeta interna.
    pub(super) interna: PathBuf,
    /// Su identificador en el sistema de archivos.
    pub(super) fs_id: Option<u64>,
    /// El identificador de su disco.
    pub(super) volumen_id: String,
    /// No es donde estaba, o no estaba apuntado.
    pub(super) apuntar: bool,
}

/// La parte de la ruta que cuelga de la raíz del disco.
fn dentro_del_disco(raiz: &Path, volumen_id: &str) -> PathBuf {
    use std::path::Component;
    if let Ok(r) = raiz.strip_prefix(volumen_id) {
        return r.to_path_buf();
    }
    raiz.components()
        .filter(|c| !matches!(c, Component::Prefix(_) | Component::RootDir))
        .collect()
}

/// Busca una carpeta compartida por su disco y su identificador (ARQ 6.5). Con `buscar`, si no
/// está donde se vio por última vez, la busca por todo su disco.
pub(super) fn localizar(
    r: &EspacioRegistrado,
    equipo: Option<[u8; 32]>,
    buscar: bool,
) -> Result<Sitio, Falta> {
    let tiene =
        |p: &PathBuf| espacio::archivo_existente(&espacio::carpeta_interna(p, &r.space_id)).is_ok();
    let por_id = discos::donde_monta(&r.volumen_id);
    let monta = match por_id {
        Some(p) if tiene(&p) => p,
        // Fuera de Windows el identificador es la ruta donde se monta, que puede cambiar: vale
        // el disco que tenga su historial.
        otro => match discos::conectados().into_iter().find(tiene) {
            Some(p) => p,
            None => match otro {
                Some(p) => return Err(Falta::Historial(espacio::carpeta_interna(&p, &r.space_id))),
                None => return Err(Falta::Disco(disco(&raiz_de(r)))),
            },
        },
    };
    let interna = espacio::carpeta_interna(&monta, &r.space_id);
    let error = |e: String| Falta::Error(e);
    let volumen_id = carpetas::volumen_de(&monta)
        .map_err(|e| error(format!("No se puede leer el disco: {e}")))?
        .id;
    let l = Lector::abrir(&interna)
        .map_err(|e| error(format!("No se puede abrir su historial: {e}")))?;
    let anfitrion = l.datos().map_err(|e| error(texto(e)))?.anfitrion;
    if equipo.is_some_and(|e| e != anfitrion) {
        return Err(Falta::Ajena);
    }
    let guardado = l.fs_id_de_la_raiz().map_err(|e| error(texto(e)))?;
    drop(l);
    let candidata = if r.raiz.starts_with(&monta) {
        r.raiz.clone()
    } else {
        monta.join(dentro_del_disco(&r.raiz, &r.volumen_id))
    };
    let fs_id = situar(&candidata, guardado, |id| {
        if !buscar {
            return Ok(None);
        }
        discos::buscar_por_id(&monta, id)
            .map(|p| p.filter(|p| *p != monta))
            .map_err(|e| error(format!("No se puede buscar en su disco: {e}")))
    })?;
    Ok(Sitio {
        apuntar: candidata != r.raiz || volumen_id != r.volumen_id || guardado != fs_id,
        raiz: candidata,
        interna,
        fs_id,
        volumen_id,
    })
}

/// Si la carpeta está en `candidata`, su identificador; si no, qué le pasa, con lo que
/// encuentre `buscar` por el resto del disco. Buscarla puede tardar mucho: si mientras tanto ha
/// vuelto a su sitio, está.
fn situar(
    candidata: &Path,
    guardado: Option<u64>,
    buscar: impl FnOnce(u64) -> Result<Option<PathBuf>, Falta>,
) -> Result<Option<u64>, Falta> {
    // `Some` si está y es ella.
    let mirar = || {
        let ahi = candidata.is_dir();
        let fs_id = if ahi {
            discos::id_de_carpeta(candidata).ok()
        } else {
            None
        };
        (ahi && (guardado.is_none() || fs_id == guardado)).then_some(fs_id)
    };
    if let Some(fs_id) = mirar() {
        return Ok(fs_id);
    }
    let encontrada = guardado.map(buscar).transpose();
    if let Some(fs_id) = mirar() {
        return Ok(fs_id);
    }
    match encontrada?.flatten() {
        Some(p) if discos::en_la_papelera(&p) => Err(Falta::Papelera),
        Some(p) if p.is_dir() => Err(Falta::Movida(p)),
        _ if candidata.is_dir() => Err(Falta::Distinta(candidata.to_path_buf())),
        _ => Err(Falta::Carpeta),
    }
}

/// La raíz del disco donde se vio una carpeta por última vez, para nombrarlo.
fn raiz_de(r: &EspacioRegistrado) -> PathBuf {
    if cfg!(windows) {
        r.raiz
            .components()
            .next()
            .map_or_else(PathBuf::new, |c| PathBuf::from(c.as_os_str()))
    } else {
        PathBuf::from(&r.volumen_id)
    }
}

/// Si la carpeta `raiz` está y es la del identificador `fs_id`.
pub(super) fn en_su_sitio(raiz: &Path, fs_id: Option<u64>) -> bool {
    match fs_id {
        Some(id) => discos::id_de_carpeta(raiz).is_ok_and(|x| x == id),
        None => raiz.is_dir(),
    }
}

/// Alguien quiere quitar un disco: soltarlo y responder.
struct Quitar {
    volumen: String,
    respuesta: mpsc::Sender<bool>,
}

/// Lo que cuida el hilo `atm-discos`.
#[derive(Debug)]
pub(super) struct Guardian {
    lista: super::puntos::Lista,
    datos: PathBuf,
    cerrando: Arc<AtomicBool>,
    pub(super) freno: Arc<AjusteFreno>,
    /// Pasadas del hilo de los puntos de control: tiene abiertas las bases que mira.
    pub(super) vueltas_puntos: Arc<AtomicU64>,
    /// Una sola cosa a la vez cambia qué carpeta está abierta dónde.
    pub(super) turno: Mutex<()>,
    /// Discos soltados y hasta cuándo no se vuelven a usar.
    soltados: Mutex<HashMap<String, Instant>>,
    /// Cuándo se buscó cada carpeta que falta por todo su disco.
    buscadas: Mutex<HashMap<[u8; 16], Instant>>,
}

impl Guardian {
    pub(super) fn nuevo(
        lista: super::puntos::Lista,
        datos: PathBuf,
        cerrando: Arc<AtomicBool>,
        freno: Arc<AjusteFreno>,
        vueltas_puntos: Arc<AtomicU64>,
    ) -> Self {
        Guardian {
            lista,
            datos,
            cerrando,
            freno,
            vueltas_puntos,
            turno: Mutex::new(()),
            soltados: Mutex::default(),
            buscadas: Mutex::default(),
        }
    }

    fn abiertos(&self) -> Vec<Arc<Abierto>> {
        self.lista.lock().map(|l| l.clone()).unwrap_or_default()
    }

    /// Pone `nuevo` en el sitio de `viejo`, si sigue en la lista.
    fn cambiar(&self, viejo: &Arc<Abierto>, nuevo: &Arc<Abierto>) -> bool {
        let Ok(mut l) = self.lista.lock() else {
            return false;
        };
        match l.iter().position(|x| Arc::ptr_eq(x, viejo)) {
            Some(i) => {
                l[i] = nuevo.clone();
                true
            }
            None => false,
        }
    }

    /// Cierra una carpeta abierta y la deja como no disponible. Vuelve cuando nada de la app
    /// la usa; `false` si algo la sigue usando.
    fn cerrar(&self, a: &Arc<Abierto>, falta: Falta) -> bool {
        let nuevo = Arc::new(a.sin_ella(falta));
        if !self.cambiar(a, &nuevo) {
            return true;
        }
        a.detener();
        a.soltar_cola(ESPERA_SOLTAR / 2)
    }

    /// Una pasada: cierra las que ya no están en su sitio y abre las que han vuelto. Con
    /// `buscar`, busca ya por todo su disco las que faltan.
    pub(super) fn pasada(&self, equipo: Option<&Equipo>, buscar: bool) {
        let Ok(_turno) = self.turno.lock() else {
            return;
        };
        let Some(e) = equipo else { return };
        let Ok(registradas) = e.espacios() else {
            return;
        };
        let id_equipo = e.identidad().ok().flatten().map(|i| i.device_id);
        for a in self.abiertos() {
            if self.cerrando.load(Ordering::SeqCst) {
                return;
            }
            let sid = a.space_id();
            let Some(r) = registradas
                .iter()
                .find(|r| r.space_id == sid && r.estado != "archivado")
            else {
                continue;
            };
            let abierta = a.interna().is_some();
            if abierta && a.sigue_ahi() && !a.parada() {
                continue;
            }
            if self
                .soltados
                .lock()
                .is_ok_and(|s| s.get(&r.volumen_id).is_some_and(|t| Instant::now() < *t))
                && !abierta
            {
                continue;
            }
            // Buscarla por todo el disco, no en cada pasada.
            let toca = buscar
                || abierta
                || self
                    .buscadas
                    .lock()
                    .is_ok_and(|b| b.get(&sid).is_none_or(|t| t.elapsed() >= BUSCAR));
            match localizar(r, id_equipo, toca) {
                Ok(s) => {
                    if abierta {
                        // Volvió a su sitio entre medias, o se paró por un error del disco: se
                        // cierra y se abre otra vez, para releerla entera.
                        self.cerrar(&a, Falta::Carpeta);
                    }
                    let Some(ahora) = self.abiertos().into_iter().find(|x| x.space_id() == sid)
                    else {
                        continue;
                    };
                    self.abrir(e, &ahora, r, s, id_equipo);
                }
                Err(f) => {
                    if toca {
                        if let Ok(mut b) = self.buscadas.lock() {
                            b.insert(sid, Instant::now());
                        }
                    } else if matches!(f, Falta::Carpeta | Falta::Distinta(_))
                        && matches!(a.falta(), Some(Falta::Movida(_) | Falta::Papelera))
                    {
                        // Sin buscar no se sabe más de lo que ya se sabía.
                        continue;
                    }
                    if abierta {
                        self.cerrar(&a, f);
                    } else if a.falta() != Some(&f) {
                        self.cambiar(&a, &Arc::new(a.sin_ella(f)));
                    }
                }
            }
        }
    }

    /// Abre en `s` una carpeta que no estaba disponible y apunta dónde está.
    fn abrir(
        &self,
        e: &Equipo,
        viejo: &Arc<Abierto>,
        r: &EspacioRegistrado,
        s: Sitio,
        equipo: Option<[u8; 32]>,
    ) {
        if s.apuntar {
            let _ = e.situar_espacio(&r.space_id, &s.raiz, &s.volumen_id);
        }
        let nuevo = espacios::abierto_en(r, s, &self.freno);
        if self.cambiar(viejo, &nuevo) {
            if let Ok(mut b) = self.buscadas.lock() {
                b.remove(&r.space_id);
            }
            espacios::poner_en_marcha(&nuevo, equipo);
        }
    }

    /// Suelta todo lo que Atmosphere tiene abierto en un disco, para que se pueda quitar.
    /// `true` si no queda nada abierto.
    pub(super) fn soltar(&self, volumen: &str) -> bool {
        let Ok(_turno) = self.turno.lock() else {
            return false;
        };
        if let Ok(mut s) = self.soltados.lock() {
            s.insert(volumen.to_string(), Instant::now() + SOLTADO);
        }
        let mut libre = true;
        for a in self.abiertos() {
            if a.interna().is_some() && a.volumen_id() == volumen {
                let nombre = carpetas::volumen_de(a.raiz())
                    .map_or_else(|_| disco(a.raiz()), |v| disco(&v.raiz));
                libre &= self.cerrar(&a, Falta::Soltado(nombre));
            }
        }
        // El hilo de los puntos de control suelta lo suyo en su siguiente pasada.
        let antes = self.vueltas_puntos.load(Ordering::SeqCst);
        let limite = Instant::now() + ESPERA_SOLTAR / 2;
        while self.vueltas_puntos.load(Ordering::SeqCst) < antes + 2 {
            if Instant::now() >= limite || self.cerrando.load(Ordering::SeqCst) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        libre
    }

    /// El sistema ha dicho qué pasó al final con el disco.
    fn acabo(&self, volumen: &str, aviso: AvisoDisco) {
        if let Ok(mut s) = self.soltados.lock() {
            match aviso {
                AvisoDisco::NoSeQuito => {
                    s.insert(volumen.to_string(), Instant::now() + NO_SE_QUITO);
                }
                // Ya no está: en cuanto vuelva, se abre.
                AvisoDisco::Quitado => {
                    s.remove(volumen);
                }
                AvisoDisco::QuiereQuitarse => {}
            }
        }
    }
}

/// Escucha los discos de las carpetas abiertas (menos el del sistema, que no se quita).
fn escuchar(
    g: &Arc<Guardian>,
    vigias: &mut HashMap<String, Vigia>,
    fallidos: &mut HashMap<String, Instant>,
    gastados: &mut HashSet<String>,
    pedir: &mpsc::Sender<Quitar>,
) {
    let sistema = carpetas::volumen_de(&atmosphere_platform::volumen::raiz_del_sistema())
        .map(|v| v.id)
        .unwrap_or_default();
    let en_uso: HashSet<String> = g
        .abiertos()
        .iter()
        .filter(|a| a.interna().is_some())
        .map(|a| a.volumen_id().to_string())
        .filter(|v| *v != sistema)
        .collect();
    // Un aviso ya usado no vale para la siguiente vez: se vuelve a pedir al volver a abrir.
    for v in en_uso.iter().filter(|v| gastados.remove(*v)) {
        vigias.remove(v);
    }
    for v in &en_uso {
        if vigias.contains_key(v)
            || fallidos
                .get(v)
                .is_some_and(|t| t.elapsed() < REINTENTAR_VIGIA)
        {
            continue;
        }
        let (g2, pedir, volumen) = (g.clone(), pedir.clone(), v.clone());
        let al_avisar = Arc::new(move |aviso: AvisoDisco| match aviso {
            AvisoDisco::QuiereQuitarse => {
                let (respuesta, rx) = mpsc::channel();
                let pedido = Quitar {
                    volumen: volumen.clone(),
                    respuesta,
                };
                pedir.send(pedido).is_ok() && rx.recv_timeout(ESPERA_SOLTAR).unwrap_or(false)
            }
            otro => {
                g2.acabo(&volumen, otro);
                true
            }
        });
        match Vigia::nuevo(v, al_avisar) {
            Ok(x) => {
                fallidos.remove(v);
                vigias.insert(v.clone(), x);
            }
            Err(_) => {
                fallidos.insert(v.clone(), Instant::now());
            }
        }
    }
}

/// El hilo `atm-discos`.
#[derive(Debug)]
pub(super) struct Hilo(JoinHandle<()>);

impl Hilo {
    /// Espera a que termine (con la señal de cerrar ya puesta).
    pub(super) fn terminar(self) {
        let _ = self.0.join();
    }
}

pub(super) fn empezar(g: Arc<Guardian>) -> std::io::Result<Hilo> {
    let h = std::thread::Builder::new()
        .name("atm-discos".into())
        .spawn(move || {
            let equipo = Equipo::abrir(&g.datos).ok();
            let (pedir, peticiones) = mpsc::channel::<Quitar>();
            let mut vigias = HashMap::new();
            let mut fallidos = HashMap::new();
            let mut gastados = HashSet::new();
            let mut ultima: Option<Instant> = None;
            while !g.cerrando.load(Ordering::SeqCst) {
                if let Ok(q) = peticiones.recv_timeout(TICK) {
                    let libre = g.soltar(&q.volumen);
                    let _ = q.respuesta.send(libre);
                    gastados.insert(q.volumen);
                    continue;
                }
                if ultima.is_some_and(|t| t.elapsed() < MIRAR) {
                    continue;
                }
                g.pasada(equipo.as_ref(), false);
                escuchar(&g, &mut vigias, &mut fallidos, &mut gastados, &pedir);
                ultima = Some(Instant::now());
            }
            // Antes las peticiones (quien espere respuesta la da por perdida) que los avisos,
            // que al soltarse esperan a quien esté en marcha.
            drop(peticiones);
            drop(vigias);
        })?;
    Ok(Hilo(h))
}

impl Nucleo {
    /// «Buscar otra vez»: mira ya dónde está cada carpeta que falta.
    pub fn buscar_carpetas(&self) {
        let equipo = Equipo::abrir(&self.carpeta).ok();
        self.guardian.pasada(equipo.as_ref(), true);
    }

    /// Suelta el disco de una carpeta compartida para que se pueda quitar. Lo hace solo cuando
    /// Windows lo pide; esto es para las pruebas.
    ///
    /// # Errors
    ///
    /// Si la carpeta no existe.
    #[doc(hidden)]
    pub fn soltar_disco(&self, espacio: &str) -> Resultado<bool> {
        let a = self.abierto(espacio)?;
        Ok(self.guardian.soltar(a.volumen_id()))
    }

    /// A-17 «Actualizar la ruta»: sigue con la carpeta donde está ahora.
    ///
    /// # Errors
    ///
    /// Si ya no está ahí o no se puede compartir en ese sitio.
    pub fn actualizar_ruta(&self, espacio: &str) -> Resultado<InfoEspacio> {
        let a = self.abierto(espacio)?;
        let equipo = self.id_del_equipo()?;
        {
            let _turno = self.guardian.turno.lock().map_err(texto)?;
            let r = self
                .con_equipo(|e| e.espacios().map_err(texto))?
                .into_iter()
                .find(|r| r.space_id == a.space_id())
                .ok_or("Esa carpeta compartida no existe.")?;
            let nueva = match localizar(&r, Some(equipo), true) {
                // Ha vuelto a su sitio: no hay nada que cambiar.
                Ok(_) => None,
                Err(Falta::Movida(p) | Falta::Distinta(p)) => Some(p),
                Err(f) => return Err(f.vista(&r.nombre, &r.raiz).titulo),
            };
            if let Some(p) = nueva {
                // Las mismas comprobaciones que al compartirla, sin contarla a ella (A-18).
                let (c, vol) = self.candidata(&p);
                let vol = vol.ok_or("No se puede leer su disco.")?;
                let ctx = self.contexto(Some(&r.space_id));
                let motivos: Vec<String> = comprobar::comprobar(&c, &ctx)
                    .iter()
                    .map(comprobar::Motivo::texto)
                    .collect();
                if !motivos.is_empty() {
                    return Err(motivos.join(" "));
                }
                let interna = espacio::carpeta_interna(&vol.raiz, &r.space_id);
                let fs_id = discos::id_de_carpeta(&c.ruta).ok();
                {
                    let cola = Cola::abrir(&interna, equipo).map_err(texto)?;
                    cola.situar(&r.nombre, &c.ruta, fs_id, Some(&vol.id))?;
                }
                // HU-1.43: en su historial ya consta el sitio nuevo; en el equipo, el de antes.
                atmosphere_core::fallos::punto("ruta-situada");
                self.con_equipo(|e| {
                    e.situar_espacio(&r.space_id, &c.ruta, &vol.id)
                        .map_err(texto)
                })?;
            }
        }
        self.buscar_carpetas();
        let a = self.abierto(espacio)?;
        if let Some(f) = a.falta() {
            return Err(f.vista(a.nombre(), a.raiz()).titulo);
        }
        Ok(self.info(&a))
    }

    /// A-17: las que no están disponibles y nadie ha dicho «Entendido»: identificador, clase y
    /// texto.
    pub(super) fn faltan(&self) -> Vec<(String, FaltaVista)> {
        let mut vistas = self.falta_vista.lock().unwrap_or_else(|e| e.into_inner());
        let faltan: Vec<(String, FaltaVista)> = self
            .abiertos()
            .iter()
            .filter_map(|a| {
                let v = a.falta()?.vista(a.nombre(), a.raiz());
                // Soltar el disco lo ha pedido quien lo quita: no es un problema.
                (v.tipo != "soltado").then(|| (espacios::hex(&a.space_id()), v))
            })
            .collect();
        // Al volver, un «Entendido» de antes ya no vale.
        vistas.retain(|(id, tipo)| faltan.iter().any(|(x, v)| x == id && v.tipo == *tipo));
        faltan
            .into_iter()
            .filter(|(id, v)| !vistas.iter().any(|(x, t)| x == id && *t == v.tipo))
            .collect()
    }

    pub(super) fn entendido_que_faltan(&self) {
        let f = self.faltan();
        if let Ok(mut v) = self.falta_vista.lock() {
            v.extend(f.into_iter().map(|(id, x)| (id, x.tipo)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_parte_de_dentro_del_disco() {
        assert_eq!(
            dentro_del_disco(Path::new("/mnt/usb/Fotos/2025"), "/mnt/usb"),
            PathBuf::from("Fotos/2025")
        );
        if cfg!(windows) {
            assert_eq!(
                dentro_del_disco(Path::new(r"F:\Fotos\2025"), r"\\?\Volume{x}\"),
                PathBuf::from(r"Fotos\2025")
            );
        }
    }

    /// Buscarla por el disco puede tardar segundos: lo que vale es dónde está al acabar.
    #[test]
    fn si_vuelve_mientras_se_busca_no_falta() {
        let zona = std::env::temp_dir().join(format!("atm-situar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&zona);
        let (casa, fuera) = (zona.join("Casa"), zona.join("fuera"));
        std::fs::create_dir_all(&casa).unwrap();
        let id = discos::id_de_carpeta(&casa).ok();
        assert!(id.is_some());
        assert_eq!(situar(&casa, id, |_| panic!("está: no se busca")), Ok(id));

        std::fs::rename(&casa, &fuera).unwrap();
        assert_eq!(situar(&casa, id, |_| Ok(None)), Err(Falta::Carpeta));
        assert_eq!(
            situar(&casa, id, |_| Ok(Some(fuera.clone()))),
            Err(Falta::Movida(fuera.clone()))
        );
        // Vuelve a mitad: da igual que la búsqueda no la viera, la viera fuera o fallara.
        for visto in [
            Ok(None),
            Ok(Some(fuera.clone())),
            Err(Falta::Error("disco".into())),
        ] {
            let r = situar(&casa, id, |_| {
                std::fs::rename(&fuera, &casa).unwrap();
                visto
            });
            assert_eq!(r, Ok(id));
            std::fs::rename(&casa, &fuera).unwrap();
        }
        // Y si lo que aparece es otra carpeta, no es ella.
        let r = situar(&casa, id, |_| {
            std::fs::create_dir(&casa).unwrap();
            Ok(None)
        });
        assert_eq!(r, Err(Falta::Distinta(casa.clone())));
        std::fs::remove_dir_all(&zona).unwrap();
    }

    #[test]
    fn cada_falta_se_dice_en_palabras() {
        let raiz = Path::new("F:/Casa");
        for (f, tipo, frase) in [
            (
                Falta::Disco("F:".into()),
                "disco",
                "No se encuentra el disco F:, donde está Casa.",
            ),
            (
                Falta::Movida("F:/Otra/Casa".into()),
                "movida",
                "La carpeta de Casa ha cambiado de sitio.",
            ),
            (
                Falta::Carpeta,
                "carpeta",
                "No se encuentra la carpeta de Casa.",
            ),
        ] {
            let v = f.vista("Casa", raiz);
            assert_eq!((v.tipo, v.titulo.as_str()), (tipo, frase));
            assert_eq!(v.ruta_nueva.is_some(), tipo == "movida");
            assert!(!v.texto.is_empty());
        }
    }
}
