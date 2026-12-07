---
id: TT-0.13
titulo: Pasada de coherencia de la documentación
fase: 0
epica: E0.1 Cimientos técnicos
tamano: S
estado: hecha
depende_de: [TT-0.10, TT-0.11]
vistas: []
avisos: []
---

# TT-0.13 — Pasada de coherencia de la documentación

**Como** equipo de desarrollo, **quiero** comprobar que arquitectura, decisiones, fases, modelo de datos, interfaz y backlog no se contradicen, **para** empezar a programar sobre una base sin contradicciones.

## Cómo se comprueba

- [x] Todos los documentos declaran la misma versión.
- [x] Cada identificador citado (D, INV, H, S, V, HU) existe.
- [x] Cada funcionalidad de la arquitectura tiene al menos una historia, o consta como pendiente de fase 6 o 7.

## Referencias

- SEC-37 · DUD-40
- Depende de: TT-0.10, TT-0.11

## Notas de desarrollo

- 2026-11-28, set I: hecha. Resultado en `docs/pruebas/TT-0.13.md`; comprobación repetible con `python scripts/comprobar_referencias.py`.
