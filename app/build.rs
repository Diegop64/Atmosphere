//! Prepara la app de Tauri al compilar: lee `tauri.conf.json`, los permisos de
//! `capabilities/` y, en Windows, incrusta el icono y el manifiesto en el ejecutable.

fn main() {
    tauri_build::build();
}
