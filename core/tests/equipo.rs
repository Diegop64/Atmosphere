//! Este equipo (HU-1.01, HU-1.02, HU-1.03): identidad, asistente del primer arranque y
//! tamaño de la ventana, sobre una `device.sqlite` de verdad en disco.

#![allow(clippy::unwrap_used)]

use atmosphere_core::equipo::{
    AlmacenIdentidad, Equipo, ErrorEquipo, Modo, Paso, Ventana, ARCHIVO_DEVICE,
};
use atmosphere_core::identidad::{
    self, ErrorFirma, FirmanteIdentidad, IdentidadEnMemoria, TAM_FIRMA, TAM_PUBLICA,
};
use atmosphere_core::pruebas::CarpetaDePrueba;

/// HU-1.02: la identidad se guarda, y al reabrir (como al reiniciar la app) es la misma.
#[test]
fn hu102_la_identidad_se_guarda_y_es_la_misma_al_reabrir() {
    let dir = CarpetaDePrueba::nueva("equipo-identidad").unwrap();
    let chip = IdentidadEnMemoria::nueva().unwrap();
    let huella;
    {
        let e = Equipo::abrir(dir.ruta()).unwrap();
        assert!(e.identidad().unwrap().is_none());
        let i = e
            .registrar_identidad(&chip, AlmacenIdentidad::Hardware, "  PC del salón ")
            .unwrap();
        assert_eq!(i.nombre, "PC del salón");
        assert_eq!(i.publica, chip.publica());
        assert_eq!(i.device_id, identidad::id_de_publica(&chip.publica()));
        assert_eq!(i.almacen, AlmacenIdentidad::Hardware);
        assert_eq!(i.modo, Modo::EntreMisEquipos);
        assert!(
            !i.tiene_clave_admin,
            "D-71: la de administración se crea al emparejar"
        );
        huella = i.huella();
    }
    assert!(dir.ruta().join(ARCHIVO_DEVICE).exists());
    let e = Equipo::abrir(dir.ruta()).unwrap();
    let i = e.identidad().unwrap().unwrap();
    assert_eq!(i.huella(), huella);
    assert_eq!(e.version_esquema().unwrap(), 3);
    e.comprobar_firmante(&chip).unwrap();
}

/// V-11: cerrar a mitad y volver no crea la identidad dos veces (misma huella).
#[test]
fn hu102_registrar_dos_veces_la_misma_clave_no_crea_otra() {
    let dir = CarpetaDePrueba::nueva("equipo-idempotente").unwrap();
    let chip = IdentidadEnMemoria::nueva().unwrap();
    let e = Equipo::abrir(dir.ruta()).unwrap();
    let a = e
        .registrar_identidad(&chip, AlmacenIdentidad::Sistema, "PC")
        .unwrap();
    let b = e
        .registrar_identidad(&chip, AlmacenIdentidad::Sistema, "Otro nombre")
        .unwrap();
    assert_eq!(a, b, "devuelve la que ya había, sin tocarla");
}

/// Cubre: ARQ 9.2 (la identidad no se sustituye en silencio). Otra clave no pisa la guardada.
#[test]
fn seguridad_otra_clave_no_sustituye_la_identidad_guardada() {
    let dir = CarpetaDePrueba::nueva("equipo-otra-clave").unwrap();
    let e = Equipo::abrir(dir.ruta()).unwrap();
    let buena = IdentidadEnMemoria::nueva().unwrap();
    let otra = IdentidadEnMemoria::nueva().unwrap();
    let guardada = e
        .registrar_identidad(&buena, AlmacenIdentidad::Hardware, "PC")
        .unwrap();
    let err = e
        .registrar_identidad(&otra, AlmacenIdentidad::Hardware, "PC")
        .unwrap_err();
    assert!(matches!(err, ErrorEquipo::IdentidadDistinta(ref h) if *h == guardada.huella()));
    // Y al arrancar, un chip con otra clave se detecta.
    let err = e.comprobar_firmante(&otra).unwrap_err();
    assert!(matches!(err, ErrorEquipo::ClaveNoCoincide { .. }), "{err}");
    assert_eq!(e.identidad().unwrap().unwrap(), guardada);
}

/// Un firmante que no cumple el contrato del rasgo común: firma con `s` alto, o firma con
/// otra clave distinta de la que anuncia.
struct FirmanteMalo {
    clave: IdentidadEnMemoria,
    publica: [u8; TAM_PUBLICA],
    s_alto: bool,
}

impl FirmanteIdentidad for FirmanteMalo {
    fn publica(&self) -> [u8; TAM_PUBLICA] {
        self.publica
    }

    fn firmar(&self, mensaje: &[u8]) -> Result<[u8; TAM_FIRMA], ErrorFirma> {
        if !self.s_alto {
            return self.clave.firmar(mensaje);
        }
        // Busca una firma con s alto (sale una de cada dos).
        loop {
            let f = self.clave.firmar_sin_normalizar(mensaje)?;
            if !identidad::es_s_bajo(&f) {
                return Ok(f);
            }
        }
    }
}

/// Cubre: P-13 y ARQ 9.2. No se guarda una identidad cuyo chip firma con `s` alto o con una
/// clave distinta de la que dice tener.
#[test]
fn seguridad_no_se_guarda_una_identidad_que_no_firma_bien() {
    let dir = CarpetaDePrueba::nueva("equipo-firma-mala").unwrap();
    let e = Equipo::abrir(dir.ruta()).unwrap();
    let clave = IdentidadEnMemoria::nueva().unwrap();
    let s_alto = FirmanteMalo {
        publica: clave.publica(),
        clave,
        s_alto: true,
    };
    let err = e
        .registrar_identidad(&s_alto, AlmacenIdentidad::Hardware, "PC")
        .unwrap_err();
    assert!(matches!(err, ErrorEquipo::FirmaNoValida(_)), "{err}");

    let mentirosa = FirmanteMalo {
        clave: IdentidadEnMemoria::nueva().unwrap(),
        publica: IdentidadEnMemoria::nueva().unwrap().publica(),
        s_alto: false,
    };
    let err = e
        .registrar_identidad(&mentirosa, AlmacenIdentidad::Hardware, "PC")
        .unwrap_err();
    assert!(matches!(err, ErrorEquipo::FirmaNoValida(_)), "{err}");
    assert!(e.identidad().unwrap().is_none());
}

/// V-11: el asistente sigue en el paso en que se quedó, y no pasa de «Este equipo» sin
/// identidad.
#[test]
fn hu102_el_asistente_retoma_el_paso_y_no_avanza_sin_identidad() {
    let dir = CarpetaDePrueba::nueva("equipo-asistente").unwrap();
    {
        let e = Equipo::abrir(dir.ruta()).unwrap();
        assert_eq!(e.paso().unwrap(), Paso::Bienvenida);
        assert_eq!(e.poner_paso(Paso::EsteEquipo).unwrap(), Paso::EsteEquipo);
        // Sin identidad, pedir un paso posterior se queda en «Este equipo».
        assert_eq!(e.poner_paso(Paso::Listo).unwrap(), Paso::EsteEquipo);
    }
    let e = Equipo::abrir(dir.ruta()).unwrap();
    assert_eq!(e.paso().unwrap(), Paso::EsteEquipo, "retoma tras cerrar");
    let chip = IdentidadEnMemoria::nueva().unwrap();
    e.registrar_identidad(&chip, AlmacenIdentidad::Hardware, "PC")
        .unwrap();
    assert_eq!(e.poner_paso(Paso::Modo).unwrap(), Paso::Modo);
    drop(e);
    let e = Equipo::abrir(dir.ruta()).unwrap();
    assert_eq!(e.paso().unwrap(), Paso::Modo);
    e.poner_paso(Paso::Terminado).unwrap();
    drop(e);
    // HU-1.02: al reiniciar no vuelve a aparecer el asistente.
    assert_eq!(
        Equipo::abrir(dir.ruta()).unwrap().paso().unwrap(),
        Paso::Terminado
    );
}

/// V-11-E04: «Con un equipo siempre encendido» no se puede elegir.
#[test]
fn hu102_el_modo_nodo_no_se_puede_elegir() {
    let dir = CarpetaDePrueba::nueva("equipo-modo").unwrap();
    let e = Equipo::abrir(dir.ruta()).unwrap();
    let chip = IdentidadEnMemoria::nueva().unwrap();
    e.registrar_identidad(&chip, AlmacenIdentidad::Hardware, "PC")
        .unwrap();
    assert!(matches!(
        e.elegir_modo(Modo::ConNodo),
        Err(ErrorEquipo::ModoNoDisponible)
    ));
    e.elegir_modo(Modo::EntreMisEquipos).unwrap();
    assert_eq!(e.identidad().unwrap().unwrap().modo, Modo::EntreMisEquipos);
}

/// V-13-E08: el nombre se puede cambiar, con las mismas reglas que en el asistente.
/// Cubre: ARQ 9.8 (un nombre con HTML se guarda como texto, sin interpretarlo).
#[test]
fn hu103_cambiar_el_nombre() {
    let dir = CarpetaDePrueba::nueva("equipo-nombre").unwrap();
    let e = Equipo::abrir(dir.ruta()).unwrap();
    let chip = IdentidadEnMemoria::nueva().unwrap();
    e.registrar_identidad(&chip, AlmacenIdentidad::Hardware, "PC")
        .unwrap();
    assert_eq!(e.cambiar_nombre(" Portátil ").unwrap(), "Portátil");
    assert!(e.cambiar_nombre("").is_err());
    assert!(e.cambiar_nombre("a\u{7}b").is_err());
    let raro = "<img src=x onerror=alert(1)>";
    assert_eq!(e.cambiar_nombre(raro).unwrap(), raro);
    assert_eq!(e.identidad().unwrap().unwrap().nombre, raro);
}

/// HU-1.01: el tamaño de la ventana se conserva al cerrar y volver a abrir; un tamaño roto
/// no se guarda ni se usa.
#[test]
fn hu101_el_tamano_de_la_ventana_se_conserva() {
    let dir = CarpetaDePrueba::nueva("equipo-ventana").unwrap();
    {
        let e = Equipo::abrir(dir.ruta()).unwrap();
        assert_eq!(e.ventana().unwrap(), None);
        let v = Ventana {
            ancho: 1280,
            alto: 800,
            maximizada: false,
        };
        assert!(e.guardar_ventana(v).unwrap());
        assert!(!e
            .guardar_ventana(Ventana {
                ancho: 10,
                alto: 10,
                maximizada: false
            })
            .unwrap());
    }
    let e = Equipo::abrir(dir.ruta()).unwrap();
    assert_eq!(
        e.ventana().unwrap(),
        Some(Ventana {
            ancho: 1280,
            alto: 800,
            maximizada: false
        })
    );
    e.guardar_ventana(Ventana {
        ancho: 1000,
        alto: 700,
        maximizada: true,
    })
    .unwrap();
    assert!(e.ventana().unwrap().unwrap().maximizada);
}
