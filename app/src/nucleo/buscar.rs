//! Buscar por nombre en una carpeta compartida (HU-1.45; V-01-E10, V-01.c; `D-49`, `D-95`).

use std::time::Instant;

use atmosphere_core::buscar::Consulta;
use atmosphere_core::espacio::Lector;
use atmosphere_core::proteccion;
use serde::Serialize;

use super::espacios::{fila, hex, id, Fila};
use super::{texto, Nucleo, Resultado};

/// Lo más que se manda a la ventana de una vez.
const MAX_PAGINA: u64 = 500;

/// Un resultado: la fila de siempre y dónde está.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Hallado {
    /// Lo mismo que en la lista de su carpeta.
    #[serde(flatten)]
    pub fila: Fila,
    /// La carpeta donde está (hexadecimal; vacía, la raíz).
    pub en: String,
    /// Esa carpeta en palabras: «Proyectos › 2026 › facturas».
    pub ubicacion: String,
}

/// V-01.c.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BusquedaVista {
    /// Carpeta compartida.
    pub espacio: String,
    /// Dónde se ha buscado (hexadecimal; vacía, toda la carpeta compartida).
    pub carpeta: String,
    /// Su nombre.
    pub donde: String,
    /// Los resultados de esta página, lo más parecido primero.
    pub filas: Vec<Hallado>,
    /// Cuántos hay.
    pub total: u64,
    /// Desde cuál va esta página.
    pub desde: u64,
    /// Lo que ha tardado, en milisegundos.
    pub ms: u64,
}

impl Nucleo {
    /// Los archivos y carpetas de `carpeta` (vacía: toda la carpeta compartida) y de lo que
    /// tiene dentro cuyo nombre tiene todas las palabras de `que`.
    pub fn buscar(
        &self,
        espacio_id: &str,
        carpeta: &str,
        que: &str,
        desde: u64,
        cuantos: u64,
    ) -> Resultado<BusquedaVista> {
        let t = Instant::now();
        let a = self.abierto(espacio_id)?;
        let l = Lector::abrir(a.interna_o_por_que()?).map_err(texto)?;
        let raiz = l.datos().map_err(texto)?.raiz_file_id;
        let donde = if carpeta.is_empty() {
            raiz
        } else {
            id(carpeta)?
        };
        // Con todo lo de encima vivo: una carpeta de la papelera no se abre.
        let camino = l
            .camino(&donde)
            .map_err(texto)?
            .filter(|_| l.es_carpeta(&donde).unwrap_or(false))
            .ok_or_else(|| "Esa carpeta ya no existe.".to_string())?;
        let hallado = match Consulta::nueva(que) {
            Some(c) => l
                .buscar(&donde, &c, desde, cuantos.clamp(1, MAX_PAGINA))
                .map_err(texto)?,
            None => atmosphere_core::buscar::Resultado::default(),
        };
        let reglas = l.reglas().map_err(texto)?;
        let mut filas = Vec::with_capacity(hallado.encontrados.len());
        for e in hallado.encontrados {
            let protegida = proteccion::de(l.conexion(), &e.carpeta)
                .map_err(texto)?
                .si();
            let ruta = if e.ubicacion.is_empty() {
                e.elemento.nombre.clone()
            } else {
                format!("{}/{}", e.ubicacion, e.elemento.nombre)
            };
            let mut ubicacion = a.nombre().to_string();
            for tramo in e.ubicacion.split('/').filter(|x| !x.is_empty()) {
                ubicacion.push_str(" › ");
                ubicacion.push_str(tramo);
            }
            filas.push(Hallado {
                fila: fila(e.elemento, &ruta, &reglas, protegida),
                en: if e.carpeta == raiz {
                    String::new()
                } else {
                    hex(&e.carpeta)
                },
                ubicacion,
            });
        }
        Ok(BusquedaVista {
            espacio: hex(&a.space_id()),
            carpeta: if donde == raiz {
                String::new()
            } else {
                hex(&donde)
            },
            donde: if donde == raiz {
                a.nombre().to_string()
            } else {
                camino.last().map(|x| x.1.clone()).unwrap_or_default()
            },
            filas,
            total: hallado.total,
            desde,
            ms: u64::try_from(t.elapsed().as_millis()).unwrap_or(u64::MAX),
        })
    }
}
