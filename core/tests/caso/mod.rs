//! Una carpeta compartida de prueba para los tests de `core`: base, almacén y archivos de
//! verdad, sin la app. La usan `pasado.rs` y `freno.rs`.

#![allow(dead_code, clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;

use atmosphere_core::actividad::{self, Filtro};
use atmosphere_core::cola::{Cola, ElementoDisco};
use atmosphere_core::espacio::{self, Lector, NuevoEspacio};
use atmosphere_core::indexar::{self, Opciones, Progreso};
use atmosphere_core::papelera::{self, Disco};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_core::reconciliar::{self, CambioDisco, EnDisco, Observado};
use atmosphere_core::reglas::{self, Politica, Regla};

pub const EQUIPO: [u8; 32] = [9u8; 32];

pub fn paso(n: u32, total: u32, texto: &str) {
    println!("[{n}/{total}] {texto}");
}

pub fn en_disco(ruta: &Path) -> Option<EnDisco> {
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
pub fn numero_de_archivo(ruta: &Path) -> Option<u64> {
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

pub fn elemento(raiz: &Path, rel: &str, reglas: &[Regla]) -> Option<ElementoDisco> {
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

pub fn recorrer(raiz: &Path, rel: &str, reglas: &[Regla], out: &mut Vec<ElementoDisco>) {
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

pub fn escribir(raiz: &Path, ruta: &str, datos: &[u8]) {
    let p = raiz.join(ruta);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, datos).unwrap();
}

/// Un JPEG de verdad (cabecera y relleno): multimedia, sin copia previa.
pub fn jpeg(n: usize, semilla: u8) -> Vec<u8> {
    let mut v = vec![0xFF, 0xD8, 0xFF, 0xE0, 0, 16, b'J', b'F', b'I', b'F', 0];
    v.extend((0..n).map(|i| (i as u8).wrapping_mul(31).wrapping_add(semilla)));
    v.extend([0xFF, 0xD9]);
    v
}

/// El disco de las pruebas: como el de la app, colocar no sustituye nunca.
pub struct DiscoStd<'a>(pub &'a Path);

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

pub struct Caso {
    _dir: CarpetaDePrueba,
    pub raiz: PathBuf,
    pub interna: PathBuf,
    pub cola: Option<Cola>,
}

impl Caso {
    pub fn nuevo(nombre: &str, archivos: &[(&str, Vec<u8>)]) -> Self {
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

    pub fn cola(&self) -> &Cola {
        self.cola.as_ref().unwrap()
    }

    pub fn lector(&self) -> Lector {
        Lector::abrir(&self.interna).unwrap()
    }

    pub fn preparar(&self) {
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

    pub fn aplicar(&self, rutas: &[&str]) -> reconciliar::Grupo {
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

    pub fn id(&self, ruta: &str) -> [u8; 16] {
        self.lector().id_de_ruta(ruta).unwrap().unwrap()
    }

    pub fn seq(&self) -> i64 {
        self.lector().resumen().unwrap().seq
    }

    /// Lo que hace la app al enviar a la papelera, sin la papelera del sistema: enlaces de lo
    /// sin copia, quitar del disco y anotar.
    pub fn enviar(&self, rutas: &[&str]) -> i64 {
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

    pub fn registro_correcto(&self) {
        let l = self.lector();
        match atmosphere_core::registro::comprobar(l.conexion(), &l.datos().unwrap().space_id)
            .unwrap()
        {
            atmosphere_core::registro::Comprobacion::Correcta { .. } => {}
            otra => panic!("{otra:?}"),
        }
    }

    /// Renombra o mueve como la app: en el disco y después en la lista.
    pub fn mover(&self, desde: &str, hacia: &str) {
        let id = self.id(desde);
        std::fs::rename(self.raiz.join(desde), self.raiz.join(hacia)).unwrap();
        self.cola()
            .aplicar_disco(vec![CambioDisco::Mover {
                file_id: id,
                desde: desde.into(),
                hacia: hacia.into(),
                fs_id: en_disco(&self.raiz.join(hacia)).unwrap().fs_id,
            }])
            .unwrap();
    }

    /// Escribe y anota el cambio.
    pub fn cambiar(&self, ruta: &str, datos: &[u8]) {
        escribir(&self.raiz, ruta, datos);
        self.aplicar(&[ruta]);
    }

    /// `(tipo, elemento)` de la actividad, lo más antiguo primero, después del cambio `a`.
    pub fn actividad(&self, a: i64) -> Vec<(String, String)> {
        let l = self.lector();
        let p = actividad::pagina(l.conexion(), &Filtro::default(), None, 1000).unwrap();
        p.entradas
            .into_iter()
            .rev()
            .filter(|e| e.seq.is_some_and(|s| s > a))
            .map(|e| (e.tipo, e.elemento))
            .collect()
    }
}
