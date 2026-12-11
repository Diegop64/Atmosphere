//! La clave de identidad del equipo detrás del rasgo común (HU-1.02; set A de la fase 1;
//! TT-0.06; P-13). Usa el chip de verdad: el TPM (o el almacén del sistema si no hay) en
//! Windows y el Secure Enclave en el Mac. **Nunca toca la identidad real del equipo**: en
//! Windows usa una clave con otro nombre y en macOS una carpeta de prueba.

#![cfg(any(windows, target_os = "macos"))]
#![allow(clippy::unwrap_used)]

use atmosphere_core::equipo::{AlmacenIdentidad, Equipo};
use atmosphere_core::identidad::{self, FirmanteIdentidad};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_platform::claves::identidad::{abrir_o_crear_con_nombre, IdentidadDelEquipo};

/// Nombre de clave propio de este test (Windows).
fn nombre(t: &str) -> String {
    format!("Atmosphere-test-identidad-{t}-{}", std::process::id())
}

/// Borra la clave al terminar, aunque el test falle.
struct Limpieza(String);

impl Drop for Limpieza {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            use atmosphere_platform::claves::windows::ClaveGuardada;
            use atmosphere_platform::claves::Almacen;
            for a in [Almacen::Tpm, Almacen::Sistema] {
                if let Ok(c) = ClaveGuardada::abrir(a, &self.0) {
                    let _ = c.borrar();
                }
            }
        }
    }
}

fn crear(dir: &CarpetaDePrueba, n: &str) -> Option<IdentidadDelEquipo> {
    match abrir_o_crear_con_nombre(dir.ruta(), n) {
        Ok(i) => Some(i),
        // Un Mac sin Secure Enclave (máquinas virtuales): no compatible, D-72.
        Err(atmosphere_platform::claves::ErrorClaves::NoCompatible(m)) => {
            eprintln!("se salta: {m}");
            None
        }
        Err(e) => panic!("no se pudo crear la identidad: {e}"),
    }
}

/// HU-1.02: el rasgo común recibe el mensaje y verifica con ECDSA P-256 y `s` bajo, en
/// Windows y en macOS por igual.
#[test]
fn hu102_la_identidad_del_chip_firma_mensajes_con_s_bajo() {
    let dir = CarpetaDePrueba::nueva("identidad-chip-firma").unwrap();
    let n = nombre("firma");
    let _l = Limpieza(n.clone());
    let Some(i) = crear(&dir, &n) else { return };
    let p = i.publica();
    assert_eq!(p[0], 0x04);
    if cfg!(target_os = "macos") {
        assert_eq!(i.almacen(), AlmacenIdentidad::Hardware);
    }
    // Mensajes de varios tamaños, también vacío y más largo que un resumen.
    for m in [&b""[..], b"hola", &[7u8; 32], &[9u8; 5000]] {
        let f = i.firmar(m).unwrap();
        assert!(identidad::es_s_bajo(&f));
        assert!(identidad::verificar(&p, m, &f), "{} bytes", m.len());
        assert!(!identidad::verificar(&p, b"otro", &f));
    }
}

/// HU-1.02 y verificación 3 de TT-0.06 desde el código de la app: reabrir da la misma
/// clave, y `device.sqlite` la reconoce.
#[test]
fn hu102_reabrir_da_la_misma_identidad_y_device_la_reconoce() {
    let dir = CarpetaDePrueba::nueva("identidad-chip-reabrir").unwrap();
    let n = nombre("reabrir");
    let _l = Limpieza(n.clone());
    let Some(i) = crear(&dir, &n) else { return };
    let equipo = Equipo::abrir(dir.ruta()).unwrap();
    let guardada = equipo
        .registrar_identidad(&i, i.almacen(), "Equipo de prueba")
        .unwrap();
    let publica = i.publica();
    drop(i);
    // Como tras reiniciar la app: se abre, no se crea otra.
    let j = abrir_o_crear_con_nombre(dir.ruta(), &n).unwrap();
    assert_eq!(j.publica(), publica);
    equipo.comprobar_firmante(&j).unwrap();
    assert_eq!(guardada.device_id, identidad::id_de_publica(&publica));
}

/// Cubre: ARQ 9.2 (la clave de identidad no puede salir del equipo), desde la clave que usa
/// la app. En Windows, ni en `ECCPRIVATEBLOB` ni en PKCS #8.
#[cfg(windows)]
#[test]
fn seguridad_la_identidad_del_equipo_no_se_puede_exportar() {
    use atmosphere_platform::claves::windows::ClaveGuardada;
    use atmosphere_platform::claves::Almacen;
    let dir = CarpetaDePrueba::nueva("identidad-chip-exportar").unwrap();
    let n = nombre("exportar");
    let _l = Limpieza(n.clone());
    let Some(i) = crear(&dir, &n) else { return };
    let almacen = match i.almacen() {
        AlmacenIdentidad::Hardware => Almacen::Tpm,
        AlmacenIdentidad::Sistema => Almacen::Sistema,
    };
    let c = ClaveGuardada::abrir(almacen, &n).unwrap();
    for intento in c.intentar_exportar_privada() {
        assert!(
            intento.resultado.is_err(),
            "{}: salió la clave",
            intento.formato
        );
    }
}
