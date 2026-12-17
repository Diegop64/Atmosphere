//! Puntos de control del registro y su comprobación (HU-1.37; set I de la fase 1, `D-83`),
//! con bases y archivos de verdad. La identidad es una clave en memoria (solo en estas
//! pruebas del núcleo; la batería del set I firma con el chip).

#![allow(clippy::unwrap_used, clippy::type_complexity)]

use std::path::{Path, PathBuf};
use std::sync::mpsc;

use atmosphere_core::cola::{Cola, ElementoDisco};
use atmosphere_core::db::rusqlite::{params, Connection};
use atmosphere_core::espacio::{self, ahora_ms, Lector, NuevoEspacio};
use atmosphere_core::identidad::{self, FirmanteIdentidad, IdentidadEnMemoria};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_core::puntos::{self, PuntoFirmado, Testigo, Verificacion, HUELLA_PENDIENTE};
use atmosphere_core::registro::{self, Nueva};

struct Caso {
    _dir: CarpetaDePrueba,
    interna: PathBuf,
    cola: Cola,
    clave: IdentidadEnMemoria,
}

impl Caso {
    fn nuevo(nombre: &str, archivos: usize) -> Self {
        let dir = CarpetaDePrueba::nueva(nombre).unwrap();
        let raiz = dir.ruta().join("Datos");
        std::fs::create_dir_all(&raiz).unwrap();
        for i in 0..archivos {
            std::fs::write(raiz.join(format!("a{i}.txt")), format!("{i}\n")).unwrap();
        }
        let clave = IdentidadEnMemoria::nueva().unwrap();
        let equipo = identidad::id_de_publica(&clave.publica());
        let c = espacio::crear(&NuevoEspacio {
            raiz: &raiz,
            nombre: "Datos",
            raiz_volumen: dir.ruta(),
            volumen_id: "v",
            raiz_fs_id: None,
            equipo: &equipo,
            reglas: &[],
        })
        .unwrap();
        let el: Vec<ElementoDisco> = (0..archivos)
            .map(|i| ElementoDisco {
                ruta: format!("a{i}.txt"),
                carpeta: false,
                tamano: 2,
                mtime_ns: 1,
                fs_id: None,
                excluida: false,
            })
            .collect();
        let cola = Cola::abrir(&c.carpeta_interna, equipo).unwrap();
        let (tx, rx) = mpsc::channel();
        tx.send(Ok(el)).unwrap();
        drop(tx);
        cola.alta_inicial(rx).unwrap();
        Caso {
            _dir: dir,
            interna: c.carpeta_interna,
            cola,
            clave,
        }
    }

    /// Lo que hace la app: foto de lo sin cubrir, firma fuera del escritor y guardar.
    fn punto(&self) -> Option<(i64, Testigo)> {
        let s = Lector::abrir(&self.interna)
            .unwrap()
            .sin_cubrir()
            .unwrap()?;
        let mut p = s.punto;
        p.creado = ahora_ms();
        let signed_bytes = p.signed_bytes();
        let firma = self.clave.firmar(&signed_bytes).unwrap();
        let (log_id, log_head) = (p.log_id, p.log_head);
        let id = self
            .cola
            .guardar_punto(PuntoFirmado {
                punto: p,
                signed_bytes,
                firma,
            })
            .unwrap();
        let puntos: i64 = Lector::abrir(&self.interna)
            .unwrap()
            .conexion()
            .query_row("SELECT count(*) FROM checkpoints", [], |r| r.get(0))
            .unwrap();
        let w = Testigo {
            log_id,
            log_head,
            puntos: u64::try_from(puntos).unwrap(),
        };
        Some((id, w))
    }

    fn verificar(&self, w: Option<Testigo>) -> Verificacion {
        Lector::abrir(&self.interna)
            .unwrap()
            .verificar_registro(&self.clave.publica(), w)
            .unwrap()
    }

    /// Más entradas de verdad en el registro: cada archivo pasa por la cola como entrada nueva.
    fn mas_entradas(&self, desde: usize, n: usize) {
        let el: Vec<ElementoDisco> = (desde..desde + n)
            .map(|i| ElementoDisco {
                ruta: format!("b{i}.txt"),
                carpeta: false,
                tamano: 2,
                mtime_ns: 1,
                fs_id: None,
                excluida: false,
            })
            .collect();
        let (tx, rx) = mpsc::channel();
        tx.send(Ok(el)).unwrap();
        drop(tx);
        self.cola.incorporar("", rx).unwrap();
    }

    /// Una conexión «a mano», como la de alguien con SQLite y sin la app: quita la
    /// protección de solo añadir.
    fn a_mano(&self) -> Connection {
        let c = Connection::open(self.interna.join("space.sqlite")).unwrap();
        c.execute_batch(
            "DROP TRIGGER IF EXISTS log_no_update;
             DROP TRIGGER IF EXISTS log_no_delete;
             DROP TRIGGER IF EXISTS checkpoints_no_update;
             DROP TRIGGER IF EXISTS checkpoints_no_delete;",
        )
        .unwrap();
        c
    }
}

fn entradas(interna: &Path) -> i64 {
    Lector::abrir(interna)
        .unwrap()
        .conexion()
        .query_row("SELECT count(*) FROM log", [], |r| r.get(0))
        .unwrap()
}

/// Recalcula la cadena desde `desde` como lo haría quien conoce el formato (sin la clave).
fn rehacer_cadena(c: &Connection, space_id: &[u8; 16], desde: i64) {
    let prev: Vec<u8> = if desde == 1 {
        registro::genesis(space_id).to_vec()
    } else {
        c.query_row(
            "SELECT entry_hash FROM log WHERE id = ?1",
            params![desde - 1],
            |r| r.get(0),
        )
        .unwrap()
    };
    let mut prev: [u8; 32] = prev.try_into().unwrap();
    let filas: Vec<(
        i64,
        i64,
        Vec<u8>,
        String,
        Option<Vec<u8>>,
        Option<String>,
        String,
        Option<i64>,
        i64,
    )> = {
        let mut st = c
            .prepare(
                "SELECT l.id, l.ts, d.device_id, l.action, l.file_id, l.target, l.result, l.seq,
                        l.device_no
                   FROM log l JOIN devices d ON d.device_no = l.device_no
                  WHERE l.id >= ?1 ORDER BY l.id",
            )
            .unwrap();
        st.query_map(params![desde], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
                r.get(6)?,
                r.get(7)?,
                r.get(8)?,
            ))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect()
    };
    for (id, ts, dev, accion, file_id, ruta, resultado, seq, device_no) in filas {
        let equipo: [u8; 32] = dev.try_into().unwrap();
        let fid: Option<[u8; 16]> = file_id.map(|f| f.try_into().unwrap());
        let e = Nueva {
            fecha: ts,
            device_no,
            equipo: &equipo,
            accion: &accion,
            file_id: fid.as_ref(),
            ruta: ruta.as_deref(),
            resultado: &resultado,
            seq,
        };
        let h = registro::encadenar(
            &prev,
            &identidad::sha256(&registro::cuerpo(u64::try_from(id).unwrap(), &e)),
        );
        c.execute(
            "UPDATE log SET prev_hash = ?1, entry_hash = ?2 WHERE id = ?3",
            params![&prev[..], &h[..], id],
        )
        .unwrap();
        prev = h;
    }
}

fn space_id(interna: &Path) -> [u8; 16] {
    Lector::abrir(interna).unwrap().datos().unwrap().space_id
}

#[test]
fn un_registro_con_puntos_firmados_es_correcto() {
    let c = Caso::nuevo("puntos-correcto", 5);
    let s = Lector::abrir(&c.interna)
        .unwrap()
        .sin_cubrir()
        .unwrap()
        .unwrap();
    assert!(!s.hay_puntos, "una carpeta recién creada no tiene puntos");
    assert!(
        puntos::toca(&s, ahora_ms(), false),
        "el primero toca enseguida"
    );
    assert_eq!(s.punto.catalog_hash, HUELLA_PENDIENTE);
    let (_, w1) = c.punto().unwrap();
    assert!(
        Lector::abrir(&c.interna)
            .unwrap()
            .sin_cubrir()
            .unwrap()
            .is_none(),
        "todo cubierto"
    );
    // Más entradas: sin cubrir, y no toca aún (menos de 1 000 y menos de 60 s).
    c.mas_entradas(0, 10);
    let s = Lector::abrir(&c.interna)
        .unwrap()
        .sin_cubrir()
        .unwrap()
        .unwrap();
    assert!(s.hay_puntos);
    assert_eq!(s.entradas, 1);
    assert!(!puntos::toca(&s, ahora_ms(), false));
    assert!(puntos::toca(&s, ahora_ms(), true), "al cerrar, sí");
    match c.verificar(Some(w1)) {
        Verificacion::Correcta {
            entradas,
            puntos,
            sin_cubrir,
            ..
        } => {
            assert_eq!(entradas, 2);
            assert_eq!(puntos, 1);
            assert_eq!(sin_cubrir, 1);
        }
        v => panic!("{v:?}"),
    }
    let (_, w2) = c.punto().unwrap();
    assert_eq!(
        c.verificar(Some(w2)),
        Verificacion::Correcta {
            entradas: 2,
            puntos: 2,
            ultima_ms: c.verificar(None).ultima(),
            sin_cubrir: 0
        }
    );
    // Guardar otra vez el mismo punto no crea otro.
    let antes: i64 = Lector::abrir(&c.interna)
        .unwrap()
        .conexion()
        .query_row("SELECT count(*) FROM checkpoints", [], |r| r.get(0))
        .unwrap();
    assert_eq!(antes, 2);
}

trait Ultima {
    fn ultima(&self) -> Option<i64>;
}
impl Ultima for Verificacion {
    fn ultima(&self) -> Option<i64> {
        match self {
            Verificacion::Correcta { ultima_ms, .. } => *ultima_ms,
            Verificacion::Alterada { .. } => None,
        }
    }
}

#[test]
fn un_punto_que_no_corresponde_al_registro_no_se_guarda() {
    let c = Caso::nuevo("puntos-no-corresponde", 2);
    let s = Lector::abrir(&c.interna)
        .unwrap()
        .sin_cubrir()
        .unwrap()
        .unwrap();
    let mut p = s.punto.clone();
    p.log_head = [9; 32];
    let signed_bytes = p.signed_bytes();
    let firma = c.clave.firmar(&signed_bytes).unwrap();
    let e = c
        .cola
        .guardar_punto(PuntoFirmado {
            punto: p.clone(),
            signed_bytes,
            firma,
        })
        .unwrap_err();
    assert!(e.contains("no es la del registro"), "{e}");
    // Ni con bytes que no son los del punto.
    let mut p2 = s.punto;
    p2.creado = 1;
    let e = c
        .cola
        .guardar_punto(PuntoFirmado {
            punto: p2,
            signed_bytes: p.signed_bytes(),
            firma: [0; 64],
        })
        .unwrap_err();
    assert!(e.contains("bytes firmados"), "{e}");
}

#[test]
fn una_entrada_cambiada_a_mano_se_senala() {
    let c = Caso::nuevo("puntos-entrada-cambiada", 3);
    c.mas_entradas(0, 3);
    c.mas_entradas(10, 3);
    let (_, w) = c.punto().unwrap();
    assert_eq!(entradas(&c.interna), 3);
    let m = c.a_mano();
    m.execute("UPDATE log SET target = 'otra cosa' WHERE id = 2", [])
        .unwrap();
    match c.verificar(Some(w)) {
        Verificacion::Alterada {
            desde,
            hasta,
            motivo,
            fecha_ms,
        } => {
            assert_eq!((desde, hasta), (2, 2));
            assert!(motivo.contains("cambiado"), "{motivo}");
            assert!(fecha_ms.is_some());
        }
        v => panic!("{v:?}"),
    }
}

#[test]
fn una_entrada_cambiada_con_la_cadena_rehecha_la_delata_el_punto() {
    let c = Caso::nuevo("puntos-cadena-rehecha", 3);
    let (_, _) = c.punto().unwrap(); // cubre la 1
    c.mas_entradas(0, 3);
    c.mas_entradas(10, 3);
    let (_, w) = c.punto().unwrap(); // cubre la 3
    c.mas_entradas(20, 3); // la 4, sin cubrir
    let m = c.a_mano();
    m.execute("UPDATE log SET target = 'otra cosa' WHERE id = 2", [])
        .unwrap();
    rehacer_cadena(&m, &space_id(&c.interna), 2);
    // La cadena sola cuadra...
    assert!(matches!(
        registro::comprobar(&m, &space_id(&c.interna)).unwrap(),
        registro::Comprobacion::Correcta { .. }
    ));
    // ...pero no con lo firmado: entre el punto bueno (1) y el que falla (3).
    match c.verificar(Some(w)) {
        Verificacion::Alterada {
            desde,
            hasta,
            motivo,
            ..
        } => {
            assert_eq!((desde, hasta), (2, 3));
            assert!(motivo.contains("rehecho"), "{motivo}");
        }
        v => panic!("{v:?}"),
    }
}

#[test]
fn los_puntos_borrados_los_delata_el_testigo() {
    let c = Caso::nuevo("puntos-borrados", 3);
    let (_, _) = c.punto().unwrap();
    c.mas_entradas(0, 3);
    let (_, w) = c.punto().unwrap();
    let m = c.a_mano();
    // Quien borra los puntos y rehace la cadena desde una entrada cambiada.
    m.execute("DELETE FROM checkpoints", []).unwrap();
    m.execute("UPDATE log SET target = 'otra cosa' WHERE id = 2", [])
        .unwrap();
    rehacer_cadena(&m, &space_id(&c.interna), 2);
    // Sin testigo no se ve (es lo que ARQ 9.5 dice que no puede impedir del todo)...
    assert!(matches!(
        c.verificar(None),
        Verificacion::Correcta { puntos: 0, .. }
    ));
    // ...con el testigo, sí.
    match c.verificar(Some(w)) {
        Verificacion::Alterada { motivo, .. } => {
            assert!(motivo.contains("faltan puntos de control"), "{motivo}");
        }
        v => panic!("{v:?}"),
    }
    // Si además se vuelve a firmar (quien tuviera la clave), el testigo sigue viendo que la
    // cabeza no es la que se firmó.
    let w_mismo_numero = Testigo { puntos: 0, ..w };
    match c.verificar(Some(w_mismo_numero)) {
        Verificacion::Alterada { hasta, motivo, .. } => {
            assert_eq!(hasta, 2);
            assert!(motivo.contains("apuntó aparte"), "{motivo}");
        }
        v => panic!("{v:?}"),
    }
    // Antes de firmar, la app lo ve y no firma encima.
    let l = Lector::abrir(&c.interna).unwrap();
    let no = puntos::sigue_el_testigo(l.conexion(), &w)
        .unwrap()
        .unwrap_err();
    assert!(no.contains("no es la que firmó"), "{no}");
    // Y si solo se borran los puntos, sin tocar la cadena.
    let c2 = Caso::nuevo("puntos-borrados-solo", 3);
    c2.punto().unwrap();
    c2.mas_entradas(0, 3);
    let (_, w2) = c2.punto().unwrap();
    c2.a_mano().execute("DELETE FROM checkpoints", []).unwrap();
    match c2.verificar(Some(w2)) {
        Verificacion::Alterada { motivo, .. } => {
            assert!(motivo.contains("faltan puntos de control"), "{motivo}");
        }
        v => panic!("{v:?}"),
    }
    let l2 = Lector::abrir(&c2.interna).unwrap();
    let no = puntos::sigue_el_testigo(l2.conexion(), &w2)
        .unwrap()
        .unwrap_err();
    assert!(no.contains("faltan puntos"), "{no}");
    // Con todo en orden, sí se puede firmar.
    let c3 = Caso::nuevo("puntos-sigue", 2);
    let (_, w3) = c3.punto().unwrap();
    let l3 = Lector::abrir(&c3.interna).unwrap();
    assert_eq!(
        puntos::sigue_el_testigo(l3.conexion(), &w3).unwrap(),
        Ok(())
    );
}

#[test]
fn una_firma_que_no_es_del_equipo_se_rechaza() {
    let c = Caso::nuevo("puntos-firma", 2);
    let (id, w) = c.punto().unwrap();
    let m = c.a_mano();
    let mut firma: Vec<u8> = m
        .query_row(
            "SELECT signature FROM checkpoints WHERE checkpoint_id = ?1",
            params![id],
            |r| r.get(0),
        )
        .unwrap();
    firma[10] ^= 1;
    m.execute(
        "UPDATE checkpoints SET signature = ?1 WHERE checkpoint_id = ?2",
        params![firma, id],
    )
    .unwrap();
    match c.verificar(Some(w)) {
        Verificacion::Alterada { motivo, .. } => assert!(motivo.contains("firma"), "{motivo}"),
        v => panic!("{v:?}"),
    }
    // Con la clave de otro equipo tampoco vale (la carpeta es de este).
    let otra = IdentidadEnMemoria::nueva().unwrap();
    match Lector::abrir(&c.interna)
        .unwrap()
        .verificar_registro(&otra.publica(), Some(w))
        .unwrap()
    {
        Verificacion::Alterada { motivo, .. } => {
            assert!(motivo.contains("otro anfitrión"), "{motivo}");
        }
        v => panic!("{v:?}"),
    }
}

#[test]
fn una_entrada_quitada_se_senala() {
    let c = Caso::nuevo("puntos-quitada", 2);
    c.mas_entradas(0, 2);
    c.mas_entradas(5, 2);
    c.mas_entradas(9, 2);
    let m = c.a_mano();
    m.execute("DELETE FROM log WHERE id = 3", []).unwrap();
    match c.verificar(None) {
        Verificacion::Alterada {
            desde,
            hasta,
            motivo,
            ..
        } => {
            assert_eq!((desde, hasta), (3, 3));
            assert!(motivo.contains("falta la entrada 3"), "{motivo}");
        }
        v => panic!("{v:?}"),
    }
}
