---
id: HU-1.04
titulo: Crear una carpeta compartida sobre una carpeta
fase: 1
epica: E1.2 Crear y explorar una carpeta compartida
tamano: M
estado: pendiente
depende_de: [HU-1.02, TT-0.12]
vistas: [V-06, V-01]
avisos: [A-18]
---

# HU-1.04 — Crear una carpeta compartida sobre una carpeta

**Como** usuario de la app, **quiero** elegir una carpeta de mi equipo y convertirla en una carpeta compartida, **para** empezar a versionar su contenido.

## Cómo se comprueba en la app

- [ ] Tras elegir una carpeta y un nombre, la carpeta compartida aparece en la barra lateral.
- [ ] No se puede elegir una carpeta dentro de otra carpeta compartida, ni la raíz de un disco, ni un disco que no sea NTFS; cada caso muestra su motivo.
- [ ] En el disco aparece la carpeta oculta `.atmosphere` y la carpeta elegida no se modifica.
- [ ] Al reiniciar la app, la carpeta compartida sigue ahí.

## Referencias

- ARQ 6.1 · D-33, D-35 · INV-12
- Pantallas (INTERFAZ.md): V-06, V-01
- Avisos (INTERFAZ.md, sección 6): A-18
- Depende de: HU-1.02, TT-0.12

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
