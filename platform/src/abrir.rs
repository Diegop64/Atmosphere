//! Abrir un archivo con su programa y enseñarlo en el explorador de archivos del sistema
//! (ARQ 6.16, `D-51`, `D-93`; set Q, HU-1.53).
//!
//! - **Windows.** Lo mismo que un doble clic en el Explorador (`ShellExecuteEx`), con la ruta
//!   entera como dato: no pasa por ninguna línea de órdenes, así que da igual que el nombre
//!   lleve comas, comillas simples o `&`. Los avisos de seguridad del sistema (SmartScreen,
//!   control de cuentas) salen igual. «Abrir con…» es el cuadro de Windows
//!   (`SHOpenWithDialog`) y «Mostrar en el Explorador» deja el elemento seleccionado
//!   (`SHOpenFolderAndSelectItems`).
//! - **macOS.** `/usr/bin/open`, y `open -R` para enseñarlo en el Finder. No tiene cuadro para
//!   elegir programa.
//! - **Linux** (solo pruebas): `xdg-open`.
//!
//! Aquí llega siempre una ruta absoluta que ha calculado el núcleo; nunca una de la ventana.

use std::io;
use std::path::Path;

/// Si este sistema tiene un cuadro para elegir con qué programa abrir.
pub const HAY_ABRIR_CON: bool = cfg!(windows);

/// Abre un archivo (o una carpeta) con lo que tenga asociado.
///
/// # Errors
///
/// Los del sistema: no existe, no hay programa para ese tipo, sin permiso…
pub fn abrir(ruta: &Path) -> io::Result<()> {
    so::abrir(ruta)
}

/// «Abrir con…»: el cuadro del sistema para elegir el programa. Vuelve al cerrarse.
///
/// # Errors
///
/// Los del sistema; `Unsupported` donde no existe ese cuadro ([`HAY_ABRIR_CON`]).
pub fn abrir_con(ruta: &Path) -> io::Result<()> {
    so::abrir_con(ruta)
}

/// Abre la carpeta que contiene `ruta` con `ruta` seleccionada.
///
/// # Errors
///
/// Los del sistema.
pub fn mostrar(ruta: &Path) -> io::Result<()> {
    so::mostrar(ruta)
}

#[cfg(windows)]
#[allow(unsafe_code)] // D-56: llamadas a Windows, cada bloque justificado con `SEGURIDAD:`
mod so {
    use std::io;
    use std::path::Path;

    use windows::core::{w, HSTRING, PCWSTR};
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::UI::Shell::{
        ILFree, SHOpenFolderAndSelectItems, SHOpenWithDialog, SHParseDisplayName, ShellExecuteExW,
        OAIF_ALLOW_REGISTRATION, OAIF_EXEC, OPENASINFO, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC,
        SHELLEXECUTEINFOW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    /// `ERROR_CANCELLED`: quien usa el equipo dijo que no (al permiso de administrador, o cerró
    /// el cuadro). No es un fallo.
    const CANCELADO: i32 = 1223;

    /// Hace `f` en un hilo nuevo con COM de un solo hilo, como pide el shell.
    fn con_com(f: impl FnOnce() -> windows::core::Result<()> + Send + 'static) -> io::Result<()> {
        std::thread::Builder::new()
            .name("atm-abrir".into())
            .spawn(move || {
                // SEGURIDAD: COM de un solo hilo en este hilo, que es nuevo y solo hace esto; se
                // libera al final si se pudo inicializar.
                let hr = unsafe {
                    CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE)
                };
                if hr.is_err() {
                    return Err(io::Error::other(format!("COM: {hr:?}")));
                }
                let r = f();
                // SEGURIDAD: equilibra el `CoInitializeEx` correcto de arriba.
                unsafe { CoUninitialize() };
                match r {
                    Ok(()) => Ok(()),
                    Err(e) => {
                        // HRESULT_FROM_WIN32: los 16 bits bajos son el error de Windows.
                        let codigo = e.code().0;
                        if u32::from_ne_bytes(codigo.to_ne_bytes()) & 0xFFFF_0000 != 0x8007_0000 {
                            return Err(io::Error::other(e.message()));
                        }
                        match codigo & 0xFFFF {
                            CANCELADO => Ok(()),
                            w => Err(io::Error::from_raw_os_error(w)),
                        }
                    }
                }
            })?
            .join()
            .map_err(|_| io::Error::other("el hilo que lo abría se interrumpió"))?
    }

    pub(super) fn abrir(ruta: &Path) -> io::Result<()> {
        let archivo = HSTRING::from(ruta.as_os_str());
        let carpeta = HSTRING::from(ruta.parent().unwrap_or(ruta).as_os_str());
        con_com(move || {
            let mut i = SHELLEXECUTEINFOW {
                cbSize: u32::try_from(size_of::<SHELLEXECUTEINFOW>()).unwrap_or(0),
                // Que termine antes de volver (el hilo se acaba aquí) y que el error lo cuente
                // la app; los avisos de seguridad de Windows salen igual.
                fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
                // Sin verbo: el de siempre, el del doble clic.
                lpVerb: PCWSTR::null(),
                lpFile: PCWSTR(archivo.as_ptr()),
                lpDirectory: PCWSTR(carpeta.as_ptr()),
                nShow: SW_SHOWNORMAL.0,
                ..Default::default()
            };
            // SEGURIDAD: la estructura lleva su tamaño y las dos cadenas viven hasta el final.
            unsafe { ShellExecuteExW(&raw mut i) }
        })
    }

    pub(super) fn abrir_con(ruta: &Path) -> io::Result<()> {
        let archivo = HSTRING::from(ruta.as_os_str());
        con_com(move || {
            let i = OPENASINFO {
                pcszFile: PCWSTR(archivo.as_ptr()),
                pcszClass: w!(""),
                oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_EXEC,
            };
            // SEGURIDAD: las cadenas viven hasta el final; sin ventana dueña.
            unsafe { SHOpenWithDialog(None, &raw const i) }
        })
    }

    pub(super) fn mostrar(ruta: &Path) -> io::Result<()> {
        let elemento = HSTRING::from(ruta.as_os_str());
        con_com(move || {
            let mut id = std::ptr::null_mut();
            // SEGURIDAD: la cadena vive hasta el final; `id` lo reserva Windows y se libera
            // abajo. Sin elementos sueltos, el propio `id` es lo que queda seleccionado.
            unsafe {
                SHParseDisplayName(PCWSTR(elemento.as_ptr()), None, &raw mut id, 0, None)?;
                let r = SHOpenFolderAndSelectItems(id, None, 0);
                ILFree(Some(id));
                r
            }
        })
    }
}

#[cfg(unix)]
mod so {
    use std::io;
    use std::path::Path;
    use std::process::{Command, Stdio};

    fn lanzar(programa: &str, args: &[&str], ruta: &Path) -> io::Result<()> {
        let s = Command::new(programa)
            .args(args)
            .arg(ruta)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()?;
        if s.status.success() {
            return Ok(());
        }
        let e = String::from_utf8_lossy(&s.stderr);
        Err(io::Error::other(
            e.trim().lines().next().unwrap_or("").to_string(),
        ))
    }

    #[cfg(target_os = "macos")]
    const ABRIR: &str = "/usr/bin/open";
    #[cfg(not(target_os = "macos"))]
    const ABRIR: &str = "/usr/bin/xdg-open";

    pub(super) fn abrir(ruta: &Path) -> io::Result<()> {
        lanzar(ABRIR, &[], ruta)
    }

    pub(super) fn abrir_con(_: &Path) -> io::Result<()> {
        Err(io::ErrorKind::Unsupported.into())
    }

    #[cfg(target_os = "macos")]
    pub(super) fn mostrar(ruta: &Path) -> io::Result<()> {
        lanzar(ABRIR, &["-R"], ruta)
    }

    #[cfg(not(target_os = "macos"))]
    pub(super) fn mostrar(ruta: &Path) -> io::Result<()> {
        lanzar(ABRIR, &[], ruta.parent().unwrap_or(ruta))
    }
}
