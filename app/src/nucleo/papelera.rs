//! La papelera desde la ventana (set K de la fase 1: HU-1.26, HU-1.27, HU-1.28; V-04, A-06,
//! A-15; ARQ 6.6, 6.10; `D-85`).
//!
//! **Enviar a la papelera** (`Supr`, «Enviar a la papelera»): primero los archivos sin copia
//! (multimedia, texto grande) reciben un enlace en `whole\` para poder recuperarlos; después
//! cada elemento va a la papelera del sistema (`platform::papelera`), como al borrar en el
//! Explorador o el Finder; y al final se anota con el escritor: una revisión, una entrada
//! `borrar` por elemento. Si el sistema no sabe enviar algo a su papelera (nombres como
//! `CON.txt`) y Atmosphere tiene todo su contenido, se borra del disco del todo; si no, no
//! se toca. Lo que después avise la vigilancia ya cuadra y no hace nada.
//!
//! **Restaurar** ([`atmosphere_core::papelera::restaurar`]): vuelve a su sitio con su
//! historial; `Ctrl+Z` justo después de enviar algo a la papelera lo restaura.

use atmosphere_core::cola::Cola;
use atmosphere_core::espacio::Lector;
use atmosphere_core::papelera::{self, Disco, EnPapelera, ErrorRestaurar};
use atmosphere_core::pasado;
use atmosphere_core::reconciliar::EnDisco;
use atmosphere_platform::organizar::{self as disco, ErrorOrganizar};
use atmosphere_platform::papelera as sistema;
use serde::Serialize;

use super::deshacer::{cosas, Clase, Efecto};
use super::espacios::{hex, id};
use super::organizar::OrganizadoVista;
use super::proteger::{afectados, sin_confirmar};
use super::{texto, Nucleo, Resultado};

/// Más de esto pide confirmación (A-06).
pub const CONFIRMAR_ELEMENTOS: u64 = 20;
/// Una carpeta con más de esto dentro pide confirmación (A-06).
pub const CONFIRMAR_DENTRO: u64 = 100;

/// Una fila de la papelera para la ventana (V-04-E03, E04).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FilaPapelera {
    /// Carpeta compartida (hexadecimal).
    pub espacio: String,
    /// Su nombre.
    pub espacio_nombre: String,
    /// Archivo o carpeta (hexadecimal).
    pub id: String,
    /// Nombre.
    pub nombre: String,
    /// Si es una carpeta.
    pub carpeta: bool,
    /// Dónde estaba, como «Fotos › 2026» (vacío: en la carpeta compartida).
    pub ubicacion: String,
    /// Cuándo fue a la papelera (ms).
    pub enviado_ms: i64,
    /// «desde Atmosphere» o «fuera de Atmosphere».
    pub por: String,
    /// Bytes.
    pub tamano: u64,
    /// De una carpeta: lo que tiene dentro.
    pub elementos: u64,
    /// «Sí», «Sí (230 elementos)», «No: está en la Papelera de Windows», «En parte: 3 de 5
    /// archivos»…
    pub recuperable: String,
    /// Si se puede restaurar (algo de lo que tiene vuelve).
    pub restaurable: bool,
    /// Archivos que no se pueden recuperar.
    pub no_recuperables: u64,
}

/// La papelera (V-04): las filas y el resumen (E07).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PapeleraVista {
    /// Lo más reciente primero.
    pub filas: Vec<FilaPapelera>,
    /// Bytes guardados que ya solo usa lo que está en la papelera.
    pub ocupa: u64,
}

/// Lo que se va a enviar a la papelera, para A-06.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ParaEnviar {
    /// Elementos, contando lo que hay dentro de las carpetas.
    pub elementos: u64,
    /// Bytes.
    pub bytes: u64,
    /// La carpeta de donde salen (su nombre; vacío: la carpeta compartida).
    pub desde: String,
    /// Si hay que confirmar (A-06: más de 20, o una carpeta con más de 100 dentro).
    pub confirmar: bool,
    /// Lo protegido a lo que afecta (rutas): si hay algo, se confirma aparte (HU-1.38).
    pub protegidos: Vec<String>,
}

/// Lo que contesta una restauración.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RestauradoVista {
    /// Qué número de acción es, para «Deshacer» (HU-1.47).
    pub numero: Option<u64>,
    /// Lo restaurado (hexadecimal), para ir a él.
    pub id: String,
    /// La carpeta donde quedó (hexadecimal; vacío: la carpeta compartida).
    pub carpeta: String,
    /// Ruta relativa donde quedó.
    pub ruta: String,
    /// El texto de la notificación.
    pub aviso: String,
}

/// El nombre de la papelera del sistema, para los textos.
pub fn papelera_del_sistema() -> &'static str {
    if cfg!(target_os = "macos") {
        "la Papelera"
    } else {
        "la Papelera de Windows"
    }
}

pub(super) fn en_palabras(e: &ErrorOrganizar) -> String {
    match e {
        ErrorOrganizar::NoEsta => "Ya no está en el disco.".into(),
        ErrorOrganizar::Enlace => {
            "Hay un acceso directo o un enlace por el camino: Atmosphere no los sigue.".into()
        }
        ErrorOrganizar::EnUso => {
            "Otro programa lo tiene abierto. Ciérralo y vuelve a intentarlo.".into()
        }
        ErrorOrganizar::Existe => "Ya hay otro con ese nombre.".into(),
        ErrorOrganizar::Io(e) => format!("No se ha podido: {e}"),
    }
}

fn recuperable_en_palabras(p: &EnPapelera) -> String {
    let n = |x: u64, uno: &str, varios: &str| {
        if x == 1 {
            format!("1 {uno}")
        } else {
            format!("{x} {varios}")
        }
    };
    if p.carpeta {
        if p.no_recuperables == 0 {
            if p.elementos == 0 {
                "Sí".into()
            } else {
                format!("Sí ({})", n(p.elementos, "elemento", "elementos"))
            }
        } else if p.recuperables == 0 {
            format!("No: está en {}", papelera_del_sistema())
        } else {
            format!(
                "En parte: {} de {} se pueden recuperar",
                p.recuperables,
                n(p.recuperables + p.no_recuperables, "archivo", "archivos")
            )
        }
    } else if p.recuperables > 0 {
        "Sí".into()
    } else {
        format!("No: está en {}", papelera_del_sistema())
    }
}

fn fila(espacio: &str, nombre_espacio: &str, p: &EnPapelera) -> FilaPapelera {
    FilaPapelera {
        espacio: espacio.to_string(),
        espacio_nombre: nombre_espacio.to_string(),
        id: hex(&p.file_id),
        nombre: p.nombre.clone(),
        carpeta: p.carpeta,
        ubicacion: p.ubicacion.replace('/', " › "),
        enviado_ms: p.enviado_ms,
        por: if p.fuera {
            "fuera de Atmosphere".into()
        } else {
            "desde Atmosphere".into()
        },
        tamano: p.tamano,
        elementos: p.elementos,
        recuperable: recuperable_en_palabras(p),
        restaurable: p.restaurable(),
        no_recuperables: p.no_recuperables,
    }
}

/// El disco para la restauración: cómo está una ruta y colocar sin sustituir.
pub(super) struct DiscoDeLaApp<'a> {
    pub(super) raiz: &'a std::path::Path,
}

impl Disco for DiscoDeLaApp<'_> {
    fn en_disco(&self, rel: &str) -> Option<EnDisco> {
        super::vigilancia::en_disco(self.raiz, rel)
    }

    fn colocar(&self, desde: &str, hacia: &str) -> Result<(), String> {
        disco::renombrar(self.raiz, desde, hacia).map_err(|e| en_palabras(&e))
    }
}

impl Nucleo {
    /// V-04: la papelera de una carpeta compartida (`espacio` vacío: de todas).
    ///
    /// # Errors
    ///
    /// Si esa carpeta no existe o no se puede leer.
    pub fn papelera(&self, espacio: &str) -> Resultado<PapeleraVista> {
        let mut filas = Vec::new();
        let mut ocupa = 0;
        for a in self.abiertos() {
            let sid = hex(&a.space_id());
            if !espacio.is_empty() && sid != espacio {
                continue;
            }
            let Some(interna) = a.interna() else {
                continue;
            };
            let l = Lector::abrir(interna).map_err(texto)?;
            for p in papelera::lista(l.conexion()).map_err(texto)? {
                filas.push(fila(&sid, a.nombre(), &p));
            }
            ocupa += papelera::ocupa(l.conexion()).map_err(texto)?;
        }
        filas.sort_by_key(|f| std::cmp::Reverse(f.enviado_ms));
        Ok(PapeleraVista { filas, ocupa })
    }

    /// V-04-E04: lo que tenía dentro una carpeta de la papelera.
    ///
    /// # Errors
    ///
    /// Si esa carpeta no existe o no se puede leer.
    pub fn contenido_papelera(&self, espacio: &str, carpeta: &str) -> Resultado<Vec<FilaPapelera>> {
        let a = self.abierto(espacio)?;
        let interna = a
            .interna()
            .ok_or("La carpeta compartida no está disponible.")?;
        let l = Lector::abrir(interna).map_err(texto)?;
        Ok(papelera::contenido(l.conexion(), &id(carpeta)?)
            .map_err(texto)?
            .iter()
            .map(|p| fila(espacio, a.nombre(), p))
            .collect())
    }

    /// A-06: cuántos elementos y bytes se van a enviar a la papelera, y si hay que confirmar.
    ///
    /// # Errors
    ///
    /// Si la carpeta no está disponible o alguno ya no existe.
    pub fn para_enviar(&self, espacio: &str, elementos: &[String]) -> Resultado<ParaEnviar> {
        let (l, _, _) = self.lector_y_cola(espacio)?;
        let ids = elementos
            .iter()
            .map(|x| id(x))
            .collect::<Resultado<Vec<_>>>()?;
        let mut total = 0u64;
        let mut bytes = 0u64;
        let mut carpeta_grande = false;
        let mut desde = String::new();
        for x in elementos {
            let e = id(x)?;
            let c = l
                .camino(&e)
                .map_err(texto)?
                .ok_or("Ese elemento ya no existe.")?;
            if c.len() >= 2 {
                desde = if c.len() == 2 {
                    String::new()
                } else {
                    c[c.len() - 2].1.clone()
                };
            }
            total += 1;
            if l.es_carpeta(&e).map_err(texto)? {
                let r = l.resumen_carpeta(&e).map_err(texto)?;
                let dentro = r.archivos + r.carpetas;
                total += dentro;
                bytes += r.bytes;
                carpeta_grande |= dentro > CONFIRMAR_DENTRO;
            } else if let Some(d) = l.detalle(&e).map_err(texto)? {
                bytes += d.tamano.unwrap_or(0);
            }
        }
        Ok(ParaEnviar {
            elementos: total,
            bytes,
            desde,
            confirmar: total > CONFIRMAR_ELEMENTOS || carpeta_grande,
            protegidos: afectados(&l, &ids)?,
        })
    }

    /// «Enviar a la papelera» (`Supr`; HU-1.26, HU-1.28). Lo que se pueda: si uno falla, los
    /// anteriores ya están en la papelera y se dice cuál no.
    ///
    /// # Errors
    ///
    /// Si no se pudo ninguno.
    pub fn enviar_a_papelera(
        &self,
        espacio: &str,
        elementos: &[String],
    ) -> Resultado<OrganizadoVista> {
        self.enviar_a_papelera_con(espacio, elementos, false)
    }

    /// Como [`Nucleo::enviar_a_papelera`]. `protegidos`: se ha confirmado aparte que se envía lo
    /// que esté protegido (HU-1.38).
    ///
    /// # Errors
    ///
    /// Si no se pudo ninguno, o hay algo protegido sin confirmar.
    pub fn enviar_a_papelera_con(
        &self,
        espacio: &str,
        elementos: &[String],
        protegidos: bool,
    ) -> Resultado<OrganizadoVista> {
        let hechos = self.enviar_sin_recordar(espacio, elementos, protegidos)?;
        let (ids, error) = hechos;
        if ids.is_empty() {
            return Err(error.unwrap_or_else(|| "No había nada que enviar.".into()));
        }
        let que = {
            let (l, _, _) = self.lector_y_cola(espacio)?;
            let nombre = papelera::ruta_completa(l.conexion(), &ids[0])
                .map_err(texto)?
                .and_then(|r| r.rsplit('/').next().map(str::to_string))
                .unwrap_or_default();
            format!("enviar {} a la papelera", cosas(&nombre, ids.len()))
        };
        let numero = self.deshacer.apuntar(
            espacio,
            Clase::Papelera,
            que,
            ids.iter().map(|id| Efecto::Enviado { id: *id }).collect(),
        );
        let mut aviso = if ids.len() == 1 {
            "Enviado a la papelera".to_string()
        } else {
            format!("{} elementos enviados a la papelera", ids.len())
        };
        if let Some(e) = error {
            aviso.push_str(&format!(". No se pudo con el resto: {e}"));
        }
        Ok(OrganizadoVista {
            ids: ids.iter().map(hex).collect(),
            aviso,
            deshacer: true,
            numero,
        })
    }

    fn enviar_sin_recordar(
        &self,
        espacio: &str,
        elementos: &[String],
        protegidos: bool,
    ) -> Resultado<(Vec<[u8; 16]>, Option<String>)> {
        let (l, cola, raiz) = self.lector_y_cola(espacio)?;
        let ids = elementos
            .iter()
            .map(|x| id(x))
            .collect::<Resultado<Vec<_>>>()?;
        if !protegidos {
            let hay = afectados(&l, &ids)?;
            if !hay.is_empty() {
                return Err(sin_confirmar(&hay));
            }
        }
        enviar(l, &cola, &raiz, &ids)
    }

    /// «Restaurar» en la papelera (HU-1.26, HU-1.28).
    ///
    /// # Errors
    ///
    /// Si ya no está, no se puede recuperar o falla el disco.
    pub fn restaurar_de_papelera(
        &self,
        espacio: &str,
        elemento: &str,
    ) -> Resultado<RestauradoVista> {
        let e = id(elemento)?;
        let r = self.restaurar_uno(espacio, &e)?;
        let (l, _, _) = self.lector_y_cola(espacio)?;
        let carpeta = match r.ruta.rsplit_once('/') {
            Some((c, _)) => l
                .id_de_ruta(c)
                .map_err(texto)?
                .map(|x| hex(&x))
                .unwrap_or_default(),
            None => String::new(),
        };
        let numero = self.apuntar_restaurado(espacio, &e, &r)?;
        Ok(RestauradoVista {
            numero,
            id: elemento.to_string(),
            carpeta,
            aviso: aviso_de(&r),
            ruta: r.ruta,
        })
    }

    /// Lo que se ha sacado de la papelera, para «Deshacer».
    pub(super) fn apuntar_restaurado(
        &self,
        espacio: &str,
        e: &[u8; 16],
        r: &papelera::Restaurado,
    ) -> Resultado<Option<u64>> {
        let (l, _, _) = self.lector_y_cola(espacio)?;
        let nombre = r.ruta.rsplit('/').next().unwrap_or(&r.ruta);
        Ok(self.deshacer.apuntar(
            espacio,
            Clase::Restaurar,
            format!("restaurar «{nombre}» de la papelera"),
            vec![Efecto::Nuevo {
                id: *e,
                seq: pasado::ultimo(l.conexion()).map_err(texto)?,
            }],
        ))
    }

    pub(super) fn restaurar_uno(
        &self,
        espacio: &str,
        e: &[u8; 16],
    ) -> Resultado<papelera::Restaurado> {
        let a = self.abierto(espacio)?;
        if a.leyendo() {
            return Err("Espera a que termine de leer la carpeta.".into());
        }
        let cola = a.cola(self.id_del_equipo()?)?;
        let raiz = a.raiz().to_path_buf();
        papelera::restaurar(&cola, &raiz, e, &DiscoDeLaApp { raiz: &raiz }).map_err(|x| match x {
            ErrorRestaurar::NoRecuperable => format!(
                "No se puede recuperar desde Atmosphere: se borró fuera de Atmosphere y su \
                 contenido no se conservó. Búscalo en {}.",
                papelera_del_sistema()
            ),
            ErrorRestaurar::NoEsta => "Ya no está en la papelera.".into(),
            ErrorRestaurar::Otro(t) => t,
        })
    }
}

/// Lo que hace «Enviar a la papelera» (ver el módulo): devuelve lo enviado y, si algo falló,
/// por qué. También lo usa «Sustituir» al añadir (set M).
pub(super) fn enviar(
    l: Lector,
    cola: &Cola,
    raiz: &std::path::Path,
    elementos: &[[u8; 16]],
) -> Resultado<(Vec<[u8; 16]>, Option<String>)> {
    let interna = cola.carpeta_interna().to_path_buf();
    // Qué se envía: lo más alto (lo de dentro de una carpeta elegida va con ella).
    let mut plan: Vec<([u8; 16], String)> = Vec::new();
    for x in elementos {
        let e = *x;
        let ruta = l
            .ruta_de(&e)
            .map_err(texto)?
            .ok_or("Ese elemento ya no existe.")?;
        if ruta.is_empty() {
            return Err("La carpeta compartida no se envía a la papelera.".into());
        }
        plan.push((e, ruta));
    }
    plan.sort_by(|a, b| a.1.cmp(&b.1));
    let mut solo_altos: Vec<([u8; 16], String)> = Vec::new();
    let mut elegidas = std::collections::HashSet::new();
    for (e, r) in plan {
        // En orden, lo de encima va antes que lo de dentro.
        let dentro_de_otro = r
            .match_indices('/')
            .any(|(i, _)| elegidas.contains(&r[..i]));
        if !dentro_de_otro && elegidas.insert(r.clone()) {
            solo_altos.push((e, r));
        }
    }
    // Hasta que esté en la lista, que no parezca borrado fuera de Atmosphere.
    let _organizando = cola.organizando(solo_altos.iter().map(|(_, r)| r.clone()).collect());
    let mut hechos: Vec<([u8; 16], String)> = Vec::new();
    let mut enlazados = Vec::new();
    let mut error = None;
    for (e, ruta) in &solo_altos {
        // Los sin copia, con su enlace en `whole\` antes de que el archivo se vaya.
        let sin = papelera::sin_copia(l.conexion(), e).map_err(texto)?;
        let mut nuevos_enlaces = Vec::new();
        let mut todos = true;
        for s in &sin {
            let abs = atmosphere_core::nombres::ruta_en_disco(raiz, &s.ruta);
            let ya = interna
                .join("whole")
                .join(atmosphere_core::almacen::hex(&s.huella))
                .exists();
            if papelera::enlazar(&interna, &abs, s) {
                if !ya {
                    nuevos_enlaces.push(s.huella);
                }
                enlazados.push(s.clone());
            } else {
                todos = false;
            }
        }
        // HU-1.43: los enlaces de lo que no tenía copia hechos, todavía en el disco.
        atmosphere_core::fallos::punto("papelera-enlazados");
        let r = match sistema::enviar(raiz, ruta) {
            Ok(()) => Ok(()),
            Err(ErrorOrganizar::Io(x)) => {
                // El sistema no sabe enviarlo a su papelera (un nombre que el shell no
                // admite): si Atmosphere lo tiene todo, se quita del disco del todo.
                let enlazados_aqui: Vec<[u8; 16]> = sin.iter().map(|s| s.file_id).collect();
                let completo = todos && faltan(&l, e, &enlazados_aqui)? == 0;
                if completo {
                    sistema::borrar_del_todo(raiz, ruta)
                } else {
                    Err(ErrorOrganizar::Io(x))
                }
            }
            Err(otro) => Err(otro),
        };
        match r {
            Ok(()) => hechos.push((*e, ruta.clone())),
            Err(x) => {
                // Los enlaces hechos para este, que no se ha ido, sobran.
                for h in nuevos_enlaces {
                    let _ = std::fs::remove_file(
                        interna
                            .join("whole")
                            .join(atmosphere_core::almacen::hex(&h)),
                    );
                }
                enlazados.retain(|s| !sin.iter().any(|x| x.file_id == s.file_id));
                error = Some(format!("«{ruta}»: {}", en_palabras(&x)));
                break;
            }
        }
    }
    drop(l);
    if hechos.is_empty() {
        return Ok((Vec::new(), error));
    }
    let ids = hechos.iter().map(|(e, _)| *e).collect();
    // HU-1.43: ya en la papelera del sistema, todavía vivos en la lista.
    atmosphere_core::fallos::punto("papelera-enviados");
    cola.enviar_a_papelera(hechos, enlazados)?;
    Ok((ids, error))
}

/// Cuántos archivos de `e` (él o lo de dentro) no tienen el contenido guardado, sin contar
/// los de `enlazados` (que acaban de recibir su enlace en `whole\`).
fn faltan(l: &Lector, e: &[u8; 16], enlazados: &[[u8; 16]]) -> Resultado<u64> {
    let conn = l.conexion();
    let mut st = conn
        .prepare(
            "WITH RECURSIVE sub(id) AS (
                 SELECT ?1
                 UNION ALL
                 SELECT x.file_id FROM entries x JOIN sub ON x.parent_id = sub.id
                  WHERE x.deleted = 0 AND x.excluded = 0)
             SELECT x.file_id FROM sub JOIN entries x ON x.file_id = sub.id
               JOIN versions v ON v.version_id = x.current_version_id
              WHERE x.kind = 'archivo'
                AND NOT (v.content_hash IS NOT NULL AND v.storage IN ('chunks', 'whole'))",
        )
        .map_err(texto)?;
    let ids = st
        .query_map([&e[..]], |f| f.get::<_, Vec<u8>>(0))
        .map_err(texto)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(texto)?;
    Ok(ids
        .iter()
        .filter(|x| !enlazados.iter().any(|y| y[..] == x[..]))
        .count() as u64)
}

/// La notificación de una restauración (V-04, «Restaurar»).
pub(super) fn aviso_de(r: &papelera::Restaurado) -> String {
    let nombre = r.ruta.rsplit('/').next().unwrap_or(&r.ruta);
    let mut aviso = match &r.renombrado {
        Some(n) => format!("Restaurado como «{n}» porque ya había otro con ese nombre"),
        None => format!("«{nombre}» restaurado"),
    };
    if r.no_recuperables > 0 {
        aviso.push_str(&format!(
            ". {} no se {} recuperar y {} en la papelera",
            if r.no_recuperables == 1 {
                "1 archivo".to_string()
            } else {
                format!("{} archivos", r.no_recuperables)
            },
            if r.no_recuperables == 1 {
                "puede"
            } else {
                "pueden"
            },
            if r.no_recuperables == 1 {
                "sigue"
            } else {
                "siguen"
            }
        ));
    }
    aviso
}
