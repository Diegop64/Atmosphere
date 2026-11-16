---
id: TT-0.04
titulo: Prueba de concepto: vigilancia de carpetas bajo avalancha
fase: 0
epica: E0.1 Cimientos técnicos
tamano: M
estado: pendiente
depende_de: []
vistas: []
avisos: []
---

# TT-0.04 — Prueba de concepto: vigilancia de carpetas bajo avalancha

**Como** equipo de desarrollo, **quiero** medir qué ocurre al vigilar una carpeta donde cambian 200 000 archivos en un minuto, **para** diseñar la vigilancia sabiendo cuándo se pierden avisos.

## Cómo se comprueba

- [ ] Se mide cuántos avisos se pierden y cómo lo comunica el sistema.
- [ ] El reescaneo del subárbol afectado recupera todos los cambios.
- [ ] Queda escrito si el diario USN de NTFS sirve para recuperar cambios hechos con la app cerrada.

## Referencias

- ARQ 6.5 · S-07 · ESC-10

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
