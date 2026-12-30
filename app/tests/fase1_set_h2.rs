//! Batería del set H2 de la fase 1 (`D-74`, `D-82`): la refactorización visual de la ventana
//! (HU-1.55). Comprueba la hoja de estilo, el HTML y el JavaScript de verdad (`app/ui/`), tal
//! como los carga la app:
//!
//! - cada color sale de una ficha de la guía (`docs/GUIA-ESTILO.md`), y el modo oscuro define
//!   exactamente las mismas fichas que el claro;
//! - cada pareja de texto y fondo de la guía cumple el contraste AA en los dos modos (4,5:1 el
//!   texto, 3:1 los bordes de los controles), calculado aquí con la fórmula de WCAG 2.2;
//! - toda ficha que se usa está definida; hay estilo de foco visible; los controles y las
//!   filas miden al menos 24 px; los tamaños de letra son los de la escala;
//! - ni el HTML ni el JavaScript ponen estilos en línea (la política de contenido de ARQ 9.8 no
//!   los deja, y sigue sin `unsafe-inline`);
//! - lo que todavía no funciona no se muestra (`D-82`): ni «(próximamente)» en los menús ni
//!   entradas apagadas en la barra lateral.
//!
//! El aspecto (lo que se ve) no lo puede juzgar un test: lo revisan las capturas de cada
//! pantalla en claro y en oscuro, en el entorno de Claude, y el usuario en la app. Esta batería
//! no necesita identidad, chip ni disco: no tiene nada que saltar.
//!
//! ```text
//! .\pruebas -Completas 1h2
//! cargo test --release -p atmosphere-app --test fase1_set_h2 -- --ignored --nocapture
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

// ── Relato en la consola ─────────────────────────────────────────────────────────────────

struct Relato {
    paso: u32,
    /// Cuándo empezó el paso en curso, para contar cuánto tarda cada uno.
    inicio_paso: std::time::Instant,
    comprobaciones: u32,
}

impl Relato {
    fn empezar(titulo: &str) -> Self {
        println!();
        println!(" {titulo}");
        println!(" {}", "─".repeat(titulo.chars().count()));
        Self {
            paso: 0,
            inicio_paso: std::time::Instant::now(),
            comprobaciones: 0,
        }
    }
    fn paso(&mut self, que: &str) {
        self.tiempo_del_paso();
        self.paso += 1;
        self.inicio_paso = std::time::Instant::now();
        println!();
        println!("[{:>2}] {que}", self.paso);
    }
    fn ok(&mut self, que: &str) {
        self.comprobaciones += 1;
        println!("     ✓ {que}");
    }
    fn dato(&self, clave: &str, valor: impl std::fmt::Display) {
        println!("     · {clave}: {valor}");
    }
    /// Cuánto tardó el paso en curso (no hace nada antes del primero).
    fn tiempo_del_paso(&self) {
        if self.paso > 0 {
            println!(
                "     ⏱ paso {}: {:.1} s",
                self.paso,
                self.inicio_paso.elapsed().as_secs_f64()
            );
        }
    }
    fn fin(&self) {
        self.tiempo_del_paso();
        println!();
        println!(
            " Set H2: {} pasos, {} comprobaciones, todo correcto.",
            self.paso, self.comprobaciones
        );
    }
}

// ── Lectura de la interfaz ───────────────────────────────────────────────────────────────

fn ui(nombre: &str) -> String {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("ui")
        .join(nombre);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))
}

/// El texto sin comentarios `/* … */`.
fn sin_comentarios(css: &str) -> String {
    let mut s = String::new();
    let mut resto = css;
    while let Some(i) = resto.find("/*") {
        s.push_str(&resto[..i]);
        match resto[i..].find("*/") {
            Some(j) => resto = &resto[i + j + 2..],
            None => return s,
        }
    }
    s.push_str(resto);
    s
}

/// El bloque entre la llave que sigue a `desde` y la que la cierra.
fn bloque<'a>(css: &'a str, desde: &str) -> (usize, usize, &'a str) {
    let i = css
        .find(desde)
        .unwrap_or_else(|| panic!("no está «{desde}»"));
    let abre = i + css[i..].find('{').unwrap();
    let mut nivel = 0;
    for (k, c) in css[abre..].char_indices() {
        match c {
            '{' => nivel += 1,
            '}' => {
                nivel -= 1;
                if nivel == 0 {
                    return (i, abre + k + 1, &css[abre + 1..abre + k]);
                }
            }
            _ => {}
        }
    }
    panic!("bloque «{desde}» sin cerrar");
}

/// Las fichas `--nombre: valor;` de un bloque.
fn fichas(b: &str) -> BTreeMap<String, String> {
    b.split(';')
        .filter_map(|d| {
            let d = d.trim();
            let d = d.strip_prefix("--")?;
            let (k, v) = d.split_once(':')?;
            Some((k.trim().to_string(), v.trim().to_string()))
        })
        .collect()
}

fn es_color(v: &str) -> bool {
    v.starts_with('#') || v.starts_with("rgb") || v.starts_with("hsl")
}

/// Los colores escritos a mano en un texto (`#abc`, `#aabbcc`, `rgb(`, `rgba(`, `hsl(`), con
/// su posición. Un selector de id (`#crear-contenido`) no es un color.
fn colores_literales(css: &str) -> Vec<(usize, String)> {
    let b = css.as_bytes();
    let mut v = Vec::new();
    for (i, c) in css.char_indices() {
        if c == '#' {
            let n = b[i + 1..]
                .iter()
                .take_while(|x| x.is_ascii_hexdigit())
                .count();
            let sigue = b.get(i + 1 + n).copied().unwrap_or(b' ');
            if matches!(n, 3 | 4 | 6 | 8) && !(sigue.is_ascii_alphanumeric() || sigue == b'-') {
                v.push((i, css[i..i + 1 + n].to_string()));
            }
        }
        for f in ["rgb(", "rgba(", "hsl(", "hsla("] {
            if css[i..].starts_with(f) && (i == 0 || !b[i - 1].is_ascii_alphanumeric()) {
                v.push((i, f.to_string()));
            }
        }
    }
    v
}

fn linea_de(texto: &str, pos: usize) -> usize {
    texto[..pos].matches('\n').count() + 1
}

// ── Contraste (WCAG 2.2) ─────────────────────────────────────────────────────────────────

fn luminancia(hex: &str) -> f64 {
    let h = hex.trim_start_matches('#');
    assert_eq!(h.len(), 6, "color {hex}: se esperan 6 cifras");
    let canal = |i: usize| {
        let c = f64::from(u8::from_str_radix(&h[i..i + 2], 16).unwrap()) / 255.0;
        if c <= 0.039_28 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * canal(0) + 0.7152 * canal(2) + 0.0722 * canal(4)
}

fn contraste(a: &str, b: &str) -> f64 {
    let (la, lb) = (luminancia(a), luminancia(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Las parejas de la guía de estilo (`docs/GUIA-ESTILO.md`, «Parejas»): ficha de texto (o de
/// borde), fondos sobre los que se usa y el mínimo.
const PAREJAS: &[(&str, &[&str], f64)] = &[
    (
        "texto",
        &[
            "fondo",
            "superficie",
            "superficie-2",
            "sobre",
            "acento-suave",
            "aviso-fondo",
            "peligro-fondo",
            "bien-fondo",
        ],
        4.5,
    ),
    (
        "tenue",
        &[
            "fondo",
            "superficie",
            "superficie-2",
            "sobre",
            "acento-suave",
        ],
        4.5,
    ),
    (
        "acento",
        &["fondo", "superficie", "superficie-2", "acento-suave"],
        4.5,
    ),
    ("sobre-acento", &["acento"], 4.5),
    ("bien", &["superficie", "superficie-2", "bien-fondo"], 4.5),
    ("aviso", &["superficie", "aviso-fondo"], 4.5),
    ("peligro", &["superficie", "peligro-fondo"], 4.5),
    (
        "borde-control",
        &["fondo", "superficie", "superficie-2"],
        3.0,
    ),
];

// ── La batería ───────────────────────────────────────────────────────────────────────────

#[test]
#[ignore = "batería del set H2 de la fase 1 (D-74): .\\pruebas -Completas 1h2"]
#[allow(clippy::too_many_lines)]
fn fase1_set_h2_estilo_modo_oscuro_y_accesibilidad() {
    let mut r =
        Relato::empezar("Set H2 de la fase 1 · refactorización visual de la ventana (HU-1.55)");
    let css_original = ui("estilo.css");
    let css = sin_comentarios(&css_original);
    let html = ui("index.html");
    let js = ui("main.js");
    r.dato(
        "estilo.css",
        format!("{} líneas", css_original.lines().count()),
    );
    r.dato("main.js", format!("{} líneas", js.lines().count()));

    // 1 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Las fichas de color: claro en :root, oscuro con las mismas fichas");
    let (ini_claro, fin_claro, claro_b) = bloque(&css, ":root {");
    let (ini_oscuro, fin_oscuro, media) = bloque(&css, "@media (prefers-color-scheme: dark)");
    let (_, _, oscuro_b) = bloque(media, ":root {");
    let claro = fichas(claro_b);
    let oscuro = fichas(oscuro_b);
    let colores_claro: BTreeSet<&String> = claro
        .iter()
        .filter(|(_, v)| es_color(v))
        .map(|(k, _)| k)
        .collect();
    let colores_oscuro: BTreeSet<&String> = oscuro.keys().collect();
    assert!(
        colores_claro.len() >= 20,
        "pocas fichas de color: {colores_claro:?}"
    );
    assert_eq!(
        colores_claro, colores_oscuro,
        "el modo oscuro debe definir exactamente las fichas de color del claro"
    );
    assert!(
        oscuro.values().all(|v| es_color(v)),
        "el oscuro solo cambia colores"
    );
    assert!(claro_b.contains("color-scheme: light dark"));
    r.ok(&format!(
        "{} fichas de color en claro y las mismas {} en oscuro; color-scheme: light dark",
        colores_claro.len(),
        colores_oscuro.len()
    ));

    // 2 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Ningún color escrito a mano fuera de las fichas");
    let fuera: Vec<String> = colores_literales(&css)
        .into_iter()
        .filter(|(i, _)| {
            !(ini_claro..fin_claro).contains(i) && !(ini_oscuro..fin_oscuro).contains(i)
        })
        .map(|(i, c)| format!("{c} (línea {} sin comentarios)", linea_de(&css, i)))
        .collect();
    assert!(fuera.is_empty(), "colores fuera de las fichas: {fuera:?}");
    let en_html_js: Vec<(usize, String)> = colores_literales(&html)
        .into_iter()
        .chain(colores_literales(&js))
        .collect();
    assert!(
        en_html_js.is_empty(),
        "colores en el HTML o el JavaScript: {en_html_js:?}"
    );
    r.ok("la hoja solo usa var(--…) para el color; el HTML y el JavaScript, ninguno");

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Contraste AA de cada pareja de la guía, en claro y en oscuro");
    for (modo, t) in [("claro", &claro), ("oscuro", &oscuro)] {
        let mut peor = (f64::MAX, String::new());
        let mut n = 0;
        for (texto, fondos, minimo) in PAREJAS {
            for fondo in *fondos {
                let c = contraste(&t[*texto], &t[*fondo]);
                assert!(
                    c >= *minimo,
                    "{modo}: --{texto} sobre --{fondo} = {c:.2}:1 (mínimo {minimo}:1)"
                );
                if c / minimo < peor.0 {
                    peor = (c / minimo, format!("--{texto} sobre --{fondo}: {c:.2}:1"));
                }
                n += 1;
            }
        }
        r.ok(&format!(
            "{modo}: {n} parejas por encima de su mínimo; la más justa, {}",
            peor.1
        ));
    }

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Toda ficha usada está definida, y la escala de letra y de tamaños");
    let mut usadas = BTreeSet::new();
    let mut resto = css.as_str();
    while let Some(i) = resto.find("var(--") {
        let nombre: String = resto[i + 6..]
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        usadas.insert(nombre);
        resto = &resto[i + 6..];
    }
    let sin_definir: Vec<&String> = usadas.iter().filter(|u| !claro.contains_key(*u)).collect();
    assert!(
        sin_definir.is_empty(),
        "fichas sin definir: {sin_definir:?}"
    );
    r.ok(&format!("{} fichas usadas, todas definidas", usadas.len()));
    let px = |k: &str| -> u32 {
        claro[k]
            .trim_end_matches("px")
            .parse()
            .unwrap_or_else(|_| panic!("--{k} = {}", claro[k]))
    };
    let escala: BTreeSet<u32> = [
        "t-titulo",
        "t-seccion",
        "t-texto",
        "t-etiqueta",
        "t-pequeno",
    ]
    .iter()
    .map(|k| px(k))
    .collect();
    let mut literales = BTreeSet::new();
    for d in css.split(';') {
        if let Some((_, v)) = d.split_once("font-size:") {
            let v = v.trim().trim_end_matches('}').trim();
            if let Some(n) = v.strip_suffix("px") {
                literales.insert(
                    n.trim()
                        .parse::<u32>()
                        .unwrap_or_else(|_| panic!("font-size {v}")),
                );
            } else {
                assert!(
                    v.starts_with("var(--t-") || v == "inherit",
                    "tamaño de letra fuera de la escala: {v}"
                );
            }
        }
    }
    let fuera_escala: Vec<&u32> = literales
        .iter()
        .filter(|n| !escala.contains(n) && **n != 15)
        .collect();
    assert!(
        fuera_escala.is_empty(),
        "tamaños fuera de la escala: {fuera_escala:?}"
    );
    r.ok(&format!(
        "letra: escala {escala:?} px; a mano solo {literales:?} px (iconos de 15 px)"
    ));
    assert!(
        px("control") >= 24 && px("fila") >= 24,
        "controles de al menos 24 px"
    );
    assert!(
        css.contains(".flecha { display: inline-flex") && css.contains("width: 24px; height: 24px"),
        "la flecha de desplegar mide 24 × 24"
    );
    r.ok(&format!(
        "controles de {} px y filas de {} px (mínimo 24)",
        px("control"),
        px("fila")
    ));

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Foco visible y movimiento reducido");
    let (_, _, foco) = bloque(&css, ":focus-visible {");
    assert!(foco.contains("outline: 2px solid var(--acento)"), "{foco}");
    assert!(!css.contains("outline: none;\n}") || css.contains(":focus-visible"));
    assert!(css.contains("@media (prefers-reduced-motion: reduce)"));
    r.ok("todo lo que recibe el foco lo marca con 2 px del acento; sin animaciones si Windows lo pide");

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Sin estilos en línea (ARQ 9.8)");
    assert!(!html.contains(" style="), "estilo en línea en index.html");
    for prohibido in [
        "style=",
        "setAttribute(\"style\"",
        "cssText",
        "style: {",
        "attrs: { style",
    ] {
        assert!(!js.contains(prohibido), "main.js contiene «{prohibido}»");
    }
    let usos: Vec<&str> = js
        .lines()
        .filter(|l| l.contains(".style."))
        .map(str::trim)
        .collect();
    assert!(
        usos.iter().all(|l| {
            l.starts_with("document.documentElement.style.setProperty(`--ancho-")
                || l.starts_with("document.documentElement.style.setProperty(\"--menu-")
        }),
        "solo las variables de ancho de las zonas y el sitio del menú contextual: {usos:?}"
    );
    let conf =
        std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json"))
            .unwrap();
    assert!(conf.contains("style-src 'self'") && !conf.contains("unsafe-inline"));
    r.ok(&format!(
        "ni el HTML ni el JavaScript ponen estilos; solo {} variable(s) de ancho por CSSOM; la CSP sigue sin unsafe-inline",
        usos.len()
    ));

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Lo que no funciona todavía no se muestra (D-82)");
    for t in ["(próximamente)", "Próximamente", "Pend —", "Aprob 0"] {
        assert!(!html.contains(t), "index.html muestra «{t}»");
    }
    assert!(
        !js.contains("(próximamente)`"),
        "main.js añade «(próximamente)»"
    );
    assert!(
        !html.contains("class=\"enlace-lateral\" disabled"),
        "entradas apagadas en la barra lateral"
    );
    assert!(js.contains("function entradasVisibles"));
    r.ok("ni «(próximamente)» ni entradas apagadas; los menús filtran con entradasVisibles");

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Colocación común (D-82): cabecera de vista, panel solo con selección, barra superior");
    for v in [
        "cabeceraVista(titulo, subtituloExplorador",
        "cabeceraVista(\"Tareas y transferencias\"",
        "cabeceraVista(\"Ajustes y estado\"",
        "cabeceraHistorial(`Historial de",
    ] {
        assert!(js.contains(v), "falta {v}");
    }
    assert!(js.contains("\"vista-sin-panel\""));
    assert!(css.contains(".cuerpo.vista-sin-panel"));
    assert!(html.contains("id=\"indicador-cuenta\"") && html.contains("class=\"lateral-pie\""));
    r.ok("explorador, historial, tareas y ajustes con la misma cabecera; panel oculto en Tareas y Ajustes; Tareas con su número");

    r.fin();
}
