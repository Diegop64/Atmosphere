//! Tests rápidos de las claves en macOS (TT-0.06, set G). Usan el Secure Enclave de verdad y
//! no muestran ningún diálogo: lo de Touch ID aceptando o cancelando se prueba a mano con
//! `cargo run -p atmosphere-platform --example claves -- admin-firmar`.
//!
//! En un Mac sin Secure Enclave (Intel sin chip T2, máquina virtual) se saltan y lo dicen.
//! Cada test trabaja en su carpeta de `atm-pruebas/temporales/`, que se borra al terminar.

#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used)]

use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_platform::claves::macos::{
    disponible, info, intentar_exportar_privada, sha256, verificar_p256, ClaveEnclave, Dialogo,
    ErrorMac, Uso, MAX_BLOQUE, TAM_FIRMA, TAM_PUBLICA,
};
use atmosphere_platform::claves::ErrorClaves;

fn hay_enclave() -> bool {
    if !disponible() {
        println!("SALTADO: {}", info().describir());
    }
    disponible()
}

/// Verifica como lo hará el otro equipo: con `ring` y solo la clave pública (módulo net).
fn verifica_ring(publica: &[u8; TAM_PUBLICA], mensaje: &[u8], firma: &[u8]) -> bool {
    use ring::signature::{UnparsedPublicKey, ECDSA_P256_SHA256_FIXED};
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, publica)
        .verify(mensaje, firma)
        .is_ok()
}

#[test]
fn la_clave_de_identidad_firma_se_verifica_y_se_reabre() {
    if !hay_enclave() {
        return;
    }
    let d = CarpetaDePrueba::nueva("se-reabrir").unwrap();
    let ruta = d.join("identidad.se");
    let publica = {
        let c = ClaveEnclave::crear(&ruta, Uso::Identidad).unwrap();
        assert_eq!(c.uso(), Uso::Identidad);
        let p = c.publica();
        assert_eq!(p[0], 0x04);
        let f = c.firmar(b"hola").unwrap();
        assert!(verificar_p256(&p, b"hola", &f).unwrap());
        assert!(verifica_ring(&p, b"hola", &f), "ring no acepta la firma");
        p
    };
    // Otra vez, como tras reiniciar: misma clave pública y firma válida.
    let c = ClaveEnclave::abrir(&ruta).unwrap();
    assert_eq!(c.publica(), publica);
    assert_eq!(c.uso(), Uso::Identidad);
    let f = c.firmar(b"otra vez").unwrap();
    assert!(verifica_ring(&publica, b"otra vez", &f));
    // La de identidad firma también sin permitir diálogos: no exige presencia.
    let g = c.firmar_con(b"sin dialogo", Dialogo::Prohibido).unwrap();
    assert!(verifica_ring(&publica, b"sin dialogo", &g));
    c.borrar().unwrap();
    assert!(matches!(
        ClaveEnclave::abrir(&ruta),
        Err(ErrorClaves::NoExiste(_))
    ));
}

#[test]
fn crear_donde_ya_hay_una_clave_no_la_pisa() {
    if !hay_enclave() {
        return;
    }
    let d = CarpetaDePrueba::nueva("se-existe").unwrap();
    let ruta = d.join("identidad.se");
    let p = ClaveEnclave::crear(&ruta, Uso::Identidad)
        .unwrap()
        .publica();
    assert!(matches!(
        ClaveEnclave::crear(&ruta, Uso::Identidad),
        Err(ErrorClaves::Mac(ErrorMac::YaExiste(_)))
    ));
    assert_eq!(ClaveEnclave::abrir(&ruta).unwrap().publica(), p);
}

#[test]
fn cada_clave_es_distinta_y_ecdsa_es_aleatorio() {
    if !hay_enclave() {
        return;
    }
    let d = CarpetaDePrueba::nueva("se-distintas").unwrap();
    let a = ClaveEnclave::crear(&d.join("a.se"), Uso::Identidad).unwrap();
    let b = ClaveEnclave::crear(&d.join("b.se"), Uso::Identidad).unwrap();
    assert_ne!(a.publica(), b.publica());
    let f = a.firmar(b"x").unwrap();
    let g = a.firmar(b"x").unwrap();
    assert_ne!(f, g);
    assert!(verifica_ring(&a.publica(), b"x", &f));
    assert!(verifica_ring(&a.publica(), b"x", &g));
}

/// Cubre: ARQ 9.2 (la clave no puede salir del equipo). CryptoKit no tiene ninguna función
/// para sacar la clave privada de una clave del Secure Enclave; la general de
/// Security.framework se niega. El archivo solo lo puede leer el usuario (0600).
#[test]
fn la_clave_privada_no_se_puede_exportar() {
    if !hay_enclave() {
        return;
    }
    let i = intentar_exportar_privada().unwrap();
    assert!(!i.exportada, "el Secure Enclave entregó una clave privada");
    println!("Exportar: negado ({})", i.detalle);

    use std::os::unix::fs::PermissionsExt;
    let d = CarpetaDePrueba::nueva("se-permisos").unwrap();
    let ruta = d.join("identidad.se");
    let _c = ClaveEnclave::crear(&ruta, Uso::Identidad).unwrap();
    let modo = std::fs::metadata(&ruta).unwrap().permissions().mode() & 0o777;
    assert_eq!(modo, 0o600, "permisos del archivo de la clave: {modo:o}");
}

/// Variantes estropeadas de un archivo de clave: bytes del bloque alterados, cortes, tamaño
/// excesivo y cabecera cambiada.
fn variantes(original: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut v: Vec<(String, Vec<u8>)> = Vec::new();
    for i in [8, 9, 16, original.len() / 2, original.len() - 1] {
        let mut x = original.to_vec();
        x[i] ^= 0x01;
        v.push((format!("byte {i} alterado"), x));
    }
    v.push((
        "cortado a la mitad".into(),
        original[..original.len() / 2].to_vec(),
    ));
    v.push((
        "sin el último byte".into(),
        original[..original.len() - 1].to_vec(),
    ));
    v.push(("solo la cabecera".into(), original[..8].to_vec()));
    v.push(("vacío".into(), Vec::new()));
    let mut grande = original.to_vec();
    grande.resize(8 + MAX_BLOQUE + 100, 0);
    v.push(("demasiado grande".into(), grande));
    let mut otro_uso = original.to_vec();
    otro_uso[6] = 9;
    v.push(("uso desconocido".into(), otro_uso));
    v
}

/// Cubre: ARQ 9.2 y SEC-21. Un archivo de clave alterado, cortado o con otra cabecera no se
/// convierte en otra clave: o no abre, o no firma, o sigue siendo exactamente la misma clave.
#[test]
fn un_archivo_de_clave_alterado_no_da_otra_clave() {
    if !hay_enclave() {
        return;
    }
    let d = CarpetaDePrueba::nueva("se-alterado").unwrap();
    let ruta = d.join("identidad.se");
    let publica = ClaveEnclave::crear(&ruta, Uso::Identidad)
        .unwrap()
        .publica();
    let original = std::fs::read(&ruta).unwrap();

    let mut rechazadas = 0;
    let lista = variantes(&original);
    let total = lista.len();
    for (que, datos) in lista {
        let r = d.join("variante.se");
        std::fs::write(&r, &datos).unwrap();
        match ClaveEnclave::abrir(&r) {
            Err(_) => rechazadas += 1,
            Ok(c) => {
                assert_eq!(c.publica(), publica, "{que}: abrió con otra clave pública");
                match c.firmar_con(b"x", Dialogo::Prohibido) {
                    Err(_) => rechazadas += 1,
                    Ok(f) => assert!(
                        verifica_ring(&publica, b"x", &f),
                        "{que}: firmó, pero no con la clave original"
                    ),
                }
            }
        }
        std::fs::remove_file(&r).unwrap();
    }
    println!("Archivos estropeados rechazados: {rechazadas} de {total}");
    // El original sigue valiendo.
    let c = ClaveEnclave::abrir(&ruta).unwrap();
    assert!(verifica_ring(&publica, b"y", &c.firmar(b"y").unwrap()));
}

/// Cubre: SEC-21. Una firma P-256 alterada, de otro texto, de otra clave o cortada no se acepta.
#[test]
fn una_firma_alterada_o_ajena_se_rechaza() {
    if !hay_enclave() {
        return;
    }
    let d = CarpetaDePrueba::nueva("se-firma").unwrap();
    let c = ClaveEnclave::crear(&d.join("a.se"), Uso::Identidad).unwrap();
    let otra = ClaveEnclave::crear(&d.join("b.se"), Uso::Identidad).unwrap();
    let p = c.publica();
    let f = c.firmar(b"propuesta 1").unwrap();
    assert!(verificar_p256(&p, b"propuesta 1", &f).unwrap());
    for i in [0, 31, 32, TAM_FIRMA - 1] {
        let mut g = f;
        g[i] ^= 0x80;
        assert!(
            !verificar_p256(&p, b"propuesta 1", &g).unwrap(),
            "byte {i} alterado aceptado"
        );
        assert!(!verifica_ring(&p, b"propuesta 1", &g));
    }
    assert!(!verificar_p256(&p, b"propuesta 2", &f).unwrap());
    assert!(!verificar_p256(&otra.publica(), b"propuesta 1", &f).unwrap());
    // Firma de tamaño incorrecto: no válida o error, nunca aceptada.
    assert!(!verificar_p256(&p, b"propuesta 1", &f[..63]).unwrap_or(false));
    assert!(!verificar_p256(&p, b"propuesta 1", &[f.as_slice(), &[0]].concat()).unwrap_or(false));
    assert!(!verificar_p256(&p, b"propuesta 1", &[0u8; TAM_FIRMA]).unwrap_or(false));
}

/// Cubre: SEC-21. Una clave pública mal formada da error, no se acepta ni rompe nada.
#[test]
fn una_clave_publica_mal_formada_da_error() {
    let mut fuera_de_la_curva = vec![0x04u8];
    fuera_de_la_curva.extend([0x01u8; 64]);
    for basura in [
        vec![],
        vec![0u8; 10],
        vec![0xFFu8; TAM_PUBLICA],
        vec![0x04u8; TAM_PUBLICA + 1],
        fuera_de_la_curva,
    ] {
        assert!(
            verificar_p256(&basura, b"x", &[0u8; TAM_FIRMA]).is_err(),
            "aceptada una clave pública de {} bytes",
            basura.len()
        );
    }
}

/// Cubre: SEC-11. La clave de administración no firma sin el usuario: si no se puede
/// mostrar el diálogo de Touch ID o de la contraseña, la firma falla, también tras reabrirla.
/// Ver su clave pública no pide nada.
#[test]
fn la_clave_de_administracion_no_firma_sin_el_usuario() {
    if !hay_enclave() {
        return;
    }
    let d = CarpetaDePrueba::nueva("se-admin").unwrap();
    let ruta = d.join("administracion.se");
    let c = ClaveEnclave::crear(&ruta, Uso::Administracion).unwrap();
    assert_eq!(c.publica()[0], 0x04);
    for _ in 0..3 {
        assert!(
            matches!(
                c.firmar_con(b"emparejar con X", Dialogo::Prohibido),
                Err(ErrorClaves::Mac(ErrorMac::SinInteraccion))
            ),
            "la clave de administración firmó sin el usuario"
        );
    }
    let c = ClaveEnclave::abrir(&ruta).unwrap();
    assert_eq!(c.uso(), Uso::Administracion);
    assert!(matches!(
        c.firmar_con(b"emparejar con X", Dialogo::Prohibido),
        Err(ErrorClaves::Mac(ErrorMac::SinInteraccion))
    ));
    // Estropear el archivo tampoco da una clave que firme sin el usuario.
    let original = std::fs::read(&ruta).unwrap();
    for (que, datos) in variantes(&original) {
        let r = d.join("variante.se");
        std::fs::write(&r, &datos).unwrap();
        if let Ok(c) = ClaveEnclave::abrir(&r) {
            assert!(
                c.firmar_con(b"emparejar con X", Dialogo::Prohibido)
                    .is_err(),
                "{que}: la clave de administración estropeada firmó sin el usuario"
            );
        }
        std::fs::remove_file(&r).unwrap();
    }
}

/// Cubre: SEC-11. Cambiar a mano el uso guardado en el archivo (administración →
/// identidad) no quita la presencia: la exige el Secure Enclave, no el archivo.
#[test]
fn cambiar_el_uso_en_el_archivo_no_quita_la_presencia() {
    if !hay_enclave() {
        return;
    }
    let d = CarpetaDePrueba::nueva("se-uso").unwrap();
    let ruta = d.join("administracion.se");
    let _c = ClaveEnclave::crear(&ruta, Uso::Administracion).unwrap();
    let mut datos = std::fs::read(&ruta).unwrap();
    assert_eq!(datos[6], 1);
    datos[6] = 0;
    let falsa = d.join("falsa-identidad.se");
    std::fs::write(&falsa, &datos).unwrap();
    let c = ClaveEnclave::abrir(&falsa).unwrap();
    assert_eq!(c.uso(), Uso::Identidad);
    assert!(matches!(
        c.firmar_con(b"emparejar con X", Dialogo::Prohibido),
        Err(ErrorClaves::Mac(ErrorMac::SinInteraccion))
    ));
}

#[test]
fn sha256_coincide_con_el_vector_conocido() {
    // SHA-256("abc"), FIPS 180-2.
    let h: String = sha256(b"abc").iter().map(|x| format!("{x:02x}")).collect();
    assert_eq!(
        h,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn preguntar_por_el_equipo_no_falla_ni_pide_nada() {
    let i = info();
    assert_eq!(i.secure_enclave, disponible());
    // Si hay Touch ID con huellas, también se puede identificar el usuario.
    assert!(!i.touch_id || i.presencia);
    assert!(!i.describir().is_empty());
}
