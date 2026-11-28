---
id: TT-0.02
titulo: Prueba de concepto: ventana Tauri 2 en Windows, macOS e iPhone
fase: 0
epica: E0.1 Cimientos técnicos
tamano: M
estado: hecha
depende_de: []
vistas: []
avisos: []
---

# TT-0.02 — Prueba de concepto: ventana Tauri 2 en Windows, macOS e iPhone

**Como** equipo de desarrollo, **quiero** una ventana mínima de Tauri 2 que llame al núcleo en Rust en las tres plataformas, **para** confirmar que el framework elegido sirve antes de construir sobre él.

## Cómo se comprueba

- [x] La misma app mínima arranca en Windows y en macOS y muestra un dato devuelto por el núcleo. (Windows 2026-11-16; macOS 2026-11-28, set G.)
- [ ] Hay un resultado escrito sobre iPhone: funciona, funciona con estas limitaciones, o no funciona y esta es la alternativa. (Aplazado a la fase 7, `D-62`; no impide cerrar la historia.)
- [ ] En iPhone se comprueba el acceso a la clave del Secure Enclave y el permiso de red local. (Aplazado a la fase 7, `D-62`; no impide cerrar la historia.)

## Referencias

- ARQ 11, 5.4 · D-10 · SEC-36

## Notas de desarrollo

- 2026-11-16, set B: app mínima en `app/` (Tauri 2.12.5, comando `cmd_info_nucleo`). Funciona en Linux y en Windows (comprobado el 2026-11-16; arranque `--release` en caliente: 220-320 ms, media 280 ms; ejecutable de 10 MB). La parte de Windows está completa; la historia sigue abierta hasta macOS e iPhone (set G). Resultado: [docs/pruebas/TT-0.02.md](../../../pruebas/TT-0.02.md).
- 2026-11-20, D-62: las partes de iPhone pasan a la fase 7. Esta historia se cierra con macOS (set G); las comprobaciones de iPhone se hacen al empezar la fase 7.
- 2026-11-28, set G: la misma app funciona en macOS (Mac M1, macOS 14.6.1) sin cambios en el código: muestra el dato del núcleo, cambia con `version_app: "prueba"`, `clippy` sin avisos. Arranque `--release`: 1133 ms la primera vez tras compilar; después 282-292 ms (media 287 ms), como en Windows. Ejecutable de 12 MB. Basta con las herramientas de línea de órdenes de Apple (Xcode solo para iPhone). Por dos avisos de seguridad nuevos en paquetes de Tauri, el usuario decide subir `url` a 2.5.9 y `cookie` a 0.18.3 (solo `Cargo.lock`). **Historia cerrada** (D-62).
