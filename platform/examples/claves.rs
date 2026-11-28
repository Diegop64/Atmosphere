//! Programa de prueba de TT-0.06: claves en el TPM y Windows Hello (set E) y en el Secure
//! Enclave con Touch ID (set G).
//!
//! **Windows:**
//!
//! ```text
//! cargo run --release -p atmosphere-platform --example claves -- <orden> [opciones]
//!
//!   info                     ¿Hay TPM 2.0? ¿Está Windows Hello disponible?
//!   prueba [--almacen tpm|sistema] [--n 1000]
//!                            Crea la clave de identidad (no exportable), firma y verifica,
//!                            comprueba que una firma alterada no vale, intenta exportar la
//!                            clave privada (debe negarse) y mide n firmas en el chip, en el
//!                            almacén del sistema y en memoria. Deja la clave creada.
//!   usar [--almacen tpm|sistema]
//!                            Abre la clave creada antes (p. ej. tras reiniciar), firma y
//!                            verifica.
//!   borrar [--almacen tpm|sistema]
//!                            Borra la clave de identidad de prueba.
//!   hello-crear              Crea la clave de administración. Pide Windows Hello.
//!   hello-firmar             Firma con ella. Pide Windows Hello: probad a aceptar y a cancelar.
//!   hello-borrar             Borra la clave de administración de prueba.
//! ```
//!
//! **macOS:**
//!
//! ```text
//! cargo run --release -p atmosphere-platform --example claves -- <orden> [opciones]
//!
//!   info                     ¿Hay Secure Enclave? ¿Touch ID con huellas? No pide nada.
//!   prueba [--n 1000]        Crea la clave de identidad en el Secure Enclave, firma y
//!                            verifica fuera del chip, comprueba que una firma alterada no
//!                            vale, intenta exportar la clave privada (debe negarse) y mide n
//!                            firmas en el Secure Enclave y en memoria. Deja la clave creada.
//!   usar                     Abre la clave creada antes (p. ej. tras reiniciar), firma y
//!                            verifica.
//!   borrar                   Borra la clave de identidad de prueba.
//!   admin-crear              Crea la clave de administración (no pide nada al crearla).
//!   admin-firmar             Firma con ella: pide Touch ID o la contraseña. Probad a aceptar
//!                            y, en otra ejecución, a cancelar.
//!   admin-borrar             Borra la clave de administración de prueba.
//! ```
//!
//! En macOS las claves de prueba se guardan en `atm-pruebas/temporales/claves-macos/`.
//!
//! Sale con 0 si todo lo comprobado es correcto, 1 si algo falla y 2 si falta algo en el
//! equipo (sin TPM, sin Windows Hello configurado, sin Secure Enclave).

#![allow(clippy::unwrap_used)]

use std::process::ExitCode;

#[cfg(not(any(windows, target_os = "macos")))]
fn main() -> ExitCode {
    eprintln!("Este programa solo funciona en Windows y en macOS.");
    ExitCode::from(2)
}

#[cfg(target_os = "macos")]
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match en_macos::ejecutar(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("ERROR: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match en_windows::ejecutar(&args) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("ERROR: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
mod en_windows {
    use std::process::ExitCode;
    use std::time::Instant;

    use atmosphere_platform::claves::hello::{self, ClaveHello};
    use atmosphere_platform::claves::windows::{
        info_tpm, sha256, verificar_p256, verificar_rsa, ClaveGuardada, ClaveMemoria,
    };
    use atmosphere_platform::claves::{explicar, Almacen, ErrorClaves, Tiempos};

    const IDENTIDAD: &str = "Atmosphere-prueba-identidad";
    const ADMINISTRACION: &str = "Atmosphere-prueba-administracion";
    const TEXTO: &[u8] = b"Atmosphere TT-0.06: texto de prueba firmado por el equipo";

    type Res = Result<ExitCode, ErrorClaves>;

    fn opcion<'a>(args: &'a [String], nombre: &str) -> Option<&'a str> {
        args.iter()
            .position(|a| a == nombre)
            .and_then(|i| args.get(i + 1))
            .map(String::as_str)
    }

    fn almacen(args: &[String]) -> Almacen {
        match opcion(args, "--almacen") {
            Some("sistema") => Almacen::Sistema,
            _ => Almacen::Tpm,
        }
    }

    fn bien(ok: bool) -> &'static str {
        if ok {
            "BIEN"
        } else {
            "MAL"
        }
    }

    pub fn ejecutar(args: &[String]) -> Res {
        match args.first().map(String::as_str) {
            Some("info") => info(),
            Some("prueba") => prueba(
                almacen(args),
                opcion(args, "--n")
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(1000),
            ),
            Some("usar") => usar(almacen(args)),
            Some("borrar") => {
                ClaveGuardada::abrir(almacen(args), IDENTIDAD)?.borrar()?;
                println!("Clave «{IDENTIDAD}» borrada de {}.", almacen(args).nombre());
                Ok(ExitCode::SUCCESS)
            }
            Some("hello-crear") => hello_crear(),
            Some("hello-firmar") => hello_firmar(),
            Some("hello-borrar") => {
                ClaveHello::borrar(ADMINISTRACION)?;
                println!("Clave de Windows Hello «{ADMINISTRACION}» borrada.");
                Ok(ExitCode::SUCCESS)
            }
            _ => {
                eprintln!("Uso: claves info | prueba | usar | borrar | hello-crear | hello-firmar | hello-borrar");
                eprintln!("Opciones: --almacen tpm|sistema (por defecto tpm), --n <firmas> (por defecto 1000)");
                Ok(ExitCode::from(2))
            }
        }
    }

    fn info() -> Res {
        let t = info_tpm();
        println!("TPM: {}", t.describir());
        match hello::admitido() {
            Ok(true) => println!("Windows Hello: disponible para este usuario."),
            Ok(false) => println!(
                "Windows Hello: NO disponible (no está configurado o el equipo no lo admite)."
            ),
            Err(e) => println!("Windows Hello: no se pudo consultar: {e}"),
        }
        Ok(ExitCode::SUCCESS)
    }

    /// Firma y verifica; devuelve `true` si todo cuadra.
    fn firmar_y_verificar(clave: &ClaveGuardada) -> Result<bool, ErrorClaves> {
        let resumen = sha256(TEXTO)?;
        let firma = clave.firmar(&resumen)?;
        let publica = clave.publica()?;
        let valida = verificar_p256(&publica, &resumen, &firma)?;
        println!(
            "  Firma del texto de prueba verificada con la clave pública: {}",
            bien(valida)
        );
        let mut otra = firma;
        otra[10] ^= 1;
        let alterada = verificar_p256(&publica, &resumen, &otra)?;
        println!("  Firma alterada en un bit rechazada: {}", bien(!alterada));
        let otro_texto = sha256(b"otro texto")?;
        let cambiado = verificar_p256(&publica, &otro_texto, &firma)?;
        println!(
            "  La misma firma con otro texto rechazada: {}",
            bien(!cambiado)
        );
        println!(
            "  Huella de la clave pública (SHA-256): {}",
            hex(&sha256(&publica)?)
        );
        Ok(valida && !alterada && !cambiado)
    }

    fn medir(
        n: usize,
        mut firmar: impl FnMut(&[u8; 32]) -> Result<(), ErrorClaves>,
    ) -> Result<Tiempos, ErrorClaves> {
        let mut v = Vec::with_capacity(n);
        for i in 0..n {
            let resumen = sha256(format!("mensaje {i}").as_bytes())?;
            let t = Instant::now();
            firmar(&resumen)?;
            v.push(t.elapsed());
        }
        Ok(Tiempos::de(v))
    }

    fn prueba(alm: Almacen, n: usize) -> Res {
        let t = info_tpm();
        println!("TPM: {}", t.describir());
        if alm == Almacen::Tpm && !t.es_tpm2() {
            println!(
                "Sin TPM 2.0 no se puede crear la clave en el chip. Probad con --almacen sistema."
            );
        }
        println!(
            "\n1. Crear la clave de identidad «{IDENTIDAD}» en {}",
            alm.nombre()
        );
        let inicio = Instant::now();
        let clave = match ClaveGuardada::crear(alm, IDENTIDAD) {
            Ok(c) => c,
            Err(e) => {
                println!("  No se pudo crear: {e}");
                return Ok(ExitCode::from(2));
            }
        };
        println!(
            "  Creada en {:.0} ms.",
            inicio.elapsed().as_secs_f64() * 1000.0
        );
        let hw = clave.en_hardware();
        println!(
            "  ¿En hardware?: {}",
            match &hw {
                Ok(b) => if *b { "sí" } else { "no" }.to_string(),
                Err(e) => format!("no se pudo leer ({e})"),
            }
        );
        println!(
            "  Política de exportación: {}",
            match clave.politica_exportacion() {
                Ok(0) => "0 (no exportable)".to_string(),
                Ok(p) => format!("{p} (¡exportable!)"),
                Err(e) => format!("no se pudo leer ({e})"),
            }
        );

        println!("\n2. Firmar y verificar");
        let mut todo = firmar_y_verificar(&clave)?;

        println!("\n3. Intentar exportar la clave privada (debe negarse)");
        for i in clave.intentar_exportar_privada() {
            match i.resultado {
                Err(c) => println!(
                    "  {}: negado, 0x{:08X} ({}) — BIEN",
                    i.formato,
                    c as u32,
                    explicar(c)
                ),
                Ok(bytes) => {
                    todo = false;
                    println!(
                        "  {}: ¡SE EXPORTÓ ({bytes} bytes, borrados sin mostrar)! — MAL",
                        i.formato
                    );
                }
            }
        }

        println!("\n4. Medir {n} firmas");
        let chip = medir(n, |r| clave.firmar(r).map(|_| ()))?;
        println!("  {}: {chip}", alm.nombre());
        if alm == Almacen::Tpm {
            let sis = ClaveGuardada::crear(Almacen::Sistema, "Atmosphere-prueba-medida")?;
            let s = medir(n, |r| sis.firmar(r).map(|_| ()))?;
            println!("  {}: {s}", Almacen::Sistema.nombre());
            sis.borrar()?;
        }
        let mem = ClaveMemoria::generar()?;
        let pm = mem.publica()?;
        let r0 = sha256(TEXTO)?;
        let ok_mem = verificar_p256(&pm, &r0, &mem.firmar(&r0)?)?;
        println!(
            "  Clave en memoria (operación) firma y verifica: {}",
            bien(ok_mem)
        );
        todo &= ok_mem;
        let m = medir(n.max(1000), |r| mem.firmar(r).map(|_| ()))?;
        println!("  memoria (clave de operación): {m}");
        println!(
            "  → Una firma en el chip cuesta lo que {:.0} en memoria. Firmar 5000 propuestas: {:.1} s en el chip, {:.3} s en memoria.",
            chip.media.as_secs_f64() / m.media.as_secs_f64().max(1e-12),
            chip.media.as_secs_f64() * 5000.0,
            m.media.as_secs_f64() * 5000.0
        );

        println!("\nLa clave «{IDENTIDAD}» queda guardada. Reiniciad y ejecutad «claves usar» para comprobar que sigue ahí; «claves borrar» la quita.");
        println!(
            "\nRESULTADO: {}",
            if todo { "todo correcto" } else { "HAY FALLOS" }
        );
        Ok(if todo {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        })
    }

    fn usar(alm: Almacen) -> Res {
        println!("Abrir la clave existente «{IDENTIDAD}» de {}", alm.nombre());
        let clave = match ClaveGuardada::abrir(alm, IDENTIDAD) {
            Ok(c) => c,
            Err(ErrorClaves::NoExiste(_)) => {
                println!("  No existe. Creadla antes con «claves prueba».");
                return Ok(ExitCode::from(2));
            }
            Err(e) => return Err(e),
        };
        let ok = firmar_y_verificar(&clave)?;
        println!(
            "\nRESULTADO: {}",
            if ok {
                "la clave sigue ahí y firma"
            } else {
                "HAY FALLOS"
            }
        );
        Ok(if ok {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        })
    }

    fn hello_crear() -> Res {
        match hello::admitido()? {
            true => {}
            false => {
                println!("Windows Hello no está disponible para este usuario (sin configurar). No se puede crear la clave de administración.");
                return Ok(ExitCode::from(2));
            }
        }
        println!("Creando «{ADMINISTRACION}». Windows Hello pedirá PIN, huella o cara (si no ves el diálogo, búscalo en la barra de tareas)…");
        match ClaveHello::crear(ADMINISTRACION) {
            Ok(c) => {
                let p = c.publica()?;
                println!("  Creada. Clave pública RSA ({} bytes en formato BCRYPT_RSAPUBLIC_BLOB), huella {}", p.len(), hex(&sha256(&p)?));
                println!("  Nota: Windows Hello crea claves RSA de 2048 bits; no admite P-256.");
                Ok(ExitCode::SUCCESS)
            }
            Err(e) if hello::es_cancelacion(&e) => {
                println!("  Cancelado: no se creó la clave.");
                Ok(ExitCode::from(2))
            }
            Err(e) => Err(e),
        }
    }

    fn hello_firmar() -> Res {
        let c = match ClaveHello::abrir(ADMINISTRACION) {
            Ok(c) => c,
            Err(ErrorClaves::NoExiste(_)) => {
                println!("No existe la clave de administración. Creadla con «claves hello-crear».");
                return Ok(ExitCode::from(2));
            }
            Err(e) => return Err(e),
        };
        println!("Firmando con «{ADMINISTRACION}». Windows Hello lo pedirá: probad a aceptar y, en otra ejecución, a cancelar…");
        let t = Instant::now();
        match c.firmar(TEXTO) {
            Ok(firma) => {
                let v = verificar_rsa(&c.publica()?, &sha256(TEXTO)?, &firma)?;
                println!("  FIRMÓ tras {:.1} s (incluye lo que tardaste en el diálogo). Firma de {} bytes.", t.elapsed().as_secs_f64(), firma.len());
                println!(
                    "  Verificación: PKCS#1 v1.5 {} · PSS {}",
                    if v.pkcs1 { "válida" } else { "no" },
                    if v.pss { "válida" } else { "no" }
                );
                let ok = v.pkcs1 || v.pss;
                println!(
                    "\nRESULTADO: {}",
                    if ok {
                        "firma con presencia y verificable"
                    } else {
                        "LA FIRMA NO SE VERIFICA"
                    }
                );
                Ok(if ok {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                })
            }
            Err(e) if hello::es_cancelacion(&e) => {
                println!("  NO FIRMÓ: cancelado por el usuario. Es lo correcto si cancelaste.");
                Ok(ExitCode::SUCCESS)
            }
            Err(e) => {
                println!("  NO FIRMÓ: {e}");
                Ok(ExitCode::from(2))
            }
        }
    }

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }
}

#[cfg(target_os = "macos")]
mod en_macos {
    use std::path::PathBuf;
    use std::process::ExitCode;
    use std::time::Instant;

    use atmosphere_platform::claves::macos::{
        disponible, hex, info, intentar_exportar_privada, sha256, verificar_p256, ClaveEnclave,
        Dialogo, ErrorMac, Uso,
    };
    use atmosphere_platform::claves::{ErrorClaves, Tiempos};
    use ring::rand::SystemRandom;
    use ring::signature::{EcdsaKeyPair, ECDSA_P256_SHA256_FIXED_SIGNING};

    const TEXTO: &[u8] = b"Atmosphere TT-0.06: texto de prueba firmado por el equipo";

    type Res = Result<ExitCode, ErrorClaves>;

    fn carpeta() -> PathBuf {
        atmosphere_core::pruebas::raiz().join("claves-macos")
    }

    fn ruta_identidad() -> PathBuf {
        carpeta().join("identidad.se")
    }

    fn ruta_administracion() -> PathBuf {
        carpeta().join("administracion.se")
    }

    fn opcion<'a>(args: &'a [String], nombre: &str) -> Option<&'a str> {
        args.iter()
            .position(|a| a == nombre)
            .and_then(|i| args.get(i + 1))
            .map(String::as_str)
    }

    fn bien(ok: bool) -> &'static str {
        if ok {
            "BIEN"
        } else {
            "MAL"
        }
    }

    fn salida(ok: bool) -> ExitCode {
        if ok {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        }
    }

    pub fn ejecutar(args: &[String]) -> Res {
        match args.first().map(String::as_str) {
            Some("info") => {
                println!("{}", info().describir());
                Ok(ExitCode::SUCCESS)
            }
            Some("prueba") => prueba(
                opcion(args, "--n")
                    .and_then(|n| n.parse().ok())
                    .unwrap_or(1000),
            ),
            Some("usar") => usar(),
            Some("borrar") => borrar(ruta_identidad()),
            Some("admin-crear") => admin_crear(),
            Some("admin-firmar") => admin_firmar(),
            Some("admin-borrar") => borrar(ruta_administracion()),
            _ => {
                eprintln!("Uso: claves info | prueba [--n 1000] | usar | borrar | admin-crear | admin-firmar | admin-borrar");
                Ok(ExitCode::from(2))
            }
        }
    }

    fn sin_enclave() -> Option<ExitCode> {
        if disponible() {
            return None;
        }
        println!("Sin Secure Enclave no se puede crear la clave en el chip (Mac Intel sin T2 o máquina virtual).");
        Some(ExitCode::from(2))
    }

    fn crear_carpeta() -> Result<(), ErrorClaves> {
        std::fs::create_dir_all(carpeta()).map_err(|e| {
            ErrorMac::Archivo {
                que: "crear la carpeta de las claves de prueba",
                detalle: e.to_string(),
            }
            .into()
        })
    }

    /// Firma y verifica; devuelve `true` si todo cuadra.
    fn firmar_y_verificar(clave: &ClaveEnclave) -> Result<bool, ErrorClaves> {
        let firma = clave.firmar(TEXTO)?;
        let publica = clave.publica();
        let valida = verificar_p256(&publica, TEXTO, &firma)?;
        println!(
            "  Firma del texto de prueba verificada con la clave pública: {}",
            bien(valida)
        );
        let mut otra = firma;
        otra[10] ^= 1;
        let alterada = verificar_p256(&publica, TEXTO, &otra)?;
        println!("  Firma alterada en un bit rechazada: {}", bien(!alterada));
        let cambiado = verificar_p256(&publica, b"otro texto", &firma)?;
        println!(
            "  La misma firma con otro texto rechazada: {}",
            bien(!cambiado)
        );
        println!(
            "  Huella de la clave pública (SHA-256): {}",
            hex(&sha256(&publica))
        );
        Ok(valida && !alterada && !cambiado)
    }

    fn medir(
        n: usize,
        mut firmar: impl FnMut(&[u8]) -> Result<(), ErrorClaves>,
    ) -> Result<Tiempos, ErrorClaves> {
        let mut v = Vec::with_capacity(n);
        for i in 0..n {
            let m = format!("mensaje {i}");
            let t = Instant::now();
            firmar(m.as_bytes())?;
            v.push(t.elapsed());
        }
        Ok(Tiempos::de(v))
    }

    fn prueba(n: usize) -> Res {
        println!("{}", info().describir());
        if let Some(c) = sin_enclave() {
            return Ok(c);
        }
        crear_carpeta()?;
        let ruta = ruta_identidad();
        println!(
            "\n1. Crear la clave de identidad en el Secure Enclave ({})",
            ruta.display()
        );
        let inicio = Instant::now();
        let clave = match ClaveEnclave::crear(&ruta, Uso::Identidad) {
            Ok(c) => c,
            Err(ErrorClaves::Mac(ErrorMac::YaExiste(_))) => {
                println!("  Ya existe una clave de prueba. Usad «claves usar» o borradla con «claves borrar».");
                return Ok(ExitCode::from(2));
            }
            Err(e) => return Err(e),
        };
        println!(
            "  Creada en {:.0} ms. Archivo de {} bytes (bloque cifrado por el Secure Enclave).",
            inicio.elapsed().as_secs_f64() * 1000.0,
            std::fs::metadata(&ruta).map(|m| m.len()).unwrap_or(0)
        );

        println!("\n2. Firmar y verificar");
        let mut todo = firmar_y_verificar(&clave)?;

        println!("\n3. Intentar exportar la clave privada (debe negarse)");
        let i = intentar_exportar_privada()?;
        if i.exportada {
            todo = false;
            println!("  ¡SE EXPORTÓ (borrada sin mostrar)! — MAL");
        } else {
            println!("  Negado: {} — BIEN", i.detalle);
        }
        println!(
            "  CryptoKit no tiene ninguna función para sacar la clave privada del Secure Enclave."
        );

        println!("\n4. Medir {n} firmas");
        let chip = medir(n, |m| clave.firmar(m).map(|_| ()))?;
        println!("  Secure Enclave: {chip}");
        let rng = SystemRandom::new();
        let pkcs8 = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &rng)
            .map_err(|_| ErrorClaves::Inesperado("ring: generar la clave".into()))?;
        let mem = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, pkcs8.as_ref(), &rng)
            .map_err(|_| ErrorClaves::Inesperado("ring: abrir la clave".into()))?;
        let m = medir(n.max(1000), |x| {
            mem.sign(&rng, x)
                .map(|_| ())
                .map_err(|_| ErrorClaves::Inesperado("ring: firmar".into()))
        })?;
        println!("  memoria (ring, clave de operación): {m}");
        println!(
            "  → Una firma en el chip cuesta lo que {:.0} en memoria. Firmar 5000 propuestas: {:.1} s en el chip, {:.3} s en memoria.",
            chip.media.as_secs_f64() / m.media.as_secs_f64().max(1e-12),
            chip.media.as_secs_f64() * 5000.0,
            m.media.as_secs_f64() * 5000.0
        );

        println!("\nLa clave de prueba queda guardada. Reiniciad y ejecutad «claves usar» para comprobar que sigue funcionando; «claves borrar» la quita.");
        println!(
            "\nRESULTADO: {}",
            if todo { "todo correcto" } else { "HAY FALLOS" }
        );
        Ok(salida(todo))
    }

    fn usar() -> Res {
        println!("{}", info().describir());
        if let Some(c) = sin_enclave() {
            return Ok(c);
        }
        let ruta = ruta_identidad();
        println!("Abrir la clave existente ({})", ruta.display());
        let clave = match ClaveEnclave::abrir(&ruta) {
            Ok(c) => c,
            Err(ErrorClaves::NoExiste(_)) => {
                println!("  No existe. Creadla antes con «claves prueba».");
                return Ok(ExitCode::from(2));
            }
            Err(e) => return Err(e),
        };
        let ok = firmar_y_verificar(&clave)?;
        println!(
            "\nRESULTADO: {}",
            if ok {
                "la clave sigue ahí y firma"
            } else {
                "HAY FALLOS"
            }
        );
        Ok(salida(ok))
    }

    fn borrar(ruta: PathBuf) -> Res {
        match ClaveEnclave::abrir(&ruta) {
            Ok(c) => {
                c.borrar()?;
                println!("Borrada {}.", ruta.display());
                Ok(ExitCode::SUCCESS)
            }
            Err(ErrorClaves::NoExiste(_)) => {
                println!("No había ninguna clave en {}.", ruta.display());
                Ok(ExitCode::SUCCESS)
            }
            Err(e) => Err(e),
        }
    }

    fn admin_crear() -> Res {
        let i = info();
        println!("{}", i.describir());
        if let Some(c) = sin_enclave() {
            return Ok(c);
        }
        if !i.presencia {
            println!("El usuario no puede identificarse (ni Touch ID ni contraseña): la clave no se podría usar.");
            return Ok(ExitCode::from(2));
        }
        crear_carpeta()?;
        let ruta = ruta_administracion();
        match ClaveEnclave::crear(&ruta, Uso::Administracion) {
            Ok(c) => {
                println!(
                    "Creada la clave de administración en {} (crearla no pide nada).",
                    ruta.display()
                );
                println!(
                    "  Clave pública P-256, huella {}",
                    hex(&sha256(&c.publica()))
                );
                Ok(ExitCode::SUCCESS)
            }
            Err(ErrorClaves::Mac(ErrorMac::YaExiste(_))) => {
                println!(
                    "Ya existe. Usad «claves admin-firmar» o borradla con «claves admin-borrar»."
                );
                Ok(ExitCode::from(2))
            }
            Err(e) => Err(e),
        }
    }

    fn admin_firmar() -> Res {
        let ruta = ruta_administracion();
        let c = match ClaveEnclave::abrir(&ruta) {
            Ok(c) => c,
            Err(ErrorClaves::NoExiste(_)) => {
                println!("No existe la clave de administración. Creadla con «claves admin-crear».");
                return Ok(ExitCode::from(2));
            }
            Err(e) => return Err(e),
        };
        println!("Firmando con la clave de administración. Aparecerá el diálogo de Touch ID o de la contraseña.");
        println!("Probad a aceptar y, en otra ejecución, a cancelar. Para cancelar, usad el botón Cancelar SIN tocar el sensor.");
        let t = Instant::now();
        match c.firmar_con(
            TEXTO,
            Dialogo::Permitido {
                motivo: "probar la clave de administración de Atmosphere",
            },
        ) {
            Ok(firma) => {
                let ok = verificar_p256(&c.publica(), TEXTO, &firma)?;
                println!(
                    "  FIRMÓ tras {:.1} s (incluye lo que tardaste en el diálogo). Firma de {} bytes. Verificación: {}",
                    t.elapsed().as_secs_f64(),
                    firma.len(),
                    bien(ok)
                );
                println!(
                    "\nRESULTADO: {}",
                    if ok {
                        "firma con presencia y verificable"
                    } else {
                        "LA FIRMA NO SE VERIFICA"
                    }
                );
                Ok(salida(ok))
            }
            Err(ErrorClaves::Mac(ErrorMac::Cancelado)) => {
                println!(
                    "  NO FIRMÓ tras {:.1} s: cancelado por el usuario. Es lo correcto si cancelaste.",
                    t.elapsed().as_secs_f64()
                );
                Ok(ExitCode::SUCCESS)
            }
            Err(e) => {
                println!("  NO FIRMÓ: {e}");
                Ok(ExitCode::from(2))
            }
        }
    }
}
