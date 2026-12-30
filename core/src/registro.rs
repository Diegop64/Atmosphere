//! Registro de actividad de un espacio, encadenado por hash (PROTOCOLO 5.3.1; ARQ 6.4, 9.x;
//! set B de la fase 1). Los puntos de control firmados llegan en el set I (HU-1.36, HU-1.37).
//!
//! ```text
//! cuerpo(e)     = CBOR determinista {1 log_id, 2 fecha, 3 equipo, 4 accion, 5 file_id?,
//!                                    6 ruta?, 7 resultado, 8 seq?, 9 firmado?, 10 firma?}
//! resumen(e)    = SHA-256(cuerpo(e))
//! entry_hash(e) = SHA-256("atmosphere-log-v1" ‖ prev_hash(e) ‖ resumen(e))
//! prev_hash(1)  = SHA-256("atmosphere-log-genesis-v1" ‖ space_id)
//! ```

use rusqlite::{params, Connection, OptionalExtension};

use crate::cbor::{Mapa, Valor};
use crate::identidad::sha256;

/// Acciones del registro (PROTOCOLO 5.3.1, lista cerrada).
pub const ACCIONES: &[&str] = &[
    "crear",
    "nueva_version",
    "mover",
    "borrar",
    "restaurar",
    "purgar",
    "proteger",
    "desproteger",
    "retirar",
    "aprobar",
    "denegar",
    "miembro",
    "cambio_de_epoca",
    "abrir_espacio",
    "cerrar_espacio",
    "freno",
];

/// Resultados del registro (PROTOCOLO 5.3.1, lista cerrada).
pub const RESULTADOS: &[&str] = &["aplicada", "conflicto", "rechazada", "pendiente", "hecho"];

/// Una entrada nueva, antes de encadenarla.
#[derive(Debug, Clone)]
pub struct Nueva<'a> {
    /// Milisegundos desde 1970.
    pub fecha: i64,
    /// `device_no` local del autor.
    pub device_no: i64,
    /// ID completo del autor (32 bytes), el que va en el cuerpo.
    pub equipo: &'a [u8; 32],
    /// Acción, de [`ACCIONES`].
    pub accion: &'a str,
    /// Archivo o carpeta afectado.
    pub file_id: Option<&'a [u8; 16]>,
    /// Ruta legible en ese momento.
    pub ruta: Option<&'a str>,
    /// Resultado, de [`RESULTADOS`].
    pub resultado: &'a str,
    /// Revisión del espacio.
    pub seq: Option<i64>,
}

/// Cabeza de la cadena antes de la primera entrada.
pub fn genesis(space_id: &[u8; 16]) -> [u8; 32] {
    let mut b = b"atmosphere-log-genesis-v1".to_vec();
    b.extend_from_slice(space_id);
    sha256(&b)
}

/// Cuerpo CBOR determinista de una entrada.
pub fn cuerpo(log_id: u64, e: &Nueva<'_>) -> Vec<u8> {
    Mapa::nuevo()
        .con(1, Valor::Entero(log_id))
        .con(2, Valor::Entero(u64::try_from(e.fecha).unwrap_or(0)))
        .con(3, Valor::Bytes(e.equipo.to_vec()))
        .con(4, Valor::Texto(e.accion.to_string()))
        .con_opcional(5, e.file_id.map(|f| Valor::Bytes(f.to_vec())))
        .con_opcional(6, e.ruta.map(|r| Valor::Texto(r.to_string())))
        .con(7, Valor::Texto(e.resultado.to_string()))
        .con_opcional(
            8,
            e.seq.map(|s| Valor::Entero(u64::try_from(s).unwrap_or(0))),
        )
        .codificar()
}

/// `entry_hash` a partir del anterior y del resumen del cuerpo.
pub fn encadenar(prev: &[u8; 32], resumen: &[u8; 32]) -> [u8; 32] {
    let mut b = b"atmosphere-log-v1".to_vec();
    b.extend_from_slice(prev);
    b.extend_from_slice(resumen);
    sha256(&b)
}

/// Añade una entrada al registro, encadenada a la anterior. Va dentro de la transacción del
/// escritor: el `log_id` es el siguiente sin huecos.
pub fn anotar(conn: &Connection, space_id: &[u8; 16], e: &Nueva<'_>) -> rusqlite::Result<i64> {
    debug_assert!(ACCIONES.contains(&e.accion), "acción {}", e.accion);
    debug_assert!(
        RESULTADOS.contains(&e.resultado),
        "resultado {}",
        e.resultado
    );
    let ultima: Option<(i64, Vec<u8>)> = conn
        .query_row(
            "SELECT id, entry_hash FROM log ORDER BY id DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;
    let (log_id, prev) = match ultima {
        Some((id, h)) => (
            id + 1,
            h.try_into().map_err(|_| {
                rusqlite::Error::InvalidColumnType(
                    1,
                    "entry_hash".into(),
                    rusqlite::types::Type::Blob,
                )
            })?,
        ),
        None => (1, genesis(space_id)),
    };
    let resumen = sha256(&cuerpo(u64::try_from(log_id).unwrap_or(0), e));
    let h = encadenar(&prev, &resumen);
    conn.execute(
        "INSERT INTO log (id, ts, device_no, action, file_id, target, result, seq, prev_hash, entry_hash)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            log_id,
            e.fecha,
            e.device_no,
            e.accion,
            e.file_id.map(|f| f.to_vec()),
            e.ruta,
            e.resultado,
            e.seq,
            prev.to_vec(),
            h.to_vec()
        ],
    )?;
    Ok(log_id)
}

/// Resultado de comprobar la cadena.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Comprobacion {
    /// Toda la cadena cuadra. Número de entradas y cabeza.
    Correcta {
        /// Entradas comprobadas.
        entradas: u64,
        /// `entry_hash` de la última (o la génesis si no hay).
        cabeza: [u8; 32],
    },
    /// La primera entrada que no cuadra y por qué.
    Rota {
        /// `log_id` de la entrada.
        log_id: i64,
        /// Qué falla.
        motivo: String,
    },
}

/// Recorre todo el registro y comprueba la cadena: `log_id` sin huecos, `prev_hash` igual al
/// `entry_hash` anterior y `entry_hash` recalculado desde el cuerpo. `equipos` traduce
/// `device_no` a ID completo (tabla `devices`).
pub fn comprobar(conn: &Connection, space_id: &[u8; 16]) -> rusqlite::Result<Comprobacion> {
    let mut st = conn.prepare(
        "SELECT l.id, l.ts, d.device_id, l.action, l.file_id, l.target, l.result, l.seq,
                l.prev_hash, l.entry_hash, l.device_no
           FROM log l LEFT JOIN devices d ON d.device_no = l.device_no
          ORDER BY l.id",
    )?;
    let mut filas = st.query([])?;
    let mut prev = genesis(space_id);
    let mut esperado = 1i64;
    let mut n = 0u64;
    while let Some(f) = filas.next()? {
        let id: i64 = f.get(0)?;
        let rota = |m: &str| Comprobacion::Rota {
            log_id: id,
            motivo: m.to_string(),
        };
        if id != esperado {
            return Ok(rota(&format!("hueco: se esperaba {esperado}")));
        }
        let equipo: Option<Vec<u8>> = f.get(2)?;
        let Some(equipo) = equipo.and_then(|e| <[u8; 32]>::try_from(e).ok()) else {
            return Ok(rota("equipo desconocido"));
        };
        let file_id: Option<Vec<u8>> = f.get(4)?;
        let file_id: Option<[u8; 16]> = match file_id {
            Some(v) => match v.try_into() {
                Ok(a) => Some(a),
                Err(_) => return Ok(rota("file_id de tamaño incorrecto")),
            },
            None => None,
        };
        let ruta: Option<String> = f.get(5)?;
        let accion: String = f.get(3)?;
        let resultado: String = f.get(6)?;
        let e = Nueva {
            fecha: f.get(1)?,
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
            return Ok(rota("prev_hash no es el entry_hash anterior"));
        }
        let h = encadenar(&prev, &sha256(&cuerpo(u64::try_from(id).unwrap_or(0), &e)));
        let guardado: Vec<u8> = f.get(9)?;
        if guardado != h {
            return Ok(rota("entry_hash no cuadra con el cuerpo"));
        }
        prev = h;
        esperado += 1;
        n += 1;
    }
    Ok(Comprobacion::Correcta {
        entradas: n,
        cabeza: prev,
    })
}
