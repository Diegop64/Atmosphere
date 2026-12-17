//! Batería de integración del set F de la fase 1 (`D-74`): el historial de un archivo
//! (HU-1.14), las diferencias entre dos versiones de texto (HU-1.15) y el historial de los
//! documentos (HU-1.16), por los mismos comandos que usa la ventana
//! (`atmosphere_app::nucleo`).
//!
//! **Sin atajos:** la app vigila la carpeta de verdad y los cambios se hacen como los haría
//! otro programa (escribir encima, guardar como Word con temporal y renombrado). Lo que se
//! espera se calcula aparte (contenidos, tamaños, huellas con blake3, filas de la
//! comparación) y se compara con lo que devuelve la app; las copias de «Abrir esta versión» y
//! «Guardar una copia…» se leen del disco. Al final, se cierra y se abre la app.
//!
//! Si el equipo no puede guardar la identidad, se salta y lo dice. Al terminar se borra todo,
//! también si el test falla.
//!
//! ```text
//! .\pruebas -Completas 1f
//! cargo test --release -p atmosphere-app --test fase1_set_f -- --ignored --nocapture --test-threads=1
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use atmosphere_app::nucleo::{ComparacionVista, InfoEspacio, LineaVista, Nucleo};
use atmosphere_core::db::rusqlite::params;
use atmosphere_core::espacio::{self, Lector};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_core::registro;
use atmosphere_platform::carpetas;

// ── Relato en la consola ────────────────────────────────────────────────────────────────

struct Relato {
    paso: u32,
    /// Cuándo empezó el paso en curso, para contar cuánto tarda cada uno.
    inicio_paso: std::time::Instant,
    saltados: u32,
    nombre: &'static str,
}

impl Relato {
    fn empezar(nombre: &'static str, titulo: &str) -> Self {
        println!();
        println!("══════════════════════════════════════════════════════════════════════");
        println!(" {titulo}");
        println!("══════════════════════════════════════════════════════════════════════");
        Relato {
            paso: 0,
            inicio_paso: std::time::Instant::now(),
            saltados: 0,
            nombre,
        }
    }

    fn paso(&mut self, que: &str) {
        self.tiempo_del_paso();
        self.paso += 1;
        self.inicio_paso = std::time::Instant::now();
        println!();
        println!("[{:>2}] {que}", self.paso);
    }

    fn ok(&self, que: &str) {
        println!("     ✓ {que}");
    }

    fn dato(&self, clave: &str, valor: impl std::fmt::Display) {
        println!("     · {clave}: {valor}");
    }

    /// Cuánto tardó el paso en curso (no hace nada antes del primero).
    fn tiempo_del_paso(&self) {
        if self.paso > 0 {
            println!(
                "     ⏱ paso {}: {:.1} s",
                self.paso,
                self.inicio_paso.elapsed().as_secs_f64()
            );
        }
    }

    fn fin(&self) {
        self.tiempo_del_paso();
        println!();
        if self.saltados == 0 {
            println!(" {}: {} pasos, todo correcto.", self.nombre, self.paso);
        } else {
            println!(
                " {}: {} pasos, {} saltados en este equipo; el resto, correcto.",
                self.nombre, self.paso, self.saltados
            );
        }
        println!("══════════════════════════════════════════════════════════════════════");
    }
}

fn ms(d: Duration) -> String {
    format!("{:.0} ms", d.as_secs_f64() * 1000.0)
}

// ── Limpieza ────────────────────────────────────────────────────────────────────────────

fn nombre_clave() -> String {
    format!("Atmosphere-test-set-f-{}", std::process::id())
}

struct Limpieza {
    datos: PathBuf,
    clave: String,
    internas: Arc<Mutex<Vec<PathBuf>>>,
    atmosphere_nueva: Option<PathBuf>,
}

impl Drop for Limpieza {
    fn drop(&mut self) {
        // Las copias de «Abrir esta versión» son de solo lectura: se les quita la marca para
        // poder borrar la carpeta de prueba.
        let abiertas = self.datos.join(atmosphere_app::nucleo::CARPETA_ABIERTAS);
        for sub in std::fs::read_dir(&abiertas).into_iter().flatten().flatten() {
            for f in std::fs::read_dir(sub.path())
                .into_iter()
                .flatten()
                .flatten()
            {
                if let Ok(m) = f.metadata() {
                    let mut p = m.permissions();
                    #[allow(clippy::permissions_set_readonly_false)] // solo para borrarla
                    p.set_readonly(false);
                    let _ = std::fs::set_permissions(f.path(), p);
                }
            }
        }
        for i in self.internas.lock().map(|v| v.clone()).unwrap_or_default() {
            let _ = std::fs::remove_dir_all(&i);
        }
        if let Some(a) = &self.atmosphere_nueva {
            let _ = std::fs::remove_dir(a);
        }
        #[cfg(windows)]
        {
            use atmosphere_platform::claves::windows::ClaveGuardada;
            use atmosphere_platform::claves::Almacen;
            let _ = &self.datos;
            for a in [Almacen::Tpm, Almacen::Sistema] {
                if let Ok(c) = ClaveGuardada::abrir(a, &self.clave) {
                    let _ = c.borrar();
                }
            }
        }
        #[cfg(not(windows))]
        {
            let _ = &self.clave;
            let _ = std::fs::remove_file(
                self.datos
                    .join(atmosphere_platform::claves::identidad::ARCHIVO_MAC),
            );
        }
    }
}

// ── Ayudas ──────────────────────────────────────────────────────────────────────────────

// ── Ayudas ──────────────────────────────────────────────────────────────────────────────

fn info(n: &Nucleo, id: &str) -> InfoEspacio {
    n.espacios().into_iter().find(|e| e.id == id).unwrap()
}

fn identidad(n: &Nucleo) -> Result<String, String> {
    match n.crear_identidad("Equipo de prueba · set F") {
        Ok(i) => Ok(format!("{} ({})", i.huella, i.almacen)),
        Err(e) if e.contains("no compatible") => Err(e),
        Err(e) => panic!("no se pudo crear la identidad: {e}"),
    }
}

fn esperar<T>(limite: Duration, que: &str, mut f: impl FnMut() -> Option<T>) -> (T, Duration) {
    let t = Instant::now();
    loop {
        if let Some(x) = f() {
            return (x, t.elapsed());
        }
        assert!(t.elapsed() < limite, "no llega: {que}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn esperar_listo(n: &Nucleo, id: &str, limite: Duration) -> InfoEspacio {
    esperar(limite, "carpeta leída y preparada", || {
        let i = info(n, id);
        assert!(i.error.is_none(), "{:?}", i.error);
        (i.estado == "listo" && i.por_preparar == 0).then_some(i)
    })
    .0
}

/// Versiones de un archivo (por su ruta en la raíz o en una subcarpeta): número, huella,
/// guardado y origen.
fn versiones(interna: &Path, nombre: &str) -> Vec<(i64, Option<Vec<u8>>, String, String)> {
    let l = Lector::abrir(interna).unwrap();
    let mut st = l
        .conexion()
        .prepare(
            "SELECT v.version_no, v.content_hash, v.storage, v.origin FROM versions v
               JOIN entries e ON e.file_id = v.file_id
              WHERE e.name = ?1 AND e.deleted = 0 ORDER BY v.version_no",
        )
        .unwrap();
    st.query_map(params![nombre], |f| {
        Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?))
    })
    .unwrap()
    .map(Result::unwrap)
    .collect()
}

fn esperar_versiones(interna: &Path, nombre: &str, cuantas: usize, limite: Duration) -> Duration {
    esperar(limite, &format!("{cuantas} versiones de {nombre}"), || {
        (versiones(interna, nombre).len() >= cuantas).then_some(())
    })
    .1
}

fn comprobar_registro(r: &Relato, l: &Lector) -> u64 {
    let id = l.datos().unwrap().space_id;
    match registro::comprobar(l.conexion(), &id).unwrap() {
        registro::Comprobacion::Correcta { entradas, .. } => {
            r.ok(&format!(
                "el registro encadenado cuadra ({entradas} entradas)"
            ));
            entradas
        }
        otra => panic!("el registro no cuadra: {otra:?}"),
    }
}

fn escribir(ruta: &Path, datos: &[u8]) {
    std::fs::create_dir_all(ruta.parent().unwrap()).unwrap();
    std::fs::write(ruta, datos).unwrap();
}

/// Guarda como Word: archivo nuevo al lado y renombrado encima (el enlace de `whole\` se
/// queda con el contenido anterior).
fn guardar_como_word(ruta: &Path, datos: &[u8]) {
    let tmp = ruta.with_file_name("~WRL0001.tmp");
    std::fs::write(&tmp, datos).unwrap();
    std::fs::rename(&tmp, ruta).unwrap();
}

/// Contenido de la versión `k` de `informe.md`: el título cambia y se añade una línea.
fn informe(k: usize) -> Vec<u8> {
    let mut s = format!("titulo {k}\n");
    for j in 1..=k {
        s.push_str(&format!("linea {j}\n"));
    }
    s.into_bytes()
}

/// UTF-16 LE con marca, como lo guarda el Bloc de notas al elegir «UTF-16 LE».
fn utf16(texto: &str) -> Vec<u8> {
    let mut v = vec![0xFF, 0xFE];
    for u in texto.encode_utf16() {
        v.extend_from_slice(&u.to_le_bytes());
    }
    v
}

/// Las filas de una comparación como (tipo, izquierda, derecha), con el texto de cada lado.
/// Un lado de una fila resumido: número de línea y texto.
type LadoResumido = Option<(usize, String)>;

fn resumen_filas(c: &ComparacionVista) -> Vec<(&'static str, LadoResumido, LadoResumido)> {
    let junta = |l: &Option<LineaVista>| {
        l.as_ref()
            .map(|(n, t)| (*n, t.iter().map(|x| x.1.as_str()).collect::<String>()))
    };
    c.filas
        .iter()
        .map(|f| (f.t, junta(&f.i), junta(&f.d)))
        .collect()
}

// ── La batería ──────────────────────────────────────────────────────────────────────────

/// HU-1.14, HU-1.15 y HU-1.16 juntas, por los mismos comandos que la ventana.
#[test]
#[ignore = "batería del set F de la fase 1 (D-74): .\\pruebas -Completas 1f"]
#[allow(clippy::too_many_lines)]
fn fase1_set_f_historial_y_diferencias() {
    let mut r = Relato::empezar(
        "Set F",
        "Set F de la fase 1 · historial y diferencias (HU-1.14, HU-1.15, HU-1.16)",
    );
    let dir = CarpetaDePrueba::nueva("fase1-set-f").unwrap();
    let datos = dir.ruta().join("datos");
    let raiz = dir.ruta().join("Documentos");
    let fuera = dir.ruta().join("fuera");
    std::fs::create_dir_all(&datos).unwrap();
    std::fs::create_dir_all(&fuera).unwrap();
    let vol = carpetas::volumen_de(dir.ruta()).unwrap();
    let atm = vol.raiz.join(carpetas::CARPETA_INTERNA);
    let clave = nombre_clave();
    let internas = Arc::new(Mutex::new(Vec::new()));
    let _limpieza = Limpieza {
        datos: datos.clone(),
        clave: clave.clone(),
        internas: internas.clone(),
        atmosphere_nueva: (!atm.exists()).then(|| atm.clone()),
    };
    r.dato("carpeta de prueba", dir.ruta().display());

    // 1 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Arrancar la app con datos de prueba y crear la identidad");
    let n = Nucleo::arrancar_en(&datos, &clave);
    match identidad(&n) {
        Ok(i) => r.dato("identidad", i),
        Err(e) => {
            println!();
            println!("     ▲▲▲ SALTADO ▲▲▲ este equipo no puede guardar la identidad: {e}");
            println!("     Esta batería NO cuenta como pasada en este equipo.");
            return;
        }
    }

    // 2 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Crear una carpeta compartida con textos (UTF-8, UTF-16, finales mezclados, uno de más de 5 MB) y documentos");
    escribir(&raiz.join("capitulos/informe.md"), &informe(1));
    escribir(&raiz.join("utf16.txt"), &utf16("uno\r\ndos\r\ntres\r\n"));
    escribir(&raiz.join("finales.txt"), b"alfa\r\nbeta\ngamma\r\ndelta\n");
    let grande: Vec<u8> = (0..160_000)
        .flat_map(|i| format!("registro {i:06} de un log de prueba\n").into_bytes())
        .collect();
    assert!(grande.len() > 5 * 1024 * 1024);
    escribir(&raiz.join("grande.log"), &grande);
    let docx = |k: u8| -> Vec<u8> {
        let mut v = b"PK\x03\x04".to_vec();
        v.extend(std::iter::repeat_n(k, 4096));
        v.extend_from_slice(format!(" propuesta guardada por Word, vez {k}").as_bytes());
        v
    };
    escribir(&raiz.join("propuesta.docx"), &docx(1));
    escribir(&raiz.join("plano.pdf"), b"%PDF-1.7 plano v1\n%%EOF\n");
    assert!(n.comprobar_carpeta(&raiz).unwrap().se_puede);
    let plantilla: Vec<(String, String)> = atmosphere_core::reglas::plantilla()
        .into_iter()
        .map(|x| (x.patron, x.politica.columna().to_string()))
        .collect();
    let e = n
        .crear_carpeta_compartida_con("Documentos", &plantilla)
        .unwrap();
    let interna = espacio::carpeta_interna(&vol.raiz, &espacio::id_de_hex(&e.id).unwrap());
    internas.lock().unwrap().push(interna.clone());
    let fin = esperar_listo(&n, &e.id, Duration::from_secs(120));
    // D-80 (set G): muchos guardados seguidos son una ráfaga y dejan una versión por minuto.
    // Esta batería comprueba que cada guardado es una versión, así que estos archivos no
    // agrupan (una regla «nunca agrupar», como la haría el usuario).
    let mut sin_agrupar: Vec<(String, String, Option<u32>)> = plantilla
        .iter()
        .map(|(p, q)| (p.clone(), q.clone(), None))
        .collect();
    for x in ["informe.md", "propuesta.docx"] {
        sin_agrupar.push((x.into(), "versionar".into(), Some(0)));
    }
    n.cambiar_reglas_con_rafagas(&e.id, &sin_agrupar).unwrap();
    r.ok(&format!("leída y preparada: {} archivos", fin.archivos));

    // 3 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Editar informe.md 12 veces desde «otro programa»: 13 versiones");
    for k in 2..=13 {
        escribir(&raiz.join("capitulos/informe.md"), &informe(k));
        esperar_versiones(&interna, "informe.md", k, Duration::from_secs(20));
    }
    let id_informe = file_id(&interna, "informe.md");
    r.ok("13 versiones guardadas");

    // 4 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Historial (V-03.a): de la más reciente a la más antigua, con origen, tamaño y líneas");
    let t = Instant::now();
    let h = n.historial(&e.id, &id_informe).unwrap();
    r.dato("historial con las 12 cifras calculadas en", ms(t.elapsed()));
    assert_eq!(h.nombre, "informe.md");
    assert_eq!(h.tipo, "Texto");
    assert_eq!(h.ruta, "Documentos › capitulos");
    assert!(h.sin_historial.is_none());
    assert_eq!(
        h.versiones.iter().map(|v| v.numero).collect::<Vec<_>>(),
        (1..=13).rev().collect::<Vec<i64>>()
    );
    assert!(h.versiones[0].actual && h.versiones[1..].iter().all(|v| !v.actual));
    assert_eq!(h.versiones[12].origen, "versión inicial");
    assert!(h.versiones[..12]
        .iter()
        .all(|v| v.origen == "fuera de Atmosphere"));
    for v in &h.versiones {
        let k = usize::try_from(v.numero).unwrap();
        assert_eq!(v.tamano, informe(k).len() as u64, "tamaño de la v{k}");
        assert!(v.conservada && v.texto && v.perdida.is_none());
        assert!(h
            .versiones
            .windows(2)
            .all(|w| w[0].fecha_ms >= w[1].fecha_ms));
        if k > 1 {
            // Cambia el título (una línea modificada cuenta como quitada y añadida) y se
            // añade una línea: +2 −1.
            assert_eq!((v.mas, v.menos), (Some(2), Some(1)), "líneas de la v{k}");
        }
    }
    r.ok("v13 (actual) … v1 «versión inicial»; tamaños exactos; cada versión +2 −1 líneas");
    let guardadas: i64 = Lector::abrir(&interna)
        .unwrap()
        .conexion()
        .query_row(
            "SELECT count(*) FROM versions v JOIN entries e ON e.file_id = v.file_id
              WHERE e.name = 'informe.md' AND v.lines_added = 2 AND v.lines_removed = 1",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(guardadas, 12);
    r.ok("las 12 cifras quedan guardadas en space.sqlite (no se vuelven a calcular)");

    // 5 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Diferencias v12 ⇄ v13 (V-03.b): filas alineadas, la parte cambiada marcada");
    let c = n.comparar(&e.id, &id_informe, 12, 13).unwrap();
    assert_eq!(c.modo, "texto");
    let mut esperado = vec![(
        "~",
        Some((1, "titulo 12".to_string())),
        Some((1, "titulo 13".to_string())),
    )];
    for j in 1..=12 {
        let t = format!("linea {j}");
        esperado.push(("=", Some((j + 1, t.clone())), Some((j + 1, t))));
    }
    esperado.push(("+", None, Some((14, "linea 13".to_string()))));
    assert_eq!(resumen_filas(&c), esperado);
    assert_eq!(
        c.filas[0].i.as_ref().unwrap().1,
        vec![(false, "titulo 1".to_string()), (true, "2".to_string())]
    );
    assert_eq!(
        c.filas[0].d.as_ref().unwrap().1,
        vec![(false, "titulo 1".to_string()), (true, "3".to_string())]
    );
    assert_eq!(c.cambios, vec![0, 13]);
    assert_eq!((c.anadidas, c.quitadas), (2, 1));
    assert!(!c.identicas && c.solo_finales.is_none() && !c.aproximada);
    assert_eq!(
        (c.izquierda.codificacion, c.izquierda.finales),
        (Some("UTF-8"), Some("LF"))
    );
    r.ok("14 filas: «titulo 1[2]» ~ «titulo 1[3]», 12 iguales y «linea 13» añadida; 2 cambios");
    let c = n.comparar(&e.id, &id_informe, 1, 13).unwrap();
    assert_eq!((c.anadidas, c.quitadas), (13, 1));
    assert_eq!(c.filas.len(), 14);
    r.ok("v1 ⇄ v13: +13 −1 en 14 filas");
    let c = n.comparar(&e.id, &id_informe, 7, 7).unwrap();
    assert!(c.identicas && c.cambios.is_empty());
    r.ok("una versión consigo misma: «Las dos versiones son idénticas»");

    // 6 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("UTF-16 LE con CRLF: se compara por líneas, no como binario");
    escribir(&raiz.join("utf16.txt"), &utf16("uno\r\nDOS\r\ntres\r\n"));
    esperar_versiones(&interna, "utf16.txt", 2, Duration::from_secs(20));
    let id16 = file_id(&interna, "utf16.txt");
    let c = n.comparar(&e.id, &id16, 1, 2).unwrap();
    assert_eq!(c.modo, "texto");
    assert_eq!(
        resumen_filas(&c),
        vec![
            ("=", Some((1, "uno".into())), Some((1, "uno".into()))),
            ("~", Some((2, "dos".into())), Some((2, "DOS".into()))),
            ("=", Some((3, "tres".into())), Some((3, "tres".into()))),
        ]
    );
    assert_eq!(
        (c.derecha.codificacion, c.derecha.finales),
        (Some("UTF-16 LE"), Some("CRLF"))
    );
    let h16 = n.historial(&e.id, &id16).unwrap();
    assert_eq!(
        (h16.versiones[0].mas, h16.versiones[0].menos),
        (Some(1), Some(1))
    );
    r.ok("«dos» ~ «DOS», el resto igual; pie «UTF-16 LE, CRLF»; +1 −1 en el historial");

    // 7 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Finales de línea mezclados: no se marca todo el archivo como distinto");
    escribir(&raiz.join("finales.txt"), b"alfa\nbeta\ngamma\ndelta\n");
    esperar_versiones(&interna, "finales.txt", 2, Duration::from_secs(20));
    escribir(
        &raiz.join("finales.txt"),
        b"alfa\r\nbeta\r\nGAMMA\nDelta\r\n",
    );
    esperar_versiones(&interna, "finales.txt", 3, Duration::from_secs(20));
    let idf = file_id(&interna, "finales.txt");
    let c = n.comparar(&e.id, &idf, 1, 2).unwrap();
    assert!(c.cambios.is_empty() && !c.identicas);
    assert_eq!(
        c.solo_finales.as_deref(),
        Some("Solo cambian los finales de línea (mixtos → LF).")
    );
    r.ok("v1 (mixtos) ⇄ v2 (LF): «Solo cambian los finales de línea (mixtos → LF).», 0 cambios");
    let c = n.comparar(&e.id, &idf, 2, 3).unwrap();
    let tipos: Vec<&str> = c.filas.iter().map(|f| f.t).collect();
    assert_eq!(tipos, ["=", "=", "~", "~"]);
    assert_eq!(c.cambios, vec![2]);
    r.ok("v2 (LF) ⇄ v3 (mixtos): solo «gamma» y «delta» marcadas; «alfa» y «beta» iguales");

    // 8 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Un texto de más de 5 MB se trata como documento y así se dice");
    let mut grande2 = grande.clone();
    grande2.extend_from_slice(b"una linea mas\n");
    escribir(&raiz.join("grande.log"), &grande2);
    esperar_versiones(&interna, "grande.log", 2, Duration::from_secs(30));
    let idg = file_id(&interna, "grande.log");
    let hg = n.historial(&e.id, &idg).unwrap();
    assert!(hg.versiones.iter().all(|v| !v.texto && v.mas.is_none()));
    let c = n.comparar(&e.id, &idg, 1, 2).unwrap();
    assert_eq!(c.modo, "datos");
    assert!(
        c.motivo.as_deref().unwrap().contains("demasiado grande"),
        "{:?}",
        c.motivo
    );
    assert_eq!(c.derecha.tamano, grande2.len() as u64);
    r.dato(
        "tamaño",
        format!("{:.1} MB", grande2.len() as f64 / 1_048_576.0),
    );
    r.ok("sin cifras de líneas; la comparación da la tabla de datos con «demasiado grande»");

    // 9 ─────────────────────────────────────────────────────────────────────────────────
    r.paso("Un .docx guardado 12 veces como Word: 13 versiones, se conserva el contenido de las 10 últimas");
    let mut docs = vec![docx(1)];
    for k in 2..=13u8 {
        guardar_como_word(&raiz.join("propuesta.docx"), &docx(k));
        docs.push(docx(k));
        esperar_versiones(
            &interna,
            "propuesta.docx",
            usize::from(k),
            Duration::from_secs(20),
        );
    }
    let idd = file_id(&interna, "propuesta.docx");
    let hd = n.historial(&e.id, &idd).unwrap();
    assert_eq!(hd.tipo, "Documento");
    assert_eq!(hd.conserva, 10);
    assert_eq!(hd.versiones.len(), 13);
    for v in &hd.versiones {
        assert!(!v.texto && v.mas.is_none());
        if v.numero >= 4 {
            assert!(v.conservada && v.perdida.is_none(), "v{}", v.numero);
        } else {
            assert_eq!(
                (v.conservada, v.perdida),
                (false, Some("purgada")),
                "v{}",
                v.numero
            );
            assert!(v.huella.is_some(), "queda constancia de su huella");
        }
    }
    let purgas: Vec<&str> = hd.eventos.iter().map(|x| x.texto.as_str()).collect();
    assert_eq!(
        purgas,
        (1..=3)
            .rev()
            .map(|k| format!(
                "Contenido de la v{k} no conservado (de cada documento se guardan las 10 últimas)"
            ))
            .collect::<Vec<_>>()
    );
    r.ok("v4…v13 con contenido; v1…v3 «no conservado» con su huella y tres hechos en el historial");
    let c = n.comparar(&e.id, &idd, 12, 13).unwrap();
    assert_eq!(c.modo, "datos");
    assert_eq!(
        c.motivo.as_deref(),
        Some(
            "Este tipo de archivo no se puede comparar por dentro. Ábrelos para ver la diferencia."
        )
    );
    assert_eq!(c.izquierda.tamano, docs[11].len() as u64);
    assert_eq!(
        c.izquierda.huella.as_deref(),
        Some(&atmosphere_core::almacen::hex(blake3::hash(&docs[11]).as_bytes())[..12])
    );
    assert_eq!(
        c.derecha.huella.as_deref(),
        Some(&atmosphere_core::almacen::hex(blake3::hash(&docs[12]).as_bytes())[..12])
    );
    r.ok("v12 ⇄ v13: tamaño, fecha y huella de cada una (calculadas aparte) y el aviso de que no se compara por dentro");
    assert!(n.copia_de_version(&e.id, &idd, 2).is_err());
    r.ok("la v2 (no conservada) no se puede abrir");

    // 10 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Un programa que escribe encima del mismo archivo: la anterior queda «no conservada» (sobrescrita)");
    escribir(
        &raiz.join("plano.pdf"),
        b"%PDF-1.7 plano v2, escrito encima\n%%EOF\n",
    );
    esperar_versiones(&interna, "plano.pdf", 2, Duration::from_secs(20));
    let idp = file_id(&interna, "plano.pdf");
    let hp = n.historial(&e.id, &idp).unwrap();
    assert_eq!(
        hp.versiones
            .iter()
            .map(|v| (v.numero, v.perdida))
            .collect::<Vec<_>>(),
        vec![(2, None), (1, Some("sobrescrita"))]
    );
    r.ok("v1 «sobrescrita»: queda constancia de tamaño, fecha y huella");

    // 11 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Abrir una versión: copia exacta y de solo lectura; guardar una copia fuera y dentro de la carpeta");
    let copia = n.copia_de_version(&e.id, &id_informe, 5).unwrap();
    assert_eq!(
        copia.file_name().unwrap().to_string_lossy(),
        "informe (v5, solo lectura).md"
    );
    assert!(copia.starts_with(n.carpeta_abiertas()));
    assert_eq!(std::fs::read(&copia).unwrap(), informe(5));
    assert!(std::fs::metadata(&copia).unwrap().permissions().readonly());
    // En Windows el atributo de solo lectura lo respeta todo el mundo; fuera, el contenedor
    // de pruebas corre como root, que escribe igual.
    if cfg!(windows) {
        assert!(
            std::fs::write(&copia, b"x").is_err(),
            "no se puede escribir encima"
        );
    }
    r.ok(&format!(
        "«{}»: idéntica a la v5 y de solo lectura",
        copia.file_name().unwrap().to_string_lossy()
    ));
    let copia_doc = n.copia_de_version(&e.id, &idd, 4).unwrap();
    assert_eq!(std::fs::read(&copia_doc).unwrap(), docs[3]);
    assert_eq!(
        copia_doc.file_name().unwrap().to_string_lossy(),
        "propuesta (v4, solo lectura).docx"
    );
    r.ok("la v4 del .docx (la más antigua que se conserva) se abre idéntica");
    assert_eq!(
        n.nombre_para_guardar(&e.id, &id_informe, 7).unwrap(),
        "informe (v7).md"
    );
    n.guardar_version(&e.id, &id_informe, 7, &fuera.join("informe (v7).md"))
        .unwrap();
    assert_eq!(
        std::fs::read(fuera.join("informe (v7).md")).unwrap(),
        informe(7)
    );
    n.guardar_version(&e.id, &id_informe, 3, &raiz.join("informe (v3).md"))
        .unwrap();
    esperar_versiones(&interna, "informe (v3).md", 1, Duration::from_secs(20));
    assert_eq!(
        std::fs::read(raiz.join("informe (v3).md")).unwrap(),
        informe(3)
    );
    assert!(
        std::fs::read_dir(&raiz).unwrap().all(|x| !x
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".atm-tmp")),
        "sin temporales a medias"
    );
    r.ok("«informe (v7).md» fuera, idéntica; «informe (v3).md» dentro aparece como archivo nuevo");

    // 12 ────────────────────────────────────────────────────────────────────────────────
    r.paso("Cerrar y abrir la app: el mismo historial, las cifras ya guardadas y las copias se siguen abriendo");
    let antes = n.historial(&e.id, &id_informe).unwrap().versiones;
    drop(n);
    let n = Nucleo::arrancar_en(&datos, &clave);
    assert_eq!(n.error(), None);
    esperar_listo(&n, &e.id, Duration::from_secs(60));
    assert!(
        copia.exists(),
        "las copias de hace menos de un día se quedan"
    );
    let despues = n.historial(&e.id, &id_informe).unwrap().versiones;
    assert_eq!(antes, despues);
    assert_eq!(
        std::fs::read(n.copia_de_version(&e.id, &id_informe, 13).unwrap()).unwrap(),
        informe(13)
    );
    r.ok("13 versiones idénticas, con sus cifras; la v13 se abre igual");
    let l = Lector::abrir(&interna).unwrap();
    comprobar_registro(&r, &l);
    let sin: i64 = l
        .conexion()
        .query_row(
            "SELECT count(*) FROM versions WHERE category = 'texto' AND version_no > 1
                AND storage <> 'none' AND size <= 5242880 AND lines_added IS NULL
                AND file_id IN (SELECT file_id FROM entries WHERE name IN ('informe.md', 'utf16.txt'))",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(sin, 0);
    r.ok("ninguna versión de texto mirada en el historial se queda sin cifras");

    r.fin();
}

/// El identificador (hexadecimal) de un archivo por su nombre.
fn file_id(interna: &Path, nombre: &str) -> String {
    let id: Vec<u8> = Lector::abrir(interna)
        .unwrap()
        .conexion()
        .query_row(
            "SELECT file_id FROM entries WHERE name = ?1 AND deleted = 0",
            params![nombre],
            |f| f.get(0),
        )
        .unwrap();
    espacio::hex_id(&id.try_into().unwrap())
}
