//! Esquema de cada clase de base de datos, como lista de migraciones.
//!
//! La versión 1 es, literalmente, el archivo de `docs/esquema/`; cada versión siguiente,
//! un archivo de `docs/esquema/migraciones/` (`<base>-<n>.sql`). Para cambiar el esquema
//! NO se edita ninguno de ellos: se añade una migración nueva al final de la lista, con el
//! número siguiente, y se actualiza `docs/MODELO-DATOS.md`.

use super::Migration;

pub(super) const SPACE: &[Migration] = &[
    Migration {
        version: 1,
        sql: include_str!("../../../docs/esquema/space.sql"),
    },
    // Esquema v1.2 (set I de la fase 0): P-9 de PROTOCOLO.md y lo decidido en el set I.
    Migration {
        version: 2,
        sql: include_str!("../../../docs/esquema/migraciones/space-2.sql"),
    },
    // Esquema v1.4 (set D de la fase 1): entradas ignoradas por una regla (D-54).
    Migration {
        version: 3,
        sql: include_str!("../../../docs/esquema/migraciones/space-3.sql"),
    },
    // Esquema v1.6 (set F de la fase 1): versiones de documentos que se conservan (D-59).
    Migration {
        version: 4,
        sql: include_str!("../../../docs/esquema/migraciones/space-4.sql"),
    },
    // Esquema v1.7 (set G de la fase 1): ráfagas de guardados (D-80).
    Migration {
        version: 5,
        sql: include_str!("../../../docs/esquema/migraciones/space-5.sql"),
    },
    // Esquema v1.8 (set H de la fase 1): «Ahorrar espacio», avisos de archivo grande y marca
    // del diario USN (D-80, D-81).
    Migration {
        version: 6,
        sql: include_str!("../../../docs/esquema/migraciones/space-6.sql"),
    },
    // Esquema v2.0 (set J de la fase 1): clave de nombre de P-14 y nombres que no valen en
    // todos los sistemas (D-84, HU-1.24).
    Migration {
        version: 7,
        sql: include_str!("../../../docs/esquema/migraciones/space-7.sql"),
    },
    // Esquema v2.4 (set P de la fase 1): qué parte del registro es cada ráfaga del freno y su
    // resumen (D-91, HU-1.39).
    Migration {
        version: 8,
        sql: include_str!("../../../docs/esquema/migraciones/space-8.sql"),
    },
    // Esquema v2.5 (set Q de la fase 1): encontrar un elemento por su nombre sin repasar su
    // carpeta (D-92, HU-1.44).
    Migration {
        version: 9,
        sql: include_str!("../../../docs/esquema/migraciones/space-9.sql"),
    },
];

pub(super) const DEVICE: &[Migration] = &[
    Migration {
        version: 1,
        sql: include_str!("../../../docs/esquema/device.sql"),
    },
    // Esquema v1.2 (set I de la fase 0): P-9 de PROTOCOLO.md y lo decidido en el set I.
    Migration {
        version: 2,
        sql: include_str!("../../../docs/esquema/migraciones/device-2.sql"),
    },
    // Esquema v1.3 (set A de la fase 1): la clave de administración se crea al emparejar (D-71).
    Migration {
        version: 3,
        sql: include_str!("../../../docs/esquema/migraciones/device-3.sql"),
    },
];

pub(super) const REPLICA: &[Migration] = &[
    Migration {
        version: 1,
        sql: include_str!("../../../docs/esquema/replica.sql"),
    },
    // Esquema v1.2 (set I de la fase 0): P-9 de PROTOCOLO.md y lo decidido en el set I.
    Migration {
        version: 2,
        sql: include_str!("../../../docs/esquema/migraciones/replica-2.sql"),
    },
];
