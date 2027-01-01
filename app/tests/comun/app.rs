//! La app de verdad, compilada para depuración y abierta en su proceso: la usan las baterías S
//! y T (segundo plano e inactividad).

use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use super::{esperar, Bateria};

/// La app abierta en su proceso; si la prueba falla, se mata.
pub struct App(pub Child);

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl App {
    pub fn viva(&mut self) -> bool {
        self.0.try_wait().unwrap().is_none()
    }

    /// Espera a que termine sola y da su código.
    pub fn termina(&mut self, limite: Duration) -> (i32, Duration) {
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
pub fn compilar_la_app() -> PathBuf {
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

pub fn lanzar(exe: &Path, b: &Bateria, args: &[&str]) -> App {
    lanzar_con(exe, b, args, &[])
}

/// Con más variables de entorno.
pub fn lanzar_con(exe: &Path, b: &Bateria, args: &[&str], mas: &[(&str, &Path)]) -> App {
    let registro = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(b.dir.ruta().join("app.txt"))
        .unwrap();
    let mut c = Command::new(exe);
    c.args(args)
        .envs(mas.iter().copied())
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
pub fn ventana(que: &str, pid: u32) -> Option<bool> {
    Some(match que {
        "hay" => ventanas::hay(pid),
        _ => ventanas::cerrar(pid),
    })
}

/// En Linux, un programa aparte: `ATM_VENTANA hay|cerrar <pid>`.
#[cfg(not(windows))]
pub fn ventana(que: &str, pid: u32) -> Option<bool> {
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

pub fn esperar_ventana(app: &mut App, debe: bool) -> Duration {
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
pub fn memoria(pid: u32) -> Option<u64> {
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
