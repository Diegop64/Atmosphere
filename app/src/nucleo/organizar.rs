//! Organizar la carpeta compartida desde la ventana (set J de la fase 1: HU-1.23, HU-1.24;
//! A-12; ARQ 6.10, 9.7; `D-84`).
//!
//! Crear una carpeta, renombrar y mover se hacen **primero en el disco** y después se anotan
//! en la lista con el escritor, como un cambio de origen disco ya conocido
//! ([`atmosphere_core::reconciliar::CambioDisco::Mover`] y `Nuevos`): una revisión y una
//! entrada «mover» (o «crear») en el registro. Lo que después avise la vigilancia del mismo
//! cambio ya cuadra con la lista y no hace nada. Antes de tocar el disco se comprueba el
//! nombre (que valga en todos los sistemas, A-12), que no haya otro igual sin distinguir
//! mayúsculas (INV-11) y que la ruta no pase de 200 caracteres (DUD-41).
//!
//! **Deshacer** (`Ctrl+Z`, «Renombrado · Deshacer»; `D-84`): la última acción de esta
//! sesión, como un cambio nuevo. Una carpeta nueva se deshace quitándola si sigue vacía
//! (queda en el registro como «borrar»).

use std::sync::Mutex;

use atmosphere_core::cola::{Cola, ElementoDisco};
use atmosphere_core::espacio::{Lector, NoSePuede};
use atmosphere_core::esperas::medir;
use atmosphere_core::reconciliar::CambioDisco;
use atmosphere_platform::organizar::{self as disco, ErrorOrganizar};
use serde::Serialize;

use super::espacios::{hex, id};
use super::{texto, Nucleo, Resultado};

/// Lo último que se hizo en esta sesión, para «Deshacer».
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Hecho {
    /// Uno o varios elementos movidos o renombrados: (`file_id`, ruta de antes, ruta nueva).
    Movidos {
        espacio: String,
        cuales: Vec<([u8; 16], String, String)>,
        renombrado: bool,
    },
    /// Una carpeta nueva.
    Carpeta {
        espacio: String,
        file_id: [u8; 16],
        ruta: String,
    },
    /// Elementos enviados a la papelera (set K): se deshace restaurándolos.
    Papelera { espacio: String, ids: Vec<[u8; 16]> },
}

/// La memoria de «Deshacer».
#[derive(Debug, Default)]
pub(super) struct Deshacer(pub(super) Mutex<Option<Hecho>>);

/// Lo que contesta una acción de organizar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OrganizadoVista {
    /// Lo creado o lo movido (hexadecimal), para seleccionarlo.
    pub ids: Vec<String>,
    /// El texto de la notificación (V-15-E05): «Renombrado», «Movido a "x"», «Carpeta creada».
    pub aviso: String,
    /// Si se puede deshacer.
    pub deshacer: bool,
}

/// Un nombre que no se puede usar ahí, para el error junto al campo (A-12).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NombreVista {
    /// En palabras, para debajo del campo.
    pub error: String,
    /// Un nombre que sí vale (si el problema es el nombre).
    pub propuesta: Option<String>,
}

fn en_palabras(e: &ErrorOrganizar) -> String {
    match e {
        ErrorOrganizar::Existe => {
            "Ya hay un elemento con ese nombre en el disco (quizá aún no aparece en la lista)."
                .into()
        }
        ErrorOrganizar::NoEsta => "Ya no está en el disco.".into(),
        ErrorOrganizar::Enlace => {
            "Hay un acceso directo o un enlace por el camino: Atmosphere no los sigue.".into()
        }
        ErrorOrganizar::EnUso => {
            "Otro programa lo tiene abierto. Ciérralo y vuelve a intentarlo.".into()
        }
        ErrorOrganizar::Io(e) => format!("No se ha podido: {e}"),
    }
}

fn vista_de(n: &NoSePuede) -> NombreVista {
    NombreVista {
        // Junto al campo, la propuesta va en su botón («Usar "x"»): no se repite en el texto.
        error: match n {
            NoSePuede::Nombre { motivo, .. } => {
                format!("Este nombre no vale en todos tus equipos: {motivo}.")
            }
            otro => otro.to_string(),
        },
        propuesta: match n {
            NoSePuede::Nombre { propuesta, .. } => Some(propuesta.clone()),
            _ => None,
        },
    }
}

fn unir(carpeta: &str, nombre: &str) -> String {
    if carpeta.is_empty() {
        nombre.to_string()
    } else {
        format!("{carpeta}/{nombre}")
    }
}

impl Nucleo {
    pub(super) fn lector_y_cola(
        &self,
        espacio_id: &str,
    ) -> Resultado<(Lector, std::sync::Arc<Cola>, std::path::PathBuf)> {
        let a = self.abierto(espacio_id)?;
        let interna = a
            .interna()
            .ok_or_else(|| "La carpeta compartida no está disponible.".to_string())?
            .to_path_buf();
        if a.leyendo() {
            return Err("Espera a que termine de leer la carpeta.".into());
        }
        let cola = a.cola(self.id_del_equipo()?)?;
        let l = Lector::abrir(&interna).map_err(texto)?;
        Ok((l, cola, a.raiz().to_path_buf()))
    }

    fn carpeta_o_raiz(l: &Lector, carpeta: &str) -> Resultado<[u8; 16]> {
        if carpeta.is_empty() {
            Ok(l.datos().map_err(texto)?.raiz_file_id)
        } else {
            id(carpeta)
        }
    }

    /// A-12 mientras se escribe: si `nombre` se puede poner en `carpeta` (para `elemento`, al
    /// renombrar; vacío al crear). `None` si sí.
    ///
    /// # Errors
    ///
    /// Si la carpeta no está disponible.
    pub fn comprobar_nombre(
        &self,
        espacio_id: &str,
        carpeta: &str,
        elemento: &str,
        nombre: &str,
    ) -> Resultado<Option<NombreVista>> {
        let a = self.abierto(espacio_id)?;
        let interna = a
            .interna()
            .ok_or_else(|| "La carpeta compartida no está disponible.".to_string())?;
        let l = Lector::abrir(interna).map_err(texto)?;
        let padre = Self::carpeta_o_raiz(&l, carpeta)?;
        let e = if elemento.is_empty() {
            None
        } else {
            Some(id(elemento)?)
        };
        Ok(l.comprobar_destino(e.as_ref(), &padre, nombre)
            .map_err(texto)?
            .err()
            .map(|n| vista_de(&n)))
    }

    /// «Nueva carpeta» (`Ctrl+Mayús+N`) en `carpeta` (vacía = la raíz).
    ///
    /// # Errors
    ///
    /// El nombre no vale o ya existe (A-12), o no se pudo crear en el disco.
    pub fn nueva_carpeta(
        &self,
        espacio_id: &str,
        carpeta: &str,
        nombre: &str,
    ) -> Resultado<OrganizadoVista> {
        let (l, cola, raiz) = self.lector_y_cola(espacio_id)?;
        let padre = Self::carpeta_o_raiz(&l, carpeta)?;
        if let Err(n) = l.comprobar_destino(None, &padre, nombre).map_err(texto)? {
            return Err(n.to_string());
        }
        let ruta = unir(
            &l.ruta_de(&padre)
                .map_err(texto)?
                .ok_or("La carpeta ya no existe.")?,
            nombre,
        );
        drop(l);
        disco::crear_carpeta(&raiz, &ruta).map_err(|e| en_palabras(&e))?;
        // HU-1.43: la carpeta ya está en el disco y aún no en la lista.
        atmosphere_core::fallos::punto("carpeta-creada");
        let d = super::vigilancia::en_disco(&raiz, &ruta)
            .ok_or_else(|| "La carpeta nueva no aparece en el disco.".to_string())?;
        cola.organizar(vec![CambioDisco::Nuevos(vec![ElementoDisco {
            ruta: ruta.clone(),
            carpeta: true,
            tamano: 0,
            mtime_ns: d.mtime_ns,
            fs_id: d.fs_id,
            excluida: false,
        }])])?;
        let a = self.abierto(espacio_id)?;
        let interna = a
            .interna()
            .ok_or("La carpeta compartida no está disponible.")?;
        let l = Lector::abrir(interna).map_err(texto)?;
        let file_id = l
            .id_de_ruta(&ruta)
            .map_err(texto)?
            .ok_or("La carpeta nueva no aparece en la lista.")?;
        *self.deshacer.0.lock().map_err(texto)? = Some(Hecho::Carpeta {
            espacio: espacio_id.to_string(),
            file_id,
            ruta,
        });
        Ok(OrganizadoVista {
            ids: vec![hex(&file_id)],
            aviso: format!("Carpeta «{nombre}» creada"),
            deshacer: true,
        })
    }

    /// Renombrar (`F2`).
    ///
    /// # Errors
    ///
    /// El nombre no vale o ya existe (A-12), o no se pudo en el disco.
    pub fn renombrar(
        &self,
        espacio_id: &str,
        elemento: &str,
        nombre: &str,
    ) -> Resultado<OrganizadoVista> {
        let (l, _, _) = self.lector_y_cola(espacio_id)?;
        let e = id(elemento)?;
        let camino = l
            .camino(&e)
            .map_err(texto)?
            .ok_or("Ese elemento ya no existe.")?;
        if camino.len() < 2 {
            return Err("La carpeta compartida se renombra en sus ajustes.".into());
        }
        let padre = camino[camino.len() - 2].0;
        let antes = camino[camino.len() - 1].1.clone();
        if antes == nombre {
            return Ok(OrganizadoVista {
                ids: vec![hex(&e)],
                aviso: String::new(),
                deshacer: false,
            });
        }
        drop(l);
        let hecho = self.mover_a(espacio_id, &[(e, padre, nombre.to_string())])?;
        Ok(OrganizadoVista {
            ids: vec![hex(&e)],
            aviso: format!("Renombrado: «{antes}» → «{nombre}»"),
            deshacer: hecho,
        })
    }

    /// Mover (arrastrar, cortar y pegar, «Mover a…»): cada elemento a `destino` (vacío = la
    /// raíz), con su nombre. Todo o nada: si uno no puede, no se mueve ninguno.
    ///
    /// # Errors
    ///
    /// Si alguno no se puede mover ahí (nombre repetido, dentro de sí mismo, ruta larga) o
    /// falla en el disco.
    pub fn mover(
        &self,
        espacio_id: &str,
        elementos: &[String],
        destino: &str,
    ) -> Resultado<OrganizadoVista> {
        self.mover_con(espacio_id, elementos, destino, false)
    }

    /// Como [`Nucleo::mover`]. `protegidos`: se ha confirmado aparte que se mueve lo que esté
    /// protegido, o que sale de la carpeta que lo protege (HU-1.38, ARQ 6.10).
    ///
    /// # Errors
    ///
    /// Los de [`Nucleo::mover`], o si hay algo protegido sin confirmar.
    pub fn mover_con(
        &self,
        espacio_id: &str,
        elementos: &[String],
        destino: &str,
        protegidos: bool,
    ) -> Resultado<OrganizadoVista> {
        let (l, _, _) = self.lector_y_cola(espacio_id)?;
        let padre = Self::carpeta_o_raiz(&l, destino)?;
        if !protegidos {
            let hay = self.para_mover(espacio_id, elementos, destino)?;
            if !hay.is_empty() {
                return Err(super::proteger::sin_confirmar(&hay));
            }
        }
        let nombre_destino = if destino.is_empty() {
            "la carpeta compartida".to_string()
        } else {
            format!(
                "«{}»",
                l.camino(&padre)
                    .map_err(texto)?
                    .and_then(|c| c.last().map(|x| x.1.clone()))
                    .unwrap_or_default()
            )
        };
        let mut pares = Vec::new();
        for x in elementos {
            let e = id(x)?;
            let c = l
                .camino(&e)
                .map_err(texto)?
                .ok_or("Ese elemento ya no existe.")?;
            if c.len() < 2 {
                return Err("La carpeta compartida no se puede mover.".into());
            }
            // Ya está ahí: no se cuenta.
            if c[c.len() - 2].0 == padre {
                continue;
            }
            pares.push((e, padre, c[c.len() - 1].1.clone()));
        }
        drop(l);
        if pares.is_empty() {
            return Ok(OrganizadoVista {
                ids: elementos.to_vec(),
                aviso: String::new(),
                deshacer: false,
            });
        }
        let hecho = self.mover_a(espacio_id, &pares)?;
        Ok(OrganizadoVista {
            ids: pares.iter().map(|(e, _, _)| hex(e)).collect(),
            aviso: if pares.len() == 1 {
                format!("Movido a {nombre_destino}")
            } else {
                format!("{} elementos movidos a {nombre_destino}", pares.len())
            },
            deshacer: hecho,
        })
    }

    /// Comprueba, mueve en el disco y anota. Devuelve si queda para «Deshacer». Si uno falla
    /// en el disco, los ya movidos vuelven a su sitio.
    fn mover_a(&self, espacio_id: &str, pares: &[([u8; 16], [u8; 16], String)]) -> Resultado<bool> {
        let hechos = self.mover_sin_recordar(espacio_id, pares)?;
        let renombrado = pares.len() == 1
            && hechos.first().is_some_and(|(_, a, b)| {
                a.rsplit_once('/').map_or("", |x| x.0) == b.rsplit_once('/').map_or("", |x| x.0)
            });
        *self.deshacer.0.lock().map_err(texto)? = Some(Hecho::Movidos {
            espacio: espacio_id.to_string(),
            cuales: hechos,
            renombrado,
        });
        Ok(true)
    }

    fn mover_sin_recordar(
        &self,
        espacio_id: &str,
        pares: &[Destino],
    ) -> Resultado<Vec<([u8; 16], String, String)>> {
        let (l, cola, raiz) = self.lector_y_cola(espacio_id)?;
        mover(l, &cola, &raiz, pares)
    }

    /// `Ctrl+Z`: deshace la última acción de organizar de esta sesión, como un cambio nuevo.
    /// `None` si no hay nada que deshacer.
    ///
    /// # Errors
    ///
    /// Si ya no se puede (el nombre de antes está ocupado, la carpeta nueva ya tiene cosas…).
    pub fn deshacer(&self) -> Resultado<Option<OrganizadoVista>> {
        let hecho = self.deshacer.0.lock().map_err(texto)?.take();
        let Some(hecho) = hecho else {
            return Ok(None);
        };
        match hecho {
            Hecho::Movidos {
                espacio,
                cuales,
                renombrado,
            } => {
                let (l, _, _) = self.lector_y_cola(&espacio)?;
                let raiz_id = l.datos().map_err(texto)?.raiz_file_id;
                let mut pares = Vec::new();
                for (e, desde, _) in cuales.iter().rev() {
                    let (carpeta, nombre) = desde.rsplit_once('/').unwrap_or(("", desde));
                    let padre = if carpeta.is_empty() {
                        raiz_id
                    } else {
                        l.id_de_ruta(carpeta)
                            .map_err(texto)?
                            .ok_or_else(|| format!("La carpeta «{carpeta}» ya no existe."))?
                    };
                    pares.push((*e, padre, nombre.to_string()));
                }
                drop(l);
                self.mover_sin_recordar(&espacio, &pares)?;
                Ok(Some(OrganizadoVista {
                    ids: cuales.iter().map(|(e, _, _)| hex(e)).collect(),
                    aviso: if renombrado {
                        "Renombrado deshecho".into()
                    } else {
                        "Movimiento deshecho".into()
                    },
                    deshacer: false,
                }))
            }
            Hecho::Carpeta {
                espacio,
                file_id,
                ruta,
            } => {
                let (l, cola, raiz) = self.lector_y_cola(&espacio)?;
                if l.ruta_de(&file_id).map_err(texto)?.as_deref() != Some(ruta.as_str()) {
                    return Err("La carpeta ya no está donde se creó.".into());
                }
                drop(l);
                disco::quitar_carpeta_vacia(&raiz, &ruta).map_err(|e| match e {
                    ErrorOrganizar::Existe => {
                        "La carpeta ya tiene algo dentro: no se deshace.".to_string()
                    }
                    otro => en_palabras(&otro),
                })?;
                // HU-1.43: quitada del disco y todavía en la lista.
                atmosphere_core::fallos::punto("deshacer-carpeta");
                cola.quitar_carpeta_nueva(file_id, &ruta)?;
                Ok(Some(OrganizadoVista {
                    ids: Vec::new(),
                    aviso: "Carpeta nueva deshecha".into(),
                    deshacer: false,
                }))
            }
            Hecho::Papelera { espacio, ids } => {
                let mut restaurados = Vec::new();
                let mut renombrados = Vec::new();
                for e in &ids {
                    let r = self.restaurar_uno(&espacio, e)?;
                    if let Some(n) = r.renombrado {
                        renombrados.push(n);
                    }
                    restaurados.push(hex(e));
                }
                let mut aviso = if ids.len() == 1 {
                    "Restaurado de la papelera".to_string()
                } else {
                    format!("{} elementos restaurados de la papelera", ids.len())
                };
                if !renombrados.is_empty() {
                    aviso.push_str(&format!(
                        " (con otro nombre porque el suyo estaba ocupado: {})",
                        renombrados.join(", ")
                    ));
                }
                Ok(Some(OrganizadoVista {
                    ids: restaurados,
                    aviso,
                    deshacer: false,
                }))
            }
        }
    }
}

/// Qué se mueve (o renombra), a qué carpeta y con qué nombre.
pub(super) type Destino = ([u8; 16], [u8; 16], String);

/// Comprueba, mueve en el disco y anota, todo o nada. Devuelve cada elemento con su ruta de
/// antes y la nueva. También lo usa «Renombrar la existente» al añadir (set M).
pub(super) fn mover(
    l: Lector,
    cola: &Cola,
    raiz: &std::path::Path,
    pares: &[Destino],
) -> Resultado<Vec<([u8; 16], String, String)>> {
    let mut plan = Vec::new();
    let mut nuevos: Vec<(String, [u8; 16])> = Vec::new();
    for (e, padre, nombre) in pares {
        if let Err(n) = l.comprobar_destino(Some(e), padre, nombre).map_err(texto)? {
            return Err(n.to_string());
        }
        // Dos de los que se mueven a la vez con el mismo nombre.
        let k = atmosphere_core::nombres::clave(nombre);
        if nuevos.iter().any(|(x, p)| *x == k && p == padre) {
            return Err(NoSePuede::Existe(nombre.clone()).to_string());
        }
        nuevos.push((k, *padre));
        let desde = l
            .ruta_de(e)
            .map_err(texto)?
            .ok_or("Ese elemento ya no existe.")?;
        let hacia = unir(
            &l.ruta_de(padre)
                .map_err(texto)?
                .ok_or("La carpeta ya no existe.")?,
            nombre,
        );
        plan.push((*e, desde, hacia));
    }
    drop(l);
    // Hasta que esté en la lista, que nadie tome lo que falta en su sitio de antes por borrado.
    let _organizando = cola.organizando(
        plan.iter()
            .flat_map(|(_, desde, hacia)| [desde.clone(), hacia.clone()])
            .collect(),
    );
    let mut hechos: Vec<([u8; 16], String, String)> = Vec::new();
    for (e, desde, hacia) in &plan {
        if let Err(x) = medir("renombrar: en el disco", || {
            disco::renombrar(raiz, desde, hacia)
        }) {
            // Todo o nada: lo ya movido vuelve.
            for (_, d, h) in hechos.iter().rev() {
                let _ = disco::renombrar(raiz, h, d);
            }
            return Err(en_palabras(&x));
        }
        hechos.push((*e, desde.clone(), hacia.clone()));
        // HU-1.43: uno movido en el disco y los demás no; nada en la lista.
        atmosphere_core::fallos::punto("mover-uno");
    }
    // HU-1.43: todo movido en el disco, nada en la lista.
    atmosphere_core::fallos::punto("mover-todo");
    let cambios = hechos
        .iter()
        .map(|(e, desde, hacia)| CambioDisco::Mover {
            file_id: *e,
            desde: desde.clone(),
            hacia: hacia.clone(),
            fs_id: medir("renombrar: mirar cómo queda", || {
                super::vigilancia::en_disco(raiz, hacia).and_then(|d| d.fs_id)
            }),
        })
        .collect();
    medir("renombrar: en la lista", || cola.organizar(cambios))?;
    Ok(hechos)
}
