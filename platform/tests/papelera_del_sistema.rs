//! Enviar a la papelera del sistema (set K de la fase 1, HU-1.26, `D-85`), de verdad: un
//! archivo y una carpeta van a la papelera de Windows, de macOS o de freedesktop.org; no
//! quedan en su sitio y están en la papelera con su contenido. Un enlace por el camino no se
//! sigue. Al terminar se sacan de la papelera del sistema (no se deja nada).

#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};

use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_platform::organizar::ErrorOrganizar;
use atmosphere_platform::papelera;

/// Saca de la papelera del sistema lo que se envió (y su `$I` o `.trashinfo`).
fn quitar_de_la_papelera(en_papelera: &Path) {
    let m = std::fs::symlink_metadata(en_papelera).unwrap();
    if m.is_dir() {
        std::fs::remove_dir_all(en_papelera).unwrap();
    } else {
        std::fs::remove_file(en_papelera).unwrap();
    }
    let nombre = en_papelera
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let dir = en_papelera.parent().unwrap();
    if let Some(resto) = nombre.strip_prefix("$R") {
        let _ = std::fs::remove_file(dir.join(format!("$I{resto}")));
    } else if dir.file_name().is_some_and(|n| n == "files") {
        let info = dir
            .parent()
            .unwrap()
            .join("info")
            .join(format!("{nombre}.trashinfo"));
        let _ = std::fs::remove_file(info);
    }
}

fn buscar(original: &Path) -> Option<PathBuf> {
    // En Windows el shell puede tardar un momento en escribir el `$I`.
    for _ in 0..40 {
        if let Some(p) = papelera::donde_esta(original) {
            return Some(p);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    None
}

#[test]
fn un_archivo_y_una_carpeta_van_a_la_papelera_del_sistema() {
    let dir = CarpetaDePrueba::nueva("papelera-sistema").unwrap();
    let raiz = dir.ruta().join("Compartida");
    let unico = format!(
        "{}-{}",
        std::process::id(),
        dir.ruta().display().to_string().len()
    );
    let archivo = format!("informe-{unico}.txt");
    let carpeta = format!("fotos-{unico}");
    std::fs::create_dir_all(raiz.join(&carpeta).join("2026")).unwrap();
    std::fs::write(raiz.join(&archivo), b"contenido del informe\n").unwrap();
    std::fs::write(raiz.join(&carpeta).join("2026/a.txt"), b"a\n").unwrap();

    println!("[1/3] «{archivo}» a la papelera del sistema");
    papelera::enviar(&raiz, &archivo).unwrap();
    assert!(!raiz.join(&archivo).exists(), "ya no está en su sitio");
    let p = buscar(&raiz.join(&archivo));
    if cfg!(any(windows, target_os = "linux")) {
        let p = p.expect("está en la papelera del sistema");
        assert_eq!(std::fs::read(&p).unwrap(), b"contenido del informe\n");
        println!("     ✓ en {}", p.display());
        quitar_de_la_papelera(&p);
    } else if let Some(p) = p {
        assert_eq!(std::fs::read(&p).unwrap(), b"contenido del informe\n");
        println!("     ✓ en {}", p.display());
        quitar_de_la_papelera(&p);
    }

    println!("[2/3] La carpeta «{carpeta}» entera, con lo de dentro");
    papelera::enviar(&raiz, &carpeta).unwrap();
    assert!(!raiz.join(&carpeta).exists());
    let p = buscar(&raiz.join(&carpeta));
    #[cfg(any(windows, target_os = "linux"))]
    assert!(p.is_some(), "la carpeta está en la papelera del sistema");
    if let Some(p) = p {
        assert_eq!(std::fs::read(p.join("2026/a.txt")).unwrap(), b"a\n");
        println!("     ✓ en {}", p.display());
        quitar_de_la_papelera(&p);
    }

    println!("[3/3] Lo que no existe, o un enlace por el camino, no se envía");
    assert!(matches!(
        papelera::enviar(&raiz, "no-existe.txt"),
        Err(ErrorOrganizar::NoEsta)
    ));
    #[cfg(unix)]
    {
        let fuera = dir.ruta().join("fuera");
        std::fs::create_dir_all(&fuera).unwrap();
        std::fs::write(fuera.join("secreto.txt"), b"x").unwrap();
        std::os::unix::fs::symlink(&fuera, raiz.join("enlace")).unwrap();
        assert!(matches!(
            papelera::enviar(&raiz, "enlace/secreto.txt"),
            Err(ErrorOrganizar::Enlace)
        ));
        assert!(fuera.join("secreto.txt").exists());
        println!("     ✓ «enlace/secreto.txt» no se toca");
    }
}

#[test]
fn borrar_del_todo_no_sigue_enlaces() {
    let dir = CarpetaDePrueba::nueva("papelera-del-todo").unwrap();
    let raiz = dir.ruta().join("Compartida");
    std::fs::create_dir_all(raiz.join("lote/sub")).unwrap();
    std::fs::write(raiz.join("lote/sub/a.txt"), b"a").unwrap();
    papelera::borrar_del_todo(&raiz, "lote").unwrap();
    assert!(!raiz.join("lote").exists());
    #[cfg(unix)]
    {
        let fuera = dir.ruta().join("fuera");
        std::fs::create_dir_all(&fuera).unwrap();
        std::fs::write(fuera.join("b.txt"), b"b").unwrap();
        std::os::unix::fs::symlink(&fuera, raiz.join("enlace")).unwrap();
        assert!(matches!(
            papelera::borrar_del_todo(&raiz, "enlace"),
            Err(ErrorOrganizar::Enlace)
        ));
        assert!(fuera.join("b.txt").exists());
    }
}
