//! Programa de prueba del set F (TT-0.07, TT-0.08): emparejar dos equipos con un código de
//! 8 dígitos, conectarlos por TLS con identidad fijada y medir la velocidad.
//!
//! ```text
//! cargo run --release -p atmosphere-net --example canal -- <orden> [opciones]
//! ```
//!
//! | Orden | Qué hace |
//! |---|---|
//! | `id --nombre N` | Crea (si no existe) la identidad del equipo N y muestra su ID |
//! | `emparejar-mostrar --nombre N [--puerto P]` | Abre la ventana de 5 minutos y muestra el código |
//! | `emparejar-unirse --nombre N --a IP:P --codigo "1234 5678"` | Se une con el código tecleado |
//! | `escuchar --nombre N [--puerto P]` | Acepta conexiones solo de sus pares y atiende flujos |
//! | `conectar --nombre N --a IP:P [--mb 1000] [--flujos 1] [--archivo RUTA] [--par ID]` | Mensaje y medida de velocidad |
//! | `crear-archivo [--mb 1000]` | Crea un archivo de prueba con datos al azar |
//! | `pares --nombre N` / `olvidar --nombre N` | Muestra / borra los pares guardados |
//!
//! La identidad y los pares se guardan en `atm-pruebas\temporales\set-f\` (o `--carpeta`).
//! **Solo para pruebas**: aquí la clave de identidad está en un archivo; en la aplicación
//! vivirá en el TPM o el Secure Enclave (set E).

use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use atmosphere_net::canal::{enviar_mensaje, recibir_mensaje, Canal, Lado};
use atmosphere_net::emparejamiento::{self, Aviso, Codigo, Ventana, VIDA_VENTANA};
use atmosphere_net::identidad::{
    emitir, CertificadosDeConexion, FirmanteIdentidad, IdEquipo, IdentidadEnMemoria,
    VIDA_CERTIFICADO,
};
use atmosphere_net::tls::{self, Pares, Politica};
use atmosphere_net::velocidad::{self, mb_s, resumen_tiempos};
use atmosphere_net::ErrorRed;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;

const PUERTO_EMPAREJAR: u16 = 47800;
const PUERTO_CANAL: u16 = 47801;

type Resultado<T> = Result<T, String>;

struct Opciones {
    orden: String,
    valores: Vec<(String, String)>,
}

impl Opciones {
    fn leer() -> Resultado<Self> {
        let mut args = std::env::args().skip(1);
        let orden = args.next().ok_or_else(|| AYUDA.to_string())?;
        let mut valores = Vec::new();
        while let Some(a) = args.next() {
            let Some(clave) = a.strip_prefix("--") else {
                return Err(format!("opción no reconocida: {a}"));
            };
            let valor = args
                .next()
                .ok_or_else(|| format!("falta el valor de --{clave}"))?;
            valores.push((clave.to_string(), valor));
        }
        Ok(Opciones { orden, valores })
    }

    fn valor(&self, clave: &str) -> Option<&str> {
        self.valores
            .iter()
            .find(|(c, _)| c == clave)
            .map(|(_, v)| v.as_str())
    }

    fn obligatorio(&self, clave: &str) -> Resultado<&str> {
        self.valor(clave)
            .ok_or_else(|| format!("falta --{clave}\n\n{AYUDA}"))
    }

    fn numero(&self, clave: &str, defecto: u64) -> Resultado<u64> {
        match self.valor(clave) {
            None => Ok(defecto),
            Some(v) => v
                .parse()
                .map_err(|_| format!("--{clave} debe ser un número")),
        }
    }

    fn carpeta(&self) -> PathBuf {
        match self.valor("carpeta") {
            Some(c) => PathBuf::from(c),
            None => atmosphere_core::pruebas::raiz().join("set-f"),
        }
    }
}

const AYUDA: &str = "Órdenes: id, emparejar-mostrar, emparejar-unirse, escuchar, conectar, \
crear-archivo, pares, olvidar. Ver la cabecera de net\\examples\\canal.rs.";

/// Un equipo de la prueba: su identidad (en archivo) y sus pares.
struct Equipo {
    identidad: IdentidadEnMemoria,
    ruta_pares: PathBuf,
}

impl Equipo {
    fn cargar(carpeta: &Path, nombre: &str) -> Resultado<Self> {
        if nombre.is_empty()
            || !nombre
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-')
        {
            return Err("--nombre: solo letras, números y guiones".into());
        }
        std::fs::create_dir_all(carpeta).map_err(|e| format!("{}: {e}", carpeta.display()))?;
        let ruta = carpeta.join(format!("{nombre}.identidad"));
        let identidad = if ruta.exists() {
            let b = std::fs::read(&ruta).map_err(|e| e.to_string())?;
            IdentidadEnMemoria::desde_pkcs8(&b).map_err(|e| e.to_string())?
        } else {
            let i = IdentidadEnMemoria::nueva().map_err(|e| e.to_string())?;
            std::fs::write(&ruta, i.pkcs8()).map_err(|e| e.to_string())?;
            println!("Identidad nueva guardada en {}", ruta.display());
            i
        };
        Ok(Equipo {
            identidad,
            ruta_pares: carpeta.join(format!("{nombre}.pares")),
        })
    }

    fn certs(&self) -> Resultado<CertificadosDeConexion> {
        emitir(&self.identidad, SystemTime::now(), VIDA_CERTIFICADO).map_err(|e| e.to_string())
    }

    fn pares(&self) -> Vec<IdEquipo> {
        std::fs::read_to_string(&self.ruta_pares)
            .unwrap_or_default()
            .lines()
            .filter_map(IdEquipo::desde_hex)
            .collect()
    }

    fn anadir_par(&self, id: IdEquipo) -> Resultado<()> {
        let mut v = self.pares();
        if !v.contains(&id) {
            v.push(id);
        }
        let texto: String = v.iter().map(|i| format!("{}\n", i.hex())).collect();
        std::fs::write(&self.ruta_pares, texto).map_err(|e| e.to_string())
    }
}

/// Dirección IP de este equipo en la red local (la de la ruta por defecto). No envía nada.
fn ip_local() -> Option<IpAddr> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    Some(s.local_addr().ok()?.ip())
}

fn destino(o: &Opciones) -> Resultado<SocketAddr> {
    let a = o.obligatorio("a")?;
    a.parse()
        .map_err(|_| format!("--a debe ser IP:puerto (por ejemplo 192.168.1.20:{PUERTO_CANAL})"))
}

fn e(x: ErrorRed) -> String {
    x.to_string()
}

#[tokio::main]
async fn main() {
    let r = match Opciones::leer() {
        Ok(o) => ejecutar(o).await,
        Err(m) => Err(m),
    };
    if let Err(m) = r {
        eprintln!("{m}");
        std::process::exit(1);
    }
}

async fn ejecutar(o: Opciones) -> Resultado<()> {
    let carpeta = o.carpeta();
    match o.orden.as_str() {
        "id" => {
            let eq = Equipo::cargar(&carpeta, o.obligatorio("nombre")?)?;
            let id = eq.identidad.id();
            println!("ID: {}\nHuella: {}", id.hex(), id.huella_corta());
            Ok(())
        }
        "pares" => {
            let eq = Equipo::cargar(&carpeta, o.obligatorio("nombre")?)?;
            for p in eq.pares() {
                println!("{}  {}", p.huella_corta(), p.hex());
            }
            Ok(())
        }
        "olvidar" => {
            let eq = Equipo::cargar(&carpeta, o.obligatorio("nombre")?)?;
            let _ = std::fs::remove_file(&eq.ruta_pares);
            println!("Pares olvidados.");
            Ok(())
        }
        "crear-archivo" => crear_archivo(&carpeta, o.numero("mb", 1000)?),
        "emparejar-mostrar" => emparejar_mostrar(&o, &carpeta).await,
        "emparejar-unirse" => emparejar_unirse(&o, &carpeta).await,
        "escuchar" => escuchar(&o, &carpeta).await,
        "conectar" => conectar(&o, &carpeta).await,
        otra => Err(format!("orden desconocida: {otra}\n\n{AYUDA}")),
    }
}

fn crear_archivo(carpeta: &Path, mb: u64) -> Resultado<()> {
    use std::io::Write;
    std::fs::create_dir_all(carpeta).map_err(|e| e.to_string())?;
    let ruta = carpeta.join(format!("prueba-{mb}MB.bin"));
    let mut f = std::io::BufWriter::new(std::fs::File::create(&ruta).map_err(|e| e.to_string())?);
    let bloque = velocidad::bloque_al_azar();
    let mut quedan = mb * 1_000_000;
    // Cada bloque se altera un poco para que el archivo no sea una repetición exacta.
    let mut b = bloque.clone();
    let mut i: u64 = 0;
    while quedan > 0 {
        b[..8].copy_from_slice(&i.to_le_bytes());
        let n = quedan.min(b.len() as u64) as usize;
        f.write_all(&b[..n]).map_err(|e| e.to_string())?;
        quedan -= n as u64;
        i += 1;
    }
    f.flush().map_err(|e| e.to_string())?;
    println!("Creado {} ({mb} MB)", ruta.display());
    Ok(())
}

async fn emparejar_mostrar(o: &Opciones, carpeta: &Path) -> Resultado<()> {
    let eq = Equipo::cargar(carpeta, o.obligatorio("nombre")?)?;
    let puerto = o.numero("puerto", u64::from(PUERTO_EMPAREJAR))? as u16;
    let cfg = tls::configuracion(&eq.certs()?, Politica::Emparejamiento).map_err(e)?;
    let escucha = TcpListener::bind(("0.0.0.0", puerto))
        .await
        .map_err(|x| format!("no se puede escuchar en el puerto {puerto}: {x}"))?;
    let ip = ip_local()
        .map(|i| i.to_string())
        .unwrap_or_else(|| "<esta IP>".into());
    println!("Esperando emparejamiento durante 5 minutos en {ip}:{puerto}");
    println!("ID de este equipo: {}", eq.identidad.id().huella_corta());
    let mut ventana = Ventana::abrir(VIDA_VENTANA).map_err(|x| x.to_string())?;
    let r = emparejamiento::esperar(&escucha, &cfg, &mut ventana, eq.identidad.id(), |a| match a {
        Aviso::Codigo(c) => println!(
            "\n    CÓDIGO: {c}\n\nEn el otro equipo:\n  canal emparejar-unirse --nombre <nombre> --a {ip}:{puerto} --codigo \"{c}\"\n"
        ),
        Aviso::SaludoFallido(m) => println!("Conexión rechazada en el saludo TLS: {m}"),
        Aviso::Intento(m) => println!("Intento fallido ({m}). El código queda anulado."),
    })
    .await
    .map_err(e)?;
    eq.anadir_par(r.otro)?;
    println!(
        "EMPAREJADO con {}\nHuella del secreto de pareja: {}  (debe coincidir en los dos equipos)\nIntentos fallidos: {}",
        r.otro.huella_corta(),
        r.huella(),
        ventana.quemados()
    );
    Ok(())
}

async fn emparejar_unirse(o: &Opciones, carpeta: &Path) -> Resultado<()> {
    let eq = Equipo::cargar(carpeta, o.obligatorio("nombre")?)?;
    let a = destino(o)?;
    let codigo = Codigo::desde_texto(o.obligatorio("codigo")?).map_err(|x| x.to_string())?;
    let cfg = tls::configuracion(&eq.certs()?, Politica::Emparejamiento).map_err(e)?;
    let t = Instant::now();
    let r = emparejamiento::unirse(&cfg, a, &codigo, eq.identidad.id())
        .await
        .map_err(|x| format!("El emparejamiento falló: {x}"))?;
    eq.anadir_par(r.otro)?;
    println!(
        "EMPAREJADO con {} en {:.0} ms\nHuella del secreto de pareja: {}  (debe coincidir en los dos equipos)",
        r.otro.huella_corta(),
        t.elapsed().as_secs_f64() * 1000.0,
        r.huella()
    );
    Ok(())
}

async fn escuchar(o: &Opciones, carpeta: &Path) -> Resultado<()> {
    let eq = Equipo::cargar(carpeta, o.obligatorio("nombre")?)?;
    let puerto = o.numero("puerto", u64::from(PUERTO_CANAL))? as u16;
    let pares = eq.pares();
    if pares.is_empty() {
        println!("Aviso: este equipo no tiene pares; rechazará a todos.");
    }
    let cfg =
        tls::configuracion(&eq.certs()?, Politica::Fijada(Pares::con(pares.clone()))).map_err(e)?;
    let escucha = TcpListener::bind(("0.0.0.0", puerto))
        .await
        .map_err(|x| format!("no se puede escuchar en el puerto {puerto}: {x}"))?;
    let ip = ip_local()
        .map(|i| i.to_string())
        .unwrap_or_else(|| "<esta IP>".into());
    println!("Escuchando en {ip}:{puerto}. Pares aceptados:");
    for p in &pares {
        println!("  {}", p.huella_corta());
    }
    println!("(Ctrl+C para salir)");
    loop {
        let (tcp, desde) = escucha.accept().await.map_err(|x| x.to_string())?;
        let cfg = cfg.clone();
        tokio::spawn(async move {
            let t = Instant::now();
            let con = match tls::aceptar(&cfg, tcp, tls::LIMITE_SALUDO).await {
                Ok(c) => c,
                Err(x) => {
                    println!("[{desde}] RECHAZADO en el saludo: {x}");
                    return;
                }
            };
            println!(
                "[{desde}] Conectado {} (saludo {:.1} ms)",
                con.otro.huella_corta(),
                t.elapsed().as_secs_f64() * 1000.0
            );
            let mut canal = Canal::nuevo(con.flujo, Lado::Servidor);
            while let Some(mut f) = canal.aceptar().await {
                tokio::spawn(async move {
                    match velocidad::servir_flujo(&mut f).await {
                        Ok(Some(r)) => println!(
                            "[{desde}] Recibidos {:.1} MB en {:.2} s: {:.1} MB/s ({:.0} Mbit/s). SHA-256 {}…",
                            r.bytes as f64 / 1e6,
                            r.tiempo.as_secs_f64(),
                            mb_s(r.bytes, r.tiempo),
                            mb_s(r.bytes, r.tiempo) * 8.0,
                            atmosphere_net::identidad::hex(&r.sha256[..8])
                        ),
                        Ok(None) => {}
                        Err(x) => println!("[{desde}] Flujo terminado con error: {x}"),
                    }
                });
            }
            println!("[{desde}] Desconectado");
        });
    }
}

async fn conectar(o: &Opciones, carpeta: &Path) -> Resultado<()> {
    let eq = Equipo::cargar(carpeta, o.obligatorio("nombre")?)?;
    let a = destino(o)?;
    let mb = o.numero("mb", 1000)?;
    let flujos = o.numero("flujos", 1)?.clamp(1, 16) as usize;
    let archivo = o.valor("archivo").map(PathBuf::from);
    let mut pares = eq.pares();
    // `--par ID`: acepta además este ID solo en esta ejecución (para la prueba del intruso,
    // que conoce el ID del equipo al que llama, pero este no lo conoce a él).
    if let Some(p) = o.valor("par") {
        pares.push(IdEquipo::desde_hex(p).ok_or("--par: ID de 64 caracteres hexadecimales")?);
    }
    let cfg = tls::configuracion(&eq.certs()?, Politica::Fijada(Pares::con(pares))).map_err(e)?;

    let t = Instant::now();
    let con = tls::conectar(&cfg, a, tls::LIMITE_SALUDO)
        .await
        .map_err(|x| format!("RECHAZADO en el saludo: {x}"))?;
    let saludo = t.elapsed();
    let otro = con.otro;
    let canal = Canal::nuevo(con.flujo, Lado::Cliente);

    // Verificación 1: un mensaje de ida y vuelta. En TLS 1.3 quien conecta termina el saludo
    // antes de que el otro revise su certificado: si el otro no lo acepta, se entera aquí,
    // porque la conexión se corta sin que llegue ningún dato.
    let hola = async {
        let mut f = canal.abrir().await?;
        f.write_all(b"M").await?;
        enviar_mensaje(&mut f, b"hola").await?;
        recibir_mensaje(&mut f, 64).await
    };
    let r = hola.await.map_err(|x| {
        format!("RECHAZADO: el otro equipo cortó la conexión sin enviar ningún dato ({x})")
    })?;
    println!(
        "Conectado con {} (saludo TLS 1.3 en {:.1} ms, sin reanudación)",
        otro.huella_corta(),
        saludo.as_secs_f64() * 1000.0
    );
    println!(
        "Mensaje enviado y devuelto: {:?}",
        String::from_utf8_lossy(&r)
    );

    if mb == 0 && archivo.is_none() {
        canal.cerrar().await.map_err(e)?;
        return Ok(());
    }

    // Verificación 6: transferencias, con un flujo de eco midiendo la latencia a la vez.
    let total = mb * 1_000_000;
    let que = match &archivo {
        Some(r) => format!("el archivo {}", r.display()),
        None => format!("{mb} MB generados en memoria"),
    };
    println!("Enviando {que} por {flujos} flujo(s) a la vez, con eco cada 50 ms…");
    let bloque = Arc::new(velocidad::bloque_al_azar());
    let parar = Arc::new(AtomicBool::new(false));
    let mut f_eco = canal.abrir().await.map_err(e)?;
    let p2 = parar.clone();
    let eco = tokio::spawn(async move {
        velocidad::eco(&mut f_eco, Duration::from_millis(50), move || {
            p2.load(Ordering::Relaxed)
        })
        .await
    });
    let inicio = Instant::now();
    let mut tareas = Vec::new();
    for _ in 0..flujos {
        let mut f = canal.abrir().await.map_err(e)?;
        let bloque = bloque.clone();
        let archivo = archivo.clone();
        tareas.push(tokio::spawn(async move {
            match archivo {
                Some(r) => velocidad::enviar_archivo(&mut f, &r).await,
                None => velocidad::enviar(&mut f, total, &bloque).await,
            }
        }));
    }
    let mut bytes = 0u64;
    let mut todo_bien = true;
    for (i, tarea) in tareas.into_iter().enumerate() {
        let inf = tarea.await.map_err(|x| x.to_string())?.map_err(e)?;
        println!(
            "  Flujo {}: {:.1} MB en {:.2} s = {:.1} MB/s, {}",
            i + 1,
            inf.bytes as f64 / 1e6,
            inf.tiempo.as_secs_f64(),
            inf.mb_s(),
            if inf.completo {
                "llegó completo (SHA-256 igual)"
            } else {
                "NO LLEGÓ IGUAL"
            }
        );
        bytes += inf.bytes;
        todo_bien &= inf.completo;
    }
    let tiempo = inicio.elapsed();
    parar.store(true, Ordering::Relaxed);
    let ecos = eco.await.map_err(|x| x.to_string())?.map_err(e)?;
    let (med, p95, max) = resumen_tiempos(&ecos);
    println!(
        "TOTAL: {:.1} MB en {:.2} s = {:.1} MB/s ({:.0} Mbit/s). {}",
        bytes as f64 / 1e6,
        tiempo.as_secs_f64(),
        mb_s(bytes, tiempo),
        mb_s(bytes, tiempo) * 8.0,
        if todo_bien {
            "Todo llegó completo."
        } else {
            "HUBO DIFERENCIAS."
        }
    );
    println!(
        "Eco del flujo de control durante la transferencia ({} mensajes): mediana {med:.1} ms, p95 {p95:.1} ms, máximo {max:.1} ms",
        ecos.len()
    );
    canal.cerrar().await.map_err(e)?;
    Ok(())
}
