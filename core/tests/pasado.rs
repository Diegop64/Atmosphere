//! Viaje en el tiempo, contenido no conservado, protegidos y duplicados (sets N y O de la
//! fase 1: HU-1.32 a HU-1.35, HU-1.38, HU-1.11; `D-88`, `D-89`), con bases, almacén y archivos
//! de verdad. Las baterías `app/tests/fase1_set_n.rs` y `fase1_set_o.rs` lo prueban con la app
//! entera.

#![allow(clippy::unwrap_used)]

mod caso;

use atmosphere_core::actividad::{self, Filtro};
use atmosphere_core::cola::{Cola, Restauracion};
use atmosphere_core::db::rusqlite::params;
use atmosphere_core::espacio::{self};
use atmosphere_core::papelera::{self, ErrorRestaurar};
use atmosphere_core::pasado::{self, Contenido, Diferencia, Elemento, Foto};
use atmosphere_core::proteccion::{self, Proteccion};
use atmosphere_core::reglas::{Origen, Politica, Regla};

use caso::*;

/// Lo que solo miran estas pruebas.
trait Pasado {
    fn listar(&self, n: i64, carpeta: &str) -> Option<Vec<Elemento>>;
    fn nombres(&self, n: i64, carpeta: &str) -> Vec<String>;
    fn uno(&self, n: i64, carpeta: &str, nombre: &str) -> Elemento;
    fn entre(&self, a: i64, b: i64) -> Vec<Diferencia>;
}

impl Pasado for Caso {
    /// Una carpeta en el cambio `n`: cada elemento por su nombre de entonces.
    fn listar(&self, n: i64, carpeta: &str) -> Option<Vec<Elemento>> {
        let l = self.lector();
        let mut f = Foto::nueva(l.conexion(), n).unwrap();
        let mut hoy = Foto::de_hoy(l.conexion()).unwrap();
        // La carpeta, por su ruta de entonces.
        let mut id = f.raiz();
        for t in carpeta.split('/').filter(|t| !t.is_empty()) {
            let (v, _) = f.listar(&mut hoy, &id, 0, u64::MAX).unwrap()?;
            id = v.iter().find(|e| e.nombre == t)?.file_id;
        }
        f.listar(&mut hoy, &id, 0, u64::MAX).unwrap().map(|x| x.0)
    }

    fn nombres(&self, n: i64, carpeta: &str) -> Vec<String> {
        self.listar(n, carpeta)
            .unwrap()
            .into_iter()
            .map(|e| e.nombre)
            .collect()
    }

    fn uno(&self, n: i64, carpeta: &str, nombre: &str) -> Elemento {
        self.listar(n, carpeta)
            .unwrap()
            .into_iter()
            .find(|e| e.nombre == nombre)
            .unwrap()
    }

    fn entre(&self, a: i64, b: i64) -> Vec<Diferencia> {
        pasado::diferencias(self.lector().conexion(), a, b).unwrap()
    }
}

/// HU-1.33: se ve lo que había, donde estaba y como se llamaba; lo borrado después sale, lo
/// creado después no; y de cada cosa se dice cómo está hoy.
#[test]
fn se_ve_la_carpeta_como_estaba() {
    let c = Caso::nuevo(
        "pasado-listar",
        &[
            ("Proyectos/borrador.md", b"uno\n".to_vec()),
            ("Proyectos/igual.md", b"siempre igual\n".to_vec()),
            ("Proyectos/se-va.md", b"a otra carpeta\n".to_vec()),
            ("Proyectos/adios.txt", b"se borra\n".to_vec()),
            ("Otra/x.txt", b"x\n".to_vec()),
        ],
    );
    let n = c.seq();
    paso(1, 4, "se renombra, se mueve, se edita, se borra y se crea");
    c.mover("Proyectos/borrador.md", "Proyectos/informe.md");
    c.cambiar("Proyectos/informe.md", b"uno\ndos\n");
    c.mover("Proyectos/se-va.md", "Otra/se-va.md");
    c.enviar(&["Proyectos/adios.txt"]);
    c.cambiar("Proyectos/nuevo.md", b"nuevo\n");
    paso(2, 4, "la carpeta en el momento de antes");
    assert_eq!(
        c.nombres(n, "Proyectos"),
        ["adios.txt", "borrador.md", "igual.md", "se-va.md"]
    );
    assert_eq!(c.nombres(n, "Otra"), ["x.txt"]);
    let e = c.uno(n, "Proyectos", "borrador.md");
    assert_eq!(e.version.as_ref().unwrap().numero, 1);
    assert_eq!(e.version.as_ref().unwrap().tamano, 4);
    assert!(e.version.as_ref().unwrap().contenido.disponible());
    assert_eq!(e.hoy.ruta.as_deref(), Some("Proyectos/informe.md"));
    assert!(e.hoy.renombrado && !e.hoy.movido && !e.hoy.mismo_contenido);
    assert_eq!(e.hoy.version, Some(2));
    let e = c.uno(n, "Proyectos", "igual.md");
    assert!(e.hoy.mismo_contenido && !e.hoy.renombrado && !e.hoy.movido);
    let e = c.uno(n, "Proyectos", "se-va.md");
    assert!(e.hoy.movido && !e.hoy.renombrado && e.hoy.mismo_contenido);
    assert_eq!(e.hoy.ruta.as_deref(), Some("Otra/se-va.md"));
    let e = c.uno(n, "Proyectos", "adios.txt");
    assert!(e.hoy.ruta.is_none() && e.hoy.en_papelera && !e.hoy.ignorado);
    paso(
        3,
        4,
        "la foto de hoy es la lista de hoy, en cada cambio intermedio cuadra",
    );
    let hoy = c.seq();
    assert_eq!(
        c.nombres(hoy, "Proyectos"),
        ["igual.md", "informe.md", "nuevo.md"]
    );
    assert_eq!(c.nombres(n + 1, "Proyectos")[2], "informe.md");
    assert_eq!(
        c.uno(n + 1, "Proyectos", "informe.md")
            .version
            .unwrap()
            .numero,
        1
    );
    assert_eq!(
        c.uno(n + 2, "Proyectos", "informe.md")
            .version
            .unwrap()
            .numero,
        2
    );
    paso(4, 4, "una carpeta borrada o movida entera");
    c.mover("Proyectos", "Otra/Proyectos");
    let antes = c.seq();
    c.enviar(&["Otra"]);
    assert!(c.nombres(c.seq(), "").is_empty());
    assert_eq!(
        c.nombres(antes, "Otra/Proyectos"),
        ["igual.md", "informe.md", "nuevo.md"]
    );
    assert!(c.listar(c.seq(), "Otra").is_none(), "hoy no está");
    assert_eq!(c.nombres(n, ""), ["Otra", "Proyectos"]);
    let e = c.uno(n, "Proyectos", "igual.md");
    assert!(e.hoy.ruta.is_none() && e.hoy.en_papelera);
    c.registro_correcto();
}

/// V-14-E02: de una hora a su cambio, y al revés.
#[test]
fn una_hora_es_el_ultimo_cambio_hasta_ella() {
    let c = Caso::nuevo("pasado-hora", &[("a.txt", b"1".to_vec())]);
    let mut fechas = Vec::new();
    for i in 0..12u8 {
        std::thread::sleep(std::time::Duration::from_millis(3));
        c.cambiar(&format!("n{i}.txt"), &[b'a', i]);
        fechas.push((c.seq(), espacio::ahora_ms()));
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    let l = c.lector();
    let conn = l.conexion();
    let primera = pasado::fecha_de(conn, 1).unwrap().unwrap();
    assert_eq!(pasado::revision_en(conn, primera - 1).unwrap(), None);
    assert_eq!(pasado::revision_en(conn, primera).unwrap(), Some(1));
    for (seq, ms) in &fechas {
        assert_eq!(pasado::revision_en(conn, *ms).unwrap(), Some(*seq));
        let f = pasado::fecha_de(conn, *seq).unwrap().unwrap();
        assert!(f <= *ms);
        assert_eq!(pasado::revision_en(conn, f).unwrap(), Some(*seq));
        assert_eq!(pasado::revision_en(conn, f - 1).unwrap(), Some(*seq - 1));
    }
    let fin = espacio::ahora_ms() + 1000;
    let v = pasado::linea(conn, primera, fin, 40).unwrap();
    assert_eq!(v.len(), 40);
    assert_eq!(v.iter().sum::<u64>(), u64::try_from(c.seq()).unwrap());
    assert_eq!(*v.last().unwrap(), 0, "nada en el último segundo");
}

/// HU-1.34: lo que cambió entre dos momentos, y coincide con la actividad del periodo.
#[test]
fn diferencias_entre_dos_momentos() {
    let c = Caso::nuevo(
        "pasado-diferencias",
        &[
            ("a/edita.md", b"1\n".to_vec()),
            ("a/renombra.md", b"r\n".to_vec()),
            ("a/mueve.md", b"m\n".to_vec()),
            ("a/mueve y edita.md", b"me\n".to_vec()),
            ("a/borra.md", b"b\n".to_vec()),
            ("a/vuelve.md", b"v\n".to_vec()),
            ("b/uno.txt", b"u\n".to_vec()),
            ("b/dentro/dos.txt", b"d\n".to_vec()),
        ],
    );
    let n = c.seq();
    c.cambiar("a/edita.md", b"1\n2\n");
    c.mover("a/renombra.md", "a/otro nombre.md");
    std::fs::create_dir(c.raiz.join("c")).unwrap();
    c.aplicar(&["c"]);
    c.mover("a/mueve.md", "c/mueve.md");
    c.mover("a/mueve y edita.md", "c/mueve y edita.md");
    c.cambiar("c/mueve y edita.md", b"me\nmas\n");
    // Lo nuevo se escribe antes de borrar: ext4 da a lo siguiente que se crea el identificador
    // de lo que se acaba de borrar (NTFS y APFS no), y parecería lo mismo con otro nombre.
    escribir(&c.raiz, "nueva/x.txt", b"x\n");
    escribir(&c.raiz, "nueva/y/z.txt", b"z\n");
    c.enviar(&["a/borra.md"]);
    c.enviar(&["b"]);
    c.aplicar(&["nueva"]);
    let m = c.seq();
    let v = c.entre(n, m);
    let r = |d: &Diferencia| {
        format!(
            "{}{}{}{} {} -> {} +{}",
            if d.anadido() { "A" } else { "" },
            if d.eliminado() { "E" } else { "" },
            if d.modificado { "M" } else { "" },
            if d.movido { "V" } else { "" },
            d.ruta_a.as_deref().unwrap_or("·"),
            d.ruta_b.as_deref().unwrap_or("·"),
            d.dentro
        )
    };
    let mut lista: Vec<String> = v.iter().map(r).collect();
    lista.sort();
    assert_eq!(
        lista,
        [
            "A · -> c +0",
            "A · -> nueva +3",
            "E a/borra.md -> · +0",
            "E b -> · +3",
            "M a/edita.md -> a/edita.md +0",
            "MV a/mueve y edita.md -> c/mueve y edita.md +0",
            "V a/mueve.md -> c/mueve.md +0",
            "V a/renombra.md -> a/otro nombre.md +0",
        ]
    );
    let ed = v.iter().find(|d| d.ruta() == "a/edita.md").unwrap();
    assert_eq!(
        (ed.version_a, ed.version_b, ed.texto),
        (Some(1), Some(2), true)
    );
    // La actividad del periodo dice lo mismo: cada entrada es una fila de la lista.
    let act = c.actividad(n);
    let cuenta = |t: &str| act.iter().filter(|x| x.0 == t).count();
    assert_eq!(cuenta("anadir"), v.iter().filter(|d| d.anadido()).count());
    assert_eq!(
        cuenta("papelera"),
        v.iter().filter(|d| d.eliminado()).count()
    );
    assert_eq!(cuenta("version"), v.iter().filter(|d| d.modificado).count());
    assert_eq!(
        cuenta("movido") + cuenta("renombrado"),
        v.iter().filter(|d| d.movido).count()
    );
    // Al revés de como fueron: lo que vuelve a estar igual no sale, y lo creado y borrado
    // entre medias, tampoco.
    c.cambiar("a/vuelve.md", b"cambia\n");
    let id = c.id("a/vuelve.md");
    let destino = c.raiz.join("a/vuelve.md");
    let v1 = c.lector().versiones(&id).unwrap().pop().unwrap();
    let tmp = atmosphere_core::cola::preparar_temporal(
        &c.interna,
        &destino,
        &v1.huella.unwrap(),
        &v1.guardado,
    )
    .unwrap();
    assert!(matches!(
        c.cola().restaurar(id, 1, &c.raiz, &tmp).unwrap(),
        Restauracion::Hecha { version: 3, .. }
    ));
    c.cambiar("fugaz.txt", b"f\n");
    c.enviar(&["fugaz.txt"]);
    assert!(c.entre(m, c.seq()).is_empty());
    assert_eq!(c.entre(c.seq(), c.seq()), []);
    // Lo que sale por una regla se distingue de lo borrado.
    let antes = c.seq();
    c.cola()
        .cambiar_reglas(vec![Regla {
            patron: "nueva/".into(),
            politica: Politica::Excluir,
            origen: Origen::Usuario,
            rafaga: None,
        }])
        .unwrap();
    let v = c.entre(antes, c.seq());
    assert_eq!(v.len(), 1);
    assert!(v[0].eliminado() && v[0].por_regla);
    let e = c.uno(antes, "", "nueva");
    assert!(e.hoy.ignorado && !e.hoy.en_papelera);
    assert!(c.uno(antes, "nueva", "x.txt").hoy.ignorado);
}

/// HU-1.35 (y HU-1.32): una foto sobrescrita fuera no se conserva; si hay otra igual se dice
/// cuál; lo demás del pasado sí está.
#[test]
fn lo_que_no_se_conserva_se_dice() {
    let c = Caso::nuevo(
        "pasado-no-conservado",
        &[
            ("Fotos/playa.jpg", jpeg(4000, 1)),
            ("Fotos/monte.jpg", jpeg(4000, 2)),
            ("Fotos/nota.txt", b"nota\n".to_vec()),
            ("Fotos/quieta.jpg", jpeg(4000, 3)),
        ],
    );
    let n = c.seq();
    paso(
        1,
        3,
        "una copia igual, desde el Explorador: duplicado en la actividad",
    );
    escribir(&c.raiz, "copia de monte.jpg", &jpeg(4000, 2));
    // Un texto y un vacío repetidos no se dicen.
    escribir(&c.raiz, "nota (2).txt", b"nota\n");
    c.aplicar(&["copia de monte.jpg", "nota (2).txt"]);
    let l = c.lector();
    let p = actividad::pagina(l.conexion(), &Filtro::default(), None, 10).unwrap();
    let dup: Vec<_> = p
        .entradas
        .iter()
        .filter(|e| e.tipo == "duplicado")
        .collect();
    assert_eq!(dup.len(), 1);
    assert_eq!(dup[0].elemento, "copia de monte.jpg");
    assert_eq!(
        dup[0].duplicado_de,
        Some((c.id("Fotos/monte.jpg"), "Fotos/monte.jpg".into()))
    );
    assert!(dup[0].aviso);
    let solo = |t: &str| {
        let f = Filtro {
            tipos: vec![t.into()],
            ..Filtro::default()
        };
        actividad::pagina(c.lector().conexion(), &f, None, 10)
            .unwrap()
            .total
    };
    assert_eq!((solo("duplicado"), solo("anadir")), (1, 1));
    paso(
        2,
        3,
        "las dos se sobrescriben: queda constancia y se dice qué hay",
    );
    c.cambiar("Fotos/playa.jpg", &jpeg(5000, 8));
    c.cambiar("Fotos/monte.jpg", &jpeg(5000, 9));
    assert_eq!(solo("sobrescrita"), 2);
    let e = c.uno(n, "Fotos", "playa.jpg");
    assert_eq!(e.version.as_ref().unwrap().contenido, Contenido::No);
    assert!(!e.hoy.mismo_contenido && e.hoy.version == Some(2));
    let e = c.uno(n, "Fotos", "monte.jpg");
    assert_eq!(
        e.version.unwrap().contenido,
        Contenido::Copia(c.id("copia de monte.jpg"), "copia de monte.jpg".into())
    );
    assert_eq!(
        c.uno(n, "Fotos", "quieta.jpg").version.unwrap().contenido,
        Contenido::EnDisco("Fotos/quieta.jpg".into())
    );
    assert!(c
        .uno(n, "Fotos", "nota.txt")
        .version
        .unwrap()
        .contenido
        .disponible());
    // La entrada anterior sigue en el historial, sin contenido (V-03-E07).
    let v = c.lector().versiones(&c.id("Fotos/playa.jpg")).unwrap();
    assert_eq!(
        v.iter().map(|x| x.conservada).collect::<Vec<_>>(),
        [false, false]
    );
    paso(
        3,
        3,
        "la copia en la papelera ya no cuenta como duplicado de lo nuevo",
    );
    c.enviar(&["copia de monte.jpg"]);
    c.cambiar("otra copia.jpg", &jpeg(4000, 2));
    assert_eq!(solo("duplicado"), 1);
    c.registro_correcto();
}

/// V-14-E05: un archivo que está en la papelera sale de ella con el contenido de entonces.
#[test]
fn sale_de_la_papelera_como_estaba() {
    let c = Caso::nuevo("pasado-papelera", &[("d/nota.txt", b"v1\n".to_vec())]);
    c.cambiar("d/nota.txt", b"v2 mas larga\n");
    let id = c.id("d/nota.txt");
    c.enviar(&["d"]);
    let antes = c.seq();
    let r = papelera::restaurar_version(c.cola(), &c.raiz, &id, 1, &DiscoStd(&c.raiz)).unwrap();
    assert_eq!((r.ruta.as_str(), r.archivos), ("d/nota.txt", 1));
    assert_eq!(std::fs::read(c.raiz.join("d/nota.txt")).unwrap(), b"v1\n");
    let v = c.lector().versiones(&id).unwrap();
    assert_eq!(v.len(), 3);
    assert!(v[0].actual && v[0].numero == 3 && v[0].restaurada_de == Some(1));
    assert_eq!(c.seq(), antes + 1, "un solo cambio");
    let act: Vec<String> = c.actividad(antes).into_iter().map(|x| x.0).collect();
    assert_eq!(act, ["anadir", "restaurada", "restauracion"]);
    // Con la versión que ya tenía, no se crea otra.
    c.enviar(&["d/nota.txt"]);
    papelera::restaurar_version(c.cola(), &c.raiz, &id, 3, &DiscoStd(&c.raiz)).unwrap();
    assert_eq!(c.lector().versiones(&id).unwrap().len(), 3);
    let g = c.aplicar(&["d/nota.txt"]);
    assert_eq!((g.resumen.versiones, g.resumen.nuevos), (0, 0));
    c.registro_correcto();
}

/// Una foto borrada fuera (sin copia de lo último) no sale; y un documento restaurado es una
/// copia, no un enlace a su versión.
#[test]
fn lo_restaurado_no_estropea_su_version() {
    let pdf = |s: u8| {
        let mut v = b"%PDF-1.7\n".to_vec();
        v.extend((0..3000u32).map(|i| (i % 251) as u8 ^ s));
        v.push(0);
        v
    };
    let c = Caso::nuevo(
        "pasado-copia",
        &[("d.pdf", pdf(1)), ("f.jpg", jpeg(900, 1))],
    );
    let id = c.id("d.pdf");
    // Se guarda con un archivo nuevo (como Office): la v1 se conserva por su enlace.
    std::fs::remove_file(c.raiz.join("d.pdf")).unwrap();
    c.cambiar("d.pdf", &pdf(2));
    c.enviar(&["d.pdf"]);
    papelera::restaurar_version(c.cola(), &c.raiz, &id, 1, &DiscoStd(&c.raiz)).unwrap();
    assert_eq!(std::fs::read(c.raiz.join("d.pdf")).unwrap(), pdf(1));
    // Escribir encima de lo restaurado no toca la v1.
    c.cambiar("d.pdf", &pdf(3));
    let v = c.lector().versiones(&id).unwrap();
    let v1 = v.iter().find(|x| x.numero == 1).unwrap();
    let mut lect = atmosphere_core::almacen::Almacen::para_leer(&c.interna).unwrap();
    assert_eq!(
        lect.contenido(&v1.huella.unwrap(), &v1.guardado).unwrap(),
        pdf(1)
    );
    let f = c.id("f.jpg");
    std::fs::remove_file(c.raiz.join("f.jpg")).unwrap();
    c.aplicar(&["f.jpg"]);
    assert_eq!(
        papelera::restaurar_version(c.cola(), &c.raiz, &f, 1, &DiscoStd(&c.raiz)),
        Err(ErrorRestaurar::NoRecuperable)
    );
}

/// HU-1.38: la marca, lo que se hereda (también lo que llega después) y a qué afecta.
#[test]
fn lo_protegido_se_hereda() {
    let c = Caso::nuevo(
        "proteger",
        &[
            ("Casa/escrituras.pdf", b"%PDF-1.7 x".to_vec()),
            ("Casa/sub/a.txt", b"a".to_vec()),
            ("Fotos/b.txt", b"b".to_vec()),
        ],
    );
    let casa = c.id("Casa");
    let b = c.id("Fotos/b.txt");
    let antes = c.seq();
    assert_eq!(c.cola().proteger(vec![casa, b], true).unwrap(), 2);
    assert_eq!(
        c.cola().proteger(vec![casa], true).unwrap(),
        0,
        "ya lo estaba"
    );
    assert_eq!(c.seq(), antes + 1);
    c.cambiar("Casa/sub/nuevo.txt", b"n");
    let l = c.lector();
    let conn = l.conexion();
    let de = |r: &str| proteccion::de(conn, &c.id(r)).unwrap();
    assert_eq!(de("Casa"), Proteccion::Propia);
    for r in ["Casa/escrituras.pdf", "Casa/sub", "Casa/sub/nuevo.txt"] {
        assert_eq!(de(r), Proteccion::Heredada(casa, "Casa".into()), "{r}");
    }
    assert_eq!(de("Fotos"), Proteccion::No);
    assert!(de("Fotos/b.txt").si());
    let af = |r: &str| -> Vec<String> {
        proteccion::afectados(conn, &[c.id(r)])
            .unwrap()
            .into_iter()
            .map(|p| p.ruta)
            .collect()
    };
    assert_eq!(af("Casa/sub/a.txt"), ["Casa"], "lo protege la de encima");
    assert_eq!(af("Fotos"), ["Fotos/b.txt"], "tiene algo protegido dentro");
    let v = proteccion::lista(conn).unwrap();
    assert_eq!(
        v.iter().map(|p| p.ruta.as_str()).collect::<Vec<_>>(),
        ["Casa", "Fotos/b.txt"]
    );
    assert!(v.iter().all(|p| p.desde_ms.is_some()));
    drop(l);
    // Mover algo fuera de la carpeta protegida lo deja sin protección; quitar la marca, también.
    c.mover("Casa/sub/a.txt", "a.txt");
    assert_eq!(c.cola().proteger(vec![casa], false).unwrap(), 1);
    let l = c.lector();
    assert_eq!(
        proteccion::de(l.conexion(), &c.id("a.txt")).unwrap(),
        Proteccion::No
    );
    assert_eq!(
        proteccion::de(l.conexion(), &c.id("Casa/sub")).unwrap(),
        Proteccion::No
    );
    assert_eq!(proteccion::lista(l.conexion()).unwrap().len(), 1);
    let act: Vec<_> = c
        .actividad(antes)
        .into_iter()
        .filter(|x| x.0.ends_with("protegido"))
        .collect();
    assert_eq!(act.len(), 3);
    // Proteger no aparece como diferencia: nada cambió de sitio ni de contenido.
    assert!(c.entre(antes, antes + 1).is_empty());
    c.registro_correcto();
}

/// HU-1.11: dejar de compartir y volver no cambia la lista ni el historial.
#[test]
fn archivar_y_reanudar() {
    let mut c = Caso::nuevo("archivar", &[("a.txt", b"1".to_vec())]);
    c.cambiar("a.txt", b"2");
    let (seq, id) = (c.seq(), c.id("a.txt"));
    c.cola().archivar(true).unwrap();
    c.cola().archivar(true).unwrap();
    c.cola = None;
    let estado = |c: &Caso| -> String {
        c.lector()
            .conexion()
            .query_row("SELECT state FROM space", [], |f| f.get(0))
            .unwrap()
    };
    assert_eq!(estado(&c), "archivado");
    c.cola = Some(Cola::abrir(&c.interna, EQUIPO).unwrap());
    c.cola().archivar(false).unwrap();
    c.cola().situar("Casa nueva", &c.raiz, None, None).unwrap();
    assert_eq!(estado(&c), "activo");
    assert_eq!(c.lector().datos().unwrap().nombre, "Casa nueva");
    assert_eq!((c.seq(), c.id("a.txt")), (seq, id));
    assert_eq!(c.lector().versiones(&id).unwrap().len(), 2);
    let n: i64 = c
        .lector()
        .conexion()
        .query_row(
            "SELECT count(*) FROM log WHERE action IN (?1, ?2)",
            params!["cerrar_espacio", "abrir_espacio"],
            |f| f.get(0),
        )
        .unwrap();
    assert_eq!(n, 2);
    c.registro_correcto();
}
