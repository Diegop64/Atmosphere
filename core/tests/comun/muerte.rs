//! Muerte a mitad de guardar (TT-0.05, verificación 5). Lo comparten los tests rápidos y la
//! batería larga, con `#[path]`.
//!
//! Un proceso hijo guarda contenidos sin parar en lotes y, tras cada confirmación, apunta sus
//! huellas en `confirmados.txt`. El padre lo mata en un momento al azar, reabre el almacén
//! (que debe recortar el paquete abierto al último punto confirmado) y comprueba que todo lo
//! apuntado se reconstruye bien. Al final, `verificar` lee todos los bloques.
//!
//! Los paquetes son de 1 MB para que también se muera a mitad de sellar uno y abrir otro.

#![allow(dead_code)]

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::process::Child;
use std::time::{Duration, Instant};

use atmosphere_core::almacen::{de_hex, hex, variantes::Azar, Almacen, ErrorAlmacen, Parametros};

/// Variables de entorno con las que el padre lanza al hijo.
pub const VAR_ALMACEN: &str = "ATM_SET_D_HIJO_ALMACEN";
/// Semilla del hijo.
pub const VAR_SEMILLA: &str = "ATM_SET_D_HIJO_SEMILLA";

/// Parámetros del almacén de esta prueba: bloques de 16 KB de media y paquetes de 1 MB.
pub fn parametros() -> Parametros {
    Parametros {
        tam_paquete: 1024 * 1024,
        ..Parametros::con_medio(16 * 1024)
    }
}

/// Lo que hace el hijo: guardar para siempre (hasta que lo maten).
pub fn hijo(dir: &Path, semilla: u64) -> Result<(), ErrorAlmacen> {
    let (mut alm, _) = Almacen::abrir(dir)?;
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("confirmados.txt"))?;
    log.write_all(b"\n")?; // por si el anterior murió a mitad de línea
    let mut az = Azar::new(semilla);
    let mut base = vec![0u8; 512 * 1024];
    az.rellenar(&mut base);
    loop {
        let mut lote = alm.lote();
        let mut huellas = Vec::new();
        for _ in 0..az.entre(1, 4) {
            // Mitad compartido con la base (deduplica), mitad nuevo.
            let n = az.entre(32 * 1024, 768 * 1024) as usize;
            let mut c = base[..n.min(base.len())].to_vec();
            let mut nuevo = vec![0u8; n / 2];
            az.rellenar(&mut nuevo);
            let p = c.len() / 2;
            c.splice(p..p, nuevo);
            huellas.push(lote.guardar_bytes(&c)?.huella);
        }
        lote.confirmar()?;
        let mut t = String::new();
        for h in &huellas {
            t.push_str(&hex(h));
            t.push('\n');
        }
        log.write_all(t.as_bytes())?;
        log.flush()?;
    }
}

/// Resultado del bucle de muertes.
#[derive(Debug, Default)]
pub struct InformeMuerte {
    /// Muertes.
    pub muertes: u64,
    /// Aperturas que tuvieron que recortar algún paquete.
    pub recortes: u64,
    /// Bytes recortados en total.
    pub bytes_recortados: u64,
    /// Veces en que el hijo llegó a confirmar algo antes de morir.
    pub con_avance: u64,
    /// Contenidos confirmados y comprobados.
    pub comprobados: u64,
    /// Bloques leídos en la verificación final.
    pub bloques_verificados: u64,
    /// Paquetes al final.
    pub paquetes: u64,
    /// Fallos (deberían ser 0).
    pub fallos: Vec<String>,
    /// Duración total.
    pub duracion: Duration,
}

fn confirmados(dir: &Path) -> io::Result<Vec<[u8; 32]>> {
    let t = fs::read_to_string(dir.join("confirmados.txt")).unwrap_or_default();
    Ok(t.lines().filter_map(de_hex).collect())
}

/// Crea el almacén en `dir`, lo mata `muertes` veces y comprueba tras cada una.
/// `lanzar(semilla)` arranca al hijo.
pub fn bucle(
    dir: &Path,
    muertes: u64,
    espera_max: Duration,
    mut lanzar: impl FnMut(u64) -> io::Result<Child>,
) -> Result<InformeMuerte, ErrorAlmacen> {
    drop(Almacen::crear(dir, parametros())?);
    let mut inf = InformeMuerte::default();
    let inicio = Instant::now();
    let mut az = Azar::new(99);
    let mut ya_comprobados = 0usize;
    for i in 0..muertes {
        let mut hijo = lanzar(i + 1)?;
        let espera = Duration::from_millis(az.entre(5, espera_max.as_millis().max(6) as u64));
        std::thread::sleep(espera);
        let _ = hijo.kill();
        let _ = hijo.wait();
        inf.muertes += 1;

        let (mut alm, ap) = match Almacen::abrir(dir) {
            Ok(x) => x,
            Err(e) => {
                inf.fallos
                    .push(format!("muerte {}: no se pudo reabrir: {e}", i + 1));
                break;
            }
        };
        if !ap.recortes.is_empty() {
            inf.recortes += 1;
            inf.bytes_recortados += ap.recortes.iter().map(|r| r.1).sum::<u64>();
        }
        let lista = confirmados(dir)?;
        if lista.len() > ya_comprobados {
            inf.con_avance += 1;
        }
        for h in &lista[ya_comprobados.min(lista.len())..] {
            match alm.huella_reconstruida(h) {
                Ok(r) if &r == h => inf.comprobados += 1,
                Ok(_) => inf
                    .fallos
                    .push(format!("muerte {}: {} no coincide", i + 1, hex(h))),
                Err(e) => inf
                    .fallos
                    .push(format!("muerte {}: {}: {e}", i + 1, hex(h))),
            }
        }
        ya_comprobados = lista.len();
    }
    let (mut alm, _) = Almacen::abrir(dir)?;
    let v = alm.verificar()?;
    inf.bloques_verificados = v.bloques_comprobados;
    for (h, m) in v.bloques_danados {
        inf.fallos
            .push(format!("verificación final: bloque {}: {m}", hex(&h)));
    }
    inf.paquetes = alm.estadisticas()?.paquetes;
    inf.duracion = inicio.elapsed();
    Ok(inf)
}
