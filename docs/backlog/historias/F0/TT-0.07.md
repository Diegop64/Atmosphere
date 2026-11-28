---
id: TT-0.07
titulo: Prueba de concepto: emparejamiento CPace
fase: 0
epica: E0.1 Cimientos técnicos
tamano: M
estado: hecha
depende_de: []
vistas: []
avisos: []
---

# TT-0.07 — Prueba de concepto: emparejamiento CPace

**Como** equipo de desarrollo, **quiero** ejecutar CPace entre dos procesos, atado a un canal TLS, con una librería mantenida, **para** no depender de una pieza criptográfica sin comprobar.

## Cómo se comprueba

- [x] Dos procesos con el mismo código obtienen la misma clave; con códigos distintos, el intercambio falla. (Linux, Windows y entre el PC y un Mac M1, 2026-11-19.)
- [x] La librería elegida compila para Windows, macOS e iOS, y queda anotado su estado de mantenimiento y auditoría. (Windows y macOS hechos; en macOS, también compilada y probada en el propio Mac, set G. iOS aplazado a la fase 7, `D-62`. Evaluación en `docs/pruebas/TT-0.07.md`.)
- [x] Si no hay librería adecuada, queda escrita la alternativa (SPAKE2 con roles fijos). (Ninguna está auditada; se eligió una implementación propia de CPace según el borrador 21, no SPAKE2.)

## Referencias

- ARQ 9.2 · D-30 · SEC-03

## Notas de desarrollo

- Set F (2026-11-19): `net/src/cpace.rs` (CPACE-RISTR255-SHA512 del borrador `draft-irtf-cfrg-cpace-21`, con confirmación de clave de la sección 9.4) y `net/src/emparejamiento.rs` (código de 8 dígitos, ventana de 5 minutos, un fallo quema el código, tres cierran). Tests en `net/tests/emparejamiento.rs` y batería en `net/tests/fase0_set_f.rs`. Resultado en `docs/pruebas/TT-0.07.md`.
- Decisión del usuario (2026-11-19): CPace propio sobre `curve25519-dalek` y `ring`, en lugar de `pakery-cpace`, `pake-cpace` o SPAKE2: ninguna librería de PAKE equilibrado para Rust está auditada. Coincide byte a byte con los vectores del borrador. El set H debe revisar estas ~200 líneas.
- CPace usa como identidades los ID de la clave de identidad (SHA-256 de la clave pública), no las huellas de los certificados de conexión (duran 24 h). Aprobado por el usuario y anotado en ARQ 9.2 (2026-11-19).
- 2026-11-20, D-62: la compilación para iOS pasa a la fase 7. Queda en curso hasta el set G (macOS), donde se cierra.
- 2026-11-28, set G: `atmosphere-net` compilado en el propio Mac M1 (antes, desde el PC con `cargo zigbuild`), sin cambios: tests rápidos y batería del set F correctos. **Historia cerrada** (iOS, en la fase 7, D-62).
