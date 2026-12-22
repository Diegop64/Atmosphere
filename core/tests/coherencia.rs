//! La comprobación de coherencia (set L de la fase 1, HU-1.42; `D-86`) y la limpieza de
//! temporales del arranque (HU-1.43), con bases, almacén y archivos de verdad. Cada prueba
//! cuenta lo que hace y comprueba los resultados exactos, también lo que no debe salir. La
//! batería `app/tests/fase1_set_l.rs` las prueba con la app entera.

#![allow(clippy::unwrap_used)]

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;

use atmosphere_core::almacen::Almacen;
use atmosphere_core::coherencia::{self, Informe, TipoDiferencia};
use atmosphere_core::cola::{Cola, ElementoDisco};
use atmosphere_core::db::rusqlite::params;
use atmosphere_core::espacio::{self, Lector, NuevoEspacio};
use atmosphere_core::indexar::{self, Opciones, Progreso};
use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_core::reconciliar::{self, EnDisco, Observado};
use atmosphere_core::reglas::{self, Politica, Regla};
use atmosphere_core::temporales;

const EQUIPO: [u8; 32] = [7u8; 32];

fn paso(texto: &str) {
    println!("  · {texto}");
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

/// Un texto de `lineas` líneas distintas (varios bloques de 16 KB).
fn texto(lineas: usize, semilla: u64) -> Vec<u8> {
    let mut v = Vec::new();
    for i in 0..lineas {
        let x = (i as u64)
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(semilla);
        v.extend(format!("línea {i:06} · {x:020} · {:016x}\n", x.rotate_left(17)).as_bytes());
    }
    v
}

struct Caso {
    _dir: CarpetaDePrueba,
    raiz: PathBuf,
    interna: PathBuf,
    cola: Cola,
}

impl Caso {
    fn nuevo(nombre: &str, archivos: &[(&str, Vec<u8>)]) -> Self {
        Self::con_reglas(nombre, archivos, &[])
    }

    fn con_reglas(nombre: &str, archivos: &[(&str, Vec<u8>)], reglas: &[Regla]) -> Self {
        let dir = CarpetaDePrueba::nueva(nombre).unwrap();
        let raiz = dir.ruta().join("Casa");
        std::fs::create_dir_all(&raiz).unwrap();
        for (r, d) in archivos {
            escribir(&raiz, r, d);
        }
        let c = espacio::crear(&NuevoEspacio {
            raiz: &raiz,
            nombre: "Casa",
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
        let caso = Self {
            _dir: dir,
            raiz,
            interna: c.carpeta_interna,
            cola,
        };
        caso.preparar();
        caso
    }

    fn preparar(&self) {
        indexar::indexar(
            &self.cola,
            &self.raiz,
            Opciones::default(),
            &Progreso::default(),
            &AtomicBool::new(false),
            &AtomicBool::new(false),
        )
        .unwrap();
    }

    /// Lo que haría la vigilancia con estas rutas.
    fn aplicar(&self, rutas: &[&str]) {
        let obs: Vec<Observado> = rutas
            .iter()
            .map(|r| Observado {
                ruta: (*r).to_string(),
                disco: en_disco(&self.raiz.join(r)),
            })
            .collect();
        let raiz = self.raiz.clone();
        let g = reconciliar::aplicar(&self.cola, &self.raiz, &obs, &mut |ruta, _| {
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
    }

    fn elementos(&self) -> Vec<ElementoDisco> {
        let reglas = Lector::abrir(&self.interna).unwrap().reglas().unwrap();
        let mut el = Vec::new();
        recorrer(&self.raiz, "", &reglas, &mut el);
        el
    }

    fn comprobar(&self) -> Informe {
        let el = self.elementos();
        coherencia::comprobar(&self.interna, &self.raiz, &el, &mut |_| true).unwrap()
    }

    fn id(&self, ruta: &str) -> [u8; 16] {
        Lector::abrir(&self.interna)
            .unwrap()
            .id_de_ruta(ruta)
            .unwrap()
            .unwrap()
    }
}

fn diferencias(i: &Informe) -> BTreeSet<(String, TipoDiferencia)> {
    i.diferencias
        .iter()
        .map(|d| (d.ruta.clone(), d.tipo))
        .collect()
}

/// Cambia el contenido sin cambiar ni el tamaño ni la fecha (lo que la comparación barata de
/// la vigilancia no ve).
fn reescribir_igual_de_largo(ruta: &Path) {
    let m = std::fs::metadata(ruta).unwrap();
    let fecha = m.modified().unwrap();
    let mut d = std::fs::read(ruta).unwrap();
    d[0] = if d[0] == b'X' { b'Y' } else { b'X' };
    std::fs::write(ruta, &d).unwrap();
    let f = std::fs::File::options().write(true).open(ruta).unwrap();
    f.set_modified(fecha).unwrap();
    drop(f);
    assert_eq!(std::fs::metadata(ruta).unwrap().len(), m.len());
}

#[test]
fn una_carpeta_recien_preparada_es_coherente() {
    println!("HU-1.42: una carpeta compartida recién creada y preparada");
    let c = Caso::nuevo(
        "coh-bien",
        &[
            ("notas.md", texto(3_000, 1)),
            ("docs/informe.txt", texto(500, 2)),
            ("docs/vacio.txt", Vec::new()),
            ("fotos/a.jpg", jpeg(40_000, 3)),
            ("fotos/viaje/b.jpg", jpeg(10_000, 4)),
        ],
    );
    std::fs::create_dir_all(c.raiz.join("vacía")).unwrap();
    c.aplicar(&["vacía"]);
    paso("tres textos (uno vacío), dos fotos y una carpeta vacía");
    escribir(&c.raiz, "notas.md", &texto(3_100, 1));
    c.aplicar(&["notas.md"]);
    paso("notas.md cambia una vez: dos versiones");
    let i = c.comprobar();
    println!("    {i:?}");
    assert!(i.correcta(), "{i:?}");
    assert_eq!(i.archivos, 5);
    assert_eq!(i.carpetas, 4, "docs, fotos, fotos/viaje y vacía");
    assert_eq!(
        i.versiones, 4,
        "las 2 de notas.md y las de los otros dos textos"
    );
    assert_eq!(i.contenidos, 4);
    assert!(i.diferencias.is_empty() && i.danadas.is_empty() && i.lista.is_empty());
    assert!(i.sin_leer.is_empty());
    assert_eq!((i.sin_preparar, i.en_espera), (0, 0));
    paso("correcto: 5 archivos y 4 carpetas iguales en el disco; las 4 versiones con copia se reconstruyen");
    let total: u64 = c.elementos().iter().map(|e| e.tamano).sum();
    assert!(
        i.bytes >= total,
        "lee entero cada archivo ({} de {total})",
        i.bytes
    );
    paso(&format!(
        "leyó {} bytes: al menos los {total} de los archivos",
        i.bytes
    ));
}

#[test]
fn las_diferencias_con_el_disco_se_ven_y_se_arreglan() {
    println!("HU-1.42: lo que no coincide con el disco, y «Arreglar»");
    let c = Caso::nuevo(
        "coh-dif",
        &[
            ("a.txt", texto(200, 1)),
            ("b.txt", texto(200, 2)),
            ("c.txt", texto(200, 3)),
            ("carpeta/uno.txt", texto(10, 4)),
            ("carpeta/dentro/dos.txt", texto(10, 5)),
            ("cambia/x.txt", texto(10, 6)),
        ],
    );
    assert!(c.comprobar().correcta());
    // Lo nuevo se crea antes de borrar nada: en Linux un inodo liberado se reutiliza enseguida
    // y la app lo tomaría por un movimiento (en NTFS el número lleva su secuencia).
    escribir(&c.raiz, "nuevo.txt", b"hola\n");
    let fuera = c.raiz.parent().unwrap().join("fuera-cambia");
    std::fs::write(&fuera, b"ahora soy un archivo\n").unwrap();
    reescribir_igual_de_largo(&c.raiz.join("a.txt"));
    paso("a.txt: otro contenido con el mismo tamaño y la misma fecha");
    std::fs::remove_file(c.raiz.join("b.txt")).unwrap();
    paso("b.txt: borrado sin que la app lo sepa");
    std::fs::remove_dir_all(c.raiz.join("carpeta")).unwrap();
    paso("carpeta/ (con dos archivos y una subcarpeta): borrada");
    paso("nuevo.txt: creado");
    std::fs::remove_dir_all(c.raiz.join("cambia")).unwrap();
    std::fs::rename(&fuera, c.raiz.join("cambia")).unwrap();
    paso("cambia: era una carpeta y ahora es un archivo");
    let i = c.comprobar();
    let esperadas: BTreeSet<(String, TipoDiferencia)> = [
        ("a.txt", TipoDiferencia::Contenido),
        ("b.txt", TipoDiferencia::FaltaEnDisco),
        ("carpeta", TipoDiferencia::FaltaEnDisco),
        ("nuevo.txt", TipoDiferencia::NoEnLista),
        ("cambia", TipoDiferencia::Tipo),
    ]
    .into_iter()
    .map(|(r, t)| (r.to_string(), t))
    .collect();
    assert_eq!(diferencias(&i), esperadas, "{i:?}");
    assert_eq!(
        i.diferencias.len(),
        5,
        "ni repetidas ni lo de dentro de carpeta/"
    );
    assert!(!i.correcta());
    assert!(
        i.danadas.is_empty() && i.lista.is_empty(),
        "el historial está bien: {i:?}"
    );
    paso("salen exactamente esas cinco (carpeta/ una vez, sin lo de dentro); el historial, bien");

    // Repasar con la lista de ahora: nada cambió, siguen las cinco.
    let otra = coherencia::volver_a_mirar(&c.interna, &c.raiz, &c.elementos(), &i).unwrap();
    assert_eq!(diferencias(&otra), esperadas);
    paso("volver a mirar sin cambios: las mismas cinco");

    // «Arreglar»: olvidar lo que se sabía de los de contenido y mirar las rutas.
    let olvidar = coherencia::olvidar_para_arreglar(&i);
    assert_eq!(olvidar, vec![c.id("a.txt")]);
    c.cola.olvidar_disco(olvidar).unwrap();
    let rutas = coherencia::rutas_para_arreglar(&i);
    // «cambia/x.txt» también: lo de dentro de lo que cambió de tipo.
    let rutas: Vec<&str> = rutas.iter().map(String::as_str).collect();
    c.aplicar(&rutas);
    paso("Arreglar: lo que hay en el disco manda");
    let despues = c.comprobar();
    assert!(despues.correcta(), "{despues:?}");
    paso("después, correcto");
    let l = Lector::abrir(&c.interna).unwrap();
    let versiones_a: i64 = l
        .conexion()
        .query_row(
            "SELECT count(*) FROM versions WHERE file_id = ?1",
            params![&c.id("a.txt")[..]],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(
        versiones_a, 2,
        "a.txt guarda una versión con el contenido del disco"
    );
    let en_papelera: i64 = l
        .conexion()
        .query_row("SELECT count(*) FROM entries WHERE deleted = 1", [], |f| {
            f.get(0)
        })
        .unwrap();
    assert_eq!(
        en_papelera, 3,
        "b.txt, carpeta/ y la carpeta «cambia» van a la papelera"
    );
    paso("a.txt tiene su versión nueva; b.txt, carpeta/ y la carpeta «cambia», en la papelera");
}

/// Las versiones que usan un bloque, calculadas aparte (sin `coherencia`): las de los
/// contenidos cuyo manifiesto lo lista o que son ese único bloque.
fn versiones_con_bloque(interna: &Path, bloque: &[u8; 32]) -> BTreeSet<i64> {
    let l = Lector::abrir(interna).unwrap();
    let contenidos: Vec<(Vec<u8>, Option<Vec<u8>>)> = l
        .conexion()
        .prepare("SELECT content_hash, manifest FROM contents WHERE storage = 'chunks'")
        .unwrap()
        .query_map([], |f| Ok((f.get(0)?, f.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let mut usan: HashSet<Vec<u8>> = HashSet::new();
    for (h, m) in contenidos {
        let lo_usa = match m {
            None => h == bloque,
            Some(m) => m.chunks_exact(36).any(|e| &e[..32] == bloque),
        };
        if lo_usa {
            usan.insert(h);
        }
    }
    let filas: Vec<(i64, Vec<u8>)> = l
        .conexion()
        .prepare("SELECT version_id, content_hash FROM versions WHERE storage = 'chunks'")
        .unwrap()
        .query_map([], |f| Ok((f.get::<_, i64>(0)?, f.get::<_, Vec<u8>>(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    filas
        .into_iter()
        .filter(|(_, h)| usan.contains(h))
        .map(|(v, _)| v)
        .collect()
}

#[test]
fn un_bloque_danado_solo_afecta_a_las_versiones_que_lo_usan() {
    println!("HU-1.42: se daña a mano un bloque de un paquete del historial");
    let c = Caso::nuevo(
        "coh-dano",
        &[
            ("largo.txt", texto(8_000, 1)),
            ("otro.txt", texto(8_000, 99)),
            ("corto.txt", b"una linea\n".to_vec()),
        ],
    );
    // largo.txt: tres versiones que cambian solo el final (comparten los primeros bloques).
    for n in 1..=2u64 {
        let mut d = texto(8_000, 1);
        d.extend(texto(50 * n as usize, 1000 + n));
        escribir(&c.raiz, "largo.txt", &d);
        c.aplicar(&["largo.txt"]);
    }
    paso("largo.txt con 3 versiones que comparten el principio; otro.txt y corto.txt, una");
    assert!(c.comprobar().correcta());
    // El primer bloque de largo.txt (lo usan sus tres versiones) y nadie más.
    let l = Lector::abrir(&c.interna).unwrap();
    let (pack, offset, bloque): (i64, i64, Vec<u8>) = l
        .conexion()
        .query_row(
            "SELECT k.pack_id, k.offset, k.chunk_hash FROM chunks k
              WHERE k.chunk_hash = (SELECT substr(c.manifest, 1, 32) FROM contents c
                                     JOIN versions v ON v.content_hash = c.content_hash
                                     JOIN entries e ON e.file_id = v.file_id
                                    WHERE e.name = 'largo.txt' AND v.version_no = 1)",
            [],
            |f| Ok((f.get(0)?, f.get(1)?, f.get(2)?)),
        )
        .unwrap();
    drop(l);
    let bloque: [u8; 32] = bloque.try_into().unwrap();
    let esperadas = versiones_con_bloque(&c.interna, &bloque);
    assert_eq!(esperadas.len(), 3, "lo usan las 3 versiones de largo.txt");
    // Un byte del cuerpo del registro (tras el tipo y la huella).
    let ruta = c.interna.join("packs").join(format!("{pack:06}.pack"));
    let mut datos = std::fs::read(&ruta).unwrap();
    let i = usize::try_from(offset).unwrap() + 1 + 32 + 5;
    datos[i] ^= 0x5A;
    std::fs::write(&ruta, &datos).unwrap();
    paso(&format!(
        "byte {i} del paquete {pack} cambiado (el primer bloque de largo.txt)"
    ));
    let inf = c.comprobar();
    let halladas: BTreeSet<i64> = inf.danadas.iter().map(|d| d.version_id).collect();
    assert_eq!(halladas, esperadas, "{inf:?}");
    assert!(inf.danadas.iter().all(|d| d.ruta == "largo.txt"));
    assert!(
        inf.danadas.iter().all(|d| d.motivo.contains("dañado")),
        "{inf:?}"
    );
    assert_eq!(inf.afectados(), (3, 1));
    assert!(
        inf.diferencias.is_empty(),
        "el archivo actual no está afectado"
    );
    assert!(!inf.correcta());
    paso("señala las 3 versiones de largo.txt (calculadas aparte) y solo esas; el disco, bien");
    // Las demás se reconstruyen.
    let mut lect = Almacen::para_leer(&c.interna).unwrap();
    for nombre in ["otro.txt", "corto.txt"] {
        let (h, s): (Vec<u8>, String) = lect
            .conexion()
            .query_row(
                "SELECT v.content_hash, v.storage FROM versions v JOIN entries e ON e.file_id = v.file_id
                  WHERE e.name = ?1",
                params![nombre],
                |f| Ok((f.get(0)?, f.get(1)?)),
            )
            .unwrap();
        let h: [u8; 32] = h.try_into().unwrap();
        let d = lect.contenido(&h, &s).unwrap();
        assert_eq!(d, std::fs::read(c.raiz.join(nombre)).unwrap());
    }
    paso("otro.txt y corto.txt se reconstruyen idénticos");
    // Volver a mirar no lo arregla: sigue dañado.
    let otra = coherencia::volver_a_mirar(&c.interna, &c.raiz, &c.elementos(), &inf).unwrap();
    let siguen: BTreeSet<i64> = otra.danadas.iter().map(|d| d.version_id).collect();
    assert_eq!(siguen, esperadas);
    paso("volver a mirar: siguen las mismas tres");
}

#[test]
fn cancelar_para_la_comprobacion() {
    println!("HU-1.42: «Cancelar» a mitad");
    let c = Caso::nuevo(
        "coh-cancelar",
        &[("a.txt", texto(20_000, 1)), ("b.txt", texto(20_000, 2))],
    );
    let el = c.elementos();
    let mut veces = 0u32;
    let i = coherencia::comprobar(&c.interna, &c.raiz, &el, &mut |_| {
        veces += 1;
        veces < 2
    })
    .unwrap();
    assert!(i.cancelada);
    assert!(!i.correcta(), "una comprobación cancelada no es correcta");
    paso("se para en cuanto el avance dice que no; queda «cancelada» y no «correcta»");
}

#[test]
fn hu143_limpiar_los_temporales_que_sobran() {
    println!("HU-1.43: los temporales que deja la app si se cierra de golpe");
    let c = Caso::nuevo("coh-tmp", &[("sub/a.txt", texto(10, 1))]);
    let otro = 4_000_000_001u32;
    let yo = std::process::id();
    let sobran = [
        format!("sub/.a.txt.atm-sust-{otro}-1.tmp"),
        format!(".a.txt.atm-apartado-{otro}-2.tmp"),
        format!(".atm-restaurar-{otro}-3"),
    ];
    let quedan = [
        // de este proceso
        format!("sub/.a.txt.atm-sust-{yo}-9.tmp"),
        // de una intención abierta (una restauración de la papelera a medias)
        format!(".atm-restaurar-{otro}-4"),
        // parecidos, pero no de la app
        format!("sub/a.txt.atm-sust-{otro}-1.tmp"),
        "sub/notas.tmp".to_string(),
    ];
    for r in sobran.iter().chain(&quedan) {
        if r.contains(".atm-restaurar-") {
            std::fs::create_dir_all(c.raiz.join(r).join("dentro")).unwrap();
            escribir(&c.raiz, &format!("{r}/dentro/x.txt"), b"x");
        } else {
            escribir(&c.raiz, r, b"temporal");
        }
    }
    let h = |s: &str| s.bytes().map(|b| format!("{b:02x}")).collect::<String>();
    let abierta = c.raiz.join(&quedan[1]);
    let carga = format!(
        "temporal={}\nhacia={}\nruta={}\n",
        h(&abierta.to_string_lossy()),
        h(&c.raiz.join("x").to_string_lossy()),
        h("x")
    );
    c.cola
        .apuntar_intencion(
            atmosphere_core::papelera::INTENCION_PAPELERA,
            None,
            carga.into_bytes(),
        )
        .unwrap();
    paso("tres temporales de otro proceso, uno de este, uno de una intención abierta y dos que no son de la app");
    let l = Lector::abrir(&c.interna).unwrap();
    let todas: Vec<&str> = sobran.iter().chain(&quedan).map(String::as_str).collect();
    let r = temporales::limpiar(l.conexion(), &c.raiz, todas).unwrap();
    let borrados: BTreeSet<String> = r.borrados.into_iter().collect();
    assert_eq!(borrados, sobran.iter().cloned().collect::<BTreeSet<_>>());
    assert!(r.fallidos.is_empty());
    for s in &sobran {
        assert!(!c.raiz.join(s).exists(), "{s}");
    }
    for q in &quedan {
        assert!(c.raiz.join(q).exists(), "{q} no se tenía que borrar");
    }
    paso("borra exactamente los tres de otro proceso sin intención; los demás siguen");
}

#[test]
fn lo_ignorado_por_una_regla_no_es_un_fallo() {
    println!("HU-1.42: una carpeta ignorada por una regla desde que se creó");
    let reglas = vec![Regla {
        patron: "excluida/".into(),
        politica: Politica::Excluir,
        origen: reglas::Origen::Usuario,
        rafaga: None,
    }];
    let c = Caso::con_reglas(
        "coh-regla",
        &[
            ("a.txt", texto(100, 1)),
            ("excluida/x.txt", texto(100, 2)),
            ("excluida/dentro/y.txt", texto(100, 3)),
        ],
        &reglas,
    );
    paso("«excluida/» entra solo como su entrada más alta, retirada para los demás equipos");
    let i = c.comprobar();
    assert!(i.correcta(), "{i:?}");
    assert_eq!(
        (i.archivos, i.carpetas),
        (1, 0),
        "lo ignorado no se compara"
    );
    paso("correcto: ni lo de dentro sale como «no está en la lista», ni su fila retirada como un fallo");
    // Pero una entrada que no dice lo mismo que su fila vigente sí es un fallo (la fila no se
    // puede tocar: `entry_revs` es de solo añadir; se cambia la entrada a mano).
    let db =
        atmosphere_core::db::rusqlite::Connection::open(c.interna.join("space.sqlite")).unwrap();
    db.execute(
        "UPDATE entries SET name = 'otro.txt' WHERE name = 'a.txt'",
        [],
    )
    .unwrap();
    drop(db);
    let i = c.comprobar();
    assert_eq!(i.lista.len(), 1, "{i:?}");
    assert!(
        i.lista[0].starts_with(
            "1 revisiones vigentes que no dicen lo mismo que la entrada: «otro.txt» (nombre «a.txt»)"
        ),
        "{i:?}"
    );
    assert_eq!(
        diferencias(&i),
        [
            ("a.txt".to_string(), TipoDiferencia::NoEnLista),
            ("otro.txt".to_string(), TipoDiferencia::FaltaEnDisco)
        ]
        .into_iter()
        .collect()
    );
    paso("con la entrada de a.txt renombrada a mano: la fila vigente no dice lo mismo, y el disco tampoco");
}
