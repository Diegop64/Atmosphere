//! La papelera de una carpeta compartida (set K de la fase 1: HU-1.26, HU-1.27, HU-1.28;
//! ARQ 6.6, 6.10; V-04; `D-85`).
//!
//! **Qué hay en la papelera.** Borrar marca la entrada (`deleted = 1`, una lápida); si es una
//! carpeta, **solo la carpeta** (MODELO-DATOS, regla 3): lo de dentro sigue con `deleted = 0`
//! y deja de verse porque cuelga de ella. La papelera es una vista: las entradas con
//! `deleted = 1` (salvo la carpeta nueva que se deshizo, «(deshecha)» en el registro), cada
//! una con lo que tenía dentro. Lo que se ve en la carpeta compartida son las **entradas
//! vivas**: las que llegan a la raíz sin pasar por ninguna borrada (las que no están en
//! [`VIVAS`], la expresión de lo oculto).
//!
//! **Se puede recuperar** un archivo cuya versión actual tiene contenido guardado
//! (`storage` `chunks` o `whole`, con huella). Un multimedia o un texto grande borrado desde
//! la app se recupera porque antes de enviarlo a la papelera del sistema se le hace un enlace
//! duro en `whole\` ([`enlazar`]); borrado en el Explorador, ya no está (A-15).
//!
//! **Restaurar** ([`restaurar`]) devuelve el elemento a su sitio con su historial. Si su
//! carpeta ya no está, se recrean solo las carpetas necesarias para llegar a él (carpetas
//! nuevas; la borrada sigue en la papelera sin ese elemento). Si el nombre está ocupado, se
//! restaura como «nombre (restaurado).ext» (PA-05). Lo que hay que escribir se prepara
//! entero en una carpeta temporal oculta junto al destino (`.atm-restaurar-…`, que la
//! vigilancia no mira), se anota en la lista y después se coloca con un solo renombrado sin
//! sustituir. Si la app se cierra a medias, al abrir se termina o se quita el temporal
//! ([`crate::cola::Cola::abrir`]).

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::{params, Connection, OptionalExtension};

use crate::actividad::{DESHECHA, FUERA};
use crate::almacen::{self, Almacen};
use crate::cola::Cola;
use crate::nombres;
use crate::reconciliar::EnDisco;
use crate::reglas::{self, Politica};

/// Lo que está en la papelera, como expresión común de SQL: `WITH RECURSIVE ocultas(id)`, las
/// entradas borradas y todo lo que cuelga de ellas. Las **entradas vivas** (las que se ven en
/// la carpeta compartida) son las demás: en las consultas que recorren la lista entera, con
/// `e.file_id NOT IN ocultas` (se calcula una vez; cuesta lo que hay en la papelera, no lo que
/// hay en la carpeta). Las que bajan desde la raíz carpeta a carpeta ya solo ven lo vivo con
/// `deleted = 0`.
pub const VIVAS: &str = "WITH RECURSIVE ocultas(id) AS (
    SELECT file_id FROM entries WHERE deleted = 1
    UNION
    SELECT e.file_id FROM entries e JOIN ocultas ON e.parent_id = ocultas.id)";

/// Prefijo de la carpeta temporal de una restauración (la vigilancia no la mira).
pub const PREFIJO_TEMPORAL: &str = ".atm-restaurar-";

/// `intents.kind` de una restauración de la papelera.
pub const INTENCION_PAPELERA: &str = "papelera";

/// Condición SQL (sobre `v`, la versión actual) de un archivo que se puede recuperar.
pub(crate) const RECUPERABLE: &str =
    "(v.content_hash IS NOT NULL AND v.storage IN ('chunks', 'whole'))";

fn id16(v: Vec<u8>) -> rusqlite::Result<[u8; 16]> {
    v.try_into().map_err(|_| {
        rusqlite::Error::InvalidColumnType(0, "id".into(), rusqlite::types::Type::Blob)
    })
}

fn a_u64(x: i64) -> u64 {
    u64::try_from(x).unwrap_or(0)
}

/// Un elemento de la papelera (V-04-E03), o uno de dentro de una carpeta borrada (V-04-E04).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnPapelera {
    /// Archivo o carpeta.
    pub file_id: [u8; 16],
    /// Nombre.
    pub nombre: String,
    /// Si es una carpeta.
    pub carpeta: bool,
    /// Ruta de la carpeta donde estaba (relativa, con `/`; `""` = la raíz), aunque esa
    /// carpeta también esté borrada.
    pub ubicacion: String,
    /// Cuándo fue a la papelera (ms).
    pub enviado_ms: i64,
    /// Si se borró fuera de Atmosphere (en el Explorador o el Finder).
    pub fuera: bool,
    /// Bytes (de un archivo, su versión actual; de una carpeta, lo de dentro).
    pub tamano: u64,
    /// De una carpeta: archivos y carpetas que tiene dentro (lo que vuelve al restaurarla).
    pub elementos: u64,
    /// Archivos que se pueden recuperar (1 o 0 en un archivo).
    pub recuperables: u64,
    /// Archivos que no (su contenido no se conservó: A-15).
    pub no_recuperables: u64,
    /// Revisión en la que fue a la papelera.
    pub seq: i64,
}

impl EnPapelera {
    /// Si se puede restaurar (algo de lo que tiene se recupera, o es una carpeta vacía).
    pub fn restaurable(&self) -> bool {
        if self.carpeta {
            self.recuperables > 0 || self.no_recuperables == 0
        } else {
            self.recuperables > 0
        }
    }
}

/// La ruta relativa de una entrada pasando por lo borrado (`None` si no llega a la raíz).
///
/// # Errors
///
/// Los de SQLite.
pub fn ruta_completa(conn: &Connection, id: &[u8; 16]) -> rusqlite::Result<Option<String>> {
    let raiz: [u8; 16] =
        conn.query_row("SELECT root_file_id FROM space", [], |f| id16(f.get(0)?))?;
    let mut st = conn.prepare_cached("SELECT parent_id, name FROM entries WHERE file_id = ?1")?;
    let mut partes = Vec::new();
    let mut actual = *id;
    for _ in 0..4096 {
        if actual == raiz {
            partes.reverse();
            return Ok(Some(partes.join("/")));
        }
        let Some((padre, nombre)) = st
            .query_row(params![&actual[..]], |f| {
                Ok((f.get::<_, Option<Vec<u8>>>(0)?, f.get::<_, String>(1)?))
            })
            .optional()?
        else {
            return Ok(None);
        };
        let Some(padre) = padre else {
            return Ok(None);
        };
        partes.push(nombre);
        actual = id16(padre)?;
    }
    Ok(None)
}

/// Si una entrada está viva (se ve en la carpeta compartida).
///
/// # Errors
///
/// Los de SQLite.
pub fn viva(conn: &Connection, id: &[u8; 16]) -> rusqlite::Result<bool> {
    let raiz: [u8; 16] =
        conn.query_row("SELECT root_file_id FROM space", [], |f| id16(f.get(0)?))?;
    let mut st =
        conn.prepare_cached("SELECT parent_id, deleted FROM entries WHERE file_id = ?1")?;
    let mut actual = *id;
    for _ in 0..4096 {
        let Some((padre, borrada)) = st
            .query_row(params![&actual[..]], |f| {
                Ok((f.get::<_, Option<Vec<u8>>>(0)?, f.get::<_, bool>(1)?))
            })
            .optional()?
        else {
            return Ok(false);
        };
        if borrada {
            return Ok(false);
        }
        if actual == raiz {
            return Ok(true);
        }
        let Some(padre) = padre else {
            return Ok(false);
        };
        actual = id16(padre)?;
    }
    Ok(false)
}

/// Cuándo y desde dónde fue a la papelera la entrada `id` en la revisión `seq`: la fecha de
/// esa revisión y si la entrada `borrar` del registro dice «fuera de Atmosphere». Lo que
/// quedó en la papelera al restaurar su carpeta (no se podía recuperar) no tiene entrada
/// propia: se borró fuera de Atmosphere.
fn cuando(conn: &Connection, id: &[u8; 16], seq: i64) -> rusqlite::Result<(i64, bool, bool)> {
    let fecha: Option<i64> = conn
        .query_row(
            "SELECT applied_at FROM applied_ops WHERE seq = ?1 ORDER BY applied_at LIMIT 1",
            params![seq],
            |f| f.get(0),
        )
        .optional()?;
    let destino: Option<Option<String>> = conn
        .query_row(
            "SELECT target FROM log WHERE file_id = ?1 AND seq = ?2 AND action = 'borrar'
              ORDER BY id DESC LIMIT 1",
            params![&id[..], seq],
            |f| f.get(0),
        )
        .optional()?;
    let destino = destino.flatten();
    let deshecha = destino
        .as_deref()
        .is_some_and(|t| t.ends_with(&format!(" ({DESHECHA})")));
    let fuera = match destino.as_deref() {
        Some(t) => t.ends_with(')') && t.contains(&format!(" ({FUERA}")),
        None => true,
    };
    Ok((fecha.unwrap_or(0), fuera, deshecha))
}

/// Recuento de lo que hay dentro de una carpeta (lo que no está borrado, en todos sus
/// niveles): elementos, bytes, archivos recuperables y no recuperables.
fn dentro(conn: &Connection, carpeta: &[u8; 16]) -> rusqlite::Result<(u64, u64, u64, u64)> {
    let (n, b, si, no): (i64, i64, i64, i64) = conn.query_row(
        &format!(
            "WITH RECURSIVE sub(id) AS (
                 SELECT file_id FROM entries WHERE parent_id = ?1 AND deleted = 0 AND excluded = 0
                 UNION ALL
                 SELECT e.file_id FROM entries e JOIN sub ON e.parent_id = sub.id
                  WHERE e.deleted = 0 AND e.excluded = 0)
             SELECT count(*), coalesce(sum(v.size), 0),
                    coalesce(sum(e.kind = 'archivo' AND {RECUPERABLE}), 0),
                    coalesce(sum(e.kind = 'archivo' AND NOT {RECUPERABLE}), 0)
               FROM sub JOIN entries e ON e.file_id = sub.id
               LEFT JOIN versions v ON v.version_id = e.current_version_id"
        ),
        params![&carpeta[..]],
        |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?)),
    )?;
    Ok((a_u64(n), a_u64(b), a_u64(si), a_u64(no)))
}

/// Una fila de la papelera para la entrada `id`, con la fecha y el origen dados.
fn fila(
    conn: &Connection,
    id: &[u8; 16],
    enviado_ms: i64,
    fuera: bool,
    seq: i64,
) -> rusqlite::Result<Option<EnPapelera>> {
    type Datos = (String, bool, Option<Vec<u8>>, Option<i64>, bool);
    let datos: Option<Datos> = conn
        .query_row(
            &format!(
                "SELECT e.name, e.kind = 'carpeta', e.parent_id, v.size,
                        coalesce({RECUPERABLE}, 0)
                   FROM entries e LEFT JOIN versions v ON v.version_id = e.current_version_id
                  WHERE e.file_id = ?1"
            ),
            params![&id[..]],
            |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?, f.get(4)?)),
        )
        .optional()?;
    let Some((nombre, carpeta, padre, tam, recuperable)) = datos else {
        return Ok(None);
    };
    let ubicacion = match padre {
        Some(p) => ruta_completa(conn, &id16(p)?)?.unwrap_or_default(),
        None => return Ok(None),
    };
    let (elementos, tamano, recuperables, no_recuperables) = if carpeta {
        dentro(conn, id)?
    } else {
        (
            0,
            a_u64(tam.unwrap_or(0)),
            u64::from(recuperable),
            u64::from(!recuperable),
        )
    };
    Ok(Some(EnPapelera {
        file_id: *id,
        nombre,
        carpeta,
        ubicacion,
        enviado_ms,
        fuera,
        tamano,
        elementos,
        recuperables,
        no_recuperables,
        seq,
    }))
}

/// La papelera (V-04-E03): lo enviado a la papelera, lo más reciente primero.
///
/// # Errors
///
/// Los de SQLite.
pub fn lista(conn: &Connection) -> rusqlite::Result<Vec<EnPapelera>> {
    let mut st = conn.prepare(
        "SELECT file_id, changed_seq FROM entries
          WHERE deleted = 1 AND parent_id IS NOT NULL
          ORDER BY changed_seq DESC, file_id",
    )?;
    let ids = st
        .query_map([], |f| Ok((id16(f.get(0)?)?, f.get::<_, i64>(1)?)))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut v = Vec::with_capacity(ids.len());
    for (id, seq) in ids {
        let (fecha, fuera, deshecha) = cuando(conn, &id, seq)?;
        if deshecha {
            continue;
        }
        if let Some(f) = fila(conn, &id, fecha, fuera, seq)? {
            v.push(f);
        }
    }
    Ok(v)
}

/// Lo que tenía dentro una carpeta borrada (o una de dentro de ella), tal como estaba al
/// borrarla (V-04-E04): fecha y origen, los de la carpeta borrada.
///
/// # Errors
///
/// Los de SQLite.
pub fn contenido(conn: &Connection, carpeta: &[u8; 16]) -> rusqlite::Result<Vec<EnPapelera>> {
    // La borrada de la que cuelga (la propia carpeta, si lo está).
    let mut actual = *carpeta;
    let mut origen: Option<([u8; 16], i64)> = None;
    for _ in 0..4096 {
        let fila: Option<(Option<Vec<u8>>, bool, i64)> = conn
            .query_row(
                "SELECT parent_id, deleted, changed_seq FROM entries WHERE file_id = ?1",
                params![&actual[..]],
                |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)),
            )
            .optional()?;
        let Some((padre, borrada, seq)) = fila else {
            break;
        };
        if borrada {
            origen = Some((actual, seq));
            break;
        }
        match padre {
            Some(p) => actual = id16(p)?,
            None => break,
        }
    }
    let Some((borrada, seq)) = origen else {
        return Ok(Vec::new());
    };
    let (fecha, fuera, _) = cuando(conn, &borrada, seq)?;
    let mut st = conn.prepare(
        "SELECT file_id FROM entries
          WHERE parent_id = ?1 AND deleted = 0 AND excluded = 0
          ORDER BY kind = 'carpeta' DESC, name_key",
    )?;
    let hijos = st
        .query_map(params![&carpeta[..]], |f| id16(f.get(0)?))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut v = Vec::with_capacity(hijos.len());
    for h in hijos {
        if let Some(f) = fila(conn, &h, fecha, fuera, seq)? {
            v.push(f);
        }
    }
    Ok(v)
}

/// Lo que ocupa la papelera (V-04-E07 y la cifra «Papelera» de lo que ocupa una carpeta):
/// elementos y bytes guardados enteros en `whole\` que ya solo usan versiones actuales de lo
/// que está en la papelera. Los textos comparten sus bloques con el historial y cuentan ahí.
///
/// # Errors
///
/// Los de SQLite.
pub fn ocupa(conn: &Connection) -> rusqlite::Result<u64> {
    let hay: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM entries WHERE deleted = 1)",
        [],
        |f| f.get(0),
    )?;
    if !hay {
        return Ok(0);
    }
    // Lo que usa la papelera (poco, casi siempre), y de ello lo que no usa nada vivo: por
    // huella (`versions_hash`) y por `file_id` (la clave de `entries`).
    let b: i64 = conn.query_row(
        &format!(
            "{VIVAS},
             papelera(h) AS (SELECT DISTINCT v.content_hash FROM ocultas o
                               JOIN entries e ON e.file_id = o.id
                               JOIN versions v ON v.version_id = e.current_version_id
                              WHERE v.storage = 'whole')
             SELECT coalesce(sum(c.size), 0) FROM papelera p
               JOIN contents c ON c.content_hash = p.h AND c.storage = 'whole'
              WHERE NOT EXISTS (SELECT 1 FROM versions v
                                  JOIN entries e ON e.file_id = v.file_id
                                   AND e.current_version_id = v.version_id
                                 WHERE v.content_hash = p.h AND v.storage = 'whole'
                                   AND v.origin <> 'restauracion'
                                   AND e.file_id NOT IN ocultas)"
        ),
        [],
        |f| f.get(0),
    )?;
    Ok(a_u64(b))
}

/// Un archivo sin contenido guardado (multimedia, texto grande) de lo que se va a enviar a la
/// papelera desde la app: se le hace un enlace duro en `whole\` para poder recuperarlo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SinCopia {
    /// Archivo.
    pub file_id: [u8; 16],
    /// Su versión actual.
    pub version_id: i64,
    /// Su huella.
    pub huella: [u8; 32],
    /// Tamaño de la versión.
    pub tamano: i64,
    /// Ruta relativa.
    pub ruta: String,
    /// Tamaño y fecha en `disk_state` (para comprobar que el archivo es esa versión).
    pub disco: (i64, i64),
}

/// Los archivos de `id` (él mismo o lo de dentro, si es una carpeta) cuya versión actual no
/// tiene contenido guardado pero sí huella y está en el disco tal como se leyó (`ok`). No
/// cuenta lo que tiene la regla «sin historial» (no se quería conservar).
///
/// # Errors
///
/// Los de SQLite.
pub fn sin_copia(conn: &Connection, id: &[u8; 16]) -> rusqlite::Result<Vec<SinCopia>> {
    let Some(base) = ruta_completa(conn, id)? else {
        return Ok(Vec::new());
    };
    let reglas = crate::espacio::reglas_de(conn).unwrap_or_default();
    let mut st = conn.prepare_cached(
        "SELECT e.file_id, e.name, e.kind = 'carpeta', v.version_id, v.content_hash, v.size,
                v.storage, d.size, d.mtime_ns, d.status
           FROM entries e
           LEFT JOIN versions v ON v.version_id = e.current_version_id
           LEFT JOIN disk_state d ON d.file_id = e.file_id
          WHERE e.file_id = ?1",
    )?;
    let mut hijos = conn.prepare_cached(
        "SELECT file_id FROM entries WHERE parent_id = ?1 AND deleted = 0 AND excluded = 0",
    )?;
    let mut v = Vec::new();
    let mut pendientes = vec![(*id, base)];
    while let Some((actual, ruta)) = pendientes.pop() {
        type Fila = (
            [u8; 16],
            String,
            bool,
            Option<i64>,
            Option<Vec<u8>>,
            Option<i64>,
            Option<String>,
            Option<i64>,
            Option<i64>,
            Option<String>,
        );
        let f: Option<Fila> = st
            .query_row(params![&actual[..]], |f| {
                Ok((
                    id16(f.get(0)?)?,
                    f.get(1)?,
                    f.get(2)?,
                    f.get(3)?,
                    f.get(4)?,
                    f.get(5)?,
                    f.get(6)?,
                    f.get(7)?,
                    f.get(8)?,
                    f.get(9)?,
                ))
            })
            .optional()?;
        let Some((file_id, _, carpeta, version, huella, tam, storage, dtam, dmtime, status)) = f
        else {
            continue;
        };
        if carpeta {
            let h = hijos
                .query_map(params![&actual[..]], |f| id16(f.get(0)?))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for x in h {
                let nombre: String = conn.query_row(
                    "SELECT name FROM entries WHERE file_id = ?1",
                    params![&x[..]],
                    |f| f.get(0),
                )?;
                let r = if ruta.is_empty() {
                    nombre
                } else {
                    format!("{ruta}/{nombre}")
                };
                pendientes.push((x, r));
            }
            continue;
        }
        let (Some(version_id), Some(huella), Some(storage), Some(dt), Some(dm)) =
            (version, huella, storage, dtam, dmtime)
        else {
            continue;
        };
        if storage != "none" || status.as_deref() != Some("ok") {
            continue;
        }
        if reglas::politica(&reglas, &ruta, false).0 == Politica::SinHistorial {
            continue;
        }
        let Ok(huella) = <[u8; 32]>::try_from(huella) else {
            continue;
        };
        v.push(SinCopia {
            file_id,
            version_id,
            huella,
            tamano: tam.unwrap_or(0),
            ruta,
            disco: (dt, dm),
        });
    }
    Ok(v)
}

/// Hace el enlace duro de `whole\<huella>` al archivo `en_disco` si es la versión que dice
/// `s` (mismo tamaño y fecha que cuando se leyó). `true` si el enlace queda hecho (o ya
/// estaba); `false` si el archivo cambió o el sistema no admite enlaces duros.
pub fn enlazar(carpeta_interna: &Path, en_disco: &Path, s: &SinCopia) -> bool {
    let Ok(m) = std::fs::symlink_metadata(en_disco) else {
        return false;
    };
    if !m.is_file() {
        return false;
    }
    let mt = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX));
    if i64::try_from(m.len()).ok() != Some(s.disco.0) || mt != s.disco.1 {
        return false;
    }
    let whole = carpeta_interna.join("whole");
    if std::fs::create_dir_all(&whole).is_err() {
        return false;
    }
    let destino = whole.join(almacen::hex(&s.huella));
    destino.exists() || std::fs::hard_link(en_disco, &destino).is_ok()
}

/// «informe (restaurado).md», «informe (restaurado 2).md»… (PA-05). La extensión es lo que
/// va tras el último punto que no es el primer carácter; una carpeta no tiene.
pub fn nombre_restaurado(nombre: &str, carpeta: bool, n: u32) -> String {
    let marca = if n <= 1 {
        "restaurado".to_string()
    } else {
        format!("restaurado {n}")
    };
    let (base, ext) = match nombre.rfind('.') {
        Some(i) if i > 0 && !carpeta => (&nombre[..i], &nombre[i..]),
        _ => (nombre, ""),
    };
    format!("{base} ({marca}){ext}")
}

/// Lo que necesita [`restaurar`] del disco (lo da la app con `platform`): cómo está una ruta
/// y colocar sin sustituir nada.
pub trait Disco {
    /// Cómo está `rel` (relativa a la carpeta compartida); `None` si no existe.
    fn en_disco(&self, rel: &str) -> Option<EnDisco>;
    /// Renombra `desde` a `hacia` (relativas) sin sustituir lo que haya.
    ///
    /// # Errors
    ///
    /// El motivo, en palabras.
    fn colocar(&self, desde: &str, hacia: &str) -> Result<(), String>;
}

/// Por qué no se pudo restaurar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorRestaurar {
    /// Ya no está en la papelera.
    NoEsta,
    /// Su contenido no se conservó (A-15): no hay nada que restaurar.
    NoRecuperable,
    /// Otro error, en palabras.
    Otro(String),
}

impl std::fmt::Display for ErrorRestaurar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoEsta => write!(f, "ya no está en la papelera"),
            Self::NoRecuperable => write!(
                f,
                "su contenido no se conservó: se borró fuera de Atmosphere y no se puede \
                 recuperar desde aquí"
            ),
            Self::Otro(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ErrorRestaurar {}

/// Lo que dejó una restauración.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Restaurado {
    /// Ruta relativa donde quedó.
    pub ruta: String,
    /// El nombre con el que se restauró, si no es el suyo (estaba ocupado).
    pub renombrado: Option<String>,
    /// Carpetas recreadas para llegar a él.
    pub carpetas_creadas: u64,
    /// Archivos escritos.
    pub archivos: u64,
    /// Archivos de dentro que no se podían recuperar y siguen en la papelera.
    pub no_recuperables: u64,
    /// Revisión.
    pub seq: i64,
}

/// Un elemento que se escribe en el temporal: su entrada, su ruta dentro del temporal y, si
/// es un archivo, su contenido.
#[derive(Debug, Clone)]
struct AEscribir {
    file_id: [u8; 16],
    rel: String,
    contenido: Option<([u8; 32], String)>,
}

/// Lo que el escritor anota al restaurar ([`crate::cola::Cola::restaurar_de_papelera`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anotar {
    /// El elemento que se restaura.
    pub file_id: [u8; 16],
    /// Su carpeta al quedar restaurado: una que existe o la última de `carpetas`.
    pub padre: [u8; 16],
    /// Su nombre al quedar restaurado.
    pub nombre: String,
    /// Ruta relativa final.
    pub ruta: String,
    /// Carpetas nuevas que hay que crear, de arriba abajo: la primera cuelga de `base`.
    pub carpetas: Vec<([u8; 16], String, EnDisco)>,
    /// La carpeta viva de la que cuelga lo nuevo.
    pub base: [u8; 16],
    /// Cómo quedan en el disco el elemento y lo de dentro.
    pub disco: Vec<([u8; 16], EnDisco)>,
    /// Lo de dentro que no se puede recuperar: se queda en la papelera.
    pub no_recuperables: Vec<[u8; 16]>,
    /// La versión de la que sale el contenido, si no es la que tenía al borrarlo («Restaurar
    /// como estaba», HU-1.33): se crea una versión nueva con él.
    pub version: Option<i64>,
}

static TEMPORALES: AtomicU64 = AtomicU64::new(0);

fn unir(a: &str, b: &str) -> String {
    if a.is_empty() {
        b.to_string()
    } else if b.is_empty() {
        a.to_string()
    } else {
        format!("{a}/{b}")
    }
}

/// Lo que tenía dentro `id` y no está borrado: carpetas (para crearlas) y archivos
/// recuperables (para escribirlos), con su ruta relativa a `id`; y los que no se pueden
/// recuperar.
#[allow(clippy::type_complexity)]
fn subarbol(conn: &Connection, id: &[u8; 16]) -> rusqlite::Result<(Vec<AEscribir>, Vec<[u8; 16]>)> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT e.file_id, e.name, e.kind = 'carpeta', v.content_hash, v.storage,
                coalesce({RECUPERABLE}, 0)
           FROM entries e LEFT JOIN versions v ON v.version_id = e.current_version_id
          WHERE e.parent_id = ?1 AND e.deleted = 0 AND e.excluded = 0
          ORDER BY e.name_key"
    ))?;
    let mut escribir = Vec::new();
    let mut fuera = Vec::new();
    let mut pendientes = vec![(*id, String::new())];
    while let Some((c, base)) = pendientes.pop() {
        let hijos = st
            .query_map(params![&c[..]], |f| {
                Ok((
                    id16(f.get(0)?)?,
                    f.get::<_, String>(1)?,
                    f.get::<_, bool>(2)?,
                    f.get::<_, Option<Vec<u8>>>(3)?,
                    f.get::<_, Option<String>>(4)?,
                    f.get::<_, bool>(5)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (h, nombre, carpeta, huella, storage, recuperable) in hijos {
            let rel = unir(&base, &nombre);
            if carpeta {
                escribir.push(AEscribir {
                    file_id: h,
                    rel: rel.clone(),
                    contenido: None,
                });
                pendientes.push((h, rel));
            } else if recuperable {
                let (Some(huella), Some(storage)) = (huella, storage) else {
                    fuera.push(h);
                    continue;
                };
                let Ok(huella) = <[u8; 32]>::try_from(huella) else {
                    fuera.push(h);
                    continue;
                };
                escribir.push(AEscribir {
                    file_id: h,
                    rel,
                    contenido: Some((huella, storage)),
                });
            } else {
                fuera.push(h);
            }
        }
    }
    Ok((escribir, fuera))
}

/// Si `nombre` está ocupado en la carpeta viva `padre` (en la lista, sin distinguir
/// mayúsculas, o en el disco).
fn ocupado(
    conn: &Connection,
    disco: &dyn Disco,
    padre: &[u8; 16],
    ruta_padre: &str,
    nombre: &str,
) -> rusqlite::Result<bool> {
    let en_lista: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM entries
                         WHERE parent_id = ?1 AND name_key = ?2 AND deleted = 0)",
        params![&padre[..], nombres::clave(nombre)],
        |f| f.get(0),
    )?;
    Ok(en_lista || disco.en_disco(&unir(ruta_padre, nombre)).is_some())
}

/// Escribe el contenido `huella` en `destino`. Lo guardado entero en `whole\` se pone como
/// estaba antes de borrarlo: un enlace duro a ese archivo (es lo que es un documento en la
/// carpeta, `D-58`); si no se puede, una copia comprobada con su huella.
fn escribir_archivo(
    lectura: &mut almacen::Lectura,
    interna: &Path,
    destino: &Path,
    huella: &[u8; 32],
    storage: &str,
) -> Result<(), String> {
    if storage == "whole" {
        let origen = interna.join("whole").join(almacen::hex(huella));
        if std::fs::hard_link(&origen, destino).is_ok() {
            return Ok(());
        }
    }
    copiar_archivo(lectura, destino, huella, storage)
}

/// Escribe una copia del contenido `huella`, comprobada, en `destino`.
fn copiar_archivo(
    lectura: &mut almacen::Lectura,
    destino: &Path,
    huella: &[u8; 32],
    storage: &str,
) -> Result<(), String> {
    let mut f = std::fs::File::create(destino).map_err(|e| e.to_string())?;
    lectura
        .escribir(huella, storage, &mut f)
        .map_err(|e| e.to_string())?;
    f.flush().map_err(|e| e.to_string())?;
    f.sync_all().map_err(|e| e.to_string())
}

/// Restaura de la papelera la entrada `file_id` (una borrada, o algo de dentro de una carpeta
/// borrada) en la carpeta compartida `raiz`: [`preparar`] y [`colocar`]. Ver el módulo.
///
/// # Errors
///
/// [`ErrorRestaurar`].
pub fn restaurar(
    cola: &Cola,
    raiz: &Path,
    file_id: &[u8; 16],
    disco: &dyn Disco,
) -> Result<Restaurado, ErrorRestaurar> {
    let p = preparar(cola, raiz, file_id, disco)?;
    colocar(cola, raiz, disco, p)
}

/// Como [`restaurar`], un archivo, pero con el contenido de su versión `numero` («Restaurar
/// como estaba» desde un momento pasado, V-14-E05): sale de la papelera con una versión nueva,
/// en el mismo cambio. Sirve también si lo que tenía al borrarlo no se conservó.
///
/// # Errors
///
/// [`ErrorRestaurar`]; [`ErrorRestaurar::NoRecuperable`] si esa versión no se conserva.
pub fn restaurar_version(
    cola: &Cola,
    raiz: &Path,
    file_id: &[u8; 16],
    numero: i64,
    disco: &dyn Disco,
) -> Result<Restaurado, ErrorRestaurar> {
    let p = preparar_con(cola, raiz, file_id, disco, Some(numero))?;
    colocar(cola, raiz, disco, p)
}

/// Una restauración preparada y anotada, que falta colocar en el disco ([`colocar`]). Si la
/// app se cierra en este punto, al abrir la cola se coloca sola (intención `papelera`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preparada {
    intento: i64,
    file_id: [u8; 16],
    rel_temporal: String,
    destino: String,
    nuevas: Vec<([u8; 16], String)>,
    /// Lo que quedará hecho.
    pub resultado: Restaurado,
}

/// Coloca lo preparado con un renombrado sin sustituir y cierra la intención. Si alguien
/// ocupó el sitio entre medias, lo restaurado vuelve a la papelera.
///
/// # Errors
///
/// [`ErrorRestaurar::Otro`] si no se pudo colocar.
pub fn colocar(
    cola: &Cola,
    raiz: &Path,
    disco: &dyn Disco,
    p: Preparada,
) -> Result<Restaurado, ErrorRestaurar> {
    if let Err(e) = disco.colocar(&p.rel_temporal, &p.destino) {
        let _ = cola.deshacer_restauracion(p.file_id, p.resultado.ruta.clone(), p.nuevas);
        let abs = nombres::ruta_en_disco(raiz, &p.rel_temporal);
        let _ = std::fs::remove_dir_all(&abs);
        let _ = std::fs::remove_file(&abs);
        let _ = cola.quitar_intencion(p.intento);
        return Err(ErrorRestaurar::Otro(format!(
            "no se ha podido colocar en «{}»: {e}",
            p.resultado.ruta
        )));
    }
    // HU-1.43: colocado, con la intención todavía abierta.
    crate::fallos::punto("papelera-colocada");
    let _ = cola.terminar_restauracion(p.intento, p.file_id);
    Ok(p.resultado)
}

/// Prepara lo que hay que restaurar en un temporal junto a su sitio y lo anota en la lista
/// (sin colocarlo todavía). Ver el módulo.
///
/// # Errors
///
/// [`ErrorRestaurar`].
pub fn preparar(
    cola: &Cola,
    raiz: &Path,
    file_id: &[u8; 16],
    disco: &dyn Disco,
) -> Result<Preparada, ErrorRestaurar> {
    preparar_con(cola, raiz, file_id, disco, None)
}

/// La versión `numero` de un archivo, si no es la que tenía al borrarlo: su identificador, su
/// huella y cómo está guardada.
#[allow(clippy::type_complexity)]
fn otra_version(
    conn: &Connection,
    file_id: &[u8; 16],
    numero: i64,
) -> Result<Option<(i64, [u8; 32], String)>, ErrorRestaurar> {
    let fila: Option<(i64, Option<Vec<u8>>, String, bool, bool)> = conn
        .query_row(
            "SELECT v.version_id, v.content_hash, v.storage,
                    EXISTS (SELECT 1 FROM contents c WHERE c.content_hash = v.content_hash),
                    v.version_id = e.current_version_id
               FROM versions v JOIN entries e ON e.file_id = v.file_id
              WHERE v.file_id = ?1 AND v.version_no = ?2",
            params![&file_id[..], numero],
            |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?, f.get(4)?)),
        )
        .optional()
        .map_err(|e| ErrorRestaurar::Otro(e.to_string()))?;
    match fila {
        None => Err(ErrorRestaurar::Otro(format!("la v{numero} no existe"))),
        Some((.., true)) => Ok(None),
        Some((id, Some(h), s, true, _)) if s != "none" => Ok(Some((
            id,
            h.try_into().map_err(|_| ErrorRestaurar::NoRecuperable)?,
            s,
        ))),
        Some(_) => Err(ErrorRestaurar::NoRecuperable),
    }
}

#[allow(clippy::too_many_lines)]
fn preparar_con(
    cola: &Cola,
    raiz: &Path,
    file_id: &[u8; 16],
    disco: &dyn Disco,
    numero: Option<i64>,
) -> Result<Preparada, ErrorRestaurar> {
    let otro = |e: &dyn std::fmt::Display| ErrorRestaurar::Otro(e.to_string());
    let interna = cola.carpeta_interna().to_path_buf();
    let lector = crate::espacio::Lector::abrir(&interna).map_err(|e| otro(&e))?;
    let conn = lector.conexion();
    let raiz_id: [u8; 16] = conn
        .query_row("SELECT root_file_id FROM space", [], |f| id16(f.get(0)?))
        .map_err(|e| otro(&e))?;
    if *file_id == raiz_id || viva(conn, file_id).map_err(|e| otro(&e))? {
        return Err(ErrorRestaurar::NoEsta);
    }
    let datos: Option<(String, bool, Option<Vec<u8>>, bool)> = conn
        .query_row(
            &format!(
                "SELECT e.name, e.kind = 'carpeta', e.parent_id, coalesce({RECUPERABLE}, 0)
                   FROM entries e LEFT JOIN versions v ON v.version_id = e.current_version_id
                  WHERE e.file_id = ?1 AND e.excluded = 0"
            ),
            params![&file_id[..]],
            |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?)),
        )
        .optional()
        .map_err(|e| otro(&e))?;
    let Some((nombre, carpeta, Some(padre), recuperable)) = datos else {
        return Err(ErrorRestaurar::NoEsta);
    };
    let version = match numero {
        Some(n) if !carpeta => otra_version(conn, file_id, n)?,
        _ => None,
    };
    if !carpeta && !recuperable && version.is_none() {
        return Err(ErrorRestaurar::NoRecuperable);
    }
    // Las carpetas de antes, de la más cercana a la raíz: hasta la primera viva, que es la
    // base; las de debajo hay que volver a hacerlas (o usar las que ya haya con ese nombre).
    let mut cadena: Vec<String> = Vec::new();
    let mut actual = id16(padre).map_err(|e| otro(&e))?;
    let base = loop {
        if viva(conn, &actual).map_err(|e| otro(&e))? {
            break actual;
        }
        let (p, n): (Option<Vec<u8>>, String) = conn
            .query_row(
                "SELECT parent_id, name FROM entries WHERE file_id = ?1",
                params![&actual[..]],
                |f| Ok((f.get(0)?, f.get(1)?)),
            )
            .map_err(|e| otro(&e))?;
        cadena.push(n);
        actual = match p {
            Some(p) => id16(p).map_err(|e| otro(&e))?,
            None => return Err(ErrorRestaurar::NoEsta),
        };
        if cadena.len() > 4096 {
            return Err(ErrorRestaurar::NoEsta);
        }
    };
    cadena.reverse();
    let mut ruta_base = lector
        .ruta_de(&base)
        .map_err(|e| otro(&e))?
        .ok_or(ErrorRestaurar::NoEsta)?;
    // Las que ya existen vivas con ese nombre se usan.
    let mut base_viva = base;
    let mut nuevas: Vec<String> = Vec::new();
    for n in &cadena {
        if nuevas.is_empty() {
            let ya: Option<Vec<u8>> = conn
                .query_row(
                    "SELECT file_id FROM entries
                      WHERE parent_id = ?1 AND name_key = ?2 AND deleted = 0
                        AND kind = 'carpeta' AND excluded = 0
                      ORDER BY name = ?3 DESC LIMIT 1",
                    params![&base_viva[..], nombres::clave(n), n],
                    |f| f.get(0),
                )
                .optional()
                .map_err(|e| otro(&e))?;
            if let Some(ya) = ya {
                base_viva = id16(ya).map_err(|e| otro(&e))?;
                let nombre_vivo: String = conn
                    .query_row(
                        "SELECT name FROM entries WHERE file_id = ?1",
                        params![&base_viva[..]],
                        |f| f.get(0),
                    )
                    .map_err(|e| otro(&e))?;
                ruta_base = unir(&ruta_base, &nombre_vivo);
                continue;
            }
            // Una carpeta que no está en la lista pero sí en el disco (aún no se ha visto):
            // no se mezcla con ella.
            if disco.en_disco(&unir(&ruta_base, n)).is_some() {
                return Err(ErrorRestaurar::Otro(format!(
                    "ya hay algo llamado «{n}» en el disco que aún no aparece en la lista; \
                     espera un momento y vuelve a intentarlo"
                )));
            }
        }
        nuevas.push(n.clone());
    }
    // El nombre: el suyo, o «(restaurado)» si está ocupado donde va.
    let mut nombre_final = nombre.clone();
    if nuevas.is_empty() {
        let mut n = 1u32;
        while ocupado(conn, disco, &base_viva, &ruta_base, &nombre_final).map_err(|e| otro(&e))? {
            nombre_final = nombre_restaurado(&nombre, carpeta, n);
            n += 1;
            if n > 1000 {
                return Err(ErrorRestaurar::Otro("no hay un nombre libre".into()));
            }
        }
    }
    let ruta_padre_final = nuevas.iter().fold(ruta_base.clone(), |a, n| unir(&a, n));
    let ruta_final = unir(&ruta_padre_final, &nombre_final);
    // Lo que se escribe.
    let (escribir, no_recuperables) = if carpeta {
        subarbol(conn, file_id).map_err(|e| otro(&e))?
    } else {
        (Vec::new(), Vec::new())
    };
    let contenido_propio = if carpeta {
        None
    } else if let Some((_, h, s)) = &version {
        Some((*h, s.clone()))
    } else {
        let (h, s): (Vec<u8>, String) = conn
            .query_row(
                "SELECT v.content_hash, v.storage FROM entries e
                   JOIN versions v ON v.version_id = e.current_version_id
                  WHERE e.file_id = ?1",
                params![&file_id[..]],
                |f| Ok((f.get(0)?, f.get(1)?)),
            )
            .map_err(|e| otro(&e))?;
        Some((
            <[u8; 32]>::try_from(h).map_err(|_| ErrorRestaurar::NoRecuperable)?,
            s,
        ))
    };
    drop(lector);
    // El temporal: junto a lo que se va a colocar (en la carpeta viva de la que cuelga lo
    // nuevo). Representa la primera carpeta nueva, o el propio elemento.
    let n = TEMPORALES.fetch_add(1, Ordering::SeqCst);
    let nombre_temporal = format!("{PREFIJO_TEMPORAL}{}-{n}", std::process::id());
    let rel_temporal = unir(&ruta_base, &nombre_temporal);
    let abs_temporal = nombres::ruta_en_disco(raiz, &rel_temporal);
    // Dentro del temporal: las carpetas nuevas (sin la primera, que es el temporal) y el
    // elemento.
    let (dentro_nuevas, primero_nuevo) = match nuevas.split_first() {
        Some((primera, resto)) => (resto.join("/"), Some(primera.clone())),
        None => (String::new(), None),
    };
    let rel_elemento_en_temporal = if primero_nuevo.is_some() {
        unir(&unir(&rel_temporal, &dentro_nuevas), &nombre_final)
    } else {
        rel_temporal.clone()
    };
    let destino_final_de_temporal = match &primero_nuevo {
        Some(p) => unir(&ruta_base, p),
        None => ruta_final.clone(),
    };
    let intento = cola
        .apuntar_intencion(
            INTENCION_PAPELERA,
            Some(*file_id),
            Pendiente {
                temporal: abs_temporal.clone(),
                hacia: nombres::ruta_en_disco(raiz, &destino_final_de_temporal),
                ruta: ruta_final.clone(),
            }
            .codificar(),
        )
        .map_err(|e| otro(&e))?;
    let deshacer_temporal = || {
        let _ = std::fs::remove_dir_all(&abs_temporal);
        let _ = std::fs::remove_file(&abs_temporal);
        let _ = cola.quitar_intencion(intento);
    };
    let preparado = (|| -> Result<(), String> {
        let mut lectura = Almacen::para_leer(&interna).map_err(|e| e.to_string())?;
        if primero_nuevo.is_some() {
            std::fs::create_dir(&abs_temporal).map_err(|e| e.to_string())?;
            let mut r = rel_temporal.clone();
            for c in dentro_nuevas.split('/').filter(|c| !c.is_empty()) {
                r = unir(&r, c);
                std::fs::create_dir(nombres::ruta_en_disco(raiz, &r)).map_err(|e| e.to_string())?;
            }
        }
        let abs_elemento = nombres::ruta_en_disco(raiz, &rel_elemento_en_temporal);
        match &contenido_propio {
            // De una versión anterior, siempre una copia: editar el archivo en su sitio no debe
            // estropear esa versión (`D-69`).
            Some((h, s)) if version.is_some() => {
                copiar_archivo(&mut lectura, &abs_elemento, h, s)?;
            }
            Some((h, s)) => escribir_archivo(&mut lectura, &interna, &abs_elemento, h, s)?,
            None => std::fs::create_dir(&abs_elemento).map_err(|e| e.to_string())?,
        }
        for x in &escribir {
            let abs = nombres::ruta_en_disco(raiz, &unir(&rel_elemento_en_temporal, &x.rel));
            match &x.contenido {
                Some((h, s)) => escribir_archivo(&mut lectura, &interna, &abs, h, s)?,
                None => std::fs::create_dir(&abs).map_err(|e| e.to_string())?,
            }
        }
        Ok(())
    })();
    if let Err(e) = preparado {
        deshacer_temporal();
        return Err(ErrorRestaurar::Otro(format!(
            "no se ha podido escribir lo restaurado: {e}"
        )));
    }
    // HU-1.43: el temporal escrito y la intención apuntada, sin nada en la lista.
    crate::fallos::punto("papelera-temporal-escrito");
    // Cómo queda cada cosa en el disco (el renombrado no cambia identificador ni fecha).
    let mut en_disco: Vec<([u8; 16], EnDisco)> = Vec::with_capacity(escribir.len() + 1);
    let mirar = |rel: &str| {
        disco
            .en_disco(rel)
            .ok_or_else(|| format!("«{rel}» no aparece en el disco"))
    };
    let medido = (|| -> Result<Vec<([u8; 16], String, EnDisco)>, String> {
        en_disco.push((*file_id, mirar(&rel_elemento_en_temporal)?));
        for x in &escribir {
            en_disco.push((x.file_id, mirar(&unir(&rel_elemento_en_temporal, &x.rel))?));
        }
        let mut carpetas = Vec::new();
        if let Some(p) = &primero_nuevo {
            carpetas.push((crate::espacio::uuid7(), p.clone(), mirar(&rel_temporal)?));
            let mut r = rel_temporal.clone();
            for c in dentro_nuevas.split('/').filter(|c| !c.is_empty()) {
                r = unir(&r, c);
                carpetas.push((crate::espacio::uuid7(), c.to_string(), mirar(&r)?));
            }
        }
        Ok(carpetas)
    })();
    let carpetas = match medido {
        Ok(c) => c,
        Err(e) => {
            deshacer_temporal();
            return Err(ErrorRestaurar::Otro(e));
        }
    };
    let padre_final = carpetas.last().map_or(base_viva, |c| c.0);
    let carpetas_creadas = carpetas.len() as u64;
    let nuevas_ids: Vec<([u8; 16], String)> = {
        let mut r = ruta_base.clone();
        carpetas
            .iter()
            .map(|(id, n, _)| {
                r = unir(&r, n);
                (*id, r.clone())
            })
            .collect()
    };
    let archivos =
        escribir.iter().filter(|x| x.contenido.is_some()).count() as u64 + u64::from(!carpeta);
    let anotar = Anotar {
        file_id: *file_id,
        padre: padre_final,
        nombre: nombre_final.clone(),
        ruta: ruta_final.clone(),
        carpetas,
        base: base_viva,
        disco: en_disco,
        no_recuperables: no_recuperables.clone(),
        version: version.map(|v| v.0),
    };
    let seq = match cola.restaurar_de_papelera(anotar) {
        Ok(s) => s,
        Err(e) => {
            deshacer_temporal();
            return Err(ErrorRestaurar::Otro(e));
        }
    };
    // HU-1.43: ya en la lista, todavía sin colocar en su sitio.
    crate::fallos::punto("papelera-anotada");
    Ok(Preparada {
        intento,
        file_id: *file_id,
        rel_temporal,
        destino: destino_final_de_temporal,
        nuevas: nuevas_ids,
        resultado: Restaurado {
            renombrado: (nombre_final != nombre).then_some(nombre_final),
            ruta: ruta_final,
            carpetas_creadas,
            archivos,
            no_recuperables: no_recuperables.len() as u64,
            seq,
        },
    })
}

/// Lo que guarda la intención de una restauración de la papelera: el temporal, dónde va y
/// la ruta final del elemento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pendiente {
    pub temporal: PathBuf,
    pub hacia: PathBuf,
    pub ruta: String,
}

impl Pendiente {
    pub(crate) fn codificar(&self) -> Vec<u8> {
        let h = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        format!(
            "temporal={}\nhacia={}\nruta={}\n",
            h(self.temporal.to_string_lossy().as_bytes()),
            h(self.hacia.to_string_lossy().as_bytes()),
            h(self.ruta.as_bytes()),
        )
        .into_bytes()
    }

    pub(crate) fn leer(b: &[u8]) -> Option<Self> {
        let texto = std::str::from_utf8(b).ok()?;
        let de_hex = |s: &str| -> Option<String> {
            let v: Option<Vec<u8>> = (0..s.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
                .collect();
            String::from_utf8(v?).ok()
        };
        let mut campos: HashMap<&str, String> = HashMap::new();
        for l in texto.lines() {
            let (k, v) = l.split_once('=')?;
            campos.insert(k, de_hex(v)?);
        }
        Some(Self {
            temporal: PathBuf::from(campos.remove("temporal")?),
            hacia: PathBuf::from(campos.remove("hacia")?),
            ruta: campos.remove("ruta")?,
        })
    }
}
