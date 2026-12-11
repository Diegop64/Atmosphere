//! Rutas de programas y carpetas del sistema, **preguntadas a Windows** (HU-1.54, set A2 de
//! la fase 1).
//!
//! Lanzar un programa solo por su nombre (`powershell.exe`) deja que Windows lo busque, y lo
//! que encuentre depende del `PATH` del proceso: si alguien pone antes otro `powershell.exe`,
//! se ejecuta ese. Las variables de entorno (`%SystemRoot%`, `%ProgramFiles%`) tienen el mismo
//! problema: las hereda el proceso y se pueden cambiar. Aquí las carpetas se piden a la API
//! (`GetSystemWindowsDirectoryW` y `SHGetKnownFolderPath`), y los programas se lanzan siempre
//! con su ruta completa, comprobando que existe.
//!
//! Fuera de Windows, todas devuelven `None`.

use std::path::PathBuf;

/// El Panel de control, relativo a la carpeta de Windows.
pub const CONTROL: &str = r"System32\control.exe";
/// El Explorador, relativo a la carpeta de Windows.
pub const EXPLORADOR: &str = "explorer.exe";
/// Windows PowerShell 5.1, relativo a la carpeta de Windows.
pub const POWERSHELL: &str = r"System32\WindowsPowerShell\v1.0\powershell.exe";
/// La línea de órdenes de Defender, relativa a la carpeta de programas.
pub const MPCMDRUN: &str = r"Windows Defender\MpCmdRun.exe";

/// Carpeta de Windows (normalmente `C:\Windows`), según la API, no según `%SystemRoot%`.
pub fn carpeta_de_windows() -> Option<PathBuf> {
    so::carpeta_de_windows()
}

/// Carpeta de programas (normalmente `C:\Program Files`), según la API, no según
/// `%ProgramFiles%`.
pub fn carpeta_de_programas() -> Option<PathBuf> {
    so::carpeta_de_programas()
}

/// Carpeta de programas de 32 bits (normalmente `C:\Program Files (x86)`), según la API.
pub fn carpeta_de_programas_x86() -> Option<PathBuf> {
    so::carpeta_de_programas_x86()
}

/// Carpeta de datos de programas para todos los usuarios (normalmente `C:\ProgramData`),
/// según la API, no según `%ProgramData%`.
pub fn carpeta_de_datos_de_programas() -> Option<PathBuf> {
    so::carpeta_de_datos_de_programas()
}

/// Carpeta local de aplicaciones del usuario (normalmente
/// `C:\Users\<usuario>\AppData\Local`), según la API, no según `%LOCALAPPDATA%`.
pub fn carpeta_local_de_aplicaciones() -> Option<PathBuf> {
    so::carpeta_local_de_aplicaciones()
}

/// Ruta completa de un programa de Windows (`relativa` a la carpeta de Windows), solo si
/// existe. Por ejemplo, `programa_de_windows(POWERSHELL)`.
pub fn programa_de_windows(relativa: &str) -> Option<PathBuf> {
    carpeta_de_windows()
        .map(|c| c.join(relativa))
        .filter(|p| p.is_file())
}

/// Ruta completa de un programa instalado (`relativa` a la carpeta de programas), solo si
/// existe. Por ejemplo, `programa_instalado(MPCMDRUN)`.
pub fn programa_instalado(relativa: &str) -> Option<PathBuf> {
    carpeta_de_programas()
        .map(|c| c.join(relativa))
        .filter(|p| p.is_file())
}

#[cfg(windows)]
#[allow(unsafe_code)] // D-56: llamadas a Windows, cada bloque justificado con `SEGURIDAD:`
mod so {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;
    use std::path::PathBuf;

    use windows::core::GUID;
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::System::SystemInformation::GetSystemWindowsDirectoryW;
    use windows::Win32::UI::Shell::{
        FOLDERID_LocalAppData, FOLDERID_ProgramData, FOLDERID_ProgramFiles,
        FOLDERID_ProgramFilesX86, SHGetKnownFolderPath, KF_FLAG_DEFAULT,
    };

    pub(super) fn carpeta_de_windows() -> Option<PathBuf> {
        let mut buf = vec![0u16; 300];
        // SEGURIDAD: se pasa un búfer propio con su longitud; Windows escribe dentro y
        // devuelve cuántos caracteres puso (o cuántos harían falta si no cabe).
        let n = unsafe { GetSystemWindowsDirectoryW(Some(&mut buf)) } as usize;
        if n == 0 || n >= buf.len() {
            return None;
        }
        let ruta = PathBuf::from(OsString::from_wide(&buf[..n]));
        ruta.is_absolute().then_some(ruta)
    }

    pub(super) fn carpeta_de_programas() -> Option<PathBuf> {
        carpeta_conocida(&FOLDERID_ProgramFiles)
    }

    pub(super) fn carpeta_de_programas_x86() -> Option<PathBuf> {
        carpeta_conocida(&FOLDERID_ProgramFilesX86)
    }

    pub(super) fn carpeta_de_datos_de_programas() -> Option<PathBuf> {
        carpeta_conocida(&FOLDERID_ProgramData)
    }

    pub(super) fn carpeta_local_de_aplicaciones() -> Option<PathBuf> {
        carpeta_conocida(&FOLDERID_LocalAppData)
    }

    fn carpeta_conocida(id: &GUID) -> Option<PathBuf> {
        // SEGURIDAD: GUID constante de Windows; el resultado lo reserva Windows y se libera
        // con `CoTaskMemFree` justo después de copiarlo.
        unsafe {
            let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
            let ruta = PathBuf::from(OsString::from_wide(p.as_wide()));
            CoTaskMemFree(Some(p.0 as *const _));
            ruta.is_absolute().then_some(ruta)
        }
    }
}

#[cfg(not(windows))]
mod so {
    use std::path::PathBuf;

    pub(super) fn carpeta_de_windows() -> Option<PathBuf> {
        None
    }

    pub(super) fn carpeta_de_programas() -> Option<PathBuf> {
        None
    }

    pub(super) fn carpeta_de_programas_x86() -> Option<PathBuf> {
        None
    }

    pub(super) fn carpeta_de_datos_de_programas() -> Option<PathBuf> {
        None
    }

    pub(super) fn carpeta_local_de_aplicaciones() -> Option<PathBuf> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// HU-1.54: las rutas salen absolutas, dentro de la carpeta de Windows, y los programas
    /// existen.
    #[cfg(windows)]
    #[test]
    fn hu154_los_programas_del_sistema_tienen_ruta_completa() {
        let win = carpeta_de_windows().unwrap();
        assert!(win.is_absolute() && win.is_dir(), "{}", win.display());
        for p in [CONTROL, EXPLORADOR, POWERSHELL] {
            let ruta = programa_de_windows(p).unwrap_or_else(|| panic!("no está {p}"));
            assert!(ruta.starts_with(&win), "{}", ruta.display());
        }
        let prog = carpeta_de_programas().unwrap();
        assert!(prog.is_absolute() && prog.is_dir(), "{}", prog.display());
        let local = carpeta_local_de_aplicaciones().unwrap();
        assert!(local.is_absolute() && local.is_dir(), "{}", local.display());
        let datos = carpeta_de_datos_de_programas().unwrap();
        assert!(datos.is_absolute() && datos.is_dir(), "{}", datos.display());
        assert!(programa_de_windows(r"System32\no-existe-atmosphere.exe").is_none());
    }

    #[cfg(not(windows))]
    #[test]
    fn fuera_de_windows_no_hay_rutas() {
        assert!(carpeta_de_windows().is_none());
        assert!(programa_de_windows(POWERSHELL).is_none());
        assert!(programa_instalado(MPCMDRUN).is_none());
    }
}
