//! Claves de macOS: Secure Enclave y Touch ID (TT-0.06, set G; ARQ 9.2, D-30, SEC-11,
//! SEC-21).
//!
//! | Clave | Dónde | Tipo |
//! |---|---|---|
//! | Identidad | Secure Enclave, sin presencia | [`ClaveEnclave`] con [`Uso::Identidad`] |
//! | Administración | Secure Enclave, **con presencia**: cada firma pide Touch ID o la contraseña del Mac | [`ClaveEnclave`] con [`Uso::Administracion`] |
//! | Operación | Memoria | La de `atmosphere-net` (`ring`), igual que en Windows |
//!
//! Las tres son ECDSA P-256 (SEC-21): en macOS no hace falta la excepción de Windows (D-60).
//!
//! **Cómo se guarda una clave.** El Secure Enclave no la entrega nunca: entrega un *bloque*
//! cifrado por él mismo que solo ese chip sabe usar (CryptoKit, `dataRepresentation`). Ese
//! bloque se guarda en un archivo (permisos 0600) y con él se vuelve a abrir la clave, también
//! tras reiniciar. Es lo mismo que hace Windows con el TPM, que guarda en disco la clave
//! cifrada por el chip. No se usa el llavero porque guardar ahí una clave del Secure Enclave
//! exige firmar el programa con un perfil de Apple (error -34018 sin él; sonda del set G).
//!
//! Las llamadas al sistema están en Swift (`platform/swift/ClavesSE`), porque CryptoKit solo
//! existe para Swift, y llegan aquí como funciones C. El `unsafe` está solo en este archivo,
//! cada bloque con su `SEGURIDAD:` (D-56).
//!
//! **Firmas.** [`ClaveEnclave::firmar`] firma el *mensaje* (ECDSA con SHA-256 del mensaje),
//! no un resumen ya calculado como en Windows: CryptoKit no admite resúmenes de fuera. El
//! resultado es la misma firma `r ‖ s` de 64 bytes, y es lo que pide el rasgo
//! `FirmanteIdentidad` del módulo net. La clave pública es SEC1 sin comprimir
//! (`04 ‖ X ‖ Y`, 65 bytes), la misma con la que net calcula el ID del equipo.

use std::ffi::{c_char, CString};
use std::fmt;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use super::ErrorClaves;

/// Firma ECDSA P-256 en formato `r ‖ s`.
pub type FirmaP256 = [u8; 64];
/// Tamaño de la clave pública sin comprimir (`04 ‖ X ‖ Y`).
pub const TAM_PUBLICA: usize = 65;
/// Tamaño de la firma `r ‖ s`.
pub const TAM_FIRMA: usize = 64;
/// Tamaño máximo del bloque del Secure Enclave. Los de la sonda miden 314 bytes (identidad)
/// y 380 (administración); el límite deja margen y evita leer archivos enormes.
pub const MAX_BLOQUE: usize = 4096;
/// Texto que se muestra en el diálogo de Touch ID si no se indica otro.
pub const MOTIVO_POR_DEFECTO: &str = "autorizar una acción de Atmosphere";

/// Cabecera del archivo de una clave: 6 bytes de marca, 1 de uso y 1 reservado (0).
const MARCA: &[u8; 6] = b"ATMSE1";
const TAM_CABECERA: usize = 8;
/// Tamaño del búfer para el texto de los errores del sistema.
const TAM_TEXTO_ERROR: usize = 512;

// Códigos de resultado de la parte en Swift (los mismos que en ClavesSE.swift).
const R_OK: i32 = 0;
const R_NO_DISPONIBLE: i32 = 1;
const R_CANCELADO: i32 = 2;
const R_SIN_INTERACCION: i32 = 3;
const R_BLOQUE_INVALIDO: i32 = 4;
const R_BUFER_PEQUENO: i32 = 5;
const R_INESPERADO: i32 = 6;
const R_AUTENTICACION_FALLIDA: i32 = 7;
const R_EXPORTAR_NEGADO: i32 = 100;
const R_EXPORTAR_CONSEGUIDO: i32 = 101;

/// Funciones de `platform/swift/ClavesSE`. `isize` es el `Int` de Swift.
mod ffi {
    use std::ffi::c_char;

    extern "C" {
        pub fn atm_se_disponible() -> i32;
        pub fn atm_se_presencia() -> i32;
        pub fn atm_se_crear(
            presencia: i32,
            bloque: *mut u8,
            bloque_cap: isize,
            bloque_len: *mut isize,
            publica: *mut u8,
            err_codigo: *mut i64,
            err_texto: *mut u8,
            err_cap: isize,
            err_len: *mut isize,
        ) -> i32;
        pub fn atm_se_publica(
            bloque: *const u8,
            bloque_len: isize,
            publica: *mut u8,
            err_codigo: *mut i64,
            err_texto: *mut u8,
            err_cap: isize,
            err_len: *mut isize,
        ) -> i32;
        #[allow(clippy::too_many_arguments)]
        pub fn atm_se_firmar(
            bloque: *const u8,
            bloque_len: isize,
            mensaje: *const u8,
            mensaje_len: isize,
            permitir_dialogo: i32,
            motivo: *const c_char,
            firma: *mut u8,
            err_codigo: *mut i64,
            err_texto: *mut u8,
            err_cap: isize,
            err_len: *mut isize,
        ) -> i32;
        pub fn atm_p256_verificar(
            publica: *const u8,
            publica_len: isize,
            mensaje: *const u8,
            mensaje_len: isize,
            firma: *const u8,
            firma_len: isize,
        ) -> i32;
        pub fn atm_sha256(datos: *const u8, datos_len: isize, salida: *mut u8);
        pub fn atm_se_intentar_exportar(
            err_codigo: *mut i64,
            err_texto: *mut u8,
            err_cap: isize,
            err_len: *mut isize,
        ) -> i32;
    }
}

/// Errores propios de macOS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorMac {
    /// Este Mac no tiene Secure Enclave (Mac Intel sin chip T2, máquina virtual).
    NoDisponible,
    /// El usuario canceló el diálogo de Touch ID o de la contraseña.
    Cancelado,
    /// La clave exige presencia y no se permitió mostrar el diálogo.
    SinInteraccion,
    /// El usuario no se identificó (huella o contraseña incorrectas).
    AutenticacionFallida,
    /// El archivo de la clave no es válido: alterado, cortado, de otro equipo o de otro programa.
    BloqueInvalido(String),
    /// Ya hay una clave en esa ruta: no se sobrescribe.
    YaExiste(PathBuf),
    /// No se pudo leer o escribir el archivo de la clave.
    Archivo {
        /// Qué se estaba haciendo.
        que: &'static str,
        /// Error del sistema.
        detalle: String,
    },
    /// Otro error del sistema (código y texto de macOS).
    Sistema {
        /// Qué se estaba haciendo.
        que: &'static str,
        /// Código de macOS (`NSError.code`).
        codigo: i64,
        /// Dominio, código y descripción.
        detalle: String,
    },
}

impl fmt::Display for ErrorMac {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErrorMac::NoDisponible => write!(f, "este Mac no tiene Secure Enclave"),
            ErrorMac::Cancelado => write!(f, "el usuario canceló"),
            ErrorMac::SinInteraccion => write!(
                f,
                "la clave pide Touch ID o la contraseña y no se permitió mostrar el diálogo"
            ),
            ErrorMac::AutenticacionFallida => write!(f, "huella o contraseña no válidas"),
            ErrorMac::BloqueInvalido(m) => write!(f, "el archivo de la clave no es válido: {m}"),
            ErrorMac::YaExiste(r) => write!(f, "ya hay una clave en {}", r.display()),
            ErrorMac::Archivo { que, detalle } => write!(f, "{que}: {detalle}"),
            ErrorMac::Sistema { que, detalle, .. } => write!(f, "{que}: {detalle}"),
        }
    }
}

impl From<ErrorMac> for ErrorClaves {
    fn from(e: ErrorMac) -> Self {
        ErrorClaves::Mac(e)
    }
}

/// Para qué es la clave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Uso {
    /// Clave de identidad: firma sin pedir nada al usuario.
    Identidad,
    /// Clave de administración: cada firma pide Touch ID o la contraseña del Mac (SEC-11).
    Administracion,
}

impl Uso {
    fn byte(self) -> u8 {
        match self {
            Uso::Identidad => 0,
            Uso::Administracion => 1,
        }
    }

    fn de_byte(b: u8) -> Option<Uso> {
        match b {
            0 => Some(Uso::Identidad),
            1 => Some(Uso::Administracion),
            _ => None,
        }
    }

    /// Nombre para mostrar.
    pub fn nombre(self) -> &'static str {
        match self {
            Uso::Identidad => "identidad (sin presencia)",
            Uso::Administracion => "administración (Touch ID o contraseña)",
        }
    }
}

/// Si una firma puede mostrar el diálogo de Touch ID o de la contraseña.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialogo<'a> {
    /// Puede preguntar al usuario, con este texto.
    Permitido {
        /// Para qué se pide (aparece en el diálogo).
        motivo: &'a str,
    },
    /// No puede preguntar: si la clave exige presencia, la firma falla.
    Prohibido,
}

/// Lo que se sabe del equipo, sin preguntar nada al usuario.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InfoMac {
    /// Hay Secure Enclave.
    pub secure_enclave: bool,
    /// Hay Touch ID con al menos una huella registrada.
    pub touch_id: bool,
    /// El usuario puede identificarse (Touch ID o la contraseña del Mac).
    pub presencia: bool,
}

impl InfoMac {
    /// Texto para mostrar.
    pub fn describir(&self) -> String {
        format!(
            "Secure Enclave: {}; Touch ID con huellas: {}; identificarse (Touch ID o contraseña): {}",
            si_no(self.secure_enclave),
            si_no(self.touch_id),
            si_no(self.presencia)
        )
    }
}

fn si_no(b: bool) -> &'static str {
    if b {
        "sí"
    } else {
        "no"
    }
}

/// ¿Tiene este Mac Secure Enclave?
pub fn disponible() -> bool {
    // SEGURIDAD: función sin argumentos que solo consulta el sistema.
    unsafe { ffi::atm_se_disponible() == 1 }
}

/// Qué hay en el equipo. No muestra ningún diálogo.
pub fn info() -> InfoMac {
    // SEGURIDAD: función sin argumentos; `canEvaluatePolicy` no muestra nada.
    let p = unsafe { ffi::atm_se_presencia() };
    InfoMac {
        secure_enclave: disponible(),
        touch_id: p & 1 != 0,
        presencia: p & 2 != 0,
    }
}

/// SHA-256 (CryptoKit).
pub fn sha256(datos: &[u8]) -> [u8; 32] {
    let mut h = [0u8; 32];
    // SEGURIDAD: `datos` vale para `datos.len()` bytes; la salida mide 32, lo que escribe.
    unsafe { ffi::atm_sha256(datos.as_ptr(), tam(datos.len()), h.as_mut_ptr()) };
    h
}

/// Verifica una firma `r ‖ s` con una clave pública sin comprimir, fuera del chip.
///
/// Una firma de otro tamaño cuenta como no válida. Una clave pública mal formada (o que no
/// es un punto de la curva) da error.
pub fn verificar_p256(publica: &[u8], mensaje: &[u8], firma: &[u8]) -> Result<bool, ErrorClaves> {
    // SEGURIDAD: cada puntero va con la longitud de su porción; Swift solo lee.
    let r = unsafe {
        ffi::atm_p256_verificar(
            publica.as_ptr(),
            tam(publica.len()),
            mensaje.as_ptr(),
            tam(mensaje.len()),
            firma.as_ptr(),
            tam(firma.len()),
        )
    };
    match r {
        1 => Ok(true),
        0 => Ok(false),
        _ => Err(ErrorClaves::Inesperado(format!(
            "clave pública P-256 mal formada ({} bytes)",
            publica.len()
        ))),
    }
}

/// Resultado de intentar sacar la clave privada del Secure Enclave (ARQ 9.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntentoExportar {
    /// `true` si el sistema la entregó (sería un fallo grave; lo exportado no se muestra).
    pub exportada: bool,
    /// Respuesta del sistema.
    pub detalle: String,
}

/// Intenta exportar la parte privada de una clave del Secure Enclave. CryptoKit no ofrece
/// ninguna forma; se prueba con la función general de Security.framework
/// (`SecKeyCopyExternalRepresentation`) sobre una clave temporal del Secure Enclave.
pub fn intentar_exportar_privada() -> Result<IntentoExportar, ErrorClaves> {
    let mut e = BuferError::nuevo();
    // SEGURIDAD: los cuatro punteros son de `e`, con su capacidad.
    let r = unsafe {
        ffi::atm_se_intentar_exportar(
            &mut e.codigo,
            e.texto.as_mut_ptr(),
            tam(TAM_TEXTO_ERROR),
            &mut e.len,
        )
    };
    match r {
        R_EXPORTAR_NEGADO => Ok(IntentoExportar {
            exportada: false,
            detalle: e.texto(),
        }),
        R_EXPORTAR_CONSEGUIDO => Ok(IntentoExportar {
            exportada: true,
            detalle: e.texto(),
        }),
        otro => Err(traducir("intentar exportar", otro, &e)),
    }
}

/// Una clave P-256 del Secure Enclave, guardada en un archivo como bloque cifrado por el chip.
pub struct ClaveEnclave {
    ruta: PathBuf,
    uso: Uso,
    bloque: Vec<u8>,
    publica: [u8; TAM_PUBLICA],
}

impl fmt::Debug for ClaveEnclave {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // El bloque no se muestra: no es la clave, pero tampoco hace falta en un registro.
        f.debug_struct("ClaveEnclave")
            .field("ruta", &self.ruta)
            .field("uso", &self.uso)
            .field("huella", &hex(&sha256(&self.publica)[..8]))
            .field("bloque", &format_args!("<{} bytes>", self.bloque.len()))
            .finish()
    }
}

impl ClaveEnclave {
    /// Crea una clave nueva en el Secure Enclave y guarda su bloque en `ruta` (permisos
    /// 0600). Si ya hay algo en `ruta`, no lo toca y da [`ErrorMac::YaExiste`]. Crear no
    /// pide nada al usuario, tampoco la de administración.
    pub fn crear(ruta: &Path, uso: Uso) -> Result<Self, ErrorClaves> {
        if !disponible() {
            return Err(ErrorMac::NoDisponible.into());
        }
        // Primero el archivo: si ya existe, no se crea ninguna clave.
        let mut archivo = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(ruta)
            .map_err(|e| {
                if e.kind() == io::ErrorKind::AlreadyExists {
                    ErrorClaves::from(ErrorMac::YaExiste(ruta.to_path_buf()))
                } else {
                    archivo_err("crear el archivo de la clave", &e)
                }
            })?;
        match crear_y_escribir(&mut archivo, uso) {
            Ok((bloque, publica)) => Ok(ClaveEnclave {
                ruta: ruta.to_path_buf(),
                uso,
                bloque,
                publica,
            }),
            Err(e) => {
                drop(archivo);
                let _ = fs::remove_file(ruta);
                Err(e)
            }
        }
    }

    /// Abre una clave guardada (también tras reiniciar). No pide nada al usuario.
    pub fn abrir(ruta: &Path) -> Result<Self, ErrorClaves> {
        let archivo = match File::open(ruta) {
            Ok(a) => a,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(ErrorClaves::NoExiste(ruta.display().to_string()))
            }
            Err(e) => return Err(archivo_err("abrir el archivo de la clave", &e)),
        };
        // Se lee como mucho un byte más del máximo, para saber si se pasa.
        let mut datos = Vec::new();
        archivo
            .take((TAM_CABECERA + MAX_BLOQUE + 1) as u64)
            .read_to_end(&mut datos)
            .map_err(|e| archivo_err("leer el archivo de la clave", &e))?;
        let (uso, bloque) = leer_cabecera(&datos)?;
        let publica = publica_de(bloque)?;
        Ok(ClaveEnclave {
            ruta: ruta.to_path_buf(),
            uso,
            bloque: bloque.to_vec(),
            publica,
        })
    }

    /// Borra el archivo. La clave deja de poder usarse para siempre: el Secure Enclave no
    /// guarda nada aparte del bloque.
    pub fn borrar(self) -> Result<(), ErrorClaves> {
        fs::remove_file(&self.ruta).map_err(|e| archivo_err("borrar el archivo de la clave", &e))
    }

    /// Ruta del archivo.
    pub fn ruta(&self) -> &Path {
        &self.ruta
    }

    /// Para qué es.
    pub fn uso(&self) -> Uso {
        self.uso
    }

    /// Clave pública sin comprimir (`04 ‖ X ‖ Y`).
    pub fn publica(&self) -> [u8; TAM_PUBLICA] {
        self.publica
    }

    /// Firma un mensaje. Si es la clave de administración, muestra Touch ID o la contraseña
    /// con el texto por defecto.
    pub fn firmar(&self, mensaje: &[u8]) -> Result<FirmaP256, ErrorClaves> {
        self.firmar_con(
            mensaje,
            Dialogo::Permitido {
                motivo: MOTIVO_POR_DEFECTO,
            },
        )
    }

    /// Firma un mensaje, diciendo si se puede mostrar el diálogo. Cada firma de la clave de
    /// administración pide al usuario por separado: una autorización no sirve para la
    /// siguiente.
    pub fn firmar_con(
        &self,
        mensaje: &[u8],
        dialogo: Dialogo<'_>,
    ) -> Result<FirmaP256, ErrorClaves> {
        let (permitir, motivo) = match dialogo {
            Dialogo::Permitido { motivo } => (
                1,
                Some(CString::new(motivo.replace('\0', " ")).map_err(|_| {
                    ErrorClaves::Inesperado("texto del diálogo no válido".to_string())
                })?),
            ),
            Dialogo::Prohibido => (0, None),
        };
        let motivo_ptr: *const c_char = motivo.as_ref().map_or(std::ptr::null(), |m| m.as_ptr());
        let mut firma = [0u8; TAM_FIRMA];
        let mut e = BuferError::nuevo();
        // SEGURIDAD: bloque y mensaje van con su longitud; `motivo_ptr` es nulo o apunta a
        // una cadena C que vive hasta el final de esta función; la firma mide 64 bytes, que
        // es lo único que escribe Swift; los punteros de error son de `e`, con su capacidad.
        let r = unsafe {
            ffi::atm_se_firmar(
                self.bloque.as_ptr(),
                tam(self.bloque.len()),
                mensaje.as_ptr(),
                tam(mensaje.len()),
                permitir,
                motivo_ptr,
                firma.as_mut_ptr(),
                &mut e.codigo,
                e.texto.as_mut_ptr(),
                tam(TAM_TEXTO_ERROR),
                &mut e.len,
            )
        };
        if r != R_OK {
            return Err(traducir("firmar", r, &e));
        }
        Ok(firma)
    }
}

/// Crea la clave en el Secure Enclave y escribe su archivo.
fn crear_y_escribir(
    archivo: &mut File,
    uso: Uso,
) -> Result<(Vec<u8>, [u8; TAM_PUBLICA]), ErrorClaves> {
    let mut bloque = vec![0u8; MAX_BLOQUE];
    let mut len: isize = 0;
    let mut publica = [0u8; TAM_PUBLICA];
    let mut e = BuferError::nuevo();
    let presencia = i32::from(uso == Uso::Administracion);
    // SEGURIDAD: `bloque` tiene MAX_BLOQUE bytes y así se declara (Swift comprueba que cabe
    // antes de copiar); `publica` mide 65, lo que escribe Swift; `len` y los punteros de
    // error son variables locales.
    let r = unsafe {
        ffi::atm_se_crear(
            presencia,
            bloque.as_mut_ptr(),
            tam(MAX_BLOQUE),
            &mut len,
            publica.as_mut_ptr(),
            &mut e.codigo,
            e.texto.as_mut_ptr(),
            tam(TAM_TEXTO_ERROR),
            &mut e.len,
        )
    };
    if r != R_OK {
        return Err(traducir("crear la clave en el Secure Enclave", r, &e));
    }
    let n = usize::try_from(len).unwrap_or(0);
    if n == 0 || n > MAX_BLOQUE || publica[0] != 0x04 {
        return Err(ErrorClaves::Inesperado(format!(
            "bloque de {n} bytes o clave pública que no empieza por 04"
        )));
    }
    bloque.truncate(n);
    let mut datos = Vec::with_capacity(TAM_CABECERA + n);
    datos.extend_from_slice(MARCA);
    datos.push(uso.byte());
    datos.push(0);
    datos.extend_from_slice(&bloque);
    archivo
        .write_all(&datos)
        .and_then(|()| archivo.sync_all())
        .map_err(|e| archivo_err("escribir el archivo de la clave", &e))?;
    Ok((bloque, publica))
}

/// Comprueba la cabecera y devuelve el uso y el bloque.
fn leer_cabecera(datos: &[u8]) -> Result<(Uso, &[u8]), ErrorClaves> {
    let invalido = |m: String| ErrorClaves::from(ErrorMac::BloqueInvalido(m));
    if datos.len() <= TAM_CABECERA {
        return Err(invalido(format!("demasiado corto ({} bytes)", datos.len())));
    }
    if datos.len() > TAM_CABECERA + MAX_BLOQUE {
        return Err(invalido(format!(
            "más de {} bytes",
            TAM_CABECERA + MAX_BLOQUE
        )));
    }
    if &datos[..6] != MARCA {
        return Err(invalido(
            "no es un archivo de clave de Atmosphere".to_string(),
        ));
    }
    let uso = Uso::de_byte(datos[6])
        .ok_or_else(|| invalido(format!("uso desconocido ({})", datos[6])))?;
    if datos[7] != 0 {
        return Err(invalido(format!(
            "byte reservado distinto de 0 ({})",
            datos[7]
        )));
    }
    Ok((uso, &datos[TAM_CABECERA..]))
}

/// Clave pública de un bloque, sin pedir nada al usuario.
fn publica_de(bloque: &[u8]) -> Result<[u8; TAM_PUBLICA], ErrorClaves> {
    let mut publica = [0u8; TAM_PUBLICA];
    let mut e = BuferError::nuevo();
    // SEGURIDAD: el bloque va con su longitud; `publica` mide 65, lo que escribe Swift; los
    // punteros de error son de `e`, con su capacidad.
    let r = unsafe {
        ffi::atm_se_publica(
            bloque.as_ptr(),
            tam(bloque.len()),
            publica.as_mut_ptr(),
            &mut e.codigo,
            e.texto.as_mut_ptr(),
            tam(TAM_TEXTO_ERROR),
            &mut e.len,
        )
    };
    if r != R_OK {
        return Err(traducir("abrir la clave", r, &e));
    }
    if publica[0] != 0x04 {
        return Err(ErrorClaves::Inesperado(
            "clave pública que no empieza por 04".to_string(),
        ));
    }
    Ok(publica)
}

/// Búfer donde Swift deja el código y el texto de un error.
struct BuferError {
    codigo: i64,
    texto: [u8; TAM_TEXTO_ERROR],
    len: isize,
}

impl BuferError {
    fn nuevo() -> Self {
        BuferError {
            codigo: 0,
            texto: [0; TAM_TEXTO_ERROR],
            len: 0,
        }
    }

    fn texto(&self) -> String {
        let n = usize::try_from(self.len).unwrap_or(0).min(TAM_TEXTO_ERROR);
        String::from_utf8_lossy(&self.texto[..n]).into_owned()
    }
}

/// Convierte un código de la parte en Swift en un error.
fn traducir(que: &'static str, r: i32, e: &BuferError) -> ErrorClaves {
    match r {
        R_NO_DISPONIBLE => ErrorMac::NoDisponible.into(),
        R_CANCELADO => ErrorMac::Cancelado.into(),
        R_SIN_INTERACCION => ErrorMac::SinInteraccion.into(),
        R_AUTENTICACION_FALLIDA => ErrorMac::AutenticacionFallida.into(),
        R_BLOQUE_INVALIDO => ErrorMac::BloqueInvalido(e.texto()).into(),
        R_BUFER_PEQUENO => ErrorClaves::Inesperado(format!("{que}: el bloque no cabe")),
        R_INESPERADO => ErrorClaves::Inesperado(format!("{que}: {}", e.texto())),
        _ => ErrorMac::Sistema {
            que,
            codigo: e.codigo,
            detalle: e.texto(),
        }
        .into(),
    }
}

fn archivo_err(que: &'static str, e: &io::Error) -> ErrorClaves {
    ErrorMac::Archivo {
        que,
        detalle: e.to_string(),
    }
    .into()
}

/// Longitud en el tipo `Int` de Swift. Una porción de Rust nunca pasa de `isize::MAX`.
fn tam(n: usize) -> isize {
    isize::try_from(n).unwrap_or(isize::MAX)
}

/// Hexadecimal en minúsculas.
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Contenido de un archivo de clave con esta cabecera y `n` bytes de bloque.
    fn archivo(marca: &[u8], uso: u8, reservado: u8, n: usize) -> Vec<u8> {
        let mut v = marca.to_vec();
        v.push(uso);
        v.push(reservado);
        v.extend(std::iter::repeat_n(7u8, n));
        v
    }

    #[test]
    fn la_cabecera_rechaza_archivos_que_no_son_claves() {
        let bueno = archivo(MARCA, 0, 0, 300);
        let (uso, bloque) = leer_cabecera(&bueno).unwrap();
        assert_eq!((uso, bloque.len()), (Uso::Identidad, 300));
        let admin = archivo(MARCA, 1, 0, 10);
        assert_eq!(leer_cabecera(&admin).unwrap().0, Uso::Administracion);
        assert!(leer_cabecera(&archivo(MARCA, 0, 0, MAX_BLOQUE)).is_ok());

        let malos: Vec<Vec<u8>> = vec![
            Vec::new(),
            MARCA.to_vec(),
            archivo(MARCA, 0, 0, 0),              // sin bloque
            archivo(b"ATMSE2", 0, 0, 10),         // otra marca
            archivo(MARCA, 2, 0, 10),             // uso desconocido
            archivo(MARCA, 0, 1, 10),             // reservado distinto de 0
            archivo(MARCA, 0, 0, MAX_BLOQUE + 1), // demasiado grande
        ];
        for m in malos {
            assert!(
                matches!(
                    leer_cabecera(&m),
                    Err(ErrorClaves::Mac(ErrorMac::BloqueInvalido(_)))
                ),
                "aceptada una cabecera de {} bytes",
                m.len()
            );
        }
    }

    #[test]
    fn los_codigos_de_swift_se_traducen() {
        let mut e = BuferError::nuevo();
        e.texto[..5].copy_from_slice(b"hola!");
        e.len = 5;
        e.codigo = -2;
        assert_eq!(
            traducir("x", R_CANCELADO, &e),
            ErrorClaves::Mac(ErrorMac::Cancelado)
        );
        assert_eq!(
            traducir("x", R_SIN_INTERACCION, &e),
            ErrorClaves::Mac(ErrorMac::SinInteraccion)
        );
        assert_eq!(
            traducir("x", R_BLOQUE_INVALIDO, &e),
            ErrorClaves::Mac(ErrorMac::BloqueInvalido("hola!".to_string()))
        );
        assert!(matches!(
            traducir("x", 9, &e),
            ErrorClaves::Mac(ErrorMac::Sistema { codigo: -2, .. })
        ));
        // Un largo fuera de rango no se lee fuera del búfer.
        e.len = 10_000;
        assert_eq!(e.texto().len(), TAM_TEXTO_ERROR);
        e.len = -1;
        assert_eq!(e.texto(), "");
    }
}
