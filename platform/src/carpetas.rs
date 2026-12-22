//! Carpetas compartidas en el disco (HU-1.04 y HU-1.05, set B de la fase 1; ARQ 6.1, 6.5 y
//! 6.10; `D-33`, `D-35`).
//!
//! - [`volumen_de`]: de qué volumen es una carpeta, con qué sistema de archivos, si es de red
//!   y cuánto espacio queda; lo que necesitan las comprobaciones de `core::comprobar`.
//! - [`recorrer`]: lee una carpeta entera, deprisa, y entrega lo que encuentra en lotes para
//!   la cola de escritura (`core::cola`). En Windows lee cada carpeta de una vez con
//!   `GetFileInformationByHandleEx(FileIdBothDirectoryInfo)`, que da nombre, tamaño, fecha,
//!   atributos e identificador del archivo sin abrir los archivos uno a uno.
//! - [`preparar_carpeta_interna`]: crea `<volumen>\.atmosphere` oculta y con permisos solo
//!   para el usuario de la app y el sistema (ARQ 6.1).
//!
//! **Lo que no se recorre** (ARQ 6.5): los enlaces y los puntos de reanclaje (también las
//! uniones, `junction`), que pueden apuntar fuera de la carpeta o hacer ciclos; los archivos
//! que están solo en la nube (OneDrive y similares: leerlos los descargaría); y las
//! exclusiones fijas de [`atmosphere_core::nombres::excluido_fijo`]. Se cuentan, no se
//! esconden: el resumen del recorrido dice cuántos hubo.

use std::io;
use std::path::{Path, PathBuf};

use atmosphere_core::cola::ElementoDisco;
use atmosphere_core::nombres::excluido_fijo;

/// Lo que se sabe del volumen de una carpeta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Volumen {
    /// Raíz del volumen (`F:\`).
    pub raiz: PathBuf,
    /// Sistema de archivos (`NTFS`, `FAT32`, `exFAT`, `ReFS`…).
    pub sistema_archivos: String,
    /// Identificador estable del volumen (en Windows, `\\?\Volume{…}\`).
    pub id: String,
    /// Si es una unidad de red.
    pub de_red: bool,
    /// Bytes libres para este usuario y tamaño total, si se pudieron leer.
    pub espacio: Option<(u64, u64)>,
}

/// Sistemas de archivos en los que se puede compartir (`D-33`, `D-35`: en Windows, solo
/// NTFS). Fuera de Windows, provisional hasta la fase de macOS.
pub fn sistemas_admitidos() -> Vec<String> {
    if cfg!(windows) {
        vec!["NTFS".into()]
    } else {
        vec!["local".into()]
    }
}

/// Ruta absoluta y canónica, sin el prefijo `\\?\` de Windows (como la muestra el
/// Explorador).
pub fn canonica(ruta: &Path) -> io::Result<PathBuf> {
    let c = std::fs::canonicalize(ruta)?;
    Ok(sin_prefijo(&c))
}

/// Quita `\\?\` (y convierte `\\?\UNC\servidor\…` en `\\servidor\…`).
pub fn sin_prefijo(ruta: &Path) -> PathBuf {
    let s = ruta.to_string_lossy();
    if let Some(resto) = s.strip_prefix(r"\\?\UNC\") {
        PathBuf::from(format!(r"\\{resto}"))
    } else if let Some(resto) = s.strip_prefix(r"\\?\") {
        PathBuf::from(resto)
    } else {
        ruta.to_path_buf()
    }
}

/// El volumen de `ruta` (que debe existir).
pub fn volumen_de(ruta: &Path) -> io::Result<Volumen> {
    so::volumen_de(ruta)
}

/// Carpetas del sistema que no se pueden compartir, ni nada dentro ni nada que las contenga,
/// con su descripción para el aviso. A estas se añade la carpeta de datos de la app (la pone
/// quien llama, que es quien la conoce).
pub fn carpetas_del_sistema() -> Vec<(PathBuf, String)> {
    use crate::sistema;
    let mut v = Vec::new();
    let mut poner = |p: Option<PathBuf>, desc: &str| {
        if let Some(p) = p {
            v.push((sin_prefijo(&p), desc.to_string()));
        }
    };
    poner(sistema::carpeta_de_windows(), "la carpeta de Windows");
    poner(sistema::carpeta_de_programas(), "la carpeta de programas");
    poner(
        sistema::carpeta_de_programas_x86(),
        "la carpeta de programas de 32 bits",
    );
    poner(
        sistema::carpeta_de_datos_de_programas(),
        "la carpeta de datos de programas",
    );
    v
}

/// Resumen de un recorrido.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recorrido {
    /// Archivos entregados.
    pub archivos: u64,
    /// Carpetas entregadas (sin contar la raíz).
    pub carpetas: u64,
    /// Bytes de los archivos entregados.
    pub bytes: u64,
    /// Enlaces, uniones y otros puntos de reanclaje que no se siguieron.
    pub enlaces: u64,
    /// Las rutas de los primeros enlaces (hasta [`MAX_ENLACES_LISTADOS`]), para el análisis.
    pub lista_enlaces: Vec<String>,
    /// Archivos que están solo en la nube y no se leyeron.
    pub solo_en_la_nube: u64,
    /// Archivos temporales y del sistema (exclusiones fijas).
    pub excluidos: u64,
    /// Ignorados por las reglas (entregados como `excluida`, sin su contenido).
    pub ignorados: u64,
    /// Carpetas que no se pudieron leer, con el error (se sigue con las demás).
    pub sin_leer: Vec<(String, String)>,
    /// Temporales de la propia app que se encontraron (`atmosphere_core::temporales`): ni se
    /// entregan ni se cuentan como excluidos.
    pub temporales_app: Vec<String>,
    /// Si se paró porque quien recibe los lotes lo pidió.
    pub cancelado: bool,
}

/// Una entrada de una carpeta, tal como la da el sistema.
#[derive(Debug, Clone)]
struct Entrada {
    nombre: String,
    carpeta: bool,
    tamano: u64,
    mtime_ns: i64,
    fs_id: Option<u64>,
    enlace: bool,
    solo_nube: bool,
}

/// Recorre `raiz` entera y entrega lo que encuentra en lotes de `por_lote` elementos,
/// siempre cada carpeta antes que su contenido. Si `entregar` devuelve `false`, para.
///
/// Las rutas de los elementos son relativas a `raiz` y con `/`. Si `raiz` no se puede leer,
/// es un error; si una carpeta de dentro no se puede leer, se entrega igual (sin contenido),
/// se anota y se sigue.
pub fn recorrer(
    raiz: &Path,
    por_lote: usize,
    entregar: &mut dyn FnMut(Vec<ElementoDisco>) -> bool,
) -> io::Result<Recorrido> {
    recorrer_con(raiz, "", por_lote, &|_, _| false, entregar)
}

/// Como [`recorrer`], empezando en la subcarpeta `desde` (relativa a `raiz`, con `/`; `""`
/// es la raíz) y con las reglas: lo que `ignorar(ruta, es_carpeta)` diga se entrega marcado
/// como `excluida` y, si es carpeta, sin entrar en ella (set D, `D-34`). Las rutas siguen
/// siendo relativas a `raiz`.
pub fn recorrer_con(
    raiz: &Path,
    desde: &str,
    por_lote: usize,
    ignorar: &dyn Fn(&str, bool) -> bool,
    entregar: &mut dyn FnMut(Vec<ElementoDisco>) -> bool,
) -> io::Result<Recorrido> {
    let por_lote = por_lote.max(1);
    let mut r = Recorrido::default();
    let mut lote = Vec::with_capacity(por_lote);
    // Cada carpeta pendiente con lo que dijo de ella la lista de su madre (la raíz, sin).
    let mut pendientes: Vec<(String, Option<Entrada>)> = vec![(desde.to_string(), None)];
    while let Some((rel, vista)) = pendientes.pop() {
        let ruta = if rel.is_empty() {
            raiz.to_path_buf()
        } else {
            raiz.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR))
        };
        let leida = so::leer_carpeta(&ruta);
        if let Err(e) = &leida {
            if rel == desde {
                return Err(io::Error::new(e.kind(), e.to_string()));
            }
            r.sin_leer.push((rel.clone(), e.to_string()));
        }
        // La carpeta se entrega justo antes que su contenido, con su fecha de verdad: la que
        // da la lista de su madre puede ir con retraso, porque Windows no la actualiza en
        // esa lista cuando cambia lo de dentro (la misma que enseña el Explorador).
        if let Some(v) = vista {
            let propia = leida.as_ref().ok().and_then(|(p, _)| *p);
            r.carpetas += 1;
            lote.push(ElementoDisco {
                ruta: rel.clone(),
                carpeta: true,
                tamano: 0,
                mtime_ns: propia.unwrap_or(v.mtime_ns),
                fs_id: v.fs_id,
                excluida: false,
            });
            if lote.len() >= por_lote && !entregar(std::mem::take(&mut lote)) {
                r.cancelado = true;
                return Ok(r);
            }
        }
        let Ok((_, entradas)) = leida else {
            continue;
        };
        let mut subcarpetas = Vec::new();
        for e in entradas {
            if e.enlace {
                r.enlaces += 1;
                if r.lista_enlaces.len() < MAX_ENLACES_LISTADOS {
                    r.lista_enlaces.push(if rel.is_empty() {
                        e.nombre.clone()
                    } else {
                        format!("{rel}/{}", e.nombre)
                    });
                }
                continue;
            }
            if atmosphere_core::temporales::de_la_app(&e.nombre).is_some() {
                // Un temporal de la propia app (set L, HU-1.43): no se entrega ni se entra
                // en él; se apunta para que el arranque lo limpie si sobra.
                r.temporales_app.push(if rel.is_empty() {
                    e.nombre.clone()
                } else {
                    format!("{rel}/{}", e.nombre)
                });
                continue;
            }
            if excluido_fijo(&e.nombre) {
                r.excluidos += 1;
                continue;
            }
            if e.solo_nube && !e.carpeta {
                r.solo_en_la_nube += 1;
                continue;
            }
            let hija = if rel.is_empty() {
                e.nombre.clone()
            } else {
                format!("{rel}/{}", e.nombre)
            };
            if ignorar(&hija, e.carpeta) {
                r.ignorados += 1;
                lote.push(ElementoDisco {
                    ruta: hija,
                    carpeta: e.carpeta,
                    tamano: if e.carpeta { 0 } else { e.tamano },
                    mtime_ns: e.mtime_ns,
                    fs_id: e.fs_id,
                    excluida: true,
                });
                if lote.len() >= por_lote && !entregar(std::mem::take(&mut lote)) {
                    r.cancelado = true;
                    return Ok(r);
                }
                continue;
            }
            if e.carpeta {
                subcarpetas.push((hija, Some(e)));
                continue;
            }
            r.archivos += 1;
            r.bytes += e.tamano;
            lote.push(ElementoDisco {
                ruta: hija,
                carpeta: false,
                tamano: e.tamano,
                mtime_ns: e.mtime_ns,
                fs_id: e.fs_id,
                excluida: false,
            });
            if lote.len() >= por_lote && !entregar(std::mem::take(&mut lote)) {
                r.cancelado = true;
                return Ok(r);
            }
        }
        // Al revés, para que salgan del montón en orden alfabético (más fácil de seguir).
        subcarpetas.sort_by(|a, b| a.0.cmp(&b.0));
        pendientes.extend(subcarpetas.into_iter().rev());
    }
    if !lote.is_empty() && !entregar(lote) {
        r.cancelado = true;
    }
    Ok(r)
}

/// Cuántos enlaces se listan con su ruta en [`Recorrido::lista_enlaces`].
pub const MAX_ENLACES_LISTADOS: usize = 200;

/// Adónde apunta un enlace y si queda fuera de `raiz` (`None` si no se puede leer).
pub fn destino_de_enlace(raiz: &Path, rel: &str) -> Option<(PathBuf, bool)> {
    let ruta = raiz.join(rel.replace('/', std::path::MAIN_SEPARATOR_STR));
    let destino = std::fs::read_link(&ruta).ok()?;
    let absoluto = if destino.is_absolute() {
        destino.clone()
    } else {
        ruta.parent().unwrap_or(raiz).join(&destino)
    };
    let raiz_c = canonica(raiz).unwrap_or_else(|_| raiz.to_path_buf());
    let fuera = match canonica(&absoluto) {
        Ok(c) => !c.starts_with(&raiz_c),
        // Roto: se mira la ruta escrita, sin resolver.
        Err(_) => !absoluto.starts_with(raiz),
    };
    Some((destino, fuera))
}

/// Nombre de la carpeta interna en cada volumen.
pub const CARPETA_INTERNA: &str = atmosphere_core::espacio::CARPETA_INTERNA;

/// Crea (o deja como debe estar) `<raiz_volumen>\.atmosphere`: oculta y con permisos solo
/// para el usuario actual y el sistema, heredados por todo lo que haya dentro (ARQ 6.1).
pub fn preparar_carpeta_interna(raiz_volumen: &Path) -> io::Result<PathBuf> {
    let c = raiz_volumen.join(CARPETA_INTERNA);
    std::fs::create_dir_all(&c)?;
    so::proteger(&c)?;
    Ok(c)
}

/// Si `ruta` está marcada como oculta (en Windows; fuera, si el nombre empieza por `.`).
pub fn oculta(ruta: &Path) -> io::Result<bool> {
    so::oculta(ruta)
}

/// Permisos de `ruta` en texto (SDDL de la lista de acceso en Windows). Para los tests y el
/// diagnóstico.
pub fn permisos(ruta: &Path) -> io::Result<String> {
    so::permisos(ruta)
}

/// Identidad de un archivo en el disco: volumen, número de archivo y cuántos nombres
/// (enlaces duros) tiene. Dos rutas con el mismo volumen y número son el mismo archivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IdentidadArchivo {
    /// Volumen (número de serie en Windows, dispositivo en los demás).
    pub volumen: u64,
    /// Número de archivo (referencia NTFS, inodo).
    pub indice: u64,
    /// Enlaces duros.
    pub enlaces: u32,
}

/// La [`IdentidadArchivo`] de `ruta` (sin seguir enlaces simbólicos).
pub fn identidad_de_archivo(ruta: &Path) -> io::Result<IdentidadArchivo> {
    so::identidad_de_archivo(ruta)
}

/// SID del usuario actual en texto (`S-1-5-21-…`), en Windows.
pub fn usuario_actual() -> io::Result<String> {
    so::usuario_actual()
}

/// Un permiso de una lista de acceso en SDDL: `(A;OICI;FA;;;S-1-5-21-…)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermisoSddl {
    /// Tipo (`A`, permitir; `D`, denegar).
    pub tipo: String,
    /// Herencia (`OICI`: lo heredan archivos y carpetas de dentro).
    pub herencia: String,
    /// Derechos (`FA`: control total).
    pub derechos: String,
    /// A quién: un SID o un alias de SDDL (`SY`, `LA`…).
    pub titular: String,
}

/// Los permisos de la lista de acceso de un SDDL como el de [`permisos`]
/// (`D:PAI(A;OICI;FA;;;S-1-5-21-…)(A;OICI;FA;;;SY)`), en orden.
pub fn permisos_sddl(sddl: &str) -> Vec<PermisoSddl> {
    let dacl = sddl.split_once("D:").map_or("", |(_, d)| d);
    // Lo que sigue a la lista de acceso (`S:` de auditoría) no cuenta.
    let dacl = dacl.split_once("S:").map_or(dacl, |(d, _)| d);
    dacl.split('(')
        .skip(1)
        .filter_map(|ace| {
            let campos: Vec<&str> = ace.trim_end_matches(')').split(';').collect();
            (campos.len() >= 6).then(|| PermisoSddl {
                tipo: campos[0].to_string(),
                herencia: campos[1].to_string(),
                derechos: campos[2].to_string(),
                titular: campos[5].to_string(),
            })
        })
        .collect()
}

/// Si el titular de un permiso SDDL es la cuenta `sid`. Windows escribe algunas cuentas con
/// su alias en lugar del SID: la de Administrador integrada del equipo (RID 500, con la que
/// corren los ejecutores de GitHub Actions) sale como `LA` y la de Invitado (RID 501), como
/// `LG`.
pub fn es_titular(titular: &str, sid: &str) -> bool {
    titular == sid
        || (titular == "LA" && sid.starts_with("S-1-5-21-") && sid.ends_with("-500"))
        || (titular == "LG" && sid.starts_with("S-1-5-21-") && sid.ends_with("-501"))
}

#[cfg(windows)]
#[allow(unsafe_code)] // D-56: llamadas a Windows, cada bloque justificado con `SEGURIDAD:`
mod so {
    use super::*;

    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};

    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, LocalFree, ERROR_NO_MORE_FILES, HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
        ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW,
        SetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT,
    };
    use windows_sys::Win32::Security::{
        GetSecurityDescriptorDacl, GetTokenInformation, TokenUser, ACL, DACL_SECURITY_INFORMATION,
        PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, TOKEN_QUERY, TOKEN_USER,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FileBasicInfo, FileIdBothDirectoryInfo, FileIdBothDirectoryRestartInfo,
        GetDiskFreeSpaceExW, GetDriveTypeW, GetFileAttributesW, GetFileInformationByHandle,
        GetFileInformationByHandleEx, GetVolumeInformationW, GetVolumeNameForVolumeMountPointW,
        GetVolumePathNameW, SetFileAttributesW, BY_HANDLE_FILE_INFORMATION,
        FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_OFFLINE,
        FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN,
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_BASIC_INFO, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_BOTH_DIR_INFO, FILE_LIST_DIRECTORY,
        FILE_READ_ATTRIBUTES, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        INVALID_FILE_ATTRIBUTES, OPEN_EXISTING, SYNCHRONIZE,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    /// `GetDriveTypeW`: unidad de red.
    const DRIVE_REMOTE: u32 = 4;
    /// Diferencia entre 1601-01-01 y 1970-01-01 en intervalos de 100 ns.
    const EPOCA_WINDOWS: i64 = 116_444_736_000_000_000;

    fn ancho(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain([0]).collect()
    }

    fn texto(buf: &[u16]) -> String {
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        OsString::from_wide(&buf[..n])
            .to_string_lossy()
            .into_owned()
    }

    struct Manejador(HANDLE);

    impl Drop for Manejador {
        fn drop(&mut self) {
            // SEGURIDAD: lo abrió CreateFileW u OpenProcessToken, es válido y solo se cierra
            // aquí.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    /// Memoria que reservó Windows con `LocalAlloc` y hay que liberar con `LocalFree`.
    struct Local(*mut core::ffi::c_void);

    impl Drop for Local {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SEGURIDAD: la reservó Windows para nosotros y solo se libera aquí.
                unsafe {
                    LocalFree(self.0);
                }
            }
        }
    }

    pub(super) fn volumen_de(ruta: &Path) -> io::Result<Volumen> {
        let r = ancho(ruta);
        let mut raiz = vec![0u16; 1024];
        // SEGURIDAD: ruta terminada en cero; búfer propio con su longitud.
        if unsafe { GetVolumePathNameW(r.as_ptr(), raiz.as_mut_ptr(), raiz.len() as u32) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let raiz_txt = texto(&raiz);
        let raiz_c: Vec<u16> = raiz_txt.encode_utf16().chain([0]).collect();
        let mut sistema = vec![0u16; 64];
        let (mut serie, mut largo, mut banderas) = (0u32, 0u32, 0u32);
        // SEGURIDAD: raíz terminada en cero; búfer del nombre del sistema con su longitud;
        // tres enteros locales; el nombre del volumen no se pide (nulo y 0).
        let ok = unsafe {
            GetVolumeInformationW(
                raiz_c.as_ptr(),
                std::ptr::null_mut(),
                0,
                &mut serie,
                &mut largo,
                &mut banderas,
                sistema.as_mut_ptr(),
                sistema.len() as u32,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        // SEGURIDAD: raíz terminada en cero.
        let de_red = unsafe { GetDriveTypeW(raiz_c.as_ptr()) } == DRIVE_REMOTE;
        let mut guid = vec![0u16; 64];
        // SEGURIDAD: raíz terminada en cero; búfer propio con su longitud.
        let id = if unsafe {
            GetVolumeNameForVolumeMountPointW(raiz_c.as_ptr(), guid.as_mut_ptr(), guid.len() as u32)
        } != 0
        {
            texto(&guid)
        } else {
            // Unidades de red: no tienen GUID; se usa la raíz y el número de serie.
            format!("{}#{serie:08X}", raiz_txt)
        };
        let (mut libre, mut total, mut libre_total) = (0u64, 0u64, 0u64);
        // SEGURIDAD: raíz terminada en cero; tres `u64` locales.
        let espacio = (unsafe {
            GetDiskFreeSpaceExW(raiz_c.as_ptr(), &mut libre, &mut total, &mut libre_total)
        } != 0)
            .then_some((libre, total));
        Ok(Volumen {
            raiz: sin_prefijo(&PathBuf::from(raiz_txt)),
            sistema_archivos: texto(&sistema),
            id,
            de_red,
            espacio,
        })
    }

    /// La fecha de modificación de la propia carpeta (de su registro, no de la lista de su
    /// madre) y lo que tiene dentro.
    pub(super) fn leer_carpeta(carpeta: &Path) -> io::Result<(Option<i64>, Vec<Entrada>)> {
        let r = ancho(carpeta);
        // SEGURIDAD: ruta terminada en cero; se abre la carpeta solo para listar
        // (`FILE_FLAG_BACKUP_SEMANTICS` es obligatorio para abrir carpetas).
        let h = unsafe {
            CreateFileW(
                r.as_ptr(),
                FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES | SYNCHRONIZE,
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
        let h = Manejador(h);
        let mut basica = FILE_BASIC_INFO::default();
        // SEGURIDAD: manejador válido; estructura local con su tamaño exacto.
        let propia = (unsafe {
            GetFileInformationByHandleEx(
                h.0,
                FileBasicInfo,
                std::ptr::addr_of_mut!(basica).cast(),
                std::mem::size_of::<FILE_BASIC_INFO>() as u32,
            )
        } != 0)
            .then(|| (basica.LastWriteTime - EPOCA_WINDOWS).saturating_mul(100));
        // Búfer de 64 KiB alineado a 8 (lo exige la estructura).
        let mut buf = vec![0u64; 8192];
        let bytes = buf.len() * 8;
        let mut v = Vec::new();
        let mut clase = FileIdBothDirectoryRestartInfo;
        loop {
            // SEGURIDAD: manejador válido; búfer propio, alineado a 8, con su tamaño en bytes.
            let ok = unsafe {
                GetFileInformationByHandleEx(h.0, clase, buf.as_mut_ptr().cast(), bytes as u32)
            };
            clase = FileIdBothDirectoryInfo;
            if ok == 0 {
                // SEGURIDAD: solo lee el último error del hilo.
                let e = unsafe { GetLastError() };
                if e == ERROR_NO_MORE_FILES {
                    break;
                }
                return Err(io::Error::from_raw_os_error(e as i32));
            }
            let base = buf.as_ptr().cast::<u8>();
            let mut desp = 0usize;
            loop {
                // SEGURIDAD: Windows ha escrito una lista de estructuras dentro del búfer;
                // `desp` sale de `NextEntryOffset`, que apunta siempre dentro de lo escrito y
                // alineado a 8. El nombre ocupa `FileNameLength` bytes desde `FileName`.
                let (info, nombre) = unsafe {
                    let p = base.add(desp).cast::<FILE_ID_BOTH_DIR_INFO>();
                    let info = &*p;
                    let n = info.FileNameLength as usize / 2;
                    let nombre = std::slice::from_raw_parts(
                        std::ptr::addr_of!((*p).FileName).cast::<u16>(),
                        n,
                    );
                    (info, OsString::from_wide(nombre))
                };
                let nombre = nombre.to_string_lossy().into_owned();
                if nombre != "." && nombre != ".." {
                    let a = info.FileAttributes;
                    v.push(Entrada {
                        nombre,
                        carpeta: a & FILE_ATTRIBUTE_DIRECTORY != 0,
                        tamano: u64::try_from(info.EndOfFile).unwrap_or(0),
                        mtime_ns: (info.LastWriteTime - EPOCA_WINDOWS).saturating_mul(100),
                        fs_id: u64::try_from(info.FileId).ok(),
                        // Con el atributo de reanclaje, `EaSize` lleva la etiqueta. Los
                        // marcadores de la nube (OneDrive y otros, 0x9000_x01A) son archivos y
                        // carpetas normales; lo demás (enlaces, uniones…) no se sigue.
                        enlace: a & FILE_ATTRIBUTE_REPARSE_POINT != 0
                            && info.EaSize & 0xFFFF_0FFF != 0x9000_001A,
                        solo_nube: a
                            & (FILE_ATTRIBUTE_OFFLINE
                                | FILE_ATTRIBUTE_RECALL_ON_OPEN
                                | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS)
                            != 0,
                    });
                }
                if info.NextEntryOffset == 0 {
                    break;
                }
                desp += info.NextEntryOffset as usize;
            }
        }
        Ok((propia, v))
    }

    pub(super) fn usuario_actual() -> io::Result<String> {
        let mut t: HANDLE = std::ptr::null_mut();
        // SEGURIDAD: pseudo-manejador del proceso actual; `t` local donde Windows escribe.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let t = Manejador(t);
        let mut buf = vec![0u64; 64];
        let mut n = 0u32;
        // SEGURIDAD: búfer propio (512 bytes, alineado a 8) con su tamaño.
        if unsafe { GetTokenInformation(t.0, TokenUser, buf.as_mut_ptr().cast(), 512, &mut n) } == 0
        {
            return Err(io::Error::last_os_error());
        }
        // SEGURIDAD: Windows ha escrito un TOKEN_USER al principio del búfer; el SID al que
        // apunta está dentro del mismo búfer, que sigue vivo.
        let sid = unsafe { (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid };
        let mut s: *mut u16 = std::ptr::null_mut();
        // SEGURIDAD: SID válido; Windows reserva la cadena y se libera con `Local`.
        if unsafe { ConvertSidToStringSidW(sid, &mut s) } == 0 {
            return Err(io::Error::last_os_error());
        }
        let _libre = Local(s.cast());
        // SEGURIDAD: cadena terminada en cero que reservó Windows y vive hasta `_libre`.
        let n = unsafe { (0..).take_while(|&i| *s.add(i) != 0).count() };
        // SEGURIDAD: `n` caracteres válidos desde `s`.
        Ok(String::from_utf16_lossy(unsafe {
            std::slice::from_raw_parts(s, n)
        }))
    }

    pub(super) fn proteger(carpeta: &Path) -> io::Result<()> {
        let r = ancho(carpeta);
        // Oculta.
        // SEGURIDAD: ruta terminada en cero.
        let a = unsafe { GetFileAttributesW(r.as_ptr()) };
        if a == INVALID_FILE_ATTRIBUTES {
            return Err(io::Error::last_os_error());
        }
        // SEGURIDAD: ruta terminada en cero; se añade un atributo a los que tenía.
        if a & FILE_ATTRIBUTE_HIDDEN == 0
            && unsafe { SetFileAttributesW(r.as_ptr(), a | FILE_ATTRIBUTE_HIDDEN) } == 0
        {
            return Err(io::Error::last_os_error());
        }
        // Permisos: protegida (no hereda de arriba), control total para el usuario y el
        // sistema, heredado por carpetas y archivos de dentro.
        let sddl = format!("D:P(A;OICI;FA;;;{})(A;OICI;FA;;;SY)", usuario_actual()?);
        let s: Vec<u16> = sddl.encode_utf16().chain([0]).collect();
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SEGURIDAD: cadena terminada en cero; Windows reserva el descriptor y se libera con
        // `Local`.
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                s.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let _libre = Local(sd);
        let (mut hay, mut por_defecto) = (0, 0);
        let mut dacl: *mut ACL = std::ptr::null_mut();
        // SEGURIDAD: descriptor válido; tres locales donde Windows escribe. La lista apunta
        // dentro del descriptor, que vive hasta `_libre`.
        if unsafe { GetSecurityDescriptorDacl(sd, &mut hay, &mut dacl, &mut por_defecto) } == 0 {
            return Err(io::Error::last_os_error());
        }
        // SEGURIDAD: ruta terminada en cero; lista de acceso válida; sin propietario, grupo
        // ni lista de auditoría (nulos). Windows propaga la herencia a lo que haya dentro.
        let e = unsafe {
            SetNamedSecurityInfoW(
                r.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                dacl,
                std::ptr::null(),
            )
        };
        if e != 0 {
            return Err(io::Error::from_raw_os_error(e as i32));
        }
        Ok(())
    }

    pub(super) fn identidad_de_archivo(ruta: &Path) -> io::Result<IdentidadArchivo> {
        let r = ancho(ruta);
        // SEGURIDAD: ruta terminada en cero; solo atributos, compartiendo todo.
        let h = unsafe {
            CreateFileW(
                r.as_ptr(),
                FILE_READ_ATTRIBUTES,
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
        Ok(IdentidadArchivo {
            volumen: u64::from(info.dwVolumeSerialNumber),
            indice: (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow),
            enlaces: info.nNumberOfLinks,
        })
    }

    pub(super) fn oculta(ruta: &Path) -> io::Result<bool> {
        let r = ancho(ruta);
        // SEGURIDAD: ruta terminada en cero.
        let a = unsafe { GetFileAttributesW(r.as_ptr()) };
        if a == INVALID_FILE_ATTRIBUTES {
            return Err(io::Error::last_os_error());
        }
        Ok(a & FILE_ATTRIBUTE_HIDDEN != 0)
    }

    pub(super) fn permisos(ruta: &Path) -> io::Result<String> {
        let r = ancho(ruta);
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SEGURIDAD: ruta terminada en cero; solo se pide la lista de acceso; Windows
        // reserva el descriptor y se libera con `Local`.
        let e = unsafe {
            GetNamedSecurityInfoW(
                r.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut sd,
            )
        };
        if e != 0 {
            return Err(io::Error::from_raw_os_error(e as i32));
        }
        let _sd = Local(sd);
        let mut s: *mut u16 = std::ptr::null_mut();
        // SEGURIDAD: descriptor válido; Windows reserva la cadena y se libera con `Local`.
        if unsafe {
            ConvertSecurityDescriptorToStringSecurityDescriptorW(
                sd,
                SDDL_REVISION_1,
                DACL_SECURITY_INFORMATION,
                &mut s,
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        let _s = Local(s.cast());
        // SEGURIDAD: cadena terminada en cero que reservó Windows y vive hasta `_s`.
        let n = unsafe { (0..).take_while(|&i| *s.add(i) != 0).count() };
        // SEGURIDAD: `n` caracteres válidos desde `s`.
        Ok(String::from_utf16_lossy(unsafe {
            std::slice::from_raw_parts(s, n)
        }))
    }
}

#[cfg(not(windows))]
mod so {
    //! Fuera de Windows (provisional hasta la fase de macOS; sirve para compilar y para los
    //! tests del contenedor): `std::fs`, sin enlaces, permisos `0700`.
    use super::*;

    #[cfg(unix)]
    use std::os::unix::fs::{MetadataExt, PermissionsExt};

    pub(super) fn volumen_de(ruta: &Path) -> io::Result<Volumen> {
        let c = std::fs::canonicalize(ruta)?;
        #[cfg(unix)]
        let raiz = {
            let dev = std::fs::metadata(&c)?.dev();
            let mut raiz = c.clone();
            for a in c.ancestors() {
                if std::fs::metadata(a).is_ok_and(|m| m.dev() == dev) {
                    raiz = a.to_path_buf();
                } else {
                    break;
                }
            }
            raiz
        };
        #[cfg(not(unix))]
        let raiz = PathBuf::from("/");
        Ok(Volumen {
            id: raiz.display().to_string(),
            raiz,
            sistema_archivos: "local".into(),
            de_red: false,
            espacio: None,
        })
    }

    pub(super) fn leer_carpeta(carpeta: &Path) -> io::Result<(Option<i64>, Vec<Entrada>)> {
        let propia = std::fs::metadata(carpeta)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .and_then(|d| i64::try_from(d.as_nanos()).ok());
        let mut v = Vec::new();
        for e in std::fs::read_dir(carpeta)? {
            let e = e?;
            let md = e.path().symlink_metadata()?;
            let mtime = md
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX));
            #[cfg(unix)]
            let fs_id = Some(md.ino());
            #[cfg(not(unix))]
            let fs_id = None;
            v.push(Entrada {
                nombre: e.file_name().to_string_lossy().into_owned(),
                carpeta: md.is_dir(),
                tamano: md.len(),
                mtime_ns: mtime,
                fs_id,
                enlace: md.file_type().is_symlink(),
                solo_nube: false,
            });
        }
        Ok((propia, v))
    }

    pub(super) fn proteger(carpeta: &Path) -> io::Result<()> {
        #[cfg(unix)]
        std::fs::set_permissions(carpeta, std::fs::Permissions::from_mode(0o700))?;
        let _ = carpeta;
        Ok(())
    }

    pub(super) fn oculta(ruta: &Path) -> io::Result<bool> {
        std::fs::metadata(ruta)?;
        Ok(ruta
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with('.')))
    }

    pub(super) fn permisos(ruta: &Path) -> io::Result<String> {
        #[cfg(unix)]
        {
            Ok(format!(
                "{:o}",
                std::fs::metadata(ruta)?.permissions().mode() & 0o777
            ))
        }
        #[cfg(not(unix))]
        {
            std::fs::metadata(ruta).map(|_| String::new())
        }
    }

    pub(super) fn usuario_actual() -> io::Result<String> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "solo en Windows",
        ))
    }

    pub(super) fn identidad_de_archivo(ruta: &Path) -> io::Result<IdentidadArchivo> {
        let md = std::fs::symlink_metadata(ruta)?;
        #[cfg(unix)]
        {
            Ok(IdentidadArchivo {
                volumen: md.dev(),
                indice: md.ino(),
                enlaces: u32::try_from(md.nlink()).unwrap_or(u32::MAX),
            })
        }
        #[cfg(not(unix))]
        {
            let _ = md;
            Err(io::Error::new(io::ErrorKind::Unsupported, "no disponible"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sin_prefijo_quita_el_de_windows() {
        assert_eq!(
            sin_prefijo(Path::new(r"\\?\F:\Fotos")),
            PathBuf::from(r"F:\Fotos")
        );
        assert_eq!(
            sin_prefijo(Path::new(r"\\?\UNC\nas\datos\x")),
            PathBuf::from(r"\\nas\datos\x")
        );
        assert_eq!(sin_prefijo(Path::new("/home/a")), PathBuf::from("/home/a"));
    }

    #[test]
    fn permisos_sddl_con_sid_y_con_alias() {
        let yo = "S-1-5-21-1111111111-2222222222-3333333333-1001";
        let p = permisos_sddl(&format!("D:PAI(A;OICI;FA;;;{yo})(A;OICI;FA;;;SY)"));
        assert_eq!(p.len(), 2);
        assert_eq!(
            (
                p[0].tipo.as_str(),
                p[0].herencia.as_str(),
                p[0].derechos.as_str()
            ),
            ("A", "OICI", "FA")
        );
        assert!(es_titular(&p[0].titular, yo));
        assert_eq!(p[1].titular, "SY");
        // En GitHub Actions: la cuenta de Administrador integrada sale como `LA`.
        let admin = "S-1-5-21-1111111111-2222222222-3333333333-500";
        let p = permisos_sddl("D:PAI(A;OICI;FA;;;LA)(A;OICI;FA;;;SY)S:AI");
        assert_eq!(p.len(), 2);
        assert!(es_titular(&p[0].titular, admin));
        assert!(!es_titular(&p[0].titular, yo), "LA no es cualquier usuario");
        assert!(!es_titular("SY", yo));
        assert!(permisos_sddl("").is_empty());
    }
}
