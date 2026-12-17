//! Estado de un volumen: cifrado de disco y espacio libre (HU-1.03, V-11-E05, V-13-E02 y
//! E03, A-10; ARQ 9.6; `D-16`; `D-73`, que adelanta el aviso a la fase 1).
//!
//! **Cifrado (BitLocker) sin administrador.** La consulta oficial (WMI,
//! `Win32_EncryptableVolume`) exige ser administrador. El Explorador muestra el candado de
//! BitLocker a cualquier usuario leyendo la propiedad del shell
//! `System.Volume.BitLockerProtection`, que no está documentada: aquí se lee igual. Sus
//! valores conocidos son 1, 3 y 5 (protegido) y 2 (sin cifrar). Si no hay valor, o es otro,
//! se responde [`Cifrado::NoSePuedeComprobar`]: nunca un aviso falso ni un «todo bien» falso.
//! En macOS (FileVault), por ahora también «no se puede comprobar».

use std::path::{Path, PathBuf};

/// Si un volumen está cifrado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cifrado {
    /// BitLocker (o FileVault) activado.
    Activado,
    /// Sin cifrar: hay que avisar (A-10).
    SinCifrar,
    /// No se ha podido saber.
    NoSePuedeComprobar,
}

/// Estado de un volumen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EstadoVolumen {
    /// Raíz del volumen tal como se muestra (`C:` en Windows, `/` en macOS).
    pub raiz: String,
    /// Cifrado de disco.
    pub cifrado: Cifrado,
    /// Bytes libres para este usuario, si se pudo leer.
    pub libre: Option<u64>,
    /// Tamaño total, si se pudo leer.
    pub total: Option<u64>,
}

/// Traduce el valor de `System.Volume.BitLockerProtection`.
///
/// Conocidos: 1 (activado), 2 (desactivado), 3 (activado, desbloqueado), 5 (activado,
/// cifrando). Cualquier otro (0, 4, 6…, o ninguno) no se interpreta.
pub fn cifrado_de_valor(valor: Option<i32>) -> Cifrado {
    match valor {
        Some(1 | 3 | 5) => Cifrado::Activado,
        Some(2) => Cifrado::SinCifrar,
        _ => Cifrado::NoSePuedeComprobar,
    }
}

/// Raíz del volumen del sistema: `%SystemDrive%` (normalmente `C:`) en Windows, `/` en los
/// demás.
pub fn raiz_del_sistema() -> PathBuf {
    #[cfg(windows)]
    {
        let unidad = std::env::var("SystemDrive")
            .ok()
            .filter(|s| s.len() == 2 && s.ends_with(':'))
            .unwrap_or_else(|| "C:".to_string());
        PathBuf::from(format!("{unidad}\\"))
    }
    #[cfg(not(windows))]
    {
        PathBuf::from("/")
    }
}

/// Estado del volumen de `raiz` (una raíz como `C:\`).
pub fn estado(raiz: &Path) -> EstadoVolumen {
    let (libre, total) = sistema::espacio(raiz).map_or((None, None), |(l, t)| (Some(l), Some(t)));
    EstadoVolumen {
        raiz: mostrar(raiz),
        cifrado: cifrado_de_valor(sistema::proteccion(raiz)),
        libre,
        total,
    }
}

/// Bytes libres para este usuario y tamaño total del volumen donde está `ruta` (cualquier
/// carpeta de él). Es una sola llamada a Windows, sin COM: se puede pedir a menudo (set I,
/// HU-1.40). Fuera de Windows, por ahora, `None`.
pub fn espacio_libre(ruta: &Path) -> Option<(u64, u64)> {
    sistema::espacio(ruta)
}

/// `C:\` se muestra como `C:`.
fn mostrar(raiz: &Path) -> String {
    let s = raiz.display().to_string();
    let recortado = s.trim_end_matches(['\\', '/']);
    if recortado.is_empty() {
        s
    } else {
        recortado.to_string()
    }
}

#[cfg(windows)]
#[allow(unsafe_code)] // D-56: llamadas a Windows, cada bloque justificado con `SEGURIDAD:`
mod sistema {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows::core::HSTRING;
    use windows::Win32::Foundation::PROPERTYKEY;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    use windows::Win32::UI::Shell::PropertiesSystem::PSGetPropertyKeyFromName;
    use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName};
    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    /// Valor de `System.Volume.BitLockerProtection`, o `None` si no se puede leer.
    ///
    /// Se hace en un hilo propio para inicializar COM allí (MTA) sin tocar el del llamador,
    /// que en la app es el de la ventana.
    pub(super) fn proteccion(raiz: &Path) -> Option<i32> {
        let ruta = HSTRING::from(raiz.as_os_str());
        std::thread::spawn(move || {
            // SEGURIDAD: se inicializa COM en este hilo, que es nuevo y solo hace esto; se
            // libera al final si se pudo inicializar.
            let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if hr.is_err() {
                return None;
            }
            let leer = || -> windows::core::Result<i32> {
                let nombre = HSTRING::from("System.Volume.BitLockerProtection");
                let mut clave = PROPERTYKEY::default();
                // SEGURIDAD: cadenas UTF-16 válidas que viven hasta el final de la llamada;
                // `clave` es local y Windows solo escribe en ella.
                unsafe {
                    let item: IShellItem2 = SHCreateItemFromParsingName(&ruta, None)?;
                    PSGetPropertyKeyFromName(&nombre, &mut clave)?;
                    item.GetInt32(&clave)
                }
            };
            let r = leer().ok();
            // SEGURIDAD: equilibra el `CoInitializeEx` correcto de arriba.
            unsafe { CoUninitialize() };
            r
        })
        .join()
        .ok()
        .flatten()
    }

    /// Bytes libres para este usuario y tamaño total.
    pub(super) fn espacio(raiz: &Path) -> Option<(u64, u64)> {
        let ancho: Vec<u16> = raiz.as_os_str().encode_wide().chain([0]).collect();
        let (mut libre, mut total, mut libre_total) = (0u64, 0u64, 0u64);
        // SEGURIDAD: ruta UTF-16 terminada en cero que vive hasta el final; tres `u64`
        // locales donde Windows escribe.
        let ok = unsafe {
            GetDiskFreeSpaceExW(ancho.as_ptr(), &mut libre, &mut total, &mut libre_total)
        };
        (ok != 0).then_some((libre, total))
    }
}

#[cfg(not(windows))]
mod sistema {
    use std::path::Path;

    pub(super) fn proteccion(_raiz: &Path) -> Option<i32> {
        None
    }

    pub(super) fn espacio(_raiz: &Path) -> Option<(u64, u64)> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cubre: A-10 sin avisos falsos. Solo los valores conocidos se interpretan.
    #[test]
    fn solo_los_valores_conocidos_se_interpretan() {
        for v in [1, 3, 5] {
            assert_eq!(cifrado_de_valor(Some(v)), Cifrado::Activado, "{v}");
        }
        assert_eq!(cifrado_de_valor(Some(2)), Cifrado::SinCifrar);
        for v in [0, 4, 6, -1, 99] {
            assert_eq!(
                cifrado_de_valor(Some(v)),
                Cifrado::NoSePuedeComprobar,
                "{v}"
            );
        }
        assert_eq!(cifrado_de_valor(None), Cifrado::NoSePuedeComprobar);
    }

    #[test]
    fn la_raiz_se_muestra_sin_barra() {
        assert_eq!(mostrar(Path::new("C:\\")), "C:");
        assert_eq!(mostrar(Path::new("/")), "/");
        assert_eq!(mostrar(Path::new("F:")), "F:");
    }

    #[test]
    fn el_estado_del_volumen_del_sistema_se_puede_pedir() {
        let e = estado(&raiz_del_sistema());
        assert!(!e.raiz.is_empty());
        if let (Some(l), Some(t)) = (e.libre, e.total) {
            assert!(l <= t);
        }
    }
}
