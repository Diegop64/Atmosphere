//! Abrir la app al iniciar sesión (set S, HU-1.48; ARQ 6.13, `D-48`, `D-96`).
//!
//! **Windows:** el valor de siempre, en `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
//! Es del usuario y no pide administrador. Windows deja apagarlo desde el Administrador de
//! tareas sin quitar ese valor (`StartupApproved`): se mira y se dice, y **no se toca**, que
//! para eso lo ha decidido el usuario allí.
//!
//! **macOS:** pendiente: el sistema lo pide a una app empaquetada y firmada.

use std::io;
use std::path::Path;

/// El nombre con el que se ve en Windows.
pub const NOMBRE: &str = "Atmosphere";
/// Con esto, la app arranca sin ventana.
pub const SIN_VENTANA: &str = "--segundo-plano";

/// Cómo está.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Estado {
    /// Este sistema no sabe (todavía).
    NoHay,
    /// No se abre sola.
    Apagado,
    /// Se abre sola, con esta orden.
    Activado(String),
    /// Está puesta, pero el usuario la ha apagado en Windows.
    ApagadoEnWindows,
}

/// La orden que se guarda: el ejecutable entre comillas y sin ventana.
pub fn orden(ejecutable: &Path) -> String {
    format!("\"{}\" {SIN_VENTANA}", ejecutable.display())
}

/// Cómo está ahora.
///
/// # Errors
///
/// Los del registro.
pub fn estado(nombre: &str) -> io::Result<Estado> {
    so::estado(nombre)
}

/// Que se abra sola al iniciar sesión.
///
/// # Errors
///
/// Los del registro, o `Unsupported` donde no hay.
pub fn activar(nombre: &str, ejecutable: &Path) -> io::Result<()> {
    so::activar(nombre, &orden(ejecutable))
}

/// Que no se abra sola.
///
/// # Errors
///
/// Los del registro.
pub fn apagar(nombre: &str) -> io::Result<()> {
    so::apagar(nombre)
}

#[cfg(windows)]
#[allow(unsafe_code)] // D-56: llamadas a Windows, cada bloque justificado con `SEGURIDAD:`
mod so {
    use std::io;

    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    use windows_sys::Win32::System::Registry::{
        RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ,
        RRF_RT_REG_BINARY, RRF_RT_REG_SZ,
    };

    use super::Estado;

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const APROBADO: &str =
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";

    fn ancho(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    fn error(r: u32) -> io::Error {
        io::Error::from_raw_os_error(r.cast_signed())
    }

    /// Un valor entero, en bytes; `None` si no está.
    fn leer(clave: &str, nombre: &str, tipo: u32) -> io::Result<Option<Vec<u8>>> {
        let (clave, nombre) = (ancho(clave), ancho(nombre));
        // 32 767 caracteres es lo más largo que puede ser una orden en Windows.
        let mut b = vec![0u8; 65536];
        let mut n = 65536u32;
        // SEGURIDAD: textos acabados en cero; `n` es el tamaño de `b`, y Windows no escribe
        // más y deja ahí lo escrito.
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                clave.as_ptr(),
                nombre.as_ptr(),
                tipo,
                std::ptr::null_mut(),
                b.as_mut_ptr().cast(),
                &mut n,
            )
        };
        match r {
            ERROR_SUCCESS => {
                b.truncate(n as usize);
                Ok(Some(b))
            }
            ERROR_FILE_NOT_FOUND => Ok(None),
            r => Err(error(r)),
        }
    }

    pub(super) fn estado(nombre: &str) -> io::Result<Estado> {
        let Some(b) = leer(RUN, nombre, RRF_RT_REG_SZ)? else {
            return Ok(Estado::Apagado);
        };
        // Impar en el primer byte: apagado en el Administrador de tareas.
        if leer(APROBADO, nombre, RRF_RT_REG_BINARY)?
            .and_then(|a| a.first().copied())
            .is_some_and(|x| x & 1 == 1)
        {
            return Ok(Estado::ApagadoEnWindows);
        }
        let u: Vec<u16> = b
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        Ok(Estado::Activado(
            String::from_utf16_lossy(&u)
                .trim_end_matches('\0')
                .to_string(),
        ))
    }

    pub(super) fn activar(nombre: &str, orden: &str) -> io::Result<()> {
        let (clave, nombre, valor) = (ancho(RUN), ancho(nombre), ancho(orden));
        // SEGURIDAD: textos acabados en cero que viven durante la llamada; el tamaño es el del
        // valor en bytes, con su cero.
        let r = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                clave.as_ptr(),
                nombre.as_ptr(),
                REG_SZ,
                valor.as_ptr().cast(),
                u32::try_from(valor.len() * 2).unwrap_or(0),
            )
        };
        if r == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(error(r))
        }
    }

    pub(super) fn apagar(nombre: &str) -> io::Result<()> {
        let (clave, nombre) = (ancho(RUN), ancho(nombre));
        // SEGURIDAD: textos acabados en cero; solo borra ese valor.
        let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, clave.as_ptr(), nombre.as_ptr()) };
        if r == ERROR_SUCCESS || r == ERROR_FILE_NOT_FOUND {
            Ok(())
        } else {
            Err(error(r))
        }
    }
}

#[cfg(not(windows))]
mod so {
    use std::io;

    use super::Estado;

    #[allow(clippy::unnecessary_wraps)] // la misma forma que en Windows
    pub(super) fn estado(_nombre: &str) -> io::Result<Estado> {
        Ok(Estado::NoHay)
    }

    pub(super) fn activar(_nombre: &str, _orden: &str) -> io::Result<()> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "en este sistema todavía no se puede abrir Atmosphere al iniciar sesión",
        ))
    }

    #[allow(clippy::unnecessary_wraps)]
    pub(super) fn apagar(_nombre: &str) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// HU-1.48: con un nombre de prueba, que se quita al final.
    #[test]
    fn hu148_se_activa_y_se_apaga() {
        let nombre = format!("Atmosphere-prueba-{}", std::process::id());
        let exe = std::env::current_exe().unwrap();
        if !cfg!(windows) {
            assert_eq!(estado(&nombre).unwrap(), Estado::NoHay);
            assert_eq!(
                activar(&nombre, &exe).unwrap_err().kind(),
                io::ErrorKind::Unsupported
            );
            return;
        }
        assert_eq!(estado(&nombre).unwrap(), Estado::Apagado);
        apagar(&nombre).unwrap();
        let puesto = activar(&nombre, &exe).and_then(|()| estado(&nombre));
        let quitado = apagar(&nombre).and_then(|()| estado(&nombre));
        let debe = format!("\"{}\" --segundo-plano", exe.display());
        assert_eq!(puesto.unwrap(), Estado::Activado(debe));
        assert_eq!(quitado.unwrap(), Estado::Apagado);
    }
}
