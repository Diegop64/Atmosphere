//! TLS 1.3 mutuo con identidad fijada (TT-0.08; ARQ 9.3, D-42, SEC-10, SEC-21).
//!
//! Lo que exige SEC-10 y cómo se cumple aquí:
//!
//! | Exigencia | Dónde |
//! |---|---|
//! | (a) La identidad del otro está fijada (salvo al emparejar) | [`Politica`], comprobada en [`Verificador`] |
//! | (b) La **firma del saludo** se comprueba con la clave del certificado | `verify_tls13_signature`, con las funciones de rustls |
//! | (c) Solo TLS 1.3 | [`proveedor`] y `with_protocol_versions(&[&TLS13])` |
//! | (d) Un único algoritmo por versión de protocolo | Un cifrado (AES-128-GCM), un grupo (X25519), una firma (ECDSA P-256 SHA-256) |
//! | Sin reanudación, tiques ni datos tempranos | [`configuracion`] |
//! | Nada identificativo en SNI ni ALPN | El cliente no envía SNI; no hay ALPN |
//! | Saludo con tiempo máximo | [`conectar`] y [`aceptar`] |
//!
//! La cadena que llega es `[conexión, identidad]`. Con `webpki` se comprueba que el
//! certificado de conexión está firmado por la clave de identidad, que está en fecha y que
//! sirve para ese uso; y que la clave de identidad es P-256. El ID del otro equipo sale de
//! esa clave, no de nada que el otro diga.

use std::collections::HashSet;
use std::net::SocketAddr;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::{ResolvesClientCert, Resumption};
use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::server::{ClientHello, NoServerSessionStorage, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use rustls::{
    CertificateError, ClientConfig, DigitallySignedStruct, DistinguishedName, HandshakeKind,
    ServerConfig, SignatureScheme,
};
use tokio::net::TcpStream;
use tokio_rustls::{TlsAcceptor, TlsConnector, TlsStream};

use crate::identidad::{CertificadosDeConexion, IdEquipo, TAM_PUBLICA};
use crate::ErrorRed;

/// Tiempo máximo del saludo TLS (SEC-10 propone 5 s).
pub const LIMITE_SALUDO: Duration = Duration::from_secs(5);
/// Etiqueta del valor exportado de la conexión que ata el emparejamiento al canal.
pub const ETIQUETA_EXPORTADOR: &[u8] = b"EXPORTER-atmosphere-pair-v1";

/// El único algoritmo de firma admitido (SEC-21).
static ALGORITMOS: WebPkiSupportedAlgorithms = WebPkiSupportedAlgorithms {
    all: &[webpki::ring::ECDSA_P256_SHA256],
    mapping: &[(
        SignatureScheme::ECDSA_NISTP256_SHA256,
        &[webpki::ring::ECDSA_P256_SHA256],
    )],
};

/// Proveedor criptográfico con un único conjunto de algoritmos: TLS 1.3 con
/// AES-128-GCM-SHA256, intercambio X25519 y firmas ECDSA P-256 SHA-256.
pub fn proveedor() -> Arc<CryptoProvider> {
    let mut p = rustls::crypto::ring::default_provider();
    p.cipher_suites = vec![rustls::crypto::ring::cipher_suite::TLS13_AES_128_GCM_SHA256];
    p.kx_groups = vec![rustls::crypto::ring::kx_group::X25519];
    p.signature_verification_algorithms = ALGORITMOS;
    Arc::new(p)
}

/// Lista de pares aceptados. Se comparte entre conexiones: quitar a uno lo deja fuera de la
/// siguiente conexión (las abiertas las corta la aplicación, ARQ 9.2 "Revocar").
#[derive(Debug, Clone, Default)]
pub struct Pares(Arc<RwLock<HashSet<IdEquipo>>>);

impl Pares {
    /// Lista con estos pares.
    pub fn con(ids: impl IntoIterator<Item = IdEquipo>) -> Self {
        Pares(Arc::new(RwLock::new(ids.into_iter().collect())))
    }

    /// Añade un par.
    pub fn anadir(&self, id: IdEquipo) {
        if let Ok(mut g) = self.0.write() {
            g.insert(id);
        }
    }

    /// Quita un par (revocar).
    pub fn quitar(&self, id: &IdEquipo) {
        if let Ok(mut g) = self.0.write() {
            g.remove(id);
        }
    }

    /// ¿Está aceptado?
    pub fn contiene(&self, id: &IdEquipo) -> bool {
        self.0.read().map(|g| g.contains(id)).unwrap_or(false)
    }
}

/// A quién se acepta.
#[derive(Debug, Clone)]
pub enum Politica {
    /// Solo a los pares de la lista (todas las conexiones salvo el emparejamiento).
    Fijada(Pares),
    /// A cualquiera que demuestre tener la clave de su certificado: canal cifrado, pero sin
    /// autenticar todavía (ARQ 9.2, paso 2). **Solo para emparejar**: la conexión no se usa
    /// para nada más que CPace.
    Emparejamiento,
}

/// Verificador propio, igual en los dos sentidos (cliente y servidor).
#[derive(Debug)]
pub struct Verificador {
    politica: Politica,
}

/// Clave pública P-256 del certificado de identidad (segundo de la cadena).
pub fn publica_de_identidad(cert: &CertificateDer<'_>) -> Result<[u8; TAM_PUBLICA], rustls::Error> {
    // SubjectPublicKeyInfo sin la SEQUENCE exterior: algoritmo id-ecPublicKey con la curva
    // prime256v1, y la clave sin comprimir en un BIT STRING. Cualquier otra cosa se rechaza.
    const PREFIJO: [u8; 23] = [
        0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86,
        0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42,
    ];
    let ancla = webpki::anchor_from_trusted_cert(cert)
        .map_err(|_| rustls::Error::InvalidCertificate(CertificateError::BadEncoding))?;
    let spki = ancla.subject_public_key_info.as_ref();
    if spki.len() != PREFIJO.len() + 1 + TAM_PUBLICA
        || spki[..PREFIJO.len()] != PREFIJO
        || spki[PREFIJO.len()] != 0x00
        || spki[PREFIJO.len() + 1] != 0x04
    {
        return Err(rustls::Error::InvalidCertificate(
            CertificateError::BadEncoding,
        ));
    }
    let mut p = [0u8; TAM_PUBLICA];
    p.copy_from_slice(&spki[PREFIJO.len() + 1..]);
    Ok(p)
}

/// ID del otro equipo a partir de la cadena que presentó (ya verificada por el saludo).
pub fn id_de_cadena(cadena: Option<&[CertificateDer<'_>]>) -> Result<IdEquipo, ErrorRed> {
    match cadena {
        Some([_, identidad]) => Ok(IdEquipo::de_publica(&publica_de_identidad(identidad)?)),
        _ => Err(ErrorRed::Protocolo(
            "el otro equipo no presentó su cadena".into(),
        )),
    }
}

fn error_webpki(e: webpki::Error) -> rustls::Error {
    let c = match e {
        webpki::Error::CertExpired { .. } => CertificateError::Expired,
        webpki::Error::CertNotValidYet { .. } => CertificateError::NotValidYet,
        webpki::Error::UnknownIssuer => CertificateError::UnknownIssuer,
        webpki::Error::InvalidSignatureForPublicKey => CertificateError::BadSignature,
        webpki::Error::BadDer | webpki::Error::BadDerTime => CertificateError::BadEncoding,
        _ => CertificateError::InvalidPurpose,
    };
    rustls::Error::InvalidCertificate(c)
}

impl Verificador {
    /// Verificador con esta política.
    pub fn nuevo(politica: Politica) -> Self {
        Verificador { politica }
    }

    /// Comprueba la cadena `[conexión, identidad]` y devuelve el ID del otro equipo.
    fn comprobar(
        &self,
        conexion: &CertificateDer<'_>,
        intermedios: &[CertificateDer<'_>],
        ahora: UnixTime,
        uso: webpki::KeyUsage,
    ) -> Result<IdEquipo, rustls::Error> {
        let [identidad] = intermedios else {
            return Err(rustls::Error::InvalidCertificate(
                CertificateError::BadEncoding,
            ));
        };
        let id = IdEquipo::de_publica(&publica_de_identidad(identidad)?);
        if let Politica::Fijada(pares) = &self.politica {
            if !pares.contiene(&id) {
                return Err(rustls::Error::InvalidCertificate(
                    CertificateError::ApplicationVerificationFailure,
                ));
            }
        }
        let ancla = webpki::anchor_from_trusted_cert(identidad)
            .map_err(|_| rustls::Error::InvalidCertificate(CertificateError::BadEncoding))?;
        let ee = webpki::EndEntityCert::try_from(conexion)
            .map_err(|_| rustls::Error::InvalidCertificate(CertificateError::BadEncoding))?;
        ee.verify_for_usage(ALGORITMOS.all, &[ancla], &[], ahora, uso, None, None)
            .map_err(error_webpki)?;
        Ok(id)
    }

    fn firma13(
        &self,
        mensaje: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        // La firma del saludo, con la clave del certificado de conexión: prueba de que el
        // otro tiene la clave privada y no solo una copia del certificado (SEC-10 b).
        rustls::crypto::verify_tls13_signature(mensaje, cert, dss, &ALGORITMOS)
    }
}

fn sin_tls12() -> rustls::Error {
    rustls::Error::General("TLS 1.2 no se admite".into())
}

impl ServerCertVerifier for Verificador {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        self.comprobar(
            end_entity,
            intermediates,
            now,
            webpki::KeyUsage::server_auth(),
        )?;
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(sin_tls12())
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.firma13(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ECDSA_NISTP256_SHA256]
    }
}

impl ClientCertVerifier for Verificador {
    fn offer_client_auth(&self) -> bool {
        true
    }

    fn client_auth_mandatory(&self) -> bool {
        true
    }

    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        now: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        self.comprobar(
            end_entity,
            intermediates,
            now,
            webpki::KeyUsage::client_auth(),
        )?;
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(sin_tls12())
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.firma13(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ECDSA_NISTP256_SHA256]
    }
}

/// Presenta siempre la misma cadena y clave, como cliente y como servidor.
#[derive(Debug)]
struct Presentar(Arc<CertifiedKey>);

impl ResolvesServerCert for Presentar {
    fn resolve(&self, _client_hello: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(self.0.clone())
    }
}

impl ResolvesClientCert for Presentar {
    fn resolve(
        &self,
        _root_hint_subjects: &[&[u8]],
        _sigschemes: &[SignatureScheme],
    ) -> Option<Arc<CertifiedKey>> {
        Some(self.0.clone())
    }

    fn has_certs(&self) -> bool {
        true
    }
}

/// Configuración TLS de un equipo, para conectar y para aceptar.
#[derive(Debug, Clone)]
pub struct ConfigTls {
    /// Para aceptar conexiones.
    pub servidor: Arc<ServerConfig>,
    /// Para conectar.
    pub cliente: Arc<ClientConfig>,
}

/// Configuración con los certificados del equipo y la política dada.
pub fn configuracion(
    certs: &CertificadosDeConexion,
    politica: Politica,
) -> Result<ConfigTls, ErrorRed> {
    let prov = proveedor();
    let clave = prov
        .key_provider
        .load_private_key(certs.clave.clone_key())?;
    let ck = CertifiedKey::new(certs.cadena.clone(), clave);
    ck.keys_match()?;
    configuracion_con(Arc::new(ck), politica)
}

/// Como [`configuracion`], con una clave ya cargada y **sin comprobar que la clave
/// corresponde a la cadena**. Solo para los tests que presentan el certificado de otro
/// equipo sin tener su clave.
#[doc(hidden)]
pub fn configuracion_con(ck: Arc<CertifiedKey>, politica: Politica) -> Result<ConfigTls, ErrorRed> {
    let prov = proveedor();
    let verificador = Arc::new(Verificador::nuevo(politica));
    let presentar = Arc::new(Presentar(ck));

    let mut servidor = ServerConfig::builder_with_provider(prov.clone())
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .with_client_cert_verifier(verificador.clone())
        .with_cert_resolver(presentar.clone());
    servidor.session_storage = Arc::new(NoServerSessionStorage {});
    servidor.send_tls13_tickets = 0;
    servidor.max_early_data_size = 0;

    let mut cliente = ClientConfig::builder_with_provider(prov)
        .with_protocol_versions(&[&rustls::version::TLS13])?
        .dangerous()
        .with_custom_certificate_verifier(verificador)
        .with_client_cert_resolver(presentar);
    cliente.resumption = Resumption::disabled();
    cliente.enable_sni = false;
    cliente.enable_early_data = false;

    Ok(ConfigTls {
        servidor: Arc::new(servidor),
        cliente: Arc::new(cliente),
    })
}

/// Una conexión TLS ya autenticada.
#[derive(Debug)]
pub struct ConexionTls {
    /// El flujo cifrado.
    pub flujo: TlsStream<TcpStream>,
    /// ID del otro equipo, sacado de la clave con la que firmó su certificado.
    pub otro: IdEquipo,
    /// Valor exportado de esta conexión ([`ETIQUETA_EXPORTADOR`]), distinto en cada una.
    pub exportado: [u8; 32],
    /// `true` si el saludo fue una reanudación (no debe ocurrir nunca: sin tiques).
    pub reanudada: bool,
}

/// Error de entrada/salida del saludo: si dentro hay un error de TLS (certificado
/// rechazado…), se saca para que se vea el motivo.
fn error_saludo(e: std::io::Error) -> ErrorRed {
    match e.get_ref().and_then(|i| i.downcast_ref::<rustls::Error>()) {
        Some(t) => ErrorRed::Tls(t.clone()),
        None => ErrorRed::Io(e),
    }
}

/// Conecta con `destino` y hace el saludo, en `limite` como máximo.
pub async fn conectar(
    cfg: &ConfigTls,
    destino: SocketAddr,
    limite: Duration,
) -> Result<ConexionTls, ErrorRed> {
    let tcp = tokio::time::timeout(limite, TcpStream::connect(destino))
        .await
        .map_err(|_| ErrorRed::Tiempo("conectar"))??;
    tcp.set_nodelay(true)?;
    let conector = TlsConnector::from(cfg.cliente.clone());
    // El nombre no se envía (sin SNI) ni se comprueba: la identidad la da la clave.
    let nombre = ServerName::IpAddress(destino.ip().into());
    let tls = tokio::time::timeout(limite, conector.connect(nombre, tcp))
        .await
        .map_err(|_| ErrorRed::Tiempo("saludo TLS"))?
        .map_err(error_saludo)?;
    let (_, c) = tls.get_ref();
    let otro = id_de_cadena(c.peer_certificates())?;
    let mut exportado = [0u8; 32];
    c.export_keying_material(&mut exportado, ETIQUETA_EXPORTADOR, None)?;
    let reanudada = c.handshake_kind() == Some(HandshakeKind::Resumed);
    Ok(ConexionTls {
        flujo: TlsStream::Client(tls),
        otro,
        exportado,
        reanudada,
    })
}

/// Hace el saludo con una conexión entrante, en `limite` como máximo. Si el otro no es
/// aceptable, falla aquí: no se llega a enviar ni recibir ningún dato de aplicación.
pub async fn aceptar(
    cfg: &ConfigTls,
    tcp: TcpStream,
    limite: Duration,
) -> Result<ConexionTls, ErrorRed> {
    tcp.set_nodelay(true)?;
    let aceptador = TlsAcceptor::from(cfg.servidor.clone());
    let tls = tokio::time::timeout(limite, aceptador.accept(tcp))
        .await
        .map_err(|_| ErrorRed::Tiempo("saludo TLS"))?
        .map_err(error_saludo)?;
    let (_, c) = tls.get_ref();
    let otro = id_de_cadena(c.peer_certificates())?;
    let mut exportado = [0u8; 32];
    c.export_keying_material(&mut exportado, ETIQUETA_EXPORTADOR, None)?;
    let reanudada = c.handshake_kind() == Some(HandshakeKind::Resumed);
    Ok(ConexionTls {
        flujo: TlsStream::Server(tls),
        otro,
        exportado,
        reanudada,
    })
}
