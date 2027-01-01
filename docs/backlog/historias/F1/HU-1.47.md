---
id: HU-1.47
titulo: Deshacer la última acción
fase: 1
epica: E1.4 Organizar
tamano: M
estado: hecha
depende_de: [HU-1.23, HU-1.26, HU-1.46]
vistas: [V-01, V-15]
avisos: []
---

# HU-1.47 — Deshacer la última acción

**Como** dueño de una carpeta compartida, **quiero** deshacer lo último que hice en la app, **para** corregir un error al momento.

## Cómo se comprueba en la app

- [ ] Tras enviar a la papelera, renombrar, mover o crear una carpeta desde la app, `Ctrl+Z` o "Deshacer" en la notificación lo revierte.
- [ ] Se pueden deshacer las últimas 20 acciones de la sesión, de la más reciente a la más antigua.
- [ ] Deshacer queda en la actividad como una acción más; no borra historial.
- [ ] Si el elemento cambió después (por ejemplo, se modificó desde otro programa), deshacer se rechaza y explica por qué.
- [ ] Los cambios hechos fuera de la app no se deshacen con `Ctrl+Z`; para eso está el historial.

## Referencias

- ARQ 6.15 · D-07, D-50
- Pantallas (INTERFAZ.md): V-01, V-15
- Depende de: HU-1.23, HU-1.26, HU-1.46

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-18, set J (`D-84`, decisión del usuario): se adelanta «Deshacer» para lo que hace ese set. `Ctrl+Z` y la notificación «Renombrado · Deshacer» deshacen la última acción de organizar de la sesión (renombrar, mover o crear una carpeta, que se quita si sigue vacía) con un cambio nuevo (`app/src/nucleo/organizar.rs`). Lo demás de esta historia (papelera, protección, el resto de V-15-E05) sigue pendiente.
- 2026-12-19, set K (`D-85`): también se deshace enviar a la papelera: `Ctrl+Z` y «Enviado a la papelera · Deshacer» lo restauran (`Hecho::Papelera`). Falta la protección (HU-1.46) y el resto de V-15-E05.
- 2026-12-30, set S (`D-96`): las 20 últimas, también añadir, restaurar y proteger. Contra la cuarta casilla, y por decisión del usuario: lo renombrado o movido que después se ha editado vuelve a su sitio con lo editado; lo demás se rechaza. Código: `app/src/nucleo/deshacer.rs`, `core/src/deshacer.rs`.
