//! Batería de integración del set N de la fase 1 (`D-74`, `D-88`): ver como estaba.
//!
//! - **HU-1.33**: después de once cosas hechas desde la app y desde el Explorador (editar,
//!   renombrar, mover carpetas, crear, borrar, restaurar, ignorar con una regla), la carpeta se
//!   ve en **cada uno** de esos momentos exactamente como estaba, por nº de cambio y por hora:
//!   mismos nombres, mismos sitios, y cada archivo abierto desde ahí tiene la huella que tenía.
//!   Se comprueba qué dice de cada cosa comparada con hoy, abrir, guardar una copia y restaurar
//!   un archivo cambiado, uno movido y uno que está en la papelera.
//! - **HU-1.34**: cada pareja de momentos se compara y sale lo mismo que comparando a mano las
//!   dos listas; y cada cosa hecha coincide con su entrada en la actividad.
//! - **Rapidez**: con 100 000 entradas y 500 000 cambios, listar 1 000 elementos en cualquier
//!   momento, por debajo de 200 ms.
//! - Un proceso hijo con la app muere en cada paso de sacar un archivo de la papelera como
//!   estaba: al volver a abrir, o ha salido entero o sigue en la papelera.
//!
//! **Sin atajos:** la app es la de verdad (identidad en el chip, papelera del sistema) y lo que
//! dice se contrasta con lo que se apuntó del disco y de la lista en cada momento (`std::fs` y
//! SQL propio). La vista (V-14) y sus teclas se revisan a mano.
//!
//! ```text
//! .\pruebas -Completas 1n
//! cargo test --release -p atmosphere-app --test fase1_set_n -- --ignored --nocapture --test-threads=1
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::too_many_lines)]

mod comun;

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;
use std::time::{Duration, Instant};

use atmosphere_app::nucleo::{CambioEntre, Cuando, FilaPasado, FiltroVista, Nucleo};
use atmosphere_core::db::rusqlite::params;
use atmosphere_core::espacio;
use atmosphere_core::pasado::{self, Foto};
use comun::{
    comprobar, conexion, disco, escribir, esperar_arranque, esperar_listo, esperar_quieta, huella,
    id_de, jpeg, lista_viva, morir_en, pdf, registro_correcto, segundos, seq_de, soy_hijo,
    temporales_en, texto_integro, verificar_aparte, versiones, Bateria, Hijo, Relato, Vivas,
};

fn por_seq(n: i64) -> Cuando {
    Cuando {
        seq: Some(n),
        ms: None,
    }
}

fn por_hora(ms: i64) -> Cuando {
    Cuando {
        seq: None,
        ms: Some(ms),
    }
}

/// Lo que se apunta de un momento, por fuera de lo que se prueba.
struct Apunte {
    que: &'static str,
    seq: i64,
    ms: i64,
    /// Ruta → (`file_id`, carpeta, huella), con SQL propio, comprobada contra el disco.
    lista: Vivas,
}

fn apuntar(que: &'static str, raiz: &Path, interna: &Path, ignorado: &[&str]) -> Apunte {
    let lista = lista_viva(interna);
    // La lista de ese momento es el disco de ese momento.
    let en_disco: BTreeSet<String> = disco(raiz)
        .into_keys()
        .filter(|r| !ignorado.iter().any(|x| r.ends_with(x)))
        .collect();
    assert_eq!(
        lista.keys().cloned().collect::<BTreeSet<_>>(),
        en_disco,
        "{que}: la lista no es el disco"
    );
    for (r, (_, carpeta, h)) in &lista {
        if !carpeta {
            assert_eq!(
                h.as_deref(),
                Some(&huella(&std::fs::read(raiz.join(r)).unwrap())[..]),
                "{que}: «{r}»"
            );
        }
    }
    Apunte {
        que,
        seq: seq_de(interna),
        ms: espacio::ahora_ms(),
        lista,
    }
}

/// La carpeta entera en un momento, recorrida como la recorre la ventana, de 7 en 7 filas.
fn recorrer(n: &Nucleo, id: &str, cuando: Cuando) -> BTreeMap<String, FilaPasado> {
    let mut todo = BTreeMap::new();
    let mut pendientes = vec![(String::new(), String::new())];
    while let Some((carpeta, ruta)) = pendientes.pop() {
        let mut desde = 0;
        loop {
            let v = n.ver_como_estaba(id, &carpeta, cuando, desde, 7).unwrap();
            assert!(v.momento.is_some() && v.no_existia.is_none());
            assert_eq!(v.carpeta, carpeta);
            let camino: Vec<&str> = v.camino[1..].iter().map(|t| t.nombre.as_str()).collect();
            assert_eq!(camino.join("/"), ruta, "la ruta de entonces");
            desde += v.filas.len() as u64;
            for f in v.filas {
                let r = if ruta.is_empty() {
                    f.nombre.clone()
                } else {
                    format!("{ruta}/{}", f.nombre)
                };
                if f.carpeta {
                    pendientes.push((f.id.clone(), r.clone()));
                }
                assert!(todo.insert(r.clone(), f).is_none(), "«{r}» repetido");
            }
            if desde >= v.total {
                break;
            }
        }
    }
    todo
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Compara dos apuntes a mano: `(tipos, ruta en A, ruta en B)` de cada fila esperada.
type Fila = (Vec<&'static str>, Option<String>, Option<String>);

fn a_mano(a: &Vivas, b: &Vivas) -> BTreeSet<Fila> {
    type PorId = BTreeMap<Vec<u8>, (String, bool, Option<Vec<u8>>)>;
    let por_id = |v: &Vivas| -> PorId {
        v.iter()
            .map(|(r, x)| (x.0.clone(), (r.clone(), x.1, x.2.clone())))
            .collect()
    };
    let (ia, ib) = (por_id(a), por_id(b));
    let madre =
        |v: &Vivas, r: &str| -> Option<Vec<u8>> { r.rsplit_once('/').map(|(c, _)| v[c].0.clone()) };
    let nombre = |r: &str| r.rsplit('/').next().unwrap().to_string();
    let mut out = BTreeSet::new();
    for (id, (ra, carpeta, ha)) in &ia {
        if let Some((rb, _, hb)) = ib.get(id) {
            let mut t = Vec::new();
            if !carpeta && ha != hb {
                t.push("modificado");
            }
            if nombre(ra) != nombre(rb) || madre(a, ra) != madre(b, rb) {
                t.push("movido");
            }
            if !t.is_empty() {
                out.insert((t, Some(ra.clone()), Some(rb.clone())));
            }
        } else if madre(a, ra).is_none_or(|m| ib.contains_key(&m)) {
            // Lo que se fue con su carpeta va en la fila de la carpeta.
            out.insert((vec!["eliminado"], Some(ra.clone()), None));
        }
    }
    for (id, (rb, ..)) in &ib {
        if !ia.contains_key(id) && madre(b, rb).is_none_or(|m| ia.contains_key(&m)) {
            out.insert((vec!["anadido"], None, Some(rb.clone())));
        }
    }
    out
}

fn filas(v: &[CambioEntre]) -> BTreeSet<Fila> {
    v.iter()
        .map(|f| (f.tipos.clone(), f.ruta_a.clone(), f.ruta_b.clone()))
        .collect()
}

/// El hijo: saca de la papelera un archivo como estaba y muere donde toque.
#[test]
fn hijo_set_n() {
    let Some((h, obra)) = soy_hijo() else { return };
    let n = Nucleo::arrancar_en(&h.datos, &h.clave);
    esperar_listo(&n, &h.espacio, Duration::from_secs(300));
    esperar_quieta(&n, &h.espacio);
    let (elemento, seq) = obra.split_once(' ').unwrap();
    n.restaurar_como_estaba(&h.espacio, elemento, seq.parse().unwrap())
        .unwrap();
    panic!("el hijo tenía que morir antes de llegar aquí");
}

#[test]
#[ignore = "batería del set N de la fase 1 (D-74): .\\pruebas -Completas 1n"]
fn fase1_set_n_ver_como_estaba() {
    let mut r = Relato::empezar(
        "Set N",
        "Set N de la fase 1 · ver como estaba y comparar dos momentos (HU-1.33, HU-1.34)",
    );
    let b = Bateria::nueva("n");
    let raiz = b.dir.ruta().join("Casa");
    let mut conocidos: HashSet<[u8; 32]> = HashSet::new();
    r.dato("carpeta de prueba", b.dir.ruta().display());

    // 1 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Arrancar la app, crear la identidad y compartir «Casa»");
    let n = b.arrancar();
    if !b.identidad(&n, &r, "Equipo de prueba · set N") {
        return;
    }
    let antes_de_crear = espacio::ahora_ms() - 1000;
    for i in 0..60u32 {
        escribir(
            &raiz.join(format!(
                "docs/{}/n{i:02}.txt",
                ["a", "b", "c"][i as usize % 3]
            )),
            &texto_integro(&format!("n{i}"), 20, u64::from(i)),
        );
    }
    for i in 0..25u32 {
        escribir(
            &raiz.join(format!("código/src/m{i:02}.rs")),
            &texto_integro(&format!("m{i}"), 30, 100 + u64::from(i)),
        );
    }
    for (ruta, etiqueta) in [
        ("docs/informe.txt", "informe"),
        ("docs/borrador.md", "borrador"),
        ("docs/viejo.txt", "viejo"),
        ("notas/x.txt", "x"),
        ("notas/traza.log", "traza"),
    ] {
        escribir(&raiz.join(ruta), &texto_integro(etiqueta, 50, 7));
    }
    let foto = jpeg(200_000, 1);
    let plano = pdf(1);
    conocidos.extend([huella(&foto), huella(&plano)]);
    escribir(&raiz.join("fotos/2025/playa.jpg"), &foto);
    escribir(&raiz.join("docs/plano.pdf"), &plano);
    std::fs::create_dir_all(raiz.join("vacía")).unwrap();
    let (id, interna) = b.compartir(&n, &raiz, "Casa", &[]);
    let el = |rel: &str| id_de(&interna, rel).unwrap();
    let mut ap = vec![apuntar("recién creada", &raiz, &interna, &[])];
    r.ok(&format!("{} elementos", ap[0].lista.len()));

    // 2 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Once cosas, desde la app y desde el Explorador, apuntando la carpeta tras cada una");
    let mut tipos: Vec<(&'static str, &'static [&'static str])> = Vec::new();
    let mut ignorado: Vec<&str> = Vec::new();
    let mut hacer = |que: &'static str,
                     actividad: &'static [&'static str],
                     ignora: Option<&'static str>,
                     f: &mut dyn FnMut()| {
        f();
        ignorado.extend(ignora);
        esperar_quieta(&n, &id);
        let a = apuntar(que, &raiz, &interna, &ignorado);
        assert!(
            a.seq > ap.last().unwrap().seq,
            "«{que}» no hizo ningún cambio"
        );
        // Lo siguiente, en otro milisegundo: una hora incluye todo lo hecho en ella.
        while espacio::ahora_ms() <= a.ms {
            std::thread::sleep(Duration::from_millis(1));
        }
        ap.push(a);
        tipos.push((que, actividad));
    };
    let borrador = el("docs/borrador.md");
    let informe = el("docs/informe.txt");
    let viejo = el("docs/viejo.txt");
    let codigo = el("código");
    hacer("editar fuera un texto", &["version"], None, &mut || {
        escribir(
            &raiz.join("docs/informe.txt"),
            &texto_integro("informe v2", 55, 8),
        );
    });
    hacer("renombrar en la app", &["renombrado"], None, &mut || {
        n.renombrar(&id, &borrador, "final.md").unwrap();
    });
    hacer(
        "mover en la app una carpeta a otra nueva",
        &["anadir", "movido"],
        None,
        &mut || {
            n.nueva_carpeta(&id, "", "archivo").unwrap();
            n.mover(&id, &[el("fotos/2025")], &el("archivo")).unwrap();
        },
    );
    hacer(
        "crear fuera una carpeta con 41 archivos",
        &["anadir"],
        None,
        &mut || {
            // Se monta aparte y aparece de una vez, como al pegarla.
            let aparte = b.dir.ruta().join("aparte");
            for i in 0..41u32 {
                escribir(
                    &aparte.join(format!("s{}/k{i}.txt", i % 4)),
                    &texto_integro(&format!("k{i}"), 5, 500 + u64::from(i)),
                );
            }
            std::fs::rename(&aparte, raiz.join("nueva")).unwrap();
        },
    );
    b.en_la_papelera
        .lock()
        .unwrap()
        .push(raiz.join("docs/viejo.txt"));
    hacer(
        "enviar a la papelera un texto",
        &["papelera"],
        None,
        &mut || {
            n.enviar_a_papelera(&id, std::slice::from_ref(&viejo))
                .unwrap();
        },
    );
    b.en_la_papelera.lock().unwrap().push(raiz.join("código"));
    hacer(
        "enviar a la papelera una carpeta",
        &["papelera"],
        None,
        &mut || {
            n.enviar_a_papelera(&id, std::slice::from_ref(&codigo))
                .unwrap();
        },
    );
    hacer(
        "borrar fuera un texto",
        &["eliminado_fuera"],
        None,
        &mut || {
            std::fs::remove_file(raiz.join("notas/x.txt")).unwrap();
        },
    );
    hacer(
        "editar y mover fuera el renombrado",
        &["movido", "version"],
        None,
        &mut || {
            std::fs::rename(raiz.join("docs/final.md"), raiz.join("notas/final.md")).unwrap();
            esperar_quieta(&n, &id);
            escribir(
                &raiz.join("notas/final.md"),
                &texto_integro("final v2", 60, 9),
            );
        },
    );
    hacer(
        "restaurar la carpeta de la papelera",
        &["restaurada"],
        None,
        &mut || {
            n.restaurar_de_papelera(&id, &codigo).unwrap();
        },
    );
    hacer(
        "ignorar *.log con una regla",
        &["ignorada"],
        Some(".log"),
        &mut || {
            n.cambiar_reglas(&id, &[("*.log".into(), "excluir".into())])
                .unwrap();
        },
    );
    hacer(
        "cambiar fuera un documento",
        &["version"],
        None,
        &mut || {
            // Como Office: un archivo nuevo en su sitio (la versión de antes se conserva).
            let p2 = pdf(2);
            let t = raiz.join("docs/plano-nuevo.tmp");
            std::fs::write(&t, &p2).unwrap();
            std::fs::remove_file(raiz.join("docs/plano.pdf")).unwrap();
            std::fs::rename(&t, raiz.join("docs/plano.pdf")).unwrap();
        },
    );
    conocidos.insert(huella(&pdf(2)));
    r.ok(&format!(
        "{} momentos apuntados, del cambio {} al {}",
        ap.len(),
        ap[0].seq,
        ap.last().unwrap().seq
    ));

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.33: en cada momento, por número y por hora, lo mismo que había");
    let (mut abiertos, mut vistos) = (0u32, 0usize);
    for a in &ap {
        let v = recorrer(&n, &id, por_seq(a.seq));
        assert_eq!(
            v.keys().collect::<Vec<_>>(),
            a.lista.keys().collect::<Vec<_>>(),
            "{}: rutas",
            a.que
        );
        let h = recorrer(&n, &id, por_hora(a.ms));
        assert_eq!(h, v, "{}: por hora es lo mismo que por número", a.que);
        for (ruta, f) in &v {
            let (fid, carpeta, hu) = &a.lista[ruta];
            assert_eq!(f.id, hex(fid), "{}: «{ruta}» es otro", a.que);
            assert_eq!(f.carpeta, *carpeta);
            vistos += 1;
            // Cada archivo, abierto desde ahí, es el de entonces. De los que no cambian nunca
            // basta con unos cuantos.
            if !carpeta && (!ruta.contains("/n") || abiertos % 5 == 0) {
                assert!(f.conservado, "{}: «{ruta}»: {}", a.que, f.comparado);
                let c = n.copia_como_estaba(&id, &f.id, a.seq).unwrap();
                assert_eq!(
                    Some(&huella(&std::fs::read(&c).unwrap())[..]),
                    hu.as_deref(),
                    "{}: «{ruta}» abierto no es el de entonces",
                    a.que
                );
                assert!(std::fs::metadata(&c).unwrap().permissions().readonly());
            }
            abiertos += u32::from(!carpeta);
        }
    }
    let v = n
        .ver_como_estaba(&id, "", por_hora(antes_de_crear), 0, 100)
        .unwrap();
    assert!(v.momento.is_none() && v.filas.is_empty() && v.creada_ms > antes_de_crear);
    let l = n.linea_del_tiempo(&id).unwrap();
    assert_eq!(l.ultimo, ap.last().unwrap().seq);
    assert_eq!(l.tramos.iter().sum::<u64>(), l.ultimo.unsigned_abs());
    r.ok(&format!(
        "{} momentos, {vistos} elementos idénticos a lo apuntado; antes de crearla no hay nada",
        ap.len()
    ));

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Qué se dice de cada cosa comparada con hoy (V-14-E04)");
    let de = |v: &BTreeMap<String, FilaPasado>, x: &str| (v[x].comparado.clone(), v[x].estado);
    let v = recorrer(&n, &id, por_seq(ap[0].seq));
    for (ruta, texto, estado) in [
        ("docs/informe.txt", "Distinto de hoy (ahora v2)", "distinto"),
        (
            "docs/borrador.md",
            "Distinto de hoy (ahora v2) · Ahora se llama «final.md» · Ahora está en «notas»",
            "distinto",
        ),
        ("docs/viejo.txt", "Ya no existe (en la papelera)", "no_esta"),
        ("notas/x.txt", "Ya no existe (en la papelera)", "no_esta"),
        (
            "notas/traza.log",
            "Ahora se ignora (reglas de la carpeta)",
            "no_esta",
        ),
        ("fotos/2025", "Ahora está en «archivo»", "distinto"),
        (
            "fotos/2025/playa.jpg",
            "Ahora está en «archivo › 2025»",
            "distinto",
        ),
        ("código/src/m03.rs", "Igual que hoy", "igual"),
        ("docs", "Sigue aquí", "igual"),
    ] {
        assert_eq!(de(&v, ruta), (texto.to_string(), estado), "«{ruta}»");
    }
    assert!(!v["código/src/m03.rs"].restaurable && !v["notas/traza.log"].restaurable);
    assert!(v["docs/viejo.txt"].en_papelera && v["docs/informe.txt"].restaurable);
    // Una carpeta de hoy que entonces no existía: se ve la de encima.
    let v = n
        .ver_como_estaba(&id, &el("nueva/s1"), por_seq(ap[0].seq), 0, 100)
        .unwrap();
    assert_eq!(
        (v.no_existia.as_deref(), v.carpeta.as_str()),
        (Some("s1"), "")
    );
    r.ok("nueve casos, cada uno con su texto");

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.34: cada pareja de momentos, comparada con hacerlo a mano");
    let mut parejas = 0;
    let mut diferencias = 0;
    for i in 0..ap.len() {
        for j in i..ap.len() {
            let (a, z) = (&ap[i], &ap[j]);
            // Del revés da lo mismo: A es siempre el más antiguo.
            let d = n
                .comparar_momentos(&id, por_seq(z.seq), por_seq(a.seq), "", 0, 1000)
                .unwrap();
            assert_eq!((d.a.seq, d.b.seq), (a.seq, z.seq));
            let esperado = a_mano(&a.lista, &z.lista);
            assert_eq!(filas(&d.filas), esperado, "de «{}» a «{}»", a.que, z.que);
            let con = |t: &str| esperado.iter().filter(|f| f.0.contains(&t)).count() as u64;
            assert_eq!(
                (d.anadidos, d.modificados, d.movidos, d.eliminados),
                (
                    con("anadido"),
                    con("modificado"),
                    con("movido"),
                    con("eliminado")
                )
            );
            for t in ["anadido", "modificado", "movido", "eliminado"] {
                let f = n
                    .comparar_momentos(&id, por_seq(a.seq), por_seq(z.seq), t, 0, 1000)
                    .unwrap();
                assert_eq!(f.total, con(t), "el filtro «{t}»");
            }
            parejas += 1;
            diferencias += d.filas.len();
        }
    }
    let d = n
        .comparar_momentos(&id, por_seq(ap[0].seq), por_seq(ap[4].seq), "", 0, 1000)
        .unwrap();
    let nueva = d
        .filas
        .iter()
        .find(|f| f.ruta_b.as_deref() == Some("nueva"))
        .unwrap();
    assert_eq!(nueva.dentro, 45, "41 archivos y 4 carpetas dentro");
    // E11: un modificado de texto, con sus dos versiones.
    let m = d.filas.iter().find(|f| f.id == informe).unwrap();
    assert!(m.texto);
    let c = n
        .comparar(&id, &informe, m.version_a.unwrap(), m.version_b.unwrap())
        .unwrap();
    assert!(c.modo == "texto" && c.anadidas > 0);
    r.ok(&format!(
        "{parejas} parejas y {diferencias} diferencias, iguales a las hechas a mano"
    ));

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.34: cada cosa hecha coincide con la actividad de ese periodo");
    for (i, (que, esperados)) in tipos.iter().enumerate() {
        let (a, z) = (&ap[i], &ap[i + 1]);
        let act: Vec<(String, String)> = n
            .actividad(Some(&id), &FiltroVista::default(), None)
            .unwrap()
            .entradas
            .into_iter()
            .filter(|e| e.seq.is_some_and(|s| s > a.seq && s <= z.seq))
            .map(|e| (e.tipo, e.elemento))
            .collect();
        let mut t: Vec<&str> = act.iter().map(|x| x.0.as_str()).collect();
        t.sort_unstable();
        let mut e = esperados.to_vec();
        e.sort_unstable();
        assert_eq!(t, e, "«{que}»: {act:?}");
        // Y cada elemento de la actividad está en la lista de diferencias.
        let d = n
            .comparar_momentos(&id, por_seq(a.seq), por_seq(z.seq), "", 0, 1000)
            .unwrap();
        for (_, elemento) in &act {
            assert!(
                d.filas
                    .iter()
                    .any(|f| f.ruta_a.as_ref() == Some(elemento)
                        || f.ruta_b.as_ref() == Some(elemento)),
                "«{que}»: «{elemento}» está en la actividad y no en las diferencias"
            );
        }
    }
    r.ok(&format!("{} periodos", tipos.len()));

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Guardar una copia y restaurar al presente: cambiado, movido y en la papelera");
    let destino = b.dir.ruta().join("copia guardada.txt");
    assert_eq!(
        n.nombre_como_estaba(&id, &borrador, ap[0].seq).unwrap(),
        "borrador (v1).md"
    );
    n.guardar_como_estaba(&id, &informe, ap[0].seq, &destino)
        .unwrap();
    let informe_v1 = texto_integro("informe", 50, 7);
    assert_eq!(std::fs::read(&destino).unwrap(), informe_v1);
    let antes = lista_viva(&interna);
    // Cambiado: versión nueva, en su sitio de hoy.
    let x = n.restaurar_como_estaba(&id, &informe, ap[0].seq).unwrap();
    assert_eq!(x.estado, "hecha");
    assert_eq!(
        std::fs::read(raiz.join("docs/informe.txt")).unwrap(),
        informe_v1
    );
    assert_eq!(versiones(&interna, &informe).len(), 3);
    // Renombrado, movido y cambiado: el contenido de entonces, con el nombre y el sitio de hoy.
    n.restaurar_como_estaba(&id, &borrador, ap[0].seq).unwrap();
    assert_eq!(
        std::fs::read(raiz.join("notas/final.md")).unwrap(),
        texto_integro("borrador", 50, 7)
    );
    assert!(!raiz.join("docs/borrador.md").exists());
    // En la papelera, con el contenido que tenía (aquí, el mismo): sale sin versión nueva.
    let x = n.restaurar_como_estaba(&id, &viejo, ap[0].seq).unwrap();
    assert!(x.aviso.contains("de la papelera"), "{}", x.aviso);
    assert_eq!(
        std::fs::read(raiz.join("docs/viejo.txt")).unwrap(),
        texto_integro("viejo", 50, 7)
    );
    assert_eq!(versiones(&interna, &viejo).len(), 1);
    // Y con otro contenido: se edita, se borra y sale como estaba al principio.
    escribir(
        &raiz.join("docs/viejo.txt"),
        &texto_integro("viejo v2", 10, 3),
    );
    esperar_quieta(&n, &id);
    n.enviar_a_papelera(&id, std::slice::from_ref(&viejo))
        .unwrap();
    n.restaurar_como_estaba(&id, &viejo, ap[0].seq).unwrap();
    assert_eq!(
        std::fs::read(raiz.join("docs/viejo.txt")).unwrap(),
        texto_integro("viejo", 50, 7)
    );
    let v = versiones(&interna, &viejo);
    assert_eq!((v.len(), v[2].restaurada_de), (3, Some(1)));
    // Igual que hoy: no hay nada que restaurar, y se dice.
    let err = n.restaurar_como_estaba(&id, &viejo, ap[0].seq).unwrap_err();
    assert!(err.contains("el mismo que hoy"), "{err}");
    esperar_quieta(&n, &id);
    // Lo demás de hoy no ha cambiado.
    let mut esperada: BTreeSet<String> = antes.keys().cloned().collect();
    esperada.insert("docs/viejo.txt".into());
    assert_eq!(
        lista_viva(&interna)
            .keys()
            .cloned()
            .collect::<BTreeSet<_>>(),
        esperada
    );
    assert!(temporales_en(&raiz).is_empty());
    // El pasado sigue siendo el que era.
    for a in [&ap[0], &ap[6]] {
        let v = recorrer(&n, &id, por_seq(a.seq));
        assert_eq!(
            v.keys().collect::<Vec<_>>(),
            a.lista.keys().collect::<Vec<_>>()
        );
    }
    r.ok("cada uno con su contenido de entonces; lo demás de hoy, y el pasado, igual");

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("El proceso muere en cada paso de sacar un archivo de la papelera como estaba");
    escribir(
        &raiz.join("docs/viejo.txt"),
        &texto_integro("viejo v4", 10, 4),
    );
    esperar_quieta(&n, &id);
    n.enviar_a_papelera(&id, std::slice::from_ref(&viejo))
        .unwrap();
    let mut n = n;
    let mut fuera = Vec::new();
    for punto in [
        "papelera-temporal-escrito",
        "papelera-anotada",
        "papelera-colocada",
    ] {
        if raiz.join("docs/viejo.txt").exists() {
            escribir(&raiz.join("docs/viejo.txt"), &texto_integro(punto, 10, 4));
            esperar_quieta(&n, &id);
            n.enviar_a_papelera(&id, std::slice::from_ref(&viejo))
                .unwrap();
        }
        esperar_quieta(&n, &id);
        drop(n);
        let h = Hijo {
            test: "hijo_set_n",
            datos: b.datos.clone(),
            clave: b.clave.clone(),
            espacio: id.clone(),
            raiz: raiz.clone(),
            dir: b.dir.ruta().to_path_buf(),
        };
        morir_en(&h, &format!("{viejo} {}", ap[0].seq), punto);
        n = b.arrancar();
        esperar_arranque(&n, &id);
        esperar_listo(&n, &id, Duration::from_secs(300));
        esperar_quieta(&n, &id);
        let p = raiz.join("docs/viejo.txt");
        let en_papelera = n.papelera(&id).unwrap().filas.iter().any(|f| f.id == viejo);
        assert_ne!(
            p.exists(),
            en_papelera,
            "«{punto}»: o está fuera o en la papelera"
        );
        if p.exists() {
            assert_eq!(
                std::fs::read(&p).unwrap(),
                texto_integro("viejo", 50, 7),
                "«{punto}»"
            );
            fuera.push(punto);
        }
        assert!(temporales_en(&raiz).is_empty(), "«{punto}»");
    }
    assert_eq!(fuera, ["papelera-anotada", "papelera-colocada"]);
    r.ok("antes de anotarlo sigue en la papelera; después, sale entero y con el contenido de entonces");

    // 9 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Rapidez: 100 000 entradas y 500 000 cambios");
    rapidez(&r, b.dir.ruta());

    // 10 ────────────────────────────────────────────────────────────────────────────────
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

/// Una base con 100 carpetas de 1 000 archivos y 500 000 cambios (versión nueva, renombrado o
/// mudanza a otra carpeta) escritos con SQL, y las mismas consultas que hace la app.
fn rapidez(r: &Relato, dir: &Path) {
    const CARPETAS: u64 = 100;
    const POR_CARPETA: u64 = 1000;
    const CAMBIOS: u64 = 500_000;
    let raiz = dir.join("Grande");
    std::fs::create_dir_all(&raiz).unwrap();
    let c = espacio::crear(&espacio::NuevoEspacio {
        raiz: &raiz,
        nombre: "Grande",
        raiz_volumen: &dir.join("grande-interna"),
        volumen_id: "v",
        raiz_fs_id: None,
        equipo: &[7; 32],
        reglas: &[],
    })
    .unwrap();
    let mut conn =
        atmosphere_core::db::rusqlite::Connection::open(c.carpeta_interna.join("space.sqlite"))
            .unwrap();
    let id = |k: u64| {
        let mut b = [0u8; 16];
        b[..8].copy_from_slice(&k.to_be_bytes());
        b[15] = 1;
        b
    };
    let mut azar = 0x9E37_79B9_7F4A_7C15u64;
    let mut al_azar = move |n: u64| {
        azar ^= azar << 13;
        azar ^= azar >> 7;
        azar ^= azar << 17;
        azar % n
    };
    let t0 = Instant::now();
    let ts = |seq: u64| 1_700_000_000_000 + i64::try_from(seq).unwrap() * 1000;
    // Las versiones van antes que sus archivos: las claves ajenas se comprueban al final.
    conn.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
    let t = conn.transaction().unwrap();
    {
        let mut e = t
            .prepare(
                "INSERT INTO entries (file_id, parent_id, name, name_key, kind, current_version_id,
                                      created_seq, changed_seq) VALUES (?1, ?2, ?3, ?3, ?4, ?5, 1, ?6)",
            )
            .unwrap();
        let mut v = t
            .prepare(
                "INSERT INTO versions (version_id, file_id, version_no, content_hash, size, category,
                                       storage, seq, author_device_no, origin, created_at)
                 VALUES (?1, ?2, ?3, ?4, 10, 'texto', 'none', ?5, 1, 'disco', ?6)",
            )
            .unwrap();
        let mut rev = t
            .prepare(
                "INSERT INTO entry_revs (file_id, seq_from, seq_to, parent_id, name, version_id, deleted)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0)",
            )
            .unwrap();
        let mut log = t
            .prepare(
                "INSERT INTO log (ts, device_no, action, file_id, target, result, seq, prev_hash, entry_hash)
                 VALUES (?1, 1, 'nueva_version', ?2, 'x', 'aplicada', ?3, zeroblob(32), zeroblob(32))",
            )
            .unwrap();
        let carpeta = |k: u64| id(1_000_000 + k);
        log.execute(params![ts(1), &c.raiz_file_id[..], 1]).unwrap();
        for k in 0..CARPETAS {
            let nombre = format!("carpeta {k:03}");
            e.execute(params![
                &carpeta(k)[..],
                &c.raiz_file_id[..],
                nombre,
                "carpeta",
                None::<i64>,
                1
            ])
            .unwrap();
            rev.execute(params![
                &carpeta(k)[..],
                1,
                None::<i64>,
                &c.raiz_file_id[..],
                nombre,
                None::<i64>
            ])
            .unwrap();
        }
        // (carpeta, nº de nombre, versión, nº de versión, desde qué cambio)
        let mut hoy: Vec<(u64, u64, i64, i64, u64)> = Vec::new();
        let mut version = 0i64;
        for k in 0..CARPETAS * POR_CARPETA {
            version += 1;
            v.execute(params![
                version,
                &id(k)[..],
                1,
                &blake3::hash(&k.to_be_bytes()).as_bytes()[..],
                1,
                ts(1)
            ])
            .unwrap();
            hoy.push((k / POR_CARPETA, 0, version, 1, 1));
        }
        for i in 0..CAMBIOS {
            let seq = i + 2;
            let k = usize::try_from(al_azar(CARPETAS * POR_CARPETA)).unwrap();
            let (cp, nom, ver, no, desde) = hoy[k];
            let ku = k as u64;
            rev.execute(params![
                &id(ku)[..],
                i64::try_from(desde).unwrap(),
                i64::try_from(seq).unwrap(),
                &carpeta(cp)[..],
                format!("archivo {ku:06} {nom}.txt"),
                ver
            ])
            .unwrap();
            hoy[k] = match al_azar(10) {
                0..=6 => {
                    version += 1;
                    v.execute(params![
                        version,
                        &id(ku)[..],
                        no + 1,
                        &blake3::hash(&seq.to_le_bytes()).as_bytes()[..],
                        i64::try_from(seq).unwrap(),
                        ts(seq)
                    ])
                    .unwrap();
                    (cp, nom, version, no + 1, seq)
                }
                7 | 8 => (cp, nom + 1, ver, no, seq),
                _ => (al_azar(CARPETAS), nom, ver, no, seq),
            };
            log.execute(params![ts(seq), &id(ku)[..], i64::try_from(seq).unwrap()])
                .unwrap();
        }
        for (k, (cp, nom, ver, _, desde)) in hoy.iter().enumerate() {
            let ku = k as u64;
            let nombre = format!("archivo {ku:06} {nom}.txt");
            let desde = i64::try_from(*desde).unwrap();
            rev.execute(params![
                &id(ku)[..],
                desde,
                None::<i64>,
                &carpeta(*cp)[..],
                nombre,
                ver
            ])
            .unwrap();
            e.execute(params![
                &id(ku)[..],
                &carpeta(*cp)[..],
                nombre,
                "archivo",
                ver,
                desde
            ])
            .unwrap();
        }
    }
    let ultimo = i64::try_from(CAMBIOS + 1).unwrap();
    t.execute("UPDATE space SET seq = ?1", params![ultimo])
        .unwrap();
    t.commit().unwrap();
    let rotas: i64 = conn
        .query_row("SELECT count(*) FROM pragma_foreign_key_check", [], |f| {
            f.get(0)
        })
        .unwrap();
    assert_eq!(rotas, 0, "la base sintética está bien enlazada");
    drop(conn);
    r.dato("base escrita en", segundos(t0.elapsed()));
    let conn = conexion(&c.carpeta_interna);
    let mut tiempos = Vec::new();
    for k in 0..60i64 {
        let seq = 1 + (ultimo - 1) * k / 59;
        let t = Instant::now();
        let mut f = Foto::nueva(&conn, seq).unwrap();
        let mut hoy = Foto::de_hoy(&conn).unwrap();
        let carpeta = id(1_000_000 + k.unsigned_abs() % CARPETAS);
        let (v, total) = f.listar(&mut hoy, &carpeta, 0, 1000).unwrap().unwrap();
        tiempos.push(t.elapsed());
        assert!(
            v.len() > 800 && total > 800,
            "en el cambio {seq} había {total}"
        );
    }
    tiempos.sort();
    r.dato(
        "listar 1 000 elementos en 60 momentos, comparados con hoy",
        format!("mediana {:?}, peor {:?}", tiempos[30], tiempos[59]),
    );
    assert!(
        tiempos[59] < Duration::from_millis(200),
        "tarda {:?}",
        tiempos[59]
    );
    let t = Instant::now();
    for k in 0..200i64 {
        let ms = ts(1) + k * 2_500_000;
        assert_eq!(pasado::revision_en(&conn, ms).unwrap(), Some(1 + k * 2500));
    }
    r.dato("200 horas → nº de cambio", segundos(t.elapsed()));
    let t = Instant::now();
    let l = pasado::linea(&conn, ts(1), ts(CAMBIOS + 1), 120).unwrap();
    assert_eq!(l.iter().sum::<u64>(), CAMBIOS + 1);
    r.dato("línea de tiempo", segundos(t.elapsed()));
    let t = Instant::now();
    let d = pasado::diferencias(&conn, 1, ultimo).unwrap();
    r.dato(
        "comparar el principio con hoy (500 000 cambios)",
        format!("{} · {} diferencias", segundos(t.elapsed()), d.len()),
    );
    let t = Instant::now();
    let d = pasado::diferencias(&conn, ultimo - 5000, ultimo).unwrap();
    r.dato(
        "comparar los últimos 5 000 cambios",
        format!("{} · {} diferencias", segundos(t.elapsed()), d.len()),
    );
    r.ok("por debajo de 200 ms en cualquier momento");
}
