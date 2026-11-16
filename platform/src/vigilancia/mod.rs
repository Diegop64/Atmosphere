//! Vigilancia de una carpeta bajo avalancha (prueba de concepto TT-0.04, ARQ 6.5, ESC-10).
//!
//! Sigue la mecánica de 6.5:
//!
//! - Los avisos del sistema solo alimentan un **conjunto de rutas pendientes de revisar**,
//!   sin duplicados ([`windows::Vigilante`]). Nunca una operación por aviso.
//! - Para revisar una ruta se mira cómo está ahora en el disco ([`aplicar_pendientes`]): si
//!   no existe, sale de la lista con todo lo que tuviera debajo; si es un archivo, se anota
//!   su tamaño; si es una carpeta, se reescanea ese subárbol.
//! - Si el sistema avisa de que perdió avisos, se reescanea la carpeta vigilada entera
//!   ([`escanear`]).
//!
//! Todo lo que no habla con el sistema (la lista, el escaneo, la comparación y el
//! generador de cambios) es código normal y se prueba en cualquier sistema.

pub mod generador;
#[cfg(windows)]
#[allow(unsafe_code)] // D-56: llamadas a Windows, cada bloque justificado con `SEGURIDAD:`
pub mod windows;

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Lo que se sabe de una entrada de la lista.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entrada {
    /// Una carpeta.
    Carpeta,
    /// Un archivo y su tamaño en bytes.
    Archivo(u64),
}

/// Lo que el programa cree que hay en la carpeta: ruta relativa → entrada.
///
/// Ordenada por ruta, así las entradas de un subárbol quedan juntas.
pub type Lista = BTreeMap<PathBuf, Entrada>;

/// Recorre `raiz` entera. No sigue enlaces simbólicos ni uniones: se omiten, igual que
/// hará el reconciliador (6.5, SEC-33).
pub fn escanear(raiz: &Path) -> io::Result<Lista> {
    let mut lista = Lista::new();
    escanear_en(raiz, Path::new(""), &mut lista)?;
    Ok(lista)
}

fn escanear_en(raiz: &Path, relativa: &Path, lista: &mut Lista) -> io::Result<()> {
    let leer = match fs::read_dir(raiz.join(relativa)) {
        Ok(l) => l,
        // La carpeta pudo desaparecer mientras se recorría: lo verá el siguiente aviso.
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    for e in leer {
        let e = match e {
            Ok(e) => e,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        let tipo = match e.file_type() {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        let rel = relativa.join(e.file_name());
        if tipo.is_symlink() {
            continue;
        } else if tipo.is_dir() {
            lista.insert(rel.clone(), Entrada::Carpeta);
            escanear_en(raiz, &rel, lista)?;
        } else if tipo.is_file() {
            match e.metadata() {
                Ok(m) => {
                    lista.insert(rel, Entrada::Archivo(m.len()));
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
    }
    Ok(())
}

/// Quita de la lista `ruta` y todo lo que cuelga de ella.
fn quitar_subarbol(lista: &mut Lista, ruta: &Path) {
    lista.remove(ruta);
    let debajo: Vec<PathBuf> = lista
        .range(ruta.to_path_buf()..)
        .skip_while(|(p, _)| p.as_path() == ruta)
        .take_while(|(p, _)| p.starts_with(ruta))
        .map(|(p, _)| p.clone())
        .collect();
    for p in debajo {
        lista.remove(&p);
    }
}

/// Revisa en el disco cada ruta pendiente y corrige la lista. Devuelve cuántas rutas
/// revisó.
pub fn aplicar_pendientes(
    lista: &mut Lista,
    raiz: &Path,
    pendientes: &HashSet<PathBuf>,
) -> io::Result<usize> {
    let mut rutas: Vec<&PathBuf> = pendientes.iter().collect();
    // Las carpetas antes que su contenido.
    rutas.sort();
    for rel in &rutas {
        revisar(lista, raiz, rel)?;
    }
    Ok(rutas.len())
}

fn revisar(lista: &mut Lista, raiz: &Path, rel: &Path) -> io::Result<()> {
    if rel.as_os_str().is_empty() {
        return Ok(());
    }
    match fs::symlink_metadata(raiz.join(rel)) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            quitar_subarbol(lista, rel);
            Ok(())
        }
        Err(e) => Err(e),
        Ok(m) if m.file_type().is_symlink() => {
            quitar_subarbol(lista, rel);
            Ok(())
        }
        Ok(m) if m.is_dir() => {
            quitar_subarbol(lista, rel);
            anotar_ascendientes(lista, rel);
            lista.insert(rel.to_path_buf(), Entrada::Carpeta);
            escanear_en(raiz, rel, lista)
        }
        Ok(m) => {
            if matches!(lista.get(rel), Some(Entrada::Carpeta)) {
                quitar_subarbol(lista, rel);
            }
            anotar_ascendientes(lista, rel);
            lista.insert(rel.to_path_buf(), Entrada::Archivo(m.len()));
            Ok(())
        }
    }
}

/// Si llega el aviso de un archivo cuya carpeta no estaba en la lista (porque el aviso de
/// la carpeta se perdió o llegó después), se anotan sus carpetas.
fn anotar_ascendientes(lista: &mut Lista, rel: &Path) {
    let mut p = rel.parent();
    while let Some(c) = p {
        if c.as_os_str().is_empty() {
            break;
        }
        lista.entry(c.to_path_buf()).or_insert(Entrada::Carpeta);
        p = c.parent();
    }
}

/// Diferencias entre lo que cree el programa y lo que hay.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Diferencias {
    /// Están en el disco y no en la lista.
    pub faltan: Vec<PathBuf>,
    /// Están en la lista y ya no en el disco.
    pub sobran: Vec<PathBuf>,
    /// Están en los dos, pero con otro tamaño o tipo.
    pub distintas: Vec<PathBuf>,
}

impl Diferencias {
    /// Número total de diferencias.
    pub fn total(&self) -> usize {
        self.faltan.len() + self.sobran.len() + self.distintas.len()
    }
}

impl std::fmt::Display for Diferencias {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.total() == 0 {
            return write!(f, "ninguna");
        }
        let ej: Vec<String> = self
            .faltan
            .iter()
            .chain(&self.sobran)
            .chain(&self.distintas)
            .take(3)
            .map(|p| p.display().to_string())
            .collect();
        write!(
            f,
            "{} (faltan {}, sobran {}, distinto tamaño {}; p. ej. {})",
            self.total(),
            self.faltan.len(),
            self.sobran.len(),
            self.distintas.len(),
            ej.join(", ")
        )
    }
}

/// Compara la lista del programa con la del disco.
pub fn comparar(lista: &Lista, disco: &Lista) -> Diferencias {
    let mut d = Diferencias::default();
    for (p, e) in disco {
        match lista.get(p) {
            None => d.faltan.push(p.clone()),
            Some(x) if x != e => d.distintas.push(p.clone()),
            Some(_) => {}
        }
    }
    for p in lista.keys() {
        if !disco.contains_key(p) {
            d.sobran.push(p.clone());
        }
    }
    d
}

/// Cuenta archivos, carpetas y bytes de una lista.
pub fn resumen(lista: &Lista) -> (usize, usize, u64) {
    let mut archivos = 0;
    let mut carpetas = 0;
    let mut bytes = 0;
    for e in lista.values() {
        match e {
            Entrada::Carpeta => carpetas += 1,
            Entrada::Archivo(t) => {
                archivos += 1;
                bytes += t;
            }
        }
    }
    (archivos, carpetas, bytes)
}

/// Recorre un búfer de avisos de `ReadDirectoryChangesW` (una cadena de
/// `FILE_NOTIFY_INFORMATION`) y llama a `f(accion, nombre)` por cada uno.
///
/// Formato de cada aviso: desplazamiento al siguiente (4 bytes, 0 en el último), acción
/// (4 bytes), longitud del nombre en bytes (4 bytes) y el nombre en UTF-16, relativo a la
/// carpeta vigilada. Todo en little-endian. Se lee sin suponer nada: si algo se sale del
/// búfer, devuelve un error en vez de leer fuera.
///
/// Devuelve cuántos avisos había.
pub fn interpretar_avisos(datos: &[u8], mut f: impl FnMut(u32, String)) -> Result<usize, String> {
    let leer = |o: usize| -> Option<u32> {
        datos
            .get(o..o + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let mut o = 0usize;
    let mut n = 0usize;
    loop {
        let (Some(siguiente), Some(accion), Some(largo)) = (leer(o), leer(o + 4), leer(o + 8))
        else {
            return Err(format!("aviso incompleto en la posición {o}"));
        };
        let largo = largo as usize;
        let Some(nombre) = datos.get(o + 12..o + 12 + largo) else {
            return Err(format!("nombre fuera del búfer en la posición {o}"));
        };
        if !largo.is_multiple_of(2) {
            return Err(format!("nombre con longitud impar en la posición {o}"));
        }
        let unidades: Vec<u16> = nombre
            .chunks_exact(2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .collect();
        f(accion, String::from_utf16_lossy(&unidades));
        n += 1;
        if siguiente == 0 {
            return Ok(n);
        }
        if !siguiente.is_multiple_of(4) || (siguiente as usize) < 12 {
            return Err(format!("desplazamiento no válido en la posición {o}"));
        }
        o += siguiente as usize;
    }
}

#[cfg(test)]
mod tests {
    use super::generador::{Generador, Plan};
    use super::*;
    use std::time::Duration;

    /// Carpeta de prueba que se borra sola al terminar, aunque el test falle.
    fn carpeta(nombre: &str) -> atmosphere_core::pruebas::CarpetaDePrueba {
        atmosphere_core::pruebas::CarpetaDePrueba::nueva(&format!("vig-{nombre}")).unwrap()
    }

    fn plan(operaciones: u64) -> Plan {
        Plan {
            operaciones,
            duracion: Duration::ZERO,
            carpetas: 20,
            semilla: 7,
            tam_max: 2048,
        }
    }

    #[test]
    fn el_escaneo_coincide_con_lo_que_dice_el_generador() {
        let d = carpeta("gen");
        let inf = Generador::new(&d, plan(3000)).ejecutar().unwrap();
        let disco = escanear(&d).unwrap();
        assert_eq!(comparar(&inf.esperado, &disco).total(), 0);
        assert!(
            inf.creados > 0 && inf.modificados > 0 && inf.borrados > 0,
            "{inf:?}"
        );
        assert_eq!(inf.creados + inf.modificados + inf.borrados, 3000);
    }

    #[test]
    fn con_todos_los_avisos_la_lista_coincide_sin_reescanear() {
        let d = carpeta("todos");
        let mut lista = escanear(&d).unwrap();
        let inf = Generador::new(&d, plan(3000)).ejecutar().unwrap();
        aplicar_pendientes(&mut lista, &d, &inf.tocadas).unwrap();
        assert_eq!(comparar(&lista, &escanear(&d).unwrap()).total(), 0);
    }

    #[test]
    fn si_se_pierden_avisos_quedan_diferencias_y_el_reescaneo_las_recupera() {
        let d = carpeta("perdidos");
        let mut lista = escanear(&d).unwrap();
        let inf = Generador::new(&d, plan(3000)).ejecutar().unwrap();
        // Se pierde uno de cada tres avisos.
        let mut parte: Vec<PathBuf> = inf.tocadas.iter().cloned().collect();
        parte.sort();
        let parte: HashSet<PathBuf> = parte
            .into_iter()
            .enumerate()
            .filter(|(i, _)| i % 3 != 0)
            .map(|(_, p)| p)
            .collect();
        aplicar_pendientes(&mut lista, &d, &parte).unwrap();
        let disco = escanear(&d).unwrap();
        assert!(comparar(&lista, &disco).total() > 0);
        let lista = escanear(&d).unwrap();
        assert_eq!(comparar(&lista, &disco).total(), 0);
    }

    #[test]
    fn una_carpeta_borrada_se_lleva_su_contenido_y_una_nueva_se_recorre() {
        let d = carpeta("subarbol");
        fs::create_dir_all(d.join("a/b")).unwrap();
        fs::write(d.join("a/b/x.txt"), b"123").unwrap();
        fs::write(d.join("ab.txt"), b"1").unwrap();
        let mut lista = escanear(&d).unwrap();
        assert_eq!(lista.len(), 4);

        fs::remove_dir_all(d.join("a")).unwrap();
        fs::create_dir_all(d.join("c/d")).unwrap();
        fs::write(d.join("c/d/y.txt"), b"12345").unwrap();
        // Solo llegan los avisos de las carpetas de arriba.
        let pendientes: HashSet<PathBuf> = ["a", "c"].iter().map(PathBuf::from).collect();
        aplicar_pendientes(&mut lista, &d, &pendientes).unwrap();
        assert_eq!(comparar(&lista, &escanear(&d).unwrap()).total(), 0);
        assert_eq!(lista.get(Path::new("ab.txt")), Some(&Entrada::Archivo(1)));
        assert_eq!(
            lista.get(Path::new("c/d/y.txt")),
            Some(&Entrada::Archivo(5))
        );
    }

    #[test]
    fn el_aviso_de_un_archivo_anota_sus_carpetas() {
        let d = carpeta("ascend");
        let mut lista = escanear(&d).unwrap();
        fs::create_dir_all(d.join("p/q")).unwrap();
        fs::write(d.join("p/q/z.txt"), b"z").unwrap();
        let pendientes: HashSet<PathBuf> = [PathBuf::from("p/q/z.txt")].into_iter().collect();
        aplicar_pendientes(&mut lista, &d, &pendientes).unwrap();
        assert_eq!(comparar(&lista, &escanear(&d).unwrap()).total(), 0);
    }

    fn aviso(siguiente: u32, accion: u32, nombre: &str) -> Vec<u8> {
        let n: Vec<u8> = nombre.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let mut v = Vec::new();
        v.extend_from_slice(&siguiente.to_le_bytes());
        v.extend_from_slice(&accion.to_le_bytes());
        v.extend_from_slice(&(n.len() as u32).to_le_bytes());
        v.extend_from_slice(&n);
        while v.len() % 4 != 0 {
            v.push(0);
        }
        v
    }

    #[test]
    fn interpreta_una_cadena_de_avisos() {
        let mut primero = aviso(0, 3, "x");
        let salto = primero.len() as u32;
        primero[..4].copy_from_slice(&salto.to_le_bytes());
        let mut todo = primero;
        todo.extend_from_slice(&aviso(0, 1, "d001\\año.txt"));
        let mut vistos = Vec::new();
        let n = interpretar_avisos(&todo, |acc, nom| vistos.push((acc, nom))).unwrap();
        assert_eq!(n, 2);
        assert_eq!(
            vistos,
            vec![(3, "x".to_string()), (1, "d001\\año.txt".to_string())]
        );
    }

    #[test]
    fn un_bufer_roto_da_error_y_no_lee_fuera() {
        let mut a = aviso(0, 1, "abc");
        a[8] = 200; // longitud del nombre mayor que el búfer
        assert!(interpretar_avisos(&a, |_, _| {}).is_err());
        assert!(interpretar_avisos(&a[..6], |_, _| {}).is_err());
        let mut b = aviso(0, 1, "abc");
        b[0] = 2; // siguiente que no avanza lo suficiente
        assert!(interpretar_avisos(&b, |_, _| {}).is_err());
    }

    #[test]
    fn la_comparacion_distingue_los_tres_casos() {
        let mut a = Lista::new();
        let mut b = Lista::new();
        a.insert("solo-lista".into(), Entrada::Archivo(1));
        b.insert("solo-disco".into(), Entrada::Archivo(1));
        a.insert("igual".into(), Entrada::Archivo(2));
        b.insert("igual".into(), Entrada::Archivo(2));
        a.insert("tam".into(), Entrada::Archivo(2));
        b.insert("tam".into(), Entrada::Archivo(3));
        let d = comparar(&a, &b);
        assert_eq!(d.faltan, vec![PathBuf::from("solo-disco")]);
        assert_eq!(d.sobran, vec![PathBuf::from("solo-lista")]);
        assert_eq!(d.distintas, vec![PathBuf::from("tam")]);
        assert_eq!(resumen(&b), (3, 0, 6));
        assert!(d
            .to_string()
            .starts_with("3 (faltan 1, sobran 1, distinto tamaño 1"));
        assert_eq!(Diferencias::default().to_string(), "ninguna");
    }
}
