//! Deshacer lo último que se hizo desde la app (HU-1.47; ARQ 6.15; `D-50`, `D-84`, `D-96`).
//!
//! Cada acción de la ventana apunta aquí lo que ha hecho ([`Efecto`]); se recuerdan las
//! últimas [`MAXIMO`] de la sesión. [`Nucleo::deshacer`] (`Ctrl+Z`) deshace la más reciente
//! con un cambio nuevo: nada se borra de la historia.
//!
//! **Antes de tocar nada** se comprueba que todo sigue como la acción lo dejó. Si no, se dice
//! por qué, esa acción se olvida y el siguiente `Ctrl+Z` va a la anterior. Un archivo
//! renombrado o movido que después se ha editado sí vuelve a su sitio, con lo editado (decisión
//! del usuario, `D-96`). Si lo que falla es del momento (otro programa lo tiene abierto, el
//! disco no está), la acción sigue ahí para volver a intentarlo.

use std::sync::Mutex;

use atmosphere_core::deshacer::{cambio_desde, en_la_papelera, sitio, visto};
use atmosphere_core::espacio::Lector;
use atmosphere_platform::organizar::{self as disco, ErrorOrganizar};
use serde::Serialize;

use super::espacios::hex;
use super::organizar::{en_palabras, Destino, OrganizadoVista};
use super::{texto, Nucleo, Resultado};

/// Cuántas acciones se recuerdan.
pub const MAXIMO: usize = 20;

/// Carpeta y nombre.
pub(super) type Sitio = ([u8; 16], String);

/// Una cosa que cambió en la lista, y cómo se vuelve atrás.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Efecto {
    /// Renombrado o movido: vuelve a donde estaba.
    Movido {
        id: [u8; 16],
        antes: Sitio,
        ahora: Sitio,
    },
    /// Una carpeta creada vacía: se quita si sigue vacía.
    Carpeta { id: [u8; 16], ahora: Sitio },
    /// Apareció (añadido, o sacado de la papelera), y así estaba en la revisión `seq`: a la
    /// papelera.
    Nuevo { id: [u8; 16], seq: i64 },
    /// Enviado a la papelera: se restaura.
    Enviado { id: [u8; 16] },
    /// La versión `puesta` sustituyó a la `antes`: vuelve el contenido de `antes`.
    Version {
        id: [u8; 16],
        antes: i64,
        puesta: i64,
    },
    /// Protegido (`si`) o sin proteger: al revés.
    Proteccion { id: [u8; 16], si: bool },
}

/// Qué clase de acción fue, para decir que se ha deshecho.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Clase {
    Renombrar,
    Mover,
    Carpeta,
    Papelera,
    Anadir,
    Version,
    Restaurar,
    Proteger,
}

/// Una acción de esta sesión.
#[derive(Debug, Clone)]
struct Hecho {
    numero: u64,
    espacio: String,
    clase: Clase,
    /// En palabras, para el menú: «renombrar «a.md» a «b.md»».
    que: String,
    efectos: Vec<Efecto>,
    /// Las veces que se ha intentado sin poder.
    intentos: u32,
}

/// La memoria de «Deshacer».
#[derive(Debug, Default)]
pub(super) struct Deshacer {
    pila: Mutex<(u64, Vec<Hecho>)>,
    /// De una en una: dos `Ctrl+Z` seguidos no van a por la misma.
    turno: Mutex<()>,
}

/// Lo que desharía `Ctrl+Z` ahora.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PorDeshacer {
    /// El número de la acción en esta sesión.
    pub numero: u64,
    /// En palabras: «renombrar «a.md» a «b.md»».
    pub que: String,
}

impl Deshacer {
    /// Recuerda una acción. Devuelve su número; `None` si no cambió nada.
    pub(super) fn apuntar(
        &self,
        espacio: &str,
        clase: Clase,
        que: String,
        efectos: Vec<Efecto>,
    ) -> Option<u64> {
        if efectos.is_empty() {
            return None;
        }
        let mut p = self.pila.lock().ok()?;
        p.0 += 1;
        let numero = p.0;
        p.1.push(Hecho {
            numero,
            espacio: espacio.to_string(),
            clase,
            que,
            efectos,
            intentos: 0,
        });
        let sobran = p.1.len().saturating_sub(MAXIMO);
        p.1.drain(..sobran);
        Some(numero)
    }

    /// Una carpeta que se deja de compartir: lo suyo ya no se puede deshacer.
    pub(super) fn olvidar(&self, espacio: &str) {
        if let Ok(mut p) = self.pila.lock() {
            p.1.retain(|h| h.espacio != espacio);
        }
    }

    fn sacar(&self, numero: Option<u64>) -> Resultado<Option<Hecho>> {
        let mut p = self.pila.lock().map_err(texto)?;
        if let (Some(n), Some(h)) = (numero, p.1.last()) {
            if h.numero != n && p.1.iter().any(|x| x.numero == n) {
                return Err(format!(
                    "Después has hecho otra cosa: antes hay que deshacer {}.",
                    h.que
                ));
            }
        }
        if numero.is_some_and(|n| p.1.last().is_none_or(|h| h.numero != n)) {
            return Err("Eso ya no se puede deshacer desde aquí.".into());
        }
        Ok(p.1.pop())
    }

    /// Vuelve a su sitio (mientras tanto puede haberse hecho otra cosa).
    fn devolver(&self, h: Hecho) {
        if let Ok(mut p) = self.pila.lock() {
            let i = p.1.partition_point(|x| x.numero < h.numero);
            p.1.insert(i, h);
        }
    }

    pub(super) fn siguiente(&self) -> Option<PorDeshacer> {
        let p = self.pila.lock().ok()?;
        p.1.last().map(|h| PorDeshacer {
            numero: h.numero,
            que: h.que.clone(),
        })
    }
}

/// Por qué no se ha deshecho.
enum No {
    /// Ha cambiado: no se podrá.
    Nunca(String),
    /// Ahora no: se puede volver a intentar.
    Ahora(String),
}

impl From<String> for No {
    fn from(t: String) -> Self {
        No::Ahora(t)
    }
}

fn ahora_no<E: std::fmt::Display>(e: E) -> No {
    No::Ahora(e.to_string())
}

/// «3 elementos» o «informe.md», para el menú.
pub(super) fn cosas(nombre: &str, n: usize) -> String {
    if n == 1 {
        format!("«{nombre}»")
    } else {
        format!("{n} elementos")
    }
}

/// El nombre de algo, esté donde esté.
fn nombre(l: &Lector, id: &[u8; 16]) -> String {
    atmosphere_core::papelera::ruta_completa(l.conexion(), id)
        .ok()
        .flatten()
        .and_then(|r| r.rsplit('/').next().map(str::to_string))
        .unwrap_or_else(|| "Ese elemento".into())
}

/// El archivo en el disco no es el último que se vio: alguien lo acaba de cambiar.
fn recien_cambiado(l: &Lector, raiz: &std::path::Path, id: &[u8; 16]) -> Result<bool, No> {
    if l.es_carpeta(id).map_err(ahora_no)? {
        return Ok(false);
    }
    let Some(ruta) = l.ruta_de(id).map_err(ahora_no)? else {
        return Ok(true);
    };
    let Some(d) = super::vigilancia::en_disco(raiz, &ruta) else {
        return Ok(true);
    };
    Ok(visto(l.conexion(), id)
        .map_err(ahora_no)?
        .is_none_or(|v| v != (d.tamano, d.mtime_ns)))
}

/// Si ese efecto se puede deshacer: todo sigue como quedó.
fn comprobar(l: &Lector, raiz: &std::path::Path, e: &Efecto) -> Result<(), No> {
    let c = l.conexion();
    let ya_no_esta = |id: &[u8; 16]| {
        No::Nunca(format!(
            "«{}» ya no está: después se ha borrado o enviado a la papelera.",
            nombre(l, id)
        ))
    };
    match e {
        Efecto::Movido { id, ahora, .. } | Efecto::Carpeta { id, ahora } => {
            let hoy = sitio(c, id)
                .map_err(ahora_no)?
                .ok_or_else(|| ya_no_esta(id))?;
            if hoy != *ahora {
                return Err(No::Nunca(format!(
                    "«{}» ya no está donde se dejó: después se ha movido o ha cambiado de nombre.",
                    ahora.1
                )));
            }
        }
        Efecto::Nuevo { id, seq } => {
            let hoy = sitio(c, id)
                .map_err(ahora_no)?
                .ok_or_else(|| ya_no_esta(id))?;
            if cambio_desde(c, id, *seq).map_err(ahora_no)? || recien_cambiado(l, raiz, id)? {
                return Err(No::Nunca(format!(
                    "«{}» ha cambiado después. Si no lo quieres, envíalo a la papelera.",
                    hoy.1
                )));
            }
        }
        Efecto::Enviado { id } => {
            if !en_la_papelera(c, id).map_err(ahora_no)? {
                return Err(No::Nunca(format!(
                    "«{}» ya no está en la papelera.",
                    nombre(l, id)
                )));
            }
        }
        Efecto::Version { id, antes, puesta } => {
            let hoy = sitio(c, id)
                .map_err(ahora_no)?
                .ok_or_else(|| ya_no_esta(id))?;
            let v = l.versiones(id).map_err(ahora_no)?;
            let de = |n: i64| v.iter().find(|x| x.numero == n);
            let igual = v.iter().find(|x| x.actual).is_some_and(|a| {
                a.numero == *puesta
                    || (a.huella.is_some() && a.huella == de(*puesta).and_then(|p| p.huella))
            });
            if !igual || recien_cambiado(l, raiz, id)? {
                return Err(No::Nunca(format!(
                    "«{}» ha cambiado después. Las versiones de antes están en su historial.",
                    hoy.1
                )));
            }
            if !de(*antes).is_some_and(|x| x.conservada) {
                return Err(No::Nunca(format!(
                    "La versión {antes} de «{}» ya no se conserva.",
                    hoy.1
                )));
            }
        }
        Efecto::Proteccion { id, .. } => {
            sitio(c, id)
                .map_err(ahora_no)?
                .ok_or_else(|| ya_no_esta(id))?;
        }
    }
    Ok(())
}

/// Lo que se va diciendo al deshacer.
#[derive(Default)]
struct Cuenta {
    ids: Vec<String>,
    /// Restaurados con otro nombre porque el suyo estaba ocupado.
    otro_nombre: Vec<String>,
    version: Option<i64>,
    /// El nombre que vuelve a tener el último renombrado o movido.
    nombre: String,
}

impl Nucleo {
    /// `Ctrl+Z`: deshace la última acción de esta sesión, como un cambio nuevo. `None` si no
    /// hay nada que deshacer.
    ///
    /// # Errors
    ///
    /// Si ya no se puede (algo ha cambiado después) o no se puede ahora mismo.
    pub fn deshacer(&self) -> Resultado<Option<OrganizadoVista>> {
        self.deshacer_con(None)
    }

    /// «Deshacer» en la notificación de la acción `numero`: solo si es la última.
    ///
    /// # Errors
    ///
    /// Los de [`Nucleo::deshacer`], o si después se ha hecho otra cosa.
    pub fn deshacer_la(&self, numero: u64) -> Resultado<Option<OrganizadoVista>> {
        self.deshacer_con(Some(numero))
    }

    /// Lo que desharía `Ctrl+Z`.
    pub fn por_deshacer(&self) -> Option<PorDeshacer> {
        self.deshacer.siguiente()
    }

    fn deshacer_con(&self, numero: Option<u64>) -> Resultado<Option<OrganizadoVista>> {
        let _turno = self.deshacer.turno.lock().map_err(texto)?;
        let Some(mut h) = self.deshacer.sacar(numero)? else {
            return Ok(None);
        };
        let mut cuenta = Cuenta::default();
        let eran = h.efectos.len();
        match self.volver_atras(&h.espacio, &mut h.efectos, &mut cuenta) {
            Ok(()) => Ok(Some(OrganizadoVista {
                aviso: aviso(h.clase, eran, &cuenta),
                ids: cuenta.ids,
                deshacer: false,
                numero: None,
            })),
            Err(no) => {
                let a_medias = h.efectos.len() < eran;
                let mut t = match no {
                    No::Nunca(t) => t,
                    No::Ahora(t) => {
                        h.intentos += 1;
                        // Que una que nunca sale no tape a las de antes.
                        if h.intentos < 3 {
                            self.deshacer.devolver(h);
                        }
                        t
                    }
                };
                if a_medias {
                    t.push_str(" Lo demás sí se ha deshecho.");
                }
                Err(t)
            }
        }
    }

    /// Deshace los efectos, del último al primero, y quita de la lista los que van quedando
    /// deshechos.
    fn volver_atras(
        &self,
        espacio: &str,
        efectos: &mut Vec<Efecto>,
        cuenta: &mut Cuenta,
    ) -> Result<(), No> {
        {
            let (l, _, raiz) = self.lector_y_cola(espacio)?;
            for e in efectos.iter() {
                comprobar(&l, &raiz, e)?;
            }
        }
        while let Some(ultimo) = efectos.last().cloned() {
            // Los seguidos de la misma clase, de una vez: un cambio.
            let clase = std::mem::discriminant(&ultimo);
            let desde = efectos
                .iter()
                .rposition(|e| std::mem::discriminant(e) != clase)
                .map_or(0, |i| i + 1);
            match ultimo {
                Efecto::Movido { .. } => {
                    self.mover_de_vuelta(espacio, &efectos[desde..], cuenta)?;
                    efectos.truncate(desde);
                }
                Efecto::Nuevo { .. } => self.quitar_nuevos(espacio, efectos, desde, cuenta)?,
                Efecto::Proteccion { si, .. } => {
                    let ids: Vec<[u8; 16]> = efectos[desde..]
                        .iter()
                        .filter_map(|e| match e {
                            Efecto::Proteccion { id, .. } => Some(*id),
                            _ => None,
                        })
                        .collect();
                    let (_, cola, _) = self.lector_y_cola(espacio)?;
                    cuenta.ids.extend(ids.iter().map(hex));
                    cola.proteger(ids, !si)?;
                    efectos.truncate(desde);
                }
                Efecto::Carpeta { id, ahora } => {
                    self.quitar_carpeta(espacio, id, &ahora)?;
                    efectos.pop();
                }
                Efecto::Enviado { id } => {
                    let r = self.restaurar_uno(espacio, &id)?;
                    cuenta.otro_nombre.extend(r.renombrado);
                    cuenta.ids.push(hex(&id));
                    efectos.pop();
                }
                Efecto::Version { id, antes, .. } => {
                    cuenta.version = Some(self.volver_a_version(espacio, id, antes)?);
                    cuenta.ids.push(hex(&id));
                    efectos.pop();
                }
            }
        }
        Ok(())
    }

    fn mover_de_vuelta(
        &self,
        espacio: &str,
        efectos: &[Efecto],
        cuenta: &mut Cuenta,
    ) -> Result<(), No> {
        let pares: Vec<Destino> = efectos
            .iter()
            .rev()
            .filter_map(|e| match e {
                Efecto::Movido { id, antes, .. } => Some((*id, antes.0, antes.1.clone())),
                _ => None,
            })
            .collect();
        let (l, cola, raiz) = self.lector_y_cola(espacio)?;
        for (id, padre, n) in &pares {
            if sitio(l.conexion(), padre).map_err(ahora_no)?.is_none()
                && *padre != l.datos().map_err(ahora_no)?.raiz_file_id
            {
                return Err(No::Nunca(format!(
                    "La carpeta donde estaba «{n}» ya no existe."
                )));
            }
            if let Err(x) = l.comprobar_destino(Some(id), padre, n).map_err(ahora_no)? {
                return Err(No::Nunca(x.to_string()));
            }
        }
        super::organizar::mover(l, &cola, &raiz, &pares)?;
        cuenta.nombre = pares.first().map(|p| p.2.clone()).unwrap_or_default();
        cuenta.ids.extend(pares.iter().rev().map(|p| hex(&p.0)));
        Ok(())
    }

    fn quitar_nuevos(
        &self,
        espacio: &str,
        efectos: &mut Vec<Efecto>,
        desde: usize,
        cuenta: &mut Cuenta,
    ) -> Result<(), No> {
        let ids: Vec<[u8; 16]> = efectos[desde..]
            .iter()
            .filter_map(|e| match e {
                Efecto::Nuevo { id, .. } => Some(*id),
                _ => None,
            })
            .collect();
        let (l, cola, raiz) = self.lector_y_cola(espacio)?;
        let (enviados, error) = super::papelera::enviar(l, &cola, &raiz, &ids)?;
        let mut i = 0;
        efectos.retain(|e| {
            i += 1;
            !(i > desde && matches!(e, Efecto::Nuevo { id, .. } if enviados.contains(id)))
        });
        cuenta.ids.extend(enviados.iter().map(hex));
        match error {
            Some(e) => Err(No::Ahora(e)),
            None => Ok(()),
        }
    }

    fn quitar_carpeta(&self, espacio: &str, id: [u8; 16], ahora: &Sitio) -> Result<(), No> {
        let (l, cola, raiz) = self.lector_y_cola(espacio)?;
        let ruta = l
            .ruta_de(&id)
            .map_err(ahora_no)?
            .ok_or_else(|| No::Nunca(format!("«{}» ya no está.", ahora.1)))?;
        drop(l);
        disco::quitar_carpeta_vacia(&raiz, &ruta).map_err(|e| match e {
            ErrorOrganizar::Existe => {
                No::Nunca("La carpeta ya tiene algo dentro: no se deshace.".into())
            }
            otro => No::Ahora(en_palabras(&otro)),
        })?;
        // HU-1.43: quitada del disco y todavía en la lista.
        atmosphere_core::fallos::punto("deshacer-carpeta");
        cola.quitar_carpeta_nueva(id, &ruta)?;
        Ok(())
    }
}

/// La notificación de lo deshecho.
fn aviso(clase: Clase, eran: usize, c: &Cuenta) -> String {
    let mut t = match clase {
        Clase::Renombrar => format!("Renombrado deshecho: vuelve a ser «{}»", c.nombre),
        Clase::Mover if eran == 1 => {
            format!("Movimiento deshecho: «{}» está donde estaba", c.nombre)
        }
        Clase::Mover => format!("Movimiento deshecho: {eran} elementos están donde estaban"),
        Clase::Carpeta => "Carpeta nueva deshecha".into(),
        Clase::Papelera if eran == 1 => "Restaurado de la papelera".into(),
        Clase::Papelera => format!("{eran} elementos restaurados de la papelera"),
        Clase::Anadir => "Deshecho: lo añadido está en la papelera".into(),
        Clase::Restaurar => "Deshecho: vuelve a estar en la papelera".into(),
        Clase::Version => match c.version {
            Some(v) => format!("Restauración deshecha: es la v{v}, con lo que había antes"),
            None => "Restauración deshecha".into(),
        },
        Clase::Proteger => "Protección como estaba".into(),
    };
    if !c.otro_nombre.is_empty() {
        t.push_str(&format!(
            " (con otro nombre porque el suyo estaba ocupado: {})",
            c.otro_nombre.join(", ")
        ));
    }
    t
}
