---
id: HU-1.01
titulo: Abrir la app y ver la ventana principal
fase: 1
epica: E1.1 Esqueleto de la app
tamano: M
estado: hecha
depende_de: [TT-0.02]
vistas: [V-01, V-02]
avisos: []
---

# HU-1.01 — Abrir la app y ver la ventana principal

**Como** usuario de la app, **quiero** abrir Atmosphere y ver la ventana con sus zonas: menús arriba, barra lateral, zona central y panel derecho, **para** tener dónde probar todo lo demás.

## Cómo se comprueba en la app

- [x] Al abrir la app aparece la ventana con las cinco zonas de INTERFAZ 2.
- [x] Sin carpetas compartidas, la zona central muestra el estado vacío con el botón para crear la primera.
- [x] La ventana se puede redimensionar y el panel derecho se puede ocultar y mostrar.
- [x] Cerrar y volver a abrir conserva el tamaño de la ventana.

## Referencias

- INTERFAZ 2 · ARQ 9.8 · D-45
- Pantallas (INTERFAZ.md): V-01, V-02
- Depende de: TT-0.02

## Notas de desarrollo

- 2026-12-10, set A: código hecho. **Cerrada el 2026-12-11** (ver la última nota).
  - La ventana tiene las cinco zonas de INTERFAZ 2.1, con los menús de 2.2 completos. Solo funciona lo que ya existe: Ajustes y estado (`Ctrl+,`), mostrar u ocultar el panel (`Ctrl+I`) y la barra lateral (`Ctrl+B`), Explorador (`Ctrl+1`), Acerca de, Cerrar ventana y Salir (`Ctrl+W`, `Ctrl+Q`). Lo demás aparece deshabilitado; lo de fases futuras, con «(próximamente)».
  - Las columnas se redimensionan arrastrando o con las flechas: la barra lateral entre 220 y 280 px y el panel entre 300 y 380 px (INTERFAZ 2.1).
  - El tamaño de la ventana se guarda al cerrar (también con Salir) en `settings.ventana` de `device.sqlite`, con código propio y sin plugin de Tauri, para no dar permisos a la ventana. Si estaba maximizada, se guarda la marca y se conserva el tamaño normal. La ventana arranca oculta y se muestra ya con su tamaño.
  - Código: `app/src/lib.rs`, `app/ui/` (`index.html`, `estilo.css`, `main.js`) y `core::equipo::Ventana`. Tests: `core/tests/equipo.rs` (`hu101_…`). ARQ 9.8: todo el texto se pone con `textContent`.
  - Integración (`D-74`): `app\tests\fase1_set_a.rs`, paso 12 (tamaño de la ventana entre sesiones). La lógica de los comandos está en `app::nucleo`, sin Tauri, para que la batería siga el mismo camino que la ventana.
- 2026-12-11, cierre del set A. En el PC con Windows: `.\pruebas -Modo Completas -Fase 1 -Set a` (informe `pruebas-2026-12-11_090148`) con 176 de 176 tests. La batería `fase1_set_a` hizo los 15 pasos con el TPM de verdad (huella de prueba `E6F5-2AD1-E7D3-1417`, borrada al terminar). El usuario comprobó la ventana a mano.
