//! Se va la luz con cosas confirmadas sin esperar al disco (set Q de la fase 1, HU-1.44,
//! `D-94`). Lo que Windows no llegó a escribir es el final del diario de la base; los archivos
//! de la carpeta compartida, los paquetes y los enlaces sí están. Se simula de la peor manera:
//! la base vuelve entera a como estaba antes y todo lo demás se queda como quedó.

#![allow(clippy::unwrap_used)]

mod caso;

use std::path::Path;

use atmosphere_core::almacen::Almacen;
use atmosphere_core::cola::Cola;
use atmosphere_core::reconciliar;

use caso::*;

fn copiar_base(interna: &Path, a: &Path) {
    std::fs::create_dir_all(a).unwrap();
    for f in ["space.sqlite", "space.sqlite-wal"] {
        let _ = std::fs::remove_file(a.join(f));
        if interna.join(f).exists() {
            std::fs::copy(interna.join(f), a.join(f)).unwrap();
        }
    }
}

/// La luz vuelve: la base, como en la copia; lo demás, como está.
fn volver(c: &mut Caso, copia: &Path) {
    c.cola = None;
    for f in ["space.sqlite", "space.sqlite-wal", "space.sqlite-shm"] {
        let _ = std::fs::remove_file(c.interna.join(f));
    }
    for f in ["space.sqlite", "space.sqlite-wal"] {
        if copia.join(f).exists() {
            std::fs::copy(copia.join(f), c.interna.join(f)).unwrap();
        }
    }
    c.cola = Some(Cola::abrir(&c.interna, EQUIPO).unwrap());
}

/// Lo que hace la app al abrir: leer la carpeta entera y mirar lo que no cuadra.
fn al_abrir(c: &Caso) -> usize {
    let mut todo = Vec::new();
    recorrer(&c.raiz, "", &[], &mut todo);
    let rutas = reconciliar::comparar_con_disco(c.lector().conexion(), &todo).unwrap();
    let r: Vec<&str> = rutas.iter().map(String::as_str).collect();
    c.aplicar(&r);
    c.preparar();
    r.len()
}

/// El contenido de cada versión de un archivo, de la primera a la última, desde el almacén.
fn versiones(c: &Caso, ruta: &str) -> Vec<Vec<u8>> {
    let id = c.id(ruta);
    let l = c.lector();
    let mut st = l
        .conexion()
        .prepare(
            "SELECT content_hash, storage FROM versions WHERE file_id = ?1 ORDER BY version_no",
        )
        .unwrap();
    let filas: Vec<(Vec<u8>, String)> = st
        .query_map([&id[..]], |f| Ok((f.get(0)?, f.get(1)?)))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let mut alm = Almacen::para_leer(&c.interna).unwrap();
    filas
        .into_iter()
        .map(|(h, s)| {
            alm.contenido(&h.try_into().unwrap(), &s)
                .unwrap_or_else(|e| panic!("{ruta} ({s}): {e:?}"))
        })
        .collect()
}

/// Un documento: se guarda entero, con un enlace en `whole\` (las fotos no llevan copia).
fn documento() -> Vec<u8> {
    let mut v = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    v.extend((0..12_000u32).map(|i| (i * 31 % 251) as u8));
    v
}

fn texto(k: usize) -> Vec<u8> {
    format!("archivo {k}\n").repeat(200 + k).into_bytes()
}

#[test]
fn al_volver_la_luz_se_recupera_lo_que_sigue_en_el_disco() {
    paso(
        1,
        5,
        "Una carpeta con su historial; la base de este momento llega al disco",
    );
    let mut c = Caso::nuevo(
        "corte",
        &[("plan.txt", b"uno\n".to_vec()), ("foto.jpg", jpeg(9000, 1))],
    );
    c.cambiar("plan.txt", b"uno\ndos\n");
    let id = c.id("plan.txt");
    let copia = c.raiz.parent().unwrap().join("copia");
    copiar_base(&c.interna, &copia);
    let antes = c.seq();

    paso(
        2,
        5,
        "Entran 120 archivos con su historial y se renombra uno; se va la luz",
    );
    let mut rutas = vec!["zip".to_string()];
    for k in 0..120 {
        let r = format!("zip/a{k:03}.txt");
        escribir(&c.raiz, &r, &texto(k));
        rutas.push(r);
    }
    escribir(&c.raiz, "zip/guia.pdf", &documento());
    rutas.push("zip/guia.pdf".into());
    c.aplicar(&rutas.iter().map(String::as_str).collect::<Vec<_>>());
    c.mover("plan.txt", "plan final.txt");
    assert!(c.seq() > antes);
    volver(&mut c, &copia);
    assert_eq!(c.seq(), antes);
    assert!(c.lector().id_de_ruta("zip").unwrap().is_none());

    paso(3, 5, "Al abrir se vuelve a leer del disco: los nuevos entran y el renombrado conserva su historial");
    assert!(al_abrir(&c) > 0);
    assert_eq!(c.id("plan final.txt"), id);
    assert_eq!(
        versiones(&c, "plan final.txt"),
        [b"uno\n".to_vec(), b"uno\ndos\n".to_vec()]
    );
    for k in 0..120 {
        assert_eq!(versiones(&c, &format!("zip/a{k:03}.txt")), [texto(k)]);
    }
    assert_eq!(versiones(&c, "zip/guia.pdf"), [documento()]);

    paso(
        4,
        5,
        "Lo siguiente se guarda bien y no queda nada por mirar",
    );
    c.cambiar("zip/a000.txt", b"cambiado\n");
    assert_eq!(
        versiones(&c, "zip/a000.txt"),
        [texto(0), b"cambiado\n".to_vec()]
    );
    assert_eq!(al_abrir(&c), 0);
    c.registro_correcto();

    paso(5, 5, "Los paquetes, comprobados bloque a bloque");
    c.cola = None;
    let (mut alm, _) = Almacen::abrir_espacio(&c.interna).unwrap();
    let v = alm.verificar().unwrap();
    assert!(v.bloques_danados.is_empty(), "{:?}", v.bloques_danados);
}

/// El índice pierde hasta la existencia del primer paquete: su número se vuelve a usar y el
/// archivo que quedó, quizá a medias, no se mezcla con lo nuevo.
#[test]
fn un_paquete_que_el_indice_perdio_no_se_mezcla() {
    let mut c = Caso::nuevo("corte-paquete", &[("foto.jpg", jpeg(5000, 3))]);
    let copia = c.raiz.parent().unwrap().join("copia");
    copiar_base(&c.interna, &copia);
    for k in 0..30 {
        escribir(&c.raiz, &format!("t{k}.txt"), &texto(k));
    }
    let rutas: Vec<String> = (0..30).map(|k| format!("t{k}.txt")).collect();
    c.aplicar(&rutas.iter().map(String::as_str).collect::<Vec<_>>());
    let paquete: std::path::PathBuf = {
        let l = c.lector();
        let id: i64 = l
            .conexion()
            .query_row("SELECT max(pack_id) FROM packs", [], |f| f.get(0))
            .unwrap();
        drop(l);
        c.cola = None;
        Almacen::abrir_espacio(&c.interna)
            .unwrap()
            .0
            .ruta_paquete(id)
    };
    // Lo último del paquete tampoco llegó entero.
    let largo = std::fs::metadata(&paquete).unwrap().len();
    assert!(largo > 1000, "el paquete tiene lo escrito");
    std::fs::OpenOptions::new()
        .write(true)
        .open(&paquete)
        .unwrap()
        .set_len(largo - 37)
        .unwrap();
    volver(&mut c, &copia);
    assert_eq!(
        c.lector()
            .conexion()
            .query_row("SELECT count(*) FROM packs", [], |f| f.get::<_, i64>(0))
            .unwrap(),
        0,
        "la copia es de antes del primer paquete"
    );
    al_abrir(&c);
    for k in 0..30 {
        assert_eq!(versiones(&c, &format!("t{k}.txt")), [texto(k)]);
    }
    // Solo lo nuevo: ni un byte de lo que quedó a medias.
    assert_eq!(std::fs::metadata(&paquete).unwrap().len(), largo);
    c.cola = None;
    let (mut alm, _) = Almacen::abrir_espacio(&c.interna).unwrap();
    let v = alm.verificar().unwrap();
    assert!(v.bloques_danados.is_empty(), "{:?}", v.bloques_danados);
}

/// Mientras se prepara lo nuevo (escrito en los paquetes, sin confirmar) llegan versiones,
/// renombrados y borrados: cada cosa acaba con su contenido.
#[test]
fn preparar_y_cambiar_a_la_vez_no_mezcla_nada() {
    let mut c = Caso::nuevo(
        "a-la-vez",
        &[("vivo.txt", b"v0\n".to_vec()), ("m0.txt", b"m\n".to_vec())],
    );
    let mut rutas = Vec::new();
    for k in 0..1500 {
        let r = format!("n{k:04}.txt");
        escribir(&c.raiz, &r, &texto(k));
        rutas.push(r);
    }
    // Entran en la lista sin preparar.
    let obs: Vec<reconciliar::Observado> = rutas
        .iter()
        .map(|r| reconciliar::Observado {
            ruta: r.clone(),
            disco: en_disco(&c.raiz.join(r)),
        })
        .collect();
    reconciliar::aplicar(c.cola(), &c.raiz, &obs, &mut |r, _| {
        elemento(&c.raiz, r, &[]).into_iter().collect()
    })
    .unwrap();
    let mut esperado = vec![b"v0\n".to_vec()];
    let mut movido = 0;
    std::thread::scope(|s| {
        let h = s.spawn(|| c.preparar());
        let mut k = 0;
        while !h.is_finished() || k < 5 {
            k += 1;
            // De tamaño distinto cada vez: no depende de la precisión de la fecha.
            let d = "x".repeat(k * 10).into_bytes();
            escribir(&c.raiz, "vivo.txt", &d);
            let o = [reconciliar::Observado {
                ruta: "vivo.txt".into(),
                disco: en_disco(&c.raiz.join("vivo.txt")),
            }];
            reconciliar::aplicar(c.cola(), &c.raiz, &o, &mut |_, _| Vec::new()).unwrap();
            esperado.push(d);
            c.mover(&format!("m{movido}.txt"), &format!("m{}.txt", movido + 1));
            movido += 1;
        }
        h.join().unwrap();
    });
    c.preparar();
    assert_eq!(c.lector().por_indexar().unwrap().0, 0);
    assert_eq!(versiones(&c, "vivo.txt"), esperado);
    assert_eq!(versiones(&c, &format!("m{movido}.txt")), [b"m\n".to_vec()]);
    for (k, r) in rutas.iter().enumerate() {
        assert_eq!(versiones(&c, r), [texto(k)], "{r}");
    }
    c.registro_correcto();
    c.cola = None;
    let (mut alm, _) = Almacen::abrir_espacio(&c.interna).unwrap();
    let v = alm.verificar().unwrap();
    assert!(v.bloques_danados.is_empty(), "{:?}", v.bloques_danados);
    println!(
        "{} versiones y {movido} renombrados a la vez",
        esperado.len()
    );
}

/// Un segundo después de quedarse quieto, el diario ha pasado a la base: desde entonces
/// aguanta un corte aunque se pierda el diario entero.
#[test]
fn al_quedarse_quieto_el_diario_pasa_a_la_base() {
    let mut c = Caso::nuevo("volcado", &[("a.txt", b"a\n".to_vec())]);
    escribir(&c.raiz, "nuevo.txt", b"nuevo\n");
    c.aplicar(&["nuevo.txt"]);
    let copia = c.raiz.parent().unwrap().join("copia");
    let tope = std::time::Instant::now();
    loop {
        std::thread::sleep(std::time::Duration::from_millis(300));
        copiar_base(&c.interna, &copia);
        std::fs::remove_file(copia.join("space.sqlite-wal")).unwrap();
        let b =
            atmosphere_core::db::rusqlite::Connection::open(copia.join("space.sqlite")).unwrap();
        let esta = b.query_row(
            "SELECT count(*) FROM entries WHERE name = 'nuevo.txt'",
            [],
            |f| f.get::<_, i64>(0),
        );
        if esta == Ok(1) {
            break;
        }
        assert!(tope.elapsed().as_secs() < 20, "no se ha volcado: {esta:?}");
    }
    volver(&mut c, &copia);
    assert_eq!(versiones(&c, "nuevo.txt"), [b"nuevo\n".to_vec()]);
}
