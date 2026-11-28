# TT-0.10 — Especificación del protocolo, escrita y revisada

**Estado:** hecha (2026-11-28, set H). `docs/PROTOCOLO.md` v1.1, escrita, revisada por un revisor independiente y con todas las decisiones tomadas por los autores: `D-64` a `D-68`, P-1 a P-19 y los 37 hallazgos (los 13 altos corregidos; los 24 medios y bajos, aceptados y aplicados). Falta llevar los cambios a la arquitectura y al esquema (set I).

**Equipo de la prueba:** ninguno (documento). Comprobaciones con scripts en el entorno de Claude.

## Qué se hizo

- **Sesión 1 (escribir):** `docs/PROTOCOLO.md`. Contiene las convenciones (tramas, CBOR determinista, tipos, firmas con `s` bajo, límites, nombres y permisos), la sesión (dos conexiones, `HELLO`, capacidades), el emparejamiento, una ficha por mensaje, los bytes exactos de todo lo firmado, las máquinas de estado, la tabla de errores, el modelo de amenazas en las tres direcciones y las decisiones pendientes. Se escribió leyendo lo que pide el plan del set H, más `net/src` para coincidir con lo ya programado.
- **Sesión 2 (revisar):** un agente aparte, sin el contexto de la escritura, con el texto de arranque de la sesión 2. Solo leyó `PROTOCOLO.md` y ARQ 9.1. Informe en `docs/revisiones/REVISION-PROTOCOLO.md`, con un apartado final de seguimiento.
- **Vectores de prueba:** `scripts/manuales/vectores_protocolo.py` genera los ejemplos hexadecimales de 5.9 (registro, huella del catálogo y punto de control). Usa un codificador CBOR propio, contrastado con `cbor2` en modo canónico. El revisor recalculó los ejemplos por su cuenta.
- **Tutorial:** `docs/TUTORIAL-FASE-0.md` explica desde cero lo hecho en toda la fase 0, incluido este protocolo.

## Cómo se comprobó

| Verificación del plan | Resultado |
|---|---|
| 1. Cada mensaje de ARQ 7.6 tiene ficha | **Sí.** Un script cruza la tabla de ARQ 7.6 (24 mensajes) con las fichas: no falta ninguno. Además hay 13 mensajes añadidos, marcados como tales |
| 2. Prueba de la ambigüedad (tres mensajes al azar) | La hizo el revisor con `NOTICE`, `CHECKPOINT` y `SYNC_BATCH` (elegidos con semilla fija). `CHECKPOINT` y `SYNC_BATCH` no interoperaban ante cortes y retrocesos: corregido con RP-06 a RP-08. `NOTICE` interopera a medias: sus preguntas están en RP-15 y siguientes (pendientes) |
| 3. Todo lo firmado tiene su lista exacta de campos y su orden | **Sí.** 9 objetos firmados, cada uno con texto de dominio y claves numeradas en orden (comprobado con un script) |
| 4. Críticos y altos corregidos; revisión guardada | **Sí.** 0 críticos; los 13 altos, corregidos (seguimiento en el informe) |
| Extra: los identificadores citados existen | Sí (39 D-, SEC-, ESC-, DUD-, INV- y H-). Las secciones de ARQ citadas existen |

## Resultados

**Revisión independiente:** 37 hallazgos. Críticos 0, altos 13, medios 15, bajos 9. El revisor no encontró forma de falsificar nada firmado ni de escribir o leer sin permiso. Lo que destaca como bien hecho: separación por dominio, comprobación de lo firmado volviendo a codificar, destino firmado en las propuestas, CPace atado al canal y prueba de extensión del registro.

## Hallazgos medios y bajos (aceptados todos el 2026-11-28 y aplicados en PROTOCOLO.md v1.1)

Propuesta del revisor resumida. "Mi opinión" es la de la sesión que escribió el documento. Recomiendo aceptar todos salvo que se diga otra cosa; ninguno cambia la arquitectura.

| ID | Sev. | Qué pasa | Propuesta | Mi opinión |
|---|---|---|---|---|
| RP-14 | Media | Una propuesta ya aplicada cuya respuesta se perdió, reenviada días después, da "clave caducada", se vuelve a firmar y acaba marcada como rechazada aunque se aplicó | Buscar el `op_id` antes de mirar la caducidad; tratar como la misma propuesta una firmada de nuevo que solo cambia la clave | Aceptar: es un error real |
| RP-15 | Media | Faltan filas en las máquinas de sincronización (`EPOCH_CHANGED` en otros estados, `SYNC_REQUEST` repetido, `ACK` final tardío por la prueba de extensión, orden `CHECKPOINT`/`ACK`) | Añadir las filas que propone | Aceptar (la del `ERROR` en `SYNC_REQUEST` ya está, por RP-09) |
| RP-16 | Media | Bandeja de salida: faltan `sin_permiso`, `espacio_desconocido` y resultados finales que llegan tarde | `retenida` hasta `SPACE_STATE`; un `OP_RESULT` final siempre manda | Aceptar |
| RP-17 | Media | Reglas de `ERROR` y `req`: posible bucle de errores; un `ERROR` del miembro usa la numeración equivocada; contradicción sobre respuestas tardías | Nunca responder a un `ERROR`; quien aborta su propia petición envía `ERROR` sin `req`; una respuesta tardía no es fatal | Aceptar |
| RP-18 | Media | Clave de idempotencia (`op_id` o autor + espacio + `op_id`) y estado "esperando subida" sin definir | Clave `(autor, space_id, op_id)`; definir ese estado (caduca, se puede retirar) | Aceptar |
| RP-19 | Media | Retirar una propuesta que el anfitrión no conoce no la "quema": si reaparece (copia de seguridad del miembro), se aplicaría | El anfitrión guarda una marca "retirada" para ese `op_id` | Aceptar |
| RP-20 | Media | Una propuesta pendiente de aprobación de la época anterior, rehecha en la nueva, se podría aplicar dos veces | Al cambiar de época, las pendientes de aprobación se cierran como rechazadas (`epoca_cambiada`) | Aceptar |
| RP-21 | Media | Transferencias: `PUT_CONTENT` no comprueba que quien sube sea el autor; `GET_CONTENT` no comprueba que el archivo sea del espacio pedido; `CANCEL` ambiguo | Añadir las tres comprobaciones | Aceptar: las dos primeras son de seguridad |
| RP-22 | Media | Conexión de datos: una medio muerta bloquea la nueva; quién la cierra; respuesta vacía de `PUT_CONTENT` | La más nueva gana; `ping` de Yamux; cierra quien la abrió; aclarar las respuestas | Aceptar |
| RP-23 | Media | Qué comprueba el anfitrión del `numero` del certificado de operación | Que sea solo informativo | Aceptar |
| RP-24 | Media | Un aviso de revocación se reenvía para siempre, aunque el equipo se vuelva a emparejar | Aviso de anulación y caducidad de reenvío a los 30 días | Aceptar |
| RP-25 | Media | Un programa malicioso podría volver a un registro de par firmado anterior ("activo" en vez de "revocado") | Guardar en el almacén seguro el mayor `numero` firmado y comprobarlo al arrancar | **Decidir:** es defensa en profundidad, con coste en la fase 1. Recomiendo aceptarlo |
| RP-26 | Media | Lápidas y entradas de la papelera: forma contradictoria; la papelera podría revelar hashes sin `leer` | Tabla O/P/— por contexto; hashes solo con `leer` | Aceptar |
| RP-27 | Media | El paso 9 de las propuestas necesita mirar el catálogo para saber si es archivo o carpeta | Llevarlo al paso 15 con motivo `clase_distinta` | Aceptar |
| RP-28 | Media | El registro TXT de mDNS no cabe con 15 pares o más | Repartir las etiquetas en `t0=`, `t1=`… | Aceptar |
| RP-30 | Baja | Faltan vectores de prueba (CPace, propuesta, justificante…) | Añadirlos con claves de prueba y firmas deterministas | Aceptar, al empezar la fase 2 |
| RP-31 | Baja | mDNS: desfase de reloj en el cambio de hora; mayúsculas del hexadecimal | Probar tres horas; hexadecimal en minúsculas | Aceptar |
| RP-32 | Baja | No se dice que `log_id` sea consecutivo | Decirlo | Aceptar |
| RP-33 | Baja | El campo `alg` no debe elegir el algoritmo de verificación | El verificador usa el de su propia clave | Aceptar |
| RP-34 | Baja | Con la letra de 2.4, el que revoca no reenvía sus propios avisos | Corregir la frase | Aceptar |
| RP-35 | Baja | `SPACE_STATE` se reenviaría con cada cambio de `seq` | Excluir `seq` de la regla | Aceptar |
| RP-36 | Baja | `accion` y `resultado` del registro sin vocabulario cerrado | Tabla cerrada en ASCII | Aceptar |
| RP-37 | Baja | Con más de 10 min de desfase de reloj, TLS falla sin explicar por qué | Aviso "el reloj está desajustado" | Aceptar |

## Limitaciones encontradas

- **Se revisa un documento, no código.** La revisión de la implementación sigue en la fase 5, y cada fase 2-4 lleva un par malicioso en su simulador (SEC-38).
- **Criptografía combinada a mano** en tres sitios: CPace (ya probado en TT-0.07), la huella del catálogo con LtHash (P-2) y la autenticación dentro del canal (P-17). Conviene una revisión externa antes de la fase 2.
- El revisor trabajó solo con el documento: no comprobó si lo que dice coincide con ARQ (salvo 9.1), MODELO-DATOS o el código. Esa coherencia es tarea de TT-0.13.

## Qué cambia en el diseño

Pendiente de decisión de los autores (`PROTOCOLO.md`, apartado 9). Si se aceptan:

- **ARQ 9.1, 9.2 y 9.3** (P-17, **decidido: `D-64`**, 2026-11-28): la identidad no va en el saludo TLS, sino en `AUTH` + `IDENTIDAD`. Se rehace `net/src/tls.rs` en la fase 2. También cambia SEC-10 (verificador) y el emparejamiento (la identidad va en un mensaje).
- **ARQ 7.2** (P-6, P-7, P-18 **decidido: `D-65`**; RP-06): los espacios remotos se identifican por (anfitrión, espacio) y el usuario los acepta; cada pasada cierra con un punto de control de su revisión; un retroceso que no continúa el testigo lleva a `D-53`; un miembro solo fuerza un cambio de época con un punto firmado.
- **ARQ 9.2 y 9.5** (P-1, P-8): justificantes con la clave de operación; avisos de revocación con la de identidad; suspensión sin firma.
- **ARQ 9.4** (P-19): todo permiso exige `ver`; `auditar` exige `leer`. **Decidido `D-66`** (idea del usuario): cinco perfiles sobre los bits existentes e interruptor de revisión de cambios por miembro (automática o revisar antes de aplicar).
- **MODELO-DATOS y `esquema/*.sql`** (P-9): justificantes, testigo, revocaciones, registros firmados, espacios remotos y lo que guarda el anfitrión. Esquema v1.2.
- **`D-61`** (P-4): cerrado cómo se asocian las dos conexiones (token + mismo par + `DATA_OPEN`).

Lo aplica el set I (TT-0.13) una vez decidido.

## Decisiones tomadas (2026-11-28)

| Punto | Decisión |
|---|---|
| P-17 (RP-01) | `D-64`: la identidad no viaja en el saludo TLS |
| P-18 (RP-05) | `D-65`: carpetas remotas por (anfitrión, carpeta); el usuario acepta cada una |
| RP-11 y permisos | `D-66`: cinco perfiles sobre los bits existentes; interruptor de revisión de cambios (automática / revisar antes de aplicar) |
| P-1 | `D-67`: justificantes con la clave de operación |
| P-6 | `D-68` (revisa `D-53`): si el registro del anfitrión no cuadra, se sincroniza, se guarda la prueba y se avisa |
| P-7 | Aceptado: un miembro solo provoca un cambio de época con un punto de control firmado por el anfitrión |
| P-8 | Aceptado: aviso de revocación firmado con la identidad; suspensión automática sin firma hasta que el usuario decida |
| P-2 | Aceptado: huella de la lista de archivos (la réplica) con LtHash, sin hashes de contenido |
| P-3 | Aceptado: prueba de que el registro continúa con resúmenes encadenados |
| P-5 | Aceptado: la propuesta se firma al enviarla; el anfitrión acepta firmas de hasta 7 días; si es más vieja, se vuelve a firmar sola |
| P-9 | Aceptado: los cambios de esquema (v1.2) se hacen en el set I, con migración probada |
| P-4, P-10, P-11, P-12, P-13, P-16, P-19 | Aceptados como estaban |
| P-14 | Aceptado: mayúsculas y minúsculas no distinguen dos nombres; Unicode 15.1 |
| P-15 | Cambiado: el anfitrión no comprueba si ya tiene un contenido; siempre se sube completo (el almacén deduplica por bloques) |
| RP-14 a RP-37 | Aceptados todos, incluido RP-25; aplicados en `PROTOCOLO.md` v1.1. RP-30 (vectores que faltan) se hace al empezar la fase 2 |

## Pendiente

- Llevar lo decidido a la arquitectura (ARQ 7.2, 9.1-9.5), a `INTERFAZ.md` (aceptar carpeta, permisos por perfiles, aviso de registro que no cuadra, modo seguro) y al esquema v1.2 (set I, TT-0.13). `PROTOCOLO.md` ya está al día.
- Vectores de prueba que faltan (RP-30), al empezar la fase 2.
