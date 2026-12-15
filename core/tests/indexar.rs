//! Preparar el historial (HU-1.06, set C de la fase 1) y lo que ocupa (HU-1.10, `D-70`),
//! sobre archivos y bases de verdad en disco.

#![allow(clippy::unwrap_used)]

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;

use atmosphere_core::almacen::{Almacen, Parametros};
use atmosphere_core::cola::{Cola, ElementoDisco};
use atmosphere_core::db::rusqlite::params;
use atmosphere_core::espacio::{self, Lector, NuevoEspacio};
use atmosphere_core::indexar::{self, Opciones, Progreso};
use atmosphere_core::pruebas::CarpetaDePrueba;

const EQUIPO: [u8; 32] = [9u8; 32];

fn recorrer(raiz: &Path, rel: &str, out: &mut Vec<ElementoDisco>) {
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
        out.push(ElementoDisco {
            ruta: ruta.clone(),
            carpeta: md.is_dir(),
            tamano: if md.is_dir() { 0 } else { md.len() },
            mtime_ns: 1,
            fs_id: None,
            excluida: false,
        });
        if md.is_dir() {
            recorrer(raiz, &ruta, out);
        }
    }
}

/// Texto que se comprime y que repite líneas entre archivos.
fn texto(n: usize, semilla: usize) -> Vec<u8> {
    let mut s = String::new();
    for i in 0..n {
        s.push_str(&format!(
            "línea {i} del documento {} · ñandú\n",
            semilla % 7
        ));
    }
    s.into_bytes()
}

fn azar(n: usize, semilla: u64) -> Vec<u8> {
    let mut x = semilla | 1;
    (0..n)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect()
}

struct Espacio {
    _dir: CarpetaDePrueba,
    raiz: std::path::PathBuf,
    interna: std::path::PathBuf,
}

/// Una carpeta con textos, documentos, una foto, un texto grande y uno que miente.
fn preparar(nombre: &str) -> Espacio {
    let dir = CarpetaDePrueba::nueva(nombre).unwrap();
    let raiz = dir.ruta().join("Datos");
    std::fs::create_dir_all(raiz.join("textos")).unwrap();
    std::fs::create_dir_all(raiz.join("docs")).unwrap();
    for i in 0..30 {
        std::fs::write(
            raiz.join(format!("textos/t{i:02}.md")),
            texto(200 + i * 50, i),
        )
        .unwrap();
    }
    std::fs::write(raiz.join("textos/vacio.txt"), b"").unwrap();
    let mut docx = b"PK\x03\x04".to_vec();
    docx.extend(azar(50_000, 7));
    std::fs::write(raiz.join("docs/informe.docx"), &docx).unwrap();
    std::fs::write(raiz.join("docs/copia del informe.docx"), &docx).unwrap();
    let mut pdf = b"%PDF-1.7\n".to_vec();
    pdf.extend(azar(30_000, 8));
    std::fs::write(raiz.join("docs/factura.pdf"), &pdf).unwrap();
    let mut jpg = vec![0xFF, 0xD8, 0xFF, 0xE0];
    jpg.extend(azar(80_000, 9));
    std::fs::write(raiz.join("foto.jpg"), &jpg).unwrap();
    std::fs::write(raiz.join("grande.log"), texto(20_000, 3)).unwrap(); // > umbral de prueba
    std::fs::write(raiz.join("leeme.txt"), b"MZ\x90\0\x03\0\0\0binario").unwrap();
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
    // Umbral de archivo grande de prueba: 200 KB (el de verdad es 50 MB).
    {
        let l = Lector::abrir(&c.carpeta_interna).unwrap();
        l.conexion()
            .execute("UPDATE space SET large_file_threshold = 200000", [])
            .unwrap();
    }
    let mut el = Vec::new();
    recorrer(&raiz, "", &mut el);
    let cola = Cola::abrir(&c.carpeta_interna, EQUIPO).unwrap();
    let (tx, rx) = mpsc::channel();
    tx.send(Ok(el)).unwrap();
    drop(tx);
    cola.alta_inicial(rx).unwrap();
    Espacio {
        _dir: dir,
        raiz,
        interna: c.carpeta_interna,
    }
}

fn opciones(hilos: usize) -> Opciones {
    Opciones {
        hilos,
        bytes_por_lote: 64 * 1024,
        archivos_por_lote: 5,
    }
}

fn por_nombre(l: &Lector, nombre: &str) -> (String, String, String, Option<Vec<u8>>) {
    l.conexion()
        .query_row(
            "SELECT d.status, v.category, v.storage, v.content_hash FROM entries e
               JOIN versions v ON v.version_id = e.current_version_id
               JOIN disk_state d ON d.file_id = e.file_id
              WHERE e.name = ?1",
            params![nombre],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )
        .unwrap()
}

#[cfg(unix)]
fn mismo_archivo(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let (x, y) = (std::fs::metadata(a).unwrap(), std::fs::metadata(b).unwrap());
    x.ino() == y.ino() && x.dev() == y.dev()
}

/// HU-1.06: cada archivo pasa a «al día» con su huella; textos al almacén, documentos con
/// enlace duro, fotos y textos grandes solo con la huella, y la extensión engañosa se nota.
#[test]
fn hu106_cada_archivo_queda_con_su_huella_y_su_proteccion() {
    let e = preparar("indexar-todo");
    let cola = Cola::abrir(&e.interna, EQUIPO).unwrap();
    let p = Progreso::default();
    let r = indexar::indexar(
        &cola,
        &e.raiz,
        opciones(3),
        &p,
        &AtomicBool::new(false),
        &AtomicBool::new(false),
    )
    .unwrap();
    drop(cola);
    assert_eq!(r.archivos, 37, "{r:?}");
    assert_eq!(
        (r.textos, r.enlaces, r.sin_copia, r.sospechosos),
        (31, 4, 2, 1),
        "{r:?}"
    );
    let l = Lector::abrir(&e.interna).unwrap();
    assert_eq!(l.por_indexar().unwrap(), (0, 0));
    for (n, cat, sto) in [
        ("t07.md", "texto", "chunks"),
        ("vacio.txt", "texto", "chunks"),
        ("informe.docx", "binario", "whole"),
        ("factura.pdf", "binario", "whole"),
        ("foto.jpg", "asset", "none"),
        ("grande.log", "texto", "none"),
        ("leeme.txt", "binario", "whole"),
    ] {
        let (estado, c, s, h) = por_nombre(&l, n);
        assert_eq!(
            (estado.as_str(), c.as_str(), s.as_str()),
            ("ok", cat, sto),
            "{n}"
        );
        let ruta = walk_find(&e.raiz, n);
        let real = *blake3::hash(&std::fs::read(&ruta).unwrap()).as_bytes();
        assert_eq!(h.unwrap(), real.to_vec(), "huella de {n}");
    }
    // Los textos se reconstruyen desde el almacén, idénticos.
    let (mut alm, _) = Almacen::abrir_espacio(&e.interna).unwrap();
    for i in [0, 13, 29] {
        let n = format!("t{i:02}.md");
        let (_, _, _, h) = por_nombre(&l, &n);
        let h: [u8; 32] = h.unwrap().try_into().unwrap();
        let mut v = Vec::new();
        alm.reconstruir(&h, &mut v).unwrap();
        assert_eq!(v, std::fs::read(e.raiz.join("textos").join(&n)).unwrap());
    }
    // Los dos .docx iguales comparten un solo enlace; los enlaces son el mismo archivo.
    let whole = e.interna.join("whole");
    let enlaces: Vec<_> = std::fs::read_dir(&whole).unwrap().collect();
    assert_eq!(enlaces.len(), 3, "informe/copia (uno), factura y leeme");
    #[cfg(unix)]
    {
        let (_, _, _, h) = por_nombre(&l, "factura.pdf");
        let h: [u8; 32] = h.unwrap().try_into().unwrap();
        assert!(mismo_archivo(
            &whole.join(atmosphere_core::almacen::hex(&h)),
            &e.raiz.join("docs/factura.pdf")
        ));
    }
    let mime: String = l
        .conexion()
        .query_row(
            "SELECT v.mime FROM entries e JOIN versions v ON v.version_id = e.current_version_id
              WHERE e.name = 'leeme.txt'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(mime.starts_with("sospechoso:"), "{mime}");
    assert!(p.hechos_archivos.load(std::sync::atomic::Ordering::SeqCst) >= 37);
}

fn walk_find(raiz: &Path, nombre: &str) -> std::path::PathBuf {
    for e in std::fs::read_dir(raiz).unwrap() {
        let e = e.unwrap();
        if e.file_name().to_string_lossy() == nombre {
            return e.path();
        }
        if e.path().is_dir() {
            let r = walk_find(&e.path(), nombre);
            if r.exists() {
                return r;
            }
        }
    }
    raiz.join("no-existe")
}

/// Parar a mitad y volver a empezar termina igual, sin repetir trabajo hecho.
#[test]
fn hu106_parar_y_continuar() {
    let e = preparar("indexar-parar");
    let cola = Cola::abrir(&e.interna, EQUIPO).unwrap();
    let parar = AtomicBool::new(true); // para antes de empezar
    let r = indexar::indexar(
        &cola,
        &e.raiz,
        opciones(2),
        &Progreso::default(),
        &AtomicBool::new(false),
        &parar,
    )
    .unwrap();
    assert!(r.parado);
    assert_eq!(r.archivos, 0);
    let r = indexar::indexar(
        &cola,
        &e.raiz,
        opciones(1),
        &Progreso::default(),
        &AtomicBool::new(false),
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(r.archivos, 37);
    let r = indexar::indexar(
        &cola,
        &e.raiz,
        opciones(1),
        &Progreso::default(),
        &AtomicBool::new(false),
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(r.archivos, 0, "no queda nada");
}

/// D-70: la gestión que da el índice es lo que ocupa de verdad la carpeta interna, sin
/// contar los enlaces duros que comparten disco con un archivo de la carpeta.
#[cfg(unix)]
#[test]
fn d70_la_gestion_cuadra_con_el_disco() {
    use std::os::unix::fs::MetadataExt;
    let e = preparar("indexar-ocupa");
    let cola = Cola::abrir(&e.interna, EQUIPO).unwrap();
    indexar::indexar(
        &cola,
        &e.raiz,
        opciones(2),
        &Progreso::default(),
        &AtomicBool::new(false),
        &AtomicBool::new(false),
    )
    .unwrap();
    drop(cola);
    let l = Lector::abrir(&e.interna).unwrap();
    let o = l.ocupacion().unwrap();
    fn medir(p: &Path) -> u64 {
        let mut t = 0;
        for x in std::fs::read_dir(p).unwrap() {
            let x = x.unwrap();
            let md = std::fs::symlink_metadata(x.path()).unwrap();
            if md.is_dir() {
                t += medir(&x.path());
            } else if md.nlink() == 1 && !x.file_name().to_string_lossy().ends_with("-shm") {
                t += md.len();
            }
        }
        t
    }
    assert_eq!(o.gestion(), medir(&e.interna), "{o:?}");
    assert!(o.historial > 0);
    let suma: u64 = std::fs::read_dir(e.raiz.join("textos"))
        .unwrap()
        .map(|x| x.unwrap().metadata().unwrap().len())
        .sum();
    assert!(o.archivos > suma);
    // Si se borra un documento de la carpeta, su enlace pasa a ocupar (aquí, el índice aún
    // no lo sabe: lo verá el reconciliador del set E).
}

/// HU-1.10: detalles, historial de un archivo y resumen de una carpeta.
#[test]
fn hu110_detalles_y_resumen() {
    let e = preparar("indexar-detalles");
    let cola = Cola::abrir(&e.interna, EQUIPO).unwrap();
    indexar::indexar(
        &cola,
        &e.raiz,
        opciones(2),
        &Progreso::default(),
        &AtomicBool::new(false),
        &AtomicBool::new(false),
    )
    .unwrap();
    drop(cola);
    let l = Lector::abrir(&e.interna).unwrap();
    let id = |n: &str| -> [u8; 16] {
        l.conexion()
            .query_row(
                "SELECT file_id FROM entries WHERE name = ?1",
                params![n],
                |r| r.get::<_, Vec<u8>>(0),
            )
            .unwrap()
            .try_into()
            .unwrap()
    };
    let d = l.detalle(&id("t05.md")).unwrap().unwrap();
    assert_eq!(d.categoria.as_deref(), Some("texto"));
    assert_eq!((d.versiones, d.version_actual), (1, Some(1)));
    assert!(
        d.historial > 0 && d.historial < d.tamano.unwrap(),
        "comprimido: {d:?}"
    );
    let d = l.detalle(&id("informe.docx")).unwrap().unwrap();
    assert_eq!((d.storage.as_deref(), d.historial), (Some("whole"), 0));
    let d = l.detalle(&id("foto.jpg")).unwrap().unwrap();
    assert_eq!((d.versiones, d.historial), (0, 0));
    let r = l.resumen_carpeta(&id("textos")).unwrap();
    assert_eq!((r.archivos, r.carpetas), (31, 0));
}

/// TT-0.05, hallazgo 2: al abrir, los paquetes sin sellar salvo el último se sellan.
#[test]
fn tt005_al_abrir_se_sellan_los_paquetes_sin_sellar() {
    let d = CarpetaDePrueba::nueva("almacen-sellar").unwrap();
    let mut p = Parametros::con_medio(16 * 1024);
    p.tam_paquete = 1024 * 1024;
    let mut alm = Almacen::crear(d.ruta(), p).unwrap();
    for i in 0..6 {
        let mut l = alm.lote();
        l.guardar_bytes(&azar(900_000, i + 1)).unwrap();
        l.confirmar().unwrap();
    }
    let n: i64 = alm
        .db_para_pruebas()
        .query_row("SELECT count(*) FROM packs", [], |r| r.get(0))
        .unwrap();
    assert!(n >= 3);
    // Como si se hubiera muerto al cambiar de paquete: todos sin sellar.
    alm.db_para_pruebas()
        .execute("UPDATE packs SET sealed = 0", [])
        .unwrap();
    drop(alm);
    let (alm, ap) = Almacen::abrir(d.ruta()).unwrap();
    assert_eq!(ap.sellados.len() as i64, n - 1, "{ap:?}");
    let abiertos: i64 = alm
        .db_para_pruebas()
        .query_row("SELECT count(*) FROM packs WHERE sealed = 0", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(abiertos, 1);
}

/// MODELO-DATOS 3.3: los parámetros salen de la base; si faltan (base de la v1), se copian
/// una vez de parametros.txt y después no se pueden cambiar.
#[test]
fn set_i_parametros_de_la_base() {
    let e = preparar("almacen-parametros");
    let (alm, _) = Almacen::abrir_espacio(&e.interna).unwrap();
    assert_eq!(alm.parametros().medio, 16 * 1024);
    assert_eq!(alm.parametros().tam_paquete, 128 * 1024 * 1024);
    drop(alm);
    let l = Lector::abrir(&e.interna).unwrap();
    assert!(l
        .conexion()
        .execute("UPDATE space SET chunk_avg = 32768", [])
        .is_err());
}
