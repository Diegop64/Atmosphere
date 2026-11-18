//! Clave de administración con Windows Hello (`Windows.Security.Credentials.KeyCredentialManager`).
//!
//! Windows Hello es la única forma que ofrece Windows de atar una clave a la **presencia** del
//! usuario (PIN, huella o cara): cada firma abre el diálogo del sistema y, si se cancela, no
//! hay firma. La clave vive en el TPM si lo hay.
//!
//! Limitación que este set ha venido a comprobar: **Windows Hello solo crea claves RSA de
//! 2048 bits**, no ECDSA P-256 (SEC-21). La firma se verifica fuera con
//! [`super::windows::verificar_rsa`], que prueba los dos rellenos posibles.
//!
//! Desde un programa de consola, el diálogo puede aparecer **detrás** de las demás ventanas
//! (fallo de Windows que documenta Chromium): si no se ve, buscarlo en la barra de tareas.
//!
//! Sin `unsafe`: todo pasa por el crate `windows`, que ya estaba en el proyecto a través de
//! Tauri.

use windows::core::{Array, HSTRING};
use windows::Security::Credentials::{
    KeyCredential, KeyCredentialCreationOption, KeyCredentialManager, KeyCredentialStatus,
};
use windows::Security::Cryptography::Core::CryptographicPublicKeyBlobType;
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Storage::Streams::IBuffer;

use super::ErrorClaves;

fn error(que: &'static str) -> impl Fn(windows::core::Error) -> ErrorClaves {
    move |e| ErrorClaves::Windows {
        que,
        codigo: e.code().0,
    }
}

/// Texto de un estado de Windows Hello.
pub fn describir_estado(s: KeyCredentialStatus) -> &'static str {
    match s {
        KeyCredentialStatus::Success => "correcto",
        KeyCredentialStatus::UnknownError => "error desconocido",
        KeyCredentialStatus::NotFound => "no existe la clave o Windows Hello no está configurado",
        KeyCredentialStatus::UserCanceled => "cancelado por el usuario",
        KeyCredentialStatus::UserPrefersPassword => "el usuario eligió usar la contraseña",
        KeyCredentialStatus::CredentialAlreadyExists => "la clave ya existe",
        KeyCredentialStatus::SecurityDeviceLocked => "el dispositivo de seguridad está bloqueado",
        _ => "estado desconocido",
    }
}

fn comprobar(s: KeyCredentialStatus) -> Result<(), ErrorClaves> {
    if s == KeyCredentialStatus::Success {
        Ok(())
    } else {
        Err(ErrorClaves::Hello(format!(
            "{} (estado {})",
            describir_estado(s),
            s.0
        )))
    }
}

/// `true` si `e` es la cancelación del usuario.
pub fn es_cancelacion(e: &ErrorClaves) -> bool {
    matches!(e, ErrorClaves::Hello(m) if m.starts_with("cancelado"))
}

fn a_bytes(buf: &IBuffer) -> Result<Vec<u8>, ErrorClaves> {
    let mut a = Array::<u8>::new();
    CryptographicBuffer::CopyToByteArray(buf, &mut a).map_err(error("leer el búfer"))?;
    Ok(a.as_slice().to_vec())
}

/// ¿Puede este usuario crear claves de Windows Hello? Es `false` si Hello no está configurado.
pub fn admitido() -> Result<bool, ErrorClaves> {
    KeyCredentialManager::IsSupportedAsync()
        .and_then(|op| op.join())
        .map_err(error("preguntar si Windows Hello está disponible"))
}

/// Clave de Windows Hello.
#[derive(Debug)]
pub struct ClaveHello {
    clave: KeyCredential,
}

impl ClaveHello {
    /// Crea (o sustituye) la clave `nombre`. **Pide Windows Hello.**
    pub fn crear(nombre: &str) -> Result<Self, ErrorClaves> {
        let r = KeyCredentialManager::RequestCreateAsync(
            &HSTRING::from(nombre),
            KeyCredentialCreationOption::ReplaceExisting,
        )
        .and_then(|op| op.join())
        .map_err(error("crear la clave de Windows Hello"))?;
        comprobar(r.Status().map_err(error("leer el estado"))?)?;
        Ok(ClaveHello {
            clave: r.Credential().map_err(error("leer la clave"))?,
        })
    }

    /// Abre la clave `nombre` (sin pedir Windows Hello; lo pide al firmar).
    pub fn abrir(nombre: &str) -> Result<Self, ErrorClaves> {
        let r = KeyCredentialManager::OpenAsync(&HSTRING::from(nombre))
            .and_then(|op| op.join())
            .map_err(error("abrir la clave de Windows Hello"))?;
        let s = r.Status().map_err(error("leer el estado"))?;
        if s == KeyCredentialStatus::NotFound {
            return Err(ErrorClaves::NoExiste(nombre.to_string()));
        }
        comprobar(s)?;
        Ok(ClaveHello {
            clave: r.Credential().map_err(error("leer la clave"))?,
        })
    }

    /// Borra la clave `nombre`.
    pub fn borrar(nombre: &str) -> Result<(), ErrorClaves> {
        KeyCredentialManager::DeleteAsync(&HSTRING::from(nombre))
            .and_then(|op| op.join())
            .map_err(error("borrar la clave de Windows Hello"))
    }

    /// Clave pública en formato `BCRYPT_RSAPUBLIC_BLOB`.
    pub fn publica(&self) -> Result<Vec<u8>, ErrorClaves> {
        let b = self
            .clave
            .RetrievePublicKeyWithBlobType(CryptographicPublicKeyBlobType::BCryptPublicKey)
            .map_err(error("leer la clave pública"))?;
        a_bytes(&b)
    }

    /// Firma `datos` (Windows calcula el SHA-256). **Pide Windows Hello.** Si el usuario
    /// cancela, devuelve un error y no hay firma.
    pub fn firmar(&self, datos: &[u8]) -> Result<Vec<u8>, ErrorClaves> {
        let entrada =
            CryptographicBuffer::CreateFromByteArray(datos).map_err(error("preparar los datos"))?;
        let r = self
            .clave
            .RequestSignAsync(&entrada)
            .and_then(|op| op.join())
            .map_err(error("firmar con Windows Hello"))?;
        comprobar(r.Status().map_err(error("leer el estado"))?)?;
        a_bytes(&r.Result().map_err(error("leer la firma"))?)
    }
}
