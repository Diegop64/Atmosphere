//! Cuándo se mira cada ruta que cambió en el disco (ARQ 6.5; set E y set G de la fase 1:
//! HU-1.12, HU-1.25, `D-80`). Lógica pura, sin disco ni hilos, para poder probarla con
//! tiempos inventados.
//!
//! - Una ruta está **lista** cuando lleva [`VENTANA`] (2 s) sin avisos y su fecha en el disco
//!   no es de hace menos de 2 s (sin avisos del sistema, como en las lecturas completas, la
//!   fecha es lo que dice si se sigue escribiendo).
//! - Si no se queda quieta nunca, se mira igualmente **una vez por minuto** (lo último que
//!   tenga): un archivo que no deja de cambiar no se queda sin versión.
//! - **Ráfagas (`D-80`):** cada vez que una ruta se queda quieta tras cambiar cuenta como un
//!   guardado. Si lleva más de `umbral` guardados en el último minuto, la siguiente versión
//!   espera a que pase un minuto desde la anterior: mientras dure la ráfaga, una versión por
//!   minuto (la última). Con umbral 0, nunca se agrupa.
//! - Si la ráfaga, o los cambios sin parar, duran más de [`SIN_PARAR`] (5 min), la ruta pasa
//!   a «cambia sin parar» (HU-1.25) hasta que se calma.
//! - Una ruta que no se pudo leer (cambiaba o la tenía otro programa) se reintenta cada vez
//!   más espaciado (2, 4, 8, 16 y 30 s), sin rendirse; si la tenía otro programa, pasa a «en
//!   uso» (HU-1.25).

use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};

/// Tiempo sin avisos que tiene que llevar una ruta para mirarla (ARQ 6.5).
pub const VENTANA: Duration = Duration::from_secs(2);
/// El minuto de las ráfagas y de lo que no deja de cambiar (`D-80`).
pub const MINUTO: Duration = Duration::from_secs(60);
/// A partir de aquí, «cambia sin parar» (ARQ 6.5, HU-1.25).
pub const SIN_PARAR: Duration = Duration::from_secs(5 * 60);
/// El reintento más espaciado.
const REINTENTO_MAX: Duration = Duration::from_secs(30);
/// Una ruta sin nada pendiente se olvida pasado esto (ya no puede contar para una ráfaga).
const OLVIDO: Duration = Duration::from_secs(120);

/// Qué pasó al mirar una ruta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mirada {
    /// Hecho: `true` si dejó una versión nueva.
    Hecha(bool),
    /// Cambiaba mientras se leía: otra vez más tarde.
    Reintentar,
    /// La tenía otro programa: otra vez más tarde, y «en uso».
    EnUso,
}

#[derive(Debug)]
struct Seguimiento {
    pendiente: bool,
    /// Último aviso.
    ultimo: Instant,
    /// Desde cuándo cambia sin quedarse quieta.
    primero: Instant,
    intentos: u32,
    no_antes: Option<Instant>,
    /// Guardados del último minuto (cada vez que se quedó quieta tras cambiar).
    guardados: VecDeque<Instant>,
    /// Si el último cambio ya contó como guardado.
    contado: bool,
    /// La última versión.
    ultima_version: Option<Instant>,
    /// Desde cuándo está en ráfaga o sin quedarse quieta.
    modo_desde: Option<Instant>,
    /// Lo que se mira ahora va por la ráfaga o por no quedarse quieta.
    por_ritmo: bool,
    sin_parar: bool,
    en_uso: bool,
    /// Lo último que pasó (para olvidarla).
    tocado: Instant,
}

impl Seguimiento {
    fn nuevo(t: Instant) -> Self {
        Seguimiento {
            pendiente: false,
            ultimo: t,
            primero: t,
            intentos: 0,
            no_antes: None,
            guardados: VecDeque::new(),
            contado: false,
            ultima_version: None,
            modo_desde: None,
            por_ritmo: false,
            sin_parar: false,
            en_uso: false,
            tocado: t,
        }
    }

    fn podar(&mut self, t: Instant) {
        while self
            .guardados
            .front()
            .is_some_and(|v| t.saturating_duration_since(*v) >= MINUTO)
        {
            self.guardados.pop_front();
        }
    }
}

/// El estado de todas las rutas de una carpeta.
#[derive(Debug, Default)]
pub struct Ritmo {
    rutas: HashMap<String, Seguimiento>,
    /// Estados que hay que poner en `disk_state`: (ruta, estado).
    marcas: Vec<(String, &'static str)>,
}

fn reintento(intentos: u32) -> Duration {
    // 2, 4, 8, 16 y 30 s.
    VENTANA
        .saturating_mul(1 << intentos.saturating_sub(1).min(4))
        .min(REINTENTO_MAX)
}

impl Ritmo {
    /// Un aviso del sistema de que la ruta cambió.
    pub fn aviso(&mut self, ruta: &str, t: Instant) {
        let s = self
            .rutas
            .entry(ruta.to_string())
            .or_insert_with(|| Seguimiento::nuevo(t));
        if !s.pendiente {
            s.pendiente = true;
            s.primero = t;
            s.intentos = 0;
        }
        s.ultimo = t;
        s.contado = false;
        s.tocado = t;
    }

    /// Una lectura completa la ha encontrado cambiada: lo que encuentra lleva tiempo quieto
    /// (si no, lo dirá su fecha), así que no espera la ventana. Si ya estaba pendiente, no
    /// cambia nada.
    pub fn encontrada(&mut self, ruta: &str, t: Instant) {
        if self.rutas.get(ruta).is_some_and(|s| s.pendiente) {
            return;
        }
        self.aviso(ruta, t.checked_sub(VENTANA).unwrap_or(t));
        if let Some(s) = self.rutas.get_mut(ruta) {
            s.tocado = t;
        }
    }

    /// Rutas pendientes (esperando ventana, turno o reintento).
    pub fn pendientes(&self) -> usize {
        self.rutas.values().filter(|s| s.pendiente).count()
    }

    /// Las rutas que hay que mirar ya. `umbral(ruta)` es el de las ráfagas (0: nunca
    /// agrupar); `escribiendo(ruta)` dice si su fecha en el disco es de hace menos de 2 s.
    pub fn listas(
        &mut self,
        t: Instant,
        umbral: &dyn Fn(&str) -> u32,
        escribiendo: &dyn Fn(&str) -> bool,
    ) -> Vec<String> {
        let mut v = Vec::new();
        for (ruta, s) in &mut self.rutas {
            if !s.pendiente {
                continue;
            }
            let quieta = t.saturating_duration_since(s.ultimo) >= VENTANA;
            if quieta && !s.contado {
                if s.intentos == 0 && escribiendo(ruta) {
                    // Sin avisos, pero se sigue escribiendo: como un aviso nuevo.
                    s.ultimo = t;
                    continue;
                }
                s.guardados.push_back(t);
                s.contado = true;
            }
            if s.no_antes.is_some_and(|n| t < n) {
                continue;
            }
            let continua = !quieta && t.saturating_duration_since(s.primero) >= MINUTO;
            if !quieta && !continua {
                continue;
            }
            s.podar(t);
            let n = umbral(ruta);
            let rafaga = n > 0 && s.guardados.len() > n as usize;
            s.por_ritmo = continua || rafaga;
            if rafaga {
                // Ráfaga: la siguiente versión, un minuto después de la anterior.
                s.modo_desde.get_or_insert(t);
                if let Some(u) = s.ultima_version {
                    if t < u + MINUTO {
                        s.no_antes = Some(u + MINUTO);
                        continue;
                    }
                }
            }
            if continua {
                s.modo_desde.get_or_insert(s.primero);
                // La siguiente mirada sin quedarse quieta, dentro de un minuto.
                s.primero = t;
            }
            v.push(ruta.clone());
        }
        v.sort();
        v
    }

    /// Lo que pasó al mirar una ruta que dio [`Ritmo::listas`].
    pub fn mirada(&mut self, ruta: &str, m: Mirada, t: Instant) {
        let Some(s) = self.rutas.get_mut(ruta) else {
            return;
        };
        s.tocado = t;
        match m {
            Mirada::Hecha(version) => {
                if version {
                    s.ultima_version = Some(t);
                }
                s.no_antes = None;
                s.intentos = 0;
                // Si llegó otro aviso mientras se miraba, sigue pendiente.
                s.pendiente = s.por_ritmo && s.ultimo > t.checked_sub(VENTANA).unwrap_or(t);
                if s.por_ritmo {
                    // Sigue la ráfaga o los cambios: el escritor ha puesto el estado a «ok»;
                    // si ya era «cambia sin parar», se vuelve a poner.
                    if s.sin_parar {
                        self.marcas.push((ruta.to_string(), "cambia_sin_parar"));
                    }
                } else {
                    s.modo_desde = None;
                    s.sin_parar = false;
                }
                s.en_uso = false;
            }
            Mirada::Reintentar | Mirada::EnUso => {
                s.intentos += 1;
                s.no_antes = Some(t + reintento(s.intentos));
                if s.por_ritmo {
                    // Era la mirada del minuto y no se pudo: se repite en cuanto toque, sin
                    // esperar otro minuto.
                    s.primero = t.checked_sub(MINUTO).unwrap_or(s.primero);
                }
                if m == Mirada::EnUso && !s.en_uso {
                    s.en_uso = true;
                    self.marcas.push((ruta.to_string(), "en_uso"));
                }
            }
        }
    }

    /// Los estados que hay que poner en `disk_state` (y olvida lo viejo): «cambia sin parar»
    /// para lo que lleva más de 5 minutos en ráfaga o sin quedarse quieto, «en uso» para lo
    /// que tiene otro programa.
    pub fn marcas(&mut self, t: Instant) -> Vec<(String, &'static str)> {
        for (ruta, s) in &mut self.rutas {
            if let Some(d) = s.modo_desde {
                if !s.sin_parar && t.saturating_duration_since(d) >= SIN_PARAR {
                    s.sin_parar = true;
                    self.marcas.push((ruta.clone(), "cambia_sin_parar"));
                }
            }
        }
        self.rutas.retain(|_, s| {
            s.pendiente || s.modo_desde.is_some() || t.saturating_duration_since(s.tocado) < OLVIDO
        });
        std::mem::take(&mut self.marcas)
    }

    /// Si una ruta está marcada «cambia sin parar».
    #[cfg(test)]
    pub fn sin_parar(&self, ruta: &str) -> bool {
        self.rutas.get(ruta).is_some_and(|s| s.sin_parar)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: Duration = Duration::from_secs(1);

    fn nunca(_: &str) -> bool {
        false
    }

    fn cinco(_: &str) -> u32 {
        5
    }

    #[test]
    fn un_guardado_normal_tras_la_ventana() {
        let t0 = Instant::now();
        let mut r = Ritmo::default();
        r.aviso("a.txt", t0);
        assert!(r.listas(t0 + S, &cinco, &nunca).is_empty());
        assert_eq!(r.listas(t0 + 2 * S, &cinco, &nunca), ["a.txt"]);
        r.mirada("a.txt", Mirada::Hecha(true), t0 + 2 * S);
        assert_eq!(r.pendientes(), 0);
    }

    #[test]
    fn se_sigue_escribiendo_aunque_no_haya_avisos() {
        let t0 = Instant::now();
        let mut r = Ritmo::default();
        r.encontrada("log.txt", t0);
        assert!(
            r.listas(t0, &cinco, &|_| true).is_empty(),
            "su fecha es reciente"
        );
        assert_eq!(r.listas(t0 + 2 * S, &cinco, &nunca), ["log.txt"]);
    }

    #[test]
    fn rafaga_de_guardados_una_version_por_minuto() {
        let t0 = Instant::now();
        let mut r = Ritmo::default();
        let mut versiones = Vec::new();
        // Un guardado cada 5 s durante 3 minutos.
        let mut t = t0;
        while t < t0 + 180 * S {
            r.aviso("doc.txt", t);
            for paso in 0..5 {
                let ahora = t + paso * S;
                for x in r.listas(ahora, &cinco, &nunca) {
                    r.mirada(&x, Mirada::Hecha(true), ahora);
                    versiones.push(ahora.duration_since(t0).as_secs());
                }
            }
            t += 5 * S;
        }
        // Las 5 primeras, una por guardado; después, una por minuto.
        assert_eq!(&versiones[..5], &[2, 7, 12, 17, 22]);
        assert_eq!(&versiones[5..], &[82, 142], "{versiones:?}");
        assert!(r.marcas(t).is_empty(), "menos de 5 minutos");
    }

    #[test]
    fn con_umbral_0_no_se_agrupa() {
        let t0 = Instant::now();
        let mut r = Ritmo::default();
        let mut n = 0;
        for i in 0..20u32 {
            let t = t0 + i * 5 * S;
            r.aviso("a", t);
            let ahora = t + 2 * S;
            for x in r.listas(ahora, &|_| 0, &nunca) {
                r.mirada(&x, Mirada::Hecha(true), ahora);
                n += 1;
            }
        }
        assert_eq!(n, 20);
    }

    #[test]
    fn sin_quedarse_quieto_una_por_minuto_y_a_los_5_minutos_cambia_sin_parar() {
        let t0 = Instant::now();
        let mut r = Ritmo::default();
        let mut miradas = Vec::new();
        let mut marcas = Vec::new();
        // Un aviso cada medio segundo durante 6 minutos.
        let mut t = t0;
        while t < t0 + 360 * S {
            r.aviso("descarga.bin", t);
            for x in r.listas(t, &cinco, &nunca) {
                r.mirada(&x, Mirada::Hecha(true), t);
                miradas.push(t.duration_since(t0).as_secs());
            }
            for (ruta, m) in r.marcas(t) {
                marcas.push((ruta, m, t.duration_since(t0).as_secs()));
            }
            t += Duration::from_millis(500);
        }
        assert_eq!(miradas, [60, 120, 180, 240, 300]);
        assert_eq!(
            marcas[0],
            ("descarga.bin".to_string(), "cambia_sin_parar", 300)
        );
        assert!(r.sin_parar("descarga.bin"));
        // Se calma: una mirada quieta lo devuelve a la normalidad.
        let fin = t + 3 * S;
        assert_eq!(r.listas(fin, &cinco, &nunca), ["descarga.bin"]);
        r.mirada("descarga.bin", Mirada::Hecha(true), fin);
        assert!(!r.sin_parar("descarga.bin"));
    }

    #[test]
    fn en_uso_se_reintenta_cada_vez_mas_espaciado() {
        let t0 = Instant::now();
        let mut r = Ritmo::default();
        r.aviso("a.docx", t0);
        let mut t = t0 + 2 * S;
        let mut intentos = Vec::new();
        let mut marcas = 0;
        while t < t0 + 120 * S {
            for x in r.listas(t, &cinco, &nunca) {
                r.mirada(&x, Mirada::EnUso, t);
                intentos.push(t.duration_since(t0).as_secs());
            }
            marcas += r.marcas(t).len();
            t += S;
        }
        assert_eq!(intentos, [2, 4, 8, 16, 32, 62, 92]);
        // La mirada del minuto que no se puede leer se repite enseguida.
        let mut r = Ritmo::default();
        let mut t = t0;
        let mut miradas = Vec::new();
        while t < t0 + 70 * S {
            r.aviso("x", t);
            for x in r.listas(t, &cinco, &nunca) {
                let primera = miradas.is_empty();
                miradas.push(t.duration_since(t0).as_secs());
                r.mirada(
                    &x,
                    if primera {
                        Mirada::Reintentar
                    } else {
                        Mirada::Hecha(true)
                    },
                    t,
                );
            }
            t += Duration::from_millis(500);
        }
        assert_eq!(miradas, [60, 62]);
        assert_eq!(marcas, 1, "«en uso» una vez");
        assert_eq!(r.pendientes(), 1, "no se rinde");
    }
}
