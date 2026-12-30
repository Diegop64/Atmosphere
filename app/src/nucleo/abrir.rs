//! Abrir los archivos de una carpeta de este equipo (set Q de la fase 1, HU-1.53; ARQ 6.16,
//! `D-51`, `D-93`).
//!
//! «Abrir» lanza **el archivo real** con su programa, sin copias: si se guarda, la vigilancia
//! registra la versión nueva como con cualquier otro programa. La ventana solo dice qué
//! elemento es; la ruta la calcula el núcleo y no sale de aquí (ARQ 9.8).
//!
//! Un texto o un documento por encima del umbral de archivo grande no tiene copia previa: la
//! primera vez que se abre desde Atmosphere se avisa antes (A-02), una vez por archivo.

use std::path::PathBuf;

use serde::Serialize;

use atmosphere_core::cola::Ajuste;
use atmosphere_core::espacio::Lector;
use atmosphere_core::nombres;
use atmosphere_platform::abrir;

use super::espacios::id;
use super::grandes::{vista, GrandeVista};
use super::{texto, Nucleo, Resultado};

/// Qué hacer con el elemento.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComoAbrir {
    /// Con su programa.
    Abrir,
    /// Con el cuadro del sistema para elegir programa.
    Con,
}

/// Lo que ha pasado al pedir que se abra.
#[derive(Debug, Clone, Serialize)]
pub struct AbiertoVista {
    /// Su nombre.
    pub nombre: String,
    /// No se ha abierto todavía: hay que avisar antes de que es grande y no tiene copia previa
    /// (A-02). Se vuelve a pedir con `visto`.
    pub grande: Option<GrandeVista>,
}

/// Por qué Windows no puede abrir esta ruta aunque exista: con un nombre como `CON.txt` o
/// «informe.» abriría **otra cosa** (el dispositivo CON, o «informe»).
fn nombre_que_no_se_abre(rel: &str) -> Option<&str> {
    rel.split('/')
        .find(|n| matches!(nombres::codigo_de_problema(n), Some("reservado" | "final")))
}

impl Nucleo {
    /// La ruta de un elemento de la lista (`elemento` vacío: la carpeta compartida), si está en
    /// el disco. Si ya no está, se manda mirar para que la lista se ponga al día.
    fn ruta_para_abrir(&self, espacio_id: &str, elemento: &str) -> Resultado<(PathBuf, String)> {
        let a = self.abierto(espacio_id)?;
        let interna = a
            .interna()
            .ok_or_else(|| "La carpeta compartida no está disponible.".to_string())?;
        if elemento.is_empty() {
            return Ok((a.raiz().to_path_buf(), String::new()));
        }
        let l = Lector::abrir(interna).map_err(texto)?;
        let rel = l
            .ruta_de(&id(elemento)?)
            .map_err(texto)?
            .ok_or_else(|| "Ese elemento ya no está en la carpeta.".to_string())?;
        let nombre = rel.rsplit('/').next().unwrap_or(&rel).to_string();
        let m = std::fs::symlink_metadata(nombres::ruta_en_disco(a.raiz(), &rel));
        match m {
            Ok(m) if m.file_type().is_symlink() => {
                return Err(format!(
                    "«{nombre}» es ahora un enlace a otro sitio y Atmosphere no los sigue."
                ))
            }
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if let Ok(mut m) = a.vigilancia().mirar_ya.lock() {
                    m.push(rel);
                }
                return Err(format!("«{nombre}» ya no está en el disco."));
            }
            Err(e) => return Err(format!("No se puede leer «{nombre}»: {e}")),
        }
        if cfg!(windows) {
            if let Some(n) = nombre_que_no_se_abre(&rel) {
                return Err(format!(
                    "Windows no puede abrir algo que se llama «{n}». Cámbiale el nombre desde aquí y vuelve a intentarlo."
                ));
            }
        }
        // Cada componente aparte: en Windows, con «\».
        let ruta = rel
            .split('/')
            .fold(a.raiz().to_path_buf(), |p, c| p.join(c));
        Ok((ruta, nombre))
    }

    /// V-01 «Abrir» y «Abrir con…»: el archivo real, sin copias. Con `visto`, A-02 ya se ha
    /// aceptado; con `no_volver`, no se avisa más en esa carpeta.
    pub fn abrir_archivo(
        &self,
        espacio_id: &str,
        elemento: &str,
        modo: ComoAbrir,
        visto: bool,
        no_volver: bool,
    ) -> Resultado<AbiertoVista> {
        let (ruta, nombre) = self.ruta_para_abrir(espacio_id, elemento)?;
        if ruta.is_dir() {
            return Err(format!("«{nombre}» es una carpeta."));
        }
        if let Some(g) = self.grande_por_avisar(espacio_id, elemento)? {
            if !visto {
                return Ok(AbiertoVista {
                    nombre,
                    grande: Some(vista(&g)),
                });
            }
            let cola = self.abierto(espacio_id)?.cola(self.id_del_equipo()?)?;
            cola.ajustar(Ajuste::GrandeAbierto(g.file_id, g.tamano))?;
            if no_volver {
                cola.ajustar(Ajuste::AvisarGrandes(false))?;
            }
        }
        match modo {
            ComoAbrir::Abrir => abrir::abrir(&ruta),
            ComoAbrir::Con => abrir::abrir_con(&ruta),
        }
        .map_err(|e| fallo(&nombre, &ruta, &e))?;
        self.apuntar_abierto(espacio_id, elemento);
        Ok(AbiertoVista {
            nombre,
            grande: None,
        })
    }

    /// «Mostrar en el Explorador»: su carpeta, con el elemento seleccionado. La carpeta
    /// compartida (`elemento` vacío) se abre.
    pub fn mostrar_en_el_explorador(&self, espacio_id: &str, elemento: &str) -> Resultado<()> {
        let (ruta, nombre) = self.ruta_para_abrir(espacio_id, elemento)?;
        if elemento.is_empty() {
            abrir::abrir(&ruta)
        } else {
            abrir::mostrar(&ruta)
        }
        .map_err(|e| fallo(&nombre, &ruta, &e))
    }

    /// Si es un archivo grande sin copia previa y no se ha avisado al abrirlo.
    fn grande_por_avisar(
        &self,
        espacio_id: &str,
        elemento: &str,
    ) -> Resultado<Option<atmosphere_core::espacio::Grande>> {
        let a = self.abierto(espacio_id)?;
        let interna = a
            .interna()
            .ok_or_else(|| "La carpeta compartida no está disponible.".to_string())?;
        let l = Lector::abrir(interna).map_err(texto)?;
        if !l.ajustes().map_err(texto)?.avisar_grandes {
            return Ok(None);
        }
        l.grande_sin_abrir(&id(elemento)?).map_err(texto)
    }
}

fn fallo(nombre: &str, ruta: &std::path::Path, e: &std::io::Error) -> String {
    let que = if nombre.is_empty() {
        "la carpeta".to_string()
    } else {
        format!("«{nombre}»")
    };
    let largo = ruta.as_os_str().len();
    match e.raw_os_error() {
        // ERROR_NO_ASSOCIATION
        Some(1155) if cfg!(windows) => format!(
            "Windows no sabe con qué programa abrir {que}. Usa «Abrir con…» para elegir uno."
        ),
        _ if cfg!(windows) && largo >= 260 => format!(
            "Windows no puede abrir {que}: su ruta es demasiado larga ({largo} caracteres; el máximo para la mayoría de los programas es 259)."
        ),
        _ => format!("No se ha podido abrir {que}: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lo_que_windows_confundiria_con_otra_cosa() {
        for (rel, si) in [
            ("informe.txt", None),
            ("Ventas, 2026 & más/año (1)'.txt", None),
            ("CON.txt", Some("CON.txt")),
            ("docs/informe.", Some("informe.")),
            ("docs /a.txt", Some("docs ")),
            ("Straße/STRASSE.txt", None),
        ] {
            assert_eq!(nombre_que_no_se_abre(rel), si, "{rel}");
        }
    }
}
