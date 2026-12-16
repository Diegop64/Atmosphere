//! Ajustes de la carpeta y archivos grandes (set H de la fase 1): «Ahorrar espacio» y sus
//! límites (`D-80`, HU-1.19), el umbral de archivo grande, los avisos de A-02 y lo que queda
//! en el registro cuando se cambia fuera de la app un archivo sin copia previa (HU-1.20,
//! ARQ 6.5), y la marca del diario USN (HU-1.21). Con bases, almacén y archivos de verdad.

#![allow(clippy::unwrap_used)]

use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;

use atmosphere_core::cola::{Ajuste, Cola, ElementoDisco, SOBRESCRITA};
use atmosphere_core::db::rusqlite::params;
use atmosphere_core::espacio::{self, Lector, NuevoEspacio};
use atmosphere_core::indexar::{self, Opciones, Progreso};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_core::reconciliar::{self, EnDisco, Observado};
use atmosphere_core::reglas::{self, Origen, Politica, Regla};

const EQUIPO: [u8; 32] = [8u8; 32];

fn en_disco(ruta: &Path) -> Option<EnDisco> {
    let m = std::fs::symlink_metadata(ruta).ok()?;
    if m.file_type().is_symlink() {
        return None;
    }
    #[cfg(unix)]
    let fs_id = Some(std::os::unix::fs::MetadataExt::ino(&m));
    #[cfg(not(unix))]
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
        let reglas = Lector::abrir(&self.interna).unwrap().reglas().unwrap();
        let raiz = self.raiz.clone();
        let g = reconciliar::aplicar(self.cola(), &self.raiz, &obs, &mut |ruta, _| {
            let mut v = Vec::new();
            if let Some(e) = elemento(&raiz, ruta, &reglas) {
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
}

fn preparar_con(
    nombre: &str,
    reglas: &[Regla],
    archivos: &[(&str, Vec<u8>)],
    umbral: Option<u64>,
) -> Caso {
    let dir = CarpetaDePrueba::nueva(nombre).unwrap();
    let raiz = dir.ruta().join("Notas");
    for (r, d) in archivos {
        escribir(&raiz, r, d);
    }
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
    if let Some(b) = umbral {
        cola.ajustar(Ajuste::UmbralGrande(b)).unwrap();
    }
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

const MB: u64 = 1024 * 1024;

/// Texto de `n` bytes con líneas distintas (`marca` cambia el contenido).
fn texto(n: usize, marca: &str) -> Vec<u8> {
    let mut v = Vec::with_capacity(n + 64);
    let mut i = 0u64;
    while v.len() < n {
        v.extend_from_slice(format!("{marca} línea {i} de un texto grande\n").as_bytes());
        i += 1;
    }
    v.truncate(n);
    v
}

/// Un documento (cabecera ZIP) de `n` bytes.
fn documento(n: usize, semilla: u8) -> Vec<u8> {
    let mut v = vec![0x50, 0x4B, 3, 4];
    v.extend((0..n - 4).map(|i| (i as u8).wrapping_mul(31).wrapping_add(semilla)));
    v
}

fn registro(c: &Caso, accion: &str) -> Vec<String> {
    let l = Lector::abrir(&c.interna).unwrap();
    let mut st = l
        .conexion()
        .prepare("SELECT target FROM log WHERE action = ?1 ORDER BY id")
        .unwrap();
    st.query_map(params![accion], |f| f.get::<_, String>(0))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
}

fn almacenamiento(c: &Caso, nombre: &str) -> Vec<(i64, String)> {
    let l = Lector::abrir(&c.interna).unwrap();
    let mut st = l
        .conexion()
        .prepare(
            "SELECT v.version_no, v.storage FROM versions v JOIN entries e ON e.file_id = v.file_id
              WHERE e.name = ?1 ORDER BY v.version_no",
        )
        .unwrap();
    st.query_map(params![nombre], |f| Ok((f.get(0)?, f.get(1)?)))
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
}

#[test]
fn ajustes_por_defecto_y_sus_limites() {
    let c = preparar_con("ajustes-h", &[], &[("a.txt", b"a\n".to_vec())], None);
    let a = Lector::abrir(&c.interna).unwrap().ajustes().unwrap();
    assert!(
        !a.ahorrar_espacio,
        "«Ahorrar espacio» apagado por defecto (D-80)"
    );
    assert_eq!(
        (a.ventana_s, a.umbral_grande, a.avisar_grandes, a.rafaga),
        (600, 50 * MB, true, 5)
    );
    c.cola()
        .ajustar(Ajuste::AhorrarEspacio {
            encendido: true,
            ventana_s: Some(120),
        })
        .unwrap();
    let a = Lector::abrir(&c.interna).unwrap().ajustes().unwrap();
    assert_eq!((a.ahorrar_espacio, a.ventana_s), (true, 120));
    // Fuera de sus límites, nada cambia.
    for v in [59, 86_401] {
        let e = c.cola().ajustar(Ajuste::AhorrarEspacio {
            encendido: false,
            ventana_s: Some(v),
        });
        assert!(e.is_err(), "ventana de {v} s");
    }
    for b in [MB - 1, 100 * 1024 * MB + 1] {
        assert!(
            c.cola().ajustar(Ajuste::UmbralGrande(b)).is_err(),
            "umbral de {b}"
        );
    }
    let a = Lector::abrir(&c.interna).unwrap().ajustes().unwrap();
    assert_eq!(
        (a.ahorrar_espacio, a.ventana_s, a.umbral_grande),
        (true, 120, 50 * MB)
    );
    c.cola()
        .ajustar(Ajuste::AhorrarEspacio {
            encendido: false,
            ventana_s: None,
        })
        .unwrap();
    let a = Lector::abrir(&c.interna).unwrap().ajustes().unwrap();
    assert_eq!((a.ahorrar_espacio, a.ventana_s), (false, 120));
}

/// Un texto por encima del umbral no tiene copia previa: al cambiarlo fuera de la app, su
/// versión anterior queda «no conservada» y el registro lo dice; uno por debajo, no.
#[test]
fn texto_grande_cambiado_fuera_queda_en_el_registro() {
    let c = preparar_con(
        "texto-grande-h",
        &[],
        &[
            ("datos/grande.csv", texto(3 * MB as usize / 2, "a")),
            ("nota.txt", b"nota 1\n".to_vec()),
        ],
        Some(MB),
    );
    assert_eq!(almacenamiento(&c, "grande.csv"), [(1, "none".to_string())]);
    let g = Lector::abrir(&c.interna).unwrap().grandes().unwrap();
    assert_eq!(g.len(), 1);
    assert_eq!(
        (g[0].ruta.as_str(), g[0].categoria.as_str(), g[0].avisado),
        ("datos/grande.csv", "texto", false)
    );
    escribir(
        &c.raiz,
        "datos/grande.csv",
        &texto(3 * MB as usize / 2, "b"),
    );
    escribir(&c.raiz, "nota.txt", b"nota 2\n");
    let r = c.aplicar(&["datos/grande.csv", "nota.txt"]);
    assert_eq!((r.resumen.versiones, r.resumen.no_conservadas), (2, 1));
    assert_eq!(
        almacenamiento(&c, "grande.csv"),
        [(1, "none".to_string()), (2, "none".to_string())]
    );
    assert_eq!(
        almacenamiento(&c, "nota.txt"),
        [(1, "chunks".to_string()), (2, "chunks".to_string())]
    );
    assert_eq!(
        registro(&c, "purgar"),
        [format!("datos/grande.csv (v1, {SOBRESCRITA})")]
    );
    // El historial no ha crecido por el texto grande (solo la nota, unos bytes).
    let o = Lector::abrir(&c.interna).unwrap().ocupacion().unwrap();
    assert!(o.historial < 64 * 1024, "historial: {}", o.historial);
}

/// Un documento por encima del umbral se guarda por enlace duro: no ocupa historial; si un
/// programa escribe encima, la versión anterior se pierde y queda en el registro.
#[test]
fn documento_grande_por_enlace_y_escrito_encima() {
    let c = preparar_con(
        "documento-grande-h",
        &[],
        &[("plano.docx", documento(2 * MB as usize, 1))],
        Some(MB),
    );
    assert_eq!(almacenamiento(&c, "plano.docx"), [(1, "whole".to_string())]);
    let o = Lector::abrir(&c.interna).unwrap().ocupacion().unwrap();
    assert!(o.historial < 64 * 1024, "historial: {}", o.historial);
    // Escribir encima (mismo archivo, sin temporal): comparte el enlace duro.
    {
        use std::io::Write;
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .truncate(true)
            .open(c.raiz.join("plano.docx"))
            .unwrap();
        f.write_all(&documento(2 * MB as usize, 2)).unwrap();
    }
    let r = c.aplicar(&["plano.docx"]);
    assert_eq!((r.resumen.versiones, r.resumen.no_conservadas), (1, 1));
    assert_eq!(
        registro(&c, "purgar"),
        [format!("plano.docx (v1, {SOBRESCRITA})")]
    );
}

/// Lo que tiene la regla «sin historial» no avisa ni deja «no conservado».
#[test]
fn sin_historial_ni_aviso_ni_registro() {
    let reglas = [Regla {
        patron: "*.log".into(),
        politica: Politica::SinHistorial,
        origen: Origen::Usuario,
        rafaga: None,
    }];
    let c = preparar_con(
        "sin-historial-h",
        &reglas,
        &[("servidor.log", texto(3 * MB as usize / 2, "a"))],
        Some(MB),
    );
    assert!(Lector::abrir(&c.interna)
        .unwrap()
        .grandes()
        .unwrap()
        .is_empty());
    escribir(&c.raiz, "servidor.log", &texto(3 * MB as usize / 2, "b"));
    c.aplicar(&["servidor.log"]);
    assert!(registro(&c, "purgar").is_empty());
}

/// Avisar una vez: lo avisado no vuelve; «No volver a avisar» apaga los avisos; bajar el
/// umbral hace aparecer los que quedan por encima.
#[test]
fn avisos_de_archivo_grande() {
    let c = preparar_con(
        "avisos-h",
        &[],
        &[
            ("a.txt", texto(3 * MB as usize, "a")),
            ("b.txt", texto(3 * MB as usize / 2, "b")),
        ],
        Some(2 * MB),
    );
    let l = Lector::abrir(&c.interna).unwrap();
    let g = l.grandes().unwrap();
    assert_eq!(
        g.iter().map(|x| x.ruta.as_str()).collect::<Vec<_>>(),
        ["a.txt"]
    );
    c.cola()
        .ajustar(Ajuste::GrandesAvisados(vec![(g[0].file_id, g[0].tamano)]))
        .unwrap();
    assert!(l.grandes().unwrap()[0].avisado);
    // Un identificador que no existe no se guarda.
    c.cola()
        .ajustar(Ajuste::GrandesAvisados(vec![([9u8; 16], 1)]))
        .unwrap();
    let n: i64 = l
        .conexion()
        .query_row("SELECT count(*) FROM large_notified", [], |f| f.get(0))
        .unwrap();
    assert_eq!(n, 1);
    // Bajar el umbral (las versiones de antes no cambian): b.txt pasa a estar por encima.
    c.cola().ajustar(Ajuste::UmbralGrande(MB)).unwrap();
    let g = l.grandes().unwrap();
    assert_eq!(
        g.iter()
            .map(|x| (x.ruta.as_str(), x.avisado))
            .collect::<Vec<_>>(),
        [("a.txt", true), ("b.txt", false)]
    );
    assert_eq!(almacenamiento(&c, "b.txt"), [(1, "chunks".to_string())]);
    c.cola().ajustar(Ajuste::AvisarGrandes(false)).unwrap();
    assert!(!l.ajustes().unwrap().avisar_grandes);
}

#[test]
fn marca_del_diario_usn() {
    let c = preparar_con("marca-usn-h", &[], &[("a.txt", b"a\n".to_vec())], None);
    let l = Lector::abrir(&c.interna).unwrap();
    assert_eq!(l.marca_usn().unwrap(), None);
    // El identificador del diario es un u64 entero: no se pierde ningún bit.
    c.cola()
        .ajustar(Ajuste::MarcaUsn {
            diario: u64::MAX - 3,
            usn: 1_234_567,
        })
        .unwrap();
    assert_eq!(l.marca_usn().unwrap(), Some((u64::MAX - 3, 1_234_567)));
    c.cola().ajustar(Ajuste::SinMarcaUsn).unwrap();
    assert_eq!(l.marca_usn().unwrap(), None);
    // Las rutas de la lista con su identificador: la raíz y a.txt (en Linux, el inodo).
    let ids = l.identificadores().unwrap();
    #[cfg(unix)]
    assert!(
        ids.iter().any(|(_, r, carpeta)| r == "a.txt" && !carpeta),
        "{ids:?}"
    );
    let _ = ids;
}
