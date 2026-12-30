//! El freno de seguridad ante cambios masivos (set P de la fase 1, HU-1.39; `D-44`, `D-91`),
//! con base, almacén y archivos de verdad. La batería `app/tests/fase1_set_p.rs` lo prueba con
//! la app entera.

#![allow(clippy::unwrap_used)]

mod caso;

use atmosphere_core::actividad::{self, Filtro};
use atmosphere_core::cola::{Cola, Decision};
use atmosphere_core::db::rusqlite::params;
use atmosphere_core::freno::{self, Evento, Origen, Periodo, Tipo};
use atmosphere_core::papelera;
use atmosphere_core::reconciliar::{self, CambioDisco, Observado};

use caso::*;

fn textos(carpeta: &str, n: usize) -> Vec<(String, Vec<u8>)> {
    (0..n)
        .map(|i| {
            (
                format!("{carpeta}/t{i:03}.txt"),
                format!("{carpeta} {i}\n").repeat(5).into_bytes(),
            )
        })
        .collect()
}

fn caso(nombre: &str, archivos: &[(String, Vec<u8>)], numero: u32) -> Caso {
    let a: Vec<(&str, Vec<u8>)> = archivos
        .iter()
        .map(|x| (x.0.as_str(), x.1.clone()))
        .collect();
    let c = Caso::nuevo(nombre, &a);
    c.cola().poner_freno(numero, 0).unwrap();
    c
}

fn eventos(c: &Caso) -> Vec<Evento> {
    // El freno se mira justo después de responder: otra petición cualquiera espera a eso.
    c.cola().quitar_intencion(-1).unwrap();
    freno::eventos(c.lector().conexion()).unwrap()
}

fn borrar_fuera(c: &Caso, rutas: &[String]) {
    for r in rutas {
        let p = c.raiz.join(r);
        if p.is_dir() {
            std::fs::remove_dir_all(p).unwrap();
        } else {
            std::fs::remove_file(p).unwrap();
        }
    }
    let r: Vec<&str> = rutas.iter().map(String::as_str).collect();
    c.aplicar(&r);
}

/// Borrar fuera más del número salta una vez; los de dentro de una carpeta cuentan uno a uno;
/// añadir no cuenta. «Restaurar lo eliminado» sabe qué sacar y qué no se puede.
#[test]
fn borrar_mucho_fuera_salta_y_se_puede_restaurar() {
    let mut archivos = textos("a", 8);
    archivos.extend(textos("b", 8));
    archivos.push(("a/foto.jpg".into(), jpeg(5_000, 1)));
    let c = caso("freno-borrar", &archivos, 10);

    let nuevos: Vec<String> = (0..40).map(|i| format!("nuevo{i}.txt")).collect();
    for r in &nuevos {
        escribir(&c.raiz, r, r.as_bytes());
    }
    c.aplicar(&nuevos.iter().map(String::as_str).collect::<Vec<_>>());
    // Cambiar lo recién llegado tampoco: es una copia que no había terminado.
    for r in &nuevos {
        c.cambiar(r, b"entero, por fin\n");
    }
    assert!(eventos(&c).is_empty(), "añadir no cuenta");

    let antes = c.seq();
    borrar_fuera(&c, &["a".to_string()]);
    assert!(eventos(&c).is_empty(), "9 de 10");
    borrar_fuera(&c, &["b/t000.txt".to_string(), "b/t001.txt".to_string()]);
    let e = eventos(&c);
    assert_eq!(e.len(), 1);
    let e = &e[0];
    assert_eq!((e.origen, e.periodo), (Origen::Disco, Periodo::Rafaga));
    assert_eq!((e.eliminados, e.modificados), (11, 0));
    assert_eq!(e.estado, "activo");
    assert!(e.desde_seq > antes);

    // Lo que sigue es la misma ráfaga.
    c.cambiar("b/t005.txt", b"otra cosa\n");
    borrar_fuera(&c, &["b/t002.txt".to_string()]);
    let e = eventos(&c);
    assert_eq!(e.len(), 1);
    assert_eq!((e[0].eliminados, e[0].modificados), (12, 1));

    let l = c.lector();
    let (lista, total) = freno::afectados(l.conexion(), &e[0], None).unwrap();
    assert_eq!((lista.len(), total), (13, 13));
    let foto = lista.iter().find(|x| x.ruta == "a/foto.jpg").unwrap();
    assert!(foto.tipo == Tipo::Eliminado && !foto.recuperable && !foto.vivo);
    let t5 = lista.iter().find(|x| x.ruta == "b/t005.txt").unwrap();
    assert!(t5.tipo == Tipo::Modificado && t5.recuperable && t5.vivo);
    assert_eq!(lista.iter().filter(|x| x.recuperable).count(), 12);
    let (dos, total) = freno::afectados(l.conexion(), &e[0], Some(2)).unwrap();
    assert_eq!((dos.len(), total), (2, 13));

    let cuales = freno::por_restaurar(l.conexion(), &e[0]).unwrap();
    assert_eq!(cuales.len(), 4, "la carpeta y tres sueltos");
    drop(l);
    let mut recuperados = 0;
    for id in cuales {
        let r = papelera::restaurar(c.cola(), &c.raiz, &id, &DiscoStd(&c.raiz)).unwrap();
        recuperados += r.archivos;
    }
    assert_eq!(recuperados, 11);
    for (r, d) in archivos
        .iter()
        .filter(|x| !x.0.ends_with(".jpg") && x.0 != "b/t005.txt")
    {
        assert_eq!(&std::fs::read(c.raiz.join(r)).unwrap(), d, "{r}");
    }
    let e = eventos(&c);
    assert_eq!((e.len(), e[0].eliminados), (1, 12), "restaurar no cuenta");
    assert!(freno::por_restaurar(c.lector().conexion(), &e[0])
        .unwrap()
        .is_empty());
    assert!(c
        .cola()
        .decidir_freno(
            e[0].id,
            Decision::Restaurado {
                recuperados,
                no_recuperables: 1
            }
        )
        .unwrap());
    assert!(!c.cola().decidir_freno(e[0].id, Decision::Aceptar).unwrap());
    let e = eventos(&c);
    assert_eq!(e[0].estado, "revertido");
    assert_eq!(
        (e[0].recuperados, e[0].no_recuperables),
        (Some(11), Some(1))
    );
    let pagina = actividad::pagina(c.lector().conexion(), &Filtro::default(), None, 1000).unwrap();
    let tipos: Vec<String> = pagina.entradas.into_iter().map(|x| x.tipo).collect();
    assert_eq!(tipos.iter().filter(|t| *t == "freno").count(), 1);
    assert_eq!(tipos.iter().filter(|t| *t == "freno_decidido").count(), 1);
    c.registro_correcto();
}

/// Lo que se hace en la app se cuenta aparte; «Entendido» empieza de cero; con 0 no hay freno
/// y al volver a activarlo no cuenta lo de antes; cambiar el número vale al momento.
#[test]
fn cada_origen_aparte_y_entendido_empieza_de_cero() {
    let mut archivos = textos("a", 30);
    archivos.extend(textos("b", 30));
    let c = caso("freno-origen", &archivos, 10);
    let r = |x: &str, de: usize, a: usize| -> Vec<String> {
        (de..a).map(|i| format!("{x}/t{i:03}.txt")).collect()
    };
    borrar_fuera(&c, &r("a", 0, 7));
    let v = r("b", 0, 7);
    c.enviar(&v.iter().map(String::as_str).collect::<Vec<_>>());
    assert!(eventos(&c).is_empty(), "7 y 7, cada uno lo suyo");
    let v = r("b", 7, 11);
    c.enviar(&v.iter().map(String::as_str).collect::<Vec<_>>());
    let e = eventos(&c);
    assert_eq!(e.len(), 1);
    assert_eq!((e[0].origen, e[0].eliminados), (Origen::Interfaz, 11));
    assert!(c.cola().decidir_freno(e[0].id, Decision::Aceptar).unwrap());
    let v = r("b", 11, 21);
    c.enviar(&v.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(eventos(&c).len(), 1, "diez más, desde cero");
    // Bajar el número vale con lo siguiente.
    c.cola().poner_freno(5, 0).unwrap();
    borrar_fuera(&c, &r("a", 7, 8));
    let e = eventos(&c);
    assert_eq!(
        (e.len(), e[0].origen, e[0].eliminados),
        (2, Origen::Disco, 8)
    );
    c.cola().decidir_freno(e[0].id, Decision::Aceptar).unwrap();
    // Desactivado, nada.
    c.cola().poner_freno(0, 0).unwrap();
    borrar_fuera(&c, &r("a", 8, 28));
    assert_eq!(eventos(&c).len(), 2);
    let ahora = atmosphere_core::espacio::ahora_ms() + 1;
    std::thread::sleep(std::time::Duration::from_millis(5));
    c.cola().poner_freno(5, ahora).unwrap();
    borrar_fuera(&c, &r("a", 28, 30));
    assert_eq!(eventos(&c).len(), 2, "lo de antes de activarlo no cuenta");
    c.registro_correcto();
}

/// Si la app se cierra entre los borrados y el aviso, salta al abrir; una ráfaga abierta sigue
/// siendo la misma, y una decidida no vuelve a salir.
#[test]
fn al_volver_a_abrir_se_mira_lo_que_quedo() {
    let mut c = caso("freno-reabrir", &textos("a", 40), 0);
    let r = |de: usize, a: usize| -> Vec<String> {
        (de..a).map(|i| format!("a/t{i:03}.txt")).collect()
    };
    borrar_fuera(&c, &r(0, 12));
    assert!(eventos(&c).is_empty());
    let abrir = |c: &mut Caso| {
        c.cola = None;
        c.cola = Some(Cola::abrir(&c.interna, EQUIPO).unwrap());
        c.cola().poner_freno(10, 0).unwrap();
    };
    abrir(&mut c);
    let e = eventos(&c);
    assert_eq!((e.len(), e[0].eliminados), (1, 12));
    abrir(&mut c);
    borrar_fuera(&c, &r(12, 15));
    let e = eventos(&c);
    assert_eq!((e.len(), e[0].eliminados), (1, 15), "la misma ráfaga");
    c.cola().decidir_freno(e[0].id, Decision::Aceptar).unwrap();
    abrir(&mut c);
    borrar_fuera(&c, &r(15, 20));
    assert_eq!(eventos(&c).len(), 1, "lo decidido no vuelve");
    abrir(&mut c);
    borrar_fuera(&c, &r(20, 26));
    let e = eventos(&c);
    assert_eq!(
        (e.len(), e[0].eliminados),
        (2, 11),
        "y lo siguiente sí cuenta"
    );
    c.registro_correcto();
}

/// Un programa que cifra: el texto pasa a ser binario. Cuenta por diez. Uno que cambia el
/// contenido y la extensión, también cuenta.
#[test]
fn lo_que_parece_cifrado_salta_antes() {
    let c = caso("freno-cifrado", &textos("a", 30), 100);
    let cifrar = |i: usize| {
        let d: Vec<u8> = (0..4_000u32)
            .map(|k| (k.wrapping_mul(2_654_435_761) >> 24) as u8 ^ (i as u8))
            .collect();
        c.cambiar(&format!("a/t{i:03}.txt"), &d);
    };
    (0..10).for_each(cifrar);
    assert!(eventos(&c).is_empty(), "10 × 10 no pasa de 100");
    cifrar(10);
    let e = eventos(&c);
    assert_eq!((e.len(), e[0].modificados), (1, 11));
    c.cola().decidir_freno(e[0].id, Decision::Aceptar).unwrap();
    c.cola().poner_freno(3, 0).unwrap();
    for i in 20..24 {
        c.mover(&format!("a/t{i:03}.txt"), &format!("a/n{i:03}.txt"));
    }
    assert_eq!(eventos(&c).len(), 1, "cambiar el nombre no cuenta");
    for i in 24..28 {
        c.mover(&format!("a/t{i:03}.txt"), &format!("a/t{i:03}.txt.locked"));
    }
    let e = eventos(&c);
    assert_eq!(
        (e.len(), e[0].modificados),
        (2, 4),
        "cambiar la extensión, sí"
    );
}

/// HU-1.41: si la carpeta entera no está en su sitio, nada se anota como borrado.
#[test]
fn sin_la_carpeta_nada_se_da_por_borrado() {
    let c = Caso::nuevo(
        "freno-sin-raiz",
        &[("a.txt", b"1\n".to_vec()), ("b/c.txt", b"2\n".to_vec())],
    );
    let raiz = c.raiz.clone();
    c.cola().con_raiz(Box::new(move || raiz.is_dir()));
    let otra = c.raiz.with_file_name("Fuera");
    std::fs::rename(&c.raiz, &otra).unwrap();
    let antes = c.seq();
    let cambios = vec![atmosphere_core::reconciliar::CambioDisco::Borrado {
        file_id: c.id("a.txt"),
        ruta: "a.txt".into(),
    }];
    assert_eq!(
        c.cola().aplicar_disco(cambios.clone()),
        Err(atmosphere_core::cola::SIN_RAIZ.to_string())
    );
    assert_eq!(c.seq(), antes);
    std::fs::rename(&otra, &c.raiz).unwrap();
    std::fs::remove_file(c.raiz.join("a.txt")).unwrap();
    assert_eq!(
        c.cola().aplicar_disco(cambios).unwrap().borrados,
        1,
        "con ella, sí"
    );
    let n: i64 = c
        .lector()
        .conexion()
        .query_row("SELECT count(*) FROM brake_events", params![], |f| f.get(0))
        .unwrap();
    assert_eq!(n, 0);
}

/// HU-1.41: lo que se vio faltar mientras la carpeta compartida no estaba no es un borrado si,
/// al ir a anotarlo, ella ha vuelto (y el archivo con ella). Lo que falta de verdad, sí.
#[test]
fn lo_que_falto_un_momento_no_es_un_borrado() {
    let c = caso("freno-vuelve", &textos("docs", 5), 0);
    let obs = |r: &str| Observado {
        ruta: r.into(),
        disco: None,
    };
    let mirar = |v: &[Observado]| {
        reconciliar::aplicar(c.cola(), &c.raiz, v, &mut |_, _| Vec::new()).unwrap()
    };
    let seq = c.seq();
    let g = mirar(&[obs("docs/t000.txt"), obs("docs/t001.txt"), obs("docs")]);
    assert_eq!((g.resumen.borrados, c.seq()), (0, seq));
    assert_eq!(g.reintentar, ["docs/t000.txt", "docs/t001.txt", "docs"]);
    std::fs::remove_file(c.raiz.join("docs/t001.txt")).unwrap();
    let g = mirar(&[obs("docs/t000.txt"), obs("docs/t001.txt")]);
    assert_eq!((g.resumen.borrados, c.seq()), (1, seq + 1));
    assert_eq!(g.reintentar, ["docs/t000.txt"]);
}

/// Con el disco ocupado, entre renombrar en el disco y anotarlo pueden pasar segundos. Quien
/// reconcilia ve que falta el de antes: no es un borrado (HU-1.44, `D-94`).
#[test]
fn lo_que_la_app_esta_renombrando_no_es_un_borrado() {
    let c = caso("freno-renombrando", &textos("docs", 5), 0);
    let (a, b) = ("docs/t000.txt", "docs/otro.txt");
    let id = c.id(a);
    let mirar = |v: &[&str]| {
        let obs: Vec<Observado> = v
            .iter()
            .map(|r| Observado {
                ruta: (*r).into(),
                disco: en_disco(&c.raiz.join(r)),
            })
            .collect();
        reconciliar::aplicar(c.cola(), &c.raiz, &obs, &mut |r, _| {
            elemento(&c.raiz, r, &[]).into_iter().collect()
        })
        .unwrap()
    };
    let seq = c.seq();
    let g = c.cola().organizando(vec![a.into(), b.into()]);
    std::fs::rename(c.raiz.join(a), c.raiz.join(b)).unwrap();
    // En grupos distintos, como puede pasar en una avalancha.
    assert_eq!(mirar(&[a]).reintentar, [a]);
    assert_eq!(mirar(&[b]).reintentar, [b]);
    assert_eq!(c.seq(), seq);
    let mover = CambioDisco::Mover {
        file_id: id,
        desde: a.into(),
        hacia: b.into(),
        fs_id: en_disco(&c.raiz.join(b)).unwrap().fs_id,
    };
    c.cola().organizar(vec![mover]).unwrap();
    drop(g);
    // Un borrado decidido antes de anotarlo llega después: tampoco cuenta.
    let tarde = CambioDisco::Borrado {
        file_id: id,
        ruta: a.into(),
    };
    assert_eq!(c.cola().aplicar_disco(vec![tarde]).unwrap().borrados, 0);
    let r = mirar(&[a, b]);
    assert!(r.reintentar.is_empty());
    assert_eq!(c.id(b), id);
    // Y soltado el aviso, lo que se borra de verdad se borra.
    std::fs::remove_file(c.raiz.join(b)).unwrap();
    assert_eq!(mirar(&[b]).resumen.borrados, 1);
}

/// Más de 100 borrados se confirman por partes, y se cuentan todos.
#[test]
fn un_grupo_grande_se_confirma_por_partes_y_se_cuenta_entero() {
    let c = caso("freno-partes", &textos("docs", 250), 0);
    let seq = c.seq();
    let obs: Vec<Observado> = (0..230)
        .map(|k| {
            let ruta = format!("docs/t{k:03}.txt");
            std::fs::remove_file(c.raiz.join(&ruta)).unwrap();
            Observado { ruta, disco: None }
        })
        .collect();
    let g = reconciliar::aplicar(c.cola(), &c.raiz, &obs, &mut |_, _| Vec::new()).unwrap();
    assert_eq!(g.resumen.borrados, 230);
    assert_eq!(g.resumen.seq, Some(seq + 3));
    assert_eq!(c.lector().resumen().unwrap().archivos, 20);
}
