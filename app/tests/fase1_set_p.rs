//! Batería de integración del set P de la fase 1 (`D-74`, `D-90`, `D-91`): el freno de cambios
//! masivos y las carpetas que dejan de estar en su sitio.
//!
//! - **HU-1.39**: borrar 150 archivos fuera de Atmosphere hace saltar el freno con el recuento
//!   y la lista exactos; «Restaurar lo eliminado» devuelve los textos y documentos, idénticos, y
//!   dice qué fotos no se pueden; «Entendido» empieza de cero; añadir 500 no lo dispara; el
//!   número se cambia sin reiniciar y con 0 no hay freno; también salta por lo borrado en la
//!   app y por lo borrado con la app cerrada; el proceso muere a mitad de restaurar.
//! - **HU-1.41**: cambiar de nombre o de sitio la carpeta, con la app abierta o cerrada, no
//!   anota ni un borrado; se ofrece la ruta nueva y se recoge lo que cambió mientras tanto; otra
//!   carpeta puesta en su lugar no se confunde con ella; el disco se suelta del todo.
//! - `fase1_set_p_admin_disco_que_se_quita`: un disco virtual de verdad (`diskpart` en Windows,
//!   `mount` en Linux) que se desconecta con la app en marcha, vuelve en otra letra y se
//!   expulsa. Necesita administrador.
//!
//! **Sin atajos:** la app es la de verdad (identidad en el chip) y lo que dice se contrasta con
//! el disco y con SQL propio. La ventana se revisa a mano.
//!
//! ```text
//! .\pruebas -Suave -Completas 1p
//! cargo test --release -p atmosphere-app --test fase1_set_p -- --ignored --nocapture --test-threads=1
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::too_many_lines)]

mod comun;

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use atmosphere_app::nucleo::{FiltroVista, InfoEspacio, Nucleo, TarjetaFreno};
use atmosphere_core::espacio;
use comun::{
    comprobar, escribir, esperar, esperar_arranque, esperar_listo, esperar_quieta, huella, id_de,
    info, integro, jpeg, lista_viva, morir_en, pdf, registro_correcto, segundos, seq_de, soy_hijo,
    temporales_en, texto_integro, verificar_aparte, Bateria, Hijo, Relato, Vivas,
};

const UN_MINUTO: Duration = Duration::from_secs(60);

fn pendientes(n: &Nucleo) -> Vec<TarjetaFreno> {
    n.aprobaciones().pendientes
}

/// Espera a que salte y la ráfaga acabe de contarse.
fn esperar_freno(
    n: &Nucleo,
    id: &str,
    eliminados: u64,
    modificados: u64,
) -> (TarjetaFreno, Duration) {
    let (_, t) = esperar(UN_MINUTO, "salta el freno", || {
        (info(n, id).freno.pendientes == 1).then_some(())
    });
    esperar_quieta(n, id);
    let p = pendientes(n);
    assert_eq!(p.len(), 1, "{p:?}");
    let p = p.into_iter().next().unwrap();
    assert_eq!(
        (p.eliminados, p.modificados),
        (eliminados, modificados),
        "{p:?}"
    );
    (p, t)
}

/// Borra del disco, como otro programa.
fn borrar(raiz: &Path, rutas: &[String]) {
    for r in rutas {
        std::fs::remove_file(raiz.join(r)).unwrap();
    }
}

fn rutas(carpeta: &str, de: usize, a: usize) -> Vec<String> {
    (de..a).map(|i| format!("{carpeta}/t{i:03}.txt")).collect()
}

/// Los archivos (rutas relativas) y la huella de cada uno.
fn contenido(raiz: &Path) -> BTreeMap<String, [u8; 32]> {
    comun::disco(raiz)
        .into_iter()
        .filter(|x| !x.1)
        .map(|(r, _)| {
            let h = huella(&std::fs::read(raiz.join(&r)).unwrap());
            (r, h)
        })
        .collect()
}

fn tipos(n: &Nucleo, id: &str, tipo: &str) -> usize {
    let f = FiltroVista {
        tipos: vec![tipo.into()],
        ..FiltroVista::default()
    };
    n.actividad(Some(id), &f, None).unwrap().total as usize
}

fn borrados(n: &Nucleo, id: &str) -> usize {
    ["papelera", "eliminado_fuera", "eliminado_sin_copia"]
        .iter()
        .map(|t| tipos(n, id, t))
        .sum()
}

/// Espera a que la carpeta deje de estar disponible por `tipo`.
fn esperar_falta(n: &Nucleo, id: &str, tipo: &str) -> (InfoEspacio, Duration) {
    esperar(UN_MINUTO, &format!("no disponible: {tipo}"), || {
        let i = info(n, id);
        i.falta
            .as_ref()
            .is_some_and(|f| f.tipo == tipo)
            .then_some(i)
    })
}

/// Espera a que vuelva y se haya leído entera.
fn esperar_vuelta(n: &Nucleo, id: &str) -> Duration {
    let (_, t) = esperar(Duration::from_secs(90), "vuelve", || {
        info(n, id).falta.is_none().then_some(())
    });
    esperar_arranque(n, id);
    esperar_listo(n, id, Duration::from_secs(300));
    esperar_quieta(n, id);
    t
}

/// La misma lista: ni una entrada más, ni una menos, ni con otro contenido.
fn sin_cambios(interna: &Path, antes: &Vivas, seq: i64, que: &str) {
    assert_eq!(seq_de(interna), seq, "{que}: no hay cambios nuevos");
    assert_eq!(&lista_viva(interna), antes, "{que}: la lista es la misma");
}

/// El hijo: hace la obra y muere donde toque.
#[test]
fn hijo_set_p() {
    let Some((h, obra)) = soy_hijo() else { return };
    let n = Nucleo::arrancar_en(&h.datos, &h.clave);
    match obra.split_once(' ') {
        Some(("restaurar", evento)) => {
            esperar_listo(&n, &h.espacio, Duration::from_secs(300));
            esperar_quieta(&n, &h.espacio);
            n.restaurar_freno(&h.espacio, evento.parse().unwrap())
                .unwrap();
        }
        _ => {
            esperar_falta(&n, &h.espacio, "movida");
            n.actualizar_ruta(&h.espacio).unwrap();
        }
    }
    panic!("el hijo tenía que morir antes de llegar aquí");
}

#[test]
#[ignore = "batería del set P de la fase 1 (D-74): .\\pruebas -Suave -Completas 1p"]
fn fase1_set_p_freno_y_carpeta_movida() {
    let mut r = Relato::empezar(
        "Set P",
        "Set P de la fase 1 · freno de cambios masivos y carpeta movida (HU-1.39, HU-1.41)",
    );
    let b = Bateria::nueva("p");
    let zona = b.dir.ruta().join("sitio");
    let mut raiz = zona.join("Casa");
    let mut conocidos: HashSet<[u8; 32]> = HashSet::new();
    r.dato("carpeta de prueba", b.dir.ruta().display());

    // 1 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Arrancar la app, crear la identidad y compartir «Casa»");
    let mut n = b.arrancar();
    if !b.identidad(&n, &r, "Equipo de prueba · set P") {
        return;
    }
    assert_eq!(n.numero_freno(), 100, "el de D-44");
    let mut semilla = 0u64;
    let mut texto = |raiz: &Path, ruta: &str| {
        semilla += 2;
        escribir(&raiz.join(ruta), &texto_integro(ruta, 12, 1000 + semilla));
    };
    for (carpeta, cuantos) in [
        ("docs", 200),
        ("notas", 130),
        ("apuntes", 130),
        ("viejo", 110),
    ] {
        for x in rutas(carpeta, 0, cuantos) {
            texto(&raiz, &x);
        }
    }
    for i in 0..15u8 {
        let f = jpeg(60_000 + usize::from(i) * 100, i);
        conocidos.insert(huella(&f));
        escribir(&raiz.join(format!("fotos/2025/f{i:02}.jpg")), &f);
    }
    for i in 0..10u8 {
        let d = pdf(i);
        conocidos.insert(huella(&d));
        escribir(&raiz.join(format!("papeles/p{i:02}.pdf")), &d);
    }
    let (id, interna) = b.compartir(&n, &raiz, "Casa", &[]);
    assert!(pendientes(&n).is_empty());
    r.ok(&format!(
        "{} elementos, freno en 100",
        lista_viva(&interna).len()
    ));

    // 2 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.39: añadir 500 archivos nuevos (y terminar de copiarlos) no dispara el freno");
    for x in rutas("nuevos", 0, 500) {
        texto(&raiz, &x);
    }
    esperar_quieta(&n, &id);
    for x in rutas("nuevos", 0, 300) {
        texto(&raiz, &x);
    }
    esperar_quieta(&n, &id);
    assert_eq!(tipos(&n, &id, "freno"), 0);
    assert!(pendientes(&n).is_empty());
    r.ok("500 nuevos y 300 de ellos escritos otra vez al momento: nada");

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.39: borrar 150 archivos desde el Explorador hace saltar el freno");
    let antes = contenido(&raiz);
    // 125 textos, 10 documentos y una carpeta con las 15 fotos.
    borrar(&raiz, &rutas("docs", 0, 125));
    for i in 0..10 {
        std::fs::remove_file(raiz.join(format!("papeles/p{i:02}.pdf"))).unwrap();
    }
    std::fs::remove_dir_all(raiz.join("fotos/2025")).unwrap();
    let (p, t) = esperar_freno(&n, &id, 150, 0);
    assert_eq!((p.origen, p.periodo), ("disco", "rafaga"));
    let faltan: BTreeSet<String> = antes
        .keys()
        .filter(|x| !raiz.join(x).exists())
        .cloned()
        .collect();
    let c = n.cambios_del_freno(&id, p.evento).unwrap();
    assert_eq!(
        (c.total, c.por_recuperar, c.no_recuperables),
        (150, 135, 15)
    );
    assert_eq!(
        c.filas
            .iter()
            .map(|f| f.ruta.clone())
            .collect::<BTreeSet<_>>(),
        faltan,
        "la lista es exactamente lo que se ha borrado"
    );
    for f in &c.filas {
        assert_eq!(
            (f.tipo, f.vivo, f.recuperable),
            ("eliminado", false, !f.ruta.ends_with(".jpg")),
            "{f:?}"
        );
    }
    assert_eq!(tipos(&n, &id, "freno"), 1);
    r.ok(&format!(
        "aviso a los {}: 150 eliminados, la lista exacta; 135 se pueden recuperar y 15 fotos no",
        segundos(t)
    ));

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.39: «Restaurar lo eliminado»");
    let t = Instant::now();
    let x = n.restaurar_freno(&id, p.evento).unwrap();
    let tardo = t.elapsed();
    assert_eq!((x.recuperados, x.no_recuperables), (135, 15), "{x:?}");
    assert!(x.error.is_none());
    assert_eq!(x.lista.len(), 15);
    assert!(x.lista.iter().all(|f| f.starts_with("fotos/2025/")));
    esperar_quieta(&n, &id);
    let ahora = contenido(&raiz);
    for (ruta, h) in &antes {
        if ruta.starts_with("fotos/") {
            assert!(!ahora.contains_key(ruta));
        } else {
            assert_eq!(ahora.get(ruta), Some(h), "«{ruta}» vuelve idéntico");
        }
    }
    let a = n.aprobaciones();
    assert!(a.pendientes.is_empty());
    assert_eq!(a.resueltas[0].estado, "revertido");
    assert_eq!(
        (a.resueltas[0].recuperados, a.resueltas[0].no_recuperables),
        (Some(135), Some(15))
    );
    assert!(
        n.restaurar_freno(&id, p.evento).is_err(),
        "ya está resuelto"
    );
    r.ok(&format!("{} · en {}", x.aviso, segundos(tardo)));

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.39: «Entendido» da los cambios por buenos y se cuenta desde cero");
    borrar(&raiz, &rutas("docs", 0, 101));
    let (p, _) = esperar_freno(&n, &id, 101, 0);
    n.aceptar_freno(&id, p.evento).unwrap();
    assert!(pendientes(&n).is_empty());
    assert_eq!(info(&n, &id).freno.pendientes, 0);
    borrar(&raiz, &rutas("docs", 101, 190));
    esperar_quieta(&n, &id);
    assert!(pendientes(&n).is_empty(), "89 más no llegan a otros 100");
    assert_eq!(tipos(&n, &id, "freno_decidido"), 2);
    r.ok("101 aceptados; 89 más, sin aviso");

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.39: modificar muchos también cuenta; el número cambia sin reiniciar; con 0, nada");
    for x in rutas("notas", 0, 120) {
        texto(&raiz, &x);
    }
    // Con los 89 de antes: es la misma cuenta, en menos de 5 minutos.
    let (p, _) = esperar_freno(&n, &id, 89, 120);
    let c = n.cambios_del_freno(&id, p.evento).unwrap();
    assert!(c
        .filas
        .iter()
        .filter(|f| f.tipo == "modificado")
        .all(|f| f.vivo && f.recuperable));
    n.aceptar_freno(&id, p.evento).unwrap();
    assert_eq!(n.cambiar_numero_freno(0).unwrap(), 0);
    borrar(&raiz, &rutas("viejo", 0, 105));
    esperar_quieta(&n, &id);
    assert!(pendientes(&n).is_empty(), "desactivado");
    assert_eq!(n.cambiar_numero_freno(20).unwrap(), 20);
    esperar_quieta(&n, &id);
    assert!(
        pendientes(&n).is_empty(),
        "lo de antes de activarlo no cuenta"
    );
    borrar(&raiz, &rutas("notas", 0, 20));
    esperar_quieta(&n, &id);
    assert!(pendientes(&n).is_empty(), "20 justos");
    borrar(&raiz, &rutas("notas", 20, 21));
    let (p, _) = esperar_freno(&n, &id, 21, 0);
    n.aceptar_freno(&id, p.evento).unwrap();
    assert!(n.cambiar_numero_freno(100_001).is_err());
    assert_eq!(n.ajustes().freno, 20);
    r.ok("120 modificados; con 0 no salta con 105; con 20, salta al borrar 21");

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.39: lo que se borra en la app se cuenta aparte y también salta");
    let ids: Vec<String> = rutas("notas", 30, 55)
        .iter()
        .map(|x| id_de(&interna, x).unwrap())
        .collect();
    b.en_la_papelera
        .lock()
        .unwrap()
        .extend(rutas("notas", 30, 55).iter().map(|x| raiz.join(x)));
    let antes = contenido(&raiz);
    n.enviar_a_papelera(&id, &ids).unwrap();
    let (p, _) = esperar_freno(&n, &id, 25, 0);
    assert_eq!(p.origen, "interfaz");
    let x = n.restaurar_freno(&id, p.evento).unwrap();
    assert_eq!((x.recuperados, x.no_recuperables), (25, 0));
    esperar_quieta(&n, &id);
    assert_eq!(contenido(&raiz), antes);
    n.cambiar_numero_freno(100).unwrap();
    r.ok("25 enviados a la papelera desde la app (con el número en 20): avisa y vuelven");

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Borrar con la app cerrada; y el proceso muere a mitad de restaurar");
    drop(n);
    let antes = contenido(&raiz);
    borrar(&raiz, &rutas("apuntes", 0, 110));
    n = b.arrancar();
    assert_eq!(n.numero_freno(), 100, "el número se guarda");
    esperar_listo(&n, &id, Duration::from_secs(300));
    let (p, _) = esperar_freno(&n, &id, 110, 0);
    drop(n);
    let hijo = |raiz: &Path| Hijo {
        test: "hijo_set_p",
        datos: b.datos.clone(),
        clave: b.clave.clone(),
        espacio: id.clone(),
        raiz: raiz.to_path_buf(),
        dir: b.dir.ruta().to_path_buf(),
    };
    morir_en(
        &hijo(&raiz),
        &format!("restaurar {}", p.evento),
        "freno-uno",
    );
    n = b.arrancar();
    esperar_listo(&n, &id, Duration::from_secs(300));
    let (p2, _) = esperar_freno(&n, &id, 110, 0);
    assert_eq!(p2.evento, p.evento, "sigue pendiente, es la misma");
    let c = n.cambios_del_freno(&id, p.evento).unwrap();
    assert_eq!(c.por_recuperar, 109, "uno ya había vuelto");
    let x = n.restaurar_freno(&id, p.evento).unwrap();
    assert_eq!((x.recuperados, x.no_recuperables), (110, 0));
    esperar_quieta(&n, &id);
    assert_eq!(contenido(&raiz), antes);
    assert_eq!(temporales_en(&raiz), Vec::<String>::new());
    r.ok("110 borrados con la app cerrada: avisa al abrir; murió tras restaurar uno y siguió con los demás");

    // 9 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.41: cambiar de nombre la carpeta con la app abierta no borra nada");
    let (lista, seq, bajas) = (lista_viva(&interna), seq_de(&interna), borrados(&n, &id));
    let nueva = zona.join("Guardado").join("Casa de siempre");
    std::fs::create_dir_all(nueva.parent().unwrap()).unwrap();
    std::fs::rename(&raiz, &nueva).unwrap();
    let (i, t) = esperar_falta(&n, &id, "movida");
    let f = i.falta.unwrap();
    assert_eq!(f.ruta_nueva, Some(nueva.display().to_string()));
    assert!(n.listar(&id, "", "nombre", false, 0, 10).is_err());
    let aviso = n.avisos().into_iter().find(|a| a.id == "A-17").unwrap();
    assert_eq!(aviso.titulo, "La carpeta de Casa ha cambiado de sitio.");
    n.posponer_aviso("A-17");
    assert!(!n.avisos().iter().any(|a| a.id == "A-17"), "«Entendido»");
    // Mientras tanto se cambian cosas en el sitio nuevo.
    texto(&nueva, "docs/t195.txt");
    texto(&nueva, "docs/mientras tanto.txt");
    borrar(&nueva, &rutas("apuntes", 0, 3));
    std::thread::sleep(Duration::from_secs(5));
    sin_cambios(&interna, &lista, seq, "con la carpeta en otro sitio");
    let v = n.actualizar_ruta(&id).unwrap();
    assert_eq!(v.ruta, nueva.display().to_string());
    esperar_vuelta(&n, &id);
    raiz = nueva;
    assert_eq!(
        borrados(&n, &id),
        bajas + 3,
        "solo los tres que se borraron"
    );
    let ahora = lista_viva(&interna);
    assert_eq!(ahora.len(), lista.len() - 3 + 1);
    assert_eq!(
        ahora["docs/t195.txt"].0, lista["docs/t195.txt"].0,
        "el mismo"
    );
    assert_ne!(ahora["docs/t195.txt"].2, lista["docs/t195.txt"].2);
    r.ok(&format!(
        "vista a los {} sin anotar nada; con la ruta nueva, un cambio, uno nuevo y tres borrados",
        segundos(t)
    ));

    // 10 ────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.41: quitarla y ponerla deprisa, veinte veces, mientras se escribe en ella");
    let bajas = borrados(&n, &id);
    let fuera = zona.join("fuera");
    for k in 0..20u32 {
        texto(&raiz, &format!("docs/t{:03}.txt", 191 + k % 9));
        std::thread::sleep(Duration::from_millis(u64::from(k) * 170 % 1300));
        std::fs::rename(&raiz, &fuera).unwrap();
        std::thread::sleep(Duration::from_millis(40 + u64::from(k) * 230 % 2600));
        std::fs::rename(&fuera, &raiz).unwrap();
    }
    esperar(Duration::from_secs(90), "vuelve a estar disponible", || {
        info(&n, &id).falta.is_none().then_some(())
    });
    std::thread::sleep(Duration::from_secs(3));
    esperar_listo(&n, &id, Duration::from_secs(300));
    esperar_quieta(&n, &id);
    assert_eq!(borrados(&n, &id), bajas, "ni un borrado");
    verificar_aparte(&raiz, &interna, &conocidos);
    r.ok("ni un borrado anotado, y lo escrito, guardado");

    // 11 ────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.41: movida con la app cerrada; el proceso muere mientras se actualiza la ruta");
    drop(n);
    let (lista, seq) = (lista_viva(&interna), seq_de(&interna));
    let otra = zona.join("Casa final");
    std::fs::rename(&raiz, &otra).unwrap();
    morir_en(&hijo(&raiz), "ruta", "ruta-situada");
    n = b.arrancar();
    esperar_falta(&n, &id, "movida");
    sin_cambios(&interna, &lista, seq, "tras morir a mitad");
    n.actualizar_ruta(&id).unwrap();
    esperar_vuelta(&n, &id);
    raiz = otra;
    sin_cambios(&interna, &lista, seq, "con la ruta nueva");
    r.ok("se vuelve a ofrecer, y al aceptarla no cambia nada");

    // 12 ────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.41: otra carpeta en su lugar no se confunde con ella; y al volver, sigue sola");
    std::fs::rename(&raiz, &fuera).unwrap();
    std::fs::create_dir_all(raiz.join("docs")).unwrap();
    escribir(&raiz.join("docs/ajeno.txt"), b"no es de aqui\n");
    esperar_falta(&n, &id, "movida");
    std::thread::sleep(Duration::from_secs(5));
    sin_cambios(&interna, &lista, seq, "con otra carpeta en su lugar");
    std::fs::remove_dir_all(&raiz).unwrap();
    std::fs::rename(&fuera, &raiz).unwrap();
    let t = esperar_vuelta(&n, &id);
    sin_cambios(&interna, &lista, seq, "de vuelta");
    // Borrada del todo: tampoco se anota nada, y se puede dejar de compartir.
    assert!(!n.avisos().iter().any(|a| a.id == "A-17"));
    r.ok(&format!("vuelve sola a los {}", segundos(t)));

    // 13 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Soltar el disco: no queda nada abierto, y si no se quita, se vuelve a usar solo");
    texto(&raiz, "docs/t199.txt");
    let t = Instant::now();
    assert!(n.soltar_disco(&id).unwrap());
    let solto = t.elapsed();
    let i = info(&n, &id);
    assert_eq!(i.falta.unwrap().tipo, "soltado");
    assert!(
        !n.avisos().iter().any(|a| a.id == "A-17"),
        "lo ha pedido quien lo quita: no es un problema"
    );
    #[cfg(target_os = "linux")]
    {
        let abiertos: Vec<PathBuf> = std::fs::read_dir("/proc/self/fd")
            .unwrap()
            .flatten()
            .filter_map(|e| std::fs::read_link(e.path()).ok())
            .filter(|p| p.starts_with(&interna) || p.starts_with(&raiz))
            .collect();
        assert!(abiertos.is_empty(), "queda abierto: {abiertos:?}");
    }
    let t = esperar_vuelta(&n, &id);
    let ahora = lista_viva(&interna);
    assert_ne!(ahora["docs/t199.txt"].2, lista["docs/t199.txt"].2);
    assert_eq!(ahora.len(), lista.len());
    r.ok(&format!(
        "soltado en {}; a los {} vuelve a guardar los cambios",
        segundos(solto),
        segundos(t)
    ));

    // 14 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Al final: coherente, registro correcto y la verificación aparte cuadra");
    let (c, _) = comprobar(&n, &id);
    assert!(c.correcta, "{c:?}");
    registro_correcto(&n, &id);
    let a = verificar_aparte(&raiz, &interna, &conocidos);
    assert!(contenido(&raiz)
        .keys()
        .filter(|x| x.ends_with(".txt"))
        .all(|x| integro(&std::fs::read(raiz.join(x)).unwrap())));
    r.ok(&format!(
        "{} archivos y {} versiones, correctos",
        a.archivos, a.versiones
    ));
    drop(n);
    r.fin();
}

// ── Un disco que se quita de verdad ─────────────────────────────────────────────────────

/// Un disco virtual en un archivo. En Windows, un VHDX con `diskpart`; en Linux, una imagen
/// ext4 con `mount`.
struct DiscoVirtual {
    archivo: PathBuf,
    trabajo: PathBuf,
    /// Dónde está montado ahora.
    en: Option<PathBuf>,
}

#[cfg(windows)]
impl DiscoVirtual {
    fn guion(&self, texto: &str) -> (bool, String) {
        let diskpart = atmosphere_platform::sistema::programa_de_windows(r"System32\diskpart.exe")
            .expect("diskpart.exe en la carpeta de Windows");
        let g = self.trabajo.join("guion.txt");
        std::fs::write(&g, texto).unwrap();
        let s = std::process::Command::new(diskpart)
            .arg("/s")
            .arg(&g)
            .output()
            .unwrap();
        (
            s.status.success(),
            String::from_utf8_lossy(&s.stdout).into_owned(),
        )
    }

    /// Dos letras libres: la de antes y la de después.
    fn sitios(_: &Path) -> [PathBuf; 2] {
        let mut l = ('G'..='Z')
            .rev()
            .filter(|l| !Path::new(&format!("{l}:\\")).exists());
        let mut una = || PathBuf::from(format!("{}:\\", l.next().expect("una letra libre")));
        [una(), una()]
    }

    fn crear(&mut self, en: &Path) -> Result<(), String> {
        let f = self.archivo.display();
        let letra = en.display().to_string().chars().next().unwrap();
        let (ok, s) = self.guion(&format!(
            "create vdisk file=\"{f}\" maximum=12288 type=expandable\nselect vdisk file=\"{f}\"\nattach vdisk\ncreate partition primary\nformat fs=ntfs quick label=ATMQUITA\nassign letter={letra}\n"
        ));
        if !ok {
            return Err(s);
        }
        self.en = Some(en.to_path_buf());
        esperar(Duration::from_secs(20), "la letra aparece", || {
            en.exists().then_some(())
        });
        Ok(())
    }

    /// Lo desconecta sin avisar a nadie.
    fn arrancar_de_cuajo(&mut self) {
        let (ok, s) = self.guion(&format!(
            "select vdisk file=\"{}\"\ndetach vdisk\n",
            self.archivo.display()
        ));
        assert!(ok, "{s}");
        self.en = None;
    }

    /// Lo conecta en otra letra.
    fn conectar(&mut self, en: &Path) {
        let letra = en.display().to_string().chars().next().unwrap();
        let f = self.archivo.display();
        let (ok, s) = self.guion(&format!("select vdisk file=\"{f}\"\nattach vdisk\n"));
        assert!(ok, "{s}");
        // Tras conectarlo, Windows tarda un momento en ver la partición.
        let poner = format!(
            "select vdisk file=\"{f}\"\nselect partition 1\nremove all noerr\nassign letter={letra}\n"
        );
        esperar(Duration::from_secs(60), "se le pone la letra", || {
            self.guion(&poner).0.then_some(())
        });
        self.en = Some(en.to_path_buf());
        esperar(Duration::from_secs(20), "la letra aparece", || {
            en.exists().then_some(())
        });
    }

    /// Lo expulsa como el Explorador: bloquea el volumen, que solo se puede sin nada abierto, y
    /// lo desconecta. La app se entera sola.
    fn expulsar(&mut self, _: &Nucleo, _: &str, volumen: &str) {
        let (b, t) = esperar(
            Duration::from_secs(40),
            "el volumen se deja bloquear",
            || atmosphere_platform::discos::bloquear(volumen).ok(),
        );
        println!("     · bloqueado a los {}", segundos(t));
        drop(b);
        self.arrancar_de_cuajo();
    }
}

#[cfg(target_os = "linux")]
impl DiscoVirtual {
    fn orden(&self, programa: &str, args: &[&std::ffi::OsStr]) -> Result<(), String> {
        let _ = &self.trabajo;
        let s = std::process::Command::new(programa)
            .args(args)
            .output()
            .map_err(|e| e.to_string())?;
        if s.status.success() {
            Ok(())
        } else {
            Err(String::from_utf8_lossy(&s.stderr).into_owned())
        }
    }

    fn sitios(trabajo: &Path) -> [PathBuf; 2] {
        ["disco E", "disco G"].map(|x| {
            let p = std::fs::canonicalize(trabajo).unwrap().join(x);
            std::fs::create_dir_all(&p).unwrap();
            p
        })
    }

    fn crear(&mut self, en: &Path) -> Result<(), String> {
        let f = std::fs::File::create(&self.archivo).map_err(|e| e.to_string())?;
        f.set_len(12 << 30).map_err(|e| e.to_string())?;
        drop(f);
        self.orden("mkfs.ext4", &["-q".as_ref(), self.archivo.as_os_str()])?;
        self.montar(en)
    }

    fn montar(&mut self, en: &Path) -> Result<(), String> {
        self.orden(
            "mount",
            &[
                "-o".as_ref(),
                "loop".as_ref(),
                self.archivo.as_os_str(),
                en.as_os_str(),
            ],
        )?;
        self.en = Some(en.to_path_buf());
        Ok(())
    }

    fn arrancar_de_cuajo(&mut self) {
        let en = self.en.take().unwrap();
        self.orden("umount", &["-l".as_ref(), en.as_os_str()])
            .unwrap();
    }

    fn conectar(&mut self, en: &Path) {
        self.montar(en).unwrap();
    }

    /// Aquí nadie avisa a la app: se le dice, y `umount` sin forzar solo puede si no queda nada
    /// abierto.
    fn expulsar(&mut self, n: &Nucleo, id: &str, _: &str) {
        assert!(n.soltar_disco(id).unwrap());
        let en = self.en.take().unwrap();
        self.orden("umount", &[en.as_os_str()])
            .expect("no queda nada abierto en el disco");
    }
}

#[cfg(any(windows, target_os = "linux"))]
impl Drop for DiscoVirtual {
    fn drop(&mut self) {
        if self.en.is_some() {
            #[cfg(windows)]
            let _ = self.guion(&format!(
                "select vdisk file=\"{}\"\ndetach vdisk\n",
                self.archivo.display()
            ));
            #[cfg(target_os = "linux")]
            self.arrancar_de_cuajo();
        }
    }
}

#[test]
#[ignore = "batería del set P de la fase 1 (D-74); necesita administrador"]
fn fase1_set_p_admin_disco_que_se_quita() {
    let mut r = Relato::empezar(
        "Set P (administrador)",
        "Set P de la fase 1 · un disco que se desconecta, vuelve en otra letra y se expulsa (HU-1.41)",
    );
    #[cfg(not(any(windows, target_os = "linux")))]
    {
        r.paso("Crear un disco virtual");
        println!("     ▲▲▲ SALTADO ▲▲▲ en este sistema, a mano con un disco externo");
        r.fin();
    }
    #[cfg(any(windows, target_os = "linux"))]
    {
        let mut b = Bateria::nueva("p-disco");
        let trabajo = b.dir.ruta().join("trabajo");
        std::fs::create_dir_all(&trabajo).unwrap();

        // 1 ─────────────────────────────────────────────────────────────────────────────
        r.paso("Crear un disco virtual de 12 GB y compartir una carpeta suya");
        let [uno, dos] = DiscoVirtual::sitios(&trabajo);
        // Se declara antes que la app: al salir, primero se cierra ella.
        let mut disco = DiscoVirtual {
            archivo: trabajo.join("quita.vhdx"),
            trabajo: trabajo.clone(),
            en: None,
        };
        if let Err(e) = disco.crear(&uno) {
            println!(
                "     ▲▲▲ SALTADO ▲▲▲ no se puede crear el disco virtual (¿administrador?): {e}"
            );
            return;
        }
        let vol = atmosphere_platform::carpetas::volumen_de(&uno).unwrap();
        let n = b.arrancar();
        if !b.identidad(&n, &r, "Equipo de prueba · set P, disco") {
            return;
        }
        let raiz = uno.join("Mis cosas").join("Viaje");
        let mut semilla = 0u64;
        let mut texto = |p: &Path| {
            semilla += 2;
            escribir(p, &texto_integro("viaje", 20, 5000 + semilla));
        };
        for x in rutas("notas", 0, 150) {
            texto(&raiz.join(x));
        }
        let mut conocidos = HashSet::new();
        for i in 0..20u8 {
            let f = jpeg(400_000, i);
            conocidos.insert(huella(&f));
            escribir(&raiz.join(format!("fotos/f{i:02}.jpg")), &f);
        }
        b.raiz_del_disco = vol.raiz.clone();
        let (id, interna) = b.compartir(&n, &raiz, "Viaje", &[]);
        let (lista, seq) = (lista_viva(&interna), seq_de(&interna));
        r.ok(&format!("{} elementos en {}", lista.len(), uno.display()));

        // 2 ─────────────────────────────────────────────────────────────────────────────
        r.paso("Desconectarlo con la app en marcha: «Disco no encontrado»");
        disco.arrancar_de_cuajo();
        let (i, t) = esperar_falta(&n, &id, "disco");
        assert_eq!(i.estado, "no_disponible");
        assert!(n.avisos().iter().any(|a| a.id == "A-17"));
        assert!(n.listar(&id, "", "nombre", false, 0, 10).is_err());
        std::thread::sleep(Duration::from_secs(5));
        assert_eq!(info(&n, &id).falta.unwrap().tipo, "disco");
        r.ok(&format!(
            "lo dice a los {}: {}",
            segundos(t),
            i.falta.unwrap().titulo
        ));

        // 3 ─────────────────────────────────────────────────────────────────────────────
        r.paso("Conectarlo en otra letra: vuelve solo, sin un borrado, y recoge lo que cambió");
        disco.conectar(&dos);
        let raiz = dos.join("Mis cosas").join("Viaje");
        let interna = espacio::carpeta_interna(&dos, &espacio::id_de_hex(&id).unwrap());
        b.internas.lock().unwrap().push(interna.clone());
        assert_eq!(seq_de(&interna), seq, "no anotó nada al irse");
        texto(&raiz.join("notas/t005.txt"));
        texto(&raiz.join("notas/nueva.txt"));
        std::fs::remove_file(raiz.join("notas/t006.txt")).unwrap();
        let t = esperar_vuelta(&n, &id);
        let i = info(&n, &id);
        assert_eq!(i.ruta, raiz.display().to_string());
        assert_eq!(borrados(&n, &id), 1, "solo el que se borró");
        let ahora = lista_viva(&interna);
        assert_eq!(ahora.len(), lista.len());
        assert_eq!(ahora["notas/t005.txt"].0, lista["notas/t005.txt"].0);
        assert_ne!(ahora["notas/t005.txt"].2, lista["notas/t005.txt"].2);
        assert!(!n.avisos().iter().any(|a| a.id == "A-17"));
        r.ok(&format!("en {} a los {}", dos.display(), segundos(t)));

        // 4 ─────────────────────────────────────────────────────────────────────────────
        r.paso("Expulsarlo: Atmosphere lo suelta");
        texto(&raiz.join("notas/t007.txt"));
        esperar_quieta(&n, &id);
        let (lista, seq) = (lista_viva(&interna), seq_de(&interna));
        disco.expulsar(&n, &id, &vol.id);
        let (_, t) = esperar(UN_MINUTO, "se da por quitado", || {
            info(&n, &id)
                .falta
                .is_some_and(|f| f.tipo == "disco")
                .then_some(())
        });
        r.ok(&format!(
            "expulsado; a los {} consta como quitado",
            segundos(t)
        ));

        // 5 ─────────────────────────────────────────────────────────────────────────────
        r.paso("Cerrar la app sin el disco, abrirla y conectarlo: vuelve solo, igual que estaba");
        drop(n);
        let n = b.arrancar();
        assert_eq!(info(&n, &id).falta.unwrap().tipo, "disco");
        disco.conectar(&uno);
        let raiz = uno.join("Mis cosas").join("Viaje");
        let interna = espacio::carpeta_interna(&uno, &espacio::id_de_hex(&id).unwrap());
        let t = esperar_vuelta(&n, &id);
        sin_cambios(&interna, &lista, seq, "de vuelta");
        let (c, _) = comprobar(&n, &id);
        assert!(c.correcta, "{c:?}");
        registro_correcto(&n, &id);
        let a = verificar_aparte(&raiz, &interna, &conocidos);
        r.ok(&format!(
            "a los {}; {} archivos y {} versiones, correctos",
            segundos(t),
            a.archivos,
            a.versiones
        ));
        drop(n);
        r.fin();
        drop(disco);
    }
}
