# Atmosphere — Arquitectura · Sincronización de estado, propuestas, conflictos y protocolo

> Parte de [ARQUITECTURA.md](../ARQUITECTURA.md) v0.11 · secciones 7. Los identificadores (`D-xx`, `INV-xx`, `H-xx`, `S-xx`) se explican en el índice.

## 7. Sincronización de estado

### 7.1 Qué se sincroniza y en qué dirección

| Dirección | Qué viaja | Mecanismo |
|---|---|---|
| Anfitrión → miembro | Catálogo (metadatos) | Sincronización de estado por `seq` |
| Miembro → anfitrión | Cambios | Propuestas desde la bandeja de salida |
| En ambas, bajo demanda | Contenido de archivos | Transferencia por bloques verificada |

El contenido **no** se sincroniza: se pide cuando hace falta.

### 7.2 Catálogo: del anfitrión a los miembros

**En el anfitrión.** Cada entrada del catálogo guarda `changed_seq`: el valor de `seq` de su último cambio (alta, nueva versión, renombrado, movimiento, borrado, cambio de protección).

**En el miembro.** Por cada espacio remoto guarda `(epoch, last_seq)`, hasta dónde está al día, y su **testigo**: el último punto de control firmado que aceptó.

**Un espacio remoto se identifica por quién lo comparte (`D-65`).** La clave es `(anfitrión, space_id)`, donde el anfitrión es el par de la conexión. Si dos equipos anuncian el mismo `space_id`, son dos carpetas distintas: un par comprometido que conoce el identificador de una carpeta ajena no puede suplantar a su anfitrión. **La primera vez que un anfitrión comparte una carpeta, el usuario la acepta**: "«alias» quiere compartir contigo la carpeta «nombre»", con el alias que puso al emparejar, no con el nombre que declara el otro. Hasta aceptar no se sincroniza nada ni se responde al anfitrión; si ya hay otra carpeta con el mismo nombre o identificador, el aviso lo dice. Solo `HOST_MOVED` (fase 6) o una sustitución confirmada (`D-31`) cambian el anfitrión de una carpeta existente.

**Al conectar** (`PROTOCOLO.md` 4.2 y 6.3):

```
Miembro  ──►  SYNC_REQUEST { space_id, epoch, last_seq, testigo }
Anfitrión, sobre una foto fija de su catálogo con revisión S:
   · misma época y last_seq > S   →  solo con un testigo firmado por él con seq > S:
                                     retroceso, cambio de época y envío completo (SEC-09, P-7)
                                     sin ese testigo: error, y no cambia nada
   · época distinta               →  EPOCH_CHANGED y envío completo
   · last_seq == S                →  lote vacío (al día)
   · en otro caso                 →  entradas con changed_seq > last_seq, en orden de
                                     (changed_seq, file_id), por lotes; completo si es más barato
Miembro: monta los lotes en una copia aparte de la réplica.
Anfitrión: cierra cada pasada con un PUNTO DE CONTROL firmado con seq = S exactamente
           {space_id, epoch, seq, log_id, cabeza del log, huella del catálogo}
Miembro: comprueba el punto (firma, testigo, prueba de extensión, huella), publica la réplica
         de una vez y guarda el punto como testigo nuevo
Miembro  ──►  ACK { last_seq = S } y, si toca, un JUSTIFICANTE firmado de lo recibido (9.5)
```

**Mientras siguen conectados**, el anfitrión empuja cada cambio nuevo por la misma conexión.

**Propiedades:**

- **Estado, no pasos.** Si un archivo cambió diez veces mientras el miembro estaba apagado, recibe una sola entrada con su estado final. El historial completo de versiones se pide aparte, cuando se abre.
- **Reanudable.** Si la conexión se corta a mitad, la copia aparte conserva lo recibido y la puesta al día continúa desde ahí. La réplica visible no cambia hasta terminar.
- **Foto fija.** El anfitrión envía la puesta al día desde una foto fija de su catálogo, así que lo que cambie mientras tanto llega en la siguiente.
- **Idempotente.** Recibir una entrada dos veces no cambia nada: se ignora si su `changed_seq` no es mayor que el ya aplicado.
- **Coherente (INV-08).** Aplicar lotes directamente sobre la réplica visible no era suficiente: podía mostrar un archivo cuya carpeta aún no había llegado, o dos archivos con el mismo nombre (DUD-37). Montarla aparte y publicarla de una vez sí lo garantiza.
- **El miembro valida todo lo que recibe** (INV-05, 9.7): nombres, que el árbol no tenga ciclos, que `changed_seq` crezca y no supere el `seq` anunciado, y límites de tamaño. Un anfitrión con fallos o comprometido no puede escribir fuera de sus carpetas en el disco del miembro.
- **Testigo.** El miembro guarda el último punto de control y exige que el siguiente lo extienda: si el `log_id` es mayor, pide al anfitrión la **prueba de extensión**, hecha con resúmenes encadenados del registro (P-3). Si el anfitrión reescribe su pasado, el miembro lo detecta (SEC-13). Como **cada pasada cierra con un punto de `seq = S`** (RP-06), un miembro legítimo siempre tiene un testigo de lo último que publicó.
- **Huella del catálogo** (P-2): el punto de control lleva una huella LtHash de la vista compartida, sin hashes de contenido, que el anfitrión actualiza entrada a entrada. El miembro la calcula sobre su copia aparte antes de publicarla: si no coincide, lo recibido no es lo que el anfitrión firmó y no se publica.
- **Los borrados viajan como lápidas**: una entrada marcada como borrada, con su `changed_seq`. El miembro la retira de la vista y elimina su copia en caché.
- **Sin resurrecciones.** Como la réplica del miembro es solo una vista, un miembro desactualizado no puede "devolver" al anfitrión un archivo borrado. Lo máximo que puede hacer es proponer un cambio sobre una versión antigua, que se resuelve como conflicto.

**La época** cubre el caso en que el catálogo del anfitrión "retrocede" (restauración de una copia de seguridad) o cambia de manos (traspaso o reinstalación, 9.2). Sin ella, un miembro con `last_seq = 500` frente a un anfitrión restaurado en `seq = 430` se saltaría para siempre los cambios 431-500 nuevos.

**Detectar el retroceso (SEC-09).** El anfitrión guarda fuera de `space.sqlite` el mayor `seq` alcanzado por época. Si al abrir el espacio la base está por detrás, cambia de época antes de aceptar conexiones. Y si un miembro presenta un `last_seq` mayor que el del anfitrión **junto con un punto de control firmado por el anfitrión que lo demuestra** (su testigo), la época cambia para todos. Sin ese punto no cambia nada y el intento se anota: un miembro no puede forzar un cambio de época con una cifra inventada (P-7). En ambos casos se avisa de qué cambios se han perdido en el anfitrión; los miembros pueden recuperarlos de su archivo de enviados (8.4). Al cambiar de época, el anfitrión cierra como `epoca_cambiada` las propuestas de la época anterior que esperaban aprobación, para que no se apliquen dos veces al rehacerlas (RP-20).

**Qué significa "pendiente" en esta dirección.** No hay cola: es la diferencia entre el `seq` del anfitrión y el último `ACK` de cada miembro, calculada al momento. Si PC1 añade un archivo con PC2 apagado, no se guarda ninguna tarea; PC2 lo verá al conectar porque su `last_seq` va por detrás.

**Detalles de la réplica y del envío (ESC-12, ESC-13, ESC-14, DUD-34):**

- **Una base por espacio remoto** en el miembro. Una resincronización completa construye un archivo nuevo y lo cambia por el anterior de una vez.
- **La réplica solo guarda entradas activas.** Al llegar una lápida, la fila se borra. La papelera y el historial de un espacio remoto se piden al anfitrión cuando se abren, y por tanto requieren que esté encendido.
- **El empuje es solo un aviso** ("hay novedades, `seq` es X"), agrupado como mucho cada 250 ms. El miembro responde con la misma petición que al conectar. Hay un único camino de código.
- **Lotes** de hasta 1 000 entradas o 256 KB, con confirmación antes del siguiente.
- **Resincronización completa:** el anfitrión vuelca una foto fija a un archivo temporal y envía desde ahí, sin mantener abierta la base. Solo envía entradas activas. Si un miembro atrasado tendría que recibir más de la mitad del catálogo, se usa este camino directamente.

**Cuando el registro del otro equipo no cuadra (`D-68`, que revisa `D-53`).** Si la prueba de extensión muestra que el anfitrión presenta un registro que no continúa el que este equipo vio (una manipulación, pero también una restauración legítima de una copia de seguridad), **la carpeta no se bloquea**:

1. El miembro guarda **como prueba** las dos firmas del anfitrión (el testigo anterior y el punto nuevo) y lo anota en su registro.
2. Publica la réplica recibida (si la huella del catálogo cuadra), toma el punto nuevo como testigo y sigue trabajando. Sus propuestas pendientes siguen su curso; si cambió la época, se rehacen.
3. Muestra en la carpeta un **aviso que no se cierra solo** hasta que el usuario lo mira, con dos acciones: **Ver qué cambió** (desde qué punto dejan de coincidir los dos registros, qué entradas cambiaron o faltan y, si fue un retroceso, qué revisiones se perdieron) y **Dejar de confiar** (revoca al anfitrión, con desbloqueo local). Lo que el miembro envió y ya no está se recupera de su archivo de enviados (8.4).

Lo que cuesta: un anfitrión comprometido puede reescribir lo que el miembro vio y el miembro lo acepta; queda la prueba firmada y el aviso, y la defensa depende de que el usuario lo mire. Si el punto de control está mal firmado o la huella del catálogo no cuadra, no es este caso: es un error y no se publica nada (`PROTOCOLO.md` 6.3).

### 7.3 Propuestas: de los miembros al anfitrión

Un miembro no cambia su réplica por su cuenta. Crea una propuesta, la guarda en su bandeja de salida y la muestra en la interfaz como cambio pendiente superpuesto al catálogo.

**Contenido de una propuesta (SEC-06, DUD-13):**

| Campo | Uso |
|---|---|
| `proto` | `"atmosphere-proposal-v1"`. Impide que una firma de otro tipo de mensaje valga como propuesta. |
| `op_id` | UUID. Con el autor, clave de idempotencia (INV-07). |
| `author_device_id`, `author_counter` | Autor y contador creciente del autor en ese espacio. El anfitrión rechaza contadores ya vistos: una propuesta no se puede repetir. |
| `host_device_id`, `space_id`, `epoch` | **Destino**: anfitrión, espacio y época. Una propuesta firmada para un sitio no vale en otro. |
| `type` | `create`, `put_version`, `move` (renombrar es mover en la misma carpeta), `delete`, `restore`. |
| `file_id` | Entrada afectada. En `create` es provisional: el anfitrión asigna el definitivo y lo devuelve (SEC-17). |
| `target_parent_id`, `target_name` | Destino en `create` y `move`. |
| `base_version_id` | Versión sobre la que trabajó el miembro, con el identificador que asigna el anfitrión. Nunca el hash, porque un archivo puede volver a un contenido anterior (A → B → A). |
| `restore_version_id` | En `restore`: qué versión se recupera. |
| `content_hash`, `size` | Solo si lleva contenido. |
| `on_collision` | Solo para assets: `replace`, `keep_both` o `skip` (6.9). |
| `depends_on` | `op_id` anterior del mismo autor y archivo en la bandeja; profundidad limitada. |
| `created_at` | Informativo; no se usa para ordenar. |
| `signature` | Firma del autor sobre **todos** los campos anteriores, serializados de forma canónica. Los mismos bytes se guardan en el log. |

**Estados en la bandeja de salida:**

```
en cola ──► enviando ──► aplicada (seq N)            → sale de la bandeja
                    ├──► retenida (motivo)           → se reintenta: anfitrión apagado, cuota o disco
                    │                                   llenos, archivo en uso, espacio congelado
                    ├──► pendiente de aprobación     → espera al propietario del anfitrión
                    ├──► conflicto                   → requiere decisión del usuario
                    └──► rechazada (motivo)          → permisos, ruta inválida; el contenido se conserva
```

**Cambio de época (SEC-24, DUD-16).** Una propuesta creada para una época anterior no se rechaza: tras la resincronización, el miembro la **rehace** sobre el catálogo nuevo (busca la entrada por `file_id` o por ruta) conservando su versión base. El anfitrión la resolverá como aplicación o como conflicto. Si la entrada ya no existe, pasa a ser un alta con copia en conflicto.

**Muchas ediciones del mismo archivo sin entregar (DUD-33).** Si un archivo se guarda varias veces mientras el anfitrión está apagado, en la bandeja solo queda la última edición, con la versión base de la primera.

**Entrega:**

1. Al conectar, el miembro primero pone al día su catálogo (7.2) y después envía sus propuestas en orden.
2. Si la propuesta lleva contenido, primero se envía la propuesta firmada; el anfitrión comprueba permisos, cuota y espacio libre, y solo entonces autoriza la subida por bloques a `staging\`, hasta el tamaño exacto anunciado. Verifica el hash completo antes de aplicarla (SEC-15).
3. El anfitrión guarda los `op_id` aplicados con el hash de la propuesta. Si recibe uno repetido (porque se perdió la confirmación), devuelve el mismo resultado sin volver a aplicarlo; si el `op_id` se repite con otro contenido, lo rechaza como identificador reutilizado.
4. Las propuestas encadenadas con `depends_on` se aplican en orden. Si una falla o entra en conflicto, las que dependen de ella se detienen.

**El contenido pendiente vive en el miembro.** Si PC2 modifica un archivo de PC1 con PC1 apagado, el contenido nuevo se queda en el área de preparación de PC2 hasta que PC1 lo recibe y lo confirma. Hasta entonces ese cambio existe solo en PC2 y la interfaz debe decirlo con claridad (`H-06`).

### 7.4 Conflictos

Hay conflicto cuando llega una propuesta cuya `base_version` ya no es la versión actual. Reglas del anfitrión:

| Caso | Resolución |
|---|---|
| `put_version` sobre una versión superada | No se pisa. El contenido propuesto se guarda como **copia en conflicto** junto al original (`informe (conflicto PC2 2026-11-14).md`) y se avisa al autor. Para texto, la interfaz ofrece comparar las tres versiones (base, actual, propuesta). |
| `put_version` sobre un archivo borrado | La modificación gana: el archivo se restaura con el contenido propuesto. |
| `delete` sobre una versión superada | No se borra. Se rechaza con "el archivo cambió desde tu última vista". |
| `rename`/`move` a una ruta ya ocupada | Se rechaza con conflicto de nombre. |
| `rename`/`move` de una versión superada | Se aplica: no afecta al contenido. |
| `create` en una ruta ya ocupada | Texto y binario: copia en conflicto. Assets: lo que indique `on_collision` si el anfitrión está como lo vio el usuario; si no, conservar ambas (6.9). |

Ningún caso descarta contenido (INV-04).

No hay bloqueo de archivos ni aviso de "lo estoy editando": con un solo usuario habitual los conflictos serán raros. Queda como posible mejora (`D-15`, sección 15).

**Modificar un archivo que estaba borrado (DUD-09):** se restaura con el contenido propuesto en su carpeta. Si el nombre ya está ocupado, con nombre de conflicto. Si la carpeta también estaba borrada, se restauran solo las carpetas necesarias para llegar a él. Basta el permiso `escribir`, porque no se recupera contenido antiguo: se conserva contenido nuevo. Si la entrada ya no existe, se trata como un alta.

### 7.5 Contenido bajo demanda

- **Descarga**: el miembro pide una versión concreta por `file_id` y hash. La transferencia va por bloques con hash, es reanudable y solo se da por buena si el hash completo coincide (INV-09).
- **Si el archivo cambia en el anfitrión durante la descarga**, el hash final no coincidirá: el miembro actualiza el catálogo y reintenta con la versión nueva. Las versiones del almacén son inmutables y no tienen este problema.
- **Subida**: igual, en sentido contrario, hacia `staging\`.
- Una optimización posterior es enviar solo los bloques que cambian entre dos versiones. No es necesaria al principio.

### 7.6 Protocolo (`D-42`)

**Transporte: TLS 1.3 sobre TCP, con varios flujos multiplexados en una conexión.**

| Opción | A favor | En contra |
|---|---|---|
| **TLS 1.3 sobre TCP + multiplexación** (elegida) | Es lo más probado y lo más fácil de depurar. El verificador de identidad propio y las claves en el chip se integran directamente con la librería TLS. Los cortafuegos y routers domésticos lo tratan sin sorpresas. | Si se pierde un paquete, todos los flujos de la conexión esperan. En una red local la pérdida es mínima, así que apenas se nota. |
| QUIC | Flujos independientes de verdad; reconexión rápida al cambiar de red. | Va sobre UDP, que algunas redes Wi-Fi y cortafuegos tratan peor. Más piezas nuevas justo en la parte más delicada (identidad y certificados). Sus ventajas pesan en Internet, no en una LAN. |

El protocolo se define sobre "flujos", sin depender del transporte: uno de control (catálogo, avisos, propuestas) y uno por transferencia. Si algún día hiciera falta, QUIC se añade debajo sin cambiar los mensajes.

**Dos conexiones por pareja (`D-61`).** El flujo de control va en una conexión TLS propia, siempre abierta; las transferencias, multiplexadas, en otra que se abre cuando hacen falta. En el set F se midió que, compartiendo conexión, un mensaje de control esperaba ~200 ms detrás de dos transferencias por Wi-Fi. La de datos se asocia a la de control con un token de la sesión, el mismo par y una sola conexión de datos a la vez (P-4, `DATA_OPEN`).

**La identidad no viaja en el saludo TLS (`D-64`).** El certificado TLS es efímero y no identifica a nadie. Dentro del canal, antes de `HELLO`, el que llama demuestra que conoce el secreto de pareja (`AUTH`) y solo entonces los dos se enseñan su identidad firmada (`IDENTIDAD`); las dos pruebas van atadas al valor exportado de esa conexión TLS (9.3).

**Formato.** Cada mensaje es un bloque con longitud por delante, codificado en CBOR. Todo lo que se firma (propuestas, puntos de control, justificantes, avisos de revocación, registros de pares) usa CBOR determinista: los mismos datos dan siempre los mismos bytes, y se guardan los bytes exactos que se firmaron.

**Catálogo de mensajes.** La especificación completa, con los bytes exactos de lo firmado, las máquinas de estado y los errores, está en [PROTOCOLO.md](../PROTOCOLO.md) (v1.1, TT-0.10). Cada mensaje lleva su bandera de capacidad. Resumen:

| Grupo | Mensajes |
|---|---|
| Sesión | `AUTH` e `IDENTIDAD` (`D-64`), `HELLO` (versión, capacidades, roles), `SPACE_STATE` (activo, congelado, no disponible, retirado; permisos y revisión de cambios), `ERROR`, `PING`/`PONG`, `DATA_HELLO` |
| Catálogo | `SYNC_REQUEST`, `SYNC_BATCH`, `CHECKPOINT`, `ACK`, `NOTIFY` (hay novedades), `EPOCH_CHANGED`, `LIST_CHILDREN`/`CHILDREN` |
| Consultas | `HISTORY_QUERY`/`HISTORY`, `TRASH_QUERY`/`TRASH`, `LOG_QUERY`/`LOG_PAGE` (también la prueba de extensión del registro) |
| Propuestas | `PROPOSE`, `PREFLIGHT` (autorización de subida), `OP_RESULT` (también asíncrono, para aprobaciones), `WITHDRAW` (retirar una propuesta) |
| Contenido | `GET_CONTENT`, `PUT_CONTENT`, `CONTENT_BLOCK`, `RESUME`, `CANCEL` |
| Avisos | `NOTICE` (con códigos, sin texto: P-16), `REVOCATION`, `RECEIPT` (justificante) |
| Emparejamiento | Tramas de CPace (sin CBOR), `PAIR_INFO`, `PAIR_DONE` |
| Nodo (fase 6) | `HOST_MOVED`, mensajes de espejo y buzón |

Los avisos se guardan también en la actividad del anfitrión, que el miembro lee al conectar, para no depender de que estuviera conectado en ese momento.
