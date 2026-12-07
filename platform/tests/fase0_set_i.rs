//! Batería del set I de la fase 0 (TT-0.11): la tormenta de 50 000 archivos.
//!
//! Mide el objetivo "Tormenta" de la tabla de límites (`FASES-DESARROLLO.md`, ESC-01,
//! ESC-03): se descomprimen 50 000 archivos (1 GB) en una carpeta compartida mientras la
//! vigilancia (TT-0.04) recoge las rutas y un reconciliador las pasa al catálogo real
//! (`space.sqlite`, esquema de `docs/esquema/`) **en lotes de 500 cambios**, con la
//! mecánica de ARQ 6.4 y 6.5:
//!
//! - Ventana de estabilidad de 2 s: una ruta no se procesa hasta que lleva 2 s sin avisos.
//! - Fase larga, fuera de la transacción: `stat`, huella BLAKE3 y, en la variante con
//!   almacén, la copia anticipada en los paquetes (como si todo fuera texto: el peor caso).
//! - Fase corta: una transacción por lote con las filas de `versions`, `entries`,
//!   `entry_revs`, `disk_state` y `log` (encadenado por hash) de cada cambio.
//! - Mientras tanto, otro hilo hace cada 100 ms lo que haría la interfaz: listar una
//!   carpeta, con su propia conexión (WAL: los lectores no esperan al escritor).
//!
//! Qué se mide y con qué se compara:
//!
//! | Medida | Objetivo |
//! |---|---|
//! | Catálogo al día tras terminar la extracción | < 3 min (SSD) |
//! | Consulta de la interfaz durante la tormenta | < 1 s (p95) |
//! | Fase corta del escritor, por operación | < 50 ms (p95) |
//!
//! Al final el catálogo debe coincidir **exactamente** con el disco (rutas, tamaños y
//! huellas). Eso es lo único que hace fallar la prueba; los objetivos se imprimen como
//! "cumple" o "no cumple" y quedan en `target\tt011-tormenta-<variante>.md`.
//!
//! En Windows se usa la vigilancia real. En otros sistemas, el propio extractor anota las
//! rutas (vigilancia simulada): sirve para probar el reconciliador y el catálogo, no para
//! medir la vigilancia.
//!
//! ```text
//! cargo test --release -p atmosphere-platform --test fase0_set_i -- --ignored --nocapture --test-threads=1
//! .\pruebas -Modo Completas -Fase 0 -Set i
//! ```
//!
//! Variables de entorno: `ATM_SET_I_ARCHIVOS` (50 000), `ATM_SET_I_MB` (1024),
//! `ATM_SET_I_LOTE` (500) y `ATM_CARPETA_PRUEBAS` (dónde se crea la carpeta).

// Los fallos de preparación de una prueba deben detenerla: aquí `unwrap` es lo correcto.
#![allow(clippy::unwrap_used)]

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use atmosphere_core::almacen::{self, Almacen, Huella, Parametros};
use atmosphere_core::db::rusqlite::{params, Connection, OptionalExtension};
use atmosphere_core::db::{self, DbKind};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_platform::vigilancia::{escanear, Entrada};

// ── Plan de la prueba ────────────────────────────────────────────────────────────

#[derive(Debug, Clone)]
struct Plan {
    /// Archivos que crea la extracción.
    archivos: usize,
    /// Bytes que suman, aproximadamente.
    bytes: u64,
    /// Cambios por lote del escritor.
    lote: usize,
    /// Ventana de estabilidad.
    ventana: Duration,
    /// Guardar la copia anticipada en el almacén (variante "con almacén").
    con_almacen: bool,
    /// Tras la extracción: archivos que se modifican y que se borran, y si se borra una
    /// carpeta entera. Solo para probar esos caminos en la prueba corta.
    retoques: (usize, usize, bool),
    /// Usar la vigilancia real (solo Windows).
    vigilancia_real: bool,
}

fn var(nombre: &str, defecto: u64) -> u64 {
    std::env::var(nombre)
        .ok()
        .and_then(|v| v.replace(['_', '.'], "").parse().ok())
        .unwrap_or(defecto)
}

impl Plan {
    fn tormenta(con_almacen: bool) -> Plan {
        Plan {
            archivos: usize::try_from(var("ATM_SET_I_ARCHIVOS", 50_000)).unwrap(),
            bytes: var("ATM_SET_I_MB", 1024) * 1024 * 1024,
            lote: usize::try_from(var("ATM_SET_I_LOTE", 500)).unwrap(),
            ventana: Duration::from_secs(2),
            con_almacen,
            retoques: (0, 0, false),
            vigilancia_real: cfg!(windows),
        }
    }
}

// ── Extracción ──────────────────────────────────────────────────────────────────

/// Generador determinista (xorshift).
struct Azar(u64);

impl Azar {
    fn sig(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn hasta(&mut self, n: u64) -> u64 {
        self.sig() % n.max(1)
    }
}

/// Texto pseudoaleatorio de `n` bytes, con palabras y líneas (se comprime como código).
fn texto_base(n: usize, azar: &mut Azar) -> Vec<u8> {
    const PALABRAS: &[&str] = &[
        "fn", "let", "mut", "self", "return", "carpeta", "archivo", "version", "if", "else",
        "match", "Some", "None", "Ok", "Err", "for", "in", "while", "pub", "struct", "impl", "use",
        "crate", "&str", "u64", "Vec", "String", "=", "+", "{", "}", "(", ")", ";",
    ];
    let mut t = Vec::with_capacity(n + 64);
    while t.len() < n {
        let sangria = azar.hasta(4) as usize * 4;
        t.extend(std::iter::repeat_n(b' ', sangria));
        for _ in 0..=azar.hasta(10) {
            t.extend_from_slice(PALABRAS[azar.hasta(PALABRAS.len() as u64) as usize].as_bytes());
            t.push(b' ');
        }
        t.push(b'\n');
    }
    t.truncate(n);
    t
}

/// Ruta relativa del archivo `k`: 25 carpetas con 20 subcarpetas cada una (500).
fn ruta_archivo(k: usize) -> PathBuf {
    let carpeta = k % 500;
    PathBuf::from(format!("d{:02}", carpeta / 20))
        .join(format!("e{:02}", carpeta % 20))
        .join(format!("f{k:06}.txt"))
}

/// Crea los archivos como lo haría un descompresor: uno tras otro, en un solo hilo.
/// `anotar` recibe cada ruta relativa tocada (para la vigilancia simulada).
fn extraer(raiz: &Path, plan: &Plan, anotar: &dyn Fn(&Path)) -> io::Result<(Duration, u64)> {
    let mut azar = Azar(0x5EED_0011);
    let base = texto_base(256 * 1024, &mut azar);
    let medio = (plan.bytes / plan.archivos.max(1) as u64).max(1024);
    let maximo = (2 * medio).min(base.len() as u64 - 64);
    let inicio = Instant::now();
    let mut total = 0u64;
    let mut hechas: HashSet<PathBuf> = HashSet::new();
    for k in 0..plan.archivos {
        let rel = ruta_archivo(k);
        let padre = rel.parent().unwrap();
        if hechas.insert(padre.to_path_buf()) {
            fs::create_dir_all(raiz.join(padre))?;
            anotar(padre.parent().unwrap());
            anotar(padre);
        }
        let largo = 1024 + azar.hasta(maximo - 1024) as usize;
        let desde = azar.hasta(base.len() as u64 - largo as u64) as usize;
        let mut datos = format!("// archivo {k}\n").into_bytes();
        datos.extend_from_slice(&base[desde..desde + largo]);
        fs::write(raiz.join(&rel), &datos)?;
        anotar(&rel);
        total += datos.len() as u64;
    }
    Ok((inicio.elapsed(), total))
}

/// Modifica y borra algunos archivos, y una carpeta entera (prueba corta).
fn retocar(raiz: &Path, plan: &Plan, anotar: &dyn Fn(&Path)) -> io::Result<()> {
    let (modificar, borrar, carpeta) = plan.retoques;
    for k in 0..modificar {
        let rel = ruta_archivo(k * 7 % plan.archivos);
        fs::write(
            raiz.join(&rel),
            format!("modificado {k}\n").repeat(k % 50 + 1),
        )?;
        anotar(&rel);
    }
    for k in 0..borrar {
        let rel = ruta_archivo((k * 11 + 3) % plan.archivos);
        match fs::remove_file(raiz.join(&rel)) {
            Ok(()) => anotar(&rel),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    if carpeta {
        let rel = PathBuf::from("d00").join("e01");
        fs::remove_dir_all(raiz.join(&rel))?;
        anotar(&rel);
    }
    Ok(())
}

// ── De dónde salen las rutas pendientes ─────────────────────────────────────────────

trait Fuente {
    /// Rutas avisadas desde la última llamada.
    fn tomar(&mut self) -> HashSet<PathBuf>;
    /// Veces que el sistema dijo que perdió avisos.
    fn perdidas(&self) -> u64;
    /// Para la vigilancia y la describe.
    fn terminar(self: Box<Self>) -> String;
}

/// El extractor anota lo que toca (fuera de Windows, o para la prueba corta).
#[derive(Clone, Default)]
struct Simulada(Arc<Mutex<HashSet<PathBuf>>>);

impl Simulada {
    fn anotar(&self, rel: &Path) {
        self.0.lock().unwrap().insert(rel.to_path_buf());
    }
}

impl Fuente for Simulada {
    fn tomar(&mut self) -> HashSet<PathBuf> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
    fn perdidas(&self) -> u64 {
        0
    }
    fn terminar(self: Box<Self>) -> String {
        "simulada (el extractor anota las rutas que toca)".into()
    }
}

#[cfg(windows)]
mod real {
    use super::*;
    use atmosphere_platform::vigilancia::windows::Vigilante;

    pub struct Real(pub Vigilante);

    impl Fuente for Real {
        fn tomar(&mut self) -> HashSet<PathBuf> {
            self.0.tomar_pendientes()
        }
        fn perdidas(&self) -> u64 {
            let c = self.0.contadores();
            c.desbordes_vacios.load(Ordering::Relaxed) + c.desbordes_enum.load(Ordering::Relaxed)
        }
        fn terminar(self: Box<Self>) -> String {
            let c = self.0.contadores();
            let avisos = c.avisos.load(Ordering::Relaxed);
            let lecturas = c.lecturas.load(Ordering::Relaxed);
            let perdidas = self.perdidas();
            let r = self.0.parar();
            format!(
                "ReadDirectoryChangesW, búfer de 64 KB: {avisos} avisos en {lecturas} lecturas, \
                 {perdidas} desbordamientos{}",
                r.error.map(|e| format!(", ERROR: {e}")).unwrap_or_default()
            )
        }
    }
}

/// La vigilancia de TT-0.04, con un búfer de 64 KB.
#[cfg(windows)]
fn vigilancia_real(raiz: &Path) -> Box<dyn Fuente> {
    use atmosphere_platform::vigilancia::windows::Vigilante;
    Box::new(real::Real(Vigilante::iniciar(raiz, 64 * 1024).unwrap()))
}

#[cfg(not(windows))]
fn vigilancia_real(_: &Path) -> Box<dyn Fuente> {
    unreachable!("la vigilancia real solo existe en Windows")
}

// ── Catálogo ─────────────────────────────────────────────────────────────────────

type Id = [u8; 16];

const RAIZ: Id = [0; 16];

/// Lo que la fase larga averiguó de una ruta.
#[derive(Debug)]
enum Cambio {
    Archivo {
        rel: PathBuf,
        tam: u64,
        mtime_ns: i64,
        huella: Huella,
    },
    Carpeta {
        rel: PathBuf,
    },
    Falta {
        rel: PathBuf,
    },
}

/// Archivo vigente: (id, versión actual, número de versión, huella, tamaño).
type Vigente = (Id, i64, i64, Vec<u8>, i64);

/// El escritor: único que modifica `space.sqlite`.
struct Catalogo {
    conn: Connection,
    seq: i64,
    siguiente_id: u64,
    carpetas: HashMap<PathBuf, Id>,
    cabeza_log: Huella,
    storage: &'static str,
}

fn ahora_ns() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
    )
    .unwrap_or(i64::MAX)
}

fn nombre_de(rel: &Path) -> String {
    rel.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn mtime_ns(m: &fs::Metadata) -> i64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .and_then(|d| i64::try_from(d.as_nanos()).ok())
        .unwrap_or(0)
}

impl Catalogo {
    /// Crea la carpeta compartida en `ruta` (base nueva o recién creada por el almacén).
    fn crear(ruta: &Path, storage: &'static str) -> Catalogo {
        let conn = db::open(ruta, DbKind::Space).unwrap();
        conn.execute(
            "INSERT INTO devices (device_no, device_id) VALUES (1, ?1)",
            params![vec![1u8; 32]],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO space (id, space_id, name, host_device_id, epoch, root_file_id,
                                root_volume_id, root_path_last, created_at)
             VALUES (1, ?1, 'Tormenta', ?2, ?3, ?4, 'vol', 'tormenta', 0)",
            params![vec![7u8; 16], vec![1u8; 32], vec![9u8; 16], RAIZ.to_vec()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO entries (file_id, parent_id, name, name_key, kind, created_seq, changed_seq)
             VALUES (?1, NULL, '', '', 'carpeta', 0, 0)",
            params![RAIZ.to_vec()],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, version_id, deleted)
             VALUES (?1, 0, NULL, '', NULL, 0)",
            params![RAIZ.to_vec()],
        )
        .unwrap();
        let mut carpetas = HashMap::new();
        carpetas.insert(PathBuf::new(), RAIZ);
        Catalogo {
            conn,
            seq: 0,
            siguiente_id: 0,
            carpetas,
            cabeza_log: [0; 32],
            storage,
        }
    }

    fn nuevo_id(&mut self) -> Id {
        self.siguiente_id += 1;
        let mut id = [0u8; 16];
        id[8..].copy_from_slice(&self.siguiente_id.to_be_bytes());
        id
    }

    /// Entrada encadenada del registro (ARQ 9.5): la huella cubre la anterior.
    fn registrar(&mut self, accion: &str, id: &Id, rel: &Path) -> ResultadoSql<()> {
        let ts = ahora_ns();
        let destino = rel.to_string_lossy();
        let mut b = Vec::with_capacity(128);
        b.extend_from_slice(&self.cabeza_log);
        b.extend_from_slice(&ts.to_be_bytes());
        b.extend_from_slice(accion.as_bytes());
        b.extend_from_slice(id);
        b.extend_from_slice(destino.as_bytes());
        b.extend_from_slice(&self.seq.to_be_bytes());
        let h = almacen::huella_de_bytes(&b);
        self.conn.execute(
            "INSERT INTO log (ts, device_no, action, file_id, target, result, seq, prev_hash, entry_hash)
             VALUES (?1, 1, ?2, ?3, ?4, 'ok', ?5, ?6, ?7)",
            params![ts, accion, id.to_vec(), destino, self.seq, self.cabeza_log.to_vec(), h.to_vec()],
        )?;
        self.cabeza_log = h;
        Ok(())
    }

    fn tocar_padre(&self, padre: &Id) -> ResultadoSql<()> {
        self.conn.execute(
            "UPDATE entries SET children_seq = ?1 WHERE file_id = ?2",
            params![self.seq, padre.to_vec()],
        )?;
        Ok(())
    }

    /// Identificador de la carpeta `rel`, creándola (y sus antecesoras) si no está.
    fn carpeta(&mut self, rel: &Path) -> ResultadoSql<Id> {
        if let Some(id) = self.carpetas.get(rel) {
            return Ok(*id);
        }
        let padre = self.carpeta(rel.parent().unwrap_or(Path::new("")))?;
        let nombre = nombre_de(rel);
        let id = self.nuevo_id();
        self.seq += 1;
        self.conn.execute(
            "INSERT INTO entries (file_id, parent_id, name, name_key, kind, created_seq, changed_seq)
             VALUES (?1, ?2, ?3, ?4, 'carpeta', ?5, ?5)",
            params![id.to_vec(), padre.to_vec(), nombre, nombre.to_lowercase(), self.seq],
        )?;
        self.conn.execute(
            "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, version_id, deleted)
             VALUES (?1, ?2, ?3, ?4, NULL, 0)",
            params![id.to_vec(), self.seq, padre.to_vec(), nombre],
        )?;
        self.tocar_padre(&padre)?;
        self.registrar("crear_carpeta", &id, rel)?;
        self.carpetas.insert(rel.to_path_buf(), id);
        Ok(id)
    }

    /// Archivo vigente en `rel`: (id, versión actual, número, huella, tamaño).
    fn buscar_archivo(&self, rel: &Path) -> ResultadoSql<Option<Vigente>> {
        let Some(padre) = self.carpetas.get(rel.parent().unwrap_or(Path::new(""))) else {
            return Ok(None);
        };
        self.conn
            .query_row(
                "SELECT e.file_id, v.version_id, v.version_no, v.content_hash, v.size
                 FROM entries e JOIN versions v ON v.version_id = e.current_version_id
                 WHERE e.parent_id = ?1 AND e.name_key = ?2 AND e.deleted = 0",
                params![padre.to_vec(), nombre_de(rel).to_lowercase()],
                |r| {
                    let id: Vec<u8> = r.get(0)?;
                    Ok((
                        id.try_into().unwrap_or([0; 16]),
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                    ))
                },
            )
            .optional()
    }

    /// Comparación barata (ARQ 6.5): tamaño y fecha que se vieron la última vez.
    fn estado_disco(&self, rel: &Path) -> Option<(i64, i64)> {
        let (id, ..) = self.buscar_archivo(rel).ok()??;
        self.conn
            .query_row(
                "SELECT size, mtime_ns FROM disk_state WHERE file_id = ?1",
                params![id.to_vec()],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok()
    }

    /// Devuelve si se creó una versión.
    fn archivo(&mut self, rel: &Path, tam: u64, mtime: i64, huella: &Huella) -> ResultadoSql<bool> {
        let padre = self.carpeta(rel.parent().unwrap_or(Path::new("")))?;
        let nombre = nombre_de(rel);
        let tam = i64::try_from(tam).unwrap_or(i64::MAX);
        let ahora = ahora_ns();
        match self.buscar_archivo(rel)? {
            Some((id, _, _, h, t)) if h == huella.as_slice() && t == tam => {
                self.conn.execute(
                    "UPDATE disk_state SET size = ?1, mtime_ns = ?2, checked_at = ?3 WHERE file_id = ?4",
                    params![tam, mtime, ahora, id.to_vec()],
                )?;
                Ok(false)
            }
            existente => {
                self.seq += 1;
                let (id, numero) = match &existente {
                    Some((id, _, n, _, _)) => (*id, n + 1),
                    None => (self.nuevo_id(), 1),
                };
                self.conn.execute(
                    "INSERT INTO versions (file_id, version_no, content_hash, size, category, storage,
                                           seq, author_device_no, origin, created_at)
                     VALUES (?1, ?2, ?3, ?4, 'texto', ?5, ?6, 1, 'disco', ?7)",
                    params![id.to_vec(), numero, huella.to_vec(), tam, self.storage, self.seq, ahora],
                )?;
                let version = self.conn.last_insert_rowid();
                if existente.is_some() {
                    self.conn.execute(
                        "UPDATE entries SET current_version_id = ?1, changed_seq = ?2 WHERE file_id = ?3",
                        params![version, self.seq, id.to_vec()],
                    )?;
                    self.conn.execute(
                        "UPDATE entry_revs SET seq_to = ?1 WHERE file_id = ?2 AND seq_to IS NULL",
                        params![self.seq, id.to_vec()],
                    )?;
                    self.conn.execute(
                        "UPDATE disk_state SET size = ?1, mtime_ns = ?2, checked_at = ?3 WHERE file_id = ?4",
                        params![tam, mtime, ahora, id.to_vec()],
                    )?;
                } else {
                    self.conn.execute(
                        "INSERT INTO entries (file_id, parent_id, name, name_key, kind, current_version_id,
                                              created_seq, changed_seq)
                         VALUES (?1, ?2, ?3, ?4, 'archivo', ?5, ?6, ?6)",
                        params![id.to_vec(), padre.to_vec(), nombre, nombre.to_lowercase(), version, self.seq],
                    )?;
                    self.conn.execute(
                        "INSERT INTO disk_state (file_id, size, mtime_ns, checked_at) VALUES (?1, ?2, ?3, ?4)",
                        params![id.to_vec(), tam, mtime, ahora],
                    )?;
                }
                self.conn.execute(
                    "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, version_id, deleted)
                     VALUES (?1, ?2, ?3, ?4, ?5, 0)",
                    params![id.to_vec(), self.seq, padre.to_vec(), nombre, version],
                )?;
                self.tocar_padre(&padre)?;
                let accion = if existente.is_some() {
                    "modificar"
                } else {
                    "crear"
                };
                self.registrar(accion, &id, rel)?;
                Ok(true)
            }
        }
    }

    fn borrar_entrada(
        &mut self,
        id: &Id,
        padre: &Id,
        nombre: &str,
        version: Option<i64>,
        rel: &Path,
    ) -> ResultadoSql<()> {
        self.seq += 1;
        self.conn.execute(
            "UPDATE entries SET deleted = 1, changed_seq = ?1 WHERE file_id = ?2",
            params![self.seq, id.to_vec()],
        )?;
        self.conn.execute(
            "UPDATE entry_revs SET seq_to = ?1 WHERE file_id = ?2 AND seq_to IS NULL",
            params![self.seq, id.to_vec()],
        )?;
        self.conn.execute(
            "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, version_id, deleted)
             VALUES (?1, ?2, ?3, ?4, ?5, 1)",
            params![id.to_vec(), self.seq, padre.to_vec(), nombre, version],
        )?;
        self.tocar_padre(padre)?;
        self.registrar("borrar", id, rel)
    }

    /// La ruta ya no existe en el disco: a la papelera, con todo lo que tuviera debajo.
    fn falta(&mut self, rel: &Path) -> ResultadoSql<()> {
        if let Some(id) = self.carpetas.get(rel).copied() {
            let hijos: Vec<(Vec<u8>, String, String, Option<i64>)> = self
                .conn
                .prepare("SELECT file_id, name, kind, current_version_id FROM entries WHERE parent_id = ?1 AND deleted = 0")?
                .query_map(params![id.to_vec()], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
                .collect::<Result<_, _>>()?;
            for (hid, nombre, clase, version) in hijos {
                let hrel = rel.join(&nombre);
                if clase == "carpeta" {
                    self.falta(&hrel)?;
                } else {
                    let hid: Id = hid.try_into().unwrap_or([0; 16]);
                    self.borrar_entrada(&hid, &id, &nombre, version, &hrel)?;
                }
            }
            let padre = self.carpetas[rel.parent().unwrap_or(Path::new(""))];
            self.borrar_entrada(&id, &padre, &nombre_de(rel), None, rel)?;
            self.carpetas.retain(|p, _| !p.starts_with(rel));
        } else if let Some((id, version, ..)) = self.buscar_archivo(rel)? {
            let padre = self.carpetas[rel.parent().unwrap_or(Path::new(""))];
            self.borrar_entrada(&id, &padre, &nombre_de(rel), Some(version), rel)?;
        }
        Ok(())
    }

    /// Fase corta: un lote en una transacción. Devuelve las versiones creadas y anota el
    /// tiempo de cada operación.
    fn aplicar(&mut self, cambios: &[Cambio], por_op: &mut Vec<Duration>) -> ResultadoSql<u64> {
        self.conn.execute_batch("BEGIN IMMEDIATE")?;
        let mut versiones = 0;
        let r = (|| {
            for c in cambios {
                let t = Instant::now();
                match c {
                    Cambio::Archivo {
                        rel,
                        tam,
                        mtime_ns,
                        huella,
                    } => {
                        versiones += u64::from(self.archivo(rel, *tam, *mtime_ns, huella)?);
                    }
                    Cambio::Carpeta { rel } => {
                        self.carpeta(rel)?;
                    }
                    Cambio::Falta { rel } => self.falta(rel)?,
                }
                por_op.push(t.elapsed());
            }
            self.conn
                .execute("UPDATE space SET seq = ?1", params![self.seq])?;
            Ok(())
        })();
        match r {
            Ok(()) => {
                self.conn.execute_batch("COMMIT")?;
                Ok(versiones)
            }
            Err(e) => {
                let _ = self.conn.execute_batch("ROLLBACK");
                Err(e)
            }
        }
    }

    /// Todas las rutas vigentes del catálogo (para reescanear tras perder avisos).
    fn rutas(&self) -> Vec<PathBuf> {
        catalogo_como_lista(&self.conn).into_keys().collect()
    }
}

type ResultadoSql<T> = Result<T, atmosphere_core::db::rusqlite::Error>;

/// El catálogo como lista de rutas: ruta → (entrada, huella).
fn catalogo_como_lista(conn: &Connection) -> BTreeMap<PathBuf, (Entrada, Option<Vec<u8>>)> {
    type Fila = (
        Vec<u8>,
        Option<Vec<u8>>,
        String,
        String,
        Option<i64>,
        Option<Vec<u8>>,
    );
    let filas: Vec<Fila> = conn
        .prepare(
            "SELECT e.file_id, e.parent_id, e.name, e.kind, v.size, v.content_hash
             FROM entries e LEFT JOIN versions v ON v.version_id = e.current_version_id
             WHERE e.deleted = 0",
        )
        .unwrap()
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    let por_id: HashMap<Vec<u8>, (Option<Vec<u8>>, String)> = filas
        .iter()
        .map(|(id, padre, nombre, ..)| (id.clone(), (padre.clone(), nombre.clone())))
        .collect();
    let ruta = |id: &Vec<u8>| -> PathBuf {
        let mut partes = Vec::new();
        let mut actual = id.clone();
        while let Some((Some(padre), nombre)) = por_id.get(&actual) {
            partes.push(nombre.clone());
            actual = padre.clone();
        }
        partes.iter().rev().collect()
    };
    filas
        .iter()
        .filter(|(id, ..)| id.as_slice() != RAIZ)
        .map(|(id, _, _, clase, tam, h)| {
            let e = if clase == "carpeta" {
                Entrada::Carpeta
            } else {
                Entrada::Archivo(u64::try_from(tam.unwrap_or(0)).unwrap_or(0))
            };
            (ruta(id), (e, h.clone()))
        })
        .collect()
}

// ── Reconciliador ──────────────────────────────────────────────────────────────

#[derive(Debug, Default)]
struct Reconciliacion {
    /// (cambios, fase larga, fase corta) de cada lote.
    lotes: Vec<(usize, Duration, Duration)>,
    /// Tiempo de cada operación dentro de la fase corta.
    por_op: Vec<Duration>,
    versiones: u64,
    /// Rutas descartadas por la comparación barata (tamaño y fecha iguales).
    baratas: u64,
    reescaneos: u32,
    ultimo_lote: Option<Instant>,
    bytes_leidos: u64,
}

fn reconciliar(
    raiz: &Path,
    plan: &Plan,
    fuente: &mut dyn Fuente,
    cat: &mut Catalogo,
    mut alm: Option<&mut Almacen>,
    terminada: &AtomicBool,
) -> Reconciliacion {
    let mut r = Reconciliacion::default();
    let mut vistos: HashMap<PathBuf, Instant> = HashMap::new();
    let mut perdidas = 0;
    let mut ultimo_dato = Instant::now();
    loop {
        let ahora = Instant::now();
        let nuevas = fuente.tomar();
        if !nuevas.is_empty() {
            ultimo_dato = ahora;
        }
        for p in nuevas {
            if !p.to_string_lossy().starts_with(".atm-") {
                vistos.insert(p, ahora);
            }
        }
        // Windows dijo que perdió avisos: se mira todo (ARQ 6.5).
        if fuente.perdidas() > perdidas {
            perdidas = fuente.perdidas();
            r.reescaneos += 1;
            for p in escanear(raiz).unwrap().into_keys().chain(cat.rutas()) {
                vistos.insert(p, ahora);
            }
        }
        let mut listos: Vec<PathBuf> = vistos
            .iter()
            .filter(|(_, t)| ahora.duration_since(**t) >= plan.ventana)
            .map(|(p, _)| p.clone())
            .collect();
        if listos.is_empty() {
            if terminada.load(Ordering::SeqCst)
                && vistos.is_empty()
                && ultimo_dato.elapsed() >= plan.ventana
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        listos.sort();
        listos.truncate(plan.lote);
        for p in &listos {
            vistos.remove(p);
        }

        // Fase larga: fuera de la transacción.
        let t = Instant::now();
        let mut cambios = Vec::with_capacity(listos.len());
        let mut lote_alm = alm.as_mut().map(|a| a.lote());
        for rel in listos {
            let ruta = raiz.join(&rel);
            match fs::symlink_metadata(&ruta) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => {
                    cambios.push(Cambio::Falta { rel })
                }
                Err(e) => panic!("{}: {e}", ruta.display()),
                Ok(m) if m.file_type().is_symlink() => {}
                Ok(m) if m.is_dir() => {
                    // Lo que haya dentro se revisa también (pudo llegar movido desde fuera).
                    if let Ok(leer) = fs::read_dir(&ruta) {
                        for e in leer.flatten() {
                            vistos.entry(rel.join(e.file_name())).or_insert(ahora);
                        }
                    }
                    cambios.push(Cambio::Carpeta { rel });
                }
                Ok(m) => {
                    let tam = m.len();
                    let mt = mtime_ns(&m);
                    if cat.estado_disco(&rel) == Some((i64::try_from(tam).unwrap_or(-1), mt)) {
                        r.baratas += 1;
                        continue;
                    }
                    let huella = match &mut lote_alm {
                        Some(l) => l
                            .guardar_archivo(&ruta)
                            .map(|g| g.huella)
                            .map_err(|e| e.to_string()),
                        None => almacen::huella_de_archivo(&ruta).map_err(|e| e.to_string()),
                    };
                    match huella {
                        Ok(huella) => {
                            r.bytes_leidos += tam;
                            cambios.push(Cambio::Archivo {
                                rel,
                                tam,
                                mtime_ns: mt,
                                huella,
                            });
                        }
                        // Desapareció entre mirarlo y leerlo: se verá como falta.
                        Err(_) if !ruta.exists() => cambios.push(Cambio::Falta { rel }),
                        Err(e) => panic!("{}: {e}", ruta.display()),
                    }
                }
            }
        }
        if let Some(l) = lote_alm {
            l.confirmar().unwrap();
        }
        let larga = t.elapsed();

        // Fase corta: una transacción por lote.
        let t = Instant::now();
        r.versiones += cat.aplicar(&cambios, &mut r.por_op).unwrap();
        r.lotes.push((cambios.len(), larga, t.elapsed()));
        r.ultimo_lote = Some(Instant::now());
    }
    r
}

// ── La interfaz durante la tormenta ────────────────────────────────────────────────

/// Lista una carpeta como lo haría el explorador (V-01).
fn listar(conn: &Connection, carpeta: &[u8]) -> Vec<(Vec<u8>, String, String)> {
    conn.prepare_cached(
        "SELECT e.file_id, e.name, e.kind, v.size
         FROM entries e LEFT JOIN versions v ON v.version_id = e.current_version_id
         WHERE e.parent_id = ?1 AND e.deleted = 0
         ORDER BY e.kind DESC, e.name_key",
    )
    .unwrap()
    .query_map(params![carpeta], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
    .unwrap()
    .collect::<Result<_, _>>()
    .unwrap()
}

/// Cada 100 ms, navega raíz → `dNN` → `eNN` y anota lo que tarda cada listado.
fn interfaz(ruta_db: &Path, parar: &AtomicBool) -> Vec<Duration> {
    let conn = db::open(ruta_db, DbKind::Space).unwrap();
    let mut azar = Azar(0xC0FFEE);
    let mut tiempos = Vec::new();
    while !parar.load(Ordering::SeqCst) {
        std::thread::sleep(Duration::from_millis(100));
        let mut carpeta = RAIZ.to_vec();
        for _ in 0..3 {
            let t = Instant::now();
            let hijos = listar(&conn, &carpeta);
            tiempos.push(t.elapsed());
            let sub: Vec<_> = hijos
                .into_iter()
                .filter(|(_, _, k)| k == "carpeta")
                .collect();
            if sub.is_empty() {
                break;
            }
            carpeta = sub[azar.hasta(sub.len() as u64) as usize].0.clone();
        }
    }
    tiempos
}

// ── La prueba completa ───────────────────────────────────────────────────────────

fn percentil(v: &[Duration], p: f64) -> Duration {
    if v.is_empty() {
        return Duration::ZERO;
    }
    let mut v = v.to_vec();
    v.sort();
    let i = ((v.len() - 1) as f64 * p).round() as usize;
    v[i.min(v.len() - 1)]
}

fn ms(d: Duration) -> String {
    format!("{:.1} ms", d.as_secs_f64() * 1000.0)
}

#[derive(Debug)]
struct Informe {
    texto: String,
    /// Diferencias entre catálogo y disco (rutas, clases o tamaños).
    diferencias: Vec<String>,
    /// Huellas del catálogo que no coinciden con el archivo.
    huellas_mal: usize,
    /// Contenidos del almacén que no se reconstruyen bien (muestra).
    almacen_mal: usize,
}

fn tormenta(nombre: &str, plan: &Plan) -> Informe {
    let d = CarpetaDePrueba::nueva(&format!("set-i-{nombre}")).unwrap();
    let raiz = d.join("carpeta");
    fs::create_dir_all(&raiz).unwrap();
    let dir_alm = d.join("almacen");
    let mut alm = if plan.con_almacen {
        Some(Almacen::crear(&dir_alm, Parametros::con_medio(16 * 1024)).unwrap())
    } else {
        fs::create_dir_all(&dir_alm).unwrap();
        None
    };
    let ruta_db = dir_alm.join("space.sqlite");
    let mut cat = Catalogo::crear(&ruta_db, if plan.con_almacen { "chunks" } else { "none" });

    let simulada = Simulada::default();
    let mut fuente: Box<dyn Fuente> = if plan.vigilancia_real {
        vigilancia_real(&raiz)
    } else {
        Box::new(simulada.clone())
    };

    let terminada = Arc::new(AtomicBool::new(false));
    let parar_ui = Arc::new(AtomicBool::new(false));
    let ui = {
        let ruta = ruta_db.clone();
        let parar = Arc::clone(&parar_ui);
        std::thread::spawn(move || interfaz(&ruta, &parar))
    };
    let extractor = {
        let raiz = raiz.clone();
        let plan = plan.clone();
        let anotar = simulada.clone();
        let terminada = Arc::clone(&terminada);
        let simular = !plan.vigilancia_real;
        std::thread::spawn(move || {
            let f = |p: &Path| {
                if simular {
                    anotar.anotar(p);
                }
            };
            let r = extraer(&raiz, &plan, &f).unwrap();
            if plan.retoques != (0, 0, false) {
                // Que el catálogo tenga ya la primera versión, para que los retoques
                // creen versiones nuevas y no se fundan con el alta en la ventana.
                std::thread::sleep(plan.ventana * 5);
                retocar(&raiz, &plan, &f).unwrap();
            }
            let fin = Instant::now();
            terminada.store(true, Ordering::SeqCst);
            (r, fin)
        })
    };
    let rec = reconciliar(
        &raiz,
        plan,
        fuente.as_mut(),
        &mut cat,
        alm.as_mut(),
        &terminada,
    );
    let ((t_extraccion, bytes), fin_extraccion) = extractor.join().unwrap();
    parar_ui.store(true, Ordering::SeqCst);
    let ui = ui.join().unwrap();
    let vigilancia = fuente.terminar();

    // Comprobación: el catálogo frente al disco.
    let t = Instant::now();
    let disco = escanear(&raiz).unwrap();
    let catalogo = catalogo_como_lista(&cat.conn);
    let mut diferencias = Vec::new();
    for (p, e) in &disco {
        match catalogo.get(p) {
            None => diferencias.push(format!("falta en el catálogo: {}", p.display())),
            Some((c, _)) if c != e => {
                diferencias.push(format!("distinta: {} ({e:?} / {c:?})", p.display()))
            }
            _ => {}
        }
    }
    for p in catalogo.keys().filter(|p| !disco.contains_key(*p)) {
        diferencias.push(format!("sobra en el catálogo: {}", p.display()));
    }
    let mut huellas_mal = 0;
    for (p, (e, h)) in &catalogo {
        if matches!(e, Entrada::Archivo(_)) && disco.contains_key(p) {
            let real = almacen::huella_de_archivo(&raiz.join(p)).unwrap();
            if h.as_deref() != Some(real.as_slice()) {
                huellas_mal += 1;
            }
        }
    }
    let mut almacen_mal = 0;
    if let Some(a) = alm.as_mut() {
        for (_, h) in catalogo
            .values()
            .filter_map(|(_, h)| h.as_ref())
            .enumerate()
            .filter(|(i, _)| i % 100 == 0)
        {
            let h: Huella = h.as_slice().try_into().unwrap();
            if a.huella_reconstruida(&h).ok() != Some(h) {
                almacen_mal += 1;
            }
        }
    }
    let t_comprobar = t.elapsed();

    // Cifras.
    let al_dia = rec
        .ultimo_lote
        .map(|u| u.saturating_duration_since(fin_extraccion))
        .unwrap_or_default();
    let cortas: Vec<Duration> = rec.lotes.iter().map(|l| l.2).collect();
    let largas: Vec<Duration> = rec.lotes.iter().map(|l| l.1).collect();
    let ops: usize = rec.lotes.iter().map(|l| l.0).sum();
    let (archivos, carpetas) = disco.values().fold((0, 0), |(a, c), e| match e {
        Entrada::Archivo(_) => (a + 1, c),
        Entrada::Carpeta => (a, c + 1),
    });
    let tam_db = fs::metadata(&ruta_db).map(|m| m.len()).unwrap_or(0)
        + fs::metadata(dir_alm.join("space.sqlite-wal"))
            .map(|m| m.len())
            .unwrap_or(0);
    let cumple = |ok: bool| if ok { "cumple" } else { "NO CUMPLE" };
    let p95_ui = percentil(&ui, 0.95);
    let p95_op = percentil(&rec.por_op, 0.95);

    let mut s = String::new();
    use std::fmt::Write as _;
    let _ = writeln!(s, "# TT-0.11 — Tormenta: {nombre}\n");
    let _ = writeln!(
        s,
        "Plan: {} archivos, {:.0} MB, lotes de {}, ventana de estabilidad {:.1} s, almacén: {}. Vigilancia: {vigilancia}.\n",
        plan.archivos,
        plan.bytes as f64 / 1048576.0,
        plan.lote,
        plan.ventana.as_secs_f64(),
        if plan.con_almacen { "sí (copia anticipada, bloques 4/16/64 KB)" } else { "no (solo huella)" },
    );
    let _ = writeln!(s, "| Medida | Valor | Objetivo |\n|---|---|---|");
    let _ = writeln!(
        s,
        "| Extracción | {} archivos, {:.0} MB en {:.2} s ({:.0} archivos/s) | — |",
        plan.archivos,
        bytes as f64 / 1048576.0,
        t_extraccion.as_secs_f64(),
        plan.archivos as f64 / t_extraccion.as_secs_f64().max(1e-9)
    );
    let _ = writeln!(
        s,
        "| **Catálogo al día tras terminar la extracción** | **{:.1} s** | < 180 s: {} |",
        al_dia.as_secs_f64(),
        cumple(al_dia < Duration::from_secs(180))
    );
    let _ = writeln!(
        s,
        "| **Interfaz: listar una carpeta durante la tormenta** | **p95 {}**, mediana {}, máx. {} ({} listados) | p95 < 1 s: {} |",
        ms(p95_ui),
        ms(percentil(&ui, 0.5)),
        ms(percentil(&ui, 1.0)),
        ui.len(),
        cumple(p95_ui < Duration::from_secs(1))
    );
    let _ = writeln!(
        s,
        "| **Fase corta, por operación** | **p95 {}**, máx. {} ({} operaciones) | p95 < 50 ms: {} |",
        ms(p95_op),
        ms(percentil(&rec.por_op, 1.0)),
        rec.por_op.len(),
        cumple(p95_op < Duration::from_millis(50))
    );
    let _ = writeln!(
        s,
        "| Fase corta, por lote (transacción entera) | mediana {}, p95 {}, máx. {} ({} lotes, {} cambios) | — |",
        ms(percentil(&cortas, 0.5)),
        ms(percentil(&cortas, 0.95)),
        ms(percentil(&cortas, 1.0)),
        rec.lotes.len(),
        ops
    );
    let _ = writeln!(
        s,
        "| Fase larga, por lote (stat, huella{}) | mediana {}, p95 {}, máx. {} | — |",
        if plan.con_almacen {
            ", copia al almacén y fsync"
        } else {
            ""
        },
        ms(percentil(&largas, 0.5)),
        ms(percentil(&largas, 0.95)),
        ms(percentil(&largas, 1.0)),
    );
    let _ = writeln!(
        s,
        "| Versiones creadas / descartadas por tamaño y fecha | {} / {} ({:.0} MB leídos) | — |",
        rec.versiones,
        rec.baratas,
        rec.bytes_leidos as f64 / 1048576.0
    );
    let _ = writeln!(
        s,
        "| Reescaneos por avisos perdidos | {} | — |",
        rec.reescaneos
    );
    let _ = writeln!(
        s,
        "| `space.sqlite` (con su WAL) | {:.1} MB, {:.0} bytes por entrada | — |",
        tam_db as f64 / 1048576.0,
        tam_db as f64 / (archivos + carpetas).max(1) as f64
    );
    let _ = writeln!(
        s,
        "| Comprobación final | disco: {archivos} archivos y {carpetas} carpetas; diferencias: {}; huellas que no coinciden: {huellas_mal}; contenidos del almacén mal reconstruidos (1 de cada 100): {almacen_mal}; {:.1} s | todo 0 |",
        diferencias.len(),
        t_comprobar.as_secs_f64()
    );
    let ok = diferencias.is_empty() && huellas_mal == 0 && almacen_mal == 0;
    let _ = writeln!(
        s,
        "\nRESULTADO: {}",
        if ok {
            "el catálogo coincide exactamente con el disco"
        } else if rec.reescaneos == 0 && plan.vigilancia_real {
            "NO coincide y Windows no avisó de pérdida (pérdida silenciosa: cambia el diseño)"
        } else {
            "NO coincide"
        }
    );
    Informe {
        texto: s,
        diferencias,
        huellas_mal,
        almacen_mal,
    }
}

fn comprobar(nombre: &str, plan: &Plan) {
    let inf = tormenta(nombre, plan);
    println!("{}", inf.texto);
    // `<proyecto>\target`, como las baterías anteriores.
    let destino = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("target");
    if fs::create_dir_all(&destino).is_ok() {
        let _ = fs::write(
            destino.join(format!("tt011-tormenta-{nombre}.md")),
            &inf.texto,
        );
    }
    for d in inf.diferencias.iter().take(20) {
        println!("  {d}");
    }
    assert!(
        inf.diferencias.is_empty(),
        "el catálogo no coincide con el disco"
    );
    assert_eq!(inf.huellas_mal, 0, "huellas del catálogo que no coinciden");
    assert_eq!(
        inf.almacen_mal, 0,
        "contenidos del almacén mal reconstruidos"
    );
}

// ── Pruebas ──────────────────────────────────────────────────────────────────────

/// Prueba corta (corre siempre): 2000 archivos, modificaciones, borrados y una carpeta
/// borrada entera, con vigilancia simulada y almacén. Protege al propio banco de pruebas.
#[test]
fn tormenta_pequena_el_catalogo_coincide() {
    let plan = Plan {
        archivos: 2000,
        bytes: 20 * 1024 * 1024,
        lote: 500,
        ventana: Duration::from_millis(200),
        con_almacen: true,
        retoques: (100, 100, true),
        vigilancia_real: false,
    };
    comprobar("pequena", &plan);
}

/// TT-0.11: tormenta de 50 000 archivos (1 GB) con lotes de 500; solo huella.
#[test]
#[ignore = "prueba larga del set I"]
fn tt011_tormenta_50000_archivos() {
    comprobar("catalogo", &Plan::tormenta(false));
}

/// TT-0.11: la misma tormenta guardando además la copia anticipada (peor caso: todo texto).
#[test]
#[ignore = "prueba larga del set I"]
fn tt011_tormenta_50000_archivos_con_almacen() {
    comprobar("con-almacen", &Plan::tormenta(true));
}
