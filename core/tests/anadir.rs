//! Añadir desde la app (set M de la fase 1: HU-1.29, HU-1.30, HU-1.31; `D-87`), con bases,
//! almacén y archivos de verdad. La batería `app/tests/fase1_set_m.rs` lo prueba con la app
//! entera y la papelera del sistema.

#![allow(clippy::unwrap_used)]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;

use atmosphere_core::anadir::{
    self, Analisis, ErrorCopia, Paso, Recogido, Respuesta, Sustitucion, TipoChoque,
};
use atmosphere_core::cola::{Cola, ElementoDisco, Sustituido};
use atmosphere_core::espacio::{self, Lector, NuevoEspacio};
use atmosphere_core::indexar::{self, Opciones, Pendiente, Progreso};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_core::reconciliar::EnDisco;
use atmosphere_core::reglas::{self, Politica, Regla};

const EQUIPO: [u8; 32] = [9u8; 32];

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

struct Caso {
    dir: CarpetaDePrueba,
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
            dir,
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

    fn id(&self, ruta: &str) -> [u8; 16] {
        self.lector().id_de_ruta(ruta).unwrap().unwrap()
    }

    /// Un original fuera de la carpeta compartida.
    fn fuera(&self, rel: &str, datos: &[u8]) -> PathBuf {
        escribir(&self.dir.ruta().join("fuera"), rel, datos);
        self.dir.ruta().join("fuera").join(rel)
    }

    fn recoger(&self, base: &str, fuentes: &[PathBuf]) -> Result<Recogido, String> {
        anadir::recoger(
            &self.lector(),
            &self.raiz,
            &self.interna,
            base,
            fuentes,
            &HashMap::new(),
            &|| false,
        )
    }

    fn analizar(&self, base: &str, fuentes: &[PathBuf]) -> (Recogido, Analisis) {
        let r = self.recoger(base, fuentes).unwrap();
        let a = anadir::analizar(&self.lector(), &self.raiz, &r, &|| false).unwrap();
        (r, a)
    }
}

#[test]
fn hu129_recoge_una_carpeta_corrige_nombres_y_dice_lo_que_no_entra() {
    let c = Caso::nuevo("anadir-recoger", &[("Viaje/ya.txt", b"ya".to_vec())]);
    c.fuera("Viaje/ya.txt", b"ya");
    c.fuera("Viaje/sub/dos.txt", b"dos");
    c.fuera("Viaje/Thumbs.db", b"x");
    let v = c.dir.ruta().join("fuera/Viaje");
    std::fs::write(
        atmosphere_core::nombres::ruta_en_disco(&v, "CON.txt"),
        b"con",
    )
    .unwrap();
    let (r, a) = c.analizar("", &[v]);
    let destinos: Vec<(&str, bool)> = r
        .elementos
        .iter()
        .map(|e| (e.destino.as_str(), e.ya_esta))
        .collect();
    assert_eq!(
        destinos,
        [
            ("Viaje", true),
            ("Viaje/CON_.txt", false),
            ("Viaje/sub", false),
            ("Viaje/sub/dos.txt", false),
            ("Viaje/ya.txt", false),
        ]
    );
    assert_eq!(r.corregidos.len(), 1);
    assert_eq!(r.omitidos[0].0, "Viaje/Thumbs.db");
    assert_eq!((a.iguales.as_slice(), a.choques.len()), (&[4usize][..], 0));
    assert_eq!(
        anadir::resolver(&r, &a, &[]).unwrap(),
        [
            Paso::Nuevo {
                elemento: 1,
                destino: "Viaje/CON_.txt".into()
            },
            Paso::Carpeta {
                destino: "Viaje/sub".into()
            },
            Paso::Nuevo {
                elemento: 3,
                destino: "Viaje/sub/dos.txt".into()
            },
        ]
    );
    assert_eq!(
        anadir::bytes_de(&r, &anadir::resolver(&r, &a, &[]).unwrap()),
        6
    );
    // Dentro de sí misma, no; los datos internos, tampoco.
    assert!(c.recoger("Viaje", std::slice::from_ref(&c.raiz)).is_err());
    assert!(c.recoger("", std::slice::from_ref(&c.interna)).is_err());
}

#[test]
fn hu129_un_archivo_y_una_carpeta_con_el_mismo_nombre_no_se_mezclan() {
    let c = Caso::nuevo("anadir-mezcla", &[("cosa", b"archivo".to_vec())]);
    c.fuera("cosa/dentro.txt", b"x");
    let r = c.recoger("", &[c.dir.ruta().join("fuera/cosa")]).unwrap();
    assert_eq!(r.elementos[0].destino, "cosa (2)");
    assert_eq!(r.elementos[1].destino, "cosa (2)/dentro.txt");
}

#[test]
fn hu130_y_hu131_los_choques_y_sus_respuestas() {
    let (f1, f2) = (jpeg(5_000, 1), jpeg(5_000, 2));
    let c = Caso::nuevo(
        "anadir-choques",
        &[
            ("a.jpg", f1.clone()),
            ("sub/b.jpg", f2.clone()),
            ("n.txt", b"uno".to_vec()),
        ],
    );
    let fuentes = [
        c.fuera("1/a.jpg", &jpeg(5_000, 3)),
        c.fuera("1/n.txt", b"dos"),
        c.fuera("1/c.jpg", &f2),
        c.fuera("1/d.jpg", &f2),
        c.fuera("1/copia.txt", b"uno"),
    ];
    let (r, a) = c.analizar("", &fuentes);
    let tipos: Vec<TipoChoque> = a.choques.iter().map(|x| x.tipo).collect();
    assert_eq!(
        tipos,
        [
            TipoChoque::Nombre {
                sustituir: Some(Sustitucion::Papelera)
            },
            TipoChoque::Nombre {
                sustituir: Some(Sustitucion::Version)
            },
            TipoChoque::Contenido { renombrable: true },
            // El mismo archivo ya lo pide «c.jpg»: no se renombra dos veces.
            TipoChoque::Contenido { renombrable: false },
        ],
        "un texto repetido con otro nombre no se pregunta"
    );
    assert_eq!(a.choques[0].propuesta, "a (2).jpg");
    use Respuesta::{Conservar, Omitir, Renombrar, Sustituir};
    assert!(anadir::resolver(&r, &a, &[]).is_err());
    assert!(anadir::resolver(&r, &a, &[Renombrar, Omitir, Omitir, Omitir]).is_err());
    assert!(anadir::resolver(&r, &a, &[Omitir, Omitir, Omitir, Renombrar]).is_err());
    let p = anadir::resolver(&r, &a, &[Conservar, Sustituir, Renombrar, Omitir]).unwrap();
    assert_eq!(
        p,
        [
            Paso::Nuevo {
                elemento: 0,
                destino: "a (2).jpg".into()
            },
            Paso::Sustituir {
                elemento: 1,
                file_id: c.id("n.txt"),
                destino: "n.txt".into(),
                como: Sustitucion::Version
            },
            Paso::Renombrar {
                elemento: 2,
                file_id: c.id("sub/b.jpg"),
                nombre: "c.jpg".into()
            },
            Paso::Nuevo {
                elemento: 4,
                destino: "copia.txt".into()
            },
        ]
    );
    // La misma foto con el mismo nombre: nada.
    let (_, a) = c.analizar("", &[c.fuera("2/a.jpg", &f1)]);
    assert_eq!((a.iguales.len(), a.choques.len()), (1, 0));
}

#[test]
fn hu129_copiar_conserva_la_fecha_y_si_falla_no_deja_nada() {
    let c = Caso::nuevo("anadir-copiar", &[("x.txt", b"x".to_vec())]);
    let f = c.fuera("g.bin", &vec![7u8; 3 << 20]);
    let fecha = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_500_000_000);
    std::fs::File::options()
        .write(true)
        .open(&f)
        .unwrap()
        .set_modified(fecha)
        .unwrap();
    let r = c.recoger("", std::slice::from_ref(&f)).unwrap();
    let mut n = 0;
    let k = anadir::copiar(&c.raiz, "", &r.elementos[0], &mut |b| {
        n += b;
        true
    })
    .unwrap();
    assert_eq!(n, 3 << 20);
    assert_eq!(
        k.huella,
        *blake3::hash(&std::fs::read(&f).unwrap()).as_bytes()
    );
    let m = std::fs::metadata(&k.temporal).unwrap();
    assert_eq!((m.len(), m.modified().unwrap()), (3 << 20, fecha));
    // El arranque lo reconoce como suyo si se queda (HU-1.43).
    assert_eq!(
        atmosphere_core::temporales::de_la_app(&k.rel),
        Some(std::process::id())
    );
    std::fs::remove_file(&k.temporal).unwrap();
    let e = anadir::copiar(&c.raiz, "", &r.elementos[0], &mut |_| false).unwrap_err();
    assert!(matches!(e, ErrorCopia::Cancelada));
    std::fs::write(&f, b"otra cosa").unwrap();
    let e = anadir::copiar(&c.raiz, "", &r.elementos[0], &mut |_| true).unwrap_err();
    assert!(matches!(e, ErrorCopia::Cambio));
    let quedan: Vec<_> = std::fs::read_dir(&c.raiz)
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(quedan, ["x.txt"]);
}

#[test]
fn d87_sustituir_un_texto_es_una_version_nueva_y_no_pierde_lo_que_no_se_habia_guardado() {
    let c = Caso::nuevo("anadir-version", &[("n.txt", b"uno".to_vec())]);
    let id = c.id("n.txt");
    let sustituir = |datos: &[u8]| {
        let f = c.fuera("n.txt", datos);
        let r = c.recoger("", &[f]).unwrap();
        let k = anadir::copiar(&c.raiz, "", &r.elementos[0], &mut |_| true).unwrap();
        let l = c.lector();
        let (param, umbral) = indexar::parametros(l.conexion()).unwrap();
        let mut z = atmosphere_core::almacen::compresor(&param).unwrap();
        let hecho = indexar::procesar(
            &Pendiente {
                file_id: id,
                version_id: 0,
                ruta: k.temporal.clone(),
                nombre: "n.txt".into(),
                tamano: datos.len() as u64,
                sin_historial: false,
            },
            &param,
            umbral,
            &mut z,
        );
        let fs = en_disco(&k.temporal).and_then(|d| d.fs_id);
        let s = c
            .cola()
            .sustituir_version(id, &c.raiz, &k.temporal, hecho, fs)
            .unwrap();
        assert!(!k.temporal.exists(), "el temporal se usa o se borra");
        s
    };
    assert_eq!(sustituir(b"dos y algo"), Sustituido::Hecho);
    assert_eq!(std::fs::read(c.raiz.join("n.txt")).unwrap(), b"dos y algo");
    let v = c.lector().versiones(&id).unwrap();
    assert_eq!(v.len(), 2);
    assert!(v.iter().all(|v| v.conservada));
    assert_eq!(v.iter().find(|v| v.actual).unwrap().origen, "interfaz");
    let (accion, ruta): (String, String) = c
        .lector()
        .conexion()
        .query_row(
            "SELECT action, target FROM log ORDER BY id DESC LIMIT 1",
            [],
            |f| Ok((f.get(0)?, f.get(1)?)),
        )
        .unwrap();
    assert_eq!(
        (accion.as_str(), ruta.as_str()),
        ("nueva_version", "n.txt (desde Atmosphere)")
    );
    // Cambiado fuera y sin guardar: no se toca y se dice.
    std::fs::write(c.raiz.join("n.txt"), b"cambiado fuera de la app").unwrap();
    assert_eq!(sustituir(b"tres"), Sustituido::CambioEnDisco);
    assert_eq!(
        std::fs::read(c.raiz.join("n.txt")).unwrap(),
        b"cambiado fuera de la app"
    );
    assert_eq!(std::fs::read_dir(&c.raiz).unwrap().count(), 1);
}
