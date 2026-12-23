//! Añadir archivos y carpetas a la carpeta compartida desde la app (set M de la fase 1:
//! HU-1.29, HU-1.30, HU-1.31; ARQ 6.9, 6.12; `D-13`, `D-87`).
//!
//! Añadir es **copiar**: el original no se toca nunca. Va en tres pasos:
//!
//! 1. [`recoger`] recorre lo elegido (archivos y carpetas con lo que tengan dentro) y decide
//!    dónde iría cada cosa: los nombres que no valen en otros sistemas se corrigen (A-12), una
//!    carpeta que ya existe se junta con la que hay, y se dice lo que no se puede añadir.
//! 2. [`analizar`] busca los choques **antes de copiar nada**: un archivo con el mismo nombre y
//!    otro contenido (A-04), o un multimedia cuyo contenido ya está con otro nombre (A-05). Lo
//!    que ya está igual y en el mismo sitio no se pregunta ni se copia. Los textos y documentos
//!    repetidos no se preguntan (saltaría con cada archivo vacío o cada licencia), y lo que está
//!    en la papelera no cuenta.
//! 3. [`resolver`] convierte las respuestas en una lista de [`Paso`]s, y quien llama los hace:
//!    [`copiar`] escribe cada archivo en un temporal de su carpeta de destino, calculando su
//!    huella y comprobando que el original no cambió mientras tanto, y después se coloca sin
//!    sustituir nada.
//!
//! «Sustituir» un multimedia manda el que había a la papelera y el nuevo entra como archivo
//! nuevo (ARQ 6.9). Un **texto o documento** se sustituye creando una versión nueva del que
//! había, con su historial (`D-87`; [`crate::cola::Cola::sustituir_version`]).

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use rusqlite::{params, OptionalExtension};

use crate::categoria::{self, CABEZA};
use crate::espacio::{ErrorEspacio, Lector};
use crate::nombres::{self, Categoria};
use crate::papelera::VIVAS;
use crate::reglas::{self, Politica};

/// Un archivo o una carpeta que se va a añadir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Elemento {
    /// Dónde está el original.
    pub origen: PathBuf,
    /// Su ruta tal como estaba, desde lo elegido (`Viaje/día 1/foto.jpg`).
    pub original: String,
    /// Dónde irá: ruta relativa a la carpeta compartida, con `/`.
    pub destino: String,
    /// Si es una carpeta.
    pub carpeta: bool,
    /// De una carpeta: ya existe y lo de dentro se junta con lo que hay.
    pub ya_esta: bool,
    /// Bytes.
    pub tamano: u64,
    /// Fecha del original (la copia la conserva).
    pub mtime_ns: i64,
}

/// Un nombre que se cambia al añadir (A-12): no vale en otros sistemas, o choca con otro de
/// los que se añaden a la vez.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Corregido {
    /// La ruta original, desde lo elegido.
    pub original: String,
    /// El nombre con el que entrará.
    pub nombre: String,
}

/// Lo elegido, ya recorrido.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Recogido {
    /// Lo que se va a añadir; cada carpeta, antes que lo de dentro.
    pub elementos: Vec<Elemento>,
    /// Nombres que cambian.
    pub corregidos: Vec<Corregido>,
    /// Lo que no se añade y por qué.
    pub omitidos: Vec<(String, String)>,
    /// Bytes de todos los archivos.
    pub bytes: u64,
}

/// Lo que hay donde iría un archivo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Existente {
    /// El archivo de la lista (`None`: está en el disco y aún no en la lista).
    pub file_id: Option<[u8; 16]>,
    /// Su ruta relativa.
    pub ruta: String,
    /// Bytes.
    pub tamano: u64,
    /// Fecha en el disco.
    pub mtime_ns: i64,
}

/// Un choque: hay que preguntar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choque {
    /// Posición en [`Recogido::elementos`].
    pub elemento: usize,
    /// Con qué choca.
    pub actual: Existente,
    /// De qué tipo es y qué se puede hacer.
    pub tipo: TipoChoque,
    /// El nombre con el que entraría si se conservan los dos.
    pub propuesta: String,
}

/// Los dos choques de ARQ 6.9.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TipoChoque {
    /// A-04: ya hay un archivo con ese nombre y es distinto.
    Nombre {
        /// Cómo se sustituye (`None`: no se puede).
        sustituir: Option<Sustitucion>,
    },
    /// A-05: el mismo contenido ya está con otro nombre.
    Contenido {
        /// Si se puede renombrar el que hay (no, si es otro de los que se añaden a la vez, si
        /// su carpeta ya tiene ese nombre o si otro de los que se añaden ya lo pide).
        renombrable: bool,
    },
}

/// Qué pasa con lo que había al sustituirlo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sustitucion {
    /// Va a la papelera y lo nuevo entra como archivo nuevo (multimedia; ARQ 6.9).
    Papelera,
    /// Lo nuevo es su versión siguiente (textos y documentos; `D-87`).
    Version,
}

/// Lo que se responde a un choque.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Respuesta {
    /// A-04 «Sustituir».
    Sustituir,
    /// «Conservar ambas».
    Conservar,
    /// No añadir este.
    Omitir,
    /// A-05 «Renombrar la existente».
    Renombrar,
}

impl Respuesta {
    /// Por su nombre (lo que manda la ventana).
    pub fn de_nombre(s: &str) -> Option<Self> {
        Some(match s {
            "sustituir" => Self::Sustituir,
            "conservar" => Self::Conservar,
            "omitir" => Self::Omitir,
            "renombrar" => Self::Renombrar,
            _ => return None,
        })
    }
}

impl Choque {
    /// Si esa respuesta vale para este choque.
    pub fn admite(&self, r: Respuesta) -> bool {
        match (r, self.tipo) {
            (Respuesta::Conservar | Respuesta::Omitir, _) => true,
            (Respuesta::Sustituir, TipoChoque::Nombre { sustituir }) => sustituir.is_some(),
            (Respuesta::Renombrar, TipoChoque::Contenido { renombrable }) => renombrable,
            _ => false,
        }
    }
}

/// Lo que encontró [`analizar`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Analisis {
    /// Choques, en el orden de los elementos.
    pub choques: Vec<Choque>,
    /// Elementos que ya están iguales en el mismo sitio: no se hace nada con ellos.
    pub iguales: Vec<usize>,
}

/// Lo que hay que hacer, en orden.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Paso {
    /// Crear una carpeta.
    Carpeta {
        /// Ruta relativa.
        destino: String,
    },
    /// Copiar un archivo a un sitio libre.
    Nuevo {
        /// Elemento.
        elemento: usize,
        /// Ruta relativa.
        destino: String,
    },
    /// Copiar un archivo en lugar de otro.
    Sustituir {
        /// Elemento.
        elemento: usize,
        /// El que hay.
        file_id: [u8; 16],
        /// Ruta relativa del que hay (el nuevo se queda con ella).
        destino: String,
        /// Qué pasa con el que hay.
        como: Sustitucion,
    },
    /// Renombrar el que ya está, sin copiar nada.
    Renombrar {
        /// Elemento que da el nombre.
        elemento: usize,
        /// El que hay.
        file_id: [u8; 16],
        /// Nombre nuevo.
        nombre: String,
    },
}

fn unir(a: &str, b: &str) -> String {
    if a.is_empty() {
        b.to_string()
    } else {
        format!("{a}/{b}")
    }
}

fn partir(ruta: &str) -> (&str, &str) {
    ruta.rsplit_once('/').unwrap_or(("", ruta))
}

fn mtime_ns(m: &std::fs::Metadata) -> i64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(i64::MAX))
}

fn sql(e: rusqlite::Error) -> String {
    e.to_string()
}

fn esp(e: ErrorEspacio) -> String {
    e.to_string()
}

/// Lo que hay en una carpeta de destino: lo de la lista y lo del disco, por su clave (P-14).
#[derive(Debug, Default)]
struct Ocupados {
    /// clave → (nombre, es carpeta)
    hay: HashMap<String, (String, bool)>,
}

/// Las carpetas de destino que se van mirando.
struct Destinos<'a> {
    l: &'a Lector,
    raiz: &'a Path,
    vistos: HashMap<String, Ocupados>,
}

impl Destinos<'_> {
    fn carpeta(&mut self, rel: &str) -> Result<&mut Ocupados, String> {
        if !self.vistos.contains_key(rel) {
            let mut o = Ocupados::default();
            if let Ok(it) = std::fs::read_dir(nombres::ruta_en_disco(self.raiz, rel)) {
                for e in it.flatten() {
                    if let Some(n) = e.file_name().to_str() {
                        let carpeta = e.file_type().is_ok_and(|t| t.is_dir());
                        o.hay.insert(nombres::clave(n), (n.to_string(), carpeta));
                    }
                }
            }
            if let Some(id) = self.l.id_de_ruta(rel).map_err(esp)? {
                let mut st = self
                    .l
                    .conexion()
                    .prepare_cached(
                        "SELECT name_key, name, kind = 'carpeta' FROM entries
                          WHERE parent_id = ?1 AND deleted = 0 ORDER BY shareable",
                    )
                    .map_err(sql)?;
                let filas = st
                    .query_map(params![&id[..]], |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)))
                    .map_err(sql)?
                    .collect::<rusqlite::Result<Vec<(String, String, bool)>>>()
                    .map_err(sql)?;
                for (k, n, c) in filas {
                    o.hay.insert(k, (n, c));
                }
            }
            self.vistos.insert(rel.to_string(), o);
        }
        self.vistos
            .get_mut(rel)
            .ok_or_else(|| "carpeta de destino".to_string())
    }
}

/// Recorre `fuentes` (rutas absolutas de lo elegido) y decide dónde va cada cosa dentro de
/// `base` (ruta relativa de la carpeta de destino; `""` = la raíz). `nombres_elegidos`: los que
/// el usuario cambió en A-12 (ruta original → nombre). No copia nada.
///
/// # Errors
///
/// Si se intenta añadir una carpeta dentro de sí misma o la carpeta interna de Atmosphere, si
/// un nombre elegido no vale, si `parar` lo pide, o los de SQLite.
pub fn recoger(
    l: &Lector,
    raiz: &Path,
    interna: &Path,
    base: &str,
    fuentes: &[PathBuf],
    nombres_elegidos: &HashMap<String, String>,
    parar: &dyn Fn() -> bool,
) -> Result<Recogido, String> {
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let destino_real = real(&nombres::ruta_en_disco(raiz, base));
    let interna_real = real(interna);
    let mut d = Destinos {
        l,
        raiz,
        vistos: HashMap::new(),
    };
    let mut r = Recogido::default();
    // Los nombres que ya usa esta misma tanda en cada carpeta.
    let mut usados: HashSet<(String, String)> = HashSet::new();
    // (dónde está, ruta original, carpeta de destino)
    let mut pendientes: Vec<(PathBuf, String, String)> = Vec::new();
    for f in fuentes {
        let nombre = f
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .ok_or_else(|| "Un disco entero no se puede añadir: elige sus carpetas.".to_string())?;
        let fr = real(f);
        if destino_real.starts_with(&fr) {
            return Err(format!(
                "«{nombre}» no se puede añadir dentro de sí misma: contiene la carpeta de destino."
            ));
        }
        if fr.starts_with(&interna_real) || interna_real.starts_with(&fr) {
            return Err(format!(
                "«{nombre}» tiene los datos internos de Atmosphere y no se puede añadir."
            ));
        }
        pendientes.push((nombres::ruta_en_disco(f, ""), nombre, base.to_string()));
    }
    pendientes.reverse();
    while let Some((abs, original, carpeta)) = pendientes.pop() {
        if parar() {
            return Err("Cancelado.".into());
        }
        let nombre = partir(&original).1.to_string();
        if nombres::excluido_fijo(&nombre) || crate::reconciliar::ignorada_siempre(&nombre) {
            r.omitidos.push((
                original,
                "es un archivo del sistema o temporal, que Atmosphere no guarda".into(),
            ));
            continue;
        }
        let m = match std::fs::symlink_metadata(&abs) {
            Ok(m) => m,
            Err(e) => {
                r.omitidos
                    .push((original, format!("no se puede leer: {e}")));
                continue;
            }
        };
        if m.file_type().is_symlink() {
            r.omitidos
                .push((original, "es un enlace, y Atmosphere no los sigue".into()));
            continue;
        }
        if !m.is_dir() && !m.is_file() {
            r.omitidos
                .push((original, "no es un archivo ni una carpeta".into()));
            continue;
        }
        // El nombre: el elegido, o el suyo corregido si no vale (A-12).
        let mut final_ = match nombres_elegidos.get(&original) {
            Some(n) => {
                if let Some(p) = nombres::problema(n) {
                    return Err(format!(
                        "«{n}» no vale en todos tus equipos: {}. Prueba con «{}».",
                        p.motivo.en_palabras(n),
                        p.propuesta
                    ));
                }
                n.clone()
            }
            None => nombres::problema(&nombre).map_or_else(|| nombre.clone(), |p| p.propuesta),
        };
        let clave = nombres::clave(&final_);
        let hay = d.carpeta(&carpeta)?.hay.get(&clave).cloned();
        let repetido = usados.contains(&(carpeta.clone(), clave.clone()));
        let mut ya_esta = false;
        match hay {
            // Una carpeta que ya está: se junta con ella, con su nombre.
            Some((n, true)) if m.is_dir() && !repetido => {
                final_ = n;
                ya_esta = true;
            }
            // Una carpeta donde hay un archivo, o al revés: no se mezclan.
            Some((_, c)) if c != m.is_dir() || repetido => {
                final_ = nombre_libre(d.carpeta(&carpeta)?, &usados, &carpeta, &final_);
            }
            None if repetido => {
                final_ = nombre_libre(d.carpeta(&carpeta)?, &usados, &carpeta, &final_);
            }
            _ => {}
        }
        let destino = unir(&carpeta, &final_);
        if nombres::largo_de_ruta(&destino) > nombres::MAX_UTF16_RUTA {
            r.omitidos.push((
                original,
                format!("su ruta pasaría de {} caracteres", nombres::MAX_UTF16_RUTA),
            ));
            continue;
        }
        usados.insert((carpeta.clone(), nombres::clave(&final_)));
        if final_ != nombre && !ya_esta {
            r.corregidos.push(Corregido {
                original: original.clone(),
                nombre: final_.clone(),
            });
        }
        if m.is_dir() {
            match std::fs::read_dir(&abs) {
                Ok(it) => {
                    let mut hijos: Vec<PathBuf> = it.flatten().map(|e| e.path()).collect();
                    hijos.sort();
                    for h in hijos.into_iter().rev() {
                        let n = h
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        pendientes.push((h, unir(&original, &n), destino.clone()));
                    }
                }
                Err(e) => {
                    r.omitidos
                        .push((original, format!("no se puede leer: {e}")));
                    continue;
                }
            }
        } else {
            r.bytes += m.len();
        }
        r.elementos.push(Elemento {
            origen: abs,
            original,
            destino,
            carpeta: m.is_dir(),
            ya_esta,
            tamano: if m.is_dir() { 0 } else { m.len() },
            mtime_ns: mtime_ns(&m),
        });
    }
    Ok(r)
}

fn nombre_libre(
    o: &Ocupados,
    usados: &HashSet<(String, String)>,
    carpeta: &str,
    nombre: &str,
) -> String {
    nombres::libre(nombre, |k| {
        o.hay.contains_key(k) || usados.contains(&(carpeta.to_string(), k.to_string()))
    })
}

/// La huella de un archivo, leyéndolo entero.
///
/// # Errors
///
/// Los de lectura; [`io::ErrorKind::Interrupted`] si `parar` lo pide.
pub fn huella_de(ruta: &Path, parar: &dyn Fn() -> bool) -> io::Result<[u8; 32]> {
    let mut f = File::open(ruta)?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        if parar() {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "cancelado"));
        }
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(*h.finalize().as_bytes())
}

/// La categoría de un archivo por su contenido (los primeros 8 KB) y su nombre.
fn categoria_de(ruta: &Path, nombre: &str, tamano: u64) -> io::Result<Categoria> {
    let mut cabeza = Vec::with_capacity(CABEZA);
    File::open(ruta)?
        .take(CABEZA as u64)
        .read_to_end(&mut cabeza)?;
    Ok(categoria::detectar(nombre, &cabeza, cabeza.len() as u64 == tamano).categoria)
}

/// Un archivo de la lista, para comparar.
struct EnLista {
    file_id: [u8; 16],
    nombre: String,
    carpeta: bool,
    excluida: bool,
    categoria: String,
    /// La huella de su versión, si el disco sigue como cuando se leyó.
    huella: Option<[u8; 32]>,
}

fn en_lista(
    l: &Lector,
    padre: &[u8; 16],
    nombre: &str,
    disco: Option<(u64, i64)>,
) -> Result<Option<EnLista>, String> {
    type Fila = (
        Vec<u8>,
        String,
        bool,
        bool,
        Option<String>,
        Option<Vec<u8>>,
        Option<i64>,
        Option<i64>,
        Option<String>,
    );
    let fila: Option<Fila> = l
        .conexion()
        .prepare_cached(
            "SELECT e.file_id, e.name, e.kind = 'carpeta', e.excluded, v.category,
                    v.content_hash, d.size, d.mtime_ns, d.status
               FROM entries e
               LEFT JOIN versions v ON v.version_id = e.current_version_id
               LEFT JOIN disk_state d ON d.file_id = e.file_id
              WHERE e.parent_id = ?1 AND e.name_key = ?2 AND e.deleted = 0
              ORDER BY e.name = ?3 DESC, e.shareable DESC LIMIT 1",
        )
        .map_err(sql)?
        .query_row(params![&padre[..], nombres::clave(nombre), nombre], |f| {
            Ok((
                f.get(0)?,
                f.get(1)?,
                f.get(2)?,
                f.get(3)?,
                f.get(4)?,
                f.get(5)?,
                f.get(6)?,
                f.get(7)?,
                f.get(8)?,
            ))
        })
        .optional()
        .map_err(sql)?;
    let Some((id, nombre, carpeta, excluida, categoria, huella, tam, mt, status)) = fila else {
        return Ok(None);
    };
    let al_dia = status.as_deref() == Some("ok")
        && disco.is_some_and(|(t, m)| tam == i64::try_from(t).ok() && mt == Some(m));
    Ok(Some(EnLista {
        file_id: id
            .try_into()
            .map_err(|_| "identificador no válido".to_string())?,
        nombre,
        carpeta,
        excluida,
        categoria: categoria.unwrap_or_default(),
        huella: huella
            .filter(|_| al_dia)
            .and_then(|h| <[u8; 32]>::try_from(h).ok()),
    }))
}

/// Tamaño → (de quién es, su huella si se sabe).
type PorTamano<T> = HashMap<u64, Vec<(T, Option<[u8; 32]>)>>;

/// Los multimedia de la carpeta compartida (vivos, sin contar lo ignorado), por tamaño.
fn multimedia(l: &Lector) -> Result<PorTamano<[u8; 16]>, String> {
    let mut st = l
        .conexion()
        .prepare(&format!(
            "{VIVAS}
             SELECT e.file_id, v.size, v.content_hash
               FROM entries e JOIN versions v ON v.version_id = e.current_version_id
              WHERE e.kind = 'archivo' AND e.excluded = 0 AND v.category = 'asset'
                AND v.size > 0 AND e.file_id NOT IN ocultas
              ORDER BY e.created_seq, e.name_key"
        ))
        .map_err(sql)?;
    let filas = st
        .query_map([], |f| {
            Ok((
                f.get::<_, Vec<u8>>(0)?,
                f.get::<_, i64>(1)?,
                f.get::<_, Option<Vec<u8>>>(2)?,
            ))
        })
        .map_err(sql)?;
    let mut m: PorTamano<[u8; 16]> = HashMap::new();
    for f in filas {
        let (id, tam, h) = f.map_err(sql)?;
        let Ok(id) = <[u8; 16]>::try_from(id) else {
            continue;
        };
        m.entry(u64::try_from(tam).unwrap_or(0))
            .or_default()
            .push((id, h.and_then(|h| h.try_into().ok())));
    }
    Ok(m)
}

fn disco_de(raiz: &Path, rel: &str) -> Option<(u64, i64)> {
    let m = std::fs::symlink_metadata(nombres::ruta_en_disco(raiz, rel)).ok()?;
    m.is_file().then(|| (m.len(), mtime_ns(&m)))
}

/// Busca los choques de lo recogido con lo que hay en la carpeta compartida (y entre sí). Solo
/// lee enteros los archivos que podrían ser iguales a otro (el mismo tamaño).
///
/// # Errors
///
/// Los de SQLite, o si `parar` lo pide. Un original que no se puede leer no es un error aquí:
/// se dirá al copiarlo.
#[allow(clippy::too_many_lines)]
pub fn analizar(
    l: &Lector,
    raiz: &Path,
    r: &Recogido,
    parar: &dyn Fn() -> bool,
) -> Result<Analisis, String> {
    let reglas = l.reglas().map_err(esp)?;
    let por_tamano = multimedia(l)?;
    let mut d = Destinos {
        l,
        raiz,
        vistos: HashMap::new(),
    };
    let mut usados: HashSet<(String, String)> = r
        .elementos
        .iter()
        .map(|e| {
            let (c, n) = partir(&e.destino);
            (c.to_string(), nombres::clave(n))
        })
        .collect();
    let mut a = Analisis::default();
    // Los multimedia de esta tanda: tamaño → (elemento, huella si se ha calculado).
    let mut de_esta: PorTamano<usize> = HashMap::new();
    let mut ya_pedidos: HashSet<[u8; 16]> = HashSet::new();
    for (i, e) in r.elementos.iter().enumerate() {
        if e.carpeta {
            continue;
        }
        if parar() {
            return Err("Cancelado.".into());
        }
        let (carpeta, nombre) = partir(&e.destino);
        let mut propia: Option<[u8; 32]> = None;
        let huella = |p: &mut Option<[u8; 32]>| -> Option<[u8; 32]> {
            if p.is_none() {
                *p = huella_de(&e.origen, parar).ok();
            }
            *p
        };
        let padre = l.id_de_ruta(carpeta).map_err(esp)?;
        let hay = match &padre {
            Some(p) => en_lista(l, p, nombre, disco_de(raiz, &e.destino))?,
            None => None,
        };
        let ruta_actual = hay
            .as_ref()
            .map_or_else(|| e.destino.clone(), |x| unir(carpeta, &x.nombre));
        let en_disco = disco_de(raiz, &ruta_actual);
        if let (Some(x), None) = (&hay, &en_disco) {
            // En la lista y ya no en el disco (se acaba de borrar fuera): el sitio está libre
            // y la vigilancia lo mandará a la papelera. Si es una carpeta, no se llega aquí.
            if x.carpeta {
                continue;
            }
        }
        if let Some((tam, mt)) = en_disco {
            // A-04, o el mismo archivo.
            if tam == e.tamano {
                let suya = match hay.as_ref().and_then(|x| x.huella) {
                    Some(h) => Some(h),
                    None => huella_de(&nombres::ruta_en_disco(raiz, &ruta_actual), parar).ok(),
                };
                if suya.is_some() && suya == huella(&mut propia) {
                    a.iguales.push(i);
                    continue;
                }
            }
            let nueva = categoria_de(&e.origen, nombre, e.tamano).unwrap_or(Categoria::Binario);
            let sustituir = hay.as_ref().filter(|x| !x.excluida).map(|x| {
                let politica = reglas::politica(&reglas, &ruta_actual, false).0;
                if x.categoria == Categoria::Asset.columna()
                    || nueva == Categoria::Asset
                    || politica != Politica::Versionar
                {
                    Sustitucion::Papelera
                } else {
                    Sustitucion::Version
                }
            });
            let propuesta = nombre_libre(d.carpeta(carpeta)?, &usados, carpeta, nombre);
            usados.insert((carpeta.to_string(), nombres::clave(&propuesta)));
            a.choques.push(Choque {
                elemento: i,
                actual: Existente {
                    file_id: hay.as_ref().map(|x| x.file_id),
                    ruta: ruta_actual,
                    tamano: tam,
                    mtime_ns: mt,
                },
                tipo: TipoChoque::Nombre { sustituir },
                propuesta,
            });
            continue;
        }
        // A-05: solo multimedia.
        if e.tamano == 0
            || categoria_de(&e.origen, nombre, e.tamano).ok() != Some(Categoria::Asset)
            || reglas::politica(&reglas, &e.destino, false).0 == Politica::Excluir
        {
            continue;
        }
        let mut choque = None;
        for (id, h) in por_tamano.get(&e.tamano).into_iter().flatten() {
            let Some(ruta) = l.ruta_de(id).map_err(esp)? else {
                continue;
            };
            let Some((tam, mt)) = disco_de(raiz, &ruta) else {
                continue;
            };
            let suya = match h {
                Some(h) => Some(*h),
                None => huella_de(&nombres::ruta_en_disco(raiz, &ruta), parar).ok(),
            };
            if tam != e.tamano || suya.is_none() || suya != huella(&mut propia) {
                continue;
            }
            let (su_carpeta, _) = partir(&ruta);
            let clave = nombres::clave(nombre);
            let mismo_sitio = su_carpeta == carpeta;
            let libre = !d.carpeta(su_carpeta)?.hay.contains_key(&clave)
                && (mismo_sitio || !usados.contains(&(su_carpeta.to_string(), clave.clone())));
            choque = Some(Choque {
                elemento: i,
                actual: Existente {
                    file_id: Some(*id),
                    ruta,
                    tamano: tam,
                    mtime_ns: mt,
                },
                tipo: TipoChoque::Contenido {
                    renombrable: libre && ya_pedidos.insert(*id),
                },
                propuesta: nombre.to_string(),
            });
            break;
        }
        if choque.is_none() {
            // Otro de los que se añaden a la vez.
            if let Some(otros) = de_esta.get_mut(&e.tamano) {
                for (j, h) in otros.iter_mut() {
                    let o = &r.elementos[*j];
                    if h.is_none() {
                        *h = huella_de(&o.origen, parar).ok();
                    }
                    if h.is_some() && *h == huella(&mut propia) {
                        choque = Some(Choque {
                            elemento: i,
                            actual: Existente {
                                file_id: None,
                                ruta: o.destino.clone(),
                                tamano: o.tamano,
                                mtime_ns: o.mtime_ns,
                            },
                            tipo: TipoChoque::Contenido { renombrable: false },
                            propuesta: nombre.to_string(),
                        });
                        break;
                    }
                }
            }
        }
        match choque {
            Some(c) => a.choques.push(c),
            None => de_esta.entry(e.tamano).or_default().push((i, propia)),
        }
    }
    if parar() {
        return Err("Cancelado.".into());
    }
    Ok(a)
}

/// Los pasos, con la respuesta a cada choque (en el orden de [`Analisis::choques`]).
///
/// # Errors
///
/// Si falta una respuesta o alguna no vale para su choque.
pub fn resolver(r: &Recogido, a: &Analisis, respuestas: &[Respuesta]) -> Result<Vec<Paso>, String> {
    if respuestas.len() != a.choques.len() {
        return Err("Falta la respuesta a algún choque.".into());
    }
    let iguales: HashSet<usize> = a.iguales.iter().copied().collect();
    let mut de: HashMap<usize, (&Choque, Respuesta)> = HashMap::new();
    for (c, x) in a.choques.iter().zip(respuestas) {
        if !c.admite(*x) {
            return Err(format!(
                "Esa respuesta no vale para «{}».",
                r.elementos[c.elemento].destino
            ));
        }
        de.insert(c.elemento, (c, *x));
    }
    let mut v = Vec::new();
    for (i, e) in r.elementos.iter().enumerate() {
        if e.carpeta {
            if !e.ya_esta {
                v.push(Paso::Carpeta {
                    destino: e.destino.clone(),
                });
            }
            continue;
        }
        if iguales.contains(&i) {
            continue;
        }
        let nuevo = |destino: String| Paso::Nuevo {
            elemento: i,
            destino,
        };
        match de.get(&i) {
            None => v.push(nuevo(e.destino.clone())),
            Some((_, Respuesta::Omitir)) => {}
            Some((c, Respuesta::Conservar)) => {
                v.push(nuevo(unir(partir(&e.destino).0, &c.propuesta)));
            }
            Some((c, Respuesta::Sustituir)) => {
                if let (
                    Some(file_id),
                    TipoChoque::Nombre {
                        sustituir: Some(como),
                    },
                ) = (c.actual.file_id, c.tipo)
                {
                    v.push(Paso::Sustituir {
                        elemento: i,
                        file_id,
                        destino: c.actual.ruta.clone(),
                        como,
                    });
                }
            }
            Some((c, Respuesta::Renombrar)) => {
                if let Some(file_id) = c.actual.file_id {
                    v.push(Paso::Renombrar {
                        elemento: i,
                        file_id,
                        nombre: partir(&e.destino).1.to_string(),
                    });
                }
            }
        }
    }
    Ok(v)
}

/// Los bytes que van a copiarse con esos pasos.
pub fn bytes_de(r: &Recogido, pasos: &[Paso]) -> u64 {
    pasos
        .iter()
        .map(|p| match p {
            Paso::Nuevo { elemento, .. } | Paso::Sustituir { elemento, .. } => {
                r.elementos[*elemento].tamano
            }
            Paso::Carpeta { .. } | Paso::Renombrar { .. } => 0,
        })
        .sum()
}

/// Una copia hecha, todavía en su temporal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Copiado {
    /// Ruta absoluta del temporal, en la carpeta de destino.
    pub temporal: PathBuf,
    /// Ruta relativa del temporal.
    pub rel: String,
    /// Huella de lo copiado.
    pub huella: [u8; 32],
}

/// Por qué no se copió un archivo.
#[derive(Debug)]
pub enum ErrorCopia {
    /// Se canceló.
    Cancelada,
    /// El original cambió mientras se copiaba, o desde que se preguntó.
    Cambio,
    /// No queda sitio en el disco.
    SinSitio,
    /// Otro error, leyendo o escribiendo.
    Io(io::Error),
}

impl std::fmt::Display for ErrorCopia {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelada => write!(f, "se canceló"),
            Self::Cambio => write!(f, "el original cambió mientras se añadía"),
            Self::SinSitio => write!(f, "no queda sitio en el disco"),
            Self::Io(e) => write!(f, "{e}"),
        }
    }
}

impl From<io::Error> for ErrorCopia {
    fn from(e: io::Error) -> Self {
        if e.kind() == io::ErrorKind::StorageFull {
            Self::SinSitio
        } else {
            Self::Io(e)
        }
    }
}

static TEMPORALES: AtomicU64 = AtomicU64::new(0);

/// Copia el original de `e` a un temporal en `carpeta` (relativa, ya creada), con su fecha, y
/// lo fuerza a disco. `avance` recibe los bytes de cada tramo y devuelve si se sigue. Si algo
/// falla, no deja nada.
///
/// El temporal lleva el nombre corto que reconoce [`crate::temporales`]: si la app se cierra
/// antes de colocarlo, el próximo arranque lo borra.
///
/// # Errors
///
/// [`ErrorCopia`].
pub fn copiar(
    raiz: &Path,
    carpeta: &str,
    e: &Elemento,
    avance: &mut dyn FnMut(u64) -> bool,
) -> Result<Copiado, ErrorCopia> {
    let n = TEMPORALES.fetch_add(1, Ordering::SeqCst);
    // «900000…»: que no coincida nunca con los de una restauración del mismo proceso.
    let nombre = format!(".anadir.atm-sust-{}-9{n:08}.tmp", std::process::id());
    let rel = unir(carpeta, &nombre);
    let temporal = nombres::ruta_en_disco(raiz, &rel);
    match copiar_a(e, &temporal, avance) {
        Ok(huella) => Ok(Copiado {
            temporal,
            rel,
            huella,
        }),
        Err(x) => {
            let _ = std::fs::remove_file(&temporal);
            Err(x)
        }
    }
}

fn copiar_a(
    e: &Elemento,
    temporal: &Path,
    avance: &mut dyn FnMut(u64) -> bool,
) -> Result<[u8; 32], ErrorCopia> {
    let mut de = File::open(&e.origen)?;
    let antes = de.metadata()?;
    if antes.len() != e.tamano || mtime_ns(&antes) != e.mtime_ns {
        return Err(ErrorCopia::Cambio);
    }
    let mut a = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(temporal)?;
    let mut h = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut total = 0u64;
    loop {
        let n = match de.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(x) if x.kind() == io::ErrorKind::Interrupted => continue,
            Err(x) => return Err(x.into()),
        };
        h.update(&buf[..n]);
        a.write_all(&buf[..n])?;
        total += n as u64;
        if !avance(n as u64) {
            return Err(ErrorCopia::Cancelada);
        }
    }
    let despues = de.metadata()?;
    if total != e.tamano || despues.len() != total || mtime_ns(&despues) != e.mtime_ns {
        return Err(ErrorCopia::Cambio);
    }
    // La marca «descargado de Internet» de Windows va con la copia (como al copiar en el
    // Explorador): sin ella, un programa descargado dejaría de avisar al abrirlo.
    copiar_marca_de_internet(&e.origen, temporal);
    if let Ok(m) = antes.modified() {
        a.set_times(std::fs::FileTimes::new().set_modified(m))?;
    }
    a.sync_all()?;
    Ok(*h.finalize().as_bytes())
}

#[cfg(windows)]
fn copiar_marca_de_internet(de: &Path, a: &Path) {
    let con = |p: &Path| {
        let mut s = p.as_os_str().to_os_string();
        s.push(":Zone.Identifier");
        PathBuf::from(s)
    };
    let mut marca = Vec::new();
    if File::open(con(de))
        .and_then(|f| f.take(64 * 1024).read_to_end(&mut marca))
        .is_ok_and(|n| n > 0)
    {
        let _ = std::fs::write(con(a), marca);
    }
}

#[cfg(not(windows))]
fn copiar_marca_de_internet(_de: &Path, _a: &Path) {}
