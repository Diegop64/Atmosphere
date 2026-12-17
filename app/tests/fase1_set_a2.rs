//! Batería de integración del set A2 de la fase 1 (`D-74`): endurecimiento del arranque, las
//! claves del chip, los procesos y la ventana (HU-1.54).
//!
//! **Sin atajos:** programas del sistema de verdad (un `powershell.exe` falso en el `PATH` y
//! en la carpeta de trabajo, y el de verdad en la carpeta de Windows), Defender de verdad,
//! el TPM y el almacén de claves del sistema de verdad, `device.sqlite` en disco y la capa de
//! la ventana (`atmosphere_app::nucleo`) desde varios hilos a la vez. Lo único aislado: una
//! carpeta de datos de prueba y claves con nombres de prueba, que se borran al terminar
//! aunque el test falle. El `PATH`, la carpeta de trabajo y `ATMOSPHERE_DATOS` se
//! restauran también.
//!
//! Se compila en `--release`, como el ejecutable de verdad: así se comprueba que
//! `ATMOSPHERE_DATOS` no vale fuera de depuración.
//!
//! ```text
//! .\pruebas -Modo Completas -Fase 1 -Set a2
//! cargo test --release -p atmosphere-app --test fase1_set_a2 -- --ignored --nocapture --test-threads=1
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::ffi::OsString;
use std::path::Path;
#[cfg(windows)]
use std::path::PathBuf;

use atmosphere_app::navegacion;
use atmosphere_app::nucleo::Nucleo;
#[cfg(windows)]
use atmosphere_core::equipo::AlmacenIdentidad;
use atmosphere_core::equipo::{self, Equipo, VARIABLE_CARPETA};
use atmosphere_core::identidad::{self, FirmanteIdentidad};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_platform::claves::identidad::abrir_con_nombre;

// ── Relato en la consola ────────────────────────────────────────────────────────────────

struct Relato {
    paso: u32,
    /// Cuándo empezó el paso en curso, para contar cuánto tarda cada uno.
    inicio_paso: std::time::Instant,
    saltados: Vec<String>,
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
            saltados: Vec::new(),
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

    fn saltar_paso(&mut self, por_que: &str) {
        println!("     ▲▲▲ PASO SALTADO ▲▲▲ {por_que}");
        self.saltados.push(format!("[{}] {por_que}", self.paso));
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
        if self.saltados.is_empty() {
            println!(" Set A2: {} pasos, todo correcto.", self.paso);
        } else {
            println!(
                " Set A2: {} pasos; {} SALTADOS (la batería NO cuenta como pasada en este equipo):",
                self.paso,
                self.saltados.len()
            );
            for s in &self.saltados {
                println!("   ▲ {s}");
            }
        }
        println!("══════════════════════════════════════════════════════════════════════");
    }
}

// ── Lo que hay que dejar como estaba ────────────────────────────────────────────────────

/// Nombre de una clave de prueba (Windows), único por ejecución.
fn nombre_clave(que: &str) -> String {
    format!("Atmosphere-test-set-a2-{que}-{}", std::process::id())
}

/// Borra las claves de prueba (TPM y almacén del sistema) al terminar, aunque el test falle.
struct ClavesDePrueba(Vec<String>);

impl Drop for ClavesDePrueba {
    fn drop(&mut self) {
        #[cfg(windows)]
        {
            use atmosphere_platform::claves::windows::ClaveGuardada;
            use atmosphere_platform::claves::Almacen;
            for n in &self.0 {
                for a in [Almacen::Tpm, Almacen::Sistema] {
                    if let Ok(c) = ClaveGuardada::abrir(a, n) {
                        let _ = c.borrar();
                    }
                }
            }
        }
    }
}

/// Restaura una variable de entorno al salir.
struct VariableOriginal(&'static str, Option<OsString>);

impl Drop for VariableOriginal {
    fn drop(&mut self) {
        match &self.1 {
            Some(v) => std::env::set_var(self.0, v),
            None => std::env::remove_var(self.0),
        }
    }
}

/// Restaura la carpeta de trabajo al salir.
#[cfg(windows)]
struct CarpetaDeTrabajo(PathBuf);

#[cfg(windows)]
impl Drop for CarpetaDeTrabajo {
    fn drop(&mut self) {
        let _ = std::env::set_current_dir(&self.0);
    }
}

/// Firma con la clave y comprueba la firma con `s` bajo (P-13).
fn firma_y_verifica(clave: &dyn FirmanteIdentidad) {
    let m = b"atmosphere set A2";
    let f = clave.firmar(m).unwrap();
    assert!(identidad::verificar(&clave.publica(), m, &f));
}

// ── La batería ──────────────────────────────────────────────────────────────────────────

/// HU-1.54: los cinco endurecimientos, juntos y con lo de verdad.
#[test]
#[ignore = "batería del set A2 de la fase 1 (D-74): .\\pruebas -Modo Completas -Fase 1 -Set a2"]
fn fase1_set_a2_endurecimiento() {
    let mut r = Relato::empezar("Set A2 de la fase 1 · endurecimiento (HU-1.54)");
    let dir = CarpetaDePrueba::nueva("fase1-set-a2").unwrap();
    let claves = ClavesDePrueba(
        ["existe", "hilos", "sin-datos", "otra", "tpm"]
            .iter()
            .map(|q| nombre_clave(q))
            .collect(),
    );
    let clave = |i: usize| claves.0[i].clone();
    r.dato("carpeta de prueba", dir.ruta().display());
    r.dato(
        "compilación",
        if cfg!(debug_assertions) {
            "depuración"
        } else {
            "release"
        },
    );

    // 1 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Rutas de los programas del sistema, preguntadas a Windows (punto 1)");
    #[cfg(windows)]
    {
        use atmosphere_platform::sistema::{self, CONTROL, EXPLORADOR, POWERSHELL};
        let win = sistema::carpeta_de_windows().expect("carpeta de Windows");
        r.dato("carpeta de Windows (API)", win.display());
        for p in [CONTROL, EXPLORADOR, POWERSHELL] {
            let ruta = sistema::programa_de_windows(p).unwrap();
            assert!(ruta.is_absolute() && ruta.starts_with(&win));
            r.ok(&format!("{} → {}", p, ruta.display()));
        }
        let mp = atmosphere_platform::defender::localizar_mpcmdrun().expect("MpCmdRun.exe");
        let prog = sistema::carpeta_de_programas().unwrap();
        let datos = sistema::carpeta_de_datos_de_programas().unwrap();
        assert!(mp.is_absolute() && (mp.starts_with(&prog) || mp.starts_with(&datos)));
        r.ok(&format!("MpCmdRun.exe → {}", mp.display()));
    }
    #[cfg(not(windows))]
    r.saltar_paso("solo en Windows");

    // 2 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Un powershell.exe falso en el PATH y en la carpeta de trabajo (punto 1)");
    #[cfg(windows)]
    {
        use std::process::Command;
        let trampa = dir.ruta().join("trampa");
        std::fs::create_dir_all(&trampa).unwrap();
        // No es un programa: si Windows lo ejecutara, fallaría al lanzarlo.
        std::fs::write(trampa.join("powershell.exe"), b"esto no es un programa").unwrap();
        std::fs::write(trampa.join("control.exe"), b"esto no es un programa").unwrap();
        let _path = VariableOriginal("PATH", std::env::var_os("PATH"));
        let _cwd = CarpetaDeTrabajo(std::env::current_dir().unwrap());
        let mut path = OsString::from(trampa.as_os_str());
        path.push(";");
        path.push(std::env::var_os("PATH").unwrap_or_default());
        std::env::set_var("PATH", &path);
        std::env::set_current_dir(&trampa).unwrap();
        r.ok("PATH con la carpeta trampa delante y carpeta de trabajo en la trampa");
        // La trampa funciona: lanzar por el nombre coge el falso.
        let por_nombre = Command::new("powershell.exe")
            .args(["-NoProfile", "-Command", "exit 0"])
            .output();
        assert!(
            por_nombre.is_err(),
            "la trampa no funciona: el falso no se eligió"
        );
        r.ok("lanzar «powershell.exe» por su nombre coge el falso y falla: la trampa es real");
        // Atmosphere no cae.
        let estado = atmosphere_platform::defender::estado()
            .expect("el estado de Defender debe salir del PowerShell de verdad");
        assert!(
            !estado.crudo.is_empty(),
            "PowerShell de verdad no devolvió nada"
        );
        r.dato(
            "Defender, modo",
            estado.modo.as_deref().unwrap_or("(sin dato)"),
        );
        r.dato(
            "antivirus registrados",
            estado.antivirus_registrados.join(", "),
        );
        r.ok("el estado de Defender sale del PowerShell de la carpeta de Windows");
        let control = atmosphere_platform::sistema::programa_de_windows(
            atmosphere_platform::sistema::CONTROL,
        )
        .unwrap();
        assert!(!control.starts_with(&trampa));
        r.ok("«Cómo activarlo» lanzaría el control.exe de Windows, no el de la trampa");
    }
    #[cfg(not(windows))]
    r.saltar_paso("solo en Windows");

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Crear una clave con un nombre que ya existe no la sustituye (punto 2)");
    #[cfg(windows)]
    {
        use atmosphere_platform::claves::identidad::publica_de_blob_bcrypt;
        use atmosphere_platform::claves::windows::{info_tpm, ClaveGuardada};
        use atmosphere_platform::claves::{Almacen, ErrorClaves};
        let mut almacenes = vec![Almacen::Sistema];
        if info_tpm().es_tpm2() {
            almacenes.push(Almacen::Tpm);
        }
        for a in almacenes {
            let n = format!("{}-{:?}", clave(0), a);
            let _limpia = ClavesDePrueba(vec![n.clone()]);
            let original = ClaveGuardada::crear(a, &n).unwrap();
            let publica = publica_de_blob_bcrypt(&original.publica().unwrap()).unwrap();
            drop(original);
            match ClaveGuardada::crear(a, &n) {
                Err(ErrorClaves::YaExiste(x)) => assert_eq!(x, n),
                Err(e) => panic!("debía dar YaExiste y dio: {e}"),
                Ok(_) => panic!("¡se sustituyó la clave {n}!"),
            }
            r.ok(&format!("{}: el segundo «crear» da YaExiste", a.nombre()));
            let sigue = ClaveGuardada::abrir(a, &n).unwrap();
            assert_eq!(
                publica_de_blob_bcrypt(&sigue.publica().unwrap()).unwrap(),
                publica
            );
            let resumen = identidad::sha256(b"sigue siendo la misma");
            let mut f = sigue.firmar(&resumen).unwrap();
            identidad::normalizar_s_bajo(&mut f);
            assert!(identidad::verificar(&publica, b"sigue siendo la misma", &f));
            r.ok("la clave de antes sigue ahí: misma clave pública y firma bien");
            for intento in sigue.intentar_exportar_privada() {
                assert!(intento.resultado.is_err(), "{}: salió", intento.formato);
            }
            r.ok("y su parte privada no se puede exportar (ECCPRIVATEBLOB ni PKCS #8)");
        }
    }
    #[cfg(not(windows))]
    r.saltar_paso("solo en Windows (en macOS, ErrorMac::YaExiste ya lo cubría)");

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Ocho hilos crean la identidad a la vez (puntos 2 y 3)");
    let datos_hilos = dir.ruta().join("hilos");
    let n = Nucleo::arrancar_en(&datos_hilos, &clave(1));
    let resultados: Vec<Result<String, String>> = std::thread::scope(|s| {
        let hilos: Vec<_> = (0..8)
            .map(|i| {
                let n = &n;
                s.spawn(move || {
                    n.crear_identidad(&format!("Equipo {i}"))
                        .map(|info| info.huella)
                })
            })
            .collect();
        hilos.into_iter().map(|h| h.join().unwrap()).collect()
    });
    if let Some(Err(e)) = resultados.iter().find(|x| x.is_err()) {
        if e.contains("no compatible") {
            r.saltar_paso(&format!("este equipo no guarda identidades: {e}"));
        } else {
            panic!("un hilo falló: {e}");
        }
    } else {
        let huellas: std::collections::BTreeSet<_> =
            resultados.into_iter().map(Result::unwrap).collect();
        assert_eq!(huellas.len(), 1, "huellas distintas: {huellas:?}");
        let huella = huellas.into_iter().next().unwrap();
        r.ok(&format!("los 8 reciben la misma identidad ({huella})"));
        let guardada = Equipo::abrir(&datos_hilos)
            .unwrap()
            .identidad()
            .unwrap()
            .unwrap();
        assert_eq!(guardada.huella(), huella);
        let chip = abrir_con_nombre(&datos_hilos, &clave(1), Some(guardada.almacen))
            .unwrap()
            .unwrap();
        assert_eq!(chip.publica(), guardada.publica);
        firma_y_verifica(&chip);
        r.ok("device.sqlite tiene esa identidad y el chip, una sola clave que firma bien");
        assert_eq!(n.inicio().paso, "modo");
        r.ok("el asistente avanzó una vez, a «modo»");
    }
    drop(n);

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Sin device.sqlite no se toca el chip (punto 2)");
    let falsa = dir.ruta().join("no-es-una-carpeta");
    std::fs::write(&falsa, b"x").unwrap();
    let n = Nucleo::arrancar_en(&falsa, &clave(2));
    assert!(n.error().is_some());
    r.ok("la app arranca con el error de los datos a la vista");
    let e = n.crear_identidad("Equipo").unwrap_err();
    r.ok(&format!("crear la identidad se niega: «{e}»"));
    assert!(abrir_con_nombre(&falsa, &clave(2), None).unwrap().is_none());
    r.ok("y no aparece ninguna clave nueva en el chip ni en el almacén");
    drop(n);

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Con otra identidad ya registrada no se crea otra clave (punto 2)");
    let datos_otra = dir.ruta().join("otra");
    let primera = Nucleo::arrancar_en(&datos_otra, &clave(3));
    match primera.crear_identidad("La de verdad") {
        Err(e) if e.contains("no compatible") => {
            r.saltar_paso(&format!("este equipo no guarda identidades: {e}"))
        }
        Err(e) => panic!("{e}"),
        Ok(info) => {
            drop(primera);
            r.dato("identidad registrada", &info.huella);
            // La misma carpeta de datos, pero la app busca su clave con otro nombre: no está.
            let otro_nombre = format!("{}-b", clave(3));
            let _limpia = ClavesDePrueba(vec![otro_nombre.clone()]);
            let n = Nucleo::arrancar_en(&datos_otra, &otro_nombre);
            assert!(n.error().unwrap().contains(&info.huella));
            r.ok("al arrancar avisa de que falta la clave de la identidad registrada");
            let e = n.crear_identidad("Otra").unwrap_err();
            assert!(e.contains("no se crea otra"), "{e}");
            r.ok(&format!("crear se niega: «{e}»"));
            assert!(abrir_con_nombre(&datos_otra, &otro_nombre, None)
                .unwrap()
                .is_none());
            r.ok("no hay ninguna clave nueva con ese nombre");
            assert_eq!(
                Equipo::abrir(&datos_otra)
                    .unwrap()
                    .identidad()
                    .unwrap()
                    .unwrap()
                    .huella(),
                info.huella
            );
            r.ok("device.sqlite sigue con la identidad de verdad");
        }
    }

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso(
        "Registrada en el chip: no se acepta una clave del almacén con el mismo nombre (punto 2)",
    );
    #[cfg(windows)]
    {
        use atmosphere_platform::claves::windows::{info_tpm, ClaveGuardada};
        use atmosphere_platform::claves::Almacen;
        if info_tpm().es_tpm2() {
            let datos_tpm = dir.ruta().join("tpm");
            let n = Nucleo::arrancar_en(&datos_tpm, &clave(4));
            let info = n.crear_identidad("En el chip").unwrap();
            let registrada = Equipo::abrir(&datos_tpm)
                .unwrap()
                .identidad()
                .unwrap()
                .unwrap();
            assert_eq!(registrada.almacen, AlmacenIdentidad::Hardware);
            r.ok(&format!("identidad {} registrada en el TPM", info.huella));
            drop(n);
            ClaveGuardada::abrir(Almacen::Tpm, &clave(4))
                .unwrap()
                .borrar()
                .unwrap();
            let impostora = ClaveGuardada::crear(Almacen::Sistema, &clave(4)).unwrap();
            drop(impostora);
            r.ok(
                "se borra la del TPM y se crea otra con el mismo nombre en el almacén del sistema",
            );
            assert!(
                abrir_con_nombre(&datos_tpm, &clave(4), Some(AlmacenIdentidad::Hardware))
                    .unwrap()
                    .is_none()
            );
            r.ok("abrir la registrada en el chip no encuentra nada: no mira en el almacén");
            let n = Nucleo::arrancar_en(&datos_tpm, &clave(4));
            let e = n.error().expect("debe avisar");
            assert!(e.contains(&info.huella), "{e}");
            r.ok(&format!("la app arranca con el error: «{e}»"));
            assert!(n.crear_identidad("Otra").is_err());
            r.ok("y crear la identidad se niega: la clave del almacén no se acepta");
        } else {
            r.saltar_paso("este equipo no tiene TPM 2.0");
        }
    }
    #[cfg(not(windows))]
    r.saltar_paso("solo en Windows");

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("ATMOSPHERE_DATOS no vale en el ejecutable de producción (punto 4)");
    if cfg!(debug_assertions) {
        r.saltar_paso("compilado en depuración: lanzar con --release (.\\pruebas lo hace)");
    } else {
        if equipo::ACEPTA_VARIABLE_CARPETA {
            panic!("un ejecutable en release no debe aceptar ATMOSPHERE_DATOS");
        }
        let _var = VariableOriginal(VARIABLE_CARPETA, std::env::var_os(VARIABLE_CARPETA));
        let señuelo = dir.ruta().join("señuelo");
        std::env::set_var(VARIABLE_CARPETA, &señuelo);
        r.ok(&format!(
            "ATMOSPHERE_DATOS = {} en el entorno del proceso",
            señuelo.display()
        ));
        let base = Path::new(r"C:\base\del\sistema");
        let c = equipo::carpeta_de_datos(Some(base)).unwrap();
        assert_eq!(c, base.join("Atmosphere"));
        r.ok("la carpeta de datos es la del sistema; la variable se ignora");
        #[cfg(windows)]
        {
            let local = atmosphere_platform::sistema::carpeta_local_de_aplicaciones().unwrap();
            let real = equipo::carpeta_de_datos(Some(&local)).unwrap();
            assert_eq!(real, local.join("Atmosphere"));
            assert!(!real.starts_with(&señuelo));
            r.dato("carpeta de datos real (API)", real.display());
        }
    }

    // 9 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("La ventana solo carga las páginas de la app (punto 5)");
    let conf: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tauri.conf.json"))
            .unwrap(),
    )
    .unwrap();
    let ventana = &conf["app"]["windows"][0];
    assert_eq!(ventana["label"], "main");
    assert_eq!(ventana["create"], false);
    r.ok("tauri.conf.json no crea la ventana: solo la crea Rust, con los dos frenos");
    for u in ["tauri://localhost/index.html", "http://tauri.localhost/"] {
        assert!(navegacion::permitida(&u.parse().unwrap()));
        r.ok(&format!("se carga {u}"));
    }
    for u in [
        "https://example.com/",
        "http://tauri.localhost.example.com/",
        "file:///C:/Windows/System32/",
        "javascript:alert(1)",
        "data:text/html,hola",
    ] {
        assert!(!navegacion::permitida(&u.parse().unwrap()));
        r.ok(&format!("se rechaza {u}"));
    }

    drop(claves);
    r.ok("claves de prueba borradas");
    r.fin();
    assert!(
        r.saltados.is_empty() || !cfg!(windows),
        "en Windows no se puede saltar ningún paso: {:?}",
        r.saltados
    );
}
