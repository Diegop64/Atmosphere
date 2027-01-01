//! Una sola Atmosphere a la vez sobre los mismos datos (set S, HU-1.48, `D-96`).
//!
//! Con la app en segundo plano, abrirla otra vez pondría a dos a vigilar y a escribir las
//! mismas carpetas. La primera se queda con un archivo de la carpeta de datos cerrado para
//! ella ([`tomar`]); el sistema lo suelta cuando el proceso termina, también si se muere. La
//! segunda le pide lo que quería ([`pedir`]) y se va.
//!
//! - **Windows:** sucesos con nombre, solo de esta sesión de Windows (`Local\`).
//! - **macOS y Linux:** un socket en la carpeta de datos, que solo puede leer el usuario.
//!
//! El recado es una de dos palabras fijas ([`Orden`]): no lleva ningún dato.

use std::fs::{File, OpenOptions, TryLockError};
use std::io;
use std::path::Path;

/// El archivo que tiene cerrado la que está abierta.
pub const ARCHIVO: &str = "abierta.lock";

/// Lo que se le pide a la que ya está abierta.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orden {
    /// Que enseñe su ventana.
    Abrir,
    /// Que se cierre del todo.
    Cerrar,
}

/// Mientras vive, ninguna otra Atmosphere usa esa carpeta de datos.
#[derive(Debug)]
pub struct Unica {
    _archivo: File,
}

/// Se queda con la carpeta de datos; `None` si ya la tiene otra.
///
/// # Errors
///
/// Si no se puede crear el archivo en la carpeta.
pub fn tomar(carpeta: &Path) -> io::Result<Option<Unica>> {
    std::fs::create_dir_all(carpeta)?;
    let archivo = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(carpeta.join(ARCHIVO))?;
    match archivo.try_lock() {
        Ok(()) => Ok(Some(Unica { _archivo: archivo })),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(e)) => Err(e),
    }
}

/// Se lo pide a la que tiene la carpeta. `false` si no contesta (se está cerrando, o aún no
/// ha terminado de abrirse).
///
/// # Errors
///
/// Los del sistema, si hay alguien a quien pedírselo y no se deja.
pub fn pedir(carpeta: &Path, orden: Orden) -> io::Result<bool> {
    so::pedir(carpeta, orden)
}

impl Unica {
    /// Atiende a las que se abran después, en un hilo: `hacer` recibe cada orden.
    ///
    /// # Errors
    ///
    /// Los del sistema al preparar el aviso.
    pub fn escuchar(
        &self,
        carpeta: &Path,
        hacer: impl Fn(Orden) + Send + 'static,
    ) -> io::Result<()> {
        so::escuchar(carpeta, Box::new(hacer))
    }
}

#[cfg(windows)]
#[allow(unsafe_code)] // D-56: llamadas a Windows, cada bloque justificado con `SEGURIDAD:`
mod so {
    use std::io;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use std::path::Path;

    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Threading::{
        CreateEventW, OpenEventW, SetEvent, WaitForMultipleObjects, WaitForSingleObject,
        EVENT_MODIFY_STATE, INFINITE, SYNCHRONIZATION_SYNCHRONIZE,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{AllowSetForegroundWindow, ASFW_ANY};

    use super::Orden;

    /// Lo que se espera a que conteste.
    const ESPERA_MS: u32 = 3000;

    /// El nombre de un suceso: el mismo para la misma carpeta de datos, se escriba como se
    /// escriba. Un resumen (FNV-1a), porque un nombre no puede llevar `\` ni ser muy largo.
    fn nombre(carpeta: &Path, que: &str) -> Vec<u16> {
        let ruta = std::fs::canonicalize(carpeta).unwrap_or_else(|_| carpeta.to_path_buf());
        let resumen = ruta
            .to_string_lossy()
            .to_lowercase()
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
                (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
            });
        format!(r"Local\Atmosphere-{resumen:016x}-{que}")
            .encode_utf16()
            .chain([0])
            .collect()
    }

    fn que(o: Orden) -> &'static str {
        match o {
            Orden::Abrir => "abrir",
            Orden::Cerrar => "cerrar",
        }
    }

    fn crear(carpeta: &Path, que: &str) -> io::Result<OwnedHandle> {
        let n = nombre(carpeta, que);
        // SEGURIDAD: texto acabado en cero; sin atributos: solo el usuario. Se vuelve solo a
        // «sin señal». El manejador es nuevo y pasa a ser de `OwnedHandle`.
        unsafe {
            let h = CreateEventW(std::ptr::null(), 0, 0, n.as_ptr());
            if h.is_null() {
                return Err(io::Error::last_os_error());
            }
            Ok(OwnedHandle::from_raw_handle(h.cast()))
        }
    }

    fn abrir(carpeta: &Path, que: &str) -> io::Result<Option<OwnedHandle>> {
        let n = nombre(carpeta, que);
        // SEGURIDAD: texto acabado en cero; el manejador es nuevo y pasa a ser de
        // `OwnedHandle`.
        unsafe {
            let h = OpenEventW(
                EVENT_MODIFY_STATE | SYNCHRONIZATION_SYNCHRONIZE,
                0,
                n.as_ptr(),
            );
            if h.is_null() {
                let e = io::Error::last_os_error();
                return if e.raw_os_error() == Some(ERROR_FILE_NOT_FOUND.cast_signed()) {
                    Ok(None)
                } else {
                    Err(e)
                };
            }
            Ok(Some(OwnedHandle::from_raw_handle(h.cast())))
        }
    }

    pub(super) fn pedir(carpeta: &Path, orden: Orden) -> io::Result<bool> {
        let (Some(suceso), Some(oido)) = (abrir(carpeta, que(orden))?, abrir(carpeta, "oido")?)
        else {
            return Ok(false);
        };
        // SEGURIDAD: manejadores abiertos que viven durante las llamadas. Dejar que la otra
        // se ponga delante: a esta la acaba de abrir el usuario; a la otra, no.
        unsafe {
            AllowSetForegroundWindow(ASFW_ANY);
            if SetEvent(suceso.as_raw_handle().cast()) == 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(WaitForSingleObject(oido.as_raw_handle().cast(), ESPERA_MS) == WAIT_OBJECT_0)
        }
    }

    pub(super) fn escuchar(
        carpeta: &Path,
        hacer: Box<dyn Fn(Orden) + Send + 'static>,
    ) -> io::Result<()> {
        let sucesos = [
            (Orden::Abrir, crear(carpeta, que(Orden::Abrir))?),
            (Orden::Cerrar, crear(carpeta, que(Orden::Cerrar))?),
        ];
        let oido = crear(carpeta, "oido")?;
        std::thread::Builder::new()
            .name("atm-instancia".into())
            .spawn(move || loop {
                let h = [
                    sucesos[0].1.as_raw_handle().cast(),
                    sucesos[1].1.as_raw_handle().cast(),
                ];
                // SEGURIDAD: dos manejadores vivos, los de `sucesos`.
                let r = unsafe { WaitForMultipleObjects(2, h.as_ptr(), 0, INFINITE) };
                let Some((orden, _)) = r
                    .checked_sub(WAIT_OBJECT_0)
                    .and_then(|i| sucesos.get(i as usize))
                else {
                    return;
                };
                // SEGURIDAD: manejador vivo.
                unsafe { SetEvent(oido.as_raw_handle().cast()) };
                hacer(*orden);
            })
            .map(|_| ())
    }
}

#[cfg(not(windows))]
mod so {
    use std::io::{self, Read, Write};
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::Path;
    use std::time::Duration;

    use super::Orden;

    const SOCKET: &str = "abierta.sock";
    const ESPERA: Duration = Duration::from_secs(3);

    pub(super) fn pedir(carpeta: &Path, orden: Orden) -> io::Result<bool> {
        let Ok(mut s) = UnixStream::connect(carpeta.join(SOCKET)) else {
            return Ok(false);
        };
        s.set_read_timeout(Some(ESPERA))?;
        s.set_write_timeout(Some(ESPERA))?;
        let mut oido = [0u8; 1];
        Ok(s.write_all(match orden {
            Orden::Abrir => b"a",
            Orden::Cerrar => b"c",
        })
        .and_then(|()| s.read_exact(&mut oido))
        .is_ok())
    }

    pub(super) fn escuchar(
        carpeta: &Path,
        hacer: Box<dyn Fn(Orden) + Send + 'static>,
    ) -> io::Result<()> {
        let ruta = carpeta.join(SOCKET);
        // El de una que se murió: la carpeta es nuestra, así que ya no es de nadie.
        if let Err(e) = std::fs::remove_file(&ruta) {
            if e.kind() != io::ErrorKind::NotFound {
                return Err(e);
            }
        }
        let escucha = UnixListener::bind(&ruta)?;
        std::thread::Builder::new()
            .name("atm-instancia".into())
            .spawn(move || {
                for s in escucha.incoming() {
                    let Ok(mut s) = s else { continue };
                    let _ = s.set_read_timeout(Some(ESPERA));
                    let mut b = [0u8; 1];
                    if s.read_exact(&mut b).is_err() {
                        continue;
                    }
                    let orden = match &b {
                        b"a" => Orden::Abrir,
                        b"c" => Orden::Cerrar,
                        _ => continue,
                    };
                    let _ = s.write_all(b"s");
                    hacer(orden);
                }
            })
            .map(|_| ())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;

    /// HU-1.48: la segunda no entra, la primera se entera de lo que quería y, al irse, el
    /// sitio queda libre.
    #[test]
    fn hu148_una_sola_y_la_segunda_le_deja_el_recado() {
        let dir = std::env::temp_dir().join(format!("atm-inst-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(!pedir(&dir, Orden::Abrir).unwrap(), "no hay nadie");
        let primera = tomar(&dir).unwrap().expect("libre");
        assert!(tomar(&dir).unwrap().is_none(), "ya la tiene otra");
        assert!(!pedir(&dir, Orden::Abrir).unwrap(), "aún no escucha");
        let (tx, rx) = mpsc::channel();
        primera
            .escuchar(&dir, move |o| tx.send(o).unwrap())
            .unwrap();
        for o in [Orden::Abrir, Orden::Cerrar, Orden::Abrir] {
            assert!(pedir(&dir, o).unwrap());
            assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), o);
        }
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
        drop(primera);
        assert!(tomar(&dir).unwrap().is_some(), "libre al irse");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
