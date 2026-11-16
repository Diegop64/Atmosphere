---
id: HU-1.26
titulo: Borrar desde la app y recuperar de la papelera
fase: 1
epica: E1.5 Borrar y recuperar
tamano: M
estado: pendiente
depende_de: [HU-1.14]
vistas: [V-04, V-01]
avisos: [A-06]
---

# HU-1.26 — Borrar desde la app y recuperar de la papelera

**Como** dueño de una carpeta compartida, **quiero** que lo que borro vaya a una papelera de la que puedo recuperarlo, **para** que borrar no sea irreversible.

## Cómo se comprueba en la app

- [ ] Borro un archivo desde la app: desaparece del explorador y del disco, y aparece en la Papelera.
- [ ] Lo restauro: vuelve a su carpeta con el mismo contenido y todo su historial.
- [ ] Si su nombre ya está ocupado al restaurar, se restaura con un nombre alternativo y se avisa.
- [ ] Funciona igual con una foto de 20 MB y con un texto.

## Referencias

- ARQ 6.6 · D-07 · INV-04
- Pantallas (INTERFAZ.md): V-04, V-01
- Avisos (INTERFAZ.md, sección 6): A-06
- Depende de: HU-1.14

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
