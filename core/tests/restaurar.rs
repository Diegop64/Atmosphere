//! Restaurar una versión anterior (HU-1.17; set G de la fase 1, `D-69`): la versión nueva,
//! el disco, un cambio sin procesar que no se pierde, un documento restaurado como copia y la
//! recuperación tras morir a mitad (con la función `fallos`). Con bases, almacén y archivos
//! de verdad.

#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::time::Duration;

use atmosphere_core::almacen::Almacen;
use atmosphere_core::cola::Restauracion;
use atmosphere_core::cola::{Cola, ElementoDisco};
use atmosphere_core::db::rusqlite::params;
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

fn pausa() {
    std::thread::sleep(Duration::from_millis(20));
}

impl Caso {
    /// Lo que hace la app al restaurar: el temporal fuera del escritor y la petición.
    fn restaurar(&self, nombre: &str, desde: i64) -> Restauracion {
        let id = id_de(self, nombre);
        let l = Lector::abrir(&self.interna).unwrap();
        let v = l
            .versiones(&id)
            .unwrap()
            .into_iter()
            .find(|v| v.numero == desde)
            .unwrap();
        let rel = l.camino(&id).unwrap().unwrap()[1..]
            .iter()
            .map(|(_, n)| n.clone())
            .collect::<Vec<_>>()
            .join("/");
        let destino = atmosphere_core::cola::ruta_en(&self.raiz, &rel);
        let tmp = atmosphere_core::cola::preparar_temporal(
            &self.interna,
            &destino,
            &v.huella.unwrap(),
            &v.guardado,
        )
        .unwrap();
        self.cola().restaurar(id, desde, &self.raiz, &tmp).unwrap()
    }
}

fn contenido(c: &Caso, v: &espacio::VersionHistorial) -> Vec<u8> {
    Almacen::para_leer(&c.interna)
        .unwrap()
        .contenido(&v.huella.unwrap(), &v.guardado)
        .unwrap()
}

fn sin_temporales(raiz: &Path) {
    for e in std::fs::read_dir(raiz).unwrap() {
        let n = e.unwrap().file_name().to_string_lossy().into_owned();
        assert!(!n.contains(".atm-"), "queda un temporal: {n}");
    }
}

/// HU-1.17: restaurar la v3 de un archivo con 5 versiones deja una v6 «restauración» con el
/// contenido de la v3, en el disco y en el historial; la v4 y la v5 siguen.
#[test]
fn hu117_restaurar_la_v3_de_cinco() {
    let c = preparar("restaurar-v3", &reglas::plantilla());
    let mut esperado = vec![b"version 1\n".to_vec()];
    for i in 2..=5 {
        pausa();
        let d = format!("version {i}\nlinea {i}\n").into_bytes();
        escribir(&c.raiz, "nota.txt", &d);
        esperado.push(d);
        c.aplicar(&["nota.txt"]);
    }
    let seq_antes: i64 = Lector::abrir(&c.interna)
        .unwrap()
        .conexion()
        .query_row("SELECT seq FROM space", [], |f| f.get(0))
        .unwrap();
    let r = c.restaurar("nota.txt", 3);
    assert_eq!(
        r,
        Restauracion::Hecha {
            version: 6,
            seq: seq_antes + 1
        }
    );
    assert_eq!(std::fs::read(c.raiz.join("nota.txt")).unwrap(), esperado[2]);
    sin_temporales(&c.raiz);
    let id = id_de(&c, "nota.txt");
    let l = Lector::abrir(&c.interna).unwrap();
    let v = l.versiones(&id).unwrap();
    assert_eq!(v.len(), 6);
    assert_eq!(
        (
            v[0].numero,
            v[0].origen.as_str(),
            v[0].restaurada_de,
            v[0].actual
        ),
        (6, "restauracion", Some(3), true)
    );
    assert_eq!(v[0].huella, v[3].huella, "la v6 tiene la huella de la v3");
    assert_eq!(contenido(&c, &v[1]), esperado[4], "la v5 sigue");
    assert_eq!(contenido(&c, &v[2]), esperado[3], "la v4 sigue");
    let (status, intenciones): (String, i64) = l
        .conexion()
        .query_row(
            "SELECT (SELECT status FROM disk_state WHERE file_id = ?1),
                    (SELECT count(*) FROM intents WHERE kind = 'restaurar')",
            params![&id[..]],
            |f| Ok((f.get(0)?, f.get(1)?)),
        )
        .unwrap();
    assert_eq!((status.as_str(), intenciones), ("ok", 0));
    let ev = l.eventos(&id).unwrap();
    assert_eq!(ev[0].accion, "restaurar");
    assert_eq!(ev[0].detalle.as_deref(), Some("nota.txt (v3 → v6)"));
    match atmosphere_core::registro::comprobar(l.conexion(), &l.datos().unwrap().space_id).unwrap()
    {
        atmosphere_core::registro::Comprobacion::Correcta { .. } => {}
        otra => panic!("{otra:?}"),
    }
    // El reconciliador ve el archivo restaurado y no crea otra versión.
    pausa();
    let g = c.aplicar(&["nota.txt"]);
    assert_eq!(g.resumen.versiones, 0);
    assert_eq!(l.versiones(&id).unwrap().len(), 6);
}

/// DUD-38: si el archivo cambió en el disco y aún no se ha guardado, la restauración no lo
/// pisa: contesta «cambio en el disco», se guarda ese cambio y después se restaura.
#[test]
fn dud38_un_cambio_sin_guardar_no_se_pierde() {
    let c = preparar("restaurar-cambio", &reglas::plantilla());
    pausa();
    escribir(&c.raiz, "nota.txt", b"version 2\n");
    c.aplicar(&["nota.txt"]);
    pausa();
    // Cambio que la app aún no ha visto.
    escribir(&c.raiz, "nota.txt", b"cambio sin guardar, mas largo\n");
    assert_eq!(c.restaurar("nota.txt", 1), Restauracion::CambioEnDisco);
    assert_eq!(
        std::fs::read(c.raiz.join("nota.txt")).unwrap(),
        b"cambio sin guardar, mas largo\n",
        "el archivo sigue como estaba"
    );
    sin_temporales(&c.raiz);
    // Mismo tamaño y fecha que lo guardado, pero otro contenido: lo delata la huella al
    // apartarlo.
    c.aplicar(&["nota.txt"]);
    let antes = std::fs::metadata(c.raiz.join("nota.txt")).unwrap();
    {
        use std::io::{Seek, Write};
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .open(c.raiz.join("nota.txt"))
            .unwrap();
        f.seek(std::io::SeekFrom::Start(0)).unwrap();
        f.write_all(b"C").unwrap();
        f.set_modified(antes.modified().unwrap()).unwrap();
    }
    assert_eq!(c.restaurar("nota.txt", 1), Restauracion::CambioEnDisco);
    assert_eq!(
        std::fs::read(c.raiz.join("nota.txt")).unwrap(),
        b"Cambio sin guardar, mas largo\n"
    );
    sin_temporales(&c.raiz);
    // Lo que hace la app: guardar el cambio y volver a pedirla.
    let g = c.aplicar(&["nota.txt"]);
    assert_eq!(g.resumen.versiones, 1);
    assert_eq!(
        c.restaurar("nota.txt", 1),
        Restauracion::Hecha { version: 5, seq: 5 }
    );
    assert_eq!(
        std::fs::read(c.raiz.join("nota.txt")).unwrap(),
        b"version 1\n"
    );
    let id = id_de(&c, "nota.txt");
    let v = Lector::abrir(&c.interna).unwrap().versiones(&id).unwrap();
    assert_eq!(contenido(&c, &v[1]), b"Cambio sin guardar, mas largo\n");
    assert_eq!(contenido(&c, &v[2]), b"cambio sin guardar, mas largo\n");
}

/// Un documento restaurado es una copia: editarlo en su sitio no estropea la versión de la
/// que viene (que vive en `whole\`).
#[test]
fn documento_restaurado_es_una_copia() {
    let c = preparar("restaurar-doc", &reglas::plantilla());
    let v1 = std::fs::read(c.raiz.join("informe.docx")).unwrap();
    pausa();
    guardar_como_word(&c.raiz, "informe.docx", &[0x50, 0x4B, 3, 4, 2, 2, 2, 2]);
    c.aplicar(&["informe.docx"]);
    assert_eq!(
        c.restaurar("informe.docx", 1),
        Restauracion::Hecha { version: 3, seq: 3 }
    );
    assert_eq!(std::fs::read(c.raiz.join("informe.docx")).unwrap(), v1);
    // Escribir encima del restaurado (como el Bloc de notas) no toca la v1 ni la v3.
    pausa();
    escribir(&c.raiz, "informe.docx", &[0x50, 0x4B, 3, 4, 9, 9, 9, 9, 9]);
    c.aplicar(&["informe.docx"]);
    let id = id_de(&c, "informe.docx");
    let v = Lector::abrir(&c.interna).unwrap().versiones(&id).unwrap();
    assert_eq!(v.len(), 4);
    assert!(
        v[1].conservada && v[3].conservada,
        "v3 y v1 siguen guardadas"
    );
    assert_eq!(contenido(&c, &v[1]), v1);
    assert_eq!(contenido(&c, &v[3]), v1);
}

/// Una versión sin contenido (purgada o sobrescrita) no se puede restaurar.
#[test]
fn sin_contenido_no_se_restaura() {
    let c = preparar("restaurar-sin", &reglas::plantilla());
    pausa();
    // El Bloc de notas escribe encima: la v1 del documento se pierde.
    escribir(&c.raiz, "informe.docx", &[0x50, 0x4B, 3, 4, 5, 5]);
    c.aplicar(&["informe.docx"]);
    let id = id_de(&c, "informe.docx");
    let l = Lector::abrir(&c.interna).unwrap();
    let v1 = l.versiones(&id).unwrap().pop().unwrap();
    assert!(!v1.conservada);
    let destino = c.raiz.join("informe.docx");
    assert!(atmosphere_core::cola::preparar_temporal(
        &c.interna,
        &destino,
        &v1.huella.unwrap(),
        &v1.guardado
    )
    .is_err());
    let tmp = c.raiz.join(".x.tmp");
    std::fs::write(&tmp, b"x").unwrap();
    let e = c.cola().restaurar(id, 1, &c.raiz, &tmp).unwrap_err();
    assert!(e.contains("no se conserva"), "{e}");
    assert!(!tmp.exists(), "el temporal se borra");
}

/// `D-69`: si el proceso muere entre apartar y colocar, o entre colocar y confirmar, al
/// abrir la cola se recupera. El hijo es este mismo ejecutable, que muere de verdad
/// (`abort`) en el punto pedido (función `fallos`).
#[cfg(feature = "fallos")]
#[test]
fn d69_morir_a_mitad_y_recuperar() {
    for (punto, acabada) in [("restaurar-apartado", false), ("restaurar-colocado", true)] {
        let mut c = preparar(
            &format!("restaurar-muere-{}", &punto[10..]),
            &reglas::plantilla(),
        );
        pausa();
        escribir(&c.raiz, "nota.txt", b"version 2 actual\n");
        c.aplicar(&["nota.txt"]);
        drop(c.cola.take());
        let estado = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "hijo_que_restaura",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(atmosphere_core::fallos::VARIABLE, punto)
            .env("ATM_HIJO_RAIZ", &c.raiz)
            .env("ATM_HIJO_INTERNA", &c.interna)
            .status()
            .unwrap();
        assert!(!estado.success(), "{punto}: el hijo tenía que morir");
        let quedan: Vec<String> = std::fs::read_dir(&c.raiz)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|n| n.contains("atm-apartado"))
            .collect();
        assert_eq!(quedan.len(), 1, "{punto}: el apartado está en el disco");
        assert_eq!(
            c.raiz.join("nota.txt").exists(),
            acabada,
            "{punto}: el restaurado {}colocado",
            if acabada { "" } else { "no " }
        );
        // Abrir la cola recupera, antes de que nadie mire la carpeta.
        c.cola = Some(Cola::abrir(&c.interna, EQUIPO).unwrap());
        let esperado: &[u8] = if acabada {
            b"version 1\n"
        } else {
            b"version 2 actual\n"
        };
        assert_eq!(
            std::fs::read(c.raiz.join("nota.txt")).unwrap(),
            esperado,
            "{punto}"
        );
        sin_temporales(&c.raiz);
        let id = id_de(&c, "nota.txt");
        let l = Lector::abrir(&c.interna).unwrap();
        let v = l.versiones(&id).unwrap();
        assert_eq!(v.len(), if acabada { 3 } else { 2 }, "{punto}");
        let pend = l.restauraciones_pendientes().unwrap();
        if acabada {
            assert!(pend.is_empty());
            assert_eq!(v[0].restaurada_de, Some(1));
        } else {
            // Sigue pendiente: la app la volverá a intentar.
            assert_eq!(pend.len(), 1);
            assert_eq!((pend[0].desde, pend[0].ruta.as_str()), (1, "nota.txt"));
            assert_eq!(
                c.restaurar("nota.txt", 1),
                Restauracion::Hecha { version: 3, seq: 3 }
            );
            assert!(l.restauraciones_pendientes().unwrap().is_empty());
        }
    }
}

/// El hijo de [`d69_morir_a_mitad_y_recuperar`]: restaura la v1 de `nota.txt` y muere donde
/// diga `ATM_MORIR_EN`. Sin esas variables no hace nada.
#[test]
fn hijo_que_restaura() {
    let (Ok(raiz), Ok(interna)) = (
        std::env::var("ATM_HIJO_RAIZ"),
        std::env::var("ATM_HIJO_INTERNA"),
    ) else {
        return;
    };
    let c = Caso {
        _dir: CarpetaDePrueba::nueva("hijo-vacio").unwrap(),
        raiz: PathBuf::from(raiz),
        interna: PathBuf::from(interna),
        cola: Some(
            Cola::abrir(
                Path::new(&std::env::var("ATM_HIJO_INTERNA").unwrap()),
                EQUIPO,
            )
            .unwrap(),
        ),
    };
    let _ = c.restaurar("nota.txt", 1);
    panic!("el hijo tenía que morir antes de llegar aquí");
}
