//! Puntos de control del registro de una carpeta compartida y su comprobación completa
//! (PROTOCOLO 5.3 y 5.3.1; ARQ 9.5; set I de la fase 1, HU-1.37, `D-83`).
//!
//! Un **punto de control** es la cabeza de la cadena del registro (`log_id`, `log_head`) junto
//! con la revisión del espacio (`seq`), firmada con la **identidad** del anfitrión. Se guarda
//! en `checkpoints` con sus `signed_bytes` y su firma, tal cual.
//!
//! - **Cuándo** (5.3): al crear la carpeta (o, en una carpeta que aún no tiene ninguno, en
//!   cuanto se abre), con 1 000 entradas sin cubrir, a los 60 s de la primera sin cubrir y al
//!   cerrar la app. Lo decide [`toca`]; lo hace la app, que tiene la clave.
//! - **La huella del catálogo** (5.3.2, clave 8) va **a cero** en la fase 1 (`D-83`): solo la
//!   comprueban los miembros, que llegan en la fase 3 (HU-3.02). Un punto con la huella a
//!   cero nunca se envía a otro equipo.
//! - **El testigo propio**: el último punto que ha firmado este equipo se apunta también en
//!   `device.sqlite`. Quien borre los puntos de `space.sqlite` para rehacer la cadena tendría
//!   que tocar también la otra base.
//!
//! [`verificar`] recorre todo el registro de una pasada: la cadena (como
//! [`crate::registro::comprobar`]), cada punto (bytes, dominio, firma con `s` bajo y cabeza
//! igual a la de su entrada) y el testigo. Así distingue:
//!
//! - una entrada cambiada a mano sin rehacer la cadena: falla esa entrada;
//! - una entrada cambiada y la cadena recalculada desde ella: la cadena cuadra, pero el
//!   primer punto firmado posterior no; la alteración está entre el punto bueno anterior y
//!   ese;
//! - los puntos borrados (o la cadena rehecha y los puntos con ella): falta el que dice el
//!   testigo.

use rusqlite::{params, Connection, OptionalExtension};

use crate::cbor::{Mapa, Valor};
use crate::identidad::{self, sha256, TAM_FIRMA, TAM_PUBLICA};
use crate::registro::{cuerpo, encadenar, genesis, Nueva};

/// Texto de dominio de un punto de control del espacio (PROTOCOLO 1.5).
pub const PROTO: &str = "atmosphere-checkpoint-v1";
/// Huella del catálogo mientras no la calcula nadie (fase 1, `D-83`).
pub const HUELLA_PENDIENTE: [u8; 32] = [0; 32];
/// Entradas sin cubrir que obligan a un punto nuevo (5.3).
pub const CADA_ENTRADAS: u64 = 1_000;
/// Milisegundos desde la primera entrada sin cubrir que obligan a un punto nuevo (5.3).
pub const CADA_MS: i64 = 60_000;

/// Los campos de un punto de control (5.3), sin las claves 10 y 11 (cambio de época, que en
/// la fase 1 no ocurre).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Punto {
    /// ID completo del anfitrión.
    pub anfitrion: [u8; 32],
    /// Carpeta compartida.
    pub space_id: [u8; 16],
    /// Época.
    pub epoch: [u8; 16],
    /// Generación (traspasos de anfitrión).
    pub generation: u64,
    /// Revisión del espacio al tomar la foto.
    pub seq: u64,
    /// Última entrada del registro que cubre.
    pub log_id: u64,
    /// `entry_hash` de esa entrada.
    pub log_head: [u8; 32],
    /// Huella del catálogo (5.3.2); a cero en la fase 1.
    pub catalog_hash: [u8; 32],
    /// Milisegundos desde 1970.
    pub creado: i64,
}

impl Punto {
    /// Los `signed_bytes` (CBOR determinista, clave 0 = [`PROTO`]).
    pub fn signed_bytes(&self) -> Vec<u8> {
        Mapa::nuevo()
            .con(0, Valor::Texto(PROTO.to_string()))
            .con(1, Valor::Bytes(self.anfitrion.to_vec()))
            .con(2, Valor::Bytes(self.space_id.to_vec()))
            .con(3, Valor::Bytes(self.epoch.to_vec()))
            .con(4, Valor::Entero(self.generation))
            .con(5, Valor::Entero(self.seq))
            .con(6, Valor::Entero(self.log_id))
            .con(7, Valor::Bytes(self.log_head.to_vec()))
            .con(8, Valor::Bytes(self.catalog_hash.to_vec()))
            .con(9, Valor::Entero(u64::try_from(self.creado).unwrap_or(0)))
            .codificar()
    }

    /// `hash_punto` = SHA-256 de los `signed_bytes`.
    pub fn hash(&self) -> [u8; 32] {
        sha256(&self.signed_bytes())
    }
}

/// Un punto ya firmado, listo para guardar.
#[derive(Debug, Clone)]
pub struct PuntoFirmado {
    /// Sus campos.
    pub punto: Punto,
    /// Los bytes firmados.
    pub signed_bytes: Vec<u8>,
    /// La firma de la identidad (`r ‖ s`, `s` bajo).
    pub firma: [u8; TAM_FIRMA],
}

/// Lo que falta por cubrir en el registro de una carpeta, leído de una sola vez.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SinCubrir {
    /// El punto que tocaría ahora (sin `creado`, que pone quien lo firma).
    pub punto: Punto,
    /// Entradas posteriores al último punto.
    pub entradas: u64,
    /// Fecha de la primera de ellas.
    pub primera_ms: i64,
    /// Si la carpeta tiene ya algún punto.
    pub hay_puntos: bool,
}

/// Lee, en una sola transacción de lectura, la cabeza del registro, la revisión y lo que hay
/// sin cubrir. `None` si no hay nada sin cubrir (o el registro está vacío).
///
/// # Errors
///
/// Los de SQLite.
pub fn sin_cubrir(conn: &Connection) -> rusqlite::Result<Option<SinCubrir>> {
    let t = conn.unchecked_transaction()?;
    let cubierto: Option<i64> =
        t.query_row("SELECT max(log_id) FROM checkpoints", [], |r| r.get(0))?;
    let ultima: Option<(i64, Vec<u8>)> = t
        .query_row(
            "SELECT id, entry_hash FROM log ORDER BY id DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let Some((log_id, head)) = ultima else {
        return Ok(None);
    };
    let desde = cubierto.unwrap_or(0);
    if log_id <= desde {
        return Ok(None);
    }
    let primera_ms: i64 = t.query_row(
        "SELECT ts FROM log WHERE id = ?1",
        params![desde + 1],
        |r| r.get(0),
    )?;
    let (space_id, anfitrion, epoch, generation, seq): (Vec<u8>, Vec<u8>, Vec<u8>, i64, i64) = t
        .query_row(
            "SELECT space_id, host_device_id, epoch, generation, seq FROM space WHERE id = 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )?;
    t.finish()?;
    let tam = |v: Vec<u8>| {
        rusqlite::Error::InvalidColumnType(
            0,
            format!("{} bytes", v.len()),
            rusqlite::types::Type::Blob,
        )
    };
    Ok(Some(SinCubrir {
        punto: Punto {
            anfitrion: anfitrion.try_into().map_err(tam)?,
            space_id: space_id.try_into().map_err(tam)?,
            epoch: epoch.try_into().map_err(tam)?,
            generation: u64::try_from(generation).unwrap_or(0),
            seq: u64::try_from(seq).unwrap_or(0),
            log_id: u64::try_from(log_id).unwrap_or(0),
            log_head: head.try_into().map_err(tam)?,
            catalog_hash: HUELLA_PENDIENTE,
            creado: 0,
        },
        entradas: u64::try_from(log_id - desde).unwrap_or(0),
        primera_ms,
        hay_puntos: cubierto.is_some(),
    }))
}

/// Si toca un punto ahora (5.3): la carpeta aún no tiene ninguno, hay [`CADA_ENTRADAS`] sin
/// cubrir, la primera sin cubrir tiene [`CADA_MS`], o se está cerrando.
pub fn toca(s: &SinCubrir, ahora_ms: i64, cerrando: bool) -> bool {
    cerrando
        || !s.hay_puntos
        || s.entradas >= CADA_ENTRADAS
        || ahora_ms.saturating_sub(s.primera_ms) >= CADA_MS
}

/// Guarda un punto firmado. Va dentro de una transacción del escritor. Comprueba que la
/// entrada existe y que su `entry_hash` es el del punto (si no, la foto ya no vale); si ya
/// hay uno con la misma `seq` y el mismo `log_id`, no guarda otro (5.3). Devuelve el
/// `checkpoint_id`.
///
/// # Errors
///
/// Los de SQLite, o si el punto no corresponde al registro.
pub fn guardar(conn: &Connection, p: &PuntoFirmado) -> rusqlite::Result<i64> {
    let log_id = i64::try_from(p.punto.log_id).unwrap_or(i64::MAX);
    let seq = i64::try_from(p.punto.seq).unwrap_or(i64::MAX);
    if p.signed_bytes != p.punto.signed_bytes() {
        return Err(no_vale("los bytes firmados no son los del punto"));
    }
    let head: Option<Vec<u8>> = conn
        .query_row(
            "SELECT entry_hash FROM log WHERE id = ?1",
            params![log_id],
            |r| r.get(0),
        )
        .optional()?;
    if head.as_deref() != Some(&p.punto.log_head[..]) {
        return Err(no_vale("la entrada del punto no es la del registro"));
    }
    if let Some(id) = conn
        .query_row(
            "SELECT checkpoint_id FROM checkpoints WHERE seq = ?1 AND log_id = ?2",
            params![seq, log_id],
            |r| r.get(0),
        )
        .optional()?
    {
        return Ok(id);
    }
    conn.execute(
        "INSERT INTO checkpoints (log_id, epoch, seq, log_head, catalog_hash, signed_bytes,
                                  signature, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            log_id,
            &p.punto.epoch[..],
            seq,
            &p.punto.log_head[..],
            &p.punto.catalog_hash[..],
            &p.signed_bytes,
            &p.firma[..],
            p.punto.creado
        ],
    )?;
    Ok(conn.last_insert_rowid())
}

fn no_vale(m: &str) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(m.to_string().into())
}

/// El último punto que firmó este equipo, apuntado fuera de `space.sqlite`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Testigo {
    /// Entrada que cubre.
    pub log_id: u64,
    /// Su `entry_hash`.
    pub log_head: [u8; 32],
    /// Puntos de control que había al firmarlo (con él): si luego hay menos, se han borrado.
    pub puntos: u64,
}

impl Testigo {
    /// Como texto, para `device.sqlite` (`log_id:hex:puntos`).
    pub fn a_texto(&self) -> String {
        format!(
            "{}:{}:{}",
            self.log_id,
            identidad::hex(&self.log_head),
            self.puntos
        )
    }

    /// Lee el texto de [`Testigo::a_texto`].
    pub fn de_texto(s: &str) -> Option<Self> {
        let mut partes = s.split(':');
        let log_id = partes.next()?.parse().ok()?;
        let h = partes.next()?;
        let puntos = partes.next()?.parse().ok()?;
        if partes.next().is_some() {
            return None;
        }
        if h.len() != 64 {
            return None;
        }
        let mut log_head = [0u8; 32];
        for (i, b) in log_head.iter_mut().enumerate() {
            *b = u8::from_str_radix(h.get(i * 2..i * 2 + 2)?, 16).ok()?;
        }
        Some(Self {
            log_id,
            log_head,
            puntos,
        })
    }
}

/// Antes de firmar un punto nuevo: el registro debe seguir siendo el que este equipo firmó
/// la última vez (la entrada del testigo, con su misma cabeza, y al menos tantos puntos).
/// Si no, no se firma nada encima: quedaría como bueno lo que alguien ha cambiado.
///
/// # Errors
///
/// Los de SQLite, o el motivo por el que no se puede firmar.
pub fn sigue_el_testigo(conn: &Connection, w: &Testigo) -> rusqlite::Result<Result<(), String>> {
    let head: Option<Vec<u8>> = conn
        .query_row(
            "SELECT entry_hash FROM log WHERE id = ?1",
            params![i64::try_from(w.log_id).unwrap_or(i64::MAX)],
            |r| r.get(0),
        )
        .optional()?;
    let puntos: i64 = conn.query_row("SELECT count(*) FROM checkpoints", [], |r| r.get(0))?;
    Ok(match head {
        None => Err(format!(
            "falta la entrada {} que este equipo firmó",
            w.log_id
        )),
        Some(h) if h != w.log_head => Err(format!(
            "la entrada {} no es la que firmó este equipo",
            w.log_id
        )),
        Some(_) if u64::try_from(puntos).unwrap_or(0) < w.puntos => Err(format!(
            "faltan puntos de control: este equipo había firmado {} y hay {puntos}",
            w.puntos
        )),
        Some(_) => Ok(()),
    })
}

/// Resultado de [`verificar`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verificacion {
    /// Todo cuadra.
    Correcta {
        /// Entradas comprobadas.
        entradas: u64,
        /// Puntos de control comprobados (bytes, firma y cabeza).
        puntos: u64,
        /// Fecha de la última entrada (`None` si no hay).
        ultima_ms: Option<i64>,
        /// Entradas posteriores al último punto (las más recientes, aún sin firmar).
        sin_cubrir: u64,
    },
    /// El registro no es el que escribió y firmó este equipo.
    Alterada {
        /// Primera entrada que puede estar cambiada.
        desde: i64,
        /// Última que puede estarlo (igual a `desde` si se sabe cuál es exactamente).
        hasta: i64,
        /// Fecha de la entrada `desde`, si existe.
        fecha_ms: Option<i64>,
        /// Qué se ha encontrado, en palabras.
        motivo: String,
    },
}

struct PuntoGuardado {
    id: i64,
    log_id: i64,
    epoch: Vec<u8>,
    seq: i64,
    log_head: Vec<u8>,
    catalog_hash: Vec<u8>,
    signed_bytes: Vec<u8>,
    firma: Vec<u8>,
    creado: i64,
}

/// Comprueba todo el registro de una carpeta: la cadena, cada punto de control firmado por
/// `publica` (la identidad de este equipo, que debe ser el anfitrión) y el `testigo` de
/// `device.sqlite`. Se para en el primer problema.
///
/// # Errors
///
/// Los de SQLite.
#[allow(clippy::too_many_lines)]
pub fn verificar(
    conn: &Connection,
    publica: &[u8; TAM_PUBLICA],
    testigo: Option<Testigo>,
) -> rusqlite::Result<Verificacion> {
    let t = conn.unchecked_transaction()?;
    let (space_id, anfitrion, generation): (Vec<u8>, Vec<u8>, i64) = t.query_row(
        "SELECT space_id, host_device_id, generation FROM space WHERE id = 1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let space_id: [u8; 16] = space_id
        .try_into()
        .map_err(|_| no_vale("space_id de tamaño incorrecto"))?;
    let anfitrion: [u8; 32] = anfitrion
        .try_into()
        .map_err(|_| no_vale("host_device_id de tamaño incorrecto"))?;
    let fecha_de = |id: i64| -> Option<i64> {
        t.query_row("SELECT ts FROM log WHERE id = ?1", params![id], |r| {
            r.get(0)
        })
        .ok()
    };
    let alterada = |desde: i64, hasta: i64, motivo: String| Verificacion::Alterada {
        desde,
        hasta,
        fecha_ms: fecha_de(desde),
        motivo,
    };
    if identidad::id_de_publica(publica) != anfitrion {
        return Ok(alterada(
            1,
            1,
            "la carpeta dice tener otro anfitrión, no este equipo".into(),
        ));
    }
    // Los puntos, en orden de la entrada que cubren.
    let puntos: Vec<PuntoGuardado> = {
        let mut st = t.prepare(
            "SELECT checkpoint_id, log_id, epoch, seq, log_head, catalog_hash, signed_bytes,
                    signature, created_at
               FROM checkpoints ORDER BY log_id, checkpoint_id",
        )?;
        let v = st
            .query_map([], |r| {
                Ok(PuntoGuardado {
                    id: r.get(0)?,
                    log_id: r.get(1)?,
                    epoch: r.get(2)?,
                    seq: r.get(3)?,
                    log_head: r.get(4)?,
                    catalog_hash: r.get(5)?,
                    signed_bytes: r.get(6)?,
                    firma: r.get(7)?,
                    creado: r.get(8)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        v
    };
    if let Some(w) = testigo {
        if (puntos.len() as u64) < w.puntos {
            return Ok(alterada(
                1,
                i64::try_from(w.log_id).unwrap_or(i64::MAX),
                format!(
                    "faltan puntos de control: este equipo había firmado {} y hay {}",
                    w.puntos,
                    puntos.len()
                ),
            ));
        }
    }
    // Primero, los bytes y la firma de cada punto: no dependen de la cadena.
    for p in &puntos {
        let campos = (|| {
            Some(Punto {
                anfitrion,
                space_id,
                epoch: p.epoch.clone().try_into().ok()?,
                generation: u64::try_from(generation).ok()?,
                seq: u64::try_from(p.seq).ok()?,
                log_id: u64::try_from(p.log_id).ok()?,
                log_head: p.log_head.clone().try_into().ok()?,
                catalog_hash: p.catalog_hash.clone().try_into().ok()?,
                creado: p.creado,
            })
        })();
        let Some(campos) = campos else {
            return Ok(alterada(
                p.log_id,
                p.log_id,
                format!("el punto de control nº {} está mal formado", p.id),
            ));
        };
        if p.signed_bytes != campos.signed_bytes() {
            return Ok(alterada(
                p.log_id,
                p.log_id,
                format!(
                    "el punto de control nº {} no dice lo mismo que lo que se firmó",
                    p.id
                ),
            ));
        }
        let firma: Option<[u8; TAM_FIRMA]> = p.firma.clone().try_into().ok();
        if !firma.is_some_and(|f| identidad::verificar(publica, &p.signed_bytes, &f)) {
            return Ok(alterada(
                p.log_id,
                p.log_id,
                format!(
                    "la firma del punto de control nº {} no es de este equipo",
                    p.id
                ),
            ));
        }
    }
    // Después, la cadena, comparando la cabeza en cada punto.
    let mut st = t.prepare(
        "SELECT l.id, l.ts, d.device_id, l.action, l.file_id, l.target, l.result, l.seq,
                l.prev_hash, l.entry_hash, l.device_no
           FROM log l LEFT JOIN devices d ON d.device_no = l.device_no
          ORDER BY l.id",
    )?;
    let mut filas = st.query([])?;
    let mut prev = genesis(&space_id);
    let mut esperado = 1i64;
    let mut n = 0u64;
    let mut ultima_ms = None;
    let mut sig_punto = 0usize;
    // Última entrada cubierta por un punto que cuadra: lo anterior está bien seguro.
    let mut buena_hasta = 0i64;
    let mut testigo_visto = false;
    let mut testigo_firmado = false;
    while let Some(f) = filas.next()? {
        let id: i64 = f.get(0)?;
        if id != esperado {
            return Ok(alterada(
                esperado,
                esperado,
                format!("falta la entrada {esperado} (el registro salta a la {id})"),
            ));
        }
        let una = |m: &str| Verificacion::Alterada {
            desde: id,
            hasta: id,
            fecha_ms: f.get(1).ok(),
            motivo: m.to_string(),
        };
        let equipo: Option<Vec<u8>> = f.get(2)?;
        let Some(equipo) = equipo.and_then(|e| <[u8; 32]>::try_from(e).ok()) else {
            return Ok(una("la entrada es de un equipo que la carpeta no conoce"));
        };
        let file_id: Option<Vec<u8>> = f.get(4)?;
        let file_id: Option<[u8; 16]> = match file_id {
            Some(v) => match v.try_into() {
                Ok(a) => Some(a),
                Err(_) => return Ok(una("la entrada tiene un identificador mal formado")),
            },
            None => None,
        };
        let ruta: Option<String> = f.get(5)?;
        let accion: String = f.get(3)?;
        let resultado: String = f.get(6)?;
        let fecha: i64 = f.get(1)?;
        let e = Nueva {
            fecha,
            device_no: f.get(10)?,
            equipo: &equipo,
            accion: &accion,
            file_id: file_id.as_ref(),
            ruta: ruta.as_deref(),
            resultado: &resultado,
            seq: f.get(7)?,
        };
        let prev_guardado: Vec<u8> = f.get(8)?;
        if prev_guardado != prev {
            return Ok(una(
                "la entrada no sigue a la anterior (se ha quitado, añadido o cambiado una)",
            ));
        }
        let h = encadenar(&prev, &sha256(&cuerpo(u64::try_from(id).unwrap_or(0), &e)));
        let guardado: Vec<u8> = f.get(9)?;
        if guardado != h {
            return Ok(una("la entrada se ha cambiado después de escribirla"));
        }
        while let Some(p) = puntos.get(sig_punto).filter(|p| p.log_id == id) {
            if p.log_head != h {
                // La cadena cuadra por sí sola, pero no con lo que se firmó: se rehízo desde
                // algún punto entre el anterior bueno y este.
                return Ok(alterada(
                    buena_hasta + 1,
                    id,
                    format!(
                        "el registro se ha rehecho: no coincide con el punto de control firmado \
                         nº {} (entrada {id})",
                        p.id
                    ),
                ));
            }
            buena_hasta = id;
            if testigo.is_some_and(|w| u64::try_from(id).ok() == Some(w.log_id)) {
                testigo_firmado = true;
            }
            sig_punto += 1;
        }
        if let Some(w) = testigo {
            if u64::try_from(id).ok() == Some(w.log_id) {
                if w.log_head != h {
                    return Ok(alterada(
                        buena_hasta + 1,
                        id,
                        "el registro no coincide con el último punto que este equipo apuntó \
                         aparte"
                            .into(),
                    ));
                }
                testigo_visto = true;
            }
        }
        prev = h;
        ultima_ms = Some(fecha);
        esperado += 1;
        n += 1;
    }
    if let Some(p) = puntos.get(sig_punto) {
        return Ok(alterada(
            esperado,
            p.log_id,
            format!(
                "el punto de control nº {} cubre la entrada {}, que ya no está",
                p.id, p.log_id
            ),
        ));
    }
    if let Some(w) = testigo {
        let w_id = i64::try_from(w.log_id).unwrap_or(i64::MAX);
        if !testigo_visto {
            return Ok(alterada(
                esperado.min(w_id),
                w_id,
                format!(
                    "faltan entradas: este equipo apuntó aparte la {}, y el registro llega a la {}",
                    w.log_id,
                    esperado - 1
                ),
            ));
        }
        if !testigo_firmado {
            return Ok(alterada(
                buena_hasta + 1,
                w_id,
                format!(
                    "faltan puntos de control: el último que firmó este equipo (entrada {}) no \
                     está",
                    w.log_id
                ),
            ));
        }
    }
    Ok(Verificacion::Correcta {
        entradas: n,
        puntos: puntos.len() as u64,
        ultima_ms,
        sin_cubrir: u64::try_from((esperado - 1) - buena_hasta).unwrap_or(0),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn de_hex(s: &str) -> Vec<u8> {
        let s: String = s.split_whitespace().collect();
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn los_bytes_del_punto_son_los_del_vector_de_protocolo() {
        let p = Punto {
            anfitrion: [0x11; 32],
            space_id: de_hex("0190f3a2b4c47d8e9a0b1c2d3e4f5061")
                .try_into()
                .unwrap(),
            epoch: de_hex("0190f3a2b4c47d8e9a0b1c2d3e4f5062")
                .try_into()
                .unwrap(),
            generation: 0,
            seq: 1,
            log_id: 1,
            log_head: de_hex("6a0d0e927123c1d7ad12b6c491313775137698f1a30d4984156c53f8f46b15f6")
                .try_into()
                .unwrap(),
            catalog_hash: de_hex(
                "96f903518b897fbde3d2f1eed28c0bd8b680c48683c50e9f3f4c0ea423366c1e",
            )
            .try_into()
            .unwrap(),
            creado: 0x0000_019a_c9e8_ab60,
        };
        let esperado = de_hex(
            "aa00781861746d6f7370686572652d636865636b706f696e742d76310158201111
             111111111111111111111111111111111111111111111111111111111111025001
             90f3a2b4c47d8e9a0b1c2d3e4f506103500190f3a2b4c47d8e9a0b1c2d3e4f5062
             0400050106010758206a0d0e927123c1d7ad12b6c491313775137698f1a30d4984
             156c53f8f46b15f608582096f903518b897fbde3d2f1eed28c0bd8b680c48683c5
             0e9f3f4c0ea423366c1e091b0000019ac9e8ab60",
        );
        assert_eq!(p.signed_bytes(), esperado);
        assert_eq!(esperado.len(), 185);
        assert_eq!(
            identidad::hex(&p.hash()),
            "94823c36194ba316239cef2a674b53544eeb09db1c54dc1b7fdfb3ea74cf1103"
        );
    }

    #[test]
    fn el_testigo_va_y_vuelve_como_texto() {
        let w = Testigo {
            log_id: 1234,
            log_head: [0xab; 32],
            puntos: 7,
        };
        assert_eq!(Testigo::de_texto(&w.a_texto()), Some(w));
        assert_eq!(Testigo::de_texto("12:abc:1"), None);
        assert_eq!(Testigo::de_texto(&format!("{}:x", w.a_texto())), None);
        assert_eq!(Testigo::de_texto("x"), None);
    }

    #[test]
    fn cuando_toca_un_punto() {
        let s = SinCubrir {
            punto: Punto {
                anfitrion: [0; 32],
                space_id: [0; 16],
                epoch: [0; 16],
                generation: 0,
                seq: 1,
                log_id: 5,
                log_head: [0; 32],
                catalog_hash: HUELLA_PENDIENTE,
                creado: 0,
            },
            entradas: 3,
            primera_ms: 1_000_000,
            hay_puntos: true,
        };
        assert!(!toca(&s, 1_000_000 + CADA_MS - 1, false));
        assert!(toca(&s, 1_000_000 + CADA_MS, false));
        assert!(toca(&s, 1_000_001, true));
        assert!(toca(
            &SinCubrir {
                hay_puntos: false,
                ..s.clone()
            },
            1_000_001,
            false
        ));
        assert!(toca(
            &SinCubrir {
                entradas: CADA_ENTRADAS,
                ..s
            },
            1_000_001,
            false
        ));
    }
}
