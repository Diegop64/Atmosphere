//! Análisis al compartir (V-06.b; HU-1.07, HU-1.08) y reglas de la carpeta compartida
//! (V-07.b; HU-1.09). Set D de la fase 1, `D-77`.
//!
//! El análisis recorre la carpeta elegida entera, sin guardar nada, y a la vez pide a
//! Microsoft Defender que la analice en modo «solo informar». El recorrido es lo que
//! habilita «Siguiente»; Defender sigue en segundo plano y su resultado se queda con la
//! carpeta compartida que se cree (panel y Tareas).

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use atmosphere_core::espacio::Lector;
use atmosphere_core::reglas::{self, Analisis, Analizador, Origen, Politica, Regla};
use atmosphere_platform::carpetas;
use atmosphere_platform::defender::{self, Modo};
use serde::Serialize;

use super::{espacios, Nucleo, Resultado};

/// Lotes del recorrido del análisis.
const POR_LOTE: usize = 2_000;

/// Cuántos elementos de cada lista se mandan a la ventana.
const MAX_LISTA: usize = 200;

/// El análisis del antivirus de una carpeta.
#[derive(Debug)]
pub struct Antivirus {
    /// `analizando`, `sin_detecciones`, `detecciones`, `no_analizado` o `no_aplica`.
    estado: &'static str,
    /// Lo que se muestra.
    texto: String,
    /// Amenazas y sus archivos.
    detecciones: Vec<DeteccionVista>,
    /// Cuánto tardó.
    segundos: Option<f64>,
    /// Para pararlo (al cancelar el asistente o al cerrar la app).
    cancelar: Arc<AtomicBool>,
}

impl Antivirus {
    /// Lo que se manda a la ventana.
    pub fn vista(&self) -> AntivirusVista {
        AntivirusVista {
            estado: self.estado,
            texto: self.texto.clone(),
            detecciones: self.detecciones.clone(),
            segundos: self.segundos,
        }
    }

    /// Pide que pare, si sigue.
    pub fn parar(&self) {
        self.cancelar.store(true, Ordering::SeqCst);
    }
}

/// V-06-E10.
#[derive(Debug, Clone, Serialize)]
pub struct AntivirusVista {
    /// `analizando`, `sin_detecciones`, `detecciones`, `no_analizado` o `no_aplica`.
    pub estado: &'static str,
    /// En palabras.
    pub texto: String,
    /// Lo encontrado.
    pub detecciones: Vec<DeteccionVista>,
    /// Cuánto tardó, en segundos.
    pub segundos: Option<f64>,
}

/// Una amenaza encontrada por Defender.
#[derive(Debug, Clone, Serialize)]
pub struct DeteccionVista {
    /// Nombre de la amenaza (`Virus:DOS/EICAR_Test_File`).
    pub amenaza: String,
    /// Archivos.
    pub archivos: Vec<String>,
}

/// Un archivo o carpeta sensible (V-06-E05).
#[derive(Debug, Clone, Serialize)]
pub struct SensibleVista {
    /// Ruta relativa, con `\` en Windows.
    pub ruta: String,
    /// «clave privada», «credenciales»…
    pub tipo: &'static str,
    /// La regla que lo ignoraría.
    pub patron: String,
}

/// Una regla de la plantilla de código que encuentra algo (V-06-E06).
#[derive(Debug, Clone, Serialize)]
pub struct PlantillaVista {
    /// Patrón.
    pub patron: String,
    /// `excluir` o `sin_historial`.
    pub politica: &'static str,
    /// Elementos que hay dentro (incluida la propia carpeta).
    pub elementos: u64,
}

/// Un enlace que no se seguirá (V-06-E07).
#[derive(Debug, Clone, Serialize)]
pub struct EnlaceVista {
    /// Ruta relativa.
    pub ruta: String,
    /// Adónde apunta, si se sabe.
    pub destino: Option<String>,
    /// Si apunta fuera de la carpeta.
    pub fuera: bool,
}

/// Un nombre que dará problemas (V-06-E08).
#[derive(Debug, Clone, Serialize)]
pub struct NombreVista {
    /// Ruta relativa.
    pub ruta: String,
    /// Por qué.
    pub motivo: String,
    /// Nombre propuesto.
    pub propuesta: String,
}

/// V-06.b entero.
#[derive(Debug, Clone, Serialize)]
pub struct AnalisisVista {
    /// Ruta, para mostrarla.
    pub ruta: String,
    /// Si el recorrido ha terminado (habilita «Siguiente»).
    pub terminado: bool,
    /// Elementos vistos hasta ahora.
    pub leidos: u64,
    /// Archivos.
    pub archivos: u64,
    /// Carpetas.
    pub carpetas: u64,
    /// Bytes.
    pub bytes: u64,
    /// Las tres extensiones más frecuentes.
    pub extensiones: Vec<(String, u64)>,
    /// Archivos de más de 50 MB.
    pub grandes: u64,
    /// Sensibles.
    pub sensibles: Vec<SensibleVista>,
    /// Lo que delata un proyecto de código (`package.json`, `.git`…); vacío si no lo parece.
    pub codigo: Vec<String>,
    /// Reglas de la plantilla que encuentran algo.
    pub plantilla: Vec<PlantillaVista>,
    /// Enlaces y accesos que no se seguirán.
    pub enlaces: Vec<EnlaceVista>,
    /// Total de enlaces (la lista puede venir recortada).
    pub total_enlaces: u64,
    /// Archivos que están solo en la nube (no descargados).
    pub solo_en_la_nube: u64,
    /// Temporales y del sistema (siempre ignorados).
    pub temporales: u64,
    /// Carpetas que no se pudieron leer, con el motivo.
    pub sin_leer: Vec<(String, String)>,
    /// Nombres con problemas.
    pub nombres: Vec<NombreVista>,
    /// Total de nombres con problemas.
    pub total_nombres: u64,
    /// Servicio de la nube que también sincroniza la carpeta (V-06-E09), si lo hay.
    pub nube: Option<&'static str>,
    /// Antivirus.
    pub antivirus: AntivirusVista,
    /// La plantilla de código entera (`[patrón, política]`), para crear sus reglas.
    pub reglas_plantilla: Vec<(String, &'static str)>,
    /// Error del recorrido, si lo hubo.
    pub error: Option<String>,
}

/// Un análisis en marcha o terminado.
#[derive(Debug)]
pub struct EnCurso {
    ruta: PathBuf,
    leidos: AtomicU64,
    resultado: Mutex<Option<Result<(Analisis, carpetas::Recorrido), String>>>,
    cancelar: AtomicBool,
    antivirus: Arc<Mutex<Antivirus>>,
}

impl EnCurso {
    /// Para el recorrido y el antivirus.
    pub(super) fn parar(&self) {
        self.cancelar.store(true, Ordering::SeqCst);
        if let Ok(a) = self.antivirus.lock() {
            a.parar();
        }
    }
}

/// Si la ruta está dentro de una carpeta que sincroniza OneDrive, Dropbox o iCloud (por el
/// nombre de alguna carpeta de la ruta, que es como las crean esos programas).
pub fn nube_de(ruta: &Path) -> Option<&'static str> {
    for c in ruta.components() {
        let n = c.as_os_str().to_string_lossy().to_lowercase();
        if n == "onedrive" || n.starts_with("onedrive - ") {
            return Some("OneDrive");
        }
        if n == "dropbox" || n.starts_with("dropbox (") {
            return Some("Dropbox");
        }
        if n == "icloud drive" || n == "iclouddrive" || n == "mobile documents" {
            return Some("iCloud");
        }
    }
    None
}

/// Las reglas que llegan de la ventana (patrón y política) ya validadas, con su origen.
pub fn reglas_de_vista(aceptadas: &[(String, String)]) -> Resultado<Vec<Regla>> {
    let con: Vec<ReglaEntrada> = aceptadas
        .iter()
        .map(|(p, q)| (p.clone(), q.clone(), None))
        .collect();
    reglas_con_rafagas(&con)
}

/// Una regla como la manda la ventana: patrón, política y ráfagas (`D-80`: `None`, lo de la
/// carpeta; `Some(0)`, nunca agrupar; `Some(n)`, más de `n` guardados por minuto).
pub type ReglaEntrada = (String, String, Option<u32>);

/// Como [`reglas_de_vista`], con el umbral de ráfagas de cada regla (set G).
///
/// # Errors
///
/// Un patrón que no vale, una política desconocida, una regla repetida o un umbral de más
/// de 1.000.
pub fn reglas_con_rafagas(aceptadas: &[ReglaEntrada]) -> Resultado<Vec<Regla>> {
    let mut v: Vec<Regla> = Vec::new();
    for (patron, politica, rafaga) in aceptadas {
        if rafaga.is_some_and(|n| n > 1_000) {
            return Err(
                "Las ráfagas van de 0 (nunca agrupar) a 1.000 guardados por minuto.".into(),
            );
        }
        let patron = reglas::validar_patron(patron)?;
        let politica = Politica::de_columna(politica)
            .ok_or_else(|| format!("No se sabe qué hacer con «{politica}»."))?;
        if v.iter().any(|r| r.patron.eq_ignore_ascii_case(&patron)) {
            return Err(format!("La regla «{patron}» está repetida."));
        }
        let origen = if reglas::PLANTILLA_CODIGO
            .iter()
            .any(|(p, pol)| *p == patron && *pol == politica)
        {
            Origen::Plantilla
        } else {
            Origen::Usuario
        };
        let mut r = Regla::nueva(&patron, politica, origen);
        r.rafaga = *rafaga;
        v.push(r);
    }
    Ok(v)
}

fn plantilla_vista() -> Vec<(String, &'static str)> {
    reglas::plantilla()
        .into_iter()
        .map(|r| (r.patron, r.politica.columna()))
        .collect()
}

fn barra(ruta: &str) -> String {
    if cfg!(windows) {
        ruta.replace('/', "\\")
    } else {
        ruta.to_string()
    }
}

fn analizar_con_defender(ruta: PathBuf, av: Arc<Mutex<Antivirus>>) {
    let cancelar = match av.lock() {
        Ok(a) => a.cancelar.clone(),
        Err(_) => return,
    };
    let inf = defender::analizar_carpeta_cancelable(&ruta, Modo::SoloInformar, &cancelar);
    let Ok(mut a) = av.lock() else {
        return;
    };
    a.segundos = Some(inf.duracion.as_secs_f64());
    match inf.resultado {
        defender::Resultado::SinDetecciones => {
            a.estado = "sin_detecciones";
            a.texto = "Sin amenazas.".into();
        }
        defender::Resultado::Detecciones(d) => {
            let n = d.len().max(1);
            a.estado = "detecciones";
            a.texto = format!(
                "Defender ha encontrado {n} amenaza{}: revísala{} en Seguridad de Windows.",
                if n == 1 { "" } else { "s" },
                if n == 1 { "" } else { "s" }
            );
            a.detecciones = d
                .into_iter()
                .map(|x| DeteccionVista {
                    amenaza: x.amenaza,
                    archivos: x.archivos,
                })
                .collect();
        }
        defender::Resultado::NoAnalizado { motivo } => {
            a.estado = "no_analizado";
            a.texto = if defender::localizar_mpcmdrun().is_none() {
                "No se ha podido usar el antivirus de Windows (está desactivado o lo gestiona \
                 otro programa)."
                    .into()
            } else {
                format!("No se ha podido analizar: {motivo}.")
            };
        }
    }
}

impl Nucleo {
    /// Empieza (o sigue) el análisis de la carpeta elegida en V-06.a.
    ///
    /// # Errors
    ///
    /// Si no hay carpeta elegida.
    pub fn analizar_carpeta(&self) -> Resultado<()> {
        let ruta = self
            .espacios
            .candidata
            .lock()
            .map_err(super::texto)?
            .as_ref()
            .map(|(r, _)| r.clone())
            .ok_or_else(|| "Elige primero una carpeta.".to_string())?;
        let mut slot = self.espacios.analisis.lock().map_err(super::texto)?;
        if let Some(a) = slot.as_ref() {
            if a.ruta == ruta && !a.cancelar.load(Ordering::SeqCst) {
                return Ok(());
            }
            a.parar();
        }
        let windows = cfg!(windows);
        let antivirus = Arc::new(Mutex::new(Antivirus {
            estado: if windows { "analizando" } else { "no_aplica" },
            texto: if windows {
                "Analizando…".into()
            } else {
                String::new()
            },
            detecciones: Vec::new(),
            segundos: None,
            cancelar: Arc::new(AtomicBool::new(false)),
        }));
        let en_curso = Arc::new(EnCurso {
            ruta: ruta.clone(),
            leidos: AtomicU64::new(0),
            resultado: Mutex::new(None),
            cancelar: AtomicBool::new(false),
            antivirus: antivirus.clone(),
        });
        *slot = Some(en_curso.clone());
        drop(slot);
        let cerrando = self.espacios.cerrando.clone();
        let h = std::thread::Builder::new()
            .name("atm-analisis".into())
            .spawn(move || {
                let mut an = Analizador::nuevo();
                let r = carpetas::recorrer_con(
                    &en_curso.ruta,
                    "",
                    POR_LOTE,
                    &|_, _| false,
                    &mut |lote| {
                        en_curso
                            .leidos
                            .fetch_add(lote.len() as u64, Ordering::SeqCst);
                        an.anadir(&lote);
                        !en_curso.cancelar.load(Ordering::SeqCst)
                            && !cerrando.load(Ordering::SeqCst)
                    },
                );
                let r = r
                    .map(|rec| (an.terminar(), rec))
                    .map_err(|e| format!("No se ha podido leer la carpeta: {e}"));
                if let Ok(mut x) = en_curso.resultado.lock() {
                    *x = Some(r);
                }
            })
            .map_err(super::texto)?;
        self.espacios.apuntar_hilo(h);
        if windows {
            let h = std::thread::Builder::new()
                .name("atm-defender".into())
                .spawn(move || analizar_con_defender(ruta, antivirus))
                .map_err(super::texto)?;
            self.espacios.apuntar_hilo(h);
        }
        Ok(())
    }

    /// Cómo va el análisis (V-06.b). `None` si no hay ninguno.
    pub fn analisis(&self) -> Resultado<Option<AnalisisVista>> {
        let Some(a) = self.espacios.analisis.lock().map_err(super::texto)?.clone() else {
            return Ok(None);
        };
        let antivirus = a.antivirus.lock().map_err(super::texto)?.vista();
        let res = a.resultado.lock().map_err(super::texto)?.clone();
        let mut v = AnalisisVista {
            ruta: a.ruta.display().to_string(),
            terminado: res.is_some(),
            leidos: a.leidos.load(Ordering::SeqCst),
            archivos: 0,
            carpetas: 0,
            bytes: 0,
            extensiones: Vec::new(),
            grandes: 0,
            sensibles: Vec::new(),
            codigo: Vec::new(),
            plantilla: Vec::new(),
            enlaces: Vec::new(),
            total_enlaces: 0,
            solo_en_la_nube: 0,
            temporales: 0,
            sin_leer: Vec::new(),
            nombres: Vec::new(),
            total_nombres: 0,
            nube: nube_de(&a.ruta),
            antivirus,
            error: None,
            reglas_plantilla: plantilla_vista(),
        };
        match res {
            None => {}
            Some(Err(e)) => v.error = Some(e),
            Some(Ok((an, rec))) => {
                v.archivos = an.archivos;
                v.carpetas = an.carpetas;
                v.bytes = an.bytes;
                v.extensiones = an.extensiones;
                v.grandes = an.grandes;
                v.sensibles = an
                    .sensibles
                    .into_iter()
                    .take(MAX_LISTA)
                    .map(|(r, tipo, patron)| SensibleVista {
                        ruta: barra(&r),
                        tipo,
                        patron,
                    })
                    .collect();
                v.codigo = an.codigo;
                v.plantilla = an
                    .plantilla
                    .into_iter()
                    .map(|(patron, p, n)| PlantillaVista {
                        patron,
                        politica: p.columna(),
                        elementos: n,
                    })
                    .collect();
                v.total_enlaces = rec.enlaces;
                v.enlaces = rec
                    .lista_enlaces
                    .iter()
                    .map(|r| {
                        let d = carpetas::destino_de_enlace(&a.ruta, r);
                        EnlaceVista {
                            ruta: barra(r),
                            destino: d.as_ref().map(|(x, _)| x.display().to_string()),
                            fuera: d.is_none_or(|(_, f)| f),
                        }
                    })
                    .collect();
                v.solo_en_la_nube = rec.solo_en_la_nube;
                v.temporales = rec.excluidos;
                v.sin_leer = rec
                    .sin_leer
                    .into_iter()
                    .take(MAX_LISTA)
                    .map(|(r, e)| (barra(&r), e))
                    .collect();
                v.total_nombres = an.nombres.len() as u64;
                v.nombres = an
                    .nombres
                    .into_iter()
                    .take(MAX_LISTA)
                    .map(|(ruta, motivo, propuesta)| NombreVista {
                        ruta: barra(&ruta),
                        motivo,
                        propuesta,
                    })
                    .collect();
            }
        }
        Ok(Some(v))
    }

    /// Cancelar en V-06: para el recorrido y el antivirus.
    pub(super) fn parar_analisis(&self) {
        if let Ok(mut a) = self.espacios.analisis.lock() {
            if let Some(x) = a.take() {
                x.parar();
            }
        }
    }

    /// Al crear: el antivirus de esa carpeta sigue y su resultado pasa a la carpeta
    /// compartida; el recorrido del análisis ya no hace falta.
    pub(super) fn terminar_analisis(&self, ruta: &Path) -> Option<Arc<Mutex<Antivirus>>> {
        let a = self.espacios.analisis.lock().ok()?.take()?;
        a.cancelar.store(true, Ordering::SeqCst);
        if a.ruta == ruta {
            Some(a.antivirus.clone())
        } else {
            a.parar();
            None
        }
    }

    /// El antivirus de una carpeta compartida (panel y Tareas), si se analizó al crearla en
    /// esta sesión.
    pub fn antivirus(&self, espacio_id: &str) -> Resultado<Option<AntivirusVista>> {
        let a = self.abierto(espacio_id)?;
        Ok(match &a.antivirus {
            Some(x) => Some(x.lock().map_err(super::texto)?.vista()),
            None => None,
        })
    }
}

// ── Reglas (V-07.b, HU-1.09) ───────────────────────────────────────────────────────────

/// Una regla en la tabla de V-07.b.
#[derive(Debug, Clone, Serialize)]
pub struct ReglaVista {
    /// Patrón.
    pub patron: String,
    /// `versionar`, `sin_historial` o `excluir`.
    pub politica: &'static str,
    /// En palabras.
    pub texto: &'static str,
    /// Ráfagas (`D-80`): `None`, lo de la carpeta; 0, nunca agrupar; `n`, más de `n` por
    /// minuto.
    pub rafaga: Option<u32>,
    /// `plantilla` o `usuario`.
    pub origen: &'static str,
    /// Elementos del catálogo que decide esta regla (V-07-E07).
    pub afecta: u64,
}

/// Las reglas de una carpeta y lo que no se puede tocar.
#[derive(Debug, Clone, Serialize)]
pub struct ReglasVista {
    /// En orden: manda la primera que encaja.
    pub reglas: Vec<ReglaVista>,
    /// Siempre ignorados (V-07-E09).
    pub siempre: Vec<&'static str>,
    /// Si ahora no se pueden cambiar, por qué (se está leyendo la carpeta).
    pub bloqueadas: Option<String>,
    /// La plantilla de código (`[patrón, política]`), para «Aplicar plantilla de código».
    pub plantilla: Vec<(String, &'static str)>,
}

/// Lo que haría un cambio de reglas (V-07-E08).
#[derive(Debug, Clone, Serialize)]
pub struct PreviaVista {
    /// Elementos que dejarían de compartirse.
    pub salen: u64,
    /// Elementos que volverían.
    pub vuelven: u64,
    /// Archivos que pasarían a no guardar historial (o al revés).
    pub cambian_historial: u64,
    /// Los cinco primeros afectados.
    pub ejemplos: Vec<String>,
}

/// Lo que hizo un cambio de reglas.
#[derive(Debug, Clone, Serialize)]
pub struct CambioVista {
    /// Elementos que salieron de la lista (los de más arriba: lo de dentro va con ellos).
    pub salen: u64,
    /// Elementos que volvieron (los de más arriba).
    pub vuelven: u64,
    /// Elementos afectados en total, con lo que tienen dentro.
    pub afectados: u64,
    /// Carpetas que se van a leer (lo que se ignoró al crear y ahora vuelve).
    pub por_leer: u64,
}

/// Para cada entrada del catálogo, qué regla la decide (índice) y su política.
fn decidir(reglas: &[Regla], ruta: &str, carpeta: bool) -> (Politica, Option<usize>) {
    let (p, r) = reglas::politica(reglas, ruta, carpeta);
    (
        p,
        r.and_then(|r| reglas.iter().position(|x| std::ptr::eq(x, r))),
    )
}

impl Nucleo {
    /// V-07.b: las reglas de una carpeta compartida.
    pub fn reglas(&self, espacio_id: &str) -> Resultado<ReglasVista> {
        let a = self.abierto(espacio_id)?;
        let l = self.lector_de(&a)?;
        let reglas = l.reglas().map_err(super::texto)?;
        let rutas = l.rutas().map_err(super::texto)?;
        let mut afecta = vec![0u64; reglas.len()];
        for (ruta, carpeta, _) in &rutas {
            if let (_, Some(i)) = decidir(&reglas, ruta, *carpeta) {
                afecta[i] += 1;
            }
        }
        Ok(ReglasVista {
            reglas: reglas
                .iter()
                .zip(afecta)
                .map(|(r, n)| ReglaVista {
                    patron: r.patron.clone(),
                    politica: r.politica.columna(),
                    texto: r.politica.texto(),
                    rafaga: r.rafaga,
                    origen: r.origen.columna(),
                    afecta: n,
                })
                .collect(),
            siempre: atmosphere_core::nombres::EXCLUIDOS_FIJOS.to_vec(),
            plantilla: plantilla_vista(),
            bloqueadas: a.leyendo().then(|| {
                "Espera a que termine de leer la carpeta para cambiar las reglas.".to_string()
            }),
        })
    }

    /// V-07-E08: qué pasaría con estas reglas, sin cambiar nada.
    pub fn vista_previa_reglas(
        &self,
        espacio_id: &str,
        nuevas: &[(String, String)],
    ) -> Resultado<PreviaVista> {
        self.vista_previa_de(espacio_id, reglas_de_vista(nuevas)?)
    }

    /// Como [`Nucleo::vista_previa_reglas`], con las ráfagas de cada regla (set G).
    pub fn vista_previa_reglas_con_rafagas(
        &self,
        espacio_id: &str,
        nuevas: &[ReglaEntrada],
    ) -> Resultado<PreviaVista> {
        self.vista_previa_de(espacio_id, reglas_con_rafagas(nuevas)?)
    }

    fn vista_previa_de(&self, espacio_id: &str, nuevas: Vec<Regla>) -> Resultado<PreviaVista> {
        let a = self.abierto(espacio_id)?;
        let l = self.lector_de(&a)?;
        let actuales = l.reglas().map_err(super::texto)?;
        let rutas = l.rutas().map_err(super::texto)?;
        let mut v = PreviaVista {
            salen: 0,
            vuelven: 0,
            cambian_historial: 0,
            ejemplos: Vec::new(),
        };
        let mut rutas = rutas;
        rutas.sort();
        for (ruta, carpeta, excluida) in &rutas {
            let antes = reglas::politica(&actuales, ruta, *carpeta).0;
            let despues = reglas::politica(&nuevas, ruta, *carpeta).0;
            let afectado = if !excluida && despues == Politica::Excluir {
                v.salen += 1;
                true
            } else if *excluida && despues != Politica::Excluir {
                v.vuelven += 1;
                true
            } else if !carpeta
                && !excluida
                && (antes == Politica::SinHistorial) != (despues == Politica::SinHistorial)
            {
                v.cambian_historial += 1;
                true
            } else {
                false
            };
            if afectado && v.ejemplos.len() < 5 {
                v.ejemplos.push(barra(ruta));
            }
        }
        Ok(v)
    }

    /// Guarda las reglas nuevas (`D-54`): lo que pasa a ignorarse sale de la lista con su
    /// historial, sin papelera; lo que deja de ignorarse vuelve, y lo que se ignoró al crear
    /// se lee ahora y se prepara su historial.
    pub fn cambiar_reglas(
        &self,
        espacio_id: &str,
        nuevas: &[(String, String)],
    ) -> Resultado<CambioVista> {
        self.cambiar_reglas_de(espacio_id, reglas_de_vista(nuevas)?)
    }

    /// Como [`Nucleo::cambiar_reglas`], con las ráfagas de cada regla (set G).
    pub fn cambiar_reglas_con_rafagas(
        &self,
        espacio_id: &str,
        nuevas: &[ReglaEntrada],
    ) -> Resultado<CambioVista> {
        self.cambiar_reglas_de(espacio_id, reglas_con_rafagas(nuevas)?)
    }

    fn cambiar_reglas_de(&self, espacio_id: &str, nuevas: Vec<Regla>) -> Resultado<CambioVista> {
        let a = self.abierto(espacio_id)?;
        if a.leyendo() {
            return Err(
                "Espera a que termine de leer la carpeta para cambiar las reglas.".to_string(),
            );
        }
        let equipo = self.id_del_equipo()?;
        let cola = a.cola(equipo)?;
        let c = cola.cambiar_reglas(nuevas.clone())?;
        let por_leer = c.por_leer.len() as u64;
        if !c.por_leer.is_empty() {
            self.incorporar(&a, cola, c.por_leer, nuevas, equipo)?;
        }
        Ok(CambioVista {
            salen: c.retirados,
            vuelven: c.devueltos,
            afectados: c.afectados,
            por_leer,
        })
    }

    fn lector_de(&self, a: &espacios::Abierto) -> Resultado<Lector> {
        let interna = a
            .interna()
            .ok_or_else(|| "La carpeta compartida no está disponible.".to_string())?;
        Lector::abrir(interna).map_err(super::texto)
    }
}
