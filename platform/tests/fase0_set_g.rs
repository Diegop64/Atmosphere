//! Batería del set G de la fase 0 (TT-0.06, macOS): claves en el Secure Enclave.
//!
//! Marcada `#[ignore]`: no corre con `cargo test`. Se lanza en el Mac así:
//!
//! ```text
//! cargo test --release -p atmosphere-platform --test fase0_set_g -- --ignored --nocapture --test-threads=1
//! ```
//!
//! Sin Secure Enclave, se salta y lo dice. Lo que necesita a una persona (reiniciar, Touch ID
//! aceptando y cancelando) se hace con `cargo run -p atmosphere-platform --example claves`.
//! Las medidas se guardan en `target/tt006-firmas-macos.md`.

#![cfg(target_os = "macos")]
#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::time::Instant;

use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_platform::claves::macos::{
    disponible, info, intentar_exportar_privada, ClaveEnclave, Dialogo, ErrorMac, Uso,
};
use atmosphere_platform::claves::{ErrorClaves, Tiempos};
use ring::rand::SystemRandom;
use ring::signature::{
    EcdsaKeyPair, KeyPair, UnparsedPublicKey, ECDSA_P256_SHA256_FIXED,
    ECDSA_P256_SHA256_FIXED_SIGNING,
};

/// Firmas de cada medida (el plan pide mil).
const N: usize = 1000;

fn apuntar(linea: &str) {
    println!("{linea}");
    let f = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("target")
        .join("tt006-firmas-macos.md");
    let mut t = std::fs::read_to_string(&f).unwrap_or_default();
    t.push_str(linea);
    t.push('\n');
    let _ = std::fs::write(f, t);
}

fn hay_enclave() -> bool {
    if !disponible() {
        println!("SALTADA: {}", info().describir());
    }
    disponible()
}

fn verifica_ring(publica: &[u8], mensaje: &[u8], firma: &[u8]) -> bool {
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, publica)
        .verify(mensaje, firma)
        .is_ok()
}

fn medir(n: usize, mut firmar: impl FnMut(&[u8])) -> Tiempos {
    let mut v = Vec::with_capacity(n);
    for i in 0..n {
        let m = format!("mensaje {i}");
        let t = Instant::now();
        firmar(m.as_bytes());
        v.push(t.elapsed());
    }
    Tiempos::de(v)
}

/// Verificaciones 1 y 3 en el Mac: crea en el Secure Enclave, firma, verifica fuera con
/// `ring` (como el otro equipo), rechaza alteraciones, no se exporta y se reabre.
#[test]
#[ignore = "prueba del set G: necesita Secure Enclave"]
fn tt006_mac_crea_firma_verifica_y_no_exporta() {
    if !hay_enclave() {
        return;
    }
    apuntar(&format!("\n## Secure Enclave ({})\n", info().describir()));
    let d = CarpetaDePrueba::nueva("bateria-se").unwrap();
    let ruta = d.join("identidad.se");
    let t = Instant::now();
    let c = ClaveEnclave::crear(&ruta, Uso::Identidad).unwrap();
    apuntar(&format!(
        "- Crear la clave en el Secure Enclave: {:.0} ms; archivo de {} bytes",
        t.elapsed().as_secs_f64() * 1000.0,
        std::fs::metadata(&ruta).unwrap().len()
    ));
    let p = c.publica();
    let f = c.firmar(b"TT-0.06").unwrap();
    assert!(verifica_ring(&p, b"TT-0.06", &f));
    let mut g = f;
    g[5] ^= 1;
    assert!(!verifica_ring(&p, b"TT-0.06", &g));
    assert!(!verifica_ring(&p, b"otro", &f));
    let i = intentar_exportar_privada().unwrap();
    assert!(!i.exportada, "se pudo exportar la clave privada");
    apuntar(&format!(
        "- Exportar la clave privada del Secure Enclave: negado ({})",
        i.detalle
    ));
    drop(c);
    let t = Instant::now();
    let c = ClaveEnclave::abrir(&ruta).unwrap();
    apuntar(&format!(
        "- Reabrir desde el archivo: {:.1} ms",
        t.elapsed().as_secs_f64() * 1000.0
    ));
    assert_eq!(c.publica(), p);
    assert!(verifica_ring(
        &p,
        b"de nuevo",
        &c.firmar(b"de nuevo").unwrap()
    ));
}

/// Verificación 5: tiempo por firma en el Secure Enclave y en memoria (`ring`, la clave de
/// operación de net).
#[test]
#[ignore = "prueba del set G: mil firmas en el Secure Enclave"]
fn tt006_mac_mil_firmas_en_cada_sitio() {
    if !hay_enclave() {
        return;
    }
    apuntar(&format!(
        "\n## Mil firmas en el Mac ({})\n",
        info().describir()
    ));
    let rng = SystemRandom::new();
    let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap();
    let mem =
        EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref(), &rng).unwrap();
    let pm = mem.public_key().as_ref().to_vec();
    let fm = mem.sign(&rng, b"x").unwrap();
    assert!(verifica_ring(&pm, b"x", fm.as_ref()));
    let tm = medir(N, |m| {
        mem.sign(&rng, m).unwrap();
    });
    apuntar(&format!("- Memoria (ring, clave de operación): {tm}"));

    let d = CarpetaDePrueba::nueva("bateria-se-medida").unwrap();
    let c = ClaveEnclave::crear(&d.join("medida.se"), Uso::Identidad).unwrap();
    let ts = medir(N, |m| {
        c.firmar(m).unwrap();
    });
    apuntar(&format!("- Secure Enclave (identidad): {ts}"));
    apuntar(&format!(
        "- Una firma en el Secure Enclave cuesta lo que {:.0} en memoria. 5000 propuestas: {:.1} s en el Secure Enclave, {:.3} s en memoria.",
        ts.media.as_secs_f64() / tm.media.as_secs_f64().max(1e-12),
        ts.media.as_secs_f64() * 5000.0,
        tm.media.as_secs_f64() * 5000.0
    ));
    // Lo que la arquitectura da por hecho (ESC-02): el chip es mucho más lento.
    assert!(
        ts.media > tm.media * 10,
        "el Secure Enclave no es tan lento como se esperaba: revisar ESC-02"
    );
}

/// SEC-11 repetido: cien intentos de firmar con la clave de administración sin permitir el
/// diálogo, con la clave recién creada y reabierta. Ninguno firma.
#[test]
#[ignore = "prueba del set G: clave de administración"]
fn tt006_mac_la_de_administracion_nunca_firma_sin_el_usuario() {
    if !hay_enclave() {
        return;
    }
    let d = CarpetaDePrueba::nueva("bateria-se-admin").unwrap();
    let ruta = d.join("administracion.se");
    let creada = ClaveEnclave::crear(&ruta, Uso::Administracion).unwrap();
    let mut negadas = 0;
    for i in 0..100 {
        // La mitad con la clave recién creada y la otra mitad reabierta del archivo.
        let reabierta;
        let c = if i % 2 == 0 {
            &creada
        } else {
            reabierta = ClaveEnclave::abrir(&ruta).unwrap();
            &reabierta
        };
        match c.firmar_con(format!("permiso {i}").as_bytes(), Dialogo::Prohibido) {
            Err(ErrorClaves::Mac(ErrorMac::SinInteraccion)) => negadas += 1,
            otro => panic!("intento {i}: se esperaba SinInteraccion y salió {otro:?}"),
        }
    }
    apuntar(&format!(
        "- Clave de administración sin permitir el diálogo: {negadas} de 100 intentos negados"
    ));
}
