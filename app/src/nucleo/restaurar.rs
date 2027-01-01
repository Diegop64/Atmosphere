//! Restaurar una versión desde la ventana (set G de la fase 1: HU-1.17, HU-1.25; A-07, A-13).
//!
//! [`Nucleo::restaurar`] escribe el contenido de la versión en un temporal junto al archivo
//! (fuera del escritor) y se lo pasa a la cola, que lo sustituye en dos pasos con el diario de
//! intenciones (`core::cola`, `D-69`). Si el archivo cambió en el disco sin que la app lo haya
//! guardado, primero se guarda ese cambio como versión y después se restaura (`DUD-38`). Si
//! otro programa lo tiene abierto, la restauración queda pendiente (también si se cierra la
//! app) y un hilo por carpeta (`atm-restaurar`) la reintenta cada vez más espaciado hasta que
//! el archivo se libera; [`Nucleo::cancelar_restauracion`] la anula.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use atmosphere_core::cola::{self, Cola, Restauracion};
use atmosphere_core::espacio::Lector;
use atmosphere_core::reconciliar::{self, Observado};
use serde::Serialize;

use super::deshacer::{Clase, Efecto};
use super::espacios::{hex, id, Abierto};
use super::{texto, Nucleo, Resultado};

/// Intentos seguidos si el archivo cambia en el disco mientras se restaura.
const INTENTOS: u32 = 3;
/// Esperas entre reintentos de una restauración pendiente: 1, 2, 4… hasta 30 s.
const ESPERA_MAX: Duration = Duration::from_secs(30);

/// Lo que pasó al restaurar (A-07, A-13).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RestauracionVista {
    /// `hecha` o `en_uso` (queda pendiente).
    pub estado: &'static str,
    /// La versión nueva, si se hizo.
    pub version: Option<i64>,
    /// Nombre del archivo.
    pub nombre: String,
    /// Qué número de acción es, para «Deshacer» (HU-1.47).
    pub numero: Option<u64>,
}

/// Una restauración pendiente, para Tareas y el historial.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PendienteVista {
    /// Archivo (hexadecimal).
    pub id: String,
    /// Ruta dentro de la carpeta compartida.
    pub ruta: String,
    /// Versión que se restaurará.
    pub desde: i64,
    /// Cuándo se pidió.
    pub pedida_ms: i64,
}

/// Las pendientes de un espacio, para la ventana.
pub(super) fn pendientes_vista(l: &Lector) -> Vec<PendienteVista> {
    l.restauraciones_pendientes()
        .unwrap_or_default()
        .into_iter()
        .map(|p| PendienteVista {
            id: hex(&p.file_id),
            ruta: p.ruta,
            desde: p.desde,
            pedida_ms: p.pedida_ms,
        })
        .collect()
}

/// Un intento: temporal, petición y, si el archivo cambió sin guardarse, guardarlo y volver a
/// empezar.
fn intentar(
    raiz: &Path,
    interna: &Path,
    cola: &Cola,
    file_id: [u8; 16],
    desde: i64,
) -> Resultado<Restauracion> {
    for _ in 0..INTENTOS {
        let l = Lector::abrir(interna).map_err(texto)?;
        let v = l
            .versiones(&file_id)
            .map_err(texto)?
            .into_iter()
            .find(|v| v.numero == desde)
            .ok_or_else(|| format!("La v{desde} no existe."))?;
        let (true, Some(huella)) = (v.conservada, v.huella) else {
            return Err(format!(
                "El contenido de la v{desde} no se conserva y no se puede restaurar."
            ));
        };
        let rel = l
            .camino(&file_id)
            .map_err(texto)?
            .ok_or_else(|| "Ese archivo ya no existe.".to_string())?[1..]
            .iter()
            .map(|(_, n)| n.as_str())
            .collect::<Vec<_>>()
            .join("/");
        drop(l);
        let destino = cola::ruta_en(raiz, &rel);
        let tmp = cola::preparar_temporal(interna, &destino, &huella, &v.guardado)
            .map_err(|e| format!("No se ha podido preparar la v{desde}: {e}"))?;
        // HU-1.43: el temporal escrito y forzado a disco, antes de apuntar la intención.
        atmosphere_core::fallos::punto("restaurar-temporal");
        match cola.restaurar(file_id, desde, raiz, &tmp)? {
            Restauracion::CambioEnDisco => {
                // Primero, ese cambio como versión (DUD-38).
                let obs = [Observado {
                    disco: super::vigilancia::en_disco(raiz, &rel),
                    ruta: rel,
                }];
                reconciliar::aplicar(cola, raiz, &obs, &mut |_, _| Vec::new())?;
            }
            otra => return Ok(otra),
        }
    }
    Err("El archivo no deja de cambiar en el disco: vuelve a intentarlo en un momento.".into())
}

impl Nucleo {
    /// A-07 «Restaurar»: crea una versión nueva con el contenido de la v`version` y la pone en
    /// el disco (HU-1.17). Si otro programa tiene el archivo abierto, queda pendiente y se
    /// completa sola al soltarlo (A-13, HU-1.25).
    ///
    /// # Errors
    ///
    /// Si la versión no se conserva, el archivo ya no existe o no deja de cambiar.
    pub fn restaurar(
        &self,
        espacio_id: &str,
        id_elemento: &str,
        version: i64,
    ) -> Resultado<RestauracionVista> {
        let a = self.abierto(espacio_id)?;
        let interna = a
            .interna()
            .ok_or_else(|| "La carpeta compartida no está disponible.".to_string())?
            .to_path_buf();
        if a.leyendo() {
            return Err("Espera a que termine de leer la carpeta para restaurar.".into());
        }
        let file_id = id(id_elemento)?;
        let equipo = self.id_del_equipo()?;
        let cola = a.cola(equipo)?;
        let nombre = Lector::abrir(&interna)
            .map_err(texto)?
            .detalle(&file_id)
            .map_err(texto)?
            .ok_or_else(|| "Ese archivo ya no existe.".to_string())?
            .nombre;
        match intentar(a.raiz(), &interna, &cola, file_id, version)? {
            Restauracion::Hecha {
                version: puesta, ..
            } => {
                // Lo que había justo antes (si había un cambio sin guardar, ya es su versión).
                let antes = Lector::abrir(&interna)
                    .and_then(|l| l.versiones(&file_id))
                    .map_err(texto)?
                    .iter()
                    .map(|v| v.numero)
                    .filter(|n| *n < puesta)
                    .max();
                let numero = antes.and_then(|antes| {
                    self.deshacer.apuntar(
                        espacio_id,
                        Clase::Version,
                        format!("restaurar la versión {version} de «{nombre}»"),
                        vec![Efecto::Version {
                            id: file_id,
                            antes,
                            puesta,
                        }],
                    )
                });
                Ok(RestauracionVista {
                    estado: "hecha",
                    version: Some(puesta),
                    nombre,
                    numero,
                })
            }
            Restauracion::EnUso => {
                reintentar_restauraciones(&a, equipo);
                Ok(RestauracionVista {
                    estado: "en_uso",
                    version: None,
                    nombre,
                    numero: None,
                })
            }
            Restauracion::CambioEnDisco => {
                Err("El archivo no deja de cambiar en el disco: vuelve a intentarlo.".into())
            }
        }
    }

    /// Deshacer una restauración: vuelve el contenido de la v`antes` como versión nueva. Si el
    /// archivo está en uso no se queda pendiente: se dice.
    pub(super) fn volver_a_version(
        &self,
        espacio_id: &str,
        file_id: [u8; 16],
        antes: i64,
    ) -> Resultado<i64> {
        let (_, cola, raiz) = self.lector_y_cola(espacio_id)?;
        match intentar(&raiz, cola.carpeta_interna(), &cola, file_id, antes)? {
            Restauracion::Hecha { version, .. } => Ok(version),
            Restauracion::EnUso => {
                cola.cancelar_restauracion(file_id)?;
                Err("Otro programa lo tiene abierto. Ciérralo y vuelve a intentarlo.".into())
            }
            Restauracion::CambioEnDisco => {
                Err("El archivo no deja de cambiar en el disco: vuelve a intentarlo.".into())
            }
        }
    }

    /// A-13 «Cancelar la restauración». `false` si ya no estaba pendiente (se completó).
    ///
    /// # Errors
    ///
    /// Si la carpeta no está disponible.
    pub fn cancelar_restauracion(&self, espacio_id: &str, id_elemento: &str) -> Resultado<bool> {
        let a = self.abierto(espacio_id)?;
        let cola = a.cola(self.id_del_equipo()?)?;
        cola.cancelar_restauracion(id(id_elemento)?)
    }
}

/// Si hay restauraciones pendientes en la carpeta y nadie las está reintentando, lanza el
/// hilo que lo hace (al abrir la app y cuando una se queda en uso).
pub(super) fn reintentar_restauraciones(a: &Arc<Abierto>, equipo: [u8; 32]) {
    let Some(interna) = a.interna().map(Path::to_path_buf) else {
        return;
    };
    let hay = Lector::abrir(&interna)
        .and_then(|l| l.restauraciones_pendientes())
        .is_ok_and(|p| !p.is_empty());
    if !hay
        || a.restaurando
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
    {
        return;
    }
    let Ok(cola) = a.cola(equipo) else {
        a.restaurando.store(false, Ordering::SeqCst);
        return;
    };
    let (a2, cerrando) = (a.clone(), a.parar().clone());
    let hilo = std::thread::Builder::new()
        .name("atm-restaurar".into())
        .spawn(move || {
            let a = a2;
            let mut espera = Duration::from_secs(1);
            'fuera: loop {
                let mut pasado = Duration::ZERO;
                while pasado < espera {
                    if cerrando.load(Ordering::SeqCst) {
                        break 'fuera;
                    }
                    std::thread::sleep(Duration::from_millis(100));
                    pasado += Duration::from_millis(100);
                }
                let pendientes = Lector::abrir(&interna)
                    .and_then(|l| l.restauraciones_pendientes())
                    .unwrap_or_default();
                if pendientes.is_empty() {
                    break;
                }
                let mut alguna = false;
                for p in pendientes {
                    if cerrando.load(Ordering::SeqCst) {
                        break 'fuera;
                    }
                    match intentar(a.raiz(), &interna, &cola, p.file_id, p.desde) {
                        Ok(Restauracion::Hecha { .. }) => {
                            a.restauradas.fetch_add(1, Ordering::SeqCst);
                            alguna = true;
                        }
                        Ok(_) => {}
                        Err(e) => {
                            // No se podrá nunca (la versión ya no se conserva, el archivo
                            // ya no está): se anula y se dice.
                            let _ = cola.cancelar_restauracion(p.file_id);
                            a.vigilancia().apuntar_error(format!(
                                "No se ha podido restaurar {} (v{}): {e}",
                                p.ruta, p.desde
                            ));
                        }
                    }
                }
                espera = if alguna {
                    Duration::from_secs(1)
                } else {
                    (espera * 2).min(ESPERA_MAX)
                };
            }
            a.restaurando.store(false, Ordering::SeqCst);
        });
    match hilo {
        Ok(h) => a.apuntar_hilo(h),
        Err(_) => a.restaurando.store(false, Ordering::SeqCst),
    }
}
