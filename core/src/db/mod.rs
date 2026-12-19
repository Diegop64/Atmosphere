//! Apertura, creación y migración de las bases de datos SQLite.
//!
//! Hay tres clases de base (ver `docs/MODELO-DATOS.md`):
//!
//! - [`DbKind::Space`]: una por carpeta compartida, en el disco de la carpeta.
//! - [`DbKind::Device`]: una por equipo.
//! - [`DbKind::Replica`]: una por carpeta compartida de otro equipo.
//!
//! El esquema de cada una se crea a partir de `docs/esquema/*.sql`, que queda incrustado
//! en el programa al compilar: el documento y el código no pueden desviarse.

mod migrate;
mod schema;

use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;

pub use migrate::{migrate, schema_version, Migration};

/// El mismo `rusqlite` con el que se abren las bases, para que los tests de otros módulos
/// (por ejemplo, la tormenta de TT-0.11 en `platform`) trabajen con ellas sin depender de él
/// por su cuenta.
pub use rusqlite;

/// Clase de base de datos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DbKind {
    /// `space.sqlite`: catálogo, versiones, historial y registro de una carpeta compartida.
    Space,
    /// `device.sqlite`: identidad, equipos emparejados, permisos y cambios pendientes.
    Device,
    /// `replicas/<id>.sqlite`: lista de archivos de una carpeta compartida de otro equipo.
    Replica,
}

impl DbKind {
    /// Migraciones de esta clase de base, de la más antigua a la más nueva.
    pub fn migrations(self) -> &'static [Migration] {
        match self {
            DbKind::Space => schema::SPACE,
            DbKind::Device => schema::DEVICE,
            DbKind::Replica => schema::REPLICA,
        }
    }

    /// Versión de esquema que crea esta versión del programa.
    pub fn latest_version(self) -> u32 {
        self.migrations().last().map_or(0, |m| m.version)
    }
}

/// Errores al abrir o migrar una base de datos.
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    /// Error devuelto por SQLite.
    #[error("error de SQLite: {0}")]
    Sqlite(#[from] rusqlite::Error),

    /// La base la creó una versión más nueva del programa. No se toca.
    #[error(
        "la base de datos tiene el esquema {found} y esta versión de Atmosphere solo conoce \
         hasta el {supported}; actualiza Atmosphere"
    )]
    TooNew {
        /// Versión encontrada en la base.
        found: u32,
        /// Versión más alta que este programa sabe manejar.
        supported: u32,
    },

    /// Tras aplicar una migración quedan filas que no cumplen sus claves foráneas. La
    /// migración se deshace entera.
    #[error("la migración {version} deja filas sin su referencia en la tabla {table}")]
    ForeignKeys {
        /// Migración que lo provocó.
        version: u32,
        /// Primera tabla con una fila que no cuadra.
        table: String,
    },

    /// La lista de migraciones no es 1, 2, 3… Es un error de programación.
    #[error("migraciones mal definidas: se esperaba la versión {expected} y aparece la {found}")]
    BadMigrations {
        /// Versión que tocaba.
        expected: u32,
        /// Versión declarada.
        found: u32,
    },
}

/// Abre la base de datos de `path`, la crea si no existe y la lleva a la última versión.
pub fn open(path: &Path, kind: DbKind) -> Result<Connection, DbError> {
    let mut conn = Connection::open(path)?;
    configure(&conn)?;
    migrate(&mut conn, kind.migrations())?;
    Ok(conn)
}

/// Abre una base que ya existe **solo para leer y sin migrarla** (set F de la fase 1: leer
/// el historial a la vez que el escritor del espacio, o desde una herramienta con la app
/// abierta). Migrar es cosa del escritor; una base más antigua se lee tal cual (las
/// columnas nuevas no se usan al leer) y una más nueva da [`DbError::TooNew`].
pub fn open_lectura(path: &Path, kind: DbKind) -> Result<Connection, DbError> {
    let conn = Connection::open_with_flags(
        path,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    conn.busy_timeout(Duration::from_secs(5))?;
    let supported = kind.latest_version();
    let found = schema_version(&conn)?;
    if found > supported {
        return Err(DbError::TooNew { found, supported });
    }
    Ok(conn)
}

/// Crea una base de datos en memoria con el esquema más reciente. Para pruebas.
pub fn open_in_memory(kind: DbKind) -> Result<Connection, DbError> {
    let mut conn = Connection::open_in_memory()?;
    configure(&conn)?;
    migrate(&mut conn, kind.migrations())?;
    Ok(conn)
}

/// Ajustes de conexión. No se guardan en el archivo (salvo el modo WAL), así que se
/// aplican cada vez que se abre.
pub fn configure(conn: &Connection) -> Result<(), DbError> {
    // WAL: los lectores no bloquean al escritor. En una base en memoria SQLite lo ignora.
    conn.query_row("PRAGMA journal_mode = WAL", [], |row| {
        row.get::<_, String>(0)
    })?;
    // Sin esto SQLite no comprueba las claves foráneas.
    conn.pragma_update(None, "foreign_keys", true)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    funciones(conn)?;
    Ok(())
}

/// Funciones propias que usan las migraciones (set J de la fase 1, migración 7 de
/// `space.sqlite`): `atm_clave(nombre)` es [`crate::nombres::clave`] (P-14) y
/// `atm_problema_nombre(nombre)` es [`crate::nombres::codigo_de_problema`] (o NULL).
fn funciones(conn: &Connection) -> rusqlite::Result<()> {
    use rusqlite::functions::FunctionFlags;
    let flags = FunctionFlags::SQLITE_UTF8 | FunctionFlags::SQLITE_DETERMINISTIC;
    conn.create_scalar_function("atm_clave", 1, flags, |ctx| {
        let n: String = ctx.get(0)?;
        Ok(crate::nombres::clave(&n))
    })?;
    conn.create_scalar_function("atm_problema_nombre", 1, flags, |ctx| {
        let n: String = ctx.get(0)?;
        Ok(crate::nombres::codigo_de_problema(&n))
    })
}

/// Versión del SQLite incluido en el programa (por ejemplo, `3.51.0`).
pub fn sqlite_version() -> &'static str {
    rusqlite::version()
}
