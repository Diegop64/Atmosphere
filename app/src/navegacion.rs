//! Qué páginas puede cargar la ventana (ARQ 9.8, SEC-08; HU-1.54).
//!
//! La ventana solo muestra la interfaz propia de la app, que Tauri sirve desde su protocolo
//! interno: `tauri://localhost/…` en macOS y Linux, y `http://tauri.localhost/…` (o `https://`)
//! en Windows. Cualquier otra dirección (una web, un archivo del disco, `javascript:`,
//! `data:`) se rechaza en el núcleo, aunque la página lo intentara.

use tauri::Url;

/// `true` si la ventana puede cargar `url`.
pub fn permitida(url: &Url) -> bool {
    match url.scheme() {
        "tauri" => url.host_str() == Some("localhost"),
        "http" | "https" => url.host_str() == Some("tauri.localhost") && url.port().is_none(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> bool {
        permitida(&Url::parse(s).unwrap())
    }

    #[test]
    fn las_paginas_propias_de_la_app_se_cargan() {
        assert!(p("tauri://localhost/"));
        assert!(p("tauri://localhost/index.html"));
        assert!(p("http://tauri.localhost/"));
        assert!(p("http://tauri.localhost/index.html?paso=1#a"));
        assert!(p("https://tauri.localhost/index.html"));
    }

    /// Cubre: ARQ 9.8, SEC-08. Ninguna otra dirección se carga.
    #[test]
    fn seguridad_ninguna_otra_direccion_se_carga() {
        for u in [
            "https://example.com/",
            "http://localhost/",
            "http://tauri.localhost.example.com/",
            "http://example.com/tauri.localhost",
            "http://tauri.localhost:8080/",
            "https://user@tauri.localhost.evil/",
            "tauri://evil/",
            "file:///C:/Windows/System32/",
            "javascript:alert(1)",
            "data:text/html,<script>alert(1)</script>",
            "about:blank",
            "ms-settings:deviceencryption",
            "ipc://localhost/",
        ] {
            assert!(!p(u), "se permitió {u}");
        }
    }
}
