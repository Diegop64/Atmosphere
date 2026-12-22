//! La papelera (set K de la fase 1: HU-1.26, HU-1.27, HU-1.28; `D-85`), con bases, almacén y
//! archivos de verdad. Lo que hace la app con el disco (enviar a la papelera del sistema,
//! colocar sin sustituir) aquí lo hacen `std::fs` y una comprobación previa; la batería
//! `app/tests/fase1_set_k.rs` lo prueba con la app entera y la papelera del sistema.

#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;

use atmosphere_core::cola::{Cola, ElementoDisco};
use atmosphere_core::db::rusqlite::params;
use atmosphere_core::espacio::{self, Lector, NuevoEspacio};
use atmosphere_core::indexar::{self, Opciones, Progreso};
use atmosphere_core::papelera::{self, Disco, ErrorRestaurar};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_core::reconciliar::{self, EnDisco, Observado};
use atmosphere_core::reglas::{self, Politica, Regla};

const EQUIPO: [u8; 32] = [9u8; 32];

fn paso(n: u32, total: u32, texto: &str) {
    println!("[{n}/{total}] {texto}");
}

fn en_disco(ruta: &Path) -> Option<EnDisco> {
    let m = std::fs::symlink_metadata(ruta).ok()?;
    if m.file_type().is_symlink() {
        return None;
    }
    #[cfg(unix)]
    let fs_id = Some(std::os::unix::fs::MetadataExt::ino(&m));
    #[cfg(windows)]
    let fs_id = numero_de_archivo(ruta);
    #[cfg(not(any(unix, windows)))]
    let fs_id = None;
    Some(EnDisco {
        carpeta: m.is_dir(),
        tamano: if m.is_dir() { 0 } else { m.len() },
        mtime_ns: m
            .modified()
            .unwrap()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_nanos()).unwrap()),
        fs_id,
    })
}

/// El número de archivo de NTFS (el `std` estable no lo da en Windows).
#[cfg(windows)]
#[allow(unsafe_code)]
fn numero_de_archivo(ruta: &Path) -> Option<u64> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
        FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    let w: Vec<u16> = ruta.as_os_str().encode_wide().chain([0]).collect();
    // SEGURIDAD: ruta terminada en cero; solo se leen atributos; el manejador se cierra aquí.
    unsafe {
        let h = CreateFileW(
            w.as_ptr(),
            FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            std::ptr::null_mut(),
        );
        if h == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        let ok = GetFileInformationByHandle(h, &mut info);
        CloseHandle(h);
        (ok != 0).then(|| (u64::from(info.nFileIndexHigh) << 32) | u64::from(info.nFileIndexLow))
    }
}

fn elemento(raiz: &Path, rel: &str, reglas: &[Regla]) -> Option<ElementoDisco> {
    let d = en_disco(&raiz.join(rel))?;
    let nombre = rel.rsplit('/').next().unwrap();
    if atmosphere_core::nombres::excluido_fijo(nombre) {
        return None;
    }
    Some(ElementoDisco {
        ruta: rel.to_string(),
        carpeta: d.carpeta,
        tamano: d.tamano,
        mtime_ns: d.mtime_ns,
        fs_id: d.fs_id,
        excluida: reglas::politica(reglas, rel, d.carpeta).0 == Politica::Excluir,
    })
}

fn recorrer(raiz: &Path, rel: &str, reglas: &[Regla], out: &mut Vec<ElementoDisco>) {
    let mut hijos: Vec<_> = std::fs::read_dir(raiz.join(rel))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    hijos.sort();
    for n in hijos {
        let r = if rel.is_empty() {
            n
        } else {
            format!("{rel}/{n}")
        };
        let Some(e) = elemento(raiz, &r, reglas) else {
            continue;
        };
        let bajar = e.carpeta && !e.excluida;
        out.push(e);
        if bajar {
            recorrer(raiz, &r, reglas, out);
        }
    }
}

fn escribir(raiz: &Path, ruta: &str, datos: &[u8]) {
    let p = raiz.join(ruta);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, datos).unwrap();
}

/// Un JPEG de verdad (cabecera y relleno): multimedia, sin copia previa.
fn jpeg(n: usize, semilla: u8) -> Vec<u8> {
    let mut v = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0];
    v.extend((0..n).map(|i| (i as u8).wrapping_mul(31).wrapping_add(semilla)));
    v.extend([0xFF, 0xD9]);
    v
}

/// El disco de las pruebas: como el de la app, colocar no sustituye nunca.
struct DiscoStd<'a>(&'a Path);

impl Disco for DiscoStd<'_> {
    fn en_disco(&self, rel: &str) -> Option<EnDisco> {
        en_disco(&atmosphere_core::nombres::ruta_en_disco(self.0, rel))
    }

    fn colocar(&self, desde: &str, hacia: &str) -> Result<(), String> {
        let h = atmosphere_core::nombres::ruta_en_disco(self.0, hacia);
        if std::fs::symlink_metadata(&h).is_ok() {
            return Err("ya existe".into());
        }
        std::fs::rename(atmosphere_core::nombres::ruta_en_disco(self.0, desde), h)
            .map_err(|e| e.to_string())
    }
}

struct Caso {
    _dir: CarpetaDePrueba,
    raiz: PathBuf,
    interna: PathBuf,
    cola: Option<Cola>,
}

impl Caso {
    fn nuevo(nombre: &str, archivos: &[(&str, Vec<u8>)]) -> Self {
        let dir = CarpetaDePrueba::nueva(nombre).unwrap();
        let raiz = dir.ruta().join("Casa");
        std::fs::create_dir_all(&raiz).unwrap();
        for (r, d) in archivos {
            escribir(&raiz, r, d);
        }
        let reglas: Vec<Regla> = Vec::new();
        let c = espacio::crear(&NuevoEspacio {
            raiz: &raiz,
            nombre: "Casa",
            raiz_volumen: dir.ruta(),
            volumen_id: "v",
            raiz_fs_id: None,
            equipo: &EQUIPO,
            reglas: &reglas,
        })
        .unwrap();
        let mut el = Vec::new();
        recorrer(&raiz, "", &reglas, &mut el);
        let cola = Cola::abrir(&c.carpeta_interna, EQUIPO).unwrap();
        let (tx, rx) = mpsc::channel();
        tx.send(Ok(el)).unwrap();
        drop(tx);
        cola.alta_inicial(rx).unwrap();
        let caso = Self {
            _dir: dir,
            raiz,
            interna: c.carpeta_interna,
            cola: Some(cola),
        };
        caso.preparar();
        caso
    }

    fn cola(&self) -> &Cola {
        self.cola.as_ref().unwrap()
    }

    fn lector(&self) -> Lector {
        Lector::abrir(&self.interna).unwrap()
    }

    fn preparar(&self) {
        indexar::indexar(
            self.cola(),
            &self.raiz,
            Opciones::default(),
            &Progreso::default(),
            &AtomicBool::new(false),
            &AtomicBool::new(false),
        )
        .unwrap();
    }

    fn aplicar(&self, rutas: &[&str]) -> reconciliar::Grupo {
        let obs: Vec<Observado> = rutas
            .iter()
            .map(|r| Observado {
                ruta: (*r).to_string(),
                disco: en_disco(&self.raiz.join(r)),
            })
            .collect();
        let raiz = self.raiz.clone();
        let g = reconciliar::aplicar(self.cola(), &self.raiz, &obs, &mut |ruta, _| {
            let mut v = Vec::new();
            if let Some(e) = elemento(&raiz, ruta, &[]) {
                let bajar = e.carpeta;
                v.push(e);
                if bajar {
                    recorrer(&raiz, ruta, &[], &mut v);
                }
            }
            v
        })
        .unwrap();
        if g.hay_nuevos {
            self.preparar();
        }
        g
    }

    fn id(&self, ruta: &str) -> [u8; 16] {
        self.lector().id_de_ruta(ruta).unwrap().unwrap()
    }

    fn seq(&self) -> i64 {
        self.lector().resumen().unwrap().seq
    }

    fn versiones(&self, id: &[u8; 16]) -> i64 {
        self.lector()
            .conexion()
            .query_row(
                "SELECT count(*) FROM versions WHERE file_id = ?1",
                params![&id[..]],
                |f| f.get(0),
            )
            .unwrap()
    }

    fn storage(&self, id: &[u8; 16]) -> String {
        self.lector()
            .conexion()
            .query_row(
                "SELECT v.storage FROM entries e JOIN versions v ON v.version_id = e.current_version_id
                  WHERE e.file_id = ?1",
                params![&id[..]],
                |f| f.get(0),
            )
            .unwrap()
    }

    fn ultima(&self) -> (String, String) {
        self.lector()
            .conexion()
            .query_row(
                "SELECT action, target FROM log ORDER BY id DESC LIMIT 1",
                [],
                |f| Ok((f.get(0)?, f.get(1)?)),
            )
            .unwrap()
    }

    /// Lo que hace la app al enviar a la papelera, sin la papelera del sistema: enlaces de lo
    /// sin copia, quitar del disco y anotar.
    fn enviar(&self, rutas: &[&str]) -> i64 {
        let l = self.lector();
        let mut cuales = Vec::new();
        let mut enlazados = Vec::new();
        for r in rutas {
            let id = l.id_de_ruta(r).unwrap().unwrap();
            for s in papelera::sin_copia(l.conexion(), &id).unwrap() {
                let abs = self.raiz.join(&s.ruta);
                assert!(papelera::enlazar(&self.interna, &abs, &s), "{}", s.ruta);
                enlazados.push(s);
            }
            let abs = self.raiz.join(r);
            if abs.is_dir() {
                std::fs::remove_dir_all(abs).unwrap();
            } else {
                std::fs::remove_file(abs).unwrap();
            }
            cuales.push((id, (*r).to_string()));
        }
        drop(l);
        self.cola().enviar_a_papelera(cuales, enlazados).unwrap()
    }

    fn restaurar(&self, id: &[u8; 16]) -> Result<papelera::Restaurado, ErrorRestaurar> {
        papelera::restaurar(self.cola(), &self.raiz, id, &DiscoStd(&self.raiz))
    }

    fn papelera(&self) -> Vec<papelera::EnPapelera> {
        papelera::lista(self.lector().conexion()).unwrap()
    }

    fn registro_correcto(&self) {
        let l = self.lector();
        match atmosphere_core::registro::comprobar(l.conexion(), &l.datos().unwrap().space_id)
            .unwrap()
        {
            atmosphere_core::registro::Comprobacion::Correcta { .. } => {}
            otra => panic!("{otra:?}"),
        }
    }
}

/// HU-1.26: un texto con dos versiones se envía a la papelera desde la app y se restaura con
/// el mismo contenido y todo su historial; la vigilancia no repite nada.
#[test]
fn hu126_un_texto_vuelve_con_su_historial() {
    let c = Caso::nuevo(
        "papelera-texto",
        &[("notas/plan.txt", b"version 1\n".to_vec())],
    );
    paso(1, 6, "«notas/plan.txt» con una segunda versión");
    std::thread::sleep(std::time::Duration::from_millis(20));
    escribir(&c.raiz, "notas/plan.txt", b"version 2, mas larga\n");
    assert_eq!(c.aplicar(&["notas/plan.txt"]).resumen.versiones, 1);
    let id = c.id("notas/plan.txt");
    assert_eq!(c.versiones(&id), 2);
    paso(
        2,
        6,
        "Se envía a la papelera: una revisión y «borrar» en el registro",
    );
    let seq0 = c.seq();
    assert_eq!(c.enviar(&["notas/plan.txt"]), seq0 + 1);
    assert_eq!(c.ultima(), ("borrar".into(), "notas/plan.txt".into()));
    let p = c.papelera();
    assert_eq!(p.len(), 1);
    assert_eq!(
        (
            p[0].nombre.as_str(),
            p[0].ubicacion.as_str(),
            p[0].fuera,
            p[0].recuperables,
            p[0].tamano
        ),
        ("plan.txt", "notas", false, 1, 21)
    );
    assert!(c.lector().id_de_ruta("notas/plan.txt").unwrap().is_none());
    paso(
        3,
        6,
        "La vigilancia avisa de que ya no está: nada más que hacer",
    );
    let g = c.aplicar(&["notas/plan.txt"]);
    assert_eq!((g.resumen.borrados, g.resumen.seq), (0, None));
    paso(
        4,
        6,
        "Se restaura: mismo contenido, mismo archivo, mismas versiones",
    );
    let r = c.restaurar(&id).unwrap();
    assert_eq!(
        (r.ruta.as_str(), r.renombrado.as_deref(), r.archivos, r.seq),
        ("notas/plan.txt", None, 1, seq0 + 2)
    );
    assert_eq!(
        std::fs::read(c.raiz.join("notas/plan.txt")).unwrap(),
        b"version 2, mas larga\n"
    );
    assert_eq!(c.id("notas/plan.txt"), id);
    assert_eq!(c.versiones(&id), 2);
    assert_eq!(
        c.ultima(),
        ("restaurar".into(), "notas/plan.txt (de la papelera)".into())
    );
    assert!(c.papelera().is_empty());
    paso(5, 6, "La vigilancia lo ve: cuadra, sin versión ni revisión");
    let g = c.aplicar(&["notas/plan.txt"]);
    assert_eq!(
        (g.resumen.versiones, g.resumen.nuevos, g.resumen.seq),
        (0, 0, None)
    );
    paso(
        6,
        6,
        "El registro encadenado sigue correcto y no quedan temporales",
    );
    c.registro_correcto();
    assert!(!std::fs::read_dir(c.raiz.join("notas")).unwrap().any(|e| e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .contains(".atm-")));
}

/// PA-05: con el nombre ocupado se restaura como «(restaurado)», y «(restaurado 2)».
#[test]
fn pa05_nombre_ocupado() {
    let c = Caso::nuevo("papelera-ocupado", &[("informe.md", b"uno\n".to_vec())]);
    let id1 = c.id("informe.md");
    c.enviar(&["informe.md"]);
    paso(1, 4, "Otro «informe.md» en su sitio");
    escribir(&c.raiz, "informe.md", b"dos\n");
    assert_eq!(c.aplicar(&["informe.md"]).resumen.nuevos, 1);
    let id2 = c.id("informe.md");
    c.enviar(&["informe.md"]);
    escribir(&c.raiz, "INFORME.md", b"tres\n");
    assert_eq!(c.aplicar(&["INFORME.md"]).resumen.nuevos, 1);
    paso(2, 4, "Se restaura el primero: «informe (restaurado).md»");
    let r = c.restaurar(&id1).unwrap();
    assert_eq!(r.renombrado.as_deref(), Some("informe (restaurado).md"));
    assert_eq!(
        std::fs::read(c.raiz.join("informe (restaurado).md")).unwrap(),
        b"uno\n"
    );
    paso(3, 4, "Y el segundo: «informe (restaurado 2).md»");
    let r = c.restaurar(&id2).unwrap();
    assert_eq!(r.renombrado.as_deref(), Some("informe (restaurado 2).md"));
    assert_eq!(
        std::fs::read(c.raiz.join("informe (restaurado 2).md")).unwrap(),
        b"dos\n"
    );
    paso(4, 4, "Lo que ocupaba el sitio no se ha tocado");
    assert_eq!(std::fs::read(c.raiz.join("INFORME.md")).unwrap(), b"tres\n");
    assert_eq!(
        papelera::nombre_restaurado("Fotos.2026", true, 1),
        "Fotos.2026 (restaurado)"
    );
    assert_eq!(
        papelera::nombre_restaurado(".bashrc", false, 3),
        ".bashrc (restaurado 3)"
    );
    c.registro_correcto();
}

/// HU-1.28: una carpeta borrada en el Explorador es una sola entrada de la papelera; un
/// archivo suelto vuelve con solo las carpetas necesarias; la carpeta, con lo demás.
#[test]
fn hu128_carpeta_entera_y_un_archivo_suelto() {
    let mut archivos: Vec<(String, Vec<u8>)> = Vec::new();
    for i in 0..60 {
        archivos.push((
            format!("lote/a/f{i:02}.txt"),
            format!("archivo {i}\n").into_bytes(),
        ));
    }
    archivos.push(("lote/vacia/.keep".into(), b"k".to_vec()));
    let refs: Vec<(&str, Vec<u8>)> = archivos
        .iter()
        .map(|(a, b)| (a.as_str(), b.clone()))
        .collect();
    let c = Caso::nuevo("papelera-carpeta", &refs);
    let lote = c.id("lote");
    let f07 = c.id("lote/a/f07.txt");
    let f08 = c.id("lote/a/f08.txt");
    paso(
        1,
        6,
        "Se borra «lote» en el Explorador; la vigilancia avisa de todo",
    );
    std::fs::remove_dir_all(c.raiz.join("lote")).unwrap();
    let mut rutas: Vec<&str> = archivos.iter().map(|(a, _)| a.as_str()).collect();
    rutas.extend(["lote", "lote/a", "lote/vacia"]);
    let g = c.aplicar(&rutas);
    assert_eq!(g.resumen.borrados, 1, "una sola entrada: la carpeta");
    let p = c.papelera();
    assert_eq!(p.len(), 1);
    assert_eq!(
        (
            p[0].nombre.as_str(),
            p[0].carpeta,
            p[0].elementos,
            p[0].fuera
        ),
        ("lote", true, 63, true),
        "«a», «vacia», 60 archivos y «.keep»"
    );
    assert_eq!((p[0].recuperables, p[0].no_recuperables), (61, 0));
    assert_eq!(c.ultima().1, "lote (fuera de Atmosphere)");
    paso(
        2,
        6,
        "Se restaura un archivo suelto: vuelven «lote/a» y él, nada más",
    );
    let r = c.restaurar(&f07).unwrap();
    assert_eq!((r.ruta.as_str(), r.carpetas_creadas), ("lote/a/f07.txt", 2));
    let en_a: Vec<_> = std::fs::read_dir(c.raiz.join("lote/a")).unwrap().collect();
    assert_eq!(en_a.len(), 1);
    assert!(!c.raiz.join("lote/vacia").exists());
    assert_eq!(
        std::fs::read(c.raiz.join("lote/a/f07.txt")).unwrap(),
        b"archivo 7\n"
    );
    assert_eq!(c.id("lote/a/f07.txt"), f07);
    assert_ne!(c.id("lote"), lote, "es una carpeta nueva");
    let p = c.papelera();
    assert_eq!(
        (p.len(), p[0].elementos),
        (1, 62),
        "la borrada sigue, sin él"
    );
    paso(3, 6, "Otro suelto usa las carpetas ya recreadas");
    let r = c.restaurar(&f08).unwrap();
    assert_eq!(r.carpetas_creadas, 0);
    assert_eq!(std::fs::read_dir(c.raiz.join("lote/a")).unwrap().count(), 2);
    paso(
        4,
        6,
        "La carpeta entera: su sitio está ocupado → «lote (restaurado)»",
    );
    let r = c.restaurar(&lote).unwrap();
    assert_eq!(r.renombrado.as_deref(), Some("lote (restaurado)"));
    assert_eq!(r.archivos, 59);
    let n = std::fs::read_dir(c.raiz.join("lote (restaurado)/a"))
        .unwrap()
        .count();
    assert_eq!(n, 58);
    assert!(c.raiz.join("lote (restaurado)/vacia/.keep").is_file());
    assert_eq!(
        std::fs::read(c.raiz.join("lote (restaurado)/a/f59.txt")).unwrap(),
        b"archivo 59\n"
    );
    paso(5, 6, "Todo cuadra con el disco y la papelera queda vacía");
    assert!(c.papelera().is_empty());
    let mut el = Vec::new();
    recorrer(&c.raiz, "", &[], &mut el);
    assert!(reconciliar::comparar_con_disco(c.lector().conexion(), &el)
        .unwrap()
        .is_empty());
    let r = c.lector().resumen().unwrap();
    assert_eq!(r.archivos, 61);
    paso(6, 6, "Registro correcto");
    c.registro_correcto();
}

/// HU-1.27 y A-15: una foto borrada en el Explorador no se puede recuperar; en una carpeta
/// con textos, al restaurarla vuelven los textos y la foto sigue en la papelera.
#[test]
fn hu127_lo_borrado_fuera_sin_copia() {
    let c = Caso::nuevo(
        "papelera-fuera",
        &[
            ("viaje.jpg", jpeg(4000, 1)),
            ("album/foto.jpg", jpeg(3000, 2)),
            ("album/pie.txt", b"pie de foto\n".to_vec()),
        ],
    );
    let viaje = c.id("viaje.jpg");
    assert_eq!(c.storage(&viaje), "none");
    paso(
        1,
        5,
        "«viaje.jpg» se borra en el Explorador: a la papelera, sin copia (A-15)",
    );
    std::fs::remove_file(c.raiz.join("viaje.jpg")).unwrap();
    let g = c.aplicar(&["viaje.jpg"]);
    assert_eq!(g.resumen.borrados, 1);
    assert_eq!(g.resumen.sin_recuperar.len(), 1);
    assert_eq!(
        (
            g.resumen.sin_recuperar[0].ruta.as_str(),
            g.resumen.sin_recuperar[0].archivos
        ),
        ("viaje.jpg", 1)
    );
    assert_eq!(c.ultima().1, "viaje.jpg (fuera de Atmosphere, sin copia)");
    let p = c.papelera();
    assert_eq!((p[0].recuperables, p[0].no_recuperables), (0, 1));
    assert!(!p[0].restaurable());
    paso(2, 5, "Restaurarla no se puede");
    assert_eq!(c.restaurar(&viaje), Err(ErrorRestaurar::NoRecuperable));
    paso(3, 5, "«album» (foto y texto) se borra en el Explorador");
    std::fs::remove_dir_all(c.raiz.join("album")).unwrap();
    let g = c.aplicar(&["album", "album/foto.jpg", "album/pie.txt"]);
    assert_eq!(g.resumen.borrados, 1);
    assert_eq!(g.resumen.sin_recuperar[0].archivos, 1);
    let album = c.id_borrado("album");
    paso(
        4,
        5,
        "Se restaura: vuelve con el texto; la foto sigue en la papelera",
    );
    let r = c.restaurar(&album).unwrap();
    assert_eq!((r.archivos, r.no_recuperables), (1, 1));
    assert_eq!(
        std::fs::read(c.raiz.join("album/pie.txt")).unwrap(),
        b"pie de foto\n"
    );
    assert!(!c.raiz.join("album/foto.jpg").exists());
    assert_eq!(c.ultima().1, "album (de la papelera, 1 sin copia)");
    let p = c.papelera();
    let nombres: Vec<&str> = p.iter().map(|x| x.nombre.as_str()).collect();
    assert_eq!(nombres.len(), 2);
    assert!(nombres.contains(&"foto.jpg") && nombres.contains(&"viaje.jpg"));
    let foto = p.iter().find(|x| x.nombre == "foto.jpg").unwrap();
    assert_eq!((foto.ubicacion.as_str(), foto.fuera), ("album", true));
    paso(5, 5, "Lo vivo cuadra con el disco");
    let mut el = Vec::new();
    recorrer(&c.raiz, "", &[], &mut el);
    assert!(reconciliar::comparar_con_disco(c.lector().conexion(), &el)
        .unwrap()
        .is_empty());
    c.registro_correcto();
}

impl Caso {
    fn id_borrado(&self, nombre: &str) -> [u8; 16] {
        let v: Vec<u8> = self
            .lector()
            .conexion()
            .query_row(
                "SELECT file_id FROM entries WHERE name = ?1 AND deleted = 1",
                params![nombre],
                |f| f.get(0),
            )
            .unwrap();
        v.try_into().unwrap()
    }
}

/// HU-1.26: una foto de 20 MB enviada a la papelera desde la app se recupera idéntica (lleva
/// un enlace en `whole\`); al restaurarla vuelve a ser un multimedia sin copia y el enlace
/// sobra. Lo que solo usa la papelera cuenta en su cifra, no en la del historial.
#[test]
fn hu126_una_foto_desde_la_app_se_recupera() {
    let foto = jpeg(20 * 1024 * 1024, 7);
    let c = Caso::nuevo("papelera-foto", &[("fotos/playa.jpg", foto.clone())]);
    let id = c.id("fotos/playa.jpg");
    assert_eq!(c.storage(&id), "none");
    let antes = c.lector().ocupacion().unwrap();
    assert_eq!(antes.papelera, 0);
    paso(
        1,
        4,
        "Se envía a la papelera desde la app: enlace en whole\\, storage whole",
    );
    c.enviar(&["fotos/playa.jpg"]);
    assert_eq!(c.storage(&id), "whole");
    let o = c.lector().ocupacion().unwrap();
    assert_eq!(o.papelera, foto.len() as u64);
    assert_eq!(o.historial, antes.historial);
    let p = c.papelera();
    assert_eq!((p[0].recuperables, p[0].tamano), (1, foto.len() as u64));
    paso(2, 4, "Se restaura idéntica");
    c.restaurar(&id).unwrap();
    assert_eq!(std::fs::read(c.raiz.join("fotos/playa.jpg")).unwrap(), foto);
    paso(
        3,
        4,
        "Vuelve a ser un multimedia sin copia, y el enlace se ha quitado",
    );
    assert_eq!(c.storage(&id), "none");
    let whole: usize = std::fs::read_dir(c.interna.join("whole"))
        .map(|d| d.count())
        .unwrap_or(0);
    assert_eq!(whole, 0);
    assert_eq!(c.lector().ocupacion().unwrap().papelera, 0);
    paso(4, 4, "La vigilancia no ve cambios");
    let g = c.aplicar(&["fotos/playa.jpg"]);
    assert_eq!((g.resumen.versiones, g.resumen.seq), (0, None));
    c.registro_correcto();
}

/// Si la app se cierra con lo restaurado anotado y sin colocar, al abrir la cola se coloca.
#[test]
fn una_restauracion_cortada_se_termina_al_abrir() {
    let mut c = Caso::nuevo(
        "papelera-corte",
        &[("docs/a.txt", b"contenido a\n".to_vec())],
    );
    let id = c.id("docs/a.txt");
    c.enviar(&["docs"]);
    let docs = c.id_borrado("docs");
    paso(
        1,
        3,
        "Preparada y anotada; la app «se cierra» antes de colocarla",
    );
    let p = papelera::preparar(c.cola(), &c.raiz, &docs, &DiscoStd(&c.raiz)).unwrap();
    assert_eq!(p.resultado.ruta, "docs");
    assert!(!c.raiz.join("docs").exists());
    let temporales = std::fs::read_dir(&c.raiz)
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .starts_with(papelera::PREFIJO_TEMPORAL)
        })
        .count();
    assert_eq!(temporales, 1);
    drop(c.cola.take());
    paso(2, 3, "Al abrir la cola se coloca y se cierra la intención");
    c.cola = Some(Cola::abrir(&c.interna, EQUIPO).unwrap());
    assert_eq!(
        std::fs::read(c.raiz.join("docs/a.txt")).unwrap(),
        b"contenido a\n"
    );
    assert_eq!(c.id("docs/a.txt"), id);
    let intenciones: i64 = c
        .lector()
        .conexion()
        .query_row("SELECT count(*) FROM intents", [], |f| f.get(0))
        .unwrap();
    assert_eq!(intenciones, 0);
    paso(3, 3, "Sin temporales y todo cuadra");
    assert!(!std::fs::read_dir(&c.raiz).unwrap().any(|e| e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .contains(".atm-")));
    let mut el = Vec::new();
    recorrer(&c.raiz, "", &[], &mut el);
    assert!(reconciliar::comparar_con_disco(c.lector().conexion(), &el)
        .unwrap()
        .is_empty());
}

/// Algo borrado fuera que vuelve a aparecer con su identificador (sacado de la papelera del
/// sistema, o movido de vuelta) sale de la papelera con su historial.
#[test]
fn lo_que_vuelve_de_la_papelera_del_sistema_sale_de_la_de_atmosphere() {
    let c = Caso::nuevo(
        "papelera-vuelve",
        &[("carta.txt", b"querida...\n".to_vec())],
    );
    let id = c.id("carta.txt");
    let fuera = c.raiz.parent().unwrap().join("fuera-carta.txt");
    paso(
        1,
        2,
        "Se saca de la carpeta (como al enviarla a la papelera del sistema)",
    );
    std::fs::rename(c.raiz.join("carta.txt"), &fuera).unwrap();
    assert_eq!(c.aplicar(&["carta.txt"]).resumen.borrados, 1);
    assert_eq!(c.papelera().len(), 1);
    paso(
        2,
        2,
        "Vuelve a su sitio: sale de la papelera, mismo archivo",
    );
    std::fs::rename(&fuera, c.raiz.join("carta.txt")).unwrap();
    let g = c.aplicar(&["carta.txt"]);
    assert_eq!((g.resumen.movidos, g.resumen.nuevos), (1, 0));
    assert_eq!(c.id("carta.txt"), id);
    assert!(c.papelera().is_empty());
    assert_eq!(
        c.ultima(),
        ("restaurar".into(), "carta.txt (de la papelera)".into())
    );
    c.registro_correcto();
}
