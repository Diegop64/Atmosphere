//! Claves del equipo en el chip de seguridad y presencia del usuario (TT-0.06, sets E y G;
//! ARQ 9.2, D-30, SEC-11, SEC-21, ESC-02).
//!
//! La arquitectura pide tres claves por equipo:
//!
//! | Clave | Windows (set E) | macOS (set G) |
//! |---|---|---|
//! | Identidad | TPM o, si no hay, almacén del sistema: `windows::ClaveGuardada` con [`Almacen::Tpm`] o [`Almacen::Sistema`] | Secure Enclave: `macos::ClaveEnclave` con `macos::Uso::Identidad` |
//! | Administración | Windows Hello, **con presencia**: `hello` | Secure Enclave con Touch ID o la contraseña: `macos::Uso::Administracion` |
//! | Operación | Memoria: `windows::ClaveMemoria` | Memoria: la de `atmosphere-net` |
//!
//! Todas son ECDSA P-256 (SEC-21) **salvo la de Windows Hello**: Windows solo crea claves
//! RSA de 2048 bits con presencia (`KeyCredentialManager`; D-60). En macOS las tres son P-256.
//!
//! Desde el set A de la fase 1, [`identidad`] junta las de identidad de los dos sistemas
//! detrás del rasgo común del núcleo (recibe el mensaje y firma con `s` bajo, P-13).
//!
//! Este archivo es portable (tipos, errores y estadísticas de tiempos, probados en todos los
//! sistemas). Las llamadas al sistema están en `windows.rs` y `hello.rs` (Windows) y en
//! `macos.rs` con su parte en Swift (`platform/swift/ClavesSE`), con `unsafe` permitido solo
//! allí y cada bloque justificado con `SEGURIDAD:` (D-56).

use std::fmt;
use std::time::Duration;

#[cfg(windows)]
#[allow(unsafe_code)] // D-56: llamadas a Windows, cada bloque justificado con `SEGURIDAD:`
pub mod windows;

#[cfg(windows)]
pub mod hello;

#[cfg(target_os = "macos")]
#[allow(unsafe_code)]
// D-56: llamadas a la parte en Swift, cada bloque justificado con `SEGURIDAD:`
pub mod macos;

/// La clave de identidad del equipo detrás del rasgo común del núcleo (set A de la fase 1).
pub mod identidad;

/// Dónde se guarda una clave persistente.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Almacen {
    /// Chip de seguridad (TPM 2.0), a través de "Microsoft Platform Crypto Provider".
    Tpm,
    /// Almacén del sistema sin chip ("Microsoft Software Key Storage Provider"): la clave
    /// queda cifrada con la cuenta del usuario (DPAPI). Es el plan B de la arquitectura para
    /// equipos sin TPM.
    Sistema,
}

impl Almacen {
    /// Nombre para mostrar.
    pub fn nombre(self) -> &'static str {
        match self {
            Almacen::Tpm => "TPM (Microsoft Platform Crypto Provider)",
            Almacen::Sistema => "almacén del sistema (Microsoft Software Key Storage Provider)",
        }
    }
}

/// Errores de las claves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorClaves {
    /// La clave pedida no existe.
    NoExiste(String),
    /// Ya hay una clave con ese nombre y no se sustituye (HU-1.54; en macOS, el equivalente
    /// es `ErrorMac::YaExiste`).
    YaExiste(String),
    /// Una llamada a Windows falló con este código (HRESULT o NTSTATUS).
    Windows {
        /// Qué se estaba haciendo.
        que: &'static str,
        /// Código devuelto.
        codigo: i32,
    },
    /// Windows Hello no dejó hacer la operación (cancelado, sin configurar…).
    Hello(String),
    /// Respuesta inesperada (tamaños, formatos).
    Inesperado(String),
    /// Este equipo no tiene dónde guardar la clave de identidad (un Mac sin Secure Enclave,
    /// `D-72`, u otro sistema). El texto lo explica para mostrarlo.
    NoCompatible(String),
    /// Error de las claves de macOS: Secure Enclave, Touch ID o el archivo de la clave.
    #[cfg(target_os = "macos")]
    Mac(macos::ErrorMac),
}

impl ErrorClaves {
    /// Código de Windows, si lo hay.
    pub fn codigo(&self) -> Option<i32> {
        match self {
            ErrorClaves::Windows { codigo, .. } => Some(*codigo),
            _ => None,
        }
    }
}

impl fmt::Display for ErrorClaves {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ErrorClaves::NoExiste(n) => write!(f, "la clave «{n}» no existe"),
            ErrorClaves::YaExiste(n) => write!(f, "ya hay una clave «{n}» y no se sustituye"),
            ErrorClaves::Windows { que, codigo } => write!(
                f,
                "{que}: código 0x{:08X} ({})",
                *codigo as u32,
                explicar(*codigo)
            ),
            ErrorClaves::Hello(m) => write!(f, "Windows Hello: {m}"),
            ErrorClaves::Inesperado(m) => write!(f, "respuesta inesperada: {m}"),
            ErrorClaves::NoCompatible(m) => write!(f, "equipo no compatible: {m}"),
            #[cfg(target_os = "macos")]
            ErrorClaves::Mac(e) => write!(f, "macOS: {e}"),
        }
    }
}

impl std::error::Error for ErrorClaves {}

/// Qué significa un código de error de Windows de los que aparecen en estas pruebas.
pub fn explicar(codigo: i32) -> &'static str {
    match codigo as u32 {
        0x8009_0029 => "NTE_NOT_SUPPORTED: operación no admitida",
        0x8009_000A => "NTE_BAD_TYPE: el proveedor no admite ese formato",
        0x8009_0010 => {
            "NTE_PERM: acceso denegado (lo esperado al exportar una clave privada no exportable)"
        }
        0x8009_0016 => "NTE_BAD_KEYSET: la clave no existe",
        0x8009_000F => "NTE_EXISTS: la clave ya existe",
        0x8009_000B => "NTE_BAD_KEY_STATE: la clave no permite esta operación",
        0x8009_0035 => "NTE_DEVICE_NOT_FOUND: no se encuentra el dispositivo (¿sin TPM?)",
        0x8009_0030 => "NTE_DEVICE_NOT_READY: el dispositivo no está listo",
        0x8009_0036 => "NTE_USER_CANCELLED: el usuario canceló",
        0x8028_400F => "TBS_E_TPM_NOT_FOUND: no hay TPM compatible",
        0x8028_4001 => "TBS_E_INTERNAL_ERROR: error interno del servicio del TPM",
        0x8028_4002 => "TBS_E_BAD_PARAMETER: el servicio del TPM no aceptó la petición",
        0x8028_4008 => "TBS_E_SERVICE_NOT_RUNNING: el servicio del TPM no está en marcha",
        0xC000_A000 => "STATUS_INVALID_SIGNATURE: la firma no es válida",
        0x8007_0005 => "E_ACCESSDENIED: acceso denegado",
        c if c & 0xFFFF_F000 == 0x8028_0000 => "error del TPM (TPM_E_…)",
        _ => "sin descripción",
    }
}

/// Si un error del TPM puede ser solo de ese momento: su servicio está ocupado, arrancando o sin
/// recursos, o pide que se repita. En el PC de pruebas, `TBS_E_BAD_PARAMETER` al crear una clave
/// justo después de borrar otra, y nunca más (2026-12-27). No lo son que no haya TPM, que esté
/// apagado o los errores de la propia clave.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn pasajero(codigo: i32) -> bool {
    matches!(
        codigo as u32,
        0x8028_4001 // TBS_E_INTERNAL_ERROR
            | 0x8028_4002 // TBS_E_BAD_PARAMETER
            | 0x8028_4004 // TBS_E_INVALID_CONTEXT
            | 0x8028_4006 // TBS_E_IOERROR
            | 0x8028_4009 // TBS_E_TOO_MANY_TBS_CONTEXTS
            | 0x8028_400A // TBS_E_TOO_MANY_RESOURCES
            | 0x8028_400B // TBS_E_SERVICE_START_PENDING
            | 0x8028_400D // TBS_E_COMMAND_CANCELED
            | 0x8028_0800 // TPM_E_RETRY
            | 0x8028_0922 // TPM_20_E_RETRY
    )
}

/// Resumen de los tiempos de una serie de operaciones.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tiempos {
    /// Operaciones medidas.
    pub n: usize,
    /// Tiempo total.
    pub total: Duration,
    /// Media.
    pub media: Duration,
    /// Mediana.
    pub mediana: Duration,
    /// Percentil 95.
    pub p95: Duration,
    /// La más rápida.
    pub minimo: Duration,
    /// La más lenta.
    pub maximo: Duration,
}

impl Tiempos {
    /// Resume una lista de duraciones. Con la lista vacía, todo a cero.
    pub fn de(mut v: Vec<Duration>) -> Tiempos {
        let n = v.len();
        if n == 0 {
            return Tiempos {
                n: 0,
                total: Duration::ZERO,
                media: Duration::ZERO,
                mediana: Duration::ZERO,
                p95: Duration::ZERO,
                minimo: Duration::ZERO,
                maximo: Duration::ZERO,
            };
        }
        v.sort();
        let total: Duration = v.iter().sum();
        // Índice del percentil p (0-100) por el método del rango más cercano.
        let pct = |p: usize| v[((n * p).div_ceil(100)).clamp(1, n) - 1];
        Tiempos {
            n,
            total,
            media: total / u32::try_from(n).unwrap_or(u32::MAX),
            mediana: pct(50),
            p95: pct(95),
            minimo: v[0],
            maximo: v[n - 1],
        }
    }

    /// Operaciones por segundo.
    pub fn por_segundo(&self) -> f64 {
        self.n as f64 / self.total.as_secs_f64().max(1e-12)
    }
}

impl fmt::Display for Tiempos {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        write!(
            f,
            "{} firmas en {:.2} s: media {:.3} ms, mediana {:.3} ms, p95 {:.3} ms, \
             mín. {:.3} ms, máx. {:.3} ms ({:.0} firmas/s)",
            self.n,
            self.total.as_secs_f64(),
            ms(self.media),
            ms(self.mediana),
            ms(self.p95),
            ms(self.minimo),
            ms(self.maximo),
            self.por_segundo()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiempos_de_una_serie() {
        let v: Vec<Duration> = (1..=100).map(Duration::from_millis).collect();
        let t = Tiempos::de(v);
        assert_eq!(t.n, 100);
        assert_eq!(t.total, Duration::from_millis(5050));
        assert_eq!(t.media, Duration::from_micros(50_500));
        assert_eq!(t.mediana, Duration::from_millis(50));
        assert_eq!(t.p95, Duration::from_millis(95));
        assert_eq!(t.minimo, Duration::from_millis(1));
        assert_eq!(t.maximo, Duration::from_millis(100));
        assert!((t.por_segundo() - 100.0 / 5.05).abs() < 1e-9);
        assert!(t.to_string().contains("100 firmas"));
    }

    #[test]
    fn tiempos_vacios_y_de_uno() {
        assert_eq!(Tiempos::de(Vec::new()).n, 0);
        let t = Tiempos::de(vec![Duration::from_millis(7)]);
        assert_eq!(
            (t.mediana, t.p95, t.minimo, t.maximo),
            (
                Duration::from_millis(7),
                Duration::from_millis(7),
                Duration::from_millis(7),
                Duration::from_millis(7)
            )
        );
    }

    #[test]
    fn solo_se_repite_lo_que_puede_ser_de_un_momento() {
        for c in [0x8028_4002_u32, 0x8028_4001, 0x8028_0922] {
            assert!(pasajero(c as i32), "{c:#x}");
        }
        // Sin TPM, apagado, ya existe, no existe, sin permiso.
        for c in [
            0x8028_400F_u32,
            0x8028_4010,
            0x8009_000F,
            0x8009_0016,
            0x8009_0010,
        ] {
            assert!(!pasajero(c as i32), "{c:#x}");
        }
    }

    #[test]
    fn los_codigos_conocidos_se_explican() {
        assert!(explicar(0x8009_0029_u32 as i32).starts_with("NTE_NOT_SUPPORTED"));
        // Lo que devuelve el TPM al pedirle la clave privada (PC de pruebas, 2026-11-18).
        assert!(explicar(0x8009_000A_u32 as i32).starts_with("NTE_BAD_TYPE"));
        assert!(explicar(0x8028_400F_u32 as i32).starts_with("TBS_E_TPM_NOT_FOUND"));
        assert!(explicar(0x8028_0101_u32 as i32).contains("TPM"));
        assert!(explicar(0x8028_4002_u32 as i32).starts_with("TBS_E_BAD_PARAMETER"));
        assert_eq!(explicar(1), "sin descripción");
        let e = ErrorClaves::Windows {
            que: "exportar",
            codigo: 0x8009_0029_u32 as i32,
        };
        assert_eq!(e.codigo(), Some(0x8009_0029_u32 as i32));
        assert!(e.to_string().contains("0x80090029"));
    }
}
