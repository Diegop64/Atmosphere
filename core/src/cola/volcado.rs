//! Pasar el diario de la base (`space.sqlite-wal`) a la base, fuera del escritor (HU-1.44,
//! `D-94`).
//!
//! SQLite lo hace por su cuenta al confirmar, cada 4 MB. En Windows, mientras un archivo se
//! fuerza al disco nadie más lo puede leer, escribir ni abrir; con el disco ocupado y mucho por
//! escribir, son decenas de segundos (medido en el PC: 39 s). Por eso aquí:
//!
//! - **Se espera a que no haya trabajo**: un segundo, o diez si ha habido mucho seguido. En ese
//!   rato el sistema va escribiendo el diario por su cuenta, sin hacer esperar a nadie, y al
//!   forzarlo queda poco. Si el diario crece demasiado, se vuelca aunque haya trabajo.
//! - **La base se fuerza poco y a menudo**, cada [`PAGINAS`] páginas ([`poco_a_poco`]), y entre
//!   una vez y otra pasan los demás.
//!
//! Desde que se vuelca, lo confirmado sin esperar al disco también aguanta un corte de luz.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rusqlite::Connection;

/// Cada cuánto se mira.
const CADA: Duration = Duration::from_millis(250);
/// Sin nada que escribir durante este tiempo, se vuelca.
const QUIETO: Duration = Duration::from_secs(1);
/// Lo mismo, si antes ha habido trabajo durante más de [`MUCHO_RATO`].
const QUIETO_TRAS_MUCHO: Duration = Duration::from_secs(10);
/// Trabajo seguido a partir del cual puede quedar mucho por escribir.
const MUCHO_RATO: Duration = Duration::from_secs(5);
/// Con el diario más grande que esto, se vuelca aunque haya trabajo. 50.000 archivos nuevos a
/// la vez son unos 260 MB.
const GRANDE: u64 = 384 * 1024 * 1024;
/// Y entonces, no más a menudo que esto (un lector puede impedir que se vacíe).
const DESCANSO: Duration = Duration::from_secs(10);
/// Páginas de la base que se escriben entre dos esperas al disco (256 KB).
const PAGINAS: u32 = 64;
/// Hasta dónde se recorta el archivo del diario cuando se vacía.
pub(super) const LIMITE: i64 = 32 * 1024 * 1024;

/// El hilo que vuelca. Al soltarlo, se para.
#[derive(Debug)]
pub(super) struct Volcado {
    parar: Option<Sender<()>>,
    hilo: Option<JoinHandle<()>>,
}

impl Volcado {
    /// `marca`: la de [`super::Cola::marca`], que cambia con cada cosa que hace el escritor.
    ///
    /// `recortar` pide al escritor que devuelva al disco lo que ocupa un diario grande ya
    /// volcado. Solo puede hacerlo él: si el diario empieza de cero mientras el escritor tiene
    /// una transacción a medio empezar, SQLite se la rechaza («database is locked»). Se le dice
    /// con qué marca se volcó: si ha escrito algo después, ya no toca.
    pub(super) fn iniciar(
        base: &Path,
        marca: &Arc<AtomicU64>,
        recortar: impl Fn(u64) + Send + 'static,
    ) -> std::io::Result<Self> {
        let (parar, rx) = mpsc::channel::<()>();
        let (base, marca) = (base.to_path_buf(), marca.clone());
        let hilo = std::thread::Builder::new()
            .name("atm-volcado".into())
            .spawn(move || {
                let diario = diario_de(&base);
                let mut conn: Option<Connection> = None;
                let mut volcada = marca.load(Ordering::SeqCst);
                let mut vista = (volcada, Instant::now());
                let mut ultimo: Option<Instant> = None;
                // Cuándo empezó a haber cosas sin volcar.
                let mut desde = Instant::now();
                while matches!(rx.recv_timeout(CADA), Err(RecvTimeoutError::Timeout)) {
                    let m = marca.load(Ordering::SeqCst);
                    if m != vista.0 {
                        if vista.0 == volcada {
                            desde = Instant::now();
                        }
                        vista = (m, Instant::now());
                    }
                    let espera = if vista.1.duration_since(desde) > MUCHO_RATO {
                        QUIETO_TRAS_MUCHO
                    } else {
                        QUIETO
                    };
                    let quieto = m != volcada && m.is_multiple_of(2) && vista.1.elapsed() >= espera;
                    // Aunque la marca no cambie: el alta de una carpeta enorme es una sola cosa.
                    let grande = || {
                        ultimo.is_none_or(|u| u.elapsed() >= DESCANSO)
                            && std::fs::metadata(&diario).is_ok_and(|d| d.len() > GRANDE)
                    };
                    if !quieto && !grande() {
                        continue;
                    }
                    // Un fallo no estropea nada: el diario sigue valiendo y se vuelve a probar.
                    let antes = std::fs::metadata(&diario).map_or(0, |d| d.len()) >> 20;
                    let r = crate::esperas::medir(
                        format_args!("volcar el diario ({antes} MB)"),
                        || volcar(&mut conn, &base),
                    );
                    if r.is_ok() {
                        volcada = m;
                        let largo = std::fs::metadata(&diario).map_or(0, |d| d.len());
                        if quieto && largo > LIMITE.unsigned_abs() {
                            recortar(m);
                        }
                    } else {
                        conn = None;
                        vista = (m, Instant::now());
                    }
                    ultimo = Some(Instant::now());
                }
            })?;
        Ok(Self {
            parar: Some(parar),
            hilo: Some(hilo),
        })
    }
}

impl Drop for Volcado {
    fn drop(&mut self) {
        self.parar.take();
        if let Some(h) = self.hilo.take() {
            let _ = h.join();
        }
    }
}

/// Hace que esta conexión, al escribir en la base, la fuerce al disco cada [`PAGINAS`] páginas en
/// vez de todo al final. Forzar de más nunca estropea nada: el orden lo sigue poniendo SQLite,
/// que además fuerza todo lo que falte antes de dar el diario por volcado.
///
/// SQLite deja cambiar cómo se accede a un archivo abierto: la tabla de funciones es un puntero
/// del propio archivo (`sqlite3_file.pMethods`). Aquí se copia la que tiene y solo se cambia la
/// de escribir. Si algo no es como se espera, se queda la suya y devuelve `false`.
#[allow(unsafe_code)]
fn poco_a_poco(c: &Connection) -> bool {
    use rusqlite::ffi;
    use std::ffi::{c_int, c_void};
    use std::sync::OnceLock;

    /// La tabla de SQLite y una copia con otra función de escribir. La de la primera base que se
    /// abre; si otra usa una distinta, se queda como está.
    struct Tabla {
        /// Dónde está la de SQLite: en cada sistema de archivos puede ser otra.
        de: usize,
        suya: ffi::sqlite3_io_methods,
        nuestra: ffi::sqlite3_io_methods,
    }
    static TABLA: OnceLock<Tabla> = OnceLock::new();
    /// Las escritas desde la última vez. Entre varias carpetas a la vez, aproximado.
    static ESCRITAS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    unsafe extern "C" fn escribir(
        f: *mut ffi::sqlite3_file,
        datos: *const c_void,
        n: c_int,
        sitio: ffi::sqlite3_int64,
    ) -> c_int {
        let Some((escribe, fuerza)) = TABLA.get().and_then(|t| t.suya.xWrite.zip(t.suya.xSync))
        else {
            return ffi::SQLITE_IOERR_WRITE;
        };
        // SEGURIDAD: son las funciones de SQLite para este mismo archivo, con sus argumentos.
        let r = unsafe { escribe(f, datos, n, sitio) };
        if r != ffi::SQLITE_OK {
            return r;
        }
        if ESCRITAS.fetch_add(1, Ordering::Relaxed) + 1 < PAGINAS {
            return r;
        }
        ESCRITAS.store(0, Ordering::Relaxed);
        let t = Instant::now();
        // SEGURIDAD: igual.
        let r = crate::esperas::medir("forzar parte de la base", || unsafe {
            fuerza(f, ffi::SQLITE_SYNC_NORMAL)
        });
        // Descansa lo mismo: si no, volvería a coger el archivo antes que quien lo espera.
        std::thread::sleep(t.elapsed().min(CADA));
        r
    }

    let mut archivo: *mut ffi::sqlite3_file = std::ptr::null_mut();
    // SEGURIDAD: la conexión está abierta y nadie más la usa (es de este hilo); SQLite escribe
    // en `archivo` el puntero al archivo principal, que vive lo que la conexión. Sus funciones
    // son de SQLite y estáticas; la copia vive lo que el proceso. Solo se cambia si las de este
    // archivo son las copiadas.
    unsafe {
        let r = ffi::sqlite3_file_control(
            c.handle(),
            c"main".as_ptr(),
            ffi::SQLITE_FCNTL_FILE_POINTER,
            std::ptr::from_mut(&mut archivo).cast(),
        );
        if r != ffi::SQLITE_OK || archivo.is_null() || (*archivo).pMethods.is_null() {
            return false;
        }
        let de = (*archivo).pMethods as usize;
        let suya = *(*archivo).pMethods;
        let t = TABLA.get_or_init(|| Tabla {
            de,
            suya,
            nuestra: ffi::sqlite3_io_methods {
                xWrite: Some(escribir),
                ..suya
            },
        });
        if t.de != de {
            return false;
        }
        (*archivo).pMethods = &t.nuestra;
        true
    }
}

fn diario_de(base: &Path) -> PathBuf {
    let mut n = base.as_os_str().to_owned();
    n.push("-wal");
    PathBuf::from(n)
}

/// `PASSIVE`: no espera a nadie y nadie espera por él más que lo que tarde el disco.
fn volcar(conn: &mut Option<Connection>, base: &Path) -> rusqlite::Result<()> {
    if conn.is_none() {
        *conn = Some(Connection::open_with_flags(
            base,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?);
        if let Some(c) = conn {
            poco_a_poco(c);
        }
    }
    if let Some(c) = conn {
        c.query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |_| Ok(()))?;
    }
    Ok(())
}

/// Deja vacío el archivo del diario, con la conexión del escritor. Si alguien lo está leyendo,
/// no espera: ya se hará.
pub(super) fn recortar(c: &Connection) -> rusqlite::Result<()> {
    c.busy_timeout(Duration::ZERO)?;
    let r = c.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
    c.busy_timeout(Duration::from_secs(5))?;
    r
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn volcar_por_partes_deja_la_base_entera() {
        let dir = crate::pruebas::CarpetaDePrueba::nueva("volcar-por-partes").unwrap();
        let base = dir.ruta().join("b.sqlite");
        let e = Connection::open(&base).unwrap();
        e.query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))
            .unwrap();
        e.query_row("PRAGMA wal_autocheckpoint = 0", [], |_| Ok(()))
            .unwrap();
        e.execute_batch(
            "CREATE TABLE t (a INTEGER PRIMARY KEY, b BLOB);
             WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 3000)
             INSERT INTO t SELECT i, zeroblob(3000) FROM n;",
        )
        .unwrap();
        let c = Connection::open(&base).unwrap();
        assert!(
            poco_a_poco(&c),
            "la base se tiene que poder forzar por partes"
        );
        // Y con otra conexión a la vez, como en la app.
        let mut conn = Some(c);
        volcar(&mut conn, &base).unwrap();
        // Sin el diario: todo está en la base.
        let copia = dir.ruta().join("copia.sqlite");
        std::fs::copy(&base, &copia).unwrap();
        let c = Connection::open(&copia).unwrap();
        let sana: String = c
            .query_row("PRAGMA integrity_check", [], |f| f.get(0))
            .unwrap();
        assert_eq!(sana, "ok");
        let n: i64 = c
            .query_row("SELECT count(*) FROM t WHERE length(b) = 3000", [], |f| {
                f.get(0)
            })
            .unwrap();
        assert_eq!(n, 3000);
    }
}
