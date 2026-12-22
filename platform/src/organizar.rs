//! Renombrar, mover y crear carpetas dentro de una carpeta compartida desde la app (set J de
//! la fase 1: HU-1.23; ARQ 9.7, SEC-07).
//!
//! Las rutas son relativas a la carpeta compartida (`raiz`), con `/`. Nada de lo que hay por
//! el camino puede ser un enlace (simbólico, de unión o un punto de montaje): **no se siguen
//! enlaces**. Lo que se mueve se coloca **sin sustituir nunca** lo que haya: si el destino
//! existe, es un error (salvo que sea el mismo archivo con otras mayúsculas, que es un
//! renombrado de mayúsculas en Windows y macOS).
//!
//! - **Windows.** El origen se abre por su ruta completa con el prefijo `\\?\` (que admite
//!   nombres como `CON.txt` o `informe.`, los que hay que poder corregir), sin seguir puntos
//!   de reanálisis; la carpeta de destino, igual. El renombrado es
//!   `NtSetInformationFile(FileRenameInformation)` con `RootDirectory` = el manejador de la
//!   carpeta de destino y solo el nombre nuevo: el destino se resuelve por manejador, no por
//!   texto. (`SetFileInformationByHandle(FileRenameInfo)` lo rechaza con «El parámetro no es
//!   correcto», error 87: visto en el PC el 2026-12-18; por eso se llama a `ntdll`.) Una
//!   carpeta nueva se crea con `CreateDirectoryW` tras comprobar el camino.
//! - **macOS y Linux.** Cada carpeta del camino se abre con `openat(…, O_NOFOLLOW |
//!   O_DIRECTORY)` desde la anterior, y se renombra con `renameatx_np(RENAME_EXCL)` o
//!   `renameat2(RENAME_NOREPLACE)` entre esos descriptores; la carpeta nueva, con `mkdirat`.

use std::fmt;
use std::io;
use std::path::Path;

/// Por qué no se pudo organizar.
#[derive(Debug)]
pub enum ErrorOrganizar {
    /// Ya hay algo con ese nombre en el destino.
    Existe,
    /// El origen (o la carpeta de destino) no está.
    NoEsta,
    /// Por el camino hay un enlace, que no se sigue.
    Enlace,
    /// Otro programa lo tiene abierto sin dejar renombrarlo.
    EnUso,
    /// Otro error del sistema.
    Io(io::Error),
}

impl fmt::Display for ErrorOrganizar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Existe => write!(f, "ya hay un elemento con ese nombre en el destino"),
            Self::NoEsta => write!(f, "no está en el disco"),
            Self::Enlace => write!(f, "hay un enlace por el camino y no se sigue"),
            Self::EnUso => write!(f, "otro programa lo tiene abierto"),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ErrorOrganizar {}

impl From<io::Error> for ErrorOrganizar {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::AlreadyExists => Self::Existe,
            io::ErrorKind::NotFound => Self::NoEsta,
            _ => {
                // ERROR_SHARING_VIOLATION (32), ERROR_ACCESS_DENIED (5) con el archivo abierto.
                if cfg!(windows) && matches!(e.raw_os_error(), Some(32 | 33)) {
                    Self::EnUso
                } else {
                    Self::Io(e)
                }
            }
        }
    }
}

fn partes(rel: &str) -> Vec<&str> {
    rel.split('/').filter(|c| !c.is_empty()).collect()
}

fn separar(rel: &str) -> Result<(Vec<&str>, &str), ErrorOrganizar> {
    let mut p = partes(rel);
    let nombre = p.pop().ok_or(ErrorOrganizar::NoEsta)?;
    if nombre == "." || nombre == ".." || p.iter().any(|c| *c == "." || *c == "..") {
        return Err(ErrorOrganizar::NoEsta);
    }
    Ok((p, nombre))
}

/// Renombra o mueve `desde` a `hacia` (rutas relativas a `raiz`), sin sustituir nada.
///
/// # Errors
///
/// [`ErrorOrganizar`].
pub fn renombrar(raiz: &Path, desde: &str, hacia: &str) -> Result<(), ErrorOrganizar> {
    let (pd, nd) = separar(desde)?;
    let (ph, nh) = separar(hacia)?;
    so::renombrar(raiz, &pd, nd, &ph, nh)
}

/// Crea la carpeta `rel` (relativa a `raiz`); su carpeta tiene que existir.
///
/// # Errors
///
/// [`ErrorOrganizar`].
pub fn crear_carpeta(raiz: &Path, rel: &str) -> Result<(), ErrorOrganizar> {
    let (p, n) = separar(rel)?;
    so::crear_carpeta(raiz, &p, n)
}

/// Quita la carpeta `rel` si está vacía (para deshacer una carpeta nueva).
///
/// # Errors
///
/// [`ErrorOrganizar`]; si no está vacía, [`ErrorOrganizar::Existe`].
pub fn quitar_carpeta_vacia(raiz: &Path, rel: &str) -> Result<(), ErrorOrganizar> {
    let (p, n) = separar(rel)?;
    so::quitar_carpeta_vacia(raiz, &p, n)
}

/// Comprueba que `rel` existe y que ni él ni ninguna carpeta del camino es un enlace (antes
/// de enviarlo a la papelera del sistema, set K).
///
/// # Errors
///
/// [`ErrorOrganizar::Enlace`], [`ErrorOrganizar::NoEsta`] u otro del sistema.
pub fn sin_enlaces(raiz: &Path, rel: &str) -> Result<(), ErrorOrganizar> {
    let (p, n) = separar(rel)?;
    so::sin_enlaces(raiz, &p, n)
}

#[cfg(windows)]
#[allow(unsafe_code)] // D-56: llamadas a Windows, cada bloque justificado con `SEGURIDAD:`
mod so {
    use super::*;

    use std::os::windows::ffi::OsStrExt;
    use std::path::PathBuf;

    use windows_sys::Wdk::Storage::FileSystem::{
        FileRenameInformation, NtSetInformationFile, FILE_RENAME_INFORMATION,
    };
    use windows_sys::Win32::Foundation::{
        CloseHandle, RtlNtStatusToDosError, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateDirectoryW, CreateFileW, GetFileInformationByHandle, RemoveDirectoryW,
        BY_HANDLE_FILE_INFORMATION, DELETE, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::IO::IO_STATUS_BLOCK;

    /// `FILE_LIST_DIRECTORY | FILE_ADD_FILE | FILE_ADD_SUBDIRECTORY | FILE_TRAVERSE |
    /// SYNCHRONIZE`: lo que necesita la carpeta de destino.
    const CARPETA_DESTINO: u32 =
        0x0000_0001 | 0x0000_0002 | 0x0000_0004 | 0x0000_0020 | 0x0010_0000;

    struct Manejador(HANDLE);

    impl Drop for Manejador {
        fn drop(&mut self) {
            // SEGURIDAD: lo abrió CreateFileW, es válido y solo se cierra aquí.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    /// La ruta con `\\?\` (o `\\?\UNC\`): sin normalizar nombres reservados ni puntos finales.
    fn literal(raiz: &Path, partes: &[&str]) -> Vec<u16> {
        let mut p = PathBuf::from(raiz);
        for c in partes {
            p.push(c);
        }
        let s = p.as_os_str().to_string_lossy().replace('/', "\\");
        let s = if s.starts_with(r"\\?\") {
            s
        } else if let Some(unc) = s.strip_prefix(r"\\") {
            format!(r"\\?\UNC\{unc}")
        } else {
            format!(r"\\?\{s}")
        };
        std::ffi::OsStr::new(&s).encode_wide().chain([0]).collect()
    }

    fn abrir(ruta: &[u16], acceso: u32) -> io::Result<(Manejador, BY_HANDLE_FILE_INFORMATION)> {
        // SEGURIDAD: ruta terminada en cero; sin seguir puntos de reanálisis; compartiendo
        // todo para no estorbar a otros programas.
        let h = unsafe {
            CreateFileW(
                ruta.as_ptr(),
                acceso,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                std::ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let h = Manejador(h);
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SEGURIDAD: manejador válido y estructura local para la salida.
        if unsafe { GetFileInformationByHandle(h.0, &mut info) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((h, info))
    }

    /// Comprueba que cada carpeta del camino existe y no es un enlace.
    fn camino(raiz: &Path, carpetas: &[&str]) -> Result<(), ErrorOrganizar> {
        for i in 0..=carpetas.len() {
            let (_, info) = abrir(&literal(raiz, &carpetas[..i]), FILE_READ_ATTRIBUTES)?;
            if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(ErrorOrganizar::Enlace);
            }
            if info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY == 0 {
                return Err(ErrorOrganizar::NoEsta);
            }
        }
        Ok(())
    }

    pub(super) fn sin_enlaces(
        raiz: &Path,
        padre: &[&str],
        nombre: &str,
    ) -> Result<(), ErrorOrganizar> {
        camino(raiz, padre)?;
        let mut p = padre.to_vec();
        p.push(nombre);
        let (_, info) = abrir(&literal(raiz, &p), FILE_READ_ATTRIBUTES)?;
        if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(ErrorOrganizar::Enlace);
        }
        Ok(())
    }

    fn mismo(a: &BY_HANDLE_FILE_INFORMATION, b: &BY_HANDLE_FILE_INFORMATION) -> bool {
        a.dwVolumeSerialNumber == b.dwVolumeSerialNumber
            && a.nFileIndexHigh == b.nFileIndexHigh
            && a.nFileIndexLow == b.nFileIndexLow
    }

    pub(super) fn renombrar(
        raiz: &Path,
        pd: &[&str],
        nd: &str,
        ph: &[&str],
        nh: &str,
    ) -> Result<(), ErrorOrganizar> {
        camino(raiz, pd)?;
        camino(raiz, ph)?;
        let mut o = pd.to_vec();
        o.push(nd);
        let (origen, info) = abrir(&literal(raiz, &o), DELETE | FILE_READ_ATTRIBUTES)?;
        if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(ErrorOrganizar::Enlace);
        }
        // Si el destino ya existe, solo se admite que sea el mismo (otras mayúsculas).
        let mut d = ph.to_vec();
        d.push(nh);
        let sustituir = match abrir(&literal(raiz, &d), FILE_READ_ATTRIBUTES) {
            Ok((_, otro)) if mismo(&otro, &info) => true,
            Ok(_) => return Err(ErrorOrganizar::Existe),
            Err(_) => false,
        };
        let (carpeta, _) = abrir(&literal(raiz, ph), CARPETA_DESTINO)?;
        let nombre: Vec<u16> = std::ffi::OsStr::new(nh).encode_wide().collect();
        let base = std::mem::offset_of!(FILE_RENAME_INFORMATION, FileName);
        let bytes = base + (nombre.len() + 1) * 2;
        // Memoria alineada a 8 para la estructura, con sitio para el nombre.
        let mut buf = vec![0u64; bytes.div_ceil(8)];
        let p = buf.as_mut_ptr().cast::<FILE_RENAME_INFORMATION>();
        // SEGURIDAD: `buf` es lo bastante grande y está alineado; se escriben los campos de la
        // estructura y el nombre justo después de `FileName`, dentro de `buf`.
        unsafe {
            (*p).Anonymous.Flags = u32::from(sustituir);
            (*p).RootDirectory = carpeta.0;
            (*p).FileNameLength = u32::try_from(nombre.len() * 2).unwrap_or(u32::MAX);
            let destino = buf.as_mut_ptr().cast::<u8>().add(base).cast::<u16>();
            std::ptr::copy_nonoverlapping(nombre.as_ptr(), destino, nombre.len());
        }
        let mut io_estado = IO_STATUS_BLOCK::default();
        // SEGURIDAD: manejador abierto con DELETE; `buf` contiene una FILE_RENAME_INFORMATION
        // válida de `bytes` bytes; la carpeta de destino sigue abierta mientras dura la
        // llamada; `io_estado` es local.
        let estado = unsafe {
            NtSetInformationFile(
                origen.0,
                &mut io_estado,
                buf.as_ptr().cast(),
                u32::try_from(bytes).unwrap_or(u32::MAX),
                FileRenameInformation,
            )
        };
        if estado < 0 {
            // SEGURIDAD: solo traduce un número.
            let codigo = unsafe { RtlNtStatusToDosError(estado) };
            return Err(
                io::Error::from_raw_os_error(i32::try_from(codigo).unwrap_or(i32::MAX)).into(),
            );
        }
        drop(carpeta);
        Ok(())
    }

    pub(super) fn crear_carpeta(
        raiz: &Path,
        padre: &[&str],
        nombre: &str,
    ) -> Result<(), ErrorOrganizar> {
        camino(raiz, padre)?;
        let mut p = padre.to_vec();
        p.push(nombre);
        let r = literal(raiz, &p);
        // SEGURIDAD: ruta terminada en cero; atributos de seguridad por defecto (heredados).
        if unsafe { CreateDirectoryW(r.as_ptr(), std::ptr::null()) } == 0 {
            return Err(io::Error::last_os_error().into());
        }
        Ok(())
    }

    pub(super) fn quitar_carpeta_vacia(
        raiz: &Path,
        padre: &[&str],
        nombre: &str,
    ) -> Result<(), ErrorOrganizar> {
        camino(raiz, padre)?;
        let mut p = padre.to_vec();
        p.push(nombre);
        let r = literal(raiz, &p);
        let (_, info) = abrir(&r, FILE_READ_ATTRIBUTES)?;
        if info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(ErrorOrganizar::Enlace);
        }
        // SEGURIDAD: ruta terminada en cero. Solo quita carpetas vacías.
        if unsafe { RemoveDirectoryW(r.as_ptr()) } == 0 {
            let e = io::Error::last_os_error();
            // ERROR_DIR_NOT_EMPTY
            return Err(if e.raw_os_error() == Some(145) {
                ErrorOrganizar::Existe
            } else {
                e.into()
            });
        }
        Ok(())
    }
}

#[cfg(unix)]
#[allow(unsafe_code)] // llamadas a libc, cada bloque justificado con `SEGURIDAD:`
mod so {
    use super::*;

    use std::ffi::CString;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
    use std::os::unix::ffi::OsStrExt;

    fn c(s: &str) -> io::Result<CString> {
        CString::new(s.as_bytes()).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))
    }

    /// Abre la carpeta `raiz` y, desde ella, cada carpeta de `carpetas` sin seguir enlaces.
    fn abrir_camino(raiz: &Path, carpetas: &[&str]) -> Result<OwnedFd, ErrorOrganizar> {
        let r = CString::new(raiz.as_os_str().as_bytes())
            .map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        // SEGURIDAD: ruta terminada en cero; el descriptor pasa a un OwnedFd que lo cierra.
        let fd = unsafe {
            libc::open(
                r.as_ptr(),
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            return Err(io::Error::last_os_error().into());
        }
        // SEGURIDAD: descriptor recién abierto y válido.
        let mut actual = unsafe { OwnedFd::from_raw_fd(fd) };
        for parte in carpetas {
            let n = c(parte)?;
            // SEGURIDAD: descriptor válido y nombre terminado en cero; O_NOFOLLOW hace que un
            // enlace falle con ELOOP en vez de seguirlo.
            let fd = unsafe {
                libc::openat(
                    actual.as_raw_fd(),
                    n.as_ptr(),
                    libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
                )
            };
            if fd < 0 {
                let e = io::Error::last_os_error();
                return Err(match e.raw_os_error() {
                    Some(libc::ELOOP) => ErrorOrganizar::Enlace,
                    Some(libc::ENOTDIR) => {
                        if es_enlace(&actual, parte) {
                            ErrorOrganizar::Enlace
                        } else {
                            ErrorOrganizar::NoEsta
                        }
                    }
                    _ => e.into(),
                });
            }
            // SEGURIDAD: descriptor recién abierto y válido.
            actual = unsafe { OwnedFd::from_raw_fd(fd) };
        }
        Ok(actual)
    }

    fn estado(dir: &OwnedFd, nombre: &str) -> Option<libc::stat> {
        let n = c(nombre).ok()?;
        // SEGURIDAD: `stat` es una estructura de datos planos; se rellena entera o se descarta.
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        // SEGURIDAD: descriptor y nombre válidos; sin seguir enlaces.
        let r = unsafe {
            libc::fstatat(
                dir.as_raw_fd(),
                n.as_ptr(),
                &mut st,
                libc::AT_SYMLINK_NOFOLLOW,
            )
        };
        (r == 0).then_some(st)
    }

    fn es_enlace(dir: &OwnedFd, nombre: &str) -> bool {
        estado(dir, nombre).is_some_and(|s| s.st_mode & libc::S_IFMT == libc::S_IFLNK)
    }

    pub(super) fn sin_enlaces(
        raiz: &Path,
        padre: &[&str],
        nombre: &str,
    ) -> Result<(), ErrorOrganizar> {
        let dir = abrir_camino(raiz, padre)?;
        match estado(&dir, nombre) {
            None => Err(ErrorOrganizar::NoEsta),
            Some(s) if s.st_mode & libc::S_IFMT == libc::S_IFLNK => Err(ErrorOrganizar::Enlace),
            Some(_) => Ok(()),
        }
    }

    pub(super) fn renombrar(
        raiz: &Path,
        pd: &[&str],
        nd: &str,
        ph: &[&str],
        nh: &str,
    ) -> Result<(), ErrorOrganizar> {
        let origen = abrir_camino(raiz, pd)?;
        let destino = abrir_camino(raiz, ph)?;
        let Some(so) = estado(&origen, nd) else {
            return Err(ErrorOrganizar::NoEsta);
        };
        if so.st_mode & libc::S_IFMT == libc::S_IFLNK {
            return Err(ErrorOrganizar::Enlace);
        }
        // El mismo archivo con otras mayúsculas (macOS): se renombra sin la exclusión.
        let mismo =
            estado(&destino, nh).is_some_and(|sd| sd.st_dev == so.st_dev && sd.st_ino == so.st_ino);
        let (a, b) = (c(nd)?, c(nh)?);
        // SEGURIDAD: descriptores de carpeta válidos y nombres terminados en cero.
        let r = unsafe {
            if mismo {
                libc::renameat(
                    origen.as_raw_fd(),
                    a.as_ptr(),
                    destino.as_raw_fd(),
                    b.as_ptr(),
                )
            } else {
                renombrar_sin_sustituir(origen.as_raw_fd(), &a, destino.as_raw_fd(), &b)
            }
        };
        if r != 0 {
            return Err(io::Error::last_os_error().into());
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    unsafe fn renombrar_sin_sustituir(
        da: libc::c_int,
        a: &CString,
        db: libc::c_int,
        b: &CString,
    ) -> libc::c_int {
        // SEGURIDAD: lo garantiza quien llama (descriptores y nombres válidos).
        unsafe { libc::renameat2(da, a.as_ptr(), db, b.as_ptr(), libc::RENAME_NOREPLACE) }
    }

    #[cfg(not(target_os = "linux"))]
    unsafe fn renombrar_sin_sustituir(
        da: libc::c_int,
        a: &CString,
        db: libc::c_int,
        b: &CString,
    ) -> libc::c_int {
        // SEGURIDAD: lo garantiza quien llama (descriptores y nombres válidos).
        unsafe { libc::renameatx_np(da, a.as_ptr(), db, b.as_ptr(), libc::RENAME_EXCL) }
    }

    pub(super) fn crear_carpeta(
        raiz: &Path,
        padre: &[&str],
        nombre: &str,
    ) -> Result<(), ErrorOrganizar> {
        let p = abrir_camino(raiz, padre)?;
        let n = c(nombre)?;
        // SEGURIDAD: descriptor de carpeta válido y nombre terminado en cero.
        if unsafe { libc::mkdirat(p.as_raw_fd(), n.as_ptr(), 0o777) } != 0 {
            return Err(io::Error::last_os_error().into());
        }
        Ok(())
    }

    pub(super) fn quitar_carpeta_vacia(
        raiz: &Path,
        padre: &[&str],
        nombre: &str,
    ) -> Result<(), ErrorOrganizar> {
        let p = abrir_camino(raiz, padre)?;
        if es_enlace(&p, nombre) {
            return Err(ErrorOrganizar::Enlace);
        }
        let n = c(nombre)?;
        // SEGURIDAD: descriptor de carpeta válido y nombre terminado en cero; AT_REMOVEDIR
        // solo quita carpetas vacías.
        if unsafe { libc::unlinkat(p.as_raw_fd(), n.as_ptr(), libc::AT_REMOVEDIR) } != 0 {
            let e = io::Error::last_os_error();
            return Err(match e.raw_os_error() {
                Some(libc::ENOTEMPTY | libc::EEXIST) => ErrorOrganizar::Existe,
                _ => e.into(),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn carpeta(nombre: &str) -> atmosphere_core::pruebas::CarpetaDePrueba {
        atmosphere_core::pruebas::CarpetaDePrueba::nueva(nombre).unwrap()
    }

    #[test]
    fn renombra_mueve_y_no_sustituye() {
        let d = carpeta("organizar-renombrar");
        let r = d.ruta();
        std::fs::create_dir_all(r.join("a/b")).unwrap();
        std::fs::write(r.join("a/nota.txt"), b"1").unwrap();
        std::fs::write(r.join("a/b/otra.txt"), b"2").unwrap();
        renombrar(r, "a/nota.txt", "a/apunte.txt").unwrap();
        assert!(r.join("a/apunte.txt").exists() && !r.join("a/nota.txt").exists());
        renombrar(r, "a/apunte.txt", "a/b/apunte.txt").unwrap();
        assert_eq!(std::fs::read(r.join("a/b/apunte.txt")).unwrap(), b"1");
        assert!(matches!(
            renombrar(r, "a/b/apunte.txt", "a/b/otra.txt"),
            Err(ErrorOrganizar::Existe)
        ));
        assert_eq!(
            std::fs::read(r.join("a/b/otra.txt")).unwrap(),
            b"2",
            "intacto"
        );
        assert!(matches!(
            renombrar(r, "a/no-esta.txt", "a/x.txt"),
            Err(ErrorOrganizar::NoEsta)
        ));
        // Una carpeta entera, con lo de dentro.
        renombrar(r, "a/b", "b2").unwrap();
        assert!(r.join("b2/otra.txt").exists());
        crear_carpeta(r, "b2/nueva").unwrap();
        assert!(r.join("b2/nueva").is_dir());
        assert!(matches!(
            crear_carpeta(r, "b2/nueva"),
            Err(ErrorOrganizar::Existe)
        ));
        quitar_carpeta_vacia(r, "b2/nueva").unwrap();
        assert!(!r.join("b2/nueva").exists());
        assert!(matches!(
            quitar_carpeta_vacia(r, "b2"),
            Err(ErrorOrganizar::Existe)
        ));
    }

    #[cfg(unix)]
    #[test]
    fn no_sigue_enlaces() {
        let d = carpeta("organizar-enlaces");
        let r = d.ruta();
        let fuera = carpeta("organizar-enlaces-fuera");
        std::fs::write(fuera.ruta().join("secreto.txt"), b"s").unwrap();
        std::fs::create_dir_all(r.join("dentro")).unwrap();
        std::os::unix::fs::symlink(fuera.ruta(), r.join("atajo")).unwrap();
        std::fs::write(r.join("dentro/x.txt"), b"x").unwrap();
        assert!(matches!(
            renombrar(r, "atajo/secreto.txt", "dentro/robado.txt"),
            Err(ErrorOrganizar::Enlace)
        ));
        assert!(matches!(
            renombrar(r, "dentro/x.txt", "atajo/x.txt"),
            Err(ErrorOrganizar::Enlace)
        ));
        assert!(matches!(
            crear_carpeta(r, "atajo/nueva"),
            Err(ErrorOrganizar::Enlace)
        ));
        assert!(fuera.ruta().join("secreto.txt").exists());
        assert!(!fuera.ruta().join("x.txt").exists());
    }
}
