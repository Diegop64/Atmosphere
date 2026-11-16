---
id: TT-0.09
titulo: Prueba de concepto: análisis con Microsoft Defender desde la app
fase: 0
epica: E0.1 Cimientos técnicos
tamano: S
estado: en_revision
depende_de: []
vistas: []
avisos: []
---

# TT-0.09 — Prueba de concepto: análisis con Microsoft Defender desde la app

**Como** equipo de desarrollo, **quiero** lanzar un análisis de Defender sobre una carpeta y leer su resultado, **para** saber si el análisis al compartir puede incluirlo.

## Cómo se comprueba

- [x] La app lanza el análisis de una carpeta y obtiene si hubo detecciones.
- [x] Queda escrito qué ocurre si Defender está desactivado o hay otro antivirus.

## Referencias

- ARQ 6.11 · D-26

## Notas de desarrollo

- 2026-11-16, set B: `platform/src/defender.rs` y el programa `cargo run -p atmosphere-platform --example defender`. Comprobado en Windows el 2026-11-16 (carpeta limpia, EICAR y sin administrador). Resultado: [docs/pruebas/TT-0.09.md](../../../pruebas/TT-0.09.md).
