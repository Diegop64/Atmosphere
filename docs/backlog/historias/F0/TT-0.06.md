---
id: TT-0.06
titulo: Prueba de concepto: claves en el chip de seguridad y presencia del usuario
fase: 0
epica: E0.1 Cimientos técnicos
tamano: L
estado: en_curso
depende_de: []
vistas: []
avisos: []
---

# TT-0.06 — Prueba de concepto: claves en el chip de seguridad y presencia del usuario

**Como** equipo de desarrollo, **quiero** crear y usar claves P-256 en el TPM y en el Secure Enclave, y una clave que exija Windows Hello o Touch ID, **para** confirmar el esquema de tres claves antes de programar el emparejamiento.

## Cómo se comprueba

- [ ] Se crea una clave no exportable en un PC con TPM y en un Mac con Secure Enclave, y se firma con ella. (PC hecho, 2026-11-18; falta el Mac, set G.)
- [ ] Se mide cuánto tarda una firma en cada plataforma. (PC: 11,9 ms en el TPM, 0,08 ms en memoria; falta el Mac.)
- [ ] Una clave de administración solo firma tras Windows Hello o Touch ID. (Windows Hello hecho: firma con PIN, no firma al cancelar; es RSA-2048. Falta Touch ID.)
- [ ] Queda escrito el comportamiento en equipos sin chip compatible. (Windows: plan B con el almacén del sistema, probado; sin Windows Hello se detecta. Falta el Mac.)

## Referencias

- ARQ 9.2 · D-30 · SEC-11, SEC-21, ESC-02

## Notas de desarrollo

- Set E (2026-11-18), parte de Windows: `platform/src/claves/` (`windows.rs`: TPM, almacén del sistema, clave en memoria, verificación; `hello.rs`: Windows Hello), `platform/examples/claves.rs`, `platform/tests/claves_windows.rs` (rápidos, almacén del sistema) y `platform/tests/fase0_set_e.rs` (batería con TPM). Resultado en `docs/pruebas/TT-0.06.md`.
- Hallazgo: Windows Hello (`KeyCredentialManager`) solo crea claves RSA-2048; no hay P-256 con presencia en Windows. Choca con SEC-21 para la clave de administración. Recomendación provisional: RSA-2048 solo para esa clave en Windows (su firma solo la comprueba el propio equipo).
- Sin paquetes nuevos: el crate `windows` 0.62.2 ya estaba en `Cargo.lock` por Tauri.
- 2026-11-18: las seis verificaciones de Windows pasan en el PC de pruebas (TPM 2.0, Windows Hello con PIN). Firma en el TPM: 11,9 ms (la arquitectura suponía cientos; corregido). Windows Hello firma con PKCS #1 v1.5. Batería 96/96. Sigue en curso por el Mac (set G) y por la decisión del algoritmo de la clave de administración.
- 2026-11-18, D-60: la clave de administración en Windows es RSA-2048 con Windows Hello (excepción acotada a SEC-21: solo la verifica el propio equipo). Descartada la P-256 con contraseña propia del TPM.
- 2026-11-20, D-62: la parte de iPhone pasa a la fase 7. Esta historia se cierra con el Mac (Secure Enclave y Touch ID, set G).
