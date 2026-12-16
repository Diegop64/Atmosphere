---
id: HU-1.25
titulo: Archivos en uso o que no dejan de cambiar
fase: 1
epica: E1.4 Organizar
tamano: S
estado: hecha
depende_de: [HU-1.17]
vistas: [V-01]
avisos: [A-13]
---

# HU-1.25 — Archivos en uso o que no dejan de cambiar

**Como** dueño de una carpeta compartida, **quiero** ver cuándo la app no puede procesar un archivo porque otro programa lo tiene ocupado, **para** entender por qué algo no se actualiza.

## Cómo se comprueba en la app

- [ ] Un archivo abierto en exclusiva por otro programa muestra el estado "en uso" si hay una operación esperando.
- [ ] Al cerrarlo, la operación se completa sola y el estado desaparece.
- [ ] Un archivo que cambia sin parar durante más de 5 minutos muestra "cambia sin parar".
- [ ] Mientras tanto, el resto de la carpeta compartida sigue funcionando.

## Referencias

- ARQ 6.4, 6.5 · H-14 · ESC-03, ESC-11
- Pantallas (INTERFAZ.md): V-01
- Avisos (INTERFAZ.md, sección 6): A-13
- Depende de: HU-1.17

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-15, set G: código hecho; **falta comprobarlo en el PC**. Decisiones en `D-80`.
  - **Cuándo se mira cada ruta** (`app::nucleo::ritmo`, con pruebas de tiempos): 2 s sin avisos y fecha de hace más de 2 s; lo que no se puede leer se reintenta a los 2, 4, 8, 16 y 30 s, sin rendirse; si lo tiene otro programa, «En uso». **Ráfagas:** más de 5 guardados en un minuto (o lo que diga la regla) dejan una versión por minuto, la última; lo que no se queda quieto nunca, también una por minuto. A los 5 minutos, «Cambia sin parar», hasta que se calma.
  - **Núcleo:** `Cola::marcar_estado` (sin revisión), `reconciliar::Grupo::{en_uso, versionadas}`, `reglas::rafaga`, migración 5 (`space.burst_threshold`, `rules.burst_threshold`).
  - **Ventana:** «En uso» y «Cambia sin parar» en la lista; columna «Ráfagas» en las reglas de la carpeta (V-07).
  - Integración: `app\tests\fase1_set_g.rs`, pasos 6 y 8 (con los tiempos de verdad).
- 2026-12-16, cierre del set G. En el PC: `.\pruebas -Completas 1a,1a2,1b,1c,1d,1e,1f,1g` (`pruebas-2026-12-16_105907`: 268 de 269; falló el paso 6 de la batería G por cómo estaba hecha la prueba, ver `D-80`) y `.\pruebas -Completas 1g` (`pruebas-2026-12-16_114341`): 261 de 261, la batería `fase1_set_g` con los 11 pasos y ninguno saltado (archivo abierto sin dejar borrarlo, restauración pendiente tras cerrar y abrir la app, «Cambia sin parar» a los 300 s, 19 versiones de 40 MB en 0,25 MB). Las casillas en la app, sin revisar a mano por el usuario.
