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
use atmosphere_platform::carpetas::{self, Recorrido, Volumen};
use serde::Serialize;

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
    /// `leyendo`, `listo`, `error` o `no_disponible`.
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

/// Progreso de la lectura del disco.
#[derive(Debug, Default)]
struct Progreso {
    leyendo: AtomicBool,
    leidos: AtomicU64,
    error: Mutex<Option<String>>,
    recorrido: Mutex<Option<Recorrido>>,
    duracion: Mutex<Option<Duration>>,
}

/// Una carpeta compartida abierta.
#[derive(Debug)]
pub(super) struct Abierto {
    space_id: [u8; 16],
    nombre: String,
    raiz: PathBuf,
    /// `None` si no se encuentra (disco desconectado, carpeta movida…).
    interna: Option<PathBuf>,
    /// Por qué no está disponible.
    no_disponible: Option<String>,
    progreso: Progreso,
}

/// Las carpetas compartidas de esta sesión y la carpeta elegida en V-06.
#[derive(Debug, Default)]
pub(super) struct Espacios {
    lista: Mutex<Vec<Arc<Abierto>>>,
    candidata: Mutex<Option<(PathBuf, Volumen)>>,
    hilos: Mutex<Vec<JoinHandle<()>>>,
    cerrando: Arc<AtomicBool>,
}

impl Espacios {
    /// Pide a las lecturas en curso que paren y las espera. Lo que ya se guardó queda; el
    /// alta continúa al volver a abrir.
    pub(super) fn cerrar(&self) {
        self.cerrando.store(true, Ordering::SeqCst);
        let hilos = self
            .hilos
            .lock()
            .map(|mut h| std::mem::take(&mut *h))
            .unwrap_or_default();
        for h in hilos {
            let _ = h.join();
        }
    }
}

fn mostrar(p: &Path) -> String {
    p.display().to_string()
}

fn disco(raiz: &Path) -> String {
    let s = mostrar(raiz);
    let r = s.trim_end_matches(['\\', '/']);
    if r.is_empty() {
        s
    } else {
        r.to_string()
    }
}

fn hex(id: &[u8; 16]) -> String {
    espacio::hex_id(id)
}

fn id(s: &str) -> Resultado<[u8; 16]> {
    espacio::id_de_hex(s).ok_or_else(|| format!("identificador no válido: {s}"))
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
    fn id_del_equipo(&self) -> Resultado<[u8; 32]> {
        self.con_equipo(|e| e.identidad().map_err(texto))?
            .map(|i| i.device_id)
            .ok_or_else(|| "Primero hay que crear la identidad de este equipo.".to_string())
    }

    /// Abre las carpetas compartidas registradas y continúa las altas que se cortaron. Se
    /// llama al arrancar.
    pub(super) fn abrir_espacios(&self) {
        let Ok(registrados) = self.con_equipo(|e| e.espacios().map_err(texto)) else {
            return;
        };
        let equipo = self.id_del_equipo().ok();
        for r in registrados {
            let (interna, no_disponible) = match ubicar(&r) {
                Ok(i) => (Some(i), None),
                Err(e) => (None, Some(e)),
            };
            let a = Arc::new(Abierto {
                space_id: r.space_id,
                nombre: r.nombre.clone(),
                raiz: r.raiz.clone(),
                interna,
                no_disponible,
                progreso: Progreso::default(),
            });
            let pendiente = a
                .interna
                .as_deref()
                .and_then(|i| Lector::abrir(i).ok())
                .and_then(|l| l.resumen().ok())
                .is_some_and(|res| !res.alta_terminada);
            if let Ok(mut l) = self.espacios.lista.lock() {
                l.push(a.clone());
            }
            if pendiente {
                if let Some(eq) = equipo {
                    self.lanzar_alta(&a, eq);
                }
            }
        }
    }

    /// V-06-E02: comprueba una carpeta y, si se puede compartir, la deja elegida. Lo usa el
    /// selector de Windows (comando `elegir_carpeta`) y la batería.
    pub fn comprobar_carpeta(&self, ruta: &Path) -> Resultado<Candidatura> {
        let (c, vol) = self.candidata(ruta);
        let mut ctx = Contexto {
            compartidas: self
                .con_equipo(|e| e.espacios().map_err(texto))
                .unwrap_or_default()
                .into_iter()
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
        };
        *self.espacios.candidata.lock().map_err(texto)? = match (se_puede, vol) {
            (true, Some(v)) => Some((c.ruta, v)),
            _ => None,
        };
        Ok(cand)
    }

    /// Reúne lo que hace falta para las comprobaciones, sin decidir nada.
    fn candidata(&self, ruta: &Path) -> (Candidata, Option<Volumen>) {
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
    }

    /// V-06-E14: crea la carpeta compartida sobre la carpeta elegida y empieza a leerla.
    ///
    /// Vuelve a comprobar la carpeta justo antes (puede haber cambiado desde que se eligió).
    /// Si algo falla después de crear la carpeta interna, la borra: no queda nada a medias.
    pub fn crear_carpeta_compartida(&self, nombre: &str) -> Resultado<InfoEspacio> {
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
        let creado = espacio::crear(&NuevoEspacio {
            raiz: &ruta,
            nombre: &nombre,
            raiz_volumen: &vol.raiz,
            volumen_id: &vol.id,
            raiz_fs_id: atmosphere_platform::usn::id_archivo(&ruta).ok(),
            equipo: &equipo,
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
        let a = Arc::new(Abierto {
            space_id: creado.space_id,
            nombre,
            raiz: ruta,
            interna: Some(creado.carpeta_interna),
            no_disponible: None,
            progreso: Progreso::default(),
        });
        self.espacios.lista.lock().map_err(texto)?.push(a.clone());
        self.lanzar_alta(&a, equipo);
        Ok(self.info(&a))
    }

    /// Lee el disco en un hilo y entrega los lotes a la cola de escritura en otro.
    fn lanzar_alta(&self, a: &Arc<Abierto>, equipo: [u8; 32]) {
        let Some(interna) = a.interna.clone() else {
            return;
        };
        a.progreso.leyendo.store(true, Ordering::SeqCst);
        a.progreso.leidos.store(0, Ordering::SeqCst);
        if let Ok(mut e) = a.progreso.error.lock() {
            *e = None;
        }
        let h = a.clone();
        let cerrando = self.espacios.cerrando.clone();
        let hilo = std::thread::Builder::new()
            .name("atm-alta".into())
            .spawn(move || {
                let a = h;
                let inicio = Instant::now();
                let r = leer_y_guardar(&a, &interna, equipo, &cerrando);
                if let Ok(mut d) = a.progreso.duracion.lock() {
                    *d = Some(inicio.elapsed());
                }
                match r {
                    Ok(rec) => {
                        if let Ok(mut x) = a.progreso.recorrido.lock() {
                            *x = Some(rec);
                        }
                    }
                    Err(e) => {
                        if let Ok(mut x) = a.progreso.error.lock() {
                            *x = Some(e);
                        }
                    }
                }
                a.progreso.leyendo.store(false, Ordering::SeqCst);
            });
        match hilo {
            Ok(h) => {
                if let Ok(mut l) = self.espacios.hilos.lock() {
                    l.push(h);
                }
            }
            Err(e) => {
                if let Ok(mut x) = a.progreso.error.lock() {
                    *x = Some(format!("No se ha podido empezar a leer la carpeta: {e}"));
                }
                a.progreso.leyendo.store(false, Ordering::SeqCst);
            }
        }
    }

    fn info(&self, a: &Abierto) -> InfoEspacio {
        let p = &a.progreso;
        let resumen = a
            .interna
            .as_deref()
            .and_then(|i| Lector::abrir(i).ok())
            .and_then(|l| l.resumen().ok());
        let error = p.error.lock().ok().and_then(|e| e.clone());
        let estado = if a.no_disponible.is_some() {
            "no_disponible"
        } else if p.leyendo.load(Ordering::SeqCst) {
            "leyendo"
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
            error: a.no_disponible.clone().or(error),
            duracion_ms: p
                .duracion
                .lock()
                .ok()
                .and_then(|d| d.map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))),
        }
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

    fn abierto(&self, espacio_id: &str) -> Resultado<Arc<Abierto>> {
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
        let a = self.abierto(espacio_id)?;
        let interna = a.interna.as_deref().ok_or_else(|| {
            a.no_disponible
                .clone()
                .unwrap_or_else(|| "La carpeta compartida no está disponible.".into())
        })?;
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
            )
            .map_err(texto)?;
        let camino = l
            .camino(&fid)
            .map_err(texto)?
            .ok_or_else(|| "Esa carpeta ya no existe.".to_string())?
            .into_iter()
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
                .map(|e| Fila {
                    id: hex(&e.file_id),
                    nombre: e.nombre,
                    carpeta: e.carpeta,
                    tamano: e.tamano.and_then(|t| u64::try_from(t).ok()),
                    fecha_ms: e.mtime_ns.map(|n| n.div_euclid(1_000_000)),
                    estado: estado_fila(e.carpeta, e.estado.as_deref()),
                })
                .collect(),
            total: p.total,
            desde,
        })
    }
}

/// V-01-E14 en la fase 1, set B: los archivos están «Preparando historial» (EA-02) hasta que
/// el set C calcula su contenido; las carpetas, «Al día».
fn estado_fila(carpeta: bool, estado: Option<&str>) -> &'static str {
    match (carpeta, estado) {
        (true, _) => "Al día",
        (false, Some("indexando")) => "Preparando historial",
        (false, Some("ok")) => "Al día",
        (false, _) => "Desconocido",
    }
}

/// Dónde está la carpeta interna de un espacio registrado, o por qué no se encuentra.
fn ubicar(r: &EspacioRegistrado) -> Result<PathBuf, String> {
    if !r.raiz.is_dir() {
        return Err(format!("No se encuentra la carpeta {}.", mostrar(&r.raiz)));
    }
    let vol = carpetas::volumen_de(&r.raiz)
        .map_err(|e| format!("No se puede leer el disco de {}: {e}", mostrar(&r.raiz)))?;
    if vol.id != r.volumen_id {
        return Err(format!(
            "La carpeta {} está ahora en otro disco.",
            mostrar(&r.raiz)
        ));
    }
    let interna = espacio::carpeta_interna(&vol.raiz, &r.space_id);
    espacio::archivo_existente(&interna)
        .map_err(|_| format!("Falta el historial en {}.", mostrar(&interna)))?;
    Ok(interna)
}

/// El alta: un hilo recorre el disco y la cola guarda. Devuelve el resumen del recorrido.
fn leer_y_guardar(
    a: &Arc<Abierto>,
    interna: &Path,
    equipo: [u8; 32],
    cerrando: &Arc<AtomicBool>,
) -> Result<Recorrido, String> {
    let cola = Cola::abrir(interna, equipo).map_err(texto)?;
    let (tx, rx) = mpsc::sync_channel::<Lote>(4);
    let raiz = a.raiz.clone();
    let a2 = a.clone();
    let cerrando2 = cerrando.clone();
    let lector = std::thread::Builder::new()
        .name("atm-recorrido".into())
        .spawn(move || {
            let r = carpetas::recorrer(&raiz, POR_LOTE, &mut |lote| {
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
