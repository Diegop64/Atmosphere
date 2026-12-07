//! Migraciones numeradas.
//!
//! La versión del esquema se guarda en `PRAGMA user_version`. Cada migración se aplica
//! dentro de una transacción junto con su número de versión: o se aplica entera, o la
//! base queda exactamente como estaba.
//!
//! Mientras se migra, las claves foráneas están desactivadas, como pide SQLite para rehacer
//! una tabla (crear la nueva, copiar, borrar la vieja y renombrar), y antes de confirmar se
//! comprueban todas con `PRAGMA foreign_key_check`: si alguna fila no cuadra, la migración
//! se deshace entera ([`DbError::ForeignKeys`]). Al terminar se dejan como estaban.

use rusqlite::{Connection, TransactionBehavior};

use super::DbError;

/// Un paso de esquema: lleva la base de la versión `version - 1` a `version`.
#[derive(Debug, Clone, Copy)]
pub struct Migration {
    /// Versión en la que queda la base tras aplicarla. Empiezan en 1 y son consecutivas.
    pub version: u32,
    /// Sentencias SQL. Las líneas `PRAGMA` se ignoran (ver [`without_pragmas`]).
    pub sql: &'static str,
}

/// Versión de esquema de una base. Una base recién creada devuelve 0.
pub fn schema_version(conn: &Connection) -> Result<u32, DbError> {
    Ok(conn.pragma_query_value(None, "user_version", |row| row.get(0))?)
}

/// Aplica las migraciones pendientes y devuelve la versión final.
///
/// - Si la base ya está al día, no hace nada.
/// - Si la base es más nueva que la última migración conocida, devuelve
///   [`DbError::TooNew`] sin tocarla.
pub fn migrate(conn: &mut Connection, migrations: &[Migration]) -> Result<u32, DbError> {
    for (expected, migration) in (1u32..).zip(migrations) {
        if migration.version != expected {
            return Err(DbError::BadMigrations {
                expected,
                found: migration.version,
            });
        }
    }
    let supported = migrations.last().map_or(0, |m| m.version);
    let current = schema_version(conn)?;
    if current > supported {
        return Err(DbError::TooNew {
            found: current,
            supported,
        });
    }
    if current == supported {
        return Ok(supported);
    }
    // `foreign_keys` no se puede cambiar dentro de una transacción: se apaga antes y se
    // restaura después, también si la migración falla.
    let fk: bool = conn.pragma_query_value(None, "foreign_keys", |row| row.get(0))?;
    conn.pragma_update(None, "foreign_keys", false)?;
    let resultado = apply(conn, migrations, current);
    conn.pragma_update(None, "foreign_keys", fk)?;
    resultado?;
    Ok(supported)
}

fn apply(conn: &mut Connection, migrations: &[Migration], current: u32) -> Result<(), DbError> {
    for migration in migrations.iter().filter(|m| m.version > current) {
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        tx.execute_batch(&without_pragmas(migration.sql))?;
        let violation: Option<String> = tx
            .prepare("PRAGMA foreign_key_check")?
            .query_map([], |row| row.get::<_, String>(0))?
            .next()
            .transpose()?;
        if let Some(table) = violation {
            // Al soltar `tx` sin confirmar, todo lo de esta migración se deshace.
            return Err(DbError::ForeignKeys {
                version: migration.version,
                table,
            });
        }
        tx.pragma_update(None, "user_version", migration.version)?;
        tx.commit()?;
    }
    Ok(())
}

/// Quita las líneas `PRAGMA` de un guion SQL.
///
/// Los archivos de `docs/esquema/` empiezan con tres: `journal_mode` y `foreign_keys`,
/// que son ajustes de conexión y los pone [`super::configure`] (cambiar el modo de diario
/// dentro de una transacción es un error); y `user_version`, que lo fija [`migrate`].
fn without_pragmas(sql: &str) -> String {
    sql.lines()
        .filter(|line| {
            !line
                .trim_start()
                .to_ascii_uppercase()
                .starts_with("PRAGMA ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quita_solo_las_lineas_pragma() {
        let sql = "PRAGMA journal_mode = WAL;\n  pragma foreign_keys = ON;\nCREATE TABLE t (a);\n-- PRAGMA en un comentario\n";
        let limpio = without_pragmas(sql);
        assert_eq!(limpio, "CREATE TABLE t (a);\n-- PRAGMA en un comentario");
    }

    #[test]
    fn rechaza_versiones_no_consecutivas() {
        let mut conn = Connection::open_in_memory().unwrap();
        let malas = [
            Migration {
                version: 1,
                sql: "",
            },
            Migration {
                version: 3,
                sql: "",
            },
        ];
        let err = migrate(&mut conn, &malas).unwrap_err();
        assert!(matches!(
            err,
            DbError::BadMigrations {
                expected: 2,
                found: 3
            }
        ));
    }
}
