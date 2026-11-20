//! CPace, intercambio de claves autenticado por contraseña (TT-0.07; ARQ 9.2, D-30, SEC-03).
//!
//! Implementación propia del borrador `draft-irtf-cfrg-cpace-21` (abril de 2026), variante
//! **CPACE-RISTR255-SHA512**, en modo iniciador-respondedor y con la **confirmación de clave
//! explícita** de su sección 9.4 (HMAC-SHA-512). Se decidió en el set F: ninguna librería de
//! CPace para Rust está auditada, así que se sigue el texto del estándar con primitivas
//! auditadas (grupo Ristretto255 de `curve25519-dalek`; SHA-512 y HMAC de `ring`) y se
//! comprueba contra los vectores de prueba del propio borrador (tests de este archivo).
//!
//! Nombres del borrador → nombres aquí:
//!
//! | Borrador | Aquí | Qué es |
//! |---|---|---|
//! | PRS | `contrasena` | El código de 8 dígitos |
//! | CI | `ci` | Identificador del canal: identidades de los dos equipos |
//! | sid | `sid` | Identificador de sesión: el valor exportado de la conexión TLS |
//! | ADa, ADb | `ad` | Datos asociados (versión del protocolo) |
//! | Ya, Yb | [`Mensaje`] | Lo que cada lado envía (32 bytes) |
//! | ISK | [`Acuerdo::isk`] | Clave compartida (64 bytes) |
//! | Ta, Tb | [`Acuerdo::confirmacion`] | Etiqueta de confirmación (64 bytes) |
//!
//! Nada de lo que se envía depende del código de forma que un observador pueda comprobarlo:
//! quien no conoce el código solo puede probar **un** código por intercambio, hablando con
//! el otro equipo (y el emparejamiento quema el código al primer fallo).

use curve25519_dalek::ristretto::{CompressedRistretto, RistrettoPoint};
use curve25519_dalek::scalar::Scalar;
use curve25519_dalek::traits::IsIdentity;
use ring::digest::{self, SHA512};
use ring::hmac;
use ring::rand::{SecureRandom, SystemRandom};
use zeroize::Zeroizing;

/// Identificador de dominio del grupo (borrador, 8.3).
pub const DSI: &[u8] = b"CPaceRistretto255";
/// Tamaño de bloque de entrada de SHA-512 (`H.s_in_bytes`).
const S_IN_BYTES: usize = 128;
/// Tamaño de un elemento codificado del grupo.
pub const TAM_ELEMENTO: usize = 32;
/// Tamaño de la clave compartida y de las etiquetas de confirmación (salida de SHA-512).
pub const TAM_CLAVE: usize = 64;

/// Fallos de CPace. Ninguno dice nada del código.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ErrorCpace {
    /// El mensaje del otro lado no es un elemento válido del grupo, o es el neutro.
    #[error("el mensaje del otro equipo no es válido")]
    MensajeInvalido,
    /// La confirmación del otro lado no coincide: código distinto, otro canal u otras
    /// identidades.
    #[error("la confirmación no coincide")]
    ConfirmacionIncorrecta,
    /// El generador de aleatorios del sistema falló.
    #[error("no se pudieron obtener números aleatorios del sistema")]
    Aleatorio,
}

/// Papel en el intercambio. El iniciador envía primero; los dos papeles entran en la
/// transcripción, así que no se pueden intercambiar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Papel {
    /// Envía `Ya` (en Atmosphere: el equipo que teclea el código).
    Iniciador,
    /// Responde con `Yb` (en Atmosphere: el equipo que muestra el código).
    Respondedor,
}

/// Mensaje público de un lado: un elemento del grupo codificado (32 bytes).
pub type Mensaje = [u8; TAM_ELEMENTO];

// ---------------------------------------------------------------------------------------
// Codificación de cadenas (borrador, 3.2 y apéndice A)
// ---------------------------------------------------------------------------------------

/// Longitud en LEB128: 7 bits por byte, primero los menos significativos.
pub fn leb128(mut n: usize) -> Vec<u8> {
    let mut v = Vec::new();
    loop {
        let byte = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            v.push(byte);
            return v;
        }
        v.push(byte | 0x80);
    }
}

/// `prepend_len(s)`: la longitud en LEB128 seguida de la cadena.
pub fn prepend_len(s: &[u8]) -> Vec<u8> {
    let mut v = leb128(s.len());
    v.extend_from_slice(s);
    v
}

/// `lv_cat(a0, a1, …)`: cada parte con su longitud por delante, concatenadas.
pub fn lv_cat(partes: &[&[u8]]) -> Vec<u8> {
    let mut v = Vec::new();
    for p in partes {
        v.extend_from_slice(&prepend_len(p));
    }
    v
}

/// `generator_string(DSI, PRS, CI, sid, s_in_bytes)` (borrador, 8.1). Contiene el código:
/// se devuelve en un búfer que se borra al soltarse.
pub fn generator_string(
    dsi: &[u8],
    contrasena: &[u8],
    ci: &[u8],
    sid: &[u8],
    s_in_bytes: usize,
) -> Zeroizing<Vec<u8>> {
    let len_zpad =
        s_in_bytes.saturating_sub(prepend_len(contrasena).len() + prepend_len(dsi).len() + 1);
    let ceros = vec![0u8; len_zpad];
    let mut previo = Zeroizing::new(prepend_len(contrasena));
    let mut v = prepend_len(dsi);
    v.extend_from_slice(&previo);
    previo.clear();
    v.extend_from_slice(&prepend_len(&ceros));
    v.extend_from_slice(&prepend_len(ci));
    v.extend_from_slice(&prepend_len(sid));
    Zeroizing::new(v)
}

fn sha512(partes: &[&[u8]]) -> Zeroizing<[u8; TAM_CLAVE]> {
    let mut ctx = digest::Context::new(&SHA512);
    for p in partes {
        ctx.update(p);
    }
    let mut out = Zeroizing::new([0u8; TAM_CLAVE]);
    out.copy_from_slice(ctx.finish().as_ref());
    out
}

/// Generador que depende del código, el canal y la sesión (`calculate_generator`, 8.3).
fn generador(contrasena: &[u8], ci: &[u8], sid: &[u8]) -> RistrettoPoint {
    let cadena = generator_string(DSI, contrasena, ci, sid, S_IN_BYTES);
    let h = sha512(&[&cadena]);
    RistrettoPoint::from_uniform_bytes(&h)
}

/// `scalar_mult_vfy(y, X)`: `None` si `X` no se decodifica o el resultado es el neutro
/// (el borrador obliga a abortar en los dos casos).
fn scalar_mult_vfy(y: &Scalar, x: &[u8]) -> Option<Zeroizing<[u8; TAM_ELEMENTO]>> {
    let punto = CompressedRistretto::from_slice(x).ok()?.decompress()?;
    let k = punto * y;
    if k.is_identity() {
        return None;
    }
    Some(Zeroizing::new(k.compress().to_bytes()))
}

/// Escalar aleatorio, uniforme entre 1 y el orden del grupo menos 1 (64 bytes reducidos:
/// el sesgo es de 2⁻²⁵⁹).
fn escalar_aleatorio() -> Result<Zeroizing<Scalar>, ErrorCpace> {
    let rng = SystemRandom::new();
    loop {
        let mut b = Zeroizing::new([0u8; 64]);
        rng.fill(&mut b[..]).map_err(|_| ErrorCpace::Aleatorio)?;
        let s = Zeroizing::new(Scalar::from_bytes_mod_order_wide(&b));
        if *s != Scalar::ZERO {
            return Ok(s);
        }
    }
}

// ---------------------------------------------------------------------------------------
// Protocolo
// ---------------------------------------------------------------------------------------

/// Un lado del intercambio, después de calcular su mensaje y antes de recibir el del otro.
pub struct Cpace {
    papel: Papel,
    escalar: Zeroizing<Scalar>,
    sid: Vec<u8>,
    propio: Mensaje,
    ad_propio: Vec<u8>,
}

impl std::fmt::Debug for Cpace {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Nunca se muestra el escalar.
        f.debug_struct("Cpace")
            .field("papel", &self.papel)
            .field("propio", &self.propio)
            .finish_non_exhaustive()
    }
}

impl Cpace {
    /// Empieza el intercambio con un escalar aleatorio. Devuelve el estado y el mensaje que
    /// hay que enviar al otro lado.
    pub fn empezar(
        papel: Papel,
        contrasena: &[u8],
        ci: &[u8],
        sid: &[u8],
        ad: &[u8],
    ) -> Result<(Cpace, Mensaje), ErrorCpace> {
        let escalar = escalar_aleatorio()?;
        Ok(Self::con_escalar(papel, contrasena, ci, sid, ad, escalar))
    }

    /// Como [`Cpace::empezar`], con un escalar dado. Solo para los vectores de prueba.
    #[doc(hidden)]
    pub fn con_escalar_para_pruebas(
        papel: Papel,
        contrasena: &[u8],
        ci: &[u8],
        sid: &[u8],
        ad: &[u8],
        escalar_le: [u8; 32],
    ) -> (Cpace, Mensaje) {
        let s = Zeroizing::new(Scalar::from_bytes_mod_order(escalar_le));
        Self::con_escalar(papel, contrasena, ci, sid, ad, s)
    }

    fn con_escalar(
        papel: Papel,
        contrasena: &[u8],
        ci: &[u8],
        sid: &[u8],
        ad: &[u8],
        escalar: Zeroizing<Scalar>,
    ) -> (Cpace, Mensaje) {
        let g = generador(contrasena, ci, sid);
        let propio = (g * *escalar).compress().to_bytes();
        let estado = Cpace {
            papel,
            escalar,
            sid: sid.to_vec(),
            propio,
            ad_propio: ad.to_vec(),
        };
        (estado, propio)
    }

    /// Termina con el mensaje del otro lado. Falla si el mensaje no es un elemento válido.
    /// Que dos lados lleguen al mismo [`Acuerdo`] solo se sabe al comprobar la confirmación.
    pub fn terminar(self, otro: &[u8], ad_otro: &[u8]) -> Result<Acuerdo, ErrorCpace> {
        if otro.len() != TAM_ELEMENTO {
            return Err(ErrorCpace::MensajeInvalido);
        }
        let k = scalar_mult_vfy(&self.escalar, otro).ok_or(ErrorCpace::MensajeInvalido)?;
        let transcripcion = match self.papel {
            Papel::Iniciador => transcript_ir(&self.propio, &self.ad_propio, otro, ad_otro),
            Papel::Respondedor => transcript_ir(otro, ad_otro, &self.propio, &self.ad_propio),
        };
        let dsi_isk = [DSI, b"_ISK"].concat();
        let cabecera = Zeroizing::new(lv_cat(&[&dsi_isk, &self.sid, &k[..]]));
        let isk = sha512(&[&cabecera, &transcripcion]);
        let mac_key = sha512(&[b"CPaceMac", &self.sid, &isk[..]]);
        let clave_mac = hmac::Key::new(hmac::HMAC_SHA512, &mac_key[..]);
        let etiqueta = hmac::sign(&clave_mac, &lv_cat(&[&self.propio, &self.ad_propio]));
        let mut confirmacion = [0u8; TAM_CLAVE];
        confirmacion.copy_from_slice(etiqueta.as_ref());
        Ok(Acuerdo {
            isk,
            clave_mac,
            confirmacion,
            otro_y_ad: lv_cat(&[otro, ad_otro]),
        })
    }
}

/// `transcript_ir(Ya, ADa, Yb, ADb)` (borrador, 3.2).
pub fn transcript_ir(ya: &[u8], ada: &[u8], yb: &[u8], adb: &[u8]) -> Vec<u8> {
    let mut t = lv_cat(&[ya, ada]);
    t.extend_from_slice(&lv_cat(&[yb, adb]));
    t
}

/// Resultado de un lado. La clave solo se debe usar después de comprobar la confirmación
/// del otro ([`Acuerdo::comprobar`]).
pub struct Acuerdo {
    isk: Zeroizing<[u8; TAM_CLAVE]>,
    clave_mac: hmac::Key,
    confirmacion: [u8; TAM_CLAVE],
    otro_y_ad: Vec<u8>,
}

impl std::fmt::Debug for Acuerdo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Acuerdo").finish_non_exhaustive()
    }
}

impl Acuerdo {
    /// Etiqueta de confirmación propia (`Ta` o `Tb`), para enviarla al otro lado.
    pub fn confirmacion(&self) -> &[u8; TAM_CLAVE] {
        &self.confirmacion
    }

    /// Comprueba la etiqueta del otro lado, en tiempo constante. Si es correcta, devuelve la
    /// clave compartida (ISK); si no, falla y el acuerdo se descarta.
    pub fn comprobar(self, etiqueta_otro: &[u8]) -> Result<Zeroizing<[u8; TAM_CLAVE]>, ErrorCpace> {
        hmac::verify(&self.clave_mac, &self.otro_y_ad, etiqueta_otro)
            .map_err(|_| ErrorCpace::ConfirmacionIncorrecta)?;
        Ok(self.isk)
    }

    /// La clave compartida sin confirmar. Solo para los vectores de prueba.
    #[doc(hidden)]
    pub fn isk_sin_confirmar_para_pruebas(&self) -> [u8; TAM_CLAVE] {
        *self.isk
    }
}

#[cfg(test)]
mod tests {
    //! Vectores de prueba del borrador (apéndice B.3, G_Ristretto255) y casos de error.
    //! Cubre: SEC-03 (CPace conforme al estándar; rechazo de elementos inválidos).
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    fn arr32(s: &str) -> [u8; 32] {
        hex(s).try_into().unwrap()
    }

    const PRS: &[u8] = b"Password";
    fn ci() -> Vec<u8> {
        hex("0b415f696e69746961746f720b425f726573706f6e646572")
    }
    fn sid() -> Vec<u8> {
        hex("7e4b4791d6a8ef019b936c79fb7f2c57")
    }

    #[test]
    fn leb128_y_lv_cat_coinciden_con_el_borrador() {
        assert_eq!(leb128(0), [0x00]);
        assert_eq!(leb128(127), [0x7f]);
        assert_eq!(leb128(128), [0x80, 0x01]);
        assert_eq!(leb128(255), [0xff, 0x01]);
        assert_eq!(leb128(16384), [0x80, 0x80, 0x01]);
        // CI del vector: lv_cat(b"A_initiator", b"B_responder").
        assert_eq!(lv_cat(&[b"A_initiator", b"B_responder"]), ci());
    }

    #[test]
    fn la_cadena_del_generador_coincide_con_el_vector() {
        let g = generator_string(DSI, PRS, &ci(), &sid(), S_IN_BYTES);
        let mut esperado = hex("11435061636552697374726574746f3235350850617373776f726464");
        esperado.extend(std::iter::repeat_n(0u8, 100));
        esperado.extend(hex(
            "180b415f696e69746961746f720b425f726573706f6e646572107e4b4791d6a8ef019b936c79fb7f2c57",
        ));
        assert_eq!(g.len(), 170);
        assert_eq!(&g[..], &esperado[..]);
        assert_eq!(
            generador(PRS, &ci(), &sid()).compress().to_bytes(),
            arr32("222b6b195fe84b1652badb6f6a3ae3d24341e7306967f0b8115b40d5698c7e56")
        );
    }

    #[test]
    fn el_intercambio_completo_coincide_con_los_vectores() {
        let ya = arr32("da3d23700a9e5699258aef94dc060dfda5ebb61f02a5ea77fad53f4ff0976d08");
        let yb = arr32("d2316b454718c35362d83d69df6320f38578ed5984651435e2949762d900b80d");
        let (a, msg_a) =
            Cpace::con_escalar_para_pruebas(Papel::Iniciador, PRS, &ci(), &sid(), b"ADa", ya);
        let (b, msg_b) =
            Cpace::con_escalar_para_pruebas(Papel::Respondedor, PRS, &ci(), &sid(), b"ADb", yb);
        assert_eq!(
            msg_a,
            arr32("d6bac480f2c386c394efc7c47adb9925dcd2630b64f240c50f8d0eec482b9157")
        );
        assert_eq!(
            msg_b,
            arr32("3ea7e0b19560d7c0b0f5734f63b955286dfa8232b5ebe63324e2d9e7433f7258")
        );
        let k = scalar_mult_vfy(&Scalar::from_bytes_mod_order(ya), &msg_b).unwrap();
        assert_eq!(
            *k,
            arr32("80b69a8a76457ab6a4d7f887a4bf6b55a2f80ac19c333f917a05fc9887c8b40f")
        );
        assert_eq!(
            transcript_ir(&msg_a, b"ADa", &msg_b, b"ADb"),
            hex(
                "20d6bac480f2c386c394efc7c47adb9925dcd2630b64f240c50f8d0eec482b915703414461\
                 203ea7e0b19560d7c0b0f5734f63b955286dfa8232b5ebe63324e2d9e7433f725803414462"
            )
        );
        let isk_esperada = hex(
            "b69effbf61b51d56401c0f65601abe428de8206feaaf0e32198896dcae7b35cd\
             2b38950a39dfd5d4a79164614c2984f7daa460b588c1e80c3fa2068af7900447",
        );
        let acuerdo_a = a.terminar(&msg_b, b"ADb").unwrap();
        let acuerdo_b = b.terminar(&msg_a, b"ADa").unwrap();
        assert_eq!(
            &acuerdo_a.isk_sin_confirmar_para_pruebas()[..],
            &isk_esperada[..]
        );
        assert_eq!(
            &acuerdo_b.isk_sin_confirmar_para_pruebas()[..],
            &isk_esperada[..]
        );
        // Confirmación en los dos sentidos (el borrador no trae vector: se comprueba cruzada).
        let ta = *acuerdo_a.confirmacion();
        let tb = *acuerdo_b.confirmacion();
        assert_ne!(ta, tb, "cada lado firma su propio mensaje");
        let clave_a = acuerdo_a.comprobar(&tb).unwrap();
        let clave_b = acuerdo_b.comprobar(&ta).unwrap();
        assert_eq!(*clave_a, *clave_b);
    }

    #[test]
    fn los_elementos_invalidos_del_borrador_se_rechazan() {
        // Vectores "Invalid Y1" (no decodifica) e "Invalid Y2" (el neutro).
        let s = Scalar::from_bytes_mod_order(arr32(
            "7cd0e075fa7955ba52c02759a6c90dbbfc10e6d40aea8d283e407d88cf538a05",
        ));
        let valido = arr32("2c3c6b8c4f3800e7aef6864025b4ed79bd599117e427c41bd47d93d654b4a51c");
        assert_eq!(
            *scalar_mult_vfy(&s, &valido).unwrap(),
            arr32("7c13645fe790a468f62c39beb7388e541d8405d1ade69d1778c5fe3e7f6b600e")
        );
        let y1 = arr32("2b3c6b8c4f3800e7aef6864025b4ed79bd599117e427c41bd47d93d654b4a51c");
        assert!(scalar_mult_vfy(&s, &y1).is_none());
        assert!(scalar_mult_vfy(&s, &[0u8; 32]).is_none());
        // Y el protocolo aborta con ellos, y con longitudes equivocadas.
        for malo in [
            &y1[..],
            &[0u8; 32][..],
            &[1u8; 31][..],
            &[1u8; 33][..],
            &[][..],
        ] {
            let (a, _) = Cpace::empezar(Papel::Iniciador, PRS, &ci(), &sid(), b"").unwrap();
            assert_eq!(
                a.terminar(malo, b"").unwrap_err(),
                ErrorCpace::MensajeInvalido
            );
        }
    }

    fn intercambio(
        pa: &[u8],
        pb: &[u8],
        ci_a: &[u8],
        ci_b: &[u8],
        sid_a: &[u8],
        sid_b: &[u8],
    ) -> (Result<(), ErrorCpace>, Result<(), ErrorCpace>) {
        let (a, ma) = Cpace::empezar(Papel::Iniciador, pa, ci_a, sid_a, b"v1").unwrap();
        let (b, mb) = Cpace::empezar(Papel::Respondedor, pb, ci_b, sid_b, b"v1").unwrap();
        let aa = a.terminar(&mb, b"v1").unwrap();
        let ab = b.terminar(&ma, b"v1").unwrap();
        let (ta, tb) = (*aa.confirmacion(), *ab.confirmacion());
        (aa.comprobar(&tb).map(|_| ()), ab.comprobar(&ta).map(|_| ()))
    }

    #[test]
    fn con_el_mismo_codigo_los_dos_confirman_y_con_otro_fallan_los_dos() {
        // Cubre: SEC-03 (código distinto: fallan los dos lados).
        let c = ci();
        let s = sid();
        assert_eq!(
            intercambio(b"12345678", b"12345678", &c, &c, &s, &s),
            (Ok(()), Ok(()))
        );
        let fallo = Err(ErrorCpace::ConfirmacionIncorrecta);
        assert_eq!(
            intercambio(b"12345678", b"12345679", &c, &c, &s, &s),
            (fallo, fallo)
        );
        // Otro canal (sid) u otras identidades (CI): también fallan los dos.
        assert_eq!(intercambio(b"1", b"1", &c, &c, &s, b"otro"), (fallo, fallo));
        assert_eq!(
            intercambio(b"1", b"1", &c, b"otras", &s, &s),
            (fallo, fallo)
        );
    }

    #[test]
    fn una_confirmacion_alterada_o_reflejada_se_rechaza() {
        // Cubre: SEC-03 (confirmación en ambos sentidos; no vale devolver la propia).
        let (a, ma) = Cpace::empezar(Papel::Iniciador, b"8", &ci(), &sid(), b"").unwrap();
        let (b, mb) = Cpace::empezar(Papel::Respondedor, b"8", &ci(), &sid(), b"").unwrap();
        let aa = a.terminar(&mb, b"").unwrap();
        let ab = b.terminar(&ma, b"").unwrap();
        let mut tb = *ab.confirmacion();
        tb[10] ^= 1;
        assert_eq!(
            aa.comprobar(&tb).unwrap_err(),
            ErrorCpace::ConfirmacionIncorrecta
        );
        assert_eq!(
            ab.comprobar(&[]).unwrap_err(),
            ErrorCpace::ConfirmacionIncorrecta
        );
        // Reflejo: la etiqueta que A envió no le sirve como si viniera de B.
        let (a, ma) = Cpace::empezar(Papel::Iniciador, b"8", &ci(), &sid(), b"").unwrap();
        let (b, mb) = Cpace::empezar(Papel::Respondedor, b"8", &ci(), &sid(), b"").unwrap();
        let aa = a.terminar(&mb, b"").unwrap();
        let ab = b.terminar(&ma, b"").unwrap();
        let propia = *aa.confirmacion();
        assert_eq!(
            aa.comprobar(&propia).unwrap_err(),
            ErrorCpace::ConfirmacionIncorrecta
        );
        let propia_b = *ab.confirmacion();
        assert_eq!(
            ab.comprobar(&propia_b).unwrap_err(),
            ErrorCpace::ConfirmacionIncorrecta
        );
    }

    #[test]
    fn cada_intercambio_usa_un_escalar_nuevo() {
        let (_, m1) = Cpace::empezar(Papel::Iniciador, b"1", b"", b"", b"").unwrap();
        let (_, m2) = Cpace::empezar(Papel::Iniciador, b"1", b"", b"", b"").unwrap();
        assert_ne!(m1, m2);
    }
}
