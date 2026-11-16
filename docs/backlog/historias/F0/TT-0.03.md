---
id: TT-0.03
titulo: Prueba de concepto: sustituir un archivo de forma atómica en Windows
fase: 0
epica: E0.1 Cimientos técnicos
tamano: S
estado: hecha
depende_de: []
vistas: []
avisos: []
---

# TT-0.03 — Prueba de concepto: sustituir un archivo de forma atómica en Windows

**Como** equipo de desarrollo, **quiero** sustituir un archivo sin que quede a medias, también cuando otro programa lo tiene abierto, **para** saber cómo se comporta Windows antes de diseñar la cola de operaciones.

## Cómo se comprueba

- [x] Sustituir un archivo abierto en Word no pierde datos y devuelve un error reconocible.
- [x] Matar el proceso a mitad de una sustitución deja el archivo antiguo o el nuevo, nunca uno parcial.
- [x] Queda escrito qué llamadas del sistema se usan y con qué opciones.

## Pruebas automáticas

- [x] Funcionamiento: `sustituye_y_no_deja_temporales`, `mil_sustituciones_seguidas_dejan_la_ultima`, `sin_carpeta_da_un_error_claro`, `las_versiones_se_reconocen_y_un_trozo_no`.
- [x] Casos límite: `matar_a_mitad_deja_siempre_una_version_completa` (40 muertes); `clasifica_los_codigos_de_windows`.
- [x] Seguridad y H-14 (solo Windows; pasan en Windows): `un_archivo_abierto_sin_permitir_borrar_no_se_sustituye`, `un_lector_que_permite_borrar_no_impide_sustituir`. SEC-07 (descenso por manejadores) es de la fase 1 y no se prueba aquí.
- [x] Largas (`platform/tests/fase0_set_c.rs`): `tt003_mil_sustituciones_de_64_kb`, `tt003_muerte_a_mitad_500_veces_de_4_mb`. Pasan en Linux y en Windows.

## Referencias

- ARQ 6.4, 9.7 · H-14 · SEC-07

## Notas de desarrollo

- Código: `platform/src/sustitucion.rs`, `platform/examples/sustituir.rs`, `platform/tests/sustitucion_muerte.rs`. Resultado: `docs/pruebas/TT-0.03.md`.
- Set C (2026-11-16): muerte a mitad comprobada en Windows (500 de 500). Word de verdad: error EN USO (código 32), archivo intacto.
- Pregunta abierta: 6.4 "Comprobar el disco antes de sustituir" (punto 3) usa dos renombrados y deja un hueco si el proceso muere entre ambos. Ver el resultado.
