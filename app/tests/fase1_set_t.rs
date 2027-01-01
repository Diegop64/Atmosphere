//! Batería de integración del set T de la fase 1 (`D-74`, `D-97`): aviso y cierre por
//! inactividad (HU-1.49). La ayuda (HU-1.52) se comprueba en `ayuda.rs`.
//!
//! Con **la app de verdad en su proceso** y el cierre puesto en Ajustes a 1 y 2 minutos:
//!
//! - mientras cambian archivos no avisa ni se cierra, aunque pase de sobra el tiempo;
//! - un cambio después del aviso lo retira y la cuenta empieza de nuevo;
//! - sin nada que hacer, se cierra sola cuando toca, ni antes ni mucho después, y en orden;
//! - con la ventana abierta no se cierra; al cerrar la ventana, empieza la cuenta;
//! - al volver, recoge lo que cambió mientras estaba cerrada y dice una vez cuándo se cerró.
//!
//! **Sin atajos en Windows:** la notificación es la de Windows. Como la app no se cierra si no
//! ha podido enseñarla, que se cierre dice que salió. Lo que no puede hacer una prueba es
//! pulsar sus botones: eso, a mano. En Linux no hay notificaciones: la app las escribe en un
//! archivo (solo en depuración) y ahí sí se pulsan los dos botones.
//!
//! ```text
//! .\pruebas -Suave -Completas 1t
//! .\pruebas -Suave -Completas 1t -Extensas     # además, con los 5 y 20 minutos (21 min más)
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::too_many_lines)]

mod comun;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use atmosphere_app::nucleo::Nucleo;
use atmosphere_core::espacio::Lector;
use atmosphere_platform::arranque::SIN_VENTANA;
use atmosphere_platform::notificaciones::{Avisador, NOMBRE, VARIABLE_AVISOS};
use comun::app::{compilar_la_app, esperar_ventana, lanzar_con, ventana, App};
use comun::{
    comprobar, disco, escribir, esperar, esperar_listo, esperar_quieta, id_de, lista_viva,
    registro_correcto, segundos, texto_integro, versiones, Bateria, Relato,
};

/// Lo que puede tardar de más: se mira cada 2 s, y la ventana de estabilidad y guardar lo
/// último que cambió también cuentan como actividad.
const DE_MAS: Duration = Duration::from_secs(25);

const MINUTO: Duration = Duration::from_secs(60);

/// Lo que la app escribe en Linux en vez de enseñar notificaciones.
struct Avisos(PathBuf);

impl Avisos {
    /// Solo fuera de Windows.
    fn hay() -> bool {
        cfg!(not(windows))
    }

    fn lineas(&self) -> Vec<String> {
        std::fs::read_to_string(&self.0)
            .unwrap_or_default()
            .lines()
            .map(String::from)
            .collect()
    }

    fn pulsar(&self, boton: &str) {
        // De una vez: la app lo lee en cuanto existe.
        let t = self.0.with_extension("tmp");
        std::fs::write(&t, boton).unwrap();
        std::fs::rename(t, self.0.with_extension("pulsa")).unwrap();
    }

    fn apagar(&self, si: bool) {
        let f = self.0.with_extension("apagadas");
        if si {
            std::fs::write(f, "").unwrap();
        } else {
            std::fs::remove_file(f).unwrap();
        }
    }

    /// Espera la línea que hace `k` (desde 1) y la da.
    fn esperar(&self, k: usize, limite: Duration) -> String {
        esperar(limite, &format!("el aviso {k}"), || {
            self.lineas().get(k - 1).cloned()
        })
        .0
    }
}

fn abrir(exe: &Path, b: &Bateria, avisos: &Avisos, args: &[&str]) -> App {
    lanzar_con(exe, b, args, &[(VARIABLE_AVISOS, &avisos.0)])
}

/// En Windows, si las notificaciones están apagadas la app no se cierra: no hay prueba.
fn se_puede_avisar() -> bool {
    !cfg!(windows) || Avisador::nuevo(NOMBRE, "Atmosphere").is_ok_and(|a| a.permitidas())
}

fn ahora_ms() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}

/// Sigue abierta durante `cuanto`, haciendo `cada` de vez en cuando.
fn sigue(app: &mut App, cuanto: Duration, cada: Duration, mut que: impl FnMut()) {
    let t = Instant::now();
    while t.elapsed() < cuanto {
        que();
        assert!(app.viva(), "se ha cerrado a los {}", segundos(t.elapsed()));
        std::thread::sleep(cada.min(cuanto.saturating_sub(t.elapsed())));
    }
    assert!(app.viva());
}

/// Espera a que se cierre sola, en orden, a los `debe` de `desde`.
fn se_cierra(app: &mut App, desde: Instant, debe: Duration, interna: &Path) -> Duration {
    let (codigo, _) = app.termina(debe + DE_MAS + Duration::from_secs(30));
    let t = desde.elapsed();
    assert_eq!(codigo, 0);
    assert!(
        t >= debe && t < debe + DE_MAS,
        "se cierra a los {}, y tocaba a los {}",
        segundos(t),
        segundos(debe)
    );
    assert_eq!(
        Lector::abrir(interna).unwrap().sin_cubrir().unwrap(),
        None,
        "el último punto de control, firmado al cerrar"
    );
    t
}

/// Una carpeta compartida con unos textos y el asistente terminado.
fn preparar(r: &mut Relato, b: &Bateria, raiz: &Path) -> Option<(Nucleo, String, PathBuf)> {
    for x in ["Notas.md", "Lista.md", "Casa/luz.md", "Casa/agua.md"] {
        escribir(&raiz.join(x), &texto_integro(x, 40, 1));
    }
    let n = b.arrancar();
    if !b.identidad(&n, r, "Equipo de prueba · set T") {
        return None;
    }
    n.elegir_modo("p2p").unwrap();
    n.poner_paso("terminado").unwrap();
    n.segundo_plano_explicado().unwrap();
    let (id, interna) = b.compartir(&n, raiz, "Casa", &[]);
    Some((n, id, interna))
}

#[test]
#[ignore = "batería del set T de la fase 1 (D-74): .\\pruebas -Suave -Completas 1t"]
fn fase1_set_t_inactividad() {
    let mut r = Relato::empezar(
        "Set T",
        "Set T de la fase 1 · aviso y cierre por inactividad (HU-1.49)",
    );
    let b = Bateria::nueva("t");
    let raiz = b.dir.ruta().join("Casa");
    let avisos = Avisos(b.dir.ruta().join("avisos.txt"));
    r.dato("carpeta de prueba", b.dir.ruta().display());

    // 1 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("De fábrica no se cierra nunca; los minutos se cambian y se recuerdan");
    let Some((n, id, interna)) = preparar(&mut r, &b, &raiz) else {
        return;
    };
    let v = n.inactividad().unwrap();
    assert_eq!((v.activo, v.avisar, v.cerrar), (false, 5, 20));
    for (avisar, cerrar, dice) in [
        (0, 20, "al menos 1 minuto"),
        (20, 20, "después del aviso"),
        (30, 20, "después del aviso"),
        (5, 1441, "un día"),
    ] {
        let e = n.poner_inactividad(true, avisar, cerrar).unwrap_err();
        assert!(e.contains(dice), "{avisar} y {cerrar}: {e}");
    }
    assert_eq!(n.inactividad().unwrap(), v, "lo que no vale no cambia nada");
    n.poner_inactividad(true, 1, 2).unwrap();
    assert_eq!(n.tomar_cierre_por_inactividad().unwrap(), None);
    drop(n);
    let n = b.arrancar();
    let v = n.inactividad().unwrap();
    assert_eq!((v.activo, v.avisar, v.cerrar), (true, 1, 2));
    drop(n);
    r.ok("no cerrar nunca; con 5 y 20 ya puestos; 1 y 2 minutos, guardados");
    if !se_puede_avisar() {
        println!("     ▲▲▲ SALTADO ▲▲▲ las notificaciones están apagadas en Windows, y sin poder");
        println!("     avisar la app no se cierra (Configuración › Sistema › Notificaciones).");
        return;
    }
    let exe = compilar_la_app();
    r.dato("la app", exe.display());
    println!("     OJO: van a salir avisos y una ventana de Atmosphere; no los toques");

    // 2 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Mientras cambian archivos no avisa ni se cierra (2 min y 15 s, el cierre a los 2)");
    let mut app = abrir(&exe, &b, &avisos, &[SIN_VENTANA]);
    let mut k = 10;
    sigue(
        &mut app,
        2 * MINUTO + Duration::from_secs(15),
        Duration::from_secs(15),
        || {
            // De dos en dos: `texto_integro` da lo mismo para una semilla par y la siguiente.
            k += 2;
            escribir(&raiz.join("Notas.md"), &texto_integro("Notas.md", 40, k));
        },
    );
    if Avisos::hay() {
        assert!(avisos.lineas().is_empty(), "{:?}", avisos.lineas());
    }
    let hechas = versiones(&interna, &id_de(&interna, "Notas.md").unwrap()).len();
    assert!(hechas >= 9, "guarda lo que cambia: {hechas} versiones");
    r.ok(&format!("sigue abierta, y ha guardado {hechas} versiones"));

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Un cambio después del aviso lo retira, y la cuenta empieza de nuevo");
    if Avisos::hay() {
        let a = avisos.esperar(1, MINUTO + DE_MAS);
        assert_eq!(
            a,
            "sale\tinactiva\tAtmosphere lleva 1 minuto sin actividad.\tSe cerrará en 1 minuto. \
             Cerrada no guarda cada versión: al abrirla recoge cómo haya quedado todo.\t\
             Seguir abierta|Cerrar ahora"
        );
        r.dato("aviso", a.replace('\t', " · "));
    }
    // En Windows, a ciegas: con 1 minuto más lo que tarde, ya ha salido. El cierre tocaría a
    // los 2 minutos del último cambio, que fue unos 15 s antes de empezar aquí.
    sigue(
        &mut app,
        if Avisos::hay() {
            Duration::from_secs(10)
        } else {
            MINUTO + Duration::from_secs(15)
        },
        Duration::from_secs(1),
        || (),
    );
    escribir(&raiz.join("Lista.md"), &texto_integro("Lista.md", 40, 50));
    let desde = Instant::now();
    if Avisos::hay() {
        assert_eq!(avisos.esperar(2, DE_MAS), "se quita\tinactiva");
    }
    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Sin nada que hacer, se cierra sola a los 2 minutos del último cambio");
    let t = se_cierra(&mut app, desde, 2 * MINUTO, &interna);
    let cerrada = ahora_ms();
    if Avisos::hay() {
        let v = avisos.lineas();
        assert_eq!(v.len(), 4, "avisa y, al cerrarse, lo quita: {v:?}");
        assert!(v[2].starts_with("sale\tinactiva\t") && v[3].starts_with("se quita\t"));
    }
    r.ok(&format!("a los {}, con todo firmado", segundos(t)));

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Al volver: recoge lo que cambió cerrada y dice una vez cuándo se cerró");
    let id_luz = id_de(&interna, "Casa/luz.md").unwrap();
    let antes = versiones(&interna, &id_luz).len();
    for k in 60..63 {
        escribir(
            &raiz.join("Casa/luz.md"),
            &texto_integro("Casa/luz.md", 40, k),
        );
    }
    escribir(&raiz.join("Nuevo.md"), &texto_integro("Nuevo.md", 20, 1));
    std::fs::remove_file(raiz.join("Casa/agua.md")).unwrap();
    let n = b.arrancar();
    esperar_listo(&n, &id, Duration::from_secs(120));
    esperar_quieta(&n, &id);
    let v = versiones(&interna, &id_luz);
    assert_eq!(v.len(), antes + 1, "de tres guardados, el último");
    assert_eq!(
        v.last().unwrap().huella,
        Some(*blake3::hash(&texto_integro("Casa/luz.md", 40, 62)).as_bytes())
    );
    assert!(id_de(&interna, "Nuevo.md").is_some());
    let vivas = lista_viva(&interna);
    assert!(
        !vivas.contains_key("Casa/agua.md"),
        "lo eliminado, tampoco está"
    );
    let ms = n.tomar_cierre_por_inactividad().unwrap().expect("se dice");
    assert!((cerrada - ms).abs() < 20_000, "{ms} y {cerrada}");
    assert_eq!(n.tomar_cierre_por_inactividad().unwrap(), None, "una vez");
    drop(n);
    r.ok("el último de los tres guardados, el nuevo y el eliminado; y la hora del cierre");

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Con la ventana abierta no cuenta; al cerrarla, sí");
    let base = avisos.lineas().len();
    let mut app = abrir(&exe, &b, &avisos, &[]);
    let pid = app.0.id();
    if ventana("hay", pid).is_none() {
        println!("     ▲▲▲ SALTADO ▲▲▲ aquí no hay con qué mirar la ventana");
        drop(app);
    } else {
        esperar_ventana(&mut app, true);
        sigue(
            &mut app,
            2 * MINUTO + Duration::from_secs(15),
            Duration::from_secs(1),
            || (),
        );
        assert_eq!(avisos.lineas().len(), base, "no avisa");
        r.ok("con ella, sigue a los 2 min y 15 s");
        assert_eq!(ventana("cerrar", pid), Some(true));
        let desde = Instant::now();
        esperar_ventana(&mut app, false);
        let t = se_cierra(&mut app, desde, 2 * MINUTO, &interna);
        r.ok(&format!("cerrada la ventana, a los {}", segundos(t)));
    }

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Los botones del aviso, y las notificaciones apagadas");
    if Avisos::hay() {
        let base = avisos.lineas().len();
        let mut app = abrir(&exe, &b, &avisos, &[SIN_VENTANA]);
        avisos.esperar(base + 1, MINUTO + DE_MAS + DE_MAS);
        avisos.pulsar("seguir");
        let t = Instant::now();
        avisos.esperar(base + 2, MINUTO + DE_MAS);
        assert!(t.elapsed() >= MINUTO, "«Seguir abierta» empieza la cuenta");
        r.ok("«Seguir abierta»: vuelve a avisar 1 minuto después");
        let t = Instant::now();
        avisos.pulsar("cerrar");
        assert_eq!(app.termina(Duration::from_secs(20)).0, 0);
        r.ok(&format!("«Cerrar ahora»: a los {}", segundos(t.elapsed())));
        let n = b.arrancar();
        assert!(
            n.tomar_cierre_por_inactividad().unwrap().is_some() == ventana("hay", pid).is_some(),
            "solo cuenta el cierre del paso 6: «Cerrar ahora» lo ha pedido el usuario"
        );
        drop(n);
        avisos.apagar(true);
        let base = avisos.lineas().len();
        let mut app = abrir(&exe, &b, &avisos, &[SIN_VENTANA]);
        sigue(
            &mut app,
            2 * MINUTO + Duration::from_secs(20),
            Duration::from_secs(1),
            || (),
        );
        assert_eq!(avisos.lineas().len(), base);
        r.ok("apagadas: ni avisa ni se cierra");
        avisos.apagar(false);
        avisos.esperar(base + 1, Duration::from_secs(10));
        let desde = Instant::now();
        let t = se_cierra(&mut app, desde, MINUTO - Duration::from_secs(3), &interna);
        r.ok(&format!(
            "encendidas: avisa al momento y deja el minuto entero ({})",
            segundos(t)
        ));
    } else {
        println!("     ▲▲▲ SALTADO ▲▲▲ pulsar los botones de una notificación de Windows: a mano");
    }

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Al final: la lista igual que el disco y el registro correcto");
    let n = b.arrancar();
    esperar_listo(&n, &id, Duration::from_secs(120));
    esperar_quieta(&n, &id);
    let (c, _) = comprobar(&n, &id);
    assert!(c.correcta, "{c:?}");
    registro_correcto(&n, &id);
    let en_disco: Vec<String> = disco(&raiz).into_keys().collect();
    let en_lista: Vec<String> = lista_viva(&interna).into_keys().collect();
    assert_eq!(en_lista, en_disco);
    r.ok("sin diferencias");
    drop(n);
    r.fin();
}

/// Con los minutos de fábrica: avisa a los 5 y se cierra a los 20.
#[test]
#[ignore = "extensa, 21 minutos: .\\pruebas -Suave -Completas 1t -Extensas"]
fn fase1_set_t_extensa_cinco_y_veinte_minutos() {
    let mut r = Relato::empezar("Set T (extensa)", "HU-1.49 con 5 y 20 minutos de verdad");
    let b = Bateria::nueva("t-extensa");
    let raiz = b.dir.ruta().join("Casa");
    let avisos = Avisos(b.dir.ruta().join("avisos.txt"));
    r.paso("Avisa a los 5 minutos y se cierra a los 20");
    let Some((n, _, interna)) = preparar(&mut r, &b, &raiz) else {
        return;
    };
    n.poner_inactividad(true, 5, 20).unwrap();
    drop(n);
    if !se_puede_avisar() {
        println!("     ▲▲▲ SALTADO ▲▲▲ las notificaciones están apagadas en Windows");
        return;
    }
    let exe = compilar_la_app();
    println!("     OJO: a los 5 minutos sale un aviso de Atmosphere; no lo toques");
    let mut app = abrir(&exe, &b, &avisos, &[SIN_VENTANA]);
    let desde = Instant::now();
    if Avisos::hay() {
        let a = avisos.esperar(1, 5 * MINUTO + DE_MAS);
        assert!(desde.elapsed() >= 5 * MINUTO);
        assert!(
            a.contains("lleva 5 minutos sin actividad.\tSe cerrará en 15 minutos."),
            "{a}"
        );
        r.ok(&format!("avisa a los {}", segundos(desde.elapsed())));
    }
    let t = se_cierra(&mut app, desde, 20 * MINUTO, &interna);
    r.ok(&format!("se cierra a los {}", segundos(t)));
    r.fin();
}
