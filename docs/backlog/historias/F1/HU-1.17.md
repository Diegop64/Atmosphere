---
id: HU-1.17
titulo: Restaurar una versión anterior
fase: 1
epica: E1.3 Versiones
tamano: M
estado: hecha
depende_de: [HU-1.14]
vistas: [V-03]
avisos: [A-07, A-13]
---

# HU-1.17 — Restaurar una versión anterior

**Como** dueño de una carpeta compartida, **quiero** volver a una versión anterior de un archivo, **para** deshacer un cambio que no quería.

## Cómo se comprueba en la app

- [ ] Tras restaurar la versión 3 de un archivo con 5 versiones, el archivo en disco tiene el contenido de la 3.
- [ ] El historial muestra una versión 6 de origen "restauración"; las versiones 4 y 5 siguen ahí.
- [ ] Si el archivo está abierto en otro programa, se indica "en uso" y la restauración se completa al cerrarlo.
- [ ] Restaurar sobre un archivo que cambió en disco sin que la app lo haya procesado no destruye ese cambio: el archivo actual se aparta, se comprueba y solo entonces se coloca el restaurado (dos renombrados, `D-69`).

## Referencias

- Set I: D-69 · TT-0.03 · ARQ 6.4
- ARQ 6.6 · D-07 · INV-04
- Pantallas (INTERFAZ.md): V-03
- Avisos (INTERFAZ.md, sección 6): A-07, A-13
- Depende de: HU-1.14

## Notas de desarrollo

- 2026-11-28, set I: D-69: dos renombrados con el diario de intenciones; el mecanismo atómico de Windows está en ARQ 6.4 (TT-0.03).
- 2026-12-15, set G: código hecho; **falta comprobarlo en el PC** (`.\pruebas -Completas 1a,1a2,1b,1c,1d,1e,1f,1g` y las casillas). Decisiones en `D-80`.
  - **Núcleo** (`core::cola::restaurar`): temporal junto al archivo fuera del escritor (`preparar_temporal`); en el escritor, intención en `intents`, apartar, comprobar (tamaño, fecha y huella de la versión actual), colocar y una transacción con la versión de origen `restauracion`, la revisión y la entrada `restaurar`. Si el archivo cambió sin guardarse, `CambioEnDisco`: la app lo guarda como versión y vuelve a pedirla (`DUD-38`). Al abrir la cola, `recuperar_restauraciones` (antes de leer la carpeta, `D-69`). Un documento restaurado es una copia, no un enlace a `whole\`.
  - **App** (`app::nucleo::restaurar`): `restaurar`, `cancelar_restauracion`; si está en uso, pendiente en el diario y un hilo `atm-restaurar` la reintenta (1, 2, 4… 30 s), también tras cerrar y abrir la app.
  - **Ventana:** «Restaurar esta versión» y «Restaurar la versión de la izquierda» con A-07; A-13 si está en uso; aviso en el historial y en Tareas (En espera) con «Cancelar la restauración».
  - Tests: `core/tests/restaurar.rs` (6, uno muere de verdad en dos puntos con la función `fallos`). Integración (`D-74`): `app\tests\fase1_set_g.rs`, pasos 3 a 7.
- 2026-12-16, cierre del set G. En el PC: `.\pruebas -Completas 1a,1a2,1b,1c,1d,1e,1f,1g` (`pruebas-2026-12-16_105907`: 268 de 269; falló el paso 6 de la batería G por cómo estaba hecha la prueba, ver `D-80`) y `.\pruebas -Completas 1g` (`pruebas-2026-12-16_114341`): 261 de 261, la batería `fase1_set_g` con los 11 pasos y ninguno saltado (archivo abierto sin dejar borrarlo, restauración pendiente tras cerrar y abrir la app, «Cambia sin parar» a los 300 s, 19 versiones de 40 MB en 0,25 MB). Las casillas en la app, sin revisar a mano por el usuario.
