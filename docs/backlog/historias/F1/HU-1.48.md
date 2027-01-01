---
id: HU-1.48
titulo: Seguir funcionando al cerrar la ventana
fase: 1
epica: E1.1 Esqueleto de la app
tamano: M
estado: hecha
depende_de: [HU-1.12, HU-1.46]
vistas: [V-15, V-13]
avisos: [A-20]
---

# HU-1.48 — Seguir funcionando al cerrar la ventana

**Como** usuario de la app, **quiero** que la app siga trabajando en segundo plano cuando cierro la ventana, y que arranque con el equipo, **para** que mis cambios se sigan guardando sin tener la ventana abierta.

## Cómo se comprueba en la app

- [ ] Al cerrar la ventana, la app sigue con un icono junto al reloj; la primera vez lo explica.
- [ ] Con la ventana cerrada, modificar un texto de una carpeta compartida crea su versión igual que con ella abierta.
- [ ] El icono indica si hay una tarea en curso o algo que necesita atención, y su menú permite abrir la ventana y salir.
- [ ] "Salir" cierra la app del todo; si hay una tarea en curso, pregunta antes.
- [ ] Tras reiniciar el equipo, la app arranca sola en segundo plano; se puede desactivar en Ajustes.

## Referencias

- ARQ 6.13 · D-48
- Pantallas (INTERFAZ.md): V-15, V-13
- Avisos (INTERFAZ.md, sección 6): A-20
- Depende de: HU-1.12, HU-1.46

## Notas de desarrollo

- 2026-12-30, set S (`D-96`): abrir con el equipo queda **apagado de fábrica** hasta que haya instalador (decisión del usuario); en el Mac, pendiente. Al cerrar la ventana se quita del todo y al abrirla vuelve a donde estaba. Una sola Atmosphere a la vez. Código: `app/src/bandeja.rs`, `app/src/nucleo/segundo_plano.rs`, `platform/src/{instancia,arranque}.rs`.
- 2027-01-01: comprobado en Windows por la batería S, con la app de verdad. Para saber si hay ventana no vale `MainWindowHandle`: `tao` tiene siempre otra, invisible, que Windows da por visible.
