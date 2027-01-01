//! Batería de integración del set S de la fase 1 (`D-74`, `D-96`): deshacer y seguir en
//! segundo plano.
//!
//! - **HU-1.47**: 24 acciones de todas las clases seguidas; `Ctrl+Z` deshace las últimas 20,
//!   una a una, y **después de cada una el disco es, byte a byte, el de ese momento**; la 21 ya
//!   no está. Cada una queda como un cambio más. Si algo cambió después, se niega y dice por
//!   qué, sin tocar nada; un renombrado de algo que se ha editado vuelve con lo editado.
//! - **HU-1.48**: con **la app de verdad en su proceso**: la primera vez que se cierra la
//!   ventana pregunta y no se va; después, la ventana se quita y la app sigue guardando
//!   versiones; abrirla otra vez enseña la ventana de la que hay; cerrarla del todo no deja nada
//!   a medias; sin segundo plano, cerrar la ventana la cierra. El arranque con Windows se pone
//!   y se quita en el registro, con un nombre de prueba.
//!
//! **Sin atajos:** la identidad va en el chip, los archivos y sus bases son de verdad, y lo que
//! hay en el disco se mira con `std::fs`. La app que se abre es `atmosphere.exe` compilada para
//! depuración: es la única que acepta otra carpeta de datos (HU-1.54), y así no toca los datos
//! del usuario. La ventana se cierra como con la X (`WM_CLOSE`).
//!
//! ```text
//! .\pruebas -Suave -Completas 1s
//! cargo test --release -p atmosphere-app --test fase1_set_s -- --ignored --nocapture --test-threads=1
//! ```
//!
//! A mano: el icono de junto al reloj y su menú, y reiniciar el equipo.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::too_many_lines)]

mod comun;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use atmosphere_app::nucleo::{icono, EstadoIcono, Nucleo, MAXIMO_DESHACER};
use atmosphere_core::espacio::Lector;
use atmosphere_platform::arranque::{self, Estado};
use comun::{
    anadir, comprobar, conexion, disco, escribir, esperar, esperar_listo, esperar_quieta, id_de,
    jpeg, registro_correcto, segundos, seq_de, texto_integro, versiones, Bateria, Relato,
};

/// Todo lo que hay en el disco: ruta y huella (vacía en las carpetas).
type FotoDisco = BTreeMap<String, String>;

fn foto(raiz: &Path) -> FotoDisco {
    disco(raiz)
        .into_iter()
        .map(|(ruta, carpeta)| {
            let huella = if carpeta {
                String::new()
            } else {
                blake3::hash(&std::fs::read(raiz.join(&ruta)).unwrap())
                    .to_hex()
                    .to_string()
            };
            (ruta, huella)
        })
        .collect()
}

/// Lo que la app cree que hay: las rutas vivas y las protegidas.
fn en_la_lista(n: &Nucleo, id: &str, interna: &Path) -> (BTreeSet<String>, BTreeSet<String>) {
    let l = Lector::abrir(interna).unwrap();
    let mut st = l
        .conexion()
        .prepare("SELECT file_id FROM entries WHERE parent_id IS NOT NULL")
        .unwrap();
    let vivas = st
        .query_map([], |f| f.get::<_, [u8; 16]>(0))
        .unwrap()
        .filter_map(|x| {
            let x = x.unwrap();
            atmosphere_core::papelera::viva(l.conexion(), &x)
                .unwrap()
                .then(|| l.ruta_de(&x).unwrap().unwrap())
        })
        .collect();
    let protegidas = n
        .protegidos(id)
        .unwrap()
        .into_iter()
        .map(|p| p.ruta)
        .collect();
    (vivas, protegidas)
}

// ── La app de verdad, en su proceso ─────────────────────────────────────────────────────

/// La app abierta en su proceso; si la prueba falla, se mata.
struct App(Child);

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl App {
    fn viva(&mut self) -> bool {
        self.0.try_wait().unwrap().is_none()
    }

    /// Espera a que termine sola y da su código.
    fn termina(&mut self, limite: Duration) -> (i32, Duration) {
        let t = Instant::now();
        loop {
            if let Some(s) = self.0.try_wait().unwrap() {
                return (s.code().unwrap_or(-1), t.elapsed());
            }
            assert!(t.elapsed() < limite, "la app no termina en {limite:?}");
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Compila `atmosphere.exe` para depuración (casi siempre ya lo está) y dice dónde queda.
/// `ATM_APP` da otra ya hecha.
fn compilar_la_app() -> PathBuf {
    if let Some(x) = std::env::var_os("ATM_APP") {
        return x.into();
    }
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let r = Command::new(env!("CARGO"))
        .args(["build", "-p", "atmosphere-app", "--bin", "atmosphere"])
        .current_dir(raiz)
        .status()
        .unwrap();
    assert!(r.success(), "no se pudo compilar la app");
    let carpeta = std::env::var_os("CARGO_TARGET_DIR").map_or(raiz.join("target"), PathBuf::from);
    let exe = carpeta
        .join("debug")
        .join(format!("atmosphere{}", std::env::consts::EXE_SUFFIX));
    assert!(exe.is_file(), "{}", exe.display());
    exe
}

fn lanzar(exe: &Path, b: &Bateria, args: &[&str]) -> App {
    let registro = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(b.dir.ruta().join("app.txt"))
        .unwrap();
    let mut c = Command::new(exe);
    c.args(args)
        .env(atmosphere_core::equipo::VARIABLE_CARPETA, &b.datos)
        .env(atmosphere_core::equipo::VARIABLE_CLAVE, &b.clave)
        .stdin(Stdio::null())
        .stdout(registro.try_clone().unwrap())
        .stderr(registro);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW: la de depuración lleva consola, y no es su ventana.
        c.creation_flags(0x0800_0000);
    }
    App(c.spawn().unwrap())
}

/// Las ventanas de un proceso que ve el usuario. No vale el `MainWindowHandle` de PowerShell:
/// la librería de ventanas (`tao`) tiene siempre otra, transparente, que Windows da por visible,
/// así que diría que hay ventana también con la de Atmosphere cerrada.
#[cfg(windows)]
#[allow(unsafe_code)]
mod ventanas {
    use std::ffi::c_void;

    type Ventana = *mut c_void;

    #[link(name = "user32")]
    extern "system" {
        fn EnumWindows(cada: extern "system" fn(Ventana, isize) -> i32, dato: isize) -> i32;
        fn GetWindowThreadProcessId(v: Ventana, pid: *mut u32) -> u32;
        fn IsWindowVisible(v: Ventana) -> i32;
        fn GetWindow(v: Ventana, cual: u32) -> Ventana;
        fn GetWindowLongW(v: Ventana, que: i32) -> i32;
        fn PostMessageW(v: Ventana, mensaje: u32, w: usize, l: isize) -> i32;
    }

    const GW_OWNER: u32 = 4;
    const GWL_EXSTYLE: i32 = -20;
    /// Las que no salen en la barra de tareas: las internas de `tao` y del icono.
    const WS_EX_TOOLWINDOW: i32 = 0x80;
    const WM_CLOSE: u32 = 0x10;

    struct Busca {
        pid: u32,
        halladas: Vec<Ventana>,
    }

    extern "system" fn cada(v: Ventana, dato: isize) -> i32 {
        // SAFETY: `dato` es el `Busca` de `de`, vivo mientras dura `EnumWindows`, que llama aquí
        // en el mismo hilo; `v` la da el sistema.
        unsafe {
            let b = &mut *(dato as *mut Busca);
            let mut pid = 0;
            GetWindowThreadProcessId(v, &mut pid);
            if pid == b.pid
                && IsWindowVisible(v) != 0
                && GetWindow(v, GW_OWNER).is_null()
                && GetWindowLongW(v, GWL_EXSTYLE) & WS_EX_TOOLWINDOW == 0
            {
                b.halladas.push(v);
            }
        }
        1
    }

    fn de(pid: u32) -> Vec<Ventana> {
        let mut b = Busca {
            pid,
            halladas: Vec::new(),
        };
        // SAFETY: `b` vive hasta que `EnumWindows` vuelve.
        unsafe { EnumWindows(cada, &raw mut b as isize) };
        b.halladas
    }

    pub fn hay(pid: u32) -> bool {
        !de(pid).is_empty()
    }

    /// Lo mismo que recibe al pulsar la X. `true` si había a quién mandárselo.
    pub fn cerrar(pid: u32) -> bool {
        // SAFETY: si la ventana ya no existe, `PostMessageW` da error y nada más.
        de(pid)
            .first()
            .is_some_and(|v| unsafe { PostMessageW(*v, WM_CLOSE, 0, 0) != 0 })
    }
}

/// Pregunta por la ventana de un proceso (`hay`) o la cierra como con la X (`cerrar`). `None`
/// si aquí no hay con qué.
#[cfg(windows)]
fn ventana(que: &str, pid: u32) -> Option<bool> {
    Some(match que {
        "hay" => ventanas::hay(pid),
        _ => ventanas::cerrar(pid),
    })
}

/// En Linux, un programa aparte: `ATM_VENTANA hay|cerrar <pid>`.
#[cfg(not(windows))]
fn ventana(que: &str, pid: u32) -> Option<bool> {
    let salida = Command::new(std::env::var_os("ATM_VENTANA")?)
        .args([que, &pid.to_string()])
        .output()
        .ok()?;
    match String::from_utf8_lossy(&salida.stdout).trim() {
        "True" => Some(true),
        "False" => Some(false),
        _ => None,
    }
}

fn esperar_ventana(app: &mut App, debe: bool) -> Duration {
    let pid = app.0.id();
    esperar(
        Duration::from_secs(60),
        if debe {
            "la ventana"
        } else {
            "que la ventana se quite"
        },
        || {
            assert!(app.viva(), "la app ha terminado");
            (ventana("hay", pid) == Some(debe)).then_some(())
        },
    )
    .1
}

/// Memoria del proceso, en MB (solo para contarlo).
fn memoria(pid: u32) -> Option<u64> {
    if !cfg!(windows) {
        let t = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
        let l = t.lines().find(|l| l.starts_with("VmRSS:"))?;
        return l
            .split_whitespace()
            .nth(1)?
            .parse::<u64>()
            .ok()
            .map(|k| k / 1024);
    }
    let ps = atmosphere_platform::sistema::programa_de_windows(
        atmosphere_platform::sistema::POWERSHELL,
    )?;
    // El proceso y los de su vista web, que son sus hijos.
    let orden = format!(
        "$t=Get-CimInstance Win32_Process; $v=@({pid}); do {{ $n=$v.Count; \
         $v=@($t|?{{$_.ProcessId -in $v -or $_.ParentProcessId -in $v}}|%{{$_.ProcessId}}) }} \
         while ($v.Count -ne $n); \
         [int](($t|?{{$_.ProcessId -in $v}}|measure WorkingSetSize -Sum).Sum/1MB)"
    );
    let s = Command::new(ps)
        .args(["-NoProfile", "-NonInteractive", "-Command", &orden])
        .output()
        .ok()?;
    String::from_utf8_lossy(&s.stdout).trim().parse().ok()
}

fn cuantas_versiones(interna: &Path, id: &str) -> usize {
    versiones(interna, id).len()
}

// ── La batería ──────────────────────────────────────────────────────────────────────────

#[test]
#[ignore = "batería del set S de la fase 1 (D-74): .\\pruebas -Suave -Completas 1s"]
fn fase1_set_s_deshacer_y_segundo_plano() {
    let mut r = Relato::empezar(
        "Set S",
        "Set S de la fase 1 · deshacer y segundo plano (HU-1.47, HU-1.48)",
    );
    let b = Bateria::nueva("s");
    let raiz = b.dir.ruta().join("Casa");
    let fuera = b.dir.ruta().join("De fuera");
    r.dato("carpeta de prueba", b.dir.ruta().display());

    // 1 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Una carpeta compartida con textos, documentos y fotos");
    for x in [
        "Notas.md",
        "Lista.md",
        "Tareas.md",
        "Facturas/luz.md",
        "Facturas/agua.md",
        "Facturas/2025/enero.md",
        "Proyecto/plan.md",
        "Proyecto/datos/uno.csv",
        "Proyecto/datos/dos.csv",
        "Suelto 1.md",
        "Suelto 2.md",
        "Suelto 3.md",
    ] {
        escribir(&raiz.join(x), &texto_integro(x, 40, 1));
    }
    escribir(&raiz.join("Fotos/playa.jpg"), &jpeg(80_000, 1));
    escribir(&raiz.join("Fotos/monte.jpg"), &jpeg(90_000, 2));
    std::fs::create_dir_all(raiz.join("Vacía")).unwrap();
    let mut n = b.arrancar();
    if !b.identidad(&n, &r, "Equipo de prueba · set S") {
        return;
    }
    n.elegir_modo("p2p").unwrap();
    n.poner_paso("terminado").unwrap();
    assert_eq!(n.inicio().paso, "terminado");
    let (id, interna) = b.compartir(&n, &raiz, "Casa", &[]);
    let apuntar = |ruta: &str| b.en_la_papelera.lock().unwrap().push(raiz.join(ruta));
    assert_eq!(n.por_deshacer(), None);
    assert!(n.deshacer().unwrap().is_none(), "nada que deshacer");
    r.ok("sin nada que deshacer al empezar");

    // 2 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.47: 24 acciones de todas las clases, una detrás de otra");
    // Dos versiones de un texto, para poder restaurar la primera.
    escribir(&raiz.join("Notas.md"), &texto_integro("Notas.md", 45, 2));
    let id_notas = id_de(&interna, "Notas.md").unwrap();
    esperar(Duration::from_secs(60), "la versión 2", || {
        (cuantas_versiones(&interna, &id_notas) == 2).then_some(())
    });
    esperar_quieta(&n, &id);
    let ayer = seq_de(&interna);
    escribir(&fuera.join("nuevo.md"), &texto_integro("nuevo.md", 30, 3));
    escribir(&fuera.join("Viaje/dia 1.md"), b"uno\n");
    escribir(&fuera.join("Viaje/fotos/tren.jpg"), &jpeg(70_000, 7));
    escribir(&fuera.join("texto/Tareas.md"), b"otras tareas\n");
    escribir(&fuera.join("foto/playa.jpg"), &jpeg(85_000, 9));
    escribir(&fuera.join("copia/Tareas.md"), b"tareas de otro\n");

    let de = |ruta: &str| id_de(&interna, ruta).unwrap_or_else(|| panic!("no está {ruta}"));
    let poner = |n: &Nucleo, carpeta: &str, que: &[&str], resp: &[&str]| {
        let fuentes: Vec<PathBuf> = que.iter().map(|x| fuera.join(x)).collect();
        let p = n.preparar_anadir(&id, carpeta, &fuentes).unwrap();
        assert_eq!(p.choques.len(), resp.len(), "{:?}", p.choques);
        let u = anadir(n, &p, resp);
        assert!(u.fallidos.is_empty(), "{:?}", u.fallidos);
        assert_eq!(u.numero, n.por_deshacer().map(|x| x.numero), "lleva botón");
    };
    type Accion<'a> = (&'a str, Box<dyn Fn(&Nucleo) + 'a>);
    let acciones: Vec<Accion<'_>> = vec![
        (
            "renombrar «Lista.md» a «Compra.md»",
            Box::new(|n| drop(n.renombrar(&id, &de("Lista.md"), "Compra.md").unwrap())),
        ),
        (
            "mover «Suelto 1.md»",
            Box::new(|n| {
                drop(n.mover(&id, &[de("Suelto 1.md")], &de("Proyecto")).unwrap());
            }),
        ),
        (
            "crear la carpeta «Una»",
            Box::new(|n| drop(n.nueva_carpeta(&id, "", "Una").unwrap())),
        ),
        (
            "proteger «Compra.md»",
            Box::new(|n| drop(n.proteger(&id, &[de("Compra.md")], true).unwrap())),
        ),
        // Las 20 que se recuerdan empiezan aquí.
        (
            "renombrar «Facturas» a «Recibos»",
            Box::new(|n| drop(n.renombrar(&id, &de("Facturas"), "Recibos").unwrap())),
        ),
        (
            "renombrar «Compra.md» a «COMPRA.md»",
            Box::new(|n| drop(n.renombrar(&id, &de("Compra.md"), "COMPRA.md").unwrap())),
        ),
        (
            "mover 2 elementos",
            Box::new(|n| {
                let v = [de("Suelto 2.md"), de("Suelto 3.md")];
                drop(n.mover(&id, &v, &de("Recibos/2025")).unwrap());
            }),
        ),
        (
            "mover «Recibos»",
            Box::new(|n| {
                drop(n.mover(&id, &[de("Recibos")], &de("Proyecto")).unwrap());
            }),
        ),
        (
            "crear la carpeta «Dentro»",
            Box::new(|n| drop(n.nueva_carpeta(&id, &de("Vacía"), "Dentro").unwrap())),
        ),
        (
            "enviar «plan.md» a la papelera",
            Box::new(|n| {
                apuntar("Proyecto/plan.md");
                drop(n.enviar_a_papelera(&id, &[de("Proyecto/plan.md")]).unwrap());
            }),
        ),
        (
            "enviar «Recibos» a la papelera",
            Box::new(|n| {
                apuntar("Proyecto/Recibos");
                drop(n.enviar_a_papelera(&id, &[de("Proyecto/Recibos")]).unwrap());
            }),
        ),
        (
            "enviar 2 elementos a la papelera",
            Box::new(|n| {
                apuntar("Fotos/monte.jpg");
                apuntar("Proyecto/datos");
                let v = [de("Fotos/monte.jpg"), de("Proyecto/datos")];
                drop(n.enviar_a_papelera(&id, &v).unwrap());
            }),
        ),
        (
            "restaurar «plan.md» de la papelera",
            Box::new(|n| {
                let p = n.papelera(&id).unwrap();
                let f = p.filas.iter().find(|f| f.nombre == "plan.md").unwrap();
                let v = n.restaurar_de_papelera(&id, &f.id).unwrap();
                assert!(v.numero.is_some());
            }),
        ),
        (
            "restaurar la versión 1 de «Notas.md»",
            Box::new(|n| {
                let v = n.restaurar(&id, &de("Notas.md"), 1).unwrap();
                assert_eq!((v.estado, v.version), ("hecha", Some(3)));
                assert!(v.numero.is_some());
            }),
        ),
        (
            "restaurar la versión 2 de «Notas.md»",
            Box::new(|n| {
                let v = n.restaurar_como_estaba(&id, &de("Notas.md"), ayer).unwrap();
                assert_eq!(v.estado, "hecha");
            }),
        ),
        (
            "añadir «nuevo.md»",
            Box::new(|n| poner(n, "", &["nuevo.md"], &[])),
        ),
        (
            "añadir 3 archivos",
            Box::new(|n| poner(n, &de("Vacía"), &["Viaje", "nuevo.md"], &[])),
        ),
        (
            "añadir «Tareas.md»",
            Box::new(|n| poner(n, "", &["texto/Tareas.md"], &["sustituir"])),
        ),
        (
            "añadir «playa.jpg»",
            Box::new(|n| {
                apuntar("Fotos/playa.jpg");
                poner(n, &de("Fotos"), &["foto/playa.jpg"], &["sustituir"]);
            }),
        ),
        (
            "añadir «Tareas (2).md»",
            Box::new(|n| poner(n, "", &["copia/Tareas.md"], &["conservar"])),
        ),
        (
            "renombrar «nuevo.md» a «Más nuevo.md»",
            Box::new(|n| drop(n.renombrar(&id, &de("nuevo.md"), "Más nuevo.md").unwrap())),
        ),
        (
            "quitar la protección de «COMPRA.md»",
            Box::new(|n| drop(n.proteger(&id, &[de("COMPRA.md")], false).unwrap())),
        ),
        (
            "proteger 2 elementos",
            Box::new(|n| {
                let v = [de("Fotos"), de("Tareas.md")];
                drop(n.proteger(&id, &v, true).unwrap());
            }),
        ),
        (
            "restaurar «Facturas (como estaba)»",
            Box::new(|n| {
                let f = conexion(&interna)
                    .query_row(
                        "SELECT lower(hex(file_id)) FROM entry_revs WHERE name = 'Facturas'",
                        [],
                        |f| f.get::<_, String>(0),
                    )
                    .unwrap();
                let antes = comun::info(n, &id).anadir.tandas;
                n.restaurar_carpeta_como_estaba(&id, &f, ayer, "Facturas (como estaba)")
                    .unwrap();
                esperar(Duration::from_secs(60), "la carpeta de ayer", || {
                    let a = comun::info(n, &id).anadir;
                    (a.tandas > antes && !a.en_curso).then_some(())
                });
                esperar_listo(n, &id, Duration::from_secs(60));
            }),
        ),
    ];
    assert_eq!(acciones.len(), MAXIMO_DESHACER + 4);
    let mut momentos: Vec<(FotoDisco, BTreeSet<String>)> = Vec::new();
    for (que, hacer) in &acciones {
        esperar_quieta(&n, &id);
        let (vivas, protegidas) = en_la_lista(&n, &id, &interna);
        let f = foto(&raiz);
        assert_eq!(vivas, f.keys().cloned().collect(), "antes de {que}");
        hacer(&n);
        assert_eq!(n.por_deshacer().unwrap().que, *que);
        momentos.push((f, protegidas));
    }
    esperar_quieta(&n, &id);
    let al_final = foto(&raiz);
    r.ok("renombrar, mover, crear, papelera, restaurar, añadir, sustituir, proteger y volver al pasado");
    r.ok("el menú dice cada una con sus palabras");

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.47: Ctrl+Z, 20 veces: el disco vuelve a cada momento, byte a byte");
    let versiones_antes: i64 = conexion(&interna)
        .query_row("SELECT count(*) FROM versions", [], |f| f.get(0))
        .unwrap();
    let mut tiempos = Vec::new();
    for i in (4..acciones.len()).rev() {
        let (que, _) = &acciones[i];
        assert_eq!(n.por_deshacer().unwrap().que, *que);
        // Lo añadido vuelve a la papelera del sistema: se saca al terminar.
        for ruta in foto(&raiz)
            .keys()
            .filter(|x| !momentos[i].0.contains_key(*x))
        {
            apuntar(ruta);
        }
        apuntar("Fotos/playa.jpg");
        let (seq, entradas) = (seq_de(&interna), comun::entradas_del_registro(&interna));
        let t = Instant::now();
        let v = n
            .deshacer()
            .unwrap_or_else(|e| panic!("{que}: {e}"))
            .unwrap();
        tiempos.push(t.elapsed());
        assert!(!v.aviso.is_empty() && !v.deshacer);
        esperar_quieta(&n, &id);
        let hay = foto(&raiz);
        assert_eq!(hay, momentos[i].0, "al deshacer «{que}»");
        let (vivas, protegidas) = en_la_lista(&n, &id, &interna);
        assert_eq!(vivas, hay.keys().cloned().collect(), "{que}");
        assert_eq!(protegidas, momentos[i].1, "{que}: lo protegido");
        assert!(seq_de(&interna) > seq, "{que}: es un cambio nuevo");
        assert!(comun::entradas_del_registro(&interna) > entradas, "{que}");
        println!("       {:>2}. {que} → {}", 24 - i, v.aviso);
    }
    assert_eq!(n.por_deshacer(), None);
    assert!(
        n.deshacer().unwrap().is_none(),
        "las 4 primeras ya no están"
    );
    assert_eq!(foto(&raiz), momentos[4].0);
    assert_ne!(foto(&raiz), al_final);
    tiempos.sort_unstable();
    r.dato("la que más tarda", segundos(*tiempos.last().unwrap()));
    let despues: i64 = conexion(&interna)
        .query_row("SELECT count(*) FROM versions", [], |f| f.get(0))
        .unwrap();
    assert!(despues >= versiones_antes, "no se borra historia");
    let v = versiones(&interna, &id_notas);
    assert_eq!(v.len(), 6, "Notas.md: 1, 2 y cuatro restauraciones");
    assert_eq!(v[5].huella, v[1].huella);
    registro_correcto(&n, &id);
    r.ok("20 deshechas y ninguna más; todas las versiones siguen y el registro es correcto");

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.47: si algo ha cambiado después, no toca nada y dice por qué");
    let no = |n: &Nucleo, debe: &str| {
        esperar_quieta(n, &id);
        let antes = foto(&raiz);
        let e = n.deshacer().unwrap_err();
        assert_eq!(e, debe);
        assert_eq!(foto(&raiz), antes, "no se ha tocado nada");
        r.ok(&format!("«{e}»"));
    };
    let visto = |n: &Nucleo, ruta: &str| {
        esperar(Duration::from_secs(60), ruta, || id_de(&interna, ruta));
        esperar_quieta(n, &id);
    };
    // Una acción que sí se puede, debajo de todas: al final sigue ahí.
    n.renombrar(&id, &de("Suelto 2.md"), "Abajo.md").unwrap();
    n.renombrar(&id, &de("Tareas.md"), "Pendiente.md").unwrap();
    std::fs::rename(raiz.join("Pendiente.md"), raiz.join("Hecho.md")).unwrap();
    visto(&n, "Hecho.md");
    no(
        &n,
        "«Pendiente.md» ya no está donde se dejó: después se ha movido o ha cambiado de nombre.",
    );
    n.renombrar(&id, &de("Hecho.md"), "Tareas.md").unwrap();
    escribir(&raiz.join("Hecho.md"), b"otro con el nombre de antes\n");
    visto(&n, "Hecho.md");
    let e = n.deshacer().unwrap_err();
    assert!(e.contains("Hecho.md"), "{e}");
    assert!(raiz.join("Tareas.md").is_file());
    r.ok(&format!("«{e}»"));
    n.mover(&id, &[de("Tareas.md")], &de("Vacía")).unwrap();
    std::fs::remove_file(raiz.join("Vacía/Tareas.md")).unwrap();
    esperar(Duration::from_secs(60), "el borrado", || {
        id_de(&interna, "Vacía/Tareas.md").is_none().then_some(())
    });
    no(
        &n,
        "«Tareas.md» ya no está: después se ha borrado o enviado a la papelera.",
    );
    poner(&n, "", &["nuevo.md"], &[]);
    escribir(&raiz.join("nuevo.md"), b"ya lo he cambiado\n");
    esperar(Duration::from_secs(60), "su versión 2", || {
        (cuantas_versiones(&interna, &de("nuevo.md")) == 2).then_some(())
    });
    no(
        &n,
        "«nuevo.md» ha cambiado después. Si no lo quieres, envíalo a la papelera.",
    );
    poner(&n, "", &["Viaje"], &[]);
    escribir(&raiz.join("Viaje/dia 2.md"), b"dos\n");
    visto(&n, "Viaje/dia 2.md");
    no(
        &n,
        "«Viaje» ha cambiado después. Si no lo quieres, envíalo a la papelera.",
    );
    let v = n.restaurar(&id, &id_notas, 1).unwrap();
    assert_eq!(v.version, Some(7));
    // Sin esperar a que la app lo vea: el disco manda.
    escribir(&raiz.join("Notas.md"), b"editado justo ahora\n");
    let e = n.deshacer().unwrap_err();
    assert_eq!(
        e,
        "«Notas.md» ha cambiado después. Las versiones de antes están en su historial."
    );
    assert_eq!(
        std::fs::read(raiz.join("Notas.md")).unwrap(),
        b"editado justo ahora\n"
    );
    r.ok(&format!("editado hace un instante: «{e}»"));
    let id_luz = de("Facturas/luz.md");
    apuntar("Facturas/luz.md");
    n.enviar_a_papelera(&id, std::slice::from_ref(&id_luz))
        .unwrap();
    // Restaurado, y olvidado lo de restaurar: queda lo de enviarlo.
    n.restaurar_de_papelera(&id, &id_luz).unwrap();
    n.renombrar(&id, &id_luz, "gas.md").unwrap();
    std::fs::rename(raiz.join("Facturas/gas.md"), raiz.join("Facturas/luz.md")).unwrap();
    visto(&n, "Facturas/luz.md");
    n.deshacer().unwrap_err();
    apuntar("Facturas/luz.md");
    n.deshacer().unwrap().unwrap();
    n.deshacer().unwrap().unwrap();
    assert!(raiz.join("Facturas/luz.md").is_file());
    r.ok("la de debajo de una que no se puede se deshace igual");

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.47: lo editado después de renombrar vuelve a su nombre, con lo editado");
    esperar_quieta(&n, &id);
    let id_agua = de("Facturas/agua.md");
    n.renombrar(&id, &id_agua, "Agua 2026.md").unwrap();
    escribir(&raiz.join("Facturas/Agua 2026.md"), b"con lo de hoy\n");
    esperar(Duration::from_secs(60), "su versión 2", || {
        (cuantas_versiones(&interna, &id_agua) == 2).then_some(())
    });
    n.deshacer().unwrap().unwrap();
    assert_eq!(
        std::fs::read(raiz.join("Facturas/agua.md")).unwrap(),
        b"con lo de hoy\n"
    );
    assert!(!raiz.join("Facturas/Agua 2026.md").exists());
    assert_eq!(de("Facturas/agua.md"), id_agua);
    r.ok("«agua.md», con sus dos versiones");
    // El botón de una notificación, solo si es la última.
    let a = n.renombrar(&id, &id_agua, "a.md").unwrap().numero.unwrap();
    let c = n.renombrar(&id, &id_agua, "c.md").unwrap().numero.unwrap();
    assert_eq!(
        n.deshacer_la(a).unwrap_err(),
        "Después has hecho otra cosa: antes hay que deshacer renombrar «a.md» a «c.md»."
    );
    assert!(raiz.join("Facturas/c.md").is_file());
    n.deshacer_la(c).unwrap().unwrap();
    n.deshacer_la(a).unwrap().unwrap();
    assert!(raiz.join("Facturas/agua.md").is_file());
    assert_eq!(
        n.deshacer_la(a).unwrap_err(),
        "Eso ya no se puede deshacer desde aquí."
    );
    r.ok("el «Deshacer» de una notificación deshace esa acción, y no otra");
    if cfg!(windows) {
        n.renombrar(&id, &id_agua, "abierto.md").unwrap();
        let abierto = {
            #[cfg(windows)]
            {
                use std::os::windows::fs::OpenOptionsExt;
                std::fs::OpenOptions::new()
                    .read(true)
                    .share_mode(1)
                    .open(raiz.join("Facturas/abierto.md"))
                    .unwrap()
            }
            #[cfg(not(windows))]
            std::fs::File::open(raiz.join("Facturas/abierto.md")).unwrap()
        };
        let e = n.deshacer().unwrap_err();
        assert!(e.contains("Otro programa lo tiene abierto"), "{e}");
        assert!(raiz.join("Facturas/abierto.md").is_file());
        drop(abierto);
        n.deshacer().unwrap().unwrap();
        assert!(raiz.join("Facturas/agua.md").is_file());
        r.ok("abierto en otro programa: lo dice, y al cerrarlo se puede deshacer");
    } else {
        println!("     ▲▲▲ SALTADO ▲▲▲ abierto en otro programa: solo Windows lo impide");
    }
    assert_eq!(
        n.por_deshacer().unwrap().que,
        "renombrar «Suelto 2.md» a «Abajo.md»"
    );
    n.deshacer().unwrap().unwrap();
    assert!(raiz.join("Suelto 2.md").is_file());
    n.renombrar(&id, &de("Suelto 2.md"), "Otra vez.md").unwrap();
    drop(n);
    n = b.arrancar();
    esperar_listo(&n, &id, Duration::from_secs(120));
    assert_eq!(n.por_deshacer(), None, "solo lo de esta sesión");
    r.ok("al cerrar la app se olvida: es lo de esta sesión");

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.48: lo que dice el icono, y lo que se pregunta al salir");
    esperar_quieta(&n, &id);
    let i = icono(&n.espacios(), false);
    assert_eq!(
        (i.estado, i.texto.as_str()),
        (EstadoIcono::Normal, "Atmosphere")
    );
    assert!(n.a_medias().is_empty(), "{:?}", n.a_medias());
    let e = icono(&n.espacios(), true);
    assert_eq!(e.estado, EstadoIcono::Atencion);
    let grande = b.dir.ruta().join("Grande");
    for k in 0..3000 {
        escribir(
            &grande.join(format!("c{}/f{k}.txt", k / 100)),
            &texto_integro("x", 200, k),
        );
    }
    let c = n.comprobar_carpeta(&grande).unwrap();
    assert!(c.se_puede, "{:?}", c.motivos);
    let g = n.crear_carpeta_compartida("Grande").unwrap();
    b.internas
        .lock()
        .unwrap()
        .push(atmosphere_core::espacio::carpeta_interna(
            &b.raiz_del_disco,
            &atmosphere_core::espacio::id_de_hex(&g.id).unwrap(),
        ));
    let mut visto_tarea = None;
    let t = Instant::now();
    while visto_tarea.is_none() && t.elapsed() < Duration::from_secs(60) {
        let i = icono(&n.espacios(), false);
        if i.estado == EstadoIcono::Tarea {
            let m = n.a_medias();
            if !m.is_empty() {
                visto_tarea = Some((i.texto, m));
            }
        }
    }
    let (texto, a_medias) = visto_tarea.expect("mientras la lee y la prepara");
    assert!(texto.contains("«Grande»"), "{texto}");
    assert!(a_medias[0].contains("«Grande»"), "{a_medias:?}");
    esperar_listo(&n, &g.id, Duration::from_secs(600));
    esperar_quieta(&n, &g.id);
    assert_eq!(icono(&n.espacios(), false).estado, EstadoIcono::Normal);
    r.ok(&format!("tranquilo, «{texto}» y otra vez tranquilo"));
    for k in 0..150 {
        std::fs::remove_file(grande.join(format!("c{}/f{k}.txt", k / 100))).unwrap();
    }
    let (i, _) = esperar(Duration::from_secs(60), "el icono avisa del freno", || {
        let i = icono(&n.espacios(), false);
        (i.estado == EstadoIcono::Atencion).then_some(i)
    });
    assert_eq!(i.texto, "Atmosphere: el freno de seguridad ha saltado");
    let p = n.aprobaciones().pendientes;
    n.aceptar_freno(&g.id, p[0].evento).unwrap();
    r.ok("al borrar 150 archivos, llama la atención");
    n.dejar_de_compartir(&g.id).unwrap();

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.48: abrir con el equipo, en el registro de Windows");
    let prueba = format!("Atmosphere-prueba-{}", std::process::id());
    if cfg!(windows) {
        let estado = || n.segundo_plano(&prueba).unwrap().arranque;
        assert_eq!(estado(), "apagado", "de fábrica, no se abre sola");
        n.poner_arranque(&prueba, true).unwrap();
        let hay = arranque::estado(&prueba);
        let vista = estado();
        // La app cambia de sitio: la orden apunta a donde está ahora.
        arranque::activar(&prueba, Path::new(r"C:\no existe\atmosphere.exe")).unwrap();
        n.arranque_al_dia(&prueba);
        let movida = arranque::estado(&prueba);
        n.poner_arranque(&prueba, false).unwrap();
        let exe = std::env::current_exe().unwrap();
        let debe = Estado::Activado(format!("\"{}\" --segundo-plano", exe.display()));
        assert_eq!(hay.unwrap(), debe);
        assert_eq!(movida.unwrap(), debe);
        assert_eq!(vista, "activado");
        assert_eq!(estado(), "apagado");
        r.ok("se pone, se corrige si la app cambia de sitio y se quita");
    } else {
        assert_eq!(n.segundo_plano(&prueba).unwrap().arranque, "no_hay");
        println!("     ▲▲▲ SALTADO ▲▲▲ abrir con el equipo: de momento, solo en Windows");
    }

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    let s = n.segundo_plano(&prueba).unwrap();
    assert!(
        s.seguir && !s.explicado,
        "de fábrica, sigue y no se ha dicho"
    );
    drop(n);
    r.paso("HU-1.48: la app de verdad: la primera vez que se cierra la ventana, pregunta");
    let exe = compilar_la_app();
    r.dato("la app", exe.display());
    println!("     OJO: ahora se abren y se cierran solas ventanas de Atmosphere; no las toques");
    let mut app = lanzar(&exe, &b, &[]);
    let pid = app.0.id();
    // Sin saber si hay ventana, lo que la necesita se salta.
    let con_ventana = {
        let t = Instant::now();
        loop {
            match ventana("hay", pid) {
                Some(true) => break true,
                Some(false) if t.elapsed() < Duration::from_secs(60) => {}
                Some(false) => panic!("la ventana no sale"),
                None => break false,
            }
            assert!(app.viva(), "la app ha terminado: mira app.txt");
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    let cerrar_del_todo = |app: &mut App| {
        let mut c = lanzar(&exe, &b, &["--cerrar"]);
        assert_eq!(c.termina(Duration::from_secs(90)).0, 0);
        let (codigo, t) = app.termina(Duration::from_secs(5));
        assert_eq!(codigo, 0);
        assert_eq!(
            Lector::abrir(&interna).unwrap().sin_cubrir().unwrap(),
            None,
            "el último punto de control, firmado al cerrar"
        );
        t
    };
    if con_ventana {
        std::thread::sleep(Duration::from_secs(3));
        assert_eq!(ventana("cerrar", pid), Some(true));
        std::thread::sleep(Duration::from_secs(3));
        assert!(app.viva());
        assert_eq!(ventana("hay", pid), Some(true), "pregunta, y no se va");
        r.ok("la ventana sigue ahí, con la explicación");
    } else {
        println!("     ▲▲▲ SALTADO ▲▲▲ aquí no hay con qué mirar la ventana");
    }
    cerrar_del_todo(&mut app);
    r.ok("cerrada del todo desde fuera (--cerrar): termina en orden, con todo firmado");
    let n = b.arrancar();
    assert!(!n.segundo_plano(&prueba).unwrap().explicado, "no contestó");
    n.segundo_plano_explicado().unwrap();
    drop(n);

    // 9 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.48: con la ventana cerrada sigue guardando versiones, y hay una sola");
    let id_plan = de("Proyecto/plan.md");
    let guardar_otra = |k: u64| {
        let antes = cuantas_versiones(&interna, &id_plan);
        let datos = texto_integro("plan", 50, k);
        escribir(&raiz.join("Proyecto/plan.md"), &datos);
        let debe = Some(*blake3::hash(&datos).as_bytes());
        let t = Instant::now();
        loop {
            let v = versiones(&interna, &id_plan);
            let ultima = v.last().unwrap();
            if v.len() > antes && ultima.huella == debe && ultima.conservada {
                assert_eq!(v.len(), antes + 1, "una sola versión nueva");
                return t.elapsed();
            }
            assert!(
                t.elapsed() < Duration::from_secs(60),
                "{antes} antes: {v:?}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    };
    if con_ventana {
        let mut app = lanzar(&exe, &b, &[]);
        let pid = app.0.id();
        esperar_ventana(&mut app, true);
        std::thread::sleep(Duration::from_secs(4));
        let con = memoria(pid);
        assert_eq!(ventana("cerrar", pid), Some(true));
        let t = esperar_ventana(&mut app, false);
        std::thread::sleep(Duration::from_secs(4));
        assert!(app.viva(), "sigue");
        r.ok(&format!(
            "la ventana se quita a los {} y la app sigue",
            segundos(t)
        ));
        if let (Some(a), Some(b)) = (con, memoria(pid)) {
            r.dato("memoria", format!("{a} MB con ventana, {b} MB sin ella"));
        }
        let t = guardar_otra(101);
        assert_eq!(ventana("hay", pid), Some(false));
        r.ok(&format!(
            "un texto cambiado: su versión, a los {}",
            segundos(t)
        ));
        let mut otra = lanzar(&exe, &b, &[]);
        let (codigo, t) = otra.termina(Duration::from_secs(20));
        assert_eq!(codigo, 0);
        esperar_ventana(&mut app, true);
        r.ok(&format!(
            "abierta otra vez: la segunda se va a los {} y sale la ventana de la primera",
            segundos(t)
        ));
        let mut otra = lanzar(&exe, &b, &["--segundo-plano"]);
        assert_eq!(otra.termina(Duration::from_secs(20)).0, 0);
        assert!(app.viva());
        std::thread::sleep(Duration::from_secs(3));
        assert_eq!(ventana("cerrar", pid), Some(true));
        esperar_ventana(&mut app, false);
        guardar_otra(103);
        let t = cerrar_del_todo(&mut app);
        r.ok(&format!(
            "y otra vez cerrada, sigue; salir tarda {}",
            segundos(t)
        ));
    } else {
        println!("     ▲▲▲ SALTADO ▲▲▲ cerrar y volver a abrir la ventana");
    }

    // 10 ────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.48: abierta con el equipo, sin ventana; y con el segundo plano apagado");
    let mut app = lanzar(&exe, &b, &[arranque::SIN_VENTANA]);
    let pid = app.0.id();
    std::thread::sleep(Duration::from_secs(6));
    assert!(app.viva(), "mira app.txt");
    if con_ventana {
        assert_eq!(ventana("hay", pid), Some(false));
    }
    let t = guardar_otra(105);
    cerrar_del_todo(&mut app);
    r.ok(&format!(
        "sin ventana, guarda la versión a los {}",
        segundos(t)
    ));
    let mut c = lanzar(&exe, &b, &["--cerrar"]);
    assert_eq!(c.termina(Duration::from_secs(20)).0, 0);
    r.ok("sin ninguna abierta, --cerrar no hace nada");
    let n = b.arrancar();
    n.poner_segundo_plano(false).unwrap();
    assert!(!n.segundo_plano(&prueba).unwrap().seguir);
    drop(n);
    if con_ventana {
        let mut app = lanzar(&exe, &b, &[]);
        esperar_ventana(&mut app, true);
        // Que termine de mirar lo que cambió con la app cerrada: si no, preguntaría.
        std::thread::sleep(Duration::from_secs(10));
        assert_eq!(ventana("cerrar", app.0.id()), Some(true));
        let (codigo, t) = app.termina(Duration::from_secs(60));
        assert_eq!(codigo, 0);
        r.ok(&format!(
            "con el segundo plano apagado, cerrar la ventana cierra la app en {}",
            segundos(t)
        ));
    }

    // 11 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Al final: la lista igual que el disco y el registro correcto");
    let n = b.arrancar();
    esperar_listo(&n, &id, Duration::from_secs(120));
    esperar_quieta(&n, &id);
    let (c, _) = comprobar(&n, &id);
    assert!(c.correcta, "{c:?}");
    registro_correcto(&n, &id);
    assert_eq!(
        en_la_lista(&n, &id, &interna).0,
        foto(&raiz).keys().cloned().collect()
    );
    r.ok("sin diferencias");
    drop(n);
    r.fin();
}
