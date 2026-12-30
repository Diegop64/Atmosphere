//! Buscar por nombre sobre una carpeta de verdad (set R, HU-1.45; ARQ 6.14, `D-95`).

#![allow(clippy::unwrap_used)]

mod caso;

use std::time::Instant;

use atmosphere_core::buscar::{Consulta, Resultado};
use atmosphere_core::db::rusqlite::{params, Connection};
use atmosphere_core::espacio::Lector;
use caso::Caso;

fn buscar(l: &Lector, donde: &[u8; 16], que: &str) -> Vec<String> {
    let r = l
        .buscar(donde, &Consulta::nueva(que).unwrap(), 0, 1000)
        .unwrap();
    assert_eq!(r.total, r.encontrados.len() as u64);
    rutas(&r)
}

fn rutas(r: &Resultado) -> Vec<String> {
    r.encontrados
        .iter()
        .map(|e| {
            if e.ubicacion.is_empty() {
                e.elemento.nombre.clone()
            } else {
                format!("{}/{}", e.ubicacion, e.elemento.nombre)
            }
        })
        .collect()
}

fn texto(s: &str) -> Vec<u8> {
    s.as_bytes().to_vec()
}

#[test]
fn hu145_en_la_carpeta_y_lo_de_dentro_sin_papelera() {
    let c = Caso::nuevo(
        "buscar",
        &[
            ("Informe.md", texto("a")),
            ("docs/informe 2025.txt", texto("b")),
            ("docs/2026/Informe final.txt", texto("c")),
            ("docs/2026/informes/nota.txt", texto("d")),
            ("otros/informe.txt", texto("e")),
            ("viejo/informe viejo.txt", texto("f")),
            ("Árbol/año.txt", texto("g")),
        ],
    );
    let l = c.lector();
    let raiz = l.datos().unwrap().raiz_file_id;
    assert_eq!(
        buscar(&l, &raiz, "INFORME"),
        [
            // El nombre entero; después, los que empiezan así.
            "Informe.md",
            "otros/informe.txt",
            "docs/informe 2025.txt",
            "docs/2026/Informe final.txt",
            "viejo/informe viejo.txt",
            "docs/2026/informes",
        ]
    );
    let docs = c.id("docs");
    assert_eq!(
        buscar(&l, &docs, "informe"),
        [
            "docs/informe 2025.txt",
            "docs/2026/Informe final.txt",
            "docs/2026/informes",
        ]
    );
    // La carpeta donde se busca no se encuentra a sí misma.
    assert!(buscar(&l, &docs, "docs").is_empty());
    assert_eq!(buscar(&l, &raiz, "docs"), ["docs"]);
    // Solo el nombre, no el de las carpetas de encima.
    assert!(buscar(&l, &raiz, "docs nota").is_empty());
    assert_eq!(buscar(&l, &raiz, "arbol"), ["Árbol"]);
    assert_eq!(buscar(&l, &raiz, "ano"), ["Árbol/año.txt"]);

    // Una carpeta en la papelera esconde lo suyo, aunque dentro no esté marcado.
    std::fs::remove_dir_all(c.raiz.join("viejo")).unwrap();
    c.aplicar(&["viejo"]);
    let l = c.lector();
    assert!(!buscar(&l, &raiz, "informe").contains(&"viejo/informe viejo.txt".to_string()));
    assert!(buscar(&l, &raiz, "viejo").is_empty());
}

#[test]
fn hu145_por_paginas_salen_todos_una_vez() {
    let nombres: Vec<String> = (0..350)
        .map(|k| format!("c{}/foto {k:03}.txt", k % 7))
        .collect();
    let archivos: Vec<(&str, Vec<u8>)> = nombres.iter().map(|n| (n.as_str(), texto(n))).collect();
    let c = Caso::nuevo("buscar-paginas", &archivos);
    let l = c.lector();
    let raiz = l.datos().unwrap().raiz_file_id;
    let q = Consulta::nueva("foto").unwrap();
    let mut todas = Vec::new();
    for desde in (0..).step_by(60) {
        let r = l.buscar(&raiz, &q, desde, 60).unwrap();
        assert_eq!(r.total, 350);
        if r.encontrados.is_empty() {
            break;
        }
        todas.extend(rutas(&r));
    }
    assert_eq!(todas, buscar(&l, &raiz, "foto"));
    let mut esperadas = nombres.clone();
    esperadas.sort_by_key(|n| n.split_once('/').unwrap().1.to_string());
    assert_eq!(todas, esperadas);
}

/// Lo que cuesta según lo grande que sea la carpeta.
#[test]
#[ignore = "medida: cargo test --release -p atmosphere-core --test buscar -- --ignored --nocapture"]
fn medida_segun_el_tamano_de_la_carpeta() {
    let c = Caso::nuevo("buscar-medida", &[("a.txt", texto("a"))]);
    let raiz = c.lector().datos().unwrap().raiz_file_id;
    let mut conn = Connection::open(c.interna.join("space.sqlite")).unwrap();
    let mut k = 0u64;
    for hasta in [100_000u64, 500_000] {
        let tx = conn.transaction().unwrap();
        let mut carpeta = raiz;
        while k < hasta {
            let mut id = [7u8; 16];
            id[..8].copy_from_slice(&k.to_be_bytes());
            let es_carpeta = k.is_multiple_of(100);
            let nombre = if es_carpeta {
                format!("carpeta {k}")
            } else {
                format!("Fotografía número {k} del año.jpg")
            };
            tx.execute(
                "INSERT INTO entries (file_id, parent_id, name, name_key, kind, current_version_id,
                                      created_seq, changed_seq)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, 1)",
                params![
                    &id[..],
                    &(if es_carpeta { raiz } else { carpeta })[..],
                    nombre,
                    atmosphere_core::nombres::clave(&nombre),
                    if es_carpeta { "carpeta" } else { "archivo" },
                    (!es_carpeta).then_some(1)
                ],
            )
            .unwrap();
            if es_carpeta {
                carpeta = id;
            }
            k += 1;
        }
        tx.commit().unwrap();
        let l = c.lector();
        for que in ["fotografia", "99", "ano numero 77", "nada de esto"] {
            let t = Instant::now();
            let r = l
                .buscar(&raiz, &Consulta::nueva(que).unwrap(), 0, 200)
                .unwrap();
            println!(
                "{hasta:>7} elementos · «{que}»: {:>6} resultados en {:>6.1} ms",
                r.total,
                t.elapsed().as_secs_f64() * 1000.0
            );
        }
    }
}
