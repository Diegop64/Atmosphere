//! HU-1.52: la ayuda de la app dice lo mismo que GUIA-CONCEPTOS.md.

#![allow(clippy::unwrap_used)]

use std::path::Path;

fn leer(ruta: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(ruta)).unwrap()
}

/// La fase en la que está la app: la ayuda solo cuenta lo que ya pasa (`D-82`).
const FASE: u32 = 1;

/// La tabla de «Qué se puede perder y qué no» y la del apartado 7, fila a fila y en orden.
#[test]
fn hu152_la_tabla_es_la_de_la_guia() {
    let guia = leer("../docs/GUIA-CONCEPTOS.md");
    let apartado = guia
        .split("\n## 7. ")
        .nth(1)
        .unwrap()
        .split("\n## ")
        .next()
        .unwrap();
    let (mut ahora, mut luego) = (Vec::new(), Vec::new());
    for l in apartado
        .lines()
        .filter(|l| l.starts_with("| ") && !l.starts_with("| Situación"))
    {
        let c: Vec<&str> = l.trim_matches('|').split('|').map(str::trim).collect();
        assert_eq!(c.len(), 3, "{l}");
        let (pierde, detalle) = c[1].split_once(' ').unwrap();
        let pierde = match pierde {
            "**Sí.**" => "Sí",
            "No." => "No",
            x => panic!("ni sí ni no: {x}"),
        };
        let fila = format!("  [\"{}\", \"{pierde}\", \"{detalle}\"],", c[0]);
        if c[2].parse::<u32>().unwrap() <= FASE {
            ahora.push(fila);
        } else {
            luego.push(c[0].to_string());
        }
    }
    let js = leer("ui/main.js");
    let tabla: Vec<&str> = js
        .split("const SE_PUEDE_PERDER = [\n")
        .nth(1)
        .unwrap()
        .split("\n];")
        .next()
        .unwrap()
        .lines()
        .collect();
    assert_eq!(tabla, ahora);
    assert!(ahora.len() >= 8 && !luego.is_empty());
    for x in luego {
        assert!(!js.contains(&x), "todavía no pasa: {x}");
    }
}

/// El menú abre las dos páginas, y se explican el freno y los archivos grandes.
#[test]
fn hu152_el_menu_y_lo_que_se_explica() {
    let js = leer("ui/main.js");
    for x in [
        "[\"Guía rápida\", \"\", () => abrirAyuda(\"guia\")]",
        "[\"Qué se puede perder y qué no\", \"\", () => abrirAyuda(\"perder\")]",
        "\"El freno de seguridad\"",
        "\"Las fotos, los vídeos y los archivos grandes\"",
    ] {
        assert!(js.contains(x), "falta {x}");
    }
    // Palabras de diseño que la interfaz no usa (INTERFAZ 1.2).
    let i = js.find("// ── Ayuda (HU-1.52").unwrap();
    let f = js[i..].find("\nfunction pintarEsteEquipo").unwrap();
    let ayuda = js[i..i + f].to_lowercase();
    for x in [
        "anfitrión",
        "miembro",
        "almacén",
        "catálogo",
        "hash",
        "ransomware",
    ] {
        assert!(!ayuda.contains(x), "«{x}» no es de la interfaz");
    }
}
