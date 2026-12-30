//! El freno de seguridad en la ventana (set P de la fase 1, HU-1.39; V-10, V-07-E13, A-16;
//! ARQ 6.7, `D-44`, `D-91`). Quien cuenta es [`atmosphere_core::freno`], dentro del escritor de
//! cada carpeta; aquí se enseña, se decide y se restaura.
//!
//! **«Restaurar lo eliminado»** saca de la papelera, una a una, las cosas que se borraron en la
//! ráfaga y siguen borradas. Si se corta a mitad (o la app muere), la tarjeta sigue pendiente y
//! al repetirlo sigue con lo que falte.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use atmosphere_core::cola::Decision;
use atmosphere_core::espacio::{ahora_ms, Lector};
use atmosphere_core::freno::{self, Evento, Tipo};
use serde::Serialize;

use super::espacios::{hex, Abierto};
use super::{texto, Nucleo, Resultado};

/// Tarjetas ya resueltas que se enseñan por carpeta.
const RESUELTAS: usize = 20;
/// Filas de «Ver los cambios».
const FILAS: usize = 1_000;
/// Rutas que se listan al terminar de restaurar.
const LISTADAS: usize = 200;

/// Una restauración de lo eliminado en marcha.
#[derive(Debug, Default)]
pub(super) struct Estado {
    restaurando: AtomicBool,
    hechos: AtomicU64,
    total: AtomicU64,
}

/// El freno de una carpeta, para la barra lateral y Tareas.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct InfoFreno {
    /// Tarjetas pendientes de decidir (EE-04).
    pub pendientes: u64,
    /// La última que saltó, para avisar de lo nuevo (A-16).
    pub ultimo: i64,
    /// «Restaurar lo eliminado» en marcha: elementos hechos y en total.
    pub restaurando: Option<(u64, u64)>,
}

/// Una tarjeta de V-10-E02.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TarjetaFreno {
    /// Carpeta compartida (identificador y nombre).
    pub espacio: String,
    /// Su nombre.
    pub carpeta: String,
    /// Identificador de la tarjeta en su carpeta.
    pub evento: i64,
    /// `disco` (fuera de Atmosphere) o `interfaz`.
    pub origen: &'static str,
    /// `rafaga`, `dia` o `semana`: qué límite se pasó.
    pub periodo: &'static str,
    /// Cuándo empezó (ms).
    pub desde_ms: i64,
    /// El último cambio (ms).
    pub hasta_ms: i64,
    /// Archivos eliminados.
    pub eliminados: u64,
    /// Archivos modificados.
    pub modificados: u64,
    /// `activo`, `aceptado` o `revertido`.
    pub estado: String,
    /// Cuándo se decidió (ms).
    pub decidido_ms: Option<i64>,
    /// Archivos recuperados, si se restauró.
    pub recuperados: Option<u64>,
    /// Los que no se pudo.
    pub no_recuperables: Option<u64>,
}

/// La vista Aprobaciones (V-10).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AprobacionesVista {
    /// Las pendientes, la más reciente primero.
    pub pendientes: Vec<TarjetaFreno>,
    /// Las últimas ya resueltas.
    pub resueltas: Vec<TarjetaFreno>,
    /// El número del ajuste (0: desactivado).
    pub numero: u32,
}

/// Una fila de «Ver los cambios» (V-10-E03).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CambioFreno {
    /// Archivo (hexadecimal).
    pub id: String,
    /// Ruta.
    pub ruta: String,
    /// `eliminado` o `modificado`.
    pub tipo: &'static str,
    /// Cuándo (ms).
    pub fecha_ms: i64,
    /// Está ahora en la carpeta.
    pub vivo: bool,
    /// Si lo de antes se puede recuperar.
    pub recuperable: bool,
}

/// «Ver los cambios».
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CambiosFreno {
    /// Las primeras, por ruta.
    pub filas: Vec<CambioFreno>,
    /// Cuántas hay.
    pub total: u64,
    /// Eliminados que se pueden recuperar y siguen en la papelera.
    pub por_recuperar: u64,
    /// Eliminados que no se pueden recuperar.
    pub no_recuperables: u64,
}

/// Lo que dejó «Restaurar lo eliminado».
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RestauradoFreno {
    /// Archivos recuperados.
    pub recuperados: u64,
    /// Los que no se pudo.
    pub no_recuperables: u64,
    /// Sus rutas (las primeras).
    pub lista: Vec<String>,
    /// En palabras.
    pub aviso: String,
    /// Algo falló y la tarjeta sigue pendiente.
    pub error: Option<String>,
}

fn n_archivos(n: u64) -> String {
    if n == 1 {
        "1 archivo".into()
    } else {
        format!("{n} archivos")
    }
}

impl TarjetaFreno {
    fn de(a: &Abierto, e: Evento) -> Self {
        TarjetaFreno {
            espacio: hex(&a.space_id()),
            carpeta: a.nombre().to_string(),
            evento: e.id,
            origen: e.origen.nombre(),
            periodo: e.periodo.nombre(),
            desde_ms: e.desde_ms,
            hasta_ms: e.hasta_ms,
            eliminados: e.eliminados,
            modificados: e.modificados,
            estado: e.estado,
            decidido_ms: e.decidido_ms,
            recuperados: e.recuperados,
            no_recuperables: e.no_recuperables,
        }
    }
}

impl Estado {
    /// Los avisos pendientes y el último, de la lista.
    pub(super) fn pendientes(l: &Lector) -> Option<(u64, i64)> {
        l.conexion()
            .query_row(
                "SELECT count(*), coalesce(max(event_id), 0) FROM brake_events
                  WHERE state = 'activo' AND origin_kind <> 'miembro'",
                [],
                |f| Ok((f.get::<_, i64>(0)?.unsigned_abs(), f.get(1)?)),
            )
            .ok()
    }

    pub(super) fn info(&self, (pendientes, ultimo): (u64, i64)) -> InfoFreno {
        InfoFreno {
            pendientes,
            ultimo,
            restaurando: self.restaurando.load(Ordering::SeqCst).then(|| {
                (
                    self.hechos.load(Ordering::SeqCst),
                    self.total.load(Ordering::SeqCst),
                )
            }),
        }
    }
}

/// Deja de marcar la restauración como en marcha, pase lo que pase.
struct EnMarcha<'a>(&'a Estado);

impl Drop for EnMarcha<'_> {
    fn drop(&mut self) {
        self.0.restaurando.store(false, Ordering::SeqCst);
    }
}

impl Nucleo {
    /// Lee el ajuste al arrancar.
    pub(super) fn cargar_freno(&self) {
        if let Ok((n, desde)) = self.con_equipo(|e| e.freno(ahora_ms()).map_err(texto)) {
            self.guardian.freno.numero.store(n, Ordering::SeqCst);
            self.guardian.freno.desde.store(desde, Ordering::SeqCst);
        }
    }

    /// V-13: el número del freno (0: desactivado).
    pub fn numero_freno(&self) -> u32 {
        self.guardian.freno.numero.load(Ordering::SeqCst)
    }

    /// V-13: cambia el número del freno. Vale al momento en todas las carpetas.
    ///
    /// # Errors
    ///
    /// Si no es un número válido o no se puede guardar.
    pub fn cambiar_numero_freno(&self, numero: u32) -> Resultado<u32> {
        if numero > freno::MAXIMO {
            return Err(format!("Pon un número entre 0 y {}.", freno::MAXIMO));
        }
        let (n, desde) = self.con_equipo(|e| e.poner_freno(numero, ahora_ms()).map_err(texto))?;
        self.guardian.freno.numero.store(n, Ordering::SeqCst);
        self.guardian.freno.desde.store(desde, Ordering::SeqCst);
        let equipo = self.id_del_equipo()?;
        for a in self.abiertos() {
            if a.interna().is_some() {
                a.cola(equipo)?.poner_freno(n, desde)?;
            }
        }
        Ok(n)
    }

    /// V-10: lo que espera una decisión, y lo último resuelto.
    pub fn aprobaciones(&self) -> AprobacionesVista {
        let mut v = AprobacionesVista {
            pendientes: Vec::new(),
            resueltas: Vec::new(),
            numero: self.numero_freno(),
        };
        for a in self.abiertos() {
            let Some(l) = a.interna().and_then(|i| Lector::abrir(i).ok()) else {
                continue;
            };
            let mut resueltas = 0;
            for e in freno::eventos(l.conexion()).unwrap_or_default() {
                if e.estado == "activo" {
                    v.pendientes.push(TarjetaFreno::de(&a, e));
                } else if resueltas < RESUELTAS {
                    resueltas += 1;
                    v.resueltas.push(TarjetaFreno::de(&a, e));
                }
            }
        }
        v.pendientes.sort_by_key(|t| std::cmp::Reverse(t.hasta_ms));
        v.resueltas
            .sort_by_key(|t| std::cmp::Reverse(t.decidido_ms));
        v
    }

    fn lector_del_freno(&self, espacio: &str, evento: i64) -> Resultado<(Lector, Evento)> {
        let a = self.abierto(espacio)?;
        let interna = a
            .interna()
            .ok_or("La carpeta compartida no está disponible.")?;
        let l = Lector::abrir(interna).map_err(texto)?;
        let e = freno::evento(l.conexion(), evento)
            .map_err(texto)?
            .ok_or("Ese aviso ya no existe.")?;
        Ok((l, e))
    }

    /// V-10-E03 «Ver los cambios».
    ///
    /// # Errors
    ///
    /// Si la carpeta no está disponible o la tarjeta no existe.
    pub fn cambios_del_freno(&self, espacio: &str, evento: i64) -> Resultado<CambiosFreno> {
        let (l, e) = self.lector_del_freno(espacio, evento)?;
        let (v, total) = freno::afectados(l.conexion(), &e, None).map_err(texto)?;
        let borrado = |recuperable: bool| {
            v.iter()
                .filter(|x| x.tipo == Tipo::Eliminado && !x.vivo && x.recuperable == recuperable)
                .count() as u64
        };
        Ok(CambiosFreno {
            por_recuperar: borrado(true),
            no_recuperables: borrado(false),
            total,
            filas: v
                .into_iter()
                .take(FILAS)
                .map(|x| CambioFreno {
                    id: hex(&x.file_id),
                    ruta: x.ruta,
                    tipo: match x.tipo {
                        Tipo::Eliminado => "eliminado",
                        Tipo::Modificado => "modificado",
                    },
                    fecha_ms: x.fecha_ms,
                    vivo: x.vivo,
                    recuperable: x.recuperable,
                })
                .collect(),
        })
    }

    /// V-10-E04 «Entendido»: da los cambios por buenos.
    ///
    /// # Errors
    ///
    /// Si la carpeta no está disponible. Si ya estaba decidido, no hace nada.
    pub fn aceptar_freno(&self, espacio: &str, evento: i64) -> Resultado<()> {
        let a = self.abierto(espacio)?;
        a.cola(self.id_del_equipo()?)?
            .decidir_freno(evento, Decision::Aceptar)
            .map(|_| ())
    }

    /// V-10-E04 «Restaurar lo eliminado»: saca de la papelera lo que se borró en la ráfaga.
    ///
    /// # Errors
    ///
    /// Si la carpeta no está disponible, ya se decidió o ya se está restaurando.
    pub fn restaurar_freno(&self, espacio: &str, evento: i64) -> Resultado<RestauradoFreno> {
        let a = self.abierto(espacio)?;
        let cola = a.cola(self.id_del_equipo()?)?;
        let (l, e) = self.lector_del_freno(espacio, evento)?;
        if e.estado != "activo" {
            return Err("Eso ya está resuelto.".into());
        }
        let est = a.freno();
        if est.restaurando.swap(true, Ordering::SeqCst) {
            return Err("Ya se está restaurando.".into());
        }
        let _marca = EnMarcha(est);
        let cuales = freno::por_restaurar(l.conexion(), &e).map_err(texto)?;
        est.hechos.store(0, Ordering::SeqCst);
        est.total.store(cuales.len() as u64, Ordering::SeqCst);
        drop(l);
        let mut error = None;
        for id in &cuales {
            if a.parada() {
                error = Some("Se ha parado antes de terminar.".to_string());
                break;
            }
            match self.restaurar_uno(espacio, id) {
                Ok(_) => {}
                // Lo que no se puede recuperar se cuenta al final; lo demás es un fallo.
                Err(m) if m.starts_with("No se puede recuperar") => {}
                Err(m) => error = error.or(Some(m)),
            }
            est.hechos.fetch_add(1, Ordering::SeqCst);
            // HU-1.43: a mitad de restaurar lo eliminado.
            atmosphere_core::fallos::punto("freno-uno");
        }
        // Lo que dice el resultado sale de cómo ha quedado, también si es la segunda vez.
        let (l, e) = self.lector_del_freno(espacio, evento)?;
        let (v, _) = freno::afectados(l.conexion(), &e, None).map_err(texto)?;
        drop(l);
        let eliminados = v.iter().filter(|x| x.tipo == Tipo::Eliminado);
        let recuperados = eliminados.clone().filter(|x| x.vivo).count() as u64;
        let faltan: Vec<&str> = eliminados
            .filter(|x| !x.vivo)
            .map(|x| x.ruta.as_str())
            .collect();
        let no_recuperables = faltan.len() as u64;
        let mut aviso = if recuperados == 0 {
            "No se ha podido recuperar nada".to_string()
        } else {
            format!(
                "{} {}",
                n_archivos(recuperados),
                if recuperados == 1 {
                    "recuperado"
                } else {
                    "recuperados"
                }
            )
        };
        if no_recuperables > 0 {
            aviso.push_str(&format!(
                ". {} no se {} recuperar",
                n_archivos(no_recuperables),
                if no_recuperables == 1 {
                    "ha podido"
                } else {
                    "han podido"
                }
            ));
        }
        if error.is_none() {
            cola.decidir_freno(
                evento,
                Decision::Restaurado {
                    recuperados,
                    no_recuperables,
                },
            )?;
        }
        Ok(RestauradoFreno {
            recuperados,
            no_recuperables,
            lista: faltan
                .into_iter()
                .take(LISTADAS)
                .map(str::to_string)
                .collect(),
            aviso,
            error,
        })
    }
}
