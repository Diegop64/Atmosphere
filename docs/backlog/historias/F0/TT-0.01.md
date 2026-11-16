---
id: TT-0.01
titulo: Repositorio, integración continua y auditoría de dependencias
fase: 0
epica: E0.1 Cimientos técnicos
tamano: M
estado: hecha
depende_de: []
vistas: []
avisos: []
---

# TT-0.01 — Repositorio, integración continua y auditoría de dependencias

**Como** equipo de desarrollo, **quiero** un repositorio con la estructura de módulos, formato, linter, tests y auditoría de dependencias en cada cambio, **para** que cualquier historia posterior se integre con las mismas garantías.

## Cómo se comprueba

- [x] La integración continua compila y pasa un test en Windows.
- [x] `cargo audit` y `cargo deny` se ejecutan en cada cambio y fallan ante una dependencia vulnerable.
- [x] La estructura de carpetas coincide con la de ARQ 11 (core, sync, net, platform, app, daemon).

## Referencias

- ARQ 11, 9.9 · D-10

## Notas de desarrollo

Hecho en la sesión del set A (2026-11-15). Resultado: [docs/pruebas/TT-0.01.md](../../../pruebas/TT-0.01.md).

- La primera casilla queda sin marcar: la integración continua solo se puede ver al subir los cambios a GitHub.
- La auditoría detectó una vulnerabilidad real en la primera versión de `rusqlite` instalada; se subió a la 0.43.0.
- Para pasar a `hecha`: ejecutar los comandos en Windows y ver la integración continua en verde y, con un fallo a propósito, en rojo.

**Comprobado en Windows por los autores (2026-11-16)**: tests, formato, linter, `cargo deny` y `cargo audit` en local, e integración continua en verde en GitHub (commit d1a4d38).
