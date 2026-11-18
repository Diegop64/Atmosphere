//! Comparación de tres formas de guardar muchos bloques pequeños (TT-0.05, ESC-04):
//!
//! - **Paquetes**: el almacén real ([`super::Almacen`]), con lotes de 10 000 bloques.
//! - **Sueltos**: un archivo por bloque en `chunks\ab\<huella>` (un nivel, 256 carpetas),
//!   como proponía el diseño antiguo. Sin `fsync` por archivo, lo que les favorece.
//! - **BLOB**: cada bloque como BLOB en una tabla de una base SQLite aparte, en
//!   transacciones de 10 000.
//!
//! Los bloques son pseudoaleatorios (no se comprimen), de tamaño entre `min` y `max`, y se
//! generan con una semilla: las tres variantes reciben exactamente los mismos.
//!
//! Se mide: tiempo de escritura, tiempo de leer y verificar 10 000 bloques al azar, tiempo de
//! recorrer todo lo guardado (lo que haría una copia de seguridad), archivos creados, bytes
//! útiles y bytes ocupados en disco (en Unix, los bloques asignados de verdad; en Windows,
//! una estimación: cada archivo redondeado a clústeres de 4 KB más 1 KB de su registro en la
//! MFT), y tiempo de borrar todo.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use rusqlite::{params, Connection};

use super::{Almacen, ErrorAlmacen, Huella, Parametros};

/// Generador determinista (xorshift64*).
#[derive(Debug, Clone)]
pub struct Azar(u64);

impl Azar {
    /// Con esta semilla (0 se cambia por 1).
    pub fn new(semilla: u64) -> Self {
        Azar(semilla.max(1))
    }
    /// Siguiente número.
    pub fn siguiente(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    /// Número en `a..=b`.
    pub fn entre(&mut self, a: u64, b: u64) -> u64 {
        a + self.siguiente() % (b - a + 1)
    }
    /// Rellena `buf` de bytes al azar.
    pub fn rellenar(&mut self, buf: &mut [u8]) {
        for trozo in buf.chunks_mut(8) {
            let v = self.siguiente().to_le_bytes();
            trozo.copy_from_slice(&v[..trozo.len()]);
        }
    }
}

/// Qué se mide.
#[derive(Debug, Clone, Copy)]
pub struct Encargo {
    /// Número de bloques.
    pub bloques: u64,
    /// Tamaño mínimo de bloque.
    pub min: usize,
    /// Tamaño máximo de bloque.
    pub max: usize,
    /// Semilla.
    pub semilla: u64,
    /// Bloques que se leen al azar.
    pub lecturas: u64,
}

impl Default for Encargo {
    fn default() -> Self {
        Encargo {
            bloques: 1_000_000,
            min: 512,
            max: 4096,
            semilla: 5,
            lecturas: 10_000,
        }
    }
}

/// Resultado de una variante.
#[derive(Debug, Clone)]
pub struct Medida {
    /// Nombre de la variante.
    pub variante: &'static str,
    /// Bloques guardados.
    pub bloques: u64,
    /// Bytes útiles (suma de los bloques).
    pub bytes_utiles: u64,
    /// Archivos en disco.
    pub archivos: u64,
    /// Bytes de los archivos (tamaño lógico).
    pub bytes_logicos: u64,
    /// Bytes ocupados en disco (medidos o estimados, ver `ocupado_estimado`).
    pub bytes_ocupados: u64,
    /// `true` si `bytes_ocupados` es una estimación (Windows).
    pub ocupado_estimado: bool,
    /// Tiempo de escritura.
    pub escribir: Duration,
    /// Tiempo de leer y verificar `lecturas` bloques al azar.
    pub leer_al_azar: Duration,
    /// Tiempo de recorrer todo (leer todos los archivos de principio a fin).
    pub recorrer: Duration,
    /// Tiempo de borrar todo.
    pub borrar: Duration,
}

/// Genera los bloques del encargo uno a uno.
fn bloques(e: &Encargo) -> impl Iterator<Item = Vec<u8>> + '_ {
    let mut azar = Azar::new(e.semilla);
    (0..e.bloques).map(move |_| {
        let n = azar.entre(e.min as u64, e.max as u64) as usize;
        let mut b = vec![0u8; n];
        azar.rellenar(&mut b);
        b
    })
}

/// Índices de los bloques que se leen al azar (los mismos en las tres variantes).
fn elegidos(e: &Encargo) -> Vec<u64> {
    let mut azar = Azar::new(e.semilla ^ 0xA5A5);
    (0..e.lecturas.min(e.bloques))
        .map(|_| azar.entre(0, e.bloques - 1))
        .collect()
}

#[derive(Debug, Default)]
struct Ocupacion {
    archivos: u64,
    logicos: u64,
    ocupados: u64,
    estimado: bool,
}

fn ocupado(m: &fs::Metadata) -> (u64, bool) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        (m.blocks() * 512, false)
    }
    #[cfg(not(unix))]
    {
        // Estimación NTFS (ESC-04): clústeres de 4 KB y 1 KB de MFT por archivo. Los archivos
        // de menos de ~700 bytes caben en la propia MFT.
        let l = m.len();
        let datos = if l < 700 { 0 } else { l.div_ceil(4096) * 4096 };
        (datos + 1024, true)
    }
}

fn medir_ocupacion(dir: &Path, o: &mut Ocupacion) -> io::Result<()> {
    for e in fs::read_dir(dir)? {
        let e = e?;
        let m = e.metadata()?;
        if m.is_dir() {
            medir_ocupacion(&e.path(), o)?;
        } else {
            o.archivos += 1;
            o.logicos += m.len();
            let (b, est) = ocupado(&m);
            o.ocupados += b;
            o.estimado |= est;
        }
    }
    Ok(())
}

fn recorrer(dir: &Path, buf: &mut [u8]) -> io::Result<u64> {
    let mut total = 0;
    for e in fs::read_dir(dir)? {
        let e = e?;
        if e.file_type()?.is_dir() {
            total += recorrer(&e.path(), buf)?;
        } else {
            let mut f = File::open(e.path())?;
            loop {
                let n = f.read(buf)?;
                if n == 0 {
                    break;
                }
                total += n as u64;
            }
        }
    }
    Ok(total)
}

fn terminar(
    variante: &'static str,
    dir: &Path,
    e: &Encargo,
    utiles: u64,
    escribir: Duration,
    leer: Duration,
) -> Result<Medida, ErrorAlmacen> {
    let mut o = Ocupacion::default();
    medir_ocupacion(dir, &mut o)?;
    let mut buf = vec![0u8; 1 << 20];
    let t = Instant::now();
    recorrer(dir, &mut buf)?;
    let recorrido = t.elapsed();
    let t = Instant::now();
    fs::remove_dir_all(dir)?;
    let borrar = t.elapsed();
    Ok(Medida {
        variante,
        bloques: e.bloques,
        bytes_utiles: utiles,
        archivos: o.archivos,
        bytes_logicos: o.logicos,
        bytes_ocupados: o.ocupados,
        ocupado_estimado: o.estimado,
        escribir,
        leer_al_azar: leer,
        recorrer: recorrido,
        borrar,
    })
}

/// Variante con paquetes (el almacén real). `dir` debe no existir o estar vacía.
pub fn paquetes(dir: &Path, e: &Encargo) -> Result<Medida, ErrorAlmacen> {
    let param = Parametros {
        // Los bloques ya vienen cortados: que el troceo no los parta (cada uno, un bloque).
        minimo: 64 * 1024,
        medio: 128 * 1024,
        maximo: 256 * 1024,
        ..Parametros::PROPUESTOS
    };
    let mut alm = Almacen::crear(dir, param)?;
    let mut huellas: Vec<Huella> = Vec::with_capacity(e.bloques as usize);
    let mut utiles = 0;
    let t = Instant::now();
    let mut it = bloques(e).peekable();
    while it.peek().is_some() {
        let mut lote = alm.lote();
        for b in it.by_ref().take(10_000) {
            utiles += b.len() as u64;
            huellas.push(lote.guardar_bytes(&b)?.huella);
        }
        lote.confirmar()?;
    }
    let escribir = t.elapsed();
    let t = Instant::now();
    for i in elegidos(e) {
        let h = huellas[i as usize];
        alm.leer_bloque(&h)?;
    }
    let leer = t.elapsed();
    drop(alm);
    terminar("paquetes", dir, e, utiles, escribir, leer)
}

/// Variante con un archivo por bloque.
pub fn sueltos(dir: &Path, e: &Encargo) -> Result<Medida, ErrorAlmacen> {
    let raiz = dir.join("chunks");
    for i in 0..256 {
        fs::create_dir_all(raiz.join(format!("{i:02x}")))?;
    }
    let ruta = |h: &Huella| raiz.join(format!("{:02x}", h[0])).join(super::hex(h));
    let mut huellas = Vec::with_capacity(e.bloques as usize);
    let mut utiles = 0;
    let mut compresor = zstd::bulk::Compressor::new(3)?;
    let t = Instant::now();
    for b in bloques(e) {
        let h = *blake3::hash(&b).as_bytes();
        utiles += b.len() as u64;
        // Igual que en paquetes: se intenta comprimir y se guarda sin comprimir si no compensa.
        let c = compresor.compress(&b)?;
        let cuerpo = if c.len() * 100 <= b.len() * 95 {
            &c[..]
        } else {
            &b[..]
        };
        let mut f = File::create(ruta(&h))?;
        f.write_all(cuerpo)?;
        huellas.push(h);
    }
    let escribir = t.elapsed();
    let t = Instant::now();
    for i in elegidos(e) {
        let h = huellas[i as usize];
        let datos = fs::read(ruta(&h))?;
        if blake3::hash(&datos).as_bytes() != &h {
            return Err(ErrorAlmacen::BloqueDanado {
                bloque: h,
                motivo: "variante sueltos: la huella no coincide".into(),
            });
        }
    }
    let leer = t.elapsed();
    terminar("sueltos", dir, e, utiles, escribir, leer)
}

/// Variante con los bloques como BLOB en una base SQLite aparte.
pub fn blob(dir: &Path, e: &Encargo) -> Result<Medida, ErrorAlmacen> {
    fs::create_dir_all(dir)?;
    let mut db = Connection::open(dir.join("bloques.sqlite"))?;
    db.query_row("PRAGMA journal_mode = WAL", [], |r| r.get::<_, String>(0))?;
    db.execute_batch(
        // Tabla con rowid: WITHOUT ROWID no conviene con filas grandes (lo dice SQLite).
        "CREATE TABLE b (h BLOB PRIMARY KEY, datos BLOB NOT NULL);",
    )?;
    let mut huellas = Vec::with_capacity(e.bloques as usize);
    let mut utiles = 0;
    let t = Instant::now();
    let mut it = bloques(e).peekable();
    while it.peek().is_some() {
        let tx = db.transaction()?;
        {
            let mut ins =
                tx.prepare_cached("INSERT OR IGNORE INTO b (h, datos) VALUES (?1, ?2)")?;
            for b in it.by_ref().take(10_000) {
                let h = *blake3::hash(&b).as_bytes();
                utiles += b.len() as u64;
                ins.execute(params![&h[..], &b])?;
                huellas.push(h);
            }
        }
        tx.commit()?;
    }
    db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()))?;
    let escribir = t.elapsed();
    let t = Instant::now();
    {
        let mut sel = db.prepare_cached("SELECT datos FROM b WHERE h = ?1")?;
        for i in elegidos(e) {
            let h = huellas[i as usize];
            let datos: Vec<u8> = sel.query_row([&h[..]], |r| r.get(0))?;
            if blake3::hash(&datos).as_bytes() != &h {
                return Err(ErrorAlmacen::BloqueDanado {
                    bloque: h,
                    motivo: "variante BLOB: la huella no coincide".into(),
                });
            }
        }
    }
    let leer = t.elapsed();
    drop(db);
    terminar("BLOB en SQLite", dir, e, utiles, escribir, leer)
}

/// Mide las tres variantes, una detrás de otra, en subcarpetas de `dir`.
pub fn comparar(
    dir: &Path,
    e: &Encargo,
    mut aviso: impl FnMut(&Medida),
) -> Result<Vec<Medida>, ErrorAlmacen> {
    let mut res = Vec::new();
    for (nombre, f) in [
        (
            "paquetes",
            paquetes as fn(&Path, &Encargo) -> Result<Medida, ErrorAlmacen>,
        ),
        ("sueltos", sueltos),
        ("blob", blob),
    ] {
        let m = f(&dir.join(nombre), e)?;
        aviso(&m);
        res.push(m);
    }
    Ok(res)
}

/// Tabla Markdown con las medidas.
pub fn tabla(medidas: &[Medida]) -> String {
    let mb = |b: u64| b as f64 / 1_048_576.0;
    let mut t = String::from(
        "| Variante | Bloques | Útil (MB) | Archivos | En disco (MB) | Sobrecoste | Escribir (s) | Bloques/s | Leer 10 000 al azar (s) | Recorrer todo (s) | Borrar (s) |\n\
         |---|---|---|---|---|---|---|---|---|---|---|\n",
    );
    for m in medidas {
        t.push_str(&format!(
            "| {} | {} | {:.0} | {} | {:.0}{} | {:+.0} % | {:.1} | {:.0} | {:.2} | {:.1} | {:.1} |\n",
            m.variante,
            m.bloques,
            mb(m.bytes_utiles),
            m.archivos,
            mb(m.bytes_ocupados),
            if m.ocupado_estimado { " (est.)" } else { "" },
            (m.bytes_ocupados as f64 / m.bytes_utiles.max(1) as f64 - 1.0) * 100.0,
            m.escribir.as_secs_f64(),
            m.bloques as f64 / m.escribir.as_secs_f64().max(1e-9),
            m.leer_al_azar.as_secs_f64(),
            m.recorrer.as_secs_f64(),
            m.borrar.as_secs_f64(),
        ));
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pruebas::CarpetaDePrueba;

    #[test]
    fn las_tres_variantes_guardan_lo_mismo_con_pocos_bloques() {
        let d = CarpetaDePrueba::nueva("variantes").unwrap();
        let e = Encargo {
            bloques: 2_000,
            lecturas: 200,
            ..Encargo::default()
        };
        let m = comparar(d.ruta(), &e, |_| {}).unwrap();
        assert_eq!(m.len(), 3);
        let utiles = m[0].bytes_utiles;
        for x in &m {
            assert_eq!(x.bloques, 2_000);
            assert_eq!(x.bytes_utiles, utiles, "{}", x.variante);
            assert!(x.bytes_logicos >= utiles, "{}", x.variante);
        }
        // Un archivo por bloque frente a un paquete, sus parámetros y la base.
        assert_eq!(m[1].archivos, 2_000);
        assert!(m[0].archivos < 10, "paquetes: {} archivos", m[0].archivos);
        assert!(tabla(&m).contains("sueltos"));
        // Las carpetas de cada variante se borran al medir.
        assert!(!d.join("paquetes").exists() && !d.join("sueltos").exists());
    }

    #[test]
    fn el_generador_es_determinista() {
        let e = Encargo {
            bloques: 50,
            ..Encargo::default()
        };
        let a: Vec<_> = bloques(&e).collect();
        let b: Vec<_> = bloques(&e).collect();
        assert_eq!(a, b);
        assert!(a.iter().all(|x| (e.min..=e.max).contains(&x.len())));
    }
}
