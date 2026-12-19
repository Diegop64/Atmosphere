//! La actividad de una carpeta (V-05, HU-1.36; set I de la fase 1): filtros y páginas sobre
//! un registro de verdad. Las entradas se escriben con [`registro::anotar`], la misma función
//! que usa el escritor, con las acciones y las marcas que pone cada historia.

#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use atmosphere_core::actividad::{Filtro, SIN_ESPACIO, TIPOS};
use atmosphere_core::db::rusqlite::Connection;
use atmosphere_core::espacio::{self, Lector, NuevoEspacio};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_core::registro::{self, Nueva};

const EQUIPO: [u8; 32] = [7u8; 32];
const DIA: i64 = 86_400_000;

struct Caso {
    _dir: CarpetaDePrueba,
    interna: PathBuf,
    space_id: [u8; 16],
    raiz_id: [u8; 16],
}

fn caso(nombre: &str) -> Caso {
    let dir = CarpetaDePrueba::nueva(nombre).unwrap();
    let raiz = dir.ruta().join("Datos");
    std::fs::create_dir_all(&raiz).unwrap();
    let c = espacio::crear(&NuevoEspacio {
        raiz: &raiz,
        nombre: "Datos",
        raiz_volumen: dir.ruta(),
        volumen_id: "v",
        raiz_fs_id: None,
        equipo: &EQUIPO,
        reglas: &[],
    })
    .unwrap();
    let d = Lector::abrir(&c.carpeta_interna).unwrap().datos().unwrap();
    Caso {
        _dir: dir,
        interna: c.carpeta_interna,
        space_id: d.space_id,
        raiz_id: d.raiz_file_id,
    }
}

impl Caso {
    fn anotar(&self, fecha: i64, accion: &str, file_id: [u8; 16], ruta: &str) {
        let c = Connection::open(self.interna.join("space.sqlite")).unwrap();
        let device_no: i64 = c
            .query_row("SELECT device_no FROM devices LIMIT 1", [], |r| r.get(0))
            .unwrap();
        registro::anotar(
            &c,
            &self.space_id,
            &Nueva {
                fecha,
                device_no,
                equipo: &EQUIPO,
                accion,
                file_id: Some(&file_id),
                ruta: Some(ruta),
                resultado: "aplicada",
                seq: Some(1),
            },
        )
        .unwrap();
    }

    fn pagina(&self, f: &Filtro) -> Vec<(String, String, Option<String>)> {
        Lector::abrir(&self.interna)
            .unwrap()
            .actividad(f, None, 1000)
            .unwrap()
            .entradas
            .into_iter()
            .map(|e| (e.tipo, e.elemento, e.marca))
            .collect()
    }
}

#[test]
fn cada_historia_sale_con_su_tipo_y_los_filtros_reducen() {
    let c = caso("actividad-tipos");
    let f = [1u8; 16];
    let t0 = 1_700_000_000_000i64;
    c.anotar(t0, "crear", c.raiz_id, "Datos");
    c.anotar(t0 + DIA, "crear", f, "docs/nota.txt");
    c.anotar(t0 + DIA, "nueva_version", f, "docs/nota.txt");
    c.anotar(t0 + 2 * DIA, "purgar", f, "docs/nota.txt (v1)");
    c.anotar(
        t0 + 2 * DIA,
        "purgar",
        f,
        "docs/plano.psd (v2, sobrescrita)",
    );
    c.anotar(t0 + 3 * DIA, "restaurar", f, "docs/nota.txt (v2 → v5)");
    c.anotar(t0 + 3 * DIA, "retirar", f, "node_modules");
    c.anotar(t0 + 4 * DIA, "restaurar", f, "node_modules");
    c.anotar(
        t0 + 5 * DIA,
        "nueva_version",
        f,
        &format!("otra/foto (1).jpg ({SIN_ESPACIO})"),
    );
    c.anotar(t0 + 5 * DIA, "nueva_version", f, "otra/foto (1).jpg");
    // HU-1.22: renombrar (misma carpeta, también la raíz) y mover.
    c.anotar(t0 + 5 * DIA, "mover", f, "docs/nota.txt → docs/apunte.txt");
    c.anotar(t0 + 5 * DIA, "mover", f, "raiz.txt → Raiz.txt");
    c.anotar(
        t0 + 5 * DIA,
        "mover",
        f,
        "docs/apunte.txt → archivo/apunte.txt",
    );
    c.anotar(t0 + 5 * DIA, "mover", f, "archivo/apunte.txt → apunte.txt");
    let todo = c.pagina(&Filtro::default());
    let tipos: Vec<&str> = todo.iter().map(|x| x.0.as_str()).collect();
    assert_eq!(
        tipos,
        [
            "movido",
            "movido",
            "renombrado",
            "renombrado",
            "version",
            "version_sin_copia",
            "incluida",
            "ignorada",
            "restauracion",
            "sobrescrita",
            "purgada",
            "version",
            "anadir",
            "compartir"
        ]
    );
    assert_eq!(todo[0].1, "apunte.txt");
    assert_eq!(
        todo[0].2.as_deref(),
        Some("archivo/apunte.txt"),
        "la ruta de antes"
    );
    assert_eq!(todo[4].1, "otra/foto (1).jpg");
    assert_eq!(todo[4].2, None);
    assert_eq!(todo[5].2.as_deref(), Some(SIN_ESPACIO));
    // Cada tipo filtra justo lo suyo.
    for t in TIPOS {
        let solo = c.pagina(&Filtro {
            tipos: vec![(*t).to_string()],
            ..Filtro::default()
        });
        assert_eq!(
            solo.len(),
            tipos.iter().filter(|x| *x == t).count(),
            "tipo {t}"
        );
        assert!(solo.iter().all(|x| x.0 == *t), "tipo {t}");
    }
    // Solo avisos.
    let avisos = c.pagina(&Filtro {
        solo_avisos: true,
        ..Filtro::default()
    });
    assert_eq!(avisos.len(), 2);
    // Fechas: del día 2 al 4 (sin incluir el 4).
    let fechas = c.pagina(&Filtro {
        desde_ms: Some(t0 + 2 * DIA),
        hasta_ms: Some(t0 + 4 * DIA),
        ..Filtro::default()
    });
    assert_eq!(fechas.len(), 4);
    // Carpeta: lo de «docs» (y no «docsx»), con marca o sin ella.
    c.anotar(t0 + 6 * DIA, "crear", f, "docsx/otro.txt");
    let docs = c.pagina(&Filtro {
        carpeta: "docs".into(),
        ..Filtro::default()
    });
    assert_eq!(docs.len(), 7, "{docs:?}");
    assert!(docs.iter().all(
        |x| x.1.starts_with("docs/") || x.2.as_deref().is_some_and(|m| m.starts_with("docs/"))
    ));
    // Lo que llegó a «archivo» moviéndolo también es de «archivo».
    let archivo = c.pagina(&Filtro {
        carpeta: "archivo".into(),
        ..Filtro::default()
    });
    assert_eq!(archivo.len(), 2, "{archivo:?}");
    let nm = c.pagina(&Filtro {
        carpeta: "node_modules/".into(),
        ..Filtro::default()
    });
    assert_eq!(nm.len(), 2, "la carpeta misma también");
    // Un tipo que no existe es un error, no «todo».
    assert!(Lector::abrir(&c.interna)
        .unwrap()
        .actividad(
            &Filtro {
                tipos: vec!["inventado".into()],
                ..Filtro::default()
            },
            None,
            10
        )
        .is_err());
}

#[test]
fn por_paginas_sin_repetir_ni_perder() {
    let c = caso("actividad-paginas");
    let f = [2u8; 16];
    for i in 0..450 {
        c.anotar(
            1_700_000_000_000 + i,
            "nueva_version",
            f,
            &format!("a{i}.txt"),
        );
    }
    let l = Lector::abrir(&c.interna).unwrap();
    let mut vistos = Vec::new();
    let mut antes = None;
    loop {
        let p = l.actividad(&Filtro::default(), antes, 200).unwrap();
        assert_eq!(p.total, 450);
        vistos.extend(p.entradas.iter().map(|e| e.log_id));
        match p.siguiente {
            Some(s) => antes = Some(s),
            None => break,
        }
    }
    let esperado: Vec<i64> = (1..=450).rev().collect();
    assert_eq!(vistos, esperado);
    // Con filtro, el total es el filtrado.
    let p = l
        .actividad(
            &Filtro {
                carpeta: "a1".into(),
                ..Filtro::default()
            },
            None,
            200,
        )
        .unwrap();
    assert_eq!(p.total, 0, "«a1» no es una carpeta de nadie");
}
