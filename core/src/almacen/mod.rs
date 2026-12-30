//! Almacén de versiones por bloques (TT-0.05; ARQ 6.1.1, D-24, D-33, ESC-04).
//!
//! Desde el set C de la fase 1, el almacén de una carpeta compartida se abre con
//! [`Almacen::abrir_espacio`]: los parámetros salen de la fila `space` de `space.sqlite`
//! (en una base migrada de la v1, se copian una vez de `parametros.txt`) y los paquetes
//! están en `<carpeta interna>\packs`. [`Almacen::crear`] y [`Almacen::abrir`] siguen
//! sirviendo para los almacenes sueltos de las pruebas de TT-0.05.
//!
//! Los bloques se pueden preparar fuera del escritor ([`preparar`]: trocear, huella y
//! comprimir, en varios hilos) y guardarse después en un lote ([`Lote::guardar_preparado`]).
//!
//! Cada contenido se trocea con FastCDC (cortes decididos por el propio contenido), cada
//! bloque se identifica con BLAKE3, se comprime con zstd (o se guarda sin comprimir si zstd
//! no ahorra al menos un 5 %) y se añade **una sola vez** a un paquete de solo añadir
//! (`packs\NNNNNN.pack`). El índice (qué bloque está en qué paquete y dónde) y la lista de
//! bloques de cada contenido (su *manifiesto*) viven en las tablas `packs`, `chunks` y
//! `contents` de `space.sqlite` (esquema real de `docs/esquema/space.sql`).
//!
//! # Escritura por lotes
//!
//! Se guarda dentro de un [`Lote`]: los bloques se escriben en el paquete **antes y fuera
//! de la transacción**; [`Lote::confirmar`] hace un único `fsync` de los paquetes tocados y
//! después, en una transacción, añade el índice y avanza `packs.size`. Si el proceso muere
//! antes, el paquete tiene bytes de más que nadie conoce: al abrir, cada paquete abierto se
//! **recorta** a su `packs.size` (el último punto confirmado).
//!
//! # Lectura
//!
//! Todo bloque se verifica contra su huella al leerlo, y el contenido entero contra la suya
//! al terminar. La descompresión tiene siempre un límite de salida igual al tamaño que dice
//! el índice, que a su vez no puede pasar del tamaño máximo de bloque (SEC-31). Un índice que
//! apunta fuera del paquete o declara tamaños imposibles da error, nunca lee fuera.
//!
//! # Formato de un paquete
//!
//! Cabecera `ATMPAQ01` (8 bytes) y, por cada bloque, un registro:
//! `tipo (1 byte: 0 sin comprimir, 1 zstd) · huella del bloque (32 bytes) · datos`.
//! La huella va también dentro del paquete para poder rehacer el índice si se perdiera la
//! base de datos, y para detectar un índice que apunta al registro equivocado.

pub mod variantes;

use std::collections::{HashMap, HashSet};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};

use crate::db::{self, DbError, DbKind};
use crate::esperas;

/// Huella BLAKE3 de 32 bytes.
pub type Huella = [u8; 32];

/// Cabecera de todo paquete.
pub const CABECERA_PAQUETE: &[u8; 8] = b"ATMPAQ01";
/// Bytes de cabecera de cada registro: tipo y huella.
pub const CABECERA_REGISTRO: usize = 1 + 32;
const TIPO_CRUDO: u8 = 0;
const TIPO_ZSTD: u8 = 1;
/// Tamaño de una entrada del manifiesto: huella y longitud (u32, little-endian).
const ENTRADA_MANIFIESTO: usize = 32 + 4;
/// Nombre del archivo de parámetros dentro del almacén.
const ARCHIVO_PARAMETROS: &str = "parametros.txt";
/// Los parámetros tal como están en la fila `space` (NULL en una base de la v1).
type FilaParametros = (
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
    Option<i64>,
);

/// Media de bloque por encima del umbral de archivo grande (ARQ 6.1.1, ESC-04): 1 MiB.
const MEDIO_ARCHIVO_GRANDE: i64 = 1_048_576;

/// Tamaños de troceo, de paquete y nivel de compresión de un almacén.
///
/// Se fijan al crear el almacén y se guardan con él: leer con otro tamaño máximo de bloque
/// rechazaría bloques válidos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parametros {
    /// Tamaño mínimo de bloque (bytes).
    pub minimo: usize,
    /// Tamaño medio de bloque (bytes).
    pub medio: usize,
    /// Tamaño máximo de bloque (bytes). También es el límite de descompresión.
    pub maximo: usize,
    /// Al llegar a este tamaño, un paquete se sella y se abre otro.
    pub tam_paquete: u64,
    /// Nivel de zstd.
    pub nivel_zstd: i32,
}

impl Parametros {
    /// Propuesta de la arquitectura (6.1.1): 16 KB / 64 KB / 256 KB, paquetes de 128 MB.
    pub const PROPUESTOS: Parametros = Parametros {
        minimo: 16 * 1024,
        medio: 64 * 1024,
        maximo: 256 * 1024,
        tam_paquete: 128 * 1024 * 1024,
        nivel_zstd: 3,
    };

    /// Los propuestos con otro tamaño medio: mínimo = medio / 4, máximo = medio × 4.
    pub fn con_medio(medio: usize) -> Parametros {
        Parametros {
            minimo: medio / 4,
            medio,
            maximo: medio * 4,
            ..Self::PROPUESTOS
        }
    }

    /// Comprueba que FastCDC los admite y que tienen sentido.
    pub fn validar(&self) -> Result<(), ErrorAlmacen> {
        use fastcdc::v2020::{
            AVERAGE_MAX, AVERAGE_MIN, MAXIMUM_MAX, MAXIMUM_MIN, MINIMUM_MAX, MINIMUM_MIN,
        };
        let mal = |m: &str| Err(ErrorAlmacen::Parametros(m.to_string()));
        if !(MINIMUM_MIN..=MINIMUM_MAX).contains(&self.minimo)
            || !(AVERAGE_MIN..=AVERAGE_MAX).contains(&self.medio)
            || !(MAXIMUM_MIN..=MAXIMUM_MAX).contains(&self.maximo)
        {
            return mal("tamaños de bloque fuera de lo que admite FastCDC");
        }
        if ![self.minimo, self.medio, self.maximo]
            .iter()
            .all(|x| x.is_multiple_of(2))
        {
            return mal("los tamaños de bloque deben ser pares");
        }
        if !(self.minimo <= self.medio && self.medio <= self.maximo) {
            return mal("debe cumplirse mínimo ≤ medio ≤ máximo");
        }
        if self.tam_paquete < 1024 * 1024 {
            return mal("el tamaño de paquete debe ser de al menos 1 MB");
        }
        if !(1..=19).contains(&self.nivel_zstd) {
            return mal("nivel de zstd fuera de 1..=19");
        }
        Ok(())
    }

    fn a_texto(&self) -> String {
        format!(
            "minimo={}\nmedio={}\nmaximo={}\ntam_paquete={}\nnivel_zstd={}\n",
            self.minimo, self.medio, self.maximo, self.tam_paquete, self.nivel_zstd
        )
    }

    fn de_texto(t: &str) -> Result<Parametros, ErrorAlmacen> {
        let mut v: HashMap<&str, &str> = HashMap::new();
        for linea in t.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let (k, x) = linea
                .split_once('=')
                .ok_or_else(|| ErrorAlmacen::Parametros(format!("línea sin '=': {linea}")))?;
            v.insert(k.trim(), x.trim());
        }
        fn num<T: std::str::FromStr>(v: &HashMap<&str, &str>, k: &str) -> Result<T, ErrorAlmacen> {
            v.get(k)
                .and_then(|x| x.parse().ok())
                .ok_or_else(|| ErrorAlmacen::Parametros(format!("falta o no es válido: {k}")))
        }
        let p = Parametros {
            minimo: num(&v, "minimo")?,
            medio: num(&v, "medio")?,
            maximo: num(&v, "maximo")?,
            tam_paquete: num(&v, "tam_paquete")?,
            nivel_zstd: num(&v, "nivel_zstd")?,
        };
        p.validar()?;
        Ok(p)
    }

    /// Lo más que puede ocupar un registro de bloque en un paquete.
    fn max_registro(&self) -> u64 {
        (CABECERA_REGISTRO + zstd::zstd_safe::compress_bound(self.maximo)) as u64
    }
}

/// Errores del almacén.
#[derive(Debug, thiserror::Error)]
pub enum ErrorAlmacen {
    /// Error de entrada/salida.
    #[error("error de disco: {0}")]
    Io(#[from] io::Error),
    /// Error de la base de datos.
    #[error("{0}")]
    Db(#[from] DbError),
    /// Parámetros no válidos o archivo de parámetros dañado.
    #[error("parámetros del almacén no válidos: {0}")]
    Parametros(String),
    /// El contenido pedido no está en el almacén.
    #[error("el contenido {} no está en el almacén", hex(.0))]
    NoExiste(Huella),
    /// Un bloque no se puede leer o no coincide con su huella.
    #[error("bloque dañado {}: {motivo}", hex(.bloque))]
    BloqueDanado {
        /// Huella del bloque.
        bloque: Huella,
        /// Qué falló.
        motivo: String,
    },
    /// Todos los bloques están bien, pero el contenido completo no coincide con su huella.
    #[error("el contenido {} reconstruido no coincide con su huella", hex(.0))]
    ContenidoDanado(Huella),
    /// El índice tiene datos imposibles (manifiesto mal formado, tamaños, posiciones).
    #[error("índice dañado: {0}")]
    IndiceDanado(String),
    /// Un paquete es más corto que lo confirmado: se han perdido datos ya confirmados.
    #[error(
        "el paquete {paquete} mide {real} bytes y tenía {confirmado} confirmados: faltan datos"
    )]
    PaqueteIncompleto {
        /// Número de paquete.
        paquete: i64,
        /// Bytes confirmados en el índice.
        confirmado: u64,
        /// Bytes que mide el archivo.
        real: u64,
    },
}

impl From<rusqlite::Error> for ErrorAlmacen {
    fn from(e: rusqlite::Error) -> Self {
        ErrorAlmacen::Db(DbError::Sqlite(e))
    }
}

/// Huella en hexadecimal.
pub fn hex(h: &Huella) -> String {
    h.iter().map(|b| format!("{b:02x}")).collect()
}

/// Lee una huella en hexadecimal.
pub fn de_hex(t: &str) -> Option<Huella> {
    let t = t.trim();
    if t.len() != 64 || !t.is_ascii() {
        return None;
    }
    let mut h = [0u8; 32];
    for (i, b) in h.iter_mut().enumerate() {
        *b = u8::from_str_radix(&t[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(h)
}

fn ahora_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn a_i64(x: u64) -> Result<i64, ErrorAlmacen> {
    i64::try_from(x).map_err(|_| ErrorAlmacen::IndiceDanado(format!("valor demasiado grande: {x}")))
}

fn a_u64(x: i64, que: &str) -> Result<u64, ErrorAlmacen> {
    u64::try_from(x).map_err(|_| ErrorAlmacen::IndiceDanado(format!("{que} negativo: {x}")))
}

/// Qué pasó al abrir: cuánto se recortó de los paquetes abiertos y cuáles se sellaron.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Apertura {
    /// Paquetes recortados al último punto confirmado y bytes quitados a cada uno.
    pub recortes: Vec<(i64, u64)>,
    /// Paquetes que se quedaron sin sellar (el proceso murió al cambiar de paquete) y se
    /// sellan al abrir: todos los abiertos menos el último (TT-0.05, hallazgo 2).
    pub sellados: Vec<i64>,
}

/// Un bloque ya troceado, con su huella y comprimido (o no, si no ahorra un 5 %).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BloquePreparado {
    /// Huella del bloque sin comprimir.
    pub huella: Huella,
    /// Tamaño sin comprimir.
    pub crudo: u32,
    /// Tipo de registro (sin comprimir o zstd).
    tipo: u8,
    /// Lo que se escribe en el paquete tras la cabecera.
    cuerpo: Vec<u8>,
}

/// Un contenido troceado y listo para guardar en un lote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preparado {
    /// Huella del contenido completo.
    pub huella: Huella,
    /// Tamaño del contenido.
    pub tamano: u64,
    /// Sus bloques, en orden (con repetidos si el contenido repite bloques).
    pub bloques: Vec<BloquePreparado>,
}

impl BloquePreparado {
    /// Bytes que ocuparía en un paquete, cabecera incluida (0 si es un repetido dentro del
    /// mismo contenido, que no se vuelve a escribir).
    pub fn bytes_en_paquete(&self) -> u64 {
        if self.cuerpo.is_empty() && self.crudo > 0 {
            0
        } else {
            (CABECERA_REGISTRO + self.cuerpo.len()) as u64
        }
    }
}

impl Preparado {
    /// Bytes que ocuparían sus bloques en un paquete, cabeceras incluidas (sin quitar los
    /// que ya estén guardados).
    pub fn bytes_en_paquete(&self) -> u64 {
        self.bloques
            .iter()
            .map(|b| (CABECERA_REGISTRO + b.cuerpo.len()) as u64)
            .sum()
    }
}

/// Comprime un bloque si ahorra al menos un 5 %.
fn comprimir(
    compresor: &mut zstd::bulk::Compressor<'static>,
    datos: &[u8],
) -> Result<(u8, Vec<u8>), ErrorAlmacen> {
    let comprimido = compresor.compress(datos)?;
    // Si zstd no ahorra al menos un 5 %, sin comprimir: leerlo luego es gratis.
    Ok(
        if (comprimido.len() as u64) * 100 <= (datos.len() as u64) * 95 {
            (TIPO_ZSTD, comprimido)
        } else {
            (TIPO_CRUDO, datos.to_vec())
        },
    )
}

/// Compresor con el nivel de los parámetros, para [`preparar`] en otro hilo.
pub fn compresor(param: &Parametros) -> Result<zstd::bulk::Compressor<'static>, ErrorAlmacen> {
    Ok(zstd::bulk::Compressor::new(param.nivel_zstd)?)
}

/// Trocea lo que se lea de `lector`, calcula las huellas y comprime cada bloque, sin tocar
/// el almacén: se puede hacer en cualquier hilo. Guarda en memoria lo comprimido, así que es
/// para contenidos de tamaño acotado (los textos hasta el umbral de archivo grande).
pub fn preparar(
    lector: impl Read,
    param: &Parametros,
    compresor: &mut zstd::bulk::Compressor<'static>,
) -> Result<Preparado, ErrorAlmacen> {
    let troceo = fastcdc::v2020::StreamCDC::new(lector, param.minimo, param.medio, param.maximo);
    let mut total = blake3::Hasher::new();
    let mut p = Preparado {
        huella: [0; 32],
        tamano: 0,
        bloques: Vec::new(),
    };
    let mut vistos: HashSet<Huella> = HashSet::new();
    for trozo in troceo {
        let trozo = trozo.map_err(|e| match e {
            fastcdc::v2020::Error::IoError(e) => ErrorAlmacen::Io(e),
            otro => ErrorAlmacen::Io(io::Error::other(otro.to_string())),
        })?;
        let datos = trozo.data;
        total.update(&datos);
        let h = *blake3::hash(&datos).as_bytes();
        let crudo = u32::try_from(datos.len())
            .map_err(|_| ErrorAlmacen::Parametros("bloque demasiado grande".into()))?;
        p.tamano += datos.len() as u64;
        // Un bloque repetido dentro del mismo contenido se comprime una vez.
        let (tipo, cuerpo) = if vistos.insert(h) {
            comprimir(compresor, &datos)?
        } else {
            (TIPO_CRUDO, Vec::new())
        };
        p.bloques.push(BloquePreparado {
            huella: h,
            crudo,
            tipo,
            cuerpo,
        });
    }
    p.huella = *total.finalize().as_bytes();
    Ok(p)
}

/// Resultado de guardar un contenido.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guardado {
    /// Huella del contenido completo.
    pub huella: Huella,
    /// Tamaño del contenido.
    pub tamano: u64,
    /// Bloques en que se ha troceado.
    pub bloques: u64,
    /// De ellos, cuántos no estaban ya en el almacén.
    pub bloques_nuevos: u64,
    /// Bytes añadidos a los paquetes por este contenido (cabeceras incluidas).
    pub bytes_nuevos: u64,
    /// El contenido completo ya estaba guardado.
    pub ya_existia: bool,
}

/// Cifras del almacén.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Estadisticas {
    /// Contenidos distintos.
    pub contenidos: u64,
    /// Bloques distintos.
    pub bloques: u64,
    /// Suma de tamaños de los bloques sin comprimir.
    pub bytes_crudos: u64,
    /// Suma de lo que ocupan los bloques en los paquetes (cabeceras incluidas).
    pub bytes_guardados: u64,
    /// Paquetes.
    pub paquetes: u64,
    /// Bytes confirmados de todos los paquetes (con sus cabeceras).
    pub bytes_paquetes: u64,
    /// Tamaño de `space.sqlite` y su WAL.
    pub bytes_indice: u64,
}

/// Resultado de comprobar todo el almacén.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verificacion {
    /// Bloques leídos y comprobados.
    pub bloques_comprobados: u64,
    /// Bloques que no se pueden leer o no coinciden con su huella, con el motivo.
    pub bloques_danados: Vec<(Huella, String)>,
    /// Contenidos que usan algún bloque dañado.
    pub contenidos_afectados: Vec<Huella>,
    /// Contenidos comprobados.
    pub contenidos: u64,
}

#[derive(Debug)]
struct PaqueteAbierto {
    id: i64,
    archivo: File,
    /// Bytes confirmados en el índice.
    confirmado: u64,
    /// Fin actual del archivo (lo confirmado más lo escrito en el lote).
    fin: u64,
}

/// Un almacén abierto solo para leer ([`Almacen::para_leer`]): reconstruye contenidos por
/// bloques y lee los guardados enteros en `whole\`, sin escribir nada.
#[derive(Debug)]
pub struct Lectura(Almacen);

impl Lectura {
    /// La conexión (de solo lectura) con `space.sqlite`: para leer la lista en la misma
    /// transacción que los contenidos (la comprobación de coherencia, HU-1.42).
    pub fn conexion(&self) -> &Connection {
        &self.0.db
    }

    /// Los parámetros del almacén (tamaños de bloque y nivel de zstd).
    pub fn parametros(&self) -> Parametros {
        self.0.parametros()
    }

    /// Reconstruye un contenido guardado por bloques, verificando cada bloque y el total.
    ///
    /// # Errors
    ///
    /// Si no está, o algún bloque está dañado.
    pub fn reconstruir(
        &mut self,
        h: &Huella,
        salida: &mut impl Write,
    ) -> Result<u64, ErrorAlmacen> {
        self.0.reconstruir(h, salida)
    }

    /// El contenido entero de una versión según cómo se guardó (`chunks` o `whole`), en
    /// memoria. Comprueba la huella también en los enteros (un enlace de `whole\` puede
    /// haberse reescrito fuera: entonces no es esa versión).
    ///
    /// # Errors
    ///
    /// Si no está o no coincide con su huella.
    pub fn contenido(&mut self, h: &Huella, storage: &str) -> Result<Vec<u8>, ErrorAlmacen> {
        let mut v = Vec::new();
        self.escribir(h, storage, &mut v)?;
        Ok(v)
    }

    /// Como [`Lectura::contenido`], escribiendo en `salida` (para sacar una copia a disco).
    ///
    /// # Errors
    ///
    /// Si no está o no coincide con su huella.
    pub fn escribir(
        &mut self,
        h: &Huella,
        storage: &str,
        salida: &mut impl Write,
    ) -> Result<u64, ErrorAlmacen> {
        match storage {
            "chunks" => self.0.reconstruir(h, salida),
            "whole" => {
                let ruta = self.0.dir.join("whole").join(hex(h));
                let mut f = File::open(&ruta).map_err(|_| ErrorAlmacen::NoExiste(*h))?;
                let mut hasher = blake3::Hasher::new();
                let mut buf = vec![0u8; 1 << 20];
                let mut total = 0u64;
                loop {
                    let n = f.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    hasher.update(&buf[..n]);
                    salida.write_all(&buf[..n])?;
                    total += n as u64;
                }
                if hasher.finalize().as_bytes() != h {
                    return Err(ErrorAlmacen::ContenidoDanado(*h));
                }
                Ok(total)
            }
            _ => Err(ErrorAlmacen::NoExiste(*h)),
        }
    }
}

/// Un almacén abierto. Un solo escritor a la vez.
pub struct Almacen {
    dir: PathBuf,
    db: Connection,
    param: Parametros,
    abierto: Option<PaqueteAbierto>,
    lectores: HashMap<i64, File>,
    descompresor: zstd::bulk::Decompressor<'static>,
    compresor: zstd::bulk::Compressor<'static>,
}

impl std::fmt::Debug for Almacen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Almacen")
            .field("dir", &self.dir)
            .field("param", &self.param)
            .field("abierto", &self.abierto)
            .finish_non_exhaustive()
    }
}

impl Almacen {
    /// Crea un almacén nuevo en `dir`, que debe no existir o estar vacía.
    pub fn crear(dir: &Path, param: Parametros) -> Result<Almacen, ErrorAlmacen> {
        param.validar()?;
        std::fs::create_dir_all(dir.join("packs"))?;
        let ya = std::fs::read_dir(dir)?.filter_map(Result::ok).count();
        if ya > 1 || std::fs::read_dir(dir.join("packs"))?.next().is_some() {
            return Err(ErrorAlmacen::Parametros(format!(
                "{} no está vacía",
                dir.display()
            )));
        }
        let mut f = File::create(dir.join(ARCHIVO_PARAMETROS))?;
        f.write_all(param.a_texto().as_bytes())?;
        f.sync_all()?;
        Ok(Self::abrir(dir)?.0)
    }

    /// Abre un almacén existente y recorta los paquetes abiertos al último punto confirmado.
    pub fn abrir(dir: &Path) -> Result<(Almacen, Apertura), ErrorAlmacen> {
        let texto = std::fs::read_to_string(dir.join(ARCHIVO_PARAMETROS))?;
        let param = Parametros::de_texto(&texto)?;
        let db = db::open(&dir.join("space.sqlite"), DbKind::Space)?;
        let mut alm = Almacen {
            dir: dir.to_path_buf(),
            db,
            param,
            abierto: None,
            lectores: HashMap::new(),
            descompresor: zstd::bulk::Decompressor::new()?,
            compresor: zstd::bulk::Compressor::new(param.nivel_zstd)?,
        };
        let apertura = alm.recortar_abiertos()?;
        Ok((alm, apertura))
    }

    /// Abre el almacén de una carpeta compartida: `space.sqlite` y `packs\` de su carpeta
    /// interna, con los parámetros de la fila `space`. Si la base viene de la v1 y no los
    /// tiene, se copian una vez de `parametros.txt` (MODELO-DATOS 3.3, punto 4 del set I).
    /// Nunca crea la base: si no existe, es un error.
    pub fn abrir_espacio(carpeta_interna: &Path) -> Result<(Almacen, Apertura), ErrorAlmacen> {
        let archivo = carpeta_interna.join("space.sqlite");
        if !archivo.is_file() {
            return Err(ErrorAlmacen::Io(io::Error::new(
                io::ErrorKind::NotFound,
                format!("no existe {}", archivo.display()),
            )));
        }
        let db = db::open(&archivo, DbKind::Space)?;
        let fila: Option<FilaParametros> = db
            .query_row(
                "SELECT chunk_min, chunk_avg, chunk_max, pack_size, zstd_level FROM space",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?;
        let Some(fila) = fila else {
            return Err(ErrorAlmacen::Parametros(
                "space.sqlite no tiene la fila del espacio".into(),
            ));
        };
        let param = match fila {
            (Some(min), Some(med), Some(max), Some(paq), Some(z)) => {
                let usize_de = |x: i64| {
                    usize::try_from(x).map_err(|_| {
                        ErrorAlmacen::Parametros(format!("valor imposible en space: {x}"))
                    })
                };
                Parametros {
                    minimo: usize_de(min)?,
                    medio: usize_de(med)?,
                    maximo: usize_de(max)?,
                    tam_paquete: a_u64(paq, "space.pack_size")?,
                    nivel_zstd: i32::try_from(z)
                        .map_err(|_| ErrorAlmacen::Parametros(format!("zstd_level {z}")))?,
                }
            }
            _ => {
                // Base de la v1: se copian de parametros.txt, una sola vez (el disparador
                // `space_params_inmutables` impide cambiarlos después).
                let texto = std::fs::read_to_string(carpeta_interna.join(ARCHIVO_PARAMETROS))
                    .map_err(|e| {
                        ErrorAlmacen::Parametros(format!(
                            "la base no tiene parámetros y no se puede leer {ARCHIVO_PARAMETROS}: {e}"
                        ))
                    })?;
                let p = Parametros::de_texto(&texto)?;
                db.execute(
                    "UPDATE space SET chunk_min = ?1, chunk_avg = ?2, chunk_max = ?3, \
                     chunk_large_avg = ?4, pack_size = ?5, zstd_level = ?6",
                    params![
                        a_i64(p.minimo as u64)?,
                        a_i64(p.medio as u64)?,
                        a_i64(p.maximo as u64)?,
                        MEDIO_ARCHIVO_GRANDE,
                        a_i64(p.tam_paquete)?,
                        p.nivel_zstd
                    ],
                )?;
                p
            }
        };
        param.validar()?;
        let mut alm = Almacen {
            dir: carpeta_interna.to_path_buf(),
            db,
            param,
            abierto: None,
            lectores: HashMap::new(),
            descompresor: zstd::bulk::Decompressor::new()?,
            compresor: zstd::bulk::Compressor::new(param.nivel_zstd)?,
        };
        std::fs::create_dir_all(carpeta_interna.join("packs"))?;
        let apertura = alm.recortar_abiertos()?;
        Ok((alm, apertura))
    }

    /// Abre el almacén de un espacio **solo para leer**, a la vez que el escritor único lo
    /// tiene abierto (set F de la fase 1: abrir, guardar y comparar versiones con la app en
    /// marcha). Abre la base en modo lectura, sin migrarla, y no repara nada (eso lo hace el
    /// escritor con [`Almacen::abrir_espacio`]) y solo lee lo confirmado: un bloque cuyo paquete aún no
    /// tiene esos bytes confirmados en el índice se rechaza, como siempre.
    ///
    /// # Errors
    ///
    /// Si no existe la base o sus parámetros no están (base de la v1 sin abrir nunca).
    pub fn para_leer(carpeta_interna: &Path) -> Result<Lectura, ErrorAlmacen> {
        let archivo = carpeta_interna.join("space.sqlite");
        if !archivo.is_file() {
            return Err(ErrorAlmacen::Io(io::Error::new(
                io::ErrorKind::NotFound,
                format!("no existe {}", archivo.display()),
            )));
        }
        let db = db::open_lectura(&archivo, DbKind::Space)?;
        let (min, med, max, paq, z): (i64, i64, i64, i64, i64) = db
            .query_row(
                "SELECT chunk_min, chunk_avg, chunk_max, pack_size, zstd_level FROM space",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .map_err(|e| ErrorAlmacen::Parametros(format!("sin parámetros del almacén: {e}")))?;
        let usize_de = |x: i64| {
            usize::try_from(x)
                .map_err(|_| ErrorAlmacen::Parametros(format!("valor imposible en space: {x}")))
        };
        let param = Parametros {
            minimo: usize_de(min)?,
            medio: usize_de(med)?,
            maximo: usize_de(max)?,
            tam_paquete: a_u64(paq, "space.pack_size")?,
            nivel_zstd: i32::try_from(z)
                .map_err(|_| ErrorAlmacen::Parametros(format!("zstd_level {z}")))?,
        };
        param.validar()?;
        Ok(Lectura(Almacen {
            dir: carpeta_interna.to_path_buf(),
            db,
            param,
            abierto: None,
            lectores: HashMap::new(),
            descompresor: zstd::bulk::Decompressor::new()?,
            compresor: zstd::bulk::Compressor::new(param.nivel_zstd)?,
        }))
    }

    /// La conexión con `space.sqlite`: la del escritor único (`core::cola`), que guarda en
    /// las mismas transacciones el índice del almacén y lo demás.
    pub(crate) fn conexion(&mut self) -> &mut Connection {
        &mut self.db
    }

    /// Parámetros del almacén.
    pub fn parametros(&self) -> Parametros {
        self.param
    }

    /// Carpeta del almacén.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Ruta del paquete `id`.
    pub fn ruta_paquete(&self, id: i64) -> PathBuf {
        self.dir.join("packs").join(format!("{id:06}.pack"))
    }

    fn recortar_abiertos(&mut self) -> Result<Apertura, ErrorAlmacen> {
        let mut ap = Apertura::default();
        let abiertos: Vec<(i64, i64)> = self
            .db
            .prepare("SELECT pack_id, size FROM packs WHERE sealed = 0 ORDER BY pack_id")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<Result<_, _>>()?;
        for &(id, size) in &abiertos {
            let confirmado = a_u64(size, "packs.size")?;
            let ruta = self.ruta_paquete(id);
            let archivo = match OpenOptions::new().read(true).write(true).open(&ruta) {
                Ok(f) => f,
                Err(e) if e.kind() == io::ErrorKind::NotFound && confirmado == 0 => {
                    // Se registró el paquete y se murió antes de crear el archivo.
                    continue;
                }
                Err(e) => return Err(e.into()),
            };
            let real = archivo.metadata()?.len();
            if real < confirmado {
                return Err(ErrorAlmacen::PaqueteIncompleto {
                    paquete: id,
                    confirmado,
                    real,
                });
            }
            if real > confirmado {
                archivo.set_len(confirmado)?;
                archivo.sync_all()?;
                ap.recortes.push((id, real - confirmado));
            }
        }
        // Solo el último puede seguir abierto; los demás se quedaron así porque el proceso
        // murió justo al cambiar de paquete (TT-0.05, hallazgo 2). No se pierde nada.
        if let Some((ultimo, _)) = abiertos.last() {
            for (id, _) in &abiertos {
                if id < ultimo {
                    self.db
                        .execute("UPDATE packs SET sealed = 1 WHERE pack_id = ?1", [id])?;
                    ap.sellados.push(*id);
                }
            }
        }
        Ok(ap)
    }

    /// Empieza un lote de escritura.
    pub fn lote(&mut self) -> Lote<'_> {
        Lote {
            alm: self,
            filas_bloques: Vec::new(),
            filas_contenidos: Vec::new(),
            bloques_pendientes: HashSet::new(),
            contenidos_pendientes: HashSet::new(),
            tocados: Vec::new(),
            confirmado: false,
        }
    }

    /// Paquete donde escribir: el abierto o, si no hay, el último sin sellar o uno nuevo.
    fn paquete_para_escribir(&mut self) -> Result<&mut PaqueteAbierto, ErrorAlmacen> {
        if self.abierto.is_none() {
            let fila: Option<(i64, i64)> = self
                .db
                .query_row(
                    "SELECT pack_id, size FROM packs WHERE sealed = 0 \
                     ORDER BY pack_id DESC LIMIT 1",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            match fila {
                Some((id, s)) => self.abrir_paquete(id, a_u64(s, "packs.size")?)?,
                None => self.crear_paquete()?,
            }
        }
        self.abierto
            .as_mut()
            .ok_or_else(|| ErrorAlmacen::IndiceDanado("sin paquete abierto".into()))
    }

    /// Registra un paquete nuevo (vacío) y lo deja abierto para escribir.
    fn crear_paquete(&mut self) -> Result<(), ErrorAlmacen> {
        self.db.execute(
            "INSERT INTO packs (size, sealed, created_at) VALUES (0, 0, ?1)",
            [ahora_ms()],
        )?;
        let id = self.db.last_insert_rowid();
        // Si ya hay un archivo con ese número, es de un paquete que el índice perdió al irse la
        // luz (`D-94`): nadie apunta a él, y lo que tenga puede estar a medias.
        match std::fs::remove_file(self.ruta_paquete(id)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e.into()),
            _ => self.abrir_paquete(id, 0),
        }
    }

    fn abrir_paquete(&mut self, id: i64, confirmado: u64) -> Result<(), ErrorAlmacen> {
        let mut archivo = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(self.ruta_paquete(id))?;
        let mut fin = archivo.metadata()?.len();
        if fin == 0 {
            archivo.write_all(CABECERA_PAQUETE)?;
            fin = CABECERA_PAQUETE.len() as u64;
        }
        archivo.seek(SeekFrom::Start(fin))?;
        self.abierto = Some(PaqueteAbierto {
            id,
            archivo,
            confirmado,
            fin,
        });
        Ok(())
    }

    /// ¿Está el bloque en el índice confirmado?
    fn tiene_bloque(&self, h: &Huella) -> Result<bool, ErrorAlmacen> {
        Ok(self
            .db
            .prepare_cached("SELECT 1 FROM chunks WHERE chunk_hash = ?1")?
            .exists([&h[..]])?)
    }

    /// ¿Está el contenido en el índice confirmado?
    pub fn tiene_contenido(&self, h: &Huella) -> Result<bool, ErrorAlmacen> {
        Ok(self
            .db
            .prepare_cached("SELECT 1 FROM contents WHERE content_hash = ?1")?
            .exists([&h[..]])?)
    }

    /// Lista de bloques (huella y longitud) de un contenido.
    pub fn manifiesto(&self, h: &Huella) -> Result<(u64, Vec<(Huella, u32)>), ErrorAlmacen> {
        let fila: Option<(i64, String, i64, Option<Vec<u8>>)> = self
            .db
            .prepare_cached(
                "SELECT size, storage, chunk_count, manifest FROM contents \
                 WHERE content_hash = ?1",
            )?
            .query_row([&h[..]], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .optional()?;
        let Some((size, storage, n, manifiesto)) = fila else {
            return Err(ErrorAlmacen::NoExiste(*h));
        };
        let tamano = a_u64(size, "contents.size")?;
        if storage != "chunks" {
            return Err(ErrorAlmacen::IndiceDanado(format!(
                "contenido guardado como '{storage}', no por bloques"
            )));
        }
        let n = a_u64(n, "chunk_count")?;
        let lista = match (n, manifiesto) {
            (0, None) if tamano == 0 => Vec::new(),
            (1, None) => {
                let len = u32::try_from(tamano).map_err(|_| {
                    ErrorAlmacen::IndiceDanado("contenido de un bloque demasiado grande".into())
                })?;
                vec![(*h, len)]
            }
            (n, Some(m)) if n >= 2 && m.len() as u64 == n * ENTRADA_MANIFIESTO as u64 => m
                .chunks_exact(ENTRADA_MANIFIESTO)
                .map(|e| {
                    let mut hb = [0u8; 32];
                    hb.copy_from_slice(&e[..32]);
                    let mut lb = [0u8; 4];
                    lb.copy_from_slice(&e[32..]);
                    (hb, u32::from_le_bytes(lb))
                })
                .collect(),
            _ => {
                return Err(ErrorAlmacen::IndiceDanado(format!(
                    "manifiesto mal formado ({n} bloques)"
                )))
            }
        };
        let suma: u64 = lista.iter().map(|&(_, l)| u64::from(l)).sum();
        if suma != tamano {
            return Err(ErrorAlmacen::IndiceDanado(format!(
                "el manifiesto suma {suma} bytes y el contenido mide {tamano}"
            )));
        }
        Ok((tamano, lista))
    }

    /// Lee y verifica un bloque. Nunca lee fuera del paquete ni descomprime más de lo debido.
    pub fn leer_bloque(&mut self, h: &Huella) -> Result<Vec<u8>, ErrorAlmacen> {
        let danado = |motivo: String| ErrorAlmacen::BloqueDanado { bloque: *h, motivo };
        let fila: Option<(i64, i64, i64, i64)> = self
            .db
            .prepare_cached(
                "SELECT pack_id, offset, stored_len, raw_len FROM chunks WHERE chunk_hash = ?1",
            )?
            .query_row([&h[..]], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
            })
            .optional()?;
        let Some((pack, offset, stored, raw)) = fila else {
            return Err(danado("no está en el índice".into()));
        };
        let (offset, stored, raw) = (
            a_u64(offset, "offset")?,
            a_u64(stored, "stored_len")?,
            a_u64(raw, "raw_len")?,
        );
        if raw > self.param.maximo as u64 {
            return Err(danado(format!(
                "el índice declara {raw} bytes y el máximo de bloque es {}",
                self.param.maximo
            )));
        }
        if stored < CABECERA_REGISTRO as u64 || stored > self.param.max_registro() {
            return Err(danado(format!("tamaño guardado imposible: {stored}")));
        }
        let confirmado: i64 = self
            .db
            .prepare_cached("SELECT size FROM packs WHERE pack_id = ?1")?
            .query_row([pack], |r| r.get(0))
            .optional()?
            .ok_or_else(|| danado(format!("el paquete {pack} no existe")))?;
        let confirmado = a_u64(confirmado, "packs.size")?;
        let fin = offset
            .checked_add(stored)
            .ok_or_else(|| danado("posición imposible".into()))?;
        if offset < CABECERA_PAQUETE.len() as u64 || fin > confirmado {
            return Err(danado(format!(
                "apunta a {offset}..{fin} y el paquete {pack} tiene {confirmado} bytes confirmados"
            )));
        }
        let ruta = self.ruta_paquete(pack);
        let lector = match self.lectores.entry(pack) {
            std::collections::hash_map::Entry::Occupied(o) => o.into_mut(),
            std::collections::hash_map::Entry::Vacant(v) => v.insert(File::open(&ruta)?),
        };
        let mut reg = vec![0u8; usize::try_from(stored).map_err(|_| danado("enorme".into()))?];
        lector.seek(SeekFrom::Start(offset))?;
        lector
            .read_exact(&mut reg)
            .map_err(|e| danado(format!("no se puede leer del paquete {pack}: {e}")))?;
        if reg[1..CABECERA_REGISTRO] != h[..] {
            return Err(danado("el registro del paquete es de otro bloque".into()));
        }
        let cuerpo = &reg[CABECERA_REGISTRO..];
        let raw = usize::try_from(raw).map_err(|_| danado("enorme".into()))?;
        let datos = match reg[0] {
            TIPO_CRUDO => cuerpo.to_vec(),
            // Límite de salida = lo que dice el índice (≤ máximo de bloque): una trama que
            // declare o produzca más se rechaza sin reservar más memoria (SEC-31).
            TIPO_ZSTD => self
                .descompresor
                .decompress(cuerpo, raw)
                .map_err(|e| danado(format!("zstd: {e}")))?,
            t => return Err(danado(format!("tipo de registro desconocido: {t}"))),
        };
        if datos.len() != raw {
            return Err(danado(format!(
                "mide {} bytes y el índice dice {raw}",
                datos.len()
            )));
        }
        if blake3::hash(&datos).as_bytes() != h {
            return Err(danado("la huella no coincide".into()));
        }
        Ok(datos)
    }

    /// Reconstruye un contenido en `salida`, verificando cada bloque y el total.
    /// Devuelve los bytes escritos.
    pub fn reconstruir(
        &mut self,
        h: &Huella,
        salida: &mut impl Write,
    ) -> Result<u64, ErrorAlmacen> {
        let (tamano, lista) = self.manifiesto(h)?;
        let mut total = blake3::Hasher::new();
        for (hb, len) in &lista {
            let datos = self.leer_bloque(hb)?;
            if datos.len() as u64 != u64::from(*len) {
                return Err(ErrorAlmacen::IndiceDanado(format!(
                    "el manifiesto dice {len} bytes para el bloque {}",
                    hex(hb)
                )));
            }
            total.update(&datos);
            salida.write_all(&datos)?;
        }
        if total.finalize().as_bytes() != h {
            return Err(ErrorAlmacen::ContenidoDanado(*h));
        }
        Ok(tamano)
    }

    /// Huella del contenido reconstruido (sin guardarlo en ningún sitio). Sirve para la
    /// comprobación de ida y vuelta.
    pub fn huella_reconstruida(&mut self, h: &Huella) -> Result<Huella, ErrorAlmacen> {
        let mut hasher = HasherEscritor(blake3::Hasher::new());
        self.reconstruir(h, &mut hasher)?;
        Ok(*hasher.0.finalize().as_bytes())
    }

    /// Lee y comprueba todos los bloques, y dice qué contenidos usan alguno dañado.
    pub fn verificar(&mut self) -> Result<Verificacion, ErrorAlmacen> {
        let hashes: Vec<Vec<u8>> = self
            .db
            .prepare("SELECT chunk_hash FROM chunks ORDER BY pack_id, offset")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let mut v = Verificacion::default();
        let mut danados = HashSet::new();
        for hv in hashes {
            let mut h = [0u8; 32];
            if hv.len() != 32 {
                continue; // el esquema lo impide (CHECK length = 32)
            }
            h.copy_from_slice(&hv);
            v.bloques_comprobados += 1;
            match self.leer_bloque(&h) {
                Ok(_) => {}
                Err(ErrorAlmacen::BloqueDanado { motivo, .. }) => {
                    danados.insert(h);
                    v.bloques_danados.push((h, motivo));
                }
                Err(ErrorAlmacen::Io(e)) => {
                    danados.insert(h);
                    v.bloques_danados
                        .push((h, format!("error de lectura: {e}")));
                }
                Err(e) => return Err(e),
            }
        }
        for h in self.contenidos()? {
            v.contenidos += 1;
            let afectado = match self.manifiesto(&h) {
                Ok((_, lista)) => lista.iter().any(|(b, _)| danados.contains(b)),
                Err(ErrorAlmacen::IndiceDanado(_)) => true,
                Err(e) => return Err(e),
            };
            if afectado {
                v.contenidos_afectados.push(h);
            }
        }
        Ok(v)
    }

    /// Todas las huellas de contenido guardadas.
    pub fn contenidos(&self) -> Result<Vec<Huella>, ErrorAlmacen> {
        let filas: Vec<Vec<u8>> = self
            .db
            .prepare("SELECT content_hash FROM contents")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        Ok(filas
            .into_iter()
            .filter_map(|v| <[u8; 32]>::try_from(v.as_slice()).ok())
            .collect())
    }

    /// Cifras del almacén.
    pub fn estadisticas(&self) -> Result<Estadisticas, ErrorAlmacen> {
        let (bloques, crudos, guardados): (i64, i64, i64) = self.db.query_row(
            "SELECT COUNT(*), COALESCE(SUM(raw_len), 0), COALESCE(SUM(stored_len), 0) FROM chunks",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let (paquetes, bytes_paquetes): (i64, i64) = self.db.query_row(
            "SELECT COUNT(*), COALESCE(SUM(size), 0) FROM packs",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        let contenidos: i64 = self
            .db
            .query_row("SELECT COUNT(*) FROM contents", [], |r| r.get(0))?;
        let mut bytes_indice = 0;
        for f in ["space.sqlite", "space.sqlite-wal"] {
            bytes_indice += std::fs::metadata(self.dir.join(f)).map_or(0, |m| m.len());
        }
        Ok(Estadisticas {
            contenidos: a_u64(contenidos, "count")?,
            bloques: a_u64(bloques, "count")?,
            bytes_crudos: a_u64(crudos, "sum")?,
            bytes_guardados: a_u64(guardados, "sum")?,
            paquetes: a_u64(paquetes, "count")?,
            bytes_paquetes: a_u64(bytes_paquetes, "sum")?,
            bytes_indice,
        })
    }

    /// Posiciones de los bloques en los paquetes (paquete, posición, tamaño guardado), para
    /// las pruebas de daño.
    pub fn posiciones(&self) -> Result<Vec<(Huella, i64, u64, u64)>, ErrorAlmacen> {
        let filas: Vec<(Vec<u8>, i64, i64, i64)> = self
            .db
            .prepare("SELECT chunk_hash, pack_id, offset, stored_len FROM chunks ORDER BY pack_id, offset")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<Result<_, _>>()?;
        filas
            .into_iter()
            .map(|(h, p, o, s)| {
                let h = <[u8; 32]>::try_from(h.as_slice()).map_err(|_| {
                    ErrorAlmacen::IndiceDanado("huella de bloque mal formada".into())
                })?;
                Ok((h, p, a_u64(o, "offset")?, a_u64(s, "stored_len")?))
            })
            .collect()
    }

    /// Conexión a la base, solo para pruebas que necesitan manipular el índice.
    #[doc(hidden)]
    pub fn db_para_pruebas(&self) -> &Connection {
        &self.db
    }
}

/// Un `Write` que solo calcula la huella de lo que recibe.
#[derive(Debug)]
pub struct HasherEscritor(pub blake3::Hasher);

impl Write for HasherEscritor {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.update(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Huella BLAKE3 de unos bytes.
pub fn huella_de_bytes(datos: &[u8]) -> Huella {
    *blake3::hash(datos).as_bytes()
}

/// Huella BLAKE3 de un archivo, leyéndolo en streaming (memoria constante). Es lo que
/// hace el reconciliador con un archivo que no se guarda en el almacén (TT-0.11).
pub fn huella_de_archivo(ruta: &Path) -> io::Result<Huella> {
    let mut f = io::BufReader::with_capacity(1 << 20, File::open(ruta)?);
    let mut h = HasherEscritor(blake3::Hasher::new());
    io::copy(&mut f, &mut h)?;
    Ok(*h.0.finalize().as_bytes())
}

/// Paquete tocado por un lote: hay que sincronizarlo al confirmar.
#[derive(Debug)]
struct Tocado {
    id: i64,
    /// Confirmado al empezar el lote (para deshacer si no se confirma).
    confirmado_antes: u64,
    /// Fin tras el lote (lo que se confirmará).
    fin: u64,
    sellar: bool,
    /// Archivo de un paquete ya sellado en este lote (el abierto se toma del almacén).
    archivo: Option<File>,
}

/// Lote de escritura. Lo guardado solo cuenta tras [`Lote::confirmar`]; si se suelta sin
/// confirmar, los paquetes se recortan a lo que había.
#[derive(Debug)]
pub struct Lote<'a> {
    alm: &'a mut Almacen,
    filas_bloques: Vec<(Huella, i64, u64, u64, u64)>,
    filas_contenidos: Vec<(Huella, u64, u64, Option<Vec<u8>>)>,
    bloques_pendientes: HashSet<Huella>,
    contenidos_pendientes: HashSet<Huella>,
    tocados: Vec<Tocado>,
    confirmado: bool,
}

/// Un lote apartado: escrito en los paquetes y sin confirmar, para poder forzarlo al disco en
/// otro hilo mientras el escritor atiende otras cosas (HU-1.44, `D-94`). Hay que devolverlo con
/// [`Almacen::retomar`] antes de escribir nada más en los paquetes; si no, su contenido no
/// cuenta (la siguiente apertura lo recorta).
#[derive(Debug)]
pub struct LoteApartado {
    filas_bloques: Vec<(Huella, i64, u64, u64, u64)>,
    filas_contenidos: Vec<(Huella, u64, u64, Option<Vec<u8>>)>,
    bloques_pendientes: HashSet<Huella>,
    contenidos_pendientes: HashSet<Huella>,
    tocados: Vec<Tocado>,
}

impl Almacen {
    /// Sigue con un lote apartado.
    pub fn retomar(&mut self, l: LoteApartado) -> Lote<'_> {
        Lote {
            alm: self,
            filas_bloques: l.filas_bloques,
            filas_contenidos: l.filas_contenidos,
            bloques_pendientes: l.bloques_pendientes,
            contenidos_pendientes: l.contenidos_pendientes,
            tocados: l.tocados,
            confirmado: false,
        }
    }
}

impl Lote<'_> {
    /// Lo aparta sin confirmarlo ni deshacerlo.
    pub fn apartar(mut self) -> LoteApartado {
        self.confirmado = true; // que `drop` no recorte
        LoteApartado {
            filas_bloques: std::mem::take(&mut self.filas_bloques),
            filas_contenidos: std::mem::take(&mut self.filas_contenidos),
            bloques_pendientes: std::mem::take(&mut self.bloques_pendientes),
            contenidos_pendientes: std::mem::take(&mut self.contenidos_pendientes),
            tocados: std::mem::take(&mut self.tocados),
        }
    }

    /// Los paquetes que ha tocado, para forzarlos al disco desde otro hilo.
    pub fn archivos(&self) -> io::Result<Vec<File>> {
        let mut v = Vec::with_capacity(self.tocados.len());
        for t in &self.tocados {
            if let Some(f) = &t.archivo {
                v.push(f.try_clone()?);
            } else if let Some(pa) = self.alm.abierto.as_ref().filter(|p| p.id == t.id) {
                v.push(pa.archivo.try_clone()?);
            }
        }
        Ok(v)
    }
}

impl Lote<'_> {
    /// Guarda el archivo de `ruta`, leyéndolo en streaming (memoria constante).
    pub fn guardar_archivo(&mut self, ruta: &Path) -> Result<Guardado, ErrorAlmacen> {
        let f = File::open(ruta)?;
        self.guardar(io::BufReader::with_capacity(1 << 20, f))
    }

    /// Guarda un contenido que está en memoria.
    pub fn guardar_bytes(&mut self, datos: &[u8]) -> Result<Guardado, ErrorAlmacen> {
        self.guardar(datos)
    }

    /// Guarda lo que se lea de `lector`.
    pub fn guardar(&mut self, lector: impl Read) -> Result<Guardado, ErrorAlmacen> {
        let p = self.alm.param;
        let troceo = fastcdc::v2020::StreamCDC::new(lector, p.minimo, p.medio, p.maximo);
        let mut total = blake3::Hasher::new();
        let mut lista: Vec<(Huella, u32)> = Vec::new();
        let mut g = Guardado {
            huella: [0; 32],
            tamano: 0,
            bloques: 0,
            bloques_nuevos: 0,
            bytes_nuevos: 0,
            ya_existia: false,
        };
        for trozo in troceo {
            let trozo = trozo.map_err(|e| match e {
                fastcdc::v2020::Error::IoError(e) => ErrorAlmacen::Io(e),
                otro => ErrorAlmacen::Io(io::Error::other(otro.to_string())),
            })?;
            let datos = trozo.data;
            total.update(&datos);
            let h = *blake3::hash(&datos).as_bytes();
            let len = u32::try_from(datos.len())
                .map_err(|_| ErrorAlmacen::Parametros("bloque demasiado grande".into()))?;
            lista.push((h, len));
            g.tamano += datos.len() as u64;
            g.bloques += 1;
            if !self.bloques_pendientes.contains(&h) && !self.alm.tiene_bloque(&h)? {
                g.bytes_nuevos += self.escribir_bloque(&h, &datos)?;
                g.bloques_nuevos += 1;
            }
        }
        g.huella = *total.finalize().as_bytes();
        if self.contenidos_pendientes.contains(&g.huella) || self.alm.tiene_contenido(&g.huella)? {
            g.ya_existia = true;
            return Ok(g);
        }
        let manifiesto = if lista.len() >= 2 {
            let mut m = Vec::with_capacity(lista.len() * ENTRADA_MANIFIESTO);
            for (h, l) in &lista {
                m.extend_from_slice(h);
                m.extend_from_slice(&l.to_le_bytes());
            }
            Some(m)
        } else {
            None
        };
        self.contenidos_pendientes.insert(g.huella);
        self.filas_contenidos
            .push((g.huella, g.tamano, lista.len() as u64, manifiesto));
        Ok(g)
    }

    /// Añade un bloque al paquete abierto. Devuelve los bytes escritos.
    fn escribir_bloque(&mut self, h: &Huella, datos: &[u8]) -> Result<u64, ErrorAlmacen> {
        let (tipo, cuerpo) = comprimir(&mut self.alm.compresor, datos)?;
        self.escribir_registro(h, tipo, &cuerpo, datos.len() as u64)
    }

    /// Guarda un contenido preparado en otro hilo ([`preparar`]): escribe solo los bloques
    /// que no estaban y anota el contenido si es nuevo.
    pub fn guardar_preparado(&mut self, p: &Preparado) -> Result<Guardado, ErrorAlmacen> {
        let max = self.alm.param.maximo as u64;
        let mut g = Guardado {
            huella: p.huella,
            tamano: p.tamano,
            bloques: p.bloques.len() as u64,
            bloques_nuevos: 0,
            bytes_nuevos: 0,
            ya_existia: false,
        };
        let mut cuerpos: HashMap<Huella, (u8, &[u8])> = HashMap::new();
        for b in &p.bloques {
            if !b.cuerpo.is_empty() || b.crudo == 0 {
                cuerpos.entry(b.huella).or_insert((b.tipo, &b.cuerpo));
            }
        }
        for b in &p.bloques {
            if u64::from(b.crudo) > max {
                return Err(ErrorAlmacen::Parametros(
                    "bloque mayor que el máximo del almacén".into(),
                ));
            }
            if self.bloques_pendientes.contains(&b.huella) || self.alm.tiene_bloque(&b.huella)? {
                continue;
            }
            let (tipo, cuerpo) = *cuerpos
                .get(&b.huella)
                .ok_or_else(|| ErrorAlmacen::IndiceDanado("bloque preparado sin datos".into()))?;
            g.bytes_nuevos +=
                self.escribir_registro(&b.huella, tipo, cuerpo, u64::from(b.crudo))?;
            g.bloques_nuevos += 1;
        }
        if self.contenidos_pendientes.contains(&p.huella) || self.alm.tiene_contenido(&p.huella)? {
            g.ya_existia = true;
            return Ok(g);
        }
        let manifiesto = if p.bloques.len() >= 2 {
            let mut m = Vec::with_capacity(p.bloques.len() * ENTRADA_MANIFIESTO);
            for b in &p.bloques {
                m.extend_from_slice(&b.huella);
                m.extend_from_slice(&b.crudo.to_le_bytes());
            }
            Some(m)
        } else {
            None
        };
        self.contenidos_pendientes.insert(p.huella);
        self.filas_contenidos
            .push((p.huella, p.tamano, p.bloques.len() as u64, manifiesto));
        Ok(g)
    }

    /// Escribe un registro (cabecera y cuerpo) en el paquete abierto.
    fn escribir_registro(
        &mut self,
        h: &Huella,
        tipo: u8,
        cuerpo: &[u8],
        crudo: u64,
    ) -> Result<u64, ErrorAlmacen> {
        let mut reg = Vec::with_capacity(CABECERA_REGISTRO + cuerpo.len());
        reg.push(tipo);
        reg.extend_from_slice(h);
        reg.extend_from_slice(cuerpo);

        let tam_paquete = self.alm.param.tam_paquete;
        let pa = self.alm.paquete_para_escribir()?;
        let (id, offset) = (pa.id, pa.fin);
        if !self.tocados.iter().any(|t| t.id == id) {
            self.tocados.push(Tocado {
                id,
                confirmado_antes: pa.confirmado,
                fin: pa.fin,
                sellar: false,
                archivo: None,
            });
        }
        pa.archivo.write_all(&reg)?;
        pa.fin += reg.len() as u64;
        let fin = pa.fin;
        let lleno = fin >= tam_paquete;
        if let Some(t) = self.tocados.iter_mut().find(|t| t.id == id) {
            t.fin = fin;
            if lleno {
                // Se sella al confirmar; el resto del lote va a un paquete nuevo.
                t.sellar = true;
                t.archivo = self.alm.abierto.take().map(|p| p.archivo);
            }
        }
        if lleno {
            self.alm.crear_paquete()?;
            // HU-1.43 (TT-0.05, hallazgo 2): el paquete lleno sin sellar y uno nuevo abierto.
            crate::fallos::punto("paquete-nuevo");
        }
        self.bloques_pendientes.insert(*h);
        self.filas_bloques
            .push((*h, id, offset, reg.len() as u64, crudo));
        Ok(reg.len() as u64)
    }

    /// Bytes nuevos escritos en este lote, sin confirmar todavía.
    pub fn bytes_pendientes(&self) -> u64 {
        self.filas_bloques.iter().map(|f| f.3).sum()
    }

    /// Un `fsync` de cada paquete tocado y, después, el índice en una transacción.
    pub fn confirmar(self) -> Result<(), ErrorAlmacen> {
        self.confirmar_con(|_| Ok(()))
    }

    /// Como [`Lote::confirmar`], y en la misma transacción lo que haga `mas` (el escritor
    /// único anota ahí las versiones, el estado en disco y lo demás del mismo lote).
    pub fn confirmar_con(
        self,
        mas: impl FnOnce(&rusqlite::Transaction<'_>) -> Result<(), ErrorAlmacen>,
    ) -> Result<(), ErrorAlmacen> {
        self.sincronizar()?;
        self.confirmar_sincronizado(mas)
    }

    /// Fuerza al disco los paquetes tocados. El índice nunca va por delante de ellos.
    fn sincronizar(&self) -> Result<(), ErrorAlmacen> {
        for t in &self.tocados {
            match &t.archivo {
                Some(f) => esperas::medir("escritor: forzar un paquete lleno", || f.sync_data())?,
                None => {
                    if let Some(pa) = self.alm.abierto.as_ref().filter(|p| p.id == t.id) {
                        esperas::medir("escritor: forzar el paquete", || pa.archivo.sync_data())?;
                    }
                }
            }
        }
        Ok(())
    }

    /// Como [`Lote::confirmar_con`], cuando los paquetes ya se han forzado al disco después de
    /// escribir lo último ([`Lote::archivos`]).
    pub fn confirmar_sincronizado(
        mut self,
        mas: impl FnOnce(&rusqlite::Transaction<'_>) -> Result<(), ErrorAlmacen>,
    ) -> Result<(), ErrorAlmacen> {
        // HU-1.43: bloques escritos y forzados a disco, sin confirmar en el índice (al abrir,
        // el paquete se recorta a lo confirmado).
        crate::fallos::punto("bloques-escritos");
        let tx = self.alm.db.transaction()?;
        {
            let mut ins_b = tx.prepare_cached(
                "INSERT INTO chunks (chunk_hash, pack_id, offset, stored_len, raw_len) \
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for (h, p, o, s, r) in &self.filas_bloques {
                ins_b.execute(params![&h[..], p, a_i64(*o)?, a_i64(*s)?, a_i64(*r)?])?;
            }
            let mut ins_c = tx.prepare_cached(
                "INSERT OR IGNORE INTO contents \
                 (content_hash, size, storage, chunk_count, manifest, stored_at) \
                 VALUES (?1, ?2, 'chunks', ?3, ?4, ?5)",
            )?;
            let ahora = ahora_ms();
            for (h, tam, n, m) in &self.filas_contenidos {
                ins_c.execute(params![&h[..], a_i64(*tam)?, a_i64(*n)?, m, ahora])?;
            }
            let mut upd =
                tx.prepare_cached("UPDATE packs SET size = ?2, sealed = ?3 WHERE pack_id = ?1")?;
            for t in &self.tocados {
                upd.execute(params![t.id, a_i64(t.fin)?, i64::from(t.sellar)])?;
            }
        }
        mas(&tx)?;
        esperas::medir("escritor: confirmar en la base", || tx.commit())?;
        crate::fallos::punto("bloques-confirmados");
        for t in &self.tocados {
            if let Some(pa) = self.alm.abierto.as_mut().filter(|p| p.id == t.id) {
                pa.confirmado = t.fin;
            }
        }
        self.confirmado = true;
        Ok(())
    }

    /// Simula una muerte del proceso: deja los bytes escritos en el paquete sin confirmar ni
    /// recortar, como quedarían tras un apagado. Solo para pruebas.
    #[doc(hidden)]
    pub fn abandonar_como_si_muriera(mut self) {
        self.confirmado = true; // que `drop` no recorte
        if let Some(pa) = self.alm.abierto.as_mut() {
            let _ = pa.archivo.sync_data();
        }
        self.alm.abierto = None;
    }
}

impl Drop for Lote<'_> {
    fn drop(&mut self) {
        if self.confirmado {
            return;
        }
        // No se confirmó: se deja cada paquete como estaba (lo mismo haría la apertura).
        for t in &self.tocados {
            let r = match &t.archivo {
                Some(f) => f.set_len(t.confirmado_antes),
                None => match self.alm.abierto.as_mut().filter(|p| p.id == t.id) {
                    Some(pa) => {
                        pa.fin = t.confirmado_antes.max(CABECERA_PAQUETE.len() as u64);
                        pa.archivo
                            .set_len(pa.fin)
                            .and_then(|()| pa.archivo.seek(SeekFrom::Start(pa.fin)).map(|_| ()))
                    }
                    None => Ok(()),
                },
            };
            if r.is_err() {
                // Si no se pudo, lo recortará la próxima apertura; mientras, que nadie
                // escriba detrás de un hueco.
                self.alm.abierto = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parametros_propuestos_validos_y_ida_y_vuelta_en_texto() {
        for p in [
            Parametros::PROPUESTOS,
            Parametros::con_medio(16 * 1024),
            Parametros::con_medio(256 * 1024),
        ] {
            p.validar().unwrap();
            assert_eq!(Parametros::de_texto(&p.a_texto()).unwrap(), p);
        }
    }

    #[test]
    fn parametros_imposibles_se_rechazan() {
        let mut p = Parametros::PROPUESTOS;
        p.minimo = 32;
        assert!(p.validar().is_err());
        let mut p = Parametros::PROPUESTOS;
        p.medio = p.maximo * 2;
        assert!(p.validar().is_err());
        let mut p = Parametros::PROPUESTOS;
        p.maximo = 64 * 1024 * 1024;
        assert!(p.validar().is_err());
        assert!(Parametros::de_texto("minimo=16384\nmedio=x\n").is_err());
        assert!(Parametros::de_texto("basura").is_err());
    }

    #[test]
    fn hex_ida_y_vuelta() {
        let h = *blake3::hash(b"hola").as_bytes();
        assert_eq!(de_hex(&hex(&h)), Some(h));
        assert_eq!(de_hex("zz"), None);
        assert_eq!(de_hex(&"g".repeat(64)), None);
    }
}
