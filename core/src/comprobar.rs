//! Comprobaciones al elegir una carpeta para compartir (HU-1.04; V-06-E02; A-18; ARQ 6.1;
//! INV-12; `D-33`, `D-35`).
//!
//! Son inmediatas: no leen el contenido. Lo que hace falta del sistema (volumen, sistema de
//! archivos, espacio libre, carpetas del sistema) lo averigua `atmosphere-platform` y se pasa
//! aquí, así que la lógica es la misma en todos los sistemas y se prueba sin tocar discos.

use std::path::{Path, PathBuf};

/// Reserva mínima de espacio libre (ARQ 6.1): 10 GB…
pub const RESERVA_MINIMA: u64 = 10 * 1024 * 1024 * 1024;
/// …o el 5 % del volumen, lo que sea mayor.
pub const RESERVA_PORCENTAJE: u64 = 5;

/// Reserva de espacio libre de un volumen de `total` bytes.
pub fn reserva(total: u64) -> u64 {
    RESERVA_MINIMA.max(total / 100 * RESERVA_PORCENTAJE)
}

/// La carpeta candidata, tal como la ve el sistema.
#[derive(Debug, Clone)]
pub struct Candidata {
    /// Ruta absoluta y canónica.
    pub ruta: PathBuf,
    /// Si existe y es una carpeta.
    pub es_carpeta: bool,
    /// Error al listar su contenido, si no se puede leer.
    pub error_lectura: Option<String>,
    /// Raíz del volumen que la contiene.
    pub raiz_volumen: PathBuf,
    /// Sistema de archivos del volumen (`NTFS`, `exFAT`, `FAT32`, `APFS`…).
    pub sistema_archivos: String,
    /// Si el volumen es de red.
    pub de_red: bool,
    /// Bytes libres y total del volumen, si se saben.
    pub espacio: Option<(u64, u64)>,
}

/// Lo que ya hay en el equipo.
#[derive(Debug, Clone, Default)]
pub struct Contexto {
    /// Carpetas compartidas de este equipo: nombre y raíz canónica.
    pub compartidas: Vec<(String, PathBuf)>,
    /// Carpetas que no se pueden compartir ni contener (Windows, Program Files, la carpeta
    /// de datos de Atmosphere), con su descripción.
    pub prohibidas: Vec<(PathBuf, String)>,
    /// Sistemas de archivos admitidos (`D-35`): NTFS en Windows, APFS en macOS. Vacío =
    /// cualquiera (solo en las pruebas de Linux).
    pub sistemas_admitidos: Vec<String>,
    /// Si los nombres de ruta se comparan sin distinguir mayúsculas (Windows y macOS).
    pub sin_mayusculas: bool,
}

/// Por qué no se puede compartir (A-18).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Motivo {
    /// No existe o no es una carpeta.
    NoEsCarpeta,
    /// No se puede leer.
    NoSeLee(String),
    /// Es la raíz de un disco (INV-12: `.atmosphere` quedaría dentro).
    RaizDelDisco(String),
    /// Ya es una carpeta compartida.
    YaCompartida(String),
    /// Está dentro de otra carpeta compartida (INV-12).
    DentroDe(String),
    /// Contiene otra carpeta compartida (INV-12).
    Contiene(String),
    /// Está en un disco que no es NTFS (o APFS), o de red (`D-35`).
    SistemaNoAdmitido(String),
    /// Es, está dentro o contiene una carpeta del sistema o la de datos de Atmosphere.
    CarpetaDelSistema(String),
    /// Una carpeta interna de Atmosphere.
    CarpetaInterna,
    /// No hay espacio libre por encima de la reserva.
    SinEspacio {
        /// Disco.
        disco: String,
        /// Reserva necesaria, en bytes.
        reserva: u64,
    },
}

impl Motivo {
    /// Texto de A-18 (INTERFAZ 6).
    pub fn texto(&self) -> String {
        match self {
            Motivo::NoEsCarpeta => "La carpeta no existe o no es una carpeta.".into(),
            Motivo::NoSeLee(e) => format!("No se puede leer la carpeta: {e}."),
            Motivo::RaizDelDisco(d) => format!("Es la raíz del disco {d}. Elige una carpeta dentro."),
            Motivo::YaCompartida(n) => format!("Ya es una carpeta compartida («{n}»)."),
            Motivo::DentroDe(n) => format!("Está dentro de la carpeta compartida «{n}»."),
            Motivo::Contiene(n) => format!("Contiene la carpeta compartida «{n}»."),
            Motivo::SistemaNoAdmitido(s) => format!(
                "Está en un disco {s}. Atmosphere solo admite discos NTFS."
            ),
            Motivo::CarpetaDelSistema(d) => format!(
                "Es {d}, o está dentro de ella o la contiene. Atmosphere no comparte carpetas del sistema."
            ),
            Motivo::CarpetaInterna => {
                "Es una carpeta interna de Atmosphere (.atmosphere).".into()
            }
            Motivo::SinEspacio { disco, reserva } => format!(
                "No hay espacio libre suficiente en {disco} (hacen falta al menos {} GB libres).",
                reserva.div_ceil(1024 * 1024 * 1024)
            ),
        }
    }
}

/// Clave de comparación de una ruta.
fn clave(p: &Path, sin_mayusculas: bool) -> Vec<String> {
    p.components()
        .map(|c| {
            let s = c.as_os_str().to_string_lossy();
            let s = s.trim_end_matches(['\\', '/']).to_string();
            if sin_mayusculas {
                s.to_lowercase()
            } else {
                s
            }
        })
        .filter(|s| !s.is_empty())
        .collect()
}

fn empieza_por(a: &[String], b: &[String]) -> bool {
    a.len() >= b.len() && a[..b.len()] == *b
}

/// Todo lo que impide compartir `c` (vacío = se puede).
pub fn comprobar(c: &Candidata, ctx: &Contexto) -> Vec<Motivo> {
    let mut m = Vec::new();
    if !c.es_carpeta {
        m.push(Motivo::NoEsCarpeta);
        return m;
    }
    if let Some(e) = &c.error_lectura {
        m.push(Motivo::NoSeLee(e.clone()));
    }
    let ruta = clave(&c.ruta, ctx.sin_mayusculas);
    let raiz_vol = clave(&c.raiz_volumen, ctx.sin_mayusculas);
    let disco = c
        .raiz_volumen
        .display()
        .to_string()
        .trim_end_matches(['\\', '/'])
        .to_string();
    if ruta == raiz_vol {
        m.push(Motivo::RaizDelDisco(disco.clone()));
    }
    if ruta.iter().any(|s| s == ".atmosphere") {
        m.push(Motivo::CarpetaInterna);
    }
    if c.de_red {
        m.push(Motivo::SistemaNoAdmitido("de red".into()));
    } else if !ctx.sistemas_admitidos.is_empty()
        && !ctx
            .sistemas_admitidos
            .iter()
            .any(|s| s.eq_ignore_ascii_case(&c.sistema_archivos))
    {
        m.push(Motivo::SistemaNoAdmitido(c.sistema_archivos.clone()));
    }
    for (nombre, raiz) in &ctx.compartidas {
        let r = clave(raiz, ctx.sin_mayusculas);
        if r == ruta {
            m.push(Motivo::YaCompartida(nombre.clone()));
        } else if empieza_por(&ruta, &r) {
            m.push(Motivo::DentroDe(nombre.clone()));
        } else if empieza_por(&r, &ruta) {
            m.push(Motivo::Contiene(nombre.clone()));
        }
    }
    for (p, desc) in &ctx.prohibidas {
        let p = clave(p, ctx.sin_mayusculas);
        if !p.is_empty() && (empieza_por(&ruta, &p) || empieza_por(&p, &ruta)) && ruta != raiz_vol {
            m.push(Motivo::CarpetaDelSistema(desc.clone()));
        }
    }
    if let Some((libre, total)) = c.espacio {
        let r = reserva(total);
        if libre < r {
            m.push(Motivo::SinEspacio { disco, reserva: r });
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    const GB: u64 = 1024 * 1024 * 1024;

    fn cand(ruta: &str) -> Candidata {
        Candidata {
            ruta: PathBuf::from(ruta),
            es_carpeta: true,
            error_lectura: None,
            raiz_volumen: PathBuf::from("/vol"),
            sistema_archivos: "NTFS".into(),
            de_red: false,
            espacio: Some((500 * GB, 1000 * GB)),
        }
    }

    fn ctx() -> Contexto {
        Contexto {
            compartidas: vec![("Fotos".into(), PathBuf::from("/vol/Fotos"))],
            prohibidas: vec![(
                PathBuf::from("/vol/Windows"),
                "la carpeta de Windows".into(),
            )],
            sistemas_admitidos: vec!["NTFS".into()],
            sin_mayusculas: true,
        }
    }

    #[test]
    fn una_carpeta_normal_se_puede_compartir() {
        assert_eq!(comprobar(&cand("/vol/Proyectos"), &ctx()), vec![]);
    }

    /// Cubre: INV-12 y ARQ 6.1 (raíz del disco, anidadas en los dos sentidos).
    #[test]
    fn seguridad_raiz_y_anidadas_se_rechazan() {
        let c = ctx();
        assert_eq!(
            comprobar(&cand("/vol"), &c),
            vec![
                Motivo::RaizDelDisco("/vol".into()),
                Motivo::Contiene("Fotos".into())
            ]
        );
        assert_eq!(
            comprobar(&cand("/vol/fotos/2026"), &c),
            vec![Motivo::DentroDe("Fotos".into())],
            "sin distinguir mayúsculas"
        );
        assert_eq!(
            comprobar(&cand("/vol/FOTOS"), &c),
            vec![Motivo::YaCompartida("Fotos".into())]
        );
        let mut c2 = c.clone();
        c2.compartidas = vec![("Viaje".into(), PathBuf::from("/vol/Casa/Viaje"))];
        assert_eq!(
            comprobar(&cand("/vol/Casa"), &c2),
            vec![Motivo::Contiene("Viaje".into())]
        );
        // Un prefijo de texto no es estar dentro: /vol/Fotos2 no está en /vol/Fotos.
        assert_eq!(comprobar(&cand("/vol/Fotos2"), &c), vec![]);
    }

    #[test]
    fn disco_no_admitido_de_red_y_sin_espacio() {
        let c = ctx();
        let mut x = cand("/vol/P");
        x.sistema_archivos = "exFAT".into();
        assert_eq!(
            comprobar(&x, &c),
            vec![Motivo::SistemaNoAdmitido("exFAT".into())]
        );
        let mut x = cand("/vol/P");
        x.de_red = true;
        assert_eq!(
            comprobar(&x, &c),
            vec![Motivo::SistemaNoAdmitido("de red".into())]
        );
        let mut x = cand("/vol/P");
        x.espacio = Some((9 * GB, 100 * GB));
        assert_eq!(
            comprobar(&x, &c),
            vec![Motivo::SinEspacio {
                disco: "/vol".into(),
                reserva: 10 * GB
            }]
        );
        // 5 % de 1 TB = 50 GB de reserva.
        let mut x = cand("/vol/P");
        x.espacio = Some((40 * GB, 1000 * GB));
        assert!(
            matches!(comprobar(&x, &c)[0], Motivo::SinEspacio { reserva, .. } if reserva == 50 * GB)
        );
        assert!(Motivo::SinEspacio {
            disco: "F:".into(),
            reserva: 10 * GB
        }
        .texto()
        .contains("10 GB"));
    }

    #[test]
    fn carpetas_del_sistema_e_internas() {
        let c = ctx();
        assert_eq!(
            comprobar(&cand("/vol/Windows/System32"), &c),
            vec![Motivo::CarpetaDelSistema("la carpeta de Windows".into())]
        );
        assert_eq!(
            comprobar(&cand("/vol/.atmosphere/abc"), &c),
            vec![Motivo::CarpetaInterna]
        );
        let mut x = cand("/vol/no");
        x.es_carpeta = false;
        assert_eq!(comprobar(&x, &c), vec![Motivo::NoEsCarpeta]);
        let mut x = cand("/vol/P");
        x.error_lectura = Some("acceso denegado".into());
        assert_eq!(
            comprobar(&x, &c),
            vec![Motivo::NoSeLee("acceso denegado".into())]
        );
    }
}
