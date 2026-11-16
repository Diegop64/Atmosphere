//! ¿Sirve el diario USN de NTFS para saber qué cambió con la app cerrada? (TT-0.04, 6.5)
//!
//! NTFS anota en un diario por volumen (`$Extend\$UsnJrnl`) cada cambio de cada archivo:
//! un número de secuencia creciente (USN), el identificador del archivo y el de su
//! carpeta, el nombre y los motivos (creado, borrado, datos cambiados, renombrado…). La
//! prueba consiste en:
//!
//! 1. **Marcar:** anotar el identificador del diario, el USN siguiente y los
//!    identificadores de las carpetas de la carpeta vigilada ([`Marca`]).
//! 2. Cerrar el programa y hacer cambios.
//! 3. **Leer:** pedir al diario lo ocurrido desde la marca y quedarse con lo que cuelga de
//!    la carpeta ([`filtrar`]).
//!
//! # Llamadas y opciones
//!
//! - Volumen: `CreateFileW("\\.\F:")` con `GENERIC_READ` y compartiendo lectura y
//!   escritura. Según Microsoft, todas las operaciones del diario exigen ser
//!   administrador; la prueba lo comprueba.
//! - Sin administrador: se prueba también a abrir la **propia carpeta** (sin permisos de
//!   volumen) y usar `FSCTL_READ_UNPRIVILEGED_USN_JOURNAL`, la variante que Windows ofrece
//!   para programas normales.
//! - `DeviceIoControl(FSCTL_QUERY_USN_JOURNAL)` → `USN_JOURNAL_DATA_V0`: identificador del
//!   diario, primer USN que aún conserva y siguiente USN.
//! - `DeviceIoControl(FSCTL_READ_USN_JOURNAL)` con `READ_USN_JOURNAL_DATA_V0` (desde el
//!   USN de la marca, todos los motivos, sin esperar) → registros `USN_RECORD_V2`.
//! - Identificador de cada carpeta: `GetFileInformationByHandle` (`nFileIndexHigh/Low`).
//!
//! Lo que no habla con Windows (interpretar registros, filtrar, guardar la marca) es
//! código normal y se prueba en cualquier sistema.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::io;
use std::path::Path;

/// Datos del diario de un volumen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Diario {
    /// Identificador del diario. Cambia si alguien lo borra y lo vuelve a crear.
    pub id: u64,
    /// Primer USN que el diario aún conserva. Lo anterior ya se descartó.
    pub primero: i64,
    /// USN que llevará el próximo cambio.
    pub siguiente: i64,
    /// Tamaño máximo del diario en bytes.
    pub tamano_max: u64,
}

/// Cómo se consiguió leer el diario.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acceso {
    /// Abriendo el volumen, lo que exige ser administrador.
    Volumen,
    /// Abriendo solo la carpeta, sin privilegios.
    SinPrivilegios,
}

/// Punto de partida guardado antes de cerrar el programa.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Marca {
    /// Identificador del diario en el momento de marcar.
    pub id_diario: u64,
    /// USN siguiente en el momento de marcar.
    pub usn: i64,
    /// Identificadores NTFS de la carpeta vigilada y de todas sus subcarpetas.
    pub carpetas: BTreeSet<u64>,
}

impl Marca {
    /// Texto para guardar en un archivo.
    pub fn a_texto(&self) -> String {
        let mut s = format!("diario {}\nusn {}\n", self.id_diario, self.usn);
        for c in &self.carpetas {
            let _ = writeln!(s, "carpeta {c}");
        }
        s
    }

    /// Lee el texto de [`Marca::a_texto`].
    pub fn de_texto(texto: &str) -> Option<Self> {
        let mut id = None;
        let mut usn = None;
        let mut carpetas = BTreeSet::new();
        for linea in texto.lines() {
            let (clave, valor) = linea.split_once(' ')?;
            match clave {
                "diario" => id = Some(valor.parse().ok()?),
                "usn" => usn = Some(valor.parse().ok()?),
                "carpeta" => {
                    carpetas.insert(valor.parse().ok()?);
                }
                _ => return None,
            }
        }
        Some(Self {
            id_diario: id?,
            usn: usn?,
            carpetas,
        })
    }
}

/// Un registro del diario.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cambio {
    /// Número de secuencia.
    pub usn: i64,
    /// Identificador del archivo o carpeta.
    pub id: u64,
    /// Identificador de la carpeta que lo contiene.
    pub padre: u64,
    /// Nombre (sin ruta).
    pub nombre: String,
    /// Motivos, como máscara de bits `USN_REASON_*`.
    pub motivos: u32,
    /// Si es una carpeta.
    pub es_carpeta: bool,
}

/// Qué se pudo leer desde una marca.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lectura {
    /// Los cambios desde la marca, sin huecos.
    Cambios(Vec<Cambio>),
    /// El diario es otro (lo borraron y recrearon): no se sabe qué pasó. Escaneo completo.
    DiarioDistinto,
    /// El diario ya descartó parte de lo ocurrido desde la marca. Escaneo completo.
    Recortado {
        /// Primer USN que aún conserva.
        primero: i64,
    },
}

const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;

/// Motivos del diario y su nombre para mostrarlos.
const MOTIVOS: &[(u32, &str)] = &[
    (0x0000_0001, "datos sobrescritos"),
    (0x0000_0002, "datos ampliados"),
    (0x0000_0004, "datos truncados"),
    (0x0000_0100, "creado"),
    (0x0000_0200, "borrado"),
    (0x0000_1000, "renombrado (nombre viejo)"),
    (0x0000_2000, "renombrado (nombre nuevo)"),
    (0x0000_8000, "atributos"),
    (0x0000_0800, "permisos"),
    (0x0001_0000, "enlace duro"),
    (0x0010_0000, "punto de reanálisis"),
    (0x0020_0000, "flujo"),
    (0x8000_0000, "cerrado"),
];

/// Describe una máscara de motivos en palabras.
pub fn describir_motivos(m: u32) -> String {
    let mut partes: Vec<&str> = MOTIVOS
        .iter()
        .filter(|(b, _)| m & b != 0)
        .map(|(_, n)| *n)
        .collect();
    let conocidos = MOTIVOS.iter().fold(0, |a, (b, _)| a | b);
    if m & !conocidos != 0 {
        partes.push("otros");
    }
    partes.join(", ")
}

/// Interpreta el búfer que devuelve `FSCTL_READ_USN_JOURNAL`: 8 bytes con el USN para la
/// siguiente lectura y, detrás, registros `USN_RECORD_V2` seguidos. Los registros de otra
/// versión se saltan y se cuentan.
///
/// Devuelve el USN siguiente, los cambios y cuántos registros se saltaron.
pub fn interpretar_registros(datos: &[u8]) -> Result<(i64, Vec<Cambio>, usize), String> {
    let siguiente = datos
        .get(0..8)
        .map(|b| i64::from_le_bytes(b.try_into().unwrap_or([0; 8])))
        .ok_or("búfer más corto que 8 bytes")?;
    let u16_en = |o: usize| {
        datos
            .get(o..o + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
    };
    let u32_en = |o: usize| {
        datos
            .get(o..o + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let u64_en = |o: usize| {
        datos
            .get(o..o + 8)
            .map(|b| u64::from_le_bytes(b.try_into().unwrap_or([0; 8])))
    };
    let mut cambios = Vec::new();
    let mut saltados = 0;
    let mut o = 8;
    while o < datos.len() {
        let largo = u32_en(o).ok_or(format!("registro incompleto en {o}"))? as usize;
        if largo < 8 || o + largo > datos.len() {
            return Err(format!("longitud de registro no válida en {o}"));
        }
        let version = u16_en(o + 4).ok_or("sin versión")?;
        if version != 2 {
            saltados += 1;
            o += largo;
            continue;
        }
        if largo < 60 {
            return Err(format!("registro V2 demasiado corto en {o}"));
        }
        let leer = || -> Option<Cambio> {
            let largo_nombre = u16_en(o + 56)? as usize;
            let pos_nombre = u16_en(o + 58)? as usize;
            if pos_nombre + largo_nombre > largo || !largo_nombre.is_multiple_of(2) {
                return None;
            }
            let nombre: Vec<u16> = datos
                .get(o + pos_nombre..o + pos_nombre + largo_nombre)?
                .chunks_exact(2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
                .collect();
            Some(Cambio {
                id: u64_en(o + 8)?,
                padre: u64_en(o + 16)?,
                usn: u64_en(o + 24)? as i64,
                motivos: u32_en(o + 40)?,
                es_carpeta: u32_en(o + 52)? & FILE_ATTRIBUTE_DIRECTORY != 0,
                nombre: String::from_utf16_lossy(&nombre),
            })
        };
        cambios.push(leer().ok_or(format!("registro V2 mal formado en {o}"))?);
        o += largo;
    }
    Ok((siguiente, cambios, saltados))
}

/// Se queda con los cambios que ocurren dentro de las carpetas indicadas, en orden de USN.
/// Una carpeta creada dentro pasa a contar como de dentro para los registros posteriores.
pub fn filtrar(cambios: &[Cambio], carpetas: &BTreeSet<u64>) -> Vec<Cambio> {
    let mut dentro = carpetas.clone();
    let mut v = Vec::new();
    for c in cambios {
        if dentro.contains(&c.padre) {
            if c.es_carpeta {
                dentro.insert(c.id);
            }
            v.push(c.clone());
        }
    }
    v
}

/// Lee el diario de la carpeta indicada. Fuera de Windows no está disponible.
pub fn consultar(carpeta: &Path) -> io::Result<(Diario, Acceso)> {
    sistema::consultar(carpeta)
}

/// Crea una marca para la carpeta.
pub fn marcar(carpeta: &Path) -> io::Result<Marca> {
    sistema::marcar(carpeta)
}

/// Lee los cambios ocurridos desde una marca, ya filtrados a la carpeta.
pub fn cambios_desde(carpeta: &Path, marca: &Marca) -> io::Result<(Lectura, Acceso)> {
    sistema::cambios_desde(carpeta, marca, true)
}

/// Lee todos los cambios del volumen ocurridos desde una marca, sin filtrar.
pub fn todos_desde(carpeta: &Path, marca: &Marca) -> io::Result<(Lectura, Acceso)> {
    sistema::cambios_desde(carpeta, marca, false)
}

/// Identificador NTFS de un archivo o carpeta (el mismo que aparece en el diario).
pub fn id_archivo(ruta: &Path) -> io::Result<u64> {
    sistema::id_archivo(ruta)
}

/// Resultado de [`prueba_automatica`].
#[derive(Debug, Clone)]
pub struct PruebaUsn {
    /// Cómo se pudo leer el diario.
    pub acceso: Acceso,
    /// Lo que se leyó desde la marca.
    pub lectura: Lectura,
    /// Cada cambio hecho y si el diario lo recogió (buscado por el identificador del
    /// archivo, no por el nombre).
    pub comprobaciones: Vec<(&'static str, bool)>,
    /// Registros leídos de todo el volumen desde la marca.
    pub leidos: usize,
    /// De ellos, los de los archivos de la prueba.
    pub de_la_prueba: usize,
    /// Si esos registros traen el nombre del archivo.
    pub con_nombre: bool,
    /// Si traen el identificador de la carpeta que los contiene.
    pub con_carpeta: bool,
}

impl PruebaUsn {
    /// El diario recogió los cuatro cambios.
    pub fn correcta(&self) -> bool {
        !self.comprobaciones.is_empty() && self.comprobaciones.iter().all(|(_, ok)| *ok)
    }
}

/// Subcarpeta que usa [`prueba_automatica`] dentro de la carpeta indicada.
pub const SUBCARPETA_PRUEBA: &str = "atm-usn-prueba";

/// Prueba completa: prepara tres archivos en `carpeta\atm-usn-prueba`, marca, crea uno,
/// modifica otro, renombra otro y borra el último, y lee el diario desde la marca.
///
/// Si la subcarpeta ya existe de una prueba anterior, se usan nombres con un sufijo nuevo.
pub fn prueba_automatica(carpeta: &Path) -> io::Result<PruebaUsn> {
    let sub = carpeta.join(SUBCARPETA_PRUEBA);
    std::fs::create_dir_all(&sub)?;
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);
    let nombre = |base: &str| format!("{base}-{n}.txt");
    let (creado, modificar, renombrar, renombrado, borrar) = (
        nombre("creado"),
        nombre("modificar"),
        nombre("renombrar"),
        nombre("renombrado"),
        nombre("borrar"),
    );
    std::fs::write(sub.join(&modificar), b"uno")?;
    std::fs::write(sub.join(&renombrar), b"dos")?;
    std::fs::write(sub.join(&borrar), b"tres")?;
    let id_sub = id_archivo(&sub)?;
    let id_modificar = id_archivo(&sub.join(&modificar))?;
    let id_renombrar = id_archivo(&sub.join(&renombrar))?;
    let id_borrar = id_archivo(&sub.join(&borrar))?;
    let marca = marcar(carpeta)?;
    std::fs::write(sub.join(&creado), b"nuevo")?;
    let id_creado = id_archivo(&sub.join(&creado))?;
    std::fs::write(sub.join(&modificar), b"uno, cambiado")?;
    std::fs::rename(sub.join(&renombrar), sub.join(&renombrado))?;
    std::fs::remove_file(sub.join(&borrar))?;

    let (lectura, acceso) = todos_desde(carpeta, &marca)?;
    let mut inf = PruebaUsn {
        acceso,
        lectura: lectura.clone(),
        comprobaciones: Vec::new(),
        leidos: 0,
        de_la_prueba: 0,
        con_nombre: false,
        con_carpeta: false,
    };
    if let Lectura::Cambios(todos) = &lectura {
        let ids = [id_creado, id_modificar, id_renombrar, id_borrar];
        let propios: Vec<&Cambio> = todos.iter().filter(|c| ids.contains(&c.id)).collect();
        let tiene =
            |id: u64, bits: u32| propios.iter().any(|c| c.id == id && c.motivos & bits != 0);
        inf.leidos = todos.len();
        inf.de_la_prueba = propios.len();
        inf.con_nombre = propios.iter().any(|c| !c.nombre.is_empty());
        inf.con_carpeta = propios.iter().any(|c| c.padre == id_sub);
        inf.comprobaciones = vec![
            ("archivo creado", tiene(id_creado, 0x100)),
            ("archivo modificado", tiene(id_modificar, 0x1 | 0x2 | 0x4)),
            (
                "archivo renombrado (nombre viejo y nuevo)",
                tiene(id_renombrar, 0x1000) && tiene(id_renombrar, 0x2000),
            ),
            ("archivo borrado", tiene(id_borrar, 0x200)),
        ];
        inf.lectura = Lectura::Cambios(filtrar(todos, &marca.carpetas));
    }
    Ok(inf)
}

#[cfg(not(windows))]
mod sistema {
    use super::*;

    fn no_disponible() -> io::Error {
        io::Error::new(
            io::ErrorKind::Unsupported,
            "el diario USN solo existe en NTFS (Windows)",
        )
    }

    pub fn consultar(_: &Path) -> io::Result<(Diario, Acceso)> {
        Err(no_disponible())
    }

    pub fn marcar(_: &Path) -> io::Result<Marca> {
        Err(no_disponible())
    }

    pub fn cambios_desde(_: &Path, _: &Marca, _: bool) -> io::Result<(Lectura, Acceso)> {
        Err(no_disponible())
    }

    pub fn id_archivo(_: &Path) -> io::Result<u64> {
        Err(no_disponible())
    }
}

#[cfg(windows)]
#[allow(unsafe_code)] // D-56: llamadas a Windows, cada bloque justificado con `SEGURIDAD:`
mod sistema {
    use super::*;

    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ACCESS_DENIED, ERROR_JOURNAL_ENTRY_DELETED, GENERIC_READ,
        HANDLE, INVALID_HANDLE_VALUE,
    };
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows_sys::Win32::System::Ioctl::{
        FSCTL_QUERY_USN_JOURNAL, FSCTL_READ_UNPRIVILEGED_USN_JOURNAL, FSCTL_READ_USN_JOURNAL,
        READ_USN_JOURNAL_DATA_V0, USN_JOURNAL_DATA_V0,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;

    struct Manejador(HANDLE);

    impl Drop for Manejador {
        fn drop(&mut self) {
            // SEGURIDAD: lo abrió CreateFileW, es válido y solo se cierra aquí.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    fn ancho(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn abrir(ruta: &str, acceso: u32, opciones: u32) -> io::Result<Manejador> {
        let r = ancho(ruta);
        // SEGURIDAD: `r` termina en cero y vive durante la llamada; el resto son
        // constantes o nulos donde la API los admite.
        let h = unsafe {
            CreateFileW(
                r.as_ptr(),
                acceso,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                opciones,
                std::ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            Err(io::Error::last_os_error())
        } else {
            Ok(Manejador(h))
        }
    }

    /// Ruta canónica en texto, con el prefijo `\\?\`.
    fn canonica(carpeta: &Path) -> io::Result<String> {
        let c = std::fs::canonicalize(carpeta)?;
        c.to_str().map(str::to_owned).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "ruta que no es Unicode válido")
        })
    }

    /// `\\.\F:` a partir de `\\?\F:\...`. Solo volúmenes con letra.
    fn volumen(canonica: &str) -> io::Result<String> {
        let sin = canonica.strip_prefix(r"\\?\").unwrap_or(canonica);
        let b = sin.as_bytes();
        if b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic() {
            Ok(format!(r"\\.\{}", &sin[..2]))
        } else {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "la prueba solo admite carpetas en una unidad con letra",
            ))
        }
    }

    /// Abre algo con lo que hablar con el diario: el volumen si se puede, si no la carpeta.
    fn abrir_diario(carpeta: &Path) -> io::Result<(Manejador, Acceso)> {
        let c = canonica(carpeta)?;
        match abrir(&volumen(&c)?, GENERIC_READ, 0) {
            Ok(h) => Ok((h, Acceso::Volumen)),
            Err(e) if e.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => {
                let h = abrir(&c, FILE_READ_ATTRIBUTES, FILE_FLAG_BACKUP_SEMANTICS)?;
                Ok((h, Acceso::SinPrivilegios))
            }
            Err(e) => Err(e),
        }
    }

    fn consultar_con(h: &Manejador) -> io::Result<Diario> {
        let mut d = USN_JOURNAL_DATA_V0::default();
        let mut n = 0u32;
        // SEGURIDAD: sin búfer de entrada; el de salida es una estructura nuestra del
        // tamaño indicado; llamada síncrona.
        let ok = unsafe {
            DeviceIoControl(
                h.0,
                FSCTL_QUERY_USN_JOURNAL,
                std::ptr::null(),
                0,
                (&raw mut d).cast(),
                std::mem::size_of::<USN_JOURNAL_DATA_V0>() as u32,
                &mut n,
                std::ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Diario {
            id: d.UsnJournalID,
            primero: d.FirstUsn,
            siguiente: d.NextUsn,
            tamano_max: d.MaximumSize,
        })
    }

    pub fn consultar(carpeta: &Path) -> io::Result<(Diario, Acceso)> {
        let (h, a) = abrir_diario(carpeta)?;
        Ok((consultar_con(&h)?, a))
    }

    /// Identificador NTFS de un archivo o carpeta, sin seguir enlaces.
    fn identificador(ruta: &str) -> io::Result<u64> {
        let h = abrir(
            ruta,
            FILE_READ_ATTRIBUTES,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
        )?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SEGURIDAD: manejador válido y estructura nuestra para la salida.
        let ok = unsafe { GetFileInformationByHandle(h.0, &mut info) };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow))
    }

    fn carpetas(carpeta: &Path) -> io::Result<BTreeSet<u64>> {
        let c = canonica(carpeta)?;
        let mut v = BTreeSet::new();
        v.insert(identificador(&c)?);
        for (rel, e) in crate::vigilancia::escanear(carpeta)? {
            if e == crate::vigilancia::Entrada::Carpeta {
                let ruta = Path::new(&c).join(rel);
                if let Some(r) = ruta.to_str() {
                    v.insert(identificador(r)?);
                }
            }
        }
        Ok(v)
    }

    pub fn marcar(carpeta: &Path) -> io::Result<Marca> {
        let (diario, _) = consultar(carpeta)?;
        Ok(Marca {
            id_diario: diario.id,
            usn: diario.siguiente,
            carpetas: carpetas(carpeta)?,
        })
    }

    pub fn id_archivo(ruta: &Path) -> io::Result<u64> {
        identificador(&canonica(ruta)?)
    }

    pub fn cambios_desde(
        carpeta: &Path,
        marca: &Marca,
        filtrar_carpeta: bool,
    ) -> io::Result<(Lectura, Acceso)> {
        let (h, acceso) = abrir_diario(carpeta)?;
        let diario = consultar_con(&h)?;
        if diario.id != marca.id_diario {
            return Ok((Lectura::DiarioDistinto, acceso));
        }
        if marca.usn < diario.primero {
            return Ok((
                Lectura::Recortado {
                    primero: diario.primero,
                },
                acceso,
            ));
        }
        let codigo = match acceso {
            Acceso::Volumen => FSCTL_READ_USN_JOURNAL,
            Acceso::SinPrivilegios => FSCTL_READ_UNPRIVILEGED_USN_JOURNAL,
        };
        let mut todos = Vec::new();
        let mut desde = marca.usn;
        let mut bufer: Vec<u64> = vec![0; 64 * 1024 / 8];
        while desde < diario.siguiente {
            let entrada = READ_USN_JOURNAL_DATA_V0 {
                StartUsn: desde,
                ReasonMask: u32::MAX,
                ReturnOnlyOnClose: 0,
                Timeout: 0,
                BytesToWaitFor: 0,
                UsnJournalID: marca.id_diario,
            };
            let mut n = 0u32;
            // SEGURIDAD: entrada y salida son memoria nuestra de los tamaños indicados
            // (la salida, alineada a 8 bytes); llamada síncrona.
            let ok = unsafe {
                DeviceIoControl(
                    h.0,
                    codigo,
                    (&raw const entrada).cast(),
                    std::mem::size_of::<READ_USN_JOURNAL_DATA_V0>() as u32,
                    bufer.as_mut_ptr().cast(),
                    (bufer.len() * 8) as u32,
                    &mut n,
                    std::ptr::null_mut(),
                )
            };
            if ok == 0 {
                // SEGURIDAD: sin argumentos; último error de este hilo.
                let e = unsafe { GetLastError() };
                if e == ERROR_JOURNAL_ENTRY_DELETED {
                    return Ok((
                        Lectura::Recortado {
                            primero: diario.primero,
                        },
                        acceso,
                    ));
                }
                return Err(io::Error::from_raw_os_error(e as i32));
            }
            let n = (n as usize).min(bufer.len() * 8);
            // SEGURIDAD: se ve el búfer de u64 como bytes; `n` no pasa de su longitud.
            let datos = unsafe { std::slice::from_raw_parts(bufer.as_ptr().cast::<u8>(), n) };
            let (siguiente, cambios, _) = interpretar_registros(datos).map_err(io::Error::other)?;
            if cambios.is_empty() || siguiente <= desde {
                break;
            }
            todos.extend(cambios);
            desde = siguiente;
        }
        if !filtrar_carpeta {
            return Ok((Lectura::Cambios(todos), acceso));
        }
        let mut dentro = marca.carpetas.clone();
        dentro.extend(carpetas(carpeta)?);
        Ok((Lectura::Cambios(filtrar(&todos, &dentro)), acceso))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registro(
        id: u64,
        padre: u64,
        usn: i64,
        motivos: u32,
        carpeta: bool,
        nombre: &str,
    ) -> Vec<u8> {
        let n: Vec<u8> = nombre.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let largo = (60 + n.len()).div_ceil(8) * 8;
        let mut v = vec![0u8; largo];
        v[0..4].copy_from_slice(&(largo as u32).to_le_bytes());
        v[4..6].copy_from_slice(&2u16.to_le_bytes());
        v[8..16].copy_from_slice(&id.to_le_bytes());
        v[16..24].copy_from_slice(&padre.to_le_bytes());
        v[24..32].copy_from_slice(&usn.to_le_bytes());
        v[40..44].copy_from_slice(&motivos.to_le_bytes());
        let attr: u32 = if carpeta { 0x10 } else { 0x20 };
        v[52..56].copy_from_slice(&attr.to_le_bytes());
        v[56..58].copy_from_slice(&(n.len() as u16).to_le_bytes());
        v[58..60].copy_from_slice(&60u16.to_le_bytes());
        v[60..60 + n.len()].copy_from_slice(&n);
        v
    }

    #[test]
    fn interpreta_registros_y_filtra_por_carpeta() {
        let mut b = 999i64.to_le_bytes().to_vec();
        b.extend(registro(10, 1, 100, 0x100, true, "nueva")); // carpeta nueva dentro de 1
        b.extend(registro(11, 10, 101, 0x100 | 0x2, false, "año.txt")); // dentro de la nueva
        b.extend(registro(12, 7, 102, 0x200, false, "fuera.txt")); // en otra carpeta
        let (sig, cambios, saltados) = interpretar_registros(&b).unwrap();
        assert_eq!((sig, cambios.len(), saltados), (999, 3, 0));
        assert_eq!(cambios[1].nombre, "año.txt");
        let dentro = filtrar(&cambios, &BTreeSet::from([1]));
        let nombres: Vec<&str> = dentro.iter().map(|c| c.nombre.as_str()).collect();
        assert_eq!(nombres, ["nueva", "año.txt"]);
    }

    #[test]
    fn un_registro_roto_da_error() {
        let mut b = 0i64.to_le_bytes().to_vec();
        let mut r = registro(1, 1, 1, 0, false, "x");
        r[0] = 250; // más largo que el búfer
        b.extend(r);
        assert!(interpretar_registros(&b).is_err());
        assert!(interpretar_registros(&[1, 2]).is_err());
    }

    #[test]
    fn la_marca_se_guarda_y_se_lee() {
        let m = Marca {
            id_diario: 133_000_000_000,
            usn: 4_567,
            carpetas: BTreeSet::from([5, 9, 1 << 50]),
        };
        assert_eq!(Marca::de_texto(&m.a_texto()), Some(m));
        assert_eq!(Marca::de_texto("basura"), None);
    }

    #[test]
    fn describe_los_motivos() {
        assert_eq!(describir_motivos(0x100 | 0x8000_0000), "creado, cerrado");
        assert_eq!(describir_motivos(0x4000), "otros");
    }

    #[cfg(not(windows))]
    #[test]
    fn fuera_de_windows_dice_que_no_esta_disponible() {
        let e = consultar(Path::new(".")).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::Unsupported);
    }
}
