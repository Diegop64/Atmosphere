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

## Referencias

- ARQ 6.6 · D-07 · INV-04
- Pantallas (INTERFAZ.md): V-03
- Avisos (INTERFAZ.md, sección 6): A-07, A-13
- Depende de: HU-1.14

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
