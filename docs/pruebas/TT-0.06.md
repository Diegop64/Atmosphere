# TT-0.06 — Prueba de concepto: claves en el chip de seguridad y presencia del usuario

**Estado:** **hecha.** Windows (set E, 2026-11-18): las seis verificaciones del plan pasan en el PC de pruebas; decidido D-60 (clave de administración RSA-2048 con Windows Hello). macOS (set G, 2026-11-28): Secure Enclave y Touch ID en un Mac M1, con CryptoKit desde Swift (`D-63`); las tres claves son P-256. La clave del iPhone pasa a la fase 7 (`D-62`).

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

## Qué cambia en el diseño (Windows)

- **`D-60`:** en Windows la clave de administración es RSA-2048 con Windows Hello (PKCS #1 v1.5, SHA-256), porque Windows Hello no crea claves P-256. Solo la verifica el propio equipo; SEC-21 sigue para todo lo que verifican otros. Por eso los avisos de revocación se firman con la identidad (P-8, set H).
- **ARQ 9.2, 6.4.1 y ESC-02:** una firma en el TPM cuesta unos 12 ms, no "cientos de milisegundos": se corrigió la cifra. Confirma la clave de operación en memoria, y que los justificantes también se firmen con ella (`D-67`, set H).
- La fase 1 verifica las firmas de Windows Hello con PKCS #1 v1.5, no con PSS.

## macOS (set G, 2026-11-28)

**Equipo:** MacBook Air con chip M1 (Secure Enclave y Touch ID), macOS 14.6.1, Xcode 16.2, Rust 1.97.0, `--release`.

### Cómo se usa el Secure Enclave desde Rust (evaluación aprobada por el usuario)

El problema: guardar una clave del Secure Enclave en el **llavero** exige que el programa esté firmado con un perfil de Apple (una cuenta de desarrollador). Sin él, macOS responde -34018 ("A required entitlement isn't present"). Además, un programa de línea de órdenes, como los tests de `cargo test`, no puede llevar perfil. Apple lo explica en su nota técnica TN3137 y en sus foros (el acceso al Secure Enclave sigue las reglas del llavero de protección de datos).

| Opción | Paquetes nuevos | Licencia | ¿Sin firma de Apple? | Valoración |
|---|---|---|---|---|
| A. Crate `security-framework` 3.x | 1 (`security-framework-sys`) | MIT/Apache | Firma, pero **no guarda** la clave | Muy usado; no resuelve guardar |
| B. Crate `objc2-security` 0.3 | 1-2 | Zlib/MIT/Apache | Igual que A | Igual que A, con todo `unsafe` |
| C. Llamadas directas a Security.framework | 0 | — | Igual que A | Igual que A, más código propio |
| **D. CryptoKit desde Swift** | **0** (`swift-rs` ya estaba en Cargo.lock por Tauri) | MIT/Apache | **Sí** | **Elegida** (`D-63`) |

CryptoKit (solo existe para Swift) crea la clave en el Secure Enclave y entrega un **bloque cifrado por el propio chip**, que solo ese Secure Enclave sabe usar. El programa lo guarda donde quiera y con él vuelve a abrir la clave. Es lo mismo que hace Windows con el TPM, que guarda en disco la clave cifrada por el chip.

**Sonda previa** (`scripts/manuales/sonda_secure_enclave.swift`, programa con la firma automática del enlazador, `Signature=adhoc`, sin equipo de Apple):

| Paso | Resultado |
|---|---|
| Crear con CryptoKit, firmar, verificar con solo la clave pública | Bien. Bloque de 314 bytes; clave pública de 65 bytes (`04 ‖ X ‖ Y`); firma de 64 bytes |
| Reabrir desde el bloque | Bien: la misma clave pública |
| Bloque alterado en un byte | Rechazado (CryptoTokenKit -3) |
| Security.framework, clave temporal | Se crea, pero no se puede guardar |
| Security.framework, clave guardada en el llavero | **-34018**: confirma que las opciones A a C necesitarían la cuenta de Apple |
| Administración sin permitir el diálogo | No firma ("Se requiere la interacción del usuario", -1004) |
| Administración aceptando | Firma y verifica |
| Administración cancelando | **No firma** ("Se ha cancelado la autenticación", -2) |

En las dos primeras ejecuciones, el paso de cancelar **firmó**: el diálogo duró unos 1,8 s, lo mismo que al aceptar, así que se respondió (lo más probable, con el dedo todavía en el sensor). Con una espera de 5 s y cancelando con el trackpad, no firma. Por eso la prueba a mano avisa: cancelar con el botón, sin tocar el sensor.

### Qué se ha hecho

| Clave | Dónde | Código |
|---|---|---|
| Identidad | Secure Enclave, sin presencia | `platform/src/claves/macos.rs`, `ClaveEnclave` con `Uso::Identidad` |
| Administración | Secure Enclave, **cada firma pide Touch ID o la contraseña del Mac** | `ClaveEnclave` con `Uso::Administracion` |
| Operación | Memoria | La de `atmosphere-net` (`ring`), igual que en Windows |

- **Las tres son ECDSA P-256** (SEC-21): en macOS no hace falta la excepción de D-60. Firma `r ‖ s` de 64 bytes sobre el SHA-256 del **mensaje** (CryptoKit no admite resúmenes calculados fuera); clave pública SEC1 sin comprimir de 65 bytes. Es justo lo que pide el rasgo `FirmanteIdentidad` del módulo net, que calcula el ID del equipo con esos 65 bytes.
- **La parte en Swift** (`platform/swift/ClavesSE`, unas 280 líneas) solo intercambia punteros, longitudes y enteros con Rust. La compila `platform/build.rs` con `swift-rs`, solo al compilar en un Mac. El `unsafe` está solo en `macos.rs`, cada bloque con su `SEGURIDAD:` (D-56).
- **El archivo de la clave:** cabecera de 8 bytes (`ATMSE1`, uso y un byte reservado) más el bloque del Secure Enclave; permisos 0600; no se sobrescribe si ya existe; como mucho 4 KB. El uso escrito en el archivo es solo informativo: la presencia la exige el Secure Enclave, no el archivo (hay un test que lo comprueba).
- **Cada firma de administración abre la clave con un contexto de autenticación nuevo**, así que cada firma pide Touch ID por separado: una autorización no sirve para la siguiente.
- **Verificación fuera del chip** con CryptoKit y, en los tests, con `ring`, como lo hará el otro equipo.
- **Paquetes:** ninguno nuevo. `swift-rs` (para compilar) y `ring` (para los tests) ya estaban en `Cargo.lock`, que solo gana dos líneas.

### Cómo ejecutarlo (en el Mac)

**Tests rápidos** (`cargo test -p atmosphere-platform`): `platform/tests/claves_macos.rs`. Usan el Secure Enclave de verdad y no muestran ningún diálogo. Sin Secure Enclave se saltan y lo dicen.

| Qué comprueba | Test |
|---|---|
| Crear, firmar, verificar (con `ring`), reabrir con la misma clave pública, borrar | `la_clave_de_identidad_firma_se_verifica_y_se_reabre` |
| No se pisa una clave que ya existe | `crear_donde_ya_hay_una_clave_no_la_pisa` |
| Cada clave es distinta; ECDSA aleatorio | `cada_clave_es_distinta_y_ecdsa_es_aleatorio` |
| **ARQ 9.2**: la clave privada no se exporta; el archivo es 0600 | `la_clave_privada_no_se_puede_exportar` |
| **ARQ 9.2, SEC-21**: un archivo estropeado (bytes alterados, cortado, demasiado grande, otra cabecera) no se convierte en otra clave | `un_archivo_de_clave_alterado_no_da_otra_clave` |
| **SEC-21**: firma alterada, de otro texto, de otra clave, cortada o alargada: rechazada | `una_firma_alterada_o_ajena_se_rechaza` |
| **SEC-21**: clave pública mal formada o fuera de la curva: error | `una_clave_publica_mal_formada_da_error` |
| **SEC-11**: la de administración no firma sin el usuario, tampoco reabierta ni con el archivo estropeado | `la_clave_de_administracion_no_firma_sin_el_usuario` |
| **SEC-11**: cambiar a mano el uso del archivo no quita la presencia | `cambiar_el_uso_en_el_archivo_no_quita_la_presencia` |
| SHA-256 contra el vector de FIPS 180-2; información del equipo sin diálogos | 2 tests más, y 2 unitarios en `macos.rs` (cabecera y códigos de error) |

**Batería** (`platform/tests/fase0_set_g.rs`, `#[ignore]`): `cargo test --release -p atmosphere-platform --test fase0_set_g -- --ignored --nocapture --test-threads=1`. Las medidas quedan en `target/tt006-firmas-macos.md`.

| Test | Qué hace |
|---|---|
| `tt006_mac_crea_firma_verifica_y_no_exporta` | Verificaciones 1 y 3: crea, firma, verifica fuera, rechaza alteraciones, no se exporta, se reabre |
| `tt006_mac_mil_firmas_en_cada_sitio` | Verificación 5: mil firmas en el Secure Enclave y en memoria. Falla si el chip no es al menos 10 veces más lento (lo que da por hecho ESC-02) |
| `tt006_mac_la_de_administracion_nunca_firma_sin_el_usuario` | SEC-11: cien intentos sin permitir el diálogo, con la clave recién creada y reabierta |

**A mano** (`cargo run --release -p atmosphere-platform --example claves -- <orden>`; las claves de prueba van a `atm-pruebas/temporales/claves-macos/`):

| Verificación del plan | Órdenes |
|---|---|
| Información del equipo | `info` |
| 1, 3 y 5 | `prueba` |
| 2. Reiniciar y usar la clave existente | `prueba`, reiniciar, `usar`; al final, `borrar` |
| 4. Presencia | `admin-crear`; `admin-firmar` aceptando; `admin-firmar` cancelando con el botón, sin tocar el sensor (no debe firmar); `admin-borrar` |

### Resultados (macOS)

| Verificación | Resultado |
|---|---|
| `info` | Secure Enclave: sí; Touch ID con huellas: sí; identificarse (Touch ID o contraseña): sí |
| 1. Crear, firmar y verificar en el Secure Enclave | **Bien.** Crear la clave: 19 ms (26-88 ms en la sonda); archivo de 322 bytes. Firma verificada fuera del chip con CryptoKit y con `ring`; alterada, de otro texto o de otra clave, rechazada |
| 2. La clave se reabre desde su archivo | **Bien** en los tests y en la batería (reabrir: 2,4 ms). Tras reiniciar el Mac (`usar`): ver "Pendiente" |
| 3. Exportar la clave privada | **Negado**: OSStatus -4, "export not implemented" para claves del Secure Enclave. CryptoKit ni siquiera tiene una función para pedirlo |
| 4. Touch ID | **Bien.** Aceptando, firma y se verifica; **cancelando, no firma**; sin permitir el diálogo, no firma: **100 de 100** intentos negados |
| 5. Tiempo por firma (mil firmas) | Ver tabla siguiente |
| 6. Sin Secure Enclave | Según la documentación (abajo); no había un Mac sin Secure Enclave |

Tests rápidos y `clippy -D warnings` correctos en el Mac; batería 3/3; pruebas a mano correctas.

**Mil firmas** (batería):

| Dónde | Media | Mediana | p95 | Firmas/s |
|---|---|---|---|---|
| **Secure Enclave** | **11,9 ms** | 11,9 ms | 12,6 ms | 84 |
| Memoria (`ring`, clave de operación) | 0,026 ms | 0,026 ms | 0,027 ms | 38 000 |

- Una firma en el Secure Enclave cuesta lo que **450 en memoria**: 5000 propuestas serían casi un minuto solo en firmas en el chip, frente a 0,13 s en memoria. **Confirma la clave de operación en memoria** (ARQ 9.2, ESC-02). El Secure Enclave del M1 tarda lo mismo que el TPM del PC de pruebas (11,9 ms).
- **Cada firma reabre la clave desde su bloque** (unos 2,4 ms), que es lo que garantiza que cada firma de administración pida Touch ID por separado. En la sonda, con la clave abierta una vez, la firma costaba unos 7 ms. Para la clave de identidad, que no pide nada, la fase 1 puede mantenerla abierta y ahorrarse esa parte.

**Sin Secure Enclave o sin Touch ID (según la documentación de Apple):**

- **Todos los Mac con chip de Apple tienen Secure Enclave**, y también los Intel con chip T2. No lo tienen los Intel anteriores ni, en general, las máquinas virtuales de macOS (como las de la integración continua). CryptoKit lo dice con `SecureEnclave.isAvailable`. Sin él, `ClaveEnclave::crear` da `ErrorMac::NoDisponible`, los tests se saltan y `claves prueba` lo explica (probado con una imitación de la parte en Swift). El plan B de ARQ 9.2 ("almacén seguro del sistema") en un Mac así sería una clave guardada en el llavero; queda para la fase 1, que decidirá si merece la pena dar soporte a esos Mac. **Decidido en el set A de la fase 1 (`D-72`):** no se da soporte por ahora.
- **Sin Touch ID** (un Mac de sobremesa sin teclado con Touch ID, o sin huellas registradas), la clave de administración **pide la contraseña del Mac**: es lo que significa `userPresence`. `info` lo detecta sin mostrar nada.

**Errores encontrados y corregidos:**
- Un test que ya existía, `defender::tests::sin_defender_es_no_analizado_nunca_limpio`, fallaba en el Mac si ningún otro test había creado antes `atm-pruebas/temporales` (en Windows la crea el script `pruebas`). Reproducido sin la carpeta (falla con "la carpeta no existe") y corregido: el test usa su propia `CarpetaDePrueba`.

### Qué cambia en el diseño (macOS)

- **La clave del Mac se guarda como un archivo cifrado por el Secure Enclave, no en el llavero** (`D-63`, decidido por el usuario). La protección es la misma que en Windows: el archivo no sirve en otro Mac, y la de administración exige presencia aunque alguien lo copie. Igual que en Windows, cualquier programa de la sesión del usuario puede usar la clave de identidad mientras esté en el equipo, cosa que ARQ 9.2 ya asume. Con el llavero y una cuenta de desarrollador de Apple se podría limitar a nuestra app.
- **Swift entra en la compilación de `platform` en el Mac:** hace falta Xcode o las herramientas de línea de órdenes de Apple, y `platform` ya no se puede compilar para macOS desde Windows (net sí).
- **La firma en macOS recibe el mensaje y no su resumen** (en Windows, el resumen): la fase 1 debe unificarlo en el rasgo común (net ya firma mensajes). **Hecho en el set A de la fase 1:** `atmosphere_core::identidad::FirmanteIdentidad` recibe el mensaje en los dos sistemas y devuelve `s` bajo (P-13); Windows calcula el resumen dentro de `platform::claves::identidad`.

### Pendiente

- Reiniciar el Mac y ejecutar `claves usar` (y después `claves borrar`) para dejar escrita la verificación 2 tras un reinicio.
- La clave del iPhone: fase 7 (`D-62`).
