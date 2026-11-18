//! Batería del set E de la fase 0 (TT-0.06): claves en el TPM.
//!
//! Marcada `#[ignore]`: no corre con `cargo test` ni en la integración continua (los equipos
//! de GitHub no tienen TPM). Se lanza así:
//!
//! ```text
//! cargo test --release -p atmosphere-platform --test fase0_set_e -- --ignored --nocapture --test-threads=1
//! ```
//!
//! O con `.\pruebas -Modo Completas -Fase 0 -Set e`. Sin TPM 2.0, las pruebas del chip se
//! saltan y lo dicen. Lo que necesita a una persona (reiniciar, Windows Hello) se hace con
//! `cargo run -p atmosphere-platform --example claves`. Las medidas se guardan en
//! `target\tt006-firmas.md`.

#![cfg(windows)]
#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::time::Instant;

use atmosphere_platform::claves::windows::{
    info_tpm, sha256, verificar_p256, ClaveGuardada, ClaveMemoria,
};
use atmosphere_platform::claves::{Almacen, ErrorClaves, Tiempos};

/// Firmas de cada medida (el plan pide mil).
const N: usize = 1000;

fn nombre(t: &str) -> String {
    format!("Atmosphere-bateria-{t}-{}", std::process::id())
}

struct Limpieza(Almacen, String);
impl Drop for Limpieza {
    fn drop(&mut self) {
        if let Ok(c) = ClaveGuardada::abrir(self.0, &self.1) {
            let _ = c.borrar();
        }
    }
}

fn medir(n: usize, mut firmar: impl FnMut(&[u8; 32]) -> Result<[u8; 64], ErrorClaves>) -> Tiempos {
    let mut v = Vec::with_capacity(n);
    for i in 0..n {
        let r = sha256(format!("mensaje {i}").as_bytes()).unwrap();
        let t = Instant::now();
        firmar(&r).unwrap();
        v.push(t.elapsed());
    }
    Tiempos::de(v)
}

fn apuntar(linea: &str) {
    println!("{linea}");
    let f = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("target")
        .join("tt006-firmas.md");
    let mut t = std::fs::read_to_string(&f).unwrap_or_default();
    t.push_str(linea);
    t.push('\n');
    let _ = std::fs::write(f, t);
}

fn hay_tpm2() -> bool {
    let t = info_tpm();
    if !t.es_tpm2() {
        println!("SALTADA: {}", t.describir());
    }
    t.es_tpm2()
}

/// Verificaciones 1 y 3 en el chip: crea, firma, verifica fuera, rechaza alteraciones,
/// está en hardware y no se exporta.
#[test]
#[ignore = "prueba del set E: necesita TPM 2.0"]
fn tt006_tpm_crea_firma_verifica_y_no_exporta() {
    if !hay_tpm2() {
        return;
    }
    let n = nombre("tpm");
    let _l = Limpieza(Almacen::Tpm, n.clone());
    let t = Instant::now();
    let c = ClaveGuardada::crear(Almacen::Tpm, &n).unwrap();
    apuntar(&format!(
        "- Crear la clave en el TPM: {:.0} ms",
        t.elapsed().as_secs_f64() * 1000.0
    ));
    assert!(
        c.en_hardware().unwrap(),
        "el TPM dice que la clave no está en hardware"
    );
    let p = c.publica().unwrap();
    let r = sha256(b"TT-0.06").unwrap();
    let f = c.firmar(&r).unwrap();
    assert!(verificar_p256(&p, &r, &f).unwrap());
    let mut g = f;
    g[5] ^= 1;
    assert!(!verificar_p256(&p, &r, &g).unwrap());
    for i in c.intentar_exportar_privada() {
        assert!(
            i.resultado.is_err(),
            "{} se pudo exportar del TPM",
            i.formato
        );
        apuntar(&format!(
            "- Exportar la clave privada del TPM en {}: negado (0x{:08X})",
            i.formato,
            i.resultado.unwrap_err() as u32
        ));
    }
    drop(c);
    // Reabrir en el mismo proceso (el reinicio se prueba a mano con `claves usar`).
    let c = ClaveGuardada::abrir(Almacen::Tpm, &n).unwrap();
    assert_eq!(c.publica().unwrap(), p);
    assert!(verificar_p256(&p, &r, &c.firmar(&r).unwrap()).unwrap());
}

/// Verificación 5: tiempo por firma en el chip, en el almacén del sistema y en memoria.
#[test]
#[ignore = "prueba del set E: mil firmas en el TPM"]
fn tt006_mil_firmas_en_cada_sitio() {
    apuntar(&format!("\n## Mil firmas ({})\n", info_tpm().describir()));
    let mem = ClaveMemoria::generar().unwrap();
    let tm = medir(N, |r| mem.firmar(r));
    apuntar(&format!("- Memoria (clave de operación): {tm}"));

    let ns = nombre("sistema");
    let _ls = Limpieza(Almacen::Sistema, ns.clone());
    let s = ClaveGuardada::crear(Almacen::Sistema, &ns).unwrap();
    let ts = medir(N, |r| s.firmar(r));
    apuntar(&format!("- Almacén del sistema: {ts}"));

    if hay_tpm2() {
        let nt = nombre("tpm-medida");
        let _lt = Limpieza(Almacen::Tpm, nt.clone());
        let c = ClaveGuardada::crear(Almacen::Tpm, &nt).unwrap();
        let tt = medir(N, |r| c.firmar(r));
        apuntar(&format!("- TPM: {tt}"));
        apuntar(&format!(
            "- Una firma en el TPM cuesta lo que {:.0} en memoria. 5000 propuestas: {:.1} s en el TPM, {:.3} s en memoria.",
            tt.media.as_secs_f64() / tm.media.as_secs_f64().max(1e-12),
            tt.media.as_secs_f64() * 5000.0,
            tm.media.as_secs_f64() * 5000.0
        ));
        // Lo que la arquitectura da por hecho (ESC-02): el chip es mucho más lento.
        assert!(
            tt.media > tm.media * 10,
            "el TPM no es tan lento como se esperaba: revisar ESC-02"
        );
    }
}

/// Verificación 6 (parte automática): sin TPM, el plan B (almacén del sistema) da una clave
/// no exportable que firma y se reabre.
#[test]
#[ignore = "prueba del set E"]
fn tt006_sin_tpm_el_almacen_del_sistema_sirve_de_plan_b() {
    let n = nombre("planb");
    let _l = Limpieza(Almacen::Sistema, n.clone());
    let c = ClaveGuardada::crear(Almacen::Sistema, &n).unwrap();
    assert!(!c.en_hardware().unwrap_or(false));
    assert_eq!(c.politica_exportacion().unwrap(), 0);
    assert!(c
        .intentar_exportar_privada()
        .iter()
        .all(|i| i.resultado.is_err()));
    let r = sha256(b"plan B").unwrap();
    assert!(verificar_p256(&c.publica().unwrap(), &r, &c.firmar(&r).unwrap()).unwrap());
    apuntar("- Plan B sin TPM (almacén del sistema): crea, firma, verifica y no se exporta.");
}
