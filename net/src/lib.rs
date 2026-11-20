//! Red: identidad del equipo, emparejamiento, transporte cifrado y descubrimiento.
//!
//! Por ahora contiene las pruebas de concepto del set F de la fase 0 (TT-0.07, TT-0.08;
//! arquitectura, secciones 7.6, 9.2 y 9.3). El módulo de verdad empieza en la fase 2.
//!
//! - [`cpace`]: intercambio de claves con el código de 8 dígitos (borrador CFRG 21).
//! - [`identidad`]: clave de identidad P-256 y certificados de conexión de 24 h.
//! - [`tls`]: TLS 1.3 mutuo con identidad fijada (o, al emparejar, sin fijar todavía).
//! - [`canal`]: varios flujos multiplexados sobre una conexión.
//! - [`emparejamiento`]: CPace atado al canal TLS, con confirmación en ambos sentidos.
//! - [`velocidad`]: medida de caudal y latencia (herramienta de la prueba de concepto).

pub mod canal;
pub mod cpace;
pub mod emparejamiento;
pub mod identidad;
pub mod tls;
pub mod velocidad;

/// Errores de red.
#[derive(Debug, thiserror::Error)]
pub enum ErrorRed {
    /// Error de entrada/salida (conexión cortada, puerto ocupado…).
    #[error("entrada/salida: {0}")]
    Io(#[from] std::io::Error),
    /// Error de TLS (saludo rechazado, certificado no aceptado…).
    #[error("TLS: {0}")]
    Tls(#[from] rustls::Error),
    /// Error al crear un certificado.
    #[error("certificado: {0}")]
    Certificado(String),
    /// Error de firma con la clave de identidad.
    #[error("firma: {0}")]
    Firma(String),
    /// Error de la multiplexación de flujos.
    #[error("flujos: {0}")]
    Flujos(String),
    /// El otro equipo no siguió el protocolo (mensaje inesperado, demasiado largo…).
    #[error("protocolo: {0}")]
    Protocolo(String),
    /// El emparejamiento falló.
    #[error("emparejamiento: {0}")]
    Emparejamiento(#[from] emparejamiento::FalloEmparejamiento),
    /// Se agotó el tiempo.
    #[error("tiempo agotado: {0}")]
    Tiempo(&'static str),
}
