//! Preparar el historial: la «fase B» de la indexación (ESC-09, ARQ 6.5; set C de la fase 1,
//! HU-1.06).
//!
//! Tras el alta (fase A: nombres, tamaños y fechas), cada archivo en estado `indexando` se lee
//! **una vez**, en varios hilos:
//!
//! - se mira su categoría por el contenido ([`crate::categoria`]);
//! - se calcula su huella BLAKE3;
//! - si es **texto** y no pasa del umbral de archivo grande, se trocea y se comprime para
//!   guardarlo en el almacén (copia anticipada, `D-58`, `D-76`);
//! - si es **documento**, el escritor le hace un enlace duro en `whole\` (`D-58`): no ocupa
//!   y conserva la versión si un programa guarda con un archivo nuevo;
//! - si es **asset** o texto grande, solo la huella.
//!
//! Los resultados van al **escritor único** ([`crate::cola::Cola::guardar_indexados`]) en
//! lotes: bloques en los paquetes, un `fsync`, y en una transacción el índice, la versión 1
//! completada y el estado en disco a `ok`. No se crea ninguna revisión nueva: se completa la
//! versión que creó el alta.
//!
//! Se puede pausar y parar en cualquier momento: lo confirmado se queda y lo demás sigue en
//! `indexando`, así que al volver a empezar continúa donde iba.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use rusqlite::{Connection, OptionalExtension};

use crate::almacen::{self, Parametros, Preparado};
use crate::categoria::{self, Deteccion, CABEZA};
use crate::cola::Cola;
use crate::nombres::Categoria;

/// Un archivo por preparar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pendiente {
    /// Identificador del archivo.
    pub file_id: [u8; 16],
    /// Versión que se completa (la actual).
    pub version_id: i64,
    /// Ruta en el disco.
    pub ruta: PathBuf,
    /// Nombre (para la categoría por la extensión).
    pub nombre: String,
    /// Tamaño que vio el alta.
    pub tamano: u64,
    /// Una regla «sin historial» lo cubre: solo la huella, sin copia ni enlace (`D-34`).
    pub sin_historial: bool,
}

/// Cómo queda guardado el contenido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Guardar {
    /// Texto: sus bloques, para el almacén.
    Bloques(Preparado),
    /// Documento: enlace duro desde este archivo a `whole\<huella>`.
    Enlace(PathBuf),
    /// Asset, o texto por encima del umbral: solo la huella (`storage = none`).
    Nada,
}

/// Lo que dejó un archivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Indexado {
    /// Leído entero.
    Hecho {
        /// Archivo.
        file_id: [u8; 16],
        /// Versión que se completa.
        version_id: i64,
        /// Huella del contenido.
        huella: [u8; 32],
        /// Tamaño leído.
        tamano: u64,
        /// Fecha de modificación al leerlo.
        mtime_ns: i64,
        /// Categoría y tipo detectados.
        deteccion: Deteccion,
        /// Cómo se guarda.
        guardar: Guardar,
    },
    /// Ya no está en el disco.
    Ausente([u8; 16]),
    /// Otro programa lo tiene abierto sin dejar leer.
    EnUso([u8; 16]),
    /// Cambió mientras se leía: se vuelve a intentar más tarde.
    Cambiando([u8; 16]),
    /// No se pudo leer, por otro motivo.
    Error([u8; 16], String),
}

impl Indexado {
    fn bytes(&self) -> u64 {
        match self {
            Indexado::Hecho { tamano, .. } => *tamano,
            _ => 0,
        }
    }
}

/// Lo que va ocurriendo, para la ventana (V-12, V-15-E03). Se puede leer desde otro hilo.
#[derive(Debug, Default)]
pub struct Progreso {
    /// Archivos por preparar al empezar.
    pub total_archivos: AtomicU64,
    /// Bytes por preparar al empezar.
    pub total_bytes: AtomicU64,
    /// Archivos terminados (confirmados por el escritor).
    pub hechos_archivos: AtomicU64,
    /// Bytes terminados.
    pub hechos_bytes: AtomicU64,
    /// Archivos que no se pudieron leer (en uso, desaparecidos, error).
    pub con_problemas: AtomicU64,
}

/// Resumen de una pasada.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resumen {
    /// Archivos completados.
    pub archivos: u64,
    /// Bytes leídos.
    pub bytes: u64,
    /// De ellos, textos guardados por bloques.
    pub textos: u64,
    /// Documentos con enlace duro.
    pub enlaces: u64,
    /// Enlaces duros que no se pudieron hacer (quedan sin copia, `storage = none`).
    pub enlaces_fallidos: u64,
    /// Solo con la huella (assets y textos grandes).
    pub sin_copia: u64,
    /// Con la extensión engañosa.
    pub sospechosos: u64,
    /// En uso, desaparecidos o con error.
    pub con_problemas: u64,
    /// Bytes nuevos escritos en los paquetes.
    pub bytes_en_paquetes: u64,
    /// Si se paró antes de terminar.
    pub parado: bool,
}

/// Opciones.
#[derive(Debug, Clone, Copy)]
pub struct Opciones {
    /// Hilos que leen y preparan (ARQ 6.5: con varios a la vez se llega a la velocidad del
    /// disco en frío, TT-0.05 hallazgo 4).
    pub hilos: usize,
    /// Bytes de bloques preparados por lote del escritor (un `fsync` por lote).
    pub bytes_por_lote: u64,
    /// Archivos por lote del escritor.
    pub archivos_por_lote: usize,
}

impl Default for Opciones {
    fn default() -> Self {
        Opciones {
            hilos: std::thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 4)),
            bytes_por_lote: 32 * 1024 * 1024,
            archivos_por_lote: 2_000,
        }
    }
}

fn id16(v: Vec<u8>) -> rusqlite::Result<[u8; 16]> {
    v.try_into().map_err(|_| {
        rusqlite::Error::InvalidColumnType(0, "id".into(), rusqlite::types::Type::Blob)
    })
}

/// Ruta relativa de una carpeta de la lista (`""` la raíz), recordando las que ya se han mirado.
/// `None` si no cuelga de la raíz.
fn ruta_de_carpeta(
    madre: &mut rusqlite::CachedStatement<'_>,
    vistas: &mut HashMap<[u8; 16], Option<String>>,
    id: [u8; 16],
) -> rusqlite::Result<Option<String>> {
    // Hacia arriba hasta la raíz o una ya vista; después, hacia abajo apuntándolas.
    let mut camino: Vec<([u8; 16], String)> = Vec::new();
    let mut actual = id;
    let mut ruta = loop {
        if let Some(r) = vistas.get(&actual) {
            break r.clone();
        }
        let fila: Option<(Option<Vec<u8>>, String)> = madre
            .query_row(rusqlite::params![&actual[..]], |f| {
                Ok((f.get(0)?, f.get(1)?))
            })
            .optional()?;
        match fila {
            Some((Some(p), nombre)) if camino.len() < 4096 => {
                camino.push((actual, nombre));
                actual = id16(p)?;
            }
            Some((None, _)) => {
                vistas.insert(actual, Some(String::new()));
                break Some(String::new());
            }
            _ => break None,
        }
    };
    for (c, nombre) in camino.into_iter().rev() {
        ruta = ruta.map(|r| {
            if r.is_empty() {
                nombre
            } else {
                format!("{r}/{nombre}")
            }
        });
        vistas.insert(c, ruta.clone());
    }
    Ok(ruta)
}

/// Los archivos en `indexando`, con su ruta bajo `raiz`, en el orden de sus carpetas (para
/// leer el disco con algo de orden).
pub fn pendientes(conn: &Connection, raiz: &Path) -> rusqlite::Result<Vec<Pendiente>> {
    let reglas = crate::espacio::reglas_de(conn).unwrap_or_default();
    let mut st = conn.prepare(&format!(
        "{}
             SELECT e.file_id, e.name, v.version_id, v.size, e.parent_id
               FROM disk_state d
               JOIN entries e ON e.file_id = d.file_id AND e.excluded = 0
               JOIN versions v ON v.version_id = e.current_version_id
              WHERE d.status = 'indexando' AND e.file_id NOT IN ocultas",
        crate::papelera::VIVAS
    ))?;
    let filas = st
        .query_map([], |r| {
            Ok((
                id16(r.get(0)?)?,
                r.get::<_, String>(1)?,
                r.get::<_, i64>(2)?,
                r.get::<_, i64>(3)?,
                r.get::<_, Option<Vec<u8>>>(4)?.map(id16).transpose()?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    // La ruta de cada carpeta, una vez: lo que cuesta depende de lo que falta por preparar, no
    // de lo grande que sea la carpeta compartida (HU-1.44).
    let mut carpetas: HashMap<[u8; 16], Option<String>> = HashMap::new();
    let mut madre = conn
        .prepare_cached("SELECT parent_id, name FROM entries WHERE file_id = ?1 AND deleted = 0")?;
    let mut v = Vec::with_capacity(filas.len());
    for (file_id, nombre, version_id, tamano, padre) in filas {
        let Some(padre) = padre else { continue };
        let Some(base) = ruta_de_carpeta(&mut madre, &mut carpetas, padre)? else {
            continue;
        };
        let rel = if base.is_empty() {
            nombre.clone()
        } else {
            format!("{base}/{nombre}")
        };
        v.push(Pendiente {
            file_id,
            version_id,
            ruta: crate::nombres::ruta_en_disco(raiz, &rel),
            sin_historial: crate::reglas::politica(&reglas, &rel, false).0
                == crate::reglas::Politica::SinHistorial,
            nombre,
            tamano: u64::try_from(tamano).unwrap_or(0),
        });
    }
    v.sort_by(|a, b| a.ruta.cmp(&b.ruta));
    Ok(v)
}

/// Lee un archivo y prepara lo que hay que guardar. Se hace en los hilos de lectura.
pub fn procesar(
    p: &Pendiente,
    param: &Parametros,
    umbral_grande: u64,
    compresor: &mut zstd::bulk::Compressor<'static>,
) -> Indexado {
    let id = p.file_id;
    let mut f = match File::open(&p.ruta) {
        Ok(f) => f,
        Err(e) => return error_de_lectura(id, &e),
    };
    let (tam_antes, mtime_antes) = match fecha_y_tamano(&f) {
        Ok(x) => x,
        Err(e) => return error_de_lectura(id, &e),
    };
    let mut cabeza = Vec::with_capacity(CABEZA);
    if let Err(e) = (&mut f).take(CABEZA as u64).read_to_end(&mut cabeza) {
        return error_de_lectura(id, &e);
    }
    let completo = (cabeza.len() as u64) < CABEZA as u64 || tam_antes == cabeza.len() as u64;
    let deteccion = categoria::detectar(&p.nombre, &cabeza, completo);
    let lector = io::Cursor::new(cabeza).chain(&mut f);
    let copiar =
        !p.sin_historial && deteccion.categoria == Categoria::Texto && tam_antes <= umbral_grande;
    let (huella, tamano, guardar) = if copiar {
        match almacen::preparar(lector, param, compresor) {
            Ok(pr) => (pr.huella, pr.tamano, Guardar::Bloques(pr)),
            Err(almacen::ErrorAlmacen::Io(e)) => return error_de_lectura(id, &e),
            Err(e) => return Indexado::Error(id, e.to_string()),
        }
    } else {
        let mut h = blake3::Hasher::new();
        let mut lector = lector;
        let mut buf = vec![0u8; 1 << 20];
        let mut total = 0u64;
        loop {
            match lector.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => {
                    h.update(&buf[..n]);
                    total += n as u64;
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return error_de_lectura(id, &e),
            }
        }
        let guardar = if deteccion.categoria == Categoria::Binario && !p.sin_historial {
            Guardar::Enlace(p.ruta.clone())
        } else {
            Guardar::Nada
        };
        (*h.finalize().as_bytes(), total, guardar)
    };
    // Si cambió mientras se leía, lo leído puede ser una mezcla: se repite más tarde.
    match fecha_y_tamano(&f) {
        Ok((t, m)) if t == tam_antes && m == mtime_antes && t == tamano => {}
        Ok(_) => return Indexado::Cambiando(id),
        Err(e) => return error_de_lectura(id, &e),
    }
    Indexado::Hecho {
        file_id: id,
        version_id: p.version_id,
        huella,
        tamano,
        mtime_ns: mtime_antes,
        deteccion,
        guardar,
    }
}

fn fecha_y_tamano(f: &File) -> io::Result<(u64, i64)> {
    let md = f.metadata()?;
    let mtime = md
        .modified()?
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX));
    Ok((md.len(), mtime))
}

fn error_de_lectura(id: [u8; 16], e: &io::Error) -> Indexado {
    // 32 y 33: ERROR_SHARING_VIOLATION y ERROR_LOCK_VIOLATION de Windows.
    match (e.kind(), e.raw_os_error()) {
        (io::ErrorKind::NotFound, _) => Indexado::Ausente(id),
        (_, Some(32 | 33)) => Indexado::EnUso(id),
        _ => Indexado::Error(id, e.to_string()),
    }
}

/// Prepara el historial de todo lo que esté en `indexando`. Bloquea hasta terminar, hasta
/// que `parar` se ponga a `true` o hasta un error del escritor. Con `pausa` a `true`, los
/// hilos esperan entre archivo y archivo.
pub fn indexar(
    cola: &Cola,
    raiz: &Path,
    opciones: Opciones,
    progreso: &Progreso,
    pausa: &AtomicBool,
    parar: &AtomicBool,
) -> Result<Resumen, String> {
    let lector =
        crate::espacio::Lector::abrir(cola.carpeta_interna()).map_err(|e| e.to_string())?;
    let conn = lector.conexion();
    let (param, umbral) = parametros(conn).map_err(|e| e.to_string())?;
    let mut lista = pendientes(conn, raiz).map_err(|e| e.to_string())?;
    drop(lector);
    let mut r = Resumen::default();
    progreso
        .total_archivos
        .store(lista.len() as u64, Ordering::SeqCst);
    progreso
        .total_bytes
        .store(lista.iter().map(|p| p.tamano).sum(), Ordering::SeqCst);
    progreso.hechos_archivos.store(0, Ordering::SeqCst);
    progreso.hechos_bytes.store(0, Ordering::SeqCst);
    progreso.con_problemas.store(0, Ordering::SeqCst);
    // Dos pasadas: la segunda, solo con los que cambiaron mientras se leían.
    for pasada in 0..2 {
        if lista.is_empty() || parar.load(Ordering::SeqCst) {
            break;
        }
        if pasada == 1 {
            std::thread::sleep(Duration::from_secs(2));
        }
        let cambiando = una_pasada(
            cola, &lista, &param, umbral, opciones, progreso, pausa, parar, &mut r,
        )?;
        lista.retain(|p| cambiando.contains(&p.file_id));
    }
    r.parado = parar.load(Ordering::SeqCst);
    // Los que siguen cambiando se quedan en `indexando`: los verá el reconciliador (set E)
    // o la próxima pasada.
    r.con_problemas += lista.len() as u64;
    Ok(r)
}

/// Parámetros del almacén y umbral de archivo grande del espacio.
pub fn parametros(conn: &Connection) -> rusqlite::Result<(Parametros, u64)> {
    conn.query_row(
        "SELECT chunk_min, chunk_avg, chunk_max, pack_size, zstd_level, large_file_threshold
           FROM space",
        [],
        |r| {
            let u = |i: usize| -> rusqlite::Result<usize> {
                Ok(usize::try_from(r.get::<_, i64>(i)?).unwrap_or(0))
            };
            Ok((
                Parametros {
                    minimo: u(0)?,
                    medio: u(1)?,
                    maximo: u(2)?,
                    tam_paquete: u(3)? as u64,
                    nivel_zstd: r.get(4)?,
                },
                u(5)? as u64,
            ))
        },
    )
}

#[allow(clippy::too_many_arguments)]
fn una_pasada(
    cola: &Cola,
    lista: &[Pendiente],
    param: &Parametros,
    umbral: u64,
    opciones: Opciones,
    progreso: &Progreso,
    pausa: &AtomicBool,
    parar: &AtomicBool,
    r: &mut Resumen,
) -> Result<Vec<[u8; 16]>, String> {
    let lista = Arc::new(lista.to_vec());
    let siguiente = Arc::new(AtomicUsize::new(0));
    let hilos = opciones.hilos.max(1);
    let (tx, rx) = mpsc::sync_channel::<Indexado>(hilos * 4);
    let mut cambiando = Vec::new();
    let resultado = std::thread::scope(|s| -> Result<(), String> {
        for i in 0..hilos {
            let tx = tx.clone();
            let lista = lista.clone();
            let siguiente = siguiente.clone();
            std::thread::Builder::new()
                .name(format!("atm-indexar-{i}"))
                .spawn_scoped(s, move || {
                    let Ok(mut compresor) = almacen::compresor(param) else {
                        return;
                    };
                    loop {
                        // También espera mientras falta espacio en el disco (HU-1.40): la
                        // primera copia de un texto ocuparía lo que no hay.
                        while (pausa.load(Ordering::SeqCst) || cola.sin_espacio())
                            && !parar.load(Ordering::SeqCst)
                        {
                            std::thread::sleep(Duration::from_millis(100));
                        }
                        if parar.load(Ordering::SeqCst) {
                            return;
                        }
                        let n = siguiente.fetch_add(1, Ordering::SeqCst);
                        let Some(p) = lista.get(n) else {
                            return;
                        };
                        let x = procesar(p, param, umbral, &mut compresor);
                        if tx.send(x).is_err() {
                            return;
                        }
                    }
                })
                .map_err(|e| e.to_string())?;
        }
        drop(tx);
        let mut lote: Vec<Indexado> = Vec::new();
        let mut bytes_lote = 0u64;
        let mut ultimo = Instant::now();
        let enviar = |lote: &mut Vec<Indexado>, r: &mut Resumen| -> Result<(), String> {
            if lote.is_empty() {
                return Ok(());
            }
            let bytes: u64 = lote.iter().map(Indexado::bytes).sum();
            let n = lote.len() as u64;
            let hecho = cola.guardar_indexados(std::mem::take(lote))?;
            r.archivos += hecho.archivos;
            r.bytes += bytes;
            r.textos += hecho.textos;
            r.enlaces += hecho.enlaces;
            r.enlaces_fallidos += hecho.enlaces_fallidos;
            r.sin_copia += hecho.sin_copia;
            r.sospechosos += hecho.sospechosos;
            r.con_problemas += hecho.con_problemas;
            r.bytes_en_paquetes += hecho.bytes_en_paquetes;
            progreso
                .hechos_archivos
                .fetch_add(n - hecho.cambiando, Ordering::SeqCst);
            progreso.hechos_bytes.fetch_add(bytes, Ordering::SeqCst);
            progreso
                .con_problemas
                .fetch_add(hecho.con_problemas, Ordering::SeqCst);
            Ok(())
        };
        for x in rx {
            if let Indexado::Cambiando(id) = &x {
                cambiando.push(*id);
            }
            bytes_lote += match &x {
                Indexado::Hecho {
                    guardar: Guardar::Bloques(p),
                    ..
                } => p.bytes_en_paquete(),
                _ => 0,
            };
            lote.push(x);
            if bytes_lote >= opciones.bytes_por_lote
                || lote.len() >= opciones.archivos_por_lote
                || ultimo.elapsed() > Duration::from_secs(2)
            {
                if let Err(e) = enviar(&mut lote, r) {
                    parar.store(true, Ordering::SeqCst);
                    return Err(e);
                }
                bytes_lote = 0;
                ultimo = Instant::now();
            }
        }
        enviar(&mut lote, r)
    });
    resultado?;
    Ok(cambiando)
}

/// Lo que hizo el escritor con un lote.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HechoLote {
    /// Archivos completados.
    pub archivos: u64,
    /// Textos guardados por bloques.
    pub textos: u64,
    /// Documentos con enlace duro.
    pub enlaces: u64,
    /// Enlaces que no se pudieron hacer.
    pub enlaces_fallidos: u64,
    /// Solo con la huella.
    pub sin_copia: u64,
    /// Con la extensión engañosa.
    pub sospechosos: u64,
    /// En uso, desaparecidos o con error.
    pub con_problemas: u64,
    /// Cambiaron mientras se leían (siguen en `indexando`).
    pub cambiando: u64,
    /// Bytes nuevos en los paquetes.
    pub bytes_en_paquetes: u64,
}
