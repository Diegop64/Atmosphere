//! Convertir lo que cambia en el disco en versiones (ARQ 6.5; set E de la fase 1, HU-1.12,
//! HU-1.13, `D-78`).
//!
//! Quien vigila la carpeta (la app, con `platform::vigilancia`) junta rutas relativas, espera
//! a que cada una lleve 2 s sin cambiar y las manda aquí en grupos de hasta 500. Para cada
//! ruta:
//!
//! 1. [`decidir`] la compara con la lista (`entries` y `disk_state`): si no cambió tamaño,
//!    fecha ni identificador, no hay nada que hacer; si la ruta es nueva, se da de alta (la
//!    carpeta más alta que falte, con lo que tenga dentro); si ya no está, queda «No está en
//!    el disco» (borrar y renombrar son de los sets J y K).
//! 2. Lo que cambió se lee una vez con [`crate::indexar::procesar`] (huella y, si es texto,
//!    sus bloques). [`leido`] decide: **con la misma huella no hay versión nueva**
//!    (HU-1.13), solo se anota el tamaño y la fecha; con otra, una versión de origen `disco`.
//! 3. Todo va al escritor único ([`crate::cola::Cola::aplicar_disco`]): una revisión por
//!    grupo, en una transacción (ARQ 6.4.1).
//!
//! Un guardado «seguro» (temporal, quitar el original y renombrar, como hace Word) cambia el
//! identificador del archivo, pero la ruta es la misma cuando se mira tras la ventana de
//! estabilidad: es el mismo archivo con una versión más. Un documento guardado con un enlace
//! duro en `whole\` que un programa reescribe **en el mismo archivo** se lleva consigo la
//! versión anterior (comparten contenido): esa versión pasa a «contenido no conservado»
//! (`storage = none`) en vez de fingir que sigue guardada.

use std::collections::HashMap;
use std::path::Path;

use rusqlite::{params, Connection, OptionalExtension};

use crate::cola::ElementoDisco;
use crate::indexar::{Indexado, Pendiente};
use crate::nombres;
use crate::reglas::{self, Politica, Regla};

/// Cómo está una ruta en el disco.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnDisco {
    /// Si es una carpeta.
    pub carpeta: bool,
    /// Tamaño (0 en carpetas).
    pub tamano: u64,
    /// Fecha de modificación, en nanosegundos desde 1970.
    pub mtime_ns: i64,
    /// Identificador del sistema de archivos (referencia NTFS, inodo), si se conoce.
    pub fs_id: Option<u64>,
}

/// Una ruta que avisó la vigilancia (o que encontró una lectura completa).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Observado {
    /// Ruta relativa a la carpeta compartida, con `/`.
    pub ruta: String,
    /// Cómo está ahora; `None` si no existe (o es un enlace, que no se sigue).
    pub disco: Option<EnDisco>,
}

/// La versión actual de un archivo, para comparar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Actual {
    /// Huella (`None` si aún no se ha preparado su historial).
    pub huella: Option<[u8; 32]>,
    /// `chunks`, `whole` o `none`.
    pub storage: String,
    /// Versión.
    pub version_id: i64,
}

/// Qué hacer con una ruta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Nada cambió.
    Nada,
    /// Solo el estado en disco (por ejemplo, aún sin historial preparado: lo hará la
    /// preparación; o una carpeta que vuelve a estar).
    Estado {
        /// Archivo.
        file_id: [u8; 16],
        /// Lo que se vio.
        disco: EnDisco,
        /// `ok` o `indexando`.
        status: &'static str,
    },
    /// Cambió: hay que leerlo.
    Leer {
        /// Lo que se le pasa a [`crate::indexar::procesar`].
        pendiente: Pendiente,
        /// La versión que tiene ahora.
        actual: Actual,
        /// Lo que se vio en el disco.
        disco: EnDisco,
        /// Ruta relativa (para el registro).
        ruta: String,
    },
    /// Ya no está en el disco.
    Ausente {
        /// Archivo.
        file_id: [u8; 16],
    },
    /// No está en la lista: entra con la carpeta más alta que falte.
    Nuevo {
        /// Ruta relativa de la entrada nueva más alta.
        ruta: String,
        /// Cómo está en el disco.
        disco: EnDisco,
    },
}

/// Lo que se manda al escritor por cada ruta.
// Viven poco (un grupo de hasta 500 rutas) y casi todos son `Version`: no compensa una caja.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CambioDisco {
    /// Una versión nueva de origen `disco`.
    Version {
        /// Archivo.
        file_id: [u8; 16],
        /// Ruta relativa (para el registro).
        ruta: String,
        /// Lo leído ([`Indexado::Hecho`]).
        hecho: Indexado,
        /// Identificador en el disco.
        fs_id: Option<u64>,
        /// La versión anterior compartía el archivo (enlace duro) y se ha perdido: su
        /// `version_id` y su huella.
        perdida: Option<(i64, [u8; 32])>,
        /// La versión anterior no tenía copia previa (texto por encima del umbral de archivo
        /// grande, o multimedia; ARQ 6.5, HU-1.20) y su contenido se ha perdido al cambiar el
        /// archivo. No cuenta lo que tiene la regla «sin historial».
        sin_copia: bool,
        /// Esta versión se queda sin copia porque falta espacio en el disco (HU-1.40): un
        /// texto que, con espacio, se habría guardado por bloques.
        sin_espacio: bool,
    },
    /// Solo el estado en disco.
    Estado {
        /// Archivo.
        file_id: [u8; 16],
        /// Tamaño.
        tamano: u64,
        /// Fecha.
        mtime_ns: i64,
        /// Identificador.
        fs_id: Option<u64>,
        /// `ok`, `indexando` o `ausente`.
        status: &'static str,
    },
    /// Entradas nuevas: la más alta primero y después lo que tenga dentro.
    Nuevos(Vec<ElementoDisco>),
}

fn id16(v: Vec<u8>) -> rusqlite::Result<[u8; 16]> {
    v.try_into().map_err(|_| {
        rusqlite::Error::InvalidColumnType(0, "id".into(), rusqlite::types::Type::Blob)
    })
}

/// Rutas que nunca se miran: las exclusiones fijas, los temporales de la propia app y su
/// carpeta interna.
pub fn ignorada_siempre(ruta: &str) -> bool {
    ruta.split('/').any(|c| {
        nombres::excluido_fijo(c)
            || c.starts_with(".atm-despertar-")
            || c.contains(".atm-sust-")
            || c.eq_ignore_ascii_case(".atmosphere")
    })
}

#[derive(Debug, Clone)]
struct Fila {
    file_id: [u8; 16],
    carpeta: bool,
    excluida: bool,
}

/// Busca entradas por ruta, componente a componente, con una caché para el grupo.
struct Buscador<'a> {
    conn: &'a Connection,
    raiz: [u8; 16],
    cache: HashMap<String, Option<Fila>>,
}

impl Buscador<'_> {
    fn buscar(&mut self, ruta: &str) -> rusqlite::Result<Option<Fila>> {
        if ruta.is_empty() {
            return Ok(Some(Fila {
                file_id: self.raiz,
                carpeta: true,
                excluida: false,
            }));
        }
        if let Some(f) = self.cache.get(ruta) {
            return Ok(f.clone());
        }
        let (padre, nombre) = ruta.rsplit_once('/').unwrap_or(("", ruta));
        let r = match self.buscar(padre)? {
            Some(p) if p.carpeta => self
                .conn
                .query_row(
                    "SELECT file_id, kind = 'carpeta', excluded FROM entries
                      WHERE parent_id = ?1 AND name_key = ?2 AND deleted = 0",
                    params![&p.file_id[..], nombres::clave(nombre)],
                    |f| {
                        Ok(Fila {
                            file_id: id16(f.get(0)?)?,
                            carpeta: f.get(1)?,
                            excluida: f.get(2)?,
                        })
                    },
                )
                .optional()?,
            _ => None,
        };
        self.cache.insert(ruta.to_string(), r.clone());
        Ok(r)
    }
}

/// Decide qué hacer con cada ruta observada. `raiz` es la carpeta compartida en el disco.
///
/// # Errors
///
/// Los de SQLite.
pub fn decidir(
    conn: &Connection,
    raiz: &Path,
    observados: &[Observado],
) -> rusqlite::Result<Vec<Decision>> {
    let raiz_id: [u8; 16] =
        conn.query_row("SELECT root_file_id FROM space", [], |f| id16(f.get(0)?))?;
    let reglas = crate::espacio::reglas_de(conn).unwrap_or_default();
    let mut b = Buscador {
        conn,
        raiz: raiz_id,
        cache: HashMap::new(),
    };
    let mut v = Vec::with_capacity(observados.len());
    let mut nuevos_vistos: Vec<String> = Vec::new();
    for o in observados {
        v.push(decidir_uno(
            conn,
            raiz,
            &reglas,
            &mut b,
            o,
            &mut nuevos_vistos,
        )?);
    }
    Ok(v)
}

fn excluida_por_reglas(reglas: &[Regla], ruta: &str, carpeta: bool) -> bool {
    reglas::politica(reglas, ruta, carpeta).0 == Politica::Excluir
}

fn decidir_uno(
    conn: &Connection,
    raiz: &Path,
    reglas: &[Regla],
    b: &mut Buscador<'_>,
    o: &Observado,
    nuevos_vistos: &mut Vec<String>,
) -> rusqlite::Result<Decision> {
    let ruta = o.ruta.trim_matches('/');
    if ruta.is_empty() || ignorada_siempre(ruta) {
        return Ok(Decision::Nada);
    }
    // Lo que excluye una regla (o está dentro de algo excluido) no se mira.
    if excluida_por_reglas(reglas, ruta, o.disco.is_some_and(|d| d.carpeta)) {
        return Ok(Decision::Nada);
    }
    match b.buscar(ruta)? {
        Some(f) if f.excluida => Ok(Decision::Nada),
        Some(f) => {
            let Some(d) = o.disco else {
                let estado: Option<String> = conn
                    .query_row(
                        "SELECT status FROM disk_state WHERE file_id = ?1",
                        params![&f.file_id[..]],
                        |r| r.get(0),
                    )
                    .optional()?;
                return Ok(if estado.as_deref() == Some("ausente") {
                    Decision::Nada
                } else {
                    Decision::Ausente { file_id: f.file_id }
                });
            };
            if d.carpeta != f.carpeta {
                // Un archivo donde había una carpeta (o al revés): borrar y crear son de los
                // sets J y K; de momento, lo que había queda «no está en el disco».
                return Ok(Decision::Ausente { file_id: f.file_id });
            }
            let estado: Option<(Option<Vec<u8>>, i64, i64, String)> = conn
                .query_row(
                    "SELECT fs_id, size, mtime_ns, status FROM disk_state WHERE file_id = ?1",
                    params![&f.file_id[..]],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )
                .optional()?;
            if f.carpeta {
                return Ok(match estado {
                    Some((_, _, _, s)) if s == "ausente" => Decision::Estado {
                        file_id: f.file_id,
                        disco: d,
                        status: "ok",
                    },
                    _ => Decision::Nada,
                });
            }
            let (fs_id, tam, mtime, status) =
                estado.unwrap_or((None, -1, 0, "indexando".to_string()));
            let fs_viejo = fs_id.and_then(|x| <[u8; 8]>::try_from(x).ok().map(u64::from_be_bytes));
            let mismo_id = match (fs_viejo, d.fs_id) {
                (Some(a), Some(b)) => a == b,
                _ => true,
            };
            let igual =
                u64::try_from(tam).ok() == Some(d.tamano) && mtime == d.mtime_ns && mismo_id;
            if igual && status == "ok" {
                return Ok(Decision::Nada);
            }
            if status == "indexando" {
                // Aún no tiene historial preparado: lo hará la preparación, con lo que haya.
                return Ok(Decision::Estado {
                    file_id: f.file_id,
                    disco: d,
                    status: "indexando",
                });
            }
            let (nombre, version_id, huella, storage): (String, i64, Option<Vec<u8>>, String) =
                conn.query_row(
                    "SELECT e.name, v.version_id, v.content_hash, v.storage FROM entries e
                       JOIN versions v ON v.version_id = e.current_version_id
                      WHERE e.file_id = ?1",
                    params![&f.file_id[..]],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )?;
            let mut camino = raiz.to_path_buf();
            for c in ruta.split('/') {
                camino.push(c);
            }
            Ok(Decision::Leer {
                pendiente: Pendiente {
                    file_id: f.file_id,
                    version_id,
                    ruta: camino,
                    nombre,
                    tamano: d.tamano,
                    sin_historial: reglas::politica(reglas, ruta, false).0
                        == Politica::SinHistorial,
                },
                actual: Actual {
                    huella: huella.and_then(|h| h.try_into().ok()),
                    storage,
                    version_id,
                },
                disco: d,
                ruta: ruta.to_string(),
            })
        }
        None => {
            let Some(d) = o.disco else {
                return Ok(Decision::Nada);
            };
            // La entrada nueva más alta: la primera carpeta de la ruta que no está.
            let partes: Vec<&str> = ruta.split('/').collect();
            let mut alta = ruta.to_string();
            let mut carpeta = d.carpeta;
            for i in 1..partes.len() {
                let pref = partes[..i].join("/");
                match b.buscar(&pref)? {
                    Some(f) if f.excluida || !f.carpeta => return Ok(Decision::Nada),
                    Some(_) => {}
                    None => {
                        if excluida_por_reglas(reglas, &pref, true) {
                            return Ok(Decision::Nada);
                        }
                        alta = pref;
                        carpeta = true;
                        break;
                    }
                }
            }
            if nuevos_vistos.contains(&alta) {
                return Ok(Decision::Nada);
            }
            nuevos_vistos.push(alta.clone());
            let disco = if alta == ruta {
                d
            } else {
                EnDisco {
                    carpeta,
                    tamano: 0,
                    mtime_ns: d.mtime_ns,
                    fs_id: None,
                }
            };
            Ok(Decision::Nuevo { ruta: alta, disco })
        }
    }
}

/// Con lo leído de un archivo que cambió, qué se manda al escritor. `whole` es la carpeta
/// `whole\` del almacén. `None` si hay que volver a intentarlo más tarde (cambiaba mientras
/// se leía, o lo tenía otro programa).
pub fn leido(
    file_id: [u8; 16],
    ruta: &str,
    actual: &Actual,
    disco: &EnDisco,
    indexado: Indexado,
    whole: &Path,
) -> Option<CambioDisco> {
    match indexado {
        Indexado::Hecho {
            huella,
            tamano,
            mtime_ns,
            ..
        } if actual.huella == Some(huella) => Some(CambioDisco::Estado {
            file_id,
            tamano,
            mtime_ns,
            fs_id: disco.fs_id,
            status: "ok",
        }),
        h @ Indexado::Hecho { .. } => {
            let perdida = match (&actual.storage[..], actual.huella) {
                ("whole", Some(vieja)) => {
                    let p = whole.join(crate::almacen::hex(&vieja));
                    let Indexado::Hecho {
                        tamano, mtime_ns, ..
                    } = &h
                    else {
                        unreachable!()
                    };
                    // El enlace de `whole\` y el archivo son el mismo si se escribió encima:
                    // comparten tamaño y fecha. Un guardado con archivo nuevo (Word) lo deja
                    // como estaba.
                    match std::fs::metadata(&p) {
                        Ok(m) => {
                            let mt = m
                                .modified()
                                .ok()
                                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                                .map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX));
                            (m.len() == *tamano && mt == *mtime_ns)
                                .then_some((actual.version_id, vieja))
                        }
                        Err(_) => Some((actual.version_id, vieja)),
                    }
                }
                _ => None,
            };
            Some(CambioDisco::Version {
                file_id,
                ruta: ruta.to_string(),
                hecho: h,
                fs_id: disco.fs_id,
                perdida,
                sin_copia: false,
                sin_espacio: false,
            })
        }
        Indexado::Ausente(id) => Some(CambioDisco::Estado {
            file_id: id,
            tamano: disco.tamano,
            mtime_ns: disco.mtime_ns,
            fs_id: disco.fs_id,
            status: "ausente",
        }),
        Indexado::EnUso(_) | Indexado::Cambiando(_) | Indexado::Error(..) => None,
    }
}

/// Compara una lectura completa de la carpeta (`elementos`, de `recorrer_con`, con lo
/// excluido marcado) con la lista y devuelve las rutas que hay que revisar: las que cambiaron
/// de tamaño, fecha o identificador, las que no están en la lista y las de la lista que ya no
/// están en el disco. Es lo que se hace al abrir la app y cuando la vigilancia pierde avisos.
///
/// # Errors
///
/// Los de SQLite.
pub fn comparar_con_disco(
    conn: &Connection,
    elementos: &[ElementoDisco],
) -> rusqlite::Result<Vec<String>> {
    let raiz: [u8; 16] =
        conn.query_row("SELECT root_file_id FROM space", [], |f| id16(f.get(0)?))?;
    struct E {
        padre: [u8; 16],
        nombre: String,
        carpeta: bool,
        excluida: bool,
        tam: i64,
        mtime: i64,
        fs: Option<u64>,
        status: Option<String>,
    }
    let mut st = conn.prepare(
        "SELECT e.file_id, e.parent_id, e.name, e.kind = 'carpeta', e.excluded,
                d.size, d.mtime_ns, d.fs_id, d.status
           FROM entries e LEFT JOIN disk_state d ON d.file_id = e.file_id
          WHERE e.deleted = 0 AND e.parent_id IS NOT NULL",
    )?;
    let filas = st
        .query_map([], |r| {
            let fs: Option<Vec<u8>> = r.get(7)?;
            Ok((
                id16(r.get(0)?)?,
                E {
                    padre: id16(r.get(1)?)?,
                    nombre: r.get(2)?,
                    carpeta: r.get(3)?,
                    excluida: r.get(4)?,
                    tam: r.get::<_, Option<i64>>(5)?.unwrap_or(-1),
                    mtime: r.get::<_, Option<i64>>(6)?.unwrap_or(0),
                    fs: fs.and_then(|x| <[u8; 8]>::try_from(x).ok().map(u64::from_be_bytes)),
                    status: r.get(8)?,
                },
            ))
        })?
        .collect::<rusqlite::Result<HashMap<[u8; 16], E>>>()?;
    let ruta_de = |id: [u8; 16]| -> Option<String> {
        let mut partes = Vec::new();
        let mut actual = id;
        for _ in 0..4096 {
            if actual == raiz {
                partes.reverse();
                return Some(partes.join("/"));
            }
            let e = filas.get(&actual)?;
            partes.push(e.nombre.as_str());
            actual = e.padre;
        }
        None
    };
    let mut lista: HashMap<String, &E> = HashMap::with_capacity(filas.len());
    for (id, e) in &filas {
        if let Some(r) = ruta_de(*id) {
            lista.insert(nombres::clave(&r), e);
        }
    }
    let mut vistas: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut revisar = Vec::new();
    for el in elementos {
        let clave = nombres::clave(&el.ruta);
        vistas.insert(clave.clone());
        match lista.get(&clave) {
            None => {
                if !el.excluida {
                    revisar.push(el.ruta.clone());
                }
            }
            Some(e) if e.excluida || el.excluida => {}
            Some(e) => {
                let mismo_id = match (e.fs, el.fs_id) {
                    (Some(a), Some(b)) => a == b,
                    _ => true,
                };
                let cambio = e.carpeta != el.carpeta
                    || e.status.as_deref() == Some("ausente")
                    || (!el.carpeta
                        && (e.tam != i64::try_from(el.tamano).unwrap_or(-1)
                            || e.mtime != el.mtime_ns
                            || !mismo_id));
                if cambio {
                    revisar.push(el.ruta.clone());
                }
            }
        }
    }
    for (clave, e) in &lista {
        if !vistas.contains(clave) && !e.excluida && e.status.as_deref() != Some("ausente") {
            // No está en el disco (o está dentro de algo que ahora no se lee).
            revisar.push(clave.clone());
        }
    }
    revisar.sort();
    revisar.dedup();
    Ok(revisar)
}

/// Lo que dejó [`aplicar`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Grupo {
    /// Lo que hizo el escritor.
    pub resumen: crate::cola::ResumenDisco,
    /// Rutas que hay que volver a mirar más tarde (cambiaban mientras se leían, o las tenía
    /// otro programa sin dejar leer).
    pub reintentar: Vec<String>,
    /// De las anteriores, las que tenía otro programa sin dejar leer (HU-1.25: «en uso»),
    /// con su archivo.
    pub en_uso: Vec<(String, [u8; 16])>,
    /// Rutas que tienen una versión nueva (para las ráfagas, `D-80`).
    pub versionadas: Vec<String>,
    /// Si entraron archivos nuevos (hay que preparar su historial).
    pub hay_nuevos: bool,
}

/// Decide, lee y aplica un grupo de rutas: lo que hace el reconciliador con cada grupo que
/// sale de la ventana de estabilidad. `nuevos(ruta, disco)` devuelve la entrada nueva y, si es
/// una carpeta, lo que tenga dentro (con las reglas aplicadas): lo da quien sabe leer el
/// disco (la app, con `platform::carpetas::recorrer_con`).
///
/// # Errors
///
/// Los de SQLite, el almacén o el escritor, como texto.
pub fn aplicar(
    cola: &crate::cola::Cola,
    raiz: &Path,
    observados: &[Observado],
    nuevos: &mut dyn FnMut(&str, &EnDisco) -> Vec<ElementoDisco>,
) -> Result<Grupo, String> {
    let lector =
        crate::espacio::Lector::abrir(cola.carpeta_interna()).map_err(|e| e.to_string())?;
    let decisiones = decidir(lector.conexion(), raiz, observados).map_err(|e| e.to_string())?;
    let (param, umbral) =
        crate::indexar::parametros(lector.conexion()).map_err(|e| e.to_string())?;
    drop(lector);
    // Sin espacio por encima de la reserva (HU-1.40, ARQ 6.1): los textos no se copian; los
    // documentos siguen con su enlace, que no ocupa.
    let sin_espacio = cola.sin_espacio();
    let whole = cola.carpeta_interna().join("whole");
    let mut compresor = None;
    let mut g = Grupo::default();
    let mut cambios = Vec::new();
    let mut ruta_de_estado: HashMap<[u8; 16], String> = HashMap::new();
    for (d, o) in decisiones.into_iter().zip(observados) {
        if let Decision::Estado { file_id, .. } = &d {
            ruta_de_estado.insert(*file_id, o.ruta.clone());
        }
        match d {
            Decision::Nada => {}
            Decision::Estado {
                file_id,
                disco,
                status,
            } => cambios.push(CambioDisco::Estado {
                file_id,
                tamano: disco.tamano,
                mtime_ns: disco.mtime_ns,
                fs_id: disco.fs_id,
                status,
            }),
            Decision::Ausente { file_id } => cambios.push(CambioDisco::Estado {
                file_id,
                tamano: 0,
                mtime_ns: 0,
                fs_id: None,
                status: "ausente",
            }),
            Decision::Nuevo { ruta, disco } => {
                let v = nuevos(&ruta, &disco);
                if !v.is_empty() {
                    g.hay_nuevos = true;
                    cambios.push(CambioDisco::Nuevos(v));
                }
            }
            Decision::Leer {
                pendiente,
                actual,
                disco,
                ruta,
            } => {
                let c = match compresor.as_mut() {
                    Some(c) => c,
                    None => compresor
                        .insert(crate::almacen::compresor(&param).map_err(|e| e.to_string())?),
                };
                let x = crate::indexar::procesar(
                    &pendiente,
                    &param,
                    if sin_espacio { 0 } else { umbral },
                    c,
                );
                let se_habria_copiado = matches!(
                    &x,
                    Indexado::Hecho { deteccion, tamano, .. }
                        if deteccion.categoria == crate::nombres::Categoria::Texto
                            && *tamano > 0
                            && *tamano <= umbral
                            && !pendiente.sin_historial
                );
                let ocupado = matches!(x, Indexado::EnUso(_));
                match leido(pendiente.file_id, &ruta, &actual, &disco, x, &whole) {
                    Some(mut c) => {
                        if let CambioDisco::Version {
                            sin_copia,
                            sin_espacio: falta,
                            ..
                        } = &mut c
                        {
                            *sin_copia = actual.storage == "none"
                                && actual.huella.is_some()
                                && !pendiente.sin_historial;
                            *falta = sin_espacio && se_habria_copiado;
                        }
                        if matches!(c, CambioDisco::Version { .. }) {
                            g.versionadas.push(ruta);
                        }
                        cambios.push(c);
                    }
                    None => {
                        if ocupado {
                            g.en_uso.push((ruta.clone(), pendiente.file_id));
                        }
                        g.reintentar.push(ruta);
                    }
                }
            }
        }
    }
    g.resumen = cola.aplicar_disco(cambios)?;
    for id in &g.resumen.reintentar {
        if let Some(r) = ruta_de_estado.get(id) {
            g.reintentar.push(r.clone());
        }
    }
    Ok(g)
}
