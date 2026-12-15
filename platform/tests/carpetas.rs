//! Recorrido de carpetas para el alta inicial (HU-1.04, set B de la fase 1), en disco de
//! verdad. En Windows, además, la carpeta interna oculta y con permisos.

#![allow(clippy::unwrap_used)]

use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_platform::carpetas;

/// Cada carpeta llega antes que su contenido, los temporales se cuentan y no se entregan, y
/// los lotes respetan el tamaño pedido.
#[test]
fn hu104_el_recorrido_entrega_carpetas_antes_que_su_contenido() {
    let dir = CarpetaDePrueba::nueva("carpetas-recorrido").unwrap();
    let r = dir.ruta().join("R");
    std::fs::create_dir_all(r.join("a/b/c")).unwrap();
    std::fs::create_dir_all(r.join("vacía")).unwrap();
    std::fs::write(r.join("uno.txt"), b"1").unwrap();
    std::fs::write(r.join("a/dos.txt"), b"22").unwrap();
    std::fs::write(r.join("a/b/c/tres.txt"), b"333").unwrap();
    std::fs::write(r.join("a/~$borrador.docx"), b"x").unwrap();
    std::fs::write(r.join("a/b/Thumbs.db"), b"x").unwrap();
    let mut lotes = Vec::new();
    let res = carpetas::recorrer(&r, 2, &mut |l| {
        lotes.push(l);
        true
    })
    .unwrap();
    assert!(lotes.iter().all(|l| l.len() <= 2));
    let todo: Vec<_> = lotes.concat();
    let rutas: Vec<_> = todo.iter().map(|e| e.ruta.as_str()).collect();
    for (i, e) in todo.iter().enumerate() {
        if let Some((padre, _)) = e.ruta.rsplit_once('/') {
            let j = rutas.iter().position(|r| *r == padre).unwrap();
            assert!(j < i, "{padre} llega antes que {}", e.ruta);
            assert!(todo[j].carpeta);
        }
    }
    let mut ordenadas = rutas.clone();
    ordenadas.sort();
    assert_eq!(
        ordenadas,
        [
            "a",
            "a/b",
            "a/b/c",
            "a/b/c/tres.txt",
            "a/dos.txt",
            "uno.txt",
            "vacía"
        ]
    );
    assert_eq!(
        (res.archivos, res.carpetas, res.bytes, res.excluidos),
        (3, 4, 6, 2)
    );
    let tres = todo.iter().find(|e| e.ruta == "a/b/c/tres.txt").unwrap();
    assert_eq!(tres.tamano, 3);
    assert!(
        tres.mtime_ns > 1_600_000_000_000_000_000,
        "fecha en ns desde 1970"
    );
    assert!(tres.fs_id.is_some());
}

/// Si quien recibe dice que pare, el recorrido para.
#[test]
fn hu104_el_recorrido_se_puede_cancelar() {
    let dir = CarpetaDePrueba::nueva("carpetas-cancelar").unwrap();
    let r = dir.ruta().join("R");
    std::fs::create_dir_all(&r).unwrap();
    for i in 0..10 {
        std::fs::write(r.join(format!("{i}.txt")), b"x").unwrap();
    }
    let mut n = 0;
    let res = carpetas::recorrer(&r, 3, &mut |_| {
        n += 1;
        false
    })
    .unwrap();
    assert!(res.cancelado);
    assert_eq!(n, 1);
}

/// Una raíz que no existe es un error, no un recorrido vacío.
#[test]
fn hu104_una_raiz_que_no_existe_es_un_error() {
    let dir = CarpetaDePrueba::nueva("carpetas-no-existe").unwrap();
    assert!(carpetas::recorrer(&dir.ruta().join("no"), 10, &mut |_| true).is_err());
}

/// El volumen de una carpeta: raíz, sistema de archivos admitido.
#[test]
fn hu104_volumen_de_una_carpeta() {
    let dir = CarpetaDePrueba::nueva("carpetas-volumen").unwrap();
    let v = carpetas::volumen_de(dir.ruta()).unwrap();
    let c = carpetas::canonica(dir.ruta()).unwrap();
    assert!(c.starts_with(&v.raiz), "{c:?} en {:?}", v.raiz);
    assert!(!v.de_red);
    assert!(!v.id.is_empty());
    assert!(
        carpetas::sistemas_admitidos().contains(&v.sistema_archivos),
        "{} (las pruebas se hacen en un disco NTFS)",
        v.sistema_archivos
    );
    #[cfg(windows)]
    {
        assert!(v.id.starts_with(r"\\?\Volume{"), "{}", v.id);
        assert!(v.espacio.is_some());
        assert!(!c.to_string_lossy().starts_with(r"\\?\"));
    }
}

/// Exactamente dos permisos «permitir» con control total: el usuario (por su SID o por el
/// alias que Windows le da, `LA` en GitHub Actions) y el sistema.
#[cfg(windows)]
fn solo_yo_y_el_sistema(sddl: &str, yo: &str) {
    let p = carpetas::permisos_sddl(sddl);
    assert_eq!(p.len(), 2, "solo dos permisos: {sddl}");
    assert!(
        p.iter().all(|x| x.tipo == "A" && x.derechos == "FA"),
        "{sddl}"
    );
    assert!(
        p.iter().any(|x| carpetas::es_titular(&x.titular, yo)),
        "{sddl} sin {yo}"
    );
    assert!(p.iter().any(|x| x.titular == "SY"), "{sddl} sin el sistema");
}

/// La carpeta interna queda oculta y solo para el usuario y el sistema.
#[test]
fn seguridad_la_carpeta_interna_es_oculta_y_privada() {
    let dir = CarpetaDePrueba::nueva("carpetas-interna").unwrap();
    let c = carpetas::preparar_carpeta_interna(dir.ruta()).unwrap();
    assert!(carpetas::oculta(&c).unwrap());
    let p = carpetas::permisos(&c).unwrap();
    #[cfg(windows)]
    {
        let yo = carpetas::usuario_actual().unwrap();
        assert!(p.starts_with("D:P"), "no hereda de arriba: {p}");
        solo_yo_y_el_sistema(&p, &yo);
        // Lo que se crea dentro lo hereda.
        std::fs::create_dir_all(c.join("x")).unwrap();
        let px = carpetas::permisos(&c.join("x")).unwrap();
        solo_yo_y_el_sistema(&px, &yo);
        // Y repetir no falla.
        carpetas::preparar_carpeta_interna(dir.ruta()).unwrap();
    }
    #[cfg(not(windows))]
    assert_eq!(p, "700");
}
