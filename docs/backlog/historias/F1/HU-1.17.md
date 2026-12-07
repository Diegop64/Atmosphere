---
id: HU-1.17
titulo: Restaurar una versión anterior
fase: 1
epica: E1.3 Versiones
tamano: M
estado: pendiente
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
