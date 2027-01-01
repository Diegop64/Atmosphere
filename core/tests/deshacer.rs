//! Lo que mira «Deshacer» antes de tocar nada (HU-1.47, `D-96`), con bases, almacén y archivos
//! de verdad. La batería `app/tests/fase1_set_s.rs` lo prueba con la app entera.

#![allow(clippy::unwrap_used)]

mod caso;

use atmosphere_core::deshacer::{cambio_desde, en_la_papelera, sitio};

use caso::*;

/// Una carpeta «ha cambiado» si algo de dentro no está como estaba; si vuelve a estarlo, no.
#[test]
fn hu147_cuenta_como_esta_no_lo_que_ha_pasado() {
    let c = Caso::nuevo(
        "deshacer-cambio",
        &[
            ("Nueva/a.md", b"uno\n".to_vec()),
            ("Nueva/dentro/b.md", b"dos\n".to_vec()),
            ("Fuera/c.md", b"tres\n".to_vec()),
        ],
    );
    let nueva = c.id("Nueva");
    let n = c.seq();
    let cambio = || cambio_desde(c.lector().conexion(), &nueva, n).unwrap();
    assert!(!cambio());

    // Lo de fuera no cuenta.
    c.cambiar("Fuera/c.md", b"tres y medio\n");
    assert!(!cambio());

    // Editar algo de dentro, sí; y al volver al contenido de antes, ya no.
    c.cambiar("Nueva/dentro/b.md", b"dos y medio\n");
    assert!(cambio());
    c.cambiar("Nueva/dentro/b.md", b"dos\n");
    assert!(!cambio(), "el mismo contenido, aunque sea la versión 3");

    // Cambiar de nombre, mover fuera y mover dentro; cada cosa, y de vuelta.
    c.mover("Nueva/a.md", "Nueva/z.md");
    assert!(cambio());
    c.mover("Nueva/z.md", "Nueva/a.md");
    assert!(!cambio());
    c.mover("Nueva/dentro/b.md", "Fuera/b.md");
    assert!(cambio(), "algo de menos");
    c.mover("Fuera/b.md", "Nueva/dentro/b.md");
    assert!(!cambio());
    c.mover("Fuera/c.md", "Nueva/c.md");
    assert!(cambio(), "algo de más");
    c.mover("Nueva/c.md", "Fuera/c.md");
    assert!(!cambio());

    // Uno nuevo cuenta; si se borra, no queda nada distinto.
    c.cambiar("Nueva/otro.md", b"otro\n");
    assert!(cambio());
    c.enviar(&["Nueva/otro.md"]);
    assert!(!cambio());

    // Borrar algo que estaba, sí.
    c.enviar(&["Nueva/a.md"]);
    assert!(cambio());
}

/// Dónde está algo y si está en la papelera, él mismo o con su carpeta.
#[test]
fn hu147_donde_esta() {
    let c = Caso::nuevo(
        "deshacer-sitio",
        &[("Uno/a.md", b"a\n".to_vec()), ("Dos/b.md", b"b\n".to_vec())],
    );
    let (uno, a, dos) = (c.id("Uno"), c.id("Uno/a.md"), c.id("Dos"));
    let l = c.lector();
    assert_eq!(
        sitio(l.conexion(), &a).unwrap(),
        Some((uno, "a.md".to_string()))
    );
    c.mover("Uno/a.md", "Dos/A.md");
    assert_eq!(
        sitio(c.lector().conexion(), &a).unwrap(),
        Some((dos, "A.md".to_string()))
    );
    c.enviar(&["Dos"]);
    let l = c.lector();
    assert_eq!(sitio(l.conexion(), &a).unwrap(), None, "con su carpeta");
    assert!(en_la_papelera(l.conexion(), &dos).unwrap());
    assert!(!en_la_papelera(l.conexion(), &a).unwrap());
    let raiz = l.datos().unwrap().raiz_file_id;
    assert_eq!(
        sitio(l.conexion(), &raiz).unwrap(),
        None,
        "la raíz no se mueve"
    );
}
