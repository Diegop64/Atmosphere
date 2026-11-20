//! Batería larga del set F (TT-0.07, TT-0.08). Se lanza con
//! `.\pruebas -Modo Completas -Fase 0 -Set f`, o:
//!
//! ```text
//! cargo test --release -p atmosphere-net --test fase0_set_f -- --ignored --nocapture --test-threads=1
//! ```
//!
//! Todo ocurre dentro del propio equipo (127.0.0.1): mide el coste del cifrado y de la
//! multiplexación, no la red. La medida entre dos equipos se hace con el programa `canal`.
//! Las cifras quedan en `target\tt007-tt008-set-f.md`.
#![allow(clippy::unwrap_used)]

mod comun;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_net::canal::Canal;
use atmosphere_net::emparejamiento::{
    esperar, unirse, Aviso, Codigo, FalloEmparejamiento, Ventana, MAX_QUEMADOS, VIDA_VENTANA,
};
use atmosphere_net::velocidad::{self, mb_s, resumen_tiempos};
use atmosphere_net::ErrorRed;
use comun::*;

/// Escribe (o sustituye) una sección del informe.
fn anotar(seccion: &str, texto: &str) {
    let ruta = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/tt007-tt008-set-f.md");
    let previo = std::fs::read_to_string(&ruta).unwrap_or_else(|_| {
        "# Set F: medidas de la batería (dentro del propio equipo)\n".to_string()
    });
    let inicio = format!("<!-- {seccion} -->");
    let fin = format!("<!-- /{seccion} -->");
    let bloque = format!("{inicio}\n## {seccion}\n\n{texto}\n{fin}");
    let nuevo = match (previo.find(&inicio), previo.find(&fin)) {
        (Some(i), Some(f)) => format!("{}{}{}", &previo[..i], bloque, &previo[f + fin.len()..]),
        _ => format!("{previo}\n{bloque}\n"),
    };
    let _ = std::fs::create_dir_all(ruta.parent().unwrap());
    std::fs::write(&ruta, nuevo).unwrap();
    println!("{texto}");
}

/// Envía `mb` MB por cada uno de `flujos` flujos a la vez y, si se pide, un eco cada
/// 20 ms. Devuelve los MB/s totales, los de cada flujo, las latencias del eco y si todo
/// llegó completo. El receptor ([`receptor`]) atiende los flujos en otra tarea.
async fn medir(
    cb: &Canal,
    mb: u64,
    flujos: usize,
    con_eco: bool,
) -> (f64, Vec<f64>, Vec<Duration>, bool) {
    let parar = Arc::new(AtomicBool::new(false));
    let eco = if con_eco {
        let mut f = cb.abrir().await.unwrap();
        let p = parar.clone();
        Some(tokio::spawn(async move {
            velocidad::eco(&mut f, Duration::from_millis(20), move || {
                p.load(Ordering::Relaxed)
            })
            .await
            .unwrap()
        }))
    } else {
        None
    };
    let bloque = Arc::new(velocidad::bloque_al_azar());
    let inicio = Instant::now();
    let mut tareas = Vec::new();
    for _ in 0..flujos {
        let mut f = cb.abrir().await.unwrap();
        let b = bloque.clone();
        tareas.push(tokio::spawn(async move {
            velocidad::enviar(&mut f, mb * 1_000_000, &b).await.unwrap()
        }));
    }
    let mut cada = Vec::new();
    let mut bytes = 0;
    let mut completo = true;
    for t in tareas {
        let i = t.await.unwrap();
        cada.push(i.mb_s());
        bytes += i.bytes;
        completo &= i.completo;
    }
    let total = mb_s(bytes, inicio.elapsed());
    parar.store(true, Ordering::Relaxed);
    let ecos = match eco {
        Some(e) => e.await.unwrap(),
        None => vec![],
    };
    (total, cada, ecos, completo)
}

/// Receptor: atiende todos los flujos entrantes hasta que se cierre el canal.
fn receptor(mut ca: Canal) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        while let Some(mut f) = ca.aceptar().await {
            tokio::spawn(async move {
                let _ = velocidad::servir_flujo(&mut f).await;
            });
        }
    })
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "batería larga del set F"]
async fn tt008_caudal_y_latencia_por_una_conexion_local() {
    // Verificaciones 3 y 6 (dentro del equipo) y la pregunta de D-42: ¿se estorban los
    // flujos? Se mide el eco del flujo de control sin transferencias y con 1, 2 y 4.
    let (_a, _b, ca, cb) = par_conectado().await;
    let rx = receptor(ca);
    let mut t = String::from(
        "| Prueba | Total MB/s | Cada flujo MB/s | Eco: mediana / p95 / máx (ms) | Completo |\n|---|---|---|---|---|\n",
    );
    // Solo eco, sin transferencias: la latencia base.
    let parar = Arc::new(AtomicBool::new(false));
    let mut f = cb.abrir().await.unwrap();
    let p = parar.clone();
    let eco = tokio::spawn(async move {
        velocidad::eco(&mut f, Duration::from_millis(20), move || {
            p.load(Ordering::Relaxed)
        })
        .await
        .unwrap()
    });
    tokio::time::sleep(Duration::from_secs(2)).await;
    parar.store(true, Ordering::Relaxed);
    let (m, p95, max) = resumen_tiempos(&eco.await.unwrap());
    t += &format!("| Solo mensajes de control | — | — | {m:.2} / {p95:.2} / {max:.2} | — |\n");

    for (mb, flujos) in [(1000u64, 1usize), (500, 2), (250, 4)] {
        let (total, cada, ecos, completo) = medir(&cb, mb, flujos, true).await;
        let (m, p95, max) = resumen_tiempos(&ecos);
        let cada: Vec<String> = cada.iter().map(|x| format!("{x:.0}")).collect();
        t += &format!(
            "| {} × {mb} MB + control | {total:.0} | {} | {m:.2} / {p95:.2} / {max:.2} | {} |\n",
            flujos,
            cada.join(", "),
            if completo { "sí" } else { "**NO**" }
        );
        assert!(completo);
    }
    t += &format!(
        "\nNúcleos: {}. Dentro del propio equipo: el límite es la CPU (cifrado AES-128-GCM y SHA-256 a los dos lados), no la red.\n",
        std::thread::available_parallelism().map(|n| n.get()).unwrap_or(0)
    );
    anotar("TT-0.08 caudal y latencia (local)", &t);
    cb.cerrar().await.unwrap();
    let _ = rx.await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "batería larga del set F"]
async fn tt008_un_archivo_de_1_gb_desde_el_disco() {
    // Verificación 6 con un archivo de verdad: se escribe 1 GB en atm-pruebas\temporales,
    // se envía leyéndolo del disco y se comprueba su SHA-256 al llegar.
    let carpeta = CarpetaDePrueba::nueva("set-f-1gb").unwrap();
    let ruta = carpeta.join("prueba-1000MB.bin");
    {
        use std::io::Write;
        let mut f = std::io::BufWriter::new(std::fs::File::create(&ruta).unwrap());
        let mut b = velocidad::bloque_al_azar();
        let mut quedan: u64 = 1_000_000_000;
        let mut i: u64 = 0;
        while quedan > 0 {
            b[..8].copy_from_slice(&i.to_le_bytes());
            let n = quedan.min(b.len() as u64) as usize;
            f.write_all(&b[..n]).unwrap();
            quedan -= n as u64;
            i += 1;
        }
        f.flush().unwrap();
    }
    let (_a, _b, ca, cb) = par_conectado().await;
    let rx = receptor(ca);
    let mut f = cb.abrir().await.unwrap();
    let inf = velocidad::enviar_archivo(&mut f, &ruta).await.unwrap();
    assert!(inf.completo, "el archivo no llegó igual");
    assert_eq!(inf.bytes, 1_000_000_000);
    anotar(
        "TT-0.08 archivo de 1 GB desde disco (local)",
        &format!(
            "1000 MB leídos del disco y enviados en {:.2} s: **{:.0} MB/s**. SHA-256 igual al llegar.\n",
            inf.tiempo.as_secs_f64(),
            inf.mb_s()
        ),
    );
    drop(f);
    cb.cerrar().await.unwrap();
    let _ = rx.await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "batería larga del set F"]
async fn tt008_coste_del_saludo() {
    // Cubre: SEC-10 (coste de un saludo, base de los límites antes de autenticar). 300
    // saludos completos seguidos, con firma de la clave de conexión (en memoria).
    let a = Equipo::nuevo();
    let b = Equipo::nuevo();
    let (l, dir) = escuchar().await;
    let cfg_a = a.fijada(&[b.id()]);
    let n = 300;
    let servidor = tokio::spawn(async move {
        for _ in 0..n {
            let (tcp, _) = l.accept().await.unwrap();
            atmosphere_net::tls::aceptar(&cfg_a, tcp, atmosphere_net::tls::LIMITE_SALUDO)
                .await
                .unwrap();
        }
    });
    let cfg_b = b.fijada(&[a.id()]);
    let mut tiempos = Vec::new();
    for _ in 0..n {
        let t = Instant::now();
        let c = conectar(&cfg_b, dir).await.unwrap();
        tiempos.push(t.elapsed());
        assert!(!c.reanudada);
    }
    servidor.await.unwrap();
    let (m, p95, max) = resumen_tiempos(&tiempos);
    anotar(
        "TT-0.08 coste del saludo TLS (local)",
        &format!("{n} saludos completos: mediana {m:.2} ms, p95 {p95:.2} ms, máximo {max:.2} ms. Ninguno reanudado.\n"),
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "batería larga del set F"]
async fn tt007_cien_emparejamientos_buenos_y_cien_malos() {
    // Verificaciones 4 y 5, repetidas: con el código bueno siempre la misma huella en los
    // dos lados; con uno malo, siempre fallan los dos.
    let mut bien = Vec::new();
    let mut fallos_ambos = 0;
    for i in 0..200 {
        let a = Equipo::nuevo();
        let b = Equipo::nuevo();
        let (l, dir) = escuchar().await;
        let cfg = a.emparejamiento();
        let ida = a.id();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let tarea = tokio::spawn(async move {
            let mut v = Ventana::abrir(VIDA_VENTANA).unwrap();
            let r = esperar(&l, &cfg, &mut v, ida, |x| {
                let _ = tx.send(x);
            })
            .await;
            (r, v)
        });
        let codigo = loop {
            if let Some(Aviso::Codigo(c)) = rx.recv().await {
                break Codigo::desde_texto(&c).unwrap();
            }
        };
        let t = Instant::now();
        if i % 2 == 0 {
            let eb = unirse(&b.emparejamiento(), dir, &codigo, b.id())
                .await
                .unwrap();
            bien.push(t.elapsed());
            let ea = tarea.await.unwrap().0.unwrap();
            assert_eq!(ea.huella(), eb.huella());
            assert_eq!(ea.otro, b.id());
        } else {
            let s = codigo.para_mostrar().replace(' ', "");
            let malo = Codigo::desde_texto(&format!(
                "{}{}",
                if s.starts_with('9') { '0' } else { '9' },
                &s[1..]
            ))
            .unwrap();
            let rb = unirse(&b.emparejamiento(), dir, &malo, b.id()).await;
            assert!(rb.is_err());
            // A: falló el intento (aviso) y no terminó emparejado.
            let mut fallo_en_a = false;
            while let Ok(Some(x)) =
                tokio::time::timeout(Duration::from_millis(500), rx.recv()).await
            {
                if matches!(x, Aviso::Intento(_)) {
                    fallo_en_a = true;
                    break;
                }
            }
            assert!(fallo_en_a);
            fallos_ambos += 1;
            tarea.abort();
        }
    }
    let (m, p95, max) = resumen_tiempos(&bien);
    anotar(
        "TT-0.07 emparejamientos repetidos (local)",
        &format!(
            "100 con el código bueno: todos con la misma huella en los dos lados; tiempo (TLS + CPace + confirmación) mediana {m:.2} ms, p95 {p95:.2} ms, máx {max:.2} ms.\n\n100 con un código distinto: en los 100 fallaron los dos lados ({fallos_ambos}).\n"
        ),
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "batería larga del set F"]
async fn tt007_un_atacante_solo_prueba_tres_codigos() {
    // Cubre: SEC-03 (5). Un atacante en la red prueba códigos al azar sin parar: solo se le
    // atienden tres; después la ventana se cierra y las conexiones ya no se atienden.
    let a = Equipo::nuevo();
    let atacante = Equipo::nuevo();
    let (l, dir) = escuchar().await;
    let cfg = a.emparejamiento();
    let ida = a.id();
    let tarea = tokio::spawn(async move {
        let mut v = Ventana::abrir(VIDA_VENTANA).unwrap();
        let r = esperar(&l, &cfg, &mut v, ida, |_| {}).await;
        (r, v, l)
    });
    let mut atendidos = 0;
    let mut sin_respuesta = 0;
    for _ in 0..10 {
        let c = Codigo::nuevo().unwrap();
        match tokio::time::timeout(
            Duration::from_secs(2),
            unirse(&atacante.emparejamiento(), dir, &c, atacante.id()),
        )
        .await
        {
            Ok(Err(ErrorRed::Emparejamiento(
                FalloEmparejamiento::NoCoincide | FalloEmparejamiento::AbortadoPorElOtro,
            ))) => atendidos += 1,
            Ok(Ok(_)) => panic!("el atacante acertó el código (1 entre 10⁸)"),
            _ => sin_respuesta += 1,
        }
    }
    let (r, v, _l) = tarea.await.unwrap();
    assert!(matches!(
        r,
        Err(ErrorRed::Emparejamiento(
            FalloEmparejamiento::VentanaCerrada
        ))
    ));
    assert_eq!(atendidos, MAX_QUEMADOS);
    assert_eq!(v.quemados(), MAX_QUEMADOS);
    anotar(
        "TT-0.07 atacante que prueba códigos (local)",
        &format!("10 intentos con códigos al azar: {atendidos} atendidos (y fallidos), {sin_respuesta} sin respuesta porque la ventana ya estaba cerrada. Probabilidad de acertar con 3 intentos: 3 entre 100 millones.\n"),
    );
}
