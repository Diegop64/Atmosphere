//! El límite de longitud de un nombre en el sistema de archivos de este equipo (set J de la
//! fase 1, HU-1.24; `docs/FASES-DESARROLLO.md`, tabla de límites; `D-84`).
//!
//! Atmosphere da por válido un nombre de hasta **255 bytes en UTF-8 y 255 unidades UTF-16**
//! (`atmosphere_core::nombres`): lo más estricto de NTFS (255 UTF-16), APFS y ext4 (255
//! bytes). Este test lo comprueba de verdad en el disco donde se ejecuta:
//!
//! 1. Todo nombre que Atmosphere da por válido, con caracteres de 1, 2, 3 y 4 bytes, se puede
//!    crear (y leer con el mismo nombre).
//! 2. Uno de 256 caracteres ASCII no se puede crear en ningún sistema.
//! 3. Lo que hay entre medias (128 «ñ»: 256 bytes, 128 UTF-16) se mide y se dice: NTFS lo
//!    admite; APFS y ext4, no.
//!
//! En el PC lo lanza `.\pruebas`; en el Mac:
//!
//! ```text
//! cargo test -p atmosphere-platform --test limite_de_nombres -- --nocapture
//! ```

#![allow(clippy::unwrap_used)]

use atmosphere_core::nombres;
use atmosphere_core::pruebas::CarpetaDePrueba;

fn crear(dir: &std::path::Path, nombre: &str) -> Result<(), std::io::Error> {
    let p = dir.join(nombre);
    std::fs::write(&p, b"x")?;
    // Con el mismo nombre se lee, y está en la lista de la carpeta tal cual.
    assert_eq!(std::fs::read(&p)?, b"x");
    let esta = std::fs::read_dir(dir)?
        .flatten()
        .any(|e| e.file_name().to_string_lossy().nfc_igual(nombre));
    assert!(
        esta,
        "«{}…» no aparece en la carpeta",
        nombre.chars().take(12).collect::<String>()
    );
    std::fs::remove_file(&p)?;
    Ok(())
}

/// APFS guarda el nombre tal cual, pero por si acaso se compara en NFC.
trait NfcIgual {
    fn nfc_igual(&self, otro: &str) -> bool;
}

impl NfcIgual for std::borrow::Cow<'_, str> {
    fn nfc_igual(&self, otro: &str) -> bool {
        nombres::nfc(self) == nombres::nfc(otro)
    }
}

fn medir(nombre: &str) -> String {
    format!(
        "{} caracteres, {} bytes UTF-8, {} UTF-16",
        nombre.chars().count(),
        nombre.len(),
        nombre.encode_utf16().count()
    )
}

#[test]
fn los_nombres_que_atmosphere_da_por_validos_se_pueden_crear() {
    let d = CarpetaDePrueba::nueva("limite-de-nombres").unwrap();
    let dir = d.ruta();
    println!();
    println!("Límite de nombres en {}", dir.display());
    let validos = [
        ("255 ASCII", "a".repeat(251) + ".txt"),
        ("125 «ñ» (2 bytes) + «a.txt»", "ñ".repeat(125) + "a.txt"),
        ("85 «€» (3 bytes)", "€".repeat(85)),
        ("63 «😀» (4 bytes) + 3", "😀".repeat(63) + "abc"),
    ];
    println!("[1] Nombres que Atmosphere da por válidos (como mucho 255 bytes y 255 UTF-16):");
    for (que, n) in &validos {
        assert_eq!(
            nombres::motivo(n),
            None,
            "{que}: Atmosphere lo da por válido"
        );
        assert!(n.len() <= 255);
        crear(dir, n).unwrap_or_else(|e| panic!("{que} ({}): {e}", medir(n)));
        println!("     ✓ {que}: {} — se crea y se lee", medir(n));
    }
    println!("[2] Uno de 256 ASCII no se puede crear en ningún sistema:");
    let largo = "a".repeat(252) + ".txt";
    assert_eq!(nombres::motivo(&largo), Some(nombres::Motivo::Largo));
    let r = crear(dir, &largo);
    assert!(r.is_err(), "256 ASCII se ha podido crear");
    println!("     ✓ 256 ASCII: no se puede ({})", r.unwrap_err());
    println!("[3] Entre medias: 128 «ñ» (256 bytes, 128 UTF-16):");
    let medio = "ñ".repeat(128);
    assert_eq!(nombres::motivo(&medio), Some(nombres::Motivo::Largo));
    match crear(dir, &medio) {
        Ok(()) => println!(
            "     · este sistema lo admite (cuenta UTF-16, como NTFS); Atmosphere igualmente lo marca como largo, por los demás"
        ),
        Err(e) => println!(
            "     · este sistema no lo admite (cuenta bytes, como APFS y ext4): {e}"
        ),
    }
    println!("     ✓ el límite de 255 vale en este sistema");
}
