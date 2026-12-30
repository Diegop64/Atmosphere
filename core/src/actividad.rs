//! La actividad de una carpeta compartida: el registro leído para mostrarlo (V-05; set I de
//! la fase 1, HU-1.36).
//!
//! El registro guarda la acción de la lista cerrada de PROTOCOLO 5.3.1 y la ruta legible en
//! ese momento, a veces con una marca entre paréntesis al final («`ruta` (v3)», «`ruta` (v2,
//! sobrescrita)», «`ruta` (v4 → v6)», «`ruta` (sin copia: falta espacio)»). Aquí se convierte
//! en un **tipo** que la ventana pone en palabras, y se separan el elemento y la marca.
//!
//! | Tipo | Acción en el registro | Aviso |
//! |---|---|---|
//! | `compartir` | `crear` de la raíz (el alta) | |
//! | `anadir` | `crear` de otra cosa (apareció en el disco, o volvió al dejar de ignorarse) | |
//! | `version` | `nueva_version` | |
//! | `version_app` | `nueva_version` «(desde Atmosphere)»: sustituido al añadir (`D-87`) | |
//! | `version_sin_copia` | `nueva_version` «(sin copia: falta espacio)» (HU-1.40) | Sí |
//! | `sobrescrita` | `purgar` «(vN, sobrescrita)» (HU-1.20) | Sí |
//! | `purgada` | `purgar` «(vN)»: pasó del límite de versiones (`D-59`) | |
//! | `restauracion` | `restaurar` «(vN → vM)» (HU-1.17) | |
//! | `incluida` | `restaurar` sin marca: deja de ignorarse (HU-1.08) | |
//! | `ignorada` | `retirar`: pasa a ignorarse (HU-1.08) | |
//! | `renombrado` | `mover` «antes → después» en la misma carpeta (HU-1.22, HU-1.23) | |
//! | `movido` | `mover` «antes → después» a otra carpeta (HU-1.22, HU-1.23) | |
//! | `papelera` | `borrar` sin marca: enviado a la papelera desde la app (HU-1.26) | |
//! | `eliminado_fuera` | `borrar` «(fuera de Atmosphere)»: en el Explorador o el Finder (HU-1.27) | |
//! | `eliminado_sin_copia` | `borrar` «(fuera de Atmosphere, sin copia)»: no se puede recuperar (A-15) | Sí |
//! | `restaurada` | `restaurar` «(de la papelera)» (HU-1.26, HU-1.28) | |
//! | `duplicado` | `crear` de un multimedia aparecido en el disco igual que otro que ya estaba (HU-1.32, ARQ 6.9) | Sí |
//! | `protegido`, `desprotegido` | `proteger`, `desproteger` (HU-1.38) | |
//! | `dejada`, `reanudada` | `cerrar_espacio` y `abrir_espacio`: dejó de compartirse y se volvió a compartir (HU-1.11) | |
//! | `freno` | `freno`: saltó el freno de seguridad (HU-1.39, ARQ 6.7) | Sí |
//! | `freno_decidido` | `aprobar` «freno de seguridad: …»: se aceptó o se restauró lo eliminado (HU-1.39) | |
//! | `deshecha` | `borrar` «(deshecha)»: una carpeta nueva que se deshizo (HU-1.23) | |
//!
//! Lo que no está en la tabla (de otros equipos, o de fases posteriores) sale con su acción
//! tal cual (5.3.1: «un valor desconocido se muestra tal cual»).

use rusqlite::types::Value;
use rusqlite::Connection;

use crate::cola::SOBRESCRITA;

/// Separa la ruta de antes y la nueva en una entrada `mover` del registro («a → b»).
pub const FLECHA: &str = " → ";

/// Marca de una versión guardada sin copia porque falta espacio en el disco (HU-1.40).
pub const SIN_ESPACIO: &str = "sin copia: falta espacio";

/// Marca de una versión que vino de añadir desde la app un archivo con el mismo nombre
/// (`D-87`).
pub const DESDE_LA_APP: &str = "desde Atmosphere";

/// Marca de lo borrado fuera de Atmosphere (en el Explorador o el Finder; HU-1.27).
pub const FUERA: &str = "fuera de Atmosphere";

/// Marca de lo borrado fuera de Atmosphere cuyo contenido (o parte) no se conservó (A-15).
pub const FUERA_SIN_COPIA: &str = "fuera de Atmosphere, sin copia";

/// Marca de una carpeta nueva que se deshizo (no va a la papelera; HU-1.23).
pub const DESHECHA: &str = "deshecha";

/// Marca de lo restaurado de la papelera (HU-1.26). Si algo de dentro no se pudo recuperar,
/// sigue «, n sin copia».
pub const DE_LA_PAPELERA: &str = "de la papelera";

/// Los tipos que entiende el filtro, en el orden en que se ofrecen.
pub const TIPOS: &[&str] = &[
    "compartir",
    "anadir",
    "version",
    "version_app",
    "version_sin_copia",
    "sobrescrita",
    "purgada",
    "restauracion",
    "incluida",
    "ignorada",
    "renombrado",
    "movido",
    "papelera",
    "eliminado_fuera",
    "eliminado_sin_copia",
    "restaurada",
    "duplicado",
    "protegido",
    "desprotegido",
    "dejada",
    "reanudada",
    "freno",
    "freno_decidido",
];

/// Entradas por página.
pub const POR_PAGINA: usize = 200;

/// Filtros de V-05-E02. Todo vacío: todo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filtro {
    /// Tipos (de [`TIPOS`]); vacío = todos.
    pub tipos: Vec<String>,
    /// Desde (ms, incluido).
    pub desde_ms: Option<i64>,
    /// Hasta (ms, excluido).
    pub hasta_ms: Option<i64>,
    /// Solo lo que está dentro de esta carpeta (ruta relativa, sin barra final); vacía =
    /// toda la carpeta compartida.
    pub carpeta: String,
    /// Solo avisos.
    pub solo_avisos: bool,
}

/// Una fila de la actividad.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entrada {
    /// Nº de entrada del registro.
    pub log_id: i64,
    /// Fecha (ms).
    pub fecha_ms: i64,
    /// Tipo ([`TIPOS`], o la acción tal cual si no se conoce).
    pub tipo: String,
    /// Acción tal cual en el registro.
    pub accion: String,
    /// Resultado tal cual.
    pub resultado: String,
    /// El elemento (la ruta, sin la marca).
    pub elemento: String,
    /// La marca, sin paréntesis («v3», «v2, sobrescrita», «v4 → v6»…).
    pub marca: Option<String>,
    /// Archivo o carpeta.
    pub file_id: Option<[u8; 16]>,
    /// Revisión del espacio.
    pub seq: Option<i64>,
    /// ID completo del equipo que la escribió.
    pub equipo: Option<[u8; 32]>,
    /// Si es un aviso (V-05-E04).
    pub aviso: bool,
    /// En un `duplicado`: el archivo igual que ya estaba y su ruta en ese momento.
    pub duplicado_de: Option<([u8; 16], String)>,
}

/// El archivo que ya tenía, en la revisión de la entrada `l`, el mismo contenido con el que
/// apareció un multimedia nuevo en el disco. Se mira al leer (cuando se anota `crear` aún no se
/// ha leído el contenido): el registro no cambia. Como en A-05 (`D-87`), solo multimedia (con
/// textos saltaría con cada licencia) y sin contar lo que estaba en la papelera.
const DUPLICADO: &str = "(SELECT w.file_id FROM versions v1
      JOIN versions w ON w.content_hash = v1.content_hash AND w.file_id <> v1.file_id
                     AND w.version_id < v1.version_id
      JOIN entry_revs r ON r.file_id = w.file_id AND r.version_id = w.version_id
                       AND r.seq_from <= l.seq AND (r.seq_to IS NULL OR r.seq_to > l.seq)
                       AND r.deleted = 0
     WHERE v1.file_id = l.file_id AND v1.version_no = 1 AND v1.origin = 'disco'
       AND v1.category = 'asset' AND v1.size > 0
       AND NOT EXISTS (
           WITH RECURSIVE sube(id) AS (
               SELECT r.parent_id
               UNION
               SELECT p.parent_id FROM sube JOIN entry_revs p ON p.file_id = sube.id
                  AND p.seq_from <= l.seq AND (p.seq_to IS NULL OR p.seq_to > l.seq))
           SELECT 1 FROM sube JOIN entry_revs p ON p.file_id = sube.id
              AND p.seq_from <= l.seq AND (p.seq_to IS NULL OR p.seq_to > l.seq)
              AND p.deleted = 1)
     ORDER BY w.version_id LIMIT 1)";

/// Una página.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pagina {
    /// Las entradas, la más reciente primero.
    pub entradas: Vec<Entrada>,
    /// Entradas que cumplen los filtros, en total.
    pub total: u64,
    /// `log_id` desde el que pedir la siguiente página (`None`: no hay más).
    pub siguiente: Option<i64>,
}

/// Condición SQL de un tipo (sobre `log l`, con `:raiz` el `file_id` de la raíz).
fn condicion(tipo: &str) -> Option<String> {
    let fija = match tipo {
        "compartir" => "(l.action = 'crear' AND l.file_id = :raiz)",
        "anadir" => {
            return Some(format!(
                "(l.action = 'crear' AND (l.file_id IS NULL OR l.file_id <> :raiz)
                  AND {DUPLICADO} IS NULL)"
            ))
        }
        "duplicado" => {
            return Some(format!(
                "(l.action = 'crear' AND l.file_id <> :raiz AND {DUPLICADO} IS NOT NULL)"
            ))
        }
        "protegido" => "(l.action = 'proteger')",
        "desprotegido" => "(l.action = 'desproteger')",
        "freno" => "(l.action = 'freno')",
        "freno_decidido" => "(l.action = 'aprobar' AND l.target LIKE 'freno de seguridad: %')",
        "dejada" => "(l.action = 'cerrar_espacio')",
        "reanudada" => "(l.action = 'abrir_espacio')",
        "version" => {
            "(l.action = 'nueva_version' AND coalesce(l.target, '') NOT LIKE :sin_espacio
              AND coalesce(l.target, '') NOT LIKE '% (desde Atmosphere)')"
        }
        "version_app" => "(l.action = 'nueva_version' AND l.target LIKE '% (desde Atmosphere)')",
        "version_sin_copia" => "(l.action = 'nueva_version' AND l.target LIKE :sin_espacio)",
        "sobrescrita" => "(l.action = 'purgar' AND l.target LIKE :sobrescrita)",
        "purgada" => "(l.action = 'purgar' AND coalesce(l.target, '') NOT LIKE :sobrescrita)",
        "restauracion" => "(l.action = 'restaurar' AND l.target LIKE '% (v% → v%)')",
        "incluida" => {
            "(l.action = 'restaurar' AND coalesce(l.target, '') NOT LIKE '% (v% → v%)'
              AND coalesce(l.target, '') NOT LIKE '% (de la papelera%)')"
        }
        "restaurada" => "(l.action = 'restaurar' AND l.target LIKE '% (de la papelera%)')",
        "papelera" => {
            "(l.action = 'borrar' AND coalesce(l.target, '') NOT LIKE '% (fuera de Atmosphere%)'
              AND coalesce(l.target, '') NOT LIKE '% (deshecha)')"
        }
        "eliminado_fuera" => "(l.action = 'borrar' AND l.target LIKE '% (fuera de Atmosphere)')",
        "eliminado_sin_copia" => {
            "(l.action = 'borrar' AND l.target LIKE '% (fuera de Atmosphere, sin copia)')"
        }
        "ignorada" => "(l.action = 'retirar')",
        // «antes → después»: misma carpeta (lo que hay hasta la última «/») o no.
        "renombrado" => {
            "(l.action = 'mover' AND rtrim(substr(l.target, 1, instr(l.target, ' → ') - 1),
                   replace(substr(l.target, 1, instr(l.target, ' → ') - 1), '/', ''))
               = rtrim(substr(l.target, instr(l.target, ' → ') + 3),
                   replace(substr(l.target, instr(l.target, ' → ') + 3), '/', '')))"
        }
        "movido" => {
            "(l.action = 'mover' AND rtrim(substr(l.target, 1, instr(l.target, ' → ') - 1),
                   replace(substr(l.target, 1, instr(l.target, ' → ') - 1), '/', ''))
              <> rtrim(substr(l.target, instr(l.target, ' → ') + 3),
                   replace(substr(l.target, instr(l.target, ' → ') + 3), '/', '')))"
        }
        _ => return None,
    };
    Some(fija.to_string())
}

/// Separa «`ruta` (marca)» si la marca es de las que pone la app. En `mover`
/// («antes → después») el elemento es la ruta nueva y la marca, la de antes.
pub fn separar(accion: &str, target: &str) -> (String, Option<String>) {
    if accion == "mover" {
        if let Some((antes, despues)) = target.split_once(FLECHA) {
            return (despues.to_string(), Some(antes.to_string()));
        }
    }
    let con_marca = matches!(accion, "purgar" | "restaurar" | "nueva_version" | "borrar");
    if con_marca && target.ends_with(')') {
        if let Some(i) = target.rfind(" (") {
            let marca = &target[i + 2..target.len() - 1];
            let es_de_la_app = marca == SIN_ESPACIO
                || (marca == DESDE_LA_APP && accion == "nueva_version")
                || marca == FUERA
                || marca == FUERA_SIN_COPIA
                || marca == DESHECHA
                || marca == DE_LA_PAPELERA
                || (marca.starts_with(&format!("{DE_LA_PAPELERA}, "))
                    && marca.ends_with(" sin copia"))
                || (marca.starts_with('v')
                    && marca[1..]
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_digit()));
            if es_de_la_app {
                return (target[..i].to_string(), Some(marca.to_string()));
            }
        }
    }
    (target.to_string(), None)
}

/// El tipo de una entrada (ver la tabla del módulo).
pub fn tipo(accion: &str, es_raiz: bool, marca: Option<&str>) -> String {
    let t = match accion {
        "crear" if es_raiz => "compartir",
        "crear" => "anadir",
        "nueva_version" if marca == Some(SIN_ESPACIO) => "version_sin_copia",
        "nueva_version" if marca == Some(DESDE_LA_APP) => "version_app",
        "nueva_version" => "version",
        "purgar" if marca.is_some_and(|m| m.ends_with(&format!(", {SOBRESCRITA}"))) => {
            "sobrescrita"
        }
        "purgar" => "purgada",
        "restaurar" if marca.is_some_and(|m| m.contains('→')) => "restauracion",
        "restaurar" if marca.is_some_and(|m| m.starts_with(DE_LA_PAPELERA)) => "restaurada",
        "restaurar" => "incluida",
        "borrar" if marca == Some(FUERA) => "eliminado_fuera",
        "borrar" if marca == Some(FUERA_SIN_COPIA) => "eliminado_sin_copia",
        "borrar" if marca == Some(DESHECHA) => "deshecha",
        "borrar" => "papelera",
        "retirar" => "ignorada",
        "proteger" => "protegido",
        "desproteger" => "desprotegido",
        "cerrar_espacio" => "dejada",
        "abrir_espacio" => "reanudada",
        "aprobar" => "freno_decidido",
        otra => otra,
    };
    t.to_string()
}

/// El tipo de una entrada sabiendo también el elemento: un `mover` es `renombrado` si se
/// queda en la misma carpeta y `movido` si no.
pub fn tipo_de(accion: &str, es_raiz: bool, elemento: &str, marca: Option<&str>) -> String {
    if accion == "mover" {
        if let Some(antes) = marca {
            let carpeta = |r: &str| r.rsplit_once('/').map_or("", |(c, _)| c).to_string();
            return if carpeta(antes) == carpeta(elemento) {
                "renombrado"
            } else {
                "movido"
            }
            .to_string();
        }
    }
    tipo(accion, es_raiz, marca)
}

/// Si un tipo es un aviso.
pub fn es_aviso(tipo: &str) -> bool {
    matches!(
        tipo,
        "version_sin_copia" | "sobrescrita" | "eliminado_sin_copia" | "duplicado" | "freno"
    )
}

/// Una página de la actividad, la más reciente primero, empezando por debajo de `antes_de`
/// (`None`: desde la última).
///
/// # Errors
///
/// Los de SQLite, o un tipo que no existe.
pub fn pagina(
    conn: &Connection,
    filtro: &Filtro,
    antes_de: Option<i64>,
    por_pagina: usize,
) -> rusqlite::Result<Pagina> {
    let t = conn.unchecked_transaction()?;
    let raiz: Vec<u8> = t.query_row("SELECT root_file_id FROM space WHERE id = 1", [], |r| {
        r.get(0)
    })?;
    let mut donde: Vec<String> = Vec::new();
    let mut valores: Vec<(&str, Value)> = vec![
        (":raiz", Value::Blob(raiz.clone())),
        (":sin_espacio", Value::Text(format!("% ({SIN_ESPACIO})"))),
        (":sobrescrita", Value::Text(format!("%, {SOBRESCRITA})"))),
    ];
    let mut tipos: Vec<&str> = filtro.tipos.iter().map(String::as_str).collect();
    if filtro.solo_avisos {
        tipos = if tipos.is_empty() {
            TIPOS.iter().copied().filter(|t| es_aviso(t)).collect()
        } else {
            tipos.into_iter().filter(|t| es_aviso(t)).collect()
        };
        if tipos.is_empty() {
            donde.push("0".into());
        }
    }
    if !tipos.is_empty() {
        let c: Option<Vec<String>> = tipos.iter().map(|t| condicion(t)).collect();
        let c = c.ok_or_else(|| {
            rusqlite::Error::ToSqlConversionFailure("tipo de actividad desconocido".into())
        })?;
        donde.push(format!("({})", c.join(" OR ")));
    }
    if let Some(d) = filtro.desde_ms {
        donde.push("l.ts >= :desde".into());
        valores.push((":desde", Value::Integer(d)));
    }
    if let Some(h) = filtro.hasta_ms {
        donde.push("l.ts < :hasta".into());
        valores.push((":hasta", Value::Integer(h)));
    }
    let carpeta = filtro.carpeta.trim_matches('/');
    if !carpeta.is_empty() {
        // La carpeta misma («crear» de lo que vuelve, por ejemplo) o lo de dentro. El LIKE se
        // escapa: un nombre puede tener «%» o «_».
        let esc = carpeta
            .replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_");
        donde.push(
            "(l.target = :carpeta OR l.target LIKE :carpeta_dentro ESCAPE '\\' \
              OR l.target LIKE :carpeta_marca ESCAPE '\\' \
              OR (l.action = 'mover' AND (l.target LIKE :carpeta_destino ESCAPE '\\' \
                  OR l.target LIKE :carpeta_destino_dentro ESCAPE '\\')))"
                .into(),
        );
        valores.push((":carpeta_destino", Value::Text(format!("%{FLECHA}{esc}"))));
        valores.push((
            ":carpeta_destino_dentro",
            Value::Text(format!("%{FLECHA}{esc}/%")),
        ));
        valores.push((":carpeta", Value::Text(carpeta.to_string())));
        valores.push((":carpeta_dentro", Value::Text(format!("{esc}/%"))));
        valores.push((":carpeta_marca", Value::Text(format!("{esc} (%"))));
    }
    let filtros = if donde.is_empty() {
        "1".to_string()
    } else {
        donde.join(" AND ")
    };
    // Solo se pasan los parámetros que aparecen en la consulta.
    let usados = |sql: &str| -> Vec<(&str, Value)> {
        valores
            .iter()
            .filter(|(k, _)| sql.contains(k))
            .map(|(k, v)| (*k, v.clone()))
            .collect()
    };
    let sql_total = format!("SELECT count(*) FROM log l WHERE {filtros}");
    let p = usados(&sql_total);
    let total: i64 = {
        let mut st = t.prepare(&sql_total)?;
        let nombres: Vec<(&str, &dyn rusqlite::ToSql)> = p
            .iter()
            .map(|(k, v)| (*k, v as &dyn rusqlite::ToSql))
            .collect();
        st.query_row(nombres.as_slice(), |r| r.get(0))?
    };
    let sql = format!(
        "SELECT l.id, l.ts, l.action, l.result, l.target, l.file_id, l.seq, d.device_id,
                CASE WHEN l.action = 'crear' THEN {DUPLICADO} END
           FROM log l LEFT JOIN devices d ON d.device_no = l.device_no
          WHERE {filtros} {} ORDER BY l.id DESC LIMIT :limite",
        if antes_de.is_some() {
            "AND l.id < :antes"
        } else {
            ""
        }
    );
    let mut p = usados(&sql);
    if let Some(a) = antes_de {
        p.push((":antes", Value::Integer(a)));
    }
    p.push((
        ":limite",
        Value::Integer(i64::try_from(por_pagina + 1).unwrap_or(i64::MAX)),
    ));
    let mut entradas = Vec::new();
    {
        let mut st = t.prepare(&sql)?;
        let nombres: Vec<(&str, &dyn rusqlite::ToSql)> = p
            .iter()
            .map(|(k, v)| (*k, v as &dyn rusqlite::ToSql))
            .collect();
        let mut filas = st.query(nombres.as_slice())?;
        while let Some(f) = filas.next()? {
            let accion: String = f.get(2)?;
            let target: Option<String> = f.get(4)?;
            let file_id: Option<Vec<u8>> = f.get(5)?;
            let (elemento, marca) = separar(&accion, target.as_deref().unwrap_or(""));
            let es_raiz = file_id.as_deref() == Some(&raiz[..]);
            let mut tipo = tipo_de(&accion, es_raiz, &elemento, marca.as_deref());
            let seq: Option<i64> = f.get(6)?;
            let igual: Option<[u8; 16]> = f
                .get::<_, Option<Vec<u8>>>(8)?
                .and_then(|v| v.try_into().ok());
            let duplicado_de = match (igual, seq) {
                (Some(x), Some(n)) if !es_raiz => {
                    crate::pasado::Foto::nueva(&t, n)?.ruta(&x)?.map(|r| (x, r))
                }
                _ => None,
            };
            if duplicado_de.is_some() {
                tipo = "duplicado".into();
            }
            let equipo: Option<Vec<u8>> = f.get(7)?;
            entradas.push(Entrada {
                log_id: f.get(0)?,
                fecha_ms: f.get(1)?,
                aviso: es_aviso(&tipo),
                tipo,
                accion,
                resultado: f.get(3)?,
                elemento,
                marca,
                file_id: file_id.and_then(|v| v.try_into().ok()),
                seq,
                equipo: equipo.and_then(|v| v.try_into().ok()),
                duplicado_de,
            });
        }
    }
    let siguiente = if entradas.len() > por_pagina {
        entradas.truncate(por_pagina);
        entradas.last().map(|e| e.log_id)
    } else {
        None
    };
    t.finish()?;
    Ok(Pagina {
        entradas,
        total: u64::try_from(total).unwrap_or(0),
        siguiente,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn se_separan_el_elemento_y_la_marca() {
        assert_eq!(
            separar("purgar", "a/informe.docx (v2, sobrescrita)"),
            ("a/informe.docx".into(), Some("v2, sobrescrita".into()))
        );
        assert_eq!(
            separar("restaurar", "nota.txt (v3 → v7)"),
            ("nota.txt".into(), Some("v3 → v7".into()))
        );
        assert_eq!(
            separar("nueva_version", "nota.txt (sin copia: falta espacio)"),
            ("nota.txt".into(), Some(SIN_ESPACIO.into()))
        );
        // Un nombre con paréntesis no es una marca.
        assert_eq!(
            separar("nueva_version", "foto (1).jpg"),
            ("foto (1).jpg".into(), None)
        );
        assert_eq!(
            separar("purgar", "copia (version final)"),
            ("copia (version final)".into(), None)
        );
        assert_eq!(separar("crear", "a (v2)"), ("a (v2)".into(), None));
        assert_eq!(
            separar("borrar", "Fotos/viaje.jpg (fuera de Atmosphere, sin copia)"),
            ("Fotos/viaje.jpg".into(), Some(FUERA_SIN_COPIA.into()))
        );
        assert_eq!(
            separar("restaurar", "Fotos (de la papelera, 3 sin copia)"),
            ("Fotos".into(), Some("de la papelera, 3 sin copia".into()))
        );
        // Un nombre con paréntesis no es una marca.
        assert_eq!(
            separar("borrar", "copia (fuera)"),
            ("copia (fuera)".into(), None)
        );
        assert_eq!(
            separar("mover", "a/nota.txt → b/nota.txt"),
            ("b/nota.txt".into(), Some("a/nota.txt".into()))
        );
    }

    #[test]
    fn cada_accion_tiene_su_tipo() {
        assert_eq!(tipo("crear", true, None), "compartir");
        assert_eq!(tipo("crear", false, None), "anadir");
        assert_eq!(tipo("nueva_version", false, None), "version");
        assert_eq!(
            tipo("nueva_version", false, Some(SIN_ESPACIO)),
            "version_sin_copia"
        );
        assert_eq!(
            tipo("purgar", false, Some("v2, sobrescrita")),
            "sobrescrita"
        );
        assert_eq!(tipo("purgar", false, Some("v2")), "purgada");
        assert_eq!(tipo("restaurar", false, Some("v1 → v4")), "restauracion");
        assert_eq!(tipo("restaurar", false, None), "incluida");
        assert_eq!(tipo("retirar", false, None), "ignorada");
        assert_eq!(tipo("borrar", false, None), "papelera");
        assert_eq!(tipo("borrar", false, Some(FUERA)), "eliminado_fuera");
        assert_eq!(
            tipo("borrar", false, Some(FUERA_SIN_COPIA)),
            "eliminado_sin_copia"
        );
        assert_eq!(tipo("borrar", false, Some(DESHECHA)), "deshecha");
        assert_eq!(tipo("restaurar", false, Some(DE_LA_PAPELERA)), "restaurada");
        assert_eq!(
            tipo("restaurar", false, Some("de la papelera, 2 sin copia")),
            "restaurada"
        );
        assert_eq!(tipo("miembro", false, None), "miembro");
        assert_eq!(
            tipo_de("mover", false, "a/apunte.txt", Some("a/nota.txt")),
            "renombrado"
        );
        assert_eq!(
            tipo_de("mover", false, "nota.txt", Some("a/nota.txt")),
            "movido"
        );
        assert_eq!(tipo_de("mover", false, "b/x", Some("a/x")), "movido");
        for t in TIPOS {
            assert!(condicion(t).is_some(), "{t}");
        }
        assert!(es_aviso("sobrescrita") && es_aviso("version_sin_copia"));
        assert!(es_aviso("eliminado_sin_copia") && !es_aviso("eliminado_fuera"));
        assert!(!es_aviso("version"));
    }
}
