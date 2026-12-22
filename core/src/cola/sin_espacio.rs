//! Cuando el disco se queda sin espacio por encima de la reserva (ARQ 6.1, DUD-32; set I de
//! la fase 1, HU-1.40).
//!
//! - La app mira el espacio libre y se lo dice a la cola con [`Cola::poner_sin_espacio`].
//!   Mientras falta, [`crate::reconciliar::aplicar`] no copia los textos (la versión queda
//!   `none` y el registro lo marca con «(sin copia: falta espacio)») y la preparación del
//!   historial espera ([`crate::indexar`]). Los documentos siguen con su enlace duro, que no
//!   ocupa sitio.
//! - Al volver a haber espacio, [`recuperar`] busca los textos cuya **versión actual** se
//!   quedó sin copia por falta de espacio y, si el archivo sigue igual (misma huella), guarda
//!   su copia: la versión pasa a `chunks` y el archivo vuelve a estar protegido (decisión del
//!   usuario, `D-83`). Lo que cambió más de una vez mientras tanto no vuelve.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::mpsc;

use rusqlite::{params, Connection};

use super::{Cola, Escritor, Peticion};
use crate::almacen::{ErrorAlmacen, Preparado};
use crate::indexar::{self, Guardar, Indexado, Pendiente};

/// Una copia que se recupera.
#[derive(Debug, Clone)]
pub struct Recuperar {
    /// La versión que se quedó sin copia.
    pub version_id: i64,
    /// Su contenido, leído del disco (con la misma huella).
    pub preparado: Preparado,
}

/// Una versión actual que se quedó sin copia por falta de espacio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PorRecuperar {
    /// Archivo.
    pub file_id: [u8; 16],
    /// Versión.
    pub version_id: i64,
    /// Su huella.
    pub huella: [u8; 32],
    /// Su tamaño.
    pub tamano: u64,
}

/// Lo que hizo [`recuperar`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Recuperacion {
    /// Versiones que vuelven a tener copia.
    pub recuperadas: u64,
    /// Archivos que ya no son como esa versión (cambiaron otra vez, o no están): sin copia.
    pub cambiados: u64,
}

/// Bytes por lote al recuperar.
const BYTES_POR_LOTE: u64 = 64 * 1024 * 1024;

impl Cola {
    /// Dice si falta espacio en el disco de la carpeta. Devuelve lo que había antes.
    pub fn poner_sin_espacio(&self, sin: bool) -> bool {
        self.sin_espacio.swap(sin, Ordering::SeqCst)
    }

    /// Si falta espacio (lo último que dijo la app).
    pub fn sin_espacio(&self) -> bool {
        self.sin_espacio.load(Ordering::SeqCst)
    }

    /// Guarda las copias recuperadas. No es una revisión: el catálogo no cambia, solo cómo
    /// está guardada una versión que ya existía. Devuelve cuántas versiones pasan a tener
    /// copia.
    ///
    /// # Errors
    ///
    /// Si el escritor no responde, o los de SQLite y el almacén.
    pub fn recuperar_copias(&self, lote: Vec<Recuperar>) -> Result<u64, String> {
        let (respuesta, rx) = mpsc::channel();
        self.tx
            .as_ref()
            .ok_or("la cola está cerrada")?
            .send(Peticion::Recuperar { lote, respuesta })
            .map_err(|_| "el escritor del espacio no responde".to_string())?;
        rx.recv()
            .map_err(|_| "el escritor del espacio se detuvo".to_string())?
    }
}

impl Escritor {
    pub(super) fn recuperar_copias(&mut self, lote: Vec<Recuperar>) -> Result<u64, ErrorAlmacen> {
        let mut l = self.alm.lote();
        for x in &lote {
            l.guardar_preparado(&x.preparado)?;
        }
        let mut n = 0u64;
        l.confirmar_con(|tx| {
            let mut st = tx.prepare_cached(
                "UPDATE versions SET storage = 'chunks'
                  WHERE version_id = ?1 AND content_hash = ?2 AND storage = 'none'",
            )?;
            for x in &lote {
                n += st.execute(params![x.version_id, &x.preparado.huella[..]])? as u64;
            }
            Ok(())
        })?;
        Ok(n)
    }
}

/// Las versiones actuales que se quedaron sin copia por falta de espacio: su última entrada
/// `nueva_version` del registro lleva la marca, y siguen siendo `none`.
///
/// # Errors
///
/// Los de SQLite.
pub fn por_recuperar(conn: &Connection) -> rusqlite::Result<Vec<PorRecuperar>> {
    let marca = format!("% ({})", crate::actividad::SIN_ESPACIO);
    let mut st = conn.prepare(&format!(
        "{}
         SELECT v.file_id, v.version_id, v.content_hash, v.size
           FROM versions v
           JOIN entries e ON e.file_id = v.file_id AND e.excluded = 0
                         AND e.file_id NOT IN ocultas
          WHERE v.storage = 'none' AND v.content_hash IS NOT NULL
            AND v.version_no = (SELECT max(version_no) FROM versions WHERE file_id = v.file_id)
            AND (SELECT l.target FROM log l
                  WHERE l.file_id = v.file_id AND l.action = 'nueva_version'
                  ORDER BY l.id DESC LIMIT 1) LIKE ?1",
        crate::papelera::VIVAS
    ))?;
    let filas = st
        .query_map(params![marca], |f| {
            let a: Vec<u8> = f.get(0)?;
            let h: Vec<u8> = f.get(2)?;
            let tam: i64 = f.get(3)?;
            Ok((a, f.get::<_, i64>(1)?, h, tam))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(filas
        .into_iter()
        .filter_map(|(a, v, h, tam)| {
            Some(PorRecuperar {
                file_id: a.try_into().ok()?,
                version_id: v,
                huella: h.try_into().ok()?,
                tamano: u64::try_from(tam).unwrap_or(0),
            })
        })
        .collect())
}

/// Recupera las copias que se pueda (ver el módulo). Lee cada archivo fuera del escritor y
/// solo guarda los que siguen teniendo la huella de su versión.
///
/// # Errors
///
/// Los de SQLite, el almacén o el escritor, como texto.
pub fn recuperar(cola: &Cola, raiz: &Path) -> Result<Recuperacion, String> {
    let lector =
        crate::espacio::Lector::abrir(cola.carpeta_interna()).map_err(|e| e.to_string())?;
    let lista = por_recuperar(lector.conexion()).map_err(|e| e.to_string())?;
    let mut r = Recuperacion::default();
    if lista.is_empty() {
        return Ok(r);
    }
    let (param, umbral) = indexar::parametros(lector.conexion()).map_err(|e| e.to_string())?;
    let mut compresor = crate::almacen::compresor(&param).map_err(|e| e.to_string())?;
    let mut lote: Vec<Recuperar> = Vec::new();
    let mut bytes = 0u64;
    for p in lista {
        if cola.sin_espacio() {
            break;
        }
        let Some(ruta) = lector.ruta_de(&p.file_id).map_err(|e| e.to_string())? else {
            r.cambiados += 1;
            continue;
        };
        let nombre = ruta.rsplit('/').next().unwrap_or(&ruta).to_string();
        let pendiente = Pendiente {
            file_id: p.file_id,
            version_id: p.version_id,
            ruta: crate::nombres::ruta_en_disco(raiz, &ruta),
            nombre,
            tamano: p.tamano,
            sin_historial: false,
        };
        match indexar::procesar(&pendiente, &param, umbral, &mut compresor) {
            Indexado::Hecho {
                huella,
                guardar: Guardar::Bloques(preparado),
                ..
            } if huella == p.huella => {
                bytes += preparado.tamano;
                lote.push(Recuperar {
                    version_id: p.version_id,
                    preparado,
                });
            }
            _ => r.cambiados += 1,
        }
        if bytes >= BYTES_POR_LOTE {
            r.recuperadas += cola.recuperar_copias(std::mem::take(&mut lote))?;
            bytes = 0;
        }
    }
    if !lote.is_empty() {
        r.recuperadas += cola.recuperar_copias(lote)?;
    }
    Ok(r)
}
