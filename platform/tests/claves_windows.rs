//! Tests rápidos de las claves en Windows (TT-0.06). Usan el almacén del sistema, que existe
//! en cualquier Windows (también en la integración continua, sin TPM). Lo que necesita el
//! chip está en `fase0_set_e.rs`; Windows Hello, a mano con `--example claves`.

#![cfg(windows)]
#![allow(clippy::unwrap_used)]

use atmosphere_platform::claves::windows::{
    info_tpm, sha256, verificar_p256, ClaveGuardada, ClaveMemoria,
};
use atmosphere_platform::claves::{Almacen, ErrorClaves};

/// Nombre único para que los tests no se pisen entre sí ni con las claves de prueba a mano.
fn nombre(t: &str) -> String {
    format!("Atmosphere-test-{t}-{}", std::process::id())
}

/// Borra la clave al terminar, aunque el test falle.
struct Limpieza(Almacen, String);
impl Drop for Limpieza {
    fn drop(&mut self) {
        if let Ok(c) = ClaveGuardada::abrir(self.0, &self.1) {
            let _ = c.borrar();
        }
    }
}

#[test]
fn una_clave_del_sistema_firma_se_verifica_y_se_reabre() {
    let n = nombre("reabrir");
    let _l = Limpieza(Almacen::Sistema, n.clone());
    let resumen = sha256(b"hola").unwrap();
    let publica = {
        let c = ClaveGuardada::crear(Almacen::Sistema, &n).unwrap();
        let p = c.publica().unwrap();
        assert!(verificar_p256(&p, &resumen, &c.firmar(&resumen).unwrap()).unwrap());
        p
    };
    // Otra vez, como tras reiniciar: misma clave pública y firma válida.
    let c = ClaveGuardada::abrir(Almacen::Sistema, &n).unwrap();
    assert_eq!(c.publica().unwrap(), publica);
    assert!(verificar_p256(&publica, &resumen, &c.firmar(&resumen).unwrap()).unwrap());
    c.borrar().unwrap();
    assert!(matches!(
        ClaveGuardada::abrir(Almacen::Sistema, &n),
        Err(ErrorClaves::NoExiste(_))
    ));
}

/// Cubre: ARQ 9.2 (la clave de identidad no puede salir del equipo). Ni en
/// `ECCPRIVATEBLOB` ni en PKCS #8, y la política guardada es 0.
#[test]
fn la_clave_privada_no_se_puede_exportar() {
    let n = nombre("exportar");
    let _l = Limpieza(Almacen::Sistema, n.clone());
    let c = ClaveGuardada::crear(Almacen::Sistema, &n).unwrap();
    assert_eq!(c.politica_exportacion().unwrap(), 0);
    let intentos = c.intentar_exportar_privada();
    assert_eq!(intentos.len(), 2);
    for i in intentos {
        assert!(i.resultado.is_err(), "{} se pudo exportar", i.formato);
    }
    // La pública sí: 8 bytes de cabecera más X e Y de 32 bytes.
    assert_eq!(c.publica().unwrap().len(), 8 + 64);
}

/// Cubre: SEC-21. Una firma P-256 alterada, de otro texto o de otra clave no se acepta.
#[test]
fn una_firma_alterada_o_ajena_se_rechaza() {
    let n = nombre("alterada");
    let _l = Limpieza(Almacen::Sistema, n.clone());
    let c = ClaveGuardada::crear(Almacen::Sistema, &n).unwrap();
    let p = c.publica().unwrap();
    let r = sha256(b"propuesta 1").unwrap();
    let f = c.firmar(&r).unwrap();
    assert!(verificar_p256(&p, &r, &f).unwrap());
    for i in [0, 31, 32, 63] {
        let mut g = f;
        g[i] ^= 0x80;
        assert!(
            !verificar_p256(&p, &r, &g).unwrap(),
            "byte {i} alterado aceptado"
        );
    }
    assert!(!verificar_p256(&p, &sha256(b"propuesta 2").unwrap(), &f).unwrap());
    let otra = ClaveMemoria::generar().unwrap();
    assert!(!verificar_p256(&otra.publica().unwrap(), &r, &f).unwrap());
    // Firma de tamaño incorrecto: no válida o error, nunca aceptada.
    assert!(!verificar_p256(&p, &r, &f[..63]).unwrap_or(false));
}

/// Cubre: SEC-21. Una clave pública mal formada da error, no se acepta ni rompe nada.
#[test]
fn una_clave_publica_mal_formada_da_error() {
    let r = sha256(b"x").unwrap();
    for basura in [vec![], vec![0u8; 10], vec![0xFFu8; 72]] {
        assert!(verificar_p256(&basura, &r, &[0u8; 64]).is_err());
    }
}

#[test]
fn la_clave_en_memoria_firma_y_cada_una_es_distinta() {
    let a = ClaveMemoria::generar().unwrap();
    let b = ClaveMemoria::generar().unwrap();
    let (pa, pb) = (a.publica().unwrap(), b.publica().unwrap());
    assert_ne!(pa, pb);
    let r = sha256(b"x").unwrap();
    let f = a.firmar(&r).unwrap();
    assert!(verificar_p256(&pa, &r, &f).unwrap());
    assert!(!verificar_p256(&pb, &r, &f).unwrap());
    // ECDSA es aleatorio: dos firmas del mismo texto son distintas y las dos valen.
    let g = a.firmar(&r).unwrap();
    assert_ne!(f, g);
    assert!(verificar_p256(&pa, &r, &g).unwrap());
}

#[test]
fn sha256_coincide_con_el_vector_conocido() {
    // SHA-256("abc"), FIPS 180-2.
    let r = sha256(b"abc").unwrap();
    let h: String = r.iter().map(|x| format!("{x:02x}")).collect();
    assert_eq!(
        h,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn preguntar_por_el_tpm_no_falla_aunque_no_haya() {
    let t = info_tpm();
    assert_eq!(t.version.is_some(), t.codigo == 0);
    assert!(!t.describir().is_empty());
}
