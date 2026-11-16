//! Lo específico de cada sistema operativo: almacén de claves, vigilancia de carpetas,
//! operaciones de disco, antivirus del sistema y rutas.
//!
//! Por ahora solo contiene la prueba de concepto del análisis con Microsoft Defender
//! (TT-0.09). Las de disco y claves son los sets C y E de la fase 0.

pub mod defender;
