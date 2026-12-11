//! Núcleo de Atmosphere: catálogo, almacén de versiones y cola de operaciones.
//!
//! No depende de la interfaz ni de la red, para poder probarse entero por sí solo.
//! Por ahora contiene la creación y migración de las bases de datos (tarea TT-0.12), el
//! prototipo del almacén de versiones por bloques ([`almacen`], TT-0.05) y la
//! carpeta de trabajo común de los tests ([`pruebas`]). Desde la fase 1: la firma de
//! identidad común a todas las plataformas ([`identidad`]) y lo que este equipo sabe de sí
//! mismo ([`equipo`]).

pub mod almacen;
pub mod db;
pub mod equipo;
pub mod identidad;
pub mod pruebas;
