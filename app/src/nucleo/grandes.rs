//! Ajustes de «Versiones y protección» de una carpeta compartida (V-07-E11, E12) y avisos de
//! archivo grande (A-02). Set H de la fase 1: HU-1.19 («Ahorrar espacio», `D-80`) y HU-1.20.

use atmosphere_core::cola::{Ajuste, UMBRAL_GRANDE_MAX, UMBRAL_GRANDE_MIN};
use atmosphere_core::espacio::{Grande, Lector};
use serde::Serialize;

use super::espacios::{hex, id};
use super::{texto, Nucleo, Resultado};

const MB: u64 = 1024 * 1024;

/// V-07-E11 y E12.
#[derive(Debug, Clone, Serialize)]
pub struct AjustesVista {
    /// «Ahorrar espacio» encendido.
    pub ahorrar_espacio: bool,
    /// Minutos de su ventana (10).
    pub ventana_min: u32,
    /// Umbral de archivo grande, en MB (50).
    pub umbral_mb: u64,
    /// Archivos que hay ahora por encima (texto y documentos).
    pub por_encima: u64,
    /// Avisar de los archivos grandes (A-02).
    pub avisar_grandes: bool,
    /// Guardados por minuto que empiezan una ráfaga (5; 0 = nunca agrupar).
    pub rafaga: u32,
}

/// Un archivo por encima del umbral (A-02, «Ver los archivos grandes»).
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct GrandeVista {
    /// Identificador (hexadecimal).
    pub id: String,
    /// Ruta relativa con `/`.
    pub ruta: String,
    /// Bytes.
    pub tamano: u64,
    /// «Texto» o «Documento».
    pub tipo: &'static str,
}

/// Cambios de los ajustes; lo que no se da, se queda como está.
#[derive(Debug, Clone, Copy, Default)]
pub struct CambioAjustes {
    /// «Ahorrar espacio».
    pub ahorrar_espacio: Option<bool>,
    /// Segundos de su ventana (de 60 a 86 400). La ventana no lo cambia: es para las pruebas.
    pub ventana_s: Option<u32>,
    /// Umbral de archivo grande, en MB.
    pub umbral_mb: Option<u64>,
    /// Avisar de los archivos grandes (A-02).
    pub avisar_grandes: Option<bool>,
}

pub(super) fn vista(g: &Grande) -> GrandeVista {
    GrandeVista {
        id: hex(&g.file_id),
        ruta: g.ruta.clone(),
        tamano: g.tamano,
        tipo: if g.categoria == "texto" {
            "Texto"
        } else {
            "Documento"
        },
    }
}

/// Los archivos grandes de los que todavía no se ha avisado (A-02), si se avisa en esa
/// carpeta.
pub(super) fn por_avisar(l: &Lector) -> Vec<GrandeVista> {
    if !l.ajustes().is_ok_and(|a| a.avisar_grandes) {
        return Vec::new();
    }
    l.grandes()
        .unwrap_or_default()
        .iter()
        .filter(|g| !g.avisado)
        .map(vista)
        .collect()
}

impl Nucleo {
    fn lector_de_espacio(&self, espacio_id: &str) -> Resultado<Lector> {
        let a = self.abierto(espacio_id)?;
        let interna = a
            .interna()
            .ok_or_else(|| "La carpeta compartida no está disponible.".to_string())?;
        Lector::abrir(interna).map_err(texto)
    }

    /// V-07-E11 y E12: los ajustes de versiones de una carpeta.
    pub fn ajustes_carpeta(&self, espacio_id: &str) -> Resultado<AjustesVista> {
        let l = self.lector_de_espacio(espacio_id)?;
        let a = l.ajustes().map_err(texto)?;
        let por_encima = l.grandes().map_err(texto)?.len() as u64;
        Ok(AjustesVista {
            ahorrar_espacio: a.ahorrar_espacio,
            ventana_min: a.ventana_s.div_ceil(60),
            umbral_mb: a.umbral_grande.div_ceil(MB),
            por_encima,
            avisar_grandes: a.avisar_grandes,
            rafaga: a.rafaga,
        })
    }

    /// Cambia «Ahorrar espacio» o el umbral de archivo grande. El umbral vale para las
    /// versiones que se guarden a partir de ahora; si al bajarlo quedan archivos por encima,
    /// salen en el aviso A-02 (`InfoEspacio::grandes`).
    pub fn cambiar_ajustes_carpeta(
        &self,
        espacio_id: &str,
        c: CambioAjustes,
    ) -> Resultado<AjustesVista> {
        let a = self.abierto(espacio_id)?;
        let cola = a.cola(self.id_del_equipo()?)?;
        if c.ahorrar_espacio.is_some() || c.ventana_s.is_some() {
            let actual = self
                .lector_de_espacio(espacio_id)?
                .ajustes()
                .map_err(texto)?;
            cola.ajustar(Ajuste::AhorrarEspacio {
                encendido: c.ahorrar_espacio.unwrap_or(actual.ahorrar_espacio),
                ventana_s: c.ventana_s,
            })?;
        }
        if let Some(mb) = c.umbral_mb {
            let b = mb.saturating_mul(MB);
            if !(UMBRAL_GRANDE_MIN..=UMBRAL_GRANDE_MAX).contains(&b) {
                return Err(format!(
                    "El umbral de archivo grande va de {} MB a {} MB.",
                    UMBRAL_GRANDE_MIN / MB,
                    UMBRAL_GRANDE_MAX / MB
                ));
            }
            cola.ajustar(Ajuste::UmbralGrande(b))?;
        }
        if let Some(a) = c.avisar_grandes {
            cola.ajustar(Ajuste::AvisarGrandes(a))?;
        }
        self.ajustes_carpeta(espacio_id)
    }

    /// «Ver los archivos grandes» (A-02): todos los que pasan del umbral.
    pub fn grandes(&self, espacio_id: &str) -> Resultado<Vec<GrandeVista>> {
        let l = self.lector_de_espacio(espacio_id)?;
        Ok(l.grandes().map_err(texto)?.iter().map(vista).collect())
    }

    /// «Entendido» en A-02: no se vuelve a avisar de esos archivos. Con `no_volver`
    /// («No volver a avisar»), tampoco de los que vengan en esa carpeta.
    pub fn grandes_vistos(
        &self,
        espacio_id: &str,
        ids: &[String],
        no_volver: bool,
    ) -> Resultado<()> {
        let a = self.abierto(espacio_id)?;
        let cola = a.cola(self.id_del_equipo()?)?;
        let l = self.lector_de_espacio(espacio_id)?;
        let todos = l.grandes().map_err(texto)?;
        drop(l);
        let mut vistos = Vec::new();
        for s in ids {
            let fid = id(s)?;
            if let Some(g) = todos.iter().find(|g| g.file_id == fid) {
                vistos.push((g.file_id, g.tamano));
            }
        }
        if !vistos.is_empty() {
            cola.ajustar(Ajuste::GrandesAvisados(vistos))?;
        }
        if no_volver {
            cola.ajustar(Ajuste::AvisarGrandes(false))?;
        }
        Ok(())
    }
}
