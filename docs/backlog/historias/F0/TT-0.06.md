---
id: TT-0.06
titulo: Prueba de concepto: claves en el chip de seguridad y presencia del usuario
fase: 0
epica: E0.1 Cimientos técnicos
tamano: L
estado: hecha
depende_de: []
vistas: []
avisos: []
---

# TT-0.06 — Prueba de concepto: claves en el chip de seguridad y presencia del usuario

**Como** equipo de desarrollo, **quiero** crear y usar claves P-256 en el TPM y en el Secure Enclave, y una clave que exija Windows Hello o Touch ID, **para** confirmar el esquema de tres claves antes de programar el emparejamiento.

## Cómo se comprueba

- [x] Se crea una clave no exportable en un PC con TPM y en un Mac con Secure Enclave, y se firma con ella. (PC 2026-11-18; Mac 2026-11-28, set G.)
- [x] Se mide cuánto tarda una firma en cada plataforma. (PC: 11,9 ms en el TPM, 0,08 ms en memoria. Mac M1: 11,9 ms en el Secure Enclave, 0,026 ms en memoria.)
- [x] Una clave de administración solo firma tras Windows Hello o Touch ID. (Windows Hello: firma con PIN, no firma al cancelar; es RSA-2048. Touch ID: firma aceptando, no firma cancelando ni sin diálogo; es P-256.)
- [x] Queda escrito el comportamiento en equipos sin chip compatible. (Windows: plan B con el almacén del sistema, probado; sin Windows Hello se detecta. Mac: según la documentación; sin Secure Enclave se detecta y se dice; sin Touch ID pide la contraseña del Mac.)

## Referencias

- ARQ 9.2 · D-30 · SEC-11, SEC-21, ESC-02

## Notas de desarrollo

- Set E (2026-11-18), parte de Windows: `platform/src/claves/` (`windows.rs`: TPM, almacén del sistema, clave en memoria, verificación; `hello.rs`: Windows Hello), `platform/examples/claves.rs`, `platform/tests/claves_windows.rs` (rápidos, almacén del sistema) y `platform/tests/fase0_set_e.rs` (batería con TPM). Resultado en `docs/pruebas/TT-0.06.md`.
- Hallazgo: Windows Hello (`KeyCredentialManager`) solo crea claves RSA-2048; no hay P-256 con presencia en Windows. Choca con SEC-21 para la clave de administración. Recomendación provisional: RSA-2048 solo para esa clave en Windows (su firma solo la comprueba el propio equipo).
- Sin paquetes nuevos: el crate `windows` 0.62.2 ya estaba en `Cargo.lock` por Tauri.
- 2026-11-18: las seis verificaciones de Windows pasan en el PC de pruebas (TPM 2.0, Windows Hello con PIN). Firma en el TPM: 11,9 ms (la arquitectura suponía cientos; corregido). Windows Hello firma con PKCS #1 v1.5. Batería 96/96. Sigue en curso por el Mac (set G) y por la decisión del algoritmo de la clave de administración.
- 2026-11-18, D-60: la clave de administración en Windows es RSA-2048 con Windows Hello (excepción acotada a SEC-21: solo la verifica el propio equipo). Descartada la P-256 con contraseña propia del TPM.
- 2026-11-20, D-62: la parte de iPhone pasa a la fase 7. Esta historia se cierra con el Mac (Secure Enclave y Touch ID, set G).
- 2026-11-28, set G, parte de macOS. Evaluación de cómo usar el Secure Enclave desde Rust: guardar la clave en el llavero exige firmar el programa con un perfil de Apple (-34018 sin él, comprobado con una sonda); CryptoKit entrega un bloque cifrado por el chip que se guarda en un archivo. **Decidido por el usuario: CryptoKit desde Swift (`D-63`)**, sin paquetes nuevos (`swift-rs` ya estaba por Tauri). Código: `platform/swift/ClavesSE/`, `platform/build.rs`, `platform/src/claves/macos.rs`, `platform/tests/claves_macos.rs` (11 tests, con Cubre: ARQ 9.2, SEC-11, SEC-21), batería `platform/tests/fase0_set_g.rs` y órdenes de macOS en `platform/examples/claves.rs`.
- Resultados en el Mac M1: crear 19 ms; exportar, negado; firma en el Secure Enclave 11,9 ms (450 veces la de memoria: confirma ESC-02); Touch ID firma aceptando y no firma cancelando; sin diálogo, 100 de 100 intentos negados. Las tres claves son P-256: en macOS no hace falta la excepción de D-60.
- Corregido de paso un test de `defender` que fallaba si `atm-pruebas/temporales` no existía (D-57: reproducido y corregido).
- Queda como dato, no como requisito: probar `claves usar` tras reiniciar el Mac. **Historia cerrada** (la clave del iPhone, en la fase 7, D-62).
