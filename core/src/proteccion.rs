//! Archivos y carpetas protegidos (set O de la fase 1, HU-1.38; ARQ 6.7, 6.10, `D-08`,
//! DUD-10, `D-89`).
//!
//! La marca va en la entrada (`entries.protected`). Proteger una carpeta protege lo que tiene
//! dentro, también lo que llegue después: la protección **se hereda de las carpetas de encima
//! en el momento de cada operación**, no se copia. Borrar o mover una carpeta con algo
//! protegido dentro pide lo mismo que hacerlo con lo protegido.
//!
//! En la fase 1 la marca hace que la app pida una confirmación aparte antes de mandar a la
//! papelera, sustituir o sacar de su sitio lo protegido. No puede impedir lo que haga otro
//! programa en el disco. En la fase 4, lo que propongan otros equipos esperará aprobación.

use rusqlite::{params, Connection, OptionalExtension};

use crate::papelera;

type Id = [u8; 16];

fn id16(v: Vec<u8>) -> rusqlite::Result<Id> {
    v.try_into().map_err(|_| {
        rusqlite::Error::InvalidColumnType(0, "id".into(), rusqlite::types::Type::Blob)
    })
}

/// Si algo está protegido, y por quién.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Proteccion {
    /// No.
    No,
    /// Tiene la marca.
    Propia,
    /// Lo protege una carpeta de encima (la más cercana): cuál y su nombre.
    Heredada(Id, String),
}

impl Proteccion {
    /// Si está protegido, por él o por una carpeta de encima.
    pub fn si(&self) -> bool {
        *self != Self::No
    }
}

/// Algo protegido que afecta a una operación, con su ruta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Protegido {
    /// Archivo o carpeta con la marca.
    pub file_id: Id,
    /// Su ruta (`""`: la carpeta compartida entera).
    pub ruta: String,
    /// Si es una carpeta.
    pub carpeta: bool,
    /// Desde cuándo (ms), si lo dice el registro.
    pub desde_ms: Option<i64>,
}

/// La protección de una entrada.
///
/// # Errors
///
/// Los de SQLite.
pub fn de(conn: &Connection, id: &Id) -> rusqlite::Result<Proteccion> {
    let mut st =
        conn.prepare_cached("SELECT protected, parent_id, name FROM entries WHERE file_id = ?1")?;
    let mut actual = *id;
    for i in 0..4096 {
        let fila: Option<(bool, Option<Vec<u8>>, String)> = st
            .query_row(params![&actual[..]], |f| {
                Ok((f.get(0)?, f.get(1)?, f.get(2)?))
            })
            .optional()?;
        let Some((protegida, padre, nombre)) = fila else {
            break;
        };
        if protegida {
            return Ok(if i == 0 {
                Proteccion::Propia
            } else {
                Proteccion::Heredada(actual, nombre)
            });
        }
        match padre {
            Some(p) => actual = id16(p)?,
            None => break,
        }
    }
    Ok(Proteccion::No)
}

/// Lo que tiene la marca y se ve en la carpeta compartida, por ruta (V-07-E14).
///
/// # Errors
///
/// Los de SQLite.
pub fn lista(conn: &Connection) -> rusqlite::Result<Vec<Protegido>> {
    let marcadas: Vec<(Id, bool)> = conn
        .prepare_cached(
            "SELECT file_id, kind = 'carpeta' FROM entries
              WHERE protected = 1 AND deleted = 0 AND excluded = 0",
        )?
        .query_map([], |f| Ok((id16(f.get(0)?)?, f.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    let mut v = Vec::new();
    for (id, carpeta) in marcadas {
        if !papelera::viva(conn, &id)? {
            continue;
        }
        let Some(ruta) = papelera::ruta_completa(conn, &id)? else {
            continue;
        };
        let desde_ms = conn
            .prepare_cached(
                "SELECT ts FROM log WHERE file_id = ?1 AND action = 'proteger'
                  ORDER BY id DESC LIMIT 1",
            )?
            .query_row(params![&id[..]], |f| f.get(0))
            .optional()?;
        v.push(Protegido {
            file_id: id,
            ruta,
            carpeta,
            desde_ms,
        });
    }
    v.sort_by_cached_key(|p| (crate::nombres::clave(&p.ruta), p.ruta.clone()));
    Ok(v)
}

/// Lo protegido a lo que afectaría borrar, sustituir o mover `cuales`: ellos mismos, la
/// carpeta de encima que los protege y lo que tengan protegido dentro. Vacío: nada, no hace
/// falta confirmar.
///
/// # Errors
///
/// Los de SQLite.
pub fn afectados(conn: &Connection, cuales: &[Id]) -> rusqlite::Result<Vec<Protegido>> {
    let todos = lista(conn)?;
    if todos.is_empty() {
        return Ok(Vec::new());
    }
    let mut rutas = Vec::with_capacity(cuales.len());
    for c in cuales {
        if let Some(r) = papelera::ruta_completa(conn, c)? {
            rutas.push(r);
        }
    }
    Ok(todos
        .into_iter()
        .filter(|p| {
            rutas
                .iter()
                .any(|r| esta_en(r, &p.ruta) || esta_en(&p.ruta, r))
        })
        .collect())
}

/// Si `ruta` es `carpeta` o está dentro de ella.
pub fn esta_en(ruta: &str, carpeta: &str) -> bool {
    carpeta.is_empty()
        || ruta == carpeta
        || ruta
            .strip_prefix(carpeta)
            .is_some_and(|r| r.starts_with('/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dentro_de_una_carpeta() {
        assert!(esta_en("a/b/c.txt", "a/b"));
        assert!(esta_en("a/b", "a/b"));
        assert!(esta_en("a/b", ""));
        assert!(!esta_en("a/bc", "a/b"));
        assert!(!esta_en("a", "a/b"));
    }
}
