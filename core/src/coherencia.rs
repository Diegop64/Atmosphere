//! Comprobar la coherencia de una carpeta compartida (set L de la fase 1, HU-1.42; ARQ 6.1.1,
//! 6.4; INV-09; `D-86`).
//!
//! Compara lo que la app cree con lo que hay de verdad, en tres partes:
//!
//! 1. **La lista con el disco.** Cada entrada viva (no las de la papelera ni lo ignorado por
//!    una regla) tiene su archivo o su carpeta en el disco, y todo lo del disco que no se
//!    ignora está en la lista. De cada archivo se **lee el contenido entero** y su huella
//!    tiene que ser la de su versión actual (no basta con el tamaño y la fecha).
//! 2. **El historial.** Cada contenido guardado (`chunks` o `whole`) se reconstruye y su
//!    huella tiene que coincidir; un bloque dañado señala las versiones que lo usan, y solo
//!    esas.
//! 3. **La lista por dentro.** Cada entrada cuelga de una carpeta, su versión actual es suya,
//!    tiene una sola revisión vigente y su estado en el disco; las revisiones no van por
//!    delante de la del espacio; los paquetes miden lo confirmado.
//!
//! Se lee con una conexión de solo lectura y una transacción (una foto fija de la lista), a
//! la vez que la app sigue en marcha. Lo que cambie en el disco mientras se comprueba puede
//! salir como diferencia: quien llama vuelve a mirar esas rutas cuando la vigilancia está al
//! día ([`volver_a_mirar`]) y solo se queda con las que siguen.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::Path;

use rusqlite::Connection;

use crate::almacen::{self, Almacen, ErrorAlmacen, Huella, Lectura};
use crate::cola::ElementoDisco;
use crate::nombres;
use crate::papelera::{self, VIVAS};
use crate::reconciliar;

/// Por qué una ruta de la lista no coincide con el disco.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TipoDiferencia {
    /// Está en la lista y no en el disco.
    FaltaEnDisco,
    /// Está en el disco y no en la lista.
    NoEnLista,
    /// En uno es carpeta y en el otro, archivo.
    Tipo,
    /// El contenido del disco no es el de su versión actual.
    Contenido,
    /// La lista lo tiene como «No está en el disco» pero sigue viva (debía ir a la papelera).
    Ausente,
}

impl TipoDiferencia {
    /// En palabras, para la ventana.
    pub fn texto(self) -> &'static str {
        match self {
            TipoDiferencia::FaltaEnDisco => "Está en la lista y no en el disco",
            TipoDiferencia::NoEnLista => "Está en el disco y no en la lista",
            TipoDiferencia::Tipo => "En la lista es de otro tipo (carpeta o archivo)",
            TipoDiferencia::Contenido => "El contenido no es el de su versión actual",
            TipoDiferencia::Ausente => "Marcado «No está en el disco» y no está en la papelera",
        }
    }

    /// Nombre corto (para guardar el resultado).
    pub fn nombre(self) -> &'static str {
        match self {
            TipoDiferencia::FaltaEnDisco => "falta_en_disco",
            TipoDiferencia::NoEnLista => "no_en_lista",
            TipoDiferencia::Tipo => "tipo",
            TipoDiferencia::Contenido => "contenido",
            TipoDiferencia::Ausente => "ausente",
        }
    }

    /// Al revés que [`TipoDiferencia::nombre`].
    pub fn de_nombre(s: &str) -> Option<Self> {
        Some(match s {
            "falta_en_disco" => TipoDiferencia::FaltaEnDisco,
            "no_en_lista" => TipoDiferencia::NoEnLista,
            "tipo" => TipoDiferencia::Tipo,
            "contenido" => TipoDiferencia::Contenido,
            "ausente" => TipoDiferencia::Ausente,
            _ => return None,
        })
    }
}

/// Una ruta en la que la lista y el disco no coinciden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diferencia {
    /// Ruta relativa, con `/`.
    pub ruta: String,
    /// Qué no coincide.
    pub tipo: TipoDiferencia,
    /// La entrada de la lista, si la hay.
    pub file_id: Option<[u8; 16]>,
}

/// Una versión cuyo contenido no se puede recuperar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionDanada {
    /// Archivo.
    pub file_id: [u8; 16],
    /// Su ruta (también si está en la papelera).
    pub ruta: String,
    /// Id de la versión.
    pub version_id: i64,
    /// Número (v3).
    pub numero: i64,
    /// Huella del contenido.
    pub huella: Huella,
    /// Qué falló.
    pub motivo: String,
}

/// En qué parte va la comprobación.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fase {
    /// Leyendo los archivos del disco.
    Disco,
    /// Reconstruyendo el historial.
    Historial,
    /// Mirando la lista por dentro.
    Lista,
}

/// Cómo va (para la barra de avance). Los bytes son los que hay que leer en total: los
/// archivos actuales y cada contenido guardado.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Avance {
    /// Parte.
    pub fase: Fase,
    /// Bytes leídos.
    pub leidos: u64,
    /// Bytes por leer en total.
    pub total: u64,
}

/// Resultado de una comprobación.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Informe {
    /// Archivos comparados con el disco.
    pub archivos: u64,
    /// Carpetas comparadas.
    pub carpetas: u64,
    /// Versiones con contenido guardado comprobadas.
    pub versiones: u64,
    /// Contenidos distintos reconstruidos.
    pub contenidos: u64,
    /// Bytes leídos.
    pub bytes: u64,
    /// Donde la lista y el disco no coinciden.
    pub diferencias: Vec<Diferencia>,
    /// Versiones que no se pueden recuperar.
    pub danadas: Vec<VersionDanada>,
    /// Problemas de la lista por dentro.
    pub lista: Vec<String>,
    /// Archivos que no se han podido leer (en uso por otro programa), con el motivo: no
    /// cuentan como fallo, pero la comprobación no los cubre.
    pub sin_leer: Vec<(String, String)>,
    /// Archivos aún sin preparar (sin huella): no se pueden comparar todavía.
    pub sin_preparar: u64,
    /// Restauraciones u otras operaciones esperando (por ejemplo, un archivo en uso).
    pub en_espera: u64,
    /// Se paró antes de terminar.
    pub cancelada: bool,
}

impl Informe {
    /// Todo coincide (y se comprobó todo).
    pub fn correcta(&self) -> bool {
        !self.cancelada
            && self.diferencias.is_empty()
            && self.danadas.is_empty()
            && self.lista.is_empty()
    }

    /// Versiones dañadas y archivos a los que afectan (A-39).
    pub fn afectados(&self) -> (u64, u64) {
        let archivos: HashSet<&[u8; 16]> = self.danadas.iter().map(|d| &d.file_id).collect();
        (self.danadas.len() as u64, archivos.len() as u64)
    }
}

/// Errores de la comprobación (los de leer la lista; lo dañado no es un error, es el
/// resultado).
#[derive(Debug, thiserror::Error)]
pub enum ErrorCoherencia {
    /// No se puede abrir o leer `space.sqlite`.
    #[error("{0}")]
    Almacen(#[from] ErrorAlmacen),
    /// SQLite.
    #[error("{0}")]
    Sqlite(#[from] rusqlite::Error),
}

/// Una entrada viva de la lista, con lo necesario para compararla.
#[derive(Debug, Clone)]
struct Viva {
    file_id: [u8; 16],
    carpeta: bool,
    excluida: bool,
    tamano: Option<u64>,
    huella: Option<Huella>,
    estado: Option<String>,
}

/// Una versión con contenido guardado: huella, cómo, tamaño, archivo, id y número.
type FilaVersion = (Vec<u8>, String, i64, [u8; 16], i64, i64);
/// Las versiones de un mismo contenido: huella, cómo, tamaño y (archivo, id, número).
type Grupo = (Huella, String, u64, Vec<([u8; 16], i64, i64)>);

fn id16(v: Vec<u8>) -> rusqlite::Result<[u8; 16]> {
    v.try_into().map_err(|_| {
        rusqlite::Error::InvalidColumnType(0, "id".into(), rusqlite::types::Type::Blob)
    })
}

fn huella(v: Option<Vec<u8>>) -> Option<Huella> {
    v.and_then(|x| <[u8; 32]>::try_from(x.as_slice()).ok())
}

/// Las entradas vivas por ruta (la raíz no).
fn vivas(conn: &Connection) -> rusqlite::Result<HashMap<String, Viva>> {
    let raiz: [u8; 16] =
        conn.query_row("SELECT root_file_id FROM space", [], |f| id16(f.get(0)?))?;
    let mut st = conn.prepare(&format!(
        "{VIVAS}
         SELECT e.file_id, e.parent_id, e.name, e.kind = 'carpeta', e.excluded,
                v.size, v.content_hash, d.status
           FROM entries e
           LEFT JOIN versions v ON v.version_id = e.current_version_id
           LEFT JOIN disk_state d ON d.file_id = e.file_id
          WHERE e.file_id NOT IN ocultas AND e.parent_id IS NOT NULL"
    ))?;
    let filas: Vec<([u8; 16], [u8; 16], String, Viva)> = st
        .query_map([], |r| {
            let id = id16(r.get(0)?)?;
            Ok((
                id,
                id16(r.get(1)?)?,
                r.get(2)?,
                Viva {
                    file_id: id,
                    carpeta: r.get(3)?,
                    excluida: r.get(4)?,
                    tamano: r
                        .get::<_, Option<i64>>(5)?
                        .and_then(|x| u64::try_from(x).ok()),
                    huella: huella(r.get(6)?),
                    estado: r.get(7)?,
                },
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let por_id: HashMap<[u8; 16], ([u8; 16], &str, bool)> = filas
        .iter()
        .map(|f| (f.0, (f.1, f.2.as_str(), f.3.excluida)))
        .collect();
    let mut out = HashMap::with_capacity(filas.len());
    'filas: for f in &filas {
        let mut partes = vec![f.2.as_str()];
        let mut actual = f.1;
        for _ in 0..4096 {
            if actual == raiz {
                partes.reverse();
                out.insert(partes.join("/"), f.3.clone());
                continue 'filas;
            }
            let Some((padre, nombre, excluida)) = por_id.get(&actual) else {
                // Cuelga de algo que no está vivo: lo dice la comprobación de la lista.
                continue 'filas;
            };
            if *excluida {
                // Dentro de algo ignorado (una regla añadida después): no se mira.
                continue 'filas;
            }
            partes.push(nombre);
            actual = *padre;
        }
    }
    Ok(out)
}

/// Lo que dice el disco de una ruta, en las mismas condiciones que el recorrido.
fn no_se_mira(e: &ElementoDisco) -> bool {
    e.excluida || reconciliar::ignorada_siempre(&e.ruta)
}

/// Huella de un archivo del disco leyéndolo entero, sumando a `leidos`. `None` si se paró.
fn huella_del_disco(
    ruta: &Path,
    leidos: &mut u64,
    seguir: &mut dyn FnMut(u64) -> bool,
) -> std::io::Result<Option<Huella>> {
    let mut f = std::fs::File::open(ruta)?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
        *leidos += n as u64;
        if !seguir(*leidos) {
            return Ok(None);
        }
    }
    Ok(Some(*h.finalize().as_bytes()))
}

/// Compara la lista con lo que hay en el disco (`elementos`, el recorrido de la carpeta con
/// sus reglas). Solo las rutas de `solo`, si se da. Lee cada archivo entero.
#[allow(clippy::too_many_lines)]
fn lista_y_disco(
    conn: &Connection,
    raiz: &Path,
    elementos: &[ElementoDisco],
    solo: Option<&HashSet<String>>,
    inf: &mut Informe,
    avance: &mut dyn FnMut(Avance) -> bool,
    total: u64,
) -> Result<bool, ErrorCoherencia> {
    let vivas = vivas(conn)?;
    let entra = |r: &str| solo.is_none_or(|s| s.contains(r));
    let mut vistas: HashSet<&str> = HashSet::with_capacity(elementos.len());
    // Carpetas de la lista que en el disco son archivos: lo de dentro no se repite.
    let mut de_otro_tipo: HashSet<&str> = HashSet::new();
    for el in elementos {
        if !entra(&el.ruta) {
            continue;
        }
        if no_se_mira(el) {
            vistas.insert(el.ruta.as_str());
            continue;
        }
        vistas.insert(el.ruta.as_str());
        let Some(v) = vivas.get(&el.ruta) else {
            inf.diferencias.push(Diferencia {
                ruta: el.ruta.clone(),
                tipo: TipoDiferencia::NoEnLista,
                file_id: None,
            });
            continue;
        };
        if v.excluida {
            continue;
        }
        if v.carpeta != el.carpeta {
            de_otro_tipo.insert(el.ruta.as_str());
            inf.diferencias.push(Diferencia {
                ruta: el.ruta.clone(),
                tipo: TipoDiferencia::Tipo,
                file_id: Some(v.file_id),
            });
            continue;
        }
        if v.estado.as_deref() == Some("ausente") {
            inf.diferencias.push(Diferencia {
                ruta: el.ruta.clone(),
                tipo: TipoDiferencia::Ausente,
                file_id: Some(v.file_id),
            });
            continue;
        }
        if el.carpeta {
            inf.carpetas += 1;
            continue;
        }
        inf.archivos += 1;
        let Some(esperada) = v.huella else {
            inf.sin_preparar += 1;
            inf.bytes += el.tamano;
            continue;
        };
        let ocupado = matches!(v.estado.as_deref(), Some("en_uso" | "cambia_sin_parar"));
        let distinto_tamano = v.tamano != Some(el.tamano);
        let ruta_disco = nombres::ruta_en_disco(raiz, &el.ruta);
        let mut leidos = inf.bytes;
        let mut seguir = |l: u64| {
            avance(Avance {
                fase: Fase::Disco,
                leidos: l,
                total,
            })
        };
        let h = if distinto_tamano {
            inf.bytes += el.tamano;
            None
        } else {
            match huella_del_disco(&ruta_disco, &mut leidos, &mut seguir) {
                Ok(None) => {
                    inf.cancelada = true;
                    return Ok(false);
                }
                Ok(Some(h)) => {
                    inf.bytes = leidos;
                    Some(h)
                }
                Err(e) => {
                    inf.bytes = leidos;
                    if e.kind() == std::io::ErrorKind::NotFound {
                        // Desapareció mientras se comprobaba: lo vuelve a mirar quien llama.
                        inf.diferencias.push(Diferencia {
                            ruta: el.ruta.clone(),
                            tipo: TipoDiferencia::FaltaEnDisco,
                            file_id: Some(v.file_id),
                        });
                    } else {
                        inf.sin_leer.push((el.ruta.clone(), e.to_string()));
                    }
                    continue;
                }
            }
        };
        if h != Some(esperada) {
            if ocupado {
                inf.sin_leer.push((
                    el.ruta.clone(),
                    "otro programa lo está usando o cambiando".into(),
                ));
            } else {
                inf.diferencias.push(Diferencia {
                    ruta: el.ruta.clone(),
                    tipo: TipoDiferencia::Contenido,
                    file_id: Some(v.file_id),
                });
            }
        }
    }
    let mut faltan: Vec<(&String, &Viva)> = vivas
        .iter()
        .filter(|(r, v)| !v.excluida && entra(r) && !vistas.contains(r.as_str()))
        .collect();
    faltan.sort_by(|a, b| a.0.cmp(b.0));
    for (r, v) in faltan {
        // Lo de dentro de una carpeta que falta no se repite: basta con la carpeta.
        let dentro_de_otra = r.rmatch_indices('/').any(|(i, _)| {
            let madre = &r[..i];
            de_otro_tipo.contains(madre) || (vivas.contains_key(madre) && !vistas.contains(madre))
        });
        if dentro_de_otra {
            continue;
        }
        inf.diferencias.push(Diferencia {
            ruta: r.clone(),
            tipo: TipoDiferencia::FaltaEnDisco,
            file_id: Some(v.file_id),
        });
    }
    Ok(true)
}

/// Bytes que hay que leer: los archivos del disco y cada contenido guardado una vez.
fn por_leer(conn: &Connection, elementos: &[ElementoDisco]) -> rusqlite::Result<u64> {
    let disco: u64 = elementos
        .iter()
        .filter(|e| !e.carpeta && !no_se_mira(e))
        .map(|e| e.tamano)
        .sum();
    let historial: i64 = conn.query_row(
        "SELECT COALESCE(SUM(size), 0) FROM (
             SELECT DISTINCT v.content_hash, v.storage, v.size FROM versions v
              WHERE v.content_hash IS NOT NULL AND v.storage IN ('chunks', 'whole'))",
        [],
        |f| f.get(0),
    )?;
    Ok(disco + u64::try_from(historial).unwrap_or(0))
}

/// Reconstruye cada contenido guardado y anota las versiones que no se pueden recuperar.
fn historial(
    lectura: &mut Lectura,
    solo: Option<&HashSet<Huella>>,
    inf: &mut Informe,
    avance: &mut dyn FnMut(Avance) -> bool,
    total: u64,
) -> Result<bool, ErrorCoherencia> {
    // Cada versión con contenido guardado, agrupadas por contenido y forma de guardarlo.
    let filas: Vec<FilaVersion> = lectura
        .conexion()
        .prepare(
            "SELECT v.content_hash, v.storage, v.size, v.file_id, v.version_id, v.version_no
               FROM versions v
              WHERE v.content_hash IS NOT NULL AND v.storage IN ('chunks', 'whole')
              ORDER BY v.content_hash, v.storage",
        )?
        .query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                id16(r.get(3)?)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })?
        .collect::<rusqlite::Result<_>>()?;
    let mut grupos: Vec<Grupo> = Vec::new();
    for (h, storage, size, file_id, vid, no) in filas {
        let Some(h) = huella(Some(h)) else { continue };
        if solo.is_some_and(|s| !s.contains(&h)) {
            continue;
        }
        match grupos.last_mut() {
            Some(g) if g.0 == h && g.1 == storage => g.3.push((file_id, vid, no)),
            _ => grupos.push((
                h,
                storage,
                u64::try_from(size).unwrap_or(0),
                vec![(file_id, vid, no)],
            )),
        }
    }
    for (h, storage, size, versiones) in grupos {
        inf.contenidos += 1;
        inf.versiones += versiones.len() as u64;
        let mut cuenta = Contador {
            leidos: inf.bytes,
            parar: false,
            avance: &mut *avance,
            total,
        };
        let r = lectura.escribir(&h, &storage, &mut cuenta);
        let parado = cuenta.parar;
        inf.bytes = cuenta.leidos.max(inf.bytes + size);
        if parado {
            inf.cancelada = true;
            return Ok(false);
        }
        let motivo = match r {
            Ok(_) => continue,
            Err(ErrorAlmacen::NoExiste(_)) => "falta su contenido en el almacén".to_string(),
            Err(ErrorAlmacen::BloqueDanado { motivo, bloque }) => {
                format!("bloque {} dañado: {motivo}", &almacen::hex(&bloque)[..12])
            }
            Err(ErrorAlmacen::ContenidoDanado(_)) => {
                "el contenido reconstruido no coincide con su huella".into()
            }
            Err(ErrorAlmacen::IndiceDanado(m)) => format!("índice dañado: {m}"),
            Err(ErrorAlmacen::PaqueteIncompleto { paquete, .. }) => {
                format!("al paquete {paquete} le faltan datos")
            }
            Err(ErrorAlmacen::Io(e)) => format!("no se puede leer: {e}"),
            Err(e) => return Err(e.into()),
        };
        for (file_id, version_id, numero) in versiones {
            let ruta = papelera::ruta_completa(lectura.conexion(), &file_id)?
                .unwrap_or_else(|| "?".into());
            inf.danadas.push(VersionDanada {
                file_id,
                ruta,
                version_id,
                numero,
                huella: h,
                motivo: motivo.clone(),
            });
        }
    }
    Ok(true)
}

/// Un `Write` que solo cuenta (y pregunta si seguir) mientras se reconstruye.
struct Contador<'a> {
    leidos: u64,
    parar: bool,
    avance: &'a mut dyn FnMut(Avance) -> bool,
    total: u64,
}

impl std::io::Write for Contador<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if self.parar {
            return Err(std::io::Error::other("parada"));
        }
        self.leidos += buf.len() as u64;
        if !(self.avance)(Avance {
            fase: Fase::Historial,
            leidos: self.leidos,
            total: self.total,
        }) {
            self.parar = true;
            return Err(std::io::Error::other("parada"));
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// La lista por dentro: lo que no puede pasar aunque el disco y el historial estén bien.
fn lista_por_dentro(
    conn: &Connection,
    alm_dir: &Path,
    inf: &mut Informe,
) -> Result<(), ErrorCoherencia> {
    let contar = |sql: &str| -> rusqlite::Result<i64> { conn.query_row(sql, [], |f| f.get(0)) };
    // Cada regla: qué es y la consulta de lo que la incumple (el nombre y por qué).
    let reglas: [(&str, &str); 7] = [
        (
            "entradas que cuelgan de algo que no es una carpeta de la lista",
            "SELECT e.name, '' FROM entries e LEFT JOIN entries p ON p.file_id = e.parent_id
              WHERE e.parent_id IS NOT NULL AND (p.file_id IS NULL OR p.kind <> 'carpeta')",
        ),
        (
            "archivos cuya versión actual no existe o es de otro archivo",
            "SELECT e.name, '' FROM entries e LEFT JOIN versions v ON v.version_id = e.current_version_id
              WHERE e.kind = 'archivo' AND (v.version_id IS NULL OR v.file_id <> e.file_id)",
        ),
        (
            "entradas sin una sola revisión vigente",
            "SELECT e.name, COUNT(r.file_id) || ' vigentes' FROM entries e
               LEFT JOIN entry_revs r ON r.file_id = e.file_id AND r.seq_to IS NULL
              GROUP BY e.file_id HAVING COUNT(r.file_id) <> 1",
        ),
        (
            // La fila vigente dice dónde está, cómo se llama y qué versión tiene. Para los
            // demás equipos, lo más alto de lo ignorado por una regla está retirado
            // (`deleted = 1` en su fila); lo de dentro no toca `entry_revs` (MODELO-DATOS,
            // regla 12 de 3.3).
            "revisiones vigentes que no dicen lo mismo que la entrada",
            "SELECT e.name,
                    CASE WHEN r.name <> e.name THEN 'nombre «' || r.name || '»'
                         WHEN r.deleted <> d.esperado THEN 'borrada ' || r.deleted
                         WHEN r.parent_id IS NOT e.parent_id THEN 'otra carpeta'
                         ELSE 'versión ' || coalesce(r.version_id, 'ninguna') || ' y no '
                              || coalesce(e.current_version_id, 'ninguna') END
               FROM entries e
               JOIN entry_revs r ON r.file_id = e.file_id AND r.seq_to IS NULL
               JOIN (SELECT x.file_id,
                            CASE WHEN x.deleted = 1 THEN 1
                                 WHEN x.excluded = 1 AND coalesce(p.excluded, 0) = 0 THEN 1
                                 ELSE 0 END AS esperado
                       FROM entries x LEFT JOIN entries p ON p.file_id = x.parent_id) d
                 ON d.file_id = e.file_id
              WHERE r.name <> e.name OR r.deleted <> d.esperado
                 OR r.parent_id IS NOT e.parent_id OR r.version_id IS NOT e.current_version_id",
        ),
        (
            "archivos vivos sin estado en el disco",
            "SELECT e.name, '' FROM entries e LEFT JOIN disk_state d ON d.file_id = e.file_id
              WHERE e.kind = 'archivo' AND e.deleted = 0 AND e.excluded = 0 AND d.file_id IS NULL",
        ),
        (
            "cambios con una revisión posterior a la del espacio",
            "SELECT e.name, 'revisión ' || e.changed_seq FROM entries e
              WHERE e.changed_seq > (SELECT seq FROM space)
             UNION ALL
             SELECT e.name, 'versión de la revisión ' || v.seq FROM versions v
               JOIN entries e ON e.file_id = v.file_id WHERE v.seq > (SELECT seq FROM space)",
        ),
        (
            "versiones guardadas por bloques sin su lista de bloques",
            "SELECT e.name, 'v' || v.version_no FROM versions v
               JOIN entries e ON e.file_id = v.file_id
               LEFT JOIN contents c ON c.content_hash = v.content_hash
              WHERE v.storage = 'chunks' AND v.content_hash IS NOT NULL AND c.content_hash IS NULL",
        ),
    ];
    for (que, sql) in reglas {
        let filas: Vec<(String, String)> = conn
            .prepare(sql)?
            .query_map([], |f| Ok((f.get(0)?, f.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        if !filas.is_empty() {
            let ejemplos: Vec<String> = filas
                .iter()
                .take(3)
                .map(|(n, por)| {
                    if por.is_empty() {
                        format!("«{n}»")
                    } else {
                        format!("«{n}» ({por})")
                    }
                })
                .collect();
            inf.lista.push(format!(
                "{} {que}: {}{}",
                filas.len(),
                ejemplos.join(", "),
                if filas.len() > 3 { "…" } else { "" }
            ));
        }
    }
    // Los paquetes miden al menos lo confirmado (si no, se han perdido datos).
    let paquetes: Vec<(i64, i64)> = conn
        .prepare("SELECT pack_id, size FROM packs")?
        .query_map([], |f| Ok((f.get(0)?, f.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    for (id, size) in paquetes {
        let ruta = alm_dir.join("packs").join(format!("{id:06}.pack"));
        let real = std::fs::metadata(&ruta).map_or(-1, |m| i64::try_from(m.len()).unwrap_or(-1));
        if real < size && !(real < 0 && size == 0) {
            inf.lista.push(format!(
                "el paquete {id} mide {} y tenía {size} bytes confirmados",
                if real < 0 {
                    "nada (no está)".to_string()
                } else {
                    format!("{real} bytes")
                }
            ));
        }
    }
    let en_espera: i64 = contar("SELECT COUNT(*) FROM intents")?;
    inf.en_espera = u64::try_from(en_espera).unwrap_or(0);
    Ok(())
}

/// Comprueba la carpeta entera. `elementos`: el recorrido de la carpeta compartida con sus
/// reglas, hecho justo antes (lo hace la app con `platform::carpetas::recorrer_con`).
/// `avance` se llama a menudo; si devuelve `false`, se para y el informe queda `cancelada`.
///
/// # Errors
///
/// Si no se puede abrir o leer la lista. Lo dañado o lo que no coincide va en el informe.
pub fn comprobar(
    carpeta_interna: &Path,
    raiz: &Path,
    elementos: &[ElementoDisco],
    avance: &mut dyn FnMut(Avance) -> bool,
) -> Result<Informe, ErrorCoherencia> {
    let mut lectura = Almacen::para_leer(carpeta_interna)?;
    // Una foto fija de la lista mientras dura la comprobación (la app sigue escribiendo).
    lectura.conexion().execute_batch("BEGIN")?;
    let r = (|| {
        let mut inf = Informe::default();
        let total = por_leer(lectura.conexion(), elementos)?;
        if !lista_y_disco(
            lectura.conexion(),
            raiz,
            elementos,
            None,
            &mut inf,
            avance,
            total,
        )? {
            return Ok(inf);
        }
        if !historial(&mut lectura, None, &mut inf, avance, total)? {
            return Ok(inf);
        }
        let _ = avance(Avance {
            fase: Fase::Lista,
            leidos: inf.bytes,
            total,
        });
        lista_por_dentro(lectura.conexion(), carpeta_interna, &mut inf)?;
        Ok(inf)
    })();
    let _ = lectura.conexion().execute_batch("COMMIT");
    r
}

/// Vuelve a mirar lo que salió mal en `antes` con la lista de ahora (`elementos`, un
/// recorrido nuevo): las diferencias de esas rutas, las versiones dañadas de esos contenidos
/// y la lista por dentro. Lo que ya no sale era algo que estaba pasando mientras se
/// comprobaba (la app aún no lo había guardado). Devuelve el informe de antes con solo lo
/// que sigue.
///
/// # Errors
///
/// Como [`comprobar`].
pub fn volver_a_mirar(
    carpeta_interna: &Path,
    raiz: &Path,
    elementos: &[ElementoDisco],
    antes: &Informe,
) -> Result<Informe, ErrorCoherencia> {
    let mut lectura = Almacen::para_leer(carpeta_interna)?;
    lectura.conexion().execute_batch("BEGIN")?;
    let r = (|| {
        let mut nuevo = Informe::default();
        let mut nada = |_: Avance| true;
        if !antes.diferencias.is_empty() {
            // Las rutas y, de cada una, lo que tenga dentro (una carpeta que no estaba).
            let rutas: HashSet<String> = antes.diferencias.iter().map(|d| d.ruta.clone()).collect();
            let con_lo_de_dentro: HashSet<String> = elementos
                .iter()
                .map(|e| e.ruta.clone())
                .filter(|r| {
                    rutas.contains(r) || r.rmatch_indices('/').any(|(i, _)| rutas.contains(&r[..i]))
                })
                .chain(rutas.iter().cloned())
                .collect();
            lista_y_disco(
                lectura.conexion(),
                raiz,
                elementos,
                Some(&con_lo_de_dentro),
                &mut nuevo,
                &mut nada,
                0,
            )?;
            // Solo cuenta lo que ya salía antes (lo de dentro solo era para buscarlo).
            nuevo.diferencias.retain(|d| rutas.contains(&d.ruta));
        }
        if !antes.danadas.is_empty() {
            let huellas: HashSet<Huella> = antes.danadas.iter().map(|d| d.huella).collect();
            historial(&mut lectura, Some(&huellas), &mut nuevo, &mut nada, 0)?;
        }
        if !antes.lista.is_empty() {
            lista_por_dentro(lectura.conexion(), carpeta_interna, &mut nuevo)?;
        }
        let mut out = antes.clone();
        out.diferencias = nuevo.diferencias;
        out.danadas = nuevo.danadas;
        if !antes.lista.is_empty() {
            out.lista = nuevo.lista;
        }
        Ok(out)
    })();
    let _ = lectura.conexion().execute_batch("COMMIT");
    r
}

/// Las rutas de una lista de diferencias que hay que volver a leer para arreglarlas (lo que
/// hay en el disco manda): todas.
pub fn rutas_para_arreglar(inf: &Informe) -> Vec<String> {
    let mut v: Vec<String> = inf.diferencias.iter().map(|d| d.ruta.clone()).collect();
    v.sort();
    v.dedup();
    v
}

/// Los `file_id` de las diferencias de contenido: para arreglarlas hay que olvidar lo que
/// se sabía del disco (tamaño y fecha coinciden; solo la huella dice que cambió).
pub fn olvidar_para_arreglar(inf: &Informe) -> Vec<[u8; 16]> {
    inf.diferencias
        .iter()
        .filter(|d| matches!(d.tipo, TipoDiferencia::Contenido | TipoDiferencia::Ausente))
        .filter_map(|d| d.file_id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn los_tipos_van_y_vuelven_por_su_nombre() {
        for t in [
            TipoDiferencia::FaltaEnDisco,
            TipoDiferencia::NoEnLista,
            TipoDiferencia::Tipo,
            TipoDiferencia::Contenido,
            TipoDiferencia::Ausente,
        ] {
            assert_eq!(TipoDiferencia::de_nombre(t.nombre()), Some(t));
            assert!(!t.texto().is_empty());
        }
        assert_eq!(TipoDiferencia::de_nombre("otra"), None);
    }

    #[test]
    fn correcta_solo_sin_nada_y_terminada() {
        let mut i = Informe::default();
        assert!(i.correcta());
        i.sin_leer.push(("a".into(), "en uso".into()));
        i.sin_preparar = 3;
        assert!(i.correcta(), "lo que no se pudo leer no es un fallo");
        i.cancelada = true;
        assert!(!i.correcta());
        i.cancelada = false;
        i.lista.push("x".into());
        assert!(!i.correcta());
    }

    #[test]
    fn afectados_cuenta_versiones_y_archivos() {
        let d = |f: u8, v: i64| VersionDanada {
            file_id: [f; 16],
            ruta: String::new(),
            version_id: v,
            numero: v,
            huella: [0; 32],
            motivo: String::new(),
        };
        let i = Informe {
            danadas: vec![d(1, 1), d(1, 2), d(2, 3)],
            ..Informe::default()
        };
        assert_eq!(i.afectados(), (3, 2));
    }
}
