//! Viaje en el tiempo (set N de la fase 1: HU-1.33, HU-1.34; set O: HU-1.35; ARQ 6.8, `D-40`,
//! ESC-06, `D-88`).
//!
//! `space.seq` es el número de cambio de la carpeta compartida. [`Foto`] la mira **tal como
//! estaba en el cambio N**, con la historia de entradas (`entry_revs`): cada fila dice en qué
//! carpeta estaba una entrada, cómo se llamaba y qué versión tenía entre `seq_from` (incluido)
//! y `seq_to` (excluido). Lo que se ve en N es lo que llega a la raíz sin pasar por nada
//! borrado en N: borrar una carpeta solo marca la carpeta (MODELO-DATOS, regla 3), así que
//! visitar lo de dentro obliga a mirar sus carpetas. Lo ignorado por una regla tiene su fila
//! «borrada» (`D-54`) y tampoco se ve.
//!
//! La foto de hoy es la misma consulta con el último cambio: comparar un momento con hoy, o
//! dos momentos entre sí ([`diferencias`]), es comparar dos fotos.

use std::collections::HashMap;

use rusqlite::{params, Connection, OptionalExtension};

use crate::nombres;

type Id = [u8; 16];

fn id16(v: Vec<u8>) -> rusqlite::Result<Id> {
    v.try_into().map_err(|_| {
        rusqlite::Error::InvalidColumnType(0, "id".into(), rusqlite::types::Type::Blob)
    })
}

/// El último cambio de la carpeta compartida.
///
/// # Errors
///
/// Los de SQLite.
pub fn ultimo(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("SELECT seq FROM space", [], |f| f.get(0))
}

/// Cuándo se hizo el cambio `seq` (ms): la fecha de su entrada en el registro. `None` si aún no
/// hay ninguno (la carpeta se está leyendo por primera vez).
///
/// # Errors
///
/// Los de SQLite.
pub fn fecha_de(conn: &Connection, seq: i64) -> rusqlite::Result<Option<i64>> {
    conn.prepare_cached("SELECT ts FROM log WHERE seq <= ?1 ORDER BY seq DESC, id DESC LIMIT 1")?
        .query_row(params![seq], |f| f.get(0))
        .optional()
}

/// El último cambio hecho en `ms` o antes (V-14-E02). `None` si `ms` es anterior al primero.
/// Las fechas del registro crecen con el nº de cambio, así que se busca por mitades; si el
/// reloj del equipo se atrasó alguna vez, sale uno de los cambios que cumplen la condición.
///
/// # Errors
///
/// Los de SQLite.
pub fn revision_en(conn: &Connection, ms: i64) -> rusqlite::Result<Option<i64>> {
    let ultimo = ultimo(conn)?;
    let antes =
        |n: i64| -> rusqlite::Result<bool> { Ok(fecha_de(conn, n)?.is_some_and(|t| t <= ms)) };
    if ultimo < 1 || !antes(1)? {
        return Ok(None);
    }
    if antes(ultimo)? {
        return Ok(Some(ultimo));
    }
    // El 1 cumple y el último no.
    let (mut si, mut no) = (1, ultimo);
    while no - si > 1 {
        let m = si + (no - si) / 2;
        if antes(m)? {
            si = m;
        } else {
            no = m;
        }
    }
    Ok(Some(si))
}

/// Cuántos cambios hubo en cada uno de los `tramos` iguales de tiempo entre `desde` y `hasta`
/// (la línea de tiempo de V-14-E02).
///
/// # Errors
///
/// Los de SQLite.
pub fn linea(conn: &Connection, desde: i64, hasta: i64, tramos: u32) -> rusqlite::Result<Vec<u64>> {
    let largo = (hasta - desde).max(1);
    let mut v = Vec::with_capacity(tramos as usize);
    let mut antes = 0;
    for i in 1..=i64::from(tramos) {
        let fin = if i == i64::from(tramos) {
            hasta
        } else {
            desde + i128_mul(largo, i, i64::from(tramos))
        };
        let n = revision_en(conn, fin)?.unwrap_or(0);
        v.push(u64::try_from(n - antes).unwrap_or(0));
        antes = antes.max(n);
    }
    Ok(v)
}

fn i128_mul(a: i64, b: i64, c: i64) -> i64 {
    i64::try_from(i128::from(a) * i128::from(b) / i128::from(c)).unwrap_or(i64::MAX)
}

/// Lo que había en una carpeta: archivo o carpeta, nombre, si es carpeta y su versión.
type Hijo = (Id, String, bool, Option<i64>);

/// Una entrada en un momento.
#[derive(Debug, Clone, PartialEq, Eq)]
struct EnMomento {
    padre: Option<Id>,
    nombre: String,
    version: Option<i64>,
    borrada: bool,
}

/// De dónde se puede sacar el contenido de una versión (HU-1.35, DUD-19).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Contenido {
    /// Guardado en el historial (`chunks` o `whole`).
    Guardado(String),
    /// Es la versión de hoy de ese archivo, y está en el disco en esa ruta.
    EnDisco(String),
    /// La versión no se conservó, pero el mismo contenido sigue guardado en el historial de
    /// otro archivo (`chunks` o `whole`).
    EnElHistorial(String),
    /// La versión no se conservó, pero hay hoy un archivo idéntico: cuál y dónde.
    Copia(Id, String),
    /// No se conserva.
    No,
}

impl Contenido {
    /// Si la versión en sí se puede abrir, copiar o restaurar.
    pub fn disponible(&self) -> bool {
        matches!(self, Self::Guardado(_) | Self::EnDisco(_))
    }
}

/// La versión de un archivo en un momento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionEntonces {
    /// `versions.version_id`.
    pub version_id: i64,
    /// v1, v2…
    pub numero: i64,
    /// Tamaño.
    pub tamano: u64,
    /// Huella.
    pub huella: Option<[u8; 32]>,
    /// `texto`, `binario` o `asset`.
    pub categoria: String,
    /// De dónde sale su contenido.
    pub contenido: Contenido,
}

/// Cómo está hoy algo de entonces (V-14-E04).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hoy {
    /// Su ruta de hoy, si se ve en la carpeta compartida.
    pub ruta: Option<String>,
    /// Se llama de otra forma.
    pub renombrado: bool,
    /// Está en otra carpeta (o en la misma, que se ha movido o renombrado).
    pub movido: bool,
    /// El número de su versión de hoy (archivos).
    pub version: Option<i64>,
    /// El contenido es el mismo que entonces (en las carpetas, siempre `true`).
    pub mismo_contenido: bool,
    /// Ya no se ve porque ahora lo ignora una regla.
    pub ignorado: bool,
    /// Está en la papelera y se puede sacar de ella (o tiene guardado lo de entonces).
    pub en_papelera: bool,
}

/// Un elemento de una carpeta en un momento (V-14-E03).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Elemento {
    /// Archivo o carpeta.
    pub file_id: Id,
    /// Su nombre entonces.
    pub nombre: String,
    /// Si es una carpeta.
    pub carpeta: bool,
    /// La versión de entonces (archivos).
    pub version: Option<VersionEntonces>,
    /// Cómo está hoy.
    pub hoy: Hoy,
}

/// La carpeta compartida tal como estaba en un cambio.
#[derive(Debug)]
pub struct Foto<'a> {
    conn: &'a Connection,
    /// El cambio.
    pub seq: i64,
    raiz: Id,
    /// La ruta de cada carpeta en ese momento (`None`: no se veía).
    rutas: HashMap<Id, Option<String>>,
}

impl<'a> Foto<'a> {
    /// La foto del cambio `seq`.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn nueva(conn: &'a Connection, seq: i64) -> rusqlite::Result<Self> {
        let raiz = conn.query_row("SELECT root_file_id FROM space", [], |f| id16(f.get(0)?))?;
        Ok(Self {
            conn,
            seq,
            raiz,
            rutas: HashMap::new(),
        })
    }

    /// La de hoy.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn de_hoy(conn: &'a Connection) -> rusqlite::Result<Self> {
        let n = ultimo(conn)?;
        Self::nueva(conn, n)
    }

    /// La carpeta raíz.
    pub fn raiz(&self) -> Id {
        self.raiz
    }

    fn entrada(&self, id: &Id) -> rusqlite::Result<Option<EnMomento>> {
        self.conn
            .prepare_cached(
                "SELECT parent_id, name, version_id, deleted FROM entry_revs
                  WHERE file_id = ?1 AND seq_from <= ?2
                  ORDER BY seq_from DESC LIMIT 1",
            )?
            .query_row(params![&id[..], self.seq], |f| {
                Ok(EnMomento {
                    padre: f.get::<_, Option<Vec<u8>>>(0)?.map(id16).transpose()?,
                    nombre: f.get(1)?,
                    version: f.get(2)?,
                    borrada: f.get(3)?,
                })
            })
            .optional()
    }

    /// La ruta de una carpeta en ese momento (`""`, la raíz); `None` si no se veía.
    fn ruta_de_carpeta(&mut self, id: &Id) -> rusqlite::Result<Option<String>> {
        if *id == self.raiz {
            return Ok(Some(String::new()));
        }
        if let Some(r) = self.rutas.get(id) {
            return Ok(r.clone());
        }
        // Hacia arriba hasta algo ya sabido, sin recursión (las rutas pueden ser hondas).
        let mut cadena: Vec<(Id, String)> = Vec::new();
        let mut actual = *id;
        let mut base = loop {
            if actual == self.raiz {
                break Some(String::new());
            }
            if let Some(r) = self.rutas.get(&actual) {
                break r.clone();
            }
            let Some(e) = self.entrada(&actual)? else {
                self.rutas.insert(actual, None);
                break None;
            };
            let (false, Some(p)) = (e.borrada, e.padre) else {
                self.rutas.insert(actual, None);
                break None;
            };
            cadena.push((actual, e.nombre));
            if cadena.len() > 4096 {
                break None;
            }
            actual = p;
        };
        for (c, nombre) in cadena.into_iter().rev() {
            base = base.map(|b| unir(&b, &nombre));
            self.rutas.insert(c, base.clone());
        }
        Ok(base)
    }

    /// La ruta de una entrada en ese momento; `None` si no se veía.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn ruta(&mut self, id: &Id) -> rusqlite::Result<Option<String>> {
        if *id == self.raiz {
            return Ok(Some(String::new()));
        }
        Ok(self.situar(id)?.map(|(r, _)| r))
    }

    /// La ruta y los datos de una entrada en ese momento, si se veía.
    fn situar(&mut self, id: &Id) -> rusqlite::Result<Option<(String, EnMomento)>> {
        let Some(e) = self.entrada(id)? else {
            return Ok(None);
        };
        let (false, Some(p)) = (e.borrada, e.padre) else {
            return Ok(None);
        };
        Ok(self.ruta_de_carpeta(&p)?.map(|b| (unir(&b, &e.nombre), e)))
    }

    /// Las carpetas desde la raíz hasta `id` (incluidos los dos) con su nombre de entonces;
    /// `None` si no se veía. La raíz lleva su nombre de entonces.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn camino(&self, id: &Id) -> rusqlite::Result<Option<Vec<(Id, String)>>> {
        let mut v = Vec::new();
        let mut actual = *id;
        for _ in 0..4096 {
            let Some(e) = self.entrada(&actual)? else {
                return Ok(None);
            };
            if e.borrada {
                return Ok(None);
            }
            v.push((actual, e.nombre));
            match e.padre {
                Some(p) => actual = p,
                None => {
                    v.reverse();
                    return Ok((v[0].0 == self.raiz).then_some(v));
                }
            }
        }
        Ok(None)
    }

    /// Lo que había en una carpeta en ese momento: primero las carpetas, por nombre. No mira
    /// si la carpeta en sí se veía. `(id, nombre, si es carpeta, versión)`.
    fn hijos(&self, carpeta: &Id) -> rusqlite::Result<Vec<Hijo>> {
        let mut st = self.conn.prepare_cached(
            "SELECT r.file_id, r.name, e.kind = 'carpeta', r.version_id
               FROM entry_revs r JOIN entries e ON e.file_id = r.file_id
              WHERE r.parent_id = ?1 AND r.seq_from <= ?2
                AND (r.seq_to IS NULL OR r.seq_to > ?2) AND r.deleted = 0",
        )?;
        let mut v = st
            .query_map(params![&carpeta[..], self.seq], |f| {
                Ok((
                    id16(f.get(0)?)?,
                    f.get::<_, String>(1)?,
                    f.get::<_, bool>(2)?,
                    f.get::<_, Option<i64>>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        v.sort_by_cached_key(|x| (!x.2, nombres::clave(&x.1), x.1.clone()));
        Ok(v)
    }

    /// Una página de una carpeta en ese momento, comparada con hoy (V-14-E03, E04), y cuántos
    /// elementos tenía. `None` si la carpeta no se veía entonces.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn listar(
        &mut self,
        hoy: &mut Foto<'_>,
        carpeta: &Id,
        desde: u64,
        cuantos: u64,
    ) -> rusqlite::Result<Option<(Vec<Elemento>, u64)>> {
        let Some(base) = self.ruta_de_carpeta(carpeta)? else {
            return Ok(None);
        };
        let todos = self.hijos(carpeta)?;
        let total = todos.len() as u64;
        let salto = usize::try_from(desde).unwrap_or(usize::MAX);
        let n = usize::try_from(cuantos).unwrap_or(usize::MAX);
        let mut v = Vec::new();
        for (id, nombre, es_carpeta, version) in todos.into_iter().skip(salto).take(n) {
            v.push(self.elemento(hoy, &base, id, nombre, es_carpeta, version)?);
        }
        Ok(Some((v, total)))
    }

    fn elemento(
        &self,
        hoy: &mut Foto<'_>,
        base: &str,
        id: Id,
        nombre: String,
        carpeta: bool,
        version: Option<i64>,
    ) -> rusqlite::Result<Elemento> {
        let ahora = hoy.situar(&id)?;
        let version = match version {
            Some(v) if !carpeta => version_entonces(hoy, v, ahora.as_ref())?,
            _ => None,
        };
        let h = como_esta_hoy(hoy, &id, base, &nombre, version.as_ref(), ahora)?;
        Ok(Elemento {
            file_id: id,
            nombre,
            carpeta,
            version,
            hoy: h,
        })
    }

    /// Un elemento suelto en ese momento y su ruta de entonces; `None` si no se veía.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn uno(
        &mut self,
        hoy: &mut Foto<'_>,
        id: &Id,
    ) -> rusqlite::Result<Option<(String, Elemento)>> {
        let Some((ruta, e)) = self.situar(id)? else {
            return Ok(None);
        };
        let carpeta: bool = self.conn.query_row(
            "SELECT kind = 'carpeta' FROM entries WHERE file_id = ?1",
            params![&id[..]],
            |f| f.get(0),
        )?;
        let base = ruta.rsplit_once('/').map_or("", |x| x.0).to_string();
        let x = self.elemento(hoy, &base, *id, e.nombre, carpeta, e.version)?;
        Ok(Some((ruta, x)))
    }

    /// Todo lo que había dentro de una carpeta en ese momento, a cualquier nivel, con su ruta
    /// desde ella: las carpetas antes que lo que contienen. `None` si no se veía.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn todo_lo_de(
        &mut self,
        hoy: &mut Foto<'_>,
        carpeta: &Id,
    ) -> rusqlite::Result<Option<Vec<(String, Elemento)>>> {
        let Some(base) = self.ruta_de_carpeta(carpeta)? else {
            return Ok(None);
        };
        let mut v = Vec::new();
        let mut pendientes = vec![(*carpeta, String::new())];
        while let Some((c, rel)) = pendientes.pop() {
            for (id, nombre, es_carpeta, version) in self.hijos(&c)? {
                let r = unir(&rel, &nombre);
                let e = self.elemento(hoy, &unir(&base, &rel), id, nombre, es_carpeta, version)?;
                if es_carpeta {
                    pendientes.push((id, r.clone()));
                }
                v.push((r, e));
            }
        }
        Ok(Some(v))
    }
}

fn unir(a: &str, b: &str) -> String {
    if a.is_empty() {
        b.to_string()
    } else if b.is_empty() {
        a.to_string()
    } else {
        format!("{a}/{b}")
    }
}

/// La versión `id` y de dónde sale su contenido. `ahora`: cómo está hoy su archivo.
fn version_entonces(
    hoy: &mut Foto<'_>,
    id: i64,
    ahora: Option<&(String, EnMomento)>,
) -> rusqlite::Result<Option<VersionEntonces>> {
    type Fila = (i64, i64, Option<Vec<u8>>, String, String, Option<String>);
    let fila: Option<Fila> = hoy
        .conn
        .prepare_cached(
            "SELECT v.version_no, v.size, v.content_hash, v.category, v.storage,
                    (SELECT c.storage FROM contents c WHERE c.content_hash = v.content_hash)
               FROM versions v WHERE v.version_id = ?1",
        )?
        .query_row(params![id], |f| {
            Ok((
                f.get(0)?,
                f.get(1)?,
                f.get(2)?,
                f.get(3)?,
                f.get(4)?,
                f.get(5)?,
            ))
        })
        .optional()?;
    let Some((numero, tamano, huella, categoria, storage, contenido)) = fila else {
        return Ok(None);
    };
    let huella: Option<[u8; 32]> = huella.and_then(|h| h.try_into().ok());
    let de_hoy = ahora.filter(|(_, e)| e.version == Some(id));
    let contenido = match (&huella, contenido) {
        (Some(_), Some(_)) if storage != "none" => Contenido::Guardado(storage),
        (h, en_historial) => {
            if let Some((ruta, _)) = de_hoy {
                Contenido::EnDisco(ruta.clone())
            } else if let Some(h) = h {
                match (copia_viva(hoy, h)?, en_historial) {
                    (Some((id, ruta)), _) => Contenido::Copia(id, ruta),
                    (None, Some(s)) => Contenido::EnElHistorial(s),
                    (None, None) => Contenido::No,
                }
            } else {
                Contenido::No
            }
        }
    };
    Ok(Some(VersionEntonces {
        version_id: id,
        numero,
        tamano: u64::try_from(tamano).unwrap_or(0),
        huella,
        categoria,
        contenido,
    }))
}

/// Un archivo de hoy (a la vista y en el disco) con ese contenido, si lo hay (DUD-19).
fn copia_viva(hoy: &mut Foto<'_>, huella: &[u8; 32]) -> rusqlite::Result<Option<(Id, String)>> {
    let ids: Vec<Id> = {
        let mut st = hoy.conn.prepare_cached(
            "SELECT e.file_id FROM versions v
               JOIN entries e ON e.file_id = v.file_id AND e.current_version_id = v.version_id
               JOIN disk_state d ON d.file_id = e.file_id AND d.status = 'ok'
              WHERE v.content_hash = ?1 AND e.deleted = 0 AND e.excluded = 0
              ORDER BY v.version_id LIMIT 20",
        )?;
        let v = st
            .query_map(params![&huella[..]], |f| id16(f.get(0)?))?
            .collect::<rusqlite::Result<_>>()?;
        v
    };
    for id in ids {
        if let Some(r) = hoy.ruta(&id)? {
            return Ok(Some((id, r)));
        }
    }
    Ok(None)
}

fn huella_de(conn: &Connection, version: i64) -> rusqlite::Result<(i64, Option<Vec<u8>>)> {
    conn.prepare_cached("SELECT version_no, content_hash FROM versions WHERE version_id = ?1")?
        .query_row(params![version], |f| Ok((f.get(0)?, f.get(1)?)))
}

fn como_esta_hoy(
    hoy: &Foto<'_>,
    id: &Id,
    base: &str,
    nombre: &str,
    version: Option<&VersionEntonces>,
    ahora: Option<(String, EnMomento)>,
) -> rusqlite::Result<Hoy> {
    if let Some((ruta, e)) = ahora {
        let (numero, mismo) = match (version, e.version) {
            (Some(v), Some(x)) if v.version_id == x => (Some(v.numero), true),
            (Some(v), Some(x)) => {
                let (n, h) = huella_de(hoy.conn, x)?;
                (
                    Some(n),
                    h.is_some() && h.as_deref() == v.huella.as_ref().map(|h| &h[..]),
                )
            }
            _ => (None, true),
        };
        return Ok(Hoy {
            renombrado: e.nombre != nombre,
            movido: ruta.rsplit_once('/').map_or("", |x| x.0) != base,
            ruta: Some(ruta),
            version: numero,
            mismo_contenido: mismo,
            ignorado: false,
            en_papelera: false,
        });
    }
    // Ya no se ve: lo ignora una regla, o está (o estaba) en la papelera.
    let (ignorado, recuperable): (bool, bool) = hoy
        .conn
        .prepare_cached(
            "SELECT e.excluded,
                    e.kind = 'carpeta' OR coalesce(v.content_hash IS NOT NULL
                                                   AND v.storage IN ('chunks', 'whole'), 0)
               FROM entries e LEFT JOIN versions v ON v.version_id = e.current_version_id
              WHERE e.file_id = ?1",
        )?
        .query_row(params![&id[..]], |f| Ok((f.get(0)?, f.get(1)?)))?;
    Ok(Hoy {
        ignorado,
        en_papelera: !ignorado
            && (recuperable
                || version.is_some_and(|v| matches!(v.contenido, Contenido::Guardado(_)))),
        ..Hoy::default()
    })
}

/// Qué le pasó a un elemento entre dos momentos (V-14-E10).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diferencia {
    /// Archivo o carpeta.
    pub file_id: Id,
    /// Si es una carpeta.
    pub carpeta: bool,
    /// Su ruta en el primer momento (`None`: no estaba, es un añadido).
    pub ruta_a: Option<String>,
    /// Su ruta en el segundo (`None`: ya no estaba, es un eliminado).
    pub ruta_b: Option<String>,
    /// El número de su versión en cada momento.
    pub version_a: Option<i64>,
    /// Ídem.
    pub version_b: Option<i64>,
    /// Estaba en los dos y su contenido cambió.
    pub modificado: bool,
    /// Estaba en los dos y cambió de nombre o de carpeta.
    pub movido: bool,
    /// Texto en los dos momentos: se puede abrir su comparación (E11).
    pub texto: bool,
    /// De una carpeta añadida o eliminada: los elementos de dentro que entraron o se fueron con
    /// ella (van en esta fila, como en la actividad).
    pub dentro: u64,
    /// Entró o salió por una regla de la carpeta, no porque se creara o se borrara.
    pub por_regla: bool,
}

impl Diferencia {
    /// Añadido entre los dos momentos.
    pub fn anadido(&self) -> bool {
        self.ruta_a.is_none()
    }

    /// Eliminado entre los dos momentos.
    pub fn eliminado(&self) -> bool {
        self.ruta_b.is_none()
    }

    /// La ruta con la que se ordena y se busca.
    pub fn ruta(&self) -> &str {
        self.ruta_b
            .as_deref()
            .or(self.ruta_a.as_deref())
            .unwrap_or_default()
    }
}

/// Lo que cambió entre los cambios `a` y `b` (`a` ≤ `b`), por ruta (HU-1.34). Es la diferencia
/// neta: lo creado y borrado entre medias no sale, y lo que cambió y volvió a como estaba,
/// tampoco. Una carpeta que entró o salió entera es una sola fila.
///
/// # Errors
///
/// Los de SQLite.
pub fn diferencias(conn: &Connection, a: i64, b: i64) -> rusqlite::Result<Vec<Diferencia>> {
    let mut fa = Foto::nueva(conn, a)?;
    let mut fb = Foto::nueva(conn, b)?;
    let tocados: Vec<(Id, bool)> = conn
        .prepare_cached(
            "SELECT t.file_id, e.kind = 'carpeta'
               FROM (SELECT DISTINCT file_id FROM entry_revs
                      WHERE seq_from > ?1 AND seq_from <= ?2) t
               JOIN entries e ON e.file_id = t.file_id",
        )?
        .query_map(params![a, b], |f| Ok((id16(f.get(0)?)?, f.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut v = Vec::new();
    for (id, carpeta) in tocados {
        if id == fa.raiz {
            continue;
        }
        let (en_a, en_b) = (fa.situar(&id)?, fb.situar(&id)?);
        let mut d = Diferencia {
            file_id: id,
            carpeta,
            ruta_a: en_a.as_ref().map(|x| x.0.clone()),
            ruta_b: en_b.as_ref().map(|x| x.0.clone()),
            version_a: None,
            version_b: None,
            modificado: false,
            movido: false,
            texto: false,
            dentro: 0,
            por_regla: false,
        };
        match (en_a, en_b) {
            (None, None) => continue,
            (Some((_, x)), Some((_, y))) => {
                d.movido = x.padre != y.padre || x.nombre != y.nombre;
                if let (Some(vx), Some(vy)) = (x.version, y.version) {
                    let (nx, hx, tx) = datos_de(conn, vx)?;
                    let (ny, hy, ty) = datos_de(conn, vy)?;
                    d.version_a = Some(nx);
                    d.version_b = Some(ny);
                    d.modificado = vx != vy && (hx.is_none() || hx != hy);
                    d.texto = tx && ty;
                }
                if !d.movido && !d.modificado {
                    continue;
                }
            }
            (None, Some((_, y))) => {
                // Va con su carpeta si la carpeta también entró.
                if let Some(p) = y.padre {
                    if fa.ruta_de_carpeta(&p)?.is_none() {
                        continue;
                    }
                }
                d.version_b = y
                    .version
                    .map(|x| datos_de(conn, x))
                    .transpose()?
                    .map(|x| x.0);
                d.por_regla = ultima_accion(conn, &id, a, b)?.as_deref() == Some("incluida");
                if carpeta {
                    d.dentro = dentro_de(&fb, &mut fa, &id)?;
                }
            }
            (Some((_, x)), None) => {
                if let Some(p) = x.padre {
                    if fb.ruta_de_carpeta(&p)?.is_none() {
                        continue;
                    }
                }
                d.version_a = x
                    .version
                    .map(|x| datos_de(conn, x))
                    .transpose()?
                    .map(|x| x.0);
                d.por_regla = ultima_accion(conn, &id, a, b)?.as_deref() == Some("ignorada");
                if carpeta {
                    d.dentro = dentro_de(&fa, &mut fb, &id)?;
                }
            }
        }
        v.push(d);
    }
    v.sort_by_cached_key(|d| (nombres::clave(d.ruta()), d.ruta().to_string(), d.file_id));
    Ok(v)
}

/// Número, huella y si es texto.
fn datos_de(conn: &Connection, version: i64) -> rusqlite::Result<(i64, Option<Vec<u8>>, bool)> {
    conn.prepare_cached(
        "SELECT version_no, content_hash, category = 'texto' FROM versions WHERE version_id = ?1",
    )?
    .query_row(params![version], |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)))
}

/// Lo que cuelga de `carpeta` en `foto` y no se veía en `otra`.
fn dentro_de(foto: &Foto<'_>, otra: &mut Foto<'_>, carpeta: &Id) -> rusqlite::Result<u64> {
    let mut n = 0;
    let mut pendientes = vec![*carpeta];
    while let Some(c) = pendientes.pop() {
        for (id, _, es_carpeta, _) in foto.hijos(&c)? {
            if otra.situar(&id)?.is_none() {
                n += 1;
            }
            if es_carpeta {
                pendientes.push(id);
            }
        }
    }
    Ok(n)
}

/// El tipo (de [`crate::actividad`]) de lo último que dice el registro de una entrada entre dos
/// cambios.
fn ultima_accion(conn: &Connection, id: &Id, a: i64, b: i64) -> rusqlite::Result<Option<String>> {
    let fila: Option<(String, Option<String>)> = conn
        .prepare_cached(
            "SELECT action, target FROM log
              WHERE file_id = ?1 AND seq > ?2 AND seq <= ?3
                AND action IN ('retirar', 'restaurar', 'borrar', 'crear')
              ORDER BY id DESC LIMIT 1",
        )?
        .query_row(params![&id[..], a, b], |f| Ok((f.get(0)?, f.get(1)?)))
        .optional()?;
    Ok(fila.map(|(accion, destino)| {
        let (_, marca) = crate::actividad::separar(&accion, destino.as_deref().unwrap_or(""));
        crate::actividad::tipo(&accion, false, marca.as_deref())
    }))
}

/// Copia el archivo `de` en `salida` y devuelve la huella de lo copiado (para saber si es el
/// contenido de entonces).
///
/// # Errors
///
/// Los de leer o escribir.
pub fn copiar(de: &std::path::Path, salida: &mut impl std::io::Write) -> std::io::Result<[u8; 32]> {
    use std::io::Read;
    let mut de = std::fs::File::open(de)?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = de.read(&mut buf)?;
        if n == 0 {
            return Ok(*h.finalize().as_bytes());
        }
        h.update(&buf[..n]);
        salida.write_all(&buf[..n])?;
    }
}
