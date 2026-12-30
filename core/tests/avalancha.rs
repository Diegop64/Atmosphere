//! Una avalancha de archivos nuevos (set Q de la fase 1, HU-1.44; `D-92`): cada grupo entra en
//! una sola transacción, con una revisión, y lo que cuesta no depende de lo grande que sea ya
//! la carpeta. Aquí solo la lista (elementos inventados); con archivos de verdad y la app
//! entera, en `app/tests/fase1_set_q.rs`.

#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Instant;

use atmosphere_core::cola::{Cola, ElementoDisco, ResumenDisco};
use atmosphere_core::db::rusqlite::{params, Connection};
use atmosphere_core::db::{self, migrate, DbKind};
use atmosphere_core::espacio::{self, Lector, NuevoEspacio};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_core::reconciliar::{self, CambioDisco, EnDisco, Observado};

const EQUIPO: [u8; 32] = [9u8; 32];

fn elemento(ruta: String, carpeta: bool, n: u64) -> ElementoDisco {
    ElementoDisco {
        ruta,
        carpeta,
        tamano: if carpeta { 0 } else { 100 + n % 900 },
        mtime_ns: 1_700_000_000_000_000_000 + i64::try_from(n).unwrap(),
        fs_id: Some(n + 1000),
        excluida: false,
    }
}

struct Lista {
    _dir: CarpetaDePrueba,
    raiz: PathBuf,
    interna: PathBuf,
    cola: Cola,
}

/// Una carpeta compartida con `carpetas` carpetas de 100 archivos.
fn lista(nombre: &str, carpetas: u64) -> Lista {
    let dir = CarpetaDePrueba::nueva(nombre).unwrap();
    let raiz = dir.ruta().join("Casa");
    std::fs::create_dir_all(&raiz).unwrap();
    let c = espacio::crear(&NuevoEspacio {
        raiz: &raiz,
        nombre: "Casa",
        raiz_volumen: dir.ruta(),
        volumen_id: "v",
        raiz_fs_id: None,
        equipo: &EQUIPO,
        reglas: &[],
    })
    .unwrap();
    let cola = Cola::abrir(&c.carpeta_interna, EQUIPO).unwrap();
    let (tx, rx) = mpsc::sync_channel(4);
    let h = std::thread::spawn(move || {
        for k in 0..carpetas {
            let mut v = vec![elemento(format!("c{k:04}"), true, k * 1000)];
            v.extend(
                (0..100).map(|i| elemento(format!("c{k:04}/a{i:02}.txt"), false, k * 1000 + i + 1)),
            );
            tx.send(Ok(v)).unwrap();
        }
    });
    cola.alta_inicial(rx).unwrap();
    h.join().unwrap();
    Lista {
        _dir: dir,
        raiz,
        interna: c.carpeta_interna,
        cola,
    }
}

/// `cuantos` archivos sueltos nuevos, repartidos por las carpetas que ya hay.
fn grupo(l: &Lista, carpetas: u64, desde: u64, cuantos: u64) -> reconciliar::Grupo {
    let e: Vec<ElementoDisco> = (desde..desde + cuantos)
        .map(|i| {
            elemento(
                format!("c{:04}/n{i:06}.txt", i % carpetas),
                false,
                1 << 40 | i,
            )
        })
        .collect();
    let obs: Vec<Observado> = e
        .iter()
        .map(|x| Observado {
            ruta: x.ruta.clone(),
            disco: Some(EnDisco {
                carpeta: false,
                tamano: x.tamano,
                mtime_ns: x.mtime_ns,
                fs_id: x.fs_id,
            }),
        })
        .collect();
    reconciliar::aplicar(&l.cola, &l.raiz, &obs, &mut |ruta, _| {
        e.iter().filter(|x| x.ruta == ruta).cloned().collect()
    })
    .unwrap()
}

fn cuenta(l: &Lista, sql: &str) -> i64 {
    Lector::abrir(&l.interna)
        .unwrap()
        .conexion()
        .query_row(sql, params![], |f| f.get(0))
        .unwrap()
}

#[test]
fn un_grupo_de_nuevos_es_una_revision_y_una_entrada_del_registro_por_archivo() {
    println!("[1/3] 3 grupos de 200 archivos nuevos en 10 carpetas que ya estaban");
    let l = lista("avalancha", 10);
    let (seq, reg) = (
        cuenta(&l, "SELECT seq FROM space"),
        cuenta(&l, "SELECT count(*) FROM log"),
    );
    for g in 0..3 {
        let r = grupo(&l, 10, g * 200, 200);
        assert_eq!(r.resumen.nuevos, 200);
        assert_eq!(r.resumen.seq, Some(seq + 1 + i64::try_from(g).unwrap()));
        assert!(r.hay_nuevos);
    }
    println!("[2/3] La lista, el historial y el registro");
    assert_eq!(cuenta(&l, "SELECT seq FROM space"), seq + 3);
    assert_eq!(
        cuenta(&l, "SELECT count(*) FROM log WHERE action = 'crear'"),
        reg + 600
    );
    assert_eq!(
        cuenta(&l, "SELECT count(*) FROM entries WHERE name LIKE 'n%'"),
        600
    );
    assert_eq!(
        cuenta(
            &l,
            "SELECT count(*) FROM entry_revs r JOIN entries e USING (file_id)
              WHERE e.name LIKE 'n%' AND r.seq_from = e.created_seq AND e.created_seq <= (SELECT seq FROM space)"
        ),
        600
    );
    println!("[3/3] Otra vez los mismos: nada nuevo, ninguna revisión");
    let r = grupo(&l, 10, 0, 200);
    assert_eq!(r.resumen.nuevos, 0);
    assert_eq!(cuenta(&l, "SELECT seq FROM space"), seq + 3);
}

/// Una carpeta que entra con lo suyo, varios niveles por debajo de otra que ya está, y un
/// archivo cuya carpeta no está en la lista (no entra).
#[test]
fn lo_nuevo_cuelga_de_su_carpeta_sin_recorrer_las_demas() {
    let l = lista("avalancha-arbol", 3);
    let v = vec![
        elemento("c0001/x".into(), true, 1 << 41),
        elemento("c0001/x/y".into(), true, 1 << 41 | 1),
        elemento("c0001/x/y/z.txt".into(), false, 1 << 41 | 2),
    ];
    let r: ResumenDisco = l.cola.aplicar_disco(vec![CambioDisco::Nuevos(v)]).unwrap();
    assert_eq!(r.nuevos, 3);
    let r = l
        .cola
        .aplicar_disco(vec![
            CambioDisco::Nuevos(vec![elemento("c0001/x/y/w.txt".into(), false, 1 << 42)]),
            CambioDisco::Nuevos(vec![elemento("no está/a.txt".into(), false, 1 << 43)]),
        ])
        .unwrap();
    assert_eq!(r.nuevos, 1);
    let lector = Lector::abrir(&l.interna).unwrap();
    assert!(lector.id_de_ruta("c0001/x/y/w.txt").unwrap().is_some());
    assert!(lector.id_de_ruta("no está/a.txt").unwrap().is_none());
    assert_eq!(
        cuenta(
            &l,
            "SELECT count(*) FROM log WHERE target IN ('c0001/x', 'c0001/x/y/w.txt')"
        ),
        2,
        "una entrada por lo más alto que entra"
    );
}

/// Encontrar un elemento por su nombre no repasa su carpeta (migración 9). Una base de la v8
/// pasa a la v9 con lo que tenía.
#[test]
fn buscar_por_nombre_usa_el_indice() {
    let mut conn = Connection::open_in_memory().unwrap();
    db::configure(&conn).unwrap();
    migrate(&mut conn, &DbKind::Space.migrations()[..8]).unwrap();
    for (id, padre, nombre) in [(1u8, None, "Casa"), (2, Some(1u8), "a.txt")] {
        conn.execute(
            "INSERT INTO entries (file_id, parent_id, name, name_key, kind, created_seq, changed_seq)
             VALUES (?1, ?2, ?3, ?3, 'carpeta', 1, 1)",
            params![[id; 16], padre.map(|p| [p; 16]), nombre],
        )
        .unwrap();
    }
    let plan = |c: &Connection, q: &str| -> String {
        c.query_row(&format!("EXPLAIN QUERY PLAN {q}"), [], |f| f.get(3))
            .unwrap()
    };
    let por_clave =
        "SELECT file_id FROM entries WHERE parent_id = x'00' AND name_key = 'a' AND deleted = 0";
    assert!(!plan(&conn, por_clave).contains("name_key=?"), "así era");
    assert_eq!(migrate(&mut conn, DbKind::Space.migrations()).unwrap(), 9);
    for q in [
        por_clave,
        "SELECT file_id FROM entries WHERE parent_id = x'00' AND name_key = 'a' AND name = 'a' AND kind = 'carpeta' AND deleted = 0",
    ] {
        assert!(plan(&conn, q).contains("(parent_id=? AND name_key=?)"), "{}", plan(&conn, q));
    }
    // Lo de una carpeta entera, como siempre.
    assert!(
        plan(&conn, "SELECT file_id FROM entries WHERE parent_id = x'00'")
            .contains("(parent_id=?)")
    );
    let n: i64 = conn
        .query_row("SELECT count(*) FROM entries", [], |f| f.get(0))
        .unwrap();
    assert_eq!(n, 2);
}

/// Medida (no se exige nada): lo que tarda un grupo según lo grande que sea la carpeta.
#[test]
#[ignore = "medida: cargo test --release -p atmosphere-core --test avalancha -- --ignored --nocapture"]
fn medida_segun_el_tamano_de_la_carpeta() {
    for carpetas in [100u64, 1000, 5000] {
        let l = lista("avalancha-medida", carpetas);
        // Lo que ya estaba, con su historial preparado.
        Connection::open(l.interna.join("space.sqlite"))
            .unwrap()
            .execute("UPDATE disk_state SET status = 'ok'", [])
            .unwrap();
        let t = Instant::now();
        for g in 0..10 {
            grupo(&l, carpetas, g * 500, 500);
        }
        println!(
            "{:>7} archivos: {:>8.1} ms por grupo de 500",
            carpetas * 100,
            t.elapsed().as_secs_f64() * 100.0
        );
        let lector = Lector::abrir(&l.interna).unwrap();
        let ms = |que: &str, f: &dyn Fn()| {
            let t = Instant::now();
            f();
            println!(
                "         {que:<14} {:>7.1} ms",
                t.elapsed().as_secs_f64() * 1000.0
            );
        };
        ms("resumen", &|| {
            let _ = lector.resumen().unwrap();
        });
        ms("por_indexar", &|| {
            let _ = lector.por_indexar().unwrap();
        });
        ms("ocupacion", &|| {
            let _ = lector.ocupacion().unwrap();
        });
        ms("grandes", &|| drop(lector.grandes().unwrap()));
        ms("restauraciones", &|| {
            drop(lector.restauraciones_pendientes().unwrap())
        });
        ms("ajustes", &|| {
            let _ = lector.ajustes().unwrap();
        });
        ms("pendientes", &|| {
            drop(atmosphere_core::indexar::pendientes(lector.conexion(), &l.raiz).unwrap())
        });
    }
}

/// El diario de la base crece mientras entran muchos archivos; al quedarse quieto, se vuelca y
/// devuelve el sitio al disco (`D-94`).
#[test]
fn el_diario_devuelve_el_sitio_al_acabar() {
    let l = lista("diario", 300);
    let diario = l.interna.join("space.sqlite-wal");
    let largo = || std::fs::metadata(&diario).map_or(0, |m| m.len());
    let antes = largo();
    assert!(antes > 40 << 20, "solo {antes} bytes: no prueba nada");
    let t = Instant::now();
    while largo() > 0 {
        assert!(t.elapsed().as_secs() < 20, "sigue ocupando {}", largo());
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert_eq!(
        Lector::abrir(&l.interna)
            .unwrap()
            .resumen()
            .unwrap()
            .archivos,
        30_000
    );
}
