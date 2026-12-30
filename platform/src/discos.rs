//! Discos que se conectan y se desconectan, y carpetas que cambian de sitio (set P de la fase
//! 1, HU-1.41; ARQ 6.5, DUD-26, `D-90`).
//!
//! - [`id_de_carpeta`]: qué carpeta es, por su identificador en el sistema de archivos, no por
//!   su ruta.
//! - [`donde_monta`]: dónde está ahora un disco, por su identificador (en Windows, el GUID del
//!   volumen, que no cambia con la letra).
//! - [`buscar_por_id`]: dónde está ahora una carpeta que se movió dentro de su disco.
//! - [`Vigia`]: avisa cuando el sistema quiere quitar el disco («Quitar hardware con
//!   seguridad», «Expulsar»), para soltarlo a tiempo. Solo en Windows; en los demás no avisa.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Identificador de una carpeta en su sistema de archivos (NTFS o inodo). El mismo que se
/// guarda en `space.root_folder_fs_id`.
///
/// # Errors
///
/// Si no existe o no se puede leer.
pub fn id_de_carpeta(ruta: &Path) -> io::Result<u64> {
    if cfg!(windows) {
        crate::usn::id_archivo(ruta)
    } else {
        crate::carpetas::identidad_de_archivo(ruta).map(|i| i.indice)
    }
}

/// La raíz donde está montado ahora el volumen `id` (el de
/// [`crate::carpetas::Volumen::id`]), si está conectado.
pub fn donde_monta(id: &str) -> Option<PathBuf> {
    so::donde_monta(id)
}

/// Las raíces de los discos conectados. En Windows no hace falta (se busca por el
/// identificador del volumen) y devuelve una lista vacía.
pub fn conectados() -> Vec<PathBuf> {
    so::conectados()
}

/// Dónde está ahora la carpeta con ese identificador en el volumen montado en `raiz`. `None`
/// si ya no existe.
///
/// # Errors
///
/// Los del sistema de archivos.
pub fn buscar_por_id(raiz: &Path, id: u64) -> io::Result<Option<PathBuf>> {
    so::buscar_por_id(raiz, id)
}

/// Si una ruta está en la papelera del sistema.
pub fn en_la_papelera(ruta: &Path) -> bool {
    let mut antes = String::new();
    for c in ruta.components() {
        let c = c.as_os_str().to_string_lossy();
        if c.eq_ignore_ascii_case("$Recycle.Bin")
            || c == ".Trash"
            || c == ".Trashes"
            || c.starts_with(".Trash-")
            || (c == "files" && antes == "Trash")
        {
            return true;
        }
        antes = c.into_owned();
    }
    false
}

/// Lo que dice el sistema de un disco.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AvisoDisco {
    /// Alguien quiere quitarlo o bloquearlo: hay que soltarlo antes de volver.
    QuiereQuitarse,
    /// Al final no se quitó.
    NoSeQuito,
    /// Ya no está.
    Quitado,
}

/// Lo que se hace con un aviso. Devuelve si se puede quitar (solo cuenta en
/// [`AvisoDisco::QuiereQuitarse`]). Se llama desde un hilo del sistema.
pub type AlAvisar = Arc<dyn Fn(AvisoDisco) -> bool + Send + Sync>;

/// Escucha los avisos del sistema sobre un disco hasta que se suelta.
///
/// No se puede soltar desde dentro de [`AlAvisar`]: esperaría a que terminase él mismo.
pub struct Vigia {
    #[allow(dead_code)] // en Linux y macOS está vacío
    interno: so::Vigia,
}

impl std::fmt::Debug for Vigia {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Vigia")
    }
}

impl Vigia {
    /// Empieza a escuchar el volumen `id`.
    ///
    /// # Errors
    ///
    /// Si el disco no está o el sistema no lo admite.
    pub fn nuevo(id: &str, al_avisar: AlAvisar) -> io::Result<Self> {
        Ok(Vigia {
            interno: so::Vigia::nuevo(id, al_avisar)?,
        })
    }
}

/// Bloquea un volumen, como hace el Explorador al expulsarlo: solo se puede si nadie tiene nada
/// abierto en él. Lo usan las pruebas (necesita administrador). Al soltarlo se desbloquea.
///
/// # Errors
///
/// «Acceso denegado» si alguien lo está usando.
#[cfg(windows)]
#[doc(hidden)]
pub fn bloquear(id: &str) -> io::Result<impl Drop> {
    so::bloquear(id)
}

#[cfg(windows)]
#[allow(unsafe_code)] // D-56: llamadas a Windows, cada bloque justificado con `SEGURIDAD:`
mod so {
    use super::{io, AlAvisar, AvisoDisco, Path, PathBuf};

    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::sync::Mutex;

    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Register_Notification, CM_Unregister_Notification, CM_NOTIFY_ACTION,
        CM_NOTIFY_ACTION_DEVICECUSTOMEVENT, CM_NOTIFY_ACTION_DEVICEQUERYREMOVE,
        CM_NOTIFY_ACTION_DEVICEQUERYREMOVEFAILED, CM_NOTIFY_ACTION_DEVICEREMOVECOMPLETE,
        CM_NOTIFY_ACTION_DEVICEREMOVEPENDING, CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER,
        CM_NOTIFY_FILTER_TYPE_DEVICEHANDLE, CR_SUCCESS, HCMNOTIFICATION,
    };
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, ERROR_INVALID_PARAMETER,
        ERROR_SUCCESS, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FileIdType, GetFinalPathNameByHandleW, GetVolumePathNamesForVolumeNameW,
        OpenFileById, FILE_FLAG_BACKUP_SEMANTICS, FILE_ID_DESCRIPTOR, FILE_READ_ATTRIBUTES,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Ioctl::FSCTL_LOCK_VOLUME;
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::UI::WindowsAndMessaging::GUID_IO_VOLUME_LOCK;

    pub(super) struct Manejador(HANDLE);

    // SEGURIDAD: un HANDLE de Windows se puede usar y cerrar desde cualquier hilo.
    unsafe impl Send for Manejador {}

    impl Drop for Manejador {
        fn drop(&mut self) {
            // SEGURIDAD: lo abrió CreateFileW u OpenFileById, es válido y solo se cierra aquí.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    fn ancho(s: &std::ffi::OsStr) -> Vec<u16> {
        s.encode_wide().chain([0]).collect()
    }

    /// Abre algo que existe solo para mirarlo, compartiendo todo.
    fn abrir(ruta: &std::ffi::OsStr) -> io::Result<Manejador> {
        let r = ancho(ruta);
        // SEGURIDAD: ruta terminada en cero; sin atributos de seguridad ni plantilla.
        let h = unsafe {
            CreateFileW(
                r.as_ptr(),
                FILE_READ_ATTRIBUTES,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                std::ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(Manejador(h))
    }

    pub(super) fn donde_monta(id: &str) -> Option<PathBuf> {
        if !id.starts_with(r"\\?\Volume{") {
            // Sin GUID (no debería: las unidades de red no se comparten).
            return None;
        }
        let nombre = ancho(std::ffi::OsStr::new(id));
        let mut buf = vec![0u16; 1024];
        for _ in 0..2 {
            let mut largo = 0u32;
            // SEGURIDAD: nombre terminado en cero; búfer propio con su longitud; un `u32`
            // local.
            let ok = unsafe {
                GetVolumePathNamesForVolumeNameW(
                    nombre.as_ptr(),
                    buf.as_mut_ptr(),
                    u32::try_from(buf.len()).unwrap_or(0),
                    &mut largo,
                )
            };
            if ok != 0 {
                // Varias rutas terminadas en cero y una vacía al final; la primera vale.
                let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
                return (n > 0).then(|| PathBuf::from(OsString::from_wide(&buf[..n])));
            }
            if largo as usize <= buf.len() {
                return None;
            }
            buf = vec![0u16; largo as usize];
        }
        None
    }

    pub(super) fn conectados() -> Vec<PathBuf> {
        Vec::new()
    }

    pub(super) fn buscar_por_id(raiz: &Path, id: u64) -> io::Result<Option<PathBuf>> {
        let volumen = abrir(raiz.as_os_str())?;
        let mut d = FILE_ID_DESCRIPTOR {
            dwSize: u32::try_from(std::mem::size_of::<FILE_ID_DESCRIPTOR>()).unwrap_or(0),
            Type: FileIdType,
            ..Default::default()
        };
        // El identificador, los mismos 64 bits con signo.
        d.Anonymous.FileId = i64::from_ne_bytes(id.to_ne_bytes());
        // SEGURIDAD: volumen abierto; descriptor local con su tamaño; sin atributos.
        let h = unsafe {
            OpenFileById(
                volumen.0,
                &d,
                FILE_READ_ATTRIBUTES,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                FILE_FLAG_BACKUP_SEMANTICS,
            )
        };
        if h == INVALID_HANDLE_VALUE {
            // SEGURIDAD: sin argumentos.
            let e = unsafe { GetLastError() };
            // NTFS dice «parámetro no válido» si ese identificador ya no existe.
            if e == ERROR_INVALID_PARAMETER || e == ERROR_FILE_NOT_FOUND {
                return Ok(None);
            }
            return Err(io::Error::from_raw_os_error(e.cast_signed()));
        }
        let h = Manejador(h);
        let mut buf = vec![0u16; 1024];
        for _ in 0..2 {
            // SEGURIDAD: manejador abierto; búfer propio con su longitud; 0 = con letra de
            // unidad y normalizada.
            let n = unsafe {
                GetFinalPathNameByHandleW(
                    h.0,
                    buf.as_mut_ptr(),
                    u32::try_from(buf.len()).unwrap_or(0),
                    0,
                )
            } as usize;
            if n == 0 {
                return Err(io::Error::last_os_error());
            }
            if n < buf.len() {
                let p = PathBuf::from(OsString::from_wide(&buf[..n]));
                return Ok(Some(crate::carpetas::sin_prefijo(&p)));
            }
            buf = vec![0u16; n + 1];
        }
        Err(io::Error::other("la ruta es demasiado larga"))
    }

    pub(super) fn bloquear(id: &str) -> io::Result<Manejador> {
        let r = ancho(std::ffi::OsStr::new(id.trim_end_matches('\\')));
        // SEGURIDAD: ruta terminada en cero; sin atributos de seguridad ni plantilla.
        let h = unsafe {
            CreateFileW(
                r.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let h = Manejador(h);
        let mut n = 0u32;
        // SEGURIDAD: volumen abierto; la petición no lleva datos ni devuelve nada.
        let ok = unsafe {
            DeviceIoControl(
                h.0,
                FSCTL_LOCK_VOLUME,
                std::ptr::null(),
                0,
                std::ptr::null_mut(),
                0,
                &mut n,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(h)
    }

    /// Lo que usa la llamada del sistema.
    struct Contexto {
        /// El disco abierto: con él se piden los avisos y hay que cerrarlo para que se vaya.
        disco: Mutex<Option<Manejador>>,
        al_avisar: AlAvisar,
    }

    pub(super) struct Vigia {
        aviso: HCMNOTIFICATION,
        contexto: *mut Contexto,
    }

    // SEGURIDAD: el identificador del aviso se puede soltar desde cualquier hilo y el contexto
    // solo lo usa la llamada del sistema, que `CM_Unregister_Notification` espera.
    unsafe impl Send for Vigia {}

    /// SEGURIDAD: el sistema la llama con el contexto que se dio al registrar, vivo hasta que
    /// `CM_Unregister_Notification` vuelve, y con datos válidos mientras dura la llamada.
    unsafe extern "system" fn llamada(
        _aviso: HCMNOTIFICATION,
        contexto: *const core::ffi::c_void,
        accion: CM_NOTIFY_ACTION,
        datos: *const CM_NOTIFY_EVENT_DATA,
        _tamano: u32,
    ) -> u32 {
        // SEGURIDAD: ver arriba.
        let c = unsafe { &*contexto.cast::<Contexto>() };
        let soltar = || {
            if let Ok(mut d) = c.disco.lock() {
                d.take();
            }
            (c.al_avisar)(AvisoDisco::QuiereQuitarse)
        };
        match accion {
            CM_NOTIFY_ACTION_DEVICEQUERYREMOVE => {
                if !soltar() {
                    return ERROR_CANCELLED;
                }
            }
            CM_NOTIFY_ACTION_DEVICEQUERYREMOVEFAILED => {
                (c.al_avisar)(AvisoDisco::NoSeQuito);
            }
            CM_NOTIFY_ACTION_DEVICEREMOVEPENDING | CM_NOTIFY_ACTION_DEVICEREMOVECOMPLETE => {
                if let Ok(mut d) = c.disco.lock() {
                    d.take();
                }
                (c.al_avisar)(AvisoDisco::Quitado);
            }
            // «Expulsar» en el Explorador bloquea antes el volumen y solo puede si nadie tiene
            // nada abierto; lo vuelve a intentar unos segundos.
            CM_NOTIFY_ACTION_DEVICECUSTOMEVENT if !datos.is_null() => {
                // SEGURIDAD: datos válidos durante la llamada; con un filtro de manejador, la
                // parte que vale de la unión es `DeviceHandle`.
                let g = unsafe { (*datos).u.DeviceHandle.EventGuid };
                let l = GUID_IO_VOLUME_LOCK;
                if (g.data1, g.data2, g.data3, g.data4) == (l.data1, l.data2, l.data3, l.data4) {
                    soltar();
                }
            }
            _ => {}
        }
        ERROR_SUCCESS
    }

    impl Vigia {
        pub(super) fn nuevo(id: &str, al_avisar: AlAvisar) -> io::Result<Self> {
            // El volumen en sí (sin la barra final), no su carpeta raíz.
            let disco = abrir(std::ffi::OsStr::new(id.trim_end_matches('\\')))?;
            let mut filtro = CM_NOTIFY_FILTER {
                cbSize: u32::try_from(std::mem::size_of::<CM_NOTIFY_FILTER>()).unwrap_or(0),
                FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEHANDLE,
                ..Default::default()
            };
            filtro.u.DeviceHandle.hTarget = disco.0;
            let contexto = Box::into_raw(Box::new(Contexto {
                disco: Mutex::new(Some(disco)),
                al_avisar,
            }));
            let mut aviso: HCMNOTIFICATION = std::ptr::null_mut();
            // SEGURIDAD: filtro local con su tamaño y un manejador abierto; el contexto vive
            // hasta después de soltar el aviso (`Drop`).
            let r = unsafe {
                CM_Register_Notification(&filtro, contexto.cast(), Some(llamada), &mut aviso)
            };
            if r != CR_SUCCESS {
                // SEGURIDAD: lo acaba de crear `Box::into_raw` y nadie más lo tiene.
                drop(unsafe { Box::from_raw(contexto) });
                return Err(io::Error::other(format!(
                    "el sistema no avisa de ese disco (código {r})"
                )));
            }
            Ok(Vigia { aviso, contexto })
        }
    }

    impl Drop for Vigia {
        fn drop(&mut self) {
            // SEGURIDAD: aviso registrado en `nuevo` y soltado una sola vez; vuelve cuando no
            // queda ninguna llamada en marcha, y entonces nadie más usa el contexto.
            unsafe {
                CM_Unregister_Notification(self.aviso);
                drop(Box::from_raw(self.contexto));
            }
        }
    }
}

#[cfg(not(windows))]
mod so {
    use super::{io, AlAvisar, Path, PathBuf};

    pub(super) fn donde_monta(id: &str) -> Option<PathBuf> {
        // El identificador es la ruta donde estaba montado: vale si hay un disco ahí.
        let p = PathBuf::from(id);
        crate::carpetas::volumen_de(&p)
            .is_ok_and(|v| v.id == id)
            .then_some(p)
    }

    #[cfg(target_os = "macos")]
    pub(super) fn conectados() -> Vec<PathBuf> {
        std::fs::read_dir("/Volumes")
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect()
    }

    #[cfg(not(target_os = "macos"))]
    pub(super) fn conectados() -> Vec<PathBuf> {
        std::fs::read_to_string("/proc/self/mounts")
            .unwrap_or_default()
            .lines()
            .filter_map(|l| {
                let mut c = l.split(' ');
                let (disco, punto) = (c.next()?, c.next()?);
                disco
                    .starts_with("/dev/")
                    .then(|| PathBuf::from(punto.replace("\\040", " ")))
            })
            .collect()
    }

    #[cfg(target_os = "macos")]
    #[allow(unsafe_code)] // llamada a libc, justificada con `SEGURIDAD:`
    pub(super) fn buscar_por_id(raiz: &Path, id: u64) -> io::Result<Option<PathBuf>> {
        use std::os::fd::AsRawFd;
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::MetadataExt;
        let dev = std::fs::metadata(raiz)?.dev();
        // El sistema da acceso por volumen e inodo en `/.vol`.
        let f = match std::fs::File::open(format!("/.vol/{dev}/{id}")) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let mut buf = vec![0u8; libc::PATH_MAX as usize];
        // SEGURIDAD: descriptor abierto; F_GETPATH escribe como mucho PATH_MAX bytes.
        if unsafe { libc::fcntl(f.as_raw_fd(), libc::F_GETPATH, buf.as_mut_ptr()) } == -1 {
            return Err(io::Error::last_os_error());
        }
        let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
        Ok(Some(PathBuf::from(std::ffi::OsStr::from_bytes(&buf[..n]))))
    }

    /// Linux no tiene esa búsqueda sin permisos especiales: se recorren las carpetas (sirve a
    /// las pruebas; Atmosphere no se publica para Linux).
    #[cfg(not(target_os = "macos"))]
    pub(super) fn buscar_por_id(raiz: &Path, id: u64) -> io::Result<Option<PathBuf>> {
        use std::os::unix::fs::MetadataExt;
        const TOPE: usize = 200_000;
        let dev = std::fs::metadata(raiz)?.dev();
        let mut cola = std::collections::VecDeque::from([raiz.to_path_buf()]);
        let mut vistas = 0;
        while let Some(c) = cola.pop_front() {
            for e in std::fs::read_dir(&c).into_iter().flatten().flatten() {
                let Ok(m) = e.metadata() else { continue };
                if !m.is_dir() || m.dev() != dev {
                    continue;
                }
                if m.ino() == id {
                    return Ok(Some(e.path()));
                }
                vistas += 1;
                if vistas > TOPE {
                    return Ok(None);
                }
                cola.push_back(e.path());
            }
        }
        Ok(None)
    }

    pub(super) struct Vigia;

    impl Vigia {
        #[allow(clippy::unnecessary_wraps)]
        pub(super) fn nuevo(_: &str, _: AlAvisar) -> io::Result<Self> {
            Ok(Vigia)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use atmosphere_core::pruebas::CarpetaDePrueba;

    /// HU-1.41: una carpeta que cambia de nombre y de sitio en su disco se encuentra por su
    /// identificador; otra con el mismo nombre no es ella, y borrada no aparece.
    #[test]
    fn una_carpeta_movida_se_encuentra_por_su_identificador() {
        let d = CarpetaDePrueba::nueva("discos-buscar").unwrap();
        let raiz = crate::carpetas::canonica(d.ruta()).unwrap();
        let antes = raiz.join("Casa");
        std::fs::create_dir_all(antes.join("dentro")).unwrap();
        std::fs::create_dir(raiz.join("Otra")).unwrap();
        let id = id_de_carpeta(&antes).unwrap();
        let vol = crate::carpetas::volumen_de(&antes).unwrap();
        // En Linux se recorre el disco: desde la carpeta de la prueba.
        let desde = if cfg!(any(windows, target_os = "macos")) {
            vol.raiz.clone()
        } else {
            raiz.clone()
        };
        assert_eq!(buscar_por_id(&desde, id).unwrap(), Some(antes.clone()));
        let ahora = raiz.join("Otra").join("Casa de año nuevo");
        std::fs::rename(&antes, &ahora).unwrap();
        std::fs::create_dir(&antes).unwrap();
        assert_eq!(id_de_carpeta(&ahora).unwrap(), id);
        assert_ne!(id_de_carpeta(&antes).unwrap(), id);
        assert_eq!(buscar_por_id(&desde, id).unwrap(), Some(ahora.clone()));
        std::fs::remove_dir_all(&ahora).unwrap();
        assert_ne!(
            buscar_por_id(&desde, id).unwrap(),
            Some(ahora),
            "borrada, no se encuentra"
        );
        assert_eq!(donde_monta(&vol.id), Some(vol.raiz), "el disco, por su id");
        assert_eq!(
            donde_monta(if cfg!(windows) {
                r"\\?\Volume{00000000-0000-0000-0000-000000000000}\"
            } else {
                "/no/hay/ningun/disco/aqui"
            }),
            None
        );
    }

    #[test]
    fn la_papelera_del_sistema_se_reconoce() {
        for (p, si) in [
            (r"F:\$RECYCLE.BIN\S-1-5-21\$RABC", cfg!(windows)),
            ("/home/x/.local/share/Trash/files/Casa", true),
            ("/Users/x/.Trash/Casa", true),
            ("/Volumes/USB/.Trashes/501/Casa", true),
            ("/mnt/usb/.Trash-1000/files/Casa", true),
            ("/home/x/files/Casa", false),
            ("/home/x/Papelera/Casa", false),
        ] {
            assert_eq!(en_la_papelera(Path::new(p)), si, "{p}");
        }
    }

    /// Los avisos del disco se pueden pedir y soltar sin quedarse esperando.
    #[test]
    fn los_avisos_del_disco_se_piden_y_se_sueltan() {
        let d = CarpetaDePrueba::nueva("discos-vigia").unwrap();
        let vol = crate::carpetas::volumen_de(d.ruta()).unwrap();
        let _v = Vigia::nuevo(&vol.id, Arc::new(|_| true)).unwrap();
    }
}
