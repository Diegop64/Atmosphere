# TT-0.07 — Prueba de concepto: emparejamiento CPace

**Estado:** **hecha.** CPace propio, atado al canal TLS y con confirmación en ambos sentidos; pasa los vectores del borrador y todas las verificaciones del set F en Linux (2026-11-19). Windows: tests rápidos y batería correctos. **PC con Windows y Mac M1 emparejados por Wi-Fi** (2026-11-19). **macOS:** compilado en el propio Mac, tests rápidos y batería correctos (set G, 2026-11-28). La compilación para iPhone pasa a la fase 7 (`D-62`).

## Qué librería y por qué

**Ninguna librería: implementación propia de CPace** sobre primitivas auditadas. Decidido por el usuario el 2026-11-19, tras esta evaluación:

| Librería | Mantenimiento | Auditoría | Licencia | iOS | Valoración |
|---|---|---|---|---|---|
| `pake-cpace` (F. Denis) | Sin cambios desde dic. 2023 | No | ISC | Sí | Sigue draft-haase-cpace-01 (2020), muy anterior al actual. Descartada |
| `cpace` 0.1.0 | Una versión, 2020 | No | MIT/Apache | Sí | El autor pide no usarla. Descartada |
| `pakery-cpace` 0.6 | Activa (2026), vectores del borrador | No; un mantenedor | MIT/Apache | Sí | La mejor de las tres, pero frágil para la pieza más delicada |
| SPAKE2 (`spake2`, RustCrypto), la alternativa de la historia | Lenta (0.4.0 de 2023; 0.5 en prueba) | No (lo dice su README) | MIT/Apache | Sí | Sin confirmación de clave incluida (SEC-03, 2). No mejora a CPace |

Ninguna librería de PAKE equilibrado para Rust tiene auditoría independiente. CPace está en revisión final como estándar (`draft-irtf-cfrg-cpace-21`, abril de 2026, revisado por el panel de criptografía del CFRG). Con eso, lo más seguro es **seguir el texto del estándar con piezas auditadas** y comprobarlo contra sus vectores:

- Variante **CPACE-RISTR255-SHA512**, modo iniciador-respondedor (borrador, 3.2 y 8.3).
- Grupo Ristretto255 de `curve25519-dalek` 5.0 (auditada por Quarkslab; Rust puro, compila para iOS).
- SHA-512, HMAC-SHA-512 y HKDF de `ring` (el mismo motor que TLS).
- Confirmación de clave de la sección 9.4 del borrador: `mac_key = SHA-512("CPaceMac" ‖ sid ‖ ISK)`, `Ta = HMAC(mac_key, lv_cat(Ya, ADa))`, `Tb = HMAC(mac_key, lv_cat(Yb, ADb))`, comprobadas en tiempo constante.
- Unas 200 líneas en `net/src/cpace.rs`. La revisión de seguridad del set H debe incluirlas.

**Coincide byte a byte con los vectores de prueba del borrador** (apéndice B.3, sacados de su repositorio oficial): cadena del generador, generador, `Ya`, `Yb`, `K`, transcripción e `ISK`, y los dos elementos inválidos que hay que rechazar.

## Cómo se ata al canal (ARQ 9.2, SEC-03)

| Entrada de CPace | Valor |
|---|---|
| Contraseña | El código de 8 dígitos (generador del sistema, uniforme) |
| CI | `lv_cat("atmosphere-pair-v1", ID del que teclea, ID del que muestra)` |
| sid | 32 bytes exportados de esa conexión TLS (`EXPORTER-atmosphere-pair-v1`) |
| AD | Vacío |

- Los ID son los de la **clave de identidad** (SHA-256 de la clave pública) que cada uno demostró tener en el saludo TLS (TT-0.08). ARQ 9.2 decía "huellas de los certificados"; como los certificados de conexión duran 24 h, se usa el ID de identidad, que es lo que se guarda como par. *Aprobado por el usuario y anotado en ARQ 9.2.*
- Mensajes: `1‖Ya` → `2‖Yb‖Tb` → `3‖Ta` (o `9` = aborto) → `4` (o `9`). El que detecta un fallo avisa al otro: **fallan los dos**.
- **Secreto de pareja** (ARQ 9.2, paso 6): HKDF-SHA-256 del ISK, con el valor exportado como sal. Los dos lados muestran una huella de 8 bytes de ese secreto para compararla a ojo.
- **Ventana** (SEC-03, 5): 5 minutos, una sesión a la vez, **cualquier fallo quema el código** (también una conexión cortada a mitad) y se genera otro; con tres quemados se cierra. Una conexión que no pasa del saludo TLS no gasta el código.

## Cómo se ejecuta

**Tests rápidos** (`cargo test -p atmosphere-net`):

| Qué comprueba | Test |
|---|---|
| Vectores del borrador: LEB128, lv_cat, generador, Ya, Yb, K, transcripción, ISK | `cpace::tests::*` (4) |
| Elementos inválidos y longitudes erróneas: aborta (Cubre: SEC-03) | `los_elementos_invalidos_del_borrador_se_rechazan` |
| Código, sid o identidades distintos: fallan los dos (Cubre: SEC-03) | `con_el_mismo_codigo_los_dos_confirman_y_con_otro_fallan_los_dos` |
| Confirmación alterada o reflejada: rechazada (Cubre: SEC-03) | `una_confirmacion_alterada_o_reflejada_se_rechaza` |
| Código: 8 dígitos, uniforme, no sale en `Debug` | `emparejamiento::tests::*` |
| Ventana: un fallo quema, tres cierran, una a la vez, caduca (Cubre: SEC-03) | `un_fallo_quema_el_codigo_y_tres_cierran_la_ventana` y otros 2 |
| **Verificación 4**: TLS + CPace + confirmación de punta a punta; después conexión fijada | `tests/emparejamiento.rs`: `con_el_mismo_codigo_los_dos_obtienen_la_misma_clave` |
| **Verificación 5**: código distinto, fallan los dos y se quema | `con_un_codigo_distinto_fallan_los_dos_y_el_codigo_se_quema` |
| El código no viaja (ni sus SHA-256/512); con todo lo grabado y el código bueno no se puede rehacer la etiqueta (Cubre: SEC-03) | `el_codigo_no_viaja_y_lo_enviado_no_permite_comprobarlo_sin_los_escalares` |
| Intermediario con dos conexiones TLS que reenvía todo: fallan los dos (Cubre: SEC-03, atado al canal) | `un_intermediario_que_reenvia_todo_no_consigue_emparejar` |
| Tres códigos quemados cierran; conexión cortada cuenta; consigo mismo; mensajes mal formados | 4 tests más |

**Batería** (`.\pruebas -Modo Completas -Fase 0 -Set f`): `tt007_cien_emparejamientos_buenos_y_cien_malos` y `tt007_un_atacante_solo_prueba_tres_codigos`.

**A mano, entre dos equipos** (`cargo run --release -p atmosphere-net --example canal -- …`): `emparejar-mostrar` en uno y `emparejar-unirse` en el otro (ver TT-0.08).

## Resultados

**Linux (contenedor de desarrollo, 2 núcleos), 2026-11-19:** 41 tests rápidos del módulo (16 unitarios, 16 de conexión y 9 de emparejamiento), 6 veces seguidas sin fallos. Batería 5/5.

| Verificación | Resultado |
|---|---|
| 4. Mismo código | **Bien.** 100 de 100: la misma huella en los dos lados. TLS + CPace + confirmación: mediana 0,97 ms (p95 1,2 ms) |
| 5. Código distinto | **Bien.** 100 de 100 fallan en los dos lados; el código queda anulado. Lo enviado no contiene el código ni sus resúmenes |
| Atacante que prueba códigos | 10 intentos al azar: se atienden 3 (fallan) y la ventana se cierra; los otros 7 no reciben respuesta. Probabilidad de acertar: 3 entre 10⁸ |
| Programa `canal` entre dos procesos | Código malo: falla en los dos y sale un código nuevo; con el nuevo: emparejados, la misma huella del secreto en los dos |

**Windows (PC de pruebas), 2026-11-19:** `.\pruebas` y `.\pruebas -Modo Completas -Fase 0 -Set f` correctos.

**Entre el PC (Windows) y un Mac M1, por Wi-Fi, 2026-11-19** (programa del Mac compilado en el PC con `cargo zigbuild --target aarch64-apple-darwin`: la librería compila para macOS sin cambios):

| Paso | Resultado |
|---|---|
| Código malo (00000000) | Falla en los dos lados; el PC anula el código y muestra otro |
| Código nuevo | EMPAREJADOS. Huella del secreto de pareja igual en los dos (9FE2-9036-97F0-7F8E) |
| Después | Cada uno guarda el ID del otro y se conectan con identidad fijada (TT-0.08) |

## macOS (set G, 2026-11-28)

En el set F, el programa del Mac se compiló en el PC (`cargo zigbuild`). Ahora el módulo se compila y se prueba en el propio Mac M1 (macOS 14.6.1, Rust 1.97.0), sin cambios en el código:

| Prueba | Resultado |
|---|---|
| `cargo test -p atmosphere-net` (tests rápidos: vectores del borrador, emparejamiento, conexión) | Correctos. Los tests de la batería aparecen como `ignored`: solo corren con `--ignored` |
| Batería del set F (`cargo test --release -p atmosphere-net --test fase0_set_f -- --ignored --nocapture --test-threads=1`) | Correcta |

Con esto, la librería elegida compila y funciona en Windows y en macOS (verificación 2 de la historia, salvo iOS).

**Qué cambia en el diseño (macOS):** nada.

## Qué cambia en el diseño

- **`D-30` y SEC-03:** no se usa ninguna librería de PAKE; CPace (draft-21, CPACE-RISTR255-SHA512) está implementado sobre piezas auditadas (`curve25519-dalek`, `ring`) y contrastado con los vectores del borrador. Decidido por el usuario (2026-11-19).
- **ARQ 9.2, paso 3:** las identidades que entran en CPace (`CI`) son los ID de la clave de identidad (SHA-256 de la clave pública), no las huellas de los certificados de conexión, que se renuevan cada 24 h. Ya anotado en ARQ 9.2.
- **Después, `D-64` (set H):** esas identidades ya no se demuestran en el saludo TLS, sino con el mensaje `IDENTIDAD` dentro del canal. El atado de CPace al canal (valor exportado de TLS como `sid`) no cambia; sí cómo llega cada ID. Se adapta en la fase 2 (HU-2.04 y HU-2.14).
- **Revisión externa recomendada** antes de la fase 2 (TT-0.10, limitaciones): CPace es una de las tres combinaciones criptográficas hechas a mano.

## Pendiente

- iPhone (fase 7, `D-62`): compilar `atmosphere-net` para `aarch64-apple-ios` (todo es Rust puro salvo `ring`, que admite iOS).
- Fase 2: la denegación de SEC-03, 6 (un dispositivo de la red puede quemar los tres códigos). Aquí solo se comprueba que no puede acertar.
