//! Núcleo de Atmosphere: catálogo, almacén de versiones y cola de operaciones.
//!
//! No depende de la interfaz ni de la red, para poder probarse entero por sí solo.
//! Por ahora contiene la creación y migración de las bases de datos (tarea TT-0.12).

pub mod db;
