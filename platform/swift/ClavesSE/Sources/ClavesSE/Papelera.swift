// Enviar a la papelera de macOS lo que se borra desde Atmosphere (set K de la fase 1,
// HU-1.26, D-85). Lo llama `platform/src/papelera.rs`. Vive en este paquete porque es el que
// ya compila y enlaza `build.rs`; no tiene que ver con las claves.
//
// Mismas reglas que ClavesSE.swift: solo tipos C en la frontera, y el error vuelve como
// código y texto en búferes que reserva Rust.

import Foundation

/// Envía `ruta` (UTF-8, sin cero final) a la papelera con `FileManager.trashItem`.
/// Devuelve 0 si se hizo; 9 si no, con el código y el texto del error.
@_cdecl("atm_a_la_papelera")
public func atm_a_la_papelera(
    _ ruta: UnsafePointer<UInt8>, _ rutaLen: Int,
    _ errCodigo: UnsafeMutablePointer<Int64>, _ errTexto: UnsafeMutablePointer<UInt8>,
    _ errCap: Int, _ errLen: UnsafeMutablePointer<Int>
) -> Int32 {
    func escribir(_ codigo: Int64, _ mensaje: String) {
        errCodigo.pointee = codigo
        let bytes = Array(mensaje.utf8.prefix(max(errCap, 0)))
        for (i, b) in bytes.enumerated() { errTexto[i] = b }
        errLen.pointee = bytes.count
    }
    let datos = Data(bytes: ruta, count: rutaLen)
    guard let texto = String(data: datos, encoding: .utf8) else {
        escribir(0, "la ruta no es UTF-8")
        return 9
    }
    let url = URL(fileURLWithPath: texto)
    do {
        try FileManager.default.trashItem(at: url, resultingItemURL: nil)
        return 0
    } catch {
        let e = error as NSError
        escribir(Int64(e.code), e.localizedDescription)
        return 9
    }
}
