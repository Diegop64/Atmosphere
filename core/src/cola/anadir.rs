//! Lo que el escritor hace al añadir desde la app (set M de la fase 1: HU-1.29, HU-1.30;
//! `D-87`). Ver [`crate::anadir`].
//!
//! - Lo nuevo entra como un cambio de disco ya conocido, pero de origen `interfaz`
//!   ([`super::Cola::aplicar_local`]).
//! - **Sustituir un texto o un documento**: se aparta el que había (comprobando que es el que
//!   la app conoce), se coloca el nuevo y se anota como su versión siguiente. Si lo que había
//!   no tenía copia (un texto por encima del umbral), se guarda entero en `whole\` antes.
//! - **Sustituir un multimedia**: lo hace la app (papelera del sistema y la de Atmosphere);
//!   aquí solo está lo que lo cierra si la app muere a medias.
//!
//! Las dos sustituciones llevan la intención [`INTENCION_ANADIR`]. Al abrir la cola
//! ([`super::Escritor::recuperar_anadir`]), antes de leer la carpeta, cada una se termina o se
//! deshace: nunca falta lo que había sin que esté lo nuevo.

use std::path::{Path, PathBuf};

use rusqlite::{params, OptionalExtension};

use super::papelera::adoptar;
use super::restaurar::{en_uso, huella_de, junto_a, mtime_ns, HUELLA_HASTA};
use super::{fallo, Escritor};
use crate::almacen::{self, ErrorAlmacen};
use crate::espacio::ahora_ms;
use crate::indexar::{Guardar, Indexado};
use crate::papelera;
use crate::reconciliar::CambioDisco;

/// `intents.kind` de una sustitución al añadir.
pub const INTENCION_ANADIR: &str = "anadir";

/// Lo que pasó al sustituir un texto o documento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sustituido {
    /// Hecho: es la versión siguiente.
    Hecho,
    /// Otro programa tiene abierto el que hay.
    EnUso,
    /// El que hay cambió en el disco y la app aún no lo ha guardado: hay que guardarlo antes.
    CambioEnDisco,
}

/// Lo que guarda la intención.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Datos {
    /// `true`: lo que había se aparta y lo nuevo es su versión siguiente. `false`: lo que
    /// había va a la papelera.
    pub version: bool,
    /// Ruta relativa.
    pub rel: String,
    /// Ruta en el disco.
    pub ruta: PathBuf,
    /// Lo nuevo, en su temporal.
    pub temporal: PathBuf,
    /// Lo que había, apartado (solo con `version`).
    pub apartado: PathBuf,
    /// Huella de lo nuevo.
    pub huella: [u8; 32],
}

impl Datos {
    /// `clave=valor` por línea, con el valor en hexadecimal.
    pub fn codificar(&self) -> Vec<u8> {
        let h = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
        let p = |r: &Path| h(r.to_string_lossy().as_bytes());
        format!(
            "version={}\nrel={}\nruta={}\ntemporal={}\napartado={}\nhuella={}\n",
            u8::from(self.version),
            h(self.rel.as_bytes()),
            p(&self.ruta),
            p(&self.temporal),
            p(&self.apartado),
            h(&self.huella)
        )
        .into_bytes()
    }

    /// Lo contrario de [`Datos::codificar`].
    pub fn leer(b: &[u8]) -> Option<Self> {
        let de_hex = |s: &str| -> Option<Vec<u8>> {
            (0..s.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
                .collect()
        };
        let texto = |s: &str| String::from_utf8(de_hex(s)?).ok();
        let mut v = std::collections::HashMap::new();
        for l in std::str::from_utf8(b).ok()?.lines() {
            let (k, x) = l.split_once('=')?;
            v.insert(k, x);
        }
        Some(Datos {
            version: *v.get("version")? == "1",
            rel: texto(v.get("rel")?)?,
            ruta: PathBuf::from(texto(v.get("ruta")?)?),
            temporal: PathBuf::from(texto(v.get("temporal")?)?),
            apartado: PathBuf::from(texto(v.get("apartado")?)?),
            huella: de_hex(v.get("huella")?)?.try_into().ok()?,
        })
    }
}

/// La versión actual de un archivo y lo que se sabe de él en el disco.
struct Actual {
    version_id: i64,
    huella: Option<[u8; 32]>,
    tamano: i64,
    storage: String,
    disco: Option<(i64, i64, String)>,
}

impl Escritor {
    fn actual_de(&mut self, file_id: &[u8; 16]) -> rusqlite::Result<Option<Actual>> {
        self.alm
            .conexion()
            .query_row(
                "SELECT v.version_id, v.content_hash, v.size, v.storage, d.size, d.mtime_ns,
                        d.status
                   FROM entries e JOIN versions v ON v.version_id = e.current_version_id
                   LEFT JOIN disk_state d ON d.file_id = e.file_id
                  WHERE e.file_id = ?1 AND e.deleted = 0",
                params![&file_id[..]],
                |f| {
                    let disco = match (f.get(4)?, f.get(5)?, f.get(6)?) {
                        (Some(a), Some(b), Some(c)) => Some((a, b, c)),
                        _ => None,
                    };
                    Ok(Actual {
                        version_id: f.get(0)?,
                        huella: f
                            .get::<_, Option<Vec<u8>>>(1)?
                            .and_then(|h| h.try_into().ok()),
                        tamano: f.get(2)?,
                        storage: f.get(3)?,
                        disco,
                    })
                },
            )
            .optional()
    }

    fn quitar_intencion(&mut self, id: i64) -> rusqlite::Result<()> {
        self.alm
            .conexion()
            .execute("DELETE FROM intents WHERE intent_id = ?1", params![id])
            .map(|_| ())
    }

    /// Sustituye `file_id` por lo que hay en `temporal` (en su misma carpeta, ya leído:
    /// `hecho`) como su versión siguiente, de origen `interfaz`. El temporal se usa o se borra.
    pub(super) fn sustituir_version(
        &mut self,
        file_id: &[u8; 16],
        raiz: &Path,
        temporal: &Path,
        hecho: Indexado,
        fs_id: Option<u64>,
    ) -> Result<Sustituido, ErrorAlmacen> {
        let r = self.sustituir_version_con(file_id, raiz, temporal, hecho, fs_id);
        if !matches!(r, Ok(Sustituido::Hecho)) {
            let _ = std::fs::remove_file(temporal);
        }
        r
    }

    fn sustituir_version_con(
        &mut self,
        file_id: &[u8; 16],
        raiz: &Path,
        temporal: &Path,
        mut hecho: Indexado,
        fs_id: Option<u64>,
    ) -> Result<Sustituido, ErrorAlmacen> {
        let Indexado::Hecho {
            huella, guardar, ..
        } = &mut hecho
        else {
            return Err(fallo("lo que se añade no se ha podido leer").into());
        };
        let rel = self
            .ruta_de(file_id)?
            .ok_or_else(|| fallo("el archivo que había ya no está en la lista"))?;
        let ruta = super::ruta_en(raiz, &rel);
        if matches!(guardar, Guardar::Enlace(_)) {
            // El enlace de `whole\` se hace al archivo ya colocado.
            *guardar = Guardar::Enlace(ruta.clone());
        }
        let huella = *huella;
        let actual = self
            .actual_de(file_id)?
            .ok_or_else(|| fallo("el archivo que había ya no está en la lista"))?;
        let Some(antes) = actual.huella else {
            return Ok(Sustituido::CambioEnDisco);
        };
        let Ok(m) = std::fs::symlink_metadata(&ruta) else {
            return Ok(Sustituido::CambioEnDisco);
        };
        if let Some((tam, mt, status)) = &actual.disco {
            if status != "en_uso"
                && (i64::try_from(m.len()).ok() != Some(*tam) || mtime_ns(&m) != *mt)
            {
                return Ok(Sustituido::CambioEnDisco);
            }
        }
        let mut datos = Datos {
            version: true,
            rel: rel.clone(),
            ruta: ruta.clone(),
            temporal: temporal.to_path_buf(),
            apartado: PathBuf::new(),
            huella,
        };
        let id = self.apuntar_intencion(INTENCION_ANADIR, Some(*file_id), &datos.codificar())?;
        datos.apartado = junto_a(&ruta, "apartado", u64::try_from(id).unwrap_or(0))?;
        self.alm.conexion().execute(
            "UPDATE intents SET payload = ?2 WHERE intent_id = ?1",
            params![id, datos.codificar()],
        )?;
        if let Err(e) = std::fs::rename(&ruta, &datos.apartado) {
            self.quitar_intencion(id)?;
            if en_uso(&e) {
                return Ok(Sustituido::EnUso);
            }
            return Err(e.into());
        }
        crate::fallos::punto("anadir-apartado");
        match self.colocar_version(file_id, &rel, &datos, &actual, antes, hecho, fs_id) {
            Ok(Sustituido::Hecho) => {
                // Anotado, con el apartado todavía en el disco.
                crate::fallos::punto("anadir-version");
                self.quitar_intencion(id)?;
                let _ = std::fs::remove_file(&datos.apartado);
                Ok(Sustituido::Hecho)
            }
            otro => {
                // Lo que había vuelve a su sitio.
                if ruta.exists() {
                    let _ = std::fs::remove_file(&ruta);
                }
                std::fs::rename(&datos.apartado, &ruta)?;
                self.quitar_intencion(id)?;
                otro
            }
        }
    }

    /// Con lo que había ya apartado: comprueba que es el que se conocía, lo guarda si no tenía
    /// copia, coloca lo nuevo y lo anota.
    #[allow(clippy::too_many_arguments)]
    fn colocar_version(
        &mut self,
        file_id: &[u8; 16],
        rel: &str,
        datos: &Datos,
        actual: &Actual,
        antes: [u8; 32],
        hecho: Indexado,
        fs_id: Option<u64>,
    ) -> Result<Sustituido, ErrorAlmacen> {
        let m = std::fs::metadata(&datos.apartado)?;
        if i64::try_from(m.len()).ok() != Some(actual.tamano)
            || (m.len() <= HUELLA_HASTA && huella_de(&datos.apartado)? != antes)
        {
            // Cambió sin que cambiaran tamaño ni fecha: que el reconciliador lo lea.
            self.alm.conexion().execute(
                "UPDATE disk_state SET mtime_ns = -1 WHERE file_id = ?1",
                params![&file_id[..]],
            )?;
            return Ok(Sustituido::CambioEnDisco);
        }
        if actual.storage == "none" {
            // ARQ 6.12: al cambiarlo desde la app, la versión anterior sí se conserva.
            let whole = self.alm.dir().join("whole");
            std::fs::create_dir_all(&whole)?;
            let destino = whole.join(almacen::hex(&antes));
            if !destino.exists() {
                std::fs::hard_link(&datos.apartado, &destino).map_err(|e| {
                    fallo(&format!(
                        "no se ha podido guardar la versión que había ({e}), así que no se \
                         sustituye"
                    ))
                })?;
            }
            let t = self.alm.conexion().transaction()?;
            adoptar(&t, actual.version_id, &antes, actual.tamano, ahora_ms())?;
            t.commit()?;
        }
        std::fs::rename(&datos.temporal, &datos.ruta)?;
        crate::fallos::punto("anadir-colocado");
        self.aplicar_local(vec![CambioDisco::Version {
            file_id: *file_id,
            ruta: rel.to_string(),
            hecho,
            fs_id,
            perdida: None,
            sin_copia: false,
            sin_espacio: false,
        }])?;
        Ok(Sustituido::Hecho)
    }

    /// Como [`Escritor::aplicar_disco`], pero lo que entra es de origen `interfaz`: lo ha
    /// hecho el usuario desde la app.
    pub(super) fn aplicar_local(
        &mut self,
        cambios: Vec<CambioDisco>,
    ) -> Result<super::ResumenDisco, ErrorAlmacen> {
        self.origen_nuevo = "interfaz";
        let r = self.aplicar_disco(cambios);
        self.origen_nuevo = "disco";
        r
    }

    /// Al abrir: las sustituciones que se cortaron. Devuelve cuántas había.
    pub(super) fn recuperar_anadir(&mut self) -> Result<u64, ErrorAlmacen> {
        let abiertas: Vec<(i64, Option<Vec<u8>>, Vec<u8>)> = {
            let mut st = self
                .alm
                .conexion()
                .prepare("SELECT intent_id, file_id, payload FROM intents WHERE kind = ?1")?;
            let v = st
                .query_map(params![INTENCION_ANADIR], |f| {
                    Ok((f.get(0)?, f.get(1)?, f.get(2)?))
                })?
                .collect::<rusqlite::Result<_>>()?;
            v
        };
        let n = abiertas.len() as u64;
        for (id, file_id, payload) in abiertas {
            let file_id = file_id.and_then(|f| <[u8; 16]>::try_from(f).ok());
            if let (Some(file_id), Some(d)) = (file_id, Datos::leer(&payload)) {
                if d.version {
                    self.cerrar_version(&file_id, &d)?;
                } else {
                    self.cerrar_papelera(&file_id, &d)?;
                }
            }
            self.quitar_intencion(id)?;
        }
        Ok(n)
    }

    /// Si la versión nueva llegó a anotarse, sobra lo apartado; si no, vuelve a su sitio.
    fn cerrar_version(&mut self, file_id: &[u8; 16], d: &Datos) -> Result<(), ErrorAlmacen> {
        if !d.apartado.as_os_str().is_empty() && d.apartado.exists() {
            let anotada = self
                .actual_de(file_id)?
                .is_some_and(|a| a.huella == Some(d.huella));
            if anotada && d.ruta.exists() {
                let _ = std::fs::remove_file(&d.apartado);
            } else {
                if d.ruta.exists() {
                    if huella_de(&d.ruta).ok() == Some(d.huella) {
                        // La copia colocada y sin anotar: el original sigue donde estaba.
                        std::fs::remove_file(&d.ruta)?;
                    } else {
                        // Otro programa puso algo ahí entre medias: no se pisa.
                        std::fs::rename(&d.ruta, super::restaurar::visible_junto_a(&d.ruta))?;
                    }
                }
                std::fs::rename(&d.apartado, &d.ruta)?;
            }
        }
        let _ = std::fs::remove_file(&d.temporal);
        Ok(())
    }

    /// Si lo que había ya se fue a la papelera del sistema, se anota (si faltaba) y se coloca
    /// lo nuevo; si sigue ahí, no se llegó a sustituir.
    fn cerrar_papelera(&mut self, file_id: &[u8; 16], d: &Datos) -> Result<(), ErrorAlmacen> {
        if d.temporal.exists() && !d.ruta.exists() {
            if papelera::viva(self.alm.conexion(), file_id)? {
                let whole = self.alm.dir().join("whole");
                let enlazados: Vec<_> = papelera::sin_copia(self.alm.conexion(), file_id)?
                    .into_iter()
                    .filter(|s| whole.join(almacen::hex(&s.huella)).is_file())
                    .collect();
                self.enviar_a_papelera(&[(*file_id, d.rel.clone())], &enlazados)?;
            }
            std::fs::rename(&d.temporal, &d.ruta)?;
        }
        let _ = std::fs::remove_file(&d.temporal);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_datos_de_la_intencion_van_y_vuelven() {
        let d = Datos {
            version: true,
            rel: "fotos/día 1.jpg".into(),
            ruta: PathBuf::from("/a/fotos/día 1.jpg"),
            temporal: PathBuf::from("/a/fotos/.anadir.atm-sust-1-900000001.tmp"),
            apartado: PathBuf::new(),
            huella: [9; 32],
        };
        assert_eq!(Datos::leer(&d.codificar()), Some(d));
        assert_eq!(Datos::leer(b"version=1"), None);
    }
}
