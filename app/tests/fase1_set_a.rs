//! Batería de integración del set A de la fase 1 (`D-74`): la ventana y el equipo
//! (HU-1.01, HU-1.02 y HU-1.03), recorridos juntos por la misma capa que usa la ventana
//! (`atmosphere_app::nucleo`).
//!
//! **Sin atajos:** chip de seguridad de verdad (TPM o almacén del sistema en Windows,
//! Secure Enclave en macOS), `device.sqlite` de verdad en disco, el disco del sistema de
//! verdad para el cifrado y el espacio libre, y la app cerrada y abierta de nuevo entre pasos.
//! Lo único aislado es lo necesario para no tocar los datos reales del equipo: una carpeta de
//! datos de prueba y, en Windows, una clave con otro nombre. Al terminar, la clave de prueba
//! se borra aunque el test falle.
//!
//! Cada paso escribe en la consola qué hace y qué comprueba.
//!
//! ```text
//! .\pruebas -Modo Completas -Fase 1 -Set a
//! cargo test --release -p atmosphere-app --test fase1_set_a -- --ignored --nocapture --test-threads=1
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::Path;

use atmosphere_app::nucleo::{InfoVolumen, Nucleo};
use atmosphere_core::db::DbKind;
use atmosphere_core::equipo::{Equipo, Ventana, MAX_NOMBRE};
use atmosphere_core::identidad::{self, FirmanteIdentidad};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_platform::claves::identidad::{abrir_con_nombre, abrir_o_crear_con_nombre};
use atmosphere_platform::volumen::{self, Cifrado};

// ── Relato en la consola ────────────────────────────────────────────────────────────────

/// Escribe en la consola el paso en curso y cada comprobación.
struct Relato {
    paso: u32,
    /// Cuándo empezó el paso en curso, para contar cuánto tarda cada uno.
    inicio_paso: std::time::Instant,
}

impl Relato {
    fn empezar(titulo: &str) -> Self {
        println!();
        println!("══════════════════════════════════════════════════════════════════════");
        println!(" {titulo}");
        println!("══════════════════════════════════════════════════════════════════════");
        Relato {
            paso: 0,
            inicio_paso: std::time::Instant::now(),
        }
    }

    fn paso(&mut self, que: &str) {
        self.tiempo_del_paso();
        self.paso += 1;
        self.inicio_paso = std::time::Instant::now();
        println!();
        println!("[{:>2}] {que}", self.paso);
    }

    fn ok(&self, que: &str) {
        println!("     ✓ {que}");
    }

    fn dato(&self, clave: &str, valor: impl std::fmt::Display) {
        println!("     · {clave}: {valor}");
    }

    fn nota(&self, que: &str) {
        println!("     ! {que}");
    }

    fn saltado(&self, por_que: &str) {
        println!();
        println!("     ▲▲▲ SALTADO ▲▲▲ {por_que}");
        println!("     Esta batería NO cuenta como pasada en este equipo.");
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
        println!(" Set A: {} pasos, todo correcto.", self.paso);
        println!("══════════════════════════════════════════════════════════════════════");
    }
}

// ── Limpieza de la clave de prueba ──────────────────────────────────────────────────────

/// Nombre de la clave de prueba (Windows). Único por ejecución.
fn nombre_clave() -> String {
    format!("Atmosphere-test-set-a-{}", std::process::id())
}

/// Borra la clave de identidad de prueba: la del TPM o el almacén en Windows; en macOS, su
/// archivo. Es lo que pasaría si se borrara el chip de seguridad.
fn borrar_clave(carpeta: &Path, nombre: &str) {
    #[cfg(windows)]
    {
        use atmosphere_platform::claves::windows::ClaveGuardada;
        use atmosphere_platform::claves::Almacen;
        let _ = carpeta;
        for a in [Almacen::Tpm, Almacen::Sistema] {
            if let Ok(c) = ClaveGuardada::abrir(a, nombre) {
                let _ = c.borrar();
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = nombre;
        let _ =
            std::fs::remove_file(carpeta.join(atmosphere_platform::claves::identidad::ARCHIVO_MAC));
    }
}

/// Borra la clave al terminar, también si el test falla a mitad.
struct Limpieza<'a> {
    carpeta: &'a Path,
    nombre: String,
}

impl Drop for Limpieza<'_> {
    fn drop(&mut self) {
        borrar_clave(self.carpeta, &self.nombre);
    }
}

// ── La batería ──────────────────────────────────────────────────────────────────────────

/// HU-1.01, HU-1.02 y HU-1.03 juntas: primer arranque, identidad en el chip, reinicios,
/// ajustes, tamaño de la ventana, aviso de cifrado y lo que pasa si falta la clave.
#[test]
#[ignore = "batería del set A de la fase 1 (D-74): .\\pruebas -Modo Completas -Fase 1 -Set a"]
fn fase1_set_a_recorrido_completo() {
    let mut r = Relato::empezar("Set A de la fase 1 · la ventana y el equipo (HU-1.01 a HU-1.03)");
    let dir = CarpetaDePrueba::nueva("fase1-set-a").unwrap();
    let datos = dir.ruta().to_path_buf();
    let clave = nombre_clave();
    let _limpieza = Limpieza {
        carpeta: &datos,
        nombre: clave.clone(),
    };
    r.dato("carpeta de datos de prueba", datos.display());
    r.dato("nombre de la clave de prueba (Windows)", &clave);

    // 1 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Primer arranque con la carpeta de datos vacía");
    let n = Nucleo::arrancar_en(&datos, &clave);
    let inicio = n.inicio();
    assert_eq!(inicio.error, None, "arrancar no debe dar error");
    r.ok("arranca sin errores");
    assert_eq!(inicio.paso, "bienvenida");
    r.ok("el asistente empieza en «bienvenida»");
    assert!(!inicio.nombre_propuesto.is_empty());
    assert!(inicio.nombre_propuesto.chars().count() <= MAX_NOMBRE);
    r.dato("nombre propuesto", &inicio.nombre_propuesto);
    assert!(datos.join("device.sqlite").exists());
    r.ok("device.sqlite creada en la carpeta de datos");
    assert_eq!(n.ajustes().identidad, None);
    assert!(abrir_con_nombre(&datos, &clave, None).unwrap().is_none());
    r.ok("todavía no hay identidad ni clave en el chip");
    assert!(n.avisos().iter().all(|a| a.id != "error"));
    r.ok("ningún aviso de error en la franja");

    // 2 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Intentar saltarse el asistente sin identidad");
    for pedido in ["modo", "comprobaciones", "listo", "terminado"] {
        assert_eq!(
            n.poner_paso(pedido).unwrap(),
            "este_equipo",
            "pedido {pedido}"
        );
        r.ok(&format!(
            "pedir «{pedido}» deja el asistente en «este_equipo»"
        ));
    }
    assert!(n.poner_paso("inventado").is_err());
    r.ok("un paso que no existe se rechaza");

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Nombres no válidos: se rechazan antes de tocar el chip");
    let largo = "x".repeat(MAX_NOMBRE + 1);
    for (malo, por_que) in [
        ("   ", "vacío"),
        ("PC\nsalón", "con salto de línea"),
        (largo.as_str(), "de 65 caracteres"),
    ] {
        let e = n.crear_identidad(malo).unwrap_err();
        r.ok(&format!("nombre {por_que}: rechazado («{e}»)"));
    }
    assert!(abrir_con_nombre(&datos, &clave, None).unwrap().is_none());
    r.ok("el chip sigue sin clave: no se creó nada");

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Crear la identidad en el chip de seguridad (V-11-E03)");
    let nombre = "Equipo de prueba · set A";
    let info = match n.crear_identidad(nombre) {
        Ok(i) => i,
        Err(e) if e.contains("no compatible") => {
            r.saltado(&format!("este equipo no puede guardar la identidad: {e}"));
            return;
        }
        Err(e) => panic!("no se pudo crear la identidad: {e}"),
    };
    r.dato("huella", &info.huella);
    r.dato("dónde se guarda", info.almacen);
    assert_eq!(info.nombre, nombre);
    assert_eq!(info.huella.len(), 19);
    assert_eq!(info.id_completo.len(), 64);
    assert!(info.id_completo.chars().all(|c| c.is_ascii_hexdigit()));
    assert!(info
        .id_completo
        .to_uppercase()
        .starts_with(&info.huella.replace('-', "")));
    r.ok("la huella es el principio del identificador completo");
    assert!(info.clave_admin.contains("emparejar"));
    r.ok("la clave de administración no se ha creado: se creará al emparejar (D-71)");
    assert_eq!(n.inicio().paso, "modo");
    r.ok("el asistente pasa a «modo»");

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("La clave del chip es la guardada y firma con s bajo (P-13)");
    let chip = abrir_con_nombre(&datos, &clave, None)
        .unwrap()
        .expect("la clave debe existir en el chip");
    let publica = chip.publica();
    assert_eq!(
        identidad::hex(&identidad::id_de_publica(&publica)),
        info.id_completo
    );
    r.ok("SHA-256 de la clave pública del chip = identificador guardado");
    for m in [&b""[..], b"atmosphere", &[0xA5u8; 4096]] {
        let f = chip.firmar(m).unwrap();
        assert!(identidad::es_s_bajo(&f));
        assert!(identidad::verificar(&publica, m, &f));
        let mut otra = m.to_vec();
        otra.push(1);
        assert!(!identidad::verificar(&publica, &otra, &f));
    }
    r.ok("firma mensajes de 0, 10 y 4 096 bytes; se verifican; con otro mensaje, no");
    drop(chip);

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Cerrar la app a mitad del asistente y volver a abrirla");
    drop(n);
    let n = Nucleo::arrancar_en(&datos, &clave);
    assert_eq!(n.error(), None);
    assert_eq!(n.inicio().paso, "modo");
    r.ok("retoma en «modo», sin errores");
    let otra_vez = n.crear_identidad(nombre).unwrap();
    assert_eq!(otra_vez.huella, info.huella);
    r.ok("volver a crear la identidad devuelve la misma: no hay una segunda");

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Elegir el modo (V-11-E04)");
    assert!(n.elegir_modo("nodo").is_err());
    r.ok("«Con un equipo siempre encendido» no se puede elegir");
    assert!(n.elegir_modo("otro").is_err());
    n.elegir_modo("p2p").unwrap();
    assert_eq!(n.ajustes().identidad.unwrap().modo, "Entre mis equipos");
    r.ok("queda «Entre mis equipos»");
    assert_eq!(n.poner_paso("comprobaciones").unwrap(), "comprobaciones");

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Comprobaciones del disco del sistema (V-11-E05)");
    let v = n.volumenes();
    assert_eq!(v.len(), 1);
    let real = volumen::estado(&volumen::raiz_del_sistema());
    assert_eq!(v[0].raiz, real.raiz);
    let esperado = match real.cifrado {
        Cifrado::Activado => "activado",
        Cifrado::SinCifrar => "sin_cifrar",
        Cifrado::NoSePuedeComprobar => "no_se_puede",
    };
    assert_eq!(v[0].cifrado, esperado);
    r.dato(&format!("cifrado de {}", v[0].raiz), v[0].cifrado);
    match (v[0].libre, v[0].total) {
        (Some(l), Some(t)) => {
            assert!(l > 0 && l <= t, "libre {l} de {t}");
            r.dato("espacio libre", format!("{} de {} MB", l >> 20, t >> 20));
            r.ok("espacio libre leído y coherente (0 < libre ≤ total)");
        }
        _ => {
            if cfg!(windows) {
                panic!("en Windows el espacio libre se tiene que poder leer");
            }
            r.nota("este sistema no informa del espacio libre");
        }
    }
    assert_eq!(n.poner_paso("listo").unwrap(), "listo");
    assert_eq!(n.poner_paso("terminado").unwrap(), "terminado");
    r.ok("el asistente termina");

    // 9 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Reiniciar la app: no vuelve el asistente y la identidad es la misma (HU-1.02)");
    drop(n);
    let n = Nucleo::arrancar_en(&datos, &clave);
    assert_eq!(n.error(), None);
    assert_eq!(n.inicio().paso, "terminado");
    r.ok("arranca directamente en la ventana principal");
    let a = n.ajustes();
    assert_eq!(a.identidad.as_ref().unwrap().huella, info.huella);
    r.ok("Ajustes › Este equipo muestra la misma huella");

    // 10 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Ajustes y estado: versión de la app y de los esquemas (HU-1.03)");
    assert_eq!(a.version_app, env!("CARGO_PKG_VERSION"));
    assert_eq!(a.esquemas.device, DbKind::Device.latest_version());
    assert_eq!(a.esquemas.device, 3);
    assert_eq!(a.esquemas.space, DbKind::Space.latest_version());
    assert_eq!(a.esquemas.replica, DbKind::Replica.latest_version());
    assert!(!a.esquemas.sqlite.is_empty());
    r.dato(
        "esquemas",
        format!(
            "device {} · space {} · replica {} · SQLite {}",
            a.esquemas.device, a.esquemas.space, a.esquemas.replica, a.esquemas.sqlite
        ),
    );
    r.ok("versiones correctas; device.sqlite en el esquema 3 (D-71)");
    // Salvo el espacio libre, que cambia solo: otro programa puede escribir entre las dos lecturas.
    let sin_libre = |v: &[InfoVolumen]| -> Vec<InfoVolumen> {
        let mut v = v.to_vec();
        for x in &mut v {
            x.libre = x.libre.map(|_| 0);
        }
        v
    };
    assert_eq!(sin_libre(&a.volumenes), sin_libre(&n.volumenes()));
    r.ok("el estado del disco es el mismo que en el asistente");

    // 11 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Cambiar el nombre del equipo (V-13-E08), también con texto que parece HTML");
    let raro = "<img src=x onerror=alert(1)> & «PC»";
    assert_eq!(n.cambiar_nombre(raro).unwrap(), raro);
    r.ok("se guarda tal cual, como texto (ARQ 9.8)");
    assert!(n.cambiar_nombre("   ").is_err());
    assert!(n.cambiar_nombre("a\u{7}b").is_err());
    assert_eq!(n.ajustes().identidad.unwrap().nombre, raro);
    r.ok("un nombre vacío o con caracteres de control se rechaza y no cambia nada");
    let ahora = n.cambiar_nombre("  Portátil del salón  ").unwrap();
    assert_eq!(ahora, "Portátil del salón");
    drop(n);
    let n = Nucleo::arrancar_en(&datos, &clave);
    assert_eq!(n.ajustes().identidad.unwrap().nombre, "Portátil del salón");
    r.ok("el nombre nuevo sigue tras reiniciar, sin los espacios de los lados");

    // 12 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Tamaño de la ventana entre sesiones (HU-1.01)");
    assert_eq!(n.ventana(), None);
    r.ok("sin nada guardado, se usa el tamaño por defecto");
    let normal = Ventana {
        ancho: 1280,
        alto: 800,
        maximizada: false,
    };
    assert!(n.guardar_ventana(normal).unwrap());
    let rota = Ventana {
        ancho: 10,
        alto: 10,
        maximizada: false,
    };
    assert!(!n.guardar_ventana(rota).unwrap());
    r.ok("un tamaño fuera de rango (10×10) no se guarda");
    drop(n);
    let n = Nucleo::arrancar_en(&datos, &clave);
    assert_eq!(n.ventana(), Some(normal));
    r.ok("tras reiniciar: 1280×800, sin maximizar");
    let max = Ventana {
        maximizada: true,
        ..normal
    };
    assert!(n.guardar_ventana(max).unwrap());
    drop(n);
    let n = Nucleo::arrancar_en(&datos, &clave);
    assert_eq!(n.ventana(), Some(max));
    r.ok("maximizada: se recuerda, con el tamaño normal debajo");

    // 13 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Aviso de disco sin cifrar (A-10, D-73)");
    let hay_a10 = |n: &Nucleo| n.avisos().iter().any(|a| a.id == "A-10");
    match real.cifrado {
        Cifrado::SinCifrar => {
            let a10 = n.avisos().into_iter().find(|a| a.id == "A-10").unwrap();
            assert_eq!(a10.nivel, "aviso");
            assert!(a10.titulo.contains(&real.raiz));
            assert!(a10.ayuda_cifrado && a10.posponer);
            r.ok("el disco no está cifrado: aparece A-10 con «Cómo activarlo» y «Recordármelo más tarde»");
            n.posponer_aviso("A-10");
            assert!(!hay_a10(&n));
            r.ok("al posponerlo desaparece en esta sesión");
            drop(n);
            let n2 = Nucleo::arrancar_en(&datos, &clave);
            assert!(hay_a10(&n2));
            r.ok("al reiniciar vuelve, porque el disco sigue sin cifrar");
        }
        Cifrado::Activado => {
            assert!(!hay_a10(&n));
            r.ok("el disco está cifrado con BitLocker: no hay aviso");
            r.nota("para ver el aviso, lanza esta batería en un equipo con el disco sin cifrar");
        }
        Cifrado::NoSePuedeComprobar => {
            assert!(!hay_a10(&n));
            r.ok("no se puede saber si está cifrado: no hay aviso falso");
            // En Windows Home sin BitLocker la propiedad puede no existir: la app lo muestra
            // como «No se puede comprobar» (D-73), que es lo correcto. Se avisa en grande.
            r.nota("ATENCIÓN: este equipo no informa del cifrado del disco; revisa que Ajustes diga «No se puede comprobar»");
        }
    }
    // Una posposición de otro aviso no afecta a A-10.
    let n = Nucleo::arrancar_en(&datos, &clave);
    n.posponer_aviso("otro");
    assert_eq!(hay_a10(&n), real.cifrado == Cifrado::SinCifrar);
    r.ok("posponer otro aviso no esconde A-10");
    drop(n);

    // 14 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Se borra la clave del chip: la app lo detecta al arrancar");
    borrar_clave(&datos, &clave);
    assert!(abrir_con_nombre(&datos, &clave, None).unwrap().is_none());
    r.ok("clave de prueba borrada del chip");
    let n = Nucleo::arrancar_en(&datos, &clave);
    let e = n.error().expect("debe avisar de que falta la clave");
    assert!(e.contains(&info.huella), "{e}");
    r.ok(&format!("arranca con el error a la vista: «{e}»"));
    let primero = &n.avisos()[0];
    assert_eq!((primero.id, primero.nivel), ("error", "peligro"));
    assert!(!primero.posponer);
    r.ok("la franja muestra el error como peligro, sin «Recordármelo más tarde»");
    assert_eq!(n.ajustes().error.as_deref(), Some(e.as_str()));
    r.ok("Ajustes y estado muestra el mismo error");
    drop(n);

    // 15 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Otra clave en el chip con el mismo nombre: no se acepta como la identidad");
    let impostora = abrir_o_crear_con_nombre(&datos, &clave).unwrap();
    let huella_impostora = identidad::huella_corta(&identidad::id_de_publica(&impostora.publica()));
    assert_ne!(huella_impostora, info.huella);
    r.dato("huella de la clave nueva", &huella_impostora);
    drop(impostora);
    let n = Nucleo::arrancar_en(&datos, &clave);
    let e = n.error().expect("debe avisar de que la clave no coincide");
    assert!(e.contains("no coincide"), "{e}");
    r.ok(&format!("arranca con el error: «{e}»"));
    assert!(n.crear_identidad("Otro").is_err());
    r.ok("crear la identidad otra vez se niega: no sustituye la guardada");
    let guardada = Equipo::abrir(&datos).unwrap().identidad().unwrap().unwrap();
    assert_eq!(guardada.huella(), info.huella);
    r.ok("device.sqlite conserva la identidad original");

    r.fin();
}
