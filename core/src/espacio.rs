//! Una carpeta compartida («espacio») en disco: crearla y leerla (HU-1.04, HU-1.05; ARQ 6.1,
//! 6.5, 6.10; MODELO-DATOS 3).
//!
//! ```text
//! F:\Proyectos\                     ← la carpeta compartida: no se toca
//! F:\.atmosphere\<space_id>\        ← interno: oculto y solo para el usuario (lo pone platform)
//!       space.sqlite  packs\  whole\  staging\
//! ```
//!
//! Crear deja el espacio en la revisión 0 con su carpeta raíz y una intención abierta de
//! «alta inicial». El contenido que ya había lo da de alta la cola ([`crate::cola`]) como
//! **una sola revisión**, la 1 (decisión del usuario, set B). Leer ([`Lector`]) usa su propia
//! conexión: con WAL, la ventana lee mientras el escritor escribe.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use rusqlite::{params, Connection, OptionalExtension};

use crate::db::{self, DbError, DbKind};
use crate::papelera::VIVAS;

/// Carpeta interna en la raíz de cada volumen con espacios.
pub const CARPETA_INTERNA: &str = ".atmosphere";
/// Nombre de la base de un espacio.
pub const ARCHIVO_SPACE: &str = "space.sqlite";
/// Tipo de la intención de alta inicial en `intents`.
pub const INTENCION_ALTA: &str = "alta_inicial";

/// Parámetros del almacén de un espacio nuevo (MODELO-DATOS 4.4; TT-0.05): FastCDC 4/16/64
/// KB, media de 1 MB para archivos grandes, paquetes de 128 MB y zstd 3.
pub const PARAMETROS_ALMACEN: [i64; 6] = [4_096, 16_384, 65_536, 1_048_576, 134_217_728, 3];

/// Errores.
#[derive(Debug, thiserror::Error)]
pub enum ErrorEspacio {
    /// Base de datos.
    #[error(transparent)]
    Db(#[from] DbError),
    /// SQLite.
    #[error("error de SQLite: {0}")]
    Sqlite(#[from] rusqlite::Error),
    /// Disco.
    #[error("error de disco: {0}")]
    Io(#[from] std::io::Error),
    /// Ya existe la carpeta interna de ese espacio.
    #[error("ya existe {0}")]
    YaExiste(String),
    /// El almacén de bloques.
    #[error(transparent)]
    Almacen(#[from] crate::almacen::ErrorAlmacen),
}

/// Por qué no se puede crear, renombrar o mover algo ahí ([`Lector::comprobar_destino`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoSePuede {
    /// El nombre no vale en todos los sistemas (A-12): por qué y qué se propone.
    Nombre {
        /// En palabras.
        motivo: String,
        /// Un nombre que sí vale.
        propuesta: String,
    },
    /// Ya hay un elemento con ese nombre (sin distinguir mayúsculas): el suyo.
    Existe(String),
    /// La ruta quedaría más larga que el límite (DUD-41): cuánto.
    RutaLarga(usize),
    /// Una carpeta dentro de sí misma.
    DentroDeSiMisma,
    /// La carpeta de destino ya no está.
    NoEsta,
}

impl std::fmt::Display for NoSePuede {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Nombre { motivo, propuesta } => write!(
                f,
                "Este nombre no vale en todos tus equipos: {motivo}. Propuesta: «{propuesta}»."
            ),
            Self::Existe(n) => write!(f, "Ya hay un elemento llamado «{n}» aquí."),
            Self::RutaLarga(n) => write!(
                f,
                "La ruta quedaría demasiado larga ({n} caracteres; como mucho {}). Usa un nombre más corto o una carpeta menos profunda.",
                crate::nombres::MAX_UTF16_RUTA
            ),
            Self::DentroDeSiMisma => write!(f, "Una carpeta no se puede mover dentro de sí misma."),
            Self::NoEsta => write!(f, "La carpeta de destino ya no existe."),
        }
    }
}

/// Milisegundos desde 1970.
pub fn ahora_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// UUID versión 7 (PROTOCOLO 1.3: `space_id`, `epoch`, `file_id`, `op_id`).
pub fn uuid7() -> [u8; 16] {
    *uuid::Uuid::now_v7().as_bytes()
}

/// Identificador en hexadecimal (32 caracteres), como se nombran las carpetas internas.
pub fn hex_id(id: &[u8; 16]) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

/// Lo contrario de [`hex_id`].
pub fn id_de_hex(s: &str) -> Option<[u8; 16]> {
    if s.len() != 32 || !s.is_ascii() {
        return None;
    }
    let mut out = [0u8; 16];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// `<raíz del volumen>\.atmosphere\<space_id>`.
pub fn carpeta_interna(raiz_volumen: &Path, space_id: &[u8; 16]) -> PathBuf {
    raiz_volumen.join(CARPETA_INTERNA).join(hex_id(space_id))
}

/// Lo que hace falta para crear un espacio.
#[derive(Debug, Clone)]
pub struct NuevoEspacio<'a> {
    /// Carpeta que se comparte.
    pub raiz: &'a Path,
    /// Nombre visible (V-06-E11).
    pub nombre: &'a str,
    /// Raíz del volumen (donde va `.atmosphere`).
    pub raiz_volumen: &'a Path,
    /// Identidad del volumen (ARQ 6.5: la raíz se reconoce por volumen e identificador).
    pub volumen_id: &'a str,
    /// Identificador de la carpeta raíz en el sistema de archivos.
    pub raiz_fs_id: Option<u64>,
    /// ID de este equipo (el anfitrión).
    pub equipo: &'a [u8; 32],
    /// Reglas aceptadas en el análisis (plantilla de código, archivos sensibles), en orden.
    pub reglas: &'a [crate::reglas::Regla],
}

/// Un espacio recién creado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Creado {
    /// Identificador del espacio.
    pub space_id: [u8; 16],
    /// Época inicial.
    pub epoch: [u8; 16],
    /// `file_id` de la carpeta raíz.
    pub raiz_file_id: [u8; 16],
    /// `<volumen>\.atmosphere\<space_id>`.
    pub carpeta_interna: PathBuf,
}

/// Crea la carpeta interna y `space.sqlite` (esquema al día, parámetros del almacén, este
/// equipo como `device_no` 1, la carpeta raíz y la intención de alta inicial). No toca la
/// carpeta compartida. Si algo falla, no deja la carpeta interna a medias.
pub fn crear(n: &NuevoEspacio<'_>) -> Result<Creado, ErrorEspacio> {
    let space_id = uuid7();
    let epoch = uuid7();
    let raiz_file_id = uuid7();
    let interna = carpeta_interna(n.raiz_volumen, &space_id);
    if interna.exists() {
        return Err(ErrorEspacio::YaExiste(interna.display().to_string()));
    }
    std::fs::create_dir_all(&interna)?;
    let hecho = (|| -> Result<(), ErrorEspacio> {
        for sub in ["packs", "whole", "staging"] {
            std::fs::create_dir(interna.join(sub))?;
        }
        let mut conn = db::open(&interna.join(ARCHIVO_SPACE), DbKind::Space)?;
        let t = conn.transaction()?;
        let ahora = ahora_ms();
        let p = PARAMETROS_ALMACEN;
        t.execute(
            "INSERT INTO space (id, space_id, name, host_device_id, epoch, seq, root_file_id,
                                root_volume_id, root_folder_fs_id, root_path_last, created_at,
                                chunk_min, chunk_avg, chunk_max, chunk_large_avg, pack_size, zstd_level)
             VALUES (1, ?1, ?2, ?3, ?4, 0, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                &space_id[..],
                n.nombre,
                &n.equipo[..],
                &epoch[..],
                &raiz_file_id[..],
                n.volumen_id,
                n.raiz_fs_id.map(|f| f.to_be_bytes().to_vec()),
                n.raiz.display().to_string(),
                ahora,
                p[0],
                p[1],
                p[2],
                p[3],
                p[4],
                p[5]
            ],
        )?;
        t.execute(
            "INSERT INTO devices (device_no, device_id) VALUES (1, ?1)",
            params![&n.equipo[..]],
        )?;
        // La raíz: una carpeta sin padre, de la revisión 1 (la del alta inicial).
        t.execute(
            "INSERT INTO entries (file_id, parent_id, name, name_key, kind, created_seq, changed_seq)
             VALUES (?1, NULL, ?2, ?3, 'carpeta', 1, 1)",
            params![&raiz_file_id[..], n.nombre, crate::nombres::clave(n.nombre)],
        )?;
        t.execute(
            "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, deleted)
             VALUES (?1, 1, NULL, ?2, 0)",
            params![&raiz_file_id[..], n.nombre],
        )?;
        for (i, r) in n.reglas.iter().enumerate() {
            crate::reglas::validar_patron(&r.patron).map_err(|e| {
                ErrorEspacio::Io(std::io::Error::new(std::io::ErrorKind::InvalidInput, e))
            })?;
            t.execute(
                "INSERT INTO rules (position, pattern, policy, source, burst_threshold)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    i64::try_from(i).unwrap_or(i64::MAX),
                    r.patron,
                    r.politica.columna(),
                    r.origen.columna(),
                    r.rafaga
                ],
            )?;
        }
        t.execute(
            "INSERT INTO intents (kind, file_id, step, payload, created_at)
             VALUES (?1, ?2, 0, ?3, ?4)",
            params![
                INTENCION_ALTA,
                &raiz_file_id[..],
                n.raiz.display().to_string().as_bytes(),
                ahora
            ],
        )?;
        t.commit()?;
        Ok(())
    })();
    if let Err(e) = hecho {
        let _ = std::fs::remove_dir_all(&interna);
        return Err(e);
    }
    Ok(Creado {
        space_id,
        epoch,
        raiz_file_id,
        carpeta_interna: interna,
    })
}

// ── Lectura ─────────────────────────────────────────────────────────────────────────────

/// Columna por la que se ordena la lista (V-01).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orden {
    /// Nombre (sin distinguir mayúsculas).
    Nombre,
    /// Tamaño.
    Tamano,
    /// Fecha de modificación.
    Fecha,
    /// Estado.
    Estado,
}

impl Orden {
    /// De su nombre en la interfaz.
    pub fn de_nombre(s: &str) -> Option<Self> {
        Some(match s {
            "nombre" => Orden::Nombre,
            "tamano" => Orden::Tamano,
            "fecha" => Orden::Fecha,
            "estado" => Orden::Estado,
            _ => return None,
        })
    }

    fn sql(self) -> &'static str {
        match self {
            Orden::Nombre => "e.name_key",
            Orden::Tamano => "coalesce(v.size, -1)",
            Orden::Fecha => "coalesce(d.mtime_ns, 0)",
            Orden::Estado => "coalesce(d.status, '')",
        }
    }
}

/// Un elemento de una carpeta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Elemento {
    /// `file_id`.
    pub file_id: [u8; 16],
    /// Nombre.
    pub nombre: String,
    /// Si es carpeta.
    pub carpeta: bool,
    /// Tamaño (archivos).
    pub tamano: Option<i64>,
    /// Fecha de modificación en disco, en nanosegundos desde 1970.
    pub mtime_ns: Option<i64>,
    /// `disk_state.status`: `indexando`, `ok`…
    pub estado: Option<String>,
    /// Categoría de la versión actual (`texto`, `binario`, `asset`).
    pub categoria: Option<String>,
    /// Versiones con el contenido conservado (`storage` distinto de `none`).
    pub versiones: u64,
    /// Ignorado por una regla (`D-54`).
    pub excluida: bool,
    /// Por qué el nombre no vale en otros equipos (`entries.name_problem`, HU-1.24).
    pub nombre_problema: Option<String>,
    /// Tiene la marca de protegido (la heredada, [`crate::proteccion`]).
    pub protegida: bool,
}

/// Lo que ocupa una carpeta compartida (`D-70`), de lo que ya sabe el índice.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Ocupacion {
    /// Lo que ocupan los archivos actuales en la carpeta.
    pub archivos: u64,
    /// Historial: paquetes de bloques y archivos enteros que ya no comparten disco con el
    /// archivo actual (un enlace duro al archivo de la carpeta no ocupa nada).
    pub historial: u64,
    /// Papelera: lo guardado entero que ya solo usa lo que está en la papelera (set K).
    pub papelera: u64,
    /// La lista y el registro: `space.sqlite` con su diario (`-wal`).
    pub lista_y_registro: u64,
    /// Temporales: `staging\`.
    pub temporales: u64,
}

impl Ocupacion {
    /// El coste de gestión: todo menos los archivos.
    pub fn gestion(&self) -> u64 {
        self.historial + self.papelera + self.lista_y_registro + self.temporales
    }
}

/// Una versión de un archivo, para el historial (V-03.a, HU-1.14).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionHistorial {
    /// Id interno.
    pub version_id: i64,
    /// Número dentro del archivo (v1, v2…).
    pub numero: i64,
    /// Cuándo se guardó (milisegundos desde 1970).
    pub fecha_ms: i64,
    /// Tamaño.
    pub tamano: u64,
    /// `interfaz`, `disco`, `miembro` o `restauracion`.
    pub origen: String,
    /// De qué versión se restauró, si fue una restauración.
    pub restaurada_de: Option<i64>,
    /// `texto`, `binario` o `asset`.
    pub categoria: String,
    /// `chunks`, `whole` o `none`.
    pub guardado: String,
    /// Huella (`None` mientras se prepara).
    pub huella: Option<[u8; 32]>,
    /// Si su contenido se puede abrir (guardado y en el almacén).
    pub conservada: bool,
    /// Líneas añadidas y quitadas respecto a la anterior (texto), si ya se calcularon.
    pub lineas: Option<(u64, u64)>,
    /// Si es la actual.
    pub actual: bool,
}

/// Un hecho del historial que no es una versión (V-03-E03): ignorado o devuelto por una regla,
/// documentos que dejan de conservarse… (los renombrados y movimientos llegan con el set J).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventoHistorial {
    /// Cuándo.
    pub fecha_ms: i64,
    /// Acción del registro (`retirar`, `restaurar`, `purgar`…).
    pub accion: String,
    /// Lo que dice el registro (la ruta en ese momento).
    pub detalle: Option<String>,
}

/// Detalles de un archivo o carpeta (V-02).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detalle {
    /// Nombre.
    pub nombre: String,
    /// Si es carpeta.
    pub carpeta: bool,
    /// Tamaño (archivos).
    pub tamano: Option<u64>,
    /// Fecha en disco.
    pub mtime_ns: Option<i64>,
    /// Estado en disco.
    pub estado: Option<String>,
    /// Categoría.
    pub categoria: Option<String>,
    /// Tipo detectado (`versions.mime`).
    pub tipo: Option<String>,
    /// Cómo está guardada la versión actual.
    pub storage: Option<String>,
    /// Versiones con contenido conservado.
    pub versiones: u64,
    /// Número de la versión actual.
    pub version_actual: Option<i64>,
    /// Huella de la versión actual.
    pub huella: Option<[u8; 32]>,
    /// Lo que ocupa su historial, contando una vez los bloques compartidos.
    pub historial: u64,
}

/// Lo que hay dentro de una carpeta, en todos sus niveles.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ResumenCarpeta {
    /// Archivos.
    pub archivos: u64,
    /// Carpetas.
    pub carpetas: u64,
    /// Bytes.
    pub bytes: u64,
}

/// Una página de una carpeta.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pagina {
    /// Elementos de la página, carpetas primero.
    pub elementos: Vec<Elemento>,
    /// Total de elementos de la carpeta.
    pub total: u64,
}

/// Camino desde la raíz: `file_id` y nombre de cada carpeta.
pub type Camino = Vec<([u8; 16], String)>;

/// Recuento del espacio.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resumen {
    /// Archivos activos.
    pub archivos: u64,
    /// Carpetas activas (sin contar la raíz).
    pub carpetas: u64,
    /// Suma de tamaños.
    pub bytes: u64,
    /// Revisión del espacio.
    pub seq: i64,
    /// Si el alta inicial terminó.
    pub alta_terminada: bool,
}

/// Ajustes de la carpeta (V-07; set H de la fase 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ajustes {
    /// «Ahorrar espacio» (`D-80`): una versión por ventana para lo cambiado fuera de la app.
    pub ahorrar_espacio: bool,
    /// Segundos de la ventana de «Ahorrar espacio» (600).
    pub ventana_s: u32,
    /// Umbral de archivo grande en bytes (50 MB): por encima, sin copia previa.
    pub umbral_grande: u64,
    /// Avisar de los archivos grandes (A-02); `false`, «No volver a avisar».
    pub avisar_grandes: bool,
    /// Guardados por minuto que empiezan una ráfaga (5; 0 = nunca agrupar).
    pub rafaga: u32,
}

/// Un archivo por encima del umbral de archivo grande (HU-1.20).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grande {
    /// Identificador.
    pub file_id: [u8; 16],
    /// Ruta relativa con `/`.
    pub ruta: String,
    /// Tamaño de su versión actual.
    pub tamano: u64,
    /// `texto` o `binario`.
    pub categoria: String,
    /// Si ya se avisó de él.
    pub avisado: bool,
}

/// Datos fijos del espacio (fila `space`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Datos {
    /// Identificador.
    pub space_id: [u8; 16],
    /// Nombre visible.
    pub nombre: String,
    /// Época.
    pub epoch: [u8; 16],
    /// Carpeta raíz.
    pub raiz_file_id: [u8; 16],
    /// Última ruta conocida de la raíz.
    pub ruta: String,
    /// Anfitrión.
    pub anfitrion: [u8; 32],
}

/// `space.sqlite` de una carpeta interna, solo si existe.
pub fn archivo_existente(carpeta_interna: &Path) -> Result<PathBuf, ErrorEspacio> {
    let a = carpeta_interna.join(ARCHIVO_SPACE);
    if a.is_file() {
        Ok(a)
    } else {
        Err(ErrorEspacio::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("no existe {}", a.display()),
        )))
    }
}

/// Máximo de caracteres del nombre visible de una carpeta compartida.
pub const MAX_NOMBRE: usize = 100;

/// Valida el nombre visible de una carpeta compartida (V-06-E11): sin espacios a los lados,
/// no vacío, como mucho [`MAX_NOMBRE`] caracteres y sin caracteres de control.
pub fn validar_nombre(nombre: &str) -> Result<String, String> {
    let n = nombre.trim();
    if n.is_empty() {
        return Err("Escribe un nombre para la carpeta compartida.".into());
    }
    if n.chars().count() > MAX_NOMBRE {
        return Err(format!(
            "El nombre puede tener como mucho {MAX_NOMBRE} caracteres."
        ));
    }
    if n.chars().any(char::is_control) {
        return Err("El nombre no puede tener saltos de línea ni caracteres de control.".into());
    }
    Ok(n.to_string())
}

/// Lectura de un espacio para la ventana, con su propia conexión.
#[derive(Debug)]
pub struct Lector {
    conn: Connection,
    carpeta: PathBuf,
}

fn id16(v: Vec<u8>) -> rusqlite::Result<[u8; 16]> {
    v.try_into().map_err(|_| {
        rusqlite::Error::InvalidColumnType(0, "id".into(), rusqlite::types::Type::Blob)
    })
}

/// Lo que se lee de cada elemento de una lista, en el orden de [`elemento`].
const ELEMENTO: &str = "SELECT e.file_id, e.name, e.kind, v.size, d.mtime_ns, d.status, v.category,
                    (SELECT count(*) FROM versions w
                      WHERE w.file_id = e.file_id AND w.storage <> 'none'),
                    e.excluded, e.name_problem, e.protected
               FROM entries e
               LEFT JOIN versions v ON v.version_id = e.current_version_id
               LEFT JOIN disk_state d ON d.file_id = e.file_id";

fn elemento(r: &rusqlite::Row<'_>) -> rusqlite::Result<Elemento> {
    Ok(Elemento {
        file_id: id16(r.get(0)?)?,
        nombre: r.get(1)?,
        carpeta: r.get::<_, String>(2)? == "carpeta",
        tamano: r.get(3)?,
        mtime_ns: r.get(4)?,
        estado: r.get(5)?,
        categoria: r.get(6)?,
        versiones: u64::try_from(r.get::<_, i64>(7)?).unwrap_or(0),
        excluida: r.get(8)?,
        nombre_problema: r.get(9)?,
        protegida: r.get(10)?,
    })
}

impl Lector {
    /// Abre `space.sqlite` de la carpeta interna. Si no existe, es un error: nunca se crea
    /// una base vacía al leer.
    pub fn abrir(carpeta_interna: &Path) -> Result<Self, ErrorEspacio> {
        let conn = db::open(&archivo_existente(carpeta_interna)?, DbKind::Space)?;
        Ok(Self {
            conn,
            carpeta: carpeta_interna.to_path_buf(),
        })
    }

    /// Como [`Lector::abrir`], pero en modo lectura y **sin migrar** la base (para
    /// herramientas que leen con la app abierta, como `examples/documentos.rs`).
    pub fn solo_lectura(carpeta_interna: &Path) -> Result<Self, ErrorEspacio> {
        let conn = db::open_lectura(&archivo_existente(carpeta_interna)?, DbKind::Space)?;
        Ok(Self {
            conn,
            carpeta: carpeta_interna.to_path_buf(),
        })
    }

    /// Una página de la actividad ([`crate::actividad::pagina`]; V-05, HU-1.36).
    ///
    /// # Errors
    ///
    /// Los de SQLite, o un tipo que no existe.
    pub fn actividad(
        &self,
        filtro: &crate::actividad::Filtro,
        antes_de: Option<i64>,
        por_pagina: usize,
    ) -> Result<crate::actividad::Pagina, ErrorEspacio> {
        Ok(crate::actividad::pagina(
            &self.conn, filtro, antes_de, por_pagina,
        )?)
    }

    /// Lo que falta por cubrir con un punto de control ([`crate::puntos::sin_cubrir`]).
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn sin_cubrir(&self) -> Result<Option<crate::puntos::SinCubrir>, ErrorEspacio> {
        Ok(crate::puntos::sin_cubrir(&self.conn)?)
    }

    /// Comprueba el registro entero ([`crate::puntos::verificar`]).
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn verificar_registro(
        &self,
        publica: &[u8; crate::identidad::TAM_PUBLICA],
        testigo: Option<crate::puntos::Testigo>,
    ) -> Result<crate::puntos::Verificacion, ErrorEspacio> {
        Ok(crate::puntos::verificar(&self.conn, publica, testigo)?)
    }

    /// Datos fijos.
    pub fn datos(&self) -> Result<Datos, ErrorEspacio> {
        Ok(self.conn.query_row(
            "SELECT space_id, name, epoch, root_file_id, root_path_last, host_device_id FROM space",
            [],
            |r| {
                Ok(Datos {
                    space_id: id16(r.get(0)?)?,
                    nombre: r.get(1)?,
                    epoch: id16(r.get(2)?)?,
                    raiz_file_id: id16(r.get(3)?)?,
                    ruta: r.get(4)?,
                    anfitrion: r.get::<_, Vec<u8>>(5)?.try_into().map_err(|_| {
                        rusqlite::Error::InvalidColumnType(
                            5,
                            "host".into(),
                            rusqlite::types::Type::Blob,
                        )
                    })?,
                })
            },
        )?)
    }

    /// Si se dejó de compartir (`space.state = 'archivado'`, HU-1.11).
    pub fn archivada(&self) -> Result<bool, ErrorEspacio> {
        Ok(self
            .conn
            .query_row("SELECT state = 'archivado' FROM space", [], |f| f.get(0))?)
    }

    /// El identificador de la carpeta raíz en el sistema de archivos (en NTFS, para reconocerla
    /// aunque cambie de sitio dentro de su disco).
    pub fn fs_id_de_la_raiz(&self) -> Result<Option<u64>, ErrorEspacio> {
        let b: Option<Vec<u8>> =
            self.conn
                .query_row("SELECT root_folder_fs_id FROM space", [], |f| f.get(0))?;
        Ok(b.and_then(|b| b.try_into().ok()).map(u64::from_be_bytes))
    }

    /// Recuento del espacio.
    pub fn resumen(&self) -> Result<Resumen, ErrorEspacio> {
        let (archivos, carpetas, bytes): (i64, i64, i64) = self.conn.query_row(
            &format!(
                "{VIVAS}
                 SELECT coalesce(sum(e.kind = 'archivo'), 0),
                        coalesce(sum(e.kind = 'carpeta' AND e.parent_id IS NOT NULL), 0),
                        coalesce(sum(v.size), 0)
                   FROM entries e LEFT JOIN versions v ON v.version_id = e.current_version_id
                  WHERE e.file_id NOT IN ocultas AND e.excluded = 0"
            ),
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let seq: i64 = self
            .conn
            .query_row("SELECT seq FROM space", [], |r| r.get(0))?;
        let pendiente: Option<i64> = self
            .conn
            .query_row(
                "SELECT intent_id FROM intents WHERE kind = ?1 LIMIT 1",
                params![INTENCION_ALTA],
                |r| r.get(0),
            )
            .optional()?;
        let n = |x: i64| u64::try_from(x).unwrap_or(0);
        Ok(Resumen {
            archivos: n(archivos),
            carpetas: n(carpetas),
            bytes: n(bytes),
            seq,
            alta_terminada: pendiente.is_none(),
        })
    }

    /// Una página de la carpeta `carpeta`: primero las subcarpetas, luego los archivos, cada
    /// grupo ordenado por `orden` (y por nombre a igualdad).
    pub fn listar(
        &self,
        carpeta: &[u8; 16],
        orden: Orden,
        descendente: bool,
        desde: u64,
        cuantos: u64,
        ignorados: bool,
    ) -> Result<Pagina, ErrorEspacio> {
        let filtro = if ignorados { "" } else { " AND excluded = 0" };
        let total: i64 = self.conn.query_row(
            &format!("SELECT count(*) FROM entries WHERE parent_id = ?1 AND deleted = 0{filtro}"),
            params![&carpeta[..]],
            |r| r.get(0),
        )?;
        let dir = if descendente { "DESC" } else { "ASC" };
        let sql = format!(
            "{ELEMENTO}
              WHERE e.parent_id = ?1 AND e.deleted = 0{}
              ORDER BY (e.kind = 'carpeta') DESC, {} {dir}, e.name_key {dir}
              LIMIT ?2 OFFSET ?3",
            filtro.replace("excluded", "e.excluded"),
            orden.sql()
        );
        let mut st = self.conn.prepare_cached(&sql)?;
        let elementos = st
            .query_map(
                params![
                    &carpeta[..],
                    i64::try_from(cuantos).unwrap_or(i64::MAX),
                    i64::try_from(desde).unwrap_or(i64::MAX)
                ],
                elemento,
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Pagina {
            elementos,
            total: u64::try_from(total).unwrap_or(0),
        })
    }

    /// Un elemento como sale en [`Lector::listar`]. `None` si ya no existe.
    pub fn elemento(&self, file_id: &[u8; 16]) -> Result<Option<Elemento>, ErrorEspacio> {
        let mut st = self.conn.prepare_cached(&format!(
            "{ELEMENTO} WHERE e.file_id = ?1 AND e.deleted = 0"
        ))?;
        Ok(st.query_row(params![&file_id[..]], elemento).optional()?)
    }

    /// Cuántos elementos hay delante de este en su carpeta, por nombre y sin contar los
    /// ignorados: por qué página va. `None` si no existe o es la raíz.
    pub fn puesto(&self, file_id: &[u8; 16]) -> Result<Option<u64>, ErrorEspacio> {
        let n: Option<i64> = self
            .conn
            .query_row(
                "SELECT (SELECT count(*) FROM entries o
                          WHERE o.parent_id = e.parent_id AND o.deleted = 0 AND o.excluded = 0
                            AND (o.kind = 'archivo', o.name_key) < (e.kind = 'archivo', e.name_key))
                   FROM entries e
                  WHERE e.file_id = ?1 AND e.deleted = 0 AND e.parent_id IS NOT NULL",
                params![&file_id[..]],
                |r| r.get(0),
            )
            .optional()?;
        Ok(n.and_then(|n| u64::try_from(n).ok()))
    }

    /// Busca por nombre (HU-1.45): ver [`crate::buscar`].
    pub fn buscar(
        &self,
        carpeta: &[u8; 16],
        consulta: &crate::buscar::Consulta,
        desde: u64,
        cuantos: u64,
    ) -> Result<crate::buscar::Resultado, ErrorEspacio> {
        crate::buscar::buscar(self, carpeta, consulta, desde, cuantos)
    }

    /// Camino desde la raíz hasta `file_id` (incluidos los dos), para la ruta de navegación.
    /// `None` si no existe.
    pub fn camino(&self, file_id: &[u8; 16]) -> Result<Option<Camino>, ErrorEspacio> {
        let mut out = Vec::new();
        let mut actual = Some(*file_id);
        while let Some(id) = actual {
            let fila: Option<(String, Option<Vec<u8>>)> = self
                .conn
                .query_row(
                    "SELECT name, parent_id FROM entries WHERE file_id = ?1 AND deleted = 0",
                    params![&id[..]],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()?;
            let Some((nombre, padre)) = fila else {
                return Ok(None);
            };
            out.push((id, nombre));
            actual = match padre {
                Some(p) => Some(id16(p)?),
                None => None,
            };
            if out.len() > 4096 {
                break; // ciclo imposible con el esquema; por si acaso
            }
        }
        out.reverse();
        Ok(Some(out))
    }

    /// Si `file_id` es una carpeta activa.
    pub fn es_carpeta(&self, file_id: &[u8; 16]) -> Result<bool, ErrorEspacio> {
        Ok(self
            .conn
            .query_row(
                "SELECT kind = 'carpeta' FROM entries WHERE file_id = ?1 AND deleted = 0",
                params![&file_id[..]],
                |r| r.get::<_, bool>(0),
            )
            .optional()?
            .unwrap_or(false))
    }

    /// Si se puede poner `nombre` en la carpeta `padre` (crear una carpeta, o renombrar o
    /// mover `elemento` ahí): un nombre que valga en todos los sistemas, que no esté ya en esa
    /// carpeta (sin distinguir mayúsculas, P-14) y que no deje una ruta de más de 200
    /// caracteres, contando lo que la carpeta movida tenga dentro (DUD-41). Una carpeta no
    /// puede ir dentro de sí misma (HU-1.23, HU-1.24, A-12).
    ///
    /// # Errors
    ///
    /// Los de SQLite. El «no se puede» va en el `Ok`.
    pub fn comprobar_destino(
        &self,
        elemento: Option<&[u8; 16]>,
        padre: &[u8; 16],
        nombre: &str,
    ) -> Result<Result<(), NoSePuede>, ErrorEspacio> {
        if let Some(p) = crate::nombres::problema(nombre) {
            return Ok(Err(NoSePuede::Nombre {
                motivo: p.motivo.en_palabras(nombre),
                propuesta: p.propuesta,
            }));
        }
        let Some(camino) = self.camino(padre)? else {
            return Ok(Err(NoSePuede::NoEsta));
        };
        if !self.es_carpeta(padre)? {
            return Ok(Err(NoSePuede::NoEsta));
        }
        if let Some(e) = elemento {
            if camino.iter().any(|(id, _)| id == e) {
                return Ok(Err(NoSePuede::DentroDeSiMisma));
            }
            if camino.len() == 1 && *e == camino[0].0 {
                return Ok(Err(NoSePuede::DentroDeSiMisma));
            }
        }
        let clave = crate::nombres::clave(nombre);
        let yo = elemento.copied().unwrap_or([0u8; 16]);
        let otro: Option<String> = self
            .conn
            .query_row(
                "SELECT name FROM entries
                  WHERE parent_id = ?1 AND name_key = ?2 AND deleted = 0 AND file_id <> ?3
                  LIMIT 1",
                params![&padre[..], clave, &yo[..]],
                |f| f.get(0),
            )
            .optional()?;
        if let Some(n) = otro {
            return Ok(Err(NoSePuede::Existe(n)));
        }
        // La ruta más larga que quedaría: la carpeta, el nombre y, si es una carpeta, lo más
        // largo de dentro.
        let base: usize = camino[1..]
            .iter()
            .map(|(_, n)| crate::nombres::largo_de_ruta(n) + 1)
            .sum::<usize>()
            + crate::nombres::largo_de_ruta(nombre);
        let dentro = match elemento {
            Some(e) => self.lo_mas_largo_de_dentro(e)?,
            None => 0,
        };
        let largo = base + dentro;
        if largo > crate::nombres::MAX_UTF16_RUTA {
            return Ok(Err(NoSePuede::RutaLarga(largo)));
        }
        Ok(Ok(()))
    }

    /// Si el nombre de una entrada no vale en otros equipos (HU-1.24, EA-07, V-02-E18): por
    /// qué, en palabras, y el nombre que se propone, que vale y no choca con nada de su
    /// carpeta. `None` si vale.
    ///
    /// # Errors
    ///
    /// Los de SQLite.
    pub fn problema_de_nombre(
        &self,
        file_id: &[u8; 16],
    ) -> Result<Option<(String, String)>, ErrorEspacio> {
        let fila: Option<(String, Option<String>, Option<Vec<u8>>)> = self
            .conn
            .query_row(
                "SELECT name, name_problem, parent_id FROM entries
                  WHERE file_id = ?1 AND deleted = 0",
                params![&file_id[..]],
                |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)),
            )
            .optional()?;
        let Some((nombre, Some(codigo), Some(padre))) = fila else {
            return Ok(None);
        };
        let mut st = self.conn.prepare_cached(
            "SELECT name_key FROM entries WHERE parent_id = ?1 AND deleted = 0 AND file_id <> ?2",
        )?;
        let ocupadas: std::collections::HashSet<String> = st
            .query_map(params![padre, &file_id[..]], |f| f.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let (motivo, base) = if codigo == crate::nombres::CHOQUE {
            let otro = self
                .conn
                .query_row(
                    "SELECT name FROM entries
                      WHERE parent_id = ?1 AND name_key = ?2 AND deleted = 0 AND shareable = 1",
                    params![padre, crate::nombres::clave(&nombre)],
                    |f| f.get::<_, String>(0),
                )
                .optional()?
                .unwrap_or_default();
            (
                format!(
                    "en Windows y macOS es el mismo nombre que «{otro}», que está en la misma carpeta"
                ),
                nombre.clone(),
            )
        } else {
            match crate::nombres::problema(&nombre) {
                Some(p) => (p.motivo.en_palabras(&nombre), p.propuesta),
                None => return Ok(None),
            }
        };
        let propuesta = crate::nombres::libre(&base, |k| ocupadas.contains(k));
        Ok(Some((motivo, propuesta)))
    }

    /// Lo más largo (en unidades UTF-16, con las «/») que hay dentro de una carpeta: 0 si es
    /// un archivo o está vacía.
    fn lo_mas_largo_de_dentro(&self, carpeta: &[u8; 16]) -> Result<usize, ErrorEspacio> {
        let mut st = self.conn.prepare_cached(
            "SELECT file_id, name FROM entries WHERE parent_id = ?1 AND deleted = 0",
        )?;
        let mut mas = 0usize;
        let mut pendientes = vec![(*carpeta, 0usize)];
        while let Some((id, largo)) = pendientes.pop() {
            let hijos = st
                .query_map(params![&id[..]], |f| {
                    Ok((f.get::<_, Vec<u8>>(0)?, f.get::<_, String>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for (h, n) in hijos {
                let l = largo + 1 + crate::nombres::largo_de_ruta(&n);
                mas = mas.max(l);
                pendientes.push((id16(h)?, l));
            }
        }
        Ok(mas)
    }

    /// Todas las entradas activas (sin la raíz) con su ruta relativa (`/`), si son carpeta
    /// y si están ignoradas. Para las vistas previas de las reglas.
    pub fn rutas(&self) -> Result<Vec<(String, bool, bool)>, ErrorEspacio> {
        let raiz = self.datos()?.raiz_file_id;
        let mut st = self.conn.prepare(&format!(
            "{VIVAS}
             SELECT file_id, parent_id, name, kind = 'carpeta', excluded FROM entries
              WHERE file_id NOT IN ocultas AND parent_id IS NOT NULL"
        ))?;
        let filas = st
            .query_map([], |r| {
                Ok((
                    id16(r.get(0)?)?,
                    id16(r.get(1)?)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, bool>(3)?,
                    r.get::<_, bool>(4)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let por_id: std::collections::HashMap<[u8; 16], ([u8; 16], &str)> =
            filas.iter().map(|f| (f.0, (f.1, f.2.as_str()))).collect();
        Ok(filas
            .iter()
            .map(|f| {
                let mut partes = vec![f.2.as_str()];
                let mut actual = f.1;
                while actual != raiz {
                    let Some((padre, nombre)) = por_id.get(&actual) else {
                        break;
                    };
                    partes.push(nombre);
                    actual = *padre;
                }
                partes.reverse();
                (partes.join("/"), f.3, f.4)
            })
            .collect())
    }

    /// Las reglas del espacio, en orden.
    pub fn reglas(&self) -> Result<Vec<crate::reglas::Regla>, ErrorEspacio> {
        Ok(reglas_de(&self.conn)?)
    }

    /// Archivos y bytes que faltan por preparar (`indexando`).
    pub fn por_indexar(&self) -> Result<(u64, u64), ErrorEspacio> {
        let (n, b): (i64, i64) = self.conn.query_row(
            &format!(
                "{VIVAS}
                 SELECT count(*), coalesce(sum(v.size), 0)
                   FROM disk_state d
                   JOIN entries e ON e.file_id = d.file_id AND e.excluded = 0
                   JOIN versions v ON v.version_id = e.current_version_id
                  WHERE d.status = 'indexando' AND e.file_id NOT IN ocultas"
            ),
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        Ok((u64::try_from(n).unwrap_or(0), u64::try_from(b).unwrap_or(0)))
    }

    /// `D-70`: lo que ocupan los archivos y lo que cuesta gestionarlos. Sale del índice y
    /// del tamaño de la base; solo se recorre `staging\` (temporales, casi siempre vacío).
    pub fn ocupacion(&self) -> Result<Ocupacion, ErrorEspacio> {
        let n = |x: i64| u64::try_from(x).unwrap_or(0);
        let archivos: i64 = self.conn.query_row(
            &format!(
                "{VIVAS}
                 SELECT coalesce(sum(v.size), 0) FROM entries e
                   JOIN versions v ON v.version_id = e.current_version_id
                  WHERE e.file_id NOT IN ocultas AND e.excluded = 0 AND e.kind = 'archivo'"
            ),
            [],
            |r| r.get(0),
        )?;
        let paquetes: i64 =
            self.conn
                .query_row("SELECT coalesce(sum(size), 0) FROM packs", [], |r| r.get(0))?;
        // Un archivo entero cuyo contenido es el actual de algún archivo de la carpeta es un
        // enlace duro a ese archivo: no ocupa nada aparte. Salvo si esa versión actual es una
        // restauración: el archivo restaurado es una copia (set G), no el enlace.
        let enteros: i64 = self.conn.query_row(
            &format!(
                "{VIVAS}
                 SELECT coalesce(sum(c.size), 0) FROM contents c
                  WHERE c.storage = 'whole'
                    AND NOT EXISTS (
                        SELECT 1 FROM versions v
                          JOIN entries e ON e.file_id = v.file_id
                           AND e.current_version_id = v.version_id
                         WHERE v.content_hash = c.content_hash AND v.storage = 'whole'
                           AND v.origin <> 'restauracion'
                           AND e.file_id NOT IN ocultas)"
            ),
            [],
            |r| r.get(0),
        )?;
        // Lo que solo usa la papelera (set K) se cuenta aparte del historial.
        let papelera = crate::papelera::ocupa(&self.conn)?;
        let mut o = Ocupacion {
            archivos: n(archivos),
            historial: (n(paquetes) + n(enteros)).saturating_sub(papelera),
            papelera,
            lista_y_registro: 0,
            temporales: 0,
        };
        self.ocupacion_en_disco(&mut o);
        Ok(o)
    }

    /// La parte de [`Lector::ocupacion`] que se mira en el disco, no en la lista: no cuesta
    /// nada repetirla.
    pub fn ocupacion_en_disco(&self, o: &mut Ocupacion) {
        // La base y su diario; no el `-shm`, que es un índice en memoria que SQLite crea al
        // abrir y borra al cerrar (32 KB que aparecen y desaparecen solos).
        o.lista_y_registro = 0;
        for sufijo in ["", "-wal"] {
            let a = self.carpeta.join(format!("{ARCHIVO_SPACE}{sufijo}"));
            o.lista_y_registro += std::fs::metadata(a).map_or(0, |m| m.len());
        }
        o.temporales = tamano_de_carpeta(&self.carpeta.join("staging"));
    }

    /// Las versiones de un archivo, de la más reciente a la más antigua (V-03.a, HU-1.14).
    pub fn versiones(&self, file_id: &[u8; 16]) -> Result<Vec<VersionHistorial>, ErrorEspacio> {
        let mut st = self.conn.prepare_cached(
            "SELECT v.version_id, v.version_no, v.created_at, v.size, v.origin,
                    (SELECT r.version_no FROM versions r WHERE r.version_id = v.restored_from_version_id),
                    v.category, v.storage, v.content_hash,
                    c.content_hash IS NOT NULL, v.lines_added, v.lines_removed,
                    v.version_id = e.current_version_id
               FROM versions v
               JOIN entries e ON e.file_id = v.file_id
               LEFT JOIN contents c ON c.content_hash = v.content_hash
              WHERE v.file_id = ?1
              ORDER BY v.version_no DESC",
        )?;
        let v = st
            .query_map(params![&file_id[..]], |r| {
                let guardado: String = r.get(7)?;
                let huella: Option<Vec<u8>> = r.get(8)?;
                let en_contents: bool = r.get(9)?;
                let mas: Option<i64> = r.get(10)?;
                let menos: Option<i64> = r.get(11)?;
                Ok(VersionHistorial {
                    version_id: r.get(0)?,
                    numero: r.get(1)?,
                    fecha_ms: r.get(2)?,
                    tamano: u64::try_from(r.get::<_, i64>(3)?).unwrap_or(0),
                    origen: r.get(4)?,
                    restaurada_de: r.get(5)?,
                    categoria: r.get(6)?,
                    conservada: guardado != "none" && en_contents,
                    guardado,
                    huella: huella.and_then(|h| h.try_into().ok()),
                    lineas: match (mas, menos) {
                        (Some(a), Some(b)) => {
                            Some((u64::try_from(a).unwrap_or(0), u64::try_from(b).unwrap_or(0)))
                        }
                        _ => None,
                    },
                    actual: r.get(12)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    /// Los hechos del registro de un archivo que no son versiones (V-03-E03).
    pub fn eventos(&self, file_id: &[u8; 16]) -> Result<Vec<EventoHistorial>, ErrorEspacio> {
        let mut st = self.conn.prepare_cached(
            "SELECT ts, action, target FROM log
              WHERE file_id = ?1 AND action IN ('retirar', 'restaurar', 'purgar', 'mover', 'borrar',
                                             'proteger', 'desproteger')
              ORDER BY id DESC",
        )?;
        let v = st
            .query_map(params![&file_id[..]], |r| {
                Ok(EventoHistorial {
                    fecha_ms: r.get(0)?,
                    accion: r.get(1)?,
                    detalle: r.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(v)
    }

    /// Cuántos guardados en un minuto empiezan una ráfaga (`space.burst_threshold`, 5; 0 =
    /// nunca agrupar; `D-80`). En una base anterior a la migración 5, 5.
    pub fn rafaga(&self) -> Result<u32, ErrorEspacio> {
        let n: Option<i64> = self
            .conn
            .query_row("SELECT burst_threshold FROM space", [], |f| f.get(0))
            .ok();
        Ok(n.and_then(|x| u32::try_from(x).ok()).unwrap_or(5))
    }

    /// Los ajustes de la carpeta que se cambian en V-07 (set H). En una base anterior a la
    /// migración 6, «Ahorrar espacio» apagado y los avisos encendidos.
    pub fn ajustes(&self) -> Result<Ajustes, ErrorEspacio> {
        let (umbral, ventana): (i64, i64) = self.conn.query_row(
            "SELECT large_file_threshold, autosave_window_s FROM space",
            [],
            |f| Ok((f.get(0)?, f.get(1)?)),
        )?;
        let (ahorro, avisar): (i64, i64) = self
            .conn
            .query_row("SELECT autosave, large_notices FROM space", [], |f| {
                Ok((f.get(0)?, f.get(1)?))
            })
            .unwrap_or((0, 1));
        Ok(Ajustes {
            ahorrar_espacio: ahorro != 0,
            ventana_s: u32::try_from(ventana).unwrap_or(600),
            umbral_grande: u64::try_from(umbral).unwrap_or(0),
            avisar_grandes: avisar != 0,
            rafaga: self.rafaga()?,
        })
    }

    /// Los archivos de texto o documentos por encima del umbral de archivo grande, ya
    /// preparados, con historial y sin ignorar (HU-1.20, A-02), con su ruta y si ya se avisó
    /// de ellos. Ordenados por ruta.
    pub fn grandes(&self) -> Result<Vec<Grande>, ErrorEspacio> {
        let umbral = self.ajustes()?.umbral_grande;
        let avisados = self
            .conn
            .prepare("SELECT 1 FROM large_notified LIMIT 0")
            .is_ok();
        let sql = format!(
            "{VIVAS}
             SELECT e.file_id, v.size, v.category, {}
               FROM entries e
               JOIN versions v ON v.version_id = e.current_version_id
               JOIN disk_state d ON d.file_id = e.file_id
              WHERE e.file_id NOT IN ocultas AND e.excluded = 0 AND e.kind = 'archivo'
                AND v.category IN ('texto', 'binario') AND v.size > ?1
                AND d.status <> 'indexando'",
            if avisados {
                "EXISTS (SELECT 1 FROM large_notified n WHERE n.file_id = e.file_id)"
            } else {
                "0"
            }
        );
        let mut st = self.conn.prepare(&sql)?;
        let filas = st
            .query_map(params![i64::try_from(umbral).unwrap_or(i64::MAX)], |f| {
                Ok((
                    id16(f.get(0)?)?,
                    f.get::<_, i64>(1)?,
                    f.get::<_, String>(2)?,
                    f.get::<_, bool>(3)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if filas.is_empty() {
            return Ok(Vec::new());
        }
        let reglas = self.reglas()?;
        let mut v = Vec::new();
        for (file_id, tam, categoria, avisado) in filas {
            let Some(ruta) = self.ruta_de(&file_id)? else {
                continue;
            };
            if crate::reglas::politica(&reglas, &ruta, false).0
                != crate::reglas::Politica::Versionar
            {
                continue;
            }
            v.push(Grande {
                file_id,
                ruta,
                tamano: u64::try_from(tam).unwrap_or(0),
                categoria,
                avisado,
            });
        }
        v.sort_by(|a, b| a.ruta.cmp(&b.ruta));
        Ok(v)
    }

    /// La ruta relativa (con `/`) de una entrada activa; `""` para la raíz.
    pub fn ruta_de(&self, file_id: &[u8; 16]) -> Result<Option<String>, ErrorEspacio> {
        let mut st = self.conn.prepare_cached(
            "SELECT parent_id, name FROM entries WHERE file_id = ?1 AND deleted = 0",
        )?;
        let mut partes = Vec::new();
        let mut actual = *file_id;
        for _ in 0..4096 {
            let fila: Option<(Option<Vec<u8>>, String)> = st
                .query_row(params![&actual[..]], |f| Ok((f.get(0)?, f.get(1)?)))
                .optional()?;
            match fila {
                None => return Ok(None),
                Some((None, _)) => {
                    partes.reverse();
                    return Ok(Some(partes.join("/")));
                }
                Some((Some(p), nombre)) => {
                    partes.push(nombre);
                    actual = id16(p)?;
                }
            }
        }
        Ok(None)
    }

    /// Si un archivo es de los de [`Lector::grandes`] y todavía no se ha avisado de él al
    /// abrirlo desde la app (`D-93`).
    pub fn grande_sin_abrir(&self, file_id: &[u8; 16]) -> Result<Option<Grande>, ErrorEspacio> {
        let umbral = self.ajustes()?.umbral_grande;
        let fila: Option<(i64, String, bool)> = self
            .conn
            .query_row(
                "SELECT v.size, v.category,
                        EXISTS (SELECT 1 FROM large_notified n WHERE n.file_id = e.file_id)
                   FROM entries e
                   JOIN versions v ON v.version_id = e.current_version_id
                  WHERE e.file_id = ?1 AND e.deleted = 0 AND e.excluded = 0
                    AND v.category IN ('texto', 'binario') AND v.size > ?2
                    AND NOT EXISTS (SELECT 1 FROM large_notified n
                                     WHERE n.file_id = e.file_id AND n.opened_at IS NOT NULL)",
                params![&file_id[..], i64::try_from(umbral).unwrap_or(i64::MAX)],
                |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)),
            )
            .optional()?;
        let Some((tam, categoria, avisado)) = fila else {
            return Ok(None);
        };
        let Some(ruta) = self.ruta_de(file_id)? else {
            return Ok(None);
        };
        if crate::reglas::politica(&self.reglas()?, &ruta, false).0
            != crate::reglas::Politica::Versionar
        {
            return Ok(None);
        }
        Ok(Some(Grande {
            file_id: *file_id,
            ruta,
            tamano: u64::try_from(tam).unwrap_or(0),
            categoria,
            avisado,
        }))
    }

    /// Las entradas activas con su identificador del sistema de archivos (`fs_id`: la
    /// referencia NTFS, el inodo), su ruta y si son carpeta; la raíz, con ruta `""`. Para
    /// leer el diario USN (HU-1.21).
    pub fn identificadores(&self) -> Result<Vec<(u64, String, bool)>, ErrorEspacio> {
        let fs = |v: Option<Vec<u8>>| {
            v.and_then(|b| <[u8; 8]>::try_from(b).ok())
                .map(u64::from_be_bytes)
        };
        let (raiz, raiz_fs): ([u8; 16], Option<Vec<u8>>) = self.conn.query_row(
            "SELECT root_file_id, root_folder_fs_id FROM space",
            [],
            |f| Ok((id16(f.get(0)?)?, f.get(1)?)),
        )?;
        let mut st = self.conn.prepare(&format!(
            "{VIVAS}
                 SELECT e.file_id, e.parent_id, e.name, e.kind = 'carpeta', d.fs_id
                   FROM entries e LEFT JOIN disk_state d ON d.file_id = e.file_id
                  WHERE e.file_id NOT IN ocultas AND e.parent_id IS NOT NULL"
        ))?;
        let filas = st
            .query_map([], |r| {
                Ok((
                    id16(r.get(0)?)?,
                    id16(r.get(1)?)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, bool>(3)?,
                    r.get::<_, Option<Vec<u8>>>(4)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let por_id: std::collections::HashMap<[u8; 16], ([u8; 16], &str)> =
            filas.iter().map(|f| (f.0, (f.1, f.2.as_str()))).collect();
        let mut v: Vec<(u64, String, bool)> = fs(raiz_fs)
            .map(|f| (f, String::new(), true))
            .into_iter()
            .collect();
        for f in &filas {
            let Some(id) = fs(f.4.clone()) else {
                continue;
            };
            let mut partes = vec![f.2.as_str()];
            let mut actual = f.1;
            let mut completa = true;
            while actual != raiz {
                let Some((padre, nombre)) = por_id.get(&actual) else {
                    completa = false;
                    break;
                };
                partes.push(nombre);
                actual = *padre;
            }
            if completa {
                partes.reverse();
                v.push((id, partes.join("/"), f.3));
            }
        }
        Ok(v)
    }

    /// La marca del diario USN (identificador del diario, USN hasta el que todo está
    /// recogido), si hay (HU-1.21).
    pub fn marca_usn(&self) -> Result<Option<(u64, i64)>, ErrorEspacio> {
        let m: Option<(Option<i64>, Option<i64>)> = self
            .conn
            .query_row("SELECT usn_journal_id, usn_next FROM space", [], |f| {
                Ok((f.get(0)?, f.get(1)?))
            })
            .ok();
        Ok(match m {
            Some((Some(d), Some(u))) => Some((u64::from_ne_bytes(d.to_ne_bytes()), u)),
            _ => None,
        })
    }

    /// El archivo o carpeta de una ruta relativa (con `/`), si está en la lista.
    pub fn id_de_ruta(&self, ruta: &str) -> Result<Option<[u8; 16]>, ErrorEspacio> {
        let mut actual: [u8; 16] = self
            .conn
            .query_row("SELECT root_file_id FROM space", [], |f| {
                f.get::<_, Vec<u8>>(0)
            })?
            .try_into()
            .map_err(|_| rusqlite::Error::InvalidQuery)?;
        if ruta.is_empty() {
            return Ok(Some(actual));
        }
        let mut st = self.conn.prepare_cached(
            "SELECT file_id FROM entries
              WHERE parent_id = ?1 AND name_key = ?3 AND name = ?2 AND deleted = 0",
        )?;
        for parte in ruta.split('/') {
            let id: Option<Vec<u8>> = st
                .query_row(
                    params![&actual[..], parte, crate::nombres::clave(parte)],
                    |f| f.get(0),
                )
                .optional()?;
            match id.and_then(|v| <[u8; 16]>::try_from(v).ok()) {
                Some(x) => actual = x,
                None => return Ok(None),
            }
        }
        Ok(Some(actual))
    }

    /// Las restauraciones pendientes (el archivo estaba en uso; HU-1.17, HU-1.25).
    pub fn restauraciones_pendientes(&self) -> Result<Vec<crate::cola::Pendiente>, ErrorEspacio> {
        Ok(crate::cola::restauraciones_pendientes(&self.conn)?)
    }

    /// El umbral de texto del espacio (`space.text_threshold`, 5 MB): por encima no se
    /// comparan líneas (`D-76`).
    pub fn umbral_texto(&self) -> Result<u64, ErrorEspacio> {
        let t: i64 = self
            .conn
            .query_row("SELECT text_threshold FROM space", [], |f| f.get(0))?;
        Ok(u64::try_from(t).unwrap_or(0))
    }

    /// Detalles de un archivo o carpeta, con lo que ocupa su historial (V-02-E05, E10;
    /// HU-1.10). `None` si no existe.
    pub fn detalle(&self, file_id: &[u8; 16]) -> Result<Option<Detalle>, ErrorEspacio> {
        self.detalle_con(file_id, false)
    }

    /// Como [`Lector::detalle`], también de lo que está en la papelera (para ver su
    /// historial desde V-04; set K).
    pub fn detalle_incluso_en_papelera(
        &self,
        file_id: &[u8; 16],
    ) -> Result<Option<Detalle>, ErrorEspacio> {
        self.detalle_con(file_id, true)
    }

    fn detalle_con(
        &self,
        file_id: &[u8; 16],
        incluso_borrado: bool,
    ) -> Result<Option<Detalle>, ErrorEspacio> {
        let fila = self
            .conn
            .query_row(
                "SELECT e.name, e.kind, v.size, d.mtime_ns, d.status, v.category, v.mime,
                        v.storage, v.version_no, v.content_hash,
                        (SELECT count(*) FROM versions w
                          WHERE w.file_id = e.file_id AND w.storage <> 'none')
                   FROM entries e
                   LEFT JOIN versions v ON v.version_id = e.current_version_id
                   LEFT JOIN disk_state d ON d.file_id = e.file_id
                  WHERE e.file_id = ?1 AND (e.deleted = 0 OR ?2)",
                params![&file_id[..], incluso_borrado],
                |r| {
                    let huella: Option<Vec<u8>> = r.get(9)?;
                    Ok(Detalle {
                        nombre: r.get(0)?,
                        carpeta: r.get::<_, String>(1)? == "carpeta",
                        tamano: r
                            .get::<_, Option<i64>>(2)?
                            .and_then(|x| u64::try_from(x).ok()),
                        mtime_ns: r.get(3)?,
                        estado: r.get(4)?,
                        categoria: r.get(5)?,
                        tipo: r.get(6)?,
                        storage: r.get(7)?,
                        version_actual: r.get(8)?,
                        huella: huella.and_then(|h| h.try_into().ok()),
                        versiones: u64::try_from(r.get::<_, i64>(10)?).unwrap_or(0),
                        historial: 0,
                    })
                },
            )
            .optional()?;
        let Some(mut d) = fila else {
            return Ok(None);
        };
        if !d.carpeta {
            d.historial = self.historial_de(file_id)?;
        }
        Ok(Some(d))
    }

    /// Lo que ocupa el historial de un archivo: los bloques de todas sus versiones
    /// guardadas por bloques, cada uno una vez, y los archivos enteros que no son un enlace
    /// al archivo actual.
    pub fn historial_de(&self, file_id: &[u8; 16]) -> Result<u64, ErrorEspacio> {
        let mut st = self.conn.prepare_cached(
            "SELECT v.content_hash, v.storage, c.chunk_count, c.manifest, c.size,
                    v.version_id = e.current_version_id
               FROM versions v
               JOIN entries e ON e.file_id = v.file_id
               LEFT JOIN contents c ON c.content_hash = v.content_hash
              WHERE v.file_id = ?1 AND v.storage <> 'none' AND v.content_hash IS NOT NULL",
        )?;
        let filas = st
            .query_map(params![&file_id[..]], |r| {
                Ok((
                    r.get::<_, Vec<u8>>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, Option<i64>>(2)?,
                    r.get::<_, Option<Vec<u8>>>(3)?,
                    r.get::<_, Option<i64>>(4)?,
                    r.get::<_, bool>(5)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut bloques: std::collections::HashSet<Vec<u8>> = std::collections::HashSet::new();
        let mut enteros = 0u64;
        for (huella, storage, n, manifiesto, tam, actual) in filas {
            if storage == "whole" {
                // Una vez por contenido (una restauración repite la huella de otra versión).
                if !actual && bloques.insert(huella) {
                    enteros += tam.and_then(|t| u64::try_from(t).ok()).unwrap_or(0);
                }
                continue;
            }
            match (n, manifiesto) {
                (Some(n), Some(m)) if n >= 2 => {
                    for e in m.chunks_exact(36) {
                        bloques.insert(e[..32].to_vec());
                    }
                }
                (Some(1), None) => {
                    bloques.insert(huella);
                }
                _ => {}
            }
        }
        let mut ocupa = 0u64;
        let mut st = self
            .conn
            .prepare_cached("SELECT stored_len FROM chunks WHERE chunk_hash = ?1")?;
        for b in &bloques {
            if let Some(x) = st
                .query_row(params![b], |r| r.get::<_, i64>(0))
                .optional()?
            {
                ocupa += u64::try_from(x).unwrap_or(0);
            }
        }
        Ok(ocupa + enteros)
    }

    /// Archivos, carpetas y bytes dentro de una carpeta, en todos sus niveles (V-02-E13).
    pub fn resumen_carpeta(&self, carpeta: &[u8; 16]) -> Result<ResumenCarpeta, ErrorEspacio> {
        let (a, c, b): (i64, i64, i64) = self.conn.query_row(
            "WITH RECURSIVE sub(id) AS (
                 SELECT file_id FROM entries WHERE parent_id = ?1 AND deleted = 0 AND excluded = 0
                 UNION ALL
                 SELECT e.file_id FROM entries e JOIN sub ON e.parent_id = sub.id
                  WHERE e.deleted = 0 AND e.excluded = 0)
             SELECT coalesce(sum(e.kind = 'archivo'), 0), coalesce(sum(e.kind = 'carpeta'), 0),
                    coalesce(sum(v.size), 0)
               FROM sub JOIN entries e ON e.file_id = sub.id
               LEFT JOIN versions v ON v.version_id = e.current_version_id",
            params![&carpeta[..]],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let n = |x: i64| u64::try_from(x).unwrap_or(0);
        Ok(ResumenCarpeta {
            archivos: n(a),
            carpetas: n(c),
            bytes: n(b),
        })
    }

    /// La carpeta interna del espacio.
    pub fn carpeta(&self) -> &Path {
        &self.carpeta
    }

    /// Conexión, para las comprobaciones de las pruebas.
    pub fn conexion(&self) -> &Connection {
        &self.conn
    }
}

/// Las reglas de un espacio, en orden (`rules`).
pub fn reglas_de(conn: &Connection) -> rusqlite::Result<Vec<crate::reglas::Regla>> {
    use crate::reglas::{Origen, Politica, Regla};
    // `burst_threshold` llega con la migración 5; una base más antigua abierta para leer
    // (`Lector::solo_lectura`) no la tiene.
    let con_rafaga = conn
        .prepare("SELECT burst_threshold FROM rules LIMIT 0")
        .is_ok();
    let mut st = conn.prepare(if con_rafaga {
        "SELECT pattern, policy, source, burst_threshold FROM rules ORDER BY position"
    } else {
        "SELECT pattern, policy, source, NULL FROM rules ORDER BY position"
    })?;
    let v = st
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<i64>>(3)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v.into_iter()
        .filter_map(|(p, pol, src, rafaga)| {
            Some(Regla {
                patron: p,
                politica: Politica::de_columna(&pol)?,
                origen: Origen::de_columna(&src),
                rafaga: rafaga.and_then(|n| u32::try_from(n).ok()),
            })
        })
        .collect())
}

/// Suma de los tamaños de los archivos de una carpeta (vacía o inexistente: 0).
fn tamano_de_carpeta(dir: &Path) -> u64 {
    let Ok(d) = std::fs::read_dir(dir) else {
        return 0;
    };
    d.filter_map(Result::ok)
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => tamano_de_carpeta(&e.path()),
            Ok(_) => e.metadata().map_or(0, |m| m.len()),
            Err(_) => 0,
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_en_hexadecimal_ida_y_vuelta() {
        let id = uuid7();
        assert_eq!(id_de_hex(&hex_id(&id)), Some(id));
        assert_eq!(id_de_hex("zz"), None);
        assert_eq!(id[6] >> 4, 7, "versión 7");
    }

    #[test]
    fn el_orden_se_lee_por_nombre() {
        assert_eq!(Orden::de_nombre("tamano"), Some(Orden::Tamano));
        assert_eq!(Orden::de_nombre("x"), None);
    }
}
