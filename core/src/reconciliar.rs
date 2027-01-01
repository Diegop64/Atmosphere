//! Convertir lo que cambia en el disco en versiones (ARQ 6.5; set E de la fase 1, HU-1.12,
//! HU-1.13, `D-78`).
//!
//! Quien vigila la carpeta (la app, con `platform::vigilancia`) junta rutas relativas, espera
//! a que cada una lleve 2 s sin cambiar y las manda aquí en grupos de hasta 500. Para cada
//! ruta:
//!
//! 1. [`decidir`] la compara con la lista (`entries` y `disk_state`): si no cambió tamaño,
//!    fecha ni identificador, no hay nada que hacer; si la ruta es nueva, se da de alta (la
//!    carpeta más alta que falte, con lo que tenga dentro); si ya no está, **va a la
//!    papelera** (set K, HU-1.27: lo más alto que falte; lo de dentro de una carpeta borrada
//!    va con ella).
//! 2. Lo que cambió se lee una vez con [`crate::indexar::procesar`] (huella y, si es texto,
//!    sus bloques). [`leido`] decide: **con la misma huella no hay versión nueva**
//!    (HU-1.13), solo se anota el tamaño y la fecha; con otra, una versión de origen `disco`.
//! 3. Todo va al escritor único ([`crate::cola::Cola::aplicar_disco`]): una revisión por
//!    grupo, en una transacción (ARQ 6.4.1). Con más de [`POR_CONFIRMAR`] versiones o borrados,
//!    son varias.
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
    /// Ya no está en el disco: se borró fuera de Atmosphere y va a la papelera (HU-1.27).
    Ausente {
        /// Archivo o carpeta.
        file_id: [u8; 16],
        /// Su ruta (con los nombres de la lista).
        ruta: String,
        /// En su sitio hay otra cosa (un archivo donde había una carpeta, o al revés), que
        /// hay que dar de alta después.
        sustituido: bool,
    },
    /// Cambió solo en mayúsculas o en la forma de los acentos (`informe.txt` →
    /// `Informe.txt`): un renombrado (HU-1.22).
    Mover {
        /// Archivo o carpeta.
        file_id: [u8; 16],
        /// Ruta de antes.
        desde: String,
        /// Ruta nueva.
        hacia: String,
        /// Cómo está en el disco.
        disco: EnDisco,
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
    /// Un archivo o una carpeta (con lo que tenga dentro) borrado fuera de Atmosphere: va a
    /// la papelera (HU-1.27, `D-85`).
    Borrado {
        /// Archivo o carpeta.
        file_id: [u8; 16],
        /// Su ruta (para el registro).
        ruta: String,
    },
    /// Un archivo o una carpeta (con lo que tenga dentro) que se renombró o movió dentro de
    /// la carpeta compartida (HU-1.22): mismo `file_id`, mismo historial. Si estaba en la
    /// papelera (se borró y aparece en otro sitio con su identificador), sale de ella.
    Mover {
        /// Archivo o carpeta.
        file_id: [u8; 16],
        /// Ruta relativa de antes (para el registro).
        desde: String,
        /// Ruta relativa nueva.
        hacia: String,
        /// Identificador en el disco.
        fs_id: Option<u64>,
    },
}

fn id16(v: Vec<u8>) -> rusqlite::Result<[u8; 16]> {
    v.try_into().map_err(|_| {
        rusqlite::Error::InvalidColumnType(0, "id".into(), rusqlite::types::Type::Blob)
    })
}

/// Rutas que nunca se miran: las exclusiones fijas, los temporales de la propia app (también
/// el de restaurar de la papelera, set K, y el apartado de una restauración, set L) y su
/// carpeta interna.
pub fn ignorada_siempre(ruta: &str) -> bool {
    ruta.split('/').any(|c| {
        nombres::excluido_fijo(c)
            || c.starts_with(".atm-despertar-")
            || c.starts_with(crate::papelera::PREFIJO_TEMPORAL)
            || c.contains(".atm-sust-")
            || c.contains(".atm-apartado-")
            || c.eq_ignore_ascii_case(".atmosphere")
    })
}

#[derive(Debug, Clone)]
struct Fila {
    file_id: [u8; 16],
    carpeta: bool,
    excluida: bool,
    /// El nombre en la lista (puede diferir del del disco en mayúsculas o en la forma de
    /// los acentos: se busca por la clave).
    nombre: String,
    /// Su ruta con los nombres tal como están en la lista (puede diferir de la buscada).
    ruta: String,
    /// Marcada como choque: hay otra con la misma clave (`D-84`).
    choque: bool,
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
                nombre: String::new(),
                ruta: String::new(),
                choque: false,
            }));
        }
        if let Some(f) = self.cache.get(ruta) {
            return Ok(f.clone());
        }
        let (padre, nombre) = ruta.rsplit_once('/').unwrap_or(("", ruta));
        let r = match self.buscar(padre)? {
            Some(p) if p.carpeta => {
                let base = p.ruta.clone();
                self.conn
                    .query_row(
                        // Con la misma clave puede haber, además de la compartible, otras
                        // marcadas como choque (`D-84`): primero la del nombre exacto.
                        "SELECT file_id, kind = 'carpeta', excluded, name,
                             name_problem IS ?4 FROM entries
                      WHERE parent_id = ?1 AND name_key = ?2 AND deleted = 0
                      ORDER BY name = ?3 DESC, shareable DESC LIMIT 1",
                        params![
                            &p.file_id[..],
                            nombres::clave(nombre),
                            nombre,
                            nombres::CHOQUE
                        ],
                        |f| {
                            let n: String = f.get(3)?;
                            Ok(Fila {
                                file_id: id16(f.get(0)?)?,
                                carpeta: f.get(1)?,
                                excluida: f.get(2)?,
                                ruta: if base.is_empty() {
                                    n.clone()
                                } else {
                                    format!("{base}/{n}")
                                },
                                nombre: n,
                                choque: f.get(4)?,
                            })
                        },
                    )
                    .optional()?
            }
            _ => None,
        };
        self.cache.insert(ruta.to_string(), r.clone());
        Ok(r)
    }
}

/// Si `ruta` (relativa) existe en el disco con ese nombre exacto: se mira la lista de su
/// carpeta, porque en Windows y macOS abrir `Informe.txt` encuentra también `informe.txt`.
fn existe_tal_cual(raiz: &Path, ruta: &str) -> bool {
    let (padre, nombre) = ruta.rsplit_once('/').unwrap_or(("", ruta));
    std::fs::read_dir(nombres::ruta_en_disco(raiz, padre))
        .is_ok_and(|mut it| it.any(|e| e.is_ok_and(|e| e.file_name().to_str() == Some(nombre))))
}

/// Como [`existe_tal_cual`], con todas las carpetas del camino.
fn camino_tal_cual(raiz: &Path, ruta: &str) -> bool {
    ruta.match_indices('/')
        .map(|(i, _)| &ruta[..i])
        .chain([ruta])
        .all(|r| existe_tal_cual(raiz, r))
}

/// Dos avisos del mismo grupo con nombres que Windows y macOS no distinguen (`nota.txt` y
/// `NOTA.txt`): abrir cualquiera de los dos encuentra el mismo archivo. El que no se llama así
/// en el disco es un nombre de antes, y ahí no hay nada. Si ya está en la lista con ese
/// nombre, se deja: lo decide [`decidir_uno`].
fn quitar_nombres_de_antes(
    raiz: &Path,
    b: &mut Buscador<'_>,
    observados: &[Observado],
) -> rusqlite::Result<Vec<Observado>> {
    let mut v = observados.to_vec();
    let mut iguales: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, o) in v.iter().enumerate().filter(|(_, o)| o.disco.is_some()) {
        let clave = nombres::clave(o.ruta.trim_matches('/'));
        iguales.entry(clave).or_default().push(i);
    }
    for g in iguales.into_values().filter(|g| g.len() > 1) {
        if g.iter().all(|i| v[*i].ruta == v[g[0]].ruta) {
            continue;
        }
        for i in g {
            let ruta = v[i].ruta.trim_matches('/').to_string();
            let en_la_lista = b.buscar(&ruta)?.is_some_and(|f| f.ruta == ruta);
            if !en_la_lista && !camino_tal_cual(raiz, &ruta) {
                v[i].disco = None;
            }
        }
    }
    Ok(v)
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
    let observados = quitar_nombres_de_antes(raiz, &mut b, observados)?;
    let mut v = Vec::with_capacity(observados.len());
    let mut nuevos_vistos: Vec<String> = Vec::new();
    for o in &observados {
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
                // Lo que falta es otro nombre con la misma clave (`STRASSE.txt` que se fue,
                // junto a un `Straße.txt` que sigue): ese no se toca.
                if f.ruta != ruta && existe_tal_cual(raiz, &f.ruta) {
                    return Ok(Decision::Nada);
                }
                // Si tampoco está su carpeta, se borró con ella: va a la papelera dentro de
                // la carpeta (la más alta que falte, que tendrá su propio aviso o saldrá en la
                // lectura completa).
                if let Some((padre, _)) = f.ruta.rsplit_once('/') {
                    if !nombres::ruta_en_disco(raiz, padre).is_dir() {
                        return Ok(Decision::Nada);
                    }
                }
                return Ok(Decision::Ausente {
                    file_id: f.file_id,
                    ruta: f.ruta.clone(),
                    sustituido: false,
                });
            };
            let nombre_disco = ruta.rsplit('/').next().unwrap_or(ruta);
            if f.nombre != nombre_disco && d.carpeta == f.carpeta {
                // Misma clave, otro nombre. Si el de la lista sigue en el disco tal cual, son
                // dos (en una carpeta que distingue mayúsculas): el nuevo entra marcado. Si no,
                // es el mismo, renombrado.
                let ruta_padre = ruta.rsplit_once('/').map_or("", |(p, _)| p);
                let desde = if ruta_padre.is_empty() {
                    f.nombre.clone()
                } else {
                    format!("{ruta_padre}/{}", f.nombre)
                };
                return Ok(if existe_tal_cual(raiz, &desde) {
                    // Un aviso que llega tarde con el nombre de antes: Windows y macOS dicen
                    // que existe, pero es el que ya está en la lista. No es nada nuevo.
                    if nuevos_vistos.iter().any(|n| n == ruta) || !existe_tal_cual(raiz, ruta) {
                        Decision::Nada
                    } else {
                        nuevos_vistos.push(ruta.to_string());
                        Decision::Nuevo {
                            ruta: ruta.to_string(),
                            disco: d,
                        }
                    }
                } else {
                    Decision::Mover {
                        file_id: f.file_id,
                        desde,
                        hacia: ruta.to_string(),
                        disco: d,
                    }
                });
            }
            // Lo que dejaba apuntado el fallo de arriba en versiones anteriores: una entrada de
            // más, con el nombre de antes, para el mismo archivo. Se quita de la lista.
            if f.choque && !existe_tal_cual(raiz, ruta) {
                return Ok(Decision::Ausente {
                    file_id: f.file_id,
                    ruta: f.ruta.clone(),
                    sustituido: false,
                });
            }
            if d.carpeta != f.carpeta {
                // Un archivo donde había una carpeta (o al revés): lo que había va a la
                // papelera y lo nuevo entra después.
                return Ok(Decision::Ausente {
                    file_id: f.file_id,
                    ruta: f.ruta.clone(),
                    sustituido: true,
                });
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
            if igual && status == "ausente" {
                // Vuelve tal como estaba (dentro de una carpeta movida, por ejemplo).
                return Ok(Decision::Estado {
                    file_id: f.file_id,
                    disco: d,
                    status: "ok",
                });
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
            let camino = nombres::ruta_en_disco(raiz, ruta);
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
    // Por la ruta tal cual: un renombrado que solo cambia mayúsculas (`informe.txt` →
    // `Informe.txt`) también hay que revisarlo (HU-1.22).
    let mut lista: HashMap<String, &E> = HashMap::with_capacity(filas.len());
    for (id, e) in &filas {
        if let Some(r) = ruta_de(*id) {
            lista.insert(r, e);
        }
    }
    let mut vistas: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut revisar = Vec::new();
    for el in elementos {
        vistas.insert(el.ruta.as_str());
        match lista.get(&el.ruta) {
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
    for (ruta, e) in &lista {
        if !vistas.contains(ruta.as_str()) && !e.excluida {
            // No está en el disco (o está dentro de algo que ahora no se lee): se revisa, y
            // si se borró va a la papelera. También lo que quedó «No está en el disco» antes
            // del set K.
            revisar.push(ruta.clone());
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
/// **Renombrar y mover** (HU-1.22, ARQ 6.5): lo que aparece con el identificador del sistema
/// de archivos (`fs_id`) de una entrada de la lista que ya no está donde estaba es esa misma
/// entrada, movida o renombrada: conserva su historial y, si es una carpeta, lo de dentro va
/// con ella (un solo cambio). Da igual que la desaparición llegara en este grupo o en uno
/// anterior (ya «No está en el disco»). Lo movido se vuelve a mirar en su sitio nuevo, por si
/// además cambió.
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
    aplicar_vuelta(cola, raiz, observados, nuevos, 0)
}

fn en_disco_de(e: &ElementoDisco) -> EnDisco {
    EnDisco {
        carpeta: e.carpeta,
        tamano: e.tamano,
        mtime_ns: e.mtime_ns,
        fs_id: e.fs_id,
    }
}

/// Ruta relativa de una entrada de la lista (`None` si no cuelga de la raíz).
fn ruta_de(conn: &Connection, raiz: &[u8; 16], id: &[u8; 16]) -> rusqlite::Result<Option<String>> {
    let mut partes = Vec::new();
    let mut actual = *id;
    for _ in 0..4096 {
        if actual == *raiz {
            partes.reverse();
            return Ok(Some(partes.join("/")));
        }
        let fila: Option<(Option<Vec<u8>>, String)> = conn
            .query_row(
                "SELECT parent_id, name FROM entries WHERE file_id = ?1 AND deleted = 0",
                params![&actual[..]],
                |f| Ok((f.get(0)?, f.get(1)?)),
            )
            .optional()?;
        let Some((Some(padre), nombre)) = fila else {
            return Ok(None);
        };
        partes.push(nombre);
        actual = id16(padre)?;
    }
    Ok(None)
}

/// La entrada de la lista que es `e`, si `e` es algo que se movió o renombró: el mismo
/// `fs_id`, la misma clase (archivo o carpeta) y ya no está donde estaba. Devuelve su
/// `file_id` y su ruta de antes.
///
/// También lo que está en la papelera (set K, `D-85`): algo borrado fuera de Atmosphere que
/// aparece en otro sitio (o en el mismo: se sacó de la papelera del sistema) con su
/// identificador. Como el sistema puede reutilizar un identificador, un archivo tiene que
/// tener además el mismo tamaño y la misma fecha que cuando se borró.
fn movido_de(
    conn: &Connection,
    raiz_disco: &Path,
    raiz: &[u8; 16],
    e: &ElementoDisco,
    ya: &std::collections::HashSet<[u8; 16]>,
) -> rusqlite::Result<Option<([u8; 16], String)>> {
    let Some(fs) = e.fs_id else {
        return Ok(None);
    };
    if e.excluida {
        return Ok(None);
    }
    let mut st = conn.prepare_cached(
        "SELECT d.file_id, d.size, d.mtime_ns FROM disk_state d
           JOIN entries x ON x.file_id = d.file_id
          WHERE d.fs_id = ?1 AND x.excluded = 0
            AND x.parent_id IS NOT NULL AND (x.kind = 'carpeta') = ?2",
    )?;
    let ids = st
        .query_map(params![fs.to_be_bytes().to_vec(), e.carpeta], |f| {
            Ok((id16(f.get(0)?)?, f.get::<_, i64>(1)?, f.get::<_, i64>(2)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for (id, tam, mtime) in ids {
        if ya.contains(&id) {
            continue;
        }
        if crate::papelera::viva(conn, &id)? {
            let Some(antes) = ruta_de(conn, raiz, &id)? else {
                continue;
            };
            if antes == e.ruta || e.ruta.starts_with(&format!("{antes}/")) {
                continue;
            }
            // Si sigue donde estaba, son dos nombres del mismo archivo (un enlace duro) o el
            // sistema reutilizó el identificador: no es un movimiento.
            if existe_tal_cual(raiz_disco, &antes) {
                continue;
            }
            return Ok(Some((id, antes)));
        }
        // En la papelera.
        if !e.carpeta && (u64::try_from(tam).ok() != Some(e.tamano) || mtime != e.mtime_ns) {
            continue;
        }
        let Some(antes) = crate::papelera::ruta_completa(conn, &id)? else {
            continue;
        };
        if antes != e.ruta
            && (e.ruta.starts_with(&format!("{antes}/")) || existe_tal_cual(raiz_disco, &antes))
        {
            continue;
        }
        return Ok(Some((id, antes)));
    }
    Ok(None)
}

fn dentro(ruta: &str, carpeta: &str) -> bool {
    ruta.len() > carpeta.len()
        && ruta.starts_with(carpeta)
        && ruta.as_bytes()[carpeta.len()] == b'/'
}

#[allow(clippy::too_many_lines)]
fn aplicar_vuelta(
    cola: &crate::cola::Cola,
    raiz: &Path,
    observados: &[Observado],
    nuevos: &mut dyn FnMut(&str, &EnDisco) -> Vec<ElementoDisco>,
    vuelta: u8,
) -> Result<Grupo, String> {
    let lector =
        crate::espacio::Lector::abrir(cola.carpeta_interna()).map_err(|e| e.to_string())?;
    let conn = lector.conexion();
    let mut g = Grupo::default();
    // Lo que la app está moviendo ahora mismo se mira después, ya en la lista.
    let observados: Vec<Observado> = observados
        .iter()
        .filter(|o| {
            let ahora = cola.se_esta_organizando(o.ruta.trim_matches('/'));
            if ahora {
                g.reintentar.push(o.ruta.clone());
            }
            !ahora
        })
        .cloned()
        .collect();
    let decisiones = decidir(conn, raiz, &observados).map_err(|e| e.to_string())?;
    let (param, umbral) = crate::indexar::parametros(conn).map_err(|e| e.to_string())?;
    let raiz_id: [u8; 16] = conn
        .query_row("SELECT root_file_id FROM space", [], |f| id16(f.get(0)?))
        .map_err(|e| e.to_string())?;
    // Sin espacio por encima de la reserva (HU-1.40, ARQ 6.1): los textos no se copian; los
    // documentos siguen con su enlace, que no ocupa.
    let sin_espacio = cola.sin_espacio();
    let whole = cola.carpeta_interna().join("whole");
    let mut compresor = None;
    let mut cambios = Vec::new();
    let mut ruta_de_estado: HashMap<[u8; 16], String> = HashMap::new();
    // Lo movido en este grupo y lo que hay que volver a mirar en su sitio nuevo.
    let mut movidos: std::collections::HashSet<[u8; 16]> = std::collections::HashSet::new();
    let mut carpetas_movidas: Vec<[u8; 16]> = Vec::new();
    let mut otra_vuelta: Vec<Observado> = Vec::new();
    let mut sustituidos: std::collections::HashSet<[u8; 16]> = std::collections::HashSet::new();
    for (d, o) in decisiones.into_iter().zip(&observados) {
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
            Decision::Ausente {
                file_id,
                ruta,
                sustituido,
            } => {
                if sustituido {
                    otra_vuelta.push(o.clone());
                    sustituidos.insert(file_id);
                }
                cambios.push(CambioDisco::Borrado { file_id, ruta });
            }
            Decision::Mover {
                file_id,
                desde,
                hacia,
                disco,
            } => {
                if !movidos.insert(file_id) {
                    continue;
                }
                otra_vuelta.push(Observado {
                    ruta: hacia.clone(),
                    disco: Some(disco),
                });
                if disco.carpeta {
                    carpetas_movidas.push(file_id);
                    otra_vuelta.extend(nuevos(&hacia, &disco).iter().skip(1).map(|e| Observado {
                        ruta: e.ruta.clone(),
                        disco: Some(en_disco_de(e)),
                    }));
                }
                cambios.push(CambioDisco::Mover {
                    file_id,
                    desde,
                    hacia,
                    fs_id: disco.fs_id,
                });
            }
            Decision::Nuevo { ruta, disco } => {
                let mut v = nuevos(&ruta, &disco);
                // Cada carpeta antes que lo suyo (ya viene así del recorrido).
                v.sort_by_key(|e| e.ruta.matches('/').count());
                let mut resto = Vec::with_capacity(v.len());
                let mut aqui: Vec<String> = Vec::new();
                for e in v {
                    if aqui.iter().any(|m| dentro(&e.ruta, m)) {
                        // Va con la carpeta movida: se vuelve a mirar en su sitio.
                        otra_vuelta.push(Observado {
                            ruta: e.ruta.clone(),
                            disco: Some(en_disco_de(&e)),
                        });
                        continue;
                    }
                    match movido_de(conn, raiz, &raiz_id, &e, &movidos)
                        .map_err(|x| x.to_string())?
                    {
                        Some((file_id, desde)) => {
                            movidos.insert(file_id);
                            if e.carpeta {
                                carpetas_movidas.push(file_id);
                                aqui.push(e.ruta.clone());
                            }
                            otra_vuelta.push(Observado {
                                ruta: e.ruta.clone(),
                                disco: Some(en_disco_de(&e)),
                            });
                            cambios.push(CambioDisco::Mover {
                                file_id,
                                desde,
                                hacia: e.ruta.clone(),
                                fs_id: e.fs_id,
                            });
                        }
                        None => resto.push(e),
                    }
                }
                if !resto.is_empty() {
                    g.hay_nuevos = true;
                    cambios.push(CambioDisco::Nuevos(resto));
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
    if !movidos.is_empty() {
        // Lo movido (y lo de dentro de las carpetas movidas) no se marca «No está en el
        // disco» por su sitio de antes.
        let mut fuera = movidos.clone();
        let mut st = conn
            .prepare_cached("SELECT file_id FROM entries WHERE parent_id = ?1 AND deleted = 0")
            .map_err(|e| e.to_string())?;
        let mut pendientes = carpetas_movidas;
        while let Some(c) = pendientes.pop() {
            let hijos = st
                .query_map(params![&c[..]], |f| id16(f.get(0)?))
                .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
                .map_err(|e| e.to_string())?;
            for h in hijos {
                if fuera.insert(h) {
                    pendientes.push(h);
                }
            }
        }
        cambios.retain(|c| match c {
            CambioDisco::Estado {
                file_id,
                status: "ausente",
                ..
            }
            | CambioDisco::Borrado { file_id, .. } => !fuera.contains(file_id),
            _ => true,
        });
    }
    // Antes de anotar que algo se ha borrado, se vuelve a mirar, con la carpeta compartida en su
    // sitio justo antes y justo después (HU-1.41, INV-04). Se miró hace un rato, y puede que
    // entonces faltara ella: si ya ha vuelto, no se ha borrado nada.
    cambios.retain(|c| match c {
        CambioDisco::Borrado { file_id, ruta } if !sustituidos.contains(file_id) => {
            let falta = cola.raiz_presente()
                && !cola.se_esta_organizando(ruta)
                && !(nombres::ruta_en_disco(raiz, ruta)
                    .symlink_metadata()
                    .is_ok()
                    && existe_tal_cual(raiz, ruta))
                && cola.raiz_presente();
            if !falta {
                g.reintentar.push(ruta.clone());
            }
            falta
        }
        _ => true,
    });
    // Lo borrado dentro de otra carpeta borrada en este mismo grupo va con ella.
    let carpetas_borradas: Vec<String> = cambios
        .iter()
        .filter_map(|c| match c {
            CambioDisco::Borrado { ruta, .. } => Some(ruta.clone()),
            _ => None,
        })
        .collect();
    if carpetas_borradas.len() > 1 {
        cambios.retain(|c| match c {
            CambioDisco::Borrado { ruta, .. } => !carpetas_borradas.iter().any(|b| dentro(ruta, b)),
            _ => true,
        });
    }
    drop(lector);
    for parte in partir(cambios) {
        let resumen = cola.aplicar_disco(parte)?;
        g.sumar(Grupo {
            resumen,
            ..Grupo::default()
        });
    }
    for id in &g.resumen.reintentar {
        if let Some(r) = ruta_de_estado.get(id) {
            g.reintentar.push(r.clone());
        }
    }
    if !otra_vuelta.is_empty() {
        if vuelta == 0 {
            let g2 = aplicar_vuelta(cola, raiz, &otra_vuelta, nuevos, 1)?;
            g.sumar(g2);
        } else {
            g.reintentar.extend(otra_vuelta.into_iter().map(|o| o.ruta));
        }
    }
    Ok(g)
}

/// Versiones y borrados que se confirman de una vez. Cada confirmación espera a que el disco lo
/// tenga, y con el disco ocupado 500 tardaban unos 4 s en el PC: quien renombraba un archivo
/// esperaba detrás (HU-1.44, `D-94`).
const POR_CONFIRMAR: usize = 100;

/// Parte los cambios, en su orden, en grupos con [`POR_CONFIRMAR`] versiones y borrados como
/// mucho. Lo demás no espera al disco y no cuenta.
fn partir(cambios: Vec<CambioDisco>) -> Vec<Vec<CambioDisco>> {
    let mut partes = vec![Vec::new()];
    let mut van = 0;
    for c in cambios {
        if matches!(c, CambioDisco::Version { .. } | CambioDisco::Borrado { .. }) {
            if van == POR_CONFIRMAR {
                partes.push(Vec::new());
                van = 0;
            }
            van += 1;
        }
        if let Some(p) = partes.last_mut() {
            p.push(c);
        }
    }
    partes
}

impl Grupo {
    fn sumar(&mut self, o: Grupo) {
        let r = &mut self.resumen;
        let s = o.resumen;
        r.versiones += s.versiones;
        r.sin_cambios += s.sin_cambios;
        r.nuevos += s.nuevos;
        r.ausentes += s.ausentes;
        r.borrados += s.borrados;
        r.sin_recuperar.extend(s.sin_recuperar);
        r.movidos += s.movidos;
        r.no_conservadas += s.no_conservadas;
        r.purgadas += s.purgadas;
        r.bytes_en_paquetes += s.bytes_en_paquetes;
        r.sin_espacio += s.sin_espacio;
        r.reintentar.extend(s.reintentar);
        r.seq = s.seq.or(r.seq);
        r.us_transaccion = r.us_transaccion.max(s.us_transaccion);
        self.reintentar.extend(o.reintentar);
        self.en_uso.extend(o.en_uso);
        self.versionadas.extend(o.versionadas);
        self.hay_nuevos |= o.hay_nuevos;
    }
}
