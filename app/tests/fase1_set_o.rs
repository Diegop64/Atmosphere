//! Batería de integración del set O de la fase 1 (`D-74`, `D-88`, `D-89`): límites de los
//! multimedia, protegidos y dejar de compartir.
//!
//! - **HU-1.32**: una foto sobrescrita desde el Explorador queda en la actividad y en su
//!   historial como no conservada; una copia idéntica con otro nombre, como posible duplicado,
//!   con los dos archivos.
//! - **HU-1.35**: al ver como estaba, esa foto se marca como no conservada y, si hay otra igual,
//!   se ofrece; restaurar la carpeta la deja aparte, exacta, sin lo que no se conserva y con la
//!   lista de lo que falta, y sin tocar nada de hoy.
//! - **HU-1.38**: lo protegido (y lo que hereda, también lo que llega después) no se borra, se
//!   sustituye ni se mueve desde la app sin una confirmación aparte.
//! - Restaurar sobre un archivo que no tenía copia lo guarda antes: no se pierde nada.
//! - **HU-1.11**: dejar de compartir no toca ni un byte de la carpeta; al volver a elegirla se
//!   reanuda con su historial, sus reglas y sus protegidos, y recoge lo que cambió mientras
//!   tanto.
//! - Un proceso hijo con la app muere a mitad de restaurar la carpeta, de dejar de compartir y de
//!   reanudar.
//!
//! **Sin atajos:** la app es la de verdad (identidad en el chip, papelera del sistema) y lo que
//! dice se contrasta con el disco y con SQL propio. Los diálogos se revisan a mano.
//!
//! ```text
//! .\pruebas -Completas 1o
//! cargo test --release -p atmosphere-app --test fase1_set_o -- --ignored --nocapture --test-threads=1
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::too_many_lines)]

mod comun;

use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::time::Duration;

use atmosphere_app::nucleo::{
    CambioAjustes, Cuando, EntradaVista, Fila, FilaPasado, FiltroVista, Nucleo, ResultadoAnadir,
};
use atmosphere_core::espacio;
use comun::{
    anadir, comprobar, escribir, esperar, esperar_arranque, esperar_listo, esperar_quieta,
    foto_fija, huella, id_de, info, jpeg, lista_viva, morir_en, nada_desaparece, original, pdf,
    registro_correcto, segundos, seq_de, soy_hijo, temporales_en, texto_integro, verificar_aparte,
    versiones, Bateria, Hijo, Relato,
};

fn en(n: i64) -> Cuando {
    Cuando {
        seq: Some(n),
        ms: None,
    }
}

fn actividad(n: &Nucleo, id: &str, tipo: &str) -> Vec<EntradaVista> {
    let f = FiltroVista {
        tipos: vec![tipo.into()],
        ..FiltroVista::default()
    };
    n.actividad(Some(id), &f, None).unwrap().entradas
}

fn entonces(n: &Nucleo, id: &str, carpeta: &str, seq: i64, nombre: &str) -> FilaPasado {
    n.ver_como_estaba(id, carpeta, en(seq), 0, 1000)
        .unwrap()
        .filas
        .into_iter()
        .find(|f| f.nombre == nombre)
        .unwrap()
}

fn fila(n: &Nucleo, id: &str, carpeta: &str, nombre: &str) -> Fila {
    n.listar(id, carpeta, "nombre", false, 0, 1000)
        .unwrap()
        .filas
        .into_iter()
        .find(|f| f.nombre == nombre)
        .unwrap()
}

/// Restaura una carpeta del pasado y espera a que termine.
fn restaurar_carpeta(
    n: &Nucleo,
    id: &str,
    carpeta: &str,
    seq: i64,
    nombre: &str,
) -> ResultadoAnadir {
    let antes = info(n, id).anadir.tandas;
    n.restaurar_carpeta_como_estaba(id, carpeta, seq, nombre)
        .unwrap();
    let u = esperar(Duration::from_secs(300), "la carpeta se restaura", || {
        let a = info(n, id).anadir;
        (a.tandas > antes && !a.en_curso).then(|| a.ultima.unwrap())
    })
    .0;
    esperar_listo(n, id, Duration::from_secs(300));
    u
}

/// Contenido de cada archivo bajo `dir`, por su ruta relativa.
fn contenidos(dir: &Path) -> BTreeMap<String, [u8; 32]> {
    foto_fija(dir)
        .into_iter()
        .map(|(p, x)| {
            let r = p
                .strip_prefix(dir)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            (r, x.0)
        })
        .collect()
}

/// El hijo: hace la obra y muere donde toque.
#[test]
fn hijo_set_o() {
    let Some((h, obra)) = soy_hijo() else { return };
    let n = Nucleo::arrancar_en(&h.datos, &h.clave);
    let partes: Vec<&str> = obra.split('|').collect();
    match partes[0] {
        "carpeta" => {
            esperar_listo(&n, &h.espacio, Duration::from_secs(300));
            esperar_quieta(&n, &h.espacio);
            n.restaurar_carpeta_como_estaba(
                &h.espacio,
                partes[1],
                partes[2].parse().unwrap(),
                partes[3],
            )
            .unwrap();
            std::thread::sleep(Duration::from_secs(30));
        }
        "quitar" => {
            esperar_listo(&n, &h.espacio, Duration::from_secs(300));
            esperar_quieta(&n, &h.espacio);
            n.dejar_de_compartir(&h.espacio).unwrap();
        }
        "reanudar" => {
            assert!(n.comprobar_carpeta(&h.raiz).unwrap().reanudar.is_some());
            n.reanudar_carpeta_compartida("Casa").unwrap();
        }
        otra => panic!("obra desconocida: {otra}"),
    }
    panic!("el hijo tenía que morir antes de llegar aquí");
}

#[test]
#[ignore = "batería del set O de la fase 1 (D-74): .\\pruebas -Completas 1o"]
fn fase1_set_o_multimedia_protegidos_y_dejar_de_compartir() {
    let mut r = Relato::empezar(
        "Set O",
        "Set O de la fase 1 · multimedia, protegidos y dejar de compartir (HU-1.32, HU-1.35, HU-1.38, HU-1.11)",
    );
    let b = Bateria::nueva("o");
    let raiz = b.dir.ruta().join("Casa");
    let fuera = b.dir.ruta().join("fuera");
    let papelera = |rel: &str| b.en_la_papelera.lock().unwrap().push(raiz.join(rel));
    let mut conocidos: HashSet<[u8; 32]> = HashSet::new();
    r.dato("carpeta de prueba", b.dir.ruta().display());

    // 1 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Arrancar la app, crear la identidad y compartir «Casa»");
    let mut n = b.arrancar();
    if !b.identidad(&n, &r, "Equipo de prueba · set O") {
        return;
    }
    let playa = jpeg(300_000, 1);
    let monte = jpeg(310_000, 2);
    let gato = jpeg(320_000, 3);
    let plano = pdf(1);
    for d in [&playa, &monte, &gato, &plano] {
        conocidos.insert(huella(d));
    }
    escribir(&raiz.join("viaje/playa.jpg"), &playa);
    escribir(&raiz.join("viaje/monte.jpg"), &monte);
    escribir(&raiz.join("viaje/2025/gato.jpg"), &gato);
    escribir(&raiz.join("viaje/2025/plano.pdf"), &plano);
    for i in 0..30u32 {
        escribir(
            &raiz.join(format!("viaje/notas/n{i:02}.txt")),
            &texto_integro(&format!("n{i}"), 20, u64::from(i)),
        );
    }
    escribir(
        &raiz.join("docs/licencia.txt"),
        &texto_integro("licencia", 40, 5),
    );
    escribir(
        &raiz.join("docs/informe.txt"),
        &texto_integro("informe", 40, 6),
    );
    escribir(&raiz.join("traza.log"), b"x\n");
    let (id, interna) = b.compartir(&n, &raiz, "Casa", &[("*.log".into(), "excluir".into())]);
    let el = |rel: &str| id_de(&interna, rel).unwrap();
    let n0 = seq_de(&interna);
    let entonces_viaje = contenidos(&raiz.join("viaje"));
    r.ok(&format!("{} archivos en «viaje»", entonces_viaje.len()));

    // 2 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.32: una copia idéntica hecha desde el Explorador sale como posible duplicado");
    std::fs::copy(raiz.join("viaje/monte.jpg"), raiz.join("monte (copia).jpg")).unwrap();
    std::fs::copy(raiz.join("docs/licencia.txt"), raiz.join("licencia.txt")).unwrap();
    esperar_quieta(&n, &id);
    let d = actividad(&n, &id, "duplicado");
    assert_eq!(d.len(), 1, "solo la foto: {d:?}");
    assert_eq!(d[0].elemento, "monte (copia).jpg");
    let de = d[0].duplicado_de.as_ref().unwrap();
    assert_eq!(
        (de.ruta.as_str(), de.id.clone()),
        ("viaje/monte.jpg", el("viaje/monte.jpg"))
    );
    assert!(d[0].aviso);
    let otros = actividad(&n, &id, "anadir");
    assert!(otros.iter().any(|e| e.elemento == "licencia.txt"));
    assert!(!otros.iter().any(|e| e.elemento == "monte (copia).jpg"));
    r.ok("«monte (copia).jpg» es igual que «viaje/monte.jpg»; un texto repetido no se dice");

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.32: dos fotos sobrescritas desde el Explorador");
    let (playa2, monte2) = (jpeg(305_000, 21), jpeg(315_000, 22));
    conocidos.extend([huella(&playa2), huella(&monte2)]);
    escribir(&raiz.join("viaje/playa.jpg"), &playa2);
    escribir(&raiz.join("viaje/monte.jpg"), &monte2);
    esperar_quieta(&n, &id);
    let s = actividad(&n, &id, "sobrescrita");
    assert_eq!(s.len(), 2, "{s:?}");
    assert!(s.iter().all(|e| e.aviso));
    let v = versiones(&interna, &el("viaje/playa.jpg"));
    assert_eq!(v.len(), 2, "la entrada anterior sigue en el historial");
    assert!(!v[0].conservada && v[0].huella == Some(huella(&playa)));
    let err = n
        .copia_de_version(&id, &el("viaje/playa.jpg"), 1)
        .unwrap_err();
    r.dato("abrir la v1 dice", &err);
    r.ok("dos avisos en la actividad; la v1 queda con su huella y sin contenido");

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.35: al ver como estaba, se dice qué no se conserva y dónde hay una igual");
    let viaje = el("viaje");
    let f = entonces(&n, &id, &viaje, n0, "playa.jpg");
    assert_eq!(
        (f.estado, f.conservado, f.restaurable),
        ("no_conservado", false, false)
    );
    assert!(
        f.comparado.starts_with("Contenido no conservado"),
        "{}",
        f.comparado
    );
    assert!(f.copia.is_none());
    assert!(n.copia_como_estaba(&id, &f.id, n0).is_err());
    assert!(n.restaurar_como_estaba(&id, &f.id, n0).is_err());
    let f = entonces(&n, &id, &viaje, n0, "monte.jpg");
    assert_eq!(f.copia.as_ref().unwrap().ruta, "monte (copia).jpg");
    let c = n.copia_como_estaba(&id, &f.id, n0).unwrap();
    assert_eq!(std::fs::read(c).unwrap(), monte, "la copia igual se abre");
    r.ok("«playa.jpg», no; «monte.jpg», tampoco, pero hay una igual y se abre");

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.35: restaurar la carpeta de entonces, aparte y sin lo que no se conserva");
    // Más cambios de hoy: un texto editado, otro en la papelera y uno nuevo.
    escribir(
        &raiz.join("viaje/notas/n03.txt"),
        &texto_integro("n3 v2", 25, 77),
    );
    escribir(&raiz.join("viaje/hoy.txt"), &texto_integro("hoy", 5, 78));
    esperar_quieta(&n, &id);
    papelera("viaje/notas/n04.txt");
    n.enviar_a_papelera(&id, &[el("viaje/notas/n04.txt")])
        .unwrap();
    esperar_quieta(&n, &id);
    let hoy = contenidos(&raiz);
    let p = n.carpeta_como_estaba(&id, &viaje, n0).unwrap();
    assert_eq!(
        (p.archivos, p.carpetas, p.nombre.as_str()),
        (33, 3, "viaje")
    );
    assert_eq!(p.no_conservados, ["playa.jpg"]);
    assert!(p.cabe && p.destino == "Casa");
    let nombre = "viaje (como estaba el 2026-01-01 10.30)";
    let u = restaurar_carpeta(&n, &id, &viaje, n0, nombre);
    assert!(u.del_pasado && u.fallidos.is_empty(), "{u:?}");
    assert_eq!((u.anadidos, u.total_no_conservados), (33, 1));
    assert_eq!(u.no_conservados, ["playa.jpg"], "se lista al terminar");
    let mut esperado = entonces_viaje.clone();
    esperado.remove("playa.jpg");
    assert_eq!(
        contenidos(&raiz.join(nombre)),
        esperado,
        "lo de entonces, exacto"
    );
    let mut ahora = contenidos(&raiz);
    ahora.retain(|r, _| !r.starts_with(nombre));
    assert_eq!(ahora, hoy, "lo de hoy no cambia");
    // Otra vez: con otro nombre, sin pisar la primera.
    restaurar_carpeta(&n, &id, &viaje, n0, nombre);
    assert!(raiz.join(format!("{nombre} (2)")).is_dir());
    esperar_quieta(&n, &id);
    let a = verificar_aparte(&raiz, &interna, &conocidos);
    assert!(temporales_en(&raiz).is_empty());
    r.ok(&format!(
        "33 archivos idénticos, falta «playa.jpg» y se dice: «{}»; {} archivos en total",
        u.aviso, a.archivos
    ));

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Restaurar sobre un archivo grande sin copia: lo de ahora se guarda antes");
    n.cambiar_ajustes_carpeta(
        &id,
        CambioAjustes {
            umbral_mb: Some(1),
            ..CambioAjustes::default()
        },
    )
    .unwrap();
    let g: Vec<Vec<u8>> = (0..2)
        .map(|i| texto_integro("grande", 40_000, 30 + 2 * i))
        .collect();
    assert!(g[0].len() > 1 << 20);
    original(&fuera.join("datos.csv"), &g[0], 1);
    let docs = el("docs");
    anadir(
        &n,
        &n.preparar_anadir(&id, &docs, &[fuera.join("datos.csv")])
            .unwrap(),
        &[],
    );
    original(&fuera.join("datos.csv"), &g[1], 2);
    let p = n
        .preparar_anadir(&id, &docs, &[fuera.join("datos.csv")])
        .unwrap();
    anadir(&n, &p, &["sustituir"]);
    esperar_quieta(&n, &id);
    let csv = el("docs/datos.csv");
    let v = versiones(&interna, &csv);
    assert_eq!(
        (v.len(), v[0].conservada, v[1].conservada),
        (2, true, false)
    );
    n.restaurar(&id, &csv, 1).unwrap();
    assert_eq!(std::fs::read(raiz.join("docs/datos.csv")).unwrap(), g[0]);
    let v = versiones(&interna, &csv);
    assert!(v[1].conservada, "la v2 no tenía copia y ahora la tiene");
    n.restaurar(&id, &csv, 2).unwrap();
    assert_eq!(std::fs::read(raiz.join("docs/datos.csv")).unwrap(), g[1]);
    esperar_quieta(&n, &id);
    r.ok("se va y se vuelve entre las dos versiones sin perder ninguna");

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.38: proteger una carpeta y un archivo");
    let informe = el("docs/informe.txt");
    assert_eq!(
        n.proteger(&id, std::slice::from_ref(&viaje), true)
            .unwrap()
            .aviso,
        "«viaje» protegido"
    );
    n.proteger(&id, std::slice::from_ref(&informe), true)
        .unwrap();
    // También lo que llega después, desde el Explorador.
    escribir(
        &raiz.join("viaje/2025/tarde.txt"),
        &texto_integro("tarde", 5, 80),
    );
    esperar_quieta(&n, &id);
    let d = n.detalle(&id, &el("viaje/2025/tarde.txt")).unwrap();
    assert_eq!(
        (d.protegido, d.protegido_por.as_deref()),
        (false, Some("viaje"))
    );
    assert!(n.detalle(&id, &informe).unwrap().protegido);
    assert!(fila(&n, &id, "", "viaje").protegido && !fila(&n, &id, "", "docs").protegido);
    assert!(fila(&n, &id, &docs, "informe.txt").protegido);
    assert!(fila(&n, &id, &el("viaje/2025"), "tarde.txt").protegido);
    let l: Vec<String> = n
        .protegidos(&id)
        .unwrap()
        .into_iter()
        .map(|p| p.ruta)
        .collect();
    assert_eq!(l, ["docs/informe.txt", "viaje"]);
    assert_eq!(actividad(&n, &id, "protegido").len(), 2);
    r.ok("lo de dentro queda protegido, también un archivo que llega después");

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.38: borrar, sustituir y mover piden una confirmación aparte");
    let antes = (contenidos(&raiz), seq_de(&interna));
    original(
        &fuera.join("informe.txt"),
        &texto_integro("informe nuevo", 9, 81),
        3,
    );
    let tarde = el("viaje/2025/tarde.txt");
    // La carpeta que contiene algo protegido, algo protegido por la de encima, y lo marcado.
    for (x, quien) in [
        (&docs, "docs/informe.txt"),
        (&tarde, "viaje"),
        (&informe, "docs/informe.txt"),
    ] {
        let uno = std::slice::from_ref(x);
        assert_eq!(n.para_enviar(&id, uno).unwrap().protegidos, [quien]);
        let e = n.enviar_a_papelera(&id, uno).unwrap_err();
        assert!(e.contains(quien) && e.contains("protegido"), "{e}");
        let destino = if x == &docs { &viaje } else { "" };
        assert!(!n.para_mover(&id, uno, destino).unwrap().is_empty());
        assert!(n.mover(&id, uno, destino).is_err());
    }
    // Mover dentro de la misma carpeta protegida no la saca de su protección.
    assert!(n
        .para_mover(&id, std::slice::from_ref(&tarde), &viaje)
        .unwrap()
        .is_empty());
    let p = n
        .preparar_anadir(&id, &docs, &[fuera.join("informe.txt")])
        .unwrap();
    assert_eq!(p.choques[0].protegido.as_deref(), Some(""));
    let e = n
        .confirmar_anadir(p.n, &["sustituir".into()], false)
        .unwrap_err();
    assert!(e.contains("protegido"), "{e}");
    esperar_quieta(&n, &id);
    assert_eq!(
        (contenidos(&raiz), seq_de(&interna)),
        antes,
        "sin confirmar no pasa nada"
    );
    // Confirmado, sí.
    let t = info(&n, &id).anadir.tandas;
    n.confirmar_anadir_con(p.n, &["sustituir".into()], false, true)
        .unwrap();
    esperar(Duration::from_secs(60), "se sustituye", || {
        let a = info(&n, &id).anadir;
        (a.tandas > t && !a.en_curso).then_some(())
    });
    assert_eq!(
        std::fs::read(raiz.join("docs/informe.txt")).unwrap(),
        texto_integro("informe nuevo", 9, 81)
    );
    n.mover_con(&id, std::slice::from_ref(&tarde), "", true)
        .unwrap();
    assert!(raiz.join("tarde.txt").is_file());
    let d = n.detalle(&id, &tarde).unwrap();
    assert!(
        !d.protegido && d.protegido_por.is_none(),
        "fuera de «viaje» ya no lo está"
    );
    papelera("docs/informe.txt");
    n.enviar_a_papelera_con(&id, std::slice::from_ref(&informe), true)
        .unwrap();
    assert!(!raiz.join("docs/informe.txt").exists());
    n.restaurar_de_papelera(&id, &informe).unwrap();
    assert!(
        n.detalle(&id, &informe).unwrap().protegido,
        "vuelve protegido"
    );
    // Quitar la protección: ya no se pide nada.
    n.proteger(&id, std::slice::from_ref(&viaje), false)
        .unwrap();
    assert!(n
        .para_enviar(&id, &[el("viaje/hoy.txt")])
        .unwrap()
        .protegidos
        .is_empty());
    esperar_quieta(&n, &id);
    r.ok("sin confirmar, ni un byte ni un cambio en la lista; confirmado, se hace");

    // 9 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.11: dejar de compartir no toca la carpeta, y deja de mirarla");
    let lista_antes = lista_viva(&interna);
    let fotos_antes = foto_fija(&raiz);
    let reglas_antes = format!("{:?}", n.reglas(&id).unwrap().reglas);
    let seq_antes = seq_de(&interna);
    let aviso = n.dejar_de_compartir(&id).unwrap();
    assert!(aviso.contains("ya no se comparte"), "{aviso}");
    assert!(n.espacios().is_empty(), "fuera de la barra lateral");
    assert_eq!(foto_fija(&raiz), fotos_antes, "ni un byte ni una fecha");
    assert!(interna.join("space.sqlite").is_file(), "el historial sigue");
    assert!(n.listar(&id, "", "nombre", false, 0, 10).is_err());
    // Mientras no se comparte: se edita, se borra, se añade y se renombra.
    escribir(&raiz.join("viaje/hoy.txt"), &texto_integro("hoy v2", 6, 90));
    // Primero lo nuevo: ext4 le daría el identificador de lo recién borrado (NTFS y APFS, no).
    escribir(
        &raiz.join("mientras.txt"),
        &texto_integro("mientras", 6, 91),
    );
    std::fs::remove_file(raiz.join("viaje/notas/n05.txt")).unwrap();
    std::fs::rename(raiz.join("tarde.txt"), raiz.join("docs/tarde.txt")).unwrap();
    std::thread::sleep(Duration::from_secs(5));
    assert_eq!(seq_de(&interna), seq_antes, "no se apunta nada");
    drop(n);
    n = b.arrancar();
    std::thread::sleep(Duration::from_secs(4));
    assert!(n.espacios().is_empty(), "tampoco al volver a abrir la app");
    assert_eq!(seq_de(&interna), seq_antes);
    r.ok(&aviso);

    // 10 ────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.11: al elegirla otra vez, se reanuda con su historial y recoge lo que cambió");
    let c = n.comprobar_carpeta(&raiz).unwrap();
    assert!(c.se_puede, "{:?}", c.motivos);
    let re = c.reanudar.unwrap();
    assert_eq!((re.id.as_str(), re.nombre.as_str()), (id.as_str(), "Casa"));
    assert!(re.versiones > 30 && re.dejada_ms >= re.creada_ms && re.historial > 0);
    let e = n.reanudar_carpeta_compartida("Casa de siempre").unwrap();
    assert_eq!(
        (e.id.as_str(), e.nombre.as_str()),
        (id.as_str(), "Casa de siempre")
    );
    esperar_arranque(&n, &id);
    esperar_listo(&n, &id, Duration::from_secs(300));
    esperar_quieta(&n, &id);
    nada_desaparece(&interna, &lista_antes);
    let v = versiones(&interna, &el("viaje/hoy.txt"));
    assert_eq!(v.len(), 2, "lo editado mientras tanto, una versión nueva");
    assert_eq!(
        el("docs/tarde.txt"),
        tarde,
        "lo movido mientras tanto es el mismo archivo"
    );
    assert!(id_de(&interna, "mientras.txt").is_some());
    let n05 = hex(&lista_antes["viaje/notas/n05.txt"].0);
    let pap = n.papelera(&id).unwrap().filas;
    assert!(
        pap.iter().any(|f| f.id == n05),
        "lo borrado mientras tanto, en la papelera"
    );
    assert_eq!(format!("{:?}", n.reglas(&id).unwrap().reglas), reglas_antes);
    assert!(
        n.detalle(&id, &informe).unwrap().protegido,
        "sigue protegido"
    );
    // Lo de antes de dejarla se ve y se abre.
    let f = entonces(&n, &id, &el("viaje/notas"), n0, "n03.txt");
    let c = n.copia_como_estaba(&id, &f.id, n0).unwrap();
    assert_eq!(std::fs::read(c).unwrap(), texto_integro("n3", 20, 3));
    assert_eq!(actividad(&n, &id, "dejada").len(), 1);
    assert_eq!(actividad(&n, &id, "reanudada").len(), 1);
    registro_correcto(&n, &id);
    verificar_aparte(&raiz, &interna, &conocidos);
    r.ok("mismo historial, reglas y protegidos; un editado, un borrado, un movido y un nuevo, recogidos");

    // 11 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Otra carpeta que se quita y se empieza de cero; y una cambiada de nombre");
    let otra = b.dir.ruta().join("Otra");
    escribir(&otra.join("a.txt"), &texto_integro("a", 5, 1));
    let (o1, _) = b.compartir(&n, &otra, "Otra", &[]);
    n.dejar_de_compartir(&o1).unwrap();
    assert_eq!(n.espacios().len(), 1, "la primera sigue");
    assert!(n.comprobar_carpeta(&otra).unwrap().reanudar.is_some());
    let (o2, _) = b.compartir(&n, &otra, "Otra", &[]);
    assert_ne!(o1, o2, "de cero es otra carpeta compartida");
    n.dejar_de_compartir(&o2).unwrap();
    // Se ofrece la que se dejó más tarde.
    assert_eq!(n.comprobar_carpeta(&otra).unwrap().reanudar.unwrap().id, o2);
    let mudada = b.dir.ruta().join("Otra mudada");
    std::fs::rename(&otra, &mudada).unwrap();
    let re = n.comprobar_carpeta(&mudada).unwrap().reanudar;
    if cfg!(windows) {
        assert_eq!(re.unwrap().id, o2, "se reconoce aunque cambie de nombre");
        n.reanudar_carpeta_compartida("Otra").unwrap();
        esperar_arranque(&n, &o2);
        esperar_listo(&n, &o2, Duration::from_secs(120));
        esperar_quieta(&n, &o2);
        assert_eq!(n.listar(&o2, "", "nombre", false, 0, 10).unwrap().total, 1);
        n.dejar_de_compartir(&o2).unwrap();
        r.ok("se ofrece la última, y se reconoce por su identificador en el disco");
    } else {
        println!("     ▲▲▲ SALTADO ▲▲▲ reconocer la carpeta cambiada de nombre: necesita NTFS");
        r.ok("se ofrece la última que se dejó");
    }
    n.cancelar_carpeta();

    // 12 ────────────────────────────────────────────────────────────────────────────────
    r.paso("El proceso muere a mitad de restaurar la carpeta, de dejar de compartir y de reanudar");
    let h = Hijo {
        test: "hijo_set_o",
        datos: b.datos.clone(),
        clave: b.clave.clone(),
        espacio: id.clone(),
        raiz: raiz.clone(),
        dir: b.dir.ruta().to_path_buf(),
    };
    let antes = contenidos(&raiz);
    let abrir = |n: &Nucleo| {
        esperar_arranque(n, &id);
        esperar_listo(n, &id, Duration::from_secs(300));
        esperar_quieta(n, &id);
    };
    drop(n);
    let restaurada = "viaje de entonces";
    morir_en(
        &h,
        &format!("carpeta|{viaje}|{n0}|{restaurada}"),
        "pasado-montada",
    );
    n = b.arrancar();
    abrir(&n);
    assert!(
        temporales_en(&raiz).is_empty(),
        "la carpeta a medias se quita"
    );
    assert_eq!(contenidos(&raiz), antes, "y lo demás, como estaba");
    drop(n);
    // Muerto por dentro ya archivada: para este equipo sigue compartida, y sigue funcionando.
    morir_en(&h, "quitar", "compartir-archivada");
    n = b.arrancar();
    assert_eq!(n.espacios().len(), 1);
    abrir(&n);
    escribir(
        &raiz.join("docs/tras-morir.txt"),
        &texto_integro("tras", 5, 95),
    );
    esperar_quieta(&n, &id);
    assert!(
        id_de(&interna, "docs/tras-morir.txt").is_some(),
        "se sigue vigilando"
    );
    n.dejar_de_compartir(&id).unwrap();
    drop(n);
    // Muerto al reanudar: sigue sin compartirse, y se vuelve a ofrecer.
    morir_en(&h, "reanudar", "compartir-reanudada");
    n = b.arrancar();
    assert!(n.espacios().is_empty());
    assert_eq!(n.comprobar_carpeta(&raiz).unwrap().reanudar.unwrap().id, id);
    n.reanudar_carpeta_compartida("Casa").unwrap();
    abrir(&n);
    r.ok("tres muertes: ni restos, ni una carpeta a medio compartir");

    // 13 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Al final: coherente, registro correcto y la verificación aparte cuadra");
    let (c, t) = comprobar(&n, &id);
    assert!(c.correcta, "{c:?}");
    registro_correcto(&n, &id);
    let a = verificar_aparte(&raiz, &interna, &conocidos);
    r.ok(&format!(
        "{} archivos, {} versiones reconstruidas; «Comprobar carpeta», {}",
        a.archivos,
        a.versiones,
        segundos(t)
    ));
    drop(n);
    r.fin();
}

fn hex(b: &[u8]) -> String {
    espacio::hex_id(&b.try_into().unwrap())
}
