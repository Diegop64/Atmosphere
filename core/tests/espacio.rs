//! Carpetas compartidas: crear, alta inicial por la cola y leer (HU-1.04, HU-1.05; set B de
//! la fase 1). Sobre archivos y bases de verdad en disco; el volumen es la carpeta de prueba.

#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::sync::mpsc;

use atmosphere_core::cola::{Cola, ElementoDisco};
use atmosphere_core::db::rusqlite::params;
use atmosphere_core::espacio::{self, Lector, NuevoEspacio, Orden};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_core::registro::{self, Comprobacion};

const EQUIPO: [u8; 32] = [7u8; 32];

/// Recorre `raiz` como lo haría platform (carpetas antes que su contenido).
fn recorrer(raiz: &Path, rel: &str, out: &mut Vec<ElementoDisco>) {
    let mut hijos: Vec<_> = std::fs::read_dir(raiz.join(rel))
        .unwrap()
        .map(|e| e.unwrap())
        .collect();
    hijos.sort_by_key(|e| e.file_name());
    for h in hijos {
        let nombre = h.file_name().to_string_lossy().into_owned();
        let ruta = if rel.is_empty() {
            nombre.clone()
        } else {
            format!("{rel}/{nombre}")
        };
        // Del propio elemento, no de la lista de la carpeta: en Windows, la fecha de una
        // subcarpeta en esa lista puede ir con retraso.
        let md = std::fs::metadata(h.path()).unwrap();
        let mtime = md
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos() as i64;
        out.push(ElementoDisco {
            ruta: ruta.clone(),
            carpeta: md.is_dir(),
            tamano: if md.is_dir() { 0 } else { md.len() },
            mtime_ns: mtime,
            fs_id: None,
            excluida: false,
        });
        if md.is_dir() {
            recorrer(raiz, &ruta, out);
        }
    }
}

fn arbol(raiz: &Path) {
    std::fs::create_dir_all(raiz.join("docs/2026")).unwrap();
    std::fs::create_dir_all(raiz.join("vacia")).unwrap();
    std::fs::write(raiz.join("leeme.md"), b"hola").unwrap();
    std::fs::write(raiz.join("docs/informe.docx"), vec![1u8; 300]).unwrap();
    std::fs::write(raiz.join("docs/2026/foto.jpg"), vec![2u8; 5000]).unwrap();
    std::fs::write(raiz.join("docs/2026/árbol ñ.txt"), b"x").unwrap();
}

fn crear(dir: &CarpetaDePrueba) -> (espacio::Creado, std::path::PathBuf) {
    let raiz = dir.ruta().join("Proyectos");
    arbol(&raiz);
    let c = espacio::crear(&NuevoEspacio {
        raiz: &raiz,
        nombre: "Proyectos",
        raiz_volumen: dir.ruta(),
        volumen_id: "vol-prueba",
        raiz_fs_id: Some(42),
        equipo: &EQUIPO,
        reglas: &[],
    })
    .unwrap();
    (c, raiz)
}

fn alta(
    cola: &Cola,
    elementos: Vec<ElementoDisco>,
    por_lote: usize,
) -> Result<atmosphere_core::cola::ResumenAlta, String> {
    let (tx, rx) = mpsc::channel();
    for l in elementos.chunks(por_lote) {
        tx.send(Ok(l.to_vec())).unwrap();
    }
    drop(tx);
    cola.alta_inicial(rx)
}

/// HU-1.04: crear deja la carpeta interna con `space.sqlite` en el esquema al día, los
/// parámetros del almacén y la revisión 0; la carpeta compartida no se toca.
#[test]
fn hu104_crear_deja_la_carpeta_interna_y_no_toca_la_compartida() {
    let dir = CarpetaDePrueba::nueva("espacio-crear").unwrap();
    let (c, raiz) = crear(&dir);
    let mut antes = Vec::new();
    recorrer(&raiz, "", &mut antes);
    assert_eq!(
        c.carpeta_interna,
        dir.ruta()
            .join(".atmosphere")
            .join(espacio::hex_id(&c.space_id))
    );
    for sub in ["packs", "whole", "staging"] {
        assert!(c.carpeta_interna.join(sub).is_dir());
    }
    let l = Lector::abrir(&c.carpeta_interna).unwrap();
    let conn = l.conexion();
    let v: u32 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap();
    assert_eq!(v, atmosphere_core::db::DbKind::Space.latest_version());
    let p: (i64, i64, i64, i64, i64, i64) = conn
        .query_row(
            "SELECT chunk_min, chunk_avg, chunk_max, chunk_large_avg, pack_size, zstd_level FROM space",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
        )
        .unwrap();
    assert_eq!(p, (4096, 16384, 65536, 1_048_576, 134_217_728, 3));
    let r = l.resumen().unwrap();
    assert_eq!((r.seq, r.alta_terminada, r.archivos), (0, false, 0));
    let d = l.datos().unwrap();
    assert_eq!(
        (d.nombre.as_str(), d.space_id, d.epoch),
        ("Proyectos", c.space_id, c.epoch)
    );
    let mut despues = Vec::new();
    recorrer(&raiz, "", &mut despues);
    assert_eq!(antes, despues, "la carpeta compartida no cambia");
}

/// HU-1.04 y HU-1.05: el alta inicial por la cola da de alta todo como una sola revisión,
/// con su operación y su entrada en el registro; las carpetas vacías aparecen.
#[test]
fn hu105_el_alta_inicial_es_una_sola_revision_y_el_catalogo_coincide() {
    let dir = CarpetaDePrueba::nueva("espacio-alta").unwrap();
    let (c, raiz) = crear(&dir);
    let mut el = Vec::new();
    recorrer(&raiz, "", &mut el);
    let cola = Cola::abrir(&c.carpeta_interna, EQUIPO).unwrap();
    let r = alta(&cola, el.clone(), 2).unwrap();
    assert_eq!(
        (r.archivos, r.carpetas, r.bytes),
        (4, 3, 4 + 300 + 5000 + 1)
    );
    assert_eq!(r.seq, 1);
    let l = Lector::abrir(&c.carpeta_interna).unwrap();
    let res = l.resumen().unwrap();
    assert_eq!(
        (res.archivos, res.carpetas, res.seq, res.alta_terminada),
        (4, 3, 1, true)
    );

    // La raíz: carpetas primero (docs, vacia), luego archivos.
    let p = l
        .listar(&c.raiz_file_id, Orden::Nombre, false, 0, 100, false)
        .unwrap();
    let nombres: Vec<_> = p.elementos.iter().map(|e| e.nombre.as_str()).collect();
    assert_eq!(nombres, ["docs", "vacia", "leeme.md"]);
    let vacia = &p.elementos[1];
    assert!(vacia.carpeta);
    assert_eq!(
        l.listar(&vacia.file_id, Orden::Nombre, false, 0, 10, false)
            .unwrap()
            .total,
        0
    );
    let leeme = &p.elementos[2];
    assert_eq!(leeme.tamano, Some(4));
    assert_eq!(leeme.estado.as_deref(), Some("indexando"));
    assert_eq!(
        leeme.mtime_ns,
        el.iter().find(|e| e.ruta == "leeme.md").map(|e| e.mtime_ns)
    );

    // Bajar dos niveles y el camino de vuelta.
    let docs = &p.elementos[0];
    let p2 = l
        .listar(&docs.file_id, Orden::Nombre, false, 0, 10, false)
        .unwrap();
    let y2026 = p2.elementos.iter().find(|e| e.nombre == "2026").unwrap();
    let camino = l.camino(&y2026.file_id).unwrap().unwrap();
    let nombres: Vec<_> = camino.iter().map(|(_, n)| n.as_str()).collect();
    assert_eq!(nombres, ["Proyectos", "docs", "2026"]);
    let p3 = l
        .listar(&y2026.file_id, Orden::Tamano, true, 0, 10, false)
        .unwrap();
    let nombres: Vec<_> = p3.elementos.iter().map(|e| e.nombre.as_str()).collect();
    assert_eq!(
        nombres,
        ["foto.jpg", "árbol ñ.txt"],
        "por tamaño, de mayor a menor"
    );

    // Operación y registro.
    let conn = l.conexion();
    let (op, seq, res): (Vec<u8>, i64, String) = conn
        .query_row("SELECT op_id, seq, result FROM applied_ops", [], |f| {
            Ok((f.get(0)?, f.get(1)?, f.get(2)?))
        })
        .unwrap();
    assert_eq!((op, seq, res.as_str()), (r.op_id.to_vec(), 1, "aplicada"));
    match registro::comprobar(conn, &c.space_id).unwrap() {
        Comprobacion::Correcta { entradas, .. } => assert_eq!(entradas, 1),
        otra => panic!("{otra:?}"),
    }
    let n: i64 = conn
        .query_row("SELECT count(*) FROM intents", [], |f| f.get(0))
        .unwrap();
    assert_eq!(n, 0, "la intención se cierra");
    let revs: i64 = conn
        .query_row(
            "SELECT count(*) FROM entry_revs WHERE seq_from = 1 AND seq_to IS NULL",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(revs, 8, "una fila de historia por entrada, raíz incluida");
    // Y no se puede repetir.
    assert!(alta(&cola, el, 10).unwrap_err().contains("ya terminó"));
}

/// Si el alta se corta, la siguiente vez continúa, sin duplicados.
#[test]
fn hu104_un_alta_cortada_continua_sin_duplicados() {
    let dir = CarpetaDePrueba::nueva("espacio-cortada").unwrap();
    let (c, raiz) = crear(&dir);
    let mut el = Vec::new();
    recorrer(&raiz, "", &mut el);
    {
        let cola = Cola::abrir(&c.carpeta_interna, EQUIPO).unwrap();
        let (tx, rx) = mpsc::channel();
        tx.send(Ok(el[..3].to_vec())).unwrap();
        tx.send(Err("el disco desapareció".into())).unwrap();
        drop(tx);
        let e = cola.alta_inicial(rx).unwrap_err();
        assert!(e.contains("el disco desapareció"), "{e}");
    }
    let l = Lector::abrir(&c.carpeta_interna).unwrap();
    assert!(!l.resumen().unwrap().alta_terminada);
    // Otra vez, como al reabrir la app.
    let cola = Cola::abrir(&c.carpeta_interna, EQUIPO).unwrap();
    let r = alta(&cola, el, 3).unwrap();
    assert_eq!((r.archivos, r.carpetas), (4, 3));
    let res = l.resumen().unwrap();
    assert_eq!(
        (res.archivos, res.carpetas, res.alta_terminada),
        (4, 3, true)
    );
    let filas: i64 = l
        .conexion()
        .query_row("SELECT count(*) FROM entries", [], |f| f.get(0))
        .unwrap();
    assert_eq!(filas, 8, "4 archivos, 3 carpetas y la raíz: nada duplicado");
    let revs: i64 = l
        .conexion()
        .query_row("SELECT count(*) FROM entry_revs", [], |f| f.get(0))
        .unwrap();
    assert_eq!(revs, 8);
}

/// INV-11: dos nombres que solo cambian en mayúsculas en la misma carpeta (posible en
/// carpetas que distinguen mayúsculas) no rompen el alta: el segundo queda solo local.
#[test]
fn inv11_nombres_que_solo_cambian_en_mayusculas() {
    let dir = CarpetaDePrueba::nueva("espacio-mayusculas").unwrap();
    let (c, _) = crear(&dir);
    let cola = Cola::abrir(&c.carpeta_interna, EQUIPO).unwrap();
    let el = |ruta: &str| ElementoDisco {
        ruta: ruta.into(),
        carpeta: false,
        tamano: 1,
        mtime_ns: 1,
        fs_id: None,
        excluida: false,
    };
    let r = alta(&cola, vec![el("Nota.txt"), el("nota.txt")], 10).unwrap();
    assert_eq!((r.archivos, r.nombres_repetidos), (2, 1));
    let l = Lector::abrir(&c.carpeta_interna).unwrap();
    let no: i64 = l
        .conexion()
        .query_row(
            "SELECT count(*) FROM entries WHERE shareable = 0",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(no, 1);
}

/// Cubre: PROTOCOLO 5.3.1. Cambiar una entrada del registro rompe la cadena.
#[test]
fn seguridad_el_registro_manipulado_se_detecta() {
    let dir = CarpetaDePrueba::nueva("espacio-registro").unwrap();
    let (c, raiz) = crear(&dir);
    let mut el = Vec::new();
    recorrer(&raiz, "", &mut el);
    let cola = Cola::abrir(&c.carpeta_interna, EQUIPO).unwrap();
    alta(&cola, el, 100).unwrap();
    drop(cola);
    let l = Lector::abrir(&c.carpeta_interna).unwrap();
    // El esquema ya impide cambiar el registro…
    assert!(l
        .conexion()
        .execute("UPDATE log SET target = 'Otra' WHERE id = 1", params![])
        .is_err());
    // …pero quien tenga el archivo puede saltarse el disparador: la cadena lo delata.
    l.conexion()
        .execute_batch("DROP TRIGGER log_no_update; UPDATE log SET target = 'Otra' WHERE id = 1;")
        .unwrap();
    assert!(matches!(
        registro::comprobar(l.conexion(), &c.space_id).unwrap(),
        Comprobacion::Rota { log_id: 1, .. }
    ));
}
