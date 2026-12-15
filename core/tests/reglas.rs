//! Reglas de la carpeta compartida (HU-1.09, set D de la fase 1; `D-34`, `D-54`), con
//! bases y archivos de verdad.

#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;

use atmosphere_core::cola::{Cola, ElementoDisco};
use atmosphere_core::db::rusqlite::params;
use atmosphere_core::espacio::{self, Lector, NuevoEspacio, Orden};
use atmosphere_core::indexar::{self, Opciones, Progreso};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_core::reglas::{self, Origen, Politica, Regla};

const EQUIPO: [u8; 32] = [5u8; 32];

/// Recorre como `platform::carpetas::recorrer_con`: lo ignorado va marcado y sin contenido.
fn recorrer(raiz: &Path, rel: &str, reglas: &[Regla], out: &mut Vec<ElementoDisco>) {
    let mut hijos: Vec<_> = std::fs::read_dir(raiz.join(rel))
        .unwrap()
        .map(|e| e.unwrap())
        .collect();
    hijos.sort_by_key(|e| e.file_name());
    for h in hijos {
        let nombre = h.file_name().to_string_lossy().into_owned();
        let ruta = if rel.is_empty() {
            nombre
        } else {
            format!("{rel}/{nombre}")
        };
        let md = std::fs::metadata(h.path()).unwrap();
        let excluida = reglas::politica(reglas, &ruta, md.is_dir()).0 == Politica::Excluir;
        out.push(ElementoDisco {
            ruta: ruta.clone(),
            carpeta: md.is_dir(),
            tamano: if md.is_dir() { 0 } else { md.len() },
            mtime_ns: 1,
            fs_id: None,
            excluida,
        });
        if md.is_dir() && !excluida {
            recorrer(raiz, &ruta, reglas, out);
        }
    }
}

fn escribir(raiz: &Path, ruta: &str, datos: &[u8]) {
    let p = raiz.join(ruta);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, datos).unwrap();
}

struct Caso {
    _dir: CarpetaDePrueba,
    raiz: std::path::PathBuf,
    interna: std::path::PathBuf,
    raiz_id: [u8; 16],
}

fn preparar(nombre: &str, reglas: &[Regla]) -> Caso {
    let dir = CarpetaDePrueba::nueva(nombre).unwrap();
    let raiz = dir.ruta().join("Web");
    escribir(&raiz, "package.json", b"{}");
    escribir(&raiz, "src/app.js", b"console.log(1)");
    for i in 0..50 {
        escribir(&raiz, &format!("node_modules/lib{i}/index.js"), b"x");
    }
    escribir(&raiz, ".git/HEAD", b"ref: refs/heads/main\n");
    escribir(&raiz, ".git/objects/ab/cdef", &[0u8, 1, 2, 3, 4, 5]);
    escribir(&raiz, "docs/guia.md", b"# Guia\n");
    escribir(&raiz, "docs/notas.md", b"notas\n");
    escribir(&raiz, "secreto.env", b"CLAVE=1");
    let c = espacio::crear(&NuevoEspacio {
        raiz: &raiz,
        nombre: "Web",
        raiz_volumen: dir.ruta(),
        volumen_id: "v",
        raiz_fs_id: None,
        equipo: &EQUIPO,
        reglas,
    })
    .unwrap();
    let mut el = Vec::new();
    recorrer(&raiz, "", reglas, &mut el);
    let cola = Cola::abrir(&c.carpeta_interna, EQUIPO).unwrap();
    let (tx, rx) = mpsc::channel();
    tx.send(Ok(el)).unwrap();
    drop(tx);
    cola.alta_inicial(rx).unwrap();
    indexar::indexar(
        &cola,
        &raiz,
        Opciones::default(),
        &Progreso::default(),
        &AtomicBool::new(false),
        &AtomicBool::new(false),
    )
    .unwrap();
    Caso {
        _dir: dir,
        raiz,
        interna: c.carpeta_interna,
        raiz_id: c.raiz_file_id,
    }
}

fn reglas_iniciales() -> Vec<Regla> {
    let mut r = reglas::plantilla();
    r.push(Regla::nueva(
        "/secreto.env",
        Politica::Excluir,
        Origen::Usuario,
    ));
    r
}

fn nombres(l: &Lector, carpeta: &[u8; 16], ignorados: bool) -> Vec<(String, bool)> {
    l.listar(carpeta, Orden::Nombre, false, 0, 100, ignorados)
        .unwrap()
        .elementos
        .into_iter()
        .map(|e| (e.nombre, e.excluida))
        .collect()
}

fn id(l: &Lector, nombre: &str) -> [u8; 16] {
    l.conexion()
        .query_row(
            "SELECT file_id FROM entries WHERE name = ?1",
            params![nombre],
            |f| f.get::<_, Vec<u8>>(0),
        )
        .unwrap()
        .try_into()
        .unwrap()
}

/// HU-1.09: con la plantilla, `node_modules` entra solo como ignorada (sin contenido),
/// `.git` queda sin historial y el sensible aceptado no aparece.
#[test]
fn hu109_la_plantilla_al_crear() {
    let c = preparar("reglas-plantilla", &reglas_iniciales());
    let l = Lector::abrir(&c.interna).unwrap();
    assert_eq!(l.reglas().unwrap().len(), 8);
    let vistos = nombres(&l, &c.raiz_id, false);
    let n: Vec<_> = vistos.iter().map(|x| x.0.as_str()).collect();
    assert_eq!(n, [".git", "docs", "src", "package.json"]);
    let todos = nombres(&l, &c.raiz_id, true);
    assert!(todos.contains(&("node_modules".into(), true)));
    assert!(todos.contains(&("secreto.env".into(), true)));
    let dentro: i64 = l
        .conexion()
        .query_row(
            "SELECT count(*) FROM entries e JOIN entries p ON p.file_id = e.parent_id
              WHERE p.name = 'node_modules'",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(dentro, 0, "el contenido de node_modules no se lee");
    let r = l.resumen().unwrap();
    assert_eq!(
        r.archivos, 6,
        "package.json, app.js, HEAD, cdef, guia.md y notas.md"
    );
    let (storage, hash): (String, Option<Vec<u8>>) = l
        .conexion()
        .query_row(
            "SELECT v.storage, v.content_hash FROM entries e
               JOIN versions v ON v.version_id = e.current_version_id WHERE e.name = 'HEAD'",
            [],
            |f| Ok((f.get(0)?, f.get(1)?)),
        )
        .unwrap();
    assert_eq!(storage, "none", ".git sin historial");
    assert!(hash.is_some(), "pero con su huella");
    assert_eq!(l.por_indexar().unwrap().0, 0);
}

/// D-54: ignorar algo que ya estaba lo saca sin papelera y con su historial; quitar la
/// regla lo devuelve. Cada cambio es una revisión con su registro.
#[test]
fn d54_ignorar_lo_que_ya_estaba_y_devolverlo() {
    let c = preparar("reglas-d54", &reglas_iniciales());
    let cola = Cola::abrir(&c.interna, EQUIPO).unwrap();
    let l = Lector::abrir(&c.interna).unwrap();
    let docs = id(&l, "docs");
    let guia_hash: Vec<u8> = l
        .conexion()
        .query_row(
            "SELECT v.content_hash FROM entries e JOIN versions v
                ON v.version_id = e.current_version_id WHERE e.name = 'guia.md'",
            [],
            |f| f.get(0),
        )
        .unwrap();
    let seq0 = l.resumen().unwrap().seq;
    let mut nuevas = reglas_iniciales();
    nuevas.push(Regla::nueva("docs/", Politica::Excluir, Origen::Usuario));
    let cambio = cola.cambiar_reglas(nuevas).unwrap();
    assert_eq!(
        (cambio.retirados, cambio.devueltos, cambio.afectados),
        (1, 0, 3)
    );
    assert_eq!(cambio.seq, Some(seq0 + 1));
    assert!(!nombres(&l, &c.raiz_id, false).iter().any(|x| x.0 == "docs"));
    assert_eq!(l.resumen().unwrap().archivos, 4);
    let (borradas, revs): (i64, i64) = l
        .conexion()
        .query_row(
            "SELECT (SELECT count(*) FROM entries WHERE deleted = 1),
                    (SELECT deleted FROM entry_revs WHERE file_id = ?1 AND seq_to IS NULL)",
            params![&docs[..]],
            |f| Ok((f.get(0)?, f.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        (borradas, revs),
        (0, 1),
        "no va a la papelera; para los miembros, retirada"
    );
    let accion: String = l
        .conexion()
        .query_row("SELECT action FROM log ORDER BY id DESC LIMIT 1", [], |f| {
            f.get(0)
        })
        .unwrap();
    assert_eq!(accion, "retirar");
    // Se quita la regla: vuelve, con su historial.
    let cambio = cola.cambiar_reglas(reglas_iniciales()).unwrap();
    assert_eq!((cambio.retirados, cambio.devueltos), (0, 1));
    assert_eq!(cambio.por_leer, ["docs"]);
    assert!(nombres(&l, &c.raiz_id, false).iter().any(|x| x.0 == "docs"));
    let hash_despues: Vec<u8> = l
        .conexion()
        .query_row(
            "SELECT v.content_hash FROM entries e JOIN versions v
                ON v.version_id = e.current_version_id WHERE e.name = 'guia.md'",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(hash_despues, guia_hash);
    assert_eq!(l.resumen().unwrap().archivos, 6);
    match atmosphere_core::registro::comprobar(l.conexion(), &l.datos().unwrap().space_id).unwrap()
    {
        atmosphere_core::registro::Comprobacion::Correcta { entradas, .. } => {
            assert_eq!(entradas, 3);
        }
        otra => panic!("{otra:?}"),
    }
    // Cambiar solo el orden o una política «sin historial» no toca la lista.
    let mut otra = reglas_iniciales();
    otra.push(Regla::nueva(
        "*.md",
        Politica::SinHistorial,
        Origen::Usuario,
    ));
    let cambio = cola.cambiar_reglas(otra).unwrap();
    assert_eq!((cambio.afectados, cambio.seq), (0, None));
    // Repetida: se rechaza sin cambiar nada.
    let mut mal = reglas_iniciales();
    mal.push(Regla::nueva(
        "NODE_MODULES/",
        Politica::Excluir,
        Origen::Usuario,
    ));
    assert!(cola.cambiar_reglas(mal).unwrap_err().contains("repetida"));
}

/// Quitar la regla de una carpeta ignorada al crear: vuelve y se lee su contenido.
#[test]
fn d54_lo_ignorado_al_crear_vuelve_con_su_contenido() {
    let c = preparar("reglas-volver", &reglas_iniciales());
    let cola = Cola::abrir(&c.interna, EQUIPO).unwrap();
    let sin: Vec<Regla> = reglas_iniciales()
        .into_iter()
        .filter(|r| r.patron != "node_modules/")
        .collect();
    let cambio = cola.cambiar_reglas(sin.clone()).unwrap();
    assert_eq!(cambio.por_leer, ["node_modules"]);
    let mut el = Vec::new();
    recorrer(&c.raiz, "node_modules", &sin, &mut el);
    assert_eq!(el.len(), 100);
    let (tx, rx) = mpsc::channel();
    tx.send(Ok(el.clone())).unwrap();
    drop(tx);
    assert_eq!(cola.incorporar("node_modules", rx).unwrap(), 100);
    // Otra vez lo mismo: nada nuevo.
    let (tx, rx) = mpsc::channel();
    tx.send(Ok(el)).unwrap();
    drop(tx);
    assert_eq!(cola.incorporar("node_modules", rx).unwrap(), 0);
    let l = Lector::abrir(&c.interna).unwrap();
    assert_eq!(l.resumen().unwrap().archivos, 56);
    assert_eq!(l.por_indexar().unwrap().0, 50, "los nuevos, por preparar");
}
