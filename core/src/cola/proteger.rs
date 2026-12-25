//! El escritor de lo protegido (HU-1.38) y de dejar de compartir (HU-1.11); set O de la
//! fase 1, `D-89`.
//!
//! - **Proteger** o quitar la protección es un cambio de la carpeta compartida (los demás
//!   equipos verán la marca, PROTOCOLO 3.2): una revisión, `changed_seq` de cada entrada y su
//!   `proteger` o `desproteger` en el registro. No abre fila en `entry_revs`: esa historia dice
//!   dónde estaba cada cosa, cómo se llamaba y qué versión tenía, y nada de eso cambia.
//! - **Dejar de compartir** pone `space.state = 'archivado'` y anota `cerrar_espacio`; volver a
//!   compartirla, `activo` y `abrir_espacio`. No son revisiones: la lista no cambia.

use rusqlite::params;

use super::papelera::op_local;
use super::{fallo, Autor, Escritor};
use crate::espacio::ahora_ms;
use crate::papelera;
use crate::registro;

impl Escritor {
    pub(super) fn proteger(&mut self, cuales: &[[u8; 16]], si: bool) -> rusqlite::Result<u64> {
        let (space_id, equipo, device_no) = (self.space_id, self.equipo, self.device_no);
        let autor = Autor {
            space_id: &space_id,
            equipo: &equipo,
            device_no,
        };
        let t = self.alm.conexion().transaction()?;
        let seq: i64 = t.query_row("SELECT seq + 1 FROM space", [], |f| f.get(0))?;
        let ahora = ahora_ms();
        let mut n = 0;
        for id in cuales {
            if !papelera::viva(&t, id)? {
                return Err(fallo("ese elemento ya no está en la carpeta"));
            }
            let cambia = t.execute(
                "UPDATE entries SET protected = ?2, changed_seq = ?3
                  WHERE file_id = ?1 AND protected <> ?2",
                params![&id[..], i64::from(si), seq],
            )?;
            if cambia == 0 {
                continue;
            }
            n += 1;
            let ruta = papelera::ruta_completa(&t, id)?.unwrap_or_default();
            registro::anotar(
                &t,
                &space_id,
                &registro::Nueva {
                    fecha: ahora,
                    device_no,
                    equipo: &equipo,
                    accion: if si { "proteger" } else { "desproteger" },
                    file_id: Some(id),
                    ruta: Some(&ruta),
                    resultado: "aplicada",
                    seq: Some(seq),
                },
            )?;
        }
        if n > 0 {
            op_local(&t, &autor, "proteger", seq, ahora)?;
            t.commit()?;
        }
        Ok(n)
    }

    pub(super) fn archivar(&mut self, si: bool) -> rusqlite::Result<()> {
        let (space_id, equipo, device_no) = (self.space_id, self.equipo, self.device_no);
        let t = self.alm.conexion().transaction()?;
        let estado = if si { "archivado" } else { "activo" };
        let n = t.execute(
            "UPDATE space SET state = ?1 WHERE state <> ?1",
            params![estado],
        )?;
        if n > 0 {
            let nombre: String = t.query_row("SELECT name FROM space", [], |f| f.get(0))?;
            registro::anotar(
                &t,
                &space_id,
                &registro::Nueva {
                    fecha: ahora_ms(),
                    device_no,
                    equipo: &equipo,
                    accion: if si {
                        "cerrar_espacio"
                    } else {
                        "abrir_espacio"
                    },
                    file_id: None,
                    ruta: Some(&nombre),
                    resultado: "hecho",
                    seq: None,
                },
            )?;
        }
        t.commit()
    }
}
