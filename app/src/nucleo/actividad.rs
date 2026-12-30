//! V-05 Actividad (set I de la fase 1, HU-1.36): el registro de una carpeta compartida, o
//! de todas juntas, con filtros y por páginas. Las palabras las pone la ventana a partir del
//! tipo ([`atmosphere_core::actividad`]).

use std::collections::BTreeMap;

use atmosphere_core::actividad::{self, Filtro, POR_PAGINA};
use atmosphere_core::db::rusqlite::params;
use atmosphere_core::db::rusqlite::OptionalExtension;
use atmosphere_core::espacio::Lector;
use atmosphere_core::identidad;
use serde::{Deserialize, Serialize};

use super::espacios::{hex, id};
use super::{texto, Nucleo, Resultado};

/// Los filtros, como llegan de la ventana (V-05-E02).
#[derive(Debug, Clone, Default, Deserialize)]
pub struct FiltroVista {
    /// Tipos; vacío = todos.
    #[serde(default)]
    pub tipos: Vec<String>,
    /// Desde (ms).
    pub desde: Option<i64>,
    /// Hasta (ms, sin incluir).
    pub hasta: Option<i64>,
    /// Carpeta dentro de la carpeta compartida (solo con una carpeta compartida).
    #[serde(default)]
    pub carpeta: String,
    /// Solo avisos.
    #[serde(default)]
    pub solo_avisos: bool,
}

/// Una fila (V-05-E03).
#[derive(Debug, Clone, Serialize)]
pub struct EntradaVista {
    /// Carpeta compartida (hexadecimal).
    pub espacio: String,
    /// Su nombre.
    pub carpeta_compartida: String,
    /// Nº de entrada del registro.
    pub log_id: i64,
    /// Fecha (ms).
    pub fecha: i64,
    /// Tipo (ver `core::actividad`).
    pub tipo: String,
    /// Acción tal cual.
    pub accion: String,
    /// Resultado tal cual.
    pub resultado: String,
    /// Elemento (ruta).
    pub elemento: String,
    /// Marca («v3», «v2, sobrescrita»…).
    pub marca: Option<String>,
    /// Archivo o carpeta (hexadecimal).
    pub id: Option<String>,
    /// Nº de cambio (revisión).
    pub seq: Option<i64>,
    /// `Este equipo`, o la huella corta de otro.
    pub equipo: String,
    /// Aviso (V-05-E04).
    pub aviso: bool,
    /// En un «posible duplicado», el archivo igual que ya estaba (HU-1.32).
    pub duplicado_de: Option<super::CopiaVista>,
}

/// Una página.
#[derive(Debug, Clone, Serialize)]
pub struct ActividadVista {
    /// Entradas, la más reciente primero.
    pub entradas: Vec<EntradaVista>,
    /// Entradas con estos filtros, en total.
    pub total: u64,
    /// Para pedir la siguiente: por cada carpeta, el `log_id` por debajo del que seguir.
    /// `None`: no hay más.
    pub siguiente: Option<BTreeMap<String, i64>>,
    /// Los tipos que se pueden filtrar, en orden.
    pub tipos: Vec<&'static str>,
}

/// Dónde está ahora lo de una entrada («Ir al elemento»).
#[derive(Debug, Clone, Serialize)]
pub struct UbicacionVista {
    /// Ruta actual (con `/`), o `None` si ya no existe.
    pub ruta: Option<String>,
    /// Si es una carpeta.
    pub carpeta: bool,
    /// La carpeta donde está (hexadecimal; vacío = la raíz), para abrirla en el explorador.
    pub padre: Option<String>,
    /// Cuántos hay delante de él en esa carpeta, por nombre: la ventana sabe hasta dónde
    /// cargar para enseñarlo. `None` si ya no existe o es la raíz.
    pub puesto: Option<u64>,
}

impl Nucleo {
    /// V-05: una página de la actividad de una carpeta compartida (`espacio`) o de todas
    /// (`None`), con `desde` = lo que devolvió la página anterior en `siguiente`.
    pub fn actividad(
        &self,
        espacio: Option<&str>,
        filtro: &FiltroVista,
        desde: Option<&BTreeMap<String, i64>>,
    ) -> Resultado<ActividadVista> {
        let este = self.id_del_equipo().ok();
        let abiertas = match espacio {
            Some(e) => vec![self.abierto(e)?],
            None => self.abiertos(),
        };
        let f = Filtro {
            tipos: filtro.tipos.clone(),
            desde_ms: filtro.desde,
            hasta_ms: filtro.hasta,
            // La carpeta dentro solo tiene sentido en una carpeta compartida.
            carpeta: if espacio.is_some() {
                filtro.carpeta.clone()
            } else {
                String::new()
            },
            solo_avisos: filtro.solo_avisos,
        };
        let mut total = 0u64;
        // (fecha, espacio, entrada) de todas; quedan las POR_PAGINA más recientes.
        let mut todas: Vec<EntradaVista> = Vec::new();
        let mut con_mas: BTreeMap<String, bool> = BTreeMap::new();
        for a in &abiertas {
            let Some(interna) = a.interna() else {
                continue;
            };
            let sid = hex(&a.space_id());
            // Con varias páginas, una carpeta que ya no tiene más no se vuelve a pedir.
            let antes = match desde {
                Some(m) => match m.get(&sid) {
                    Some(x) => Some(*x),
                    None => continue,
                },
                None => None,
            };
            let l = Lector::abrir(interna).map_err(texto)?;
            let p = l.actividad(&f, antes, POR_PAGINA).map_err(texto)?;
            total += p.total;
            con_mas.insert(sid.clone(), p.siguiente.is_some());
            for e in p.entradas {
                todas.push(EntradaVista {
                    espacio: sid.clone(),
                    carpeta_compartida: a.nombre().to_string(),
                    log_id: e.log_id,
                    fecha: e.fecha_ms,
                    tipo: e.tipo,
                    accion: e.accion,
                    resultado: e.resultado,
                    elemento: e.elemento,
                    marca: e.marca,
                    id: e.file_id.as_ref().map(hex),
                    seq: e.seq,
                    equipo: match e.equipo {
                        Some(x) if Some(x) == este => "Este equipo".into(),
                        Some(x) => identidad::huella_corta(&x),
                        None => "—".into(),
                    },
                    aviso: e.aviso,
                    duplicado_de: e
                        .duplicado_de
                        .map(|(i, ruta)| super::CopiaVista { id: hex(&i), ruta }),
                });
            }
        }
        todas.sort_by(|a, b| {
            b.fecha
                .cmp(&a.fecha)
                .then_with(|| a.espacio.cmp(&b.espacio))
                .then_with(|| b.log_id.cmp(&a.log_id))
        });
        // Por cada carpeta, por dónde seguir: si alguna de las suyas que se pidieron no ha
        // entrado en esta página, por debajo de la última suya que sí (o desde donde estaba);
        // si entraron todas, desde donde dijo su página, o nada si no tenía más.
        let pedidas: BTreeMap<String, usize> = todas.iter().fold(BTreeMap::new(), |mut m, e| {
            *m.entry(e.espacio.clone()).or_insert(0) += 1;
            m
        });
        todas.truncate(POR_PAGINA);
        let mut siguiente: BTreeMap<String, i64> = BTreeMap::new();
        for (sid, mas) in &con_mas {
            let suyas: Vec<i64> = todas
                .iter()
                .filter(|e| &e.espacio == sid)
                .map(|e| e.log_id)
                .collect();
            let fuera = pedidas.get(sid).copied().unwrap_or(0) > suyas.len();
            if fuera {
                let anterior = desde.and_then(|m| m.get(sid).copied()).unwrap_or(i64::MAX);
                siguiente.insert(sid.clone(), suyas.iter().copied().min().unwrap_or(anterior));
            } else if *mas {
                if let Some(u) = suyas.iter().copied().min() {
                    siguiente.insert(sid.clone(), u);
                }
            }
        }
        Ok(ActividadVista {
            entradas: todas,
            total,
            siguiente: (!siguiente.is_empty()).then_some(siguiente),
            tipos: actividad::TIPOS.to_vec(),
        })
    }

    /// «Ir al elemento» (V-05-E05): dónde está ahora.
    pub fn ubicar(&self, espacio: &str, elemento: &str) -> Resultado<UbicacionVista> {
        let a = self.abierto(espacio)?;
        let interna = a
            .interna()
            .ok_or_else(|| "La carpeta compartida no está disponible.".to_string())?;
        let l = Lector::abrir(interna).map_err(texto)?;
        let fid = id(elemento)?;
        let ruta = l.ruta_de(&fid).map_err(texto)?;
        let raiz = l.datos().map_err(texto)?.raiz_file_id;
        let fila: Option<(bool, Option<Vec<u8>>)> = l
            .conexion()
            .query_row(
                "SELECT kind = 'carpeta', parent_id FROM entries WHERE file_id = ?1",
                params![&fid[..]],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(texto)?;
        let carpeta = fila.as_ref().is_some_and(|f| f.0);
        let padre = match (&ruta, fila.and_then(|f| f.1)) {
            (Some(_), Some(p)) => {
                let p: [u8; 16] = p.try_into().map_err(|_| "identificador mal formado")?;
                Some(if p == raiz { String::new() } else { hex(&p) })
            }
            _ => None,
        };
        Ok(UbicacionVista {
            puesto: if ruta.is_some() {
                l.puesto(&fid).map_err(texto)?
            } else {
                None
            },
            ruta,
            carpeta,
            padre,
        })
    }
}
