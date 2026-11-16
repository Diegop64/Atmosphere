//! Punto de entrada del ejecutable de escritorio.

// En Windows, sin esto se abriría también una consola negra detrás de la ventana.
// En compilaciones de depuración se deja la consola para ver los mensajes.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    atmosphere_app::run();
}
