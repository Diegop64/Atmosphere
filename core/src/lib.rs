//! Núcleo de Atmosphere: catálogo, almacén de versiones y cola de operaciones.
//!
//! No depende de la interfaz ni de la red, para poder probarse entero por sí solo.
//! Por ahora contiene la creación y migración de las bases de datos (tarea TT-0.12), el
//! prototipo del almacén de versiones por bloques ([`almacen`], TT-0.05) y la
//! carpeta de trabajo común de los tests ([`pruebas`]). Desde la fase 1: la firma de
//! identidad común a todas las plataformas ([`identidad`]) y lo que este equipo sabe de sí
//! mismo ([`equipo`]). Desde el set B: las carpetas compartidas ([`espacio`]), las
//! comprobaciones al elegirlas ([`comprobar`]), la cola con un único escritor ([`cola`]) y
//! el registro encadenado ([`registro`], [`cbor`]).

pub mod actividad;
pub mod almacen;
pub mod anadir;
pub mod buscar;
pub mod categoria;
pub mod cbor;
pub mod coherencia;
pub mod cola;
pub mod comprobar;
pub mod db;
pub mod deshacer;
pub mod diferencias;
pub mod equipo;
pub mod espacio;
pub mod esperas;
pub mod fallos;
pub mod freno;
pub mod identidad;
pub mod indexar;
pub mod nombres;
pub mod papelera;
pub mod pasado;
mod plegado;
pub mod proteccion;
pub mod pruebas;
pub mod puntos;
pub mod reconciliar;
pub mod registro;
pub mod reglas;
pub mod temporales;
