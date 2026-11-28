// swift-tools-version:5.9
// Parte en Swift de las claves de macOS (TT-0.06, set G). La compila `platform/build.rs`
// con swift-rs solo al compilar para macOS; en Windows y Linux no se usa.
//
// Sin dependencias: solo los frameworks del sistema (CryptoKit, LocalAuthentication,
// Security, Foundation). Nada se descarga.

import PackageDescription

let package = Package(
    name: "ClavesSE",
    platforms: [.macOS(.v11)],
    products: [
        .library(name: "ClavesSE", type: .static, targets: ["ClavesSE"]),
    ],
    targets: [
        .target(name: "ClavesSE", path: "Sources/ClavesSE"),
    ]
)
