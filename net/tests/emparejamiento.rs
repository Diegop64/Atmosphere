//! TT-0.07: emparejamiento con CPace atado al canal TLS (set F).
//!
//! Funcionamiento: verificaciones 4 y 5 del plan. Seguridad (D-57): cada punto de SEC-03
//! que toca este set tiene un test que intenta saltárselo.
#![allow(clippy::unwrap_used)]

mod comun;

use std::time::Duration;

use atmosphere_net::cpace::{Cpace, Papel};
use atmosphere_net::emparejamiento::{
    esperar, identificador_de_canal, mostrar, teclear, unirse, Aviso, Codigo, Emparejado,
    FalloEmparejamiento, Ventana, MAX_QUEMADOS, VIDA_VENTANA,
};
use atmosphere_net::identidad::IdEquipo;
use atmosphere_net::ErrorRed;
use comun::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

/// Tarea del equipo que muestra el código: su resultado y cómo quedó la ventana.
type TareaVentana = tokio::task::JoinHandle<(Result<Emparejado, ErrorRed>, Ventana)>;

/// El equipo A abre una ventana y espera; devuelve la tarea y un canal con los avisos.
fn abrir_ventana(
    a: &Equipo,
    l: tokio::net::TcpListener,
) -> (TareaVentana, mpsc::UnboundedReceiver<Aviso>) {
    let cfg = a.emparejamiento();
    let id = a.id();
    let (tx, rx) = mpsc::unbounded_channel();
    let tarea = tokio::spawn(async move {
        let mut v = Ventana::abrir(VIDA_VENTANA).unwrap();
        let r = esperar(&l, &cfg, &mut v, id, |aviso| {
            let _ = tx.send(aviso);
        })
        .await;
        (r, v)
    });
    (tarea, rx)
}

async fn siguiente_codigo(rx: &mut mpsc::UnboundedReceiver<Aviso>) -> Codigo {
    loop {
        match tokio::time::timeout(Duration::from_secs(10), rx.recv())
            .await
            .unwrap()
        {
            Some(Aviso::Codigo(c)) => return Codigo::desde_texto(&c).unwrap(),
            Some(_) => continue,
            None => panic!("la ventana se cerró sin dar código"),
        }
    }
}

/// Un código distinto de `c`.
fn otro_codigo(c: &Codigo) -> Codigo {
    let s = c.para_mostrar().replace(' ', "");
    let primero = if s.starts_with('0') { '1' } else { '0' };
    Codigo::desde_texto(&format!("{primero}{}", &s[1..])).unwrap()
}

// ---------------------------------------------------------------------------------------
// Funcionamiento
// ---------------------------------------------------------------------------------------

#[tokio::test]
async fn con_el_mismo_codigo_los_dos_obtienen_la_misma_clave() {
    // Verificación 4 del plan, de punta a punta: TLS sin fijar, canal, CPace, confirmación;
    // después, una conexión normal con las identidades aprendidas.
    let a = Equipo::nuevo();
    let b = Equipo::nuevo();
    let (l, dir) = escuchar().await;
    let (tarea, mut avisos) = abrir_ventana(&a, l);
    let codigo = siguiente_codigo(&mut avisos).await;
    let eb = unirse(&b.emparejamiento(), dir, &codigo, b.id())
        .await
        .unwrap();
    let (ea, _) = tarea.await.unwrap();
    let ea = ea.unwrap();
    assert_eq!(ea.otro, b.id());
    assert_eq!(eb.otro, a.id());
    assert_eq!(*ea.secreto, *eb.secreto);
    assert_eq!(ea.huella(), eb.huella());

    // Ya emparejados: cada uno fija al otro y se conectan.
    let (l, dir) = escuchar().await;
    let srv = aceptar_una(l, a.fijada(&[ea.otro]));
    let c = conectar(&b.fijada(&[eb.otro]), dir).await.unwrap();
    assert_eq!(c.otro, a.id());
    assert_eq!(srv.await.unwrap().unwrap().otro, b.id());
}

#[tokio::test]
async fn cada_emparejamiento_da_un_secreto_distinto() {
    let mut huellas = Vec::new();
    for _ in 0..2 {
        let a = Equipo::nuevo();
        let b = Equipo::nuevo();
        let (l, dir) = escuchar().await;
        let (tarea, mut avisos) = abrir_ventana(&a, l);
        let codigo = siguiente_codigo(&mut avisos).await;
        let eb = unirse(&b.emparejamiento(), dir, &codigo, b.id())
            .await
            .unwrap();
        tarea.await.unwrap().0.unwrap();
        huellas.push(eb.huella());
    }
    assert_ne!(huellas[0], huellas[1]);
}

// ---------------------------------------------------------------------------------------
// Seguridad
// ---------------------------------------------------------------------------------------

#[tokio::test]
async fn con_un_codigo_distinto_fallan_los_dos_y_el_codigo_se_quema() {
    // Verificación 5 del plan. Cubre: SEC-03 (2: confirmación en ambos sentidos; 5: un fallo
    // quema el código).
    let a = Equipo::nuevo();
    let b = Equipo::nuevo();
    let (l, dir) = escuchar().await;
    let (tarea, mut avisos) = abrir_ventana(&a, l);
    let bueno = siguiente_codigo(&mut avisos).await;
    let r = unirse(&b.emparejamiento(), dir, &otro_codigo(&bueno), b.id()).await;
    assert!(
        matches!(
            r,
            Err(ErrorRed::Emparejamiento(FalloEmparejamiento::NoCoincide))
        ),
        "{r:?}"
    );
    // A también falló (lo avisa) y ha generado otro código.
    let mut fallo_en_a = false;
    let nuevo = loop {
        match avisos.recv().await.unwrap() {
            Aviso::Intento(_) => fallo_en_a = true,
            Aviso::Codigo(c) => break Codigo::desde_texto(&c).unwrap(),
            Aviso::SaludoFallido(e) => panic!("{e}"),
        }
    };
    assert!(fallo_en_a);
    assert_ne!(nuevo, bueno, "el código quemado no puede volver a valer");
    // El código antiguo, aunque fuera el bueno, ya no sirve.
    let r = unirse(&b.emparejamiento(), dir, &bueno, b.id()).await;
    assert!(r.is_err(), "{r:?}");
    // Con el nuevo, sí (tercer intento: aún no se ha cerrado la ventana).
    let nuevo2 = siguiente_codigo(&mut avisos).await;
    unirse(&b.emparejamiento(), dir, &nuevo2, b.id())
        .await
        .unwrap();
    let (r, v) = tarea.await.unwrap();
    r.unwrap();
    assert_eq!(v.quemados(), 2);
}

#[tokio::test]
async fn tres_codigos_quemados_cierran_la_ventana() {
    // Cubre: SEC-03 (5).
    let a = Equipo::nuevo();
    let intruso = Equipo::nuevo();
    let (l, dir) = escuchar().await;
    let (tarea, mut avisos) = abrir_ventana(&a, l);
    for _ in 0..MAX_QUEMADOS {
        let c = siguiente_codigo(&mut avisos).await;
        let r = unirse(
            &intruso.emparejamiento(),
            dir,
            &otro_codigo(&c),
            intruso.id(),
        )
        .await;
        assert!(r.is_err());
    }
    let (r, v) = tarea.await.unwrap();
    assert!(
        matches!(
            r,
            Err(ErrorRed::Emparejamiento(
                FalloEmparejamiento::VentanaCerrada
            ))
        ),
        "{r:?}"
    );
    assert_eq!(v.quemados(), MAX_QUEMADOS);
    assert!(v.codigo().is_none());
}

/// Une dos extremos con un relé que copia y graba los bytes en los dos sentidos.
async fn con_rele(
    a_lado: tokio::io::DuplexStream,
    b_lado: tokio::io::DuplexStream,
) -> tokio::task::JoinHandle<Vec<u8>> {
    tokio::spawn(async move {
        let (mut ar, mut aw) = tokio::io::split(a_lado);
        let (mut br, mut bw) = tokio::io::split(b_lado);
        let ida = tokio::spawn(async move {
            let mut g = Vec::new();
            let mut buf = [0u8; 4096];
            while let Ok(n) = ar.read(&mut buf).await {
                if n == 0 || bw.write_all(&buf[..n]).await.is_err() {
                    break;
                }
                g.extend_from_slice(&buf[..n]);
            }
            g
        });
        let vuelta = tokio::spawn(async move {
            let mut g = Vec::new();
            let mut buf = [0u8; 4096];
            while let Ok(n) = br.read(&mut buf).await {
                if n == 0 || aw.write_all(&buf[..n]).await.is_err() {
                    break;
                }
                g.extend_from_slice(&buf[..n]);
            }
            g
        });
        let mut todo = ida.await.unwrap();
        todo.extend(vuelta.await.unwrap());
        todo
    })
}

fn contiene(pajar: &[u8], aguja: &[u8]) -> bool {
    pajar.windows(aguja.len()).any(|w| w == aguja)
}

#[tokio::test]
async fn el_codigo_no_viaja_y_lo_enviado_no_permite_comprobarlo_sin_los_escalares() {
    // Verificación 5 del plan ("ninguno aprende el código del otro"). Cubre: SEC-03.
    let ida = IdEquipo([0xA1; 32]);
    let idb = IdEquipo([0xB2; 32]);
    let sid = [7u8; 32];
    let bueno = Codigo::desde_texto("2468 1357").unwrap();
    let malo = Codigo::desde_texto("2468 1358").unwrap();
    let (mut ta, ra) = tokio::io::duplex(1 << 16);
    let (mut tb, rb) = tokio::io::duplex(1 << 16);
    let grabacion = con_rele(ra, rb).await;
    let (r1, r2) = tokio::join!(
        teclear(&mut ta, &malo, idb, ida, &sid),
        mostrar(&mut tb, &bueno, ida, idb, &sid),
    );
    assert!(r1.is_err() && r2.is_err());
    drop(ta);
    drop(tb);
    let g = grabacion.await.unwrap();
    assert!(!g.is_empty());
    for codigo in [
        &b"24681357"[..],
        b"24681358",
        b"2468 1357",
        b"2468",
        b"1357",
    ] {
        assert!(
            !contiene(&g, codigo),
            "aparece {:?}",
            String::from_utf8_lossy(codigo)
        );
    }
    for h in [&ring::digest::SHA256, &ring::digest::SHA512] {
        assert!(!contiene(&g, ring::digest::digest(h, b"24681357").as_ref()));
    }
    // Quien grabó todo y además conoce el código bueno no puede reproducir la etiqueta de
    // B: le falta el escalar secreto. Se intenta con escalares al azar y nunca cuadra.
    let yb_tb = &g[g.len() - (1 + 32 + 64)..];
    assert_eq!(yb_tb[0], 2, "la grabación termina con la respuesta de B");
    let (yb, tb) = yb_tb[1..].split_at(32);
    let ci = identificador_de_canal(&idb, &ida);
    for _ in 0..20 {
        let (obs, _) = Cpace::empezar(Papel::Iniciador, b"24681357", &ci, &sid, b"").unwrap();
        let acuerdo = obs.terminar(yb, b"").unwrap();
        assert!(acuerdo.comprobar(tb).is_err());
    }
}

#[tokio::test]
async fn un_intermediario_que_reenvia_todo_no_consigue_emparejar() {
    // Cubre: SEC-03 (atado al canal). M se pone en medio con dos conexiones TLS (una con
    // cada equipo) y reenvía los mensajes de CPace sin tocarlos. A y B usan el código
    // correcto, pero cada uno ve otro canal (otro valor exportado) y otra identidad (la de
    // M): los dos fallan, y M no aprende nada que le sirva.
    let a = Equipo::nuevo();
    let b = Equipo::nuevo();
    let m = Equipo::nuevo();
    let codigo = Codigo::nuevo().unwrap();

    let (la, dir_a) = escuchar().await;
    let (lm, dir_m) = escuchar().await;
    let cfg_a = a.emparejamiento();
    let ida = a.id();
    let c_a = codigo.clone();
    let lado_a = tokio::spawn(async move {
        let (tcp, _) = la.accept().await.unwrap();
        let mut con = atmosphere_net::tls::aceptar(&cfg_a, tcp, Duration::from_secs(5))
            .await
            .unwrap();
        mostrar(&mut con.flujo, &c_a, ida, con.otro, &con.exportado).await
    });
    let cfg_m = m.emparejamiento();
    let rele = tokio::spawn(async move {
        let (tcp, _) = lm.accept().await.unwrap();
        let mut de_b = atmosphere_net::tls::aceptar(&cfg_m, tcp, Duration::from_secs(5))
            .await
            .unwrap();
        let mut a_a = atmosphere_net::tls::conectar(&cfg_m, dir_a, Duration::from_secs(5))
            .await
            .unwrap();
        let _ = tokio::io::copy_bidirectional(&mut de_b.flujo, &mut a_a.flujo).await;
    });
    let cfg_b = b.emparejamiento();
    let mut con_b = atmosphere_net::tls::conectar(&cfg_b, dir_m, Duration::from_secs(5))
        .await
        .unwrap();
    assert_eq!(con_b.otro, m.id(), "B ve la identidad de M, no la de A");
    let rb = teclear(
        &mut con_b.flujo,
        &codigo,
        b.id(),
        con_b.otro,
        &con_b.exportado,
    )
    .await;
    let ra = lado_a.await.unwrap();
    assert!(rb.is_err(), "{rb:?}");
    assert!(ra.is_err(), "{ra:?}");
    drop(con_b);
    let _ = tokio::time::timeout(Duration::from_secs(5), rele).await;
}

#[tokio::test]
async fn un_equipo_no_puede_emparejarse_consigo_mismo() {
    let id = IdEquipo([5; 32]);
    let c = Codigo::nuevo().unwrap();
    let (mut x, mut y) = tokio::io::duplex(4096);
    let (r1, r2) = tokio::join!(
        teclear(&mut x, &c, id, id, &[0; 32]),
        mostrar(&mut y, &c, id, id, &[0; 32]),
    );
    for r in [r1, r2] {
        assert!(
            matches!(
                r,
                Err(ErrorRed::Emparejamiento(
                    FalloEmparejamiento::MismoEquipo | FalloEmparejamiento::AbortadoPorElOtro
                ))
            ),
            "{r:?}"
        );
    }
}

/// Envía `mensajes` al lado honesto y devuelve su resultado.
async fn contra_mensajes(teclea: bool, mensajes: Vec<Vec<u8>>) -> Result<Emparejado, ErrorRed> {
    let (mut honesto, mut falso) = tokio::io::duplex(4096);
    let c = Codigo::nuevo().unwrap();
    let falsificador = tokio::spawn(async move {
        for m in mensajes {
            if atmosphere_net::canal::enviar_mensaje(&mut falso, &m)
                .await
                .is_err()
            {
                break;
            }
            // Lee lo que conteste el honesto, si contesta.
            let _ = tokio::time::timeout(
                Duration::from_millis(200),
                atmosphere_net::canal::recibir_mensaje(&mut falso, 1024),
            )
            .await;
        }
        drop(falso);
    });
    let r = if teclea {
        teclear(
            &mut honesto,
            &c,
            IdEquipo([1; 32]),
            IdEquipo([2; 32]),
            &[0; 32],
        )
        .await
    } else {
        mostrar(
            &mut honesto,
            &c,
            IdEquipo([1; 32]),
            IdEquipo([2; 32]),
            &[0; 32],
        )
        .await
    };
    let _ = falsificador.await;
    r
}

#[tokio::test]
async fn los_mensajes_mal_formados_se_rechazan_sin_romper_nada() {
    // Cubre: SEC-03 (validación de lo recibido del otro equipo, INV-05).
    let neutro = [&[1u8][..], &[0u8; 32]].concat();
    let no_decodifica = [&[1u8][..], &[0xffu8; 32]].concat();
    for (teclea, mensajes) in [
        (false, vec![vec![]]),
        (false, vec![vec![7, 1, 2]]),
        (false, vec![vec![1; 10]]),
        (false, vec![neutro.clone()]),
        (false, vec![no_decodifica.clone()]),
        (true, vec![[&[2u8][..], &[0u8; 96]].concat()]),
        (true, vec![[&[2u8][..], &[0xffu8; 96]].concat()]),
        (true, vec![vec![4]]),
        (true, vec![vec![2; 200]]),
    ] {
        let r = contra_mensajes(teclea, mensajes.clone()).await;
        assert!(
            matches!(
                r,
                Err(ErrorRed::Emparejamiento(
                    FalloEmparejamiento::MensajeInvalido
                )) | Err(ErrorRed::Protocolo(_))
            ),
            "{teclea} {mensajes:?}: {r:?}"
        );
    }
}

#[tokio::test]
async fn una_conexion_cortada_a_mitad_cuenta_como_intento() {
    // Cubre: SEC-03 (5: cualquier fallo quema el código).
    let a = Equipo::nuevo();
    let b = Equipo::nuevo();
    let (l, dir) = escuchar().await;
    let (tarea, mut avisos) = abrir_ventana(&a, l);
    let primero = siguiente_codigo(&mut avisos).await;
    {
        let con = atmosphere_net::tls::conectar(&b.emparejamiento(), dir, Duration::from_secs(5))
            .await
            .unwrap();
        let canal =
            atmosphere_net::canal::Canal::nuevo(con.flujo, atmosphere_net::canal::Lado::Cliente);
        let mut f = canal.abrir().await.unwrap();
        atmosphere_net::canal::enviar_mensaje(&mut f, &[1u8; 5])
            .await
            .unwrap();
        // Se corta sin terminar.
        drop(f);
        canal.cerrar().await.unwrap();
    }
    let segundo = siguiente_codigo(&mut avisos).await;
    assert_ne!(primero, segundo);
    unirse(&b.emparejamiento(), dir, &segundo, b.id())
        .await
        .unwrap();
    let (r, v) = tarea.await.unwrap();
    r.unwrap();
    assert_eq!(v.quemados(), 1);
}
