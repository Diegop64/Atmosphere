//! Convertir lo que cambia en el disco en versiones (HU-1.12, HU-1.13; set E de la fase 1),
//! con bases, almacén y archivos de verdad. La vigilancia la pone la app: aquí se le pasan
//! las rutas a mano, como las entregaría tras la ventana de estabilidad.

#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::time::Duration;

use atmosphere_core::almacen::Almacen;
use atmosphere_core::cola::{Cola, ElementoDisco};
use atmosphere_core::db::rusqlite::params;
use atmosphere_core::espacio::{self, Lector, NuevoEspacio};
use atmosphere_core::indexar::{self, Opciones, Progreso};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_core::reconciliar::{self, EnDisco, Observado};
use atmosphere_core::reglas::{self, Origen, Politica, Regla};

const EQUIPO: [u8; 32] = [7u8; 32];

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

/// El número de archivo de NTFS, como el que da `platform::carpetas` a la app: sin él no se
/// reconoce un archivo movido (HU-1.22). El `std` estable no lo da en Windows.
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

/// Recorre como `platform::carpetas::recorrer_con`: lo ignorado va marcado y sin contenido.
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

struct Caso {
    _dir: CarpetaDePrueba,
    raiz: PathBuf,
    interna: PathBuf,
    cola: Option<Cola>,
}

impl Caso {
    fn cola(&self) -> &Cola {
        self.cola.as_ref().unwrap()
    }

    /// Lo que haría la app con un grupo de rutas.
    fn aplicar(&self, rutas: &[&str]) -> reconciliar::Grupo {
        let obs: Vec<Observado> = rutas
            .iter()
            .map(|r| Observado {
                ruta: (*r).to_string(),
                disco: en_disco(&self.raiz.join(r)),
            })
            .collect();
        self.aplicar_vistos(&obs, &|r| r.to_string())
    }

    /// Como en Windows y macOS: abrir `aviso` encuentra el archivo aunque en el disco se llame
    /// `disco` (solo cambian las mayúsculas).
    fn aplicar_sin_mayusculas(&self, avisos: &[(&str, &str)]) -> reconciliar::Grupo {
        let obs: Vec<Observado> = avisos
            .iter()
            .map(|(aviso, disco)| Observado {
                ruta: (*aviso).to_string(),
                disco: en_disco(&self.raiz.join(disco)),
            })
            .collect();
        assert!(obs.iter().all(|o| o.disco.is_some()));
        self.aplicar_vistos(&obs, &|r| {
            let real = avisos.iter().find(|(aviso, _)| *aviso == r);
            real.map_or(r, |(_, disco)| disco).to_string()
        })
    }

    /// `abre` dice qué archivo del disco encuentra el sistema al abrir una ruta.
    fn aplicar_vistos(
        &self,
        obs: &[Observado],
        abre: &dyn Fn(&str) -> String,
    ) -> reconciliar::Grupo {
        let reglas = Lector::abrir(&self.interna).unwrap().reglas().unwrap();
        let raiz = self.raiz.clone();
        let g = reconciliar::aplicar(self.cola(), &self.raiz, obs, &mut |ruta, _| {
            let mut v = Vec::new();
            if let Some(mut e) = elemento(&raiz, &abre(ruta), &reglas) {
                e.ruta = ruta.to_string();
                let bajar = e.carpeta && !e.excluida;
                v.push(e);
                if bajar {
                    recorrer(&raiz, ruta, &reglas, &mut v);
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

    /// Versiones de un archivo: (número, huella, storage, origen).
    fn versiones(&self, nombre: &str) -> Vec<(i64, Option<Vec<u8>>, String, String)> {
        let l = Lector::abrir(&self.interna).unwrap();
        let mut st = l
            .conexion()
            .prepare(
                "SELECT v.version_no, v.content_hash, v.storage, v.origin FROM versions v
                   JOIN entries e ON e.file_id = v.file_id
                  WHERE e.name = ?1 ORDER BY v.version_no",
            )
            .unwrap();
        st.query_map(params![nombre], |f| {
            Ok((f.get(0)?, f.get(1)?, f.get(2)?, f.get(3)?))
        })
        .unwrap()
        .map(Result::unwrap)
        .collect()
    }

    fn seq(&self) -> i64 {
        Lector::abrir(&self.interna).unwrap().resumen().unwrap().seq
    }

    fn estado(&self, nombre: &str) -> String {
        Lector::abrir(&self.interna)
            .unwrap()
            .conexion()
            .query_row(
                "SELECT d.status FROM disk_state d JOIN entries e ON e.file_id = d.file_id
                  WHERE e.name = ?1",
                params![nombre],
                |f| f.get(0),
            )
            .unwrap()
    }

    /// Reconstruye un contenido del almacén (con la cola cerrada).
    fn contenido(&mut self, huella: &[u8]) -> Vec<u8> {
        self.cola.take();
        let (mut alm, _) = Almacen::abrir_espacio(&self.interna).unwrap();
        let mut v = Vec::new();
        alm.reconstruir(&huella.try_into().unwrap(), &mut v)
            .unwrap();
        drop(alm);
        self.cola = Some(Cola::abrir(&self.interna, EQUIPO).unwrap());
        v
    }
}

fn preparar(nombre: &str, reglas: &[Regla]) -> Caso {
    let dir = CarpetaDePrueba::nueva(nombre).unwrap();
    let raiz = dir.ruta().join("Notas");
    escribir(&raiz, "nota.txt", b"version 1\n");
    escribir(
        &raiz,
        "informe.docx",
        &[0x50, 0x4B, 3, 4, 0, 0, 1, 2, 3, 9, 9, 9],
    );
    escribir(&raiz, "proyecto/.git/HEAD", b"ref: refs/heads/main\n");
    escribir(&raiz, "proyecto/node_modules/a.js", b"x");
    escribir(&raiz, "sub/otra.txt", b"otra\n");
    let c = espacio::crear(&NuevoEspacio {
        raiz: &raiz,
        nombre: "Notas",
        raiz_volumen: dir.ruta(),
        volumen_id: "v",
        raiz_fs_id: None,
        equipo: &EQUIPO,
        reglas,
    })
    .unwrap();
    let mut el = Vec::new();
    recorrer(&raiz, "", reglas, &mut el);
    let cola = Cola::abrir(&c.carpeta_interna, EQUIPO).unwrap();
    let (tx, rx) = mpsc::channel();
    tx.send(Ok(el)).unwrap();
    drop(tx);
    cola.alta_inicial(rx).unwrap();
    let caso = Caso {
        _dir: dir,
        raiz,
        interna: c.carpeta_interna,
        cola: Some(cola),
    };
    caso.preparar();
    caso
}

fn plantilla() -> Vec<Regla> {
    let mut r = reglas::plantilla();
    r.push(Regla::nueva("*.log", Politica::Excluir, Origen::Usuario));
    r
}

/// Las fechas de NTFS y ext4 tienen precisión de sobra, pero en algunos sistemas de archivos
/// dos escrituras seguidas pueden tener la misma: se espera un poco entre guardados.
fn pausa() {
    std::thread::sleep(Duration::from_millis(20));
}

/// HU-1.12: cada guardado con cambios es una versión de origen «disco», con su contenido.
#[test]
fn hu112_cada_guardado_con_cambios_es_una_version() {
    let mut c = preparar("reconciliar-guardados", &plantilla());
    let seq0 = c.seq();
    for i in 2..=10 {
        pausa();
        escribir(&c.raiz, "nota.txt", format!("version {i}\n").as_bytes());
        let g = c.aplicar(&["nota.txt"]);
        assert_eq!(g.resumen.versiones, 1, "guardado {i}");
        assert_eq!(g.resumen.seq, Some(seq0 + i64::from(i) - 1));
    }
    let v = c.versiones("nota.txt");
    assert_eq!(v.len(), 10);
    assert!(v[1..].iter().all(|x| x.3 == "disco" && x.2 == "chunks"));
    for (i, x) in v.iter().enumerate() {
        let dentro = c.contenido(x.1.as_ref().unwrap());
        assert_eq!(dentro, format!("version {}\n", i + 1).into_bytes());
    }
    assert_eq!(c.estado("nota.txt"), "ok");
    // Lo mismo otra vez, sin tocar: nada.
    let g = c.aplicar(&["nota.txt"]);
    assert_eq!(g.resumen, Default::default());
}

/// HU-1.13: guardar sin cambios no crea versión; volver al contenido de antes, sí (dos).
#[test]
fn hu113_sin_cambios_no_hay_version() {
    let c = preparar("reconciliar-sin-cambios", &plantilla());
    let seq0 = c.seq();
    // Guardar con el mismo contenido (cambia la fecha).
    pausa();
    escribir(&c.raiz, "nota.txt", b"version 1\n");
    let g = c.aplicar(&["nota.txt"]);
    assert_eq!(
        (g.resumen.versiones, g.resumen.sin_cambios, g.resumen.seq),
        (0, 1, None)
    );
    assert_eq!(c.versiones("nota.txt").len(), 1);
    assert_eq!(c.seq(), seq0);
    // Copiar el archivo sobre sí mismo (otro archivo con el mismo contenido encima).
    std::fs::copy(c.raiz.join("nota.txt"), c.raiz.join("copia.tmp")).unwrap();
    std::fs::rename(c.raiz.join("copia.tmp"), c.raiz.join("nota.txt")).unwrap();
    let g = c.aplicar(&["nota.txt"]);
    assert_eq!(g.resumen.versiones, 0);
    // Cambiar y volver a dejarlo como estaba: dos versiones, la última igual a la primera.
    pausa();
    escribir(&c.raiz, "nota.txt", b"otra cosa\n");
    c.aplicar(&["nota.txt"]);
    pausa();
    escribir(&c.raiz, "nota.txt", b"version 1\n");
    c.aplicar(&["nota.txt"]);
    let v = c.versiones("nota.txt");
    assert_eq!(v.len(), 3);
    assert_eq!(v[2].1, v[0].1);
    assert_ne!(v[1].1, v[0].1);
    assert_eq!(c.seq(), seq0 + 2);
}

/// Guardado «seguro» como el de Word: temporal, quitar el original y renombrar. Es el mismo
/// archivo con una versión más, y la anterior se conserva (el enlace de `whole\` apunta al
/// archivo viejo).
#[test]
fn hu112_guardado_seguro_tipo_word_conserva_el_historial() {
    let c = preparar("reconciliar-word", &plantilla());
    let id: Vec<u8> = Lector::abrir(&c.interna)
        .unwrap()
        .conexion()
        .query_row(
            "SELECT file_id FROM entries WHERE name = 'informe.docx'",
            [],
            |f| f.get(0),
        )
        .unwrap();
    let v1 = c.versiones("informe.docx");
    assert_eq!(v1[0].2, "whole");
    // Word: escribe ~WRD0000.tmp, renombra el original a ~WRL0001.tmp, el nuevo a su nombre
    // y borra el viejo.
    pausa();
    let nuevo = [0x50, 0x4B, 3, 4, 0, 0, 7, 7, 7, 7, 1];
    std::fs::write(c.raiz.join("~WRD0000.tmp"), nuevo).unwrap();
    std::fs::rename(c.raiz.join("informe.docx"), c.raiz.join("~WRL0001.tmp")).unwrap();
    std::fs::rename(c.raiz.join("~WRD0000.tmp"), c.raiz.join("informe.docx")).unwrap();
    std::fs::remove_file(c.raiz.join("~WRL0001.tmp")).unwrap();
    let g = c.aplicar(&["~WRD0000.tmp", "~WRL0001.tmp", "informe.docx"]);
    assert_eq!(
        (g.resumen.versiones, g.resumen.nuevos, g.resumen.ausentes),
        (1, 0, 0)
    );
    let v = c.versiones("informe.docx");
    assert_eq!(v.len(), 2);
    assert_eq!((v[0].2.as_str(), v[1].2.as_str()), ("whole", "whole"));
    // La versión 1 sigue en `whole\` con su contenido.
    let viejo = c.interna.join("whole").join(atmosphere_core::almacen::hex(
        &v[0].1.clone().unwrap().try_into().unwrap(),
    ));
    assert_eq!(
        std::fs::read(viejo).unwrap(),
        [0x50, 0x4B, 3, 4, 0, 0, 1, 2, 3, 9, 9, 9]
    );
    let mismo: Vec<u8> = Lector::abrir(&c.interna)
        .unwrap()
        .conexion()
        .query_row(
            "SELECT file_id FROM entries WHERE name = 'informe.docx'",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(mismo, id, "el mismo archivo");
}

/// Un documento que un programa reescribe en el mismo archivo se lleva la versión anterior
/// (compartía el contenido con su enlace en `whole\`): queda como contenido no conservado.
#[test]
fn documento_sobrescrito_en_su_sitio_no_finge_conservar() {
    let c = preparar("reconciliar-en-su-sitio", &plantilla());
    pausa();
    // Abrir y escribir encima, sin archivo nuevo.
    std::fs::write(c.raiz.join("informe.docx"), [0x50, 0x4B, 3, 4, 1, 1, 1]).unwrap();
    let g = c.aplicar(&["informe.docx"]);
    assert_eq!((g.resumen.versiones, g.resumen.no_conservadas), (1, 1));
    let v = c.versiones("informe.docx");
    assert_eq!((v[0].2.as_str(), v[1].2.as_str()), ("none", "whole"));
    let viejo = c.interna.join("whole").join(atmosphere_core::almacen::hex(
        &v[0].1.clone().unwrap().try_into().unwrap(),
    ));
    assert!(
        !viejo.exists(),
        "el enlace viejo ya no dice la verdad: se quita"
    );
}

/// «Sin historial» (HU-1.09): con cambios, una versión con su huella pero sin contenido.
#[test]
fn hu109_sin_historial_no_acumula_contenido() {
    let c = preparar("reconciliar-sin-historial", &plantilla());
    let paquetes_antes = std::fs::read_dir(c.interna.join("packs"))
        .map(|d| d.count())
        .unwrap_or(0);
    for i in 0..3 {
        pausa();
        escribir(
            &c.raiz,
            "proyecto/.git/HEAD",
            format!("ref {i}\n").as_bytes(),
        );
        assert_eq!(c.aplicar(&["proyecto/.git/HEAD"]).resumen.versiones, 1);
    }
    let v = c.versiones("HEAD");
    assert_eq!(v.len(), 4);
    assert!(v.iter().all(|x| x.2 == "none" && x.1.is_some()));
    let bloques: i64 = Lector::abrir(&c.interna)
        .unwrap()
        .conexion()
        .query_row(
            "SELECT count(*) FROM contents WHERE content_hash IN
               (SELECT content_hash FROM versions v JOIN entries e ON e.file_id = v.file_id
                 WHERE e.name = 'HEAD')",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(bloques, 0);
    let _ = paquetes_antes;
}

/// Nuevos, ignorados, borrados fuera de Atmosphere (van a la papelera, set K) y lo que
/// vuelve con el mismo nombre (otro archivo: entra nuevo).
#[test]
fn nuevos_ignorados_y_borrados() {
    let c = preparar("reconciliar-nuevos", &plantilla());
    let seq0 = c.seq();
    escribir(&c.raiz, "fotos/2026/a.txt", b"a\n");
    escribir(&c.raiz, "fotos/2026/b.txt", b"b\n");
    escribir(&c.raiz, "registro.log", b"ignorado\n");
    escribir(&c.raiz, "proyecto/node_modules/b.js", b"ignorado");
    escribir(&c.raiz, "~$borrador.docx", b"temporal");
    let g = c.aplicar(&[
        "fotos/2026/a.txt",
        "fotos/2026/b.txt",
        "fotos",
        "registro.log",
        "proyecto/node_modules/b.js",
        "~$borrador.docx",
    ]);
    assert_eq!((g.resumen.nuevos, g.resumen.seq), (4, Some(seq0 + 1)));
    let l = Lector::abrir(&c.interna).unwrap();
    assert_eq!(l.por_indexar().unwrap().0, 0, "ya preparados");
    for n in ["registro.log", "b.js", "~$borrador.docx"] {
        let hay: i64 = l
            .conexion()
            .query_row(
                "SELECT count(*) FROM entries WHERE name = ?1",
                params![n],
                |f| f.get(0),
            )
            .unwrap();
        assert_eq!(hay, 0, "{n}");
    }
    let accion: String = l
        .conexion()
        .query_row("SELECT action FROM log ORDER BY id DESC LIMIT 1", [], |f| {
            f.get(0)
        })
        .unwrap();
    assert_eq!(accion, "crear");
    // Se borra fuera de Atmosphere: va a la papelera, con su revisión (HU-1.27).
    let id = file_id_de(&c, "otra.txt");
    std::fs::remove_file(c.raiz.join("sub/otra.txt")).unwrap();
    let seq1 = c.seq();
    let g = c.aplicar(&["sub/otra.txt"]);
    assert_eq!(
        (g.resumen.borrados, g.resumen.ausentes, g.resumen.seq),
        (1, 0, Some(seq1 + 1))
    );
    assert_eq!(c.estado("otra.txt"), "ausente");
    let borrada: bool = l
        .conexion()
        .query_row(
            "SELECT deleted FROM entries WHERE file_id = ?1",
            params![&id],
            |f| f.get(0),
        )
        .unwrap();
    assert!(borrada);
    assert_eq!(
        ultima_del_registro(&c),
        ("borrar".into(), "sub/otra.txt (fuera de Atmosphere)".into())
    );
    // Otra vez: nada nuevo.
    let g = c.aplicar(&["sub/otra.txt"]);
    assert_eq!((g.resumen.borrados, g.resumen.seq), (0, None));
    // Aparece otro con el mismo nombre (otro archivo, escrito ahora): entra nuevo y el
    // borrado sigue en la papelera.
    escribir(&c.raiz, "sub/otra.txt", b"otra\n");
    let g = c.aplicar(&["sub/otra.txt"]);
    assert_eq!((g.resumen.nuevos, g.resumen.movidos), (1, 0));
    assert_ne!(file_id_de(&c, "otra.txt"), id);
    let en_papelera = atmosphere_core::papelera::lista(l.conexion()).unwrap();
    assert_eq!(en_papelera.len(), 1);
    assert_eq!(en_papelera[0].file_id.to_vec(), id);
    assert!(en_papelera[0].fuera);
    match atmosphere_core::registro::comprobar(l.conexion(), &l.datos().unwrap().space_id).unwrap()
    {
        atmosphere_core::registro::Comprobacion::Correcta { .. } => {}
        otra => panic!("{otra:?}"),
    }
}

/// La lectura completa (al abrir la app, o si la vigilancia pierde avisos) encuentra lo que
/// cambió sin avisos: modificados, nuevos y desaparecidos; lo ignorado no.
#[test]
fn lectura_completa_encuentra_lo_que_cambio() {
    let c = preparar("reconciliar-completa", &plantilla());
    let reglas = plantilla();
    let mut el = Vec::new();
    recorrer(&c.raiz, "", &reglas, &mut el);
    let l = Lector::abrir(&c.interna).unwrap();
    assert!(reconciliar::comparar_con_disco(l.conexion(), &el)
        .unwrap()
        .is_empty());
    pausa();
    escribir(&c.raiz, "nota.txt", b"cambiada con la app cerrada\n");
    escribir(&c.raiz, "nueva/x.txt", b"x\n");
    escribir(&c.raiz, "proyecto/node_modules/z.js", b"z");
    std::fs::remove_file(c.raiz.join("sub/otra.txt")).unwrap();
    let mut el = Vec::new();
    recorrer(&c.raiz, "", &reglas, &mut el);
    let r = reconciliar::comparar_con_disco(l.conexion(), &el).unwrap();
    assert_eq!(r, ["nota.txt", "nueva", "nueva/x.txt", "sub/otra.txt"]);
    let rutas: Vec<&str> = r.iter().map(String::as_str).collect();
    let g = c.aplicar(&rutas);
    assert_eq!(
        (
            g.resumen.versiones,
            g.resumen.nuevos,
            g.resumen.borrados,
            g.resumen.ausentes
        ),
        (1, 2, 1, 0)
    );
    let mut el = Vec::new();
    recorrer(&c.raiz, "", &reglas, &mut el);
    assert!(reconciliar::comparar_con_disco(l.conexion(), &el)
        .unwrap()
        .is_empty());
}

/// `synchronous=NORMAL` para los grupos de origen disco: mismo resultado, y la base sigue
/// con `FULL` para lo demás.
#[test]
fn sincronia_normal_da_el_mismo_resultado() {
    let c = preparar("reconciliar-normal", &plantilla());
    c.cola().sincronia_disco_normal(true);
    pausa();
    escribir(&c.raiz, "nota.txt", b"con NORMAL\n");
    assert_eq!(c.aplicar(&["nota.txt"]).resumen.versiones, 1);
    assert_eq!(c.versiones("nota.txt").len(), 2);
}

/// HU-1.40: sin espacio por encima de la reserva, los textos cambian sin copia (y el
/// registro lo dice); los documentos siguen con su enlace. Al volver el espacio, la versión
/// actual recupera su copia si el archivo sigue igual.
#[test]
fn hu140_sin_espacio_los_textos_no_se_copian_y_luego_se_recuperan() {
    use atmosphere_core::actividad::SIN_ESPACIO;
    use atmosphere_core::cola::sin_espacio;
    let mut c = preparar("reconciliar-sin-espacio", &plantilla());
    assert!(!c.cola().poner_sin_espacio(true));
    pausa();
    escribir(&c.raiz, "nota.txt", b"version 2\n");
    escribir(&c.raiz, "informe.docx", &[0x50, 0x4B, 3, 4, 7, 7, 7]);
    let g = c.aplicar(&["nota.txt", "informe.docx"]);
    assert_eq!(g.resumen.versiones, 2);
    assert_eq!(g.resumen.sin_espacio, 1, "solo el texto");
    let v = c.versiones("nota.txt");
    assert_eq!(v[1].2, "none", "la v2 sin copia");
    assert_eq!(
        c.versiones("informe.docx")[1].2,
        "whole",
        "el enlace no ocupa"
    );
    let ultima_del_registro = |c: &Caso| -> String {
        Lector::abrir(&c.interna)
            .unwrap()
            .conexion()
            .query_row(
                "SELECT target FROM log WHERE action = 'nueva_version' AND target LIKE 'nota.txt%'
                  ORDER BY id DESC LIMIT 1",
                [],
                |f| f.get(0),
            )
            .unwrap()
    };
    assert_eq!(ultima_del_registro(&c), format!("nota.txt ({SIN_ESPACIO})"));
    // Otro cambio sin espacio: la v2 se pierde (sobrescrita) y la v3 tampoco tiene copia.
    pausa();
    escribir(&c.raiz, "nota.txt", b"version 3\n");
    c.aplicar(&["nota.txt"]);
    assert_eq!(c.versiones("nota.txt")[2].2, "none");
    let sobrescrita: i64 = Lector::abrir(&c.interna)
        .unwrap()
        .conexion()
        .query_row(
            "SELECT count(*) FROM log WHERE action = 'purgar' AND target = 'nota.txt (v2, sobrescrita)'",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(sobrescrita, 1);
    // Mientras falta espacio no se recupera nada.
    let r = sin_espacio::recuperar(c.cola(), &c.raiz).unwrap();
    assert_eq!(r, sin_espacio::Recuperacion::default());
    // Vuelve el espacio: la v3 (la actual, igual que el archivo) recupera su copia.
    assert!(c.cola().poner_sin_espacio(false));
    let r = sin_espacio::recuperar(c.cola(), &c.raiz).unwrap();
    assert_eq!(r.recuperadas, 1);
    assert_eq!(r.cambiados, 0);
    let v = c.versiones("nota.txt");
    assert_eq!(v[2].2, "chunks");
    assert_eq!(v[1].2, "none", "la intermedia no vuelve");
    assert_eq!(
        c.contenido(v[2].1.as_ref().unwrap()),
        b"version 3\n".to_vec()
    );
    assert!(
        sin_espacio::por_recuperar(Lector::abrir(&c.interna).unwrap().conexion())
            .unwrap()
            .is_empty()
    );
    // Si el archivo cambió después (y aún no se ha mirado), no se guarda nada.
    c.cola().poner_sin_espacio(true);
    pausa();
    escribir(&c.raiz, "nota.txt", b"version 4\n");
    c.aplicar(&["nota.txt"]);
    escribir(&c.raiz, "nota.txt", b"version 5, sin mirar\n");
    c.cola().poner_sin_espacio(false);
    let r = sin_espacio::recuperar(c.cola(), &c.raiz).unwrap();
    assert_eq!((r.recuperadas, r.cambiados), (0, 1));
    assert_eq!(c.versiones("nota.txt")[3].2, "none");
    // Con espacio, todo vuelve a ser normal.
    let g = c.aplicar(&["nota.txt"]);
    assert_eq!(g.resumen.sin_espacio, 0);
    assert_eq!(c.versiones("nota.txt")[4].2, "chunks");
}

/// Set I: un «indexando» decidido antes de que termine la preparación no deja el archivo
/// «indexando» para siempre (la preparación ya lo dejó «ok»). Si el archivo cambió
/// después, se pide volver a mirarlo.
#[test]
fn un_indexando_que_llega_tarde_no_deshace_la_preparacion() {
    use atmosphere_core::reconciliar::CambioDisco;
    let c = preparar("reconciliar-indexando-tarde", &plantilla());
    escribir(&c.raiz, "nuevo.txt", b"nuevo\n");
    // Lo nuevo entra y se prepara (lo hace `aplicar`).
    c.aplicar(&["nuevo.txt"]);
    assert_eq!(c.estado("nuevo.txt"), "ok");
    let id: [u8; 16] = Lector::abrir(&c.interna)
        .unwrap()
        .id_de_ruta("nuevo.txt")
        .unwrap()
        .unwrap();
    let d = en_disco(&c.raiz.join("nuevo.txt")).unwrap();
    // La decisión que se tomó cuando aún estaba «indexando», aplicada ahora.
    let tarde = |tamano: u64, mtime_ns: i64| CambioDisco::Estado {
        file_id: id,
        tamano,
        mtime_ns,
        fs_id: d.fs_id,
        status: "indexando",
    };
    let r = c
        .cola()
        .aplicar_disco(vec![tarde(d.tamano, d.mtime_ns)])
        .unwrap();
    assert!(r.reintentar.is_empty());
    assert_eq!(c.estado("nuevo.txt"), "ok", "sigue preparado");
    // Si el archivo ya es otro, no se toca y se pide volver a mirarlo.
    let r = c
        .cola()
        .aplicar_disco(vec![tarde(d.tamano + 3, d.mtime_ns + 1)])
        .unwrap();
    assert_eq!(r.reintentar, vec![id]);
    assert_eq!(c.estado("nuevo.txt"), "ok");
}

// ── Renombrar y mover desde el disco (HU-1.22; set J de la fase 1) ──────────────────────────

fn file_id_de(c: &Caso, nombre: &str) -> Vec<u8> {
    Lector::abrir(&c.interna)
        .unwrap()
        .conexion()
        .query_row(
            "SELECT file_id FROM entries WHERE name = ?1 AND deleted = 0",
            params![nombre],
            |f| f.get(0),
        )
        .unwrap()
}

fn ultima_del_registro(c: &Caso) -> (String, String) {
    Lector::abrir(&c.interna)
        .unwrap()
        .conexion()
        .query_row(
            "SELECT action, target FROM log ORDER BY id DESC LIMIT 1",
            [],
            |f| Ok((f.get(0)?, f.get(1)?)),
        )
        .unwrap()
}

fn mover(c: &Caso, desde: &str, hacia: &str) {
    let h = c.raiz.join(hacia);
    std::fs::create_dir_all(h.parent().unwrap()).unwrap();
    std::fs::rename(c.raiz.join(desde), h).unwrap();
}

/// Renombrar un archivo es el mismo archivo con otro nombre: conserva versiones e historia,
/// el registro lo anota como «mover» con «antes → después», y es una revisión.
#[test]
fn hu122_renombrar_conserva_el_historial() {
    let c = preparar("reconciliar-renombrar", &plantilla());
    pausa();
    escribir(&c.raiz, "nota.txt", b"version 2\n");
    c.aplicar(&["nota.txt"]);
    let id = file_id_de(&c, "nota.txt");
    let seq0 = c.seq();
    mover(&c, "nota.txt", "apunte.txt");
    let g = c.aplicar(&["nota.txt", "apunte.txt"]);
    assert_eq!(
        (
            g.resumen.movidos,
            g.resumen.nuevos,
            g.resumen.ausentes,
            g.resumen.versiones
        ),
        (1, 0, 0, 0)
    );
    assert_eq!(g.resumen.seq, Some(seq0 + 1));
    assert_eq!(file_id_de(&c, "apunte.txt"), id);
    assert_eq!(c.versiones("apunte.txt").len(), 2, "con sus dos versiones");
    assert_eq!(c.estado("apunte.txt"), "ok");
    assert_eq!(
        ultima_del_registro(&c),
        ("mover".into(), "nota.txt → apunte.txt".into())
    );
    let revs: Vec<(String, Option<i64>)> = {
        let l = Lector::abrir(&c.interna).unwrap();
        let mut st = l
            .conexion()
            .prepare("SELECT name, seq_to FROM entry_revs WHERE file_id = ?1 ORDER BY seq_from")
            .unwrap();
        st.query_map(params![id], |f| Ok((f.get(0)?, f.get(1)?)))
            .unwrap()
            .map(Result::unwrap)
            .collect()
    };
    assert_eq!(revs.last().unwrap(), &("apunte.txt".to_string(), None));
    assert!(revs
        .iter()
        .rev()
        .skip(1)
        .all(|(n, hasta)| n == "nota.txt" && hasta.is_some()));
    // La lectura completa ya no ve nada que revisar.
    let mut el = Vec::new();
    recorrer(&c.raiz, "", &plantilla(), &mut el);
    let l = Lector::abrir(&c.interna).unwrap();
    assert!(reconciliar::comparar_con_disco(l.conexion(), &el)
        .unwrap()
        .is_empty());
}

/// Mover una carpeta con 1 000 archivos es un solo cambio: lo de dentro va con ella, sin
/// leer nada ni tocar sus entradas.
#[test]
fn hu122_mover_una_carpeta_con_mil_archivos_es_un_cambio() {
    let c = preparar("reconciliar-mover-carpeta", &plantilla());
    for i in 0..1000 {
        escribir(
            &c.raiz,
            &format!("lote/f{i:04}.txt"),
            format!("{i}\n").as_bytes(),
        );
    }
    let g = c.aplicar(&["lote"]);
    assert_eq!(g.resumen.nuevos, 1001);
    let id = file_id_de(&c, "f0500.txt");
    let seq0 = c.seq();
    let t = std::time::Instant::now();
    mover(&c, "lote", "sub/lote movido");
    let g = c.aplicar(&["lote", "sub/lote movido"]);
    let tarda = t.elapsed();
    println!("carpeta de 1 000 archivos movida en {tarda:?}");
    assert!(tarda < Duration::from_secs(5), "{tarda:?}");
    assert_eq!(
        (
            g.resumen.movidos,
            g.resumen.nuevos,
            g.resumen.ausentes,
            g.resumen.versiones
        ),
        (1, 0, 0, 0)
    );
    assert_eq!(g.resumen.seq, Some(seq0 + 1));
    assert_eq!(file_id_de(&c, "f0500.txt"), id);
    assert_eq!(
        ultima_del_registro(&c),
        ("mover".into(), "lote → sub/lote movido".into())
    );
    let l = Lector::abrir(&c.interna).unwrap();
    let mal: i64 = l
        .conexion()
        .query_row(
            "SELECT count(*) FROM disk_state WHERE status <> 'ok'",
            [],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(mal, 0);
    let mut el = Vec::new();
    recorrer(&c.raiz, "", &plantilla(), &mut el);
    assert!(reconciliar::comparar_con_disco(l.conexion(), &el)
        .unwrap()
        .is_empty());
}

/// Si la desaparición llegó antes (en otro grupo, o con la vigilancia que solo avisa del
/// sitio de antes), lo que aparece después con su identificador se reconoce igual, y lo de
/// dentro vuelve a estar al día sin leerlo.
#[test]
fn hu122_lo_que_no_estaba_aparece_en_otro_sitio() {
    let c = preparar("reconciliar-reaparece", &plantilla());
    let id = file_id_de(&c, "otra.txt");
    mover(&c, "sub", "archivo/sub");
    // Primero solo la desaparición: «sub» va a la papelera, con lo de dentro (una sola
    // entrada: su contenido no se borra aparte).
    let g = c.aplicar(&["sub", "sub/otra.txt"]);
    assert_eq!((g.resumen.borrados, g.resumen.ausentes), (1, 0));
    assert_eq!(c.estado("sub"), "ausente");
    assert_eq!(c.estado("otra.txt"), "ok");
    let l = Lector::abrir(&c.interna).unwrap();
    let p = atmosphere_core::papelera::lista(l.conexion()).unwrap();
    assert_eq!(p.len(), 1);
    assert_eq!(
        (p[0].nombre.as_str(), p[0].carpeta, p[0].elementos),
        ("sub", true, 1)
    );
    drop(l);
    // Aparece en otro sitio con su identificador: sale de la papelera, movida.
    let g = c.aplicar(&["archivo/sub/otra.txt"]);
    assert_eq!(
        (g.resumen.movidos, g.resumen.nuevos, g.resumen.versiones),
        (1, 1, 0),
        "«archivo» es nueva; «sub» salió de la papelera y se movió dentro"
    );
    let l = Lector::abrir(&c.interna).unwrap();
    assert!(atmosphere_core::papelera::lista(l.conexion())
        .unwrap()
        .is_empty());
    drop(l);
    assert_eq!(file_id_de(&c, "otra.txt"), id);
    assert_eq!(c.estado("otra.txt"), "ok");
    assert_eq!(c.estado("sub"), "ok");
}

/// Renombrar y cambiar a la vez: el mismo archivo, movido, con una versión más.
#[test]
fn hu122_renombrar_y_cambiar_a_la_vez() {
    let c = preparar("reconciliar-renombrar-cambiar", &plantilla());
    let id = file_id_de(&c, "otra.txt");
    pausa();
    mover(&c, "sub/otra.txt", "otra (final).txt");
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(c.raiz.join("otra (final).txt"))
            .unwrap();
        f.write_all(b"una linea mas\n").unwrap();
    }
    let g = c.aplicar(&["sub/otra.txt", "otra (final).txt"]);
    assert_eq!(
        (g.resumen.movidos, g.resumen.versiones, g.resumen.nuevos),
        (1, 1, 0)
    );
    assert_eq!(file_id_de(&c, "otra (final).txt"), id);
    assert_eq!(c.versiones("otra (final).txt").len(), 2);
}

/// Cambiar solo mayúsculas es un renombrado (en Windows y macOS no se distinguen, pero el
/// nombre cambia).
#[test]
fn hu122_cambiar_solo_mayusculas() {
    let c = preparar("reconciliar-mayusculas", &plantilla());
    let id = file_id_de(&c, "nota.txt");
    mover(&c, "nota.txt", "NOTA.txt");
    let g = c.aplicar(&["nota.txt", "NOTA.txt"]);
    assert_eq!(
        (g.resumen.movidos, g.resumen.ausentes, g.resumen.nuevos),
        (1, 0, 0)
    );
    assert_eq!(file_id_de(&c, "NOTA.txt"), id);
    assert_eq!(
        ultima_del_registro(&c),
        ("mover".into(), "nota.txt → NOTA.txt".into())
    );
}

/// Nombres vivos de la lista con la clave de `nombre`, ordenados.
fn con_la_clave(c: &Caso, nombre: &str) -> Vec<String> {
    let l = Lector::abrir(&c.interna).unwrap();
    let mut st = l
        .conexion()
        .prepare("SELECT name FROM entries WHERE name_key = ?1 AND deleted = 0 ORDER BY name")
        .unwrap();
    let v = st
        .query_map(params![atmosphere_core::nombres::clave(nombre)], |f| {
            f.get(0)
        })
        .unwrap();
    v.map(Result::unwrap).collect()
}

/// En Windows y macOS el nombre de antes «existe»: abre el mismo archivo. Su aviso puede
/// llegar solo y tarde, con el renombrado ya anotado: no es un archivo nuevo (informe del PC
/// del 30-12, set S: la lista acababa con «Compra.md» y «COMPRA.md»).
#[test]
fn hu122_el_aviso_tardio_del_nombre_de_antes_no_duplica() {
    let c = preparar("reconciliar-mayusculas-tarde", &plantilla());
    let id = file_id_de(&c, "nota.txt");
    mover(&c, "nota.txt", "NOTA.txt");
    let g = c.aplicar_sin_mayusculas(&[("NOTA.txt", "NOTA.txt")]);
    assert_eq!((g.resumen.movidos, g.resumen.nuevos), (1, 0));
    for _ in 0..2 {
        let g = c.aplicar_sin_mayusculas(&[("nota.txt", "NOTA.txt")]);
        assert_eq!(
            (g.resumen.movidos, g.resumen.nuevos, g.resumen.ausentes),
            (0, 0, 0)
        );
    }
    assert_eq!(con_la_clave(&c, "nota.txt"), ["NOTA.txt"]);
    assert_eq!(file_id_de(&c, "NOTA.txt"), id);
    assert_eq!(c.versiones("NOTA.txt").len(), 1);
}

/// Los dos avisos en el mismo grupo, en cualquier orden: un renombrado y nada más. Y uno que
/// no estaba en la lista entra una vez, con el nombre que tiene en el disco.
#[test]
fn hu122_los_dos_nombres_en_el_mismo_grupo() {
    for (i, orden) in [["nota.txt", "NOTA.txt"], ["NOTA.txt", "nota.txt"]]
        .iter()
        .enumerate()
    {
        let c = preparar(&format!("reconciliar-mayusculas-grupo-{i}"), &plantilla());
        let id = file_id_de(&c, "nota.txt");
        mover(&c, "nota.txt", "NOTA.txt");
        let g = c.aplicar_sin_mayusculas(&[(orden[0], "NOTA.txt"), (orden[1], "NOTA.txt")]);
        assert_eq!(
            (g.resumen.movidos, g.resumen.nuevos, g.resumen.ausentes),
            (1, 0, 0),
            "{orden:?}"
        );
        assert_eq!(con_la_clave(&c, "nota.txt"), ["NOTA.txt"], "{orden:?}");
        assert_eq!(file_id_de(&c, "NOTA.txt"), id);

        escribir(&c.raiz, "LISTA.txt", b"recien hecha\n");
        let v = [("lista.txt", "LISTA.txt"), ("LISTA.txt", "LISTA.txt")];
        let v = if i == 0 { v } else { [v[1], v[0]] };
        c.aplicar_sin_mayusculas(&v);
        assert_eq!(con_la_clave(&c, "lista.txt"), ["LISTA.txt"], "{orden:?}");
    }
}

/// La entrada de más que dejaba el fallo se quita sola cuando se vuelve a mirar: la buena
/// sigue como estaba y no se avisa de que se haya perdido nada.
#[cfg(unix)]
#[test]
fn hu122_la_entrada_de_mas_se_quita_sola() {
    let c = preparar("reconciliar-mayusculas-curar", &plantilla());
    let id = file_id_de(&c, "nota.txt");
    // El mismo archivo con dos nombres (aquí, un enlace duro) deja la lista como el fallo.
    std::fs::hard_link(c.raiz.join("nota.txt"), c.raiz.join("Nota.txt")).unwrap();
    c.aplicar(&["Nota.txt"]);
    assert_eq!(con_la_clave(&c, "nota.txt"), ["Nota.txt", "nota.txt"]);
    std::fs::remove_file(c.raiz.join("Nota.txt")).unwrap();
    let g = c.aplicar_sin_mayusculas(&[("Nota.txt", "nota.txt")]);
    assert_eq!((g.resumen.movidos, g.resumen.nuevos), (0, 0));
    assert_eq!(con_la_clave(&c, "nota.txt"), ["nota.txt"]);
    assert_eq!(file_id_de(&c, "nota.txt"), id);
    assert_eq!(c.estado("nota.txt"), "ok");
    assert!(c.raiz.join("nota.txt").is_file(), "el archivo no se toca");
}

/// Con la app cerrada: la lectura completa ve el sitio nuevo y el de antes, y el
/// reconciliador lo junta en un movimiento (también si solo cambian mayúsculas).
#[test]
fn hu122_movido_con_la_app_cerrada() {
    let c = preparar("reconciliar-cerrada", &plantilla());
    let id = file_id_de(&c, "otra.txt");
    let id_nota = file_id_de(&c, "nota.txt");
    mover(&c, "sub", "Sub2");
    mover(&c, "nota.txt", "Nota.txt");
    let mut el = Vec::new();
    recorrer(&c.raiz, "", &plantilla(), &mut el);
    let l = Lector::abrir(&c.interna).unwrap();
    let r = reconciliar::comparar_con_disco(l.conexion(), &el).unwrap();
    assert_eq!(
        r,
        [
            "Nota.txt",
            "Sub2",
            "Sub2/otra.txt",
            "nota.txt",
            "sub",
            "sub/otra.txt"
        ]
    );
    let rutas: Vec<&str> = r.iter().map(String::as_str).collect();
    let g = c.aplicar(&rutas);
    assert_eq!(
        (g.resumen.movidos, g.resumen.nuevos, g.resumen.ausentes),
        (2, 0, 0)
    );
    assert_eq!(file_id_de(&c, "otra.txt"), id);
    assert_eq!(file_id_de(&c, "Nota.txt"), id_nota);
    let mut el = Vec::new();
    recorrer(&c.raiz, "", &plantilla(), &mut el);
    assert!(reconciliar::comparar_con_disco(l.conexion(), &el)
        .unwrap()
        .is_empty());
}

/// Un enlace duro (dos nombres del mismo archivo) no es un movimiento: el de antes sigue.
#[cfg(unix)]
#[test]
fn hu122_un_enlace_duro_no_es_un_movimiento() {
    let c = preparar("reconciliar-enlace", &plantilla());
    std::fs::hard_link(c.raiz.join("nota.txt"), c.raiz.join("copia.txt")).unwrap();
    let g = c.aplicar(&["copia.txt"]);
    assert_eq!((g.resumen.movidos, g.resumen.nuevos), (0, 1));
    assert_eq!(c.estado("nota.txt"), "ok");
}

/// Dos nombres con la misma clave de P-14 en una carpeta que distingue mayúsculas (Linux):
/// el segundo queda marcado como choque y solo local; si el primero se va, deja de chocar.
#[cfg(target_os = "linux")]
#[test]
fn hu124_un_choque_se_marca_y_se_resuelve_al_renombrar() {
    let c = preparar("reconciliar-choque", &plantilla());
    escribir(&c.raiz, "Straße.txt", b"a\n");
    c.aplicar(&["Straße.txt"]);
    escribir(&c.raiz, "STRASSE.txt", b"b\n");
    c.aplicar(&["STRASSE.txt"]);
    let problema = |n: &str| -> (Option<String>, bool) {
        Lector::abrir(&c.interna)
            .unwrap()
            .conexion()
            .query_row(
                "SELECT name_problem, shareable FROM entries WHERE name = ?1",
                params![n],
                |f| Ok((f.get(0)?, f.get(1)?)),
            )
            .unwrap()
    };
    assert_eq!(problema("Straße.txt"), (None, true));
    assert_eq!(problema("STRASSE.txt"), (Some("choque".into()), false));
    // Los dos se siguen viendo como lo que son (se busca primero el nombre exacto).
    pausa();
    escribir(&c.raiz, "STRASSE.txt", b"b cambiado\n");
    let g = c.aplicar(&["STRASSE.txt"]);
    assert_eq!(g.resumen.versiones, 1);
    assert_eq!(c.versiones("STRASSE.txt").len(), 2);
    assert_eq!(c.versiones("Straße.txt").len(), 1);
    // Si el que choca se va (aquí, renombrado), lo que se avisa de su nombre de antes no
    // marca al otro «No está en el disco» (lo vio el PC con la vigilancia de Windows).
    mover(&c, "STRASSE.txt", "STRASSE (2).txt");
    let g = c.aplicar(&["STRASSE (2).txt"]);
    assert_eq!((g.resumen.movidos, g.resumen.ausentes), (1, 0));
    // El aviso del nombre de antes llega después, ya con el renombrado anotado (así pasa
    // cuando renombra la app): la clave lleva a «Straße.txt», que sigue en el disco.
    let g = c.aplicar(&["STRASSE.txt"]);
    assert_eq!(g.resumen.ausentes, 0);
    assert_eq!(c.estado("Straße.txt"), "ok");
    assert_eq!(problema("STRASSE (2).txt"), (None, true));
    mover(&c, "STRASSE (2).txt", "STRASSE.txt");
    let g = c.aplicar(&["STRASSE (2).txt", "STRASSE.txt"]);
    assert_eq!((g.resumen.movidos, g.resumen.ausentes), (1, 0));
    assert_eq!(problema("STRASSE.txt"), (Some("choque".into()), false));
    mover(&c, "Straße.txt", "sub/Straße.txt");
    let g = c.aplicar(&["Straße.txt", "sub/Straße.txt"]);
    assert_eq!(g.resumen.movidos, 1);
    assert_eq!(problema("STRASSE.txt"), (None, true), "ya no choca");
    // Un nombre que no vale en Windows se marca con su motivo.
    escribir(&c.raiz, "acta: final.txt", b"x\n");
    c.aplicar(&["acta: final.txt"]);
    assert_eq!(
        problema("acta: final.txt"),
        (Some("caracter".into()), false)
    );
}
