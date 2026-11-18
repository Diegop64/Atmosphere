//! Batería completa del set D de la fase 0 (TT-0.05): el almacén de versiones.
//!
//! Son pruebas largas, marcadas `#[ignore]`; no corren con `cargo test`. Se lanzan así:
//!
//! ```text
//! cargo test --release -p atmosphere-core --test fase0_set_d -- --ignored --nocapture --test-threads=1
//! ```
//!
//! O con el script, que además deja un registro:
//! `.\scripts\pruebas.ps1 -Modo Completas -Fase 0 -Set d` (atajo: `.\pruebas -Modo Completas -Fase 0 -Set d`).
//!
//! Variables de entorno:
//!
//! - `ATM_SET_D_CARPETA`: carpeta de archivos reales para `tt005_medir_carpeta_real`. Sin
//!   ella se usa `atm-pruebas\permanentes\`; si tampoco existe, la prueba se salta (lo
//!   dice). La carpeta no se modifica.
//! - `ATM_CARPETA_PRUEBAS`: dónde se crean los almacenes (por defecto
//!   `atm-pruebas\temporales\`). Para
//!   medir en un disco mecánico, apuntarla a una carpeta de ese disco.
//! - `ATM_SET_D_BLOQUES`: número de bloques de la comparación (por defecto 100 000). La
//!   medida de TT-0.05 se hizo con 1 000 000; en Windows pasa de una hora (los archivos
//!   sueltos no terminan de recorrerse), así que no se repite por defecto.
//!
//! Las tablas de resultados se imprimen y se guardan en `target\tt005-<prueba>.md`.

#![allow(clippy::unwrap_used)]

#[path = "comun/medicion.rs"]
mod medicion;
#[path = "comun/muerte.rs"]
mod muerte;

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use atmosphere_core::almacen::{variantes, Almacen, Parametros, CABECERA_REGISTRO};
use atmosphere_core::pruebas::CarpetaDePrueba;

fn carpeta(nombre: &str) -> CarpetaDePrueba {
    CarpetaDePrueba::nueva(&format!("set-d-{nombre}")).unwrap()
}

/// Guarda el informe en `target\tt005-<nombre>.md` y lo imprime.
fn apuntar(nombre: &str, texto: &str) {
    println!("{texto}");
    let destino = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("target")
        .join(format!("tt005-{nombre}.md"));
    if std::fs::write(&destino, texto).is_ok() {
        println!("(guardado en {})", destino.display());
    }
}

/// Mide una carpeta con los tres tamaños medios y comprueba la ida y vuelta.
fn medir_tres_tamanos(origen: &Path, nombre: &str) {
    let d = carpeta(nombre);
    let mut texto = format!(
        "# TT-0.05 — {nombre}\n\nCarpeta: `{}`\n\n",
        origen.display()
    );
    for medio in [16, 64, 256] {
        let dir = d.join(format!("medio-{medio}k"));
        let inf = medicion::medir(
            origen,
            &dir,
            Parametros::con_medio(medio * 1024),
            50 * 1024 * 1024,
            |m| println!("  [{medio} KB] {m}"),
        )
        .unwrap();
        texto.push_str(&medicion::tabla(&inf));
        texto.push('\n');
        assert!(inf.fallos.is_empty(), "{medio} KB: {:?}", inf.fallos);
        assert_eq!(inf.comprobados, inf.contenidos, "ida y vuelta incompleta");
        std::fs::remove_dir_all(&dir).unwrap();
    }
    apuntar(nombre, &texto);
}

/// Verificaciones 1, 2, 3 y 6 con el corpus sintético (siempre disponible).
#[test]
#[ignore = "prueba larga del set D"]
fn tt005_medir_corpus_sintetico() {
    let d = carpeta("corpus");
    let origen = d.join("archivos");
    medicion::generar_corpus(&origen, 4).unwrap();
    medir_tres_tamanos(&origen, "corpus-sintetico");
}

/// Verificaciones 1, 2, 3 y 6 con archivos reales: `ATM_SET_D_CARPETA` o, si no está
/// definida, `atm-pruebas\permanentes`.
#[test]
#[ignore = "prueba larga del set D"]
fn tt005_medir_carpeta_real() {
    let origen = std::env::var_os("ATM_SET_D_CARPETA")
        .map(PathBuf::from)
        .unwrap_or_else(atmosphere_core::pruebas::permanentes);
    if !origen.is_dir() {
        println!(
            "SALTADA: no existe {}. Genera los archivos de muestra con \
             `python scripts\\datos\\generar_permanentes.py` o define ATM_SET_D_CARPETA \
             con una carpeta de archivos reales. No se modifica.",
            origen.display()
        );
        return;
    }
    assert!(origen.is_dir(), "{} no es una carpeta", origen.display());
    medir_tres_tamanos(&origen, "carpeta-real");
}

/// Paquetes frente a un archivo por bloque y frente a BLOB, con 100 000 bloques por defecto
/// (`ATM_SET_D_BLOQUES` para más; la medida de TT-0.05 se hizo con un millón).
#[test]
#[ignore = "prueba larga del set D"]
fn tt005_un_millon_de_bloques() {
    let d = carpeta("millon");
    let e = variantes::Encargo {
        bloques: std::env::var("ATM_SET_D_BLOQUES")
            .ok()
            .and_then(|x| x.parse().ok())
            .unwrap_or(100_000),
        ..variantes::Encargo::default()
    };
    let m = variantes::comparar(d.ruta(), &e, |m| {
        println!(
            "  {}: escritos en {:.1} s, {} archivos",
            m.variante,
            m.escribir.as_secs_f64(),
            m.archivos
        )
    })
    .unwrap();
    apuntar(
        "millon",
        &format!(
            "# TT-0.05 — {} bloques de {}-{} bytes\n\n{}",
            e.bloques,
            e.min,
            e.max,
            variantes::tabla(&m)
        ),
    );
    for x in &m {
        assert_eq!(x.bloques, e.bloques);
    }
}

/// Proceso hijo de la prueba de muerte: no hace nada salvo que lo lance esa prueba.
#[test]
fn hijo_set_d() {
    let (Ok(dir), Ok(semilla)) = (
        std::env::var(muerte::VAR_ALMACEN),
        std::env::var(muerte::VAR_SEMILLA),
    ) else {
        return;
    };
    muerte::hijo(&PathBuf::from(dir), semilla.parse().unwrap()).unwrap();
}

/// Verificación 5: 200 muertes a mitad de guardar. Tras cada una, el almacén se recorta al
/// último punto confirmado y todo lo confirmado se reconstruye bien.
#[test]
#[ignore = "prueba larga del set D"]
fn tt005_muerte_a_mitad_200_veces() {
    let d = carpeta("muerte");
    let dir = d.join("alm");
    let exe = std::env::current_exe().unwrap();
    let inf = muerte::bucle(&dir, 200, Duration::from_millis(600), |semilla| {
        Command::new(&exe)
            .args(["hijo_set_d", "--exact", "--test-threads=1"])
            .env(muerte::VAR_ALMACEN, &dir)
            .env(muerte::VAR_SEMILLA, semilla.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    })
    .unwrap();
    apuntar(
        "muerte",
        &format!(
            "# TT-0.05 — muerte a mitad de guardar\n\n\
             {} muertes en {:.1} s; {} veces el hijo había confirmado algo; {} aperturas \
             recortaron el paquete abierto ({} bytes en total); {} contenidos confirmados \
             comprobados; {} bloques verificados al final en {} paquetes; {} fallos.\n",
            inf.muertes,
            inf.duracion.as_secs_f64(),
            inf.con_avance,
            inf.recortes,
            inf.bytes_recortados,
            inf.comprobados,
            inf.bloques_verificados,
            inf.paquetes,
            inf.fallos.len()
        ),
    );
    assert!(inf.fallos.is_empty(), "{:?}", inf.fallos);
    assert_eq!(inf.muertes, 200);
    assert!(
        inf.con_avance > 20,
        "el hijo casi nunca llegó a confirmar: la prueba no prueba"
    );
    assert!(
        inf.recortes > 20,
        "casi nunca murió con datos sin confirmar: la prueba no prueba"
    );
}

/// Verificación 4 a lo grande: 20 bytes cambiados al azar en un almacén con el corpus. Se
/// detectan exactamente esos bloques y los contenidos que los usan; el resto se reconstruye.
#[test]
#[ignore = "prueba larga del set D"]
fn tt005_bytes_cambiados_en_los_paquetes() {
    let d = carpeta("danos");
    let origen = d.join("archivos");
    medicion::generar_corpus(&origen, 2).unwrap();
    let dir = d.join("alm");
    let mut alm = Almacen::crear(&dir, Parametros::PROPUESTOS).unwrap();
    let mut lote = alm.lote();
    for f in medicion::archivos(&origen).unwrap() {
        lote.guardar_archivo(&f).unwrap();
    }
    lote.confirmar().unwrap();
    let pos = alm.posiciones().unwrap();
    let mut az = variantes::Azar::new(4);
    let mut tocados = std::collections::HashSet::new();
    for _ in 0..20 {
        let (h, pack, off, stored) = pos[az.entre(0, pos.len() as u64 - 1) as usize];
        let p = off + az.entre(CABECERA_REGISTRO as u64, stored - 1);
        let ruta = alm.ruta_paquete(pack);
        let mut b = std::fs::read(&ruta).unwrap();
        b[p as usize] ^= 1 << az.entre(0, 7);
        std::fs::write(&ruta, b).unwrap();
        tocados.insert(h);
    }
    drop(alm);
    let (mut alm, _) = Almacen::abrir(&dir).unwrap();
    let v = alm.verificar().unwrap();
    let detectados: std::collections::HashSet<_> = v.bloques_danados.iter().map(|x| x.0).collect();
    assert_eq!(detectados, tocados);
    let mut sanos = 0;
    for h in alm.contenidos().unwrap() {
        let usa = alm
            .manifiesto(&h)
            .unwrap()
            .1
            .iter()
            .any(|b| tocados.contains(&b.0));
        assert_eq!(usa, v.contenidos_afectados.contains(&h));
        if !usa {
            assert_eq!(alm.huella_reconstruida(&h).unwrap(), h);
            sanos += 1;
        } else {
            assert!(alm.huella_reconstruida(&h).is_err());
        }
    }
    apuntar(
        "danos",
        &format!(
            "# TT-0.05 — bytes cambiados\n\n{} bloques dañados de {}; {} contenidos afectados, \
             {} sanos reconstruidos bien.\n",
            detectados.len(),
            v.bloques_comprobados,
            v.contenidos_afectados.len(),
            sanos
        ),
    );
}
