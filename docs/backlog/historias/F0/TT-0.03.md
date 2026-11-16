---
id: TT-0.03
titulo: Prueba de concepto: sustituir un archivo de forma atómica en Windows
fase: 0
epica: E0.1 Cimientos técnicos
tamano: S
estado: pendiente
depende_de: []
vistas: []
avisos: []
---

# TT-0.03 — Prueba de concepto: sustituir un archivo de forma atómica en Windows

**Como** equipo de desarrollo, **quiero** sustituir un archivo sin que quede a medias, también cuando otro programa lo tiene abierto, **para** saber cómo se comporta Windows antes de diseñar la cola de operaciones.

## Cómo se comprueba

- [ ] Sustituir un archivo abierto en Word no pierde datos y devuelve un error reconocible.
- [ ] Matar el proceso a mitad de una sustitución deja el archivo antiguo o el nuevo, nunca uno parcial.
- [ ] Queda escrito qué llamadas del sistema se usan y con qué opciones.

## Referencias

- ARQ 6.4, 9.7 · H-14 · SEC-07

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
