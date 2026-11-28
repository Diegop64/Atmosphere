---
id: TT-0.10
titulo: Especificación del protocolo, escrita y revisada
fase: 0
epica: E0.1 Cimientos técnicos
tamano: L
estado: hecha
depende_de: [TT-0.06, TT-0.07, TT-0.08]
vistas: []
avisos: []
---

# TT-0.10 — Especificación del protocolo, escrita y revisada

**Como** equipo de desarrollo, **quiero** un documento con cada mensaje, los bytes exactos que se firman y las máquinas de estado del emparejamiento y de la sincronización, **para** programar las fases 2 a 4 contra una especificación revisada y no contra una descripción general.

## Cómo se comprueba

- [x] Existe `docs/PROTOCOLO.md` con el catálogo de mensajes de ARQ 7.6, su codificación y sus banderas de capacidad.
- [x] Están definidos los bytes firmados de propuestas, puntos de control, justificantes, avisos de revocación y registros de pares.
- [x] Incluye el modelo de amenazas en las tres direcciones.
- [x] Una revisión independiente no encuentra hallazgos críticos ni altos sin resolver. (0 críticos; los 13 altos, corregidos: `docs/revisiones/REVISION-PROTOCOLO.md`.)

## Referencias

- ARQ 7.2, 7.3, 7.6, 9.2 · D-29, D-42 · SEC-38, DUD-11

- Depende de: TT-0.06, TT-0.07, TT-0.08 (el protocolo se escribe con los resultados de esas pruebas; plan de la fase 0, set H)

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- Set H (2026-11-28): `docs/PROTOCOLO.md` v1.0 (sesión 1) y revisión independiente de un agente que solo leyó ese documento y ARQ 9.1 (sesión 2), en `docs/revisiones/REVISION-PROTOCOLO.md`. Vectores en `scripts/manuales/vectores_protocolo.py`. Resultado en `docs/pruebas/TT-0.10.md`.
- Pendiente de los autores: decisiones P-1 a P-19 (`PROTOCOLO.md`, apartado 9), entre ellas P-17 (la identidad sale del saludo TLS: cambia `net/src/tls.rs` en la fase 2), y los 24 hallazgos medios y bajos. Se aplican en el set I (TT-0.13).
