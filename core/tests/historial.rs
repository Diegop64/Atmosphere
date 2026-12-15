//! Historial de un archivo (HU-1.14, HU-1.16; set F de la fase 1): versiones, lectura del
//! almacén con el escritor en marcha, documentos que pasan de 10 versiones (`D-59`) y cifras
//! de líneas. Con bases, almacén y archivos de verdad.

#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::time::Duration;

use atmosphere_core::almacen::{self, Almacen};
use atmosphere_core::cola::{Cola, ElementoDisco};
use atmosphere_core::db::rusqlite::{params, Connection};
use atmosphere_core::espacio::{self, Lector, NuevoEspacio};
use atmosphere_core::indexar::{self, Opciones, Progreso};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_core::reconciliar::{self, EnDisco, Observado};
use atmosphere_core::reglas::{self, Politica, Regla};

const EQUIPO: [u8; 32] = [8u8; 32];

fn en_disco(ruta: &Path) -> Option<EnDisco> {
    let m = std::fs::symlink_metadata(ruta).ok()?;
    if m.file_type().is_symlink() {
        return None;
    }
    #[cfg(unix)]
    let fs_id = Some(std::os::unix::fs::MetadataExt::ino(&m));
    #[cfg(not(unix))]
    let fs_id = None;
    Some(EnDisco {
        carpeta: m.is_dir(),
        tamano: if m.is_dir() { 0 } else { m.len() },
        mtime_ns: m
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_nanos()).unwrap()),
        fs_id,
    })
}

fn elemento(raiz: &Path, rel: &str, reglas: &[Regla]) -> Option<ElementoDisco> {
    let d = en_disco(&raiz.join(rel))?;
    let nombre = rel.rsplit('/').next().unwrap();
    if atmosphere_core::nombres::excluido_fijo(nombre) {
        return None;
    }
    Some(ElementoDisco {
        ruta: rel.to_string(),
        carpeta: d.carpeta,
        tamano: d.tamano,
        mtime_ns: d.mtime_ns,
        fs_id: d.fs_id,
        excluida: reglas::politica(reglas, rel, d.carpeta).0 == Politica::Excluir,
    })
}

/// Recorre como `platform::carpetas::recorrer_con`: lo ignorado va marcado y sin contenido.
fn recorrer(raiz: &Path, rel: &str, reglas: &[Regla], out: &mut Vec<ElementoDisco>) {
    let mut hijos: Vec<_> = std::fs::read_dir(raiz.join(rel))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    hijos.sort();
    for n in hijos {
        let r = if rel.is_empty() {
            n
        } else {
            format!("{rel}/{n}")
        };
        let Some(e) = elemento(raiz, &r, reglas) else {
            continue;
        };
        let bajar = e.carpeta && !e.excluida;
        out.push(e);
        if bajar {
            recorrer(raiz, &r, reglas, out);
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
    raiz: PathBuf,
    interna: PathBuf,
    cola: Option<Cola>,
}

impl Caso {
    fn cola(&self) -> &Cola {
        self.cola.as_ref().unwrap()
    }

    /// Lo que haría la app con un grupo de rutas.
    fn aplicar(&self, rutas: &[&str]) -> reconciliar::Grupo {
        let obs: Vec<Observado> = rutas
            .iter()
            .map(|r| Observado {
                ruta: (*r).to_string(),
                disco: en_disco(&self.raiz.join(r)),
            })
            .collect();
        let reglas = Lector::abrir(&self.interna).unwrap().reglas().unwrap();
        let raiz = self.raiz.clone();
        let g = reconciliar::aplicar(self.cola(), &self.raiz, &obs, &mut |ruta, _| {
            let mut v = Vec::new();
            if let Some(e) = elemento(&raiz, ruta, &reglas) {
                let bajar = e.carpeta && !e.excluida;
                v.push(e);
                if bajar {
                    recorrer(&raiz, ruta, &reglas, &mut v);
                }
            }
            v
        })
        .unwrap();
        if g.hay_nuevos {
            self.preparar();
        }
        g
    }

    fn preparar(&self) {
        indexar::indexar(
            self.cola(),
            &self.raiz,
            Opciones::default(),
            &Progreso::default(),
            &AtomicBool::new(false),
            &AtomicBool::new(false),
        )
        .unwrap();
    }
}

fn preparar(nombre: &str, reglas: &[Regla]) -> Caso {
    let dir = CarpetaDePrueba::nueva(nombre).unwrap();
    let raiz = dir.ruta().join("Notas");
    escribir(&raiz, "nota.txt", b"version 1\n");
    escribir(
        &raiz,
        "informe.docx",
        &[0x50, 0x4B, 3, 4, 0, 0, 1, 2, 3, 9, 9, 9],
    );
    escribir(&raiz, "proyecto/.git/HEAD", b"ref: refs/heads/main\n");
    escribir(&raiz, "proyecto/node_modules/a.js", b"x");
    escribir(&raiz, "sub/otra.txt", b"otra\n");
    let c = espacio::crear(&NuevoEspacio {
        raiz: &raiz,
        nombre: "Notas",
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
    let caso = Caso {
        _dir: dir,
        raiz,
        interna: c.carpeta_interna,
        cola: Some(cola),
    };
    caso.preparar();
    caso
}

fn id_de(c: &Caso, nombre: &str) -> [u8; 16] {
    Lector::abrir(&c.interna)
        .unwrap()
        .conexion()
        .query_row(
            "SELECT file_id FROM entries WHERE name = ?1",
            params![nombre],
            |f| f.get::<_, Vec<u8>>(0),
        )
        .unwrap()
        .try_into()
        .unwrap()
}

/// Guarda como Word: archivo nuevo con el contenido y renombrado encima.
fn guardar_como_word(raiz: &Path, nombre: &str, datos: &[u8]) {
    let tmp = raiz.join("~WRD0000.tmp");
    std::fs::write(&tmp, datos).unwrap();
    std::fs::rename(&tmp, raiz.join(nombre)).unwrap();
}

/// HU-1.14: las versiones de la más reciente a la más antigua, con origen y «actual»; y cada
/// una se lee del almacén **con el escritor en marcha** (sin cerrar la cola).
#[test]
fn hu114_versiones_y_lectura_con_el_escritor_abierto() {
    let c = preparar("historial-lectura", &reglas::plantilla());
    let mut esperado = vec![b"version 1\n".to_vec()];
    for i in 2..=4 {
        pausa();
        let d = format!("version {i}\nmas lineas {i}\n").into_bytes();
        escribir(&c.raiz, "nota.txt", &d);
        esperado.push(d);
        assert_eq!(c.aplicar(&["nota.txt"]).resumen.versiones, 1);
    }
    let id = id_de(&c, "nota.txt");
    let l = Lector::abrir(&c.interna).unwrap();
    let v = l.versiones(&id).unwrap();
    assert_eq!(v.iter().map(|x| x.numero).collect::<Vec<_>>(), [4, 3, 2, 1]);
    assert!(v[0].actual && !v[1].actual);
    assert_eq!(v[0].origen, "disco");
    assert!(v
        .iter()
        .all(|x| x.conservada && x.guardado == "chunks" && x.categoria == "texto"));
    let mut lect = Almacen::para_leer(&c.interna).unwrap();
    for x in &v {
        let d = lect.contenido(&x.huella.unwrap(), &x.guardado).unwrap();
        assert_eq!(d, esperado[usize::try_from(x.numero - 1).unwrap()]);
    }
    // Y el escritor sigue: otra versión y se lee igual.
    pausa();
    escribir(&c.raiz, "nota.txt", b"version 5\n");
    assert_eq!(c.aplicar(&["nota.txt"]).resumen.versiones, 1);
    let v5 = &Lector::abrir(&c.interna).unwrap().versiones(&id).unwrap()[0];
    assert_eq!(
        lect.contenido(&v5.huella.unwrap(), "chunks").unwrap(),
        b"version 5\n"
    );
    // Un documento entero se lee de `whole\`.
    let doc = id_de(&c, "informe.docx");
    let vd = &l.versiones(&doc).unwrap()[0];
    assert_eq!(vd.guardado, "whole");
    assert_eq!(
        lect.contenido(&vd.huella.unwrap(), "whole").unwrap(),
        std::fs::read(c.raiz.join("informe.docx")).unwrap()
    );
}

/// D-59 (HU-1.16): un documento con más de 10 versiones conserva el contenido de las 10
/// últimas; las anteriores quedan en el historial sin contenido, con su entrada «purgar».
#[test]
fn d59_documento_con_mas_de_10_versiones() {
    let c = preparar("historial-diez", &reglas::plantilla());
    let mut contenidos = vec![std::fs::read(c.raiz.join("informe.docx")).unwrap()];
    for i in 2..=13u8 {
        pausa();
        let d = [0x50, 0x4B, 3, 4, 9, i, i, i, 0, 1, 2, 3];
        guardar_como_word(&c.raiz, "informe.docx", &d);
        contenidos.push(d.to_vec());
        assert_eq!(
            c.aplicar(&["informe.docx"]).resumen.versiones,
            1,
            "versión {i}"
        );
    }
    let id = id_de(&c, "informe.docx");
    let l = Lector::abrir(&c.interna).unwrap();
    let v = l.versiones(&id).unwrap();
    assert_eq!(v.len(), 13);
    let conservadas: Vec<i64> = v
        .iter()
        .filter(|x| x.conservada)
        .map(|x| x.numero)
        .collect();
    assert_eq!(conservadas, (4..=13).rev().collect::<Vec<_>>());
    for x in &v[10..] {
        assert_eq!(x.guardado, "none");
        assert!(x.huella.is_some(), "sigue con su huella");
        let p = c
            .interna
            .join("whole")
            .join(almacen::hex(&x.huella.unwrap()));
        assert!(!p.exists(), "v{}: su archivo en whole\\ se quita", x.numero);
    }
    let mut lect = Almacen::para_leer(&c.interna).unwrap();
    for x in &v[..10] {
        let d = lect.contenido(&x.huella.unwrap(), &x.guardado).unwrap();
        assert_eq!(d, contenidos[usize::try_from(x.numero - 1).unwrap()]);
    }
    let ev = l.eventos(&id).unwrap();
    assert_eq!(ev.iter().filter(|e| e.accion == "purgar").count(), 3);
    assert!(ev[0].detalle.as_deref().unwrap().ends_with("(v3)"));
    // Con 0 (sin límite), ya no se purga nada más.
    let conn = Connection::open(c.interna.join("space.sqlite")).unwrap();
    assert!(conn
        .execute("UPDATE space SET binary_versions_kept = -1", [])
        .is_err());
    conn.execute("UPDATE space SET binary_versions_kept = 0", [])
        .unwrap();
    drop(conn);
    pausa();
    guardar_como_word(&c.raiz, "informe.docx", &[0x50, 0x4B, 3, 4, 7, 7]);
    c.aplicar(&["informe.docx"]);
    let v = l.versiones(&id).unwrap();
    assert_eq!(v.iter().filter(|x| x.conservada).count(), 11);
    match atmosphere_core::registro::comprobar(l.conexion(), &l.datos().unwrap().space_id).unwrap()
    {
        atmosphere_core::registro::Comprobacion::Correcta { .. } => {}
        otra => panic!("{otra:?}"),
    }
}

/// Las cifras de líneas se calculan fuera de la cola y se guardan.
#[test]
fn cifras_de_lineas_se_guardan() {
    let c = preparar("historial-cifras", &reglas::plantilla());
    pausa();
    escribir(&c.raiz, "nota.txt", b"version 1\nnueva\notra\n");
    c.aplicar(&["nota.txt"]);
    let id = id_de(&c, "nota.txt");
    let l = Lector::abrir(&c.interna).unwrap();
    let v = l.versiones(&id).unwrap();
    assert_eq!(v[0].lineas, None);
    let mut lect = Almacen::para_leer(&c.interna).unwrap();
    let a = lect.contenido(&v[1].huella.unwrap(), "chunks").unwrap();
    let b = lect.contenido(&v[0].huella.unwrap(), "chunks").unwrap();
    let (mas, menos) =
        atmosphere_core::diferencias::cifras(&a, &b, Duration::from_millis(200)).unwrap();
    assert_eq!((mas, menos), (2, 0));
    c.cola()
        .anotar_cifras(vec![(v[0].version_id, mas, menos)])
        .unwrap();
    assert_eq!(l.versiones(&id).unwrap()[0].lineas, Some((2, 0)));
}

fn pausa() {
    std::thread::sleep(Duration::from_millis(20));
}
