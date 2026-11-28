# Revisión independiente de PROTOCOLO.md v1.0

**Fecha:** 2026-11-28

**Qué leí:** solo las dos copias indicadas, enteras: `/mnt/user-data/outputs/revision/PROTOCOLO.md` (1 284 líneas, apartados 0 a 10 e historial) y `/mnt/user-data/outputs/revision/08-seguridad-9.1.md` (sección 9.1, modelo de amenazas). No consulté ARQ, `D-xx`, `SEC-xx`, MODELO-DATOS ni el código citado: lo que depende de ellos y no está explicado aparece como ambigüedad.

**Qué comprobé yo mismo:** decodifiqué y recalculé los ejemplos del 5.9 con un script propio (Python, `cbor2` y `blake3`): cuerpo de la entrada 1, génesis, resumen, `entry_hash`, las dos proyecciones, `catalog_hash` (LtHash16 con BLAKE3 en modo derivación de clave y salida de 2 048 bytes), `signed_bytes` del punto de control y `hash_punto`. Todos cuadran salvo el hexadecimal del punto de control (RP-29). Las cuentas de tamaño del TXT de mDNS (RP-28) y las cadenas de comprobaciones de los hallazgos están hechas sobre el texto citado.

## 2. Resumen

| Severidad | Hallazgos |
|---|---|
| Crítica | 0 |
| Alta | 13 |
| Media | 15 |
| Baja | 9 |
| **Total** | **37** |

**Valoración.** La base criptográfica es sólida: separación por dominio, comprobación de lo firmado volviendo a codificar, `s` bajo, destino firmado en las propuestas, autor atado a la conexión, CPace atado al valor exportado de TLS, y una cadena del registro con prueba de extensión que comprobé byte a byte. No encontré ninguna forma de falsificar algo firmado ni de escribir sin permiso con el texto tal como está. Los fallos están en lo que rodea a las firmas: el servidor TLS entrega su identidad a cualquiera; el testigo puede quedarse por detrás de lo que el miembro vio; un campo sin firmar (`motivo`) decide si se acepta un punto; un par puede quedarse con el `space_id` de otro anfitrión; y hay varios estados sin salida (`error`, la conexión de datos que solo abre un lado, `PAIR_DONE` antes de tiempo). Además, faltan en el documento datos que hacen falta para interoperar: la versión de CPace, los bits de permisos y las reglas de nombres. Con los cambios de las fichas Alta, el protocolo se puede programar en paralelo; las Media se pueden cerrar en la fase 2.

## 3. Tabla resumen

| ID | Severidad | Apartado | Título |
|---|---|---|---|
| RP-01 | Alta | 2.2, 2.1, 8.1; 9.1 | El servidor TLS entrega su identidad fija a cualquier equipo de la red |
| RP-02 | Alta | 2.3, 6.2 | Solo el cliente de control puede abrir la conexión de datos: el otro lado no puede transferir |
| RP-03 | Alta | 3.1-3.3, 2.2 | El emparejamiento no se puede programar solo con el documento (versión de CPace, transporte, puerto, cadena) |
| RP-04 | Alta | 3.4, 3.5 | `PAIR_DONE true` recibido en `alias` no tiene transición |
| RP-05 | Alta | 4.1 | Un par puede quedarse por adelantado con el `space_id` de otro anfitrión |
| RP-06 | Alta | 4.2, 5.3, 6.3 | El testigo puede ser más antiguo que lo que vio el miembro: el retroceso no se detecta y la sincronización se atasca |
| RP-07 | Alta | 6.3 (2 y 4), 4.2 | Un campo sin firmar (`EPOCH_CHANGED.motivo`) decide si se acepta un punto de control |
| RP-08 | Alta | 4.2 | Reanudar una pasada: la primera no se reanuda nunca y el miembro no sabe si se reanudó |
| RP-09 | Alta | 6.3 | El estado `error` no tiene salida |
| RP-10 | Alta | 6.7, 5.6, 2.2 | La suspensión automática por `REVOCATION` necesita una firma que exige al usuario |
| RP-11 | Alta | 4.1, 4.2, 4.3 | La máscara de permisos no está definida |
| RP-12 | Alta | 1.3, 4.2, 6.5.2 | Las reglas de nombres (ARQ 9.7) no están en el documento |
| RP-13 | Alta | 6.5.2, 4.3 | `restore` permite saltarse `history_since_join` |
| RP-14 | Media | 6.5.2, 5.2 | La caducidad de la clave se comprueba antes que la idempotencia |
| RP-15 | Media | 6.3, 6.4, 4.2 | Faltan eventos en las máquinas de sincronización |
| RP-16 | Media | 6.5.1 | Faltan errores y resultados en la bandeja de salida |
| RP-17 | Media | 0, 1.4, 7.1 | Reglas generales de `ERROR` y `req`: bucles, numeración y contradicción |
| RP-18 | Media | 5.2, 6.5.2, 4.4 | Identidad de una propuesta en el anfitrión y estado "esperando subida" |
| RP-19 | Media | 4.4 (`WITHDRAW`) | Retirar una propuesta desconocida no la quema en el anfitrión |
| RP-20 | Media | 6.4, 6.5.2 | Propuestas pendientes de aprobación al cambiar de época: doble aplicación |
| RP-21 | Media | 4.5 | Comprobaciones que faltan en las transferencias |
| RP-22 | Media | 2.3, 4.5, 1.7 | Ciclo de vida y peticiones de la conexión de datos |
| RP-23 | Media | 5.1, 6.5.2 | Qué es un `numero` válido en el certificado de operación |
| RP-24 | Media | 5.5, 6.7 | Un aviso de revocación no se puede anular y se propaga para siempre |
| RP-25 | Media | 5.6, 5.7 | Volver a un registro firmado anterior (retroceso local) |
| RP-26 | Media | 4.2, 4.3 | Forma de las lápidas y de las entradas de `TRASH` |
| RP-27 | Media | 6.5.2 (paso 9) | El paso 9 necesita el catálogo: `mal_formado` o `no_existe` |
| RP-28 | Media | 2.1 | El TXT de mDNS no cabe con 15 pares o más |
| RP-29 | Baja | 5.9 | El hexadecimal del punto de control tiene un byte de más |
| RP-30 | Baja | 5.9 | Faltan vectores de prueba |
| RP-31 | Baja | 2.1 | Etiquetas mDNS: ventana de horas y mayúsculas |
| RP-32 | Baja | 5.3.1 | `log_id` consecutivo no está dicho |
| RP-33 | Baja | 5.6, 5.7, 1.5 | El campo `alg` no debe elegir el algoritmo |
| RP-34 | Baja | 2.4, 6.7 | Los avisos propios no entran en la regla del paso 6 |
| RP-35 | Baja | 4.1 | `SPACE_STATE` se reenviaría con cada cambio de `seq` |
| RP-36 | Baja | 5.3.1 | `accion` y `resultado` sin vocabulario |
| RP-37 | Baja | 2.2, 4.1 | Con más de 10 min de desfase de reloj no hay aviso |

## 4. Fichas

### RP-01 · Alta · El servidor TLS entrega su identidad fija a cualquier equipo de la red

**Dónde.** 2.2: "Autenticación: Mutua: el servidor pide certificado al cliente" y "Cadena que presenta cada lado: `[certificado de conexión, certificado de identidad]`". 8.1: "Sacar información antes de autenticar | No se envía nada útil antes de completar TLS" y "Rastrear un equipo por mDNS | Nombre aleatorio cada hora…". 9.1: "Un equipo que no esté emparejado […] no recibe ni respuesta."

**Problema.** En TLS 1.3 el servidor envía `Certificate`, `CertificateVerify` y `Finished` en su primer vuelo, antes de recibir el certificado del cliente. Van cifrados con las claves del saludo, pero quien ataca es el propio cliente y tiene esas claves. Cualquier dispositivo de la LAN que abra TLS con el puerto anunciado recibe el certificado de identidad, y con él el ID fijo (`SHA-256` de la clave). Recibe también la fecha del certificado de conexión, que dice cuándo se reinició o renovó. Ataque: un televisor infectado abre una conexión cada hora con la instancia mDNS del momento. Así enlaza los nombres aleatorios con un ID fijo y sabe cuándo está en casa cada equipo y cuál es. Las etiquetas rotativas de 2.1 dejan de servir para eso, y el límite de 8 conexiones (2 por IP) no lo impide: basta una. El texto de 8.1 y el de 9.1 dicen lo contrario.

**Cambio propuesto.**
- Mínimo, ya: en 8.1, cambiar la fila "Sacar información antes de autenticar" a "Lo que queda: cualquiera que abra TLS con el puerto obtiene la clave de identidad del servidor y puede reconocerlo a lo largo del tiempo". En 9.1, "no recibe ni respuesta" pasa a "solo recibe el saludo TLS, que incluye el certificado del servidor".
- Recomendado (nueva decisión P-17): en TLS, los dos lados presentan un certificado de clave **efímera** (nueva por conexión, sin identidad). Antes de `HELLO`, el cliente envía `AUTH` con `HMAC-SHA-256(secreto de pareja, "atmosphere-auth-v1" ‖ exportado)`, donde `exportado` son 32 bytes de `EXPORTER-atmosphere-auth-v1`. El servidor prueba los secretos de sus pares activos en tiempo constante; si ninguno cuadra, cierra sin enviar nada. Si uno cuadra, los dos intercambian el certificado de identidad y una firma de identidad sobre un objeto nuevo `atmosphere-session-v1` = `{0 proto, 1 equipo, 2 exportado, 3 papel}`, que se añade a la tabla de 1.5. La comprobación de 2.2 (par activo, firma de administración) se aplica a ese paso.

### RP-02 · Alta · Solo el cliente de control puede abrir la conexión de datos

**Dónde.** 2.3: "Quién la abre | **El mismo lado que abrió la de control**" y "Se abre cuando hay algo que transferir". 6.2: "`activa` | Hace falta transferir y no hay conexión de datos | El cliente abre la de datos".

**Problema.** Los papeles de anfitrión y miembro no dependen de quién es cliente TLS. Ejemplo: A (ID menor) es cliente de la conexión de control; B es miembro de un espacio que aloja A. B necesita `GET_CONTENT`, o `PUT_CONTENT` tras un `PREFLIGHT`, y los dos van por la conexión de datos. B no puede abrirla, y ningún mensaje le permite pedírsela a A. A solo la abre cuando A tiene algo que transferir, y la cierra tras 60 s. Las descargas y subidas de B esperan sin límite y el `staging` caduca (`caduca`). Por la regla del ID menor, esto le pasa a una de cada dos parejas cuando se conectan a la vez, y siempre que el anfitrión es quien conectó primero.

**Cambio propuesto.** Añadir `DATA_OPEN` (tipo 46, capacidad 5, conexión C, clase U, cuerpo vacío): "El servidor de control lo envía cuando necesita transferir y no hay conexión de datos. El cliente **debe** abrirla y completar `DATA_HELLO` en menos de 10 s." Añadir la fila a 6.2. La alternativa es que abra cualquiera de los dos: cada `HELLO` lleva su propio `token_datos`, quien abre presenta el que recibió del otro y, si los dos abren a la vez, se aplica la regla del ID menor como en la conexión de control.

### RP-03 · Alta · El emparejamiento no se puede programar solo con el documento

**Dónde.** 3.1: "según `draft-irtf-cfrg-cpace` (la versión de los vectores comprobados en TT-0.07…)". 3.3: "sobre el primer flujo de la conexión de emparejamiento" y "`9` | Aborto | Cualquiera, en cualquier momento". 2.1: servicio `_atmosphere-pair._tcp.local`. 2.2: "Acepta cualquier cadena bien formada".

**Problema.**
1. No dice el número del borrador. Las versiones de `draft-irtf-cfrg-cpace` cambian el cálculo del generador (DSI, relleno), la transcripción y la derivación de ISK. Dos implementaciones hechas con borradores distintos obtienen ISK distintos y fallan siempre con `9`.
2. "Primer flujo" da a entender que hay Yamux, pero 2.3 solo pone Yamux en la conexión de datos. Una implementación escribe la trama de 33 bytes directamente sobre TLS; la otra espera una cabecera Yamux de 12 bytes.
3. No dice si el emparejamiento usa un puerto propio. Si comparte oyente con el normal, el servidor no sabe qué política aplicar antes de ver al cliente. Un par conocido que conecta durante la ventana se trataría como emparejamiento y quemaría el código (3.2: "conexión cortada después del saludo TLS").
4. No dice qué es una cadena "bien formada". Si no exige que la identidad firme el certificado de conexión, B puede presentar el certificado de identidad (público) de un tercero C con su propia clave de conexión. A guardaría un par "C" con un secreto que conoce B.
5. Tras `4`, las tramas son CBOR. No dice si un `09` suelto sigue valiendo como aborto.

**Cambio propuesto.** Fijar el borrador ("`draft-irtf-cfrg-cpace-NN`") y copiar en un anexo `lv_cat`, el cálculo del generador con su DSI, ISK y un vector completo. Añadir a 3.3: "La conexión de emparejamiento **no** usa Yamux: las tramas van directamente sobre TLS." Añadir a 2.1: "El anuncio de emparejamiento publica un puerto propio; ese oyente solo aplica la política de emparejamiento y el normal nunca la aplica." Añadir a 2.2: "Bien formada: dos certificados X.509 P-256; el de identidad, autofirmado; el de conexión, firmado por la identidad y en fecha." Añadir a 3.3: "`9` solo vale antes de `4`; después se aborta cerrando la conexión."

### RP-04 · Alta · `PAIR_DONE true` recibido en `alias` no tiene transición

**Dónde.** 3.5 (A): `alias` solo tiene los eventos "`PAIR_INFO` recibido y alias confirmado", "El usuario cancela" y "`PAIR_DONE false`, 5 min, corte". B: "igual en espejo". Apartado 0: "Si algo no aparece ahí […] responder `ERROR`…".

**Problema.** Los dos usuarios confirman cada uno a su ritmo. Si el de B confirma antes, A recibe `PAIR_DONE true` estando en `alias`. La tabla no prevé ese evento y la regla por defecto manda responder `ERROR` sin cambiar nada. Una implementación guarda el aviso y la otra responde `ERROR`, y entonces el emparejamiento falla o queda a medias en el caso normal: alguien tarda más en escribir el alias.

**Cambio propuesto.** Añadir en A y en B:
- `alias` | `PAIR_DONE true` | anota "el otro confirmó" | `alias`.
- `alias` | alias confirmado y el otro ya confirmó | firma, envía `PAIR_DONE true`, guarda registro y secreto, cierra | `cerrada` (emparejado).

Escribir la máquina de B entera en tabla, no "en espejo".

### RP-05 · Alta · Un par puede quedarse por adelantado con el `space_id` de otro anfitrión

**Dónde.** 4.1, "Qué hace el miembro": "`space_id` desconocido y estado ≠ 4: crea `remote_spaces` con `host_device_id` = el otro lado" y "`space_id` conocido con **otro** anfitrión: lo ignora". 8.3: "Apropiarse del espacio de otro anfitrión | Un `space_id` conocido no cambia de anfitrión".

**Problema.** La regla protege al que llega primero, sin consentimiento del usuario. Ataque: M, comprometido, es miembro del espacio S que aloja H, así que conoce el `space_id` de S. M envía a V (par de M, aún no miembro de S) un `SPACE_STATE` de S, activo, con el nombre del espacio de H. V crea la réplica con anfitrión M. Cuando H añade a V, su `SPACE_STATE` se ignora para siempre: V no puede entrar en el espacio real. Las únicas salidas son `HOST_MOVED` (fase 6) o una sustitución `D-31`, que es para otra cosa. Además, lo que el usuario de V guarde "en S" va a M. Es un estado sin salida y, de paso, una vía de engaño.

**Cambio propuesto.** Identificar los espacios remotos por `(host_device_id, space_id)`. Un `SPACE_STATE` de X nunca afecta a un espacio de otro anfitrión; si dos anfitriones anuncian el mismo `space_id`, son dos espacios y se muestra un aviso. Además, un espacio nuevo exige que el usuario lo acepte ("«alias» comparte contigo la carpeta «nombre»") antes de crear la réplica. Corregir la fila de 8.3.

### RP-06 · Alta · El testigo puede ser más antiguo que lo que vio el miembro

**Dónde.** 4.2 `CHECKPOINT`: "El punto de control **más reciente** […], aunque su `seq` sea mayor que `S`". 5.3: los puntos se crean cada 1 000 entradas o 60 s. 6.3 `publicando`: "`last_seq = S`; guarda el testigo". 4.2 `SYNC_REQUEST`, paso 2: "**Solo** si `testigo` […] con `seq > S`, se trata como retroceso […]. Sin testigo válido, responde `ERROR` `mal_formado`". 6.3, paso 5: "Si `punto.seq ≠ S`, no se comprueba esta vez".

**Problema.** El punto más reciente puede ir **por detrás** de la foto: hasta 60 s o 1 000 entradas. Entonces `testigo.seq < last_seq`. Ejemplo: el anfitrión está en `seq` 100 con el último punto en 90; el miembro publica `last_seq` = 100 con un testigo de `seq` 90. El anfitrión se restaura de una copia a `seq` 95, sin detectarlo por `max_seq_seen`, que también se restauró.
1. El miembro envía `last_seq` 100 con el testigo de `seq` 90. Como 90 no es mayor que 95, el anfitrión responde `mal_formado`. 6.3 no dice qué hacer con un `ERROR`, y 7.1 dice "no reintenta": el espacio se queda parado.
2. Cuando otros cambios llevan al anfitrión por encima de 100, el miembro hace una pasada incremental desde 100. La prueba de extensión desde el testigo (`log_id` de la revisión 90) **sale bien**, porque el registro restaurado continúa desde 95. Las revisiones 96-100 que el miembro vio (quizá con justificantes de sus propias propuestas) se reescriben en silencio, sin `EPOCH_CHANGED` ni rehacer.

Es justo lo que SEC-09 y el testigo debían impedir. Además, como `catalog_hash` solo se comprueba si `punto.seq == S`, un anfitrión malicioso puede evitar siempre la comprobación de la huella.

Hay una carrera relacionada en 2.4, paso 6. El miembro envía `SYNC_REQUEST` "a continuación" de sus propios mensajes, quizá antes de recibir el `SPACE_STATE` del anfitrión, y sin él no sabe si debe incluir `testigo`.

**Cambio propuesto.**
- `CHECKPOINT`: "El anfitrión envía un punto con `seq == S`. Si no existe, lo crea antes de enviarlo, con el `log_id` de la última entrada al tomar la foto." Cuesta una firma de identidad por pasada con cambios; `NOTIFY` limita las pasadas a una cada 250 ms y el punto vale para todos los miembros con la misma `S`. Con esto, `testigo.seq = last_seq` y el paso 5 de 6.3 se aplica siempre.
- `SYNC_REQUEST.testigo`: "Puede ir siempre; el miembro lo envía si lo tiene." Así se elimina la dependencia del `SPACE_STATE`.
- 6.3: fila para `ERROR` en respuesta a `SYNC_REQUEST` (RP-15).

### RP-07 · Alta · Un campo sin firmar (`EPOCH_CHANGED.motivo`) decide si se acepta un punto de control

**Dónde.** 4.2 `EPOCH_CHANGED`: "No va firmado". 6.3, paso 2: "Si no hay testigo (primera vez) o la época cambió con motivo 2 (readopción…), se intenta igualmente la prueba desde el testigo anterior; si no hay testigo, se acepta." Paso 4: "Si no se puede (motivo 1…), es el caso de `D-53`."

**Problema.** El paso 2 se contradice: dice "no hay testigo" y luego "desde el testigo anterior". Tampoco dice qué pasa si la prueba falla con motivo 2. Una lectura razonable es "con motivo 2 se acepta igualmente". Con esa lectura, un anfitrión comprometido que reescribe la historia (8.3, "Reescribir el pasado") solo tiene que enviar `EPOCH_CHANGED` con `motivo = 2`, que no va firmado, y el miembro acepta sin pasar a `D-53`. Además, el miembro puede no haber recibido nunca el `EPOCH_CHANGED` (llega unilateral y solo a los conectados) y no sabe qué motivo aplicar.

**Cambio propuesto.** Reescribir los pasos 2 y 4: "Si no hay testigo, se acepta (primer uso). Si la época del punto es distinta de la del testigo, se hace la prueba de extensión desde el testigo; si sale bien, se acepta. Si no sale bien, pasa a `solo_lectura` (`D-53`). La excepción es que el usuario de este equipo haya confirmado (`D-31`), después de guardar el testigo, que `anfitrion` sustituye al anfitrión anterior: entonces se pide confirmación con desbloqueo local. `EPOCH_CHANGED.motivo` solo sirve para el texto que se muestra y nunca decide." Opcional: añadir al primer punto de cada época las claves 10 `epoch_anterior` y 11 `motivo`, firmadas, para que quede constancia.

### RP-08 · Alta · Reanudar una pasada

**Dónde.** 4.2 `SYNC_REQUEST`: `epoch` "Ausente si el miembro nunca sincronizó"; paso 1, "`epoch` distinta […] (o ausente): […] pasada **completa**"; paso 4, "`last_seq < tombstone_floor_seq` o […] supera la mitad: pasada **completa**"; paso 5, "Con `reanudar`: si es de esta época…". `SYNC_BATCH` no lleva nada que diga si se reanudó. 4.2, comprobaciones del miembro: "en una pasada completa desde cero, ninguna lápida".

**Problema.**
1. En la primera sincronización `epoch` falta y se aplica el paso 1; con `last_seq = 0` se aplica el paso 4. El paso 5 no se alcanza nunca, así que la pasada inicial de un espacio grande (hasta 5 millones de entradas) vuelve a cero en cada corte. Además, `reanudar` no lleva época, así que "si es de esta época" no se puede comprobar cuando falta `epoch`.
2. El miembro no sabe si el anfitrión aceptó `reanudar`. Si el anfitrión empieza de cero y el miembro conserva su copia aparte, las entradas borradas entre medias se quedan en ella, porque una pasada completa desde cero no lleva lápidas. Esos archivos fantasma se publican cuando `punto.seq ≠ S`. La comprobación "ninguna lápida en una pasada desde cero" tampoco se puede aplicar.

Dos implementaciones correctas según el texto producen réplicas distintas tras un corte normal.

**Cambio propuesto.** Añadir a `reanudar` la clave 4 `epoch` (época de la pasada cortada). Evaluar el paso 5 **antes** que los pasos 1, 3 y 4: si `reanudar` es válido, se continúa. Añadir a `SYNC_BATCH` la clave 8 `reanudada` (`bool`, obligatoria): si es `false`, el miembro vacía la copia aparte antes de escribir el lote 0. La regla "ninguna lápida" se aplica solo con `modo = 2` y `reanudada = false`.

### RP-09 · Alta · El estado `error` no tiene salida

**Dónde.** 6.3: "`error` | Siguiente conexión | Pide una pasada **completa** desde cero, una sola vez; si vuelve a fallar, se queda en `error` y lo dice".

**Problema.** "Una sola vez" se puede leer como una vez por conexión o una vez para siempre. Con la segunda lectura, un fallo pasajero del anfitrión bloquea el espacio para siempre en ese miembro. Lo mismo pasa con un nombre que el miembro rechaza y el anfitrión no (RP-12) o con un cambio de reglas en el otro lado: aunque el anfitrión lo corrija, el miembro no vuelve a intentarlo.

**Cambio propuesto.** Cambiar la fila por: "`error` | Nueva conexión, `NOTIFY` con otra época o `seq` mayor, o cada hora | Pasada completa desde cero, con espera creciente (1 min, doblando hasta 24 h) | `pidiendo`". Además: "Una entrada con nombre no válido **para este equipo** no invalida la pasada: entra en la huella del catálogo, pero no se muestra (ni sus descendientes), y la pantalla de estado la lista."

### RP-10 · Alta · La suspensión automática necesita una firma que exige al usuario

**Dónde.** 6.7, paso 3: "lo pasa a **suspendido** […] con un registro de par nuevo y avisa al usuario, que **confirma** […] o **descarta** […]. Ambos con desbloqueo local, porque cambian un registro de par." 5.6: el registro de par lo firma la clave de administración, y "una fila de `peers` sin firma válida se ignora". 2.2: se acepta el par si está "activo y [con] firma de administración válida". 3.4: la clave de administración es "Windows Hello o Touch ID".

**Problema.** Suspender también "cambia un registro de par", y eso exige la clave de administración, es decir, al usuario presente. Caben dos implementaciones:
- La primera espera al usuario, y mientras tanto el equipo robado sigue siendo miembro con todos sus permisos.
- La segunda escribe un registro "suspendido" sin firma, que 5.6 manda ignorar, así que se usa el registro "activo" anterior y TLS lo acepta.

En los dos casos, la defensa contra el robo de un equipo (9.1) no funciona tal como está escrita.

**Cambio propuesto.** "La suspensión no es un registro de par: un par está suspendido mientras haya en `revocations` un aviso válido que lo nombre, de un emisor que sea par activo, sin decisión del usuario. El verificador de 2.2 rechaza a ese ID. **Confirmar** firma un registro `revocado`; **descartar** firma un registro `activo` con `numero` mayor y marca el aviso como descartado. Ambos con desbloqueo local."

### RP-11 · Alta · La máscara de permisos no está definida

**Dónde.** 4.1 `SPACE_STATE`: "`permisos` | Máscara de MODELO-DATOS (ver = 1 … auditar = 64)". 5.7: "0 a 127". En el texto solo aparecen `ver`, `leer`, `restaurar` y `auditar`, y la escritura no tiene nombre.

**Problema.** Siete bits, y solo se dan dos valores. El miembro usa la máscara para decidir qué hace: "Si pierde `leer`, borra los `content_hash` de la réplica y la caché", no pide contenido, no consulta la papelera. Dos implementaciones con asignaciones distintas no se entienden en el caso normal: una borra cachés o no descarga nada. Tampoco se dice qué implica qué. Por ejemplo, si `auditar` implica `leer`: `LOG_QUERY` modo 1 devuelve propuestas firmadas que contienen `content_hash` y no se pueden recortar, lo que choca con SEC-25 si un auditor no tiene `leer`.

**Cambio propuesto.** Una tabla en 1.3 o 4.1 con bit, nombre, qué mensajes o efectos permite e implicaciones. Por ejemplo: `leer ⇒ ver`, `auditar ⇒ leer`, `restaurar ⇒ ver`. Añadir: "Los bits no definidos deben ser 0; uno a 1 es `mal_formado`."

### RP-12 · Alta · Las reglas de nombres (ARQ 9.7) no están en el documento

**Dónde.** 1.3 `txt`: "Los nombres de archivo siguen ARQ 9.7 (NFC, conjunto portable, 255 caracteres)". 1.7: "ruta relativa al espacio, 200". 4.2: el miembro comprueba "nombres válidos (ARQ 9.7)" y descarta la pasada si fallan.

**Problema.** El anfitrión decide qué se comparte y el miembro rechaza la pasada entera si un nombre no le vale, así que los dos deben aplicar la **misma** regla. El documento no define "conjunto portable": nombres reservados de Windows como `CON` o `aux.txt`, punto o espacio al final, `:`, caracteres de control. Tampoco cómo se cuentan los "caracteres". Ejemplo concreto: en Swift, `String.count` cuenta grafemas, y en Rust `chars().count()` cuenta valores escalares. Un nombre con 60 emojis de familia (👨‍👩‍👧, 5 escalares cada uno) mide 60 en uno y 300 en el otro: el anfitrión en macOS lo comparte y el miembro en Windows rechaza la pasada y pasa a `error` (RP-09).

**Cambio propuesto.** Copiar la regla en el protocolo, en un apartado 1.8 "Nombres":
- Se cuenta en valores escalares Unicode tras NFC (o en bytes UTF-8, ≤ 255).
- Lista cerrada de caracteres prohibidos.
- Nombres reservados, sin distinguir mayúsculas y con o sin extensión.
- Sin punto ni espacio al final; ni `.` ni `..`.
- La ruta son los segmentos unidos con `/`, contados igual.
- Dos vectores de prueba de `name_key`.

### RP-13 · Alta · `restore` permite saltarse `history_since_join`

**Dónde.** 4.3 `HISTORY_QUERY`: "Si el espacio está configurado 'solo desde su alta' […], solo devuelve versiones creadas después de la alta del miembro." 4.5 `GET_CONTENT`: "si es una versión antigua, el miembro puede verla (`history_since_join`)". 5.2 `restore`: `version_restaurar` es un `uint`. 6.5.2, pasos 15 y 16: "Entradas referidas existen (`file_id`, …, versiones)" y "Permisos **por efecto** (ARQ 9.4)".

**Problema.** Ningún paso de 6.5.2 aplica `history_since_join` a `version_restaurar`, y "por efecto" remite a ARQ 9.4, que no está aquí. Ataque: un miembro con permiso de restaurar y `leer`, que entró después, propone `restore` con un `version_id` anterior a su alta. Puede adivinarlo, porque es un entero que asigna el anfitrión (el ejemplo usa 1) y el miembro ve los `version_id` actuales. El anfitrión crea una versión nueva con ese contenido, que ya es "actual", y `GET_CONTENT` la entrega sin comprobar la fecha. Si ARQ 9.4 no lo cubre, esto es leer sin permiso; por eso lo clasifico como Alta y no como Crítica.

**Cambio propuesto.** En 6.5.2, paso 15: "Con `history_since_join`, una `version_restaurar` creada antes de la alta del autor se trata como inexistente (`OP_RESULT` 5 `no_existe`, para no revelar que existe)." Comprobarlo también al aprobar.

### RP-14 · Media · La caducidad de la clave se comprueba antes que la idempotencia

**Dónde.** 6.5.2: el paso 3 (`clave_caducada`) va antes que el 7 ("`op_id` ya visto: mismos bytes → responde el resultado guardado"). 5.2: "vuelve a firmar la misma propuesta (mismo `op_id` y contador) con su clave actual". 6.5.1: `retenida` o `pendiente_aprobacion` "Reenvía **los mismos bytes**".

**Problema.** Ejemplo: la propuesta se aplica pero el `OP_RESULT` se pierde con un corte, y el portátil pasa 9 días apagado. Al reenviar, el paso 3 da `clave_caducada`. El miembro firma de nuevo, la clave 19 cambia y con ella `hash_propuesta`, y el paso 7 da `identificador_reutilizado`. El miembro la marca `rechazada` aunque **se aplicó**. Con una propuesta en `pendiente_aprobacion` (estado 3) pasa lo mismo, y cuando el propietario la aprueba después, el `OP_RESULT` llega a `rechazada`, que no tiene fila para él.

**Cambio propuesto.** Mover la búsqueda del paso 7 justo después del paso 2, con clave `(autor, op_id)`. Si hay una guardada con el mismo hash, se responde lo guardado sin mirar caducidad: esos bytes ya se comprobaron al guardarlos. Si el hash es otro pero los `signed_bytes` coinciden quitando la clave 19 (`clave`), es la misma propuesta firmada de nuevo y se responde igual.

### RP-15 · Media · Faltan eventos en las máquinas de sincronización

**Dónde.** 6.3, 6.4 y 4.2.

**Problema y cambio propuesto** (cada punto es una fila que falta o una contradicción):
1. 6.3: ningún estado trata `ERROR` en respuesta a `SYNC_REQUEST`. Añadir: `epoca` → pasada completa; `sin_permiso` o `espacio_desconocido` → `inactivo` hasta un `SPACE_STATE`; `limite`, `ocupado` o `interno` → `inactivo` con espera; `mal_formado` → `error`.
2. 6.3: `EPOCH_CHANGED` unilateral solo está previsto en `pidiendo`. Añadirlo en `inactivo`, `al_dia`, `recibiendo` y `esperando_punto`: descarta la copia aparte y pide una pasada completa. `al_dia` con un `NOTIFY` de otra época también debe disparar `SYNC_REQUEST`: 4.2 lo dice, pero la tabla solo pone `seq > last_seq`.
3. 6.4: un `SYNC_REQUEST` del mismo espacio mientras se está en `enviando` o `esperando_*`. Pasa cuando el miembro agota sus 60 s un poco antes que el anfitrión. Regla: se abandona la pasada y se empieza otra.
4. 6.4: el `ACK` final puede llegar pasados 60 s, porque el miembro hace la prueba de extensión con `LOG_QUERY` (unos 3 MB cada 100 000 entradas). El anfitrión ya está en `quieto`, no guarda `last_seq` y, según el apartado 0, responde `ERROR`. Regla: en `esperando_final`, el plazo vuelve a empezar con cada `LOG_QUERY` de ese miembro, y un `ACK` final con la `seq_foto` de la última foto se acepta también en `quieto`.
5. 4.2 dice que `CHECKPOINT` va "justo después del lote con `ultimo = true`"; 6.4, que va tras su `ACK`. Elegir el de 6.4.
6. En `solo_lectura`, tras "seguir confiando", no se dice si se publica la copia aparte o se pide una pasada completa. Proponer lo segundo.

### RP-16 · Media · Faltan errores y resultados en la bandeja de salida

**Dónde.** 6.5.1, filas de `enviando`.

**Problema.** No están `sin_permiso` (pasos 2 y 6), `espacio_desconocido`, `capacidad` ni `protocolo`. Un miembro al que retiran del espacio queda con propuestas en `enviando` que se reenvían en cada conexión. Tampoco hay fila para un `OP_RESULT` que llegue en `conflicto` o `rechazada` (RP-14) ni para un `PREFLIGHT` en `retenida`.

**Cambio propuesto.** `sin_permiso` o `espacio_desconocido` → `retenida` hasta un `SPACE_STATE` nuevo; con `SPACE_STATE` retirado, lo que diga DUD-25. Un `OP_RESULT` final que llega en cualquier estado manda: se guarda el justificante y el estado pasa al que diga el resultado.

### RP-17 · Media · Reglas generales de `ERROR` y `req`

**Dónde.** Apartado 0 ("el comportamiento por defecto es: responder `ERROR`…"); 1.4; 4.1 `ERROR` ("Lleva el `req` de la petición que falla"); 7.1 `protocolo` ("respuesta sin petición", fatal); 6.3 ("Lote inválido → `ERROR` `mal_formado`").

**Problema.**
1. Si la regla por defecto se aplica a un `ERROR` o a un mensaje U inesperado, dos implementaciones que no están en el mismo estado se responden `ERROR` una a otra sin fin.
2. Cuando es el miembro quien envía `ERROR` por un lote malo, el `req` es el de **su** `SYNC_REQUEST`, que está en su propia numeración (1.4: "llevan su cuenta por separado"). El anfitrión lo busca entre sus peticiones y puede casarlo con otra, por ejemplo su `PING` con el mismo número.
3. 1.4 dice que una respuesta sin petición "se descarta y se anota"; 7.1 la hace fatal (`protocolo`). Una respuesta tardía tras los 60 s es un caso normal: una implementación cierra la conexión y la otra no.
4. No se dice cuándo deja de estar pendiente una petición con varias respuestas (`SYNC_REQUEST`), ni si cuenta para el límite de 32.

**Cambio propuesto.**
- "Nunca se responde a un `ERROR`; un U inesperado se ignora y se anota; solo una petición inesperada recibe `ERROR`."
- "Quien pidió y aborta su propia petición envía `ERROR` sin `req` y con `space_id`."
- Quitar "respuesta sin petición" de `protocolo`.
- "Un `SYNC_REQUEST` sigue pendiente hasta `CHECKPOINT` o `ERROR`; el plazo de 60 s vuelve a empezar con cada respuesta."

### RP-18 · Media · Identidad de una propuesta en el anfitrión y estado "esperando subida"

**Dónde.** 5.2 `op_id`: "Con el autor, clave de idempotencia". 6.5.2, paso 7 ("`op_id` ya visto") y paso 8 ("`(autor, contador)`"), frente a 5.2 ("único por autor y espacio"). 4.4 `PROPOSE`: "si responde con `PREFLIGHT` […], sí [ha guardado]". 4.5: con `contenido_distinto`, "No guarda nada de la propuesta". 1.7: 32 propuestas en vuelo.

**Problema.** No queda claro si la clave es `op_id` solo o `(autor, op_id)`, ni si el contador es por autor o por autor y espacio. Además, el estado de una propuesta que ya tuvo `PREFLIGHT` y espera la subida no está definido:
- Ante un `PROPOSE` repetido, ¿se responde el "resultado guardado"? No hay ninguno.
- ¿Qué hace `WITHDRAW` en ese estado?
- ¿Se borra al caducar el `staging`?
- ¿Sigue contando entre las 32 en vuelo? Si el miembro cancela, podría contar para siempre y bloquear el espacio con `limite`.

**Cambio propuesto.** Clave `(autor, space_id, op_id)` y contador por `(autor, space_id)` en todos los pasos. Definir el estado "subida" en el anfitrión:
- Un `PROPOSE` repetido recibe un `PREFLIGHT` nuevo con lo que falta.
- Al llegar `caduca` se borra todo, incluido el contador, y deja de contar.
- `WITHDRAW` → estado 5, `retirada`.
- `contenido_distinto` borra el registro.

### RP-19 · Media · Retirar una propuesta desconocida no la quema en el anfitrión

**Dónde.** 4.4 `WITHDRAW`: "Si no la conoce, `ERROR` `desconocida`: el miembro la quita de su bandeja. El contador queda gastado en todos los casos." 6.5.2: las retenidas "no cuentan como guardadas".

**Problema.** El contador queda gastado en el miembro, pero no en el anfitrión. Ejemplo: el usuario retira "borrar carpeta Fotos", que estaba `retenida` por `en_uso`. Después restaura su disco de una copia anterior y la bandeja vuelve a tenerla en `retenida`. Se reenvían los mismos bytes, con firma válida y clave dentro de plazo, y **se aplica**.

**Cambio propuesto.** "Ante un `WITHDRAW` de un `op_id` desconocido, el anfitrión guarda una marca `(autor, op_id)` con estado 5, `retirada`, y la responde como resultado. Un `PROPOSE` posterior con ese `op_id` recibe ese resultado." Añadir `space_id` a `WITHDRAW` (clave 2) para aplicar la regla general de 4.0.

### RP-20 · Media · Propuestas pendientes de aprobación al cambiar de época

**Dónde.** 6.4, cambio de época. 6.5.1: con `EPOCH_CHANGED`, el miembro **rehace** la propuesta. 6.5.2, "Al aprobar o denegar": se repiten los pasos 14-16 y 18-21, no el 6 (época).

**Problema.** Ejemplo: una propuesta "mover X" está en estado 3 en la época E1. El anfitrión cambia a E2 y el miembro la rehace con un `op_id` nuevo, que se aplica. Después el propietario aprueba la vieja, que se aplica también: el cambio queda hecho dos veces, con una copia en conflicto o un segundo movimiento.

**Cambio propuesto.** "Al cambiar de época, el anfitrión resuelve toda propuesta en estado 3 de la época anterior como 5, con el motivo nuevo 26 `epoca_cambiada` y justificante." Añadir a "Al aprobar" el paso 6.

### RP-21 · Media · Comprobaciones que faltan en las transferencias

**Dónde.** 4.5 `PUT_CONTENT` (sin `space_id`; "`transferencia_desconocida` si caducó o no casa con la propuesta"); `GET_CONTENT` y `RESUME`; `CANCEL` ("`1` `transfer_id`").

**Problema.**
1. `PUT_CONTENT` no exige que el par de la conexión sea el `autor` de `op_id`, y al no llevar `space_id` no pasa la regla general de 4.0: un miembro retirado puede seguir subiendo al `staging`. La protección queda en que `transfer_id` sea secreto, pero un UUID v7 lleva 48 bits de hora y, en muchas bibliotecas, un contador.
2. `GET_CONTENT` no exige que `file_id` sea del `space_id` pedido ni que esté en la vista compartida (o en la papelera, con permiso de restaurar).
3. Con `CANCEL`, el `transfer_id` lo eligen el miembro (en descargas) o el anfitrión (en subidas) dentro de la misma pareja, y no se dice cuál cancelar si dos coinciden.

**Cambio propuesto.**
1. "El anfitrión responde `transferencia_desconocida` si el par no es el `autor` o ya no tiene el permiso."
2. "`version_no_disponible` si el archivo no es del espacio o no está en la vista compartida."
3. "`CANCEL` solo afecta a transferencias en las que el emisor es la otra punta. `transfer_id` es único por pareja: quien lo elige comprueba que no esté en uso."

### RP-22 · Media · Ciclo de vida y peticiones de la conexión de datos

**Dónde.** 2.3 ("no hay ya otra conexión de datos de esa sesión"; "se cierra tras 60 s sin transferencias"). 4.0: `PUT_CONTENT` es "P"; 4.5: "Respuesta en el mismo flujo: `PUT_CONTENT` con cuerpo vacío", pero su ficha marca los campos 1-4 como obligatorios. `GET_CONTENT` no tiene mensaje R. 1.7: 60 s por respuesta y 32 pendientes.

**Problema.**
1. Si el servidor cree viva una conexión de datos medio abierta (no hay `PING` en la de datos), rechaza la nueva con `protocolo` mientras la de control siga viva.
2. No se dice qué lado cierra a los 60 s: si cierra el servidor justo cuando el cliente abre un flujo, hay carrera.
3. Un decodificador estricto rechaza la respuesta vacía de `PUT_CONTENT` (`mal_formado`) y las subidas no funcionan.
4. No se dice cuándo está "respondida" una `GET_CONTENT` (primer bloque o fin del flujo), ni qué `req` se usa en los flujos.

**Cambio propuesto.**
1. "Un `DATA_HELLO` válido sustituye a la conexión de datos anterior, que se cierra (la más nueva gana, como en la de control). Yamux con `ping` cada 30 s."
2. "Cierra por inactividad solo quien la abrió; el otro lado, a los 120 s."
3. En 4.0, `PUT_CONTENT` pasa a "P / R", y en la ficha se añade "en la respuesta, cuerpo vacío".
4. "En cada flujo, la petición lleva `req` = 1; `GET_CONTENT` y `RESUME` cuentan como respondidas con el primer `CONTENT_BLOCK` o el fin del flujo, y el plazo de 60 s se aplica entre bloques." Añadir: "No se abren flujos antes de completar `DATA_HELLO`."

### RP-23 · Media · Qué es un `numero` válido en el certificado de operación

**Dónde.** 5.1: "`numero` | Crece en cada clave nueva del equipo". 6.5.2, paso 3: "`numero` y fechas válidas".

**Problema.** No se dice qué comprueba el anfitrión. Si exige que crezca respecto al último visto, un miembro que restaura su estado o reinstala conservando la identidad vuelve a 1. Desde ese momento todas sus propuestas reciben `firma` y se marcan `rechazada`, sin salida. Si no lo exige, el campo no sirve para nada.

**Cambio propuesto.** "`numero` es informativo: el verificador no exige orden. La protección contra claves viejas la dan `no_despues` y los 7 días de 5.2." La alternativa es exigir el orden con un error que permita salir: `clave_caducada`, y el miembro renueva con `numero` = último + 1.

### RP-24 · Media · Un aviso de revocación no se puede anular y se propaga para siempre

**Dónde.** 6.7, paso 5: "Lo guarda y lo reenvía a sus pares al conectar". 3.5: "Con un ID revocado: el usuario debe confirmarlo expresamente" (volver a emparejar).

**Problema.** Ejemplo: E revoca a R por pérdida; R aparece y E vuelve a emparejarlo. El aviso viejo sigue reenviándose en cada conexión, sin caducidad. Cada par nuevo de E, o uno reinstalado, lo recibe meses después, suspende a R y pregunta al usuario. Es un sabotaje recuperable, pero no termina nunca.

**Cambio propuesto.** Añadir a 5.5 el `motivo` 4 "anulación", con la clave 7 `anula` (`aviso_id`) firmada por el mismo emisor, que E emite al volver a emparejar. Además: "un aviso se reenvía solo durante 30 días desde `emitido`".

### RP-25 · Media · Volver a un registro firmado anterior (retroceso local)

**Dónde.** 5.6: "el núcleo usa, por par, el de mayor `numero` con firma válida". 5.7: misma cuenta. 9.1: "Un equipo de confianza puede estar infectado".

**Problema.** Un programa en la sesión del usuario, sin presencia, guarda el registro "activo" firmado de un par antes de que se revoque. Después borra el "revocado" y deja el viejo: el par vuelve a estar activo. Lo mismo vale para un miembro retirado en el anfitrión. La firma de administración, que exige presencia, no impide volver atrás.

**Cambio propuesto.** "El equipo guarda en el almacén seguro del sistema el mayor `numero` firmado. Al arrancar exige que exista un registro con ese `numero` y que, para cada par o miembro, el registro usado sea el último anotado en el registro del dispositivo (5.3.1), que va encadenado." Si no cuadra: modo seguro, sin aceptar conexiones, y aviso.

### RP-26 · Media · Forma de las lápidas y de las entradas de `TRASH`

**Dónde.** 4.2: "`parent_id` | Siempre salvo la raíz" frente a "Una lápida lleva solo 1, 13 y 15". 4.3 `TRASH`: "[Entrada] de las borradas, con todos sus campos y `borrada = true`".

**Problema.** Las reglas chocan: un validador estricto que aplica "lápida = solo 1, 13 y 15" rechaza las entradas de `TRASH` como `mal_formado`. Y "todos sus campos" incluye `content_hash` para un miembro con permiso de restaurar pero sin `leer`, en contra de SEC-25.

**Cambio propuesto.** Una tabla O/P/— por contexto, como la de 5.2: entrada activa, lápida de `SYNC_BATCH` y entrada de papelera. En la papelera, `content_hash` solo con `leer`.

### RP-27 · Media · El paso 9 necesita el catálogo: `mal_formado` o `no_existe`

**Dónde.** 5.2: `delete` → `version_base` "O si es archivo, — si es carpeta"; `move` → "P (solo archivos)". 6.5.2: el paso 9 (antes de guardar) da `mal_formado`; el 15 (después de guardar) da `no_existe`.

**Problema.** Para aplicar el paso 9 hay que saber si `file_id` es archivo o carpeta, y eso exige mirar el catálogo. Si la entrada ya no existe (purgada), una implementación responde `ERROR` `mal_formado` (no guarda; el miembro la marca `rechazada` con `error_interno`). Otra responde `OP_RESULT` 5 `no_existe` (guarda, con justificante).

**Cambio propuesto.** El paso 9 comprueba solo lo que depende de `tipo` y de `clase` (en `create`). Lo que depende de la clase real de la entrada pasa al paso 15: si no existe, `no_existe`; si no casa, el motivo nuevo 27 `clase_distinta`.

### RP-28 · Media · El TXT de mDNS no cabe con 15 pares o más

**Dónde.** 2.1: "`t=` seguido de las etiquetas de todos sus pares activos, cada una de 8 bytes en hexadecimal, separadas por comas".

**Problema.** En DNS-SD, cada par clave=valor es una cadena de 255 bytes como mucho. `t=` con n etiquetas ocupa 2 + 16n + (n − 1) = 17n + 1 bytes, así que n ≤ 14. Con 15 pares activos (una familia con móviles, tabletas y PC a lo largo de los años) no cabe, y cada implementación hará algo distinto: truncar, fallar o partir. Los pares que se queden fuera solo se encuentran por dirección guardada.

**Cambio propuesto.** "Las etiquetas se reparten en claves `t0=`, `t1=`…, con 14 como mucho en cada una, en orden aleatorio global."

### RP-29 · Baja · El hexadecimal del punto de control tiene un byte de más

**Dónde.** 5.9, "Punto de control […], 185 bytes".

**Problema.** Lo comprobé: después de `015820` hay **33** bytes `11`, no 32. La línea 1 acaba en `1111` (2 bytes) y la línea 2 tiene 31 antes de `0250`. Tal como está, el `signed_bytes` mide 186 bytes y un decodificador estricto lo rechaza (el byte sobrante desplaza el resto del mapa). Si se quita un `11`, quedan 185 bytes, canónicos, con los campos esperados (`generation` 0, `seq` 1, `log_id` 1, `log_head` = el `entry_hash` de arriba, `catalog_hash` = el de arriba, `creado` 1764324060000), y su SHA-256 es `94823c36…cf1103`, igual al `hash_punto` publicado. Es un error al copiar, no del cálculo. El resto del 5.9 (cuerpo, génesis, resumen, `entry_hash`, proyecciones y `catalog_hash`) cuadra exactamente.

**Cambio propuesto.** Sustituir el bloque por:
```
signed_bytes  aa00781861746d6f7370686572652d636865636b706f696e742d76310158201111
              111111111111111111111111111111111111111111111111111111111111025001
              90f3a2b4c47d8e9a0b1c2d3e4f506103500190f3a2b4c47d8e9a0b1c2d3e4f5062
              0400050106010758206a0d0e927123c1d7ad12b6c491313775137698f1a30d4984
              156c53f8f46b15f608582096f903518b897fbde3d2f1eed28c0bd8b680c48683c5
              0e9f3f4c0ea423366c1e091b0000019ac9e8ab60
```

### RP-30 · Baja · Faltan vectores de prueba

**Dónde.** 5.9 y apartado 0 ("Un programa que no lo cumpla byte a byte no interopera").

**Problema.** Solo hay vectores del registro, la huella y el punto de control. No los hay de CPace (RP-03), secreto y huella de pareja, etiqueta mDNS, certificado de operación, propuesta, justificante, aviso de revocación, prueba de extensión con más de una entrada ni de quitar una entrada de LtHash. El "byte a byte" no se puede comprobar para la mayoría de lo firmado.

**Cambio propuesto.** Añadir esos vectores a 5.9, con claves privadas de prueba fijas y firmas deterministas (RFC 6979), para que el resultado sea reproducible.

### RP-31 · Baja · Etiquetas mDNS: ventana de horas y mayúsculas

**Dónde.** 2.1: "calcula […] la etiqueta de la hora actual y de la anterior".

**Problema.** Si el reloj de quien anuncia va adelantado (o el del que escucha, atrasado), al cambiar la hora no hay coincidencia durante lo que dure el desfase. Tampoco se dice si el hexadecimal del nombre de instancia, que entra en el HMAC como ASCII, y el de las etiquetas va en minúsculas o mayúsculas.

**Cambio propuesto.** "Se prueban la hora anterior, la actual y la siguiente." "Nombre y etiquetas en hexadecimal en minúsculas; las etiquetas se comparan como bytes."

### RP-32 · Baja · `log_id` consecutivo no está dicho

**Dónde.** 5.3.1, prueba de extensión: "de `a + 1` a `b`".

**Problema.** La prueba supone que hay exactamente b − a entradas, pero no se dice que `log_id` sea consecutivo. Por ejemplo, un `AUTOINCREMENT` con borrados deja huecos.

**Cambio propuesto.** "`log_id` empieza en 1 y crece de 1 en 1, sin huecos; no se borran entradas. `LOG_PAGE` en modo 3 devuelve exactamente un resumen por `log_id`."

### RP-33 · Baja · El campo `alg` no debe elegir el algoritmo

**Dónde.** 1.5 ("el campo `alg` dice cuál es") y 5.6/5.7, clave 9/10.

**Problema.** Si el verificador elige el algoritmo por `alg`, cae en el patrón clásico de confusión de algoritmos. Aquí no hay un ataque práctico, porque la clave es fija y del propio equipo.

**Cambio propuesto.** "El verificador usa el algoritmo de su propia clave de administración y rechaza el registro si `alg` no coincide."

### RP-34 · Baja · Los avisos propios no entran en la regla del paso 6

**Dónde.** 2.4, paso 6: "los `REVOCATION` que tenga guardados de emisores que sean pares suyos". 6.7: quien revoca lo envía "a los demás, al conectar".

**Problema.** El emisor no es par de sí mismo, así que con la letra de 2.4 nunca reenvía sus propios avisos.

**Cambio propuesto.** Cambiar a "los suyos y los guardados de emisores que sean pares suyos (salvo al revocado)".

### RP-35 · Baja · `SPACE_STATE` se reenviaría con cada cambio de `seq`

**Dónde.** 4.1: "cada vez que cambia algo de esta tabla para ese miembro", y la tabla incluye `seq`.

**Problema.** Con la letra del texto se envía un `SPACE_STATE` por cada cambio del catálogo, además del `NOTIFY` limitado a uno cada 250 ms.

**Cambio propuesto.** "…cada vez que cambia algo de esta tabla salvo `seq`."

### RP-36 · Baja · `accion` y `resultado` sin vocabulario

**Dónde.** 5.3.1: `accion` y `resultado` son `txt`; el ejemplo usa `"crear"` y `"aplicada"`.

**Problema.** La cadena del registro no se ve afectada, pero 6.3 manda mostrar "qué entradas cambiaron" y los modos 1 y 2 de `LOG_QUERY` se leen en el otro equipo. Una implementación escribe `crear` y otra `create`.

**Cambio propuesto.** Una tabla cerrada de valores de `accion` y `resultado`, en ASCII.

### RP-37 · Baja · Con más de 10 min de desfase de reloj no hay aviso

**Dónde.** 2.2 ("10 min de margen hacia atrás") y 4.1 `HELLO.hora` ("Si difiere en más de 5 min […], se avisa").

**Problema.** El aviso va en `HELLO`, que solo llega si TLS sale bien. Con más de 10 min de desfase TLS falla antes, y el usuario solo ve reintentos.

**Cambio propuesto.** "Si TLS falla con un par conocido porque el certificado no está en fecha, se muestra 'el reloj de este equipo o del otro está desajustado'." El verificador conoce el motivo del fallo.

## 5. La prueba de la ambigüedad

**Cómo elegí los mensajes.** Hice una lista con los 34 mensajes que tienen ficha en la tabla de 4.0 (tipos 1-5, 10-17, 20-25, 30-33, 40-45, 50-52, 70 y 71). Dejé fuera los reservados 60-69. Los saqué con `random.Random(20261128).sample(lista, 3)` en Python; la semilla es la fecha de la revisión. Salieron **`NOTICE` (50)**, **`CHECKPOINT` (12)** y **`SYNC_BATCH` (11)**.

### `NOTICE` (50)

**Veredicto:** el formato se entiende igual en las dos implementaciones (mapa de 7 claves con tipos claros). El significado no, y se pueden perder avisos. **Interoperan a medias.**

Preguntas que tendrían que hacer:
1. ¿Se envía en cuanto ocurre (por ejemplo, con el `OP_RESULT` 3 del paso 17) o solo tras un `CHECKPOINT`? 4.6 solo habla de "al conectar".
2. ¿`aviso_no` empieza en 1 y crece de 1 en 1? ¿El miembro descarta los `aviso_no ≤ last_notice` y actualiza `last_notice` antes o después de mostrarlos?
3. ¿Qué campos opcionales lleva cada `tipo`? En el tipo 1, ¿`file_id` es el original o la copia en conflicto? En el 2, ¿lleva el equipo que creó la copia? (Sin él, el miembro no puede decir "otro equipo" con nombre.) En los tipos 3-5, ¿`op_id` es obligatorio? Con "lo que no está permitido está prohibido", un receptor estricto puede rechazar combinaciones que el emisor considera válidas.
4. ¿El contador sigue o vuelve a empezar al cambiar de época? Si el anfitrión se restaura de una copia, `aviso_no` retrocede y el miembro, con un `last_notice` mayor, no ve los avisos nuevos.
5. ¿Hace falta algún permiso (por ejemplo, `ver`) para recibirlo?
6. ¿Qué hace el miembro con un `NOTICE` de un `space_id` que no conoce o que es de otro anfitrión (RP-05)?
7. Los tipos 6 y 7 (congelado y descongelado) repiten lo que dice `SPACE_STATE`. Si se contradicen, ¿cuál manda?

### `CHECKPOINT` (12)

**Veredicto:** el formato está bien definido: `Firmado` es `[bytes, bytes]`, 5.3 da la lista exacta de claves y el vector, una vez corregido (RP-29), lo confirma. Interoperan en el caso feliz si el miembro guarda el mensaje cuando llega en `comprobando`. Ante fallos, retrocesos o cambios de época, no.

Preguntas que tendrían que hacer:
1. ¿Se envía justo después del último lote (4.2) o tras su `ACK` (6.4)?
2. ¿Qué pasa si el punto más reciente tiene `seq < S`? Es lo normal en un espacio activo (RP-06).
3. ¿El `CHECKPOINT` cierra la petición (deja de contar para las 32 y para los 60 s)?
4. Mientras el miembro comprueba el punto, ¿puede enviar `LOG_QUERY`? ¿Espera el anfitrión el `ACK` final más de 60 s?
5. Si la comprobación falla, ¿el miembro envía algo (`ERROR` `firma`, y con qué `req`) o solo cambia de estado?
6. ¿Se comprueba `generation` contra `SPACE_STATE`? ¿Y `creado`?
7. El paso 2 de 6.3 se contradice ("no hay testigo… desde el testigo anterior"). ¿Qué se hace si la prueba falla con motivo 2 (RP-07)?
8. ¿De dónde saca el miembro el `motivo` si no recibió el `EPOCH_CHANGED`?
9. Tras "seguir confiando", ¿se publica la copia aparte o se pide una pasada completa?

### `SYNC_BATCH` (11)

**Veredicto:** el formato de los 7 campos se entiende. La entrada y su validación no, y tras un corte normal **no interoperan**: el miembro puede publicar archivos fantasma (RP-08) o pasar a `error` por un nombre (RP-12).

Preguntas que tendrían que hacer:
1. ¿Cómo sé si esta pasada es la reanudación que pedí o una desde cero? ¿Vacío la copia aparte?
2. En una pasada reanudada, ¿`lote_no` empieza en 0?
3. El límite de 256 KiB, ¿es la suma de las entradas codificadas o la lista entera con su cabecera? Un lote justo en el borde lo acepta una implementación y otra corta la sesión.
4. ¿Una lápida lleva `parent_id` ("Siempre salvo la raíz") o solo las claves 1, 13 y 15?
5. Si llega `content_hash` a un miembro sin `leer`, ¿es `mal_formado` o se ignora?
6. ¿"Archivos" en la columna "Cuándo" quiere decir obligatorio en archivos **y prohibido** en carpetas? Por ejemplo, ¿una carpeta con `modificado` es `mal_formado`? Haría falta una tabla O/P/— como la de 5.2.
7. ¿Qué es un nombre válido? "Conjunto portable" no está definido, ni cómo se cuentan los caracteres (RP-12).
8. Si una capacidad futura añade una clave a la entrada, el miembro la ignora (1.4). ¿Entra en la proyección de la huella (5.3.2)? Si el anfitrión la incluye y el miembro no, la huella no cuadra. Habría que definir la proyección como la lista **cerrada** {1-7, 9-13}.

## 6. Lo que está bien

Conviene no tocarlo sin motivo:

- **Separación por dominio** (1.5): un texto distinto en la clave 0 de cada objeto firmado, comprobado primero, y la distinción `0x30` / `0xA0`-`0xBF` frente a los certificados X.509.
- **Comprobación de lo firmado** (1.2): decodificar en estricto, volver a codificar y comparar byte a byte. Junto con el `s` bajo (P-13), hace que cada objeto tenga una sola forma, y `hash_propuesta` no depende de la firma.
- **Propuestas** (5.2, 6.5.2): destino firmado (`anfitrion`, `space_id`, `epoch`), certificado de operación incluido y autor igual al par de la conexión. Impiden llevar una propuesta a otro anfitrión, espacio o época, o firmar como otro. Las comprobaciones previas a guardar no dejan nada guardado si fallan (invariante de 4.4).
- **Justificantes** (5.4): `destinatario`, espacio, época y `hash_propuesta`; uno para un equipo no vale para otro.
- **CPace** (3.1): atado al valor exportado de **esa** conexión TLS y a los dos ID demostrados en TLS, con confirmación en los dos sentidos y código quemado ante cualquier fallo.
- **Conexión de datos** (2.3): mismo par, token de una sesión viva y una sola conexión. No se puede usar la de otro.
- **Cadena del registro y prueba de extensión** (5.3.1): sigue la misma cadena a través de las épocas, cuesta 32 bytes por entrada y no revela nombres. La comprobé con el vector.
- **Huella del catálogo** (5.3.2): deja fuera `content_hash`, así que es la misma para todos los miembros y no revela hashes (SEC-25). El vector cuadra con BLAKE3 en modo derivación de clave y salida de 2 048 bytes. Conviene dejar escrito "salida extendida (XOF)".
- **P-7**: un miembro no puede forzar un cambio de época sin un punto firmado por el propio anfitrión. El principio es correcto; RP-06 solo pide que el punto cubra `S`.
- **P-15**: `faltan` vacío solo para quien tiene `leer`.
- **Mensajes sin texto libre**: `ERROR` y `NOTICE` (SEC-08).
- **TLS** (2.2): un solo conjunto de algoritmos, sin reanudación ni datos tempranos, sin SNI ni ALPN.
- **Tramas** (1.1): longitud comprobada antes de reservar memoria y límites por tipo de conexión.
- **Revocación** (6.7): solo actúa con avisos de pares propios y una persona confirma. La idea es buena; RP-10 solo corrige cómo se guarda la suspensión.

## 7. Seguimiento (2026-11-28, set H)

Añadido después de la revisión por la sesión que escribió el documento. El revisor no vio este apartado.

| ID | Severidad | Estado | Dónde está la corrección en `PROTOCOLO.md` |
|---|---|---|---|
| RP-01 | Alta | Corregido; **decidido por el usuario: `D-64`** | 2.2, 2.2.1 (`AUTH`, `IDENTIDAD`, `atmosphere-session-v1`), 3.1, 6.2, 8.1 |
| RP-02 | Alta | Corregido | 2.3 y 4.5 (`DATA_OPEN`), 6.2 |
| RP-03 | Alta | Corregido | 2.1 (puerto propio), 2.2 (cadena válida), 3.1 (borrador 21, Yamux, un flujo), 3.3 (`9` solo antes de `4`) |
| RP-04 | Alta | Corregido | 3.4, 3.5 (las dos máquinas en tabla) |
| RP-05 | Alta | Corregido; **decidido por el usuario: `D-65`** | 4.1, 8.3, P-9 |
| RP-06 | Alta | Corregido | 4.2 (`CHECKPOINT` con `seq = S`, `testigo` siempre), 5.3, 6.3 |
| RP-07 | Alta | Corregido | 4.2 `EPOCH_CHANGED`, 5.3 (claves 10 y 11), 6.3 |
| RP-08 | Alta | Corregido | 4.2 (`reanudar.epoch`, orden de los pasos, `SYNC_BATCH.reanudada`), 6.3 |
| RP-09 | Alta | Corregido | 6.3 (salida de `error`, nombres no admitidos) |
| RP-10 | Alta | Corregido | 6.7 (la suspensión es el aviso pendiente, sin firma) |
| RP-11 | Alta | Corregido; implicaciones pendientes de decisión (P-19) | 1.9 |
| RP-12 | Alta | Corregido | 1.8 |
| RP-13 | Alta | Corregido | 6.5.2, paso 15 y aprobación |
| RP-29 | Baja | Corregido (errata al copiar) | 5.9 |
| RP-14 a RP-28, RP-30 a RP-37 | Media y Baja | **Aceptados por los autores (2026-11-28) y aplicados**, incluido RP-25. RP-30 (vectores) queda para el inicio de la fase 2 | Cada cambio cita su `RP-nn` en `PROTOCOLO.md` v1.1 |

Para corregir RP-06 y RP-09 hacía falta además una salida para un `ERROR` en respuesta a `SYNC_REQUEST` (parte de RP-15, punto 1): está en 6.3. El resto de RP-15 sigue pendiente.
