//! Aviso y cierre por inactividad (HU-1.49; ARQ 6.13; `D-48`, `D-97`; A-41).
//!
//! De fábrica, la app no se cierra nunca sola. Si se activa en Ajustes: con la ventana cerrada
//! y sin nada que hacer, avisa a los 5 minutos y se cierra a los 20.
//!
//! - **Inactiva** es, a la vez: sin ventana, sin tareas ni restauraciones en espera y sin
//!   cambios en las carpetas compartidas. Lo que sea empieza la cuenta de nuevo.
//! - **Nunca se cierra sin haber avisado.** Si no se puede enseñar la notificación, sigue
//!   abierta. Y desde el aviso pasa siempre todo el plazo, aunque se cambien los minutos.
//! - **Cuenta el tiempo despierto.** Con el equipo suspendido nadie mira: al volver, la cuenta
//!   sigue donde estaba.
//!
//! Aquí se decide; la notificación y cerrar son de `lib.rs`.

use std::time::{Duration, Instant};

use atmosphere_core::equipo::{TiemposInactividad, MAX_MINUTOS_INACTIVA};
use atmosphere_core::espacio::ahora_ms;
use serde::Serialize;

use super::espacios::InfoEspacio;
use super::marco::en_marcha;
use super::{texto, Nucleo, Resultado};

/// Lo más que cuenta de una vez. Se mira cada 2 s: un salto mayor es que el equipo ha estado
/// suspendido o muy cargado, y no cuenta como tiempo sin hacer nada.
const SALTO: Duration = Duration::from_secs(10);

/// Lo que se enseña en Ajustes (V-13-E11).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct InactividadVista {
    /// `false`: no cerrar nunca.
    pub activo: bool,
    /// Minutos para avisar.
    pub avisar: u32,
    /// Minutos para cerrarse.
    pub cerrar: u32,
    /// El mayor número de minutos que vale.
    pub maximo: u32,
}

impl From<TiemposInactividad> for InactividadVista {
    fn from(t: TiemposInactividad) -> Self {
        Self {
            activo: t.activo,
            avisar: t.avisar,
            cerrar: t.cerrar,
            maximo: MAX_MINUTOS_INACTIVA,
        }
    }
}

/// Lo que hay que hacer ahora.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PasoInactividad {
    /// Nada.
    Nada,
    /// Enseñar el aviso A-41. Si se consigue, decirlo con [`Inactividad::avisado`].
    Avisar {
        /// Primera línea.
        titulo: String,
        /// El resto.
        texto: String,
    },
    /// Ya no está inactiva: quitar el aviso.
    Retirar,
    /// Cerrarse.
    Cerrar,
}

/// Lo que cambia cuando pasa algo en una carpeta compartida.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Huella {
    id: String,
    estado: &'static str,
    grupos: u64,
    /// Avisos del disco que se perdieron: también es que había cambios.
    desbordes: u64,
}

/// La cuenta.
#[derive(Debug, Default)]
pub struct Inactividad {
    quieta: Duration,
    /// La última vez que se miró y ya estaba inactiva: solo cuenta lo que pasa entre dos de
    /// estas, para no cerrarse nunca antes de tiempo.
    mirada: Option<Instant>,
    huella: Vec<Huella>,
    /// Lo que llevaba quieta cuando se avisó.
    avisada: Option<Duration>,
    /// Lo que falta para cerrarse, si se ha avisado.
    falta: Option<Duration>,
}

fn minutos(n: u32) -> Duration {
    Duration::from_secs(u64::from(n) * 60)
}

/// «1 minuto», «15 minutos».
fn en_minutos(n: u64) -> String {
    if n == 1 {
        "1 minuto".into()
    } else {
        format!("{n} minutos")
    }
}

impl Inactividad {
    /// El aviso se ha enseñado: desde aquí cuenta lo que queda.
    pub fn avisado(&mut self) {
        self.avisada = Some(self.quieta);
    }

    /// «Seguir abierta»: la cuenta empieza de nuevo.
    pub fn seguir(&mut self) {
        self.quieta = Duration::ZERO;
        self.mirada = None;
        self.avisada = None;
        self.falta = None;
    }

    /// Lo que dice el icono de junto al reloj si se va a cerrar.
    pub fn texto_icono(&self) -> Option<String> {
        let falta = self.falta?;
        Some(format!(
            "Atmosphere: se cerrará en {} por inactividad",
            en_minutos(falta.as_secs().div_ceil(60).max(1))
        ))
    }

    /// Cuánto lleva sin hacer nada.
    pub fn quieta(&self) -> Duration {
        self.quieta
    }

    /// Si hay algo en marcha o ha cambiado algo desde la última vez que se miró.
    fn con_actividad(&mut self, espacios: &[InfoEspacio]) -> bool {
        let huella: Vec<Huella> = espacios
            .iter()
            .map(|e| Huella {
                id: e.id.clone(),
                estado: e.estado,
                grupos: e.vigilancia.grupos,
                desbordes: e.vigilancia.desbordes,
            })
            .collect();
        let cambia = huella != self.huella;
        self.huella = huella;
        cambia
            || espacios.iter().any(|e| !e.restauraciones.is_empty())
            || !en_marcha(espacios).is_empty()
    }

    /// Cuenta y dice qué hacer. Se llama cada poco. `ocupada`: no está inactiva.
    fn contar(
        &mut self,
        ahora: Instant,
        ocupada: bool,
        tiempos: TiemposInactividad,
        puede_avisar: bool,
    ) -> PasoInactividad {
        if ocupada || !tiempos.activo {
            let habia = self.avisada.is_some();
            self.seguir();
            return if habia {
                PasoInactividad::Retirar
            } else {
                PasoInactividad::Nada
            };
        }
        let pasado = self
            .mirada
            .map_or(Duration::ZERO, |m| ahora.saturating_duration_since(m));
        self.mirada = Some(ahora);
        self.quieta += pasado.min(SALTO);
        let plazo = minutos(tiempos.cerrar.saturating_sub(tiempos.avisar));
        if let Some(desde) = self.avisada {
            let falta = (desde + plazo).saturating_sub(self.quieta);
            self.falta = Some(falta);
            return if falta.is_zero() {
                PasoInactividad::Cerrar
            } else {
                PasoInactividad::Nada
            };
        }
        if self.quieta < minutos(tiempos.avisar) || !puede_avisar {
            return PasoInactividad::Nada;
        }
        PasoInactividad::Avisar {
            titulo: format!(
                "Atmosphere lleva {} sin actividad.",
                en_minutos(self.quieta.as_secs() / 60)
            ),
            texto: format!(
                "Se cerrará en {}. Cerrada no guarda cada versión: al abrirla recoge cómo haya \
                 quedado todo.",
                en_minutos(plazo.as_secs() / 60)
            ),
        }
    }
}

impl Nucleo {
    /// El cierre por inactividad, para Ajustes.
    ///
    /// # Errors
    ///
    /// Los de `device.sqlite`.
    pub fn inactividad(&self) -> Resultado<InactividadVista> {
        self.con_equipo(|e| e.inactividad().map_err(texto))
            .map(InactividadVista::from)
    }

    /// Cambia el cierre por inactividad. Vale al momento.
    ///
    /// # Errors
    ///
    /// Si los minutos no tienen sentido, en palabras, o los de `device.sqlite`.
    pub fn poner_inactividad(
        &self,
        activo: bool,
        avisar: u32,
        cerrar: u32,
    ) -> Resultado<InactividadVista> {
        let t = TiemposInactividad {
            activo,
            avisar,
            cerrar,
        };
        if !t.validos() {
            return Err(if avisar < 1 {
                "El aviso tiene que esperar al menos 1 minuto.".into()
            } else if cerrar > MAX_MINUTOS_INACTIVA {
                format!("Como mucho, {MAX_MINUTOS_INACTIVA} minutos (un día).")
            } else {
                "El cierre tiene que ir después del aviso.".into()
            });
        }
        self.con_equipo(|e| {
            e.poner_inactividad(t).map_err(texto)?;
            e.inactividad().map_err(texto)
        })
        .map(InactividadVista::from)
    }

    /// Una mirada de la cuenta de inactividad. Se llama cada poco.
    pub fn mirar_inactividad(
        &self,
        cuenta: &mut Inactividad,
        ventana: bool,
        espacios: &[InfoEspacio],
        puede_avisar: bool,
    ) -> PasoInactividad {
        // Sin saber los ajustes, no se cierra.
        let t = self
            .con_equipo(|e| e.inactividad().map_err(texto))
            .unwrap_or_default();
        let ocupada = cuenta.con_actividad(espacios) || ventana;
        cuenta.contar(Instant::now(), ocupada, t, puede_avisar)
    }

    /// Se va a cerrar sola: se dirá al abrirla.
    pub fn cerrada_por_inactividad(&self) {
        let _ = self.con_equipo(|e| e.apuntar_cierre_por_inactividad(ahora_ms()).map_err(texto));
    }

    /// Cuándo se cerró sola la última vez, si no se ha dicho todavía.
    ///
    /// # Errors
    ///
    /// Los de `device.sqlite`.
    pub fn tomar_cierre_por_inactividad(&self) -> Resultado<Option<i64>> {
        self.con_equipo(|e| e.tomar_cierre_por_inactividad().map_err(texto))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DE_FABRICA: TiemposInactividad = TiemposInactividad {
        activo: true,
        avisar: 5,
        cerrar: 20,
    };

    /// Un reloj que se mueve a mano.
    struct Caso {
        c: Inactividad,
        ahora: Instant,
        t: TiemposInactividad,
        puede: bool,
    }

    impl Caso {
        fn nuevo(t: TiemposInactividad) -> Self {
            let mut x = Self {
                c: Inactividad::default(),
                ahora: Instant::now(),
                t,
                puede: true,
            };
            assert_eq!(x.una(false), PasoInactividad::Nada);
            x
        }

        fn una(&mut self, ocupada: bool) -> PasoInactividad {
            self.c.contar(self.ahora, ocupada, self.t, self.puede)
        }

        /// Pasan `s` segundos sin nada que hacer, mirando cada 2. Da lo primero que hay que
        /// hacer y a los cuántos.
        fn quieta(&mut self, s: u64) -> Option<(u64, PasoInactividad)> {
            for k in 1..=s / 2 {
                self.ahora += Duration::from_secs(2);
                let p = self.una(false);
                if p != PasoInactividad::Nada {
                    return Some((k * 2, p));
                }
            }
            None
        }
    }

    fn avisa(p: Option<(u64, PasoInactividad)>, a_los: u64) -> (String, String) {
        match p {
            Some((s, PasoInactividad::Avisar { titulo, texto })) if s == a_los => (titulo, texto),
            x => panic!("no avisa a los {a_los}: {x:?}"),
        }
    }

    #[test]
    fn hu149_avisa_a_los_5_y_cierra_a_los_20() {
        let mut x = Caso::nuevo(DE_FABRICA);
        let (titulo, texto) = avisa(x.quieta(3600), 300);
        assert_eq!(titulo, "Atmosphere lleva 5 minutos sin actividad.");
        assert!(texto.starts_with("Se cerrará en 15 minutos."), "{texto}");
        assert_eq!(x.c.texto_icono(), None, "aún no se ha enseñado");
        x.c.avisado();
        assert_eq!(x.quieta(60), None);
        assert_eq!(
            x.c.texto_icono().unwrap(),
            "Atmosphere: se cerrará en 14 minutos por inactividad"
        );
        assert_eq!(x.quieta(3600), Some((840, PasoInactividad::Cerrar)));
    }

    #[test]
    fn hu149_cualquier_actividad_empieza_de_nuevo() {
        let mut x = Caso::nuevo(DE_FABRICA);
        assert_eq!(x.quieta(298), None);
        assert_eq!(x.una(true), PasoInactividad::Nada);
        // La actividad acabó en algún momento antes de la mirada siguiente: cuenta desde ahí.
        avisa(x.quieta(3600), 302);
        x.c.avisado();
        assert_eq!(x.quieta(898), None);
        assert_eq!(x.una(true), PasoInactividad::Retirar, "el aviso se quita");
        assert_eq!(x.c.texto_icono(), None);
        avisa(x.quieta(3600), 302);
        x.c.avisado();
        // «Seguir abierta».
        assert_eq!(x.quieta(898), None);
        x.c.seguir();
        avisa(x.quieta(3600), 302);
    }

    #[test]
    fn hu149_nunca_se_cierra_sin_haber_avisado() {
        let mut x = Caso::nuevo(DE_FABRICA);
        x.puede = false;
        assert_eq!(x.quieta(4 * 3600), None, "sin poder avisar, sigue");
        // En cuanto se puede, avisa, y quedan los 15 minutos enteros.
        x.puede = true;
        let (titulo, texto) = avisa(x.quieta(3600), 2);
        assert_eq!(titulo, "Atmosphere lleva 240 minutos sin actividad.");
        assert!(texto.starts_with("Se cerrará en 15 minutos."), "{texto}");
        // Sin que nadie diga que se ha enseñado, lo intenta otra vez y no se cierra.
        avisa(x.quieta(3600), 2);
        x.c.avisado();
        assert_eq!(x.quieta(3600), Some((900, PasoInactividad::Cerrar)));
        // Apagado: nunca.
        let mut x = Caso::nuevo(TiemposInactividad::default());
        assert_eq!(x.quieta(4 * 3600), None);
    }

    /// Ocho horas suspendido: al despertar no se cierra, sigue donde estaba.
    #[test]
    fn hu149_suspendido_no_cuenta() {
        let mut x = Caso::nuevo(DE_FABRICA);
        avisa(x.quieta(3600), 300);
        x.c.avisado();
        assert_eq!(x.quieta(300), None);
        x.ahora += Duration::from_secs(8 * 3600);
        assert_eq!(x.una(false), PasoInactividad::Nada);
        assert_eq!(x.c.quieta(), Duration::from_secs(610));
        assert_eq!(x.quieta(3600), Some((590, PasoInactividad::Cerrar)));
    }

    #[test]
    fn hu149_minutos_que_valen() {
        let t = |avisar, cerrar| {
            TiemposInactividad {
                activo: true,
                avisar,
                cerrar,
            }
            .validos()
        };
        assert!(t(5, 20) && t(1, 2) && t(1439, 1440));
        assert!(!t(0, 20) && !t(20, 20) && !t(21, 20) && !t(5, 1441));
        let mut x = Caso::nuevo(TiemposInactividad {
            avisar: 1,
            cerrar: 2,
            activo: true,
        });
        let (titulo, texto) = avisa(x.quieta(600), 60);
        assert_eq!(titulo, "Atmosphere lleva 1 minuto sin actividad.");
        assert!(texto.starts_with("Se cerrará en 1 minuto."), "{texto}");
    }
}
