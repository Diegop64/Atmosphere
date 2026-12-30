//! Claves ECDSA P-256 en Windows con CNG (NCrypt y BCrypt), y estado del TPM (D-56).
//!
//! # Llamadas
//!
//! - **Clave guardada** ([`ClaveGuardada`]): NCrypt con el proveedor
//!   `Microsoft Platform Crypto Provider` (TPM) o `Microsoft Software Key Storage Provider`
//!   (sin chip). `NCryptCreatePersistedKey` con `ECDSA_P256`, política de exportación 0
//!   (no exportable), `NCryptFinalizeKey`. Se guarda con nombre en el perfil del usuario y se
//!   vuelve a abrir con `NCryptOpenKey`. Firma con `NCryptSignHash` sobre un resumen SHA-256;
//!   la firma sale en formato `r ‖ s` (64 bytes).
//! - **Clave en memoria** ([`ClaveMemoria`], la de operación): BCrypt, generada en memoria con
//!   `BCryptGenerateKeyPair` y firmada con `BCryptSignHash`. No se guarda en ningún sitio.
//! - **Verificar** ([`verificar_p256`], [`verificar_rsa`]): BCrypt con la clave pública
//!   importada (`BCryptImportKeyPair`) y `BCryptVerifySignature`, sin pasar por el chip: es
//!   lo que hará el otro equipo.
//! - **TPM** ([`info_tpm`]): `Tbsi_GetDeviceInfo` de TPM Base Services.
//!
//! Los manejadores se liberan en `Drop` (`NCryptFreeObject`, `BCryptDestroyKey`,
//! `BCryptCloseAlgorithmProvider`). Las claves privadas nunca se leen: el intento de
//! exportarlas ([`ClaveGuardada::intentar_exportar_privada`]) solo dice si Windows lo permitió
//! y borra lo que hubiera salido.

use std::ffi::c_void;
use std::ptr;

use windows_sys::core::{HRESULT, PCWSTR};
use windows_sys::Win32::Foundation::{NTE_BAD_KEYSET, NTE_EXISTS, NTSTATUS};
use windows_sys::Win32::Security::Cryptography::{
    BCryptCloseAlgorithmProvider, BCryptDestroyKey, BCryptExportKey, BCryptFinalizeKeyPair,
    BCryptGenerateKeyPair, BCryptHash, BCryptImportKeyPair, BCryptOpenAlgorithmProvider,
    BCryptSignHash, BCryptVerifySignature, NCryptCreatePersistedKey, NCryptDeleteKey,
    NCryptExportKey, NCryptFinalizeKey, NCryptFreeObject, NCryptGetProperty, NCryptOpenKey,
    NCryptOpenStorageProvider, NCryptSetProperty, NCryptSignHash, BCRYPT_ALG_HANDLE,
    BCRYPT_ECCPRIVATE_BLOB, BCRYPT_ECCPUBLIC_BLOB, BCRYPT_ECDSA_P256_ALGORITHM, BCRYPT_KEY_HANDLE,
    BCRYPT_PAD_PKCS1, BCRYPT_PAD_PSS, BCRYPT_PKCS1_PADDING_INFO, BCRYPT_PSS_PADDING_INFO,
    BCRYPT_RSAPUBLIC_BLOB, BCRYPT_RSA_ALGORITHM, BCRYPT_SHA256_ALGORITHM, MS_KEY_STORAGE_PROVIDER,
    MS_PLATFORM_CRYPTO_PROVIDER, NCRYPT_ECDSA_P256_ALGORITHM, NCRYPT_EXPORT_POLICY_PROPERTY,
    NCRYPT_IMPL_HARDWARE_FLAG, NCRYPT_IMPL_TYPE_PROPERTY, NCRYPT_KEY_HANDLE, NCRYPT_PERSIST_FLAG,
    NCRYPT_PKCS8_PRIVATE_KEY_BLOB, NCRYPT_PROV_HANDLE, NCRYPT_SILENT_FLAG,
};
use windows_sys::Win32::System::TpmBaseServices::{Tbsi_GetDeviceInfo, TPM_DEVICE_INFO};

use super::{Almacen, ErrorClaves};

/// `STATUS_INVALID_SIGNATURE`: la firma no corresponde.
const FIRMA_NO_VALIDA: NTSTATUS = 0xC000_A000_u32 as NTSTATUS;

/// Firma ECDSA P-256 en formato `r ‖ s`.
pub type FirmaP256 = [u8; 64];

/// Texto UTF-16 terminado en cero, para las funciones de Windows.
fn ancho(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Lo que se espera antes de volver a pedir algo al TPM que ha fallado de paso.
const REINTENTOS: [std::time::Duration; 4] = [
    std::time::Duration::from_millis(250),
    std::time::Duration::from_millis(500),
    std::time::Duration::from_secs(1),
    std::time::Duration::from_secs(2),
];

/// Un HRESULT negativo es un error.
fn hr(que: &'static str, r: HRESULT) -> Result<(), ErrorClaves> {
    if r < 0 {
        Err(ErrorClaves::Windows { que, codigo: r })
    } else {
        Ok(())
    }
}

/// Un NTSTATUS negativo es un error.
fn nt(que: &'static str, s: NTSTATUS) -> Result<(), ErrorClaves> {
    if s < 0 {
        Err(ErrorClaves::Windows { que, codigo: s })
    } else {
        Ok(())
    }
}

// ------------------------------------------------------------------------------ TPM

/// Estado del TPM según TPM Base Services.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InfoTpm {
    /// Código de `Tbsi_GetDeviceInfo` (0 si hay TPM).
    pub codigo: u32,
    /// Versión del TPM: 1 = 1.2, 2 = 2.0. `None` si no hay.
    pub version: Option<u32>,
}

impl InfoTpm {
    /// Hay un TPM 2.0.
    pub fn es_tpm2(&self) -> bool {
        self.version == Some(2)
    }

    /// Texto para mostrar.
    pub fn describir(&self) -> String {
        match self.version {
            Some(2) => "TPM 2.0".into(),
            Some(1) => "TPM 1.2 (no sirve: hace falta 2.0 para P-256)".into(),
            Some(v) => format!("TPM de versión desconocida ({v})"),
            None => format!(
                "sin TPM utilizable (0x{:08X}: {})",
                self.codigo,
                super::explicar(self.codigo as i32)
            ),
        }
    }
}

/// Pregunta a Windows si hay TPM y de qué versión.
pub fn info_tpm() -> InfoTpm {
    let mut info = TPM_DEVICE_INFO::default();
    // SEGURIDAD: `info` es una estructura local del tamaño que se declara; Windows solo
    // escribe dentro de ella.
    let codigo = unsafe {
        Tbsi_GetDeviceInfo(
            std::mem::size_of::<TPM_DEVICE_INFO>() as u32,
            (&mut info as *mut TPM_DEVICE_INFO).cast::<c_void>(),
        )
    };
    InfoTpm {
        codigo,
        version: (codigo == 0).then_some(info.tpmVersion),
    }
}

// ------------------------------------------------------------------------------ NCrypt

/// Proveedor de NCrypt abierto.
#[derive(Debug)]
struct Proveedor(NCRYPT_PROV_HANDLE);

impl Proveedor {
    fn abrir(almacen: Almacen) -> Result<Self, ErrorClaves> {
        let nombre: PCWSTR = match almacen {
            Almacen::Tpm => MS_PLATFORM_CRYPTO_PROVIDER,
            Almacen::Sistema => MS_KEY_STORAGE_PROVIDER,
        };
        let mut h: NCRYPT_PROV_HANDLE = 0;
        // SEGURIDAD: `h` es local; `nombre` es una constante UTF-16 terminada en cero.
        hr("abrir el proveedor de claves", unsafe {
            NCryptOpenStorageProvider(&mut h, nombre, 0)
        })?;
        Ok(Proveedor(h))
    }
}

impl Drop for Proveedor {
    fn drop(&mut self) {
        if self.0 != 0 {
            // SEGURIDAD: manejador válido, propio y que no se vuelve a usar.
            unsafe { NCryptFreeObject(self.0) };
        }
    }
}

/// Lee una propiedad `u32` de un objeto de NCrypt.
fn propiedad_u32(h: usize, nombre: PCWSTR, que: &'static str) -> Result<u32, ErrorClaves> {
    let mut v: u32 = 0;
    let mut n: u32 = 0;
    // SEGURIDAD: se pasa un búfer local de 4 bytes y se declara ese tamaño.
    hr(que, unsafe {
        NCryptGetProperty(h, nombre, (&mut v as *mut u32).cast::<u8>(), 4, &mut n, 0)
    })?;
    if n != 4 {
        return Err(ErrorClaves::Inesperado(format!(
            "{que}: {n} bytes en vez de 4"
        )));
    }
    Ok(v)
}

/// Exporta un blob de una clave de NCrypt (dos llamadas: tamaño y datos).
fn exportar_ncrypt(
    h: NCRYPT_KEY_HANDLE,
    tipo: PCWSTR,
    que: &'static str,
) -> Result<Vec<u8>, ErrorClaves> {
    let mut n: u32 = 0;
    // SEGURIDAD: primera llamada sin búfer, solo para saber el tamaño.
    hr(que, unsafe {
        NCryptExportKey(
            h,
            0,
            tipo,
            ptr::null(),
            ptr::null_mut(),
            0,
            &mut n,
            NCRYPT_SILENT_FLAG,
        )
    })?;
    let mut buf = vec![0u8; n as usize];
    // SEGURIDAD: `buf` mide exactamente lo que se declara.
    hr(que, unsafe {
        NCryptExportKey(
            h,
            0,
            tipo,
            ptr::null(),
            buf.as_mut_ptr(),
            n,
            &mut n,
            NCRYPT_SILENT_FLAG,
        )
    })?;
    buf.truncate(n as usize);
    Ok(buf)
}

/// Resultado de intentar exportar la clave privada.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntentoExportar {
    /// Formato pedido.
    pub formato: &'static str,
    /// `Err(código)` si Windows lo negó (lo correcto); `Ok(bytes)` si salió la clave.
    pub resultado: Result<usize, i32>,
}

/// Clave ECDSA P-256 guardada con nombre en el TPM o en el almacén del sistema.
#[derive(Debug)]
pub struct ClaveGuardada {
    h: NCRYPT_KEY_HANDLE,
    // Se declara después de `h`: se libera después de la clave.
    _prov: Proveedor,
    nombre: String,
    almacen: Almacen,
}

impl ClaveGuardada {
    /// Crea la clave `nombre`, no exportable. **Nunca sustituye una que ya exista**: en ese
    /// caso da [`ErrorClaves::YaExiste`] y la que había sigue intacta (HU-1.54; en la fase 0
    /// se creaba con `NCRYPT_OVERWRITE_KEY_FLAG`).
    ///
    /// El servicio del TPM atiende a todo el equipo (BitLocker, Hello, otros programas) y a veces
    /// rechaza una petición que un instante después acepta: esos errores se reintentan unas
    /// pocas veces ([`super::pasajero`]). Nunca se cambia por eso de almacén.
    pub fn crear(almacen: Almacen, nombre: &str) -> Result<Self, ErrorClaves> {
        for espera in REINTENTOS {
            match Self::crear_una_vez(almacen, nombre) {
                Err(e) if e.codigo().is_some_and(super::pasajero) => {
                    // Que se vea: si pasa a menudo, no es de paso.
                    eprintln!("     ▲ el TPM ha rechazado crear la clave y se reintenta: {e}");
                    std::thread::sleep(espera);
                }
                r => return r,
            }
        }
        Self::crear_una_vez(almacen, nombre)
    }

    fn crear_una_vez(almacen: Almacen, nombre: &str) -> Result<Self, ErrorClaves> {
        let prov = Proveedor::abrir(almacen)?;
        let n = ancho(nombre);
        let mut h: NCRYPT_KEY_HANDLE = 0;
        // SEGURIDAD: `h` es local; el nombre es UTF-16 terminado en cero y vive hasta el final.
        let r = unsafe {
            NCryptCreatePersistedKey(
                prov.0,
                &mut h,
                NCRYPT_ECDSA_P256_ALGORITHM,
                n.as_ptr(),
                0,
                0,
            )
        };
        if r == NTE_EXISTS {
            return Err(ErrorClaves::YaExiste(nombre.to_string()));
        }
        hr("crear la clave", r)?;
        // A partir de aquí, `clave` libera el manejador si algo falla.
        let clave = ClaveGuardada {
            h,
            _prov: prov,
            nombre: nombre.to_string(),
            almacen,
        };
        // Política de exportación 0: ni exportable ni en claro. En el almacén del sistema es
        // lo que impide sacarla; en el TPM ya es así siempre y algunas versiones rechazan
        // cambiarla, así que allí un fallo no importa.
        let politica: u32 = 0;
        // SEGURIDAD: se pasa un `u32` local y su tamaño.
        let r = unsafe {
            NCryptSetProperty(
                clave.h,
                NCRYPT_EXPORT_POLICY_PROPERTY,
                (&politica as *const u32).cast::<u8>(),
                4,
                NCRYPT_PERSIST_FLAG,
            )
        };
        if almacen == Almacen::Sistema {
            hr("fijar la política de exportación", r)?;
        }
        // SEGURIDAD: manejador válido recién creado.
        hr("finalizar la clave", unsafe {
            NCryptFinalizeKey(clave.h, NCRYPT_SILENT_FLAG)
        })?;
        Ok(clave)
    }

    /// Abre la clave `nombre`, creada antes (también en otra ejecución o tras reiniciar).
    pub fn abrir(almacen: Almacen, nombre: &str) -> Result<Self, ErrorClaves> {
        let prov = Proveedor::abrir(almacen)?;
        let n = ancho(nombre);
        let mut h: NCRYPT_KEY_HANDLE = 0;
        // SEGURIDAD: `h` es local; el nombre es UTF-16 terminado en cero.
        let r = unsafe { NCryptOpenKey(prov.0, &mut h, n.as_ptr(), 0, NCRYPT_SILENT_FLAG) };
        if r == NTE_BAD_KEYSET {
            return Err(ErrorClaves::NoExiste(nombre.to_string()));
        }
        hr("abrir la clave", r)?;
        Ok(ClaveGuardada {
            h,
            _prov: prov,
            nombre: nombre.to_string(),
            almacen,
        })
    }

    /// Borra la clave del almacén.
    pub fn borrar(mut self) -> Result<(), ErrorClaves> {
        let h = std::mem::replace(&mut self.h, 0);
        // SEGURIDAD: `NCryptDeleteKey` libera también el manejador; por eso se pone a 0 antes,
        // para que `Drop` no lo libere otra vez.
        hr("borrar la clave", unsafe { NCryptDeleteKey(h, 0) })
    }

    /// Nombre de la clave.
    pub fn nombre(&self) -> &str {
        &self.nombre
    }

    /// Dónde está guardada.
    pub fn almacen(&self) -> Almacen {
        self.almacen
    }

    /// Firma un resumen SHA-256.
    pub fn firmar(&self, resumen: &[u8; 32]) -> Result<FirmaP256, ErrorClaves> {
        let mut firma = [0u8; 64];
        let mut n: u32 = 0;
        // SEGURIDAD: entrada de 32 bytes y salida de 64, los tamaños que se declaran.
        hr("firmar", unsafe {
            NCryptSignHash(
                self.h,
                ptr::null(),
                resumen.as_ptr(),
                32,
                firma.as_mut_ptr(),
                64,
                &mut n,
                NCRYPT_SILENT_FLAG,
            )
        })?;
        if n != 64 {
            return Err(ErrorClaves::Inesperado(format!("firma de {n} bytes")));
        }
        Ok(firma)
    }

    /// Clave pública en formato `BCRYPT_ECCPUBLIC_BLOB` (8 bytes de cabecera, X e Y).
    pub fn publica(&self) -> Result<Vec<u8>, ErrorClaves> {
        exportar_ncrypt(self.h, BCRYPT_ECCPUBLIC_BLOB, "exportar la clave pública")
    }

    /// Política de exportación guardada (0 = no exportable).
    pub fn politica_exportacion(&self) -> Result<u32, ErrorClaves> {
        propiedad_u32(
            self.h,
            NCRYPT_EXPORT_POLICY_PROPERTY,
            "leer la política de exportación",
        )
    }

    /// `true` si el proveedor de la clave dice que trabaja en hardware. Es una propiedad del
    /// proveedor, no de la clave: el del TPM no la admite sobre una clave (`NTE_NOT_SUPPORTED`,
    /// visto en el PC de pruebas).
    pub fn en_hardware(&self) -> Result<bool, ErrorClaves> {
        Ok(propiedad_u32(
            self._prov.0,
            NCRYPT_IMPL_TYPE_PROPERTY,
            "leer el tipo de implementación",
        )? & NCRYPT_IMPL_HARDWARE_FLAG
            != 0)
    }

    /// Intenta exportar la clave privada en los dos formatos habituales. Lo correcto es que
    /// Windows lo niegue en los dos. Si alguno sale, no se muestra: se borra y se informa.
    pub fn intentar_exportar_privada(&self) -> Vec<IntentoExportar> {
        [
            ("ECCPRIVATEBLOB", BCRYPT_ECCPRIVATE_BLOB),
            ("PKCS8_PRIVATEKEY", NCRYPT_PKCS8_PRIVATE_KEY_BLOB),
        ]
        .into_iter()
        .map(|(formato, tipo)| {
            let resultado = match exportar_ncrypt(self.h, tipo, "exportar la clave privada") {
                Ok(mut datos) => {
                    let n = datos.len();
                    // `zeroize` no deja que el compilador quite la puesta a cero (HU-1.54).
                    zeroize::Zeroize::zeroize(&mut datos);
                    Ok(n)
                }
                Err(e) => Err(e.codigo().unwrap_or(-1)),
            };
            IntentoExportar { formato, resultado }
        })
        .collect()
    }
}

impl Drop for ClaveGuardada {
    fn drop(&mut self) {
        if self.h != 0 {
            // SEGURIDAD: manejador válido y propio; no se vuelve a usar.
            unsafe { NCryptFreeObject(self.h) };
        }
    }
}

// ------------------------------------------------------------------------------ BCrypt

/// Algoritmo de BCrypt abierto.
#[derive(Debug)]
struct Algoritmo(BCRYPT_ALG_HANDLE);

impl Algoritmo {
    fn abrir(id: PCWSTR, que: &'static str) -> Result<Self, ErrorClaves> {
        let mut h: BCRYPT_ALG_HANDLE = ptr::null_mut();
        // SEGURIDAD: `h` es local; `id` es una constante UTF-16 terminada en cero.
        nt(que, unsafe {
            BCryptOpenAlgorithmProvider(&mut h, id, ptr::null(), 0)
        })?;
        Ok(Algoritmo(h))
    }
}

impl Drop for Algoritmo {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SEGURIDAD: manejador válido y propio.
            unsafe { BCryptCloseAlgorithmProvider(self.0, 0) };
        }
    }
}

/// Clave de BCrypt.
#[derive(Debug)]
struct ClaveBcrypt(BCRYPT_KEY_HANDLE);

impl Drop for ClaveBcrypt {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SEGURIDAD: manejador válido y propio.
            unsafe { BCryptDestroyKey(self.0) };
        }
    }
}

/// SHA-256 con BCrypt.
pub fn sha256(datos: &[u8]) -> Result<[u8; 32], ErrorClaves> {
    let alg = Algoritmo::abrir(BCRYPT_SHA256_ALGORITHM, "abrir SHA-256")?;
    let mut r = [0u8; 32];
    let len = u32::try_from(datos.len())
        .map_err(|_| ErrorClaves::Inesperado("datos de más de 4 GB".into()))?;
    // SEGURIDAD: entrada y salida con sus tamaños reales; sin clave (HMAC no).
    nt("calcular SHA-256", unsafe {
        BCryptHash(
            alg.0,
            ptr::null(),
            0,
            datos.as_ptr(),
            len,
            r.as_mut_ptr(),
            32,
        )
    })?;
    Ok(r)
}

/// Importa una clave pública en BCrypt.
fn importar_publica(
    alg: &Algoritmo,
    tipo: PCWSTR,
    blob: &[u8],
) -> Result<ClaveBcrypt, ErrorClaves> {
    let mut k: BCRYPT_KEY_HANDLE = ptr::null_mut();
    let len = u32::try_from(blob.len())
        .map_err(|_| ErrorClaves::Inesperado("clave pública enorme".into()))?;
    // SEGURIDAD: el blob se pasa con su tamaño real; Windows valida su formato.
    nt("importar la clave pública", unsafe {
        BCryptImportKeyPair(alg.0, ptr::null_mut(), tipo, &mut k, blob.as_ptr(), len, 0)
    })?;
    Ok(ClaveBcrypt(k))
}

/// Verifica una firma: `Ok(true)` válida, `Ok(false)` no válida, `Err` si no se pudo comprobar.
fn verificar_con(
    k: &ClaveBcrypt,
    relleno: *const c_void,
    resumen: &[u8; 32],
    firma: &[u8],
    flags: u32,
) -> Result<bool, ErrorClaves> {
    let len =
        u32::try_from(firma.len()).map_err(|_| ErrorClaves::Inesperado("firma enorme".into()))?;
    // SEGURIDAD: resumen de 32 bytes y firma con su tamaño real; `relleno` es nulo o apunta a
    // una estructura de relleno que vive mientras dura la llamada.
    let s = unsafe {
        BCryptVerifySignature(
            k.0,
            relleno,
            resumen.as_ptr(),
            32,
            firma.as_ptr(),
            len,
            flags,
        )
    };
    match s {
        0 => Ok(true),
        FIRMA_NO_VALIDA => Ok(false),
        otro => Err(ErrorClaves::Windows {
            que: "verificar la firma",
            codigo: otro,
        }),
    }
}

/// Verifica una firma ECDSA P-256 con la clave pública en formato `BCRYPT_ECCPUBLIC_BLOB`,
/// sin usar el chip (como lo hará el otro equipo).
pub fn verificar_p256(
    publica: &[u8],
    resumen: &[u8; 32],
    firma: &[u8],
) -> Result<bool, ErrorClaves> {
    let alg = Algoritmo::abrir(BCRYPT_ECDSA_P256_ALGORITHM, "abrir ECDSA P-256")?;
    let k = importar_publica(&alg, BCRYPT_ECCPUBLIC_BLOB, publica)?;
    verificar_con(&k, ptr::null(), resumen, firma, 0)
}

/// Resultado de verificar una firma RSA con los dos rellenos posibles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VerificacionRsa {
    /// Válida con PKCS #1 v1.5 y SHA-256.
    pub pkcs1: bool,
    /// Válida con PSS, SHA-256 y sal de 32 bytes.
    pub pss: bool,
}

/// Verifica una firma RSA (Windows Hello) con la clave pública en formato
/// `BCRYPT_RSAPUBLIC_BLOB`. Prueba los dos rellenos, porque la documentación de Microsoft y
/// la práctica (Chromium) no coinciden en cuál usa Windows Hello.
pub fn verificar_rsa(
    publica: &[u8],
    resumen: &[u8; 32],
    firma: &[u8],
) -> Result<VerificacionRsa, ErrorClaves> {
    let alg = Algoritmo::abrir(BCRYPT_RSA_ALGORITHM, "abrir RSA")?;
    let k = importar_publica(&alg, BCRYPT_RSAPUBLIC_BLOB, publica)?;
    let p1 = BCRYPT_PKCS1_PADDING_INFO {
        pszAlgId: BCRYPT_SHA256_ALGORITHM,
    };
    let pss = BCRYPT_PSS_PADDING_INFO {
        pszAlgId: BCRYPT_SHA256_ALGORITHM,
        cbSalt: 32,
    };
    Ok(VerificacionRsa {
        pkcs1: verificar_con(
            &k,
            (&p1 as *const BCRYPT_PKCS1_PADDING_INFO).cast::<c_void>(),
            resumen,
            firma,
            BCRYPT_PAD_PKCS1,
        )
        .unwrap_or(false),
        pss: verificar_con(
            &k,
            (&pss as *const BCRYPT_PSS_PADDING_INFO).cast::<c_void>(),
            resumen,
            firma,
            BCRYPT_PAD_PSS,
        )
        .unwrap_or(false),
    })
}

/// Clave ECDSA P-256 solo en memoria: la clave de operación de la arquitectura.
#[derive(Debug)]
pub struct ClaveMemoria {
    k: ClaveBcrypt,
    // Se declara después de `k`: el algoritmo se cierra después de destruir la clave.
    _alg: Algoritmo,
}

impl ClaveMemoria {
    /// Genera una clave nueva en memoria.
    pub fn generar() -> Result<Self, ErrorClaves> {
        let alg = Algoritmo::abrir(BCRYPT_ECDSA_P256_ALGORITHM, "abrir ECDSA P-256")?;
        let mut k: BCRYPT_KEY_HANDLE = ptr::null_mut();
        // SEGURIDAD: `k` es local; 256 bits es el tamaño de P-256.
        nt("generar la clave", unsafe {
            BCryptGenerateKeyPair(alg.0, &mut k, 256, 0)
        })?;
        let k = ClaveBcrypt(k);
        // SEGURIDAD: manejador recién generado.
        nt("finalizar la clave", unsafe {
            BCryptFinalizeKeyPair(k.0, 0)
        })?;
        Ok(ClaveMemoria { k, _alg: alg })
    }

    /// Firma un resumen SHA-256.
    pub fn firmar(&self, resumen: &[u8; 32]) -> Result<FirmaP256, ErrorClaves> {
        let mut firma = [0u8; 64];
        let mut n: u32 = 0;
        // SEGURIDAD: entrada de 32 bytes y salida de 64, los tamaños que se declaran.
        nt("firmar", unsafe {
            BCryptSignHash(
                self.k.0,
                ptr::null(),
                resumen.as_ptr(),
                32,
                firma.as_mut_ptr(),
                64,
                &mut n,
                0,
            )
        })?;
        if n != 64 {
            return Err(ErrorClaves::Inesperado(format!("firma de {n} bytes")));
        }
        Ok(firma)
    }

    /// Clave pública en formato `BCRYPT_ECCPUBLIC_BLOB`.
    pub fn publica(&self) -> Result<Vec<u8>, ErrorClaves> {
        let mut n: u32 = 0;
        // SEGURIDAD: primera llamada sin búfer, solo para saber el tamaño.
        nt("exportar la clave pública", unsafe {
            BCryptExportKey(
                self.k.0,
                ptr::null_mut(),
                BCRYPT_ECCPUBLIC_BLOB,
                ptr::null_mut(),
                0,
                &mut n,
                0,
            )
        })?;
        let mut buf = vec![0u8; n as usize];
        // SEGURIDAD: `buf` mide exactamente lo que se declara.
        nt("exportar la clave pública", unsafe {
            BCryptExportKey(
                self.k.0,
                ptr::null_mut(),
                BCRYPT_ECCPUBLIC_BLOB,
                buf.as_mut_ptr(),
                n,
                &mut n,
                0,
            )
        })?;
        buf.truncate(n as usize);
        Ok(buf)
    }
}
