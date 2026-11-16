---
id: TT-0.05
titulo: Prueba de concepto: almacén por bloques en paquetes
fase: 0
epica: E0.1 Cimientos técnicos
tamano: L
estado: pendiente
depende_de: []
vistas: []
avisos: []
---

# TT-0.05 — Prueba de concepto: almacén por bloques en paquetes

**Como** equipo de desarrollo, **quiero** un prototipo que trocea, comprime y guarda versiones en paquetes, medido con archivos reales, **para** fijar los tamaños de bloque y confirmar cuánto ahorra de verdad.

## Cómo se comprueba

- [ ] Se mide el tamaño de cada versión nueva con código, texto, .docx, .xlsx, PDF y PSD reales.
- [ ] Se comparan paquetes frente a un archivo por bloque en NTFS con un millón de bloques.
- [ ] Quedan fijados los tamaños mínimo, medio y máximo de bloque y el tamaño de paquete.
- [ ] Se mide la velocidad de indexación en SSD y en disco mecánico.

## Referencias

- ARQ 6.1.1 · D-24, D-33 · ESC-04

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
