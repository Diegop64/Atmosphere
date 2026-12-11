//! Firma con la clave de identidad del equipo, igual en todas las plataformas (HU-1.02;
//! TT-0.06; ARQ 9.2; PROTOCOLO 1.5 y P-13).
//!
//! La clave de identidad vive en el chip de seguridad (TPM en Windows, Secure Enclave en
//! macOS) o, si no hay, en el almacén del sistema. Cada plataforma la envuelve en
//! `atmosphere-platform`; el resto del programa la usa solo a través de
//! [`FirmanteIdentidad`], que es el **rasgo común**:
//!
//! - **Recibe el mensaje**, no su resumen. En la fase 0, Windows recibía el SHA-256 y macOS el
//!   mensaje (TT-0.06); ahora cada plataforma calcula el resumen por dentro si su chip lo
//!   necesita, y quien firma no tiene que saberlo.
//! - **Devuelve `r ‖ s` (64 bytes) con `s` bajo** (P-13): si el chip devuelve `s > n/2`, se
//!   sustituye por `n − s` con [`normalizar_s_bajo`]. Así cada firma tiene una sola forma.
//! - **Se verifica con [`verificar`]**, que rechaza una firma con `s` alto aunque sea
//!   matemáticamente válida.
//!
//! El ID del equipo es el SHA-256 completo de la clave pública sin comprimir
//! (`04 ‖ X ‖ Y`, 65 bytes): [`id_de_publica`].

use std::fmt;

use ring::digest::{self, SHA256};
use ring::rand::SystemRandom;
use ring::signature::{
    EcdsaKeyPair, KeyPair as _, UnparsedPublicKey, ECDSA_P256_SHA256_FIXED,
    ECDSA_P256_SHA256_FIXED_SIGNING,
};

/// Tamaño de una clave pública P-256 sin comprimir (`04 ‖ X ‖ Y`).
pub const TAM_PUBLICA: usize = 65;
/// Tamaño de una firma `r ‖ s`.
pub const TAM_FIRMA: usize = 64;

/// Orden `n` de la curva P-256, en big endian.
const ORDEN: [u8; 32] = [
    0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xBC, 0xE6, 0xFA, 0xAD, 0xA7, 0x17, 0x9E, 0x84, 0xF3, 0xB9, 0xCA, 0xC2, 0xFC, 0x63, 0x25, 0x51,
];
/// `⌊n/2⌋`: una firma con `s` mayor que esto tiene `s` alto.
const MITAD_ORDEN: [u8; 32] = [
    0x7F, 0xFF, 0xFF, 0xFF, 0x80, 0x00, 0x00, 0x00, 0x7F, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
    0xDE, 0x73, 0x7D, 0x56, 0xD3, 0x8B, 0xCF, 0x42, 0x79, 0xDC, 0xE5, 0x61, 0x7E, 0x31, 0x92, 0xA8,
];

/// No se pudo firmar con la clave de identidad. El texto explica por qué, para mostrarlo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErrorFirma(pub String);

impl fmt::Display for ErrorFirma {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ErrorFirma {}

/// Quien guarda la clave de identidad del equipo: el TPM, el Secure Enclave, el almacén del
/// sistema o, en las pruebas, la memoria ([`IdentidadEnMemoria`]).
pub trait FirmanteIdentidad: Send + Sync {
    /// Clave pública sin comprimir (`04 ‖ X ‖ Y`).
    fn publica(&self) -> [u8; TAM_PUBLICA];

    /// Firma ECDSA P-256 con SHA-256 **del mensaje**, en formato `r ‖ s` y con `s` bajo.
    fn firmar(&self, mensaje: &[u8]) -> Result<[u8; TAM_FIRMA], ErrorFirma>;
}

/// SHA-256 de unos bytes.
pub fn sha256(datos: &[u8]) -> [u8; 32] {
    let h = digest::digest(&SHA256, datos);
    let mut out = [0u8; 32];
    out.copy_from_slice(h.as_ref());
    out
}

/// ID del equipo: SHA-256 de su clave pública sin comprimir.
pub fn id_de_publica(publica: &[u8; TAM_PUBLICA]) -> [u8; 32] {
    sha256(publica)
}

/// Huella corta para mostrar y comparar a ojo: los 8 primeros bytes del ID en hexadecimal,
/// en mayúsculas y en grupos de cuatro (`ABCD-EF01-2345-6789`). Es la misma que muestra
/// `atmosphere-net`.
pub fn huella_corta(id: &[u8]) -> String {
    let h: String = id.iter().take(8).map(|b| format!("{b:02X}")).collect();
    h.as_bytes()
        .chunks(4)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join("-")
}

/// Bytes en hexadecimal (minúsculas).
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// `true` si `s` (los 32 últimos bytes) no pasa de `n/2`.
pub fn es_s_bajo(firma: &[u8; TAM_FIRMA]) -> bool {
    firma[32..] <= MITAD_ORDEN[..]
}

/// Deja la firma con `s` bajo (P-13): si `s > n/2`, la cambia por `n − s`. La firma sigue
/// siendo válida para el mismo mensaje y la misma clave; solo cambia de forma.
pub fn normalizar_s_bajo(firma: &mut [u8; TAM_FIRMA]) {
    if es_s_bajo(firma) {
        return;
    }
    // n − s, byte a byte desde el menos significativo. Como s < n, no queda acarreo.
    let mut prestamo = 0i16;
    for i in (0..32).rev() {
        let mut d = i16::from(ORDEN[i]) - i16::from(firma[32 + i]) - prestamo;
        if d < 0 {
            d += 256;
            prestamo = 1;
        } else {
            prestamo = 0;
        }
        firma[32 + i] = u8::try_from(d).unwrap_or(0);
    }
}

/// Verifica una firma de identidad: ECDSA P-256 con SHA-256 del mensaje, `r ‖ s` y **`s`
/// bajo** (P-13: una firma con `s` alto se rechaza aunque cuadre).
pub fn verificar(publica: &[u8; TAM_PUBLICA], mensaje: &[u8], firma: &[u8; TAM_FIRMA]) -> bool {
    if !es_s_bajo(firma) {
        return false;
    }
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &publica[..])
        .verify(mensaje, firma)
        .is_ok()
}

/// Clave de identidad en memoria, **solo para las pruebas**: en el producto la identidad
/// vive en el chip o en el almacén del sistema y no se puede leer.
pub struct IdentidadEnMemoria {
    par: EcdsaKeyPair,
    publica: [u8; TAM_PUBLICA],
}

impl fmt::Debug for IdentidadEnMemoria {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IdentidadEnMemoria")
            .field("huella", &huella_corta(&id_de_publica(&self.publica)))
            .finish_non_exhaustive()
    }
}

impl IdentidadEnMemoria {
    /// Una clave nueva al azar.
    pub fn nueva() -> Result<Self, ErrorFirma> {
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng)
            .map_err(|_| ErrorFirma("no se pudo crear la clave".into()))?;
        let par = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref(), &rng)
            .map_err(|e| ErrorFirma(format!("clave no válida: {e}")))?;
        let publica = par
            .public_key()
            .as_ref()
            .try_into()
            .map_err(|_| ErrorFirma("clave pública de tamaño inesperado".into()))?;
        Ok(Self { par, publica })
    }

    /// Firma tal como sale de `ring`, sin normalizar. Solo para probar que la normalización
    /// y la verificación hacen lo que dicen.
    pub fn firmar_sin_normalizar(&self, mensaje: &[u8]) -> Result<[u8; TAM_FIRMA], ErrorFirma> {
        let firma = self
            .par
            .sign(&SystemRandom::new(), mensaje)
            .map_err(|_| ErrorFirma("ring no pudo firmar".into()))?;
        firma
            .as_ref()
            .try_into()
            .map_err(|_| ErrorFirma("firma de tamaño inesperado".into()))
    }
}

impl FirmanteIdentidad for IdentidadEnMemoria {
    fn publica(&self) -> [u8; TAM_PUBLICA] {
        self.publica
    }

    fn firmar(&self, mensaje: &[u8]) -> Result<[u8; TAM_FIRMA], ErrorFirma> {
        let mut f = self.firmar_sin_normalizar(mensaje)?;
        normalizar_s_bajo(&mut f);
        Ok(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn como_entero(b: &[u8]) -> u128 {
        // Solo para comparar los 16 bytes altos en los tests.
        b.iter()
            .take(16)
            .fold(0u128, |a, x| (a << 8) | u128::from(*x))
    }

    #[test]
    fn la_mitad_del_orden_es_n_entre_dos() {
        // n es impar: 2·⌊n/2⌋ + 1 = n. Se comprueba sumando byte a byte.
        let mut doble = [0u8; 32];
        let mut acarreo = 1u16; // el +1
        for i in (0..32).rev() {
            let v = 2 * u16::from(MITAD_ORDEN[i]) + acarreo;
            doble[i] = (v & 0xFF) as u8;
            acarreo = v >> 8;
        }
        assert_eq!(acarreo, 0);
        assert_eq!(doble, ORDEN);
    }

    #[test]
    fn normalizar_deja_s_bajo_y_no_toca_r() {
        let mut f = [0u8; 64];
        f[..32].copy_from_slice(&[7u8; 32]);
        f[32..].copy_from_slice(&ORDEN);
        f[63] -= 1; // s = n − 1, el más alto posible
        normalizar_s_bajo(&mut f);
        assert_eq!(&f[..32], &[7u8; 32]);
        let mut uno = [0u8; 32];
        uno[31] = 1;
        assert_eq!(&f[32..], &uno, "n − (n − 1) = 1");
        assert!(es_s_bajo(&f));
        // Una firma que ya tiene s bajo no cambia.
        let antes = f;
        normalizar_s_bajo(&mut f);
        assert_eq!(f, antes);
    }

    #[test]
    fn el_limite_exacto_es_la_mitad() {
        let mut f = [0u8; 64];
        f[32..].copy_from_slice(&MITAD_ORDEN);
        assert!(es_s_bajo(&f), "s = ⌊n/2⌋ es bajo");
        f[63] += 1;
        assert!(!es_s_bajo(&f), "s = ⌊n/2⌋ + 1 es alto");
        assert!(como_entero(&f[32..]) > 0);
    }

    #[test]
    fn firma_y_verifica_con_s_bajo() {
        let i = IdentidadEnMemoria::nueva().unwrap();
        let p = i.publica();
        assert_eq!(p[0], 0x04);
        for k in 0..64u8 {
            let m = [k; 40];
            let f = i.firmar(&m).unwrap();
            assert!(es_s_bajo(&f));
            assert!(verificar(&p, &m, &f));
        }
    }

    /// Cubre: P-13 (una firma con `s` alto se rechaza aunque cuadre).
    #[test]
    fn seguridad_una_firma_con_s_alto_se_rechaza() {
        let i = IdentidadEnMemoria::nueva().unwrap();
        let m = b"mensaje";
        let mut f = i.firmar(m).unwrap();
        // La forma alta de la misma firma: n − s.
        let mut alta = f;
        let mut prestamo = 0i16;
        for k in (0..32).rev() {
            let mut d = i16::from(ORDEN[k]) - i16::from(f[32 + k]) - prestamo;
            prestamo = i16::from(d < 0);
            if d < 0 {
                d += 256;
            }
            alta[32 + k] = d as u8;
        }
        assert!(!es_s_bajo(&alta));
        // ring la acepta (es válida en ECDSA), pero verificar la rechaza.
        assert!(
            UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &i.publica()[..])
                .verify(m, &alta)
                .is_ok()
        );
        assert!(!verificar(&i.publica(), m, &alta));
        // Y normalizarla devuelve la original.
        normalizar_s_bajo(&mut alta);
        assert_eq!(alta, f);
        f[0] ^= 1;
        assert!(!verificar(&i.publica(), m, &f));
    }

    /// Cubre: un mensaje cambiado o la clave de otro equipo no verifican.
    #[test]
    fn seguridad_mensaje_cambiado_u_otra_clave_no_verifican() {
        let a = IdentidadEnMemoria::nueva().unwrap();
        let b = IdentidadEnMemoria::nueva().unwrap();
        let f = a.firmar(b"hola").unwrap();
        assert!(verificar(&a.publica(), b"hola", &f));
        assert!(!verificar(&a.publica(), b"hola!", &f));
        assert!(!verificar(&b.publica(), b"hola", &f));
    }

    #[test]
    fn el_id_es_el_sha256_de_la_publica_y_la_huella_tiene_cuatro_grupos() {
        let i = IdentidadEnMemoria::nueva().unwrap();
        let id = id_de_publica(&i.publica());
        assert_eq!(id, sha256(&i.publica()));
        let h = huella_corta(&id);
        assert_eq!(h.len(), 19);
        assert_eq!(h.matches('-').count(), 3);
        assert_eq!(
            huella_corta(&[0xAB, 0xCD, 0xEF, 0x01, 0x23, 0x45, 0x67, 0x89, 0xFF]),
            "ABCD-EF01-2345-6789"
        );
        // Vector conocido de SHA-256.
        assert_eq!(
            hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
