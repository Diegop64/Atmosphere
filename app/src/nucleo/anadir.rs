//! Añadir archivos y carpetas desde la ventana (set M de la fase 1: HU-1.29, HU-1.30,
//! HU-1.31; V-01-E12 y E18; A-01, A-04, A-05, A-12; ARQ 6.9, 6.12; `D-87`).
//!
//! La ventana no maneja rutas: lo elegido (el selector de Windows o lo que se suelta desde el
//! Explorador) llega a [`Nucleo::preparar_anadir`] desde Rust. De ahí sale un [`PlanVista`] con
//! lo que hay que preguntar; hasta que se confirma no se copia nada.
//!
//! La copia va en su hilo (`atm-anadir`), con avance y «Cancelar», uno por carpeta compartida.
//! Cada archivo suelto se escribe en un temporal y se coloca sin sustituir nada. Una **carpeta
//! nueva se monta entera** en una carpeta temporal oculta al lado de su sitio y se coloca con un
//! solo renombrado: aparece completa o no aparece, y es una sola entrada en la actividad.
//!
//! Si entre la pregunta y la copia aparece otra cosa con ese nombre, se conservan las dos y se
//! dice (ARQ 6.9). Si algo falla, lo demás sigue y al final se dice qué no se añadió.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atmosphere_core::almacen::Almacen;
use atmosphere_core::anadir::{
    self, Analisis, Choque, Copiado, Elemento, ErrorCopia, Paso, Recogido, Respuesta, Sustitucion,
    TipoChoque,
};
use atmosphere_core::cola::{Cola, DatosAnadir, Sustituido, INTENCION_ANADIR};
use atmosphere_core::comprobar::reserva;
use atmosphere_core::espacio::Lector;
use atmosphere_core::indexar::{self, Pendiente};
use atmosphere_core::nombres;
use atmosphere_core::pasado;
use atmosphere_core::proteccion::{self, Proteccion};
use atmosphere_core::reconciliar::{self, CambioDisco, Observado};
use atmosphere_core::reglas::{self, Politica, Regla};
use atmosphere_platform::organizar::{self as disco, ErrorOrganizar};
use atmosphere_platform::volumen;
use serde::Serialize;

use super::deshacer::{Clase, Deshacer, Efecto};
use super::espacios::{hex, id, pedir_preparacion, Abierto};
use super::papelera::en_palabras;
use super::pasado::Pieza;
use super::vigilancia::{en_disco, leer_nuevo};
use super::{texto, Nucleo, Resultado};

/// A-01: se avisa antes de añadir más de esto (HU-1.29)…
pub const AVISAR_BYTES: u64 = 1024 * 1024 * 1024;
/// …o si se calcula que tardará más de estos segundos.
pub const AVISAR_SEGUNDOS: u64 = 10;
/// Velocidad supuesta hasta que se ha medido una copia (bytes por segundo).
const VELOCIDAD: u64 = 150 * 1024 * 1024;
/// Lo colocado se anota en la lista en grupos de como mucho estos archivos…
const POR_GRUPO: usize = 200;
/// …o cada este tiempo.
const CADA: Duration = Duration::from_millis(500);
/// Una miniatura se manda si la imagen no pasa de esto.
const MINIATURA_MAX: u64 = 30 * 1024 * 1024;
/// Cuántos nombres se detallan en cada lista.
const DETALLE_MAX: usize = 500;

/// Un nombre que cambiará (A-12).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CorregidoVista {
    /// Como estaba, desde lo elegido.
    pub original: String,
    /// Con qué nombre entrará.
    pub nombre: String,
}

/// Algo que no se añade.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OmitidoVista {
    /// Qué.
    pub ruta: String,
    /// Por qué.
    pub motivo: String,
}

/// Uno de los dos archivos de un choque.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LadoChoque {
    /// Nombre.
    pub nombre: String,
    /// Carpeta donde está (o de donde viene), con « › ».
    pub carpeta: String,
    /// Bytes.
    pub tamano: u64,
    /// Fecha (ms).
    pub fecha_ms: i64,
}

/// Una pregunta: A-04 (`nombre`) o A-05 (`contenido`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChoqueVista {
    /// `nombre` o `contenido`.
    pub tipo: &'static str,
    /// El que se añade.
    pub nuevo: LadoChoque,
    /// El que ya está.
    pub actual: LadoChoque,
    /// El nombre que tendría el nuevo si se conservan los dos.
    pub propuesta: String,
    /// Lo que se puede responder: `sustituir`, `conservar`, `omitir`, `renombrar`.
    pub opciones: Vec<&'static str>,
    /// Al sustituir, el que hay queda como versión anterior (textos y documentos, `D-87`); si
    /// no, va a la papelera.
    pub como_version: bool,
    /// El que ya está es otro de los que se añaden a la vez.
    pub de_esta_tanda: bool,
    /// Sustituirlo pide una confirmación aparte: está protegido, por él o por esa carpeta
    /// (HU-1.38).
    pub protegido: Option<String>,
}

/// Lo que se va a añadir, con lo que hay que preguntar antes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanVista {
    /// Número del plan: las respuestas van con él.
    pub n: u64,
    /// Carpeta compartida.
    pub espacio: String,
    /// Nombre de la carpeta de destino.
    pub destino: String,
    /// Archivos que se copiarían.
    pub archivos: u64,
    /// Carpetas elegidas (con las de dentro).
    pub carpetas: u64,
    /// Bytes.
    pub bytes: u64,
    /// El nombre, si es una sola cosa.
    pub nombre: Option<String>,
    /// Bytes libres en el disco, si se saben.
    pub libre: Option<u64>,
    /// La reserva de ese disco.
    pub reserva: u64,
    /// Si cabe sin tocar la reserva.
    pub cabe: bool,
    /// Segundos que tardará, más o menos.
    pub segundos: u64,
    /// Hay que enseñar A-01.
    pub avisar: bool,
    /// Nombres que cambian (los primeros; `total_corregidos`, todos).
    pub corregidos: Vec<CorregidoVista>,
    /// Cuántos nombres cambian.
    pub total_corregidos: u64,
    /// Lo que no se añade (los primeros; `total_omitidos`, todos).
    pub omitidos: Vec<OmitidoVista>,
    /// Cuánto no se añade.
    pub total_omitidos: u64,
    /// Archivos que ya están iguales en su sitio.
    pub iguales: u64,
    /// Lo que hay que preguntar.
    pub choques: Vec<ChoqueVista>,
    /// No queda nada que hacer (todo estaba ya, o nada se puede añadir).
    pub nada: bool,
}

/// Cómo terminó una tanda.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ResultadoAnadir {
    /// Archivos nuevos.
    pub anadidos: u64,
    /// Carpetas nuevas.
    pub carpetas: u64,
    /// Archivos que han sustituido a otro.
    pub sustituidos: u64,
    /// Archivos que ya estaban y han cambiado de nombre.
    pub renombrados: u64,
    /// Bytes copiados.
    pub bytes: u64,
    /// Lo que no se pudo añadir y por qué.
    pub fallidos: Vec<OmitidoVista>,
    /// Los que entraron con otro nombre porque apareció otro con el suyo mientras se copiaba.
    pub con_otro_nombre: Vec<CorregidoVista>,
    /// Se canceló a mitad.
    pub cancelado: bool,
    /// No se añadió nada de fuera: era una carpeta de un momento pasado (HU-1.35).
    pub del_pasado: bool,
    /// De esa carpeta, los archivos que no se incluyeron porque no se conservan (hasta 500).
    pub no_conservados: Vec<String>,
    /// Cuántos eran en total.
    pub total_no_conservados: u64,
    /// Lo primero que entró, para seleccionarlo (hexadecimal).
    pub id: Option<String>,
    /// La notificación.
    pub aviso: String,
    /// Lo que tardó (ms).
    pub ms: u64,
    /// Qué número de acción es, para «Deshacer» (HU-1.47).
    pub numero: Option<u64>,
}

/// El avance, para la ventana (en `InfoEspacio`).
#[derive(Debug, Clone, Serialize)]
pub struct InfoAnadir {
    /// En curso.
    pub en_curso: bool,
    /// Lo que se está copiando.
    pub nombre: String,
    /// Bytes por copiar.
    pub total: u64,
    /// Bytes copiados.
    pub hechos: u64,
    /// Archivos por copiar.
    pub total_archivos: u64,
    /// Archivos copiados.
    pub hechos_archivos: u64,
    /// Tandas terminadas en esta sesión.
    pub tandas: u64,
    /// Cómo terminó la última.
    pub ultima: Option<ResultadoAnadir>,
}

/// Lo que se está añadiendo en una carpeta compartida.
#[derive(Debug, Default)]
pub struct Estado {
    en_curso: AtomicBool,
    cancelar: AtomicBool,
    nombre: Mutex<String>,
    total: AtomicU64,
    hechos: AtomicU64,
    total_archivos: AtomicU64,
    hechos_archivos: AtomicU64,
    tandas: AtomicU64,
    /// Bytes por segundo de la última copia (0: sin medir).
    velocidad: AtomicU64,
    ultima: Mutex<Option<ResultadoAnadir>>,
}

impl Estado {
    pub(super) fn info(&self) -> InfoAnadir {
        InfoAnadir {
            en_curso: self.en_curso.load(Ordering::SeqCst),
            nombre: self.nombre.lock().map(|n| n.clone()).unwrap_or_default(),
            total: self.total.load(Ordering::SeqCst),
            hechos: self.hechos.load(Ordering::SeqCst),
            total_archivos: self.total_archivos.load(Ordering::SeqCst),
            hechos_archivos: self.hechos_archivos.load(Ordering::SeqCst),
            tandas: self.tandas.load(Ordering::SeqCst),
            ultima: self.ultima.lock().ok().and_then(|u| u.clone()),
        }
    }
}

/// Lo elegido, a la espera de las respuestas.
#[derive(Debug)]
struct Preparado {
    n: u64,
    espacio: String,
    base: String,
    fuentes: Vec<PathBuf>,
    recogido: Recogido,
    analisis: Analisis,
}

/// Lo que espera en el núcleo mientras la ventana pregunta.
#[derive(Debug, Default)]
pub(super) struct Espera {
    preparado: Mutex<Option<Preparado>>,
    /// Lo último que se soltó sobre la ventana desde el Explorador.
    soltado: Mutex<Vec<PathBuf>>,
    numero: AtomicU64,
}

fn ms(ns: i64) -> i64 {
    ns / 1_000_000
}

pub(super) fn partir(ruta: &str) -> (&str, &str) {
    ruta.rsplit_once('/').unwrap_or(("", ruta))
}

pub(super) fn unir(a: &str, b: &str) -> String {
    if a.is_empty() {
        b.to_string()
    } else {
        format!("{a}/{b}")
    }
}

/// Si `bytes` caben en un disco con `libre` bytes de `total` sin tocar la reserva (ARQ 6.1).
pub fn cabe(libre: u64, total: u64, bytes: u64) -> bool {
    bytes <= libre.saturating_sub(reserva(total))
}

/// El tipo de una imagen que la ventana sabe pintar, por su contenido (nunca por su nombre).
/// SVG no: es un documento con enlaces dentro, no una imagen.
fn tipo_de_imagen(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some("image/jpeg")
    } else if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        Some("image/gif")
    } else if b.len() > 12 && b.starts_with(b"RIFF") && &b[8..12] == b"WEBP" {
        Some("image/webp")
    } else if b.starts_with(b"BM") {
        Some("image/bmp")
    } else {
        None
    }
}

fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for t in b.chunks(3) {
        let n = (u32::from(t[0]) << 16)
            | (u32::from(*t.get(1).unwrap_or(&0)) << 8)
            | u32::from(*t.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= t.len() {
                s.push(char::from(T[(n >> (18 - 6 * i)) as usize & 63]));
            } else {
                s.push('=');
            }
        }
    }
    s
}

impl Nucleo {
    /// Prepara lo elegido para añadirlo en `carpeta` (hexadecimal; vacía = la raíz): lo
    /// recorre, corrige los nombres y busca los choques. No copia nada. Sustituye a lo que
    /// estuviera esperando.
    ///
    /// # Errors
    ///
    /// Si la carpeta no está disponible, ya se está añadiendo algo en ella o lo elegido no se
    /// puede añadir ahí.
    pub fn preparar_anadir(
        &self,
        espacio: &str,
        carpeta: &str,
        fuentes: &[PathBuf],
    ) -> Resultado<PlanVista> {
        let (l, _, _) = self.lector_y_cola(espacio)?;
        let base = if carpeta.is_empty() {
            String::new()
        } else {
            let e = id(carpeta)?;
            if !l.es_carpeta(&e).map_err(texto)? {
                return Err("Eso no es una carpeta.".into());
            }
            l.ruta_de(&e)
                .map_err(texto)?
                .ok_or("La carpeta ya no existe.")?
        };
        self.planear(espacio, &base, fuentes, &HashMap::new())
    }

    /// Lo que se soltó sobre la ventana desde el Explorador. Lo guarda el núcleo: la ventana
    /// solo dice sobre qué carpeta cayó ([`Nucleo::anadir_soltado`]).
    pub fn soltar(&self, rutas: Vec<PathBuf>) {
        if let Ok(mut s) = self.anadir.soltado.lock() {
            *s = rutas;
        }
    }

    /// Prepara lo último que se soltó ([`Nucleo::soltar`]).
    ///
    /// # Errors
    ///
    /// Los de [`Nucleo::preparar_anadir`], o si no se ha soltado nada.
    pub fn anadir_soltado(&self, espacio: &str, carpeta: &str) -> Resultado<PlanVista> {
        let rutas = std::mem::take(&mut *self.anadir.soltado.lock().map_err(texto)?);
        if rutas.is_empty() {
            return Err("No se ha soltado ningún archivo.".into());
        }
        self.preparar_anadir(espacio, carpeta, &rutas)
    }

    /// A-12: otros nombres para lo que se corrige (ruta original → nombre). Vuelve a preparar
    /// el plan.
    ///
    /// # Errors
    ///
    /// Si el plan ya no es el que espera, o un nombre no vale.
    pub fn cambiar_nombres_anadir(
        &self,
        n: u64,
        elegidos: &BTreeMap<String, String>,
    ) -> Resultado<PlanVista> {
        let (espacio, base, fuentes) = {
            let p = self.anadir.preparado.lock().map_err(texto)?;
            let p = p
                .as_ref()
                .filter(|p| p.n == n)
                .ok_or("Eso ya no se está añadiendo: vuelve a elegirlo.")?;
            (p.espacio.clone(), p.base.clone(), p.fuentes.clone())
        };
        let elegidos: HashMap<String, String> = elegidos
            .iter()
            .map(|(a, b)| (a.clone(), b.clone()))
            .collect();
        self.planear(&espacio, &base, &fuentes, &elegidos)
    }

    fn planear(
        &self,
        espacio: &str,
        base: &str,
        fuentes: &[PathBuf],
        elegidos: &HashMap<String, String>,
    ) -> Resultado<PlanVista> {
        let a = self.abierto(espacio)?;
        if a.anadir().en_curso.load(Ordering::SeqCst) {
            return Err(
                "Ya se está añadiendo algo en esta carpeta compartida: espera a que termine."
                    .into(),
            );
        }
        let (l, cola, raiz) = self.lector_y_cola(espacio)?;
        let n = self.anadir.numero.fetch_add(1, Ordering::SeqCst) + 1;
        let cerrando = self.espacios.cerrando.clone();
        // Si se pide otra cosa o se cancela, este recorrido sobra.
        let parar =
            || cerrando.load(Ordering::SeqCst) || self.anadir.numero.load(Ordering::SeqCst) != n;
        let r = anadir::recoger(
            &l,
            &raiz,
            cola.carpeta_interna(),
            base,
            fuentes,
            elegidos,
            &parar,
        )?;
        let x = anadir::analizar(&l, &raiz, &r, &parar)?;
        let avisa = self.con_equipo(|e| e.avisar_al_anadir(&a.space_id()).map_err(texto))?;
        let destino = if base.is_empty() {
            a.nombre().to_string()
        } else {
            partir(base).1.to_string()
        };
        let v = vista(
            n,
            espacio,
            a.nombre(),
            destino,
            &raiz,
            a.anadir(),
            &r,
            &x,
            avisa,
            &|c| protegido_por(&l, c),
        );
        *self.anadir.preparado.lock().map_err(texto)? = Some(Preparado {
            n,
            espacio: espacio.to_string(),
            base: base.to_string(),
            fuentes: fuentes.to_vec(),
            recogido: r,
            analisis: x,
        });
        Ok(v)
    }

    /// La miniatura de uno de los dos archivos de un choque (`nuevo` o el que está), como
    /// `data:` para la ventana. `None` si no es una imagen que la ventana sepa pintar o es muy
    /// grande.
    ///
    /// # Errors
    ///
    /// Si el plan ya no es el que espera.
    pub fn miniatura_anadir(
        &self,
        n: u64,
        choque: usize,
        nuevo: bool,
    ) -> Resultado<Option<String>> {
        let ruta = {
            let p = self.anadir.preparado.lock().map_err(texto)?;
            let p = p
                .as_ref()
                .filter(|p| p.n == n)
                .ok_or("Eso ya no se está añadiendo.")?;
            let c = p
                .analisis
                .choques
                .get(choque)
                .ok_or("Ese choque no existe.")?;
            if nuevo {
                p.recogido.elementos[c.elemento].origen.clone()
            } else if c.actual.file_id.is_none() && matches!(c.tipo, TipoChoque::Contenido { .. }) {
                // Otro de los que se añaden: tiene el mismo contenido que este.
                p.recogido.elementos[c.elemento].origen.clone()
            } else {
                nombres::ruta_en_disco(self.abierto(&p.espacio)?.raiz(), &c.actual.ruta)
            }
        };
        let Ok(m) = std::fs::metadata(&ruta) else {
            return Ok(None);
        };
        if !m.is_file() || m.len() > MINIATURA_MAX {
            return Ok(None);
        }
        let Ok(b) = std::fs::read(&ruta) else {
            return Ok(None);
        };
        Ok(tipo_de_imagen(&b).map(|t| format!("data:{t};base64,{}", base64(&b))))
    }

    /// «Cancelar» antes de empezar: se olvida lo elegido (y se para si aún se estaba
    /// mirando). No cambia nada.
    pub fn olvidar_anadir(&self) {
        self.anadir.numero.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut p) = self.anadir.preparado.lock() {
            *p = None;
        }
    }

    /// Empieza a añadir lo preparado, con la respuesta a cada choque. Vuelve enseguida; el
    /// avance y el resultado llegan con [`Nucleo::espacios`].
    ///
    /// # Errors
    ///
    /// Si el plan ya no es el que espera, falta alguna respuesta, no cabe o ya se está
    /// añadiendo algo ahí.
    pub fn confirmar_anadir(
        &self,
        n: u64,
        respuestas: &[String],
        no_avisar: bool,
    ) -> Resultado<()> {
        self.confirmar_anadir_con(n, respuestas, no_avisar, false)
    }

    /// Como [`Nucleo::confirmar_anadir`]. `protegidos`: se ha confirmado aparte que se sustituye
    /// lo que esté protegido (HU-1.38).
    ///
    /// # Errors
    ///
    /// Los de [`Nucleo::confirmar_anadir`], o si se sustituye algo protegido sin confirmarlo.
    pub fn confirmar_anadir_con(
        &self,
        n: u64,
        respuestas: &[String],
        no_avisar: bool,
        protegidos: bool,
    ) -> Resultado<()> {
        let respuestas = respuestas
            .iter()
            .map(|r| Respuesta::de_nombre(r).ok_or_else(|| format!("Respuesta desconocida: {r}")))
            .collect::<Resultado<Vec<_>>>()?;
        let mut espera = self.anadir.preparado.lock().map_err(texto)?;
        let p = espera
            .as_ref()
            .filter(|p| p.n == n)
            .ok_or("Eso ya no se está añadiendo: vuelve a elegirlo.")?;
        let pasos = anadir::resolver(&p.recogido, &p.analisis, &respuestas)?;
        let bytes = anadir::bytes_de(&p.recogido, &pasos);
        let espacio = p.espacio.clone();
        let (l, cola, raiz) = self.lector_y_cola(&espacio)?;
        if !protegidos {
            let hay = p
                .analisis
                .choques
                .iter()
                .zip(&respuestas)
                .find(|(c, r)| **r == Respuesta::Sustituir && protegido_por(&l, c).is_some());
            if let Some((c, _)) = hay {
                return Err(format!(
                    "«{}» está protegido: hay que confirmar que se sustituye.",
                    partir(&c.actual.ruta).1
                ));
            }
        }
        if let Some((libre, total)) = volumen::espacio_libre(&raiz) {
            if !cabe(libre, total, bytes) {
                return Err("No cabe: no se ha añadido nada.".into());
            }
        }
        let a = self.abierto(&espacio)?;
        if no_avisar {
            self.con_equipo(|e| e.no_avisar_al_anadir(&a.space_id()).map_err(texto))?;
        }
        let archivos = pasos
            .iter()
            .filter(|p| matches!(p, Paso::Nuevo { .. } | Paso::Sustituir { .. }))
            .count() as u64;
        let iguales = p.analisis.iguales.len() as u64;
        let recogido = p.recogido.clone();
        lanzar_tanda(
            (&a, &self.deshacer),
            &cola,
            &raiz,
            recogido,
            (bytes, archivos),
            move |t| t.hacer(&pasos),
            move |r| aviso(r, iguales),
        )?;
        *espera = None;
        Ok(())
    }

    /// «Cancelar» mientras se copia: lo ya añadido se queda; lo que estaba a medias, no.
    ///
    /// # Errors
    ///
    /// Si la carpeta no existe.
    pub fn cancelar_anadir(&self, espacio: &str) -> Resultado<()> {
        self.abierto(espacio)?
            .anadir()
            .cancelar
            .store(true, Ordering::SeqCst);
        Ok(())
    }
}

/// Quién protege el archivo que está en un choque (él, o el nombre de la carpeta).
fn protegido_por(l: &Lector, c: &Choque) -> Option<String> {
    let id = c.actual.file_id?;
    match proteccion::de(l.conexion(), &id).ok()? {
        Proteccion::No => None,
        Proteccion::Propia => Some(String::new()),
        Proteccion::Heredada(_, n) => Some(n),
    }
}

/// Lanza una tanda en su hilo (`atm-anadir`), con su avance: `que` hace el trabajo y `aviso`
/// pone la notificación del final. `(bytes, archivos)`, lo que se va a copiar.
///
/// # Errors
///
/// Si ya hay otra en la carpeta compartida.
pub(super) fn lanzar_tanda(
    (a, memoria): (&Arc<Abierto>, &Arc<Deshacer>),
    cola: &Arc<Cola>,
    raiz: &Path,
    recogido: Recogido,
    (bytes, archivos): (u64, u64),
    que: impl FnOnce(&mut Tanda<'_>) -> Result<(), Parar> + Send + 'static,
    aviso: impl FnOnce(&ResultadoAnadir) -> String + Send + 'static,
) -> Resultado<()> {
    let est = a.anadir();
    if est.en_curso.swap(true, Ordering::SeqCst) {
        return Err("Ya se está añadiendo algo en esta carpeta compartida.".into());
    }
    est.cancelar.store(false, Ordering::SeqCst);
    est.hechos.store(0, Ordering::SeqCst);
    est.hechos_archivos.store(0, Ordering::SeqCst);
    est.total.store(bytes, Ordering::SeqCst);
    est.total_archivos.store(archivos, Ordering::SeqCst);
    let cerrando = a.parar().clone();
    let (a2, cola, raiz) = (a.clone(), cola.clone(), raiz.to_path_buf());
    let memoria = memoria.clone();
    let hilo = std::thread::Builder::new()
        .name("atm-anadir".into())
        .spawn(move || {
            let t0 = Instant::now();
            let mut t = Tanda {
                a: &a2,
                cola: &cola,
                raiz: &raiz,
                cerrando: &cerrando,
                r: &recogido,
                reglas: Lector::abrir(cola.carpeta_interna())
                    .and_then(|l| l.reglas())
                    .unwrap_or_default(),
                por_anotar: Vec::new(),
                desde: Instant::now(),
                res: ResultadoAnadir::default(),
                efectos: Vec::new(),
            };
            let fin = que(&mut t);
            t.anotar();
            let mut res = std::mem::take(&mut t.res);
            let efectos = std::mem::take(&mut t.efectos);
            if let Err(e) = fin {
                match e {
                    Parar::Cancelado => res.cancelado = true,
                    Parar::Error(m) => res.fallidos.push(OmitidoVista {
                        ruta: "Lo que faltaba".into(),
                        motivo: m,
                    }),
                }
            }
            let est = a2.anadir();
            res.ms = u64::try_from(t0.elapsed().as_millis()).unwrap_or(u64::MAX);
            if res.bytes > 16 * 1024 * 1024 && res.ms > 0 {
                est.velocidad
                    .store(res.bytes.saturating_mul(1000) / res.ms, Ordering::SeqCst);
            }
            res.aviso = aviso(&res);
            let que = que_se_anadio(&cola, &res, &efectos);
            res.numero = memoria.apuntar(&hex(&a2.space_id()), Clase::Anadir, que, efectos);
            if let Ok(mut u) = est.ultima.lock() {
                *u = Some(res);
            }
            est.tandas.fetch_add(1, Ordering::SeqCst);
            est.en_curso.store(false, Ordering::SeqCst);
            if !cerrando.load(Ordering::SeqCst) {
                // Su historial (la huella, y las versiones de textos y documentos).
                if let Some(h) = pedir_preparacion(&a2, &cola, &cerrando) {
                    let _ = h.join();
                }
            }
        });
    match hilo {
        Ok(h) => {
            a.apuntar_hilo(h);
            Ok(())
        }
        Err(e) => {
            est.en_curso.store(false, Ordering::SeqCst);
            Err(texto(e))
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn vista(
    n: u64,
    espacio: &str,
    nombre_espacio: &str,
    destino: String,
    raiz: &Path,
    est: &Estado,
    r: &Recogido,
    x: &Analisis,
    avisa: bool,
    protegido: &dyn Fn(&Choque) -> Option<String>,
) -> PlanVista {
    let archivos = r.elementos.iter().filter(|e| !e.carpeta).count() as u64;
    let iguales = x.iguales.len() as u64;
    let bytes = r.bytes
        - x.iguales
            .iter()
            .map(|i| r.elementos[*i].tamano)
            .sum::<u64>();
    let hueco = volumen::espacio_libre(raiz);
    let velocidad = match est.velocidad.load(Ordering::SeqCst) {
        0 => VELOCIDAD,
        v => v,
    };
    let segundos = bytes.div_ceil(velocidad);
    let cabe = hueco.is_none_or(|(l, t)| cabe(l, t, bytes));
    let en = |ruta: &str| {
        let c = partir(ruta).0;
        if c.is_empty() {
            nombre_espacio.to_string()
        } else {
            format!("{nombre_espacio} › {}", c.replace('/', " › "))
        }
    };
    let choques = x
        .choques
        .iter()
        .map(|c| {
            let e = &r.elementos[c.elemento];
            let opciones = [
                (Respuesta::Sustituir, "sustituir"),
                (Respuesta::Omitir, "omitir"),
                (Respuesta::Renombrar, "renombrar"),
                (Respuesta::Conservar, "conservar"),
            ]
            .into_iter()
            .filter(|(x, _)| c.admite(*x))
            .map(|(_, n)| n)
            .collect();
            ChoqueVista {
                tipo: match c.tipo {
                    TipoChoque::Nombre { .. } => "nombre",
                    TipoChoque::Contenido { .. } => "contenido",
                },
                nuevo: LadoChoque {
                    nombre: partir(&e.destino).1.to_string(),
                    carpeta: en(&e.destino),
                    tamano: e.tamano,
                    fecha_ms: ms(e.mtime_ns),
                },
                actual: LadoChoque {
                    nombre: partir(&c.actual.ruta).1.to_string(),
                    carpeta: en(&c.actual.ruta),
                    tamano: c.actual.tamano,
                    fecha_ms: ms(c.actual.mtime_ns),
                },
                propuesta: c.propuesta.clone(),
                opciones,
                como_version: matches!(
                    c.tipo,
                    TipoChoque::Nombre {
                        sustituir: Some(Sustitucion::Version)
                    }
                ),
                de_esta_tanda: c.actual.file_id.is_none()
                    && matches!(c.tipo, TipoChoque::Contenido { .. }),
                protegido: protegido(c),
            }
        })
        .collect();
    let altos: Vec<&Elemento> = r
        .elementos
        .iter()
        .filter(|e| !e.original.contains('/'))
        .collect();
    PlanVista {
        n,
        espacio: espacio.to_string(),
        destino,
        archivos: archivos - iguales,
        carpetas: r.elementos.iter().filter(|e| e.carpeta).count() as u64,
        bytes,
        nombre: (altos.len() == 1).then(|| partir(&altos[0].destino).1.to_string()),
        libre: hueco.map(|h| h.0),
        reserva: hueco.map_or(0, |h| reserva(h.1)),
        cabe,
        segundos,
        avisar: avisa && (bytes > AVISAR_BYTES || segundos > AVISAR_SEGUNDOS),
        corregidos: r
            .corregidos
            .iter()
            .take(DETALLE_MAX)
            .map(|c| CorregidoVista {
                original: c.original.clone(),
                nombre: c.nombre.clone(),
            })
            .collect(),
        total_corregidos: r.corregidos.len() as u64,
        omitidos: r
            .omitidos
            .iter()
            .take(DETALLE_MAX)
            .map(|(ruta, motivo)| OmitidoVista {
                ruta: ruta.clone(),
                motivo: motivo.clone(),
            })
            .collect(),
        total_omitidos: r.omitidos.len() as u64,
        iguales,
        choques,
        nada: archivos == iguales && r.elementos.iter().all(|e| !e.carpeta || e.ya_esta),
    }
}

pub(super) fn cuantos(n: u64, uno: &str, varios: &str) -> String {
    if n == 1 {
        format!("1 {uno}")
    } else {
        format!("{n} {varios}")
    }
}

/// «añadir 5 archivos», para el menú.
fn que_se_anadio(cola: &Cola, r: &ResultadoAnadir, efectos: &[Efecto]) -> String {
    let nombre = r.id.as_deref().and_then(|i| {
        let l = Lector::abrir(cola.carpeta_interna()).ok()?;
        let ruta = l.ruta_de(&id(i).ok()?).ok()??;
        Some(partir(&ruta).1.to_string())
    });
    let verbo = if r.del_pasado { "restaurar" } else { "añadir" };
    match nombre {
        Some(n) if efectos.len() == 1 || r.anadidos + r.sustituidos == 1 => {
            format!("{verbo} «{n}»")
        }
        _ => format!(
            "{verbo} {}",
            cuantos(r.anadidos + r.sustituidos, "archivo", "archivos")
        ),
    }
}

/// La notificación del final.
fn aviso(r: &ResultadoAnadir, iguales: u64) -> String {
    let mut p = Vec::new();
    if r.anadidos > 0 {
        p.push(cuantos(r.anadidos, "archivo añadido", "archivos añadidos"));
    } else if r.carpetas > 0 {
        p.push(cuantos(r.carpetas, "carpeta añadida", "carpetas añadidas"));
    }
    if r.sustituidos > 0 {
        p.push(cuantos(r.sustituidos, "sustituido", "sustituidos"));
    }
    if r.renombrados > 0 {
        p.push(cuantos(r.renombrados, "renombrado", "renombrados"));
    }
    if iguales > 0 {
        p.push(cuantos(iguales, "ya estaba", "ya estaban"));
    }
    let mut s = if p.is_empty() {
        "No se ha añadido nada".to_string()
    } else {
        p.join(", ")
    };
    if r.cancelado {
        s = format!("Cancelado. {s}");
    }
    if !r.con_otro_nombre.is_empty() {
        s.push_str(&format!(
            ". Apareció otro con el mismo nombre mientras se copiaba, así que se han conservado los dos: {}",
            r.con_otro_nombre
                .iter()
                .take(3)
                .map(|c| format!("«{}»", c.nombre))
                .collect::<Vec<_>>()
                .join(", ")
        ));
    }
    if let Some(f) = r.fallidos.first() {
        s.push_str(&format!(
            ". {} no se {} añadir: «{}» ({})",
            cuantos(r.fallidos.len() as u64, "elemento", "elementos"),
            if r.fallidos.len() == 1 {
                "pudo"
            } else {
                "pudieron"
            },
            f.ruta,
            f.motivo
        ));
    }
    s
}

/// Por qué se deja una tanda a medias.
pub(super) enum Parar {
    Cancelado,
    /// No tiene sentido seguir (no queda sitio).
    Error(String),
}

/// Lo que se hace con un archivo que no se pudo añadir: seguir con los demás.
type Hecho<T> = Result<Result<T, String>, Parar>;

/// Una tanda en marcha (lo que hace el hilo).
pub(super) struct Tanda<'a> {
    a: &'a Arc<Abierto>,
    cola: &'a Arc<Cola>,
    raiz: &'a Path,
    cerrando: &'a AtomicBool,
    r: &'a Recogido,
    reglas: Vec<Regla>,
    /// Rutas ya colocadas que faltan por anotar en la lista.
    por_anotar: Vec<String>,
    desde: Instant,
    pub(super) res: ResultadoAnadir,
    /// Lo que va cambiando en la lista, para «Deshacer».
    efectos: Vec<Efecto>,
}

/// Renombra sin sustituir. En Windows, el antivirus o el indexador abren un momento lo que
/// acaba de aparecer (y con algo abierto dentro, una carpeta no se deja renombrar): se
/// reintenta durante unos 5 s.
fn renombrar_con_paciencia(raiz: &Path, desde: &str, hacia: &str) -> Result<(), ErrorOrganizar> {
    let limite = Instant::now() + Duration::from_secs(5);
    // ERROR_ACCESS_DENIED (5): lo que da Windows con algo abierto dentro de la carpeta.
    let pasajero = |e: &ErrorOrganizar| match e {
        ErrorOrganizar::EnUso => true,
        ErrorOrganizar::Io(e) => cfg!(windows) && e.raw_os_error() == Some(5),
        _ => false,
    };
    loop {
        match disco::renombrar(raiz, desde, hacia) {
            Err(e) if pasajero(&e) && Instant::now() < limite => {
                std::thread::sleep(Duration::from_millis(100));
            }
            r => return r,
        }
    }
}

static CARPETAS: AtomicU64 = AtomicU64::new(0);

impl Tanda<'_> {
    fn parar(&self) -> bool {
        self.a.anadir().cancelar.load(Ordering::SeqCst) || self.cerrando.load(Ordering::SeqCst)
    }

    fn fallo(&mut self, ruta: &str, motivo: String) {
        self.res.fallidos.push(OmitidoVista {
            ruta: ruta.to_string(),
            motivo,
        });
    }

    fn hacer(&mut self, pasos: &[Paso]) -> Result<(), Parar> {
        let mut i = 0;
        // «Renombrar la existente» dentro de una carpeta nueva: cuando la carpeta ya está.
        while i < pasos.len() {
            if self.parar() {
                return Err(Parar::Cancelado);
            }
            match &pasos[i] {
                Paso::Carpeta { destino } => {
                    let dentro = format!("{destino}/");
                    let fin = pasos[i + 1..]
                        .iter()
                        .position(|p| match p {
                            Paso::Carpeta { destino } | Paso::Nuevo { destino, .. } => {
                                !destino.starts_with(&dentro)
                            }
                            Paso::Renombrar { elemento, .. } => {
                                !self.r.elementos[*elemento].destino.starts_with(&dentro)
                            }
                            Paso::Sustituir { .. } => true,
                        })
                        .map_or(pasos.len(), |n| i + 1 + n);
                    self.carpeta_nueva(destino, &pasos[i + 1..fin])?;
                    for p in &pasos[i + 1..fin] {
                        if let Paso::Renombrar {
                            elemento,
                            file_id,
                            nombre,
                        } = p
                        {
                            self.renombrar(*elemento, file_id, nombre);
                        }
                    }
                    i = fin;
                    continue;
                }
                Paso::Nuevo { elemento, destino } => {
                    let e = &self.r.elementos[*elemento];
                    match self.nuevo(e, destino)? {
                        Ok(()) => self.res.anadidos += 1,
                        Err(m) => self.fallo(&e.original, m),
                    }
                }
                Paso::Sustituir {
                    elemento,
                    file_id,
                    destino,
                    como,
                } => {
                    self.anotar();
                    let e = &self.r.elementos[*elemento];
                    let hecho = match como {
                        Sustitucion::Version => self.version_nueva(e, file_id, destino)?,
                        Sustitucion::Papelera => self.a_la_papelera(e, file_id, destino)?,
                    };
                    match hecho {
                        Ok(()) => self.res.sustituidos += 1,
                        Err(m) => self.fallo(&e.original, m),
                    }
                }
                Paso::Renombrar {
                    elemento,
                    file_id,
                    nombre,
                } => self.renombrar(*elemento, file_id, nombre),
            }
            i += 1;
        }
        Ok(())
    }

    /// Copia `e` a un temporal en `carpeta`, con el avance.
    fn copiar(&mut self, e: &Elemento, carpeta: &str) -> Hecho<Copiado> {
        if e.tamano > 32 * 1024 * 1024 {
            // Lo ya colocado no espera a que termine uno grande.
            self.anotar();
        }
        let est = self.a.anadir();
        if let Ok(mut n) = est.nombre.lock() {
            *n = partir(&e.destino).1.to_string();
        }
        let antes = est.hechos.load(Ordering::SeqCst);
        let r = anadir::copiar(self.raiz, carpeta, e, &mut |n| {
            est.hechos.fetch_add(n, Ordering::SeqCst);
            !self.parar()
        });
        est.hechos_archivos.fetch_add(1, Ordering::SeqCst);
        est.hechos.store(antes + e.tamano, Ordering::SeqCst);
        match r {
            Ok(c) => {
                self.res.bytes += e.tamano;
                // HU-1.29: copiado en su temporal, sin colocar.
                atmosphere_core::fallos::punto("anadir-copiado");
                Ok(Ok(c))
            }
            Err(ErrorCopia::Cancelada) => Err(Parar::Cancelado),
            Err(ErrorCopia::SinSitio) => Err(Parar::Error(ErrorCopia::SinSitio.to_string())),
            Err(x) => Ok(Err(x.to_string())),
        }
    }

    /// Coloca `desde` en `destino` sin sustituir. Si el sitio se ha ocupado, con un nombre
    /// libre (ARQ 6.9: conservar las dos y avisar). Devuelve dónde quedó.
    fn colocar(&mut self, desde: &str, destino: &str) -> Result<String, String> {
        let mut hacia = destino.to_string();
        for _ in 0..40u32 {
            match renombrar_con_paciencia(self.raiz, desde, &hacia) {
                Ok(()) => {
                    if hacia != destino {
                        self.res.con_otro_nombre.push(CorregidoVista {
                            original: destino.to_string(),
                            nombre: partir(&hacia).1.to_string(),
                        });
                    }
                    return Ok(hacia);
                }
                Err(ErrorOrganizar::Existe) => {
                    let (c, n) = partir(destino);
                    let libre = nombres::libre(n, |k| {
                        std::fs::read_dir(nombres::ruta_en_disco(self.raiz, c)).is_ok_and(
                            |mut it| {
                                it.any(|e| {
                                    e.is_ok_and(|e| {
                                        e.file_name()
                                            .to_str()
                                            .is_some_and(|x| nombres::clave(x) == k)
                                    })
                                })
                            },
                        )
                    });
                    hacia = unir(c, &libre);
                }
                Err(x) => return Err(en_palabras(&x)),
            }
        }
        Err("No se ha podido colocar.".into())
    }

    fn nuevo(&mut self, e: &Elemento, destino: &str) -> Hecho<()> {
        let c = match self.copiar(e, partir(destino).0)? {
            Ok(c) => c,
            Err(m) => return Ok(Err(m)),
        };
        match self.colocar(&c.rel, destino) {
            Ok(ruta) => {
                // HU-1.29: en su sitio, todavía sin anotar.
                atmosphere_core::fallos::punto("anadir-puesto");
                self.por_anotar.push(ruta);
                if self.por_anotar.len() >= POR_GRUPO || self.desde.elapsed() > CADA {
                    self.anotar();
                }
                Ok(Ok(()))
            }
            Err(m) => {
                let _ = std::fs::remove_file(&c.temporal);
                Ok(Err(m))
            }
        }
    }

    /// El nombre de una carpeta temporal oculta dentro de `carpeta`.
    fn temporal(&self, carpeta: &str) -> String {
        unir(
            carpeta,
            &format!(
                "{}{}-9{:08}",
                atmosphere_core::papelera::PREFIJO_TEMPORAL,
                std::process::id(),
                CARPETAS.fetch_add(1, Ordering::SeqCst)
            ),
        )
    }

    /// Una carpeta nueva con todo lo de dentro: se monta en una temporal oculta y se coloca de
    /// una vez.
    fn carpeta_nueva(&mut self, destino: &str, pasos: &[Paso]) -> Result<(), Parar> {
        let temporal = self.temporal(partir(destino).0);
        if let Err(x) = disco::crear_carpeta(self.raiz, &temporal) {
            self.fallo(destino, en_palabras(&x));
            return Ok(());
        }
        let abs = nombres::ruta_en_disco(self.raiz, &temporal);
        let antes = self.res.clone();
        let r = self.montar(destino, &temporal, pasos);
        let (archivos, carpetas) = match r {
            Ok(x) => x,
            Err(p) => {
                // A medias no se deja: la carpeta entera o nada.
                let _ = std::fs::remove_dir_all(&abs);
                self.res.bytes = antes.bytes;
                return Err(p);
            }
        };
        atmosphere_core::fallos::punto("anadir-montada");
        match self.colocar(&temporal, destino) {
            Ok(ruta) => {
                atmosphere_core::fallos::punto("anadir-carpeta-puesta");
                self.res.anadidos += archivos;
                self.res.carpetas += carpetas;
                self.por_anotar.push(ruta);
                self.anotar();
            }
            Err(m) => {
                let _ = std::fs::remove_dir_all(&abs);
                self.fallo(destino, m);
            }
        }
        Ok(())
    }

    fn montar(
        &mut self,
        destino: &str,
        temporal: &str,
        pasos: &[Paso],
    ) -> Result<(u64, u64), Parar> {
        let en = |d: &str| format!("{temporal}{}", &d[destino.len()..]);
        let (mut archivos, mut carpetas) = (0, 1);
        for p in pasos {
            if self.parar() {
                return Err(Parar::Cancelado);
            }
            match p {
                Paso::Carpeta { destino: d } => match disco::crear_carpeta(self.raiz, &en(d)) {
                    Ok(()) => carpetas += 1,
                    Err(x) => self.fallo(d, en_palabras(&x)),
                },
                Paso::Nuevo {
                    elemento,
                    destino: d,
                } => {
                    let e = &self.r.elementos[*elemento];
                    let hacia = en(d);
                    match self.copiar(e, partir(&hacia).0)? {
                        Ok(c) => match renombrar_con_paciencia(self.raiz, &c.rel, &hacia) {
                            Ok(()) => archivos += 1,
                            Err(x) => {
                                let _ = std::fs::remove_file(&c.temporal);
                                self.fallo(&e.original, en_palabras(&x));
                            }
                        },
                        Err(m) => self.fallo(&e.original, m),
                    }
                }
                Paso::Sustituir { .. } | Paso::Renombrar { .. } => {}
            }
        }
        Ok((archivos, carpetas))
    }

    /// Una carpeta de un momento pasado (HU-1.35), con lo que se conserva de ella: como
    /// [`Tanda::carpeta_nueva`], se monta en una temporal y se coloca de una vez.
    pub(super) fn carpeta_del_pasado(
        &mut self,
        destino: &str,
        piezas: &[Pieza],
    ) -> Result<(), Parar> {
        let temporal = self.temporal(partir(destino).0);
        if let Err(x) = disco::crear_carpeta(self.raiz, &temporal) {
            self.fallo(destino, en_palabras(&x));
            return Ok(());
        }
        let abs = nombres::ruta_en_disco(self.raiz, &temporal);
        let quitar = || {
            let _ = std::fs::remove_dir_all(&abs);
        };
        let mut lectura = match Almacen::para_leer(self.cola.carpeta_interna()) {
            Ok(l) => l,
            Err(e) => {
                quitar();
                return Err(Parar::Error(e.to_string()));
            }
        };
        let (mut archivos, mut carpetas) = (0, 1);
        for p in piezas {
            if self.parar() {
                quitar();
                return Err(Parar::Cancelado);
            }
            let rel = unir(&temporal, &p.rel);
            let Some(de) = &p.contenido else {
                match disco::crear_carpeta(self.raiz, &rel) {
                    Ok(()) => carpetas += 1,
                    Err(x) => self.fallo(&p.rel, en_palabras(&x)),
                }
                continue;
            };
            let est = self.a.anadir();
            if let Ok(mut n) = est.nombre.lock() {
                *n = partir(&p.rel).1.to_string();
            }
            let en = nombres::ruta_en_disco(self.raiz, &rel);
            let r = de.escribir(&mut lectura, self.raiz, &en, &mut |n| {
                est.hechos.fetch_add(n, Ordering::SeqCst);
                !self.parar()
            });
            est.hechos_archivos.fetch_add(1, Ordering::SeqCst);
            match r {
                Ok(n) => {
                    archivos += 1;
                    self.res.bytes += n;
                }
                Err(_) if self.parar() => {
                    quitar();
                    return Err(Parar::Cancelado);
                }
                Err(m) => {
                    let _ = std::fs::remove_file(&en);
                    self.fallo(&p.rel, m);
                }
            }
        }
        atmosphere_core::fallos::punto("pasado-montada");
        match self.colocar(&temporal, destino) {
            Ok(ruta) => {
                self.res.anadidos += archivos;
                self.res.carpetas += carpetas;
                self.por_anotar.push(ruta);
                self.anotar();
            }
            Err(m) => {
                quitar();
                self.fallo(destino, m);
            }
        }
        Ok(())
    }

    /// Anota en la lista lo ya colocado (una revisión por grupo).
    fn anotar(&mut self) {
        self.desde = Instant::now();
        let rutas = std::mem::take(&mut self.por_anotar);
        if rutas.is_empty() {
            return;
        }
        let cambios: Vec<CambioDisco> = rutas
            .iter()
            .filter_map(|r| {
                let d = en_disco(self.raiz, r)?;
                Some(CambioDisco::Nuevos(leer_nuevo(
                    self.raiz,
                    &self.reglas,
                    r,
                    &d,
                )))
            })
            .collect();
        if let Err(e) = self.cola.aplicar_local(cambios) {
            // Están en el disco: la vigilancia los verá. Se dice por si pasa algo más.
            self.a.vigilancia().apuntar_error(e);
        }
        if let Ok(l) = Lector::abrir(self.cola.carpeta_interna()) {
            let seq = pasado::ultimo(l.conexion()).unwrap_or(i64::MAX);
            for r in &rutas {
                if let Ok(Some(id)) = l.id_de_ruta(r) {
                    self.res.id.get_or_insert_with(|| hex(&id));
                    self.efectos.push(Efecto::Nuevo { id, seq });
                }
            }
        }
        // La ventana ve que hay algo nuevo.
        self.a.vigilancia().grupos.fetch_add(1, Ordering::SeqCst);
    }

    /// Sustituir un texto o documento: la versión siguiente del que hay (`D-87`).
    fn version_nueva(&mut self, e: &Elemento, file_id: &[u8; 16], destino: &str) -> Hecho<()> {
        let mut en_uso = false;
        for vuelta in 0..4u32 {
            if vuelta > 0 {
                // Otra vez desde el principio: lo copiado no cuenta dos veces.
                let est = self.a.anadir();
                est.hechos.fetch_sub(e.tamano, Ordering::SeqCst);
                est.hechos_archivos.fetch_sub(1, Ordering::SeqCst);
                self.res.bytes = self.res.bytes.saturating_sub(e.tamano);
            }
            let c = match self.copiar(e, partir(destino).0)? {
                Ok(c) => c,
                Err(m) => return Ok(Err(m)),
            };
            let quitar = || {
                let _ = std::fs::remove_file(&c.temporal);
            };
            let hecho = (|| -> Result<_, String> {
                let l = Lector::abrir(self.cola.carpeta_interna()).map_err(texto)?;
                let (param, umbral) = indexar::parametros(l.conexion()).map_err(texto)?;
                let mut compresor = atmosphere_core::almacen::compresor(&param).map_err(texto)?;
                Ok(indexar::procesar(
                    &Pendiente {
                        file_id: *file_id,
                        version_id: 0,
                        ruta: c.temporal.clone(),
                        nombre: partir(destino).1.to_string(),
                        tamano: e.tamano,
                        sin_historial: reglas::politica(&self.reglas, destino, false).0
                            == Politica::SinHistorial,
                    },
                    &param,
                    umbral,
                    &mut compresor,
                ))
            })();
            let hecho = match hecho {
                Ok(h) => h,
                Err(m) => {
                    quitar();
                    return Ok(Err(m));
                }
            };
            let fs_id = en_disco(self.raiz, &c.rel).and_then(|d| d.fs_id);
            match self
                .cola
                .sustituir_version(*file_id, self.raiz, &c.temporal, hecho, fs_id)
            {
                Ok(Sustituido::Hecho) => {
                    self.a.vigilancia().grupos.fetch_add(1, Ordering::SeqCst);
                    if self.res.id.is_none() {
                        self.res.id = Some(hex(file_id));
                    }
                    self.apuntar_version(file_id);
                    return Ok(Ok(()));
                }
                Ok(Sustituido::EnUso) => {
                    // Puede ser el antivirus, que lo mira un momento: se vuelve a intentar.
                    en_uso = true;
                    std::thread::sleep(Duration::from_millis(500));
                }
                Ok(Sustituido::CambioEnDisco) => {
                    en_uso = false;
                    // Primero, el cambio que aún no se había guardado, como versión (DUD-38).
                    let obs = [Observado {
                        disco: en_disco(self.raiz, destino),
                        ruta: destino.to_string(),
                    }];
                    if let Err(m) =
                        reconciliar::aplicar(self.cola, self.raiz, &obs, &mut |_, _| Vec::new())
                    {
                        return Ok(Err(m));
                    }
                }
                Err(m) => return Ok(Err(m)),
            }
        }
        if en_uso {
            return Ok(Err(
                "otro programa tiene abierto el que hay; ciérralo y vuelve a añadirlo".into(),
            ));
        }
        Ok(Err(
            "el que hay no deja de cambiar en el disco, o aún se está preparando su historial"
                .into(),
        ))
    }

    /// Para «Deshacer»: la versión que se acaba de poner y la que había.
    fn apuntar_version(&mut self, file_id: &[u8; 16]) {
        let mut n: Vec<i64> = Lector::abrir(self.cola.carpeta_interna())
            .and_then(|l| l.versiones(file_id))
            .unwrap_or_default()
            .iter()
            .map(|v| v.numero)
            .collect();
        n.sort_unstable();
        if let [.., antes, puesta] = n[..] {
            self.efectos.push(Efecto::Version {
                id: *file_id,
                antes,
                puesta,
            });
        }
    }

    /// Sustituir un multimedia: el que hay, a la papelera; el nuevo, en su sitio (ARQ 6.9).
    fn a_la_papelera(&mut self, e: &Elemento, file_id: &[u8; 16], destino: &str) -> Hecho<()> {
        let c = match self.copiar(e, partir(destino).0)? {
            Ok(c) => c,
            Err(m) => return Ok(Err(m)),
        };
        let r = (|| -> Resultado<()> {
            let datos = DatosAnadir {
                version: false,
                rel: destino.to_string(),
                ruta: nombres::ruta_en_disco(self.raiz, destino),
                temporal: c.temporal.clone(),
                apartado: PathBuf::new(),
                huella: c.huella,
            };
            let intento =
                self.cola
                    .apuntar_intencion(INTENCION_ANADIR, Some(*file_id), datos.codificar())?;
            atmosphere_core::fallos::punto("anadir-apuntado");
            let l = Lector::abrir(self.cola.carpeta_interna()).map_err(texto)?;
            let (enviados, error) = super::papelera::enviar(l, self.cola, self.raiz, &[*file_id])?;
            if enviados.is_empty() {
                self.cola.quitar_intencion(intento)?;
                return Err(error.unwrap_or_else(|| "el que hay ya no está".into()));
            }
            self.efectos.push(Efecto::Enviado { id: *file_id });
            // HU-1.30: el de antes en la papelera, el nuevo sin colocar.
            atmosphere_core::fallos::punto("anadir-hueco");
            let ruta = match self.colocar(&c.rel, destino) {
                Ok(r) => r,
                Err(m) => {
                    self.cola.quitar_intencion(intento)?;
                    return Err(format!(
                        "{m} El que había está en la papelera y se puede restaurar."
                    ));
                }
            };
            atmosphere_core::fallos::punto("anadir-sustituido");
            self.por_anotar.push(ruta);
            self.anotar();
            self.cola.quitar_intencion(intento)
        })();
        if r.is_err() {
            let _ = std::fs::remove_file(&c.temporal);
        }
        Ok(r)
    }

    /// A-05 «Renombrar la existente»: cambia de nombre sin moverse; no se copia nada.
    fn renombrar(&mut self, elemento: usize, file_id: &[u8; 16], nombre: &str) {
        self.anotar();
        let r = (|| -> Resultado<Efecto> {
            let l = Lector::abrir(self.cola.carpeta_interna()).map_err(texto)?;
            let c = l
                .camino(file_id)
                .map_err(texto)?
                .filter(|c| c.len() > 1)
                .ok_or("el que ya estaba ha desaparecido")?;
            let padre = c[c.len() - 2].0;
            let antes = c[c.len() - 1].1.clone();
            super::organizar::mover(
                l,
                self.cola,
                self.raiz,
                &[(*file_id, padre, nombre.to_string())],
            )
            .map(|_| Efecto::Movido {
                id: *file_id,
                antes: (padre, antes),
                ahora: (padre, nombre.to_string()),
            })
        })();
        match r {
            Ok(e) => {
                self.efectos.push(e);
                self.res.renombrados += 1;
                if self.res.id.is_none() {
                    self.res.id = Some(hex(file_id));
                }
                self.a.vigilancia().grupos.fetch_add(1, Ordering::SeqCst);
            }
            Err(m) => {
                let o = self.r.elementos[elemento].original.clone();
                self.fallo(&o, m);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_reserva_no_se_toca() {
        const GB: u64 = 1024 * 1024 * 1024;
        assert!(cabe(15 * GB, 100 * GB, 5 * GB));
        assert!(!cabe(15 * GB, 100 * GB, 5 * GB + 1));
        // El 5 % de 1000 GB son 50 GB.
        assert!(!cabe(51 * GB, 1000 * GB, 2 * GB));
        assert!(!cabe(5 * GB, 100 * GB, 1));
        assert!(cabe(5 * GB, 100 * GB, 0));
    }

    #[test]
    fn base64_como_el_rfc_4648() {
        for (a, b) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(a.as_bytes()), b);
        }
        assert_eq!(base64(&[0xFB, 0xFF, 0xFE]), "+//+");
    }

    #[test]
    fn solo_imagenes_de_verdad() {
        assert_eq!(tipo_de_imagen(b"\x89PNG\r\n\x1a\nxx"), Some("image/png"));
        assert_eq!(
            tipo_de_imagen(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some("image/jpeg")
        );
        assert_eq!(tipo_de_imagen(b"<svg xmlns="), None);
        assert_eq!(tipo_de_imagen(b"<html>"), None);
        assert_eq!(tipo_de_imagen(b""), None);
    }

    #[test]
    fn el_aviso_cuenta_lo_que_paso() {
        let mut r = ResultadoAnadir {
            anadidos: 3,
            sustituidos: 1,
            ..ResultadoAnadir::default()
        };
        assert_eq!(
            aviso(&r, 2),
            "3 archivos añadidos, 1 sustituido, 2 ya estaban"
        );
        r.cancelado = true;
        assert!(aviso(&r, 0).starts_with("Cancelado. 3 archivos"));
        assert_eq!(
            aviso(&ResultadoAnadir::default(), 0),
            "No se ha añadido nada"
        );
    }
}
