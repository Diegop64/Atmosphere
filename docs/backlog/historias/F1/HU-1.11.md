---
id: HU-1.11
titulo: Dejar de compartir una carpeta y reanudar
fase: 1
epica: E1.2 Crear y explorar una carpeta compartida
tamano: S
estado: pendiente
depende_de: [HU-1.14]
vistas: [V-07]
avisos: [A-19]
---

# HU-1.11 — Dejar de compartir una carpeta y reanudar

**Como** dueño de una carpeta compartida, **quiero** quitar una carpeta compartida sin perder sus archivos ni su historial, **para** poder volver a activarlo más adelante.

## Cómo se comprueba en la app

- [ ] "Dejar de compartir" quita la carpeta de la barra lateral; la carpeta y sus archivos siguen intactos.
- [ ] Al crear de nuevo una carpeta compartida sobre la misma carpeta, la app ofrece reanudarlo y el historial anterior sigue disponible.
- [ ] "Eliminar el historial" no está disponible todavía (fase 5) y así se indica.

## Referencias

- ARQ 6.6 · DUD-25
- Pantallas (INTERFAZ.md): V-07
- Avisos (INTERFAZ.md, sección 6): A-19
- Depende de: HU-1.14

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
