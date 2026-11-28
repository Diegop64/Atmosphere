//! Compila la parte en Swift de las claves de macOS (`swift/ClavesSE`, set G) y la enlaza.
//!
//! Solo hace algo al compilar en un Mac para macOS; en Windows y Linux no hace nada. Usa
//! `swift-rs` (ya estaba en Cargo.lock por Tauri), que llama a `swift build` y enlaza el
//! runtime de Swift. Necesita Xcode o las herramientas de línea de órdenes de Apple.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // `cfg` en un build.rs se refiere al equipo que compila; la variable, al destino.
    #[cfg(target_os = "macos")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        swift_claves();
    }
}

#[cfg(target_os = "macos")]
fn swift_claves() {
    // swift-rs no recompila solo al cambiar el código Swift.
    println!("cargo:rerun-if-changed=swift/ClavesSE/Package.swift");
    println!("cargo:rerun-if-changed=swift/ClavesSE/Sources");
    let minimo = std::env::var("MACOSX_DEPLOYMENT_TARGET").unwrap_or_else(|_| "11.0".into());
    swift_rs::SwiftLinker::new(&minimo)
        .with_package("ClavesSE", "swift/ClavesSE")
        .link();
    for f in ["CryptoKit", "LocalAuthentication", "Security", "Foundation"] {
        println!("cargo:rustc-link-lib=framework={f}");
    }
    // El runtime de Swift viene con macOS (desde 10.14.4) en /usr/lib/swift.
    println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
}
