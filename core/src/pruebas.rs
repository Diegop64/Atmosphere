//! Carpetas de trabajo de los tests del proyecto, dentro de `<proyecto>\atm-pruebas\`
//! (en el mismo disco que el proyecto). La carpeta está en el repositorio, así que la tiene
//! cualquiera que lo descargue; lo que hay dentro no se sube (lo indica su `.gitignore`).
//!
//! - `atm-pruebas\temporales\` ([`raiz`]): lo que crean los tests mientras corren. Se vacía
//!   sola. La variable de entorno `ATM_CARPETA_PRUEBAS` la cambia (por ejemplo, para probar
//!   en otro disco).
//! - `atm-pruebas\permanentes\` ([`permanentes`]): archivos de muestra de varios tipos que
//!   se quedan entre ejecuciones y que los tests **solo leen** (por ejemplo, la medición del
//!   almacén del set D). Se generan con `scripts\datos\generar_permanentes.py`.
//!
//! Todos los tests usan [`CarpetaDePrueba`]: crea una carpeta vacía con nombre único y la
//! borra al terminar, **también si el test falla** (se borra al soltarse, y Rust suelta las
//! variables aunque el test se corte con un pánico). Se usa como una ruta (`d.join(…)`).

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// `<proyecto>\atm-pruebas`.
pub fn carpeta_del_proyecto() -> PathBuf {
    // CARGO_MANIFEST_DIR es la carpeta de este módulo (`<proyecto>\core`).
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join("atm-pruebas")
}

/// Carpeta donde los tests crean sus archivos temporales: `ATM_CARPETA_PRUEBAS` si está
/// definida y, si no, `<proyecto>\atm-pruebas\temporales`.
pub fn raiz() -> PathBuf {
    if let Some(r) = std::env::var_os("ATM_CARPETA_PRUEBAS") {
        return PathBuf::from(r);
    }
    carpeta_del_proyecto().join("temporales")
}

/// Archivos de muestra permanentes: `<proyecto>\atm-pruebas\permanentes`. Los tests solo
/// los leen. Puede no existir (por ejemplo, en la integración continua): quien la use debe
/// comprobarlo y saltarse si falta.
pub fn permanentes() -> PathBuf {
    carpeta_del_proyecto().join("permanentes")
}

/// Una carpeta vacía y de nombre único dentro de [`raiz`], que se borra al soltarla.
#[derive(Debug)]
pub struct CarpetaDePrueba {
    ruta: PathBuf,
}

impl CarpetaDePrueba {
    /// Crea `<raíz>\<nombre>-<proceso>-<n>`, vacía.
    pub fn nueva(nombre: &str) -> io::Result<Self> {
        static CONTADOR: AtomicU64 = AtomicU64::new(0);
        let n = CONTADOR.fetch_add(1, Ordering::Relaxed);
        let ruta = raiz().join(format!("{nombre}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&ruta);
        std::fs::create_dir_all(&ruta)?;
        Ok(Self { ruta })
    }

    /// Ruta de la carpeta.
    pub fn ruta(&self) -> &Path {
        &self.ruta
    }
}

impl std::ops::Deref for CarpetaDePrueba {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.ruta
    }
}

impl AsRef<Path> for CarpetaDePrueba {
    fn as_ref(&self) -> &Path {
        &self.ruta
    }
}

impl Drop for CarpetaDePrueba {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.ruta);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crea_una_carpeta_vacia_y_unica_en_el_proyecto_y_la_borra() {
        let a = CarpetaDePrueba::nueva("prueba").unwrap();
        let b = CarpetaDePrueba::nueva("prueba").unwrap();
        assert_ne!(a.ruta(), b.ruta());
        assert!(a.ruta().starts_with(raiz()));
        if std::env::var_os("ATM_CARPETA_PRUEBAS").is_none() {
            assert!(a.ruta().to_string_lossy().contains("atm-pruebas"));
            assert!(raiz().ends_with("temporales"));
            // La carpeta del repositorio, con su LEEME, es la que se usa.
            assert!(carpeta_del_proyecto().join("LEEME.md").exists());
            // Los temporales nunca caen en la carpeta permanente.
            assert!(!a.ruta().starts_with(permanentes()));
        }
        std::fs::write(a.ruta().join("x.txt"), b"x").unwrap();
        let ruta = a.ruta().to_path_buf();
        drop(a);
        assert!(!ruta.exists());
    }

    #[test]
    fn se_borra_aunque_el_test_falle_a_mitad() {
        let mut ruta = None;
        let resultado = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let d = CarpetaDePrueba::nueva("panico").unwrap();
            std::fs::write(d.join("a-medias.txt"), b"x").unwrap();
            ruta = Some(d.to_path_buf());
            panic!("fallo a propósito: la carpeta tiene que borrarse igual");
        }));
        assert!(resultado.is_err());
        let ruta = ruta.unwrap();
        assert!(!ruta.exists(), "quedó {}", ruta.display());
    }
}
