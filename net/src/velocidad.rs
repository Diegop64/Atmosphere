//! Medida de caudal y de latencia sobre un canal (TT-0.08, verificación 6 del set F).
//!
//! Herramienta de la prueba de concepto, compartida por el programa `canal` y la batería
//! `fase0_set_f`. Cada flujo empieza con un byte que dice qué es:
//!
//! - `M`: mensajes de eco (cada mensaje vuelve tal cual): sirve para medir la latencia del
//!   flujo de control mientras pasan transferencias.
//! - `D`: datos. Detrás, el tamaño (8 bytes, big-endian) y los bytes. El receptor calcula su
//!   SHA-256 y contesta con el número de bytes recibidos y el resumen, para comprobar que
//!   llegó todo y llegó igual.

use std::path::Path;
use std::time::{Duration, Instant};

use ring::digest::{Context, SHA256};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::canal::{enviar_mensaje, recibir_mensaje};
use crate::ErrorRed;

/// Tamaño de cada escritura.
pub const BLOQUE: usize = 256 * 1024;

/// Resultado de una transferencia, visto por quien envía.
#[derive(Debug, Clone)]
pub struct Informe {
    /// Bytes enviados.
    pub bytes: u64,
    /// Desde el primer byte hasta la confirmación del receptor.
    pub tiempo: Duration,
    /// `true` si el receptor recibió los mismos bytes con el mismo SHA-256.
    pub completo: bool,
}

impl Informe {
    /// MB/s (1 MB = 10⁶ bytes).
    pub fn mb_s(&self) -> f64 {
        mb_s(self.bytes, self.tiempo)
    }
}

/// MB/s (1 MB = 10⁶ bytes).
pub fn mb_s(bytes: u64, t: Duration) -> f64 {
    bytes as f64 / 1e6 / t.as_secs_f64().max(1e-9)
}

/// Lo que recibió el otro lado de una transferencia.
#[derive(Debug, Clone)]
pub struct Recibido {
    /// Bytes recibidos.
    pub bytes: u64,
    /// SHA-256 de lo recibido.
    pub sha256: [u8; 32],
    /// Tiempo desde el primer byte hasta el último.
    pub tiempo: Duration,
}

/// Datos para enviar: un bloque al azar que se repite (lo que mide es la red y el cifrado;
/// TLS cifra igual datos repetidos que distintos).
pub fn bloque_al_azar() -> Vec<u8> {
    use ring::rand::SecureRandom;
    let mut v = vec![0u8; BLOQUE];
    // Si el sistema no da aleatorios, se queda en ceros: la medida vale igual.
    let _ = ring::rand::SystemRandom::new().fill(&mut v);
    v
}

async fn esperar_confirmacion<F: AsyncRead + AsyncWrite + Unpin>(
    f: &mut F,
    bytes: u64,
    resumen: [u8; 32],
    inicio: Instant,
) -> Result<Informe, ErrorRed> {
    let r = recibir_mensaje(f, 64).await?;
    let tiempo = inicio.elapsed();
    if r.len() != 40 {
        return Err(ErrorRed::Protocolo(
            "confirmación de tamaño inesperado".into(),
        ));
    }
    let mut n = [0u8; 8];
    n.copy_from_slice(&r[..8]);
    let completo = u64::from_be_bytes(n) == bytes && r[8..] == resumen;
    Ok(Informe {
        bytes,
        tiempo,
        completo,
    })
}

/// Envía `total` bytes generados (repitiendo `bloque`) y espera la confirmación.
pub async fn enviar<F: AsyncRead + AsyncWrite + Unpin>(
    f: &mut F,
    total: u64,
    bloque: &[u8],
) -> Result<Informe, ErrorRed> {
    if bloque.is_empty() {
        return Err(ErrorRed::Protocolo("bloque vacío".into()));
    }
    let inicio = Instant::now();
    f.write_all(b"D").await?;
    f.write_all(&total.to_be_bytes()).await?;
    let mut ctx = Context::new(&SHA256);
    let mut quedan = total;
    while quedan > 0 {
        let n = quedan.min(bloque.len() as u64) as usize;
        ctx.update(&bloque[..n]);
        f.write_all(&bloque[..n]).await?;
        quedan -= n as u64;
    }
    f.flush().await?;
    esperar_confirmacion(f, total, resumen(ctx), inicio).await
}

/// Envía un archivo del disco y espera la confirmación.
pub async fn enviar_archivo<F: AsyncRead + AsyncWrite + Unpin>(
    f: &mut F,
    ruta: &Path,
) -> Result<Informe, ErrorRed> {
    let mut arch = tokio::fs::File::open(ruta).await?;
    let total = arch.metadata().await?.len();
    let inicio = Instant::now();
    f.write_all(b"D").await?;
    f.write_all(&total.to_be_bytes()).await?;
    let mut ctx = Context::new(&SHA256);
    let mut buf = vec![0u8; BLOQUE];
    let mut enviados = 0u64;
    loop {
        let n = arch.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        ctx.update(&buf[..n]);
        f.write_all(&buf[..n]).await?;
        enviados += n as u64;
    }
    if enviados != total {
        return Err(ErrorRed::Protocolo(
            "el archivo cambió de tamaño mientras se enviaba".into(),
        ));
    }
    f.flush().await?;
    esperar_confirmacion(f, total, resumen(ctx), inicio).await
}

fn resumen(ctx: Context) -> [u8; 32] {
    let mut r = [0u8; 32];
    r.copy_from_slice(ctx.finish().as_ref());
    r
}

/// Atiende un flujo entrante (`M` o `D`). En los de datos devuelve lo recibido.
pub async fn servir_flujo<F: AsyncRead + AsyncWrite + Unpin>(
    f: &mut F,
) -> Result<Option<Recibido>, ErrorRed> {
    let mut tipo = [0u8; 1];
    f.read_exact(&mut tipo).await?;
    match tipo[0] {
        b'M' => {
            loop {
                match recibir_mensaje(f, 64 * 1024).await {
                    Ok(m) => enviar_mensaje(f, &m).await?,
                    Err(ErrorRed::Io(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
                    Err(e) => return Err(e),
                }
            }
            Ok(None)
        }
        b'D' => {
            let mut n = [0u8; 8];
            f.read_exact(&mut n).await?;
            let total = u64::from_be_bytes(n);
            let mut ctx = Context::new(&SHA256);
            let mut buf = vec![0u8; BLOQUE];
            let mut recibidos = 0u64;
            let mut inicio = None;
            while recibidos < total {
                let quiero = (total - recibidos).min(BLOQUE as u64) as usize;
                let n = f.read(&mut buf[..quiero]).await?;
                if n == 0 {
                    break;
                }
                inicio.get_or_insert_with(Instant::now);
                ctx.update(&buf[..n]);
                recibidos += n as u64;
            }
            let tiempo = inicio.map(|i| i.elapsed()).unwrap_or_default();
            let sha256 = resumen(ctx);
            enviar_mensaje(f, &[&recibidos.to_be_bytes()[..], &sha256].concat()).await?;
            Ok(Some(Recibido {
                bytes: recibidos,
                sha256,
                tiempo,
            }))
        }
        otro => Err(ErrorRed::Protocolo(format!(
            "tipo de flujo desconocido: {otro}"
        ))),
    }
}

/// Envía mensajes de eco de 64 bytes cada `intervalo` hasta que `parar` diga que sí, y
/// devuelve el tiempo de ida y vuelta de cada uno.
pub async fn eco<F: AsyncRead + AsyncWrite + Unpin>(
    f: &mut F,
    intervalo: Duration,
    parar: impl Fn() -> bool,
) -> Result<Vec<Duration>, ErrorRed> {
    f.write_all(b"M").await?;
    let mut tiempos = Vec::new();
    let mensaje = [0x5au8; 64];
    while !parar() {
        let t = Instant::now();
        enviar_mensaje(f, &mensaje).await?;
        let r = recibir_mensaje(f, 1024).await?;
        if r != mensaje {
            return Err(ErrorRed::Protocolo("el eco no coincide".into()));
        }
        tiempos.push(t.elapsed());
        tokio::time::sleep(intervalo).await;
    }
    f.shutdown().await?;
    Ok(tiempos)
}

/// Mediana, percentil 95 y máximo de unos tiempos, en milisegundos.
pub fn resumen_tiempos(v: &[Duration]) -> (f64, f64, f64) {
    if v.is_empty() {
        return (0.0, 0.0, 0.0);
    }
    let mut ms: Vec<f64> = v.iter().map(|d| d.as_secs_f64() * 1000.0).collect();
    ms.sort_by(|a, b| a.total_cmp(b));
    let p = |q: f64| ms[((ms.len() - 1) as f64 * q).round() as usize];
    (p(0.5), p(0.95), ms[ms.len() - 1])
}
