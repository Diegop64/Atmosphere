//! Dejar de compartir una carpeta y reanudarla (set O de la fase 1, HU-1.11; V-07-E06, A-19;
//! ARQ 6.6, DUD-25, PA-09; `D-89`).
//!
//! **Dejar de compartir** para todo lo que trabaja en ella, lo anota en su registro, firma el
//! último punto de control y marca la carpeta compartida como `archivado` en `space.sqlite` y en
//! `device.sqlite`. No toca la carpeta ni su historial, que se queda en `.atmosphere`.
//!
//! **Reanudar.** Al elegir de nuevo esa carpeta para compartirla (la misma ruta, o la misma
//! carpeta en otro sitio de su disco), se ofrece seguir con lo que había. Lo que cambió
//! mientras tanto lo encuentra la lectura completa del arranque, como con la app cerrada: lo
//! que falta va a la papelera, lo nuevo entra y lo cambiado guarda una versión.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atmosphere_core::cola::Cola;
use atmosphere_core::equipo::EspacioRegistrado;
use atmosphere_core::espacio::Lector;
use atmosphere_platform::carpetas::Volumen;
use serde::Serialize;

use super::espacios::{hex, InfoEspacio};
use super::{texto, Nucleo, Resultado};

/// Cuánto se espera a que quien esté usando la carpeta la suelte.
const ESPERA: Duration = Duration::from_secs(10);

/// Una carpeta que ya se compartió y se puede reanudar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ReanudarVista {
    /// Identificador (hexadecimal).
    pub id: String,
    /// El nombre que tenía.
    pub nombre: String,
    /// Cuándo se creó (ms).
    pub creada_ms: i64,
    /// Cuándo se dejó de compartir (ms).
    pub dejada_ms: i64,
    /// Archivos que tenía.
    pub archivos: u64,
    /// Versiones con contenido que se conservan.
    pub versiones: u64,
    /// Bytes de su historial.
    pub historial: u64,
}

fn misma_ruta(a: &Path, b: &Path) -> bool {
    if cfg!(windows) {
        a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase()
    } else {
        a == b
    }
}

impl Nucleo {
    /// La archivada que corresponde a `ruta`, la que se dejó de compartir más tarde.
    fn archivada_en(
        &self,
        ruta: &Path,
        vol: &Volumen,
    ) -> Option<(EspacioRegistrado, ReanudarVista)> {
        let equipo = self.id_del_equipo().ok()?;
        let fs_id = atmosphere_platform::discos::id_de_carpeta(ruta).ok();
        self.con_equipo(|e| e.espacios().map_err(texto))
            .ok()?
            .into_iter()
            .filter(|r| r.estado == "archivado" && r.volumen_id == vol.id)
            .filter_map(|mut r| {
                let interna = atmosphere_core::espacio::carpeta_interna(&vol.raiz, &r.space_id);
                let l = Lector::abrir(&interna).ok()?;
                let d = l.datos().ok()?;
                let guardado = l.fs_id_de_la_raiz().ok()?;
                let misma = misma_ruta(&r.raiz, ruta) || (fs_id.is_some() && fs_id == guardado);
                if !misma || d.anfitrion != equipo {
                    return None;
                }
                let n = |sql: &str| -> Option<i64> {
                    l.conexion().query_row(sql, [], |f| f.get(0)).ok()
                };
                let v = ReanudarVista {
                    id: hex(&r.space_id),
                    nombre: r.nombre.clone(),
                    creada_ms: n("SELECT created_at FROM space")?,
                    dejada_ms: n("SELECT ts FROM log ORDER BY id DESC LIMIT 1").unwrap_or(0),
                    archivos: l.resumen().ok()?.archivos,
                    versiones: n("SELECT count(*) FROM versions WHERE storage <> 'none'")?
                        .unsigned_abs(),
                    historial: l.ocupacion().ok()?.historial,
                };
                r.raiz = ruta.to_path_buf();
                Some((r, v))
            })
            .max_by_key(|x| x.1.dejada_ms)
    }

    pub(super) fn se_puede_reanudar(&self, ruta: &Path, vol: &Volumen) -> Option<ReanudarVista> {
        self.archivada_en(ruta, vol).map(|x| x.1)
    }

    /// A-19 «Quitar»: deja de compartir una carpeta. Vuelve cuando nada la usa ya.
    ///
    /// # Errors
    ///
    /// Si no existe o no se puede anotar; en ese caso sigue compartida.
    pub fn dejar_de_compartir(&self, espacio: &str) -> Resultado<String> {
        let a = self.abierto(espacio)?;
        let sid = a.space_id();
        // Que nadie la abra ni la cierre por su cuenta mientras tanto (HU-1.41).
        let turno = self.guardian.turno.lock().map_err(texto)?;
        let a = self.abierto(espacio).unwrap_or(a);
        let registrada = self
            .con_equipo(|e| e.espacios().map_err(texto))?
            .into_iter()
            .find(|r| r.space_id == sid)
            .ok_or("Esa carpeta compartida no existe.")?;
        let equipo = self.id_del_equipo()?;
        // Fuera de la lista: nada nuevo empieza en ella.
        self.espacios
            .lista
            .lock()
            .map_err(texto)?
            .retain(|x| x.space_id() != sid);
        self.olvidar_anadir();
        *self.deshacer.0.lock().map_err(texto)? = None;
        a.detener();
        let hecho = (|| -> Resultado<()> {
            if a.interna().is_some() {
                let cola = a.cola_abierta(equipo)?;
                cola.archivar(true)?;
                drop(cola);
                let sola = Arc::new(Mutex::new(vec![a.clone()]));
                super::puntos::ultima_pasada(&sola, self.identidad_compartida(), &self.carpeta);
            }
            // HU-1.43: archivada por dentro, todavía compartida para este equipo.
            atmosphere_core::fallos::punto("compartir-archivada");
            self.con_equipo(|e| {
                e.poner_estado_espacio(&sid, "archivado", &registrada.nombre, &registrada.raiz)
                    .map_err(texto)
            })?;
            Ok(())
        })();
        a.soltar_cola(ESPERA);
        if let Err(e) = hecho {
            // Como estaba: se vuelve a abrir.
            if let Ok(s) = super::discos::localizar(&registrada, Some(equipo), false) {
                if let Ok(c) = Cola::abrir(&s.interna, equipo) {
                    let _ = c.archivar(false);
                }
            }
            self.abrir_registrada(registrada, Some(equipo));
            drop(turno);
            return Err(format!("No se ha podido dejar de compartir: {e}"));
        }
        Ok(format!(
            "«{}» ya no se comparte. Tus archivos y su historial siguen donde estaban.",
            registrada.nombre
        ))
    }

    /// Reanuda la carpeta elegida ([`Nucleo::comprobar_carpeta`]) con el historial que tenía,
    /// sus reglas y sus ajustes, y `nombre`.
    ///
    /// # Errors
    ///
    /// Si no hay nada que reanudar en ella o no se puede abrir.
    pub fn reanudar_carpeta_compartida(&self, nombre: &str) -> Resultado<InfoEspacio> {
        let nombre = atmosphere_core::espacio::validar_nombre(nombre)?;
        let equipo = self.id_del_equipo()?;
        let (ruta, _) = self
            .espacios
            .candidata
            .lock()
            .map_err(texto)?
            .clone()
            .ok_or("Elige primero una carpeta.")?;
        let otra_vez = self.comprobar_carpeta(&ruta)?;
        if !otra_vez.se_puede {
            return Err(otra_vez.motivos.join(" "));
        }
        let (ruta, vol) = self
            .espacios
            .candidata
            .lock()
            .map_err(texto)?
            .take()
            .ok_or("Elige primero una carpeta.")?;
        let (mut r, _) = self
            .archivada_en(&ruta, &vol)
            .ok_or("Esta carpeta no tiene un historial que reanudar.")?;
        r.nombre.clone_from(&nombre);
        r.estado = "activo".into();
        let interna = atmosphere_core::espacio::carpeta_interna(&vol.raiz, &r.space_id);
        {
            let c = Cola::abrir(&interna, equipo).map_err(texto)?;
            c.situar(
                &nombre,
                &ruta,
                atmosphere_platform::discos::id_de_carpeta(&ruta).ok(),
                Some(&vol.id),
            )?;
            c.archivar(false)?;
        }
        // HU-1.43: en marcha por dentro, todavía archivada para este equipo: se ofrece igual.
        atmosphere_core::fallos::punto("compartir-reanudada");
        self.con_equipo(|e| {
            e.poner_estado_espacio(&r.space_id, "activo", &nombre, &ruta)
                .map_err(texto)
        })?;
        self.parar_analisis();
        let a = self.abrir_registrada(r, Some(equipo));
        Ok(self.info(&a))
    }
}

impl super::espacios::Abierto {
    /// Cierra su escritor, esperando como mucho `espera` a quien aún lo use.
    /// `false` si alguien la sigue usando.
    pub(super) fn soltar_cola(&self, espera: Duration) -> bool {
        let Some(c) = self.quitar_cola() else {
            return true;
        };
        let limite = Instant::now() + espera;
        while Arc::strong_count(&c) > 1 && Instant::now() < limite {
            std::thread::sleep(Duration::from_millis(20));
        }
        Arc::strong_count(&c) == 1
    }

    /// Si se ha dejado de compartir, ya no está disponible o se está cerrando la app.
    pub(super) fn parada(&self) -> bool {
        self.parar().load(Ordering::SeqCst)
    }
}
