// Sonda del set G (TT-0.06, macOS): ¿puede un programa sin firma de Apple usar el Secure
// Enclave con CryptoKit, guardar la clave como bloque y reabrirla? ¿Exige presencia la clave
// de administración?
//
// No es código del producto: decide si vale la opción D (Swift con CryptoKit) antes de
// escribir platform/src/claves/macos.rs. No guarda nada en el llavero (el paso 5b lo intenta
// a propósito y, si llegara a guardar algo, lo borra).
//
// Compilar y ejecutar (desde la carpeta del repositorio):
//
//     swiftc -O scripts/manuales/sonda_secure_enclave.swift -o target/sonda-se
//     codesign -dv target/sonda-se 2>&1 | grep -E "Signature|Identifier"
//     ./target/sonda-se
//
// En los pasos 7 y 8 aparece el diálogo de Touch ID: en el 7, aceptar; en el 8, cancelar.
//
// Solo la cancelación, como primer diálogo del proceso (sin aceptar nada antes):
//
//     ./target/sonda-se cancelar

import CryptoKit
import Foundation
import LocalAuthentication
import Security

// MARK: - Ayudas

/// Ejecuta un paso que debe salir bien.
func paso(_ nombre: String, _ f: () throws -> String) {
    do {
        print("BIEN   \(nombre): \(try f())")
    } catch {
        print("FALLO  \(nombre): \(describir(error))")
    }
}

/// Ejecuta un paso que debe fallar: si sale bien, es un fallo de la prueba.
func debeFallar(_ nombre: String, _ f: () throws -> String) {
    do {
        print("FALLO  \(nombre): NO falló, y debía fallar (\(try f()))")
    } catch {
        print("BIEN   \(nombre): falla como debe (\(describir(error)))")
    }
}

/// Paso solo informativo: no decide nada, solo cuenta qué pasa.
func informativo(_ nombre: String, _ f: () throws -> String) {
    do {
        print("INFO   \(nombre): funciona (\(try f()))")
    } catch {
        print("INFO   \(nombre): no funciona (\(describir(error)))")
    }
}

func describir(_ error: Error) -> String {
    let e = error as NSError
    return "\(e.domain) \(e.code): \(e.localizedDescription)"
}

func errorCF(_ e: Unmanaged<CFError>?) -> Error {
    if let e = e { return e.takeRetainedValue() as Error }
    return NSError(domain: "sonda", code: -1, userInfo: [NSLocalizedDescriptionKey: "error sin detalle"])
}

func controlDeAcceso(_ flags: SecAccessControlCreateFlags) throws -> SecAccessControl {
    var e: Unmanaged<CFError>?
    guard let ac = SecAccessControlCreateWithFlags(
        nil, kSecAttrAccessibleWhenUnlockedThisDeviceOnly, flags, &e)
    else { throw errorCF(e) }
    return ac
}

func ms(desde inicio: UInt64) -> Double {
    Double(DispatchTime.now().uptimeNanoseconds - inicio) / 1_000_000
}

// MARK: - Pasos

print("Sonda del Secure Enclave (set G, TT-0.06)")
print("Secure Enclave disponible: \(SecureEnclave.isAvailable)")
guard SecureEnclave.isAvailable else {
    print("Sin Secure Enclave no hay nada más que probar.")
    exit(1)
}

let mensaje = Data("atmosphere-sonda-set-g".utf8)
// `./target/sonda-se cancelar`: solo crea la clave de administración y prueba a cancelar,
// sin ningún diálogo aceptado antes en el mismo proceso.
let soloCancelar = CommandLine.arguments.dropFirst().first == "cancelar"
var bloque = Data()
var publica = Data()

if !soloCancelar {
paso("1. Crear la clave de identidad en el Secure Enclave (sin presencia)") {
    let inicio = DispatchTime.now().uptimeNanoseconds
    let k = try SecureEnclave.P256.Signing.PrivateKey(accessControl: controlDeAcceso(.privateKeyUsage))
    bloque = k.dataRepresentation
    publica = k.publicKey.x963Representation
    return "\(String(format: "%.1f", ms(desde: inicio))) ms; bloque de \(bloque.count) bytes; "
        + "clave pública de \(publica.count) bytes, empieza por 0x\(String(format: "%02X", publica.first ?? 0))"
}

paso("2. Firmar y verificar fuera del chip con la clave pública") {
    let k = try SecureEnclave.P256.Signing.PrivateKey(dataRepresentation: bloque)
    let firma = try k.signature(for: mensaje)
    // Como hará el otro equipo: solo con los 65 bytes de la clave pública.
    let pub = try P256.Signing.PublicKey(x963Representation: publica)
    guard pub.isValidSignature(firma, for: mensaje) else { throw NSError(domain: "sonda", code: 2, userInfo: [NSLocalizedDescriptionKey: "la firma no verifica"]) }
    guard !pub.isValidSignature(firma, for: Data("otro texto".utf8)) else { throw NSError(domain: "sonda", code: 2, userInfo: [NSLocalizedDescriptionKey: "verifica también con otro texto"]) }
    return "firma de \(firma.rawRepresentation.count) bytes (r ‖ s), verificada; con otro texto, rechazada"
}

paso("3. Reabrir la clave desde el bloque: la misma clave pública") {
    let k = try SecureEnclave.P256.Signing.PrivateKey(dataRepresentation: bloque)
    guard k.publicKey.x963Representation == publica else { throw NSError(domain: "sonda", code: 3, userInfo: [NSLocalizedDescriptionKey: "la clave pública ha cambiado"]) }
    return "misma clave pública"
}

debeFallar("4. Usar un bloque alterado en un byte") {
    var alterado = bloque
    alterado[alterado.startIndex + alterado.count / 2] ^= 0x01
    let k = try SecureEnclave.P256.Signing.PrivateKey(dataRepresentation: alterado)
    _ = try k.signature(for: mensaje)
    return "firmó con un bloque alterado"
}

paso("4b. Tiempo: 100 firmas en el Secure Enclave") {
    let k = try SecureEnclave.P256.Signing.PrivateKey(dataRepresentation: bloque)
    let inicio = DispatchTime.now().uptimeNanoseconds
    for _ in 0..<100 { _ = try k.signature(for: mensaje) }
    return "media \(String(format: "%.2f", ms(desde: inicio) / 100)) ms por firma (la medida buena irá en la batería)"
}

informativo("5a. Security.framework, clave temporal en el Secure Enclave (opciones A a C)") {
    let atributos: [String: Any] = [
        kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom,
        kSecAttrKeySizeInBits as String: 256,
        kSecAttrTokenID as String: kSecAttrTokenIDSecureEnclave,
        kSecPrivateKeyAttrs as String: [
            kSecAttrIsPermanent as String: false,
            kSecAttrAccessControl as String: try controlDeAcceso(.privateKeyUsage),
        ],
    ]
    var e: Unmanaged<CFError>?
    guard SecKeyCreateRandomKey(atributos as CFDictionary, &e) != nil else { throw errorCF(e) }
    return "se crea, pero no se puede guardar sin el llavero"
}

informativo("5b. Security.framework, clave guardada en el llavero (opciones A a C)") {
    let etiqueta = Data("app.atmosphere.sonda-set-g".utf8)
    let atributos: [String: Any] = [
        kSecAttrKeyType as String: kSecAttrKeyTypeECSECPrimeRandom,
        kSecAttrKeySizeInBits as String: 256,
        kSecAttrTokenID as String: kSecAttrTokenIDSecureEnclave,
        kSecPrivateKeyAttrs as String: [
            kSecAttrIsPermanent as String: true,
            kSecAttrApplicationTag as String: etiqueta,
            kSecAttrAccessControl as String: try controlDeAcceso(.privateKeyUsage),
        ],
    ]
    var e: Unmanaged<CFError>?
    guard SecKeyCreateRandomKey(atributos as CFDictionary, &e) != nil else { throw errorCF(e) }
    // Si llegara a guardarse, se borra para no dejar nada en el llavero.
    let borrado = SecItemDelete([
        kSecClass as String: kSecClassKey,
        kSecAttrApplicationTag as String: etiqueta,
    ] as CFDictionary)
    return "se guardó (y se ha borrado, código \(borrado)); lo esperado era -34018"
}

}

// Clave de administración: Touch ID o la contraseña del Mac en cada firma.
var bloqueAdmin = Data()
paso("6. Crear la clave de administración (Touch ID o contraseña)") {
    let k = try SecureEnclave.P256.Signing.PrivateKey(
        accessControl: controlDeAcceso([.privateKeyUsage, .userPresence]))
    bloqueAdmin = k.dataRepresentation
    return "bloque de \(bloqueAdmin.count) bytes; crearla no pide nada"
}

debeFallar("6b. Firmar con la de administración sin permitir el diálogo") {
    let ctx = LAContext()
    ctx.interactionNotAllowed = true
    let k = try SecureEnclave.P256.Signing.PrivateKey(dataRepresentation: bloqueAdmin, authenticationContext: ctx)
    _ = try k.signature(for: mensaje)
    return "firmó sin presencia"
}

if !soloCancelar {
print("")
print(">>> Paso 7: va a aparecer el diálogo de Touch ID. ACEPTA (huella o contraseña).")
paso("7. Firmar con la de administración aceptando") {
    let inicio = DispatchTime.now().uptimeNanoseconds
    let ctx = LAContext()
    ctx.localizedReason = "probar la clave de administración de Atmosphere (aceptar)"
    let k = try SecureEnclave.P256.Signing.PrivateKey(dataRepresentation: bloqueAdmin, authenticationContext: ctx)
    let firma = try k.signature(for: mensaje)
    guard k.publicKey.isValidSignature(firma, for: mensaje) else { throw NSError(domain: "sonda", code: 7, userInfo: [NSLocalizedDescriptionKey: "la firma no verifica"]) }
    return "firmó y la firma verifica (\(String(format: "%.0f", ms(desde: inicio))) ms con el diálogo)"
}
print("")
print(">>> Retira el dedo del sensor. Siguiente paso en 5 segundos.")
Thread.sleep(forTimeInterval: 5)
}

print("")
print(">>> Paso 8: va a aparecer otra vez el diálogo. CANCELA.")
debeFallar("8. Firmar con la de administración cancelando") {
    let inicio = DispatchTime.now().uptimeNanoseconds
    defer { print("       (el paso 8 tardó \(String(format: "%.0f", ms(desde: inicio))) ms)") }
    let ctx = LAContext()
    ctx.localizedReason = "probar la clave de administración de Atmosphere (cancelar)"
    let k = try SecureEnclave.P256.Signing.PrivateKey(dataRepresentation: bloqueAdmin, authenticationContext: ctx)
    _ = try k.signature(for: mensaje)
    return "firmó aunque se canceló"
}

print("")
print("Fin. Pega todas las líneas BIEN / FALLO / INFO.")
