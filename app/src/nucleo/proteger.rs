//! Archivos y carpetas protegidos desde la ventana (set O de la fase 1, HU-1.38; V-02-E07,
//! V-07-E14; ARQ 6.7, 6.10; `D-89`). Qué protege qué lo decide [`atmosphere_core::proteccion`];
//! aquí se pone y se quita la marca, y se exige la confirmación aparte.

use atmosphere_core::espacio::Lector;
use atmosphere_core::proteccion::{self, Proteccion, Protegido};
use serde::Serialize;

use super::deshacer::{cosas, Clase, Efecto};
use super::espacios::{hex, id};
use super::organizar::OrganizadoVista;
use super::{texto, Nucleo, Resultado};

/// Una fila de «Elementos protegidos» (V-07-E14).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProtegidoVista {
    /// Identificador (hexadecimal).
    pub id: String,
    /// Su ruta.
    pub ruta: String,
    /// Si es una carpeta.
    pub carpeta: bool,
    /// Desde cuándo (ms).
    pub desde_ms: Option<i64>,
}

impl From<Protegido> for ProtegidoVista {
    fn from(p: Protegido) -> Self {
        Self {
            id: hex(&p.file_id),
            ruta: p.ruta,
            carpeta: p.carpeta,
            desde_ms: p.desde_ms,
        }
    }
}

/// Lo protegido a lo que afecta hacer algo con `cuales`, como rutas.
pub(super) fn afectados(l: &Lector, cuales: &[[u8; 16]]) -> Resultado<Vec<String>> {
    Ok(proteccion::afectados(l.conexion(), cuales)
        .map_err(texto)?
        .into_iter()
        .map(|p| p.ruta)
        .collect())
}

/// Lo protegido a lo que afecta mover `cuales` a la carpeta `destino` (su ruta): lo que está
/// protegido por sí mismo o tiene algo protegido dentro, y lo que saldría de la carpeta que lo
/// protege. Mover dentro de la misma carpeta protegida no lo cambia.
pub(super) fn afectados_al_mover(
    l: &Lector,
    cuales: &[[u8; 16]],
    destino: &str,
) -> Resultado<Vec<String>> {
    let mut rutas = Vec::new();
    for c in cuales {
        if let Some(r) = l.ruta_de(c).map_err(texto)? {
            rutas.push(r);
        }
    }
    Ok(afectados(l, cuales)?
        .into_iter()
        .filter(|p| {
            rutas.iter().any(|r| proteccion::esta_en(p, r)) || !proteccion::esta_en(destino, p)
        })
        .collect())
}

/// El error de hacer sin confirmar algo que afecta a lo protegido.
pub(super) fn sin_confirmar(protegidos: &[String]) -> String {
    match protegidos {
        [p] => format!("«{p}» está protegido: hay que confirmarlo aparte."),
        _ => format!(
            "Hay {} elementos protegidos: hay que confirmarlo aparte.",
            protegidos.len()
        ),
    }
}

impl Nucleo {
    /// Protege unos elementos o les quita la protección (V-02-E07, V-07-E14).
    ///
    /// # Errors
    ///
    /// Si alguno ya no está, o es la carpeta compartida entera.
    pub fn proteger(
        &self,
        espacio: &str,
        elementos: &[String],
        si: bool,
    ) -> Resultado<OrganizadoVista> {
        let (l, cola, _) = self.lector_y_cola(espacio)?;
        let raiz = l.datos().map_err(texto)?.raiz_file_id;
        let ids = elementos
            .iter()
            .map(|x| id(x))
            .collect::<Resultado<Vec<_>>>()?;
        if ids.contains(&raiz) {
            return Err("Se protegen archivos y carpetas de dentro.".into());
        }
        let nombre = match ids.as_slice() {
            [uno] => l
                .ruta_de(uno)
                .map_err(texto)?
                .map(|r| r.rsplit('/').next().unwrap_or(&r).to_string()),
            _ => None,
        };
        // Lo que ya estaba así no cambia, y no se deshace.
        let mut cambian = Vec::new();
        for x in &ids {
            if (proteccion::de(l.conexion(), x).map_err(texto)? == Proteccion::Propia) != si {
                cambian.push(Efecto::Proteccion { id: *x, si });
            }
        }
        drop(l);
        cola.proteger(ids, si)?;
        let que = cosas(nombre.as_deref().unwrap_or_default(), elementos.len());
        let numero = self.deshacer.apuntar(
            espacio,
            Clase::Proteger,
            if si {
                format!("proteger {que}")
            } else {
                format!("quitar la protección de {que}")
            },
            cambian,
        );
        Ok(OrganizadoVista {
            ids: elementos.to_vec(),
            aviso: match (nombre, si) {
                (Some(n), true) => format!("«{n}» protegido"),
                (Some(n), false) => format!("«{n}» ya no está protegido"),
                (None, true) => format!("{} elementos protegidos", elementos.len()),
                (None, false) => format!("{} elementos sin protección", elementos.len()),
            },
            deshacer: numero.is_some(),
            numero,
        })
    }

    /// Lo protegido de una carpeta compartida (V-07-E14).
    ///
    /// # Errors
    ///
    /// Si no está disponible.
    pub fn protegidos(&self, espacio: &str) -> Resultado<Vec<ProtegidoVista>> {
        let (l, _, _) = self.lector_y_cola(espacio)?;
        Ok(proteccion::lista(l.conexion())
            .map_err(texto)?
            .into_iter()
            .map(ProtegidoVista::from)
            .collect())
    }

    /// Antes de mover: las rutas de lo protegido a lo que afecta (vacío: no hay que confirmar).
    ///
    /// # Errors
    ///
    /// Si la carpeta no está disponible.
    pub fn para_mover(
        &self,
        espacio: &str,
        elementos: &[String],
        destino: &str,
    ) -> Resultado<Vec<String>> {
        let (l, _, _) = self.lector_y_cola(espacio)?;
        let ids = elementos
            .iter()
            .map(|x| id(x))
            .collect::<Resultado<Vec<_>>>()?;
        let destino = if destino.is_empty() {
            String::new()
        } else {
            l.ruta_de(&id(destino)?)
                .map_err(texto)?
                .ok_or("La carpeta ya no existe.")?
        };
        afectados_al_mover(&l, &ids, &destino)
    }
}
