//! Ajustes de la carpeta que no cambian la lista (set H de la fase 1): «Ahorrar espacio»
//! (`D-80`, HU-1.19), el umbral de archivo grande y sus avisos (HU-1.20, A-02) y la marca del
//! diario USN (HU-1.21). Pasan por el escritor (ARQ 6.4), pero no son revisiones: no cambian
//! nada de lo que ven los miembros.

use rusqlite::params;

use super::{fallo, Escritor};
use crate::espacio::ahora_ms;
use crate::puntos::{self, PuntoFirmado};

/// Un ajuste que guarda [`super::Cola::ajustar`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ajuste {
    /// «Ahorrar espacio» (`space.autosave`) y, si se da, la longitud de su ventana en segundos
    /// (`space.autosave_window_s`, 600 por defecto).
    AhorrarEspacio {
        /// Encendido.
        encendido: bool,
        /// Segundos de la ventana (de 60 a 86 400).
        ventana_s: Option<u32>,
    },
    /// Umbral de archivo grande en bytes (`space.large_file_threshold`, de 1 MB a 100 GB).
    /// Vale para las versiones que se guarden a partir de ahora.
    UmbralGrande(u64),
    /// Archivos grandes de los que ya se avisó (`file_id`, tamaño): no se vuelve a avisar.
    GrandesAvisados(Vec<([u8; 16], u64)>),
    /// Se avisó de un archivo grande al abrirlo desde la app (`D-93`): su `file_id` y tamaño.
    GrandeAbierto([u8; 16], u64),
    /// Avisar de los archivos grandes (`false`: «No volver a avisar» en esta carpeta).
    AvisarGrandes(bool),
    /// Hasta dónde está recogido el diario USN: su identificador y el USN siguiente.
    MarcaUsn {
        /// Identificador del diario.
        diario: u64,
        /// USN hasta el que todo está recogido.
        usn: i64,
    },
    /// Olvidar la marca del diario (la próxima vez, lectura completa).
    SinMarcaUsn,
}

/// Límites del umbral de archivo grande.
pub const UMBRAL_GRANDE_MIN: u64 = 1024 * 1024;
/// 100 GB, el tamaño de archivo probado (ARQ 6.12).
pub const UMBRAL_GRANDE_MAX: u64 = 100 * 1024 * 1024 * 1024;

impl Escritor {
    /// Guarda un punto de control firmado, en su transacción ([`crate::puntos::guardar`]).
    pub(super) fn guardar_punto(&mut self, p: &PuntoFirmado) -> rusqlite::Result<i64> {
        let t = self.alm.conexion().transaction()?;
        let id = puntos::guardar(&t, p)?;
        t.commit()?;
        Ok(id)
    }

    pub(super) fn ajustar(&mut self, a: &Ajuste) -> rusqlite::Result<()> {
        let t = self.alm.conexion().transaction()?;
        match a {
            Ajuste::AhorrarEspacio {
                encendido,
                ventana_s,
            } => {
                if let Some(v) = ventana_s {
                    if !(60..=86_400).contains(v) {
                        return Err(fallo("la ventana de «Ahorrar espacio» va de 1 min a 1 día"));
                    }
                }
                t.execute(
                    "UPDATE space SET autosave = ?1,
                            autosave_window_s = coalesce(?2, autosave_window_s)",
                    params![i64::from(*encendido), ventana_s],
                )?;
            }
            Ajuste::UmbralGrande(b) => {
                if !(UMBRAL_GRANDE_MIN..=UMBRAL_GRANDE_MAX).contains(b) {
                    return Err(fallo("el umbral de archivo grande va de 1 MB a 100 GB"));
                }
                t.execute(
                    "UPDATE space SET large_file_threshold = ?1",
                    params![i64::try_from(*b).unwrap_or(i64::MAX)],
                )?;
            }
            Ajuste::GrandesAvisados(v) => {
                let ahora = ahora_ms();
                let mut st = t.prepare(
                    "INSERT INTO large_notified (file_id, size, notified_at)
                     SELECT ?1, ?2, ?3 WHERE EXISTS (SELECT 1 FROM entries WHERE file_id = ?1)
                     ON CONFLICT (file_id) DO UPDATE SET size = ?2, notified_at = ?3",
                )?;
                for (id, tam) in v {
                    st.execute(params![
                        &id[..],
                        i64::try_from(*tam).unwrap_or(i64::MAX),
                        ahora
                    ])?;
                }
            }
            Ajuste::GrandeAbierto(id, tam) => {
                t.execute(
                    "INSERT INTO large_notified (file_id, size, notified_at, opened_at)
                     SELECT ?1, ?2, ?3, ?3 WHERE EXISTS (SELECT 1 FROM entries WHERE file_id = ?1)
                     ON CONFLICT (file_id) DO UPDATE SET opened_at = ?3",
                    params![&id[..], i64::try_from(*tam).unwrap_or(i64::MAX), ahora_ms()],
                )?;
            }
            Ajuste::AvisarGrandes(s) => {
                t.execute(
                    "UPDATE space SET large_notices = ?1",
                    params![i64::from(*s)],
                )?;
            }
            Ajuste::MarcaUsn { diario, usn } => {
                // El identificador del diario es un u64: se guarda con sus mismos bits.
                t.execute(
                    "UPDATE space SET usn_journal_id = ?1, usn_next = ?2, usn_marked_at = ?3",
                    params![i64::from_ne_bytes(diario.to_ne_bytes()), usn, ahora_ms()],
                )?;
            }
            Ajuste::SinMarcaUsn => {
                t.execute(
                    "UPDATE space SET usn_journal_id = NULL, usn_next = NULL, usn_marked_at = NULL",
                    [],
                )?;
            }
        }
        t.commit()
    }
}
