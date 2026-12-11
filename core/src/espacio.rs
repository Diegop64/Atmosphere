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
}

fn id16(v: Vec<u8>) -> rusqlite::Result<[u8; 16]> {
    v.try_into().map_err(|_| {
        rusqlite::Error::InvalidColumnType(0, "id".into(), rusqlite::types::Type::Blob)
    })
}

impl Lector {
    /// Abre `space.sqlite` de la carpeta interna. Si no existe, es un error: nunca se crea
    /// una base vacía al leer.
    pub fn abrir(carpeta_interna: &Path) -> Result<Self, ErrorEspacio> {
        let conn = db::open(&archivo_existente(carpeta_interna)?, DbKind::Space)?;
        Ok(Self { conn })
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

    /// Recuento del espacio.
    pub fn resumen(&self) -> Result<Resumen, ErrorEspacio> {
        let (archivos, carpetas, bytes): (i64, i64, i64) = self.conn.query_row(
            "SELECT coalesce(sum(e.kind = 'archivo'), 0),
                    coalesce(sum(e.kind = 'carpeta' AND e.parent_id IS NOT NULL), 0),
                    coalesce(sum(v.size), 0)
               FROM entries e LEFT JOIN versions v ON v.version_id = e.current_version_id
              WHERE e.deleted = 0",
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
    ) -> Result<Pagina, ErrorEspacio> {
        let total: i64 = self.conn.query_row(
            "SELECT count(*) FROM entries WHERE parent_id = ?1 AND deleted = 0",
            params![&carpeta[..]],
            |r| r.get(0),
        )?;
        let dir = if descendente { "DESC" } else { "ASC" };
        let sql = format!(
            "SELECT e.file_id, e.name, e.kind, v.size, d.mtime_ns, d.status
               FROM entries e
               LEFT JOIN versions v ON v.version_id = e.current_version_id
               LEFT JOIN disk_state d ON d.file_id = e.file_id
              WHERE e.parent_id = ?1 AND e.deleted = 0
              ORDER BY (e.kind = 'carpeta') DESC, {} {dir}, e.name_key {dir}
              LIMIT ?2 OFFSET ?3",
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
                |r| {
                    Ok(Elemento {
                        file_id: id16(r.get(0)?)?,
                        nombre: r.get(1)?,
                        carpeta: r.get::<_, String>(2)? == "carpeta",
                        tamano: r.get(3)?,
                        mtime_ns: r.get(4)?,
                        estado: r.get(5)?,
                    })
                },
            )?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(Pagina {
            elementos,
            total: u64::try_from(total).unwrap_or(0),
        })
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

    /// Conexión, para las comprobaciones de las pruebas.
    pub fn conexion(&self) -> &Connection {
        &self.conn
    }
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
