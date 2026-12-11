//! Identidad del equipo y certificados de conexión (TT-0.08; ARQ 9.2, D-30, SEC-10, SEC-21).
//!
//! - La **clave de identidad** es ECDSA P-256 (SEC-21). En el producto vive en el TPM o en
//!   el Secure Enclave (set E) y no sale del equipo; aquí se usa a través del rasgo
//!   [`FirmanteIdentidad`], que solo pide la clave pública y firmar. Para las pruebas hay una
//!   versión en memoria, [`IdentidadEnMemoria`].
//! - El **ID del equipo** ([`IdEquipo`]) es el SHA-256 completo de la clave pública en
//!   formato SEC1 sin comprimir (`04 ‖ X ‖ Y`, 65 bytes): el mismo en todas las plataformas.
//! - Cada conexión TLS usa una **clave de conexión** en memoria con un certificado de 24 h
//!   firmado por la identidad (recomendación de SEC-10): el chip firma una vez al día, no en
//!   cada saludo. La cadena que se presenta es `[conexión, identidad]`; el certificado de
//!   identidad solo sirve para transportar su clave pública.

use std::fmt;
use std::time::{Duration, SystemTime};

use rcgen::{
    BasicConstraints, CertificateParams, DistinguishedName, DnType, ExtendedKeyUsagePurpose, IsCa,
    Issuer, KeyPair, PublicKeyData, SignatureAlgorithm, SigningKey,
};
use ring::digest::{self, SHA256};
use ring::rand::SystemRandom;
use ring::signature::{EcdsaKeyPair, KeyPair as _, ECDSA_P256_SHA256_FIXED_SIGNING};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use zeroize::Zeroizing;

use crate::ErrorRed;

/// Tamaño de una clave pública P-256 sin comprimir (`04 ‖ X ‖ Y`).
pub const TAM_PUBLICA: usize = 65;
/// Nombre común del certificado de identidad.
pub const NOMBRE_IDENTIDAD: &str = "atmosphere-identidad";
/// Nombre común del certificado de conexión.
pub const NOMBRE_CONEXION: &str = "atmosphere-conexion";
/// Vida del certificado de conexión (ARQ 9.2: corta duración; SEC-10 propone 24 h).
pub const VIDA_CERTIFICADO: Duration = Duration::from_secs(24 * 3600);
/// Margen hacia atrás de la fecha de inicio, por si los relojes de dos equipos no coinciden.
pub const MARGEN_RELOJ: Duration = Duration::from_secs(10 * 60);

/// ID de un equipo: SHA-256 de su clave pública de identidad.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct IdEquipo(pub [u8; 32]);

impl IdEquipo {
    /// ID de una clave pública sin comprimir.
    pub fn de_publica(publica: &[u8; TAM_PUBLICA]) -> Self {
        let h = digest::digest(&SHA256, publica);
        let mut id = [0u8; 32];
        id.copy_from_slice(h.as_ref());
        IdEquipo(id)
    }

    /// Los 64 caracteres hexadecimales.
    pub fn hex(&self) -> String {
        hex(&self.0)
    }

    /// Huella corta para mostrar y comparar a ojo: `ABCD-EF01-2345-6789`.
    pub fn huella_corta(&self) -> String {
        huella(&self.0)
    }

    /// Lee un ID en hexadecimal (64 caracteres).
    pub fn desde_hex(s: &str) -> Option<Self> {
        let b = de_hex(s.trim())?;
        Some(IdEquipo(b.try_into().ok()?))
    }
}

impl fmt::Debug for IdEquipo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "IdEquipo({})", self.huella_corta())
    }
}

impl fmt::Display for IdEquipo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.hex())
    }
}

/// Bytes en hexadecimal (minúsculas).
pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Hexadecimal a bytes. `None` si no es válido.
pub fn de_hex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.is_ascii() {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

/// Huella corta de unos bytes (los 8 primeros, en mayúsculas y en grupos de 4).
pub fn huella(b: &[u8]) -> String {
    let h = hex(&b[..b.len().min(8)]).to_uppercase();
    h.as_bytes()
        .chunks(4)
        .map(|c| String::from_utf8_lossy(c).into_owned())
        .collect::<Vec<_>>()
        .join("-")
}

/// Quien guarda la clave de identidad: el TPM, el Secure Enclave o, en pruebas, la memoria.
///
/// Cualquier firmante del rasgo común del núcleo
/// ([`atmosphere_core::identidad::FirmanteIdentidad`], set A de la fase 1) lo es también de
/// este, así que las claves de `atmosphere-platform` sirven aquí sin adaptadores.
pub trait FirmanteIdentidad: Send + Sync {
    /// Clave pública sin comprimir (`04 ‖ X ‖ Y`).
    fn publica(&self) -> [u8; TAM_PUBLICA];

    /// Firma ECDSA P-256 con SHA-256 del mensaje, en formato `r ‖ s` (64 bytes), el mismo
    /// que devuelven el TPM (set E) y el Secure Enclave.
    fn firmar(&self, mensaje: &[u8]) -> Result<[u8; 64], ErrorRed>;

    /// ID del equipo.
    fn id(&self) -> IdEquipo {
        IdEquipo::de_publica(&self.publica())
    }
}

impl<T: atmosphere_core::identidad::FirmanteIdentidad> FirmanteIdentidad for T {
    fn publica(&self) -> [u8; TAM_PUBLICA] {
        atmosphere_core::identidad::FirmanteIdentidad::publica(self)
    }

    fn firmar(&self, mensaje: &[u8]) -> Result<[u8; 64], ErrorRed> {
        atmosphere_core::identidad::FirmanteIdentidad::firmar(self, mensaje)
            .map_err(|e| ErrorRed::Firma(e.to_string()))
    }
}

/// Clave de identidad en memoria, para las pruebas y el programa de ejemplo. **En el producto
/// la identidad vive en el chip de seguridad** (set E); esta no está protegida.
pub struct IdentidadEnMemoria {
    par: EcdsaKeyPair,
    pkcs8: Zeroizing<Vec<u8>>,
    publica: [u8; TAM_PUBLICA],
}

impl fmt::Debug for IdentidadEnMemoria {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IdentidadEnMemoria")
            .field("id", &self.id())
            .finish_non_exhaustive()
    }
}

impl IdentidadEnMemoria {
    /// Una clave nueva al azar.
    pub fn nueva() -> Result<Self, ErrorRed> {
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng)
            .map_err(|_| ErrorRed::Firma("no se pudo crear la clave".into()))?;
        Self::desde_pkcs8(pkcs8.as_ref())
    }

    /// Recupera una clave guardada en PKCS #8.
    pub fn desde_pkcs8(pkcs8: &[u8]) -> Result<Self, ErrorRed> {
        let rng = SystemRandom::new();
        let par = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8, &rng)
            .map_err(|e| ErrorRed::Firma(format!("clave guardada no válida: {e}")))?;
        let publica: [u8; TAM_PUBLICA] = par
            .public_key()
            .as_ref()
            .try_into()
            .map_err(|_| ErrorRed::Firma("clave pública de tamaño inesperado".into()))?;
        Ok(Self {
            par,
            pkcs8: Zeroizing::new(pkcs8.to_vec()),
            publica,
        })
    }

    /// La clave privada en PKCS #8, para guardarla (solo pruebas).
    pub fn pkcs8(&self) -> &[u8] {
        &self.pkcs8
    }
}

impl FirmanteIdentidad for IdentidadEnMemoria {
    fn publica(&self) -> [u8; TAM_PUBLICA] {
        self.publica
    }

    fn firmar(&self, mensaje: &[u8]) -> Result<[u8; 64], ErrorRed> {
        let firma = self
            .par
            .sign(&SystemRandom::new(), mensaje)
            .map_err(|_| ErrorRed::Firma("ring no pudo firmar".into()))?;
        let mut fija: [u8; 64] = firma
            .as_ref()
            .try_into()
            .map_err(|_| ErrorRed::Firma("firma de tamaño inesperado".into()))?;
        // P-13: s bajo, como cualquier firma de identidad.
        atmosphere_core::identidad::normalizar_s_bajo(&mut fija);
        Ok(fija)
    }
}

/// Firma `r ‖ s` (64 bytes) en el formato DER que exige X.509 (`SEQUENCE { INTEGER r,
/// INTEGER s }`).
pub fn firma_fija_a_der(fija: &[u8; 64]) -> Vec<u8> {
    fn entero(v: &[u8]) -> Vec<u8> {
        let mut i = 0;
        while i + 1 < v.len() && v[i] == 0 {
            i += 1;
        }
        let mut cuerpo = Vec::with_capacity(v.len() + 1);
        if v[i] & 0x80 != 0 {
            cuerpo.push(0);
        }
        cuerpo.extend_from_slice(&v[i..]);
        let mut out = vec![0x02, cuerpo.len() as u8];
        out.extend(cuerpo);
        out
    }
    let mut cuerpo = entero(&fija[..32]);
    cuerpo.extend(entero(&fija[32..]));
    let mut out = vec![0x30, cuerpo.len() as u8];
    out.extend(cuerpo);
    out
}

/// Adaptador para que `rcgen` firme con la identidad (venga del chip o de la memoria).
struct FirmaConIdentidad<'a> {
    identidad: &'a dyn FirmanteIdentidad,
    publica: [u8; TAM_PUBLICA],
}

impl PublicKeyData for FirmaConIdentidad<'_> {
    fn der_bytes(&self) -> &[u8] {
        &self.publica
    }

    fn algorithm(&self) -> &'static SignatureAlgorithm {
        &rcgen::PKCS_ECDSA_P256_SHA256
    }
}

impl SigningKey for FirmaConIdentidad<'_> {
    fn sign(&self, msg: &[u8]) -> Result<Vec<u8>, rcgen::Error> {
        let fija = self
            .identidad
            .firmar(msg)
            .map_err(|_| rcgen::Error::RemoteKeyError)?;
        Ok(firma_fija_a_der(&fija))
    }
}

/// Lo que presenta un equipo en sus conexiones TLS.
pub struct CertificadosDeConexion {
    /// `[conexión, identidad]`.
    pub cadena: Vec<CertificateDer<'static>>,
    /// Clave privada de conexión (en memoria; se renueva con cada certificado).
    pub clave: PrivateKeyDer<'static>,
    /// Hasta cuándo vale el certificado de conexión.
    pub caduca: SystemTime,
    /// ID del equipo que emitió el certificado.
    pub id: IdEquipo,
}

impl fmt::Debug for CertificadosDeConexion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CertificadosDeConexion")
            .field("id", &self.id)
            .field("caduca", &self.caduca)
            .finish_non_exhaustive()
    }
}

impl Clone for CertificadosDeConexion {
    fn clone(&self) -> Self {
        Self {
            cadena: self.cadena.clone(),
            clave: self.clave.clone_key(),
            caduca: self.caduca,
            id: self.id,
        }
    }
}

fn nombre(cn: &str) -> DistinguishedName {
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, cn);
    dn
}

/// Emite un certificado de conexión nuevo, firmado por la identidad, válido desde
/// `desde - MARGEN_RELOJ` durante `vida`. Con el TPM son dos firmas en el chip (unos 25 ms).
pub fn emitir(
    identidad: &dyn FirmanteIdentidad,
    desde: SystemTime,
    vida: Duration,
) -> Result<CertificadosDeConexion, ErrorRed> {
    let err = |e: rcgen::Error| ErrorRed::Certificado(e.to_string());
    let inicio = time::OffsetDateTime::from(desde - MARGEN_RELOJ);
    let fin = time::OffsetDateTime::from(desde + vida);

    let firmante = FirmaConIdentidad {
        identidad,
        publica: identidad.publica(),
    };
    let mut p_id = CertificateParams::default();
    p_id.distinguished_name = nombre(NOMBRE_IDENTIDAD);
    p_id.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    p_id.not_before = inicio;
    p_id.not_after = fin;
    let cert_id = p_id.self_signed(&firmante).map_err(err)?;
    let emisor = Issuer::new(p_id, firmante);

    let clave_conexion = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).map_err(err)?;
    let mut p = CertificateParams::default();
    p.distinguished_name = nombre(NOMBRE_CONEXION);
    p.is_ca = IsCa::ExplicitNoCa;
    p.extended_key_usages = vec![
        ExtendedKeyUsagePurpose::ServerAuth,
        ExtendedKeyUsagePurpose::ClientAuth,
    ];
    p.use_authority_key_identifier_extension = true;
    p.not_before = inicio;
    p.not_after = fin;
    let cert = p.signed_by(&clave_conexion, &emisor).map_err(err)?;

    Ok(CertificadosDeConexion {
        cadena: vec![cert.der().clone(), cert_id.der().clone()],
        clave: PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(clave_conexion.serialize_der())),
        caduca: desde + vida,
        id: identidad.id(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_id_es_el_sha256_de_la_clave_publica() {
        let i = IdentidadEnMemoria::nueva().unwrap();
        let p = i.publica();
        assert_eq!(p[0], 0x04);
        assert_eq!(i.id(), IdEquipo::de_publica(&p));
        assert_eq!(IdEquipo::desde_hex(&i.id().hex()), Some(i.id()));
        assert_eq!(i.id().huella_corta().len(), 19);
        // Se recupera igual desde PKCS #8.
        let j = IdentidadEnMemoria::desde_pkcs8(i.pkcs8()).unwrap();
        assert_eq!(j.id(), i.id());
        assert!(IdEquipo::desde_hex("zz").is_none());
        assert!(IdentidadEnMemoria::desde_pkcs8(b"basura").is_err());
    }

    #[test]
    fn la_firma_fija_pasa_a_der_correctamente() {
        // r con el bit alto (lleva un 0 delante) y s con ceros a la izquierda (se quitan).
        let mut f = [0u8; 64];
        f[0] = 0x80;
        f[63] = 0x05;
        let der = firma_fija_a_der(&f);
        assert_eq!(&der[..4], &[0x30, 2 + 33 + 2 + 1, 0x02, 33]);
        assert_eq!(der[4], 0x00);
        assert_eq!(&der[der.len() - 3..], &[0x02, 0x01, 0x05]);
        // Todo ceros: dos enteros 0.
        assert_eq!(firma_fija_a_der(&[0; 64]), vec![0x30, 6, 2, 1, 0, 2, 1, 0]);
        // Y ring verifica una firma de la identidad convertida así.
        let i = IdentidadEnMemoria::nueva().unwrap();
        let fija = i.firmar(b"hola").unwrap();
        let p = ring::signature::UnparsedPublicKey::new(
            &ring::signature::ECDSA_P256_SHA256_ASN1,
            i.publica(),
        );
        p.verify(b"hola", &firma_fija_a_der(&fija)).unwrap();
    }

    #[test]
    fn el_certificado_lleva_la_cadena_de_dos_eslabones() {
        let i = IdentidadEnMemoria::nueva().unwrap();
        let c = emitir(&i, SystemTime::now(), VIDA_CERTIFICADO).unwrap();
        assert_eq!(c.cadena.len(), 2);
        assert_eq!(c.id, i.id());
        // Dos emisiones dan claves de conexión distintas.
        let d = emitir(&i, SystemTime::now(), VIDA_CERTIFICADO).unwrap();
        assert_ne!(c.cadena[0], d.cadena[0]);
    }

    /// Set A de la fase 1: un firmante del rasgo común del núcleo (como los del chip) sirve
    /// para emitir los certificados de conexión, con el mismo ID.
    #[test]
    fn un_firmante_del_nucleo_sirve_para_emitir() {
        let chip = atmosphere_core::identidad::IdentidadEnMemoria::nueva().unwrap();
        let publica = atmosphere_core::identidad::FirmanteIdentidad::publica(&chip);
        let c = emitir(&chip, SystemTime::now(), VIDA_CERTIFICADO).unwrap();
        assert_eq!(c.id, IdEquipo::de_publica(&publica));
        assert_eq!(
            c.id.0,
            atmosphere_core::identidad::id_de_publica(&publica),
            "el mismo ID en net y en el núcleo"
        );
        assert_eq!(
            c.id.huella_corta(),
            atmosphere_core::identidad::huella_corta(&c.id.0)
        );
    }

    /// Cubre: P-13. Las firmas de la identidad en memoria salen con `s` bajo y las verifica
    /// la función común.
    #[test]
    fn seguridad_las_firmas_salen_con_s_bajo() {
        let i = IdentidadEnMemoria::nueva().unwrap();
        for k in 0..64u8 {
            let f = i.firmar(&[k; 10]).unwrap();
            assert!(atmosphere_core::identidad::es_s_bajo(&f));
            assert!(atmosphere_core::identidad::verificar(
                &i.publica(),
                &[k; 10],
                &f
            ));
        }
    }
}
