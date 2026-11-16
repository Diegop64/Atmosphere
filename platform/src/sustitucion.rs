//! Sustitución atómica de un archivo (prueba de concepto TT-0.03, ARQ 6.4 paso 4).
//!
//! # Cómo se hace
//!
//! 1. Se crea un temporal **en la misma carpeta** que el destino, con "crear solo si no
//!    existe". Tiene que estar en el mismo volumen: un renombrado entre volúmenes no es
//!    atómico (sería copiar y borrar).
//! 2. Se escribe el contenido completo y se fuerza a disco (`File::sync_all`, que en Windows
//!    es `FlushFileBuffers`).
//! 3. Se renombra el temporal sobre el destino con [`std::fs::rename`].
//!
//! En Windows 10 1607 y posteriores, con Rust 1.97, `std::fs::rename` hace esto:
//!
//! - Abre el **temporal** con `CreateFileW`, acceso `DELETE` y las opciones
//!   `FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS`.
//! - Llama a `SetFileInformationByHandle` con la clase `FileRenameInfoEx` y las opciones
//!   `FILE_RENAME_FLAG_REPLACE_IF_EXISTS | FILE_RENAME_FLAG_POSIX_SEMANTICS`. NTFS hace el
//!   cambio de nombre en una sola operación de su diario: quien mira el destino ve el
//!   archivo antiguo entero o el nuevo entero, nunca un hueco.
//! - Si el sistema de archivos no admite esa clase (FAT, algunos ReFS), repite con
//!   `FileRenameInfo` y `ReplaceIfExists`, que también sustituye de golpe.
//!
//! Con la semántica POSIX, un destino abierto por otro programa **que permite borrar**
//! (`FILE_SHARE_DELETE`) se sustituye igualmente: ese programa sigue leyendo el contenido
//! antiguo. Un destino abierto **sin** permitir borrar, que es lo que hace Word, no se
//! puede sustituir: el renombrado falla, el destino no se toca y el temporal se borra.
//!
//! En otros sistemas `std::fs::rename` es `rename(2)`, atómico por definición en POSIX.
//!
//! # Lo que esto no cubre
//!
//! - **Corte de luz.** Que el proceso muera no pierde nada de lo que ya llegó al sistema
//!   operativo. Un apagado sí puede perder el último renombrado si el diario de NTFS aún no
//!   llegó al disco: el archivo quedaría con el contenido antiguo (no a medias). Eso lo
//!   resuelve el diario de intenciones de 6.4, no esta función.
//! - **Comprobar que el destino es el esperado** antes de sustituir (DUD-38, SEC-07). Es
//!   trabajo de la fase 1.

use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Marca que llevan los temporales en el nombre. Acaban en `.tmp`, que el reconciliador ya
/// excluye (6.5), así que un temporal huérfano nunca se versiona.
pub const MARCA_TEMPORAL: &str = ".atm-sust-";

/// Por qué no se pudo sustituir.
#[derive(Debug)]
pub enum ErrorSustitucion {
    /// Otro programa tiene el archivo abierto sin permitir que se sustituya (H-14).
    EnUso {
        /// Código de error del sistema.
        codigo: i32,
    },
    /// El destino está marcado como de solo lectura.
    SoloLectura,
    /// El destino no está en una carpeta que exista.
    SinCarpeta,
    /// Cualquier otro fallo del sistema.
    Otro(io::Error),
}

impl fmt::Display for ErrorSustitucion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EnUso { codigo } => write!(
                f,
                "el archivo está abierto en otro programa y no se puede sustituir \
                 (código {codigo}); el archivo no se ha tocado"
            ),
            Self::SoloLectura => write!(f, "el archivo es de solo lectura; no se ha tocado"),
            Self::SinCarpeta => write!(f, "la carpeta del archivo no existe"),
            Self::Otro(e) => write!(f, "no se pudo sustituir el archivo: {e}"),
        }
    }
}

impl std::error::Error for ErrorSustitucion {}

/// Códigos de Windows que indican que otro programa tiene el archivo abierto.
const ERROR_ACCESS_DENIED: i32 = 5;
const ERROR_SHARING_VIOLATION: i32 = 32;
const ERROR_LOCK_VIOLATION: i32 = 33;
/// `ERROR_USER_MAPPED_FILE`: el archivo está mapeado en memoria por otro proceso.
const ERROR_USER_MAPPED_FILE: i32 = 1224;

/// Clasifica el error del renombrado.
///
/// En Windows, "acceso denegado" (5) significa cosas distintas según el caso: puede ser un
/// archivo de solo lectura, un permiso que falta o, con la semántica POSIX, un archivo que
/// otro programa abrió sin permitir borrarlo. `solo_lectura` dice si el destino tiene esa
/// marca y `prueba_en_uso` es el código que dio abrir el destino pidiendo permiso de
/// borrado (si se pudo probar).
pub fn clasificar(
    error: io::Error,
    solo_lectura: bool,
    prueba_en_uso: Option<i32>,
) -> ErrorSustitucion {
    match error.raw_os_error() {
        Some(c @ (ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION | ERROR_USER_MAPPED_FILE))
            if cfg!(windows) =>
        {
            ErrorSustitucion::EnUso { codigo: c }
        }
        Some(ERROR_ACCESS_DENIED) if cfg!(windows) => {
            if solo_lectura {
                ErrorSustitucion::SoloLectura
            } else if let Some(c @ (ERROR_SHARING_VIOLATION | ERROR_ACCESS_DENIED)) = prueba_en_uso
            {
                ErrorSustitucion::EnUso { codigo: c }
            } else {
                ErrorSustitucion::Otro(error)
            }
        }
        _ if error.kind() == io::ErrorKind::NotFound => ErrorSustitucion::SinCarpeta,
        _ => ErrorSustitucion::Otro(error),
    }
}

/// Sustituye `destino` por `contenido` de forma atómica.
///
/// Si `destino` no existe, lo crea. Si falla, `destino` queda como estaba y no queda
/// ningún temporal.
pub fn sustituir(destino: &Path, contenido: &[u8]) -> Result<(), ErrorSustitucion> {
    let temporal = ruta_temporal(destino)?;
    if let Err(e) = escribir_temporal(&temporal, contenido) {
        let _ = fs::remove_file(&temporal);
        return Err(match e.kind() {
            io::ErrorKind::NotFound => ErrorSustitucion::SinCarpeta,
            _ => ErrorSustitucion::Otro(e),
        });
    }
    match fs::rename(&temporal, destino) {
        Ok(()) => Ok(()),
        Err(e) => {
            let _ = fs::remove_file(&temporal);
            let solo_lectura = fs::metadata(destino)
                .map(|m| m.permissions().readonly())
                .unwrap_or(false);
            let prueba = probar_en_uso(destino);
            Err(clasificar(e, solo_lectura, prueba))
        }
    }
}

/// Crea el temporal (solo si no existe), escribe el contenido y lo fuerza a disco.
fn escribir_temporal(temporal: &Path, contenido: &[u8]) -> io::Result<()> {
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temporal)?;
    f.write_all(contenido)?;
    f.sync_all()
}

/// Nombre del temporal: `.<nombre>.atm-sust-<proceso>-<contador>.tmp`, en la misma carpeta.
fn ruta_temporal(destino: &Path) -> Result<PathBuf, ErrorSustitucion> {
    static CONTADOR: AtomicU64 = AtomicU64::new(0);
    let nombre = destino
        .file_name()
        .ok_or_else(|| {
            ErrorSustitucion::Otro(io::Error::new(
                io::ErrorKind::InvalidInput,
                "el destino no tiene nombre de archivo",
            ))
        })?
        .to_string_lossy();
    let n = CONTADOR.fetch_add(1, Ordering::Relaxed);
    let temporal = format!(".{nombre}{MARCA_TEMPORAL}{}-{n}.tmp", std::process::id());
    Ok(destino.with_file_name(temporal))
}

/// Intenta abrir el destino pidiendo permiso de borrado y permitiendo todo a los demás.
/// Si otro programa lo tiene abierto sin permitir borrar, falla con violación de uso
/// compartido. Devuelve el código de error, o `None` si se pudo abrir o no aplica.
#[cfg(windows)]
fn probar_en_uso(destino: &Path) -> Option<i32> {
    use std::os::windows::fs::OpenOptionsExt;
    const DELETE: u32 = 0x0001_0000;
    const FILE_SHARE_TODO: u32 = 0x1 | 0x2 | 0x4;
    OpenOptions::new()
        .access_mode(DELETE)
        .share_mode(FILE_SHARE_TODO)
        .open(destino)
        .err()
        .and_then(|e| e.raw_os_error())
}

#[cfg(not(windows))]
fn probar_en_uso(_destino: &Path) -> Option<i32> {
    None
}

/// Temporales de sustitución que hayan quedado en una carpeta (por ejemplo, si el proceso
/// murió entre escribir el temporal y renombrarlo).
pub fn temporales_huerfanos(carpeta: &Path) -> io::Result<Vec<PathBuf>> {
    let mut v = Vec::new();
    for e in fs::read_dir(carpeta)? {
        let e = e?;
        let nombre = e.file_name();
        let nombre = nombre.to_string_lossy();
        if nombre.contains(MARCA_TEMPORAL) && nombre.ends_with(".tmp") {
            v.push(e.path());
        }
    }
    v.sort();
    Ok(v)
}

/// Contenidos de prueba que se pueden reconocer: cada versión lleva su número en la
/// cabecera y un relleno que depende de ese número. Así, al leer el archivo, se sabe si es
/// una versión completa o un trozo.
pub mod versiones {
    use super::*;

    const CABECERA: &str = "ATMOSPHERE-PRUEBA-V";
    /// Longitud de la cabecera: prefijo, 12 dígitos y salto de línea.
    const LARGO_CABECERA: usize = CABECERA.len() + 12 + 1;

    /// Tamaño de la versión `k` a partir de un tamaño base. Varía un poco con `k` para que
    /// un archivo truncado o mezclado no pueda pasar por otra versión.
    pub fn tamano(k: u64, base: usize) -> usize {
        base.max(LARGO_CABECERA) + (k % 997) as usize
    }

    /// Contenido completo de la versión `k`.
    pub fn contenido(k: u64, base: usize) -> Vec<u8> {
        let tam = tamano(k, base);
        let mut v = Vec::with_capacity(tam);
        v.extend_from_slice(format!("{CABECERA}{k:012}\n").as_bytes());
        let mut x = k.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        while v.len() < tam {
            // xorshift64: rápido y determinista; no hace falta nada mejor.
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let resto = tam - v.len();
            v.extend_from_slice(&x.to_le_bytes()[..resto.min(8)]);
        }
        v
    }

    /// Qué hay en un archivo de prueba.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Estado {
        /// La versión `k`, completa y correcta.
        Completa(u64),
        /// El archivo no existe.
        NoExiste,
        /// Está vacío.
        Vacio,
        /// Tiene algo que no es ninguna versión completa: un trozo, una mezcla, basura.
        Danado,
    }

    /// Lee el archivo y dice qué contiene.
    pub fn comprobar(ruta: &Path, base: usize) -> io::Result<Estado> {
        let mut datos = Vec::new();
        match File::open(ruta) {
            Ok(mut f) => {
                f.read_to_end(&mut datos)?;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Estado::NoExiste),
            Err(e) => return Err(e),
        }
        Ok(clasificar_datos(&datos, base))
    }

    /// Lo mismo que [`comprobar`], sobre datos ya leídos.
    pub fn clasificar_datos(datos: &[u8], base: usize) -> Estado {
        if datos.is_empty() {
            return Estado::Vacio;
        }
        let Some(k) = datos
            .get(CABECERA.len()..CABECERA.len() + 12)
            .filter(|_| datos.starts_with(CABECERA.as_bytes()))
            .and_then(|d| std::str::from_utf8(d).ok())
            .and_then(|d| d.parse::<u64>().ok())
        else {
            return Estado::Danado;
        };
        if datos == contenido(k, base).as_slice() {
            Estado::Completa(k)
        } else {
            Estado::Danado
        }
    }
}

/// Prueba de "muerte a mitad": un proceso hijo sustituye el archivo sin parar y el padre
/// lo mata en un momento al azar. Después de cada muerte, el archivo tiene que ser una
/// versión completa.
pub mod muerte {
    use super::versiones::{self, Estado};
    use super::*;
    use std::process::Child;
    use std::time::{Duration, Instant};

    /// Lo que hace el proceso hijo: sustituir `destino` por las versiones `desde`,
    /// `desde + 1`… hasta que lo maten (o hasta un millón, por si nadie lo hace).
    pub fn hijo(destino: &Path, desde: u64, base: usize) -> Result<(), ErrorSustitucion> {
        for k in desde..desde.saturating_add(1_000_000) {
            sustituir(destino, &versiones::contenido(k, base))?;
        }
        Ok(())
    }

    /// Resultado del bucle.
    #[derive(Debug, Default, Clone)]
    pub struct Informe {
        /// Veces que se mató al hijo.
        pub muertes: u64,
        /// Veces que, tras la muerte, había una versión completa.
        pub completas: u64,
        /// De ellas, cuántas eran una versión más nueva que la de antes de lanzar al hijo
        /// (el hijo llegó a sustituir al menos una vez).
        pub avanzo: u64,
        /// Veces que el archivo no existía, estaba vacío o tenía un trozo. Debe ser 0.
        pub fallos: u64,
        /// Detalle de los fallos.
        pub detalle_fallos: Vec<String>,
        /// Temporales que quedaron tras alguna muerte (se borran después de contarlos).
        pub temporales_sobrantes: u64,
        /// Última versión vista.
        pub ultima: u64,
        /// Tiempo total.
        pub duracion: Duration,
    }

    /// Ejecuta `veces` rondas. En cada una lanza al hijo con `lanzar(desde)`, espera entre
    /// `espera_min` y `espera_max` al azar, lo mata y comprueba el archivo.
    pub fn bucle(
        destino: &Path,
        veces: u64,
        base: usize,
        espera_min: Duration,
        espera_max: Duration,
        mut lanzar: impl FnMut(u64) -> io::Result<Child>,
    ) -> io::Result<Informe> {
        let inicio = Instant::now();
        let carpeta = destino
            .parent()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "destino sin carpeta"))?;
        sustituir(destino, &versiones::contenido(0, base)).map_err(io::Error::other)?;
        let mut inf = Informe::default();
        let mut azar = semilla();
        let rango = espera_max.saturating_sub(espera_min).as_micros().max(1) as u64;
        for _ in 0..veces {
            let antes = inf.ultima;
            let mut hijo = lanzar(antes + 1)?;
            azar = siguiente(azar);
            let espera = espera_min + Duration::from_micros(azar % rango);
            std::thread::sleep(espera);
            // En Windows es TerminateProcess: el proceso no ejecuta nada más.
            let _ = hijo.kill();
            let _ = hijo.wait();
            inf.muertes += 1;
            match versiones::comprobar(destino, base)? {
                Estado::Completa(k) if k >= antes => {
                    inf.completas += 1;
                    if k > antes {
                        inf.avanzo += 1;
                    }
                    inf.ultima = k;
                }
                otro => {
                    inf.fallos += 1;
                    inf.detalle_fallos
                        .push(format!("muerte {}: {otro:?} (antes {antes})", inf.muertes));
                    // Se repone una versión para seguir probando.
                    let k = antes + 1_000_000;
                    sustituir(destino, &versiones::contenido(k, base)).map_err(io::Error::other)?;
                    inf.ultima = k;
                }
            }
            for t in temporales_huerfanos(carpeta)? {
                inf.temporales_sobrantes += 1;
                let _ = fs::remove_file(t);
            }
        }
        inf.duracion = inicio.elapsed();
        Ok(inf)
    }

    fn semilla() -> u64 {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x1234_5678);
        n | 1
    }

    fn siguiente(mut x: u64) -> u64 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    }
}

#[cfg(test)]
mod tests {
    use super::versiones::{self, Estado};
    use super::*;

    /// Carpeta de prueba que se borra sola al terminar, aunque el test falle.
    fn carpeta(nombre: &str) -> atmosphere_core::pruebas::CarpetaDePrueba {
        atmosphere_core::pruebas::CarpetaDePrueba::nueva(&format!("sust-{nombre}")).unwrap()
    }

    #[test]
    fn sustituye_y_no_deja_temporales() {
        let d = carpeta("simple");
        let f = d.join("informe.txt");
        sustituir(&f, b"primero").unwrap();
        sustituir(&f, b"segundo, mas largo").unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"segundo, mas largo");
        assert!(temporales_huerfanos(&d).unwrap().is_empty());
    }

    #[test]
    fn mil_sustituciones_seguidas_dejan_la_ultima() {
        let d = carpeta("mil");
        let f = d.join("datos.bin");
        for k in 1..=1000 {
            sustituir(&f, &versiones::contenido(k, 512)).unwrap();
        }
        assert_eq!(
            versiones::comprobar(&f, 512).unwrap(),
            Estado::Completa(1000)
        );
        assert!(temporales_huerfanos(&d).unwrap().is_empty());
    }

    #[test]
    fn sin_carpeta_da_un_error_claro() {
        let d = carpeta("sincarpeta");
        let f = d.join("no-existe").join("a.txt");
        let e = sustituir(&f, b"x").unwrap_err();
        assert!(matches!(e, ErrorSustitucion::SinCarpeta), "{e:?}");
    }

    #[test]
    fn las_versiones_se_reconocen_y_un_trozo_no() {
        let v = versiones::contenido(42, 4096);
        assert_eq!(versiones::clasificar_datos(&v, 4096), Estado::Completa(42));
        assert_eq!(versiones::clasificar_datos(&v[..100], 4096), Estado::Danado);
        assert_eq!(versiones::clasificar_datos(&[], 4096), Estado::Vacio);
        let mut mezcla = v.clone();
        mezcla[3000] ^= 0xFF;
        assert_eq!(versiones::clasificar_datos(&mezcla, 4096), Estado::Danado);
        assert_ne!(versiones::contenido(1, 4096), versiones::contenido(2, 4096));
    }

    #[test]
    fn clasifica_los_codigos_de_windows() {
        let e = |c| io::Error::from_raw_os_error(c);
        if cfg!(windows) {
            assert!(matches!(
                clasificar(e(32), false, None),
                ErrorSustitucion::EnUso { codigo: 32 }
            ));
            assert!(matches!(
                clasificar(e(5), true, None),
                ErrorSustitucion::SoloLectura
            ));
            assert!(matches!(
                clasificar(e(5), false, Some(32)),
                ErrorSustitucion::EnUso { codigo: 32 }
            ));
            assert!(matches!(
                clasificar(e(5), false, None),
                ErrorSustitucion::Otro(_)
            ));
        } else {
            // Fuera de Windows esos números son otros errores y no se reinterpretan.
            assert!(matches!(
                clasificar(e(32), false, None),
                ErrorSustitucion::Otro(_)
            ));
        }
    }

    /// Cubre: H-14.
    /// Simula a Word: abre el destino permitiendo solo leer a los demás. La sustitución
    /// tiene que fallar como "en uso" y el archivo no puede cambiar.
    #[cfg(windows)]
    #[test]
    fn un_archivo_abierto_sin_permitir_borrar_no_se_sustituye() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = carpeta("abierto");
        let f = d.join("documento.docx");
        fs::write(&f, b"original").unwrap();
        let abierto = OpenOptions::new()
            .read(true)
            .write(true)
            .share_mode(0x1) // FILE_SHARE_READ, como Word
            .open(&f)
            .unwrap();
        let e = sustituir(&f, b"nuevo").unwrap_err();
        assert!(matches!(e, ErrorSustitucion::EnUso { .. }), "{e:?}");
        drop(abierto);
        assert_eq!(fs::read(&f).unwrap(), b"original");
        assert!(temporales_huerfanos(&d).unwrap().is_empty());
    }

    /// Un lector que permite borrar (como el Explorador o un visor) no impide sustituir.
    #[cfg(windows)]
    #[test]
    fn un_lector_que_permite_borrar_no_impide_sustituir() {
        use std::os::windows::fs::OpenOptionsExt;
        let d = carpeta("lector");
        let f = d.join("foto.txt");
        fs::write(&f, b"antes").unwrap();
        let mut lector = OpenOptions::new()
            .read(true)
            .share_mode(0x1 | 0x2 | 0x4)
            .open(&f)
            .unwrap();
        sustituir(&f, b"despues").unwrap();
        let mut visto = Vec::new();
        lector.read_to_end(&mut visto).unwrap();
        assert_eq!(visto, b"antes", "el lector sigue viendo lo antiguo");
        drop(lector);
        assert_eq!(fs::read(&f).unwrap(), b"despues");
    }
}
