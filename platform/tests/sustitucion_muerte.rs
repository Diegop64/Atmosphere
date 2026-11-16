//! TT-0.03: matar el proceso a mitad de una sustitución deja el archivo antiguo o el nuevo,
//! nunca uno parcial.
//!
//! El test se relanza a sí mismo como proceso hijo: `hijo_sustituir` solo hace algo cuando
//! lo llama el otro test con la variable de entorno puesta.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use atmosphere_platform::sustitucion::muerte;

const VAR_DESTINO: &str = "ATM_PRUEBA_HIJO_DESTINO";
const VAR_DESDE: &str = "ATM_PRUEBA_HIJO_DESDE";
const BASE: usize = 256 * 1024;

#[test]
fn hijo_sustituir() {
    let (Ok(destino), Ok(desde)) = (std::env::var(VAR_DESTINO), std::env::var(VAR_DESDE)) else {
        return; // ejecución normal de los tests: no hace nada
    };
    let desde: u64 = desde.parse().unwrap();
    muerte::hijo(&PathBuf::from(destino), desde, BASE).unwrap();
}

#[test]
fn matar_a_mitad_deja_siempre_una_version_completa() {
    // Se borra sola al terminar, aunque el test falle.
    let carpeta = atmosphere_core::pruebas::CarpetaDePrueba::nueva("muerte").unwrap();
    let destino = carpeta.join("archivo.bin");
    let exe = std::env::current_exe().unwrap();

    let inf = muerte::bucle(
        &destino,
        40,
        BASE,
        Duration::from_millis(5),
        Duration::from_millis(80),
        |desde| {
            Command::new(&exe)
                .args(["hijo_sustituir", "--exact", "--test-threads=1"])
                .env(VAR_DESTINO, &destino)
                .env(VAR_DESDE, desde.to_string())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
        },
    )
    .unwrap();

    assert_eq!(inf.fallos, 0, "{:?}", inf.detalle_fallos);
    assert_eq!(inf.completas, 40);
    // Si el hijo nunca llega a sustituir, la prueba no prueba nada.
    assert!(
        inf.avanzo > 0,
        "el hijo no llegó a sustituir nunca: {inf:?}"
    );
}
