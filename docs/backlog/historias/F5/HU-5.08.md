---
id: HU-5.08
titulo: Rendimiento con carpetas compartidas muy grandes
fase: 5
epica: E5.1 Endurecimiento
tamano: L
estado: pendiente
depende_de: [HU-4.15]
vistas: [V-01]
avisos: []
---

# HU-5.08 — Rendimiento con carpetas compartidas muy grandes

**Como** dueño de una carpeta compartida, **quiero** que la app siga siendo usable con un millón de archivos, **para** no tener que partir mis carpetas.

## Cómo se comprueba en la app

- [ ] Con 1 000 000 de entradas, la comprobación al arrancar tarda menos de 2 minutos.
- [ ] Un miembro resincroniza esa carpeta compartida en menos de 3 minutos por cable.
- [ ] La base de datos de la carpeta compartida ocupa menos de 1,6 GB.
- [ ] Listar una carpeta del pasado sigue por debajo de 200 ms.

## Referencias

- FASES: límites y objetivos · ESC-12, ESC-13
- Pantallas (INTERFAZ.md): V-01
- Depende de: HU-4.15

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
