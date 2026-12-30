//! Lo que el escritor hace con el freno de cambios masivos (set P, HU-1.39; [`crate::freno`]).

use rusqlite::params;

use super::Escritor;
use crate::espacio::ahora_ms;
use crate::freno::{self, Guardar, Vigilante};
use crate::registro;

/// Qué se decide con una ráfaga (V-10-E04).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    /// «Entendido».
    Aceptar,
    /// «Restaurar lo eliminado», terminado: archivos recuperados y los que no se pudo.
    Restaurado {
        /// Recuperados.
        recuperados: u64,
        /// No recuperables.
        no_recuperables: u64,
    },
}

impl Escritor {
    /// Activa el freno con `numero` archivos en 5 minutos, contando desde `desde_ms`; con 0, lo
    /// desactiva. El número propio de la carpeta (`space.brake_count`), si lo tiene, manda.
    pub(super) fn poner_freno(&mut self, numero: u32, desde_ms: i64) -> rusqlite::Result<()> {
        let propio: Option<i64> =
            self.alm
                .conexion()
                .query_row("SELECT brake_count FROM space", [], |f| f.get(0))?;
        let numero = propio.map_or(numero, |n| u32::try_from(n).unwrap_or(u32::MAX));
        if numero == 0 {
            self.freno = None;
            return Ok(());
        }
        match self.freno.as_mut() {
            Some(v) => v.poner_numero(numero),
            None => {
                self.freno = Some(Vigilante::nuevo(
                    self.alm.conexion(),
                    numero,
                    desde_ms,
                    ahora_ms(),
                )?);
            }
        }
        self.numero_freno = numero;
        self.mirar_freno()
    }

    /// Mira si lo último que se ha anotado hace saltar el freno. Se llama después de cada cosa
    /// que hace el escritor.
    pub(super) fn mirar_freno(&mut self) -> rusqlite::Result<()> {
        let Some(mut v) = self.freno.take() else {
            return Ok(());
        };
        let r = self.mirar_con(&mut v);
        self.freno = Some(v);
        r
    }

    fn mirar_con(&mut self, v: &mut Vigilante) -> rusqlite::Result<()> {
        let (space_id, equipo, device_no) = (self.space_id, self.equipo, self.device_no);
        let numero = self.numero_freno;
        while let Some(cosas) = v.mirar(self.alm.conexion())? {
            for (origen, g) in cosas {
                let t = self.alm.conexion().transaction()?;
                match g {
                    Guardar::Sigue {
                        id,
                        hasta,
                        contado,
                        eliminados,
                        modificados,
                    } => {
                        t.execute(
                            "UPDATE brake_events SET ended_at = ?2, end_log = ?3, counted = ?4,
                                    deleted = ?5, modified = ?6
                              WHERE event_id = ?1 AND state = 'activo'",
                            params![
                                id,
                                hasta.0,
                                hasta.1,
                                contado.cast_signed(),
                                eliminados.cast_signed(),
                                modificados.cast_signed()
                            ],
                        )?;
                        t.commit()?;
                    }
                    Guardar::Nuevo {
                        periodo,
                        desde,
                        hasta,
                        contado,
                        eliminados,
                        modificados,
                        ..
                    } => {
                        t.execute(
                            "INSERT INTO brake_events (origin_kind, period, start_seq, counted,
                                    started_at, start_log, end_log, ended_at, deleted, modified)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                            params![
                                origen.nombre(),
                                periodo.nombre(),
                                desde.1,
                                contado.cast_signed(),
                                desde.0,
                                desde.2,
                                hasta.1,
                                hasta.0,
                                eliminados.cast_signed(),
                                modificados.cast_signed()
                            ],
                        )?;
                        let id = t.last_insert_rowid();
                        registro::anotar(
                            &t,
                            &space_id,
                            &registro::Nueva {
                                fecha: ahora_ms(),
                                device_no,
                                equipo: &equipo,
                                accion: "freno",
                                file_id: None,
                                ruta: Some(&freno::en_palabras(origen, periodo, numero)),
                                resultado: "hecho",
                                seq: None,
                            },
                        )?;
                        t.commit()?;
                        v.guardado(origen, id, periodo);
                    }
                }
            }
        }
        Ok(())
    }

    /// Cierra una ráfaga. `false` si ya estaba decidida o no existe.
    pub(super) fn decidir_freno(&mut self, id: i64, d: Decision) -> rusqlite::Result<bool> {
        let (space_id, equipo, device_no) = (self.space_id, self.equipo, self.device_no);
        let ahora = ahora_ms();
        let Some(e) = freno::evento(self.alm.conexion(), id)? else {
            return Ok(false);
        };
        let (estado, rec, no) = match d {
            Decision::Aceptar => ("aceptado", None, None),
            Decision::Restaurado {
                recuperados,
                no_recuperables,
            } => (
                "revertido",
                Some(recuperados.cast_signed()),
                Some(no_recuperables.cast_signed()),
            ),
        };
        let t = self.alm.conexion().transaction()?;
        let n = t.execute(
            "UPDATE brake_events SET state = ?2, decided_at = ?3, recovered = ?4, lost = ?5
              WHERE event_id = ?1 AND state = 'activo'",
            params![id, estado, ahora, rec, no],
        )?;
        if n == 0 {
            return Ok(false);
        }
        registro::anotar(
            &t,
            &space_id,
            &registro::Nueva {
                fecha: ahora,
                device_no,
                equipo: &equipo,
                accion: "aprobar",
                file_id: None,
                ruta: Some(&match rec {
                    None => "freno de seguridad: cambios aceptados".to_string(),
                    Some(r) => format!("freno de seguridad: {r} archivos recuperados"),
                }),
                resultado: "hecho",
                seq: None,
            },
        )?;
        t.commit()?;
        if let Some(mut v) = self.freno.take() {
            let r = v.decidido(self.alm.conexion(), e.origen);
            self.freno = Some(v);
            r?;
        }
        Ok(true)
    }
}
