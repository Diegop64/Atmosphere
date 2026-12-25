//! Restaurar una versión anterior (set G de la fase 1: HU-1.17, HU-1.25; ARQ 6.4, 6.6;
//! `D-69`, `D-80`).
//!
//! Restaurar la v3 de un archivo crea una versión nueva (de origen `restauracion`, que apunta
//! a la v3) y pone su contenido en el disco. El disco se cambia **siempre en dos pasos**, con
//! el diario de intenciones (`D-69`):
//!
//! 1. Quien llama escribe antes el contenido en un temporal de la misma carpeta
//!    ([`preparar_temporal`]; fuera del escritor, ARQ 6.4.1).
//! 2. El escritor apunta la intención (`intents`, `kind = 'restaurar'`), **aparta** el archivo
//!    actual con un renombrado y **comprueba que es el que esperaba** (tamaño y fecha de
//!    `disk_state`, y su huella igual a la de la versión actual). Si no lo es, otro programa
//!    lo cambió y la app aún no lo ha guardado: lo devuelve a su sitio y contesta
//!    [`Restauracion::CambioEnDisco`] para que se guarde antes como versión (`DUD-38`).
//! 3. **Coloca** el temporal en su sitio con otro renombrado y, en una transacción, crea la
//!    versión, la revisión, la entrada del registro y borra la intención. Después borra el
//!    apartado: su contenido es el de la versión anterior, que ya está en el historial.
//!
//! Si otro programa tiene el archivo abierto sin dejar borrarlo (Word), apartarlo falla: la
//! intención queda **pendiente** (paso 0), el archivo pasa a «en uso» y se contesta
//! [`Restauracion::EnUso`]. Quien llama la reintenta; sigue pendiente aunque se cierre la app
//! (el diario está en `space.sqlite`). Si el proceso muere entre apartar y colocar, al abrir
//! la cola ([`Escritor::recuperar_restauraciones`]), antes de leer la carpeta, se termina (si
//! el restaurado ya está colocado) o el apartado vuelve a su sitio.
//!
//! Si lo que hay ahora no tenía copia (un multimedia, un texto grande), antes de sustituirlo se
//! enlaza en `whole\` y su versión pasa a tenerla: restaurar desde la app no pierde nada
//! (ARQ 6.12, `D-88`).
//!
//! El restaurado es una **copia** del contenido, nunca un enlace a `whole\`: si se editara en
//! su sitio, estropearía la versión de la que viene.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::{params, OptionalExtension};

use super::papelera::adoptar;
use super::{fallo, id16, purgar_d59, Autor, Escritor};
use crate::almacen::{self, Almacen, ErrorAlmacen};
use crate::cbor::{Mapa, Valor};
use crate::espacio::{ahora_ms, uuid7};
use crate::identidad::sha256;
use crate::registro;

/// `intents.kind` de una restauración.
pub const INTENCION_RESTAURAR: &str = "restaurar";

/// Con más de esto no se calcula la huella del apartado: basta con tamaño y fecha.
pub(super) const HUELLA_HASTA: u64 = 64 * 1024 * 1024;

/// Lo que pasó al pedir una restauración.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restauracion {
    /// Hecha: el número de la versión nueva y la revisión.
    Hecha {
        /// Número de la versión nueva (v6).
        version: i64,
        /// Revisión que creó.
        seq: i64,
    },
    /// Otro programa tiene el archivo abierto: queda pendiente y se reintenta.
    EnUso,
    /// El archivo cambió en el disco y la app aún no lo ha guardado: hay que guardarlo como
    /// versión y volver a pedirla.
    CambioEnDisco,
}

/// Una restauración pendiente (el archivo estaba en uso).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pendiente {
    /// Archivo.
    pub file_id: [u8; 16],
    /// Versión que se restaura.
    pub desde: i64,
    /// Ruta relativa a la carpeta compartida.
    pub ruta: String,
    /// Cuándo se pidió.
    pub pedida_ms: i64,
}

/// Lo que guarda la intención.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Datos {
    desde: i64,
    rel: String,
    ruta: PathBuf,
    /// Vacío si el archivo no estaba en el disco (no hay nada que apartar).
    apartado: PathBuf,
    /// El temporal con el contenido restaurado.
    temporal: PathBuf,
    huella: [u8; 32],
}

impl Datos {
    /// `clave=valor` por línea, con el valor en hexadecimal (las rutas pueden tener de todo).
    fn codificar(&self) -> Vec<u8> {
        let h = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        format!(
            "desde={}\nrel={}\nruta={}\napartado={}\ntemporal={}\nhuella={}\n",
            self.desde,
            h(self.rel.as_bytes()),
            h(self.ruta.to_string_lossy().as_bytes()),
            h(self.apartado.to_string_lossy().as_bytes()),
            h(self.temporal.to_string_lossy().as_bytes()),
            h(&self.huella)
        )
        .into_bytes()
    }

    fn leer(b: &[u8]) -> Option<Self> {
        let texto = std::str::from_utf8(b).ok()?;
        let de_hex = |s: &str| -> Option<Vec<u8>> {
            (0..s.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
                .collect()
        };
        let mut d = Datos {
            desde: 0,
            rel: String::new(),
            ruta: PathBuf::new(),
            apartado: PathBuf::new(),
            temporal: PathBuf::new(),
            huella: [0; 32],
        };
        for l in texto.lines() {
            let (k, v) = l.split_once('=')?;
            match k {
                "desde" => d.desde = v.parse().ok()?,
                "rel" => d.rel = String::from_utf8(de_hex(v)?).ok()?,
                "ruta" => d.ruta = PathBuf::from(String::from_utf8(de_hex(v)?).ok()?),
                "apartado" => d.apartado = PathBuf::from(String::from_utf8(de_hex(v)?).ok()?),
                "temporal" => d.temporal = PathBuf::from(String::from_utf8(de_hex(v)?).ok()?),
                "huella" => d.huella = de_hex(v)?.try_into().ok()?,
                _ => {}
            }
        }
        Some(d)
    }
}

/// Los nombres del temporal y del apartado de cada restauración apuntada en el diario (para
/// no borrarlos al limpiar los temporales del arranque, [`crate::temporales`]).
pub(crate) fn nombres_en_intenciones(
    conn: &rusqlite::Connection,
) -> rusqlite::Result<Vec<std::ffi::OsString>> {
    let cargas: Vec<Vec<u8>> = conn
        .prepare("SELECT payload FROM intents WHERE kind = ?1")?
        .query_map([INTENCION_RESTAURAR], |f| f.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(cargas
        .iter()
        .filter_map(|c| Datos::leer(c))
        .flat_map(|d| [d.temporal, d.apartado])
        .filter_map(|p| p.file_name().map(std::ffi::OsStr::to_os_string))
        .collect())
}

/// La ruta absoluta de `rel` (con `/`) dentro de `raiz`.
pub fn ruta_en(raiz: &Path, rel: &str) -> PathBuf {
    crate::nombres::ruta_en_disco(raiz, rel)
}

static TEMPORALES: AtomicU64 = AtomicU64::new(0);

/// Nombre de un temporal junto a `destino`: `.<nombre>.atm-<que>-<proceso>-<n>.tmp`. Acaba en
/// `.tmp`, así que el reconciliador no lo ve (exclusiones fijas).
pub(super) fn junto_a(destino: &Path, que: &str, n: u64) -> io::Result<PathBuf> {
    let nombre = destino
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "ruta sin nombre"))?
        .to_string_lossy();
    Ok(destino.with_file_name(format!(
        ".{nombre}.atm-{que}-{}-{n}.tmp",
        std::process::id()
    )))
}

/// Escribe el contenido de la versión `huella` (guardada como `storage`) en un temporal junto
/// a `destino`, lo fuerza a disco y devuelve su ruta. Se hace fuera del escritor (ARQ 6.4.1).
///
/// # Errors
///
/// Si el contenido no está o no se puede escribir.
pub fn preparar_temporal(
    carpeta_interna: &Path,
    destino: &Path,
    huella: &[u8; 32],
    storage: &str,
) -> Result<PathBuf, ErrorAlmacen> {
    let n = TEMPORALES.fetch_add(1, Ordering::SeqCst);
    let tmp = junto_a(destino, "sust", n)?;
    let mut lect = Almacen::para_leer(carpeta_interna)?;
    let escrito = (|| -> Result<(), ErrorAlmacen> {
        let mut f = std::fs::File::create(&tmp)?;
        lect.escribir(huella, storage, &mut f)?;
        f.flush()?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = escrito {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(tmp)
}

/// Si el error de un renombrado es que otro programa tiene el archivo abierto (en Windows:
/// uso compartido o bloqueo, 32 y 33; archivo mapeado, 1224; y acceso denegado, 5, que con
/// un archivo que se puede renombrar en otro momento es lo mismo, TT-0.03).
pub(super) fn en_uso(e: &io::Error) -> bool {
    cfg!(windows) && matches!(e.raw_os_error(), Some(5 | 32 | 33 | 1224))
}

pub(super) fn mtime_ns(m: &std::fs::Metadata) -> i64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX))
}

#[cfg(unix)]
fn fs_id(m: &std::fs::Metadata) -> Option<u64> {
    Some(std::os::unix::fs::MetadataExt::ino(m))
}

#[cfg(not(unix))]
fn fs_id(_m: &std::fs::Metadata) -> Option<u64> {
    // En Windows lo pone el reconciliador la próxima vez que mire el archivo (core no llama
    // a Windows; la huella es la misma, así que no habrá versión).
    None
}

pub(super) fn huella_de(ruta: &Path) -> io::Result<[u8; 32]> {
    let mut f = std::fs::File::open(ruta)?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(*h.finalize().as_bytes())
}

/// Versión, huella, tamaño, tipo, categoría, guardado y si su contenido está.
type FilaOrigen = (
    i64,
    Option<Vec<u8>>,
    i64,
    Option<String>,
    String,
    String,
    bool,
);
/// Huella, tamaño y guardado de la versión actual, y tamaño, fecha y estado en `disk_state`.
type FilaActual = (Option<Vec<u8>>, i64, String, Option<(i64, i64, String)>);

/// La versión de la que se restaura.
struct Origen {
    version_id: i64,
    huella: [u8; 32],
    tamano: i64,
    mime: Option<String>,
    categoria: String,
    storage: String,
}

impl Escritor {
    /// Ruta relativa de una entrada (con `/`; la raíz es `""`). `None` si no existe o está
    /// borrada.
    pub(super) fn ruta_de(&mut self, file_id: &[u8; 16]) -> rusqlite::Result<Option<String>> {
        let mut partes = Vec::new();
        let mut actual = *file_id;
        let conn = self.alm.conexion();
        loop {
            if actual == self.raiz {
                break;
            }
            let fila: Option<(String, Option<Vec<u8>>)> = conn
                .query_row(
                    "SELECT name, parent_id FROM entries WHERE file_id = ?1 AND deleted = 0",
                    params![&actual[..]],
                    |f| Ok((f.get(0)?, f.get(1)?)),
                )
                .optional()?;
            let Some((nombre, padre)) = fila else {
                return Ok(None);
            };
            partes.push(nombre);
            match padre {
                Some(p) => actual = id16(p)?,
                None => break,
            }
            if partes.len() > 4096 {
                return Ok(None);
            }
        }
        partes.reverse();
        Ok(Some(partes.join("/")))
    }

    fn origen(&mut self, file_id: &[u8; 16], desde: i64) -> rusqlite::Result<Origen> {
        let fila: Option<FilaOrigen> = self
            .alm
            .conexion()
            .query_row(
                "SELECT v.version_id, v.content_hash, v.size, v.mime, v.category, v.storage,
                        EXISTS (SELECT 1 FROM contents c WHERE c.content_hash = v.content_hash)
                   FROM versions v WHERE v.file_id = ?1 AND v.version_no = ?2",
                params![&file_id[..], desde],
                |f| {
                    Ok((
                        f.get(0)?,
                        f.get(1)?,
                        f.get(2)?,
                        f.get(3)?,
                        f.get(4)?,
                        f.get(5)?,
                        f.get(6)?,
                    ))
                },
            )
            .optional()?;
        let Some((version_id, huella, tamano, mime, categoria, storage, hay)) = fila else {
            return Err(fallo(&format!("la v{desde} no existe")));
        };
        let huella: [u8; 32] = match huella.map(<[u8; 32]>::try_from) {
            Some(Ok(h)) if storage != "none" && hay => h,
            _ => {
                return Err(fallo(&format!(
                    "el contenido de la v{desde} no se conserva y no se puede restaurar"
                )))
            }
        };
        Ok(Origen {
            version_id,
            huella,
            tamano,
            mime,
            categoria,
            storage,
        })
    }

    /// La intención pendiente de un archivo, si la hay: (id, paso, datos).
    fn intencion_de(&mut self, file_id: &[u8; 16]) -> rusqlite::Result<Option<(i64, i64, Datos)>> {
        let fila: Option<(i64, i64, Vec<u8>)> = self
            .alm
            .conexion()
            .query_row(
                "SELECT intent_id, step, payload FROM intents WHERE kind = ?1 AND file_id = ?2",
                params![INTENCION_RESTAURAR, &file_id[..]],
                |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)),
            )
            .optional()?;
        Ok(fila.and_then(|(id, paso, p)| Datos::leer(&p).map(|d| (id, paso, d))))
    }

    fn poner_paso(&mut self, id: i64, paso: i64, d: &Datos) -> rusqlite::Result<()> {
        self.alm.conexion().execute(
            "UPDATE intents SET step = ?2, payload = ?3 WHERE intent_id = ?1",
            params![id, paso, d.codificar()],
        )?;
        Ok(())
    }

    fn estado_disco(&mut self, file_id: &[u8; 16], status: &str) -> rusqlite::Result<()> {
        self.alm.conexion().execute(
            "UPDATE disk_state SET status = ?2, checked_at = ?3
              WHERE file_id = ?1 AND status NOT IN ('indexando', 'ausente')",
            params![&file_id[..], status, ahora_ms()],
        )?;
        Ok(())
    }

    /// Restaura la v`desde` de `file_id`: `temporal` ya tiene su contenido, junto al archivo
    /// (en la carpeta compartida de raíz `raiz`). El temporal se usa o se borra siempre.
    pub(super) fn restaurar(
        &mut self,
        file_id: &[u8; 16],
        desde: i64,
        raiz: &Path,
        temporal: &Path,
    ) -> Result<Restauracion, ErrorAlmacen> {
        let r = self.restaurar_con(file_id, desde, raiz, temporal);
        if !matches!(r, Ok(Restauracion::Hecha { .. })) {
            let _ = std::fs::remove_file(temporal);
        }
        r
    }

    #[allow(clippy::too_many_lines)]
    fn restaurar_con(
        &mut self,
        file_id: &[u8; 16],
        desde: i64,
        raiz: &Path,
        temporal: &Path,
    ) -> Result<Restauracion, ErrorAlmacen> {
        let origen = self.origen(file_id, desde)?;
        let rel = self
            .ruta_de(file_id)?
            .ok_or_else(|| fallo("ese archivo ya no está en la lista"))?;
        let ruta = ruta_en(raiz, &rel);
        let (actual_hash, actual_tam, actual_storage, disco): FilaActual =
            self.alm.conexion().query_row(
                "SELECT v.content_hash, v.size,
                        (SELECT d.size FROM disk_state d WHERE d.file_id = e.file_id),
                        (SELECT d.mtime_ns FROM disk_state d WHERE d.file_id = e.file_id),
                        (SELECT d.status FROM disk_state d WHERE d.file_id = e.file_id),
                        v.storage
                   FROM entries e JOIN versions v ON v.version_id = e.current_version_id
                  WHERE e.file_id = ?1",
                params![&file_id[..]],
                |f| {
                    let d = match (f.get(2)?, f.get(3)?, f.get(4)?) {
                        (Some(a), Some(b), Some(c)) => Some((a, b, c)),
                        _ => None,
                    };
                    Ok((f.get(0)?, f.get(1)?, f.get(5)?, d))
                },
            )?;
        // La intención: una por archivo; la última petición manda.
        let id = match self.intencion_de(file_id)? {
            Some((id, 0, _)) => id,
            Some(_) => return Err(fallo("ya hay una restauración de este archivo a medias").into()),
            None => {
                self.alm.conexion().execute(
                    "INSERT INTO intents (kind, file_id, step, payload, created_at)
                     VALUES (?1, ?2, 0, x'', ?3)",
                    params![INTENCION_RESTAURAR, &file_id[..], ahora_ms()],
                )?;
                self.alm.conexion().last_insert_rowid()
            }
        };
        let existe = std::fs::symlink_metadata(&ruta).ok();
        let mut datos = Datos {
            desde,
            rel: rel.clone(),
            ruta: ruta.clone(),
            apartado: if existe.is_some() {
                junto_a(&ruta, "apartado", u64::try_from(id).unwrap_or(0))?
            } else {
                PathBuf::new()
            },
            temporal: temporal.to_path_buf(),
            huella: origen.huella,
        };
        self.poner_paso(id, 0, &datos)?;
        if let Some(m) = &existe {
            // Comparación barata primero: lo que dice `disk_state` de la última vez que se miró.
            if let Some((tam, mt, status)) = &disco {
                if status != "en_uso"
                    && (m.len() != u64::try_from(*tam).unwrap_or(0) || mtime_ns(m) != *mt)
                {
                    return Ok(Restauracion::CambioEnDisco);
                }
            }
            // Apartar (el paso queda apuntado antes de hacerlo).
            self.poner_paso(id, 1, &datos)?;
            if let Err(e) = std::fs::rename(&ruta, &datos.apartado) {
                self.poner_paso(id, 0, &datos)?;
                if en_uso(&e) {
                    self.estado_disco(file_id, "en_uso")?;
                    return Ok(Restauracion::EnUso);
                }
                return Err(e.into());
            }
            crate::fallos::punto("restaurar-apartado");
            // ¿Es el que se esperaba? Mismo tamaño que la versión actual y la misma huella.
            let ap = std::fs::metadata(&datos.apartado)?;
            let esperado = actual_hash
                .as_deref()
                .and_then(|h| <[u8; 32]>::try_from(h).ok());
            let igual = ap.len() == u64::try_from(actual_tam).unwrap_or(u64::MAX)
                && (ap.len() > HUELLA_HASTA
                    || esperado.is_some_and(|h| huella_de(&datos.apartado).ok() == Some(h)));
            if !igual {
                std::fs::rename(&datos.apartado, &ruta)?;
                self.poner_paso(id, 0, &datos)?;
                // Cambió sin que cambiaran tamaño ni fecha: lo apuntado ya no vale, para que
                // el reconciliador lo lea aunque la comparación barata diga que es igual.
                self.alm.conexion().execute(
                    "UPDATE disk_state SET mtime_ns = -1 WHERE file_id = ?1",
                    params![&file_id[..]],
                )?;
                return Ok(Restauracion::CambioEnDisco);
            }
            if let (Some(h), "none") = (esperado, actual_storage.as_str()) {
                let whole = self.alm.dir().join("whole");
                std::fs::create_dir_all(&whole)?;
                let destino = whole.join(almacen::hex(&h));
                if !destino.exists() {
                    if let Err(e) = std::fs::hard_link(&datos.apartado, &destino) {
                        std::fs::rename(&datos.apartado, &ruta)?;
                        self.poner_paso(id, 0, &datos)?;
                        self.cancelar_restauracion(file_id)?;
                        return Err(fallo(&format!(
                            "no se puede conservar la versión que hay ahora ({e})"
                        ))
                        .into());
                    }
                }
            }
        } else {
            datos.apartado = PathBuf::new();
            self.poner_paso(id, 1, &datos)?;
        }
        // Colocar.
        if let Err(e) = std::fs::rename(temporal, &ruta) {
            if !datos.apartado.as_os_str().is_empty() {
                std::fs::rename(&datos.apartado, &ruta)?;
            }
            self.poner_paso(id, 0, &datos)?;
            return Err(e.into());
        }
        crate::fallos::punto("restaurar-colocado");
        let hecha = self.confirmar_restauracion(file_id, id, &datos, &origen)?;
        // HU-1.43: hecho y confirmado, con el apartado todavía en el disco (sin intención: lo
        // borra la limpieza del arranque, `crate::temporales`).
        crate::fallos::punto("restaurar-confirmado");
        if !datos.apartado.as_os_str().is_empty() {
            let _ = std::fs::remove_file(&datos.apartado);
        }
        Ok(hecha)
    }

    /// La transacción de una restauración ya colocada en el disco: versión, revisión,
    /// registro, estado del disco y fin de la intención.
    #[allow(clippy::too_many_lines)]
    fn confirmar_restauracion(
        &mut self,
        file_id: &[u8; 16],
        intento: i64,
        datos: &Datos,
        origen: &Origen,
    ) -> Result<Restauracion, ErrorAlmacen> {
        let m = std::fs::symlink_metadata(&datos.ruta)?;
        let (space_id, equipo, device_no) = (self.space_id, self.equipo, self.device_no);
        let ahora = ahora_ms();
        let op_id = uuid7();
        let dir = self.alm.dir().to_path_buf();
        let t = self.alm.conexion().transaction()?;
        let seq = t.query_row("SELECT seq FROM space", [], |f| f.get::<_, i64>(0))? + 1;
        let (no, padre, nombre): (i64, Vec<u8>, String) = t.query_row(
            "SELECT (SELECT max(version_no) FROM versions WHERE file_id = ?1), parent_id, name
               FROM entries WHERE file_id = ?1",
            params![&file_id[..]],
            |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)),
        )?;
        // Lo que había sin copia, si se enlazó antes de sustituirlo.
        let sin_copia: Option<(i64, Vec<u8>, i64)> = t
            .query_row(
                "SELECT v.version_id, v.content_hash, v.size
                   FROM entries e JOIN versions v ON v.version_id = e.current_version_id
                  WHERE e.file_id = ?1 AND v.storage = 'none' AND v.content_hash IS NOT NULL",
                params![&file_id[..]],
                |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)),
            )
            .optional()?;
        if let Some((version, h, tam)) = sin_copia {
            if <[u8; 32]>::try_from(h.as_slice())
                .is_ok_and(|h| dir.join("whole").join(almacen::hex(&h)).is_file())
            {
                adoptar(&t, version, &h, tam, ahora)?;
            }
        }
        let nueva = no + 1;
        t.execute(
            "INSERT INTO versions (file_id, version_no, content_hash, size, mime, category, storage,
                                   seq, author_device_no, origin, restored_from_version_id,
                                   created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, 'restauracion', ?10, ?11)",
            params![
                &file_id[..],
                nueva,
                &origen.huella[..],
                origen.tamano,
                origen.mime,
                origen.categoria,
                origen.storage,
                seq,
                device_no,
                origen.version_id,
                ahora
            ],
        )?;
        let version_id = t.last_insert_rowid();
        t.execute(
            "UPDATE entries SET current_version_id = ?2, changed_seq = ?3 WHERE file_id = ?1",
            params![&file_id[..], version_id, seq],
        )?;
        t.execute(
            "UPDATE entries SET children_seq = ?2 WHERE file_id = ?1",
            params![&padre[..], seq],
        )?;
        t.execute(
            "UPDATE entry_revs SET seq_to = ?2 WHERE file_id = ?1 AND seq_to IS NULL",
            params![&file_id[..], seq],
        )?;
        t.execute(
            "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, version_id, deleted)
             VALUES (?1, ?2, ?3, ?4, ?5, 0)",
            params![&file_id[..], seq, &padre[..], nombre, version_id],
        )?;
        t.execute(
            "UPDATE disk_state SET status = 'ok', size = ?2, mtime_ns = ?3,
                    fs_id = coalesce(?4, fs_id), checked_at = ?5
              WHERE file_id = ?1",
            params![
                &file_id[..],
                i64::try_from(m.len()).unwrap_or(i64::MAX),
                mtime_ns(&m),
                fs_id(&m).map(|f| f.to_be_bytes().to_vec()),
                ahora
            ],
        )?;
        let autor = Autor {
            space_id: &space_id,
            equipo: &equipo,
            device_no,
        };
        registro::anotar(
            &t,
            &space_id,
            &registro::Nueva {
                fecha: ahora,
                device_no,
                equipo: &equipo,
                accion: "restaurar",
                file_id: Some(file_id),
                ruta: Some(&format!("{} (v{} → v{nueva})", datos.rel, datos.desde)),
                resultado: "aplicada",
                seq: Some(seq),
            },
        )?;
        let mut borrar_whole = Vec::new();
        if origen.categoria == "binario" {
            borrar_whole = purgar_d59(&t, &autor, file_id, &datos.rel, ahora, Some(seq))?.1;
        }
        let hash = sha256(
            &Mapa::nuevo()
                .con(0, Valor::Texto("atmosphere-op-local-v1".into()))
                .con(1, Valor::Texto("restaurar".into()))
                .con(2, Valor::Bytes(space_id.to_vec()))
                .con(3, Valor::Bytes(op_id.to_vec()))
                .codificar(),
        );
        t.execute(
            "INSERT INTO applied_ops (device_no, op_id, author_counter, proposal_hash, result,
                                      seq, applied_at)
             VALUES (?1, ?2, 0, ?3, 'aplicada', ?4, ?5)",
            params![device_no, &op_id[..], &hash[..], seq, ahora],
        )?;
        t.execute("UPDATE space SET seq = ?1", params![seq])?;
        t.execute("DELETE FROM intents WHERE intent_id = ?1", params![intento])?;
        t.commit()?;
        let whole = self.alm.dir().join("whole");
        for h in borrar_whole {
            let _ = std::fs::remove_file(whole.join(almacen::hex(&h)));
        }
        Ok(Restauracion::Hecha {
            version: nueva,
            seq,
        })
    }

    /// Al abrir la cola, **antes de leer la carpeta** (`D-69`): cierra las restauraciones que
    /// se cortaron entre apartar y colocar. Si el restaurado ya está en su sitio, se termina;
    /// si no, el apartado vuelve. Las pendientes (paso 0) siguen pendientes.
    pub(super) fn recuperar_restauraciones(&mut self) -> Result<u64, ErrorAlmacen> {
        let abiertas: Vec<(i64, Vec<u8>, Vec<u8>)> = {
            let conn = self.alm.conexion();
            let mut st = conn.prepare(
                "SELECT intent_id, file_id, payload FROM intents WHERE kind = ?1 AND step = 1",
            )?;
            let v = st
                .query_map(params![INTENCION_RESTAURAR], |f| {
                    Ok((f.get(0)?, f.get(1)?, f.get(2)?))
                })?
                .collect::<rusqlite::Result<_>>()?;
            v
        };
        let mut cerradas = 0;
        for (id, file_id, payload) in abiertas {
            let Ok(file_id) = <[u8; 16]>::try_from(file_id.as_slice()) else {
                continue;
            };
            let Some(datos) = Datos::leer(&payload) else {
                self.alm
                    .conexion()
                    .execute("DELETE FROM intents WHERE intent_id = ?1", params![id])?;
                continue;
            };
            let hay_apartado = !datos.apartado.as_os_str().is_empty() && datos.apartado.exists();
            // El temporal, si no llegó a colocarse, ya no sirve: se escribe otra vez al
            // reintentarla.
            if !datos.temporal.as_os_str().is_empty() {
                let _ = std::fs::remove_file(&datos.temporal);
            }
            let colocado = datos.ruta.exists() && huella_de(&datos.ruta).ok() == Some(datos.huella);
            if colocado && (hay_apartado || datos.apartado.as_os_str().is_empty()) {
                let origen = self.origen(&file_id, datos.desde)?;
                self.confirmar_restauracion(&file_id, id, &datos, &origen)?;
                if hay_apartado {
                    let _ = std::fs::remove_file(&datos.apartado);
                }
            } else if hay_apartado {
                if datos.ruta.exists() {
                    // Alguien creó otro archivo en ese sitio mientras tanto: el apartado no se
                    // pisa ni se borra; se deja al lado con un nombre visible.
                    let visible = visible_junto_a(&datos.ruta);
                    std::fs::rename(&datos.apartado, visible)?;
                } else {
                    std::fs::rename(&datos.apartado, &datos.ruta)?;
                }
                self.poner_paso(id, 0, &datos)?;
            } else {
                self.poner_paso(id, 0, &datos)?;
            }
            cerradas += 1;
        }
        Ok(cerradas)
    }

    /// Cancela la restauración pendiente de un archivo (A-13). `false` si no había ninguna
    /// pendiente (o ya está en marcha).
    pub(super) fn cancelar_restauracion(&mut self, file_id: &[u8; 16]) -> rusqlite::Result<bool> {
        let n = self.alm.conexion().execute(
            "DELETE FROM intents WHERE kind = ?1 AND file_id = ?2 AND step = 0",
            params![INTENCION_RESTAURAR, &file_id[..]],
        )?;
        if n > 0 {
            self.alm.conexion().execute(
                "UPDATE disk_state SET status = 'ok' WHERE file_id = ?1 AND status = 'en_uso'",
                params![&file_id[..]],
            )?;
        }
        Ok(n > 0)
    }

    /// Pone el estado de unos archivos en el disco (`en_uso`, `cambia_sin_parar`, `ok`) sin
    /// tocar lo demás (HU-1.25). No es una revisión. No pisa `indexando` ni `ausente`.
    pub(super) fn marcar_estado(
        &mut self,
        estados: &[([u8; 16], &'static str)],
    ) -> rusqlite::Result<()> {
        let ahora = ahora_ms();
        let t = self.alm.conexion().transaction()?;
        {
            let mut st = t.prepare_cached(
                "UPDATE disk_state SET status = ?2, checked_at = ?3
                  WHERE file_id = ?1 AND status NOT IN ('indexando', 'ausente')",
            )?;
            for (id, s) in estados {
                st.execute(params![&id[..], s, ahora])?;
            }
        }
        t.commit()
    }
}

/// «nombre (antes de restaurar).ext», o con un número si ya existe.
pub(super) fn visible_junto_a(ruta: &Path) -> PathBuf {
    let nombre = ruta
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (base, ext) = match nombre.rfind('.') {
        Some(i) if i > 0 => (nombre[..i].to_string(), nombre[i..].to_string()),
        _ => (nombre.clone(), String::new()),
    };
    let mut n = 1;
    loop {
        let marca = if n == 1 {
            "antes de restaurar".to_string()
        } else {
            format!("antes de restaurar {n}")
        };
        let p = ruta.with_file_name(format!("{base} ({marca}){ext}"));
        if !p.exists() {
            return p;
        }
        n += 1;
    }
}

/// Las restauraciones pendientes de un espacio (el archivo estaba en uso), para reintentarlas
/// y mostrarlas en Tareas.
///
/// # Errors
///
/// Los de SQLite.
pub fn pendientes(conn: &rusqlite::Connection) -> rusqlite::Result<Vec<Pendiente>> {
    let mut st = conn.prepare(
        "SELECT file_id, payload, created_at FROM intents
          WHERE kind = ?1 AND step = 0 ORDER BY intent_id",
    )?;
    let v = st
        .query_map(params![INTENCION_RESTAURAR], |f| {
            Ok((
                f.get::<_, Vec<u8>>(0)?,
                f.get::<_, Vec<u8>>(1)?,
                f.get::<_, i64>(2)?,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(v.into_iter()
        .filter_map(|(id, p, t)| {
            let d = Datos::leer(&p)?;
            Some(Pendiente {
                file_id: id.try_into().ok()?,
                desde: d.desde,
                ruta: d.rel,
                pedida_ms: t,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_datos_de_la_intencion_van_y_vuelven() {
        let d = Datos {
            desde: 3,
            rel: "capítulos/informe final.md".into(),
            ruta: PathBuf::from("/a/b/capítulos/informe final.md"),
            apartado: PathBuf::from("/a/b/capítulos/.informe final.md.atm-apartado-1-7.tmp"),
            temporal: PathBuf::from("/a/b/capítulos/.informe final.md.atm-sust-1-3.tmp"),
            huella: [7; 32],
        };
        assert_eq!(Datos::leer(&d.codificar()), Some(d));
        assert_eq!(Datos::leer(b"desde=x"), None);
    }

    #[test]
    fn nombres_junto_al_archivo() {
        let p = junto_a(Path::new("/a/informe.docx"), "sust", 4).unwrap();
        let n = p.file_name().unwrap().to_string_lossy().into_owned();
        assert!(
            n.starts_with(".informe.docx.atm-sust-") && n.ends_with("-4.tmp"),
            "{n}"
        );
        assert!(
            crate::nombres::excluido_fijo(&n),
            "el reconciliador no lo ve"
        );
        let dir = crate::pruebas::CarpetaDePrueba::nueva("visible-junto").unwrap();
        let r = dir.ruta().join("informe.docx");
        assert_eq!(
            visible_junto_a(&r).file_name().unwrap(),
            "informe (antes de restaurar).docx"
        );
        std::fs::write(dir.ruta().join("informe (antes de restaurar).docx"), b"x").unwrap();
        assert_eq!(
            visible_junto_a(&r).file_name().unwrap(),
            "informe (antes de restaurar 2).docx"
        );
    }
}
