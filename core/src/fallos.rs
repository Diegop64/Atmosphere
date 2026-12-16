//! Muertes del proceso a propósito, **solo en las pruebas** (set G de la fase 1).
//!
//! Con la función `fallos` (que solo activan las dependencias de pruebas de `app`), una
//! operación que pasa por [`punto`]`("restaurar-apartado")` aborta el proceso de verdad si la
//! variable de entorno `ATM_MORIR_EN` vale ese nombre. Así las baterías comprueban que, al
//! volver a abrir, el diario de intenciones lo deja todo bien (`D-69`). Sin la función, no
//! hace nada y no lee el entorno.

/// Variable de entorno con el nombre del punto en el que morir.
pub const VARIABLE: &str = "ATM_MORIR_EN";

/// Si las pruebas lo piden, el proceso muere aquí (`abort`, sin limpiar nada).
#[inline]
pub fn punto(nombre: &str) {
    #[cfg(feature = "fallos")]
    if std::env::var(VARIABLE).as_deref() == Ok(nombre) {
        eprintln!("[fallos] el proceso muere a propósito en «{nombre}»");
        std::process::abort();
    }
    #[cfg(not(feature = "fallos"))]
    let _ = nombre;
}
