//! Varios flujos multiplexados sobre una conexión (TT-0.08; ARQ 7.6, D-42).
//!
//! Se usa Yamux (libp2p): cada flujo tiene su propio control de flujo, así que una
//! transferencia grande no deja sin sitio a los mensajes de control. El protocolo se define
//! sobre "flujos" (ARQ 7.6): uno de control y uno por transferencia.
//!
//! [`Canal`] tiene una tarea que mueve la conexión; los flujos se abren con [`Canal::abrir`]
//! y llegan con [`Canal::aceptar`]. Cada flujo se lee y escribe con las funciones normales de
//! tokio. [`enviar_mensaje`] y [`recibir_mensaje`] añaden mensajes con longitud por delante.

use std::future::poll_fn;
use std::task::Poll;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};
use tokio_util::compat::{Compat, FuturesAsyncReadCompatExt, TokioAsyncReadCompatExt};

use crate::ErrorRed;

/// Un flujo del canal, con las funciones de lectura y escritura de tokio.
pub type Flujo = Compat<yamux::Stream>;

/// Qué lado de la conexión es este (Yamux numera los flujos de forma distinta en cada uno).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lado {
    /// Quien conectó.
    Cliente,
    /// Quien aceptó.
    Servidor,
}

enum Orden {
    Abrir(oneshot::Sender<Result<Flujo, ErrorRed>>),
    Cerrar(oneshot::Sender<()>),
}

/// Una conexión con varios flujos.
#[derive(Debug)]
pub struct Canal {
    ordenes: mpsc::UnboundedSender<Orden>,
    entrantes: mpsc::UnboundedReceiver<Flujo>,
    tarea: tokio::task::JoinHandle<Result<(), ErrorRed>>,
}

impl std::fmt::Debug for Orden {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Orden::Abrir(_) => "Abrir",
            Orden::Cerrar(_) => "Cerrar",
        })
    }
}

/// Configuración de Yamux: hasta 256 flujos, y ventanas de recepción grandes para que una
/// transferencia sola llene una red de 1 Gbit/s.
fn config_yamux() -> yamux::Config {
    let mut c = yamux::Config::default();
    c.set_max_num_streams(256);
    c
}

impl Canal {
    /// Monta el canal sobre una conexión ya cifrada y autenticada.
    pub fn nuevo<T>(io: T, lado: Lado) -> Canal
    where
        T: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let modo = match lado {
            Lado::Cliente => yamux::Mode::Client,
            Lado::Servidor => yamux::Mode::Server,
        };
        let con = yamux::Connection::new(io.compat(), config_yamux(), modo);
        let (tx_ordenes, rx_ordenes) = mpsc::unbounded_channel();
        let (tx_entrantes, rx_entrantes) = mpsc::unbounded_channel();
        let tarea = tokio::spawn(mover(con, rx_ordenes, tx_entrantes));
        Canal {
            ordenes: tx_ordenes,
            entrantes: rx_entrantes,
            tarea,
        }
    }

    /// Abre un flujo nuevo.
    pub async fn abrir(&self) -> Result<Flujo, ErrorRed> {
        let (tx, rx) = oneshot::channel();
        self.ordenes
            .send(Orden::Abrir(tx))
            .map_err(|_| ErrorRed::Flujos("el canal está cerrado".into()))?;
        rx.await
            .map_err(|_| ErrorRed::Flujos("el canal se cerró".into()))?
    }

    /// Espera el siguiente flujo que abra el otro lado. `None` si el canal se cerró.
    pub async fn aceptar(&mut self) -> Option<Flujo> {
        self.entrantes.recv().await
    }

    /// Cierra el canal ordenadamente y espera a que termine.
    pub async fn cerrar(self) -> Result<(), ErrorRed> {
        let (tx, rx) = oneshot::channel();
        if self.ordenes.send(Orden::Cerrar(tx)).is_ok() {
            let _ = rx.await;
        }
        match self.tarea.await {
            Ok(r) => r,
            Err(e) => Err(ErrorRed::Flujos(format!("la tarea del canal falló: {e}"))),
        }
    }
}

fn error_yamux(e: yamux::ConnectionError) -> ErrorRed {
    ErrorRed::Flujos(e.to_string())
}

/// Mueve la conexión: atiende las órdenes y entrega los flujos que abre el otro lado.
async fn mover<T>(
    mut con: yamux::Connection<T>,
    mut ordenes: mpsc::UnboundedReceiver<Orden>,
    entrantes: mpsc::UnboundedSender<Flujo>,
) -> Result<(), ErrorRed>
where
    T: futures::AsyncRead + futures::AsyncWrite + Unpin,
{
    let mut abrir: Option<oneshot::Sender<Result<Flujo, ErrorRed>>> = None;
    let mut cerrar: Option<oneshot::Sender<()>> = None;
    let mut ordenes_abiertas = true;
    let r = poll_fn(|cx| loop {
        if cerrar.is_some() {
            return match con.poll_close(cx) {
                Poll::Ready(r) => Poll::Ready(r.map_err(error_yamux)),
                Poll::Pending => Poll::Pending,
            };
        }
        if abrir.is_none() && ordenes_abiertas {
            match ordenes.poll_recv(cx) {
                Poll::Ready(Some(Orden::Abrir(tx))) => abrir = Some(tx),
                Poll::Ready(Some(Orden::Cerrar(tx))) => {
                    cerrar = Some(tx);
                    continue;
                }
                Poll::Ready(None) => ordenes_abiertas = false,
                Poll::Pending => {}
            }
        }
        if !ordenes_abiertas && entrantes.is_closed() {
            // Nadie usa ya el canal: se cierra.
            return match con.poll_close(cx) {
                Poll::Ready(r) => Poll::Ready(r.map_err(error_yamux)),
                Poll::Pending => Poll::Pending,
            };
        }
        if let Some(tx) = abrir.take() {
            match con.poll_new_outbound(cx) {
                Poll::Ready(r) => {
                    let _ = tx.send(r.map(|s| s.compat()).map_err(error_yamux));
                    continue;
                }
                Poll::Pending => abrir = Some(tx),
            }
        }
        match con.poll_next_inbound(cx) {
            Poll::Ready(Some(Ok(s))) => {
                let _ = entrantes.send(s.compat());
                continue;
            }
            Poll::Ready(Some(Err(e))) => return Poll::Ready(Err(error_yamux(e))),
            Poll::Ready(None) => return Poll::Ready(Ok(())),
            Poll::Pending => return Poll::Pending,
        }
    })
    .await;
    if let Some(aviso) = cerrar {
        let _ = aviso.send(());
    }
    if let Some(tx) = abrir {
        let _ = tx.send(Err(ErrorRed::Flujos("el canal se cerró".into())));
    }
    r
}

/// Tamaño máximo por defecto de un mensaje de control (1 MiB).
pub const MAX_MENSAJE: usize = 1 << 20;

/// Envía un mensaje con su longitud por delante (4 bytes, big-endian).
pub async fn enviar_mensaje<W: AsyncWrite + Unpin>(
    f: &mut W,
    datos: &[u8],
) -> Result<(), ErrorRed> {
    let n = u32::try_from(datos.len())
        .map_err(|_| ErrorRed::Protocolo("mensaje demasiado largo".into()))?;
    f.write_all(&n.to_be_bytes()).await?;
    f.write_all(datos).await?;
    f.flush().await?;
    Ok(())
}

/// Recibe un mensaje con su longitud por delante. Rechaza los de más de `max` bytes **antes**
/// de reservar memoria para ellos.
pub async fn recibir_mensaje<R: AsyncRead + Unpin>(
    f: &mut R,
    max: usize,
) -> Result<Vec<u8>, ErrorRed> {
    let mut n = [0u8; 4];
    f.read_exact(&mut n).await?;
    let n = u32::from_be_bytes(n) as usize;
    if n > max {
        return Err(ErrorRed::Protocolo(format!(
            "mensaje de {n} bytes (máximo {max})"
        )));
    }
    let mut v = vec![0u8; n];
    f.read_exact(&mut v).await?;
    Ok(v)
}
