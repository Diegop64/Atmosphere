// Claves de macOS en el Secure Enclave, con CryptoKit (TT-0.06, set G; ARQ 9.2, D-30,
// SEC-11, SEC-21). Lo llama `platform/src/claves/macos.rs` a través de estas funciones C.
//
// Por qué Swift y CryptoKit (set G, evaluación aprobada 2026-11-28): guardar una clave del
// Secure Enclave en el llavero exige que el programa esté firmado con un perfil de Apple
// (-34018 sin él; comprobado con la sonda). CryptoKit, en cambio, entrega la clave como un
// bloque cifrado por el propio Secure Enclave, que solo ese chip puede usar y que el
// programa guarda donde quiera. CryptoKit solo existe para Swift; de ahí este archivo.
//
// Reglas de este archivo:
// - Solo tipos C en la frontera: punteros, longitudes (`Int`) y enteros. Nada de objetos de
//   Swift cruza a Rust.
// - Cada función copia sus resultados en búferes que reserva Rust, comprobando el tamaño.
// - Los errores vuelven como un código de `Resultado` y, aparte, el código y el texto del
//   sistema, para mostrarlos.
// - La clave de administración se abre con un `LAContext` nuevo en cada firma: así cada
//   firma pide Touch ID o la contraseña, y una autorización no sirve para la siguiente.

import CryptoKit
import Foundation
import LocalAuthentication
import Security

// MARK: - Códigos de resultado (los mismos en macos.rs)

private let OK: Int32 = 0
private let NO_DISPONIBLE: Int32 = 1
private let CANCELADO: Int32 = 2
private let SIN_INTERACCION: Int32 = 3
private let BLOQUE_INVALIDO: Int32 = 4
private let BUFER_PEQUENO: Int32 = 5
private let INESPERADO: Int32 = 6
private let AUTENTICACION_FALLIDA: Int32 = 7
private let OTRO: Int32 = 9
// Solo para `atm_se_intentar_exportar`.
private let EXPORTAR_NEGADO: Int32 = 100
private let EXPORTAR_CONSEGUIDO: Int32 = 101

/// Tamaños fijos de P-256: clave pública sin comprimir (`04 ‖ X ‖ Y`) y firma `r ‖ s`.
private let TAM_PUBLICA = 65
private let TAM_FIRMA = 64

// MARK: - Errores

/// Dónde escribir el error para Rust: código del sistema y texto (UTF-8, recortado).
private struct Salida {
    let codigo: UnsafeMutablePointer<Int64>
    let texto: UnsafeMutablePointer<UInt8>
    let cap: Int
    let len: UnsafeMutablePointer<Int>

    func escribir(codigo c: Int64, _ mensaje: String) {
        codigo.pointee = c
        let bytes = Array(mensaje.utf8.prefix(max(cap, 0)))
        for (i, b) in bytes.enumerated() { texto[i] = b }
        len.pointee = bytes.count
    }

    /// Anota el error y devuelve su código de `Resultado`.
    func error(_ e: Error) -> Int32 {
        let ns = e as NSError
        escribir(codigo: Int64(ns.code), "\(ns.domain) \(ns.code): \(ns.localizedDescription)")
        return clasificar(ns)
    }

    func inesperado(_ mensaje: String) -> Int32 {
        escribir(codigo: 0, mensaje)
        return INESPERADO
    }
}

/// Traduce los errores del sistema a los casos que distingue Rust.
private func clasificar(_ e: NSError) -> Int32 {
    if e.domain == LAErrorDomain {
        switch e.code {
        case LAError.Code.userCancel.rawValue,
             LAError.Code.systemCancel.rawValue,
             LAError.Code.appCancel.rawValue:
            return CANCELADO
        case LAError.Code.notInteractive.rawValue:
            return SIN_INTERACCION
        case LAError.Code.authenticationFailed.rawValue:
            return AUTENTICACION_FALLIDA
        default:
            return OTRO
        }
    }
    if e.domain == "CryptoTokenKit" {
        // TKError.Code: -3 datos corruptos (bloque alterado o de otro equipo),
        // -4 cancelado por el usuario, -5 autenticación fallida, -9 hace falta autenticar.
        switch e.code {
        case -3: return BLOQUE_INVALIDO
        case -4: return CANCELADO
        case -5: return AUTENTICACION_FALLIDA
        case -9: return SIN_INTERACCION
        default: return OTRO
        }
    }
    return OTRO
}

private func controlDeAcceso(_ flags: SecAccessControlCreateFlags) throws -> SecAccessControl {
    var e: Unmanaged<CFError>?
    guard let ac = SecAccessControlCreateWithFlags(
        nil, kSecAttrAccessibleWhenUnlockedThisDeviceOnly, flags, &e)
    else {
        if let e = e { throw e.takeRetainedValue() as Error }
        throw NSError(domain: "atmosphere", code: -1,
                      userInfo: [NSLocalizedDescriptionKey: "SecAccessControlCreateWithFlags falló"])
    }
    return ac
}

private func copiar(_ d: Data, a destino: UnsafeMutablePointer<UInt8>) {
    d.copyBytes(to: destino, count: d.count)
}

/// Abre una clave desde su bloque con un contexto de autenticación nuevo.
private func abrir(_ bloque: UnsafePointer<UInt8>, _ bloqueLen: Int, _ ctx: LAContext) throws
    -> SecureEnclave.P256.Signing.PrivateKey
{
    try SecureEnclave.P256.Signing.PrivateKey(
        dataRepresentation: Data(bytes: bloque, count: bloqueLen), authenticationContext: ctx)
}

// MARK: - Funciones para Rust

/// 1 si este Mac tiene Secure Enclave; 0 si no (Mac Intel sin chip T2, máquina virtual).
@_cdecl("atm_se_disponible")
public func atm_se_disponible() -> Int32 {
    SecureEnclave.isAvailable ? 1 : 0
}

/// Qué puede pedir el sistema al usuario, sin mostrar nada:
/// bit 0 = Touch ID con huellas registradas; bit 1 = Touch ID o la contraseña del Mac.
@_cdecl("atm_se_presencia")
public func atm_se_presencia() -> Int32 {
    var r: Int32 = 0
    var e: NSError?
    if LAContext().canEvaluatePolicy(.deviceOwnerAuthenticationWithBiometrics, error: &e) { r |= 1 }
    if LAContext().canEvaluatePolicy(.deviceOwnerAuthentication, error: &e) { r |= 2 }
    return r
}

/// Crea una clave P-256 en el Secure Enclave. Con `presencia` distinto de 0, cada firma
/// exige Touch ID o la contraseña del Mac (clave de administración). Devuelve el bloque
/// (cifrado por el Secure Enclave) y la clave pública de 65 bytes. Crear no pide nada.
@_cdecl("atm_se_crear")
public func atm_se_crear(
    _ presencia: Int32,
    _ bloque: UnsafeMutablePointer<UInt8>, _ bloqueCap: Int, _ bloqueLen: UnsafeMutablePointer<Int>,
    _ publica: UnsafeMutablePointer<UInt8>,
    _ errCodigo: UnsafeMutablePointer<Int64>, _ errTexto: UnsafeMutablePointer<UInt8>,
    _ errCap: Int, _ errLen: UnsafeMutablePointer<Int>
) -> Int32 {
    let salida = Salida(codigo: errCodigo, texto: errTexto, cap: errCap, len: errLen)
    guard SecureEnclave.isAvailable else { return NO_DISPONIBLE }
    do {
        let flags: SecAccessControlCreateFlags =
            presencia != 0 ? [.privateKeyUsage, .userPresence] : [.privateKeyUsage]
        let k = try SecureEnclave.P256.Signing.PrivateKey(accessControl: controlDeAcceso(flags))
        let d = k.dataRepresentation
        bloqueLen.pointee = d.count
        guard d.count <= bloqueCap else { return BUFER_PEQUENO }
        let p = k.publicKey.x963Representation
        guard p.count == TAM_PUBLICA else { return salida.inesperado("clave pública de \(p.count) bytes") }
        copiar(d, a: bloque)
        copiar(p, a: publica)
        return OK
    } catch {
        return salida.error(error)
    }
}

/// Clave pública (65 bytes) de una clave guardada. No pide nada al usuario: el contexto
/// prohíbe los diálogos, así que si hiciera falta autorizar, falla en vez de preguntar.
@_cdecl("atm_se_publica")
public func atm_se_publica(
    _ bloque: UnsafePointer<UInt8>, _ bloqueLen: Int,
    _ publica: UnsafeMutablePointer<UInt8>,
    _ errCodigo: UnsafeMutablePointer<Int64>, _ errTexto: UnsafeMutablePointer<UInt8>,
    _ errCap: Int, _ errLen: UnsafeMutablePointer<Int>
) -> Int32 {
    let salida = Salida(codigo: errCodigo, texto: errTexto, cap: errCap, len: errLen)
    guard SecureEnclave.isAvailable else { return NO_DISPONIBLE }
    do {
        let ctx = LAContext()
        ctx.interactionNotAllowed = true
        let p = try abrir(bloque, bloqueLen, ctx).publicKey.x963Representation
        guard p.count == TAM_PUBLICA else { return salida.inesperado("clave pública de \(p.count) bytes") }
        copiar(p, a: publica)
        return OK
    } catch {
        return salida.error(error)
    }
}

/// Firma `mensaje` (ECDSA P-256 con SHA-256 del mensaje) y deja la firma `r ‖ s` de 64
/// bytes. Si la clave exige presencia: con `permitirDialogo` = 0 falla sin preguntar
/// (SIN_INTERACCION); si no, muestra Touch ID o la contraseña con el texto `motivo`.
@_cdecl("atm_se_firmar")
public func atm_se_firmar(
    _ bloque: UnsafePointer<UInt8>, _ bloqueLen: Int,
    _ mensaje: UnsafePointer<UInt8>, _ mensajeLen: Int,
    _ permitirDialogo: Int32, _ motivo: UnsafePointer<CChar>?,
    _ firma: UnsafeMutablePointer<UInt8>,
    _ errCodigo: UnsafeMutablePointer<Int64>, _ errTexto: UnsafeMutablePointer<UInt8>,
    _ errCap: Int, _ errLen: UnsafeMutablePointer<Int>
) -> Int32 {
    let salida = Salida(codigo: errCodigo, texto: errTexto, cap: errCap, len: errLen)
    guard SecureEnclave.isAvailable else { return NO_DISPONIBLE }
    do {
        // Contexto nuevo en cada firma: ninguna autorización anterior sirve para esta.
        let ctx = LAContext()
        ctx.interactionNotAllowed = permitirDialogo == 0
        if let m = motivo { ctx.localizedReason = String(cString: m) }
        let k = try abrir(bloque, bloqueLen, ctx)
        let f = try k.signature(for: Data(bytes: mensaje, count: mensajeLen)).rawRepresentation
        guard f.count == TAM_FIRMA else { return salida.inesperado("firma de \(f.count) bytes") }
        copiar(f, a: firma)
        return OK
    } catch {
        return salida.error(error)
    }
}

/// Verifica una firma `r ‖ s` con una clave pública sin comprimir, fuera del chip (como hará
/// el otro equipo). 1 = válida; 0 = no válida (también si la firma no mide 64 bytes);
/// -1 = la clave pública está mal formada o no es un punto de la curva.
@_cdecl("atm_p256_verificar")
public func atm_p256_verificar(
    _ publica: UnsafePointer<UInt8>, _ publicaLen: Int,
    _ mensaje: UnsafePointer<UInt8>, _ mensajeLen: Int,
    _ firma: UnsafePointer<UInt8>, _ firmaLen: Int
) -> Int32 {
    guard publicaLen == TAM_PUBLICA,
          let k = try? P256.Signing.PublicKey(x963Representation: Data(bytes: publica, count: publicaLen))
    else { return -1 }
    guard firmaLen == TAM_FIRMA,
          let f = try? P256.Signing.ECDSASignature(rawRepresentation: Data(bytes: firma, count: firmaLen))
    else { return 0 }
    return k.isValidSignature(f, for: Data(bytes: mensaje, count: mensajeLen)) ? 1 : 0
}

/// SHA-256 de `datos` en `salida` (32 bytes).
@_cdecl("atm_sha256")
public func atm_sha256(_ datos: UnsafePointer<UInt8>, _ datosLen: Int, _ salida: UnsafeMutablePointer<UInt8>) {
    copiar(Data(SHA256.hash(data: Data(bytes: datos, count: datosLen))), a: salida)
}

/// ARQ 9.2: intenta sacar la parte privada de una clave del Secure Enclave. CryptoKit no
/// tiene ninguna función para eso; Security.framework sí tiene una general
/// (`SecKeyCopyExternalRepresentation`), así que se prueba con ella sobre una clave temporal
/// del Secure Enclave. EXPORTAR_NEGADO (lo correcto, con el error en `err*`) o
/// EXPORTAR_CONSEGUIDO (lo exportado se descarta sin mirarlo). Otro valor: no se pudo crear
/// la clave de prueba.
@_cdecl("atm_se_intentar_exportar")
public func atm_se_intentar_exportar(
    _ errCodigo: UnsafeMutablePointer<Int64>, _ errTexto: UnsafeMutablePointer<UInt8>,
    _ errCap: Int, _ errLen: UnsafeMutablePointer<Int>
) -> Int32 {
    let salida = Salida(codigo: errCodigo, texto: errTexto, cap: errCap, len: errLen)
    guard SecureEnclave.isAvailable else { return NO_DISPONIBLE }
    do {
        let atributos: [String: Any] = [
            kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom,
            kSecAttrKeySizeInBits as String: 256,
            kSecAttrTokenID as String: kSecAttrTokenIDSecureEnclave,
            kSecPrivateKeyAttrs as String: [
                kSecAttrIsPermanent as String: false,
                kSecAttrAccessControl as String: try controlDeAcceso(.privateKeyUsage),
            ] as [String: Any],
        ]
        var e: Unmanaged<CFError>?
        guard let clave = SecKeyCreateRandomKey(atributos as CFDictionary, &e) else {
            if let e = e { return salida.error(e.takeRetainedValue() as Error) }
            return salida.inesperado("SecKeyCreateRandomKey falló sin detalle")
        }
        var e2: Unmanaged<CFError>?
        if SecKeyCopyExternalRepresentation(clave, &e2) != nil {
            salida.escribir(codigo: 0, "SecKeyCopyExternalRepresentation devolvió datos")
            return EXPORTAR_CONSEGUIDO
        }
        if let e2 = e2 {
            _ = salida.error(e2.takeRetainedValue() as Error)
        } else {
            salida.escribir(codigo: 0, "negado sin detalle")
        }
        return EXPORTAR_NEGADO
    } catch {
        return salida.error(error)
    }
}
