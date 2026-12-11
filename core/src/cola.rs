//! La cola de operaciones de un espacio, con **un único escritor** (ARQ 6.4, principio P2;
//! set B de la fase 1).
//!
//! Todo cambio de un espacio pasa por aquí: un hilo por espacio, dueño de la única conexión
//! que escribe en `space.sqlite`, aplica las operaciones de una en una. Cada operación lleva
//! su `op_id` (UUIDv7), el equipo que la hizo (`device_no`), la revisión que crea (`seq`) y
//! queda en `applied_ops` y en el registro encadenado ([`crate::registro`]), en la misma
//! transacción que el cambio. La época está en `space.epoch`.
//!
//! En el set B la única operación es el **alta inicial**: el contenido que ya tenía la
//! carpeta entra como una sola revisión (la 1), por lotes, para que la carpeta se pueda
//! explorar mientras tanto. Leer el disco no ocurre aquí: quien llama recorre la carpeta en
//! otro hilo y manda lotes por un canal (la «fase larga» va fuera del escritor, ARQ 6.4.1).
//! Si el alta se corta (cierre de la app, error de disco), la intención sigue abierta y la
//! siguiente vez se repite entera.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;

use rusqlite::{params, OptionalExtension};

use crate::almacen::{self, Almacen, ErrorAlmacen};
use crate::cbor::{Mapa, Valor};
use crate::espacio::{self, ahora_ms, uuid7, INTENCION_ALTA};
use crate::identidad::sha256;
use crate::indexar::{Guardar, HechoLote, Indexado};
use crate::nombres::{self, categoria_por_extension};
use crate::registro;

/// Un elemento leído del disco durante el alta inicial.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElementoDisco {
    /// Ruta relativa a la raíz del espacio, con `/` y sin barra inicial. La de la carpeta que
    /// lo contiene es la de su padre; una carpeta llega **antes** que su contenido.
    pub ruta: String,
    /// Si es carpeta.
    pub carpeta: bool,
    /// Tamaño en bytes (0 en carpetas).
    pub tamano: u64,
    /// Fecha de modificación, en nanosegundos desde 1970.
    pub mtime_ns: i64,
    /// Identificador en el sistema de archivos (referencia NTFS, inodo).
    pub fs_id: Option<u64>,
}

impl ElementoDisco {
    /// Nombre (el último componente de la ruta).
    pub fn nombre(&self) -> &str {
        self.ruta.rsplit('/').next().unwrap_or(&self.ruta)
    }

    /// Ruta de la carpeta que lo contiene (`""` para la raíz).
    pub fn ruta_padre(&self) -> &str {
        self.ruta.rsplit_once('/').map_or("", |(p, _)| p)
    }
}

/// Un lote de elementos, o el error que impidió leer el disco.
pub type Lote = Result<Vec<ElementoDisco>, String>;

/// Lo que dejó el alta inicial.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumenAlta {
    /// Archivos dados de alta.
    pub archivos: u64,
    /// Carpetas dadas de alta (sin la raíz).
    pub carpetas: u64,
    /// Suma de tamaños.
    pub bytes: u64,
    /// Nombres que chocaban con otro de la misma carpeta sin distinguir mayúsculas: quedan
    /// como «no compartibles» (`shareable = 0`) hasta el set J.
    pub nombres_repetidos: u64,
    /// Revisión que creó (1).
    pub seq: i64,
    /// Identificador de la operación.
    pub op_id: [u8; 16],
    /// Lotes confirmados.
    pub lotes: u64,
}

enum Peticion {
    AltaInicial {
        lotes: Receiver<Lote>,
        respuesta: Sender<Result<ResumenAlta, String>>,
    },
    Indexados {
        lote: Vec<Indexado>,
        respuesta: Sender<Result<HechoLote, String>>,
    },
}

/// La cola de un espacio. Al soltarla, el escritor termina lo que tenga entre manos y se
/// cierra.
#[derive(Debug)]
pub struct Cola {
    tx: Option<Sender<Peticion>>,
    hilo: Option<JoinHandle<()>>,
    carpeta_interna: PathBuf,
}

impl Cola {
    /// Abre el escritor del espacio de `carpeta_interna`. `equipo` es el ID de quien hace las
    /// operaciones locales (este equipo).
    pub fn abrir(carpeta_interna: &Path, equipo: [u8; 32]) -> Result<Self, espacio::ErrorEspacio> {
        let (alm, _apertura) = Almacen::abrir_espacio(carpeta_interna)?;
        let mut escritor = Escritor::nuevo(alm, equipo)?;
        let (tx, rx) = mpsc::channel::<Peticion>();
        let hilo = std::thread::Builder::new()
            .name("atm-escritor".into())
            .spawn(move || {
                for p in rx {
                    match p {
                        Peticion::AltaInicial { lotes, respuesta } => {
                            let r = escritor.alta_inicial(&lotes).map_err(|e| e.to_string());
                            let _ = respuesta.send(r);
                        }
                        Peticion::Indexados { lote, respuesta } => {
                            let r = escritor.indexados(lote).map_err(|e| e.to_string());
                            let _ = respuesta.send(r);
                        }
                    }
                }
            })?;
        Ok(Self {
            tx: Some(tx),
            hilo: Some(hilo),
            carpeta_interna: carpeta_interna.to_path_buf(),
        })
    }

    /// Carpeta interna del espacio.
    pub fn carpeta_interna(&self) -> &Path {
        &self.carpeta_interna
    }

    /// Da de alta el contenido inicial con los lotes que lleguen por `lotes`, hasta que el
    /// emisor se cierre. Bloquea hasta terminar.
    pub fn alta_inicial(&self, lotes: Receiver<Lote>) -> Result<ResumenAlta, String> {
        let (respuesta, rx) = mpsc::channel();
        self.tx
            .as_ref()
            .ok_or("la cola está cerrada")?
            .send(Peticion::AltaInicial { lotes, respuesta })
            .map_err(|_| "el escritor del espacio no responde".to_string())?;
        rx.recv()
            .map_err(|_| "el escritor del espacio se detuvo".to_string())?
    }
}

impl Cola {
    /// Guarda lo preparado por la indexación (set C): bloques en los paquetes, enlaces
    /// duros en `whole\` y, en una transacción, el índice, las versiones completadas y el
    /// estado en disco. Bloquea hasta confirmarlo.
    pub fn guardar_indexados(&self, lote: Vec<Indexado>) -> Result<HechoLote, String> {
        let (respuesta, rx) = mpsc::channel();
        self.tx
            .as_ref()
            .ok_or("la cola está cerrada")?
            .send(Peticion::Indexados { lote, respuesta })
            .map_err(|_| "el escritor del espacio no responde".to_string())?;
        rx.recv()
            .map_err(|_| "el escritor del espacio se detuvo".to_string())?
    }
}

impl Drop for Cola {
    fn drop(&mut self) {
        self.tx.take();
        if let Some(h) = self.hilo.take() {
            let _ = h.join();
        }
    }
}

/// El único que escribe en `space.sqlite`.
struct Escritor {
    /// El almacén de bloques, dueño de la única conexión que escribe en `space.sqlite`.
    alm: Almacen,
    space_id: [u8; 16],
    raiz: [u8; 16],
    equipo: [u8; 32],
    device_no: i64,
}

/// Un error con su explicación, para devolverlo por el mismo camino que los de SQLite.
fn fallo(m: &str) -> rusqlite::Error {
    rusqlite::Error::SqliteFailure(
        rusqlite::ffi::Error::new(rusqlite::ffi::SQLITE_ABORT),
        Some(m.to_string()),
    )
}

fn id16(v: Vec<u8>) -> rusqlite::Result<[u8; 16]> {
    v.try_into().map_err(|_| {
        rusqlite::Error::InvalidColumnType(0, "id".into(), rusqlite::types::Type::Blob)
    })
}

impl Escritor {
    fn nuevo(mut alm: Almacen, equipo: [u8; 32]) -> Result<Self, espacio::ErrorEspacio> {
        let conn = alm.conexion();
        let (space_id, raiz): ([u8; 16], [u8; 16]) =
            conn.query_row("SELECT space_id, root_file_id FROM space", [], |r| {
                Ok((id16(r.get(0)?)?, id16(r.get(1)?)?))
            })?;
        // Este equipo en la tabla de dispositivos del espacio (lo pone `crear` como el 1).
        let device_no: i64 = match conn
            .query_row(
                "SELECT device_no FROM devices WHERE device_id = ?1",
                params![&equipo[..]],
                |r| r.get(0),
            )
            .optional()?
        {
            Some(n) => n,
            None => {
                conn.execute(
                    "INSERT INTO devices (device_id) VALUES (?1)",
                    params![&equipo[..]],
                )?;
                conn.last_insert_rowid()
            }
        };
        Ok(Self {
            alm,
            space_id,
            raiz,
            equipo,
            device_no,
        })
    }

    fn alta_inicial(&mut self, lotes: &Receiver<Lote>) -> rusqlite::Result<ResumenAlta> {
        let abierta: Option<i64> = self
            .alm
            .conexion()
            .query_row(
                "SELECT intent_id FROM intents WHERE kind = ?1",
                params![INTENCION_ALTA],
                |r| r.get(0),
            )
            .optional()?;
        let Some(intencion) = abierta else {
            return Err(fallo("el alta inicial de este espacio ya terminó"));
        };
        let op_id = uuid7();
        // Si un alta anterior se cortó, se continúa: lo que ya entró (lotes completos, cada
        // uno en su transacción) se reconoce por carpeta y nombre y no se duplica. No se
        // puede borrar: `versions` y `entry_revs` son de solo añadir (esquema).
        let mut rutas = self.rutas_ya_dadas_de_alta()?;
        let mut r = ResumenAlta {
            archivos: 0,
            carpetas: 0,
            bytes: 0,
            nombres_repetidos: 0,
            seq: 1,
            op_id,
            lotes: 0,
        };
        for lote in lotes {
            let lote = lote.map_err(|e| fallo(&format!("no se pudo leer la carpeta: {e}")))?;
            self.lote_de_alta(&lote, &mut rutas, &mut r)?;
            r.lotes += 1;
        }
        // Cierre: una sola revisión, la 1, con su operación y su entrada en el registro.
        // Los recuentos salen de la base: incluyen lo que entró antes de un corte.
        let (archivos, carpetas, bytes): (i64, i64, i64) = self.alm.conexion().query_row(
            "SELECT coalesce(sum(e.kind = 'archivo'), 0),
                    coalesce(sum(e.kind = 'carpeta' AND e.parent_id IS NOT NULL), 0),
                    coalesce(sum(v.size), 0)
               FROM entries e LEFT JOIN versions v ON v.version_id = e.current_version_id
              WHERE e.deleted = 0",
            [],
            |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)),
        )?;
        r.archivos = u64::try_from(archivos).unwrap_or(0);
        r.carpetas = u64::try_from(carpetas).unwrap_or(0);
        r.bytes = u64::try_from(bytes).unwrap_or(0);
        r.nombres_repetidos = u64::try_from(self.alm.conexion().query_row(
            "SELECT count(*) FROM entries WHERE shareable = 0",
            [],
            |f| f.get::<_, i64>(0),
        )?)
        .unwrap_or(0);
        let t = self.alm.conexion().transaction()?;
        t.execute(
            "UPDATE entries SET children_seq = 1
              WHERE file_id IN (SELECT DISTINCT parent_id FROM entries WHERE parent_id IS NOT NULL)",
            [],
        )?;
        t.execute("UPDATE space SET seq = 1", [])?;
        let contador: i64 = t.query_row(
            "SELECT coalesce(max(author_counter), 0) + 1 FROM applied_ops WHERE device_no = ?1",
            params![self.device_no],
            |f| f.get(0),
        )?;
        let propuesta = Mapa::nuevo()
            .con(0, Valor::Texto("atmosphere-op-local-v1".into()))
            .con(1, Valor::Texto("alta_inicial".into()))
            .con(2, Valor::Bytes(self.space_id.to_vec()))
            .con(3, Valor::Bytes(op_id.to_vec()))
            .con(4, Valor::Entero(r.archivos))
            .con(5, Valor::Entero(r.carpetas))
            .codificar();
        let ahora = ahora_ms();
        t.execute(
            "INSERT INTO applied_ops (device_no, op_id, author_counter, proposal_hash, result,
                                      result_detail, assigned_file_id, seq, applied_at)
             VALUES (?1, ?2, ?3, ?4, 'aplicada', ?5, ?6, 1, ?7)",
            params![
                self.device_no,
                &op_id[..],
                contador,
                &sha256(&propuesta)[..],
                format!(
                    "alta inicial: {} archivos, {} carpetas",
                    r.archivos, r.carpetas
                ),
                &self.raiz[..],
                ahora
            ],
        )?;
        let nombre: String = t.query_row("SELECT name FROM space", [], |f| f.get(0))?;
        registro::anotar(
            &t,
            &self.space_id,
            &registro::Nueva {
                fecha: ahora,
                device_no: self.device_no,
                equipo: &self.equipo,
                accion: "crear",
                file_id: Some(&self.raiz),
                ruta: Some(&nombre),
                resultado: "aplicada",
                seq: Some(1),
            },
        )?;
        t.execute(
            "DELETE FROM intents WHERE intent_id = ?1",
            params![intencion],
        )?;
        t.commit()?;
        Ok(r)
    }

    /// Lo preparado por la indexación, en un lote del almacén y una transacción.
    fn indexados(&mut self, lote: Vec<Indexado>) -> Result<HechoLote, ErrorAlmacen> {
        struct Fila {
            file_id: [u8; 16],
            version_id: i64,
            huella: [u8; 32],
            tamano: i64,
            mtime_ns: i64,
            categoria: &'static str,
            mime: String,
            storage: &'static str,
        }
        let whole = self.alm.dir().join("whole");
        std::fs::create_dir_all(&whole)?;
        let mut h = HechoLote::default();
        let mut filas: Vec<Fila> = Vec::new();
        let mut estados: Vec<([u8; 16], &'static str)> = Vec::new();
        let a_i64 = |x: u64| i64::try_from(x).unwrap_or(i64::MAX);
        // Qué contenidos ya están, y cómo (un documento con el mismo contenido que un texto
        // ya guardado por bloques no necesita enlace).
        let guardado_como =
            |conn: &rusqlite::Connection, hu: &[u8; 32]| -> rusqlite::Result<Option<String>> {
                conn.query_row(
                    "SELECT storage FROM contents WHERE content_hash = ?1",
                    params![&hu[..]],
                    |r| r.get(0),
                )
                .optional()
            };
        let mut existentes: HashMap<[u8; 32], Option<String>> = HashMap::new();
        for x in &lote {
            if let Indexado::Hecho {
                huella,
                guardar: Guardar::Enlace(_),
                ..
            } = x
            {
                let g = guardado_como(self.alm.conexion(), huella)?;
                existentes.insert(*huella, g);
            }
        }
        let mut l = self.alm.lote();
        for x in lote {
            match x {
                Indexado::Hecho {
                    file_id,
                    version_id,
                    huella,
                    tamano,
                    mtime_ns,
                    deteccion,
                    guardar,
                } => {
                    let storage = match &guardar {
                        Guardar::Bloques(p) => {
                            let g = l.guardar_preparado(p)?;
                            h.bytes_en_paquetes += g.bytes_nuevos;
                            h.textos += 1;
                            "chunks"
                        }
                        Guardar::Enlace(ruta) => match existentes.get(&huella).cloned().flatten() {
                            Some(s) if s == "chunks" => {
                                h.enlaces += 1;
                                "chunks"
                            }
                            _ => {
                                let destino = whole.join(almacen::hex(&huella));
                                if destino.exists() || std::fs::hard_link(ruta, &destino).is_ok() {
                                    h.enlaces += 1;
                                    "whole"
                                } else {
                                    h.enlaces_fallidos += 1;
                                    "none"
                                }
                            }
                        },
                        Guardar::Nada => {
                            h.sin_copia += 1;
                            "none"
                        }
                    };
                    if deteccion.sospechoso {
                        h.sospechosos += 1;
                    }
                    h.archivos += 1;
                    filas.push(Fila {
                        file_id,
                        version_id,
                        huella,
                        tamano: a_i64(tamano),
                        mtime_ns,
                        categoria: deteccion.categoria.columna(),
                        mime: if deteccion.sospechoso {
                            format!("sospechoso:{}", deteccion.tipo)
                        } else {
                            deteccion.tipo.to_string()
                        },
                        storage,
                    });
                }
                Indexado::Ausente(id) => {
                    h.con_problemas += 1;
                    estados.push((id, "ausente"));
                }
                Indexado::EnUso(id) => {
                    h.con_problemas += 1;
                    estados.push((id, "en_uso"));
                }
                Indexado::Error(_, _) => h.con_problemas += 1,
                Indexado::Cambiando(_) => h.cambiando += 1,
            }
        }
        let ahora = ahora_ms();
        l.confirmar_con(|tx| {
            let mut ver = tx.prepare_cached(
                "UPDATE versions SET content_hash = ?2, size = ?3, category = ?4, storage = ?5,
                        mime = ?6
                  WHERE version_id = ?1",
            )?;
            let mut ent = tx.prepare_cached(
                "INSERT OR IGNORE INTO contents
                     (content_hash, size, storage, chunk_count, manifest, stored_at)
                 VALUES (?1, ?2, 'whole', 0, NULL, ?3)",
            )?;
            let mut dis = tx.prepare_cached(
                "UPDATE disk_state SET status = 'ok', size = ?2, mtime_ns = ?3, checked_at = ?4
                  WHERE file_id = ?1",
            )?;
            for f in &filas {
                ver.execute(params![
                    f.version_id,
                    &f.huella[..],
                    f.tamano,
                    f.categoria,
                    f.storage,
                    f.mime
                ])?;
                if f.storage == "whole" {
                    ent.execute(params![&f.huella[..], f.tamano, ahora])?;
                }
                dis.execute(params![&f.file_id[..], f.tamano, f.mtime_ns, ahora])?;
            }
            let mut est = tx.prepare_cached(
                "UPDATE disk_state SET status = ?2, checked_at = ?3 WHERE file_id = ?1",
            )?;
            for (id, s) in &estados {
                est.execute(params![&id[..], s, ahora])?;
            }
            Ok(())
        })?;
        Ok(h)
    }

    /// Rutas relativas de las carpetas ya dadas de alta (la raíz es `""`), para continuar un
    /// alta cortada.
    fn rutas_ya_dadas_de_alta(&mut self) -> rusqlite::Result<HashMap<String, [u8; 16]>> {
        let mut rutas = HashMap::new();
        rutas.insert(String::new(), self.raiz);
        let mut pendientes = vec![(String::new(), self.raiz)];
        let mut st = self.alm.conexion().prepare(
            "SELECT file_id, name FROM entries WHERE parent_id = ?1 AND kind = 'carpeta' AND deleted = 0",
        )?;
        while let Some((ruta, id)) = pendientes.pop() {
            let hijos = st
                .query_map(params![&id[..]], |f| {
                    Ok((f.get::<_, Vec<u8>>(0)?, f.get::<_, String>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            for (hid, nombre) in hijos {
                let hid = id16(hid)?;
                let r = if ruta.is_empty() {
                    nombre
                } else {
                    format!("{ruta}/{nombre}")
                };
                rutas.insert(r.clone(), hid);
                pendientes.push((r, hid));
            }
        }
        Ok(rutas)
    }

    fn lote_de_alta(
        &mut self,
        lote: &[ElementoDisco],
        rutas: &mut HashMap<String, [u8; 16]>,
        r: &mut ResumenAlta,
    ) -> rusqlite::Result<()> {
        let ahora = ahora_ms();
        let t = self.alm.conexion().transaction()?;
        {
            let mut entrada = t.prepare_cached(
                "INSERT INTO entries (file_id, parent_id, name, name_key, kind, current_version_id,
                                      shareable, created_seq, changed_seq)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 1, 1)",
            )?;
            let mut version = t.prepare_cached(
                "INSERT INTO versions (file_id, version_no, size, category, storage, seq,
                                       author_device_no, origin, created_at)
                 VALUES (?1, 1, ?2, ?3, 'none', 1, ?4, 'disco', ?5)",
            )?;
            let mut rev = t.prepare_cached(
                "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, version_id, deleted)
                 VALUES (?1, 1, ?2, ?3, ?4, 0)",
            )?;
            let mut disco = t.prepare_cached(
                "INSERT INTO disk_state (file_id, fs_id, size, mtime_ns, checked_at, status)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            let mut existe = t.prepare_cached(
                "SELECT 1 FROM entries WHERE parent_id = ?1 AND name_key = ?2 AND deleted = 0",
            )?;
            let mut ya = t.prepare_cached(
                "SELECT file_id FROM entries WHERE parent_id = ?1 AND name = ?2 AND deleted = 0",
            )?;
            for e in lote {
                let Some(padre) = rutas.get(e.ruta_padre()).copied() else {
                    // El padre no se dio de alta (excluido o ilegible): tampoco su contenido.
                    continue;
                };
                let nombre = e.nombre();
                // Ya entró antes de un corte: se reconoce y no se duplica.
                if let Some(id) = ya
                    .query_row(params![&padre[..], nombre], |f| f.get::<_, Vec<u8>>(0))
                    .optional()?
                {
                    if e.carpeta {
                        rutas.insert(e.ruta.clone(), id16(id)?);
                    }
                    continue;
                }
                let file_id = uuid7();
                let mut clave = nombres::clave(nombre);
                let mut compartible = true;
                if existe.exists(params![&padre[..], &clave])? {
                    // Dos nombres que solo se distinguen por mayúsculas (carpetas que
                    // distinguen mayúsculas): el segundo queda solo local hasta el set J.
                    clave = format!("{clave}\u{1}{}", espacio::hex_id(&file_id));
                    compartible = false;
                    r.nombres_repetidos += 1;
                }
                let tamano = i64::try_from(e.tamano).unwrap_or(i64::MAX);
                let version_id = if e.carpeta {
                    None
                } else {
                    version.execute(params![
                        &file_id[..],
                        tamano,
                        categoria_por_extension(nombre).columna(),
                        self.device_no,
                        ahora
                    ])?;
                    Some(t.last_insert_rowid())
                };
                entrada.execute(params![
                    &file_id[..],
                    &padre[..],
                    nombre,
                    clave,
                    if e.carpeta { "carpeta" } else { "archivo" },
                    version_id,
                    i64::from(compartible)
                ])?;
                rev.execute(params![&file_id[..], &padre[..], nombre, version_id])?;
                disco.execute(params![
                    &file_id[..],
                    e.fs_id.map(|f| f.to_be_bytes().to_vec()),
                    tamano,
                    e.mtime_ns,
                    ahora,
                    if e.carpeta { "ok" } else { "indexando" }
                ])?;
                if e.carpeta {
                    rutas.insert(e.ruta.clone(), file_id);
                    r.carpetas += 1;
                } else {
                    r.archivos += 1;
                    r.bytes += e.tamano;
                }
            }
        }
        t.commit()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nombre_y_padre_de_una_ruta() {
        let e = ElementoDisco {
            ruta: "a/b/c.txt".into(),
            carpeta: false,
            tamano: 1,
            mtime_ns: 0,
            fs_id: None,
        };
        assert_eq!(e.nombre(), "c.txt");
        assert_eq!(e.ruta_padre(), "a/b");
        let r = ElementoDisco {
            ruta: "raiz.txt".into(),
            ..e
        };
        assert_eq!((r.nombre(), r.ruta_padre()), ("raiz.txt", ""));
    }
}
