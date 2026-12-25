//! Historial y diferencias (set F de la fase 1: HU-1.14, HU-1.15, HU-1.16; INTERFAZ V-03).
//!
//! - [`Nucleo::historial`]: las versiones de un archivo, de la más reciente a la más antigua,
//!   con los hechos del registro que no son versiones (V-03.a). Las cifras de líneas que
//!   falten se calculan aquí, fuera de la cola, con 200 ms por versión (ARQ 6.3), y se
//!   guardan con [`Cola::anotar_cifras`](atmosphere_core::cola::Cola::anotar_cifras).
//! - [`Nucleo::comparar`]: dos versiones lado a lado (texto) o la tabla de datos (documentos,
//!   multimedia, textos de más de 5 MB o en una codificación que no se reconoce) (V-03.b).
//! - [`Nucleo::copia_de_version`] y [`Nucleo::guardar_version`]: «Abrir esta versión» (una
//!   copia temporal de solo lectura) y «Guardar una copia…».
//!
//! Todo lee el almacén con [`Almacen::para_leer`], sin parar el escritor del espacio.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use atmosphere_core::actividad::{DESHECHA, DE_LA_PAPELERA, FUERA, FUERA_SIN_COPIA};
use atmosphere_core::almacen::{self, Almacen};
use atmosphere_core::cola::SOBRESCRITA;
use atmosphere_core::diferencias::{self, Tipo};
use atmosphere_core::espacio::{Lector, VersionHistorial};
use serde::Serialize;

use super::espacios::{hex, id, proteccion};
use super::{texto, Nucleo, Resultado};

/// Tiempo máximo para las cifras de una versión (ARQ 6.3).
pub const LIMITE_CIFRAS: Duration = Duration::from_millis(200);
/// Tiempo máximo para todas las cifras que falten al abrir un historial: las que no dé
/// tiempo a calcular se calculan la siguiente vez.
const PRESUPUESTO_CIFRAS: Duration = Duration::from_secs(1);
/// Tiempo máximo para emparejar las líneas al comparar (pasado, la comparación sigue siendo
/// correcta, pero puede no ser la mínima).
pub const LIMITE_COMPARAR: Duration = Duration::from_secs(2);
/// Carpeta, dentro de la de datos de la app, de las copias de «Abrir esta versión».
pub const CARPETA_ABIERTAS: &str = "versiones-abiertas";
/// Las copias abiertas se borran al arrancar pasado este tiempo.
const VIDA_ABIERTAS: Duration = Duration::from_secs(24 * 3600);

// ── Lo que recibe la ventana ────────────────────────────────────────────────────────────

/// El historial de un archivo (V-03.a).
#[derive(Debug, Clone, Serialize)]
pub struct HistorialVista {
    /// Identificador (hexadecimal).
    pub id: String,
    /// Nombre actual.
    pub nombre: String,
    /// «Texto», «Documento» o «Multimedia o comprimido».
    pub tipo: &'static str,
    /// Carpeta donde está, desde la carpeta compartida («Proyectos › capítulos»).
    pub ruta: String,
    /// «Cómo se protege» (V-03-E01, V-02-E06).
    pub proteccion: &'static str,
    /// Versiones de documento con contenido que se conservan (`space.binary_versions_kept`;
    /// 0 = todas).
    pub conserva: u64,
    /// Las versiones, la más reciente primero (V-03-E02).
    pub versiones: Vec<VersionVista>,
    /// Los hechos que no son versiones, el más reciente primero (V-03-E03).
    pub eventos: Vec<EventoVista>,
    /// Si no tiene historial, por qué (estado «Archivo sin historial»).
    pub sin_historial: Option<String>,
}

/// Una versión (V-03-E02).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VersionVista {
    /// v1, v2…
    pub numero: i64,
    /// Cuándo se guardó.
    pub fecha_ms: i64,
    /// Tamaño.
    pub tamano: u64,
    /// «versión inicial», «desde Atmosphere», «fuera de Atmosphere», «restaurada de la vN»…
    pub origen: String,
    /// Si su contenido se puede abrir (V-03-E07).
    pub conservada: bool,
    /// Si no se conserva, por qué: `purgada` (más de las que se conservan de un documento,
    /// `D-59`) o `sobrescrita` (un programa escribió encima del archivo, V-03-E07).
    pub perdida: Option<&'static str>,
    /// Líneas añadidas y quitadas respecto a la anterior (solo texto, si se pudieron calcular).
    pub mas: Option<u64>,
    /// Líneas quitadas.
    pub menos: Option<u64>,
    /// Si es la actual (V-03-E04).
    pub actual: bool,
    /// Si se puede comparar línea a línea (texto de hasta 5 MB).
    pub texto: bool,
    /// Huella abreviada (12 cifras).
    pub huella: Option<String>,
    /// Si la última comprobación de la carpeta encontró que no se puede recuperar, por qué
    /// (A-39, HU-1.42): no se puede abrir, comparar ni restaurar.
    pub danada: Option<String>,
}

/// Un hecho del registro (V-03-E03).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EventoVista {
    /// Cuándo.
    pub fecha_ms: i64,
    /// En palabras.
    pub texto: String,
}

/// Un lado de la comparación.
#[derive(Debug, Clone, Serialize)]
pub struct LadoVista {
    /// Número de versión.
    pub numero: i64,
    /// Fecha.
    pub fecha_ms: i64,
    /// Tamaño.
    pub tamano: u64,
    /// Origen en palabras.
    pub origen: String,
    /// Huella abreviada.
    pub huella: Option<String>,
    /// Si es la actual.
    pub actual: bool,
    /// Codificación («UTF-8», «UTF-16 LE»…), en las de texto.
    pub codificacion: Option<&'static str>,
    /// Finales de línea («CRLF», «LF», «mixtos»…), en las de texto.
    pub finales: Option<&'static str>,
}

/// Un lado de una fila: número de línea y la línea en trozos (`[cambiado, texto]`).
pub type LineaVista = (usize, Vec<(bool, String)>);

/// Una fila lado a lado (V-03-E11). `t`: `=` igual, `-` quitada, `+` añadida, `~` cambiada.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FilaVista {
    /// Qué le pasó.
    pub t: &'static str,
    /// Izquierda.
    pub i: Option<LineaVista>,
    /// Derecha.
    pub d: Option<LineaVista>,
}

/// Dos versiones comparadas (V-03.b).
#[derive(Debug, Clone, Serialize)]
pub struct ComparacionVista {
    /// Nombre del archivo.
    pub nombre: String,
    /// La de la izquierda.
    pub izquierda: LadoVista,
    /// La de la derecha.
    pub derecha: LadoVista,
    /// `texto` (filas lado a lado) o `datos` (tabla de V-03-E13).
    pub modo: &'static str,
    /// En `datos`, por qué no se compara por dentro.
    pub motivo: Option<String>,
    /// Las filas (solo en `texto`).
    pub filas: Vec<FilaVista>,
    /// Índice de la primera fila de cada cambio (V-03-E09).
    pub cambios: Vec<usize>,
    /// Líneas añadidas.
    pub anadidas: u64,
    /// Líneas quitadas.
    pub quitadas: u64,
    /// «Solo cambian los finales de línea (CRLF → LF).» si es el caso (V-03-E12).
    pub solo_finales: Option<String>,
    /// Iguales del todo.
    pub identicas: bool,
    /// Se acabó el tiempo y la comparación puede no ser la mínima.
    pub aproximada: bool,
}

// ── Palabras ────────────────────────────────────────────────────────────────────────────

/// V-03-E02, columna Origen.
fn origen(v: &VersionHistorial) -> String {
    if let Some(n) = v.restaurada_de {
        return format!("restaurada de la v{n}");
    }
    if v.numero == 1 {
        return "versión inicial".into();
    }
    match v.origen.as_str() {
        "interfaz" => "desde Atmosphere".into(),
        "disco" => "fuera de Atmosphere".into(),
        "miembro" => "desde otro equipo".into(),
        "restauracion" => "restaurada".into(),
        otro => otro.into(),
    }
}

/// V-03-E03: un hecho del registro en palabras. `None` si ya lo cuenta una versión (restaurar
/// una versión deja la suya, «restaurada de la v3»).
fn evento(accion: &str, detalle: Option<&str>, conserva: u64) -> Option<String> {
    let detalle = detalle.unwrap_or("");
    Some(match accion {
        "purgar" if detalle.ends_with(&format!(", {SOBRESCRITA})")) => {
            let v = numero_de_purga(detalle).map_or(String::new(), |n| format!("la v{n}"));
            format!(
                "Contenido de {v} no conservado: se cambió fuera de Atmosphere sin copia previa"
            )
        }
        "purgar" => {
            let v = numero_de_purga(detalle).map_or(String::new(), |n| format!("la v{n}"));
            let cuantas = if conserva == 0 {
                String::new()
            } else {
                format!(" (de cada documento se guardan las {conserva} últimas)")
            };
            format!("Contenido de {v} no conservado{cuantas}")
        }
        "retirar" => "Dejó de tener historial por una regla de la carpeta".into(),
        "restaurar" if detalle.contains(" → v") => return None,
        "restaurar" if detalle.contains(&format!(" ({DE_LA_PAPELERA}")) => {
            "Restaurado de la papelera".into()
        }
        "restaurar" => "Volvió a la lista al quitar una regla".into(),
        // «antes → después» (HU-1.22): en la misma carpeta, un renombrado.
        "mover" => match detalle.split_once(atmosphere_core::actividad::FLECHA) {
            Some((antes, despues)) => {
                let carpeta = |r: &str| r.rsplit_once('/').map_or("", |(c, _)| c).to_string();
                let nombre = |r: &str| r.rsplit('/').next().unwrap_or(r).to_string();
                if carpeta(antes) == carpeta(despues) {
                    format!("Renombrado de «{}» a «{}»", nombre(antes), nombre(despues))
                } else {
                    let donde = |c: String| {
                        if c.is_empty() {
                            "la carpeta compartida".to_string()
                        } else {
                            format!("«{c}»")
                        }
                    };
                    format!(
                        "Movido de {} a {}",
                        donde(carpeta(antes)),
                        donde(carpeta(despues))
                    )
                }
            }
            None => format!("Movido o renombrado: «{detalle}»"),
        },
        "borrar" if detalle.ends_with(&format!(" ({FUERA_SIN_COPIA})")) => {
            "Eliminado fuera de Atmosphere: no se puede recuperar desde la papelera".into()
        }
        "borrar" if detalle.ends_with(&format!(" ({FUERA})")) => {
            "Eliminado fuera de Atmosphere (está en la papelera)".into()
        }
        "borrar" if detalle.ends_with(&format!(" ({DESHECHA})")) => return None,
        "borrar" => "Enviado a la papelera".into(),
        "proteger" => "Protegido".into(),
        "desproteger" => "Se le quitó la protección".into(),
        otro => otro.into(),
    })
}

/// El número de versión de una entrada «purgar» del registro («ruta (vN)»).
fn numero_de_purga(detalle: &str) -> Option<i64> {
    detalle
        .rsplit_once(" (v")
        .and_then(|(_, n)| n.strip_suffix(')'))
        .map(|n| n.split_once(", ").map_or(n, |(x, _)| x))
        .and_then(|n| n.parse().ok())
}

fn abreviada(h: Option<[u8; 32]>) -> Option<String> {
    h.map(|h| almacen::hex(&h)[..12].to_string())
}

/// El tipo en palabras, por la categoría (un sospechoso se guarda como documento).
fn tipo(categoria: Option<&str>) -> &'static str {
    match categoria {
        Some("texto") => "Texto",
        Some("asset") => "Multimedia o comprimido",
        _ => "Documento",
    }
}

/// «informe (v3).md» o «informe (v3, solo lectura).md».
pub fn nombre_de_version(nombre: &str, numero: i64, solo_lectura: bool) -> String {
    let marca = if solo_lectura {
        format!("v{numero}, solo lectura")
    } else {
        format!("v{numero}")
    };
    // La extensión es lo que va tras el último punto, salvo que el punto sea el primero
    // (`.gitignore` no tiene extensión).
    match nombre.rfind('.') {
        Some(i) if i > 0 => format!("{} ({marca}){}", &nombre[..i], &nombre[i..]),
        _ => format!("{nombre} ({marca})"),
    }
}

// ── Lo que hace el núcleo ───────────────────────────────────────────────────────────────

/// Una versión localizada: el archivo, su espacio y la versión pedida.
struct Localizada {
    interna: PathBuf,
    nombre: String,
    version: VersionHistorial,
}

impl Nucleo {
    /// V-03.a: el historial de un archivo (HU-1.14, HU-1.16).
    ///
    /// # Errors
    ///
    /// Si la carpeta compartida no está disponible o el archivo ya no existe.
    pub fn historial(&self, espacio_id: &str, id_elemento: &str) -> Resultado<HistorialVista> {
        let a = self.abierto(espacio_id)?;
        let interna = a
            .interna()
            .ok_or_else(|| "La carpeta compartida no está disponible.".to_string())?
            .to_path_buf();
        let fid = id(id_elemento)?;
        let l = Lector::abrir(&interna).map_err(texto)?;
        // También de lo que está en la papelera (V-04 «Ver historial», set K).
        let d = l
            .detalle_incluso_en_papelera(&fid)
            .map_err(texto)?
            .ok_or_else(|| "Ese archivo ya no existe.".to_string())?;
        if d.carpeta {
            return Err("Las carpetas no tienen historial de versiones.".into());
        }
        let umbral = l.umbral_texto().map_err(texto)?;
        let conserva: i64 = l
            .conexion()
            .query_row("SELECT binary_versions_kept FROM space", [], |f| f.get(0))
            .map_err(texto)?;
        let conserva = u64::try_from(conserva).unwrap_or(0);
        let mut versiones = l.versiones(&fid).map_err(texto)?;
        let comprobacion = self.ultima_coherencia(&a.space_id());
        let nuevas = completar_cifras(&interna, &mut versiones, umbral);
        if !nuevas.is_empty() {
            // Es un dato derivado: si no se puede guardar, se vuelve a calcular otra vez.
            if let Ok(cola) = self.id_del_equipo().and_then(|e| a.cola(e)) {
                let _ = cola.anotar_cifras(nuevas);
            }
        }
        // La carpeta donde está (o estaba, si está en la papelera), sin el propio archivo.
        let ruta = atmosphere_core::papelera::ruta_completa(l.conexion(), &fid)
            .map_err(texto)?
            .unwrap_or_default();
        let mut tramos: Vec<&str> = vec![a.nombre()];
        if let Some((carpeta, _)) = ruta.rsplit_once('/') {
            tramos.extend(carpeta.split('/'));
        }
        let categoria = d.categoria.as_deref();
        let sin_historial = if categoria == Some("asset") {
            Some(format!(
                "«{}» no tiene historial de versiones porque es un archivo multimedia o comprimido.",
                d.nombre
            ))
        } else if versiones.is_empty() {
            Some(format!(
                "«{}» no tiene historial de versiones porque lo indica una regla de la carpeta.",
                d.nombre
            ))
        } else {
            None
        };
        let hechos = l.eventos(&fid).map_err(texto)?;
        // Las purgadas, por lo que dice su entrada del registro («ruta (vN)»); las de
        // «ruta (vN, sobrescrita)» se perdieron al escribir encima (set H, D-81).
        let sobrescrita = format!(", {SOBRESCRITA})");
        let purgadas: Vec<i64> = hechos
            .iter()
            .filter(|e| e.accion == "purgar")
            .filter_map(|e| e.detalle.as_deref())
            .filter(|d| !d.ends_with(&sobrescrita))
            .filter_map(numero_de_purga)
            .collect();
        let eventos = hechos
            .into_iter()
            .filter_map(|e| {
                Some(EventoVista {
                    fecha_ms: e.fecha_ms,
                    texto: evento(&e.accion, e.detalle.as_deref(), conserva)?,
                })
            })
            .collect();
        Ok(HistorialVista {
            id: hex(&fid),
            proteccion: proteccion(
                categoria,
                d.storage.as_deref(),
                d.estado.as_deref(),
                d.tamano.unwrap_or(0),
            ),
            nombre: d.nombre,
            tipo: tipo(categoria),
            ruta: tramos.join(" › "),
            conserva,
            versiones: versiones
                .iter()
                .map(|v| VersionVista {
                    numero: v.numero,
                    fecha_ms: v.fecha_ms,
                    tamano: v.tamano,
                    origen: origen(v),
                    conservada: v.conservada,
                    perdida: match (v.conservada, purgadas.contains(&v.numero)) {
                        (true, _) => None,
                        (false, true) => Some("purgada"),
                        (false, false) => Some("sobrescrita"),
                    },
                    mas: v.lineas.map(|x| x.0),
                    menos: v.lineas.map(|x| x.1),
                    actual: v.actual,
                    texto: v.categoria == "texto" && v.tamano <= umbral,
                    huella: abreviada(v.huella),
                    danada: comprobacion
                        .as_ref()
                        .and_then(|c| c.danada(v.version_id))
                        .map(str::to_string),
                })
                .collect(),
            eventos,
            sin_historial,
        })
    }

    /// Busca la versión `numero` de un archivo.
    fn localizar(&self, espacio_id: &str, id_elemento: &str, numero: i64) -> Resultado<Localizada> {
        let a = self.abierto(espacio_id)?;
        let interna = a
            .interna()
            .ok_or_else(|| "La carpeta compartida no está disponible.".to_string())?
            .to_path_buf();
        let fid = id(id_elemento)?;
        let l = Lector::abrir(&interna).map_err(texto)?;
        let nombre = l
            .detalle_incluso_en_papelera(&fid)
            .map_err(texto)?
            .ok_or_else(|| "Ese archivo ya no existe.".to_string())?
            .nombre;
        let version = l
            .versiones(&fid)
            .map_err(texto)?
            .into_iter()
            .find(|v| v.numero == numero)
            .ok_or_else(|| format!("La v{numero} no existe."))?;
        Ok(Localizada {
            interna,
            nombre,
            version,
        })
    }

    /// El contenido de una versión, o el mensaje de V-03 si no se puede recuperar.
    fn contenido(loc: &Localizada) -> Resultado<Vec<u8>> {
        let v = &loc.version;
        let (true, Some(h)) = (v.conservada, v.huella) else {
            return Err(format!(
                "El contenido de la v{} no se conserva. Queda constancia de su tamaño, su fecha \
                 y su huella.",
                v.numero
            ));
        };
        Almacen::para_leer(&loc.interna)
            .and_then(|mut lect| lect.contenido(&h, &v.guardado))
            .map_err(|_| no_recuperable(v.numero))
    }

    /// V-03.b: compara dos versiones (HU-1.15; HU-1.16 para documentos).
    ///
    /// # Errors
    ///
    /// Si alguna no existe o no se puede recuperar.
    pub fn comparar(
        &self,
        espacio_id: &str,
        id_elemento: &str,
        izquierda: i64,
        derecha: i64,
    ) -> Resultado<ComparacionVista> {
        let li = self.localizar(espacio_id, id_elemento, izquierda)?;
        let ld = self.localizar(espacio_id, id_elemento, derecha)?;
        let umbral = Lector::abrir(&li.interna)
            .and_then(|l| l.umbral_texto())
            .map_err(texto)?;
        let lado = |v: &VersionHistorial| LadoVista {
            numero: v.numero,
            fecha_ms: v.fecha_ms,
            tamano: v.tamano,
            origen: origen(v),
            huella: abreviada(v.huella),
            actual: v.actual,
            codificacion: None,
            finales: None,
        };
        let mut vista = ComparacionVista {
            nombre: li.nombre.clone(),
            izquierda: lado(&li.version),
            derecha: lado(&ld.version),
            modo: "datos",
            motivo: None,
            filas: Vec::new(),
            cambios: Vec::new(),
            anadidas: 0,
            quitadas: 0,
            solo_finales: None,
            identicas: li.version.huella.is_some() && li.version.huella == ld.version.huella,
            aproximada: false,
        };
        let es_texto = |v: &VersionHistorial| v.categoria == "texto";
        if !es_texto(&li.version) || !es_texto(&ld.version) {
            vista.motivo = Some(
                "Este tipo de archivo no se puede comparar por dentro. Ábrelos para ver la \
                 diferencia."
                    .into(),
            );
            return Ok(vista);
        }
        if li.version.tamano > umbral || ld.version.tamano > umbral {
            vista.motivo = Some(texto_no_linea_a_linea());
            return Ok(vista);
        }
        let a = Self::contenido(&li)?;
        let b = Self::contenido(&ld)?;
        let Ok(c) = diferencias::comparar(&a, &b, LIMITE_COMPARAR) else {
            vista.motivo = Some(texto_no_linea_a_linea());
            return Ok(vista);
        };
        vista.modo = "texto";
        vista.izquierda.codificacion = Some(c.izquierda.0);
        vista.izquierda.finales = Some(c.izquierda.1);
        vista.derecha.codificacion = Some(c.derecha.0);
        vista.derecha.finales = Some(c.derecha.1);
        if c.solo_finales {
            vista.solo_finales = Some(if c.izquierda.1 == c.derecha.1 {
                format!(
                    "Solo cambia la codificación ({} → {}).",
                    c.izquierda.0, c.derecha.0
                )
            } else {
                format!(
                    "Solo cambian los finales de línea ({} → {}).",
                    c.izquierda.1, c.derecha.1
                )
            });
        }
        vista.identicas = c.identicas;
        vista.aproximada = c.aproximada;
        vista.anadidas = c.anadidas;
        vista.quitadas = c.quitadas;
        vista.cambios = c.cambios;
        vista.filas = c
            .filas
            .into_iter()
            .map(|f| FilaVista {
                t: match f.tipo {
                    Tipo::Igual => "=",
                    Tipo::Quitada => "-",
                    Tipo::Anadida => "+",
                    Tipo::Modificada => "~",
                },
                i: f.izquierda.map(|l| (l.numero, l.trozos)),
                d: f.derecha.map(|l| (l.numero, l.trozos)),
            })
            .collect();
        Ok(vista)
    }

    /// «Abrir esta versión»: escribe una copia de solo lectura en la carpeta de datos de la
    /// app (`versiones-abiertas\`), con el nombre «informe (v3, solo lectura).docx», y
    /// devuelve su ruta. La abre con su programa quien llama (el Explorador, en `lib.rs`).
    ///
    /// # Errors
    ///
    /// Si la versión no se conserva o no se puede escribir la copia.
    pub fn copia_de_version(
        &self,
        espacio_id: &str,
        id_elemento: &str,
        numero: i64,
    ) -> Resultado<PathBuf> {
        let loc = self.localizar(espacio_id, id_elemento, numero)?;
        let datos = Self::contenido(&loc)?;
        let ahora = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        // Una subcarpeta por copia: abrir dos veces la misma versión (con la primera aún
        // abierta en su programa) no choca.
        let dir = self.carpeta_abiertas().join(format!(
            "{espacio_id:.8}-{}-{ahora}",
            loc.version.version_id
        ));
        std::fs::create_dir_all(&dir).map_err(|e| format!("No se pudo preparar la copia: {e}"))?;
        let ruta = dir.join(nombre_de_version(&loc.nombre, numero, true));
        std::fs::write(&ruta, &datos).map_err(|e| format!("No se pudo preparar la copia: {e}"))?;
        let mut permisos = std::fs::metadata(&ruta)
            .map_err(|e| format!("No se pudo preparar la copia: {e}"))?
            .permissions();
        permisos.set_readonly(true);
        std::fs::set_permissions(&ruta, permisos)
            .map_err(|e| format!("No se pudo marcar la copia como de solo lectura: {e}"))?;
        Ok(ruta)
    }

    /// El nombre que se propone en «Guardar una copia…»: «informe (v3).md».
    ///
    /// # Errors
    ///
    /// Si la versión no existe.
    pub fn nombre_para_guardar(
        &self,
        espacio_id: &str,
        id_elemento: &str,
        numero: i64,
    ) -> Resultado<String> {
        let loc = self.localizar(espacio_id, id_elemento, numero)?;
        Ok(nombre_de_version(&loc.nombre, numero, false))
    }

    /// «Guardar una copia…»: escribe la versión en `destino` (elegido en el diálogo de
    /// Windows, que ya preguntó si se sustituye). Escribe primero un temporal al lado y lo
    /// renombra encima, para no dejar una copia a medias.
    ///
    /// # Errors
    ///
    /// Si la versión no se conserva o no se puede escribir.
    pub fn guardar_version(
        &self,
        espacio_id: &str,
        id_elemento: &str,
        numero: i64,
        destino: &Path,
    ) -> Resultado<()> {
        let loc = self.localizar(espacio_id, id_elemento, numero)?;
        let datos = Self::contenido(&loc)?;
        let nombre = destino
            .file_name()
            .ok_or_else(|| "Ese destino no es un archivo.".to_string())?
            .to_string_lossy()
            .into_owned();
        let tmp = destino.with_file_name(format!("~{nombre}.atm-tmp"));
        let fallo = |e: std::io::Error| format!("No se pudo guardar la copia: {e}");
        std::fs::write(&tmp, &datos).map_err(fallo)?;
        if let Err(e) = std::fs::rename(&tmp, destino) {
            let _ = std::fs::remove_file(&tmp);
            return Err(fallo(e));
        }
        Ok(())
    }

    /// Donde van las copias de «Abrir esta versión».
    pub fn carpeta_abiertas(&self) -> PathBuf {
        self.carpeta.join(CARPETA_ABIERTAS)
    }

    /// Borra las copias de «Abrir esta versión» de hace más de un día (al arrancar). Las que
    /// sigan abiertas en su programa se quedan para la próxima vez.
    pub(super) fn limpiar_abiertas(&self) {
        let Ok(lista) = std::fs::read_dir(self.carpeta_abiertas()) else {
            return;
        };
        for e in lista.flatten() {
            let vieja = e
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.elapsed().ok())
                .is_some_and(|d| d > VIDA_ABIERTAS);
            if vieja {
                borrar_copia(&e.path());
            }
        }
    }
}

/// Borra una subcarpeta de copias, quitando antes la marca de solo lectura.
fn borrar_copia(dir: &Path) {
    if let Ok(lista) = std::fs::read_dir(dir) {
        for f in lista.flatten() {
            if let Ok(m) = f.metadata() {
                let mut p = m.permissions();
                #[allow(clippy::permissions_set_readonly_false)] // solo para borrarla
                p.set_readonly(false);
                let _ = std::fs::set_permissions(f.path(), p);
            }
        }
    }
    let _ = std::fs::remove_dir_all(dir);
}

fn no_recuperable(numero: i64) -> String {
    format!(
        "No se ha podido recuperar la v{numero}: el historial está dañado en esa parte. Las \
         demás versiones no se ven afectadas."
    )
}

fn texto_no_linea_a_linea() -> String {
    "No se puede comparar línea a línea: el archivo es demasiado grande o su codificación no se \
     reconoce."
        .into()
}

/// Calcula las cifras de líneas que falten (texto, las dos versiones conservadas y de hasta
/// `umbral`), con 200 ms cada una y un segundo en total. Las pone en `versiones` y devuelve
/// las nuevas para guardarlas.
fn completar_cifras(
    interna: &Path,
    versiones: &mut [VersionHistorial],
    umbral: u64,
) -> Vec<(i64, u64, u64)> {
    let empezo = Instant::now();
    let mut nuevas = Vec::new();
    let mut lectura = None;
    // De la más reciente a la más antigua: la anterior de `i` es `i + 1`.
    for i in 0..versiones.len().saturating_sub(1) {
        if empezo.elapsed() > PRESUPUESTO_CIFRAS {
            break;
        }
        let (v, ant) = (&versiones[i], &versiones[i + 1]);
        let sirve = |x: &VersionHistorial| {
            x.categoria == "texto" && x.conservada && x.tamano <= umbral && x.huella.is_some()
        };
        if v.lineas.is_some() || !sirve(v) || !sirve(ant) {
            continue;
        }
        if lectura.is_none() {
            match Almacen::para_leer(interna) {
                Ok(l) => lectura = Some(l),
                Err(_) => break,
            }
        }
        let Some(lect) = lectura.as_mut() else { break };
        let (Some(hv), Some(ha)) = (v.huella, ant.huella) else {
            continue;
        };
        let (Ok(b), Ok(a)) = (
            lect.contenido(&hv, &v.guardado),
            lect.contenido(&ha, &ant.guardado),
        ) else {
            continue;
        };
        if let Some((mas, menos)) = diferencias::cifras(&a, &b, LIMITE_CIFRAS) {
            nuevas.push((v.version_id, mas, menos));
            versiones[i].lineas = Some((mas, menos));
        }
    }
    nuevas
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nombres_de_las_copias() {
        assert_eq!(nombre_de_version("informe.md", 3, false), "informe (v3).md");
        assert_eq!(
            nombre_de_version("informe.final.docx", 12, true),
            "informe.final (v12, solo lectura).docx"
        );
        assert_eq!(nombre_de_version(".gitignore", 2, false), ".gitignore (v2)");
        assert_eq!(
            nombre_de_version("LEEME", 1, true),
            "LEEME (v1, solo lectura)"
        );
    }

    #[test]
    fn eventos_en_palabras() {
        assert_eq!(
            evento("purgar", Some("docs/informe.docx (v3)"), 10).as_deref(),
            Some("Contenido de la v3 no conservado (de cada documento se guardan las 10 últimas)")
        );
        assert_eq!(
            evento("borrar", None, 10).as_deref(),
            Some("Enviado a la papelera")
        );
        assert_eq!(evento("restaurar", Some("a.md (v3 → v6)"), 10), None);
        assert_eq!(
            evento("restaurar", Some("docs/a.md (de la papelera)"), 10).as_deref(),
            Some("Restaurado de la papelera")
        );
        assert_eq!(
            evento("borrar", Some("docs/a.md (fuera de Atmosphere)"), 10).as_deref(),
            Some("Eliminado fuera de Atmosphere (está en la papelera)")
        );
        assert_eq!(
            evento("borrar", Some("v.jpg (fuera de Atmosphere, sin copia)"), 10).as_deref(),
            Some("Eliminado fuera de Atmosphere: no se puede recuperar desde la papelera")
        );
        assert_eq!(
            evento("mover", Some("docs/borrador.md → docs/informe.md"), 10).as_deref(),
            Some("Renombrado de «borrador.md» a «informe.md»")
        );
        assert_eq!(
            evento(
                "mover",
                Some("docs/informe.md → archivo/2026/informe.md"),
                10
            )
            .as_deref(),
            Some("Movido de «docs» a «archivo/2026»")
        );
        assert_eq!(
            evento("mover", Some("informe.md → docs/informe.md"), 10).as_deref(),
            Some("Movido de la carpeta compartida a «docs»")
        );
        assert_eq!(
            evento("purgar", Some("datos/grande.csv (v1, sobrescrita)"), 10).as_deref(),
            Some(
                "Contenido de la v1 no conservado: se cambió fuera de Atmosphere sin copia previa"
            )
        );
    }
}
