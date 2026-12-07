---
id: TT-0.11
titulo: Confirmar límites, objetivos y parámetros con mediciones
fase: 0
epica: E0.1 Cimientos técnicos
tamano: M
estado: hecha
depende_de: [TT-0.04, TT-0.05]
vistas: []
avisos: []
---

# TT-0.11 — Confirmar límites, objetivos y parámetros con mediciones

**Como** equipo de desarrollo, **quiero** sustituir por valores medidos las estimaciones de la tabla de límites y los parámetros abiertos, **para** que los criterios de las fases siguientes sean compromisos reales.

## Cómo se comprueba

- [x] Cada fila de la tabla de límites y objetivos está confirmada o corregida.
- [x] Quedan fijados el umbral de archivo grande, el de texto, la ventana de autoguardado y el umbral del freno.
- [x] Se mide la tormenta de 50 000 archivos con lotes de 500 cambios.

## Referencias

- FASES: límites y objetivos · D-21, D-36, D-44, D-58, D-59 · ESC-01, ESC-24
- Depende de: TT-0.04, TT-0.05

## Notas de desarrollo

- 2026-11-28, set I: hecha. Resultado en `docs/pruebas/TT-0.11.md`: tabla de límites sin estimaciones; hallazgos (pausas de varios segundos, índice `entry_revs_seq`) llevados a la fase 1 y al esquema v1.2.
- 2026-11-16, D-58/D-59: los límites y objetivos de espacio deben contar con que los documentos no se duplican y conservan 10 versiones.
