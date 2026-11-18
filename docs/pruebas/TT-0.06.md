# TT-0.06 — Prueba de concepto: claves en el chip de seguridad y presencia del usuario

**Estado:** parte de Windows hecha (2026-11-18): las seis verificaciones del plan pasan en el PC de pruebas. Decidido D-60: clave de administración RSA-2048 con Windows Hello. **Pendiente:** la parte de macOS (set G).

## Qué se ha hecho

Tres claves por equipo, como pide ARQ 9.2:

| Clave | Dónde | Código |
|---|---|---|
| Identidad | TPM ("Microsoft Platform Crypto Provider") o, sin chip, almacén del sistema ("Microsoft Software Key Storage Provider", cifrado con la cuenta del usuario) | `platform/src/claves/windows.rs`, `ClaveGuardada` |
| Administración | Windows Hello (`KeyCredentialManager`): cada firma pide PIN, huella o cara | `platform/src/claves/hello.rs`, `ClaveHello` |
| Operación | Memoria (BCrypt), sin guardar | `platform/src/claves/windows.rs`, `ClaveMemoria` |

- Identidad y operación: **ECDSA P-256**, firma `r ‖ s` de 64 bytes sobre un resumen SHA-256. La clave guardada se crea con política de exportación 0 (no exportable) y se reabre por nombre (también tras reiniciar).
- Las firmas se verifican **fuera del chip**, con la clave pública importada en BCrypt, como hará el otro equipo.
- El programa intenta exportar la clave privada en dos formatos (`ECCPRIVATEBLOB` y PKCS #8): lo correcto es que Windows lo niegue. Si saliera algo, no se muestra: se borra y cuenta como fallo.
- Estado del TPM con `Tbsi_GetDeviceInfo`.
- `windows-sys` (ya usado desde el set C) con dos funciones más, y el crate `windows` para Windows Hello, que es una API WinRT. **Ningún paquete nuevo**: `windows` 0.62.2 ya estaba en `Cargo.lock` por Tauri.

## Hallazgo antes de ejecutar: Windows Hello solo crea claves RSA

La documentación de Microsoft dice que las claves de `KeyCredentialManager` son RSA de 2048 bits, y Chromium lo confirma en su código. **No hay forma de tener una clave ECDSA P-256 atada a Windows Hello.** Choca con SEC-21 ("ECDSA P-256, el único algoritmo común a TPM y Secure Enclave") para la clave de administración.

Opciones, a decidir con los resultados:

1. **Clave de administración RSA-2048 en Windows** (P-256 en Mac). Su firma solo la comprueba el propio equipo (registro de pares y permisos en `device.sqlite`), así que no hace falta que los demás equipos la entiendan. Es una excepción acotada a SEC-21.
2. **P-256 en el TPM con contraseña propia** de la clave (`NCRYPT_UI_POLICY`): no es Windows Hello, es otra contraseña. Va contra "sin contraseñas".
3. **P-256 sin presencia y un diálogo de Windows Hello aparte** (`UserConsentVerifier`): el diálogo no está atado a la clave; un programa malicioso con la sesión abierta podría firmar sin él. No cumple SEC-11.

**Decidido (D-60, 2026-11-18): la opción 1.** Los autores valoraron también la 2 (P-256 con contraseña propia y cambiable, que comprueba el TPM) y la descartaron: añade una contraseña que se puede olvidar. Además, la documentación de Microsoft dice que la firma usa PSS y Chromium la verifica como PKCS #1 v1.5: el programa prueba los dos rellenos y dice cuál vale.

Otro detalle: desde un programa de consola, **el diálogo de Windows Hello puede aparecer detrás de las demás ventanas** (fallo conocido de Windows, documentado por Chromium). Si no se ve, buscarlo en la barra de tareas.

## Cómo ejecutarlo

**Tests rápidos** (`cargo test -p atmosphere-platform`, también en GitHub): `platform/tests/claves_windows.rs`, con el almacén del sistema (no necesita TPM).

| Qué comprueba | Test |
|---|---|
| Crear, firmar, verificar, reabrir con la misma clave pública, borrar | `una_clave_del_sistema_firma_se_verifica_y_se_reabre` |
| **ARQ 9.2**: la clave privada no se exporta en ningún formato; política 0 | `la_clave_privada_no_se_puede_exportar` |
| **SEC-21**: firma alterada, de otro texto, de otra clave o cortada: rechazada | `una_firma_alterada_o_ajena_se_rechaza` |
| **SEC-21**: clave pública mal formada: error, no aceptación | `una_clave_publica_mal_formada_da_error` |
| Clave en memoria: firma, verifica, cada una distinta, ECDSA aleatorio | `la_clave_en_memoria_firma_y_cada_una_es_distinta` |
| SHA-256 contra el vector de FIPS 180-2 | `sha256_coincide_con_el_vector_conocido` |
| Preguntar por el TPM sin TPM no falla | `preguntar_por_el_tpm_no_falla_aunque_no_haya` |
| Tiempos y códigos de error (portable, también en Linux) | `claves::tests::*` (3) |

**Batería** (`platform/tests/fase0_set_e.rs`, `#[ignore]`): `.\pruebas -Modo Completas -Fase 0 -Set e`, o `cargo test --release -p atmosphere-platform --test fase0_set_e -- --ignored --nocapture --test-threads=1`. Las medidas quedan en `target\tt006-firmas.md`.

| Test | Qué hace |
|---|---|
| `tt006_tpm_crea_firma_verifica_y_no_exporta` | Verificaciones 1 y 3 en el chip; comprueba que está en hardware. Sin TPM 2.0 se salta y lo dice |
| `tt006_mil_firmas_en_cada_sitio` | Verificación 5: mil firmas en memoria, en el almacén del sistema y en el TPM. Falla si el TPM no es al menos 10 veces más lento que la memoria (es lo que da por hecho ESC-02) |
| `tt006_sin_tpm_el_almacen_del_sistema_sirve_de_plan_b` | Parte de la verificación 6: el plan B crea, firma, verifica y no exporta |

**A mano** (`cargo run --release -p atmosphere-platform --example claves -- <orden>`):

| Verificación del plan | Órdenes |
|---|---|
| Información del equipo | `info` |
| 1, 3 y 5 | `prueba` (en el TPM) y `prueba --almacen sistema` |
| 2. Reiniciar y usar la clave existente | `prueba`, reiniciar, `usar`; al final, `borrar` |
| 4. Presencia | `hello-crear`; `hello-firmar` aceptando; `hello-firmar` cancelando (no debe firmar); `hello-borrar` |
| 6. Sin Windows Hello configurado | `info` y `hello-crear` en un usuario sin Hello |

## Resultados (Windows)

**Equipo:** PC de pruebas, Windows con TPM 2.0, Rust 1.97.0, `--release`, 2026-11-18. Windows Hello con PIN configurado para la prueba.

| Verificación | Resultado |
|---|---|
| `info` | TPM 2.0. Windows Hello "no disponible" sin PIN y "disponible" tras configurar uno: la comprobación es fiable |
| 1. Crear, firmar y verificar en el TPM | **Bien.** Crear la clave: 79-146 ms. Firma verificada fuera del chip; firma alterada en un bit y firma de otro texto, rechazadas |
| 2. Tras reiniciar, la clave sigue y firma | **Bien.** Misma huella de la clave pública antes y después (`bcffd83b…2542e`) |
| 3. Exportar la clave privada | **Negado** en `ECCPRIVATEBLOB` y PKCS #8, con `NTE_BAD_TYPE` (0x8009000A): el TPM ni admite el formato. Política de exportación: 0 |
| 4. Windows Hello | **Bien.** Al crear la clave y al firmar aparece el diálogo y pide el PIN. Aceptando, firma (256 bytes) y se verifica fuera; **cancelando, no firma** |
| 5. Tiempo por firma (mil firmas) | Ver tabla siguiente |
| 6. Sin TPM y sin Windows Hello | Sin TPM: el almacén del sistema (plan B) crea, firma, verifica y no exporta (batería). Sin Windows Hello: `info` lo detecta y `hello-crear` se niega antes de intentar nada. No había un segundo PC sin TPM; el código lo detecta con `Tbsi_GetDeviceInfo` |

**Mil firmas** (programa y batería, dos ejecuciones):

| Dónde | Media | Mediana | p95 | Firmas/s |
|---|---|---|---|---|
| **TPM** | **11,9 ms** | 11,9 ms | 12,1 ms | 84 |
| Almacén del sistema | 0,14 ms | 0,14 ms | 0,15 ms | 7000-7300 |
| Memoria (clave de operación) | 0,08 ms | 0,08 ms | 0,08-0,10 ms | 11 600-13 100 |

Una firma en el TPM cuesta lo que **140-160 en memoria**: 5000 propuestas serían un minuto solo en firmas en el chip, frente a menos de medio segundo en memoria. **Confirma la clave de operación en memoria** (ARQ 9.2, ESC-02). La arquitectura suponía "cientos de milisegundos" y ESC-02 "50-300 ms": en este TPM son 12 ms; se ha corregido la cifra en 9.2, 6.4.1 y ESC-02, avisando de que depende del fabricante.

**Windows Hello firma con PKCS #1 v1.5 y SHA-256, no con PSS**, aunque la documentación de Microsoft diga PSS. Coincide con Chromium. La fase 1 debe verificar con PKCS #1 v1.5.

**Batería** (`.\pruebas -Modo Completas -Fase 0 -Set e`): 96/96, con los 3 de `fase0_set_e` en 12,6 s. Rápidas: 93/93.

**Errores encontrados y corregidos:**
- "¿En hardware?" se preguntaba a la clave; el proveedor del TPM solo lo responde sobre sí mismo (`NTE_NOT_SUPPORTED` en la clave). Ahora se pregunta al proveedor. La batería habría fallado por esto.
- El código 0x8009000A salía "sin descripción": es `NTE_BAD_TYPE`.
