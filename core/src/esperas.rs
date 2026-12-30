//! Decir qué ha tardado, **solo en las pruebas** (set Q de la fase 1, HU-1.44).
//!
//! Con la función `fallos` y la variable de entorno `ATM_ESPERAS`, lo que pasa por [`medir`] y
//! tarda medio segundo o más se escribe en la salida, con su hora. Sirve para saber a qué se
//! está esperando cuando el disco del equipo se atasca. Sin la función, no hace nada.

/// Variable de entorno que lo enciende.
pub const VARIABLE: &str = "ATM_ESPERAS";

/// Hace `f` y, si las pruebas lo piden y tarda, lo dice.
#[inline]
pub fn medir<T>(que: impl std::fmt::Display, f: impl FnOnce() -> T) -> T {
    #[cfg(feature = "fallos")]
    {
        use std::sync::OnceLock;
        static ENCENDIDO: OnceLock<bool> = OnceLock::new();
        if *ENCENDIDO.get_or_init(|| std::env::var_os(VARIABLE).is_some()) {
            let t = std::time::Instant::now();
            let r = f();
            let d = t.elapsed();
            if d >= std::time::Duration::from_millis(500) {
                let s = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs())
                    % 86_400;
                eprintln!(
                    "       ⏳ {:02}:{:02}:{:02} UTC · {que}: {:.2} s",
                    s / 3600,
                    s / 60 % 60,
                    s % 60,
                    d.as_secs_f64()
                );
            }
            return r;
        }
    }
    let _ = que;
    f()
}
