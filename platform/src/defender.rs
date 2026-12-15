//! Análisis de una carpeta con Microsoft Defender (prueba de concepto TT-0.09, ARQ 6.11).
//!
//! Se usa la herramienta de línea de órdenes de Defender, `MpCmdRun.exe`, que viene con
//! Windows. Es la vía documentada para pedir un análisis desde otro programa; no hace falta
//! ningún permiso especial ni ninguna librería.
//!
//! Orden que se lanza:
//!
//! ```text
//! MpCmdRun.exe -Scan -ScanType 3 -File <carpeta> [-DisableRemediation]
//! ```
//!
//! - `-ScanType 3` es un análisis personalizado de la ruta indicada.
//! - `-DisableRemediation` hace que Defender **solo informe**: no mueve a cuarentena ni
//!   borra nada, lista las detecciones en su salida, analiza también dentro de los
//!   comprimidos e ignora las exclusiones configuradas. Encaja con D-26 ("nada se
//!   bloquea: se informa y el usuario decide"), y es el modo por defecto aquí.
//!
//! Códigos de salida: 0 = sin amenazas; 2 = amenazas encontradas; cualquier otro = el
//! análisis no se completó. Un resultado "no se pudo analizar" **nunca** se presenta como
//! "sin detecciones".
//!
//! Todo lo que no lanza procesos (interpretar la salida, el estado, el archivo EICAR) se
//! compila y se prueba en cualquier sistema. Fuera de Windows, [`localizar_mpcmdrun`]
//! devuelve `None` y el análisis informa de que Defender no está disponible.

use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Cómo debe actuar Defender ante una detección.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modo {
    /// Solo informar (`-DisableRemediation`). Es lo que haría la app al compartir.
    SoloInformar,
    /// Lo que Defender haga normalmente: poner en cuarentena o eliminar.
    Remediar,
}

/// Una amenaza encontrada y los archivos donde está.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deteccion {
    /// Nombre que le da Defender, por ejemplo `Virus:DOS/EICAR_Test_File`.
    pub amenaza: String,
    /// Rutas afectadas, tal como las escribe Defender.
    pub archivos: Vec<String>,
}

/// Qué se puede decir de la carpeta tras pedir el análisis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resultado {
    /// Defender analizó la carpeta y no encontró nada.
    SinDetecciones,
    /// Defender encontró algo. La lista puede venir vacía si no se pudo leer el detalle.
    Detecciones(Vec<Deteccion>),
    /// El análisis no se hizo o no terminó. Nunca equivale a "sin detecciones".
    NoAnalizado {
        /// Explicación para mostrar.
        motivo: String,
    },
}

/// Todo lo que devolvió un análisis, para mostrarlo y anotarlo.
#[derive(Debug, Clone)]
pub struct Informe {
    /// Conclusión.
    pub resultado: Resultado,
    /// Programa que se lanzó, si se encontró.
    pub programa: Option<PathBuf>,
    /// Código de salida del proceso, si terminó.
    pub codigo_salida: Option<i32>,
    /// Tiempo que tardó el análisis.
    pub duracion: Duration,
    /// Salida completa de `MpCmdRun.exe` (estándar y de error).
    pub salida: String,
}

/// Busca `MpCmdRun.exe`.
///
/// Primero la versión más reciente de la plataforma de Defender, que se actualiza sola
/// (`ProgramData\Microsoft\Windows Defender\Platform\<versión>\`); después la que viene
/// con Windows (`Program Files\Windows Defender\`). Las dos carpetas se piden a Windows, no
/// a las variables `%ProgramData%` y `%ProgramFiles%`, que hereda el proceso y se pueden
/// cambiar (HU-1.54). Fuera de Windows devuelve `None`.
pub fn localizar_mpcmdrun() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    if let Some(datos) = crate::sistema::carpeta_de_datos_de_programas() {
        let plataforma = datos.join(r"Microsoft\Windows Defender\Platform");
        if let Ok(entradas) = std::fs::read_dir(&plataforma) {
            let mut versiones: Vec<(Vec<u64>, PathBuf)> = entradas
                .filter_map(Result::ok)
                .filter_map(|e| {
                    let nombre = e.file_name().to_string_lossy().into_owned();
                    let exe = e.path().join("MpCmdRun.exe");
                    exe.is_file().then(|| (clave_de_version(&nombre), exe))
                })
                .collect();
            versiones.sort();
            if let Some((_, exe)) = versiones.pop() {
                return Some(exe);
            }
        }
    }
    crate::sistema::programa_instalado(crate::sistema::MPCMDRUN)
}

/// `4.18.24090.11-0` → `[4, 18, 24090, 11, 0]`, para ordenar carpetas de versión.
fn clave_de_version(nombre: &str) -> Vec<u64> {
    nombre
        .split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty())
        .map(|p| p.parse().unwrap_or(0))
        .collect()
}

/// Pide a Defender que analice `carpeta` y espera a que termine.
pub fn analizar_carpeta(carpeta: &Path, modo: Modo) -> Informe {
    analizar_con(localizar_mpcmdrun(), carpeta, modo, &AtomicBool::new(false))
}

/// Como [`analizar_carpeta`], pero se puede parar: al poner `cancelar` a `true` se cierra
/// `MpCmdRun.exe` y el resultado es «no analizado (cancelado)». Para el análisis al
/// compartir, que va en segundo plano (HU-1.08).
pub fn analizar_carpeta_cancelable(carpeta: &Path, modo: Modo, cancelar: &AtomicBool) -> Informe {
    analizar_con(localizar_mpcmdrun(), carpeta, modo, cancelar)
}

/// Como [`analizar_carpeta`], pero con el programa ya localizado (o `None` si no lo hay).
/// Separado para poder probar qué pasa cuando Defender no está disponible.
fn analizar_con(
    programa: Option<PathBuf>,
    carpeta: &Path,
    modo: Modo,
    cancelar: &AtomicBool,
) -> Informe {
    let inicio = Instant::now();
    let no_analizado = |motivo: String, programa: Option<PathBuf>| Informe {
        resultado: Resultado::NoAnalizado { motivo },
        programa,
        codigo_salida: None,
        duracion: inicio.elapsed(),
        salida: String::new(),
    };

    let Some(programa) = programa else {
        return no_analizado(
            "no se encontró MpCmdRun.exe: Microsoft Defender no está instalado o este sistema no es Windows"
                .into(),
            None,
        );
    };
    // MpCmdRun quiere una ruta absoluta y no acepta el prefijo \\?\ que pone canonicalize.
    let ruta = match std::path::absolute(carpeta) {
        Ok(r) if r.exists() => r,
        Ok(r) => {
            return no_analizado(
                format!("la carpeta no existe: {}", r.display()),
                Some(programa),
            )
        }
        Err(e) => return no_analizado(format!("ruta no válida: {e}"), Some(programa)),
    };

    let mut orden = Command::new(&programa);
    orden.args(["-Scan", "-ScanType", "3", "-File"]).arg(&ruta);
    if modo == Modo::SoloInformar {
        orden.arg("-DisableRemediation");
    }
    orden
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Sin ventana de consola: la app es de ventana y no debe parpadear nada.
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        orden.creation_flags(CREATE_NO_WINDOW);
    }
    let mut hijo = match orden.spawn() {
        Ok(h) => h,
        Err(e) => {
            return no_analizado(
                format!("no se pudo lanzar MpCmdRun.exe: {e}"),
                Some(programa),
            )
        }
    };
    // La salida se lee en otros hilos para que el programa no se quede esperando.
    let leer = |r: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut v = Vec::new();
            if let Some(mut r) = r {
                let _ = r.read_to_end(&mut v);
            }
            v
        })
    };
    let h_out = leer(
        hijo.stdout
            .take()
            .map(|x| Box::new(x) as Box<dyn Read + Send>),
    );
    let h_err = leer(
        hijo.stderr
            .take()
            .map(|x| Box::new(x) as Box<dyn Read + Send>),
    );
    let estado = loop {
        match hijo.try_wait() {
            Ok(Some(e)) => break Ok(e),
            Ok(None) if cancelar.load(Ordering::SeqCst) => {
                let _ = hijo.kill();
                let _ = hijo.wait();
                break Err("cancelado".to_string());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => break Err(format!("no se pudo esperar a MpCmdRun.exe: {e}")),
        }
    };
    if let Err(motivo) = estado {
        // Sin esperar a la salida: un proceso hijo del programa podría tenerla abierta.
        return Informe {
            resultado: Resultado::NoAnalizado { motivo },
            programa: Some(programa),
            codigo_salida: None,
            duracion: inicio.elapsed(),
            salida: String::new(),
        };
    }
    let out = h_out.join().unwrap_or_default();
    let err = h_err.join().unwrap_or_default();
    let mut salida = decodificar_salida(&out);
    let err = decodificar_salida(&err);
    if !err.trim().is_empty() {
        salida.push_str("\n[stderr]\n");
        salida.push_str(&err);
    }
    match estado {
        Ok(st) => {
            let codigo = st.code();
            Informe {
                resultado: interpretar(codigo, &salida),
                programa: Some(programa),
                codigo_salida: codigo,
                duracion: inicio.elapsed(),
                salida,
            }
        }
        Err(motivo) => Informe {
            resultado: Resultado::NoAnalizado { motivo },
            programa: Some(programa),
            codigo_salida: None,
            duracion: inicio.elapsed(),
            salida,
        },
    }
}

/// Deduce el resultado del código de salida y del texto de `MpCmdRun.exe`.
pub fn interpretar(codigo: Option<i32>, salida: &str) -> Resultado {
    let detecciones = leer_detecciones(salida);
    match codigo {
        // Por prudencia: si la salida lista amenazas, se cree a la lista aunque el código sea 0.
        Some(0) if detecciones.is_empty() => Resultado::SinDetecciones,
        Some(0 | 2) => Resultado::Detecciones(detecciones),
        Some(c) => Resultado::NoAnalizado {
            motivo: format!(
                "MpCmdRun.exe terminó con el código {c} ({c:#010x}){}",
                linea_de_error(salida)
                    .map(|l| format!(": {l}"))
                    .unwrap_or_default()
            ),
        },
        None => Resultado::NoAnalizado {
            motivo: "MpCmdRun.exe terminó sin código de salida (interrumpido)".into(),
        },
    }
}

/// Primera línea que parece explicar un fallo.
fn linea_de_error(salida: &str) -> Option<&str> {
    salida.lines().map(str::trim).find(|l| {
        let l = l.to_ascii_lowercase();
        l.contains("fail") || l.contains("error") || l.contains("0x8")
    })
}

/// Lee la lista de amenazas que escribe `MpCmdRun.exe` con `-DisableRemediation`.
///
/// El bloque tiene esta forma (los espacios antes de `:` varían):
///
/// ```text
/// Threat                  : Virus:DOS/EICAR_Test_File
/// Resources               : 1 total
///     file                : C:\carpeta\eicar.com
/// ```
pub fn leer_detecciones(salida: &str) -> Vec<Deteccion> {
    let mut lista: Vec<Deteccion> = Vec::new();
    for linea in salida.lines() {
        let Some((clave, valor)) = linea.split_once(':') else {
            continue;
        };
        let clave = clave.trim().to_ascii_lowercase();
        let valor = valor.trim();
        if clave == "threat" && !valor.is_empty() {
            lista.push(Deteccion {
                amenaza: valor.to_string(),
                archivos: Vec::new(),
            });
        } else if matches!(clave.as_str(), "file" | "containerfile" | "archive") {
            if let Some(ultima) = lista.last_mut() {
                ultima.archivos.push(valor.to_string());
            }
        }
    }
    lista
}

/// Pasa a texto la salida de un programa de Windows, que puede venir en UTF-16 o en
/// la página de códigos de la consola.
pub fn decodificar_salida(bytes: &[u8]) -> String {
    let parece_utf16 = bytes.len() >= 4
        && (bytes.starts_with(&[0xFF, 0xFE])
            || bytes
                .iter()
                .skip(1)
                .step_by(2)
                .take(64)
                .filter(|b| **b == 0)
                .count()
                * 2
                >= bytes.len().min(128) / 2);
    if parece_utf16 {
        let unidades: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&unidades)
            .trim_start_matches('\u{feff}')
            .to_string()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

/// Estado de Defender en el equipo, según `Get-MpComputerStatus` y el Centro de seguridad.
#[derive(Debug, Clone, Default)]
pub struct EstadoDefender {
    /// `Normal`, `Passive Mode`, `EDR Block Mode`, `SxS Passive Mode`, `Not running`…
    pub modo: Option<String>,
    /// El motor antivirus de Defender está activo.
    pub antivirus_activo: Option<bool>,
    /// La protección en tiempo real está activa.
    pub tiempo_real: Option<bool>,
    /// Versión del producto.
    pub version: Option<String>,
    /// Antivirus registrados en el Centro de seguridad de Windows (Defender incluido).
    pub antivirus_registrados: Vec<String>,
    /// Todas las claves leídas, por si hace falta otra.
    pub crudo: BTreeMap<String, String>,
}

/// Script de PowerShell que escribe el estado como líneas `clave : valor`.
const SCRIPT_ESTADO: &str = "\
$ErrorActionPreference = 'SilentlyContinue'
$s = Get-MpComputerStatus
if ($s) { $s | Format-List AMRunningMode,AMServiceEnabled,AntivirusEnabled,RealTimeProtectionEnabled,AMProductVersion,AntivirusSignatureVersion,AntivirusSignatureLastUpdated }
else { 'AMRunningMode : (Get-MpComputerStatus no respondió)' }
Get-CimInstance -Namespace root/SecurityCenter2 -ClassName AntiVirusProduct | ForEach-Object { 'AntivirusProduct : ' + $_.displayName }
";

/// Pregunta a Windows por el estado de Defender. Fuera de Windows devuelve un error.
pub fn estado() -> Result<EstadoDefender, String> {
    if !cfg!(windows) {
        return Err("solo disponible en Windows".into());
    }
    // Con su ruta completa, nunca por el PATH (HU-1.54).
    let powershell = crate::sistema::programa_de_windows(crate::sistema::POWERSHELL)
        .ok_or_else(|| "no se encuentra Windows PowerShell en la carpeta de Windows".to_string())?;
    let out = Command::new(&powershell)
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            SCRIPT_ESTADO,
        ])
        .output()
        .map_err(|e| format!("no se pudo lanzar PowerShell: {e}"))?;
    Ok(leer_estado(&decodificar_salida(&out.stdout)))
}

/// Interpreta las líneas `clave : valor` de [`SCRIPT_ESTADO`].
pub fn leer_estado(texto: &str) -> EstadoDefender {
    let mut e = EstadoDefender::default();
    for linea in texto.lines() {
        let Some((clave, valor)) = linea.split_once(':') else {
            continue;
        };
        let (clave, valor) = (clave.trim(), valor.trim());
        if clave.is_empty() {
            continue;
        }
        if clave == "AntivirusProduct" {
            if !valor.is_empty() {
                e.antivirus_registrados.push(valor.to_string());
            }
            continue;
        }
        e.crudo.insert(clave.to_string(), valor.to_string());
    }
    let booleano = |v: Option<&String>| match v.map(|s| s.to_ascii_lowercase()) {
        Some(s) if s == "true" => Some(true),
        Some(s) if s == "false" => Some(false),
        _ => None,
    };
    e.modo = e.crudo.get("AMRunningMode").cloned();
    e.antivirus_activo = booleano(e.crudo.get("AntivirusEnabled"));
    e.tiempo_real = booleano(e.crudo.get("RealTimeProtectionEnabled"));
    e.version = e.crudo.get("AMProductVersion").cloned();
    e
}

/// Contenido del archivo de prueba EICAR: 68 bytes inofensivos que todos los antivirus
/// detectan a propósito para comprobar que funcionan (<https://www.eicar.org>).
///
/// Se guarda cifrado con XOR para que el código fuente y el ejecutable no contengan la
/// cadena: si la contuvieran, Defender los pondría en cuarentena a ellos.
pub fn contenido_eicar() -> Vec<u8> {
    const CIFRADO: [u8; 68] = [
        0x02, 0x6f, 0x15, 0x7b, 0x0a, 0x7f, 0x1a, 0x1b, 0x0a, 0x01, 0x6e, 0x06, 0x0a, 0x00, 0x02,
        0x6f, 0x6e, 0x72, 0x0a, 0x04, 0x73, 0x6d, 0x19, 0x19, 0x73, 0x6d, 0x27, 0x7e, 0x1f, 0x13,
        0x19, 0x1b, 0x08, 0x77, 0x09, 0x0e, 0x1b, 0x14, 0x1e, 0x1b, 0x08, 0x1e, 0x77, 0x1b, 0x14,
        0x0e, 0x13, 0x0c, 0x13, 0x08, 0x0f, 0x09, 0x77, 0x0e, 0x1f, 0x09, 0x0e, 0x77, 0x1c, 0x13,
        0x16, 0x1f, 0x7b, 0x7e, 0x12, 0x71, 0x12, 0x70,
    ];
    CIFRADO.iter().map(|b| b ^ 0x5A).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    // Salidas de ejemplo con el formato que documenta Microsoft para MpCmdRun.exe.
    // Al ejecutar el set B en Windows se comprueba que coinciden con las reales.
    const SALIDA_LIMPIA: &str =
        "Scan starting...\r\nScan finished.\r\nScanning C:\\limpia found no threats.\r\n";
    const SALIDA_EICAR: &str =
        "Scan starting...\r\nScan finished.\r\nScanning C:\\prueba found 1 threats.\r\n\r\n\
<===========================LIST OF DETECTED THREATS==========================>\r\n\
----------------------------- Threat information ------------------------------\r\n\
Threat                  : Virus:DOS/EICAR_Test_File\r\n\
Resources               : 1 total\r\n\
    file                : C:\\prueba\\eicar.com\r\n\
-------------------------------------------------------------------------------\r\n";

    #[test]
    fn codigo_0_sin_lista_es_sin_detecciones() {
        assert_eq!(
            interpretar(Some(0), SALIDA_LIMPIA),
            Resultado::SinDetecciones
        );
    }

    #[test]
    fn codigo_2_lee_la_amenaza_y_el_archivo() {
        let Resultado::Detecciones(lista) = interpretar(Some(2), SALIDA_EICAR) else {
            panic!("se esperaban detecciones");
        };
        assert_eq!(lista.len(), 1);
        assert_eq!(lista[0].amenaza, "Virus:DOS/EICAR_Test_File");
        assert_eq!(lista[0].archivos, [r"C:\prueba\eicar.com"]);
    }

    #[test]
    fn codigo_2_sin_detalle_sigue_siendo_deteccion() {
        assert_eq!(
            interpretar(Some(2), "algo inesperado"),
            Resultado::Detecciones(vec![])
        );
    }

    #[test]
    fn codigo_0_con_lista_se_trata_como_deteccion() {
        assert!(matches!(
            interpretar(Some(0), SALIDA_EICAR),
            Resultado::Detecciones(_)
        ));
    }

    #[test]
    fn cualquier_otro_codigo_es_no_analizado_nunca_limpio() {
        // 0x800106BA: el servicio de Defender no está en marcha (otro antivirus, o desactivado).
        let salida = "CmdTool: Failed with hr = 0x800106BA. Check C:\\...\\MpCmdRun.log for more information";
        for codigo in [
            Some(1),
            Some(-2147024891),
            Some(0x8001_06BA_u32 as i32),
            None,
        ] {
            let r = interpretar(codigo, salida);
            assert!(
                matches!(r, Resultado::NoAnalizado { .. }),
                "{codigo:?} → {r:?}"
            );
        }
        let Resultado::NoAnalizado { motivo } = interpretar(Some(5), salida) else {
            panic!("se esperaba NoAnalizado");
        };
        assert!(motivo.contains("0x800106BA"), "{motivo}");
    }

    #[test]
    fn sin_defender_es_no_analizado_nunca_limpio() {
        // Carpeta propia: antes se usaba la raíz de los temporales, que puede no existir
        // todavía si este test corre antes que los demás (set G, en el Mac con `cargo test`).
        let d = atmosphere_core::pruebas::CarpetaDePrueba::nueva("defender-sin").unwrap();
        let carpeta = d.ruta();
        // Defender no instalado o sin MpCmdRun.exe (otro antivirus lo ha retirado).
        let inf = analizar_con(None, carpeta, Modo::SoloInformar, &AtomicBool::new(false));
        assert!(
            matches!(inf.resultado, Resultado::NoAnalizado { .. }),
            "{:?}",
            inf.resultado
        );
        // MpCmdRun.exe localizado pero imposible de lanzar.
        let falso = carpeta.join("no-existe-atmosphere").join("MpCmdRun.exe");
        let inf = analizar_con(
            Some(falso),
            carpeta,
            Modo::SoloInformar,
            &AtomicBool::new(false),
        );
        let Resultado::NoAnalizado { motivo } = inf.resultado else {
            panic!("se esperaba NoAnalizado: {:?}", inf.resultado);
        };
        assert!(motivo.contains("no se pudo lanzar"), "{motivo}");
    }

    /// Cancelar cierra el programa y el resultado es «no analizado», nunca «limpio».
    #[cfg(unix)]
    #[test]
    fn cancelar_cierra_el_programa() {
        use std::os::unix::fs::PermissionsExt;
        let d = atmosphere_core::pruebas::CarpetaDePrueba::nueva("defender-cancelar").unwrap();
        let lento = d.ruta().join("lento.sh");
        std::fs::write(&lento, "#!/bin/sh\nsleep 30\n").unwrap();
        std::fs::set_permissions(&lento, std::fs::Permissions::from_mode(0o755)).unwrap();
        let cancelar = AtomicBool::new(false);
        let inicio = Instant::now();
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_millis(300));
                cancelar.store(true, Ordering::SeqCst);
            });
            let inf = analizar_con(Some(lento.clone()), d.ruta(), Modo::SoloInformar, &cancelar);
            let Resultado::NoAnalizado { motivo } = inf.resultado else {
                panic!("se esperaba NoAnalizado: {:?}", inf.resultado);
            };
            assert_eq!(motivo, "cancelado");
        });
        assert!(inicio.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn salida_en_utf16_se_decodifica() {
        let bytes: Vec<u8> = "\u{feff}Scan finished."
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(decodificar_salida(&bytes), "Scan finished.");
        assert_eq!(decodificar_salida(b"Scan finished."), "Scan finished.");
    }

    #[test]
    fn estado_se_lee_de_format_list() {
        let texto = "\r\nAMRunningMode             : Normal\r\nAMServiceEnabled          : True\r\n\
AntivirusEnabled          : True\r\nRealTimeProtectionEnabled : False\r\n\
AMProductVersion          : 4.18.25010.11\r\nAntivirusProduct : Windows Defender\r\nAntivirusProduct : Otro AV\r\n";
        let e = leer_estado(texto);
        assert_eq!(e.modo.as_deref(), Some("Normal"));
        assert_eq!(e.antivirus_activo, Some(true));
        assert_eq!(e.tiempo_real, Some(false));
        assert_eq!(e.version.as_deref(), Some("4.18.25010.11"));
        assert_eq!(e.antivirus_registrados, ["Windows Defender", "Otro AV"]);
    }

    #[test]
    fn version_mas_reciente_de_la_plataforma() {
        let mut v = [
            clave_de_version("4.18.2203.5-0"),
            clave_de_version("4.18.24090.11-0"),
        ];
        v.sort();
        assert_eq!(v.last().unwrap(), &clave_de_version("4.18.24090.11-0"));
    }

    #[test]
    fn eicar_tiene_la_forma_esperada() {
        let e = contenido_eicar();
        assert_eq!(e.len(), 68);
        assert!(e.starts_with(b"X5O!P%@AP"));
        assert!(e.ends_with(b"!$H+H*"));
    }
}
