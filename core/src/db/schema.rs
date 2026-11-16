//! Esquema de cada clase de base de datos, como lista de migraciones.
//!
//! La versión 1 es, literalmente, el archivo de `docs/esquema/`. Para cambiar el esquema
//! NO se edita ese archivo: se añade una migración nueva al final de la lista, con el
//! número siguiente, y se actualiza `docs/MODELO-DATOS.md`.

use super::Migration;

pub(super) const SPACE: &[Migration] = &[Migration {
    version: 1,
    sql: include_str!("../../../docs/esquema/space.sql"),
}];

pub(super) const DEVICE: &[Migration] = &[Migration {
    version: 1,
    sql: include_str!("../../../docs/esquema/device.sql"),
}];

pub(super) const REPLICA: &[Migration] = &[Migration {
    version: 1,
    sql: include_str!("../../../docs/esquema/replica.sql"),
}];
