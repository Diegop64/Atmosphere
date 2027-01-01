//! El escritor de la papelera (set K de la fase 1: HU-1.26, HU-1.27, HU-1.28; `D-85`). Ver
//! [`crate::papelera`].
//!
//! - **Enviar a la papelera** desde la app: una revisión; cada elemento queda con
//!   `deleted = 1` (si es una carpeta, solo ella: regla 3), cierra y abre su fila de
//!   `entry_revs`, sube `children_seq` de su carpeta, `disk_state` pasa a `ausente` (con sus
//!   datos, por si vuelve) y el registro lleva `borrar` con su ruta. Los archivos sin copia a
//!   los que la app hizo un enlace en `whole\` pasan a `storage = 'whole'`.
//! - **Borrado fuera de Atmosphere** ([`CambioDisco::Borrado`](crate::reconciliar::CambioDisco)):
//!   lo mismo, dentro del grupo de cambios de disco, con «(fuera de Atmosphere)» o «(fuera de
//!   Atmosphere, sin copia)» en el registro. Si `whole\` ya tiene el contenido de un archivo
//!   sin copia (la app lo enlazó y se cerró antes de anotarlo), se aprovecha.
//! - **Restaurar**: una revisión; las carpetas que haya que recrear entran nuevas («crear»),
//!   el elemento vuelve (`deleted = 0`, en su carpeta y con su nombre final; `entry_revs`
//!   cierra y abre), lo de dentro que no se puede recuperar queda en la papelera (sus propias
//!   lápidas, sin entrada aparte) y el registro lleva `restaurar` «ruta (de la papelera)».

use std::path::{Path, PathBuf};

use rusqlite::{params, Connection, OptionalExtension, Transaction};

use super::{id16, revisar_choques, Autor, Escritor};
use crate::actividad::{DESHECHA, DE_LA_PAPELERA, FUERA, FUERA_SIN_COPIA};
use crate::almacen::{self, ErrorAlmacen};
use crate::cbor::{Mapa, Valor};
use crate::espacio::{ahora_ms, uuid7};
use crate::identidad::sha256;
use crate::nombres;
use crate::papelera::{self, Anotar, Pendiente, SinCopia, INTENCION_PAPELERA};
use crate::registro;
use crate::reglas::{self, Politica};

/// Un elemento borrado fuera de Atmosphere cuyo contenido (o parte) no se conservó (A-15).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SinRecuperar {
    /// Ruta relativa.
    pub ruta: String,
    /// Si es una carpeta.
    pub carpeta: bool,
    /// Archivos que no se pueden recuperar (1 si es un archivo).
    pub archivos: u64,
}

/// Marca la entrada `file_id` como borrada en la revisión `seq` y anota `borrar` con
/// `texto` (la ruta, con su marca). Ver el módulo.
pub(super) fn borrar_en(
    t: &Connection,
    autor: &Autor<'_>,
    file_id: &[u8; 16],
    texto: Option<&str>,
    seq: i64,
    ahora: i64,
) -> rusqlite::Result<()> {
    let (padre, nombre, clave, version): (Option<Vec<u8>>, String, String, Option<i64>) = t
        .query_row(
            "SELECT parent_id, name, name_key, current_version_id FROM entries WHERE file_id = ?1",
            params![&file_id[..]],
            |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?)),
        )?;
    t.execute(
        "UPDATE entries SET deleted = 1, changed_seq = ?2 WHERE file_id = ?1",
        params![&file_id[..], seq],
    )?;
    if let Some(p) = &padre {
        t.execute(
            "UPDATE entries SET children_seq = ?2 WHERE file_id = ?1",
            params![p, seq],
        )?;
    }
    t.execute(
        "UPDATE entry_revs SET seq_to = ?2 WHERE file_id = ?1 AND seq_to IS NULL",
        params![&file_id[..], seq],
    )?;
    t.execute(
        "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, version_id, deleted)
         VALUES (?1, ?2, ?3, ?4, ?5, 1)",
        params![&file_id[..], seq, padre, nombre, version],
    )?;
    t.execute(
        "UPDATE disk_state SET status = 'ausente', checked_at = ?2 WHERE file_id = ?1",
        params![&file_id[..], ahora],
    )?;
    if let Some(p) = padre {
        // Lo que chocaba con su nombre puede dejar de chocar.
        revisar_choques(t, &id16(p)?, &clave)?;
    }
    if let Some(texto) = texto {
        registro::anotar(
            t,
            autor.space_id,
            &registro::Nueva {
                fecha: ahora,
                device_no: autor.device_no,
                equipo: autor.equipo,
                accion: "borrar",
                file_id: Some(file_id),
                ruta: Some(texto),
                resultado: "aplicada",
                seq: Some(seq),
            },
        )?;
    }
    Ok(())
}

/// Los archivos de `id` (él o lo de dentro) con su ruta: `(file_id, ruta, version_id,
/// huella, tamaño, storage)`.
type ArchivoDe = ([u8; 16], String, i64, Option<Vec<u8>>, i64, String);

fn archivos_de(t: &Connection, id: &[u8; 16], ruta: &str) -> rusqlite::Result<Vec<ArchivoDe>> {
    let mut v = Vec::new();
    let mut st = t.prepare_cached(
        "SELECT e.file_id, e.name, e.kind = 'carpeta', v.version_id, v.content_hash, v.size,
                v.storage
           FROM entries e LEFT JOIN versions v ON v.version_id = e.current_version_id
          WHERE e.parent_id = ?1 AND e.deleted = 0 AND e.excluded = 0",
    )?;
    type Propio = (
        bool,
        Option<i64>,
        Option<Vec<u8>>,
        Option<i64>,
        Option<String>,
    );
    let propio: Option<Propio> = t
        .query_row(
            "SELECT e.kind = 'carpeta', v.version_id, v.content_hash, v.size, v.storage
               FROM entries e LEFT JOIN versions v ON v.version_id = e.current_version_id
              WHERE e.file_id = ?1",
            params![&id[..]],
            |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?, f.get(4)?)),
        )
        .optional()?;
    let Some((carpeta, version, huella, tam, storage)) = propio else {
        return Ok(v);
    };
    if !carpeta {
        if let (Some(version), Some(storage)) = (version, storage) {
            v.push((
                *id,
                ruta.to_string(),
                version,
                huella,
                tam.unwrap_or(0),
                storage,
            ));
        }
        return Ok(v);
    }
    let mut pendientes = vec![(*id, ruta.to_string())];
    while let Some((c, base)) = pendientes.pop() {
        let hijos = st
            .query_map(params![&c[..]], |f| {
                Ok((
                    id16(f.get(0)?)?,
                    f.get::<_, String>(1)?,
                    f.get::<_, bool>(2)?,
                    f.get::<_, Option<i64>>(3)?,
                    f.get::<_, Option<Vec<u8>>>(4)?,
                    f.get::<_, Option<i64>>(5)?,
                    f.get::<_, Option<String>>(6)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for (h, nombre, es_carpeta, version, huella, tam, storage) in hijos {
            let r = if base.is_empty() {
                nombre
            } else {
                format!("{base}/{nombre}")
            };
            if es_carpeta {
                pendientes.push((h, r));
            } else if let (Some(version), Some(storage)) = (version, storage) {
                v.push((h, r, version, huella, tam.unwrap_or(0), storage));
            }
        }
    }
    Ok(v)
}

/// Pasa a `storage = 'whole'` una versión sin copia cuyo contenido ya está en `whole\`.
pub(super) fn adoptar(
    t: &Connection,
    version_id: i64,
    huella: &[u8],
    tamano: i64,
    ahora: i64,
) -> rusqlite::Result<()> {
    let n = t.execute(
        "UPDATE versions SET storage = 'whole'
          WHERE version_id = ?1 AND storage = 'none' AND content_hash = ?2",
        params![version_id, huella],
    )?;
    if n > 0 {
        t.execute(
            "INSERT OR IGNORE INTO contents
                 (content_hash, size, storage, chunk_count, manifest, stored_at)
             VALUES (?1, ?2, 'whole', 0, NULL, ?3)",
            params![huella, tamano, ahora],
        )?;
    }
    Ok(())
}

/// Lo borrado fuera de Atmosphere (`file_id`, en `ruta`), dentro de la transacción de un grupo
/// de cambios de disco: aprovecha lo que ya esté en `whole\`, cuenta lo que no se puede
/// recuperar y lo marca como borrado. Devuelve si lo borró (no, si ya no estaba viva) y lo
/// que no se puede recuperar.
#[allow(clippy::too_many_arguments)]
pub(super) fn borrado_fuera(
    t: &Transaction<'_>,
    autor: &Autor<'_>,
    whole: &Path,
    reglas: &[reglas::Regla],
    file_id: &[u8; 16],
    ruta: &str,
    seq: i64,
    ahora: i64,
) -> rusqlite::Result<(bool, Option<SinRecuperar>)> {
    if !papelera::viva(t, file_id)? {
        return Ok((false, None));
    }
    // Entre que se vio que faltaba y ahora, la app la ha renombrado o movido: no falta.
    if papelera::ruta_completa(t, file_id)?.as_deref() != Some(ruta) {
        return Ok((false, None));
    }
    let carpeta: bool = t.query_row(
        "SELECT kind = 'carpeta' FROM entries WHERE file_id = ?1",
        params![&file_id[..]],
        |f| f.get(0),
    )?;
    // Una entrada de más para el mismo archivo, que sigue en el disco con otras mayúsculas: no
    // se pierde nada.
    let repetida: bool = t.query_row(
        "SELECT EXISTS (
             SELECT 1 FROM entries yo JOIN disk_state dy ON dy.file_id = yo.file_id
               JOIN entries o ON o.parent_id = yo.parent_id AND o.name_key = yo.name_key
                             AND o.file_id <> yo.file_id AND o.deleted = 0
               JOIN disk_state d ON d.file_id = o.file_id AND d.fs_id = dy.fs_id
              WHERE yo.file_id = ?1 AND yo.name_problem = ?2)",
        params![&file_id[..], crate::nombres::CHOQUE],
        |f| f.get(0),
    )?;
    let mut sin = 0u64;
    for (_, r, version, huella, tam, storage) in archivos_de(t, file_id, ruta)? {
        if storage != "none" {
            continue;
        }
        if let Some(h) = huella.as_deref() {
            if let Ok(h32) = <[u8; 32]>::try_from(h) {
                if whole.join(almacen::hex(&h32)).is_file() {
                    adoptar(t, version, h, tam, ahora)?;
                    continue;
                }
            }
        }
        if !repetida && reglas::politica(reglas, &r, false).0 != Politica::SinHistorial {
            sin += 1;
        }
    }
    let marca = if sin > 0 { FUERA_SIN_COPIA } else { FUERA };
    borrar_en(
        t,
        autor,
        file_id,
        Some(&format!("{ruta} ({marca})")),
        seq,
        ahora,
    )?;
    Ok((
        true,
        (sin > 0).then(|| SinRecuperar {
            ruta: ruta.to_string(),
            carpeta,
            archivos: sin,
        }),
    ))
}

pub(super) fn op_local(
    t: &Connection,
    autor: &Autor<'_>,
    que: &str,
    seq: i64,
    ahora: i64,
) -> rusqlite::Result<()> {
    let op_id = uuid7();
    let hash = sha256(
        &Mapa::nuevo()
            .con(0, Valor::Texto("atmosphere-op-local-v1".into()))
            .con(1, Valor::Texto(que.into()))
            .con(2, Valor::Bytes(autor.space_id.to_vec()))
            .con(3, Valor::Bytes(op_id.to_vec()))
            .codificar(),
    );
    t.execute(
        "INSERT INTO applied_ops (device_no, op_id, author_counter, proposal_hash,
                                  result, seq, applied_at)
         VALUES (?1, ?2, 0, ?3, 'aplicada', ?4, ?5)",
        params![autor.device_no, &op_id[..], &hash[..], seq, ahora],
    )?;
    t.execute("UPDATE space SET seq = ?1", params![seq])?;
    Ok(())
}

/// Crea la versión siguiente de un archivo con el contenido de su versión `de`. Devuelve su
/// identificador, «vN → vM» y su categoría.
fn version_desde(
    t: &Connection,
    file_id: &[u8; 16],
    de: i64,
    seq: i64,
    device_no: i64,
    ahora: i64,
) -> rusqlite::Result<(i64, (String, String))> {
    let (numero, ultima, categoria): (i64, i64, String) = t.query_row(
        "SELECT v.version_no, (SELECT max(version_no) FROM versions WHERE file_id = ?1),
                v.category
           FROM versions v WHERE v.version_id = ?2 AND v.file_id = ?1 AND v.storage <> 'none'",
        params![&file_id[..], de],
        |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)),
    )?;
    let nueva = ultima + 1;
    t.execute(
        "INSERT INTO versions (file_id, version_no, content_hash, size, mime, category, storage,
                               seq, author_device_no, origin, restored_from_version_id, created_at)
         SELECT file_id, ?2, content_hash, size, mime, category, storage, ?3, ?4,
                'restauracion', version_id, ?5
           FROM versions WHERE version_id = ?1",
        params![de, nueva, seq, device_no, ahora],
    )?;
    Ok((
        t.last_insert_rowid(),
        (format!("v{numero} → v{nueva}"), categoria),
    ))
}

fn fallo(m: &str) -> rusqlite::Error {
    super::fallo(m)
}

impl Escritor {
    /// Apunta una intención; devuelve su número.
    pub(super) fn apuntar_intencion(
        &mut self,
        kind: &str,
        file_id: Option<[u8; 16]>,
        payload: &[u8],
    ) -> rusqlite::Result<i64> {
        let c = self.alm.conexion();
        c.execute(
            "INSERT INTO intents (kind, file_id, step, payload, created_at)
             VALUES (?1, ?2, 0, ?3, ?4)",
            params![kind, file_id.map(|f| f.to_vec()), payload, ahora_ms()],
        )?;
        Ok(c.last_insert_rowid())
    }

    /// Envía a la papelera desde la app (ya están en la papelera del sistema). Devuelve la
    /// revisión.
    pub(super) fn enviar_a_papelera(
        &mut self,
        cuales: &[([u8; 16], String)],
        enlazados: &[SinCopia],
    ) -> rusqlite::Result<i64> {
        let (space_id, equipo, device_no) = (self.space_id, self.equipo, self.device_no);
        let autor = Autor {
            space_id: &space_id,
            equipo: &equipo,
            device_no,
        };
        let t = self.alm.conexion().transaction()?;
        let seq: i64 = t.query_row("SELECT seq + 1 FROM space", [], |f| f.get(0))?;
        let ahora = ahora_ms();
        for s in enlazados {
            adoptar(&t, s.version_id, &s.huella, s.tamano, ahora)?;
        }
        let mut alguno = false;
        for (id, ruta) in cuales {
            if !papelera::viva(&t, id)? {
                continue;
            }
            borrar_en(&t, &autor, id, Some(ruta), seq, ahora)?;
            alguno = true;
        }
        if !alguno {
            return Err(fallo("ya no está en la carpeta"));
        }
        op_local(&t, &autor, "papelera", seq, ahora)?;
        t.commit()?;
        Ok(seq)
    }

    /// Anota una restauración (antes de colocarla en el disco). Devuelve la revisión.
    #[allow(clippy::too_many_lines)]
    pub(super) fn restaurar_de_papelera(&mut self, a: &Anotar) -> rusqlite::Result<i64> {
        let (space_id, equipo, device_no) = (self.space_id, self.equipo, self.device_no);
        let autor = Autor {
            space_id: &space_id,
            equipo: &equipo,
            device_no,
        };
        let t = self.alm.conexion().transaction()?;
        if papelera::viva(&t, &a.file_id)? {
            return Err(fallo("ya no está en la papelera"));
        }
        if !papelera::viva(&t, &a.base)? {
            return Err(fallo("la carpeta donde iba ya no está"));
        }
        let seq: i64 = t.query_row("SELECT seq + 1 FROM space", [], |f| f.get(0))?;
        let ahora = ahora_ms();
        let fs = |x: Option<u64>| x.map(|f| f.to_be_bytes().to_vec());
        // Las carpetas recreadas.
        let mut padre = a.base;
        let mut ruta: String = papelera::ruta_completa(&t, &a.base)?.unwrap_or_default();
        for (id, nombre, d) in &a.carpetas {
            ruta = if ruta.is_empty() {
                nombre.clone()
            } else {
                format!("{ruta}/{nombre}")
            };
            let problema = super::problema_en(&t, &padre, nombre, id)?;
            t.execute(
                "INSERT INTO entries (file_id, parent_id, name, name_key, kind, shareable,
                                      created_seq, changed_seq, name_problem)
                 VALUES (?1, ?2, ?3, ?4, 'carpeta', ?5 IS NULL, ?6, ?6, ?5)",
                params![
                    &id[..],
                    &padre[..],
                    nombre,
                    nombres::clave(nombre),
                    problema,
                    seq
                ],
            )?;
            t.execute(
                "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, version_id, deleted)
                 VALUES (?1, ?2, ?3, ?4, NULL, 0)",
                params![&id[..], seq, &padre[..], nombre],
            )?;
            t.execute(
                "INSERT INTO disk_state (file_id, fs_id, size, mtime_ns, checked_at, status)
                 VALUES (?1, ?2, 0, ?3, ?4, 'ok')",
                params![&id[..], fs(d.fs_id), d.mtime_ns, ahora],
            )?;
            t.execute(
                "UPDATE entries SET children_seq = ?2 WHERE file_id = ?1",
                params![&padre[..], seq],
            )?;
            registro::anotar(
                &t,
                &space_id,
                &registro::Nueva {
                    fecha: ahora,
                    device_no,
                    equipo: &equipo,
                    accion: "crear",
                    file_id: Some(id),
                    ruta: Some(&ruta),
                    resultado: "aplicada",
                    seq: Some(seq),
                },
            )?;
            padre = *id;
        }
        if padre != a.padre {
            return Err(fallo("la carpeta de destino no cuadra"));
        }
        // El elemento.
        let (padre_antes, clave_antes, version): (Option<Vec<u8>>, String, Option<i64>) = t
            .query_row(
                "SELECT parent_id, name_key, current_version_id FROM entries WHERE file_id = ?1",
                params![&a.file_id[..]],
                |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)),
            )?;
        // «Restaurar como estaba»: una versión nueva con el contenido de otra.
        let (version, marca_version) = match a.version {
            Some(de) => {
                let (nueva, marca) = version_desde(&t, &a.file_id, de, seq, device_no, ahora)?;
                (Some(nueva), Some(marca))
            }
            None => (version, None),
        };
        let problema = super::problema_en(&t, &a.padre, &a.nombre, &a.file_id)?;
        t.execute(
            "UPDATE entries SET deleted = 0, current_version_id = ?7, parent_id = ?2, name = ?3, name_key = ?4,
                                name_problem = ?5, shareable = ?5 IS NULL, changed_seq = ?6
              WHERE file_id = ?1",
            params![
                &a.file_id[..],
                &a.padre[..],
                a.nombre,
                nombres::clave(&a.nombre),
                problema,
                seq,
                version
            ],
        )?;
        t.execute(
            "UPDATE entries SET children_seq = ?2 WHERE file_id = ?1",
            params![&a.padre[..], seq],
        )?;
        if let Some(p) = &padre_antes {
            t.execute(
                "UPDATE entries SET children_seq = ?2 WHERE file_id = ?1",
                params![p, seq],
            )?;
        }
        t.execute(
            "UPDATE entry_revs SET seq_to = ?2 WHERE file_id = ?1 AND seq_to IS NULL",
            params![&a.file_id[..], seq],
        )?;
        t.execute(
            "INSERT INTO entry_revs (file_id, seq_from, parent_id, name, version_id, deleted)
             VALUES (?1, ?2, ?3, ?4, ?5, 0)",
            params![&a.file_id[..], seq, &a.padre[..], a.nombre, version],
        )?;
        if let Some(p) = padre_antes {
            let p = id16(p)?;
            if p != a.padre {
                revisar_choques(&t, &p, &clave_antes)?;
            }
        }
        // Lo de dentro que no se puede recuperar se queda en la papelera.
        for id in &a.no_recuperables {
            borrar_en(&t, &autor, id, None, seq, ahora)?;
        }
        // Cómo queda en el disco.
        {
            let mut est = t.prepare_cached(
                "UPDATE disk_state SET status = 'ok', size = ?2, mtime_ns = ?3,
                        fs_id = coalesce(?4, fs_id), checked_at = ?5
                  WHERE file_id = ?1",
            )?;
            for (id, d) in &a.disco {
                est.execute(params![
                    &id[..],
                    i64::try_from(d.tamano).unwrap_or(i64::MAX),
                    d.mtime_ns,
                    fs(d.fs_id),
                    ahora
                ])?;
            }
        }
        let texto = if a.no_recuperables.is_empty() {
            format!("{} ({DE_LA_PAPELERA})", a.ruta)
        } else {
            format!(
                "{} ({DE_LA_PAPELERA}, {} sin copia)",
                a.ruta,
                a.no_recuperables.len()
            )
        };
        registro::anotar(
            &t,
            &space_id,
            &registro::Nueva {
                fecha: ahora,
                device_no,
                equipo: &equipo,
                accion: "restaurar",
                file_id: Some(&a.file_id),
                ruta: Some(&texto),
                resultado: "aplicada",
                seq: Some(seq),
            },
        )?;
        let mut borrar_whole = Vec::new();
        if let Some((marca, categoria)) = marca_version {
            registro::anotar(
                &t,
                &space_id,
                &registro::Nueva {
                    fecha: ahora,
                    device_no,
                    equipo: &equipo,
                    accion: "restaurar",
                    file_id: Some(&a.file_id),
                    ruta: Some(&format!("{} ({marca})", a.ruta)),
                    resultado: "aplicada",
                    seq: Some(seq),
                },
            )?;
            if categoria == "binario" {
                borrar_whole =
                    super::purgar_d59(&t, &autor, &a.file_id, &a.ruta, ahora, Some(seq))?.1;
            }
        }
        op_local(&t, &autor, "restaurar_papelera", seq, ahora)?;
        t.commit()?;
        let whole = self.alm.dir().join("whole");
        for h in borrar_whole {
            let _ = std::fs::remove_file(whole.join(almacen::hex(&h)));
        }
        Ok(seq)
    }

    /// Lo restaurado no se pudo colocar: vuelve a la papelera y las carpetas recreadas se
    /// quitan («(deshecha)»).
    pub(super) fn deshacer_restauracion(
        &mut self,
        file_id: &[u8; 16],
        ruta: &str,
        nuevas: &[([u8; 16], String)],
    ) -> rusqlite::Result<i64> {
        let (space_id, equipo, device_no) = (self.space_id, self.equipo, self.device_no);
        let autor = Autor {
            space_id: &space_id,
            equipo: &equipo,
            device_no,
        };
        let t = self.alm.conexion().transaction()?;
        let seq: i64 = t.query_row("SELECT seq + 1 FROM space", [], |f| f.get(0))?;
        let ahora = ahora_ms();
        if papelera::viva(&t, file_id)? {
            borrar_en(&t, &autor, file_id, Some(ruta), seq, ahora)?;
        }
        for (id, r) in nuevas.iter().rev() {
            if papelera::viva(&t, id)? {
                borrar_en(
                    &t,
                    &autor,
                    id,
                    Some(&format!("{r} ({DESHECHA})")),
                    seq,
                    ahora,
                )?;
            }
        }
        op_local(&t, &autor, "deshacer", seq, ahora)?;
        t.commit()?;
        Ok(seq)
    }

    /// Lo restaurado ya está en su sitio: se quita la intención y lo que solo tenía copia por
    /// haber ido a la papelera (multimedia, texto grande; no los documentos, que siempre la
    /// tienen) vuelve a `storage = 'none'`, como antes de borrarlo. Su archivo de `whole\`
    /// sobra: el restaurado es ese mismo archivo (un enlace) o una copia.
    pub(super) fn terminar_restauracion(
        &mut self,
        intento: i64,
        file_id: &[u8; 16],
    ) -> Result<(), ErrorAlmacen> {
        let whole = self.alm.dir().join("whole");
        let t = self.alm.conexion().transaction()?;
        let mut quitar: Vec<[u8; 32]> = Vec::new();
        if papelera::viva(&t, file_id)? {
            for (_, _, version, huella, _, storage) in archivos_de(&t, file_id, "")? {
                if storage != "whole" {
                    continue;
                }
                let categoria: String = t.query_row(
                    "SELECT category FROM versions WHERE version_id = ?1",
                    params![version],
                    |f| f.get(0),
                )?;
                if categoria == "binario" {
                    continue;
                }
                let Some(h) = huella else { continue };
                t.execute(
                    "UPDATE versions SET storage = 'none' WHERE version_id = ?1",
                    params![version],
                )?;
                let otras: i64 = t.query_row(
                    "SELECT count(*) FROM versions WHERE content_hash = ?1 AND storage = 'whole'",
                    params![&h],
                    |f| f.get(0),
                )?;
                if otras == 0 {
                    t.execute(
                        "DELETE FROM contents WHERE content_hash = ?1 AND storage = 'whole'",
                        params![&h],
                    )?;
                    if let Ok(h) = <[u8; 32]>::try_from(h.as_slice()) {
                        quitar.push(h);
                    }
                }
            }
        }
        t.execute("DELETE FROM intents WHERE intent_id = ?1", params![intento])?;
        t.commit()?;
        for h in quitar {
            let _ = std::fs::remove_file(whole.join(almacen::hex(&h)));
        }
        Ok(())
    }

    /// Al abrir: las restauraciones de la papelera que se cortaron. Si lo restaurado se
    /// anotó y el temporal sigue ahí sin colocar (y su sitio está libre), se coloca; si no,
    /// el temporal se quita. Devuelve cuántas había.
    pub(super) fn recuperar_papelera(&mut self) -> Result<u64, ErrorAlmacen> {
        let abiertas: Vec<(i64, Option<Vec<u8>>, Vec<u8>)> = {
            let conn = self.alm.conexion();
            let mut st =
                conn.prepare("SELECT intent_id, file_id, payload FROM intents WHERE kind = ?1")?;
            let v = st
                .query_map(params![INTENCION_PAPELERA], |f| {
                    Ok((f.get(0)?, f.get(1)?, f.get(2)?))
                })?
                .collect::<rusqlite::Result<_>>()?;
            v
        };
        let n = abiertas.len() as u64;
        for (id, file_id, payload) in abiertas {
            let file_id = file_id.and_then(|f| <[u8; 16]>::try_from(f.as_slice()).ok());
            let datos = Pendiente::leer(&payload);
            let anotada = match file_id {
                Some(f) => papelera::viva(self.alm.conexion(), &f)?,
                None => false,
            };
            if let Some(d) = &datos {
                let temporal = PathBuf::from(&d.temporal);
                if temporal.exists() {
                    if anotada && !d.hacia.exists() {
                        let _ = std::fs::rename(&temporal, &d.hacia);
                    }
                    if temporal.exists() {
                        let _ = std::fs::remove_dir_all(&temporal);
                        let _ = std::fs::remove_file(&temporal);
                    }
                }
            }
            match (anotada, file_id) {
                (true, Some(f)) => self.terminar_restauracion(id, &f)?,
                _ => {
                    self.alm
                        .conexion()
                        .execute("DELETE FROM intents WHERE intent_id = ?1", params![id])?;
                }
            }
        }
        Ok(n)
    }
}
