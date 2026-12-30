//! Lo que la ventana pregunta y sale del disco, sin hacerla esperar (HU-1.44, `D-94`).
//!
//! Con el disco ocupado, hasta abrir un archivo puede tardar segundos. Aquí lo lee otro hilo:
//! si contesta pronto, vale lo de ahora; si no, lo último que se supo, y lo nuevo sale al
//! refrescarse.

use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug)]
struct Dentro<T> {
    /// Cuántas veces se ha leído.
    vez: u64,
    ultimo: Option<T>,
    leyendo: bool,
}

/// Una lectura que se repite, con su último resultado.
#[derive(Debug)]
pub(super) struct Fondo<T> {
    dentro: Mutex<Dentro<T>>,
    lista: Condvar,
}

impl<T> Default for Fondo<T> {
    fn default() -> Self {
        Self {
            dentro: Mutex::new(Dentro {
                vez: 0,
                ultimo: None,
                leyendo: false,
            }),
            lista: Condvar::new(),
        }
    }
}

impl<T: Clone + Send + 'static> Fondo<T> {
    /// Lee con `leer` en otro hilo y espera como mucho `espera`. La primera vez espera lo que
    /// haga falta: no hay nada anterior que enseñar. Lo leído es siempre de después de la
    /// llamada, o lo último que se supo.
    pub(super) fn pedir(
        self: &Arc<Self>,
        espera: Duration,
        leer: impl FnOnce() -> T + Send + 'static,
    ) -> Option<T> {
        let hasta = Instant::now() + espera;
        let mut g = self.dentro.lock().ok()?;
        if g.ultimo.is_none() && !g.leyendo {
            drop(g);
            let x = leer();
            let mut g = self.dentro.lock().ok()?;
            g.vez += 1;
            g.ultimo = Some(x.clone());
            return Some(x);
        }
        // La que esté en marcha puede ser de antes de preguntar.
        while g.leyendo {
            let queda = hasta.saturating_duration_since(Instant::now());
            if queda.is_zero() {
                return g.ultimo.clone();
            }
            g = self.lista.wait_timeout(g, queda).ok()?.0;
        }
        g.leyendo = true;
        let falta = g.vez + 1;
        let yo = self.clone();
        let hilo = std::thread::Builder::new()
            .name("atm-fondo".into())
            .spawn(move || {
                let x = std::panic::catch_unwind(std::panic::AssertUnwindSafe(leer)).ok();
                if let Ok(mut g) = yo.dentro.lock() {
                    g.leyendo = false;
                    g.vez += 1;
                    if x.is_some() {
                        g.ultimo = x;
                    }
                }
                yo.lista.notify_all();
            });
        if hilo.is_err() {
            g.leyendo = false;
            return g.ultimo.clone();
        }
        while g.vez < falta {
            let queda = hasta.saturating_duration_since(Instant::now());
            if queda.is_zero() {
                break;
            }
            g = self.lista.wait_timeout(g, queda).ok()?.0;
        }
        g.ultimo.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn da_lo_de_ahora_y_si_tarda_lo_ultimo_que_se_supo() {
        let f = Arc::new(Fondo::default());
        let poco = Duration::from_millis(50);
        let mucho = Duration::from_secs(20);
        assert_eq!(f.pedir(poco, || 1), Some(1));
        assert_eq!(f.pedir(mucho, || 2), Some(2));
        // Una lectura que no acaba: la ventana no la espera, ni ella ni las siguientes.
        let (suelta, atascada) = mpsc::channel::<()>();
        let t = Instant::now();
        assert_eq!(
            f.pedir(poco, move || {
                let _ = atascada.recv();
                3
            }),
            Some(2)
        );
        assert_eq!(f.pedir(poco, || 4), Some(2));
        assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
        // Cuando el disco vuelve, otra vez lo de ahora.
        drop(suelta);
        assert_eq!(f.pedir(mucho, || 5), Some(5));
        // Un fallo al leer no la deja atascada.
        assert_eq!(f.pedir(mucho, || panic!("a propósito")), Some(5));
        assert_eq!(f.pedir(mucho, || 6), Some(6));
    }
}
