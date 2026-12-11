//! La clave de identidad del equipo detrás del rasgo común del núcleo (HU-1.02; set A de la
//! fase 1; TT-0.06; ARQ 9.2; `D-71`, `D-72`).
//!
//! [`abrir`] y [`abrir_o_crear`] devuelven un [`IdentidadDelEquipo`], que firma con
//! [`atmosphere_core::identidad::FirmanteIdentidad`] igual en todas las plataformas: recibe
//! el mensaje y devuelve `r ‖ s` con `s` bajo (P-13).
//!
//! | Sistema | Dónde vive | Qué hace `firmar` |
//! |---|---|---|
//! | Windows | TPM 2.0 (`Atmosphere-identidad`) o, sin TPM, el almacén del sistema | SHA-256 aquí y el resumen al TPM (NCrypt firma resúmenes) |
//! | macOS | Secure Enclave, con su bloque en `identidad.se` de la carpeta de datos | El mensaje al Secure Enclave (CryptoKit calcula el resumen) |
//! | Otros | No hay: [`ErrorClaves::NoCompatible`] | — |
//!
//! **Mac sin Secure Enclave:** no se admite por ahora (`D-72`): `abrir_o_crear` lo explica
//! con [`ErrorClaves::NoCompatible`] en vez de guardar la clave en el llavero.

use std::fmt;
use std::path::Path;

use atmosphere_core::equipo::AlmacenIdentidad;
use atmosphere_core::identidad::{ErrorFirma, FirmanteIdentidad, TAM_FIRMA, TAM_PUBLICA};

use super::ErrorClaves;

/// Nombre de la clave de identidad en el TPM o en el almacén del sistema de Windows.
pub const NOMBRE_CLAVE: &str = "Atmosphere-identidad";
/// Archivo del bloque del Secure Enclave dentro de la carpeta de datos (macOS).
pub const ARCHIVO_MAC: &str = "identidad.se";

/// La clave de identidad de este equipo, abierta.
pub struct IdentidadDelEquipo {
    firmante: Box<dyn FirmanteIdentidad>,
    almacen: AlmacenIdentidad,
}

impl fmt::Debug for IdentidadDelEquipo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let id = atmosphere_core::identidad::id_de_publica(&self.firmante.publica());
        f.debug_struct("IdentidadDelEquipo")
            .field("huella", &atmosphere_core::identidad::huella_corta(&id))
            .field("almacen", &self.almacen)
            .finish()
    }
}

impl IdentidadDelEquipo {
    /// Dónde vive la clave privada.
    pub fn almacen(&self) -> AlmacenIdentidad {
        self.almacen
    }

    /// El firmante, para pasarlo a quien lo necesite (`net`, el núcleo).
    pub fn firmante(&self) -> &dyn FirmanteIdentidad {
        self.firmante.as_ref()
    }
}

impl FirmanteIdentidad for IdentidadDelEquipo {
    fn publica(&self) -> [u8; TAM_PUBLICA] {
        self.firmante.publica()
    }

    fn firmar(&self, mensaje: &[u8]) -> Result<[u8; TAM_FIRMA], ErrorFirma> {
        self.firmante.firmar(mensaje)
    }
}

/// Abre la clave de identidad si ya existe. `Ok(None)` si no está.
///
/// `registrada` es dónde dice `device.sqlite` que vive la clave. Con `Some`, se busca **solo
/// ahí**: si la identidad se registró en el chip y el chip falla o ya no la tiene, no se
/// acepta en silencio una clave del almacén del sistema con el mismo nombre (HU-1.54). Con
/// `None` (aún no hay identidad registrada), primero el chip y después el almacén.
pub fn abrir(
    carpeta_datos: &Path,
    registrada: Option<AlmacenIdentidad>,
) -> Result<Option<IdentidadDelEquipo>, ErrorClaves> {
    sistema::abrir(carpeta_datos, NOMBRE_CLAVE, registrada)
}

/// Abre la clave de identidad o, si no existe, la crea: en el chip si lo hay y, si no, en el
/// almacén del sistema (solo Windows). **Solo para cuando aún no hay identidad registrada.**
/// Nunca sustituye una clave que ya existe: si otro la crea a la vez, se abre la suya.
pub fn abrir_o_crear(carpeta_datos: &Path) -> Result<IdentidadDelEquipo, ErrorClaves> {
    abrir_o_crear_con_nombre(carpeta_datos, NOMBRE_CLAVE)
}

/// Como [`abrir`], con otro nombre de clave en Windows. **Solo para las pruebas.**
#[doc(hidden)]
pub fn abrir_con_nombre(
    carpeta_datos: &Path,
    nombre: &str,
    registrada: Option<AlmacenIdentidad>,
) -> Result<Option<IdentidadDelEquipo>, ErrorClaves> {
    sistema::abrir(carpeta_datos, nombre, registrada)
}

/// Como [`abrir_o_crear`], con otro nombre de clave en Windows. **Solo para las pruebas**,
/// que no deben tocar la identidad de verdad del equipo (en macOS basta con otra carpeta).
#[doc(hidden)]
pub fn abrir_o_crear_con_nombre(
    carpeta_datos: &Path,
    nombre: &str,
) -> Result<IdentidadDelEquipo, ErrorClaves> {
    if let Some(i) = sistema::abrir(carpeta_datos, nombre, None)? {
        return Ok(i);
    }
    match sistema::crear(carpeta_datos, nombre) {
        // Otro la creó entre abrir y crear: se usa esa, no se pisa.
        Err(ErrorClaves::YaExiste(_)) => sistema::abrir(carpeta_datos, nombre, None)?
            .ok_or_else(|| ErrorClaves::NoExiste(nombre.to_string())),
        #[cfg(target_os = "macos")]
        Err(ErrorClaves::Mac(crate::claves::macos::ErrorMac::YaExiste(_))) => {
            sistema::abrir(carpeta_datos, nombre, None)?
                .ok_or_else(|| ErrorClaves::NoExiste(nombre.to_string()))
        }
        otro => otro,
    }
}

#[cfg(any(windows, target_os = "macos"))]
fn error_firma(e: &ErrorClaves) -> ErrorFirma {
    ErrorFirma(e.to_string())
}

// ─────────────────────────────────────────────────────────────────────────────── Windows

#[cfg(windows)]
mod sistema {
    use std::path::Path;
    use std::sync::Mutex;

    use atmosphere_core::equipo::AlmacenIdentidad;
    use atmosphere_core::identidad::{
        normalizar_s_bajo, sha256, ErrorFirma, FirmanteIdentidad, TAM_FIRMA, TAM_PUBLICA,
    };

    use super::{error_firma, IdentidadDelEquipo};
    use crate::claves::windows::{info_tpm, ClaveGuardada};
    use crate::claves::{Almacen, ErrorClaves};

    /// La clave guardada con nombre, con su clave pública ya convertida a `04 ‖ X ‖ Y`.
    struct IdentidadWindows {
        // NCrypt admite usar la clave desde varios hilos, pero el TPM atiende de uno en uno:
        // el cerrojo evita colas dentro del controlador.
        clave: Mutex<ClaveGuardada>,
        publica: [u8; TAM_PUBLICA],
    }

    impl FirmanteIdentidad for IdentidadWindows {
        fn publica(&self) -> [u8; TAM_PUBLICA] {
            self.publica
        }

        fn firmar(&self, mensaje: &[u8]) -> Result<[u8; TAM_FIRMA], ErrorFirma> {
            // NCrypt firma resúmenes: el rasgo común recibe el mensaje y el resumen se
            // calcula aquí (TT-0.06, «Qué cambia en el diseño (macOS)»).
            let resumen = sha256(mensaje);
            let clave = self
                .clave
                .lock()
                .map_err(|_| ErrorFirma("la clave de identidad quedó bloqueada".into()))?;
            let mut f = clave.firmar(&resumen).map_err(|e| error_firma(&e))?;
            normalizar_s_bajo(&mut f);
            Ok(f)
        }
    }

    fn envolver(clave: ClaveGuardada) -> Result<IdentidadDelEquipo, ErrorClaves> {
        let almacen = match clave.almacen() {
            Almacen::Tpm => AlmacenIdentidad::Hardware,
            Almacen::Sistema => AlmacenIdentidad::Sistema,
        };
        let publica = super::publica_de_blob_bcrypt(&clave.publica()?)?;
        Ok(IdentidadDelEquipo {
            firmante: Box::new(IdentidadWindows {
                clave: Mutex::new(clave),
                publica,
            }),
            almacen,
        })
    }

    pub(super) fn abrir(
        _carpeta: &Path,
        nombre: &str,
        registrada: Option<AlmacenIdentidad>,
    ) -> Result<Option<IdentidadDelEquipo>, ErrorClaves> {
        // Registrada: solo donde se registró (HU-1.54).
        if let Some(r) = registrada {
            let almacen = match r {
                AlmacenIdentidad::Hardware => Almacen::Tpm,
                AlmacenIdentidad::Sistema => Almacen::Sistema,
            };
            return match ClaveGuardada::abrir(almacen, nombre) {
                Ok(c) => envolver(c).map(Some),
                Err(ErrorClaves::NoExiste(_)) => Ok(None),
                Err(e) => Err(e),
            };
        }
        // Sin registrar: primero el TPM. Sin TPM, abrir su proveedor falla: entonces se mira
        // el almacén del sistema. Con TPM, cualquier otro error se devuelve tal cual.
        match ClaveGuardada::abrir(Almacen::Tpm, nombre) {
            Ok(c) => return envolver(c).map(Some),
            Err(ErrorClaves::NoExiste(_)) => {}
            Err(e) if info_tpm().es_tpm2() => return Err(e),
            Err(_) => {}
        }
        match ClaveGuardada::abrir(Almacen::Sistema, nombre) {
            Ok(c) => envolver(c).map(Some),
            Err(ErrorClaves::NoExiste(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub(super) fn crear(_carpeta: &Path, nombre: &str) -> Result<IdentidadDelEquipo, ErrorClaves> {
        let almacen = if info_tpm().es_tpm2() {
            Almacen::Tpm
        } else {
            Almacen::Sistema
        };
        envolver(ClaveGuardada::crear(almacen, nombre)?)
    }
}

// ─────────────────────────────────────────────────────────────────────────────── macOS

#[cfg(target_os = "macos")]
mod sistema {
    use std::path::Path;

    use atmosphere_core::equipo::AlmacenIdentidad;
    use atmosphere_core::identidad::{
        normalizar_s_bajo, ErrorFirma, FirmanteIdentidad, TAM_FIRMA, TAM_PUBLICA,
    };

    use super::{error_firma, IdentidadDelEquipo, ARCHIVO_MAC};
    use crate::claves::macos::{self, ClaveEnclave, Uso};
    use crate::claves::ErrorClaves;

    struct IdentidadMac(ClaveEnclave);

    impl FirmanteIdentidad for IdentidadMac {
        fn publica(&self) -> [u8; TAM_PUBLICA] {
            self.0.publica()
        }

        fn firmar(&self, mensaje: &[u8]) -> Result<[u8; TAM_FIRMA], ErrorFirma> {
            // CryptoKit recibe el mensaje y calcula el SHA-256 por dentro.
            let mut f = self.0.firmar(mensaje).map_err(|e| error_firma(&e))?;
            normalizar_s_bajo(&mut f);
            Ok(f)
        }
    }

    fn envolver(c: ClaveEnclave) -> IdentidadDelEquipo {
        IdentidadDelEquipo {
            firmante: Box::new(IdentidadMac(c)),
            almacen: AlmacenIdentidad::Hardware,
        }
    }

    pub(super) fn abrir(
        carpeta: &Path,
        _nombre: &str,
        registrada: Option<AlmacenIdentidad>,
    ) -> Result<Option<IdentidadDelEquipo>, ErrorClaves> {
        // En el Mac la identidad solo vive en el Secure Enclave (D-72).
        if registrada == Some(AlmacenIdentidad::Sistema) {
            return Ok(None);
        }
        match ClaveEnclave::abrir(&carpeta.join(ARCHIVO_MAC)) {
            Ok(c) => Ok(Some(envolver(c))),
            Err(ErrorClaves::NoExiste(_)) => Ok(None),
            Err(e) => Err(e),
        }
    }

    pub(super) fn crear(carpeta: &Path, _nombre: &str) -> Result<IdentidadDelEquipo, ErrorClaves> {
        if !macos::disponible() {
            return Err(ErrorClaves::NoCompatible(
                "este Mac no tiene Secure Enclave. Atmosphere necesita un Mac con chip de \
                 Apple o con chip de seguridad T2"
                    .into(),
            ));
        }
        Ok(envolver(ClaveEnclave::crear(
            &carpeta.join(ARCHIVO_MAC),
            Uso::Identidad,
        )?))
    }
}

// ─────────────────────────────────────────────────────────────────────────────── Otros

#[cfg(not(any(windows, target_os = "macos")))]
mod sistema {
    use std::path::Path;

    use super::IdentidadDelEquipo;
    use crate::claves::ErrorClaves;

    pub(super) fn abrir(
        _carpeta: &Path,
        _nombre: &str,
        _registrada: Option<atmosphere_core::equipo::AlmacenIdentidad>,
    ) -> Result<Option<IdentidadDelEquipo>, ErrorClaves> {
        Ok(None)
    }

    pub(super) fn crear(_carpeta: &Path, _nombre: &str) -> Result<IdentidadDelEquipo, ErrorClaves> {
        Err(ErrorClaves::NoCompatible(
            "Atmosphere solo guarda la identidad en Windows y en macOS".into(),
        ))
    }
}

/// `BCRYPT_ECCPUBLIC_BLOB` a `04 ‖ X ‖ Y`. Es portable para poder probarlo en todos los
/// sistemas: 4 bytes de tipo (`ECS1`, `0x31534345`, o `ECS5` para ECDSA genérico), 4 de
/// tamaño de coordenada (32 en P-256), X e Y.
pub fn publica_de_blob_bcrypt(blob: &[u8]) -> Result<[u8; TAM_PUBLICA], ErrorClaves> {
    let malo = |m: &str| ErrorClaves::Inesperado(format!("clave pública de Windows: {m}"));
    if blob.len() != 8 + 64 {
        return Err(malo(&format!("{} bytes en vez de 72", blob.len())));
    }
    let tam = u32::from_le_bytes([blob[4], blob[5], blob[6], blob[7]]);
    if tam != 32 {
        return Err(malo(&format!("coordenadas de {tam} bytes en vez de 32")));
    }
    let mut out = [0u8; TAM_PUBLICA];
    out[0] = 0x04;
    out[1..].copy_from_slice(&blob[8..]);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_blob_de_windows_pasa_a_sec1() {
        let mut blob = vec![0x45, 0x43, 0x53, 0x31, 32, 0, 0, 0];
        blob.extend((0..64).map(|i| i as u8));
        let p = publica_de_blob_bcrypt(&blob).unwrap();
        assert_eq!(p[0], 0x04);
        assert_eq!(&p[1..], &blob[8..]);
        assert!(publica_de_blob_bcrypt(&blob[..71]).is_err());
        blob[4] = 48;
        assert!(publica_de_blob_bcrypt(&blob).is_err());
    }

    #[cfg(not(any(windows, target_os = "macos")))]
    #[test]
    fn sin_chip_conocido_no_se_crea_nada() {
        let dir = std::env::temp_dir();
        assert!(abrir(&dir, None).unwrap().is_none());
        assert!(matches!(
            abrir_o_crear(&dir),
            Err(ErrorClaves::NoCompatible(_))
        ));
    }
}
