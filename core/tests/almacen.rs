//! Tests del almacén por bloques (TT-0.05): funcionamiento, daños y seguridad.
//!
//! Los de seguridad intentan romper las reglas de ARQ 6.1.1 que recoge SEC-31: todo bloque
//! se verifica al leerlo, la descompresión tiene un límite de salida igual al tamaño máximo
//! de bloque, y un índice manipulado nunca hace leer fuera del paquete ni reservar memoria
//! sin límite. Llevan `Cubre: SEC-31` para poder buscarlos.

#![allow(clippy::unwrap_used)]

#[path = "comun/muerte.rs"]
mod muerte;

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use atmosphere_core::almacen::{
    variantes::Azar, Almacen, ErrorAlmacen, Huella, Parametros, CABECERA_REGISTRO,
};
use atmosphere_core::pruebas::CarpetaDePrueba;
use rusqlite::params;

fn carpeta(n: &str) -> CarpetaDePrueba {
    CarpetaDePrueba::nueva(&format!("almacen-{n}")).unwrap()
}

fn azar(n: usize, semilla: u64) -> Vec<u8> {
    let mut v = vec![0u8; n];
    Azar::new(semilla).rellenar(&mut v);
    v
}

fn texto(lineas: usize) -> Vec<u8> {
    let mut az = Azar::new(3);
    let mut s = String::new();
    for i in 0..lineas {
        s.push_str(&format!(
            "línea {i}: el equipo {} guardó la versión {} del informe\n",
            az.siguiente() % 50,
            az.siguiente() % 1000
        ));
    }
    s.into_bytes()
}

/// Almacén con bloques de 16 KB de media y paquetes de 1 MB: pruebas rápidas con varios
/// bloques y varios paquetes.
fn pequeno(d: &CarpetaDePrueba) -> Almacen {
    Almacen::crear(
        &d.join("alm"),
        Parametros {
            tam_paquete: 1024 * 1024,
            ..Parametros::con_medio(16 * 1024)
        },
    )
    .unwrap()
}

fn guardar(alm: &mut Almacen, datos: &[u8]) -> Huella {
    let mut l = alm.lote();
    let g = l.guardar_bytes(datos).unwrap();
    l.confirmar().unwrap();
    g.huella
}

fn reconstruir(alm: &mut Almacen, h: &Huella) -> Vec<u8> {
    let mut v = Vec::new();
    alm.reconstruir(h, &mut v).unwrap();
    v
}

// ---------------------------------------------------------------- funcionamiento

#[test]
fn ida_y_vuelta_de_contenidos_de_todos_los_tamanos() {
    let d = carpeta("ida");
    let mut alm = pequeno(&d);
    let p = alm.parametros();
    let casos: Vec<Vec<u8>> = vec![
        Vec::new(),
        vec![7],
        azar(p.minimo - 1, 1),
        azar(p.maximo, 2),
        azar(p.maximo + 1, 3),
        azar(3 * 1024 * 1024 + 17, 4),
        vec![0u8; 2 * 1024 * 1024],
        texto(20_000),
    ];
    let mut l = alm.lote();
    let huellas: Vec<Huella> = casos
        .iter()
        .map(|c| l.guardar_bytes(c).unwrap().huella)
        .collect();
    l.confirmar().unwrap();
    for (c, h) in casos.iter().zip(&huellas) {
        assert_eq!(h, blake3::hash(c).as_bytes());
        assert_eq!(&reconstruir(&mut alm, h), c, "{} bytes", c.len());
    }
    // También desde un archivo, en streaming.
    let f = d.join("archivo.bin");
    std::fs::write(&f, &casos[5]).unwrap();
    let mut l = alm.lote();
    let g = l.guardar_archivo(&f).unwrap();
    l.confirmar().unwrap();
    assert!(g.ya_existia);
    assert_eq!(g.huella, huellas[5]);
    assert_eq!(g.bytes_nuevos, 0);
}

#[test]
fn guardar_lo_mismo_dos_veces_no_ocupa_mas() {
    let d = carpeta("dos-veces");
    let mut alm = pequeno(&d);
    let c = azar(500_000, 9);
    let mut l = alm.lote();
    let a = l.guardar_bytes(&c).unwrap();
    let b = l.guardar_bytes(&c).unwrap(); // en el mismo lote
    l.confirmar().unwrap();
    assert!(!a.ya_existia && b.ya_existia);
    assert_eq!(b.bytes_nuevos, 0);
    let antes = alm.estadisticas().unwrap();
    let mut l = alm.lote();
    let c2 = l.guardar_bytes(&c).unwrap(); // en otro lote
    l.confirmar().unwrap();
    assert!(c2.ya_existia && c2.bytes_nuevos == 0);
    assert_eq!(alm.estadisticas().unwrap(), antes);
    assert_eq!(antes.contenidos, 1);
}

/// Verificación 2: en texto, una versión con un cambio pequeño ocupa una fracción mínima.
#[test]
fn texto_con_un_cambio_pequeno_ocupa_una_fraccion_minima() {
    let d = carpeta("texto");
    let mut alm = Almacen::crear(&d.join("alm"), Parametros::PROPUESTOS).unwrap();
    let v1 = texto(60_000); // unos 3 MB
    let mut v2 = v1.clone();
    let mitad = v2.len() / 2;
    let p = mitad + v2[mitad..].iter().position(|&b| b == b'\n').unwrap() + 1;
    v2.splice(p..p, b"una linea nueva\n".iter().copied());
    let mut l = alm.lote();
    let g1 = l.guardar_bytes(&v1).unwrap();
    let g2 = l.guardar_bytes(&v2).unwrap();
    l.confirmar().unwrap();
    println!(
        "v1: {} bytes guardados de {}; v2: {} bytes nuevos ({} de {} bloques)",
        g1.bytes_nuevos, g1.tamano, g2.bytes_nuevos, g2.bloques_nuevos, g2.bloques
    );
    assert!(g1.bytes_nuevos < g1.tamano / 2, "zstd debe comprimir texto");
    assert!(
        g2.bloques_nuevos <= 2,
        "{} bloques nuevos",
        g2.bloques_nuevos
    );
    assert!(
        g2.bytes_nuevos * 20 < g1.bytes_nuevos,
        "v2 debe ser < 5 % de v1"
    );
}

/// El corte lo decide el contenido: insertar un byte al principio solo cambia el primer
/// bloque (GUIA-CONCEPTOS 2.3).
#[test]
fn insertar_al_principio_solo_cambia_el_primer_bloque() {
    let d = carpeta("principio");
    let mut alm = pequeno(&d);
    let v1 = azar(2 * 1024 * 1024, 11);
    let mut v2 = v1.clone();
    v2.insert(0, b'!');
    let mut l = alm.lote();
    let g1 = l.guardar_bytes(&v1).unwrap();
    let g2 = l.guardar_bytes(&v2).unwrap();
    l.confirmar().unwrap();
    assert!(g1.bloques > 20);
    assert!(
        g2.bloques_nuevos <= 2,
        "{} bloques nuevos",
        g2.bloques_nuevos
    );
}

#[test]
fn deduplica_entre_archivos_distintos() {
    let d = carpeta("entre");
    let mut alm = pequeno(&d);
    let comun = azar(1024 * 1024, 12);
    let mut a = b"cabecera de A".to_vec();
    a.extend_from_slice(&comun);
    let mut b = comun.clone();
    b.extend_from_slice(b"cola de B");
    let mut l = alm.lote();
    let ga = l.guardar_bytes(&a).unwrap();
    let gb = l.guardar_bytes(&b).unwrap();
    l.confirmar().unwrap();
    assert!(
        gb.bytes_nuevos * 5 < ga.bytes_nuevos,
        "B debe compartir casi todo con A"
    );
    assert_eq!(reconstruir(&mut alm, &gb.huella), b);
}

#[test]
fn un_lote_sin_confirmar_no_deja_rastro() {
    let d = carpeta("sin-confirmar");
    let mut alm = pequeno(&d);
    let h0 = guardar(&mut alm, &azar(200_000, 1));
    let ruta = alm.ruta_paquete(1);
    let tam = std::fs::metadata(&ruta).unwrap().len();
    let h;
    {
        let mut l = alm.lote();
        h = l.guardar_bytes(&azar(300_000, 2)).unwrap().huella;
        assert!(std::fs::metadata(&ruta).unwrap().len() > tam);
    } // se suelta sin confirmar
    assert_eq!(std::fs::metadata(&ruta).unwrap().len(), tam);
    assert!(!alm.tiene_contenido(&h).unwrap());
    // Y se puede seguir guardando, también lo mismo de antes.
    let h2 = guardar(&mut alm, &azar(300_000, 2));
    assert_eq!(h, h2);
    assert_eq!(reconstruir(&mut alm, &h0), azar(200_000, 1));
    assert_eq!(reconstruir(&mut alm, &h2), azar(300_000, 2));
    assert!(alm.verificar().unwrap().bloques_danados.is_empty());
}

#[test]
fn los_paquetes_se_sellan_al_llenarse() {
    let d = carpeta("sellar");
    let mut alm = pequeno(&d);
    let c = azar(5 * 1024 * 1024, 21);
    let h = guardar(&mut alm, &c);
    let e = alm.estadisticas().unwrap();
    assert!(e.paquetes >= 5, "{} paquetes", e.paquetes);
    let sellados: i64 = alm
        .db_para_pruebas()
        .query_row("SELECT COUNT(*) FROM packs WHERE sealed = 1", [], |r| {
            r.get(0)
        })
        .unwrap();
    assert_eq!(sellados as u64, e.paquetes - 1, "todos menos el último");
    for i in 1..=e.paquetes as i64 {
        let tam = std::fs::metadata(alm.ruta_paquete(i)).unwrap().len();
        assert!(tam <= 1024 * 1024 + 256 * 1024 + 64, "paquete {i}: {tam}");
    }
    drop(alm);
    let (mut alm, ap) = Almacen::abrir(&d.join("alm")).unwrap();
    assert!(ap.recortes.is_empty());
    assert_eq!(reconstruir(&mut alm, &h), c);
}

#[test]
fn los_parametros_se_guardan_con_el_almacen() {
    let d = carpeta("param");
    let p = Parametros {
        nivel_zstd: 5,
        ..Parametros::con_medio(32 * 1024)
    };
    drop(Almacen::crear(&d.join("alm"), p).unwrap());
    let (alm, _) = Almacen::abrir(&d.join("alm")).unwrap();
    assert_eq!(alm.parametros(), p);
    // No se crea encima de algo que ya existe.
    assert!(Almacen::crear(&d.join("alm"), p).is_err());
}

// ---------------------------------------------------------------- apagados

/// Verificación 5 (simulada): bytes escritos sin confirmar; al reabrir se recortan.
#[test]
fn tras_un_apagado_se_recorta_al_ultimo_punto_confirmado() {
    let d = carpeta("apagado");
    let mut alm = pequeno(&d);
    let c0 = azar(400_000, 30);
    let h0 = guardar(&mut alm, &c0);
    let confirmado = std::fs::metadata(alm.ruta_paquete(1)).unwrap().len();
    let mut l = alm.lote();
    let h1 = l.guardar_bytes(&azar(300_000, 31)).unwrap().huella;
    l.abandonar_como_si_muriera();
    drop(alm);
    let real = std::fs::metadata(d.join("alm").join("packs").join("000001.pack"))
        .unwrap()
        .len();
    assert!(real > confirmado);

    let (mut alm, ap) = Almacen::abrir(&d.join("alm")).unwrap();
    assert_eq!(ap.recortes, vec![(1, real - confirmado)]);
    assert_eq!(
        std::fs::metadata(alm.ruta_paquete(1)).unwrap().len(),
        confirmado
    );
    assert!(!alm.tiene_contenido(&h1).unwrap());
    assert_eq!(reconstruir(&mut alm, &h0), c0);
    // Se sigue guardando con normalidad detrás de lo confirmado.
    let h2 = guardar(&mut alm, &azar(300_000, 31));
    assert_eq!(h1, h2);
    assert_eq!(reconstruir(&mut alm, &h2), azar(300_000, 31));
    let v = alm.verificar().unwrap();
    assert!(v.bloques_danados.is_empty() && v.contenidos_afectados.is_empty());
}

/// Si el paquete abierto mide menos que lo confirmado, faltan datos: se dice, no se tapa.
#[test]
fn un_paquete_mas_corto_que_lo_confirmado_da_error_al_abrir() {
    let d = carpeta("corto");
    let mut alm = pequeno(&d);
    guardar(&mut alm, &azar(300_000, 40));
    let ruta = alm.ruta_paquete(1);
    drop(alm);
    let f = std::fs::OpenOptions::new().write(true).open(&ruta).unwrap();
    let tam = f.metadata().unwrap().len();
    f.set_len(tam - 100).unwrap();
    drop(f);
    match Almacen::abrir(&d.join("alm")) {
        Err(ErrorAlmacen::PaqueteIncompleto {
            paquete: 1,
            confirmado,
            real,
        }) => {
            assert_eq!((confirmado, real), (tam, tam - 100));
        }
        otro => panic!("se esperaba PaqueteIncompleto: {otro:?}"),
    }
}

/// Proceso hijo de la prueba de muerte: no hace nada salvo que lo lance esa prueba.
#[test]
fn hijo_almacen() {
    let (Ok(dir), Ok(semilla)) = (
        std::env::var(muerte::VAR_ALMACEN),
        std::env::var(muerte::VAR_SEMILLA),
    ) else {
        return;
    };
    muerte::hijo(&PathBuf::from(dir), semilla.parse().unwrap()).unwrap();
}

/// Verificación 5 con procesos de verdad (versión corta; la larga está en fase0_set_d).
#[test]
fn matar_el_proceso_mientras_guarda_no_pierde_nada_confirmado() {
    let d = carpeta("muerte");
    let dir = d.join("alm");
    let exe = std::env::current_exe().unwrap();
    let inf = muerte::bucle(&dir, 6, Duration::from_millis(400), |semilla| {
        Command::new(&exe)
            .args(["hijo_almacen", "--exact", "--test-threads=1"])
            .env(muerte::VAR_ALMACEN, &dir)
            .env(muerte::VAR_SEMILLA, semilla.to_string())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
    })
    .unwrap();
    println!("{inf:?}");
    assert!(inf.fallos.is_empty(), "{:?}", inf.fallos);
    assert_eq!(inf.muertes, 6);
}

// ---------------------------------------------------------------- daños

fn voltear(ruta: &std::path::Path, pos: u64) {
    let mut b = std::fs::read(ruta).unwrap();
    b[pos as usize] ^= 0x40;
    std::fs::write(ruta, b).unwrap();
}

/// Verificación 4: un byte cambiado en un paquete. Se detecta, se dice qué bloque y qué
/// contenidos afecta, y lo demás se sigue reconstruyendo.
#[test]
fn un_byte_cambiado_en_un_paquete_se_detecta_y_se_sabe_a_quien_afecta() {
    for (nombre, a) in [("crudo", azar(600_000, 50)), ("zstd", texto(15_000))] {
        let d = carpeta(&format!("danado-{nombre}"));
        let mut alm = pequeno(&d);
        let b = azar(600_000, 51);
        let ha = guardar(&mut alm, &a);
        let hb = guardar(&mut alm, &b);
        let (lista_a, _) = (alm.manifiesto(&ha).unwrap().1, ());
        let objetivo = lista_a[lista_a.len() / 2].0;
        let (_, pack, off, stored) = alm
            .posiciones()
            .unwrap()
            .into_iter()
            .find(|p| p.0 == objetivo)
            .unwrap();
        voltear(
            &alm.ruta_paquete(pack),
            off + CABECERA_REGISTRO as u64 + stored / 3,
        );

        let v = alm.verificar().unwrap();
        assert_eq!(
            v.bloques_danados.len(),
            1,
            "{nombre}: {:?}",
            v.bloques_danados
        );
        assert_eq!(v.bloques_danados[0].0, objetivo);
        assert_eq!(v.contenidos_afectados, vec![ha], "{nombre}");
        match alm.reconstruir(&ha, &mut Vec::new()) {
            Err(ErrorAlmacen::BloqueDanado { bloque, .. }) => assert_eq!(bloque, objetivo),
            otro => panic!("{nombre}: {otro:?}"),
        }
        assert_eq!(reconstruir(&mut alm, &hb), b);
    }
}

// ---------------------------------------------------------------- seguridad (SEC-31)

/// Prepara un almacén con un contenido de un bloque y devuelve su huella y posición.
fn con_un_bloque(d: &CarpetaDePrueba) -> (Almacen, Huella, i64, u64, u64) {
    let mut alm = pequeno(d);
    let h = guardar(&mut alm, &azar(10_000, 60));
    let (_, pack, off, stored) = alm.posiciones().unwrap()[0];
    (alm, h, pack, off, stored)
}

/// Añade un registro al final del paquete y hace que el índice del bloque `h` apunte a él.
fn apuntar_a_registro_nuevo(
    alm: &Almacen,
    h: &Huella,
    pack: i64,
    tipo: u8,
    hash_reg: &Huella,
    cuerpo: &[u8],
    raw_len: i64,
) {
    use std::io::Write;
    let ruta = alm.ruta_paquete(pack);
    let off = std::fs::metadata(&ruta).unwrap().len();
    let mut f = std::fs::OpenOptions::new()
        .append(true)
        .open(&ruta)
        .unwrap();
    f.write_all(&[tipo]).unwrap();
    f.write_all(hash_reg).unwrap();
    f.write_all(cuerpo).unwrap();
    let stored = (CABECERA_REGISTRO + cuerpo.len()) as i64;
    let db = alm.db_para_pruebas();
    db.execute(
        "UPDATE packs SET size = ?2 WHERE pack_id = ?1",
        params![pack, off as i64 + stored],
    )
    .unwrap();
    db.execute(
        "UPDATE chunks SET offset = ?2, stored_len = ?3, raw_len = ?4 WHERE chunk_hash = ?1",
        params![&h[..], off as i64, stored, raw_len],
    )
    .unwrap();
}

fn espera_danado(r: Result<Vec<u8>, ErrorAlmacen>, contiene: &str) {
    match r {
        Err(ErrorAlmacen::BloqueDanado { motivo, .. }) => {
            assert!(motivo.contains(contiene), "motivo: {motivo}")
        }
        otro => panic!(
            "se esperaba BloqueDanado ({contiene}): {:?}",
            otro.map(|v| v.len())
        ),
    }
}

/// Cubre: SEC-31. Una trama zstd que se descomprime en 64 MB (bomba) no se descomprime:
/// el límite de salida es el tamaño que dice el índice.
#[test]
fn sec31_una_bomba_de_descompresion_se_rechaza() {
    let d = carpeta("bomba");
    let (mut alm, h, pack, _, _) = con_un_bloque(&d);
    let ceros = vec![0u8; 64 * 1024 * 1024];
    // Con el tamaño declarado en la trama.
    let bomba = zstd::bulk::compress(&ceros, 19).unwrap();
    assert!(bomba.len() < 64 * 1024);
    apuntar_a_registro_nuevo(&alm, &h, pack, 1, &h, &bomba, 10_000);
    espera_danado(alm.leer_bloque(&h), "zstd");
    // Sin tamaño declarado (modo streaming): zstd tiene que pararse al llenar el límite.
    let bomba2 = zstd::stream::encode_all(&ceros[..], 19).unwrap();
    apuntar_a_registro_nuevo(&alm, &h, pack, 1, &h, &bomba2, 10_000);
    espera_danado(alm.leer_bloque(&h), "zstd");
    // Y aunque el índice declare el máximo de bloque, la trama sigue pasándose.
    let max = alm.parametros().maximo as i64;
    apuntar_a_registro_nuevo(&alm, &h, pack, 1, &h, &bomba2, max);
    espera_danado(alm.leer_bloque(&h), "zstd");
}

/// Cubre: SEC-31. El índice no puede declarar un bloque más grande que el máximo.
#[test]
fn sec31_un_indice_con_tamanos_imposibles_se_rechaza() {
    let d = carpeta("tamanos");
    let (mut alm, h, _, _, _) = con_un_bloque(&d);
    let max = alm.parametros().maximo as i64;
    let db = alm.db_para_pruebas();
    db.execute(
        "UPDATE chunks SET raw_len = ?2 WHERE chunk_hash = ?1",
        params![&h[..], max + 1],
    )
    .unwrap();
    espera_danado(alm.leer_bloque(&h), "máximo");
    let db = alm.db_para_pruebas();
    db.execute(
        "UPDATE chunks SET raw_len = 10000, stored_len = ?2 WHERE chunk_hash = ?1",
        params![&h[..], i64::MAX],
    )
    .unwrap();
    espera_danado(alm.leer_bloque(&h), "imposible");
    let db = alm.db_para_pruebas();
    db.execute(
        "UPDATE chunks SET stored_len = 5 WHERE chunk_hash = ?1",
        params![&h[..]],
    )
    .unwrap();
    espera_danado(alm.leer_bloque(&h), "imposible");
}

/// Cubre: SEC-31. Un índice que apunta fuera de lo confirmado del paquete no hace leer fuera.
#[test]
fn sec31_un_indice_que_apunta_fuera_del_paquete_no_lee_fuera() {
    let d = carpeta("fuera");
    let (mut alm, h, pack, off, stored) = con_un_bloque(&d);
    let confirmado: i64 = alm
        .db_para_pruebas()
        .query_row("SELECT size FROM packs WHERE pack_id = ?1", [pack], |r| {
            r.get(0)
        })
        .unwrap();
    for (o, s, que) in [
        (confirmado, stored as i64, "confirmados"), // empieza al final
        (off as i64 + 1, stored as i64, "confirmados"), // se pasa por un byte
        (0, stored as i64, "confirmados"),          // pisa la cabecera del paquete
        (i64::MAX - 10, stored as i64, "confirmados"), // enorme
        (-5, stored as i64, "negativo"),
        (off as i64, i64::MAX, "imposible"), // se desbordaría al sumar
    ] {
        let db = alm.db_para_pruebas();
        db.execute(
            "UPDATE chunks SET offset = ?2, stored_len = ?3 WHERE chunk_hash = ?1",
            params![&h[..], o, s],
        )
        .unwrap();
        match alm.leer_bloque(&h) {
            Err(ErrorAlmacen::BloqueDanado { motivo, .. }) => {
                assert!(motivo.contains(que), "offset {o}: {motivo}")
            }
            Err(ErrorAlmacen::IndiceDanado(m)) => assert!(m.contains(que), "offset {o}: {m}"),
            otro => panic!("offset {o}: {:?}", otro.map(|v| v.len())),
        }
    }
    // Un paquete que no existe.
    let db = alm.db_para_pruebas();
    db.execute(
        "UPDATE chunks SET offset = ?2, pack_id = 999 WHERE chunk_hash = ?1",
        params![&h[..], off as i64],
    )
    .ok();
    assert!(alm.leer_bloque(&h).is_err());
}

/// Cubre: SEC-31. Un bloque envenenado (índice que apunta a los datos de otro, o datos que
/// no corresponden a su huella) se detecta al leerlo.
#[test]
fn sec31_un_bloque_envenenado_se_detecta() {
    let d = carpeta("veneno");
    let mut alm = pequeno(&d);
    let ha = guardar(&mut alm, &azar(10_000, 70));
    let hb = guardar(&mut alm, &azar(10_000, 71));
    let pos = alm.posiciones().unwrap();
    let (_, pack_b, off_b, st_b) = pos.iter().copied().find(|p| p.0 == hb).unwrap();
    // El índice de A apunta al registro de B.
    alm.db_para_pruebas()
        .execute(
            "UPDATE chunks SET pack_id = ?2, offset = ?3, stored_len = ?4 WHERE chunk_hash = ?1",
            params![&ha[..], pack_b, off_b as i64, st_b as i64],
        )
        .unwrap();
    espera_danado(alm.leer_bloque(&ha), "otro bloque");
    // Un registro que dice ser A pero lleva otros datos.
    apuntar_a_registro_nuevo(&alm, &ha, pack_b, 0, &ha, &azar(10_000, 71), 10_000);
    espera_danado(alm.leer_bloque(&ha), "huella");
    // Un tipo de registro desconocido.
    apuntar_a_registro_nuevo(&alm, &ha, pack_b, 7, &ha, &azar(10_000, 70), 10_000);
    espera_danado(alm.leer_bloque(&ha), "tipo");
    // B sigue bien.
    assert_eq!(alm.leer_bloque(&hb).unwrap(), azar(10_000, 71));
}

/// Cubre: SEC-31. Manifiestos manipulados dan error, sin pánico ni lecturas raras.
#[test]
fn sec31_un_manifiesto_manipulado_da_error() {
    let d = carpeta("manifiesto");
    let mut alm = pequeno(&d);
    let c = azar(300_000, 80);
    let h = guardar(&mut alm, &c);
    let (_, lista) = alm.manifiesto(&h).unwrap();
    assert!(lista.len() >= 3);
    let original: Vec<u8> = alm
        .db_para_pruebas()
        .query_row(
            "SELECT manifest FROM contents WHERE content_hash = ?1",
            [&h[..]],
            |r| r.get(0),
        )
        .unwrap();
    let n = lista.len() as i64;
    let casos: Vec<(Vec<u8>, i64, i64)> = vec![
        (original[..original.len() - 1].to_vec(), n, 300_000), // cortado
        (original.clone(), n + 1, 300_000),                    // cuenta que no cuadra
        (original.clone(), n, 299_999),                        // suma que no cuadra
        (original[..36].to_vec(), 1, 300_000),                 // 1 bloque con manifiesto
    ];
    for (m, cuenta, tam) in casos {
        alm.db_para_pruebas()
            .execute(
                "UPDATE contents SET manifest = ?2, chunk_count = ?3, size = ?4 WHERE content_hash = ?1",
                params![&h[..], m, cuenta, tam],
            )
            .unwrap();
        assert!(matches!(
            alm.reconstruir(&h, &mut Vec::new()),
            Err(ErrorAlmacen::IndiceDanado(_))
        ));
    }
    // Orden de bloques cambiado: cada bloque está bien, pero el total no.
    let mut cambiado = original.clone();
    let (a, b) = cambiado.split_at_mut(36);
    a.swap_with_slice(&mut b[..36]);
    alm.db_para_pruebas()
        .execute(
            "UPDATE contents SET manifest = ?2, chunk_count = ?3, size = 300000 WHERE content_hash = ?1",
            params![&h[..], cambiado, n],
        )
        .unwrap();
    let r = alm.reconstruir(&h, &mut Vec::new());
    assert!(
        matches!(
            r,
            Err(ErrorAlmacen::ContenidoDanado(_)) | Err(ErrorAlmacen::IndiceDanado(_))
        ),
        "{r:?}"
    );
}

/// Cubre: SEC-31. Un contenido adversario no puede forzar bloques diminutos: todos los
/// bloques (salvo el último) miden al menos el mínimo y ninguno más del máximo.
#[test]
fn sec31_el_troceo_respeta_minimo_y_maximo_con_contenido_adversario() {
    let d = carpeta("adversario");
    let mut alm = pequeno(&d);
    let p = alm.parametros();
    let mut patron = Vec::new();
    for i in 0..(3 * 1024 * 1024) {
        patron.push(if i % 2 == 0 { 0 } else { 0xFF });
    }
    let casos = [
        vec![0u8; 3 * 1024 * 1024],
        patron,
        azar(3 * 1024 * 1024, 90),
        texto(50_000),
    ];
    for c in &casos {
        let h = guardar(&mut alm, c);
        let (_, lista) = alm.manifiesto(&h).unwrap();
        let (ultimo, resto) = lista.split_last().unwrap();
        assert!(resto
            .iter()
            .all(|&(_, l)| l as usize >= p.minimo && l as usize <= p.maximo));
        assert!(ultimo.1 as usize <= p.maximo);
        assert!(lista.len() <= c.len() / p.minimo + 1);
        assert_eq!(reconstruir(&mut alm, &h), *c);
    }
}

/// Cubre: SEC-31. Un archivo de parámetros manipulado (límites fuera de rango) no se acepta:
/// no se puede subir el límite de descompresión editándolo.
#[test]
fn sec31_parametros_manipulados_no_se_aceptan() {
    let d = carpeta("param-mal");
    drop(pequeno(&d));
    let f = d.join("alm").join("parametros.txt");
    let bueno = std::fs::read_to_string(&f).unwrap();
    for malo in [
        bueno.replace("maximo=65536", "maximo=1073741824"),
        bueno.replace("minimo=4096", "minimo=0"),
        "minimo=4096\n".to_string(),
        String::new(),
    ] {
        std::fs::write(&f, &malo).unwrap();
        assert!(
            matches!(
                Almacen::abrir(&d.join("alm")),
                Err(ErrorAlmacen::Parametros(_))
            ),
            "{malo:?}"
        );
    }
}
