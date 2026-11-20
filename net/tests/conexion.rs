//! TT-0.08: TLS 1.3 mutuo con identidad fijada y flujos multiplexados (set F).
//!
//! Funcionamiento: verificaciones 1 y 3 del plan. Seguridad (D-57): cada exigencia de
//! SEC-10 y SEC-21 tiene un test que intenta saltársela.
#![allow(clippy::unwrap_used)]

mod comun;

use std::sync::Arc;
use std::time::{Duration, SystemTime};

use atmosphere_core::pruebas::CarpetaDePrueba;
use atmosphere_net::canal::{enviar_mensaje, recibir_mensaje, Canal};
use atmosphere_net::identidad::{emitir, VIDA_CERTIFICADO};
use atmosphere_net::tls::{self, configuracion_con, Pares, Politica};
use atmosphere_net::ErrorRed;
use comun::*;
use rustls::sign::CertifiedKey;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn es_rechazo_tls(r: &Result<tls::ConexionTls, ErrorRed>) -> bool {
    matches!(r, Err(ErrorRed::Tls(_)) | Err(ErrorRed::Io(_)))
}

// ---------------------------------------------------------------------------------------
// Funcionamiento
// ---------------------------------------------------------------------------------------

#[tokio::test]
async fn con_la_clave_correcta_se_conectan_y_se_envian_un_mensaje() {
    // Verificación 1 del plan.
    let (_a, _b, mut ca, cb) = par_conectado().await;
    let servidor = tokio::spawn(async move {
        let mut f = ca.aceptar().await.unwrap();
        let m = recibir_mensaje(&mut f, 1024).await.unwrap();
        enviar_mensaje(&mut f, &[b"recibido: ".as_slice(), &m].concat())
            .await
            .unwrap();
        f.shutdown().await.unwrap();
        ca
    });
    let mut f = cb.abrir().await.unwrap();
    enviar_mensaje(&mut f, b"hola desde B").await.unwrap();
    let r = recibir_mensaje(&mut f, 1024).await.unwrap();
    assert_eq!(r, b"recibido: hola desde B");
    drop(f);
    let ca = servidor.await.unwrap();
    cb.cerrar().await.unwrap();
    drop(ca);
}

#[tokio::test]
async fn se_negocia_tls13_con_un_solo_cifrado_y_un_solo_grupo() {
    // Cubre: SEC-10 (c, d), SEC-21.
    let a = Equipo::nuevo();
    let b = Equipo::nuevo();
    let (l, dir) = escuchar().await;
    let srv = aceptar_una(l, a.fijada(&[b.id()]));
    let cli = conectar(&b.fijada(&[a.id()]), dir).await.unwrap();
    let _srv = srv.await.unwrap().unwrap();
    let (_, c) = cli.flujo.get_ref();
    assert_eq!(c.protocol_version(), Some(rustls::ProtocolVersion::TLSv1_3));
    assert_eq!(
        c.negotiated_cipher_suite().unwrap().suite(),
        rustls::CipherSuite::TLS13_AES_128_GCM_SHA256
    );
    assert_eq!(
        c.negotiated_key_exchange_group().unwrap().name(),
        rustls::NamedGroup::X25519
    );
    assert!(!cli.reanudada);
    assert_eq!(c.alpn_protocol(), None);
}

#[tokio::test]
async fn varios_flujos_a_la_vez_llegan_completos() {
    // Verificación 3 del plan: un flujo de mensajes y dos archivos a la vez, por una sola
    // conexión. Los archivos se escriben y se leen en disco (atm-pruebas\temporales).
    let carpeta = CarpetaDePrueba::nueva("set-f-flujos").unwrap();
    let origen1 = carpeta.join("origen-1.bin");
    let origen2 = carpeta.join("origen-2.bin");
    std::fs::write(&origen1, datos(6 << 20, 1)).unwrap();
    std::fs::write(&origen2, datos(5 << 20, 2)).unwrap();

    let (_a, _b, mut ca, cb) = par_conectado().await;
    let destino = carpeta.to_path_buf();
    let receptor = tokio::spawn(async move {
        let mut tareas = Vec::new();
        for _ in 0..3 {
            let mut f = ca.aceptar().await.unwrap();
            let destino = destino.clone();
            tareas.push(tokio::spawn(async move {
                let mut tipo = [0u8; 1];
                f.read_exact(&mut tipo).await.unwrap();
                match tipo[0] {
                    b'M' => {
                        let mut n = 0u32;
                        loop {
                            let m = recibir_mensaje(&mut f, 1024).await.unwrap();
                            if m == b"fin" {
                                break;
                            }
                            assert_eq!(m, format!("mensaje {n}").as_bytes());
                            enviar_mensaje(&mut f, &m).await.unwrap();
                            n += 1;
                        }
                        format!("mensajes:{n}")
                    }
                    t => {
                        let ruta = destino.join(format!("recibido-{}.bin", t as char));
                        let mut arch = tokio::fs::File::create(&ruta).await.unwrap();
                        tokio::io::copy(&mut f, &mut arch).await.unwrap();
                        arch.flush().await.unwrap();
                        format!("archivo:{}", t as char)
                    }
                }
            }));
        }
        let mut hechos = Vec::new();
        for t in tareas {
            hechos.push(t.await.unwrap());
        }
        hechos.sort();
        (hechos, ca)
    });

    async fn enviar_archivo(canal: &Canal, ruta: std::path::PathBuf, tipo: u8) {
        let mut f = canal.abrir().await.unwrap();
        f.write_all(&[tipo]).await.unwrap();
        let mut arch = tokio::fs::File::open(ruta).await.unwrap();
        tokio::io::copy(&mut arch, &mut f).await.unwrap();
        f.shutdown().await.unwrap();
    }
    let mensajes = async {
        let mut f = cb.abrir().await.unwrap();
        f.write_all(b"M").await.unwrap();
        for n in 0..200u32 {
            let m = format!("mensaje {n}");
            enviar_mensaje(&mut f, m.as_bytes()).await.unwrap();
            assert_eq!(recibir_mensaje(&mut f, 1024).await.unwrap(), m.as_bytes());
        }
        enviar_mensaje(&mut f, b"fin").await.unwrap();
    };
    tokio::join!(
        mensajes,
        enviar_archivo(&cb, origen1.clone(), b'1'),
        enviar_archivo(&cb, origen2.clone(), b'2'),
    );
    let (hechos, ca) = receptor.await.unwrap();
    assert_eq!(hechos, ["archivo:1", "archivo:2", "mensajes:200"]);
    for (o, r) in [(&origen1, "recibido-1.bin"), (&origen2, "recibido-2.bin")] {
        let original = std::fs::read(o).unwrap();
        let recibido = std::fs::read(carpeta.join(r)).unwrap();
        assert_eq!(recibido.len(), original.len());
        assert_eq!(sha256(&recibido), sha256(&original), "{r} no llegó igual");
    }
    cb.cerrar().await.unwrap();
    drop(ca);
}

#[tokio::test]
async fn al_cerrar_el_canal_el_otro_lado_se_entera() {
    let (_a, _b, mut ca, cb) = par_conectado().await;
    cb.cerrar().await.unwrap();
    assert!(tokio::time::timeout(Duration::from_secs(5), ca.aceptar())
        .await
        .unwrap()
        .is_none());
}

// ---------------------------------------------------------------------------------------
// Seguridad
// ---------------------------------------------------------------------------------------

#[tokio::test]
async fn un_equipo_con_otra_clave_es_rechazado_en_el_saludo_y_no_recibe_datos() {
    // Verificación 2 del plan. Cubre: SEC-10 (a).
    let a = Equipo::nuevo();
    let b = Equipo::nuevo();
    let intruso = Equipo::nuevo();
    let (l, dir) = escuchar().await;
    // A solo acepta a B. El intruso fija a A (sabe a quién llama), pero A no lo conoce.
    let srv = aceptar_una(l, a.fijada(&[b.id()]));
    let mut r = conectar(&intruso.fijada(&[a.id()]), dir).await;
    let s = srv.await.unwrap();
    assert!(
        matches!(&s, Err(ErrorRed::Tls(rustls::Error::InvalidCertificate(_)))),
        "{s:?}"
    );
    // En TLS 1.3 el cliente puede dar el saludo por terminado antes de que el servidor
    // compruebe su certificado; lo que nunca recibe es un dato de aplicación.
    if let Ok(c) = &mut r {
        let mut buf = [0u8; 16];
        let leido = tokio::time::timeout(Duration::from_secs(2), c.flujo.read(&mut buf)).await;
        assert!(
            !matches!(leido, Ok(Ok(n)) if n > 0),
            "el intruso recibió datos: {leido:?}"
        );
    }
}

#[tokio::test]
async fn un_servidor_con_otra_clave_es_rechazado_por_el_cliente() {
    // Cubre: SEC-10 (a), en el otro sentido: quien conecta tampoco acepta a un desconocido.
    let a = Equipo::nuevo();
    let b = Equipo::nuevo();
    let impostor = Equipo::nuevo();
    let (l, dir) = escuchar().await;
    let srv = aceptar_una(l, impostor.fijada(&[b.id()]));
    let r = conectar(&b.fijada(&[a.id()]), dir).await;
    assert!(
        matches!(&r, Err(ErrorRed::Tls(rustls::Error::InvalidCertificate(_)))),
        "{r:?}"
    );
    assert!(srv.await.unwrap().is_err());
}

#[tokio::test]
async fn el_certificado_copiado_de_un_par_sin_su_clave_se_rechaza() {
    // Cubre: SEC-10 (b). El intruso obtuvo la cadena de B (es pública: B la enseña en cada
    // saludo) y la presenta con una clave suya. La firma del saludo no cuadra.
    let a = Equipo::nuevo();
    let b = Equipo::nuevo();
    let intruso = Equipo::nuevo();
    let copia = CertifiedKey::new(b.certs.cadena.clone(), clave_cargada(&intruso.certs));
    for politica in [
        Politica::Fijada(Pares::con([a.id()])),
        Politica::Emparejamiento,
    ] {
        let (l, dir) = escuchar().await;
        let srv_cfg = if matches!(politica, Politica::Emparejamiento) {
            a.emparejamiento()
        } else {
            a.fijada(&[b.id()])
        };
        let srv = aceptar_una(l, srv_cfg);
        let cfg = configuracion_con(Arc::new(copia.clone()), politica).unwrap();
        let _ = conectar(&cfg, dir).await;
        let s = srv.await.unwrap();
        assert!(matches!(&s, Err(ErrorRed::Tls(_))), "{s:?}");
    }
}

#[tokio::test]
async fn un_certificado_no_firmado_por_la_identidad_fijada_se_rechaza() {
    // Cubre: SEC-10 (a, b). El intruso presenta su propio certificado de conexión (con su
    // clave, así que la firma del saludo cuadra) junto al certificado de identidad de B. La
    // identidad dice "B", pero B no firmó ese certificado.
    let a = Equipo::nuevo();
    let b = Equipo::nuevo();
    let intruso = Equipo::nuevo();
    let cadena = vec![intruso.certs.cadena[0].clone(), b.certs.cadena[1].clone()];
    let mezcla = CertifiedKey::new(cadena, clave_cargada(&intruso.certs));
    let (l, dir) = escuchar().await;
    let srv = aceptar_una(l, a.fijada(&[b.id()]));
    let cfg = configuracion_con(Arc::new(mezcla), Politica::Fijada(Pares::con([a.id()]))).unwrap();
    let _ = conectar(&cfg, dir).await;
    let s = srv.await.unwrap();
    assert!(
        matches!(
            &s,
            Err(ErrorRed::Tls(rustls::Error::InvalidCertificate(
                rustls::CertificateError::BadSignature
            )))
        ),
        "{s:?}"
    );
}

#[tokio::test]
async fn una_cadena_sin_identidad_o_con_eslabones_de_mas_se_rechaza() {
    // Cubre: SEC-10 (a).
    let a = Equipo::nuevo();
    let b = Equipo::nuevo();
    let clave = clave_cargada(&b.certs);
    let c = &b.certs.cadena;
    for cadena in [
        vec![c[0].clone()],
        vec![c[0].clone(), c[1].clone(), c[1].clone()],
    ] {
        let ck = CertifiedKey::new(cadena, clave.clone());
        let (l, dir) = escuchar().await;
        let srv = aceptar_una(l, a.fijada(&[b.id()]));
        let cfg = configuracion_con(Arc::new(ck), Politica::Fijada(Pares::con([a.id()]))).unwrap();
        let _ = conectar(&cfg, dir).await;
        assert!(srv.await.unwrap().is_err());
    }
}

#[tokio::test]
async fn un_certificado_caducado_o_futuro_se_rechaza() {
    // Cubre: SEC-10 (certificados de corta duración).
    let a = Equipo::nuevo();
    let b = Equipo::nuevo();
    let hace_dos_dias = SystemTime::now() - Duration::from_secs(48 * 3600);
    let en_dos_dias = SystemTime::now() + Duration::from_secs(48 * 3600);
    for (desde, esperado) in [
        (hace_dos_dias, rustls::CertificateError::Expired),
        (en_dos_dias, rustls::CertificateError::NotValidYet),
    ] {
        let viejo = emitir(&b.identidad, desde, VIDA_CERTIFICADO).unwrap();
        let (l, dir) = escuchar().await;
        let srv = aceptar_una(l, a.fijada(&[b.id()]));
        let cfg = tls::configuracion(&viejo, Politica::Fijada(Pares::con([a.id()]))).unwrap();
        let _ = conectar(&cfg, dir).await;
        let s = srv.await.unwrap();
        assert!(
            matches!(&s, Err(ErrorRed::Tls(rustls::Error::InvalidCertificate(e))) if *e == esperado),
            "{s:?}"
        );
    }
}

#[tokio::test]
async fn no_hay_reanudacion_aunque_el_cliente_la_pida() {
    // Cubre: SEC-10 (reanudación y tiques desactivados). Un cliente modificado para guardar
    // sesiones conecta dos veces: la segunda vuelve a ser un saludo completo.
    let a = Equipo::nuevo();
    let b = Equipo::nuevo();
    let base = b.fijada(&[a.id()]);
    let mut cliente = (*base.cliente).clone();
    cliente.resumption = rustls::client::Resumption::in_memory_sessions(16);
    let cfg = tls::ConfigTls {
        servidor: base.servidor.clone(),
        cliente: Arc::new(cliente),
    };
    for _ in 0..2 {
        let (l, dir) = escuchar().await;
        let srv = aceptar_una(l, a.fijada(&[b.id()]));
        let mut c = conectar(&cfg, dir).await.unwrap();
        let s = srv.await.unwrap().unwrap();
        assert!(!c.reanudada && !s.reanudada);
        // Un poco de tráfico para que el servidor tuviera ocasión de enviar tiques.
        let mut sf = s.flujo;
        sf.write_all(b"x").await.unwrap();
        let mut b1 = [0u8; 1];
        c.flujo.read_exact(&mut b1).await.unwrap();
    }
}

#[tokio::test]
async fn un_cliente_con_otro_cifrado_u_otro_grupo_no_conecta() {
    // Cubre: SEC-10 (d): un único algoritmo; no se negocia otro.
    let a = Equipo::nuevo();
    let b = Equipo::nuevo();
    let base = b.fijada(&[a.id()]);
    let mut prov = rustls::crypto::ring::default_provider();
    prov.cipher_suites = vec![rustls::crypto::ring::cipher_suite::TLS13_CHACHA20_POLY1305_SHA256];
    let mut prov2 = rustls::crypto::ring::default_provider();
    prov2.kx_groups = vec![rustls::crypto::ring::kx_group::SECP256R1];
    for p in [prov, prov2] {
        let mut cliente = rustls::ClientConfig::builder_with_provider(Arc::new(p))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(tls::Verificador::nuevo(Politica::Fijada(
                Pares::con([a.id()]),
            ))))
            .with_client_auth_cert(b.certs.cadena.clone(), b.certs.clave.clone_key())
            .unwrap();
        cliente.enable_sni = false;
        let cfg = tls::ConfigTls {
            servidor: base.servidor.clone(),
            cliente: Arc::new(cliente),
        };
        let (l, dir) = escuchar().await;
        let srv = aceptar_una(l, a.fijada(&[b.id()]));
        let r = conectar(&cfg, dir).await;
        assert!(es_rechazo_tls(&r), "{r:?}");
        assert!(srv.await.unwrap().is_err());
    }
}

#[tokio::test]
async fn quitar_un_par_lo_deja_fuera_de_la_siguiente_conexion() {
    // Cubre: SEC-10 (la comprobación de pares se repite en cada conexión).
    let a = Equipo::nuevo();
    let b = Equipo::nuevo();
    let pares = Pares::con([b.id()]);
    let cfg_a = tls::configuracion(&a.certs, Politica::Fijada(pares.clone())).unwrap();
    let cfg_b = b.fijada(&[a.id()]);
    let (l, dir) = escuchar().await;
    let srv = aceptar_una(l, cfg_a.clone());
    conectar(&cfg_b, dir).await.unwrap();
    srv.await.unwrap().unwrap();
    pares.quitar(&b.id());
    let (l, dir) = escuchar().await;
    let srv = aceptar_una(l, cfg_a);
    let _ = conectar(&cfg_b, dir).await;
    assert!(srv.await.unwrap().is_err());
}

#[tokio::test]
async fn un_saludo_que_no_llega_se_corta_y_no_bloquea_a_los_demas() {
    // Cubre: SEC-10 (tiempo máximo de saludo antes de autenticar).
    let a = Equipo::nuevo();
    let b = Equipo::nuevo();
    let (l, dir) = escuchar().await;
    let cfg_a = a.fijada(&[b.id()]);
    let servidor = tokio::spawn(async move {
        let mut resultados = Vec::new();
        for _ in 0..2 {
            let (tcp, _) = l.accept().await.unwrap();
            let cfg = cfg_a.clone();
            resultados.push(tokio::spawn(
                async move { tls::aceptar(&cfg, tcp, POCO).await },
            ));
        }
        let mut v = Vec::new();
        for r in resultados {
            v.push(r.await.unwrap());
        }
        v
    });
    // Un cliente que abre TCP y no dice nada.
    let _mudo = tokio::net::TcpStream::connect(dir).await.unwrap();
    // Uno legítimo, después.
    let bueno = conectar(&b.fijada(&[a.id()]), dir).await;
    assert!(bueno.is_ok(), "{bueno:?}");
    let v = servidor.await.unwrap();
    assert!(matches!(v[0], Err(ErrorRed::Tiempo(_))), "{:?}", v[0]);
    assert!(v[1].is_ok());
}

#[tokio::test]
async fn cada_conexion_exporta_un_valor_distinto_e_igual_en_los_dos_lados() {
    // Base del atado al canal de SEC-03: el valor exportado es el mismo en las dos puntas
    // de una conexión y distinto en otra conexión entre los mismos equipos.
    let a = Equipo::nuevo();
    let b = Equipo::nuevo();
    let mut vistos = Vec::new();
    for _ in 0..2 {
        let (l, dir) = escuchar().await;
        let srv = aceptar_una(l, a.fijada(&[b.id()]));
        let c = conectar(&b.fijada(&[a.id()]), dir).await.unwrap();
        let s = srv.await.unwrap().unwrap();
        assert_eq!(c.exportado, s.exportado);
        vistos.push(c.exportado);
    }
    assert_ne!(vistos[0], vistos[1]);
}

#[tokio::test]
async fn un_mensaje_que_anuncia_demasiados_bytes_se_rechaza_sin_reservarlos() {
    let (mut x, mut y) = tokio::io::duplex(64);
    x.write_all(&u32::MAX.to_be_bytes()).await.unwrap();
    let r = recibir_mensaje(&mut y, 1024).await;
    assert!(matches!(r, Err(ErrorRed::Protocolo(_))), "{r:?}");
    drop(x);
}
