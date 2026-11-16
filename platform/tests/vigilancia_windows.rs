//! TT-0.04 en Windows: vigilante real con `ReadDirectoryChangesW`.
#![cfg(windows)]
// Los fallos de preparación de una prueba deben detenerla: aquí `unwrap` es lo correcto.
#![allow(clippy::unwrap_used)]

use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

use atmosphere_platform::vigilancia::generador::{Generador, Plan};
use atmosphere_platform::vigilancia::windows::Vigilante;
use atmosphere_platform::vigilancia::{aplicar_pendientes, comparar, escanear};

/// Carpeta de prueba que se borra sola al terminar, aunque el test falle.
fn carpeta(nombre: &str) -> atmosphere_core::pruebas::CarpetaDePrueba {
    atmosphere_core::pruebas::CarpetaDePrueba::nueva(&format!("vigw-{nombre}")).unwrap()
}

/// Lo que se midió en una ronda.
#[derive(Debug)]
struct Ronda {
    desbordes_vacios: u64,
    desbordes_enum: u64,
    avisos: u64,
    /// Diferencias si solo se usan los avisos.
    solo_avisos: usize,
    /// Diferencias tras aplicar la regla de 6.5 (reescanear si hubo desbordamiento).
    finales: usize,
}

/// Aplica la regla de 6.5: avisos al conjunto de pendientes y, si Windows dice que perdió
/// avisos, reescaneo. Con `lector_parado`, el vigilante no lee durante la avalancha
/// (simula un lector lento) y se reanuda al acabar.
fn ronda(
    nombre: &str,
    operaciones: u64,
    duracion: Duration,
    bufer: usize,
    lector_parado: bool,
) -> Ronda {
    let d = carpeta(nombre);
    let mut lista = escanear(&d).unwrap();
    let vig = Vigilante::iniciar(&d, bufer).unwrap();
    let plan = Plan {
        operaciones,
        duracion,
        carpetas: 20,
        semilla: 5,
        tam_max: 512,
    };
    if lector_parado {
        // Un primer cambio para que el hilo salga de la lectura en curso y vea la pausa.
        vig.pausar();
        std::fs::write(d.join("primero.txt"), b"1").unwrap();
        std::thread::sleep(Duration::from_millis(300));
    }
    Generador::new(&d, plan).ejecutar().unwrap();
    vig.reanudar();
    std::thread::sleep(Duration::from_secs(2));
    let c = vig.contadores();
    let desbordes_vacios = c.desbordes_vacios.load(Ordering::Relaxed);
    let desbordes_enum = c.desbordes_enum.load(Ordering::Relaxed);
    let avisos = c.avisos.load(Ordering::Relaxed);
    let r = vig.parar();
    assert!(r.error.is_none(), "{:?}", r.error);
    aplicar_pendientes(&mut lista, &d, &r.pendientes).unwrap();
    let disco = escanear(&d).unwrap();
    let solo_avisos = comparar(&lista, &disco).total();
    let final_ = if desbordes_vacios + desbordes_enum > 0 {
        escanear(&d).unwrap()
    } else {
        lista
    };
    let finales = comparar(&final_, &disco).total();
    let m = Ronda {
        desbordes_vacios,
        desbordes_enum,
        avisos,
        solo_avisos,
        finales,
    };
    println!("{nombre}: {m:?}");
    m
}

#[test]
fn sin_desbordamiento_los_avisos_bastan() {
    let m = ronda("tranquila", 2000, Duration::from_secs(2), 1 << 20, false);
    assert!(m.avisos > 0, "no llegó ningún aviso: {m:?}");
    if m.desbordes_vacios + m.desbordes_enum == 0 {
        assert_eq!(
            m.solo_avisos, 0,
            "se perdieron avisos sin que Windows lo dijera: {m:?}"
        );
    }
    assert_eq!(m.finales, 0, "{m:?}");
}

/// Cubre: ESC-10.
/// Con el lector parado durante 20 000 cambios y un búfer de 4 KB, Windows tiene que
/// desbordarse y decirlo; el reescaneo debe recuperarlo todo.
#[test]
fn con_el_lector_parado_windows_avisa_y_el_reescaneo_recupera_todo() {
    let m = ronda("avalancha", 20_000, Duration::ZERO, 4096, true);
    assert!(
        m.desbordes_vacios + m.desbordes_enum > 0,
        "Windows no avisó del desbordamiento: {m:?}"
    );
    assert!(
        m.solo_avisos > 0,
        "sin desbordamiento real no se prueba nada: {m:?}"
    );
    assert_eq!(m.finales, 0, "{m:?}");
}

/// Cubre: S-07, ESC-10.
/// Sin parar al lector, si hay desbordamiento o no depende del equipo (en el PC de
/// pruebas, con 4 KB y 20 000 cambios, no lo hubo). Aquí solo se exige que el resultado
/// final sea correcto, y se imprime lo medido.
#[test]
fn a_toda_velocidad_el_resultado_final_es_correcto() {
    let m = ronda("rapida", 20_000, Duration::ZERO, 4096, false);
    if m.desbordes_vacios + m.desbordes_enum == 0 {
        assert_eq!(
            m.solo_avisos, 0,
            "se perdieron avisos sin que Windows lo dijera: {m:?}"
        );
    }
    assert_eq!(m.finales, 0, "{m:?}");
}

/// Error corregido (set C, 2026-11-16): Windows solo guarda avisos a partir de la primera
/// lectura, y `iniciar` volvía antes de pedirla; un cambio hecho justo después podía
/// perderse sin aviso. Ahora `iniciar` vuelve con la primera lectura ya pedida.
/// Se repite 50 veces porque el fallo dependía del orden en que corrían los hilos.
#[test]
fn un_cambio_justo_despues_de_iniciar_nunca_se_pierde() {
    let d = carpeta("arranque");
    for i in 0..50 {
        let vig = Vigilante::iniciar(&d, 64 * 1024).unwrap();
        // La pausa inmediata reproducía el fallo: el hilo no llegaba a pedir la lectura.
        vig.pausar();
        let nombre = format!("nuevo-{i}.txt");
        std::fs::write(d.join(&nombre), b"x").unwrap();
        std::thread::sleep(Duration::from_millis(50));
        vig.reanudar();
        std::thread::sleep(Duration::from_millis(50));
        let r = vig.parar();
        assert!(r.error.is_none(), "{:?}", r.error);
        assert!(
            r.pendientes.contains(&PathBuf::from(&nombre)),
            "ronda {i}: el cambio hecho justo después de iniciar no llegó"
        );
    }
}
