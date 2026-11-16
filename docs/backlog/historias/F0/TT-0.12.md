---
id: TT-0.12
titulo: Esquema de datos v1 y sistema de migraciones
fase: 0
epica: E0.1 Cimientos técnicos
tamano: M
estado: en_revision
depende_de: [TT-0.01]
vistas: []
avisos: []
---

# TT-0.12 — Esquema de datos v1 y sistema de migraciones

**Como** equipo de desarrollo, **quiero** que la app cree las tres bases de datos desde `docs/esquema/*.sql` y sepa migrarlas, **para** que el esquema del documento y el del código sean el mismo.

## Cómo se comprueba

- [x] Un test crea las tres bases desde los archivos SQL y comprueba restricciones y tablas de solo añadir.
- [x] Una migración de prueba (v1 a v2) conserva los datos.
- [x] Las consultas de referencia de MODELO-DATOS 6 usan índice.

## Referencias

- MODELO-DATOS · D-40
- Depende de: TT-0.01

## Notas de desarrollo

Hecho en la sesión del set A (2026-11-15). Resultado: [docs/pruebas/TT-0.12.md](../../../pruebas/TT-0.12.md).

- Comprobado en Linux. Para pasar a `hecha`: repetir `cargo test` en Windows.
- Los tests destaparon dos consultas lentas en el esquema del documento; corregidas (MODELO-DATOS v1.1).
