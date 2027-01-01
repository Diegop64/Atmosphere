//! Seguir funcionando con la ventana cerrada (HU-1.48; ARQ 6.13; `D-48`, `D-96`; A-20,
//! V-13-E11, V-15-E07): los ajustes, lo que dice el icono de junto al reloj, lo que se quedaría
//! a medias al salir y el cierre ordenado. La ventana y el icono los maneja `bandeja.rs`.

use atmosphere_platform::arranque;
use serde::Serialize;

use super::espacios::InfoEspacio;
use super::marco::{en_marcha, marco};
use super::{texto, Nucleo, Resultado};

/// Lo que se enseña en Ajustes (V-13-E11).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SegundoPlanoVista {
    /// Al cerrar la ventana, sigue.
    pub seguir: bool,
    /// Ya se ha explicado (A-20).
    pub explicado: bool,
    /// Abrir al iniciar sesión: `no_hay`, `apagado`, `activado` o `apagado_en_windows`.
    pub arranque: &'static str,
}

/// Qué dibujo lleva el icono.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EstadoIcono {
    /// Todo tranquilo.
    Normal,
    /// Hay una tarea en curso.
    Tarea,
    /// Algo necesita al usuario.
    Atencion,
}

/// El icono de junto al reloj.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icono {
    /// El dibujo.
    pub estado: EstadoIcono,
    /// Lo que se lee al pasar por encima.
    pub texto: String,
}

/// Lo que cabe en el texto del icono (Windows, 127).
const TEXTO_MAX: usize = 120;

/// El icono, según cómo están las carpetas compartidas. Lo que necesita al usuario va antes
/// que lo que está en marcha.
pub fn icono(espacios: &[InfoEspacio], error: bool) -> Icono {
    let m = marco(espacios, None);
    let sin_espacio = espacios.iter().any(|e| e.vigilancia.sin_espacio);
    let falta = espacios
        .iter()
        .filter(|e| e.estado == "no_disponible")
        .map(|e| e.nombre.as_str())
        .next();
    let atencion = if error {
        Some("hay un problema con los datos de este equipo".to_string())
    } else if m.aprobaciones > 0 {
        Some("el freno de seguridad ha saltado".into())
    } else if sin_espacio {
        Some("queda poco espacio en el disco".into())
    } else {
        falta.map(|n| format!("no se encuentra «{n}»"))
    };
    let (estado, que) = match (atencion, m.tarea) {
        (Some(t), _) => (EstadoIcono::Atencion, Some(t)),
        (None, Some(t)) => (EstadoIcono::Tarea, Some(t.texto)),
        (None, None) => (EstadoIcono::Normal, None),
    };
    let mut texto = "Atmosphere".to_string();
    if let Some(q) = que {
        texto.push_str(": ");
        texto.push_str(&q);
    }
    if texto.chars().count() > TEXTO_MAX {
        texto = texto.chars().take(TEXTO_MAX - 1).chain(['…']).collect();
    }
    Icono { estado, texto }
}

impl Nucleo {
    /// Cómo está el segundo plano. `nombre`, con el que se apunta la app en el arranque del
    /// equipo ([`arranque::NOMBRE`]).
    ///
    /// # Errors
    ///
    /// Los de `device.sqlite`.
    pub fn segundo_plano(&self, nombre: &str) -> Resultado<SegundoPlanoVista> {
        let (seguir, explicado) = self.con_equipo(|e| e.segundo_plano().map_err(texto))?;
        Ok(SegundoPlanoVista {
            seguir,
            explicado,
            arranque: match arranque::estado(nombre) {
                Ok(arranque::Estado::NoHay) | Err(_) => "no_hay",
                Ok(arranque::Estado::Apagado) => "apagado",
                Ok(arranque::Estado::Activado(_)) => "activado",
                Ok(arranque::Estado::ApagadoEnWindows) => "apagado_en_windows",
            },
        })
    }

    /// «Al cerrar la ventana, seguir funcionando en segundo plano».
    ///
    /// # Errors
    ///
    /// Los de `device.sqlite`.
    pub fn poner_segundo_plano(&self, seguir: bool) -> Resultado<()> {
        self.con_equipo(|e| e.poner_segundo_plano(seguir).map_err(texto))
    }

    /// A-20 «Entendido».
    ///
    /// # Errors
    ///
    /// Los de `device.sqlite`.
    pub fn segundo_plano_explicado(&self) -> Resultado<()> {
        self.con_equipo(|e| e.segundo_plano_explicado().map_err(texto))
    }

    /// «Abrir Atmosphere al iniciar Windows», con este ejecutable.
    ///
    /// # Errors
    ///
    /// Los del registro.
    pub fn poner_arranque(&self, nombre: &str, si: bool) -> Resultado<()> {
        if si {
            let exe = std::env::current_exe().map_err(texto)?;
            arranque::activar(nombre, &exe).map_err(texto)
        } else {
            arranque::apagar(nombre).map_err(texto)
        }
    }

    /// Si se abre sola pero la app ya no está donde se apuntó (ha cambiado de carpeta), desde
    /// aquí. Si allí sigue habiendo una, no se toca.
    pub fn arranque_al_dia(&self, nombre: &str) {
        let Ok(arranque::Estado::Activado(hay)) = arranque::estado(nombre) else {
            return;
        };
        let existe = hay
            .strip_prefix('"')
            .and_then(|x| x.split('"').next())
            .is_some_and(|x| std::path::Path::new(x).exists());
        if let (false, Ok(exe)) = (existe, std::env::current_exe()) {
            let _ = arranque::activar(nombre, &exe);
        }
    }

    /// Lo que se quedaría a medias al salir ahora, en palabras.
    pub fn a_medias(&self) -> Vec<String> {
        en_marcha(&self.espacios())
    }

    /// Cierra todo en orden: para lo que está en marcha y firma lo pendiente. Se puede llamar
    /// más de una vez.
    pub fn cerrar(&self) {
        self.espacios.cerrar();
    }
}
