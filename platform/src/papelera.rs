//! Enviar a la papelera del sistema lo que se borra desde la app (set K de la fase 1:
//! HU-1.26; `D-85`).
//!
//! Lo que se borra desde Atmosphere va a su papelera (la lista) **y** el archivo o la carpeta
//! va a la papelera del sistema, como al borrar en el Explorador o el Finder: no se quita del
//! disco sin más. Las rutas son relativas a la carpeta compartida (`raiz`), con `/`; antes se
//! comprueba que nada del camino es un enlace (no se siguen, como en
//! [`crate::organizar`]).
//!
//! - **Windows.** `IFileOperation` con `FOFX_RECYCLEONDELETE` y sin ninguna ventana
//!   (`FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI`), en un hilo propio con COM de un solo
//!   hilo (lo que pide la interfaz). Si algo no cabe en la papelera de Windows, Windows lo
//!   borra del todo sin preguntar: Atmosphere ya guarda su contenido (si no, la app no lo
//!   envía). El shell no admite algunos nombres (`CON.txt`, `informe.`): para esos, quien
//!   llama puede usar [`borrar_del_todo`] si tiene el contenido guardado.
//! - **macOS.** `FileManager.trashItem` (en Swift, `swift/ClavesSE/Sources/ClavesSE/
//!   Papelera.swift`).
//! - **Linux** (solo para las pruebas). La papelera de freedesktop.org: `Trash/files` y su
//!   `.trashinfo` en la del usuario si está en el mismo disco; si no, en `.Trash-<uid>` de la
//!   raíz de ese disco.

use std::io;
use std::path::{Path, PathBuf};

use crate::organizar::{self, ErrorOrganizar};

/// Envía `rel` (relativa a `raiz`) a la papelera del sistema.
///
/// # Errors
///
/// [`ErrorOrganizar`]: no está, hay un enlace por el camino, otro programa lo tiene abierto
/// o el sistema no ha podido.
pub fn enviar(raiz: &Path, rel: &str) -> Result<(), ErrorOrganizar> {
    organizar::sin_enlaces(raiz, rel)?;
    let ruta = raiz.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
    so::enviar(&ruta)?;
    // El shell a veces da por buena la operación sin haberla hecho (un nombre que no
    // entiende): se comprueba con la ruta literal.
    if std::fs::symlink_metadata(atmosphere_core::nombres::ruta_en_disco(raiz, rel)).is_ok() {
        return Err(io::Error::other("sigue en su sitio").into());
    }
    Ok(())
}

/// Borra `rel` del disco del todo (sin pasar por la papelera del sistema). Solo para lo que
/// el shell no sabe enviar a la papelera y cuyo contenido ya guarda Atmosphere.
///
/// # Errors
///
/// [`ErrorOrganizar`].
pub fn borrar_del_todo(raiz: &Path, rel: &str) -> Result<(), ErrorOrganizar> {
    organizar::sin_enlaces(raiz, rel)?;
    let ruta = atmosphere_core::nombres::ruta_en_disco(raiz, rel);
    let m = std::fs::symlink_metadata(&ruta)?;
    if m.is_dir() {
        // `remove_dir_all` no sigue enlaces (ni uniones en Windows).
        std::fs::remove_dir_all(&ruta)?;
    } else {
        std::fs::remove_file(&ruta)?;
    }
    Ok(())
}

/// Dónde acabaría en la papelera del sistema un archivo que se envió (solo Linux: para que
/// las pruebas comprueben que está ahí). `None` si no se encuentra.
pub fn donde_esta(original: &Path) -> Option<PathBuf> {
    so::donde_esta(original)
}

#[cfg(windows)]
#[allow(unsafe_code)] // D-56: llamadas a Windows, cada bloque justificado con `SEGURIDAD:`
mod so {
    use super::*;

    use windows::core::HSTRING;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_ALL, COINIT_APARTMENTTHREADED,
        COINIT_DISABLE_OLE1DDE,
    };
    use windows::Win32::UI::Shell::{
        FileOperation, IFileOperation, IShellItem, SHCreateItemFromParsingName, FOFX_EARLYFAILURE,
        FOFX_RECYCLEONDELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT,
    };

    pub(super) fn enviar(ruta: &Path) -> Result<(), ErrorOrganizar> {
        let texto = HSTRING::from(ruta.as_os_str());
        std::thread::spawn(move || -> Result<(), ErrorOrganizar> {
            // SEGURIDAD: COM de un solo hilo en este hilo, que es nuevo y solo hace esto; se
            // libera al final si se pudo inicializar.
            let hr =
                unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
            if hr.is_err() {
                return Err(io::Error::other(format!("COM: {hr:?}")).into());
            }
            let hacer = || -> windows::core::Result<bool> {
                // SEGURIDAD: la cadena UTF-16 vive hasta el final; los objetos COM se sueltan
                // solos al salir de este bloque, antes de `CoUninitialize`.
                unsafe {
                    let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
                    op.SetOperationFlags(
                        FOF_NOCONFIRMATION
                            | FOF_SILENT
                            | FOF_NOERRORUI
                            | FOF_ALLOWUNDO
                            | FOFX_RECYCLEONDELETE
                            | FOFX_EARLYFAILURE,
                    )?;
                    let item: IShellItem = SHCreateItemFromParsingName(&texto, None)?;
                    op.DeleteItem(&item, None)?;
                    op.PerformOperations()?;
                    Ok(op.GetAnyOperationsAborted()?.as_bool())
                }
            };
            let r = hacer();
            // SEGURIDAD: equilibra el `CoInitializeEx` correcto de arriba.
            unsafe { CoUninitialize() };
            match r {
                Ok(false) => Ok(()),
                Ok(true) => Err(io::Error::other("Windows canceló la operación").into()),
                Err(e) => {
                    // HRESULT_FROM_WIN32: los 16 bits bajos son el error de Windows.
                    let codigo = e.code().0;
                    if u32::from_ne_bytes(codigo.to_ne_bytes()) & 0xFFFF_0000 == 0x8007_0000 {
                        let w = codigo & 0xFFFF;
                        return Err(io::Error::from_raw_os_error(w).into());
                    }
                    Err(io::Error::other(e.message()).into())
                }
            }
        })
        .join()
        .unwrap_or_else(|_| Err(io::Error::other("el hilo de la papelera se detuvo").into()))
    }

    /// Busca en `<unidad>\$Recycle.Bin\<SID>\$I…` el que apunta a `original` y devuelve su
    /// `$R…` (el contenido). Formato del `$I`: versión (8 bytes), tamaño (8), fecha (8) y la
    /// ruta: en la versión 2, su longitud en caracteres (4) y la ruta en UTF-16; en la 1, 260
    /// caracteres fijos.
    pub(super) fn donde_esta(original: &Path) -> Option<PathBuf> {
        let texto = original.to_string_lossy().replace('/', "\\").to_lowercase();
        let texto = texto.strip_prefix(r"\\?\").unwrap_or(&texto).to_string();
        let unidad: String = texto.chars().take(2).collect();
        let papelera = PathBuf::from(format!("{unidad}\\$Recycle.Bin"));
        for sid in std::fs::read_dir(&papelera).ok()?.flatten() {
            let Ok(dentro) = std::fs::read_dir(sid.path()) else {
                continue;
            };
            for e in dentro.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if !n.starts_with("$I") {
                    continue;
                }
                let Ok(b) = std::fs::read(e.path()) else {
                    continue;
                };
                if b.len() < 28 {
                    continue;
                }
                let version = u64::from_le_bytes(b[0..8].try_into().ok()?);
                let (inicio, chars) = if version >= 2 {
                    let l = u32::from_le_bytes(b[24..28].try_into().ok()?) as usize;
                    (28, l)
                } else {
                    (24, 260)
                };
                let fin = (inicio + chars * 2).min(b.len());
                let u: Vec<u16> = b[inicio..fin]
                    .chunks_exact(2)
                    .map(|c| u16::from_le_bytes([c[0], c[1]]))
                    .take_while(|&c| c != 0)
                    .collect();
                if String::from_utf16_lossy(&u).to_lowercase() == texto {
                    let r = sid.path().join(format!("$R{}", &n[2..]));
                    if r.exists() {
                        return Some(r);
                    }
                }
            }
        }
        None
    }
}

#[cfg(target_os = "macos")]
#[allow(unsafe_code)] // llamada a Swift (FileManager), justificada con `SEGURIDAD:`
mod so {
    use super::*;

    use std::os::unix::ffi::OsStrExt;

    extern "C" {
        fn atm_a_la_papelera(
            ruta: *const u8,
            len: isize,
            err_codigo: *mut i64,
            err_texto: *mut u8,
            err_cap: isize,
            err_len: *mut isize,
        ) -> i32;
    }

    pub(super) fn enviar(ruta: &Path) -> Result<(), ErrorOrganizar> {
        let bytes = ruta.as_os_str().as_bytes();
        let mut codigo = 0i64;
        let mut texto = vec![0u8; 512];
        let mut len: isize = 0;
        // SEGURIDAD: `bytes` vive durante la llamada; `texto` tiene la capacidad que se pasa
        // y Swift escribe como mucho esa cantidad; el resto son variables locales.
        let r = unsafe {
            atm_a_la_papelera(
                bytes.as_ptr(),
                isize::try_from(bytes.len()).unwrap_or(isize::MAX),
                &mut codigo,
                texto.as_mut_ptr(),
                isize::try_from(texto.len()).unwrap_or(isize::MAX),
                &mut len,
            )
        };
        if r == 0 {
            return Ok(());
        }
        texto.truncate(usize::try_from(len).unwrap_or(0).min(texto.len()));
        let m = String::from_utf8_lossy(&texto).into_owned();
        // NSFileNoSuchFileError = 4; NSFileWriteNoPermissionError = 513.
        Err(match codigo {
            4 => ErrorOrganizar::NoEsta,
            _ => io::Error::other(format!("{m} ({codigo})")).into(),
        })
    }

    pub(super) fn donde_esta(original: &Path) -> Option<PathBuf> {
        let casa = std::env::var_os("HOME")?;
        let p = Path::new(&casa).join(".Trash").join(original.file_name()?);
        p.exists().then_some(p)
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
#[allow(unsafe_code)] // llamadas a libc, cada bloque justificado con `SEGURIDAD:`
mod so {
    use super::*;

    use std::io::Write;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt};

    fn papelera_del_usuario() -> Option<PathBuf> {
        if let Some(x) = std::env::var_os("XDG_DATA_HOME").filter(|x| !x.is_empty()) {
            return Some(PathBuf::from(x).join("Trash"));
        }
        let casa = std::env::var_os("HOME")?;
        Some(PathBuf::from(casa).join(".local/share/Trash"))
    }

    /// La raíz del disco donde está `p` (la carpeta más alta con su mismo dispositivo).
    fn raiz_del_disco(p: &Path) -> Option<PathBuf> {
        let dev = std::fs::symlink_metadata(p).ok()?.dev();
        let mut actual = p.to_path_buf();
        while let Some(padre) = actual.parent() {
            match std::fs::symlink_metadata(padre) {
                Ok(m) if m.dev() == dev => actual = padre.to_path_buf(),
                _ => break,
            }
        }
        Some(actual)
    }

    fn crear(dir: &Path) -> io::Result<()> {
        std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)
    }

    /// La papelera que toca para `ruta`: la del usuario si está en el mismo disco; si no,
    /// `.Trash-<uid>` en la raíz de su disco.
    fn papelera_para(ruta: &Path) -> io::Result<PathBuf> {
        let padre = ruta.parent().unwrap_or(Path::new("/"));
        let dev = std::fs::metadata(padre)?.dev();
        if let Some(casa) = papelera_del_usuario() {
            if crear(&casa.join("files")).is_ok()
                && crear(&casa.join("info")).is_ok()
                && std::fs::metadata(&casa).map(|m| m.dev()).ok() == Some(dev)
            {
                return Ok(casa);
            }
        }
        // SEGURIDAD: getuid no falla ni toca memoria.
        let uid = unsafe { libc::getuid() };
        let raiz = raiz_del_disco(padre).ok_or_else(|| io::Error::other("sin disco"))?;
        let t = raiz.join(format!(".Trash-{uid}"));
        crear(&t.join("files"))?;
        crear(&t.join("info"))?;
        Ok(t)
    }

    fn codificar(ruta: &Path) -> String {
        let mut s = String::new();
        for &b in ruta.as_os_str().as_bytes() {
            if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
                s.push(char::from(b));
            } else {
                s.push_str(&format!("%{b:02X}"));
            }
        }
        s
    }

    fn fecha_local() -> String {
        let ahora = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let t: libc::time_t = libc::time_t::try_from(ahora).unwrap_or(0);
        // SEGURIDAD: `tm` es una estructura de datos planos que localtime_r rellena entera.
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        // SEGURIDAD: punteros a variables locales válidas.
        unsafe { libc::localtime_r(&t, &mut tm) };
        format!(
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}",
            tm.tm_year + 1900,
            tm.tm_mon + 1,
            tm.tm_mday,
            tm.tm_hour,
            tm.tm_min,
            tm.tm_sec
        )
    }

    pub(super) fn enviar(ruta: &Path) -> Result<(), ErrorOrganizar> {
        let absoluta = std::fs::canonicalize(ruta.parent().unwrap_or(Path::new(".")))?
            .join(ruta.file_name().ok_or(ErrorOrganizar::NoEsta)?);
        let papelera = papelera_para(&absoluta)?;
        let nombre = absoluta
            .file_name()
            .ok_or(ErrorOrganizar::NoEsta)?
            .to_string_lossy()
            .into_owned();
        // Un nombre libre: el .trashinfo se crea primero, en exclusiva (así lo pide la
        // especificación para que dos programas no elijan el mismo).
        for n in 1..10_000u32 {
            let candidato = if n == 1 {
                nombre.clone()
            } else {
                format!("{nombre}.{n}")
            };
            let info = papelera.join("info").join(format!("{candidato}.trashinfo"));
            let f = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(&info);
            let mut f = match f {
                Ok(f) => f,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e.into()),
            };
            let destino = papelera.join("files").join(&candidato);
            if destino.exists() {
                drop(f);
                let _ = std::fs::remove_file(&info);
                continue;
            }
            write!(
                f,
                "[Trash Info]\nPath={}\nDeletionDate={}\n",
                codificar(&absoluta),
                fecha_local()
            )?;
            f.sync_all()?;
            if let Err(e) = std::fs::rename(&absoluta, &destino) {
                let _ = std::fs::remove_file(&info);
                return Err(e.into());
            }
            return Ok(());
        }
        Err(io::Error::other("la papelera está llena de nombres iguales").into())
    }

    pub(super) fn donde_esta(original: &Path) -> Option<PathBuf> {
        let absoluta = std::fs::canonicalize(original.parent()?)
            .ok()?
            .join(original.file_name()?);
        let papelera = papelera_para(&absoluta).ok()?;
        let buscado = format!("Path={}\n", codificar(&absoluta));
        for e in std::fs::read_dir(papelera.join("info")).ok()?.flatten() {
            let Ok(texto) = std::fs::read_to_string(e.path()) else {
                continue;
            };
            if texto.contains(&buscado) {
                let n = e.file_name().to_string_lossy().into_owned();
                let n = n.strip_suffix(".trashinfo")?.to_string();
                let p = papelera.join("files").join(n);
                if p.exists() {
                    return Some(p);
                }
            }
        }
        None
    }
}
