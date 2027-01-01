//! El marco de la ventana (HU-1.46; V-15, `D-95`): la barra de estado, los indicadores de
//! arriba y lo que hay que decir.
//!
//! - [`marco`] resume lo que ya sabe la ventana de cada carpeta compartida: la tarea en curso
//!   más importante, cuántas hay, cuánto espera en Aprobaciones y lo que queda libre en el
//!   disco. No pregunta nada más al disco.
//! - [`Nucleo::versiones_de_abiertos`]: «Guardada la versión 8 de informe.md», solo de lo que
//!   se abrió desde Atmosphere (`D-95`).
//! - [`Nucleo::novedades`]: lo que merece una notificación del sistema si la ventana no está
//!   delante (V-15-E07): el freno de seguridad, algo borrado que no se puede recuperar y la
//!   falta de espacio. Cada cosa, una vez.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::Mutex;

use atmosphere_core::db::rusqlite::{params, OptionalExtension};
use atmosphere_core::espacio::Lector;
use serde::Serialize;

use super::espacios::{hex, id, tamano_legible, InfoEspacio};
use super::vigilancia::AvisoSinRecuperar;
use super::Nucleo;

/// Con menos cambios que estos en marcha no se cuenta el avance.
const TANDA_GRANDE: u64 = 500;

/// Algo que está haciendo la app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TareaMarco {
    /// Carpeta compartida.
    pub espacio: String,
    /// En palabras: «Preparando «Fotos»: 45 %».
    pub texto: String,
    /// El avance, si se sabe.
    pub porcentaje: Option<u64>,
}

/// El disco de la carpeta abierta (V-15-E03).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiscoMarco {
    /// «F:»; vacío donde los discos no tienen letra.
    pub nombre: String,
    /// Bytes libres.
    pub libre: u64,
    /// Por debajo de la reserva.
    pub poco: bool,
}

/// Lo que se ve alrededor de cualquier vista.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Marco {
    /// La tarea en curso más importante.
    pub tarea: Option<TareaMarco>,
    /// Cuántas hay en curso (el número de «Tareas»).
    pub en_curso: u64,
    /// Cuántas cosas esperan una decisión (el número de «Aprobaciones»).
    pub aprobaciones: u64,
    /// El disco de la carpeta abierta; sin ninguna, el que menos espacio tiene.
    pub disco: Option<DiscoMarco>,
}

/// Lo que la ventana pregunta cada poco, de una vez.
#[derive(Debug, Clone, Serialize)]
pub struct AlDia {
    /// Las carpetas compartidas.
    pub espacios: Vec<InfoEspacio>,
    /// El marco.
    pub marco: Marco,
    /// Versiones nuevas de lo que se abrió desde la app.
    pub versiones: Vec<VersionGuardada>,
    /// Lo que desharía `Ctrl+Z`.
    pub deshacer: Option<super::PorDeshacer>,
}

/// Una versión nueva de un archivo que se abrió desde Atmosphere.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VersionGuardada {
    /// Carpeta compartida.
    pub espacio: String,
    /// Archivo.
    pub id: String,
    /// Su nombre de ahora.
    pub nombre: String,
    /// El número de la versión.
    pub version: i64,
    /// Si se guardó su contenido (falta de espacio, o sin historial).
    pub conservada: bool,
}

/// Algo que contar aunque la ventana no esté delante.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Novedad {
    /// `freno`, `irrecuperable` o `poco_espacio`.
    pub tipo: &'static str,
    /// Carpeta compartida.
    pub espacio: String,
    /// Primera línea.
    pub titulo: String,
    /// El resto.
    pub texto: String,
}

/// Lo que se abrió desde la app: la última versión que se ha contado de cada archivo.
#[derive(Debug, Default)]
pub(super) struct Abiertos(Mutex<HashMap<(String, String), DeUno>>);

#[derive(Debug, Clone, Copy)]
struct DeUno {
    version: i64,
    /// [`atmosphere_core::cola::Cola::marca`] la última vez que se miró.
    marca: Option<u64>,
}

/// Lo ya contado de cada carpeta.
#[derive(Debug, Default)]
pub(super) struct Contadas(Mutex<HashMap<[u8; 16], DeCarpeta>>);

#[derive(Debug, Default, Clone)]
struct DeCarpeta {
    /// `None` hasta mirarlo por primera vez: lo de antes de abrir la app no es nuevo.
    freno: Option<i64>,
    marca: Option<u64>,
    a15: u64,
    sin_espacio: bool,
}

fn por_ciento(hechos: u64, total: u64) -> Option<u64> {
    (total > 0).then(|| (hechos.min(total) as u128 * 100 / total as u128) as u64)
}

/// 12.400, como lo escribe la ventana.
fn miles(n: u64) -> String {
    let s = n.to_string();
    // En español, cuatro cifras van seguidas.
    if s.len() < 5 {
        return s;
    }
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// Lo que está en curso en una carpeta, con lo importante que es (menos, más). Es lo mismo que
/// sale en «En curso» de Tareas (V-12).
fn tareas(e: &InfoEspacio) -> Vec<(u8, TareaMarco)> {
    let mut v = Vec::new();
    let n = &e.nombre;
    let mut pon = |orden: u8, texto: String, porcentaje: Option<u64>| {
        let texto = match porcentaje {
            Some(p) => format!("{texto}: {p} %"),
            None => texto,
        };
        v.push((
            orden,
            TareaMarco {
                espacio: e.id.clone(),
                texto,
                porcentaje,
            },
        ));
    };
    if e.anadir.en_curso {
        let p = por_ciento(e.anadir.hechos, e.anadir.total);
        pon(0, format!("Añadiendo a «{n}»"), p);
    }
    if let Some((hechos, total)) = e.freno.restaurando {
        let p = por_ciento(hechos, total);
        pon(1, format!("Restaurando lo eliminado en «{n}»"), p);
    }
    if e.estado == "leyendo" {
        let t = format!("Leyendo «{n}»: {} elementos", miles(e.leidos));
        pon(2, t, None);
    } else if let Some(p) = e.preparar.as_ref().filter(|p| !p.terminada) {
        if e.estado == "en_pausa" {
            // En pausa no avanza: detrás de lo que sí.
            pon(9, format!("Preparando «{n}»: en pausa"), None);
        } else {
            let c = por_ciento(p.hechos_bytes, p.total_bytes);
            pon(3, format!("Preparando «{n}»"), c);
        }
    }
    let vg = &e.vigilancia;
    if vg.pendientes > 0 {
        match vg.tanda.filter(|t| t.1 >= TANDA_GRANDE) {
            Some((hechos, total)) => pon(
                4,
                format!(
                    "Recogiendo los cambios de «{n}»: {} de {}",
                    miles(hechos),
                    miles(total)
                ),
                None,
            ),
            None => pon(8, format!("Guardando los cambios de «{n}»"), None),
        }
    }
    if e.coherencia.en_curso {
        let p = por_ciento(e.coherencia.leidos, e.coherencia.total);
        pon(5, format!("Comprobando «{n}»"), p);
    }
    if e.registro.comprobando {
        pon(6, format!("Comprobando el registro de «{n}»"), None);
    }
    if vg.arranque.as_ref().is_some_and(|a| a.ms_lectura.is_none()) {
        let t = format!("Mirando qué cambió en «{n}» con la app cerrada");
        pon(7, t, None);
    }
    if e.antivirus
        .as_ref()
        .is_some_and(|a| a.estado == "analizando")
    {
        pon(7, format!("Analizando «{n}» con el antivirus"), None);
    }
    v
}

/// La letra del disco de una ruta de Windows.
fn letra(ruta: &str) -> String {
    let b = ruta.as_bytes();
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        ruta[..2].to_ascii_uppercase()
    } else {
        String::new()
    }
}

/// Todo lo que está en marcha, en palabras (para preguntar antes de salir).
pub(super) fn en_marcha(espacios: &[InfoEspacio]) -> Vec<String> {
    let mut v: Vec<(u8, TareaMarco)> = espacios.iter().flat_map(tareas).collect();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1.texto).collect()
}

/// Resume las carpetas compartidas para el marco. `abierta`, la que se ve.
pub fn marco(espacios: &[InfoEspacio], abierta: Option<&str>) -> Marco {
    let mut en_curso: Vec<(u8, TareaMarco)> = espacios.iter().flat_map(tareas).collect();
    en_curso.sort_by_key(|x| x.0);
    let disco_de = |e: &InfoEspacio| {
        e.vigilancia.libre.map(|libre| DiscoMarco {
            nombre: letra(&e.ruta),
            libre,
            poco: e.vigilancia.sin_espacio,
        })
    };
    let disco = match abierta {
        Some(id) => espacios.iter().find(|e| e.id == id).and_then(disco_de),
        None => espacios.iter().filter_map(disco_de).min_by_key(|d| d.libre),
    };
    Marco {
        en_curso: en_curso.len() as u64,
        tarea: en_curso.into_iter().next().map(|x| x.1),
        aprobaciones: espacios.iter().map(|e| e.freno.pendientes).sum(),
        disco,
    }
}

fn ultima_version(l: &Lector, file_id: &[u8; 16]) -> Option<(String, i64, bool)> {
    l.conexion()
        .query_row(
            "SELECT e.name, v.version_no, v.storage <> 'none'
               FROM entries e JOIN versions v ON v.version_id = e.current_version_id
              WHERE e.file_id = ?1 AND e.deleted = 0",
            params![&file_id[..]],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()
        .ok()
        .flatten()
}

fn aviso_irrecuperable(nombre: &str, espacio: &str, nuevos: &[AvisoSinRecuperar]) -> Novedad {
    let archivos: u64 = nuevos.iter().map(|a| a.archivos).sum();
    let (titulo, texto) = match nuevos {
        [uno] if !uno.carpeta => (
            format!(
                "«{}» se ha eliminado fuera de Atmosphere",
                uno.ruta.rsplit('/').next().unwrap_or(&uno.ruta)
            ),
            "No se puede recuperar desde aquí. Búscalo en la papelera del equipo.",
        ),
        _ => (
            format!(
                "Archivos eliminados fuera de Atmosphere en «{nombre}»: {}",
                miles(archivos)
            ),
            "No se pueden recuperar desde aquí. Búscalos en la papelera del equipo.",
        ),
    };
    Novedad {
        tipo: "irrecuperable",
        espacio: espacio.to_string(),
        titulo,
        texto: texto.into(),
    }
}

impl Nucleo {
    /// Lo que la ventana pregunta cada poco. `abierta`, la carpeta compartida que se ve.
    pub fn al_dia(&self, abierta: Option<&str>) -> AlDia {
        let versiones = self.versiones_de_abiertos();
        let espacios = self.espacios();
        AlDia {
            marco: marco(&espacios, abierta),
            espacios,
            versiones,
            deshacer: self.por_deshacer(),
        }
    }

    /// Un archivo se ha abierto desde la app: se dirá cuándo se guarda una versión suya.
    pub(super) fn apuntar_abierto(&self, espacio: &str, archivo: &str) {
        let Ok(a) = self.abierto(espacio) else { return };
        let marca = a.marca();
        let version = a
            .interna()
            .and_then(|i| Lector::abrir(i).ok())
            .zip(id(archivo).ok())
            .and_then(|(l, f)| ultima_version(&l, &f))
            .map_or(0, |v| v.1);
        if let Ok(mut m) = self.abiertos_aqui.0.lock() {
            m.insert(
                (espacio.to_string(), archivo.to_string()),
                DeUno { version, marca },
            );
        }
    }

    /// Las versiones nuevas de lo que se abrió desde la app. Cada una, una vez; si hay varias
    /// seguidas del mismo archivo, la última.
    pub fn versiones_de_abiertos(&self) -> Vec<VersionGuardada> {
        let Ok(mut m) = self.abiertos_aqui.0.lock() else {
            return Vec::new();
        };
        let mut nuevas = Vec::new();
        let mut lectores: HashMap<String, Option<Lector>> = HashMap::new();
        for ((espacio, archivo), u) in m.iter_mut() {
            let Ok(a) = self.abierto(espacio) else {
                continue;
            };
            let marca = a.marca();
            if marca.is_none() || marca == u.marca {
                continue;
            }
            let l = lectores
                .entry(espacio.clone())
                .or_insert_with(|| a.interna().and_then(|i| Lector::abrir(i).ok()));
            let (Some(l), Ok(f)) = (l, id(archivo)) else {
                continue;
            };
            u.marca = marca;
            let Some((nombre, version, conservada)) = ultima_version(l, &f) else {
                continue;
            };
            if version > u.version {
                u.version = version;
                nuevas.push(VersionGuardada {
                    espacio: espacio.clone(),
                    id: archivo.clone(),
                    nombre,
                    version,
                    conservada,
                });
            }
        }
        nuevas.sort_by(|a, b| (&a.nombre, &a.id).cmp(&(&b.nombre, &b.id)));
        nuevas
    }

    /// Lo que ha pasado desde la última vez que se preguntó y merece decirse aunque la ventana
    /// no esté delante.
    pub fn novedades(&self) -> Vec<Novedad> {
        let Ok(mut contadas) = self.contadas.0.lock() else {
            return Vec::new();
        };
        let mut v = Vec::new();
        let mut discos: Vec<String> = Vec::new();
        for a in self.abiertos() {
            let Some(interna) = a.interna() else { continue };
            let de = contadas.entry(a.space_id()).or_default();
            let espacio = hex(&a.space_id());
            let nombre = a.nombre();
            // El freno (A-16): solo se lee si la cola ha hecho algo.
            let marca = a.marca();
            if de.freno.is_none() || marca != de.marca {
                if let Some((_, ultimo)) = Lector::abrir(interna)
                    .ok()
                    .and_then(|l| super::freno::Estado::pendientes(&l))
                {
                    de.marca = marca;
                    if de.freno.is_some_and(|visto| ultimo > visto) {
                        v.push(Novedad {
                            tipo: "freno",
                            espacio: espacio.clone(),
                            titulo: format!("Freno de seguridad en «{nombre}»"),
                            texto: "Se han eliminado o cambiado muchos archivos seguidos. \
                                    Revisa si es lo que querías."
                                .into(),
                        });
                    }
                    de.freno = Some(ultimo.max(de.freno.unwrap_or(0)));
                }
            }
            // Lo borrado que no se puede recuperar (A-15).
            let est = a.vigilancia();
            if let Ok(lista) = est.sin_recuperar.lock() {
                let ultimo = lista.last().map_or(0, |x| x.n);
                // Al volver a abrirse (un disco que vuelve) la cuenta empieza de cero.
                if ultimo < de.a15 {
                    de.a15 = 0;
                }
                let nuevos: Vec<_> = lista.iter().filter(|x| x.n > de.a15).cloned().collect();
                if !nuevos.is_empty() {
                    v.push(aviso_irrecuperable(nombre, &espacio, &nuevos));
                }
                de.a15 = ultimo;
            }
            // Poco espacio (A-11): una por disco.
            let falta = est.sin_espacio.load(Ordering::SeqCst);
            if falta && !de.sin_espacio {
                let disco = letra(&super::espacios::mostrar(a.raiz()));
                if !discos.contains(&disco) {
                    v.push(Novedad {
                        tipo: "poco_espacio",
                        espacio,
                        titulo: if disco.is_empty() {
                            "Queda poco espacio en el disco".into()
                        } else {
                            format!("Queda poco espacio en {disco}")
                        },
                        texto: format!(
                            "Quedan {} libres. Atmosphere no puede guardar versiones \
                             anteriores hasta que liberes espacio.",
                            tamano_legible(est.libre.load(Ordering::SeqCst))
                        ),
                    });
                    discos.push(disco);
                }
            }
            de.sin_espacio = falta;
        }
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hu146_letra_del_disco_y_numeros() {
        assert_eq!(letra(r"f:\Casa"), "F:");
        assert_eq!(letra("/home/ana/Casa"), "");
        assert_eq!(letra("ñ"), "");
        assert_eq!(miles(9_999), "9999");
        assert_eq!(miles(12_400), "12.400");
        assert_eq!(miles(1_234_567), "1.234.567");
        assert_eq!(por_ciento(1, 0), None);
        assert_eq!(por_ciento(u64::MAX, u64::MAX), Some(100));
        assert_eq!(por_ciento(45, 100), Some(45));
        assert_eq!(por_ciento(200, 100), Some(100));
    }

    #[test]
    fn hu146_lo_irrecuperable_dice_que_es() {
        let uno = |ruta: &str, carpeta, archivos| AvisoSinRecuperar {
            n: 1,
            ruta: ruta.into(),
            carpeta,
            archivos,
        };
        let a = aviso_irrecuperable("Fotos", "x", &[uno("2026/viaje.jpg", false, 1)]);
        assert_eq!(a.titulo, "«viaje.jpg» se ha eliminado fuera de Atmosphere");
        let b = aviso_irrecuperable(
            "Fotos",
            "x",
            &[uno("a.jpg", false, 1), uno("2025", true, 12_345)],
        );
        assert_eq!(
            b.titulo,
            "Archivos eliminados fuera de Atmosphere en «Fotos»: 12.346"
        );
    }
}
