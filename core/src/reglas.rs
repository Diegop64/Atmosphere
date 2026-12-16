//! Reglas de una carpeta compartida y análisis al compartirla (ARQ 6.5, 6.11; `D-26`, `D-34`,
//! `D-54`; set D de la fase 1: HU-1.07, HU-1.09).
//!
//! **Reglas.** Tres políticas por patrón: `versionar` (lo normal), `sin_historial` (se ve y
//! se comparte, pero no se guardan versiones) y `excluir` (se ignora: sale de la lista). Se
//! evalúan en orden y gana la primera que casa con la ruta **o con alguna carpeta que la
//! contiene**. Sin ninguna, `versionar`.
//!
//! **Patrones** (parecidos a los de `.gitignore`, sin distinguir mayúsculas):
//!
//! - `nombre` o `*.log`: ese nombre en cualquier nivel.
//! - Terminado en `/` (`node_modules/`): solo carpetas.
//! - Con `/` dentro (`docs/borradores/`) o empezando por `/` (`/.env`): la ruta desde la
//!   raíz de la carpeta compartida.
//! - `*` es cualquier cosa sin `/`; `?`, un carácter; `**`, cualquier cosa, también `/`.
//!
//! **Análisis** ([`Analizador`]): con lo que entrega el recorrido del disco, el inventario,
//! los archivos sensibles, si parece un proyecto de código (y cuánto ignoraría la plantilla)
//! y los nombres que darán problemas en otros sistemas.

use std::collections::{BTreeMap, HashMap};

use crate::cola::ElementoDisco;

/// Qué hacer con lo que casa con una regla.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Politica {
    /// Guardar versiones (lo normal).
    Versionar,
    /// Se ve y se comparte, pero no se guardan versiones.
    SinHistorial,
    /// Se ignora: no entra en la lista ni se comparte.
    Excluir,
}

impl Politica {
    /// Valor de `rules.policy`.
    pub fn columna(self) -> &'static str {
        match self {
            Politica::Versionar => "versionar",
            Politica::SinHistorial => "sin_historial",
            Politica::Excluir => "excluir",
        }
    }

    /// De `rules.policy`.
    pub fn de_columna(s: &str) -> Option<Self> {
        Some(match s {
            "versionar" => Politica::Versionar,
            "sin_historial" => Politica::SinHistorial,
            "excluir" => Politica::Excluir,
            _ => return None,
        })
    }

    /// En palabras (V-07-E07).
    pub fn texto(self) -> &'static str {
        match self {
            Politica::Versionar => "Guardar versiones",
            Politica::SinHistorial => "Sin historial",
            Politica::Excluir => "Ignorar",
        }
    }
}

/// De dónde viene una regla (`rules.source`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Origen {
    /// Plantilla de código.
    Plantilla,
    /// Puesta por el usuario (también las sugerencias del análisis que aceptó).
    Usuario,
}

impl Origen {
    /// Valor de `rules.source`.
    pub fn columna(self) -> &'static str {
        match self {
            Origen::Plantilla => "plantilla",
            Origen::Usuario => "usuario",
        }
    }

    /// De `rules.source` (`fija` no se guarda: las fijas están en el código).
    pub fn de_columna(s: &str) -> Self {
        if s == "plantilla" {
            Origen::Plantilla
        } else {
            Origen::Usuario
        }
    }
}

/// Una regla.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Regla {
    /// Patrón.
    pub patron: String,
    /// Política.
    pub politica: Politica,
    /// De dónde viene.
    pub origen: Origen,
    /// Ráfagas de guardados (`D-80`): `None`, lo de la carpeta (`space.burst_threshold`);
    /// `Some(0)`, nunca agrupar; `Some(n)`, más de `n` guardados en un minuto dejan una
    /// versión por minuto.
    pub rafaga: Option<u32>,
}

impl Regla {
    /// Regla nueva.
    pub fn nueva(patron: &str, politica: Politica, origen: Origen) -> Self {
        Regla {
            patron: patron.trim().to_string(),
            politica,
            origen,
            rafaga: None,
        }
    }
}

/// La plantilla para carpetas de código (ARQ 6.5, ESC-05).
pub const PLANTILLA_CODIGO: &[(&str, Politica)] = &[
    ("node_modules/", Politica::Excluir),
    ("target/", Politica::Excluir),
    ("build/", Politica::Excluir),
    ("dist/", Politica::Excluir),
    (".venv/", Politica::Excluir),
    ("__pycache__/", Politica::Excluir),
    (".git/", Politica::SinHistorial),
];

/// Lo que delata un proyecto de código.
const MARCADORES_CODIGO: &[&str] = &[
    ".git",
    "package.json",
    "cargo.toml",
    "pyproject.toml",
    "requirements.txt",
    "go.mod",
    "pom.xml",
    "build.gradle",
    "composer.json",
    "gemfile",
];

/// Las reglas de la plantilla, como reglas.
pub fn plantilla() -> Vec<Regla> {
    PLANTILLA_CODIGO
        .iter()
        .map(|(p, pol)| Regla::nueva(p, *pol, Origen::Plantilla))
        .collect()
}

/// Comprueba que un patrón se entiende.
pub fn validar_patron(p: &str) -> Result<String, String> {
    let p = p.trim();
    if p.is_empty() || p == "/" {
        return Err("Escribe un patrón, por ejemplo «carpeta/» o «*.log».".into());
    }
    if p.chars().count() > 512 {
        return Err("El patrón es demasiado largo.".into());
    }
    if p.chars().any(|c| c.is_control() || c == '\\') {
        return Err("Usa «/» para separar carpetas y no pongas caracteres de control.".into());
    }
    if p.split('/').any(|s| s == "..") {
        return Err("El patrón no puede salir de la carpeta compartida («..»).".into());
    }
    Ok(p.to_string())
}

/// `*`, `?` y `**` sobre texto ya en minúsculas.
fn glob(p: &[char], t: &[char]) -> bool {
    match (p.first(), t.first()) {
        (None, None) => true,
        (None, Some(_)) => false,
        (Some('*'), _) if p.get(1) == Some(&'*') => {
            let resto = if p.get(2) == Some(&'/') {
                &p[3..]
            } else {
                &p[2..]
            };
            (0..=t.len()).any(|i| glob(resto, &t[i..]))
        }
        (Some('*'), _) => {
            let mut i = 0;
            loop {
                if glob(&p[1..], &t[i..]) {
                    return true;
                }
                if i >= t.len() || t[i] == '/' {
                    return false;
                }
                i += 1;
            }
        }
        (Some('?'), Some(c)) if *c != '/' => glob(&p[1..], &t[1..]),
        (Some(a), Some(b)) if a == b => glob(&p[1..], &t[1..]),
        _ => false,
    }
}

/// Si `patron` casa con `ruta` (relativa a la raíz, con `/`), que es carpeta o no.
pub fn casa(patron: &str, ruta: &str, carpeta: bool) -> bool {
    let p = patron.trim().to_lowercase();
    let (p, solo_carpetas) = match p.strip_suffix('/') {
        Some(x) => (x.to_string(), true),
        None => (p, false),
    };
    if solo_carpetas && !carpeta {
        return false;
    }
    let anclado = p.starts_with('/') || p.contains('/');
    let p: Vec<char> = p.trim_start_matches('/').chars().collect();
    let r = ruta.to_lowercase();
    let objetivo = if anclado {
        r
    } else {
        r.rsplit('/').next().unwrap_or("").to_string()
    };
    let t: Vec<char> = objetivo.chars().collect();
    glob(&p, &t)
}

/// La política de `ruta` y la regla que la decide (la primera que casa con la ruta o con
/// alguna carpeta que la contiene).
pub fn politica<'a>(
    reglas: &'a [Regla],
    ruta: &str,
    carpeta: bool,
) -> (Politica, Option<&'a Regla>) {
    for r in reglas {
        let mut actual = ruta;
        let mut es_carpeta = carpeta;
        loop {
            if casa(&r.patron, actual, es_carpeta) {
                return (r.politica, Some(r));
            }
            match actual.rsplit_once('/') {
                Some((padre, _)) => {
                    actual = padre;
                    es_carpeta = true;
                }
                None => break,
            }
        }
    }
    (Politica::Versionar, None)
}

/// El umbral de ráfagas de una ruta (`D-80`): el de la primera regla que casa con ella (o
/// con una de sus carpetas) y lo dice; si ninguna lo dice, `por_defecto` (el de la carpeta
/// compartida). 0 = nunca agrupar.
pub fn rafaga(reglas: &[Regla], ruta: &str, carpeta: bool, por_defecto: u32) -> u32 {
    match politica(reglas, ruta, carpeta).1 {
        Some(Regla {
            rafaga: Some(n), ..
        }) => *n,
        _ => por_defecto,
    }
}

/// Si es un archivo o carpeta que no se suele querer compartir (ARQ 6.11), y de qué tipo.
pub fn sensible(nombre: &str, carpeta: bool) -> Option<&'static str> {
    let n = nombre.to_lowercase();
    let ext = n.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    if carpeta {
        return (n == ".ssh" || n == ".gnupg").then_some("claves privadas");
    }
    if matches!(ext, "pem" | "key" | "p12" | "pfx" | "ppk")
        || n.starts_with("id_rsa")
        || n.starts_with("id_ed25519")
        || n.starts_with("id_ecdsa")
    {
        Some("clave privada")
    } else if n == ".env" || n.starts_with(".env.") || n.starts_with("credentials") {
        Some("credenciales")
    } else if matches!(ext, "kdbx" | "kdb" | "1pif" | "agilekeychain") {
        Some("archivo de contraseñas")
    } else if n == "wallet.dat" || ext == "wallet" {
        Some("cartera")
    } else {
        None
    }
}

/// Un nombre que dará problemas en otro sistema (Windows, macOS, iPhone): el motivo y un
/// nombre propuesto (V-06-E08). En este set solo se muestran (`D-77`).
pub fn problema_de_nombre(nombre: &str) -> Option<(String, String)> {
    const PROHIBIDOS: &[char] = &['<', '>', ':', '"', '\\', '|', '?', '*'];
    const RESERVADOS: &[&str] = &[
        "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
        "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
    ];
    let propuesta = || {
        let mut s: String = nombre
            .chars()
            .map(|c| {
                if PROHIBIDOS.contains(&c) || c.is_control() {
                    '-'
                } else {
                    c
                }
            })
            .collect();
        while s.ends_with(' ') || s.ends_with('.') {
            s.pop();
        }
        if s.is_empty() {
            s = "sin nombre".into();
        }
        s
    };
    let base = nombre.split('.').next().unwrap_or("").to_lowercase();
    if let Some(c) = nombre
        .chars()
        .find(|c| PROHIBIDOS.contains(c) || c.is_control())
    {
        Some((format!("tiene «{c}», que Windows no admite"), propuesta()))
    } else if nombre.ends_with(' ') || nombre.ends_with('.') {
        Some(("termina en espacio o punto".into(), propuesta()))
    } else if RESERVADOS.contains(&base.trim_end()) {
        Some((
            "es un nombre reservado de Windows".into(),
            format!("{nombre} (1)"),
        ))
    } else if nombre.len() > 255 {
        // APFS y iPhone cuentan 255 bytes en UTF-8; NTFS, 255 caracteres.
        Some((
            format!("ocupa {} bytes y macOS admite 255", nombre.len()),
            nombre.chars().take(80).collect(),
        ))
    } else {
        None
    }
}

/// Lo que se ha encontrado en una carpeta antes de compartirla (V-06.b).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Analisis {
    /// Archivos.
    pub archivos: u64,
    /// Carpetas.
    pub carpetas: u64,
    /// Bytes.
    pub bytes: u64,
    /// Las tres extensiones más frecuentes, con cuántos archivos.
    pub extensiones: Vec<(String, u64)>,
    /// Archivos de más de 50 MB.
    pub grandes: u64,
    /// Sensibles: ruta, tipo y el patrón que los ignoraría.
    pub sensibles: Vec<(String, &'static str, String)>,
    /// Si parece código: lo que lo delata.
    pub codigo: Vec<String>,
    /// Por cada regla de la plantilla que encuentra algo: patrón, política y cuántos
    /// elementos afectaría.
    pub plantilla: Vec<(String, Politica, u64)>,
    /// Nombres con problemas: ruta, motivo y propuesta.
    pub nombres: Vec<(String, String, String)>,
}

/// Junta el análisis a partir de los lotes del recorrido.
#[derive(Debug, Default)]
pub struct Analizador {
    a: Analisis,
    ext: HashMap<String, u64>,
    por_plantilla: BTreeMap<usize, u64>,
}

/// Umbral de archivo grande (50 MB).
const GRANDE: u64 = 50 * 1024 * 1024;

impl Analizador {
    /// Analizador vacío.
    pub fn nuevo() -> Self {
        Self::default()
    }

    /// Añade un lote del recorrido.
    pub fn anadir(&mut self, lote: &[ElementoDisco]) {
        let plantilla = plantilla();
        for e in lote {
            let nombre = e.nombre();
            if e.carpeta {
                self.a.carpetas += 1;
            } else {
                self.a.archivos += 1;
                self.a.bytes += e.tamano;
                if e.tamano > GRANDE {
                    self.a.grandes += 1;
                }
                let ext = nombre
                    .rsplit_once('.')
                    .filter(|(b, _)| !b.is_empty())
                    .map_or_else(
                        || "(sin extensión)".to_string(),
                        |(_, x)| format!(".{}", x.to_lowercase()),
                    );
                *self.ext.entry(ext).or_default() += 1;
            }
            if MARCADORES_CODIGO.contains(&nombre.to_lowercase().as_str()) && !e.ruta.contains('/')
            {
                self.a.codigo.push(nombre.to_string());
            }
            if let Some(tipo) = sensible(nombre, e.carpeta) {
                // No se repiten los de dentro de una carpeta sensible ya anotada.
                let dentro = self
                    .a
                    .sensibles
                    .iter()
                    .any(|(r, _, p)| p.ends_with('/') && e.ruta.starts_with(&format!("{r}/")));
                if !dentro {
                    let patron = format!("/{}{}", e.ruta, if e.carpeta { "/" } else { "" });
                    self.a.sensibles.push((e.ruta.clone(), tipo, patron));
                }
            }
            if let Some((motivo, propuesta)) = problema_de_nombre(nombre) {
                self.a.nombres.push((e.ruta.clone(), motivo, propuesta));
            }
            // Lo que ignoraría o dejaría sin historial la plantilla (dentro de su carpeta).
            if let (_, Some(r)) = politica(&plantilla, &e.ruta, e.carpeta) {
                if let Some(i) = plantilla.iter().position(|x| x == r) {
                    *self.por_plantilla.entry(i).or_default() += 1;
                }
            }
        }
    }

    /// El análisis.
    pub fn terminar(mut self) -> Analisis {
        let mut ext: Vec<_> = self.ext.into_iter().collect();
        ext.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        ext.truncate(3);
        self.a.extensiones = ext;
        self.a.codigo.sort();
        self.a.codigo.dedup();
        let plantilla = plantilla();
        self.a.plantilla = self
            .por_plantilla
            .into_iter()
            .map(|(i, n)| (plantilla[i].patron.clone(), plantilla[i].politica, n))
            .collect();
        self.a
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patrones() {
        assert!(casa("node_modules/", "web/node_modules", true));
        assert!(!casa("node_modules/", "web/node_modules", false));
        assert!(casa("*.log", "a/b/servidor.LOG", false));
        assert!(!casa("*.log", "a/b/servidor.log.txt", false));
        assert!(casa("docs/borradores/", "docs/borradores", true));
        assert!(!casa("docs/borradores/", "otro/docs/borradores", true));
        assert!(casa("/.env", ".env", false));
        assert!(!casa("/.env", "web/.env", false));
        assert!(casa(".env", "web/.env", false));
        assert!(casa("docs/**/*.pdf", "docs/a/b/c.pdf", false));
        assert!(casa("informe-?.md", "informe-3.md", false));
    }

    #[test]
    fn la_primera_que_casa_con_la_ruta_o_sus_carpetas() {
        let r = vec![
            Regla::nueva(
                "web/node_modules/importante/",
                Politica::Versionar,
                Origen::Usuario,
            ),
            Regla::nueva("node_modules/", Politica::Excluir, Origen::Plantilla),
            Regla::nueva(".git/", Politica::SinHistorial, Origen::Plantilla),
        ];
        assert_eq!(
            politica(&r, "web/node_modules/x/y.js", false).0,
            Politica::Excluir
        );
        assert_eq!(
            politica(&r, "web/node_modules/importante/a.js", false).0,
            Politica::Versionar
        );
        assert_eq!(
            politica(&r, ".git/objects/ab/cd", false).0,
            Politica::SinHistorial
        );
        assert_eq!(
            politica(&r, "src/main.rs", false),
            (Politica::Versionar, None)
        );
    }

    #[test]
    fn sensibles_y_nombres() {
        assert_eq!(sensible(".ssh", true), Some("claves privadas"));
        assert_eq!(sensible("servidor.pem", false), Some("clave privada"));
        assert_eq!(sensible(".env", false), Some("credenciales"));
        assert_eq!(
            sensible("claves.kdbx", false),
            Some("archivo de contraseñas")
        );
        assert_eq!(sensible("informe.md", false), None);
        assert!(problema_de_nombre("notas: final.txt").is_some());
        assert_eq!(problema_de_nombre("acta.").unwrap().1, "acta");
        assert!(problema_de_nombre("CON.txt").is_some());
        assert!(problema_de_nombre("año 2026 ñ.txt").is_none());
    }

    #[test]
    fn patrones_que_no_valen() {
        assert!(validar_patron("  ").is_err());
        assert!(validar_patron("a\\b").is_err());
        assert!(validar_patron("../fuera/").is_err());
        assert_eq!(validar_patron(" *.log ").unwrap(), "*.log");
    }
}
