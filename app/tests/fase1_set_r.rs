//! Batería de integración del set R de la fase 1 (`D-74`, `D-95`): buscar por nombre, lo que
//! se ve alrededor de cualquier vista y las notificaciones.
//!
//! - **HU-1.45**: en una carpeta compartida de 100 000 archivos, los resultados salen en menos
//!   de 300 ms desde la última letra (la espera de la ventana, incluida); son exactamente los
//!   que hay en el disco con esas palabras en el nombre, sin mayúsculas ni tildes y en cualquier
//!   orden; en la carpeta abierta y lo de dentro, o en toda la compartida; ni la papelera ni lo
//!   excluido por las reglas; cada uno dice dónde está.
//! - **HU-1.46**: la tarea en curso con su avance, cuántas hay, lo que espera en Aprobaciones y
//!   el espacio libre del disco; una versión nueva solo se cuenta si el archivo se abrió desde
//!   la app; el freno y lo irrecuperable se cuentan una vez; las notificaciones de Windows
//!   llegan de verdad al centro de notificaciones, con el texto tal cual.
//!
//! **Sin atajos:** la app es la de verdad (identidad en el chip), con su vigilancia, y lo que
//! encuentra se contrasta con el disco, recorrido con `std::fs`, y con otra forma de comparar
//! nombres escrita aquí. Las notificaciones salen con un nombre propio de la prueba y se quitan
//! al acabar. La falta de espacio se prueba con un disco lleno en el set I (administrador), y
//! la ventana se revisa a mano.
//!
//! ```text
//! .\pruebas -Suave -Completas 1r
//! cargo test --release -p atmosphere-app --test fase1_set_r -- --ignored --nocapture --test-threads=1
//! ```
//!
//! `ATM_SET_R_ARCHIVOS` cambia el tamaño de la carpeta (100 000).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::too_many_lines)]

mod comun;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::{Duration, Instant};

use atmosphere_app::nucleo::{ComoAbrir, Nucleo};
use atmosphere_platform::notificaciones::{self, Avisador};
use comun::{
    comprobar, disco, escribir, esperar, esperar_listo, esperar_quieta, id_de, info, jpeg,
    registro_correcto, segundos, texto_integro, Bateria, Relato,
};

/// Lo que espera la ventana tras la última letra (`ESPERA_BUSCAR` en `main.js`).
const ESPERA_VENTANA: Duration = Duration::from_millis(120);
/// La casilla de HU-1.45.
const DESDE_LA_ULTIMA_LETRA: Duration = Duration::from_millis(300);
/// Lo que pide la ventana de una vez.
const PAGINA: u64 = 200;

// ── Los archivos ────────────────────────────────────────────────────────────────────────

const QUE: [&str; 20] = [
    "Informe",
    "Factura",
    "Reunión",
    "Árbol",
    "Año",
    "Niño",
    "Camión",
    "Pingüino",
    "Presupuesto",
    "acta",
    "RESUMEN",
    "Dirección",
    "España",
    "montaña",
    "Música",
    "plano",
    "Análisis",
    "receta",
    "Carta",
    "índice",
];
const DE: [&str; 12] = [
    "final",
    "borrador",
    "enero",
    "otoño",
    "Málaga",
    "casa",
    "trabajo",
    "copia",
    "v2",
    "antiguo",
    "Peña",
    "cumpleaños",
];

/// El archivo `k`: nombres corrientes, con tildes y eñes, repartidos en carpetas.
fn ruta_de(k: usize) -> String {
    let nombre = format!(
        "{} {} {:05}.{}",
        QUE[k % QUE.len()],
        DE[(k / 7) % DE.len()],
        k,
        ["txt", "md", "csv"][k % 3]
    );
    format!("Archivo/Zona {:02}/Caja {:03}/{nombre}", k / 5000, k / 200)
}

// ── Otra forma de comparar nombres ──────────────────────────────────────────────────────

/// Sin mayúsculas ni tildes, letra a letra y a mano: nada de lo que usa la app.
fn plano(s: &str, conservar_ene: bool) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            'ñ' if !conservar_ene => 'n',
            c => c,
        })
        .collect()
}

fn casa(nombre: &str, que: &str) -> bool {
    que.split(' ').filter(|p| !p.is_empty()).all(|p| {
        let ene = p.to_lowercase().contains('ñ');
        plano(nombre, ene).contains(&plano(p, ene))
    })
}

/// Lo que hay que encontrar, según el disco.
fn en_el_disco(hay: &BTreeMap<String, bool>, dentro: &str, que: &str) -> BTreeSet<String> {
    hay.keys()
        .filter(|r| dentro.is_empty() || r.starts_with(&format!("{dentro}/")))
        .filter(|r| casa(r.rsplit('/').next().unwrap(), que))
        .cloned()
        .collect()
}

/// Lo que encuentra la app, pidiendo todas las páginas. Comprueba que cada resultado sale una
/// vez y que dice bien dónde está.
fn encontrado(n: &Nucleo, id: &str, carpeta: &str, que: &str) -> BTreeSet<String> {
    let mut v = BTreeSet::new();
    let mut desde = 0;
    loop {
        let r = n.buscar(id, carpeta, que, desde, 500).unwrap();
        for f in &r.filas {
            let arriba: Vec<&str> = f.ubicacion.split(" › ").skip(1).collect();
            let ruta = if arriba.is_empty() {
                f.fila.nombre.clone()
            } else {
                format!("{}/{}", arriba.join("/"), f.fila.nombre)
            };
            assert!(v.insert(ruta.clone()), "«{que}»: {ruta} sale dos veces");
        }
        desde += r.filas.len() as u64;
        if desde >= r.total {
            assert_eq!(desde, r.total, "«{que}»");
            return v;
        }
        assert!(!r.filas.is_empty(), "«{que}»: página vacía en {desde}");
    }
}

fn p95(v: &mut [Duration]) -> Duration {
    v.sort_unstable();
    v[(v.len() * 95).div_ceil(100) - 1]
}

fn ms(d: Duration) -> String {
    format!("{:.0} ms", d.as_secs_f64() * 1000.0)
}

/// Quita lo que la prueba deja en Windows, también si falla.
struct SinRastro(String);

impl Drop for SinRastro {
    fn drop(&mut self) {
        if let Ok(mut a) = Avisador::nuevo(&self.0, "Atmosphere (prueba)") {
            let _ = a.quitar_todas();
        }
        let _ = notificaciones::olvidar(&self.0);
    }
}

// ── La batería ──────────────────────────────────────────────────────────────────────────

#[test]
#[ignore = "batería del set R de la fase 1 (D-74): .\\pruebas -Suave -Completas 1r"]
fn fase1_set_r_buscar_marco_y_notificaciones() {
    let mut r = Relato::empezar(
        "Set R",
        "Set R de la fase 1 · buscar, barra de estado y notificaciones (HU-1.45, HU-1.46)",
    );
    let cuantos: usize = std::env::var("ATM_SET_R_ARCHIVOS")
        .ok()
        .and_then(|x| x.parse().ok())
        .unwrap_or(100_000);
    let b = Bateria::nueva("r");
    let raiz = b.dir.ruta().join("Grande");
    r.dato("carpeta de prueba", b.dir.ruta().display());

    // 1 ─────────────────────────────────────────────────────────────────────────────────
    r.paso(&format!(
        "Escribir {cuantos} archivos con nombres corrientes"
    ));
    for k in 0..cuantos {
        escribir(
            &raiz.join(ruta_de(k)),
            format!("archivo {k} de la prueba\n").as_bytes(),
        );
    }
    for x in [
        "Año nuevo.txt",
        "ano.txt",
        "Mis cosas/Plan.md",
        "Mis cosas/El plan de 2026.md",
        "Mis cosas/aeroplano.txt",
        "Mis cosas/100% _real_.txt",
        "Mis cosas/2026 - Informe definitivo.md",
        "Mis cosas/registro oculto.log",
    ] {
        escribir(&raiz.join(x), x.as_bytes());
    }
    r.ok("con tildes, eñes, mayúsculas y signos");

    // 2 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.46: al compartirla, la barra de estado dice qué se hace y por dónde va");
    let mut n = b.arrancar();
    if !b.identidad(&n, &r, "Equipo de prueba · set R") {
        return;
    }
    assert!(n.al_dia(None).marco.tarea.is_none(), "nada que hacer");
    let c = n.comprobar_carpeta(&raiz).unwrap();
    assert!(c.se_puede, "{:?}", c.motivos);
    let e = n
        .crear_carpeta_compartida_con("Grande", &[("*.log".into(), "excluir".into())])
        .unwrap();
    let id = e.id.clone();
    let interna = atmosphere_core::espacio::carpeta_interna(
        &b.raiz_del_disco,
        &atmosphere_core::espacio::id_de_hex(&id).unwrap(),
    );
    b.internas.lock().unwrap().push(interna.clone());
    let (mut vistos, mut leyendo, mut tiempos) = (Vec::new(), 0u32, Vec::new());
    let t = Instant::now();
    loop {
        let antes = Instant::now();
        let v = n.al_dia(Some(&id));
        tiempos.push(antes.elapsed());
        let i = v.espacios.iter().find(|x| x.id == id).unwrap();
        assert!(i.error.is_none(), "{:?}", i.error);
        match &v.marco.tarea {
            Some(x) => {
                assert!(v.marco.en_curso >= 1);
                assert_eq!(x.espacio, id);
                assert!(x.texto.contains("«Grande»"), "{}", x.texto);
                if x.texto.starts_with("Leyendo «Grande»: ") {
                    leyendo += 1;
                }
                if x.texto.starts_with("Preparando") {
                    let pr = i.preparar.as_ref().unwrap();
                    // Hasta que cuenta lo que hay, no hay avance que decir.
                    let debe = (pr.hechos_bytes * 100).checked_div(pr.total_bytes);
                    assert_eq!(x.porcentaje, debe, "el de su ficha");
                    match debe {
                        None => assert_eq!(x.texto, "Preparando «Grande»"),
                        Some(p) => {
                            assert_eq!(x.texto, format!("Preparando «Grande»: {p} %"));
                            vistos.push(p);
                        }
                    }
                }
            }
            None => assert_eq!(v.marco.en_curso, 0),
        }
        if i.estado == "listo" && i.por_preparar == 0 && v.marco.en_curso == 0 {
            break;
        }
        assert!(t.elapsed() < Duration::from_secs(3600), "no termina");
        std::thread::sleep(Duration::from_millis(200));
    }
    esperar_quieta(&n, &id);
    let distintos: BTreeSet<u64> = vistos.iter().copied().collect();
    assert!(
        vistos.windows(2).all(|w| w[0] <= w[1]),
        "el avance no va hacia atrás: {vistos:?}"
    );
    if cuantos >= 50_000 {
        assert!(leyendo > 0, "se ve cuándo la lee");
        assert!(distintos.len() >= 5, "se ve avanzar: {distintos:?}");
    }
    r.ok(&format!(
        "lista en {}; {leyendo} veces «Leyendo…» y {} porcentajes distintos, siempre hacia delante",
        segundos(t.elapsed()),
        distintos.len()
    ));
    r.dato("preguntar por el marco, p95", ms(p95(&mut tiempos)));
    let v = n.al_dia(Some(&id));
    assert!(v.marco.tarea.is_none() && v.marco.en_curso == 0 && v.marco.aprobaciones == 0);
    if let Some((libre, total)) = atmosphere_platform::volumen::espacio_libre(&raiz) {
        // Se mira cada poco: se espera al primero.
        let (d, _) = esperar(Duration::from_secs(60), "el espacio libre", || {
            n.al_dia(Some(&id)).marco.disco
        });
        assert!(
            d.libre.abs_diff(libre) < 2 << 30,
            "{} y el sistema dice {libre}",
            d.libre
        );
        assert_eq!(
            d.poco,
            d.libre < atmosphere_core::comprobar::reserva(total),
            "poco, por debajo de la reserva"
        );
        assert_eq!(d.nombre, info(&n, &id).ruta[..2].to_uppercase());
        r.ok(&format!(
            "sin tareas al terminar; {} {:.1} GB libres, como dice el sistema",
            d.nombre,
            d.libre as f64 / 1e9
        ));
    } else {
        if cfg!(windows) {
            panic!("Windows sabe lo que queda libre");
        }
        assert_eq!(n.al_dia(Some(&id)).marco.disco, None);
        r.ok("sin tareas al terminar");
        println!("     ▲▲▲ SALTADO ▲▲▲ el espacio libre: de momento solo se mira en Windows");
    }

    assert_eq!(n.novedades(), [], "nada que contar");

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.45: encuentra exactamente lo que hay en el disco");
    let mut hay = disco(&raiz);
    hay.retain(|x, _| !x.ends_with(".log"));
    assert!(hay.len() > cuantos);
    let buscas = [
        "informe",
        "INFORME",
        "arbol",
        "Árbol",
        "reunion otoño",
        "otoño reunión",
        "ano",
        "año",
        "nino pena",
        "pinguino",
        "00123",
        ".csv 0099",
        "caja 01",
        "%",
        "_real_",
        "no existe nada así",
        "a",
    ];
    let zona = id_de(&interna, "Archivo/Zona 00").unwrap();
    let mut dichos = Vec::new();
    for que in buscas {
        for (carpeta, dentro) in [("", ""), (zona.as_str(), "Archivo/Zona 00")] {
            let debe = en_el_disco(&hay, dentro, que);
            let sale = encontrado(&n, &id, carpeta, que);
            assert!(
                debe == sale,
                "«{que}» en «{dentro}»: faltan {:?}, sobran {:?}",
                debe.difference(&sale).take(5).collect::<Vec<_>>(),
                sale.difference(&debe).take(5).collect::<Vec<_>>()
            );
            if dentro.is_empty() {
                dichos.push(format!("«{que}» {}", sale.len()));
            }
        }
    }
    r.ok(&dichos.join(" · "));
    let ano = en_el_disco(&hay, "", "ano").len();
    let ene = en_el_disco(&hay, "", "año").len();
    assert!(ano > ene && ene > 0, "«ano» encuentra «año», y no al revés");
    assert!(encontrado(&n, &id, "", "oculto").is_empty());
    r.ok("en la carpeta abierta solo lo de dentro; lo excluido por una regla no sale");
    let nombres = |que: &str| -> Vec<String> {
        let r = n.buscar(&id, "", que, 0, 3).unwrap();
        r.filas.into_iter().map(|f| f.fila.nombre).collect()
    };
    assert_eq!(nombres("plan")[0], "Plan.md", "el nombre entero, delante");
    assert_eq!(nombres("ano")[0], "ano.txt");
    r.ok("lo que se llama justo así sale lo primero");

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.45: los resultados, en menos de 300 ms desde la última letra");
    let mut todos = Vec::new();
    let mut peor = ("", Duration::ZERO);
    for que in buscas {
        for _ in 0..12 {
            let t = Instant::now();
            let v = n.buscar(&id, "", que, 0, PAGINA).unwrap();
            // Lo que viaja a la ventana.
            let bytes = serde_json::to_vec(&v).unwrap().len();
            let t = t.elapsed();
            assert!(bytes > 0);
            if t > peor.1 {
                peor = (que, t);
            }
            todos.push(t);
        }
    }
    let mitad = {
        todos.sort_unstable();
        todos[todos.len() / 2]
    };
    let p = p95(&mut todos);
    r.dato(
        "la búsqueda",
        format!("{} de media, {} p95", ms(mitad), ms(p)),
    );
    r.dato("la peor", format!("{} («{}»)", ms(peor.1), peor.0));
    r.dato("con la espera de la ventana, p95", ms(p + ESPERA_VENTANA));
    assert!(
        p + ESPERA_VENTANA < DESDE_LA_ULTIMA_LETRA,
        "{} desde la última letra (p95)",
        ms(p + ESPERA_VENTANA)
    );
    r.ok(&format!("{} elementos", hay.len()));

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.45: sigue lo que cambia, y lo de la papelera no aparece");
    let antes = encontrado(&n, &id, "", "caja 001");
    assert_eq!(antes.len(), 1, "{antes:?}");
    let caja = id_de(&interna, "Archivo/Zona 00/Caja 001").unwrap();
    let dentro = en_el_disco(&hay, "Archivo/Zona 00/Caja 001", "0");
    assert!(!dentro.is_empty());
    n.enviar_a_papelera(&id, std::slice::from_ref(&caja))
        .unwrap();
    assert!(encontrado(&n, &id, "", "caja 001").is_empty());
    let mut quedan = en_el_disco(&hay, "Archivo/Zona 00", "0");
    quedan.retain(|x| !x.starts_with("Archivo/Zona 00/Caja 001"));
    assert_eq!(encontrado(&n, &id, &zona, "0"), quedan);
    assert_eq!(
        n.buscar(&id, &caja, "informe", 0, PAGINA).unwrap_err(),
        "Esa carpeta ya no existe."
    );
    r.ok(&format!(
        "una carpeta a la papelera: ni ella ni lo que tenía dentro ({})",
        dentro.len()
    ));
    n.restaurar_de_papelera(&id, &caja).unwrap();
    assert_eq!(encontrado(&n, &id, "", "caja 001"), antes);
    assert_eq!(
        encontrado(&n, &id, &zona, "0"),
        en_el_disco(&hay, "Archivo/Zona 00", "0")
    );
    // Eran 200 archivos: el freno lo cuenta también si se borran desde la app (HU-1.39).
    let (v, _) = esperar(Duration::from_secs(60), "el freno", || {
        let v = n.novedades();
        (!v.is_empty()).then_some(v)
    });
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!(v[0].titulo, "Freno de seguridad en «Grande»");
    let p = n.aprobaciones().pendientes;
    assert_eq!(p.len(), 1);
    n.aceptar_freno(&id, p[0].evento).unwrap();
    // Fuera de la app: renombrar una carpeta y borrar un archivo.
    std::fs::rename(raiz.join("Mis cosas"), raiz.join("Baúl")).unwrap();
    std::fs::remove_file(raiz.join("ano.txt")).unwrap();
    escribir(&raiz.join("Baúl/Zanahoria única.txt"), b"nueva\n");
    let (_, t) = esperar(Duration::from_secs(60), "lo cambiado en el disco", || {
        (encontrado(&n, &id, "", "unica zanahoria").len() == 1).then_some(())
    });
    esperar_quieta(&n, &id);
    assert_eq!(
        encontrado(&n, &id, "", "plan"),
        en_el_disco(&disco(&raiz), "", "plan")
    );
    assert!(!encontrado(&n, &id, "", "ano").contains("ano.txt"));
    r.ok(&format!(
        "restaurada, vuelve; lo que cambia en el disco se encuentra a los {}",
        segundos(t)
    ));

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.46: una versión nueva se dice solo de lo que se abrió desde Atmosphere");
    let casa_ = b.dir.ruta().join("Casa");
    for i in 0..160 {
        let x = format!("notas/n{i:03}.txt");
        escribir(&casa_.join(&x), &texto_integro(&x, 8, 5000 + i));
    }
    for i in 0..4u8 {
        escribir(
            &casa_.join(format!("fotos/viaje <{i}>.jpg").replace(['<', '>'], "&")),
            &jpeg(60_000, i),
        );
    }
    let programa: &[u8] = b"@exit /b 0\r\n";
    escribir(&casa_.join("abierto.cmd"), programa);
    escribir(&casa_.join("cerrado.cmd"), programa);
    let (casa_id, casa_interna) = b.compartir(&n, &casa_, "Casa", &[]);
    assert_eq!(n.novedades(), [], "lo de antes no es nuevo");
    // En Windows se abre de verdad; en el Mac saldría una ventana: ahí, a mano.
    let abrir_de_verdad = cfg!(windows) || std::env::var_os("ATM_ABRIR").is_some();
    if abrir_de_verdad {
        let abierto = id_de(&casa_interna, "abierto.cmd").unwrap();
        n.abrir_archivo(&casa_id, &abierto, ComoAbrir::Abrir, false, false)
            .unwrap();
        std::thread::sleep(Duration::from_secs(1));
        assert_eq!(n.al_dia(None).versiones, [], "abrir no es guardar");
        escribir(&casa_.join("cerrado.cmd"), b"@rem otro\r\n@exit /b 0\r\n");
        escribir(&casa_.join("abierto.cmd"), b"@rem dos\r\n@exit /b 0\r\n");
        let (v, t) = esperar(Duration::from_secs(60), "la versión 2", || {
            let v = n.al_dia(Some(&casa_id)).versiones;
            (!v.is_empty()).then_some(v)
        });
        let dice = |v: &[atmosphere_app::nucleo::VersionGuardada]| {
            v.iter()
                .map(|x| (x.id.clone(), x.nombre.clone(), x.version, x.conservada))
                .collect::<Vec<_>>()
        };
        assert_eq!(dice(&v), [(abierto.clone(), "abierto.cmd".into(), 2, true)]);
        esperar_quieta(&n, &casa_id);
        assert_eq!(n.al_dia(None).versiones, [], "una vez, y del otro nada");
        // Como guardan Word y muchos editores: archivo nuevo y cambio de nombre.
        escribir(
            &casa_.join("~guardando.tmp"),
            b"@rem tres\r\n@exit /b 0\r\n",
        );
        std::fs::rename(casa_.join("~guardando.tmp"), casa_.join("abierto.cmd")).unwrap();
        let (v, _) = esperar(Duration::from_secs(60), "la versión 3", || {
            let v = n.al_dia(None).versiones;
            (!v.is_empty()).then_some(v)
        });
        assert_eq!(dice(&v), [(abierto, "abierto.cmd".into(), 3, true)]);
        esperar_quieta(&n, &casa_id);
        r.ok(&format!(
            "abierto y guardado dos veces: versiones 2 (a los {}) y 3; del que no se abrió, nada",
            segundos(t)
        ));
    } else {
        println!("     ▲▲▲ SALTADO ▲▲▲ abrir de verdad: solo en Windows (en el Mac, a mano)");
    }

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.46: el freno y lo irrecuperable se cuentan, y una sola vez");
    let mut contado = Vec::new();
    let nombre_foto = "viaje &2&.jpg";
    std::fs::remove_file(casa_.join("fotos").join(nombre_foto)).unwrap();
    let (v, t) = esperar(Duration::from_secs(60), "lo irrecuperable", || {
        let v = n.novedades();
        (!v.is_empty()).then_some(v)
    });
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!((v[0].tipo, &v[0].espacio), ("irrecuperable", &casa_id));
    assert_eq!(
        v[0].titulo,
        format!("«{nombre_foto}» se ha eliminado fuera de Atmosphere")
    );
    contado.extend(v);
    r.ok(&format!("«{}» (a los {})", contado[0].titulo, segundos(t)));
    for i in 0..150 {
        std::fs::remove_file(casa_.join(format!("notas/n{i:03}.txt"))).unwrap();
    }
    let (v, t) = esperar(Duration::from_secs(60), "el freno", || {
        let v = n.novedades();
        (!v.is_empty()).then_some(v)
    });
    assert_eq!(v.len(), 1, "{v:?}");
    assert_eq!((v[0].tipo, &v[0].espacio), ("freno", &casa_id));
    assert_eq!(v[0].titulo, "Freno de seguridad en «Casa»");
    contado.extend(v);
    esperar_quieta(&n, &casa_id);
    assert_eq!(n.novedades(), [], "una vez cada cosa");
    let m = n.al_dia(Some(&id)).marco;
    assert_eq!(m.aprobaciones, 1, "se ve también desde otra carpeta");
    assert_eq!(m.aprobaciones, n.aprobaciones().pendientes.len() as u64);
    r.ok(&format!(
        "«{}» (a los {}); en Aprobaciones, 1",
        contado[1].titulo,
        segundos(t)
    ));
    drop(n);
    n = b.arrancar();
    esperar_listo(&n, &id, Duration::from_secs(900));
    esperar_listo(&n, &casa_id, Duration::from_secs(300));
    assert_eq!(n.novedades(), [], "al volver a abrir no se repite");
    assert_eq!(n.al_dia(None).marco.aprobaciones, 1, "sigue pendiente");
    let evento = n.aprobaciones().pendientes[0].evento;
    n.aceptar_freno(&casa_id, evento).unwrap();
    esperar_quieta(&n, &casa_id);
    assert_eq!(n.al_dia(None).marco.aprobaciones, 0);
    assert_eq!(n.novedades(), []);
    r.ok("al abrir la app otra vez no se repiten; al decidir, el número se va");

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.46: las notificaciones llegan al centro de notificaciones de Windows");
    let quien = format!("app.atmosphere.prueba-{}", std::process::id());
    match Avisador::nuevo(&quien, "Atmosphere (prueba)") {
        Ok(mut avisador) => {
            let _quitar = SinRastro(quien.clone());
            for x in &contado {
                let etiqueta = format!("{}-{}", x.tipo, x.espacio);
                avisador
                    .mostrar(&etiqueta, &x.titulo, &x.texto, Box::new(|| ()))
                    .unwrap();
            }
            avisador
                .mostrar(
                    "raro",
                    "<b>uno</b> & \"dos\" ñ 日本",
                    "</text>",
                    Box::new(|| ()),
                )
                .unwrap();
            let debe: BTreeSet<(String, String)> = contado
                .iter()
                .map(|x| (x.titulo.clone(), x.texto.clone()))
                .chain([("<b>uno</b> & \"dos\" ñ 日本".into(), "</text>".into())])
                .collect();
            let t = Instant::now();
            let mut estan = BTreeSet::new();
            while t.elapsed() < Duration::from_secs(20) && estan != debe {
                estan = avisador.en_el_centro().unwrap().into_iter().collect();
                std::thread::sleep(Duration::from_millis(100));
            }
            if estan.is_empty() && !avisador.permitidas() {
                println!("     ▲▲▲ SALTADO ▲▲▲ las notificaciones están apagadas en Windows");
                println!("     (Configuración › Sistema › Notificaciones). Lo demás sí cuenta.");
            } else {
                assert_eq!(estan, debe, "las {} con su texto tal cual", debe.len());
                // La misma etiqueta sustituye: no se amontonan.
                avisador
                    .mostrar("raro", "otra", "en su sitio", Box::new(|| ()))
                    .unwrap();
                esperar(Duration::from_secs(20), "sustituye a la anterior", || {
                    let v = avisador.en_el_centro().unwrap();
                    (v.len() == debe.len() && v.iter().any(|x| x.0 == "otra")).then_some(())
                });
                r.ok(&format!(
                    "{} en el centro, con «<», «&» y «ñ» tal cual; otra del mismo asunto la sustituye",
                    debe.len()
                ));
                avisador.quitar_todas().unwrap();
                esperar(Duration::from_secs(20), "se quitan", || {
                    avisador.en_el_centro().unwrap().is_empty().then_some(())
                });
                r.ok("quitadas al terminar");
            }
        }
        Err(e) => {
            if cfg!(windows) {
                panic!("Windows tiene notificaciones: {e}");
            }
            assert_eq!(e.kind(), std::io::ErrorKind::Unsupported);
            println!("     ▲▲▲ SALTADO ▲▲▲ notificaciones del sistema: {e}");
        }
    }

    // 9 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Al final: la lista igual que el disco y el registro correcto");
    for (i, d) in [(&id, &raiz), (&casa_id, &casa_)] {
        esperar_quieta(&n, i);
        let (c, _) = comprobar(&n, i);
        assert!(c.correcta, "{c:?}");
        registro_correcto(&n, i);
        vivos_como_el_disco(&n, i, d);
    }
    r.ok("las dos carpetas");
    drop(n);
    r.fin();
}

/// Buscar algo que tienen todos los archivos los encuentra a todos.
fn vivos_como_el_disco(n: &Nucleo, id: &str, raiz: &Path) {
    let mut hay = disco(raiz);
    hay.retain(|x, _| !x.ends_with(".log"));
    assert_eq!(encontrado(n, id, "", "."), en_el_disco(&hay, "", "."));
}
