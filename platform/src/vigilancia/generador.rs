//! Generador de avalanchas: crea, modifica y borra archivos a un ritmo fijado.
//!
//! Es determinista (misma semilla, mismas operaciones) y anota lo que deja en el disco,
//! para poder comparar al final.
//!
//! - **Crear:** un archivo nuevo en una de las subcarpetas `dNNN`, que se crea la primera
//!   vez que hace falta (así también se prueban carpetas nuevas con contenido).
//! - **Modificar:** reescribe un archivo existente **cambiando su tamaño**, para que la
//!   comparación por tamaño lo detecte siempre.
//! - **Borrar:** borra un archivo existente.
//!
//! Hasta que hay 1000 archivos solo crea; después, la mitad de las veces crea, un 30 %
//! modifica y un 20 % borra.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::{Entrada, Lista};

/// Qué avalancha generar.
#[derive(Debug, Clone)]
pub struct Plan {
    /// Número de operaciones sobre archivos (crear, modificar o borrar).
    pub operaciones: u64,
    /// Tiempo en que repartirlas. Con cero, van lo más rápido posible.
    pub duracion: Duration,
    /// Número de subcarpetas entre las que se reparten los archivos.
    pub carpetas: u32,
    /// Semilla del azar.
    pub semilla: u64,
    /// Tamaño máximo de cada archivo, en bytes.
    pub tam_max: u64,
}

impl Default for Plan {
    fn default() -> Self {
        Self {
            operaciones: 200_000,
            duracion: Duration::from_secs(60),
            carpetas: 200,
            semilla: 2026,
            tam_max: 4096,
        }
    }
}

/// Lo que hizo el generador.
#[derive(Debug, Clone, Default)]
pub struct Informe {
    /// Archivos creados.
    pub creados: u64,
    /// Archivos modificados.
    pub modificados: u64,
    /// Archivos borrados.
    pub borrados: u64,
    /// Subcarpetas creadas.
    pub carpetas_creadas: u64,
    /// Tiempo que tardó.
    pub duracion: Duration,
    /// Rutas relativas que tocó, sin duplicados.
    pub tocadas: HashSet<PathBuf>,
    /// Lo que debe haber en el disco al terminar.
    pub esperado: Lista,
}

/// Ejecuta un [`Plan`] sobre una carpeta.
#[derive(Debug)]
pub struct Generador {
    raiz: PathBuf,
    plan: Plan,
}

impl Generador {
    /// Prepara el generador. `raiz` debe existir y estar vacía.
    pub fn new(raiz: &Path, plan: Plan) -> Self {
        Self {
            raiz: raiz.to_path_buf(),
            plan,
        }
    }

    /// Hace todas las operaciones.
    pub fn ejecutar(&self) -> io::Result<Informe> {
        let plan = &self.plan;
        let carpetas = plan.carpetas.max(1);
        let relleno = vec![b'x'; usize::try_from(plan.tam_max).unwrap_or(4096) + 1];
        let mut azar = plan.semilla | 1;
        let mut inf = Informe::default();
        let mut vivos: Vec<PathBuf> = Vec::new();
        let mut tamanos: HashMap<PathBuf, u64> = HashMap::new();
        let mut creadas: HashSet<u32> = HashSet::new();
        let mut contador: u64 = 0;
        let inicio = Instant::now();

        for i in 0..plan.operaciones {
            if !plan.duracion.is_zero() {
                let objetivo = plan.duracion.mul_f64(i as f64 / plan.operaciones as f64);
                let pasado = inicio.elapsed();
                if objetivo > pasado + Duration::from_millis(1) {
                    std::thread::sleep(objetivo - pasado);
                }
            }
            azar = siguiente(azar);
            let dado = azar % 100;
            if vivos.len() < 1000 || dado < 50 {
                let n = u32::try_from(azar >> 32).unwrap_or(0) % carpetas;
                let carpeta = PathBuf::from(format!("d{n:03}"));
                if creadas.insert(n) {
                    fs::create_dir(self.raiz.join(&carpeta))?;
                    inf.carpetas_creadas += 1;
                    inf.tocadas.insert(carpeta.clone());
                    inf.esperado.insert(carpeta.clone(), Entrada::Carpeta);
                }
                contador += 1;
                let rel = carpeta.join(format!("f{contador:07}.txt"));
                azar = siguiente(azar);
                let tam = azar % (plan.tam_max + 1);
                fs::write(self.raiz.join(&rel), &relleno[..tam as usize])?;
                inf.creados += 1;
                tamanos.insert(rel.clone(), tam);
                vivos.push(rel.clone());
                inf.tocadas.insert(rel);
            } else {
                azar = siguiente(azar);
                let idx = (azar % vivos.len() as u64) as usize;
                if dado < 80 {
                    let rel = vivos[idx].clone();
                    let antes = tamanos.get(&rel).copied().unwrap_or(0);
                    azar = siguiente(azar);
                    let tam = (antes + 1 + azar % plan.tam_max.max(1)) % (plan.tam_max + 1);
                    fs::write(self.raiz.join(&rel), &relleno[..tam as usize])?;
                    inf.modificados += 1;
                    tamanos.insert(rel.clone(), tam);
                    inf.tocadas.insert(rel);
                } else {
                    let rel = vivos.swap_remove(idx);
                    fs::remove_file(self.raiz.join(&rel))?;
                    inf.borrados += 1;
                    tamanos.remove(&rel);
                    inf.tocadas.insert(rel);
                }
            }
        }
        inf.duracion = inicio.elapsed();
        for (p, t) in tamanos {
            inf.esperado.insert(p, Entrada::Archivo(t));
        }
        Ok(inf)
    }
}

fn siguiente(mut x: u64) -> u64 {
    x ^= x << 13;
    x ^= x >> 7;
    x ^= x << 17;
    x
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_misma_semilla_da_lo_mismo_y_respeta_el_ritmo() {
        let base = atmosphere_core::pruebas::CarpetaDePrueba::nueva("gen").unwrap();
        let (a, b) = (base.join("a"), base.join("b"));
        fs::create_dir_all(&a).unwrap();
        fs::create_dir_all(&b).unwrap();
        let plan = Plan {
            operaciones: 1500,
            duracion: Duration::from_millis(300),
            carpetas: 5,
            semilla: 11,
            tam_max: 100,
        };
        let ia = Generador::new(&a, plan.clone()).ejecutar().unwrap();
        let ib = Generador::new(&b, plan).ejecutar().unwrap();
        assert_eq!(ia.esperado, ib.esperado);
        assert!(
            ia.duracion >= Duration::from_millis(290),
            "{:?}",
            ia.duracion
        );
    }
}
