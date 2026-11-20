//! Utilidades comunes de los tests del módulo net (set F).
#![allow(dead_code, clippy::unwrap_used)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use atmosphere_net::canal::{Canal, Lado};
use atmosphere_net::identidad::{
    emitir, CertificadosDeConexion, FirmanteIdentidad, IdEquipo, IdentidadEnMemoria,
    VIDA_CERTIFICADO,
};
use atmosphere_net::tls::{self, ConexionTls, ConfigTls, Pares, Politica};
use atmosphere_net::ErrorRed;
use tokio::net::TcpListener;

/// Un equipo de prueba: identidad en memoria y certificados de conexión.
pub struct Equipo {
    pub identidad: IdentidadEnMemoria,
    pub certs: CertificadosDeConexion,
}

impl Equipo {
    pub fn nuevo() -> Self {
        let identidad = IdentidadEnMemoria::nueva().unwrap();
        let certs = emitir(&identidad, SystemTime::now(), VIDA_CERTIFICADO).unwrap();
        Equipo { identidad, certs }
    }

    pub fn id(&self) -> IdEquipo {
        self.identidad.id()
    }

    /// Configuración que solo acepta a estos pares.
    pub fn fijada(&self, pares: &[IdEquipo]) -> ConfigTls {
        tls::configuracion(
            &self.certs,
            Politica::Fijada(Pares::con(pares.iter().copied())),
        )
        .unwrap()
    }

    /// Configuración para emparejar.
    pub fn emparejamiento(&self) -> ConfigTls {
        tls::configuracion(&self.certs, Politica::Emparejamiento).unwrap()
    }
}

/// Escucha en un puerto libre del propio equipo.
pub async fn escuchar() -> (TcpListener, SocketAddr) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let a = l.local_addr().unwrap();
    (l, a)
}

/// Acepta una conexión y hace el saludo como servidor, en otra tarea.
pub fn aceptar_una(
    l: TcpListener,
    cfg: ConfigTls,
) -> tokio::task::JoinHandle<Result<ConexionTls, ErrorRed>> {
    tokio::spawn(async move {
        let (tcp, _) = l.accept().await?;
        tls::aceptar(&cfg, tcp, tls::LIMITE_SALUDO).await
    })
}

/// Conecta como cliente.
pub async fn conectar(cfg: &ConfigTls, a: SocketAddr) -> Result<ConexionTls, ErrorRed> {
    tls::conectar(cfg, a, tls::LIMITE_SALUDO).await
}

/// Dos equipos que se tienen fijados, conectados, con su canal montado.
pub async fn par_conectado() -> (Equipo, Equipo, Canal, Canal) {
    let a = Equipo::nuevo();
    let b = Equipo::nuevo();
    let (l, dir) = escuchar().await;
    let srv = aceptar_una(l, a.fijada(&[b.id()]));
    let cli = conectar(&b.fijada(&[a.id()]), dir).await.unwrap();
    let srv = srv.await.unwrap().unwrap();
    assert_eq!(cli.otro, a.id());
    assert_eq!(srv.otro, b.id());
    let ca = Canal::nuevo(srv.flujo, Lado::Servidor);
    let cb = Canal::nuevo(cli.flujo, Lado::Cliente);
    (a, b, ca, cb)
}

/// Datos de prueba deterministas (no comprimibles a simple vista).
pub fn datos(n: usize, semilla: u8) -> Vec<u8> {
    let mut v = Vec::with_capacity(n);
    let mut x: u32 = 0x9E37_79B9 ^ u32::from(semilla);
    for _ in 0..n {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        v.push((x >> 24) as u8);
    }
    v
}

pub fn sha256(d: &[u8]) -> Vec<u8> {
    ring::digest::digest(&ring::digest::SHA256, d)
        .as_ref()
        .to_vec()
}

/// Una clave cargada para presentar en el saludo.
pub fn clave_cargada(certs: &CertificadosDeConexion) -> Arc<dyn rustls::sign::SigningKey> {
    tls::proveedor()
        .key_provider
        .load_private_key(certs.clave.clone_key())
        .unwrap()
}

pub const POCO: Duration = Duration::from_millis(300);
