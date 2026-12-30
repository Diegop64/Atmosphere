//! Batería de integración del set Q de la fase 1 (`D-74`, `D-92`, `D-93`): aguantar una
//! avalancha de cambios y abrir archivos desde la app.
//!
//! - **HU-1.44**: 50 000 archivos (1 GB) copiados de golpe en una carpeta compartida están
//!   todos en la lista en menos de 3 minutos desde que termina la copia; mientras tanto, lo que
//!   pide la ventana (carpetas, listas, historial, detalles) responde en menos de 1 s (p95) y
//!   se puede renombrar; se ve el avance; más de 200 000 avisos seguidos acaban con la lista
//!   igual que el disco, sin esperar a la lectura periódica (ahí los tiempos se enseñan, pero
//!   solo falla una pausa de 10 s o más); una carpeta con 20 000 fotos sueltas; el proceso muere a mitad y al abrir no falta ni sobra nada.
//! - **HU-1.53**: «Abrir» lanza el archivo real, con nombres con comas, tildes y espacios, sin
//!   copias en ninguna parte; lo que guarda el programa es una versión nueva; «Mostrar en el
//!   Explorador» deja seleccionado justo ese archivo; un archivo grande sin copia previa avisa
//!   la primera vez (A-02).
//!
//! **Sin atajos:** la app es la de verdad (identidad en el chip), con su vigilancia, y lo que
//! dice se contrasta con el disco y con SQL propio. Abrir y mostrar se comprueban de verdad en
//! Windows (un `.cmd` que deja su marca y las ventanas del Explorador, que se cierran al
//! acabar). La ventana de la app se revisa a mano.
//!
//! ```text
//! .\pruebas -Suave -Completas 1q
//! cargo test --release -p atmosphere-app --test fase1_set_q -- --ignored --nocapture --test-threads=1
//! ```
//!
//! `ATM_SET_Q_ARCHIVOS` cambia el tamaño de la avalancha (50 000).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::too_many_lines)]

mod comun;

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use atmosphere_app::nucleo::{ComoAbrir, Nucleo};
use comun::{
    comprobar, conexion, escribir, esperar, esperar_listo, esperar_quieta, huella, id_de, info,
    lista_viva, morir_en, registro_correcto, segundos, soy_hijo, temporales_en, texto_integro,
    verificar_aparte, versiones, Bateria, Hijo, Relato,
};

const TRES_MINUTOS: Duration = Duration::from_secs(180);

// ── Los archivos ────────────────────────────────────────────────────────────────────────

/// El archivo `k` de la avalancha: 6 de cada 10 son textos; los demás, documentos y fotos.
fn ruta_de(k: usize) -> String {
    let c = k / 100;
    let ext = match k % 10 {
        0..=5 => "txt",
        6 | 7 => "bin",
        8 => "pdf",
        _ => "jpg",
    };
    format!("zip/m{:02}/c{c:03}/a{k:05}.{ext}", c / 25)
}

/// Texto íntegro o, si no es texto, bytes que solo escribe esta prueba.
fn contenido(k: usize, bytes: usize) -> Vec<u8> {
    if k % 10 < 6 {
        return texto_integro(&format!("a{k}"), bytes / 32, k as u64);
    }
    let mut v: Vec<u8> = match k % 10 {
        8 => b"%PDF-1.7\n%".to_vec(),
        9 => vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0],
        _ => vec![0, 1, 2, 3, 0xFE],
    };
    let mut x = (k as u64) << 17 | 1;
    while v.len() < bytes {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        v.extend_from_slice(&x.to_le_bytes());
    }
    v
}

/// Copia los archivos `de..a` como los deja un programa que descomprime: con su fecha de antes.
/// Devuelve los bytes y las huellas de lo que no es texto.
fn descomprimir(raiz: &Path, de: usize, a: usize, medio: usize) -> (u64, HashSet<[u8; 32]>) {
    let mut total = 0;
    let mut conocidos = HashSet::new();
    let mut hechas = HashSet::new();
    let vieja = SystemTime::now() - Duration::from_secs(40 * 86_400);
    for k in de..a {
        let p = raiz.join(ruta_de(k));
        if hechas.insert(p.parent().unwrap().to_path_buf()) {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        }
        let d = contenido(k, medio / 2 + (k * 7919) % medio);
        if k % 10 >= 6 {
            conocidos.insert(huella(&d));
        }
        total += d.len() as u64;
        std::fs::write(&p, &d).unwrap();
        std::fs::File::options()
            .write(true)
            .open(&p)
            .and_then(|f| f.set_modified(vieja + Duration::from_secs(k as u64)))
            .unwrap();
    }
    (total, conocidos)
}

/// En Windows, el antivirus puede tener cogido un instante lo que se acaba de escribir: se
/// insiste unos segundos, como hace cualquier programa.
fn insistir(que: impl Fn() -> std::io::Result<()>) {
    let t = Instant::now();
    while let Err(e) = que() {
        assert!(t.elapsed() < Duration::from_secs(10), "{e}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn ms(d: Duration) -> String {
    format!("{:.1} ms", d.as_secs_f64() * 1000.0)
}

// ── Lo que espera la ventana ────────────────────────────────────────────────────────────

/// Lo que ya es una «pausa de varios segundos» (HU-1.44).
const PAUSA: Duration = Duration::from_secs(2);
/// Lo que tiene que tardar en responder la ventana, casi siempre (p95).
const RESPONDE: Duration = Duration::from_secs(1);
/// Con más de 100 000 cambios seguidos el disco del PC no da más: crear un archivo sin la app
/// llega a 2,3 s y renombrarlo a 1,9 s. Desde aquí ya no es el disco: el fallo que se encontró
/// el 28 de diciembre paraba la ventana de 25 a 37 s.
const PARADA: Duration = Duration::from_secs(10);

/// La hora UTC, para casar una pausa con el registro de sucesos de Windows.
fn hora() -> String {
    let s = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        % 86_400;
    format!("{:02}:{:02}:{:02} UTC", s / 3600, s / 60 % 60, s % 60)
}

/// Lo que tarda el equipo por su cuenta, sin pasar por la app: dormir 20 ms, y escribir,
/// forzar al disco y leer un archivo pequeño aparte. No perdona ninguna pausa de la app: dice si
/// en ese momento también esperaba lo demás.
fn testigos<'s>(
    s: &'s std::thread::Scope<'s, '_>,
    fin: &'s AtomicBool,
    aparte: &Path,
) -> Vec<std::thread::ScopedJoinHandle<'s, Tiempos>> {
    let bucle = move |que: &'static str, f: Box<dyn Fn() + Send>| {
        s.spawn(move || {
            let mut t = Tiempos::default();
            while !fin.load(Ordering::SeqCst) {
                t.medir(que, &f);
                std::thread::sleep(Duration::from_millis(200));
            }
            t
        })
    };
    std::fs::create_dir_all(aparte).unwrap();
    let (e, l) = (aparte.join("escribir.bin"), aparte.join("leer.bin"));
    std::fs::write(&l, [7u8; 4096]).unwrap();
    vec![
        bucle(
            "sin la app: dormir 20 ms",
            Box::new(|| std::thread::sleep(Duration::from_millis(20))),
        ),
        bucle(
            "sin la app: abrir y leer",
            Box::new(move || drop(std::fs::read(&l))),
        ),
        bucle(
            "sin la app: escribir",
            Box::new(move || {
                use std::io::Write;
                if let Ok(mut f) = std::fs::File::create(&e) {
                    let _ = f.write_all(&[7u8; 4096]);
                    let _ = f.sync_data();
                }
            }),
        ),
    ]
}

/// Los tiempos de cada cosa que pide la ventana.
#[derive(Default)]
struct Tiempos(BTreeMap<&'static str, Vec<Duration>>);

impl Tiempos {
    fn medir<T>(&mut self, que: &'static str, f: impl FnOnce() -> T) -> T {
        let t = Instant::now();
        let r = f();
        let d = t.elapsed();
        if d >= PAUSA {
            println!("     ▲ {} · «{que}» ha tardado {}", hora(), segundos(d));
        }
        self.0.entry(que).or_default().push(d);
        r
    }

    fn juntar(&mut self, o: Tiempos) {
        for (k, v) in o.0 {
            self.0.entry(k).or_default().extend(v);
        }
    }

    /// Imprime la tabla y exige p95 < 1 s en todo y ninguna pausa de varios segundos (HU-1.44).
    /// Devuelve lo que no cumple: la batería sigue, para ver el resto, y falla al final.
    /// Enseña los tiempos y devuelve los que no cumplen: el p95, si se pide, y la pausa más
    /// larga.
    fn exigir(&mut self, responde: Option<Duration>, pausa: Duration) -> Vec<String> {
        println!("     │ lo que pide la ventana   │ veces │  mediana  │    p95    │   máximo  │");
        for (que, v) in &mut self.0 {
            v.sort();
            let en = |parte: usize| v[(v.len() - 1) * parte / 100];
            println!(
                "     │ {que:<24} │ {:>5} │ {:>9} │ {:>9} │ {:>9} │",
                v.len(),
                ms(en(50)),
                ms(en(95)),
                ms(en(100))
            );
        }
        // Todo lo que no cumple, junto: con el primero solo no se ve qué pasa.
        let mut mal = Vec::new();
        for (que, v) in self.0.iter().filter(|x| !x.0.starts_with("sin la app")) {
            let p95 = v[(v.len() - 1) * 95 / 100];
            if responde.is_some_and(|r| p95 >= r) {
                mal.push(format!("«{que}»: p95 de {}", segundos(p95)));
            }
            let max = v[v.len() - 1];
            if max >= pausa {
                mal.push(format!("«{que}»: una pausa de {}", segundos(max)));
            }
        }
        for m in &mal {
            println!("     ▲▲▲ NO CUMPLE ▲▲▲ {m}");
        }
        mal
    }
}

/// Hace lo que haría alguien usando la app mientras dure `obra`: cada 100 ms, lo que la
/// ventana pide al refrescarse y al abrir el historial de otro archivo; cada 1,5 s, un
/// renombrado.
fn usando_la_app<T>(
    n: &Nucleo,
    id: &str,
    interna: &Path,
    tiempos: &mut Tiempos,
    obra: impl FnOnce() -> T,
) -> T {
    let docs = id_de(interna, "docs").unwrap();
    let uno = id_de(interna, "docs/d000.txt").unwrap();
    let otro = lista_viva(interna)
        .into_iter()
        .find(|(r, _)| r.starts_with("docs/movil"))
        .map(|(r, _)| id_de(interna, &r).unwrap())
        .unwrap();
    let fin = AtomicBool::new(false);
    std::thread::scope(|s| {
        let lector = s.spawn(|| {
            let mut t = Tiempos::default();
            let mut k = 0usize;
            while !fin.load(Ordering::SeqCst) {
                k += 1;
                t.medir("carpetas compartidas", || n.espacios());
                t.medir("abrir otra carpeta", || {
                    n.listar(id, &docs, "nombre", false, 0, 200).unwrap()
                });
                t.medir("historial de un archivo", || n.historial(id, &uno).unwrap());
                t.medir("detalles de un archivo", || n.detalle(id, &uno).unwrap());
                if let Some(c) = id_de(interna, &format!("zip/m00/c{:03}", k % 20)) {
                    t.medir("carpeta que se llena", || {
                        n.listar(id, &c, "nombre", false, 0, 200).unwrap()
                    });
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            t
        });
        let mano = s.spawn(|| {
            let mut t = Tiempos::default();
            let mut k = 0;
            while !fin.load(Ordering::SeqCst) {
                k += 1;
                t.medir("renombrar un archivo", || {
                    n.renombrar(id, &otro, &format!("movil {k}.txt")).unwrap()
                });
                std::thread::sleep(Duration::from_millis(1500));
            }
            t
        });
        let aparte = interna.parent().unwrap().parent().unwrap().join("testigo");
        let testigos = testigos(s, &fin, &aparte);
        // Si la obra falla, los otros hilos tienen que acabar igual.
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(obra));
        fin.store(true, Ordering::SeqCst);
        tiempos.juntar(lector.join().unwrap());
        tiempos.juntar(mano.join().unwrap());
        for t in testigos {
            tiempos.juntar(t.join().unwrap());
        }
        r.unwrap_or_else(|e| std::panic::resume_unwind(e))
    })
}

fn uno(interna: &Path, sql: &str) -> i64 {
    conexion(interna).query_row(sql, [], |f| f.get(0)).unwrap()
}

/// Ninguna entrada va por delante de la revisión de la carpeta, y cada una entró una vez.
fn revisiones_correctas(interna: &Path) {
    assert_eq!(
        uno(
            interna,
            "SELECT count(*) FROM entries WHERE created_seq > (SELECT seq FROM space)
                                             OR changed_seq > (SELECT seq FROM space)"
        ),
        0
    );
    assert_eq!(
        uno(
            interna,
            "SELECT count(*) FROM (SELECT 1 FROM entries WHERE deleted = 0
                                    GROUP BY parent_id, name HAVING count(*) > 1)"
        ),
        0
    );
}

/// El hijo: abre la app con cambios por recoger y muere donde toque.
#[test]
fn hijo_set_q() {
    let Some((h, obra)) = soy_hijo() else { return };
    if let Some(ms) = obra.strip_prefix("a ciegas ") {
        let ms: u64 = ms.parse().unwrap();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(ms));
            eprintln!("[fallos] el proceso muere a propósito en «a ciegas»");
            std::process::abort();
        });
    }
    let t = Instant::now();
    let n = Nucleo::arrancar_en(&h.datos, &h.clave);
    eprintln!("{} · app abierta en {}", hora(), segundos(t.elapsed()));
    // Si no muere donde debe, que se vea en qué andaba.
    for _ in 0..20 {
        std::thread::sleep(Duration::from_secs(15));
        let i = n.espacios();
        eprintln!(
            "{} · error: {:?}; {:?}",
            hora(),
            n.error(),
            i.iter()
                .map(|i| (
                    i.estado,
                    &i.error,
                    i.archivos,
                    i.por_preparar,
                    &i.vigilancia
                ))
                .collect::<Vec<_>>()
        );
    }
    panic!("el hijo tenía que morir antes de llegar aquí");
}

// ── Abrir y mostrar, en Windows ─────────────────────────────────────────────────────────

/// Un `.cmd` que deja una marca a su lado y escribe en un texto, como un programa que lo
/// edita. Lo que lance «Abrir» tiene que ser este mismo archivo, en su sitio.
#[cfg(windows)]
const PROGRAMA: &[u8] = b"@copy /y nul \"%~dpn0.abierto\" >nul\r\n@if exist \"%~dpn0.txt\" echo una linea mas>>\"%~dpn0.txt\"\r\n@exit /b 0\r\n";

/// Los manejadores (archivos, hilos, eventos…) que tiene abiertos este proceso, según Windows.
#[cfg(windows)]
fn manejadores() -> i64 {
    use atmosphere_platform::sistema::{programa_de_windows, POWERSHELL};
    let s = std::process::Command::new(programa_de_windows(POWERSHELL).unwrap())
        .args(["-NoProfile", "-NonInteractive", "-Command"])
        .arg(format!(
            "(Get-Process -Id {}).HandleCount",
            std::process::id()
        ))
        .output()
        .unwrap();
    String::from_utf8_lossy(&s.stdout).trim().parse().unwrap()
}

/// Si hay una ventana del Explorador en la carpeta de `ruta` con `ruta` seleccionada; si la
/// hay, la cierra. Lo pregunta PowerShell al propio Explorador.
#[cfg(windows)]
fn seleccionado_en_el_explorador(ruta: &Path) -> bool {
    use atmosphere_platform::sistema::{programa_de_windows, POWERSHELL};
    let guion = r"$ErrorActionPreference = 'SilentlyContinue'
foreach ($v in @((New-Object -ComObject Shell.Application).Windows())) {
  $s = @($v.Document.SelectedItems() | ForEach-Object { $_.Path })
  if ($s.Count -eq 1 -and $s[0] -eq $env:ATM_RUTA) { $v.Quit(); 'SI'; exit }
}
'NO'";
    let s = std::process::Command::new(programa_de_windows(POWERSHELL).unwrap())
        .args(["-NoProfile", "-NonInteractive", "-Command", guion])
        .env("ATM_RUTA", ruta)
        .output()
        .unwrap();
    String::from_utf8_lossy(&s.stdout).contains("SI")
}

// ── La batería ──────────────────────────────────────────────────────────────────────────

#[test]
#[ignore = "batería del set Q de la fase 1 (D-74): .\\pruebas -Suave -Completas 1q"]
fn fase1_set_q_avalancha_y_abrir_archivos() {
    let mut r = Relato::empezar(
        "Set Q",
        "Set Q de la fase 1 · aguantar una avalancha y abrir archivos (HU-1.44, HU-1.53)",
    );
    let archivos: usize = std::env::var("ATM_SET_Q_ARCHIVOS")
        .ok()
        .and_then(|x| x.parse().ok())
        .unwrap_or(50_000);
    let b = Bateria::nueva("q");
    let raiz = b.dir.ruta().join("Casa");
    r.dato("carpeta de prueba", b.dir.ruta().display());
    if let Some((libre, _)) = atmosphere_platform::volumen::espacio_libre(b.dir.ruta()) {
        assert!(
            libre > 15 << 30,
            "hacen falta 15 GB libres (la reserva y 3 GB de la prueba); hay {} GB",
            libre >> 30
        );
    }

    // 1 ─────────────────────────────────────────────────────────────────────────────────
    // Que se vea a qué se espera cuando algo tarda.
    std::env::set_var(atmosphere_core::esperas::VARIABLE, "1");
    // Lo que tarda más de lo que pide HU-1.44, de todos los pasos.
    let mut mal: Vec<String> = Vec::new();
    r.paso("Arrancar la app, crear la identidad y compartir «Casa»");
    let mut n = b.arrancar();
    if !b.identidad(&n, &r, "Equipo de prueba · set Q") {
        return;
    }
    for i in 0..200u64 {
        escribir(
            &raiz.join(format!("docs/d{i:03}.txt")),
            &texto_integro("d", 20, i),
        );
    }
    escribir(&raiz.join("docs/movil.txt"), &texto_integro("movil", 20, 1));
    std::fs::create_dir_all(raiz.join("zip")).unwrap();
    let (id, interna) = b.compartir(&n, &raiz, "Casa", &[]);
    r.ok("201 textos");

    #[cfg(windows)]
    let manejadores_antes = manejadores();

    // 2 ─────────────────────────────────────────────────────────────────────────────────
    r.paso(&format!(
        "HU-1.44: descomprimir {archivos} archivos (1 GB) mientras se usa la app"
    ));
    let mut tiempos = Tiempos::default();
    let mut conocidos = HashSet::new();
    let antes = info(&n, &id).archivos;
    let mut avance: Option<(u64, u64)> = None;
    let (copia, bytes, en_lista, preparado) =
        usando_la_app(&n, &id, &interna, &mut tiempos, || {
            let t = Instant::now();
            let raiz2 = raiz.clone();
            let h = std::thread::spawn(move || {
                descomprimir(&raiz2, 0, archivos, 1_073_741_824 / 50_000)
            });
            let mirar = |avance: &mut Option<(u64, u64)>| {
                let i = info(&n, &id);
                assert!(i.error.is_none(), "{:?}", i.error);
                if let Some((hechas, total)) = i.vigilancia.tanda {
                    assert!(hechas <= total);
                    if hechas > 0 && avance.is_none_or(|a| total > a.1) {
                        *avance = Some((hechas, total));
                    }
                }
                std::thread::sleep(Duration::from_millis(200));
                i
            };
            while !h.is_finished() {
                mirar(&mut avance);
            }
            let (bytes, c) = h.join().unwrap();
            conocidos.extend(c);
            let copia = t.elapsed();
            let t = Instant::now();
            // Contado con SQL propio: lo que dice la ventana puede ir unos segundos por detrás.
            while uno(
                &interna,
                "SELECT count(*) FROM entries WHERE kind = 'archivo' AND deleted = 0",
            ) < i64::try_from(antes).unwrap() + i64::try_from(archivos).unwrap()
            {
                assert!(t.elapsed() < TRES_MINUTOS, "no están todos en 3 minutos");
                mirar(&mut avance);
            }
            let en_lista = t.elapsed();
            esperar_listo(&n, &id, Duration::from_secs(900));
            (copia, bytes, en_lista, t.elapsed())
        });
    mal.extend(tiempos.exigir(Some(RESPONDE), PAUSA));
    let v = info(&n, &id).vigilancia;
    r.dato(
        "copia",
        format!("{:.0} MB en {}", bytes as f64 / 1e6, segundos(copia)),
    );
    r.dato("avisos perdidos", v.desbordes);
    r.dato(
        "la transacción más larga",
        format!("{:.0} ms", v.max_ms_transaccion),
    );
    if let Some((hechas, total)) = avance {
        r.dato("avance visto", format!("{hechas} de {total}"));
    }
    r.ok(&format!(
        "todos en la lista {} después de terminar la copia; con su historial, a los {}",
        segundos(en_lista),
        segundos(preparado)
    ));

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Al terminar, «Comprobar carpeta» da correcto y no falta ningún archivo");
    esperar_quieta(&n, &id);
    let i = info(&n, &id);
    assert_eq!(i.archivos, antes + archivos as u64, "también en la ventana");
    assert_eq!(i.vigilancia.tanda, None, "sin tanda en marcha");
    assert_eq!(i.freno.pendientes, 0, "añadir no hace saltar el freno");
    let (c, t) = comprobar(&n, &id);
    assert!(c.correcta, "{c:?}");
    revisiones_correctas(&interna);
    let a = verificar_aparte(&raiz, &interna, &conocidos);
    r.ok(&format!(
        "correcta en {}; aparte, {} archivos con su huella y {} contenidos guardados",
        segundos(t),
        a.archivos,
        a.versiones
    ));
    #[cfg(windows)]
    {
        // Miles de lecturas y escrituras después, los mismos archivos abiertos.
        let ahora = manejadores();
        r.dato(
            "manejadores abiertos",
            format!("{manejadores_antes} antes, {ahora} ahora"),
        );
        assert!(ahora < manejadores_antes + 200, "la app pierde manejadores");
    }

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Más de 200 000 avisos seguidos: guardar, crear, borrar y mover sin parar");
    n.cambiar_numero_freno(0).unwrap();
    let textos: Vec<usize> = (0..archivos).filter(|k| k % 10 < 6).take(2_000).collect();
    let lecturas = info(&n, &id).vigilancia;
    let mut tiempos = Tiempos::default();
    let mut operaciones = 0u64;
    let t = Instant::now();
    usando_la_app(&n, &id, &interna, &mut tiempos, || {
        for vuelta in 0..50u64 {
            for &k in &textos {
                let d = texto_integro(&format!("a{k}"), 20, vuelta * 100_000 + k as u64);
                insistir(|| std::fs::write(raiz.join(ruta_de(k)), &d));
                operaciones += 1;
            }
            // De paso, lo que hace un programa que trabaja con temporales.
            for j in 0..20 {
                let tmp = raiz.join(format!("zip/tmp-{vuelta}-{j}.txt"));
                std::fs::write(&tmp, texto_integro("tmp", 5, j)).unwrap();
                if j % 2 == 0 {
                    insistir(|| std::fs::remove_file(&tmp));
                } else {
                    insistir(|| std::fs::rename(&tmp, raiz.join(format!("zip/fin-{j}.txt"))));
                }
                operaciones += 2;
            }
        }
        if archivos > 25_000 {
            insistir(|| std::fs::rename(raiz.join("zip/m08"), raiz.join("zip/movida")));
            insistir(|| std::fs::remove_dir_all(raiz.join("zip/m09")));
        }
        println!(
            "     · {operaciones} operaciones en {}",
            segundos(t.elapsed())
        );
        // Lo que se guardó muchas veces en un minuto espera su turno (D-80).
        esperar_listo(&n, &id, Duration::from_secs(600));
        std::thread::sleep(Duration::from_secs(5));
    });
    // Con nadie usando la app: cada renombrado es también un cambio que recoger.
    esperar_quieta(&n, &id);
    // La historia pide aquí que lista y disco coincidan, no un tiempo: esto solo avisa de
    // que la ventana se queda parada de verdad (el usuario, 2026-12-29).
    mal.extend(tiempos.exigir(None, PARADA));
    let v = info(&n, &id).vigilancia;
    let a = verificar_aparte(&raiz, &interna, &conocidos);
    revisiones_correctas(&interna);
    n.cambiar_numero_freno(100).unwrap();
    r.ok(&format!(
        "disco y lista coinciden a los {} ({} archivos); avisos perdidos: {}, lecturas completas: {}",
        segundos(t.elapsed()),
        a.archivos,
        v.desbordes - lecturas.desbordes,
        v.lecturas_completas - lecturas.lecturas_completas
    ));

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Una carpeta con 20 000 fotos sueltas, y otras 1 000 cuando ya están");
    let foto = |i: u64| {
        let mut v = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0];
        v.extend_from_slice(&i.to_le_bytes());
        v.extend_from_slice(&[7; 500]);
        v
    };
    let mut poner = |de: u64, a: u64| {
        std::fs::create_dir_all(raiz.join("fotos")).unwrap();
        for i in de..a {
            let d = foto(i);
            conocidos.insert(huella(&d));
            std::fs::write(raiz.join(format!("fotos/IMG_{i:05}.jpg")), d).unwrap();
        }
        let t = Instant::now();
        esperar(TRES_MINUTOS, "todas las fotos en la lista", || {
            let hay = uno(
                &interna,
                "SELECT count(*) FROM entries WHERE name LIKE 'IMG_%' AND deleted = 0",
            );
            (hay == i64::try_from(a).unwrap()).then_some(())
        });
        esperar_quieta(&n, &id);
        t.elapsed()
    };
    let t1 = poner(0, 20_000);
    let t2 = poner(20_000, 21_000);
    let fotos = id_de(&interna, "fotos").unwrap();
    let mut tiempos = Tiempos::default();
    for (orden, desc, desde) in [
        ("nombre", false, 0),
        ("nombre", true, 20_000),
        ("fecha", true, 0),
        ("tamano", true, 10_000),
    ] {
        let v = tiempos.medir("página de 21 000 fotos", || {
            n.listar(&id, &fotos, orden, desc, desde, 200).unwrap()
        });
        assert_eq!((v.total, v.filas.len()), (21_000, 200));
    }
    mal.extend(tiempos.exigir(Some(RESPONDE), PAUSA));
    r.ok(&format!(
        "las 20 000, al día a los {}; las otras 1 000, a los {}",
        segundos(t1),
        segundos(t2)
    ));

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("El proceso muere mientras recoge 6 000 archivos copiados con la app cerrada");
    drop(n);
    let (_, c) = descomprimir(&raiz, archivos, archivos + 6_000, 2_000);
    conocidos.extend(c);
    let hijo = Hijo {
        test: "hijo_set_q",
        datos: b.datos.clone(),
        clave: b.clave.clone(),
        espacio: id.clone(),
        raiz: raiz.clone(),
        dir: b.dir.ruta().to_path_buf(),
    };
    let hay = |interna: &Path| {
        uno(
            interna,
            "SELECT count(*) FROM entries WHERE kind = 'archivo' AND deleted = 0",
        )
    };
    let al_cerrar = hay(&interna);
    let mut van = Vec::new();
    // Una carpeta nueva se recoge de una vez: con pocas muertes puede estar ya todo. Para que
    // cada una pille algo a medias, antes de abrir hay siempre archivos por recoger.
    let mut copiados = 6_000;
    for (obra, punto) in [
        ("abrir", "disco-dentro"),
        ("abrir", "disco-confirmado"),
        ("abrir", "disco-dentro"),
        ("abrir", "disco-confirmado"),
        ("a ciegas 2500", "a ciegas"),
        ("a ciegas 4000", "a ciegas"),
    ] {
        let antes = hay(&interna);
        if antes == al_cerrar + copiados as i64 {
            let de = archivos + copiados;
            conocidos.extend(descomprimir(&raiz, de, de + 1_000, 2_000).1);
            copiados += 1_000;
        }
        morir_en(&hijo, obra, punto);
        let ahora = hay(&interna);
        match punto {
            "disco-dentro" => assert_eq!(ahora, antes, "sin confirmar, no queda nada a medias"),
            "disco-confirmado" => assert!(ahora > antes, "lo confirmado, está"),
            _ => assert!(ahora >= antes),
        }
        revisiones_correctas(&interna);
        van.push((ahora - al_cerrar).to_string());
    }
    n = b.arrancar();
    esperar(Duration::from_secs(300), "están todos", || {
        (hay(&interna) == al_cerrar + copiados as i64).then_some(())
    });
    esperar_listo(&n, &id, Duration::from_secs(300));
    esperar_quieta(&n, &id);
    revisiones_correctas(&interna);
    verificar_aparte(&raiz, &interna, &conocidos);
    assert_eq!(temporales_en(&raiz), Vec::<String>::new());
    r.ok(&format!(
        "tras cada muerte había {} de {copiados}; al abrir la app, todos y una sola vez",
        van.join(", ")
    ));

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.53: lo que no se puede abrir lo dice, y no lanza nada");
    let abrir = |ruta: &str, visto: bool| {
        n.abrir_archivo(
            &id,
            &id_de(&interna, ruta).unwrap(),
            ComoAbrir::Abrir,
            visto,
            false,
        )
    };
    assert_eq!(abrir("docs", false).unwrap_err(), "«docs» es una carpeta.");
    let borrado = id_de(&interna, "docs/d199.txt").unwrap();
    std::fs::remove_file(raiz.join("docs/d199.txt")).unwrap();
    let e = n
        .abrir_archivo(&id, &borrado, ComoAbrir::Abrir, false, false)
        .unwrap_err();
    assert_eq!(e, "«d199.txt» ya no está en el disco.");
    esperar(Duration::from_secs(30), "va a la papelera", || {
        id_de(&interna, "docs/d199.txt").is_none().then_some(())
    });
    let e = n
        .abrir_archivo(&id, &borrado, ComoAbrir::Abrir, false, false)
        .unwrap_err();
    assert_eq!(e, "Ese elemento ya no está en la carpeta.");
    assert!(n.mostrar_en_el_explorador(&id, &borrado).is_err());
    #[cfg(windows)]
    {
        // Con `CON.txt`, Windows abriría la consola; no debe ni intentarlo.
        let p = atmosphere_core::nombres::ruta_en_disco(&raiz, "docs/CON.txt");
        std::fs::write(&p, texto_integro("con", 5, 1)).unwrap();
        esperar(Duration::from_secs(30), "«CON.txt» en la lista", || {
            id_de(&interna, "docs/CON.txt")
        });
        assert!(abrir("docs/CON.txt", false)
            .unwrap_err()
            .starts_with("Windows no puede abrir algo que se llama «CON.txt»"));
        std::fs::remove_file(&p).unwrap();
    }
    r.ok("una carpeta, algo que ya no está y algo de la papelera");

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.53: un texto de más de 50 MB avisa antes, la primera vez (A-02)");
    #[cfg(windows)]
    let mut grande = PROGRAMA.to_vec();
    #[cfg(not(windows))]
    let mut grande = b"exit 0\r\n".to_vec();
    while grande.len() < 52 << 20 {
        grande.extend_from_slice(b"rem relleno de la prueba, que no se llega a leer nunca\r\n");
    }
    escribir(&raiz.join("abrir/Grande.cmd"), &grande);
    let gid = esperar(
        Duration::from_secs(60),
        "«Grande.cmd» en la lista",
        || id_de(&interna, "abrir/Grande.cmd"),
    )
    .0;
    esperar_listo(&n, &id, Duration::from_secs(60));
    esperar_quieta(&n, &id);
    // Aunque ya se avisara al aparecer: ese aviso es aparte.
    n.grandes_vistos(&id, std::slice::from_ref(&gid), false)
        .unwrap();
    for _ in 0..2 {
        let v = abrir("abrir/Grande.cmd", false).unwrap();
        let g = v.grande.expect("avisa hasta que se acepta");
        assert_eq!(
            (g.ruta.as_str(), g.tamano),
            ("abrir/Grande.cmd", grande.len() as u64)
        );
    }
    std::thread::sleep(Duration::from_secs(1));
    assert!(
        !raiz.join("abrir/Grande.abierto").exists(),
        "no se ha abierto"
    );
    #[cfg(windows)]
    {
        assert!(abrir("abrir/Grande.cmd", true).unwrap().grande.is_none());
        esperar(Duration::from_secs(60), "se abre", || {
            raiz.join("abrir/Grande.abierto").exists().then_some(())
        });
        std::fs::remove_file(raiz.join("abrir/Grande.abierto")).unwrap();
        assert!(abrir("abrir/Grande.cmd", false).unwrap().grande.is_none());
        esperar(
            Duration::from_secs(60),
            "la segunda vez, sin avisar",
            || raiz.join("abrir/Grande.abierto").exists().then_some(()),
        );
        r.ok("avisa, se acepta y la segunda vez se abre sin más");
    }
    #[cfg(not(windows))]
    r.ok("avisa y no lo abre hasta que se acepta");

    // 9 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("HU-1.53: «Abrir» lanza el archivo real, sin copias, y lo que guarda es una versión");
    #[cfg(windows)]
    {
        // Sin «&», «%», «(»…: en un `.cmd` los confunde la propia consola, no «Abrir».
        let nombres = [
            "Ventas, 2026",
            "Árbol ñandú 'uno'",
            "con  dos espacios #1 + [copia]",
            "日本語",
        ];
        for x in nombres {
            escribir(&raiz.join(format!("abrir/{x}.cmd")), PROGRAMA);
            escribir(&raiz.join(format!("abrir/{x}.txt")), b"una linea\r\n");
        }
        esperar(Duration::from_secs(60), "todos en la lista", || {
            nombres
                .iter()
                .all(|x| id_de(&interna, &format!("abrir/{x}.txt")).is_some())
                .then_some(())
        });
        esperar_listo(&n, &id, Duration::from_secs(60));
        esperar_quieta(&n, &id);
        let copias = b.datos.join("versiones-abiertas");
        let copias_antes = std::fs::read_dir(&copias).map_or(0, Iterator::count);
        for x in nombres {
            let v = abrir(&format!("abrir/{x}.cmd"), false).unwrap();
            assert_eq!(v.nombre, format!("{x}.cmd"));
            let marca = raiz.join(format!("abrir/{x}.abierto"));
            esperar(Duration::from_secs(60), &format!("se abre «{x}»"), || {
                marca.exists().then_some(())
            });
            let txt = format!("abrir/{x}.txt");
            let tid = id_de(&interna, &txt).unwrap();
            esperar(Duration::from_secs(60), "la versión 2", || {
                (versiones(&interna, &tid).len() == 2).then_some(())
            });
            assert_eq!(
                std::fs::read(raiz.join(&txt)).unwrap(),
                b"una linea\r\nuna linea mas\r\n"
            );
        }
        assert_eq!(
            std::fs::read_dir(&copias).map_or(0, Iterator::count),
            copias_antes,
            "ninguna copia"
        );
        r.ok(&format!(
            "{} nombres: {}",
            nombres.len(),
            nombres.join(" · ")
        ));

        // 10 ────────────────────────────────────────────────────────────────────────────
        r.paso("HU-1.53: «Mostrar en el Explorador» deja seleccionado justo ese archivo");
        for x in ["a, b & c (1).txt", "normal.txt"] {
            escribir(&raiz.join(format!("mostrar/{x}")), b"hola\r\n");
        }
        esperar(Duration::from_secs(60), "en la lista", || {
            id_de(&interna, "mostrar/normal.txt").and(id_de(&interna, "mostrar/a, b & c (1).txt"))
        });
        for x in ["mostrar/a, b & c (1).txt", "mostrar"] {
            n.mostrar_en_el_explorador(&id, &id_de(&interna, x).unwrap())
                .unwrap();
            let ruta: PathBuf = x.split('/').fold(raiz.clone(), |p, c| p.join(c));
            esperar(
                Duration::from_secs(60),
                &format!("«{x}» seleccionado"),
                || seleccionado_en_el_explorador(&ruta).then_some(()),
            );
        }
        r.ok("un archivo con «, & ( )» y una carpeta");
        for x in nombres {
            for ext in ["cmd", "txt", "abierto"] {
                let _ = std::fs::remove_file(raiz.join(format!("abrir/{x}.{ext}")));
            }
        }
        let _ = std::fs::remove_dir_all(raiz.join("mostrar"));
    }
    #[cfg(not(windows))]
    {
        let _: Option<PathBuf> = None;
        let _ = versiones;
        println!(
            "     ▲▲▲ SALTADO ▲▲▲ abrir y mostrar de verdad: solo en Windows (en el Mac, a mano)"
        );
    }

    // 11 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Al final: coherente, registro correcto y la verificación aparte cuadra");
    insistir(|| std::fs::remove_dir_all(raiz.join("abrir")));
    esperar(
        Duration::from_secs(60),
        "«abrir» va a la papelera",
        || id_de(&interna, "abrir").is_none().then_some(()),
    );
    esperar_listo(&n, &id, Duration::from_secs(300));
    esperar_quieta(&n, &id);
    let (c, _) = comprobar(&n, &id);
    assert!(c.correcta, "{c:?}");
    registro_correcto(&n, &id);
    revisiones_correctas(&interna);
    let a = verificar_aparte(&raiz, &interna, &conocidos);
    r.ok(&format!("{} archivos, correctos", a.archivos));
    drop(n);
    assert!(mal.is_empty(), "{}", mal.join("; "));
    r.fin();
}
