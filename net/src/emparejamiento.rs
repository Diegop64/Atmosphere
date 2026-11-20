//! Emparejamiento con un código de 8 dígitos (TT-0.07; ARQ 9.2 pasos 1-4, D-30, SEC-03).
//!
//! Se ejecuta dentro de una conexión TLS con [`crate::tls::Politica::Emparejamiento`]:
//! cifrada, y en la que cada lado ya demostró tener la clave de su identidad (firma del
//! saludo y cadena hasta la identidad), pero sin fiarse todavía del otro.
//!
//! CPace ([`crate::cpace`]) se ata a todo lo que importa:
//!
//! | Entrada de CPace | Valor | Qué evita |
//! |---|---|---|
//! | Contraseña | El código de 8 dígitos | Que empareje quien no lo ve en pantalla |
//! | CI | `lv_cat("atmosphere-pair-v1", ID del que teclea, ID del que muestra)` | Que alguien registre como suya la clave de otro (SEC-03, 1 y 3) |
//! | sid | Valor exportado de **esa** conexión TLS | Un intermediario con dos conexiones: los valores no coinciden |
//!
//! Después, **confirmación en ambos sentidos** (borrador CPace, 9.4): ninguno da el
//! emparejamiento por bueno sin comprobar la etiqueta del otro. Si algo falla, el que lo
//! detecta avisa al otro y **los dos** fallan.
//!
//! Mensajes, en un flujo del canal (cada uno con su longitud por delante):
//!
//! ```text
//! teclea (iniciador)                      muestra (respondedor)
//!   1 ‖ Ya (32)              ───────────▶
//!                            ◀───────────   2 ‖ Yb (32) ‖ Tb (64)
//!   3 ‖ Ta (64)  o  9        ───────────▶
//!                            ◀───────────   4  o  9
//! ```
//!
//! La política de la ventana ([`Ventana`]) sigue SEC-03, 5: un fallo **quema** el código y se
//! genera otro; tres códigos quemados cierran la ventana; una sola sesión a la vez; caduca.

use std::time::{Duration, Instant};

use ring::hkdf;
use ring::rand::{SecureRandom, SystemRandom};
use tokio::io::{AsyncRead, AsyncWrite};
use zeroize::Zeroizing;

use crate::canal::{enviar_mensaje, recibir_mensaje};
use crate::cpace::{lv_cat, Cpace, ErrorCpace, Papel, TAM_CLAVE, TAM_ELEMENTO};
use crate::identidad::{huella, IdEquipo};
use crate::ErrorRed;

/// Contexto del emparejamiento (ARQ 9.2, paso 3).
pub const CONTEXTO: &[u8] = b"atmosphere-pair-v1";
/// Número de dígitos del código.
pub const DIGITOS: usize = 8;
/// Vida de la ventana de emparejamiento (ARQ 9.2, paso 1).
pub const VIDA_VENTANA: Duration = Duration::from_secs(5 * 60);
/// Códigos quemados que cierran la ventana (ARQ 9.2, paso 4).
pub const MAX_QUEMADOS: u32 = 3;
/// Tiempo máximo de espera de cada mensaje del emparejamiento.
pub const LIMITE_MENSAJE: Duration = Duration::from_secs(60);

const M_INICIO: u8 = 1;
const M_RESPUESTA: u8 = 2;
const M_CONFIRMACION: u8 = 3;
const M_HECHO: u8 = 4;
const M_ABORTO: u8 = 9;
/// Tamaño máximo de un mensaje del emparejamiento.
const MAX_MENSAJE: usize = 1 + TAM_ELEMENTO + TAM_CLAVE;

/// Por qué falló un emparejamiento. Ninguno de estos dice nada del código.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FalloEmparejamiento {
    /// La confirmación no coincide: código distinto, otro canal u otras identidades.
    #[error("el código no coincide (o la conexión no es directa)")]
    NoCoincide,
    /// El otro equipo detectó el fallo y abortó.
    #[error("el otro equipo abortó el emparejamiento")]
    AbortadoPorElOtro,
    /// Un mensaje mal formado.
    #[error("mensaje de emparejamiento no válido")]
    MensajeInvalido,
    /// Las dos puntas son el mismo equipo.
    #[error("no se puede emparejar un equipo consigo mismo")]
    MismoEquipo,
    /// La ventana está cerrada (tres fallos, ya emparejado o cerrada a mano).
    #[error("la ventana de emparejamiento está cerrada")]
    VentanaCerrada,
    /// La ventana caducó.
    #[error("la ventana de emparejamiento ha caducado")]
    Caducada,
    /// Ya hay un intento en curso.
    #[error("ya hay un emparejamiento en curso")]
    Ocupada,
    /// El código tecleado no tiene 8 dígitos.
    #[error("el código debe tener {DIGITOS} dígitos")]
    CodigoMalEscrito,
    /// Fallo del generador de aleatorios del sistema.
    #[error("no se pudieron obtener números aleatorios del sistema")]
    Aleatorio,
}

impl From<ErrorCpace> for FalloEmparejamiento {
    fn from(e: ErrorCpace) -> Self {
        match e {
            ErrorCpace::MensajeInvalido => FalloEmparejamiento::MensajeInvalido,
            ErrorCpace::ConfirmacionIncorrecta => FalloEmparejamiento::NoCoincide,
            ErrorCpace::Aleatorio => FalloEmparejamiento::Aleatorio,
        }
    }
}

impl From<ErrorCpace> for ErrorRed {
    fn from(e: ErrorCpace) -> Self {
        ErrorRed::Emparejamiento(e.into())
    }
}

/// Código de 8 dígitos. Se borra de la memoria al soltarse y no se muestra en `Debug`.
#[derive(Clone, PartialEq, Eq)]
pub struct Codigo(Zeroizing<[u8; DIGITOS]>);

impl std::fmt::Debug for Codigo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Codigo(********)")
    }
}

impl Codigo {
    /// Un código al azar, uniforme entre 00000000 y 99999999, con el generador del sistema.
    pub fn nuevo() -> Result<Self, FalloEmparejamiento> {
        let rng = SystemRandom::new();
        // Se descartan los valores ≥ 4 200 000 000 para que el resto sea uniforme.
        loop {
            let mut b = [0u8; 4];
            rng.fill(&mut b)
                .map_err(|_| FalloEmparejamiento::Aleatorio)?;
            let n = u32::from_le_bytes(b);
            if n < 4_200_000_000 {
                return Ok(Self::de_numero(n % 100_000_000));
            }
        }
    }

    fn de_numero(mut n: u32) -> Self {
        let mut d = Zeroizing::new([0u8; DIGITOS]);
        for i in (0..DIGITOS).rev() {
            d[i] = b'0' + (n % 10) as u8;
            n /= 10;
        }
        Codigo(d)
    }

    /// Lee un código tecleado. Admite espacios y guiones entre los dígitos.
    pub fn desde_texto(s: &str) -> Result<Self, FalloEmparejamiento> {
        let mut d = Zeroizing::new([0u8; DIGITOS]);
        let mut n = 0;
        for c in s.chars() {
            match c {
                '0'..='9' => {
                    if n == DIGITOS {
                        return Err(FalloEmparejamiento::CodigoMalEscrito);
                    }
                    d[n] = c as u8;
                    n += 1;
                }
                ' ' | '-' => {}
                _ => return Err(FalloEmparejamiento::CodigoMalEscrito),
            }
        }
        if n != DIGITOS {
            return Err(FalloEmparejamiento::CodigoMalEscrito);
        }
        Ok(Codigo(d))
    }

    /// Para mostrar en pantalla: `1234 5678`.
    pub fn para_mostrar(&self) -> String {
        let s = String::from_utf8_lossy(&self.0[..]).into_owned();
        format!("{} {}", &s[..4], &s[4..])
    }

    /// Los dígitos, como entrada de CPace.
    fn bytes(&self) -> &[u8] {
        &self.0[..]
    }
}

/// La ventana de emparejamiento del equipo que muestra el código.
#[derive(Debug)]
pub struct Ventana {
    codigo: Option<Codigo>,
    caduca: Instant,
    quemados: u32,
    ocupada: bool,
}

impl Ventana {
    /// Abre una ventana con un código nuevo, durante `vida`.
    pub fn abrir(vida: Duration) -> Result<Self, FalloEmparejamiento> {
        Ok(Ventana {
            codigo: Some(Codigo::nuevo()?),
            caduca: Instant::now() + vida,
            quemados: 0,
            ocupada: false,
        })
    }

    /// El código que hay que mostrar ahora, si la ventana sigue abierta.
    pub fn codigo(&self) -> Option<&Codigo> {
        if Instant::now() >= self.caduca {
            return None;
        }
        self.codigo.as_ref()
    }

    /// Códigos quemados hasta ahora.
    pub fn quemados(&self) -> u32 {
        self.quemados
    }

    /// Empieza un intento: devuelve el código vigente y marca la ventana como ocupada.
    pub fn empezar_intento(&mut self) -> Result<Codigo, FalloEmparejamiento> {
        let Some(c) = &self.codigo else {
            return Err(FalloEmparejamiento::VentanaCerrada);
        };
        if Instant::now() >= self.caduca {
            self.codigo = None;
            return Err(FalloEmparejamiento::Caducada);
        }
        if self.ocupada {
            return Err(FalloEmparejamiento::Ocupada);
        }
        self.ocupada = true;
        Ok(c.clone())
    }

    /// Anota el resultado del intento en curso. Si fue bien, la ventana se cierra; si no, el
    /// código se quema y se genera otro, salvo que ya haya [`MAX_QUEMADOS`]: entonces se
    /// cierra. Cualquier fallo cuenta, también una conexión que se corta a mitad.
    pub fn terminar_intento(&mut self, bien: bool) -> Result<(), FalloEmparejamiento> {
        self.ocupada = false;
        if bien {
            self.codigo = None;
            return Ok(());
        }
        self.quemados += 1;
        self.codigo = if self.quemados >= MAX_QUEMADOS {
            None
        } else {
            Some(Codigo::nuevo()?)
        };
        Ok(())
    }
}

/// Resultado de un emparejamiento correcto.
pub struct Emparejado {
    /// ID del otro equipo (el de la clave con la que firmó en el saludo TLS).
    pub otro: IdEquipo,
    /// Secreto de pareja (ARQ 9.2, paso 6), derivado de la clave de CPace con HKDF-SHA-256.
    pub secreto: Zeroizing<[u8; 32]>,
}

impl std::fmt::Debug for Emparejado {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Emparejado")
            .field("otro", &self.otro)
            .field("huella", &self.huella())
            .finish_non_exhaustive()
    }
}

impl Emparejado {
    /// Huella del secreto, para comprobar a ojo que los dos lados tienen el mismo sin
    /// mostrarlo: SHA-256 de una etiqueta y el secreto, 8 bytes.
    pub fn huella(&self) -> String {
        let h = ring::digest::digest(
            &ring::digest::SHA256,
            &[b"atmosphere-huella-pareja".as_slice(), &self.secreto[..]].concat(),
        );
        huella(h.as_ref())
    }
}

/// CI de CPace: el contexto y las dos identidades, en orden fijo (iniciador primero).
pub fn identificador_de_canal(teclea: &IdEquipo, muestra: &IdEquipo) -> Vec<u8> {
    lv_cat(&[CONTEXTO, &teclea.0, &muestra.0])
}

fn derivar_secreto(isk: &[u8], exportado: &[u8; 32]) -> Zeroizing<[u8; 32]> {
    struct Largo;
    impl hkdf::KeyType for Largo {
        fn len(&self) -> usize {
            32
        }
    }
    let sal = hkdf::Salt::new(hkdf::HKDF_SHA256, exportado);
    let prk = sal.extract(isk);
    let mut out = Zeroizing::new([0u8; 32]);
    let info: [&[u8]; 2] = [CONTEXTO, b" secreto de pareja"];
    // Con 32 bytes de salida, HKDF no puede fallar.
    if let Ok(okm) = prk.expand(&info, Largo) {
        let _ = okm.fill(&mut out[..]);
    }
    out
}

async fn recibir<F: AsyncRead + Unpin>(f: &mut F) -> Result<Vec<u8>, ErrorRed> {
    tokio::time::timeout(LIMITE_MENSAJE, recibir_mensaje(f, MAX_MENSAJE))
        .await
        .map_err(|_| ErrorRed::Tiempo("mensaje de emparejamiento"))?
}

fn invalido() -> ErrorRed {
    ErrorRed::Emparejamiento(FalloEmparejamiento::MensajeInvalido)
}

/// Lado que **teclea** el código (iniciador de CPace; en ARQ 9.2, el equipo B).
///
/// `propio` y `otro` son los ID de la conexión TLS ([`crate::tls::ConexionTls`]) y
/// `exportado`, su valor exportado.
pub async fn teclear<F: AsyncRead + AsyncWrite + Unpin>(
    flujo: &mut F,
    codigo: &Codigo,
    propio: IdEquipo,
    otro: IdEquipo,
    exportado: &[u8; 32],
) -> Result<Emparejado, ErrorRed> {
    if propio == otro {
        let _ = enviar_mensaje(flujo, &[M_ABORTO]).await;
        return Err(FalloEmparejamiento::MismoEquipo.into());
    }
    let ci = identificador_de_canal(&propio, &otro);
    let (estado, ya) = Cpace::empezar(Papel::Iniciador, codigo.bytes(), &ci, exportado, b"")?;
    enviar_mensaje(flujo, &[&[M_INICIO][..], &ya].concat()).await?;

    let m = recibir(flujo).await?;
    match m.first() {
        Some(&M_RESPUESTA) if m.len() == 1 + TAM_ELEMENTO + TAM_CLAVE => {}
        Some(&M_ABORTO) if m.len() == 1 => {
            return Err(FalloEmparejamiento::AbortadoPorElOtro.into())
        }
        _ => return Err(invalido()),
    }
    let (yb, tb) = m[1..].split_at(TAM_ELEMENTO);
    let acuerdo = match estado.terminar(yb, b"") {
        Ok(a) => a,
        Err(e) => {
            let _ = enviar_mensaje(flujo, &[M_ABORTO]).await;
            return Err(e.into());
        }
    };
    let ta = *acuerdo.confirmacion();
    let isk = match acuerdo.comprobar(tb) {
        Ok(k) => k,
        Err(e) => {
            // Código distinto (u otro canal): se avisa al otro para que falle también.
            let _ = enviar_mensaje(flujo, &[M_ABORTO]).await;
            return Err(e.into());
        }
    };
    enviar_mensaje(flujo, &[&[M_CONFIRMACION][..], &ta].concat()).await?;
    let fin = recibir(flujo).await?;
    match fin.as_slice() {
        [M_HECHO] => Ok(Emparejado {
            otro,
            secreto: derivar_secreto(&isk[..], exportado),
        }),
        [M_ABORTO] => Err(FalloEmparejamiento::AbortadoPorElOtro.into()),
        _ => Err(invalido()),
    }
}

/// Lado que **muestra** el código (respondedor de CPace; en ARQ 9.2, el equipo A). La
/// ventana ([`Ventana`]) la gestiona quien llama: el resultado decide si se quema el código.
pub async fn mostrar<F: AsyncRead + AsyncWrite + Unpin>(
    flujo: &mut F,
    codigo: &Codigo,
    propio: IdEquipo,
    otro: IdEquipo,
    exportado: &[u8; 32],
) -> Result<Emparejado, ErrorRed> {
    let m = recibir(flujo).await?;
    match m.first() {
        Some(&M_INICIO) if m.len() == 1 + TAM_ELEMENTO => {}
        Some(&M_ABORTO) if m.len() == 1 => {
            return Err(FalloEmparejamiento::AbortadoPorElOtro.into())
        }
        _ => return Err(invalido()),
    }
    if propio == otro {
        let _ = enviar_mensaje(flujo, &[M_ABORTO]).await;
        return Err(FalloEmparejamiento::MismoEquipo.into());
    }
    let ci = identificador_de_canal(&otro, &propio);
    let (estado, yb) = Cpace::empezar(Papel::Respondedor, codigo.bytes(), &ci, exportado, b"")?;
    let acuerdo = match estado.terminar(&m[1..], b"") {
        Ok(a) => a,
        Err(e) => {
            let _ = enviar_mensaje(flujo, &[M_ABORTO]).await;
            return Err(e.into());
        }
    };
    let tb = *acuerdo.confirmacion();
    enviar_mensaje(flujo, &[&[M_RESPUESTA][..], &yb, &tb].concat()).await?;

    let m = recibir(flujo).await?;
    match m.first() {
        Some(&M_CONFIRMACION) if m.len() == 1 + TAM_CLAVE => {}
        Some(&M_ABORTO) if m.len() == 1 => {
            return Err(FalloEmparejamiento::AbortadoPorElOtro.into())
        }
        _ => return Err(invalido()),
    }
    match acuerdo.comprobar(&m[1..]) {
        Ok(isk) => {
            enviar_mensaje(flujo, &[M_HECHO]).await?;
            Ok(Emparejado {
                otro,
                secreto: derivar_secreto(&isk[..], exportado),
            })
        }
        Err(e) => {
            let _ = enviar_mensaje(flujo, &[M_ABORTO]).await;
            Err(e.into())
        }
    }
}

/// Lo que va pasando mientras se espera un emparejamiento, para mostrarlo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Aviso {
    /// Hay un código nuevo que mostrar (al abrir o tras quemarse el anterior).
    Codigo(String),
    /// Una conexión entrante no pasó del saludo TLS (no gasta el código).
    SaludoFallido(String),
    /// Un intento de emparejamiento falló: el código se quemó.
    Intento(String),
}

/// Espera emparejamientos en `escucha` hasta que uno salga bien o la ventana se cierre
/// (caducada o tres códigos quemados). Atiende **una** conexión a la vez. `cfg` debe tener
/// la política [`crate::tls::Politica::Emparejamiento`].
pub async fn esperar(
    escucha: &tokio::net::TcpListener,
    cfg: &crate::tls::ConfigTls,
    ventana: &mut Ventana,
    propio: IdEquipo,
    mut aviso: impl FnMut(Aviso),
) -> Result<Emparejado, ErrorRed> {
    use crate::canal::{Canal, Lado};
    let mut mostrado: Option<String> = None;
    loop {
        let Some(codigo) = ventana.codigo().map(Codigo::para_mostrar) else {
            return Err(if ventana.quemados() >= MAX_QUEMADOS {
                FalloEmparejamiento::VentanaCerrada
            } else {
                FalloEmparejamiento::Caducada
            }
            .into());
        };
        if mostrado.as_deref() != Some(codigo.as_str()) {
            aviso(Aviso::Codigo(codigo.clone()));
            mostrado = Some(codigo);
        }
        let restante = ventana.caduca.saturating_duration_since(Instant::now());
        let tcp = match tokio::time::timeout(restante, escucha.accept()).await {
            Err(_) => continue, // caducó: lo detecta la vuelta siguiente
            Ok(r) => r?.0,
        };
        let con = match crate::tls::aceptar(cfg, tcp, crate::tls::LIMITE_SALUDO).await {
            Ok(c) => c,
            Err(e) => {
                aviso(Aviso::SaludoFallido(e.to_string()));
                continue;
            }
        };
        let codigo = ventana.empezar_intento()?;
        let resultado = async {
            let mut canal = Canal::nuevo(con.flujo, Lado::Servidor);
            let mut flujo = tokio::time::timeout(LIMITE_MENSAJE, canal.aceptar())
                .await
                .map_err(|_| ErrorRed::Tiempo("flujo de emparejamiento"))?
                .ok_or_else(|| ErrorRed::Protocolo("el otro cerró sin abrir flujo".into()))?;
            let r = mostrar(&mut flujo, &codigo, propio, con.otro, &con.exportado).await;
            drop(flujo);
            let _ = tokio::time::timeout(Duration::from_secs(2), canal.cerrar()).await;
            r
        }
        .await;
        ventana.terminar_intento(resultado.is_ok())?;
        match resultado {
            Ok(e) => return Ok(e),
            Err(e) => aviso(Aviso::Intento(e.to_string())),
        }
    }
}

/// Se une a la ventana de emparejamiento de `destino` con el código tecleado. `cfg` debe
/// tener la política [`crate::tls::Politica::Emparejamiento`].
pub async fn unirse(
    cfg: &crate::tls::ConfigTls,
    destino: std::net::SocketAddr,
    codigo: &Codigo,
    propio: IdEquipo,
) -> Result<Emparejado, ErrorRed> {
    use crate::canal::{Canal, Lado};
    let con = crate::tls::conectar(cfg, destino, crate::tls::LIMITE_SALUDO).await?;
    let canal = Canal::nuevo(con.flujo, Lado::Cliente);
    let mut flujo = canal.abrir().await?;
    let r = teclear(&mut flujo, codigo, propio, con.otro, &con.exportado).await;
    drop(flujo);
    let _ = tokio::time::timeout(Duration::from_secs(2), canal.cerrar()).await;
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn el_codigo_tiene_8_digitos_y_se_lee_con_espacios_y_guiones() {
        let c = Codigo::nuevo().unwrap();
        let s = c.para_mostrar();
        assert_eq!(s.len(), 9);
        assert_eq!(Codigo::desde_texto(&s).unwrap(), c);
        assert_eq!(
            Codigo::desde_texto("0000-0001").unwrap(),
            Codigo::de_numero(1)
        );
        assert_eq!(Codigo::de_numero(1).para_mostrar(), "0000 0001");
        assert_eq!(Codigo::de_numero(99_999_999).para_mostrar(), "9999 9999");
        for malo in ["1234567", "123456789", "1234567a", "", "１２３４５６７８"] {
            assert_eq!(
                Codigo::desde_texto(malo).unwrap_err(),
                FalloEmparejamiento::CodigoMalEscrito,
                "{malo}"
            );
        }
        // El código no aparece en los mensajes de depuración.
        assert!(!format!("{c:?}").contains(&s[..4]));
    }

    #[test]
    fn los_codigos_se_reparten_por_igual_entre_los_digitos() {
        // 2000 códigos = 16 000 dígitos: cada dígito, ~1600. Con un reparto sesgado (p. ej.
        // tomar el resto de un u32 sin descartar) no se notaría; esto detecta errores
        // groseros, como dígitos que nunca salen.
        let mut cuenta = [0u32; 10];
        for _ in 0..2000 {
            for d in Codigo::nuevo().unwrap().bytes() {
                cuenta[(d - b'0') as usize] += 1;
            }
        }
        for (d, n) in cuenta.iter().enumerate() {
            assert!((1300..1900).contains(n), "dígito {d}: {n} veces");
        }
    }

    #[test]
    fn un_fallo_quema_el_codigo_y_tres_cierran_la_ventana() {
        // Cubre: SEC-03 (5: un fallo quema el código; tres cierran la ventana; una sesión a
        // la vez).
        let mut v = Ventana::abrir(VIDA_VENTANA).unwrap();
        let c1 = v.empezar_intento().unwrap();
        assert_eq!(
            v.empezar_intento().unwrap_err(),
            FalloEmparejamiento::Ocupada
        );
        v.terminar_intento(false).unwrap();
        let c2 = v.empezar_intento().unwrap();
        // El código nuevo es distinto (1 entre 10⁸ de coincidir: se acepta).
        assert_ne!(c1, c2);
        v.terminar_intento(false).unwrap();
        v.empezar_intento().unwrap();
        v.terminar_intento(false).unwrap();
        assert_eq!(v.quemados(), 3);
        assert!(v.codigo().is_none());
        assert_eq!(
            v.empezar_intento().unwrap_err(),
            FalloEmparejamiento::VentanaCerrada
        );
    }

    #[test]
    fn un_emparejamiento_correcto_cierra_la_ventana() {
        let mut v = Ventana::abrir(VIDA_VENTANA).unwrap();
        v.empezar_intento().unwrap();
        v.terminar_intento(true).unwrap();
        assert_eq!(
            v.empezar_intento().unwrap_err(),
            FalloEmparejamiento::VentanaCerrada
        );
    }

    #[test]
    fn la_ventana_caduca() {
        let mut v = Ventana::abrir(Duration::from_millis(1)).unwrap();
        std::thread::sleep(Duration::from_millis(5));
        assert!(v.codigo().is_none());
        assert_eq!(
            v.empezar_intento().unwrap_err(),
            FalloEmparejamiento::Caducada
        );
        assert_eq!(
            v.empezar_intento().unwrap_err(),
            FalloEmparejamiento::VentanaCerrada
        );
    }

    #[test]
    fn el_ci_ordena_las_identidades_por_papel() {
        let a = IdEquipo([1; 32]);
        let b = IdEquipo([2; 32]);
        assert_ne!(
            identificador_de_canal(&a, &b),
            identificador_de_canal(&b, &a)
        );
    }
}
