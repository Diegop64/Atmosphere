//! Ver como estaba y comparar dos momentos (sets N y O de la fase 1: HU-1.33, HU-1.34,
//! HU-1.35; V-14, A-07, A-14; ARQ 6.8; `D-88`).
//!
//! La ventana pide un momento por su nº de cambio o por una hora ([`Cuando`]) y recibe la
//! carpeta tal como estaba, con lo que ha sido de cada cosa hoy. Desde ahí:
//!
//! - **Abrir** y **Guardar una copia…** sacan el contenido de entonces de donde esté: el
//!   historial, el archivo de hoy si es el mismo, u otro archivo idéntico (DUD-19).
//! - **Restaurar como estaba** un archivo es restaurar esa versión; si está en la papelera, sale
//!   de ella con ese contenido.
//! - **Restaurar una carpeta** la deja **aparte**, al lado de la de hoy y con la fecha en el
//!   nombre, con todo lo que se conserva de ese momento. No toca nada de lo que hay hoy:
//!   devolver una carpeta entera a una fecha es de la fase 5 (`D-55`).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use atmosphere_core::almacen::{Almacen, Lectura};
use atmosphere_core::comprobar::reserva;
use atmosphere_core::espacio::Lector;
use atmosphere_core::nombres;
use atmosphere_core::pasado::{self, Contenido, Diferencia, Elemento, Foto};
use atmosphere_platform::volumen;
use serde::{Deserialize, Serialize};

use super::anadir::{cabe, cuantos, lanzar_tanda, partir, unir};
use super::espacios::{hex, id, Tramo};
use super::historial::nombre_de_version;
use super::papelera::DiscoDeLaApp;
use super::{texto, Nucleo, Resultado};

/// Tramos de la línea de tiempo (V-14-E02).
const TRAMOS: u32 = 120;
/// Filas por página, como mucho.
const MAX_PAGINA: u64 = 1000;
/// Cuántos archivos que no se conservan se detallan (A-14).
const DETALLE_MAX: usize = 500;

/// Un momento: el nº de un cambio, o una hora (el último cambio hasta ella). Sin nada, hoy.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
pub struct Cuando {
    /// Nº de cambio.
    #[serde(default)]
    pub seq: Option<i64>,
    /// Hora (ms).
    #[serde(default)]
    pub ms: Option<i64>,
}

/// Un momento ya resuelto.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct MomentoVista {
    /// Nº de cambio.
    pub seq: i64,
    /// Cuándo se hizo ese cambio (ms).
    pub fecha_ms: i64,
    /// La hora que se eligió (o la del cambio, si se eligió por número).
    pub ms: i64,
}

/// La línea de tiempo de una carpeta compartida (V-14-E02).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LineaDelTiempoVista {
    /// Cuándo se creó (su primer cambio), y donde empieza la línea.
    pub creada_ms: i64,
    /// Donde acaba: ahora.
    pub ahora_ms: i64,
    /// El último nº de cambio.
    pub ultimo: i64,
    /// Cambios en cada tramo igual de tiempo.
    pub tramos: Vec<u64>,
}

/// Otro archivo igual, para abrirlo (HU-1.35).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CopiaVista {
    /// Identificador (hexadecimal).
    pub id: String,
    /// Su ruta de hoy.
    pub ruta: String,
}

/// Una fila de la carpeta en ese momento (V-14-E03).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FilaPasado {
    /// Identificador (hexadecimal).
    pub id: String,
    /// Su nombre entonces.
    pub nombre: String,
    /// Si es una carpeta.
    pub carpeta: bool,
    /// Nº de su versión entonces (archivos).
    pub version: Option<i64>,
    /// Tamaño entonces (archivos).
    pub tamano: Option<u64>,
    /// «Comparado con hoy» en palabras (V-14-E04).
    pub comparado: String,
    /// `igual`, `distinto`, `no_esta` o `no_conservado`.
    pub estado: &'static str,
    /// Si su contenido de entonces se puede abrir.
    pub conservado: bool,
    /// Si no se conserva pero hay un archivo idéntico, cuál.
    pub copia: Option<CopiaVista>,
    /// Si hoy se ve en la carpeta compartida.
    pub existe: bool,
    /// Si «Restaurar como estaba» está disponible.
    pub restaurable: bool,
    /// Si no, por qué.
    pub motivo: Option<String>,
    /// Restaurarlo lo saca de la papelera.
    pub en_papelera: bool,
    /// Nº de su versión de hoy.
    pub version_hoy: Option<i64>,
}

/// Una carpeta tal como estaba (V-14.a).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PasadoVista {
    /// Carpeta compartida (hexadecimal).
    pub espacio: String,
    /// El momento. `None`: es anterior a la creación de la carpeta compartida.
    pub momento: Option<MomentoVista>,
    /// El último nº de cambio.
    pub ultimo: i64,
    /// Cuándo se creó la carpeta compartida (ms).
    pub creada_ms: i64,
    /// La carpeta que se ve (hexadecimal; vacía, la raíz).
    pub carpeta: String,
    /// La ruta de entonces, desde la carpeta compartida.
    pub camino: Vec<Tramo>,
    /// Las filas de esta página.
    pub filas: Vec<FilaPasado>,
    /// Elementos que tenía la carpeta.
    pub total: u64,
    /// Posición de la primera fila.
    pub desde: u64,
    /// Si la carpeta pedida no existía entonces: su nombre de hoy (se ve la más cercana).
    pub no_existia: Option<String>,
}

/// Una diferencia entre dos momentos (V-14-E10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CambioEntre {
    /// Identificador (hexadecimal).
    pub id: String,
    /// Si es una carpeta.
    pub carpeta: bool,
    /// `anadido`, `modificado`, `movido` (movido o renombrado), `eliminado`; `modificado` y
    /// `movido` pueden ir juntos.
    pub tipos: Vec<&'static str>,
    /// Ruta en A.
    pub ruta_a: Option<String>,
    /// Ruta en B.
    pub ruta_b: Option<String>,
    /// Versión en A.
    pub version_a: Option<i64>,
    /// Versión en B.
    pub version_b: Option<i64>,
    /// Se puede abrir su comparación línea a línea (E11).
    pub texto: bool,
    /// De una carpeta: elementos de dentro que entraron o se fueron con ella.
    pub dentro: u64,
    /// Entró o salió por una regla de la carpeta.
    pub por_regla: bool,
}

/// Dos momentos comparados (V-14.b).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DiferenciasVista {
    /// El más antiguo.
    pub a: MomentoVista,
    /// El más reciente.
    pub b: MomentoVista,
    /// Recuentos (E09). Un elemento movido y modificado cuenta en los dos.
    pub anadidos: u64,
    /// Ídem.
    pub modificados: u64,
    /// Ídem.
    pub movidos: u64,
    /// Ídem.
    pub eliminados: u64,
    /// Filas con ese filtro.
    pub total: u64,
    /// Las de esta página.
    pub filas: Vec<CambioEntre>,
}

/// Lo que se va a restaurar de una carpeta (A-14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CarpetaPasadoVista {
    /// Su nombre entonces.
    pub nombre: String,
    /// La carpeta donde quedará, como «Proyectos › capítulos».
    pub destino: String,
    /// Archivos que vuelven.
    pub archivos: u64,
    /// Carpetas (con ella).
    pub carpetas: u64,
    /// Bytes.
    pub bytes: u64,
    /// Archivos que no se conservan y no se incluirán (hasta 500), con su ruta desde ella.
    pub no_conservados: Vec<String>,
    /// Cuántos son.
    pub total_no_conservados: u64,
    /// Si cabe en el disco.
    pub cabe: bool,
}

/// Lo que contesta «Restaurar como estaba» un archivo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ComoEstabaVista {
    /// `hecha` o `en_uso` (queda pendiente, A-13).
    pub estado: &'static str,
    /// La notificación.
    pub aviso: String,
    /// Qué número de acción es, para «Deshacer» (HU-1.47).
    pub numero: Option<u64>,
}

// ── De dónde sale un contenido ──────────────────────────────────────────────────────────

/// El contenido de un archivo de entonces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Fuente {
    /// Del historial: huella y cómo está guardado.
    Historial([u8; 32], String),
    /// De un archivo de hoy, en esa ruta, con esa huella.
    Disco(String, Option<[u8; 32]>),
}

/// Algo de una carpeta del pasado que se va a escribir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Pieza {
    /// Ruta desde la carpeta.
    pub(super) rel: String,
    /// Su contenido; `None`, una carpeta.
    pub(super) contenido: Option<Fuente>,
}

/// Un escritor que cuenta lo escrito y se puede parar.
struct Contado<'a, W: Write> {
    w: W,
    n: u64,
    avance: &'a mut dyn FnMut(u64) -> bool,
}

impl<W: Write> Write for Contado<'_, W> {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        let k = self.w.write(b)?;
        self.n += k as u64;
        if !(self.avance)(k as u64) {
            return Err(std::io::Error::other("cancelado"));
        }
        Ok(k)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.w.flush()
    }
}

impl Fuente {
    fn de(e: &Elemento) -> Option<Self> {
        let v = e.version.as_ref()?;
        match &v.contenido {
            Contenido::Guardado(s) | Contenido::EnElHistorial(s) => {
                Some(Self::Historial(v.huella?, s.clone()))
            }
            Contenido::EnDisco(r) | Contenido::Copia(_, r) => {
                Some(Self::Disco(r.clone(), v.huella))
            }
            Contenido::No => None,
        }
    }

    /// Lo escribe en `destino` (nuevo), comprobado con su huella y forzado al disco. `avance`
    /// recibe cada trozo; con `false` se para. Devuelve los bytes.
    pub(super) fn escribir(
        &self,
        lectura: &mut Lectura,
        raiz: &Path,
        destino: &Path,
        avance: &mut dyn FnMut(u64) -> bool,
    ) -> Resultado<u64> {
        let f = std::fs::File::create(destino).map_err(texto)?;
        let mut w = Contado { w: f, n: 0, avance };
        match self {
            Self::Historial(h, s) => {
                lectura.escribir(h, s, &mut w).map_err(texto)?;
            }
            Self::Disco(rel, huella) => {
                let h = pasado::copiar(&nombres::ruta_en_disco(raiz, rel), &mut w)
                    .map_err(|e| format!("no se puede leer «{rel}»: {e}"))?;
                if huella.is_some_and(|x| h != x) {
                    return Err(format!(
                        "«{rel}» acaba de cambiar en el disco y ya no es el de entonces"
                    ));
                }
            }
        }
        w.flush().map_err(texto)?;
        w.w.sync_all().map_err(texto)?;
        Ok(w.n)
    }
}

// ── En palabras ─────────────────────────────────────────────────────────────────────────

/// V-14-E04.
fn fila(e: &Elemento, base: &str) -> FilaPasado {
    let h = &e.hoy;
    let v = e.version.as_ref();
    let contenido = v.map(|v| &v.contenido);
    let conservado = e.carpeta || contenido.is_some_and(Contenido::disponible);
    let copia = match contenido {
        Some(Contenido::Copia(id, ruta)) => Some(CopiaVista {
            id: hex(id),
            ruta: ruta.clone(),
        }),
        _ => None,
    };
    let mut p: Vec<String> = Vec::new();
    if !conservado {
        p.push(match &copia {
            Some(c) => format!("Contenido no conservado (hay uno igual: {})", c.ruta),
            None => "Contenido no conservado".into(),
        });
    }
    let estado;
    if let Some(ruta) = &h.ruta {
        let (carpeta, nombre) = partir(ruta);
        if !h.mismo_contenido {
            p.push(match h.version {
                Some(n) => format!("Distinto de hoy (ahora v{n})"),
                None => "Distinto de hoy".into(),
            });
        }
        if h.renombrado {
            p.push(format!("Ahora se llama «{nombre}»"));
        }
        if h.movido && carpeta != base {
            p.push(if carpeta.is_empty() {
                "Ahora está en la carpeta compartida".into()
            } else {
                format!("Ahora está en «{}»", carpeta.replace('/', " › "))
            });
        }
        estado = if p.is_empty() { "igual" } else { "distinto" };
        if p.is_empty() {
            p.push(if e.carpeta {
                "Sigue aquí".into()
            } else {
                "Igual que hoy".into()
            });
        }
    } else {
        estado = "no_esta";
        p.push(if h.ignorado {
            "Ahora se ignora (reglas de la carpeta)".into()
        } else if h.en_papelera {
            "Ya no existe (en la papelera)".into()
        } else {
            "Ya no existe (no recuperable)".into()
        });
    }
    let motivo = if e.carpeta {
        None
    } else if !conservado {
        Some("Este contenido no se guardó: no se puede recuperar.".to_string())
    } else if h.ignorado {
        Some("Una regla de la carpeta lo ignora ahora. Puedes guardar una copia.".to_string())
    } else if h.ruta.is_some() && h.mismo_contenido {
        Some("Su contenido es el mismo que hoy.".to_string())
    } else if !matches!(contenido, Some(Contenido::Guardado(_))) {
        Some("Esa versión no se puede restaurar. Puedes guardar una copia.".to_string())
    } else {
        None
    };
    FilaPasado {
        id: hex(&e.file_id),
        nombre: e.nombre.clone(),
        carpeta: e.carpeta,
        version: v.map(|v| v.numero),
        tamano: v.map(|v| v.tamano),
        comparado: p.join(" · "),
        estado: if conservado { estado } else { "no_conservado" },
        conservado,
        copia,
        existe: h.ruta.is_some(),
        restaurable: motivo.is_none(),
        motivo,
        en_papelera: h.ruta.is_none() && h.en_papelera,
        version_hoy: h.version,
    }
}

fn tipos(d: &Diferencia) -> Vec<&'static str> {
    if d.anadido() {
        vec!["anadido"]
    } else if d.eliminado() {
        vec!["eliminado"]
    } else {
        [(d.modificado, "modificado"), (d.movido, "movido")]
            .into_iter()
            .filter(|x| x.0)
            .map(|x| x.1)
            .collect()
    }
}

/// El momento pedido. `None`: antes del primer cambio.
fn momento(l: &Lector, c: Cuando) -> Resultado<Option<MomentoVista>> {
    let conn = l.conexion();
    let ultimo = pasado::ultimo(conn).map_err(texto)?;
    let seq = match (c.seq, c.ms) {
        (Some(n), _) => Some(n.clamp(1, ultimo.max(1))),
        (None, Some(ms)) => pasado::revision_en(conn, ms).map_err(texto)?,
        (None, None) => Some(ultimo.max(1)),
    };
    let Some(seq) = seq else {
        return Ok(None);
    };
    let Some(fecha_ms) = pasado::fecha_de(conn, seq).map_err(texto)? else {
        return Ok(None);
    };
    Ok(Some(MomentoVista {
        seq,
        fecha_ms,
        ms: c.ms.filter(|_| c.seq.is_none()).unwrap_or(fecha_ms),
    }))
}

static COPIAS: AtomicU64 = AtomicU64::new(0);

impl Nucleo {
    /// La línea de tiempo (V-14-E02).
    ///
    /// # Errors
    ///
    /// Si la carpeta no está disponible o aún se está leyendo por primera vez.
    pub fn linea_del_tiempo(&self, espacio: &str) -> Resultado<LineaDelTiempoVista> {
        let (l, _, _) = self.lector_y_cola(espacio)?;
        let conn = l.conexion();
        let creada_ms = creada(&l)?;
        let ahora_ms = atmosphere_core::espacio::ahora_ms().max(creada_ms + 1);
        Ok(LineaDelTiempoVista {
            creada_ms,
            ahora_ms,
            ultimo: pasado::ultimo(conn).map_err(texto)?,
            tramos: pasado::linea(conn, creada_ms, ahora_ms, TRAMOS).map_err(texto)?,
        })
    }

    /// Una carpeta tal como estaba (V-14.a, HU-1.33). `carpeta` vacía es la raíz. Si la carpeta
    /// no existía entonces, se ve la de encima más cercana que sí.
    ///
    /// # Errors
    ///
    /// Si la carpeta compartida no está disponible.
    pub fn ver_como_estaba(
        &self,
        espacio: &str,
        carpeta: &str,
        cuando: Cuando,
        desde: u64,
        cuantos: u64,
    ) -> Resultado<PasadoVista> {
        let a = self.abierto(espacio)?;
        let (l, _, _) = self.lector_y_cola(espacio)?;
        // Todo lo que sigue, de la misma foto del índice aunque se esté escribiendo.
        let conn = l.conexion();
        let _t = conn.unchecked_transaction().map_err(texto)?;
        let mut v = PasadoVista {
            espacio: espacio.to_string(),
            momento: momento(&l, cuando)?,
            ultimo: pasado::ultimo(conn).map_err(texto)?,
            creada_ms: creada(&l)?,
            carpeta: String::new(),
            camino: Vec::new(),
            filas: Vec::new(),
            total: 0,
            desde,
            no_existia: None,
        };
        let Some(m) = v.momento else {
            return Ok(v);
        };
        let mut foto = Foto::nueva(conn, m.seq).map_err(texto)?;
        let mut hoy = Foto::de_hoy(conn).map_err(texto)?;
        let raiz = foto.raiz();
        let pedida = if carpeta.is_empty() {
            raiz
        } else {
            id(carpeta)?
        };
        let mut actual = pedida;
        let camino = loop {
            if let Some(c) = foto.camino(&actual).map_err(texto)? {
                break c;
            }
            // Hacia arriba, por donde está hoy.
            let padre = hoy
                .camino(&actual)
                .map_err(texto)?
                .and_then(|c| (c.len() >= 2).then(|| c[c.len() - 2].0));
            actual = padre.unwrap_or(raiz);
        };
        if actual != pedida {
            v.no_existia = hoy
                .camino(&pedida)
                .map_err(texto)?
                .and_then(|c| c.last().map(|x| x.1.clone()));
        }
        v.carpeta = if actual == raiz {
            String::new()
        } else {
            hex(&actual)
        };
        v.camino = camino
            .into_iter()
            .enumerate()
            .map(|(i, (f, n))| Tramo {
                id: if i == 0 { String::new() } else { hex(&f) },
                nombre: if i == 0 { a.nombre().to_string() } else { n },
            })
            .collect();
        let base = foto.ruta(&actual).map_err(texto)?.unwrap_or_default();
        if let Some((filas, total)) = foto
            .listar(&mut hoy, &actual, desde, cuantos.clamp(1, MAX_PAGINA))
            .map_err(texto)?
        {
            v.total = total;
            v.filas = filas.iter().map(|e| fila(e, &base)).collect();
        }
        Ok(v)
    }

    /// Dos momentos comparados (V-14.b, HU-1.34). `tipo` filtra (`anadido`, `modificado`,
    /// `movido`, `eliminado`; vacío, todos). Da igual el orden: A es el más antiguo.
    ///
    /// # Errors
    ///
    /// Si la carpeta no está disponible, o uno de los momentos es anterior a su creación.
    pub fn comparar_momentos(
        &self,
        espacio: &str,
        a: Cuando,
        b: Cuando,
        tipo: &str,
        desde: u64,
        cuantos: u64,
    ) -> Resultado<DiferenciasVista> {
        let (l, _, _) = self.lector_y_cola(espacio)?;
        let conn = l.conexion();
        let _t = conn.unchecked_transaction().map_err(texto)?;
        let antes = "La carpeta compartida todavía no existía en ese momento.";
        let mut a = momento(&l, a)?.ok_or(antes)?;
        let mut b = momento(&l, b)?.ok_or(antes)?;
        if a.seq > b.seq {
            std::mem::swap(&mut a, &mut b);
        }
        let todas = pasado::diferencias(conn, a.seq, b.seq).map_err(texto)?;
        let n = |t: &str| todas.iter().filter(|d| tipos(d).contains(&t)).count() as u64;
        let elegidas: Vec<&Diferencia> = todas
            .iter()
            .filter(|d| tipo.is_empty() || tipos(d).contains(&tipo))
            .collect();
        Ok(DiferenciasVista {
            a,
            b,
            anadidos: n("anadido"),
            modificados: n("modificado"),
            movidos: n("movido"),
            eliminados: n("eliminado"),
            total: elegidas.len() as u64,
            filas: elegidas
                .into_iter()
                .skip(usize::try_from(desde).unwrap_or(usize::MAX))
                .take(usize::try_from(cuantos.clamp(1, MAX_PAGINA)).unwrap_or(1000))
                .map(|d| CambioEntre {
                    id: hex(&d.file_id),
                    carpeta: d.carpeta,
                    tipos: tipos(d),
                    ruta_a: d.ruta_a.clone(),
                    ruta_b: d.ruta_b.clone(),
                    version_a: d.version_a,
                    version_b: d.version_b,
                    texto: d.texto,
                    dentro: d.dentro,
                    por_regla: d.por_regla,
                })
                .collect(),
        })
    }

    /// Un elemento en un momento.
    fn elemento_de(l: &Lector, elemento: &str, seq: i64) -> Resultado<(String, Elemento)> {
        let conn = l.conexion();
        let mut foto = Foto::nueva(conn, seq).map_err(texto)?;
        let mut hoy = Foto::de_hoy(conn).map_err(texto)?;
        foto.uno(&mut hoy, &id(elemento)?)
            .map_err(texto)?
            .ok_or_else(|| "Ese elemento no estaba en la carpeta en ese momento.".to_string())
    }

    /// «Abrir» (V-14-E05): una copia de solo lectura del contenido de entonces, en la carpeta
    /// de datos de la app, como la de «Abrir esta versión». La abre quien llama.
    ///
    /// # Errors
    ///
    /// Si no se conserva o no se puede escribir.
    pub fn copia_como_estaba(&self, espacio: &str, elemento: &str, seq: i64) -> Resultado<PathBuf> {
        let (l, _, raiz) = self.lector_y_cola(espacio)?;
        let (_, e) = Self::elemento_de(&l, elemento, seq)?;
        let numero = e.version.as_ref().map_or(1, |v| v.numero);
        let dir = self.carpeta_abiertas().join(format!(
            "{espacio:.8}-{seq}-{}-{}",
            std::process::id(),
            COPIAS.fetch_add(1, Ordering::SeqCst)
        ));
        let ruta = dir.join(nombre_de_version(&e.nombre, numero, true));
        let fallo = |x: String| format!("No se pudo preparar la copia: {x}");
        std::fs::create_dir_all(&dir).map_err(|x| fallo(x.to_string()))?;
        if let Err(x) = sacar(&l, &raiz, &e, &ruta) {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(x);
        }
        let mut permisos = std::fs::metadata(&ruta)
            .map_err(|x| fallo(x.to_string()))?
            .permissions();
        permisos.set_readonly(true);
        std::fs::set_permissions(&ruta, permisos).map_err(|x| fallo(x.to_string()))?;
        Ok(ruta)
    }

    /// El nombre que se propone en «Guardar una copia…».
    ///
    /// # Errors
    ///
    /// Si no estaba en ese momento.
    pub fn nombre_como_estaba(&self, espacio: &str, elemento: &str, seq: i64) -> Resultado<String> {
        let (l, _, _) = self.lector_y_cola(espacio)?;
        let (_, e) = Self::elemento_de(&l, elemento, seq)?;
        let numero = e.version.as_ref().map_or(1, |v| v.numero);
        Ok(nombre_de_version(&e.nombre, numero, false))
    }

    /// «Guardar una copia…» (V-14-E05) en `destino`, elegido en el diálogo de Windows (que ya
    /// preguntó si se sustituye).
    ///
    /// # Errors
    ///
    /// Si no se conserva o no se puede escribir.
    pub fn guardar_como_estaba(
        &self,
        espacio: &str,
        elemento: &str,
        seq: i64,
        destino: &Path,
    ) -> Resultado<()> {
        let (l, _, raiz) = self.lector_y_cola(espacio)?;
        let (_, e) = Self::elemento_de(&l, elemento, seq)?;
        let nombre = destino
            .file_name()
            .ok_or_else(|| "Ese destino no es un archivo.".to_string())?
            .to_string_lossy()
            .into_owned();
        let tmp = destino.with_file_name(format!("~{nombre}.atm-tmp"));
        let r = sacar(&l, &raiz, &e, &tmp).and_then(|()| {
            std::fs::rename(&tmp, destino).map_err(|x| format!("No se pudo guardar la copia: {x}"))
        });
        if r.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        r
    }

    /// «Restaurar como estaba» un archivo (V-14-E05, A-07): una versión nueva con el contenido
    /// de entonces; si está en la papelera, sale de ella con él. No cambia su nombre ni su
    /// carpeta de hoy.
    ///
    /// # Errors
    ///
    /// Si no se puede (el motivo que dice la fila).
    pub fn restaurar_como_estaba(
        &self,
        espacio: &str,
        elemento: &str,
        seq: i64,
    ) -> Resultado<ComoEstabaVista> {
        let (l, cola, raiz) = self.lector_y_cola(espacio)?;
        let (ruta, e) = Self::elemento_de(&l, elemento, seq)?;
        let f = fila(&e, partir(&ruta).0);
        if e.carpeta {
            return Err("Una carpeta se restaura aparte.".into());
        }
        if let Some(m) = f.motivo {
            return Err(m);
        }
        let numero = f.version.unwrap_or(1);
        drop(l);
        if f.existe {
            let r = self.restaurar(espacio, elemento, numero)?;
            return Ok(ComoEstabaVista {
                estado: r.estado,
                numero: r.numero,
                aviso: match r.version {
                    Some(n) => format!(
                        "«{}» restaurado como estaba: es la v{n}, con el contenido de la v{numero}",
                        r.nombre
                    ),
                    None => String::new(),
                },
            });
        }
        let r = atmosphere_core::papelera::restaurar_version(
            &cola,
            &raiz,
            &e.file_id,
            numero,
            &DiscoDeLaApp { raiz: &raiz },
        )
        .map_err(texto)?;
        let deshacer = self.apuntar_restaurado(espacio, &e.file_id, &r)?;
        Ok(ComoEstabaVista {
            estado: "hecha",
            numero: deshacer,
            aviso: format!(
                "{} de la papelera, con el contenido de la v{numero}",
                super::papelera::aviso_de(&r)
            ),
        })
    }

    /// Lo que hay que saber antes de restaurar una carpeta del pasado (HU-1.35, A-14).
    ///
    /// # Errors
    ///
    /// Si no estaba en ese momento o no es una carpeta.
    pub fn carpeta_como_estaba(
        &self,
        espacio: &str,
        carpeta: &str,
        seq: i64,
    ) -> Resultado<CarpetaPasadoVista> {
        let a = self.abierto(espacio)?;
        let (l, _, raiz) = self.lector_y_cola(espacio)?;
        let p = preparar_carpeta(&l, carpeta, seq)?;
        let mut destino = a.nombre().to_string();
        if !p.donde.is_empty() {
            destino = format!("{destino} › {}", p.donde.replace('/', " › "));
        }
        Ok(CarpetaPasadoVista {
            nombre: p.nombre,
            destino,
            archivos: p.archivos,
            carpetas: p.piezas.len() as u64 - p.archivos + 1,
            bytes: p.bytes,
            cabe: volumen::espacio_libre(&raiz)
                .is_none_or(|(libre, total)| cabe(libre, total, p.bytes)),
            total_no_conservados: p.no_conservados.len() as u64,
            no_conservados: p.no_conservados.into_iter().take(DETALLE_MAX).collect(),
        })
    }

    /// Restaura una carpeta del pasado como carpeta aparte, llamada `nombre`, al lado de la de
    /// hoy (o donde estaba, si ya no está). Vuelve enseguida; el avance y el resultado llegan
    /// con [`Nucleo::espacios`], como al añadir. Lo que no se conserva no se incluye y se lista
    /// al terminar.
    ///
    /// # Errors
    ///
    /// Si el nombre no vale, no cabe o ya se está añadiendo algo.
    pub fn restaurar_carpeta_como_estaba(
        &self,
        espacio: &str,
        carpeta: &str,
        seq: i64,
        nombre: &str,
    ) -> Resultado<()> {
        let a = self.abierto(espacio)?;
        let (l, cola, raiz) = self.lector_y_cola(espacio)?;
        let p = preparar_carpeta(&l, carpeta, seq)?;
        let donde = l
            .id_de_ruta(&p.donde)
            .map_err(texto)?
            .ok_or("La carpeta donde iba ya no está.")?;
        // Si ya hay otra con ese nombre (se restauró antes), «nombre (2)».
        let nombre = nombres::libre_carpeta(nombre, |k| {
            std::fs::read_dir(nombres::ruta_en_disco(&raiz, &p.donde)).is_ok_and(|mut it| {
                it.any(|e| {
                    e.is_ok_and(|e| {
                        e.file_name()
                            .to_str()
                            .is_some_and(|x| nombres::clave(x) == k)
                    })
                })
            })
        });
        if let Err(n) = l.comprobar_destino(None, &donde, &nombre).map_err(texto)? {
            return Err(n.to_string());
        }
        if let Some((libre, total)) = volumen::espacio_libre(&raiz) {
            if !cabe(libre, total, p.bytes) {
                return Err(format!(
                    "No cabe: harían falta {} y quedarse por encima de la reserva de {}.",
                    super::espacios::tamano_legible(p.bytes),
                    super::espacios::tamano_legible(reserva(total))
                ));
            }
        }
        drop(l);
        let destino = unir(&p.donde, &nombre);
        let (piezas, no) = (p.piezas, p.no_conservados);
        lanzar_tanda(
            (&a, &self.deshacer),
            &cola,
            &raiz,
            atmosphere_core::anadir::Recogido::default(),
            (p.bytes, p.archivos),
            move |t| {
                t.res.del_pasado = true;
                t.res.total_no_conservados = no.len() as u64;
                t.res.no_conservados = no.into_iter().take(DETALLE_MAX).collect();
                t.carpeta_del_pasado(&destino, &piezas)
            },
            move |r| {
                if r.cancelado {
                    return "Cancelado: no se ha restaurado nada".into();
                }
                if r.carpetas == 0 {
                    return format!(
                        "No se ha podido restaurar: {}",
                        r.fallidos.first().map_or("", |f| f.motivo.as_str())
                    );
                }
                let mut s = format!(
                    "Restaurado como estaba en «{nombre}»: {}",
                    cuantos(r.anadidos, "archivo", "archivos")
                );
                if r.total_no_conservados > 0 {
                    s.push_str(&format!(
                        ". {} porque su contenido no se guardó",
                        cuantos(
                            r.total_no_conservados,
                            "archivo no se incluye",
                            "archivos no se incluyen"
                        )
                    ));
                }
                s
            },
        )
    }
}

fn creada(l: &Lector) -> Resultado<i64> {
    pasado::fecha_de(l.conexion(), 1)
        .map_err(texto)?
        .ok_or_else(|| "La carpeta todavía no tiene historia.".into())
}

/// Escribe en `destino` el contenido de entonces.
fn sacar(l: &Lector, raiz: &Path, e: &Elemento, destino: &Path) -> Resultado<()> {
    if e.carpeta {
        return Err("Es una carpeta.".into());
    }
    let f = Fuente::de(e).ok_or("Este contenido no se guardó: no se puede recuperar.")?;
    let mut lectura = Almacen::para_leer(l.carpeta()).map_err(texto)?;
    f.escribir(&mut lectura, raiz, destino, &mut |_| true)
        .map(|_| ())
        .map_err(|x| format!("No se pudo sacar la copia: {x}"))
}

struct Preparada {
    nombre: String,
    /// Ruta de hoy de la carpeta donde quedará.
    donde: String,
    piezas: Vec<Pieza>,
    archivos: u64,
    bytes: u64,
    no_conservados: Vec<String>,
}

fn preparar_carpeta(l: &Lector, carpeta: &str, seq: i64) -> Resultado<Preparada> {
    let conn = l.conexion();
    let _t = conn.unchecked_transaction().map_err(texto)?;
    let mut foto = Foto::nueva(conn, seq).map_err(texto)?;
    let mut hoy = Foto::de_hoy(conn).map_err(texto)?;
    let fid = id(carpeta)?;
    if fid == foto.raiz() {
        return Err("La carpeta compartida entera no se restaura aparte.".into());
    }
    let camino = foto
        .camino(&fid)
        .map_err(texto)?
        .ok_or("Esa carpeta no estaba en ese momento.")?;
    let nombre = camino.last().map(|x| x.1.clone()).unwrap_or_default();
    // Al lado de la de hoy; si ya no está, en la carpeta de entonces más cercana que siga.
    let donde = match hoy.ruta(&fid).map_err(texto)? {
        Some(r) => partir(&r).0.to_string(),
        None => {
            let mut d = String::new();
            for (c, _) in camino.iter().rev().skip(1) {
                if let Some(r) = hoy.ruta(c).map_err(texto)? {
                    d = r;
                    break;
                }
            }
            d
        }
    };
    let todo = foto
        .todo_lo_de(&mut hoy, &fid)
        .map_err(texto)?
        .ok_or("Esa carpeta no estaba en ese momento.")?;
    let mut p = Preparada {
        nombre,
        donde,
        piezas: Vec::new(),
        archivos: 0,
        bytes: 0,
        no_conservados: Vec::new(),
    };
    for (rel, e) in todo {
        if e.carpeta {
            p.piezas.push(Pieza {
                rel,
                contenido: None,
            });
        } else if let Some(f) = Fuente::de(&e) {
            p.archivos += 1;
            p.bytes += e.version.as_ref().map_or(0, |v| v.tamano);
            p.piezas.push(Pieza {
                rel,
                contenido: Some(f),
            });
        } else {
            p.no_conservados.push(rel);
        }
    }
    p.no_conservados.sort();
    Ok(p)
}
