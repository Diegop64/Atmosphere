# Atmosphere — Especificación del protocolo v1

> Fase 0, set H (TT-0.10). Desarrolla ARQ 7.2, 7.3, 7.5, 7.6 y 9.2 a 9.5 ([arquitectura](ARQUITECTURA.md) v0.11). Escrita con los resultados de TT-0.06 (claves), TT-0.07 (CPace) y TT-0.08 (TLS y flujos). Revisión independiente en [revisiones/REVISION-PROTOCOLO.md](revisiones/REVISION-PROTOCOLO.md).
>
> **Estado:** v1.1, revisada y con **todas las decisiones tomadas** (2026-11-28): `D-64` a `D-68` en `DECISIONES.md`, los puntos P-1 a P-19 del apartado 9 y los 37 hallazgos de la revisión. Lo que cambia ya está en la arquitectura, la interfaz y el esquema v1.2 (set I, TT-0.13).

## 0. Cómo leer este documento

- **Debe** es obligatorio; **puede** es opcional. Lo que no está permitido está prohibido: un programa no envía campos, mensajes ni valores que este documento no defina para la versión y las capacidades acordadas.
- Cada mensaje tiene una ficha (apartado 4) con sus campos numerados. Los números son la clave CBOR del campo, no su posición.
- Lo firmado tiene su propio apartado (5), con la lista exacta de campos. Un programa que no lo cumpla byte a byte no interopera.
- Las máquinas de estado (6) y la tabla de errores (7) dicen qué hace cada lado. Si algo no aparece ahí, el comportamiento por defecto es: **no cambiar nada y anotarlo en el registro del dispositivo**; y, solo si lo recibido es una **petición**, responder `ERROR` con el código que corresponda. **Nunca se responde a un `ERROR`**, y un mensaje unilateral inesperado se ignora (RP-17).
- Las marcas **[añadido]** señalan mensajes o campos que no estaban en ARQ 7.6 y que hacen falta para que el protocolo funcione. Las marcas **[P-n]** remiten a una decisión pendiente del apartado 9.

**Papeles.** En cada espacio hay un **anfitrión** (el equipo que lo guarda) y **miembros** (los demás equipos con permisos). Un mismo equipo es anfitrión de unos espacios y miembro de otros, así que en una misma conexión los dos lados pueden hacer los dos papeles. Cada mensaje sobre un espacio dice cuál (`space_id`) y el papel se deduce de quién lo aloja.

## 1. Convenciones

### 1.1 Tramas

Todo mensaje viaja como **una trama**: 4 bytes con la longitud del cuerpo (entero sin signo, big-endian) seguidos del cuerpo. Es lo que ya hace `net/src/canal.rs` (`enviar_mensaje`, `recibir_mensaje`).

- El receptor **debe** comprobar la longitud **antes** de reservar memoria y rechazar la trama si supera el máximo de esa conexión (1.7). Una trama demasiado larga es un error fatal (`demasiado_grande`, 7): se cierra la conexión.
- Una trama de longitud 0 es un error fatal (`mal_formado`).
- Las tramas del emparejamiento (3.3) no llevan CBOR; todas las demás llevan un **sobre CBOR** (1.4).

### 1.2 CBOR determinista

Todo cuerpo se codifica en **CBOR** (RFC 8949) con la **codificación determinista básica** de su sección 4.2.1:

1. Enteros, longitudes y claves en la forma más corta posible.
2. Solo longitudes definidas (nunca "indefinidas").
3. Las claves de un mapa, ordenadas por sus bytes codificados. Como todas las claves del protocolo son enteros sin signo, eso equivale a **orden numérico ascendente**.
4. Sin claves repetidas.

Además, el protocolo **solo** usa estos tipos CBOR: entero sin signo (tipo mayor 0), cadena de bytes (2), texto UTF-8 (3), lista (4), mapa con claves enteras sin signo (5) y los valores simples `true` y `false`. **No** se usan enteros negativos, etiquetas (tipo 6), números de coma flotante, `null` ni `undefined`. Un campo opcional que no tiene valor **se omite**: no se escribe con `null`.

**Comprobación de lo firmado.** Para todo objeto firmado (1.5), el receptor **debe**: (a) decodificar `signed_bytes` con un decodificador estricto que rechace todo lo anterior; (b) volver a codificar lo decodificado; (c) exigir que el resultado sea **idéntico byte a byte** a `signed_bytes`. Si no lo es, la firma se trata como inválida (`firma`), aunque la verificación criptográfica saliera bien. Así nadie puede presentar los mismos datos con otros bytes.

Para los mensajes no firmados, el emisor **debe** codificar de forma determinista y el receptor **puede** no comprobarlo.

### 1.3 Tipos

| Tipo en las fichas | CBOR | Regla |
|---|---|---|
| `uint` | entero sin signo | Como mucho 2⁶³ − 1 (cabe en un `INTEGER` de SQLite) |
| `ms` | entero sin signo | Milisegundos desde 1970 en UTC. **Nunca** ordena cambios: el orden lo da `seq` |
| `bool` | `true` / `false` | |
| `uuid` | bytes, exactamente 16 | UUID versión 7 (`space_id`, `epoch`, `file_id`, `op_id`, `transfer_id`, `aviso_id`) |
| `dev` | bytes, exactamente 32 | ID de equipo: SHA-256 de su clave pública de identidad sin comprimir (`04 ‖ X ‖ Y`, 65 bytes) |
| `pub` | bytes, exactamente 65 | Clave pública P-256 sin comprimir (`04 ‖ X ‖ Y`) |
| `h32` | bytes, exactamente 32 | Hash: BLAKE3 para contenido, SHA-256 para lo demás (lo dice cada campo) |
| `txt` | texto | UTF-8 válido. Los nombres de archivo y carpeta siguen 1.8 |
| `enum` | entero sin signo | Solo los valores de la tabla del campo; otro valor es `mal_formado` |
| `tramos` | lista de pares `[desde, hasta]` | Intervalos semiabiertos de índices de tramo (4.5): ordenados, sin solaparse, `desde < hasta` |
| `Firmado` | lista de 2 elementos | `[signed_bytes (bytes), firma (bytes)]` (1.5) |
| `[T]` | lista | Lista de elementos de tipo T |

Un campo con un tipo distinto del de su ficha, o una longitud fuera de rango, es `mal_formado`.

### 1.4 Sobre de los mensajes

Todo mensaje (salvo las tramas CPace del emparejamiento) es un mapa CBOR:

| Clave | Nombre | Tipo | Regla |
|---|---|---|---|
| 0 | `tipo` | `uint` | Número del mensaje (tabla de 4.0). Obligatorio |
| 1 | `req` | `uint` | Número de petición. Lo elige quien pide; la respuesta lo copia. Ausente en los mensajes que no son petición ni respuesta |
| 2 | `cuerpo` | mapa | Los campos de la ficha. Obligatorio (vacío si la ficha no tiene campos) |

- `req` empieza en 1 y crece en cada petición que envía un lado por esa conexión. Los dos lados llevan su cuenta por separado: el `req` 5 del cliente y el `req` 5 del servidor son peticiones distintas. Una respuesta se asocia a la petición por `req` **y** por el tipo esperado (o `ERROR`).
- Una respuesta con un `req` que no corresponde a ninguna petición pendiente (por ejemplo, una que llega tarde, después de los 60 s) se descarta y se anota. **No** es un error de protocolo.
- Una petición sigue pendiente hasta su respuesta final o un `ERROR`. Las que tienen varias respuestas (`SYNC_REQUEST`: lotes, `CHECKPOINT`) siguen pendientes hasta la última, y el plazo de 60 s vuelve a empezar con cada respuesta. Cuentan para el límite de 32 mientras están pendientes.
- Quien **aborta una petición suya** (por ejemplo, el miembro que rechaza un lote) envía `ERROR` **sin** `req` y con el `space_id`, `op_id` o `transfer_id` que corresponda: su `req` es de su propia numeración y el otro lado no lo reconocería (RP-17).
- Claves desconocidas en el sobre o en el cuerpo de un mensaje **no firmado**: el receptor las ignora. En `signed_bytes`, una clave desconocida invalida la firma (`firma`).

### 1.5 Objetos firmados

Un objeto firmado se transmite y se guarda como `Firmado = [signed_bytes, firma]`:

- `signed_bytes` es un mapa CBOR determinista cuya clave 0 es el **texto de dominio** del tipo de objeto (tabla siguiente). Un verificador **debe** comprobar primero que la clave 0 tiene exactamente el texto esperado: así una firma de un tipo no vale como otro.
- `firma` es ECDSA P-256 con SHA-256 sobre `signed_bytes` (el firmante calcula el SHA-256; en macOS CryptoKit lo hace por dentro, `D-63`), codificada como `r ‖ s`, 64 bytes, cada uno big-endian de 32 bytes.
- **`s` bajo [P-13].** El firmante **debe** normalizar la firma: si `s > n/2` (n, el orden de P-256), la sustituye por `n − s`. El verificador **debe** rechazar una firma con `s > n/2`. Así cada firma tiene una sola forma válida.
- La excepción son los registros que firma la clave de administración (5.6 y 5.7): en Windows es RSA-2048 PKCS #1 v1.5 con SHA-256 (256 bytes, `D-60`). Solo los comprueba el propio equipo; el campo `alg` dice cuál es.
- Se guardan **siempre** los `signed_bytes` recibidos y la firma, tal cual. Nunca se reconstruyen (MODELO-DATOS, convenciones).

| Texto de dominio (clave 0) | Objeto | Lo firma | Lo comprueba | Apartado |
|---|---|---|---|---|
| `atmosphere-opkey-v1` | Certificado de clave de operación | Identidad | Cualquier par | 5.1 |
| `atmosphere-proposal-v1` | Propuesta | Operación | Anfitrión (y quien audite) | 5.2 |
| `atmosphere-checkpoint-v1` | Punto de control del espacio | Identidad del anfitrión | Miembros | 5.3 |
| `atmosphere-receipt-v1` | Justificante | Operación [P-1] | La otra parte | 5.4 |
| `atmosphere-revocation-v1` | Aviso de revocación | Identidad del emisor | Pares del emisor | 5.5 |
| `atmosphere-peer-v1` | Registro de par | Administración | El propio equipo | 5.6 |
| `atmosphere-member-v1` | Registro de miembro | Administración | El propio equipo | 5.7 |
| `atmosphere-device-checkpoint-v1` | Punto de control del registro del dispositivo | Identidad | El propio equipo | 5.8 |
| `atmosphere-session-v1` | Prueba de identidad de una conexión **[añadido]** [P-17] | Clave del certificado de conexión (memoria, 24 h) | El otro extremo | 2.2.1 |

La clave de identidad firma además los certificados X.509 de conexión (2.2.1), que en DER empiezan por el byte `0x30`; un `signed_bytes` es un mapa CBOR y empieza por `0xA0`-`0xBF`. No se pueden confundir.

### 1.6 Hashes y etiquetas

| Uso | Cálculo |
|---|---|
| ID de equipo | `SHA-256(pub)` |
| Hash de un objeto firmado (`hash_propuesta`, `hash_punto`…) | `SHA-256(signed_bytes)`. La firma **no** entra: el hash no depende de ella |
| Contenido de archivo | BLAKE3 de 32 bytes del contenido completo (único algoritmo en la v1; `hash_algo` de MODELO-DATOS vale siempre `blake3`) |
| Cadena del registro | 5.3.1 |
| Huella del catálogo | 5.3.2 |
| Etiquetas de descubrimiento | 2.1 |

Toda concatenación (`‖`) es de cadenas de bytes de longitud fija o con la longitud indicada; los textos de dominio se escriben en ASCII sin terminador.

### 1.7 Límites

| Límite | Valor | Si se supera |
|---|---|---|
| Trama en la conexión de control | 1 MiB (1 048 576 bytes) | `demasiado_grande`, se cierra la conexión |
| Trama en la conexión de datos | 1 MiB + 4 KiB | Igual |
| Trama del emparejamiento | 1 + 32 + 64 bytes (CPace) o 64 KiB (`IDENTIDAD`, `PAIR_INFO`, `PAIR_DONE`) | Igual |
| Tramo de contenido | 1 MiB exacto; el último, lo que quede | `mal_formado` |
| Lote de catálogo | 1 000 entradas o 256 KiB de entradas codificadas, lo primero que se alcance (ARQ 7.2) | El miembro corta la sesión de sincronización (`mal_formado`) |
| Peticiones sin responder, por lado y conexión | 32 | `limite` |
| Propuestas sin resolver en vuelo, por miembro y espacio | 32 | `limite` |
| Profundidad de `depende_de` | 32 eslabones | La propuesta se rechaza en el miembro antes de firmarla |
| Entradas de una réplica | 5 000 000 | El miembro corta y marca el espacio con error |
| Resúmenes por página de `LOG_PAGE` | 30 000 | `mal_formado` |
| Elementos de un justificante de descargas | 1 000 | Se parte en varios |
| Nombre | 255 caracteres; ruta relativa al espacio, 200 (ARQ 9.7) | La entrada o la propuesta se rechaza |
| Saludo TLS | 5 s (TT-0.08) | Se corta la conexión |
| Del saludo TLS a `AUTH` (2.2.1), y de ahí al `HELLO` | 10 s cada tramo | Se corta la conexión |
| Respuesta a una petición | 60 s | La petición falla; la conexión sigue |
| Conexión de control sin tráfico | `PING` a los 30 s; cierre a los 90 s sin nada recibido | Se cierra y se reconecta |
| Conexiones sin autenticar a la vez | 8 en total, 2 por dirección IP | Las nuevas se cierran sin responder |

### 1.8 Nombres (ARQ 9.7, D-14, INV-11) — RP-12

Los dos lados aplican **exactamente** esta regla, en el anfitrión al aceptar una propuesta y en el miembro al recibir el catálogo. Un nombre es válido si, después de pasarlo a NFC:

1. No está vacío y no es `.` ni `..`. (La raíz del espacio se llama `""` y es la única excepción.)
2. Mide como mucho **255 valores escalares Unicode** (lo que en Rust cuenta `chars().count()`; no grafemas ni unidades UTF-16).
3. No contiene `/ \ : * ? " < > |` ni ningún valor escalar de las categorías generales **Cc** (control), **Cf** (formato: invisibles y de dirección de texto), **Zl**, **Zp**, **Co** (uso privado) ni **Cn** (sin asignar), según **Unicode 15.1**.
4. No termina en punto ni en espacio.
5. Su parte anterior al primer punto, sin distinguir mayúsculas, no es `CON`, `PRN`, `AUX`, `NUL`, `COM0`-`COM9`, `LPT0`-`LPT9` (con o sin extensión: `aux.txt` tampoco vale).
6. No tiene forma de nombre corto de Windows: una base de 1 a 8 caracteres que termina en `~` seguido de uno o más dígitos, con extensión opcional de 1 a 3 caracteres (`ARCHIV~1.TXT`, `ABC~12`).

**Ruta:** los nombres desde la raíz (sin incluirla) unidos con `/`; mide como mucho **200** valores escalares contados igual.

**`name_key`** (para que no haya dos nombres iguales en una carpeta): NFC, después plegado de mayúsculas completo de Unicode 15.1 (`CaseFolding.txt`, estados C y F), después NFC otra vez. Ejemplos: `Informe FINAL.docx` → `informe final.docx`; `Straße.MD` → `strasse.md`; `Cafe\u0301` (e + acento suelto) → `café` (una sola letra `é`). [P-14]

Un nombre que no cumple la regla no se comparte (el anfitrión lo marca `shareable = 0`) ni se acepta en una propuesta (`nombre_invalido`).

### 1.9 Permisos (ARQ 9.4) — RP-11

Máscara de 7 bits (MODELO-DATOS); los bits 7 y siguientes deben ser 0 (si no, `mal_formado`).

| Bit | Valor | Nombre | Qué permite en este protocolo |
|---|---|---|---|
| 0 | 1 | `ver` | Recibir el catálogo (`SYNC_*`, `NOTIFY`, `LIST_CHILDREN`), `LOG_QUERY` modos 2 y 3. Sin `content_hash` |
| 1 | 2 | `leer` | `content_hash` en el catálogo, `GET_CONTENT`, `RESUME`, `HISTORY_QUERY` |
| 2 | 4 | `escribir` | Propuestas `create` y `put_version` |
| 3 | 8 | `organizar` | Propuestas `move` |
| 4 | 16 | `borrar` | Propuestas `delete` |
| 5 | 32 | `restaurar` | Propuestas `restore`; `TRASH_QUERY` |
| 6 | 64 | `auditar` | `LOG_QUERY` modo 1 |

**Implicaciones [P-19]:** todo permiso exige `ver` (un registro de miembro con algún bit y sin el bit 0 es inválido); `auditar` exige `leer`, porque el registro completo contiene propuestas firmadas con hashes de contenido que no se pueden recortar (SEC-25). Qué combinación exige cada efecto concreto (por ejemplo, sustituir un asset exige `escribir` y `borrar`) es la matriz de ARQ 9.4, que el anfitrión aplica en el paso 16 de 6.5.2.

**Perfiles (`D-66`).** El anfitrión no muestra casillas sino perfiles, por equipo y por carpeta. Cambiar de perfil firma un registro de miembro nuevo (5.7) y llega al miembro con `SPACE_STATE`; se aplica al momento, porque el anfitrión comprueba los permisos en cada operación.

| Perfil | Qué puede hacer el otro equipo | Máscara |
|---|---|---|
| Solo ver | Ver nombres, tamaños y fechas; no puede abrir nada | 1 (`ver`) |
| **Leer y descargar** (por defecto) | Además, abrir, descargar y ver versiones anteriores | 3 (+ `leer`) |
| Añadir y modificar | Además, crear archivos y carpetas y modificar los que hay. Añadir y modificar son el mismo permiso (`escribir`) | 7 (+ `escribir`) |
| Editar | Además, renombrar y mover | 15 (+ `organizar`) |
| Control total | Además, mandar a la papelera y restaurar | 63 (+ `borrar`, `restaurar`) |

`auditar` (ver el registro completo) es una casilla aparte, desactivada por defecto, que solo se puede marcar con un perfil que incluya `leer`. En "Avanzado" se pueden ver y cambiar los bits sueltos; si la combinación no es la de ningún perfil, se muestra como "Personalizado".

**Revisión de cambios (`D-66`).** Además del perfil, cada miembro tiene un interruptor con dos valores: **automática** (por defecto: sus propuestas se aplican sin esperar, salvo lo protegido) o **revisar antes de aplicar** (toda propuesta suya que cambie algo queda pendiente de aprobación del propietario, paso 17 de 6.5.2). Se guarda firmado en el registro de miembro (5.7, clave 11) y el miembro lo conoce por `SPACE_STATE` (clave 8), para que su interfaz diga "tus cambios esperan aprobación". Sigue existiendo la marca de **protegido** por archivo o carpeta, que pide aprobación sea cual sea el interruptor, y la **congelación** del espacio, que lo deja en solo lectura para todos.

## 2. Conexiones y sesión

### 2.1 Descubrimiento (ARQ 9.3, SEC-20, `D-37`, `D-52`)

Solo en redes marcadas como "casa" (`home_networks`). En cualquier otra red el equipo no anuncia nada ni escucha.

**Anuncio normal**, por mDNS, servicio `_atmosphere._tcp.local`:

- Nombre de instancia: 16 caracteres hexadecimales aleatorios, nuevos cada hora (`hora = ⌊ms / 3 600 000⌋`) y al cambiar de red.
- Registro TXT: `v=1` y las etiquetas de todos sus pares activos, cada una de 8 bytes en hexadecimal **en minúsculas**, en **orden aleatorio**, repartidas en las claves `t0=`, `t1=`, `t2=`… con como mucho 14 etiquetas separadas por comas en cada una (cada cadena TXT mide como mucho 255 bytes, RP-28).
- Etiqueta para el par P: los 8 primeros bytes de `HMAC-SHA-256(secreto de pareja con P, "atmosphere-mdns-v1" ‖ hora (8 bytes, big-endian) ‖ nombre de instancia (ASCII, hexadecimal en minúsculas))`.
- Quien escucha calcula, para cada par suyo, la etiqueta de la hora anterior, la actual y la siguiente (por la diferencia de relojes, RP-31), y compara como bytes, y busca coincidencias. Un desconocido solo ve un nombre aleatorio y unas etiquetas que cambian cada hora. Revela el **número** de pares (residual, 8.1).

**Anuncio de emparejamiento** (`D-52`): solo durante la ventana de 5 minutos, servicio `_atmosphere-pair._tcp.local`, nombre de instancia aleatorio, TXT `v=1` y nada más. Publica un **puerto propio**, distinto del normal: ese oyente solo aplica la política de emparejamiento, y el oyente normal nunca la aplica (así un par conocido que se conecta durante la ventana no gasta el código). La pantalla muestra la dirección y el puerto junto al código.

**Dirección a mano** (H-16): siempre se puede escribir dirección y puerto. Lo que autentica es TLS, no cómo se encontró la dirección.

### 2.2 TLS (ARQ 9.3, SEC-10, TT-0.08) — cambiado por RP-01 (`D-64`)

**Por qué cambia respecto al set F.** En TLS 1.3 el servidor envía su certificado en el primer vuelo, **antes** de saber quién es el cliente. Con la cadena de identidad dentro del saludo (como en TT-0.08), cualquier aparato de la red que abra una conexión al puerto recibiría la clave de identidad del equipo, y con ella su ID fijo: podría reconocerlo a lo largo del tiempo aunque el anuncio mDNS cambie cada hora (revisión, RP-01). Por eso el saludo TLS ya no lleva identidad: la identidad se muestra **dentro** del canal y solo a quien demuestra antes que es un par (2.2.1).

| Elemento | Valor |
|---|---|
| Versión | Solo TLS 1.3 |
| Cifrado / grupo / firma | `TLS_AES_128_GCM_SHA256` / X25519 / `ecdsa_secp256r1_sha256`. Ni se ofrece ni se acepta otra cosa |
| Certificado del servidor | **Efímero**: clave P-256 nueva en cada conexión, autofirmado, CN `atmosphere`, sin más datos. El cliente lo acepta sin más comprobación: no identifica a nadie |
| Certificado del cliente | Ninguno |
| SNI / ALPN | Ninguno |
| Reanudación / datos tempranos | No |
| Valores exportados | `EXPORTER-atmosphere-auth-v1` (32 bytes, sin contexto) en toda conexión; además `EXPORTER-atmosphere-pair-v1` (32 bytes, sin contexto) en la de emparejamiento |

Lo que se conserva de TT-0.08: el conjunto único de algoritmos, sin reanudación, sin SNI ni ALPN, saludo limitado a 5 s, y la **cadena de identidad** `[certificado de conexión, certificado de identidad]`, que ahora viaja en el mensaje `IDENTIDAD`:

| Certificado | Contenido |
|---|---|
| De identidad | X.509 DER, P-256, autofirmado por la clave de identidad, CN `atmosphere-identidad`. Solo transporta la clave pública; el ID es `SHA-256` de esa clave (65 bytes sin comprimir) |
| De conexión | X.509 DER, clave P-256 en memoria, CN `atmosphere-conexion`, firmado por la identidad, válido como mucho 24 h + 10 min (10 min de margen hacia atrás) |

Una cadena es **válida** si: tiene exactamente esos dos certificados en ese orden; los dos son P-256; el de identidad está autofirmado; el de conexión lo firmó la clave del de identidad; y el de conexión está en fecha (con 10 min de margen) y no dura más de lo dicho.

#### 2.2.1 Autenticación dentro del canal: `AUTH` e `IDENTIDAD` **[añadido]**

En toda conexión normal (de control y de datos), justo después del saludo TLS y antes de cualquier otro mensaje:

1. **El cliente envía `AUTH`** (tipo 6) en menos de 10 s: `1` `etiqueta` = `HMAC-SHA-256(secreto de pareja con el servidor, "atmosphere-auth-v1 cliente" ‖ exportado)`, donde `exportado` son los 32 bytes de `EXPORTER-atmosphere-auth-v1`. El cliente sabe con quién quiere hablar: lo encontró por su etiqueta mDNS o por su dirección guardada.
2. **El servidor** calcula la etiqueta esperada con el secreto de cada par **activo** (no suspendido ni revocado, 6.7) y la compara en tiempo constante. Si ninguna coincide, **cierra sin enviar nada** y cuenta el intento contra el límite por IP (1.7). Un desconocido solo ha visto un certificado efímero.
3. Si coincide la del par P, **el servidor responde `AUTH`** con `etiqueta` = `HMAC-SHA-256(secreto, "atmosphere-auth-v1 servidor" ‖ exportado)`. El cliente la comprueba; si no cuadra, cierra.
4. **El cliente envía `IDENTIDAD`** (tipo 7); el servidor la comprueba y, si vale, **envía la suya**; el cliente la comprueba.

`IDENTIDAD`: `1` `cadena` (lista de 2 cadenas de bytes: certificado de conexión y de identidad, DER), `2` `sesion` (`Firmado` con la clave del **certificado de conexión**):

| Clave | Campo | Tipo | Notas |
|---|---|---|---|
| 0 | `proto` | `txt` | `"atmosphere-session-v1"` |
| 1 | `equipo` | `dev` | ID de quien firma |
| 2 | `exportado` | bytes, 32 | El `EXPORTER-atmosphere-auth-v1` de **esta** conexión |
| 3 | `papel` | `enum` | 1 = cliente, 2 = servidor |

**Se acepta** si: la cadena es válida; `equipo` es el SHA-256 de la clave del certificado de identidad; en una conexión normal, `equipo` es **el par P** cuyo secreto coincidió (y sigue activo, con registro de par válido, 5.6); `exportado` es el propio; `papel` es el del otro lado; la firma vale con la clave del certificado de conexión y tiene `s` bajo. Si no, `ERROR` `protocolo` y cierre. Si lo único que falla son las fechas del certificado de conexión, además se muestra "el reloj de este equipo o del otro está desajustado" (RP-37), porque con más de 10 min de diferencia no se llega a `HELLO`, que es donde se avisaría de un desfase menor.

**Por qué las dos pruebas.** El secreto de pareja esconde la identidad a los desconocidos; la firma ata la conexión a la clave de identidad, que no sale del chip (robar el secreto de pareja no basta para hacerse pasar por el equipo). Atar las dos al valor exportado impide reenviarlas a otra conexión. El chip sigue firmando una vez al día (el certificado de conexión), no en cada conexión.

**Conexión de emparejamiento** (3): no hay secreto de pareja todavía, así que no hay `AUTH`. Tras el saludo TLS, B (cliente) envía `IDENTIDAD` y A responde con la suya, con las mismas comprobaciones salvo la de "ser el par P" (A no conoce a B). Durante la ventana de 5 minutos, A muestra su identidad a quien se conecte al puerto de emparejamiento: es el precio de una ventana abierta, y solo dura eso (8.1).

**Un par suspendido o revocado** no supera el paso 2 (su secreto no se prueba): no recibe nada, igual que un desconocido [P-8].

### 2.3 Dos conexiones por pareja (`D-61`)

| | Conexión de control | Conexión de datos |
|---|---|---|
| Qué lleva | Todos los mensajes salvo los de contenido | `DATA_HELLO`, `GET_CONTENT`, `RESUME`, `PUT_CONTENT`, `CONTENT_BLOCK` |
| Flujos | Uno: la propia conexión TLS, sin multiplexor | Yamux (como en TT-0.08): un flujo para `DATA_HELLO` y uno por transferencia |
| Cuándo | Siempre abierta mientras los dos equipos se ven | Se abre cuando hay algo que transferir. La cierra por inactividad **quien la abrió**, tras 60 s sin transferencias; el otro lado, solo tras 120 s (RP-22). Yamux con `ping` cada 30 s |
| Quién la abre | Cualquiera de los dos | **El mismo lado que abrió la de control** (el cliente TLS de la de control). Si es el otro lado quien necesita transferir, se lo pide con `DATA_OPEN` (RP-02) |

**Una conexión de control por pareja.** Si dos equipos se conectan a la vez, o aparece una segunda conexión de control con el mismo par:
- Si las dos tienen al mismo equipo como cliente, se queda **la más nueva** y la antigua se cierra.
- Si tienen clientes distintos, se queda la que tiene como cliente al equipo de **ID menor** (comparando los 32 bytes) y se cierra la otra sin enviar nada [P-10].
Los dos lados aplican la misma regla y llegan al mismo resultado sin hablarlo.

**Cómo se asocia la de datos a la de control [P-4].** El servidor de la conexión de control envía en su `HELLO` un `token_datos` de 32 bytes aleatorios. Para abrir la de datos, el cliente hace el saludo TLS y `AUTH` + `IDENTIDAD` (2.2.1) y, en el primer flujo, envía `DATA_HELLO` con ese token. El servidor la acepta solo si: el par de la conexión de datos es el **mismo** que el de la de control; el token es el de la sesión de control **viva**; Si ya había otra conexión de datos de esa sesión, la nueva **la sustituye** y la anterior se cierra (la más nueva gana, como en la de control; RP-22). Si no se cumple lo anterior, responde `ERROR` (`protocolo`) y cierra. No se abren más flujos hasta completar `DATA_HELLO`. En cada flujo, la petición lleva `req` = 1; `GET_CONTENT` y `RESUME` cuentan como respondidas con el primer `CONTENT_BLOCK` o el fin del flujo, y el plazo de 60 s se aplica entre bloques. Si la conexión de control se cierra, el servidor cierra la de datos: sin control no hay quien cancele (`D-61`).

**Cuando el servidor de control necesita transferir** (por ejemplo, es miembro de un espacio que aloja el cliente y quiere descargar) y no hay conexión de datos, envía `DATA_OPEN` (tipo 46) por la de control. El cliente **debe** abrir la de datos y completar `DATA_HELLO` en menos de 10 s. Mientras tanto, el servidor espera; si pasan 10 s, reintenta como mucho dos veces y después marca sus transferencias `en_pausa`.

### 2.4 Inicio de sesión: `HELLO`

1. Tras el saludo TLS y `AUTH` + `IDENTIDAD` (2.2.1), el cliente envía `HELLO` (petición) en menos de 10 s.
2. El servidor responde `HELLO` con el mismo `req`, o `ERROR` (`version` o `capacidad`) y cierra.
3. Versión acordada: la mayor que estén en los dos rangos `[min, max]`. Si no hay ninguna, `ERROR` `version`, cierre y aviso visible ("el otro equipo tiene una versión de Atmosphere demasiado antigua o demasiado nueva"). La versión mínima aceptada es configurable (ARQ 9.3). Esta especificación es la versión **1**.
4. Capacidades: cada lado envía la lista de las que admite. Se usan las que estén en las dos. En la versión 1 son **obligatorias** las 1 a 6; si falta alguna, `ERROR` `capacidad` y cierre. Las capacidades desconocidas se ignoran.
5. Antes de completar el `HELLO`, cualquier mensaje que no sea `AUTH` o `IDENTIDAD` en su orden (2.2.1) es `ERROR` `protocolo` y cierre (salvo antes de que el servidor haya reconocido la etiqueta de `AUTH`: entonces cierra sin enviar nada).
6. Después, cada lado envía un `SPACE_STATE` por cada espacio que aloja y del que el otro es miembro (o lo fue y ha dejado de serlo: estado `retirado`), y los `REVOCATION` que haya emitido él y los que tenga guardados de emisores que sean pares suyos, salvo al revocado y salvo los de más de 30 días (6.7, RP-34). A continuación, como miembro, envía `SYNC_REQUEST` por cada espacio activo y reenvía las propuestas pendientes (6.5).

**Capacidades de la versión 1:**

| Nº | Nombre | Mensajes | En la v1 |
|---|---|---|---|
| 1 | `sesion` | `HELLO`, `SPACE_STATE`, `ERROR`, `PING`, `PONG`, `AUTH`, `IDENTIDAD` | Obligatoria |
| 2 | `catalogo` | `SYNC_REQUEST`, `SYNC_BATCH`, `CHECKPOINT`, `ACK`, `NOTIFY`, `EPOCH_CHANGED` | Obligatoria |
| 3 | `consultas` | `HISTORY_QUERY`, `HISTORY`, `TRASH_QUERY`, `TRASH`, `LOG_QUERY`, `LOG_PAGE` | Obligatoria |
| 4 | `propuestas` | `PROPOSE`, `PREFLIGHT`, `OP_RESULT`, `WITHDRAW` | Obligatoria |
| 5 | `contenido` | `DATA_HELLO`, `DATA_OPEN`, `GET_CONTENT`, `RESUME`, `PUT_CONTENT`, `CONTENT_BLOCK`, `CANCEL` | Obligatoria |
| 6 | `avisos` | `NOTICE`, `REVOCATION`, `RECEIPT` | Obligatoria |
| 7 | `perezosa` | `LIST_CHILDREN`, `CHILDREN` y el campo `perezosa` de `SYNC_REQUEST` | Opcional (iPhone, fase 7) |
| 8 | `nodo` | `HOST_MOVED` y los de espejo y buzón | Opcional (fase 6) |

Un mensaje de una capacidad no acordada se responde con `ERROR` `capacidad` (si es petición) o se ignora y se anota (si no lo es). Una capacidad nueva **solo** puede añadir mensajes o campos opcionales; cambiar el significado de algo existente exige subir la versión.

## 3. Emparejamiento (ARQ 9.2, SEC-03, TT-0.07)

### 3.1 Papeles, conexión y entradas

- **A** muestra el código (respondedor de CPace; servidor TLS, en el puerto de emparejamiento de 2.1). **B** lo teclea (iniciador; cliente TLS).
- **La conexión de emparejamiento** (como en `net/src/emparejamiento.rs`): saludo TLS (2.2); Yamux encima; **B abre un único flujo** y por él va todo lo demás. Primero, `IDENTIDAD` de B y de A (2.2.1, sin `AUTH`); después, las tramas CPace (3.3); después, `PAIR_INFO` y `PAIR_DONE` (3.4).
- **CPace:** `draft-irtf-cfrg-cpace-21` (abril de 2026), variante **CPACE-RISTR255-SHA512**, modo iniciador-respondedor (secciones 3.2 y 8.3 del borrador), con `DSI = "CPaceRistretto255"`, `lv_cat`, cálculo del generador (`generator_string`, 8.1), transcripción y `ISK` exactamente como ese borrador. La implementación (`net/src/cpace.rs`) coincide byte a byte con sus vectores del apéndice B.3, que son también los vectores de prueba de esta especificación. Otra versión del borrador **no** interopera: cambiar de versión es cambiar la versión del protocolo (RP-03).

| Entrada de CPace | Valor |
|---|---|
| Contraseña (PRS) | Los 8 dígitos del código, en ASCII (`"01234567"`) |
| CI | `lv_cat("atmosphere-pair-v1", ID de B, ID de A)` (el que teclea primero) |
| sid | Los 32 bytes de `EXPORTER-atmosphere-pair-v1` de esta conexión TLS (2.2) |
| ADa, ADb | Vacíos |

Los ID son los de las `IDENTIDAD` que cada lado presentó y firmó sobre el valor exportado de esta conexión (2.2.1), no lo que diga ningún otro mensaje.

### 3.2 Ventana y código

- A abre la ventana con desbloqueo local: 5 minutos, **una sesión a la vez**, código de 8 dígitos uniforme del generador del sistema.
- **Cualquier fallo quema el código**: `IDENTIDAD` inválida, confirmación que no cuadra, mensaje mal formado, tiempo agotado (60 s por mensaje) o conexión cortada después del saludo TLS. Se genera otro y se muestra. Con **3 quemados**, la ventana se cierra.
- Una conexión que no completa el saludo TLS no gasta el código.
- Un intento con el propio equipo (`ID de A = ID de B`) se aborta y quema el código.
- Mientras hay una sesión en curso, otras conexiones al puerto de emparejamiento se cierran tras el saludo TLS sin respuesta.

### 3.3 Tramas CPace (sin CBOR)

Sobre el flujo de 3.1, cada trama con su longitud delante (1.1):

| Trama | Contenido | Longitud | Sentido |
|---|---|---|---|
| `1 ‖ Ya` | Tipo 1 y el elemento de B (Ristretto255 codificado) | 33 | B → A |
| `2 ‖ Yb ‖ Tb` | Tipo 2, elemento de A y su confirmación | 1 + 32 + 64 | A → B |
| `3 ‖ Ta` | Tipo 3 y la confirmación de B | 65 | B → A |
| `4` | Hecho | 1 | A → B |
| `9` | Aborto | 1 | Cualquiera, **solo antes de `4`** |

Confirmación (borrador, 9.4): `mac_key = SHA-512("CPaceMac" ‖ sid ‖ ISK)`, `Ta = HMAC-SHA-512(mac_key, lv_cat(Ya, ADa))`, `Tb = HMAC-SHA-512(mac_key, lv_cat(Yb, ADb))`, comprobadas en tiempo constante. Un elemento inválido o una confirmación que no cuadra: el que lo detecta envía `9` y **los dos** fallan. Después de `4`, las tramas son CBOR (3.4) y abortar es cerrar la conexión.

**Secreto de pareja:** `HKDF-SHA-256(sal = valor exportado de EXPORTER-atmosphere-pair-v1, IKM = ISK, info = "atmosphere-pair-v1" ‖ " secreto de pareja")`, 32 bytes. Huella para comparar a ojo: 8 bytes de `SHA-256("atmosphere-huella-pareja" ‖ secreto)`, como `ABCD-EF01-2345-6789`.

### 3.4 Tras CPace: alias y registro

Con `4` recibido (B) o enviado (A), el canal queda autenticado: los dos saben que el otro conoce el código **y** está en esta misma conexión. Desde aquí, sobre el mismo flujo y con sobre CBOR:

1. Cada lado envía `PAIR_INFO` **[añadido]** (tipo 70): `1` nombre sugerido (`txt`, ≤ 64 caracteres, solo una sugerencia), `2` versiones `[min, max]`, `3` capacidades.
2. Cada lado muestra al usuario la huella del secreto, la huella corta del ID del otro y el nombre sugerido. El usuario escribe un **alias local** y confirma con desbloqueo local. El equipo firma el registro de par (5.6) con la clave de administración (Windows Hello o Touch ID) y **lo guarda en memoria, todavía no en `device.sqlite`**.
3. Cada lado envía `PAIR_DONE` **[añadido]** (tipo 71): `1` `bool` (`true` = confirmado; `false` = el usuario canceló). Cada usuario confirma a su ritmo: un `PAIR_DONE true` puede llegar antes de que el propio usuario haya confirmado, y se anota (RP-04).
4. Cuando un equipo **ha enviado** su `PAIR_DONE true` **y ha recibido** el del otro, guarda el registro y el secreto de pareja y cierra la conexión. Con `false`, tiempo agotado (5 min desde `4`) o conexión cortada antes de tener las dos cosas, descarta lo que tenía en memoria.

Si la conexión se corta justo después de que uno guarde y antes de que el otro reciba `PAIR_DONE`, el emparejamiento queda **a medias**: un lado conoce al otro y el otro no. Al intentar conectar, el primero no supera `AUTH` (el otro no tiene su secreto) y muestra "el otro equipo no te reconoce; empareja de nuevo o quítalo" (aviso nuevo, se define en la fase 2). No da acceso a nada: emparejar no concede permisos.

### 3.5 Máquinas de estados del emparejamiento

En las dos tablas, `otro_ok` es una marca que empieza en falso.

**A (muestra):**

| Estado | Evento | Acción | Siguiente |
|---|---|---|---|
| `cerrada` | El usuario pulsa "emparejar" y se desbloquea | Genera código, anuncia (2.1), escucha en el puerto de emparejamiento | `esperando` |
| `esperando` | Saludo TLS completo | Exporta los dos valores (2.2) | `identificando` |
| `esperando` | Saludo fallido o mudo (5 s) | Nada (no quema) | `esperando` |
| `identificando` | `IDENTIDAD` de B válida | Envía la suya | `cpace` |
| `cpace` | `1‖Ya` válido | Responde `2‖Yb‖Tb` | `confirmando` |
| `confirmando` | `3‖Ta` correcto | Envía `4` | `alias` |
| `identificando`, `cpace` o `confirmando` | `9`, inválido, 60 s, corte | Envía `9` si puede (no en `identificando`); **quema** | `esperando` o `cerrada` (3 quemados) |
| `alias` | `PAIR_DONE true` | `otro_ok` = verdadero | `alias` |
| `alias` | `PAIR_INFO` | Lo muestra | `alias` |
| `alias` | El usuario confirma el alias | Firma el registro en memoria; envía `PAIR_DONE true`. Si `otro_ok`, guarda y cierra | `cerrada` (emparejado) si `otro_ok`; si no, `cerrando` |
| `alias` | El usuario cancela | Envía `PAIR_DONE false` | `cerrada` |
| `cerrando` | `PAIR_DONE true` | Guarda registro y secreto; cierra | `cerrada` (emparejado) |
| `alias` o `cerrando` | `PAIR_DONE false`, 5 min desde `4`, corte | Descarta | `cerrada` |
| `esperando` | Pasan 5 min desde que se abrió la ventana | Deja de anunciar y escuchar | `cerrada` |

**B (teclea):**

| Estado | Evento | Acción | Siguiente |
|---|---|---|---|
| `inicio` | El usuario escribe dirección (o elige el anuncio) y código | Abre TCP + TLS al puerto de emparejamiento | `conectando` |
| `conectando` | Saludo TLS completo | Exporta los dos valores; abre el flujo; envía su `IDENTIDAD` | `identificando` |
| `identificando` | `IDENTIDAD` de A válida | Envía `1‖Ya` | `esperando_respuesta` |
| `esperando_respuesta` | `2‖Yb‖Tb` con `Tb` correcto | Envía `3‖Ta` | `esperando_hecho` |
| `esperando_respuesta` | `Tb` incorrecto o `Yb` inválido | Envía `9` | `fallido` |
| `esperando_hecho` | `4` | Envía `PAIR_INFO` | `alias` |
| `conectando`, `identificando`, `esperando_*` | `9`, inválido, 60 s, corte | Cierra | `fallido` |
| `alias` | `PAIR_DONE true` | `otro_ok` = verdadero | `alias` |
| `alias` | `PAIR_INFO` | Lo muestra | `alias` |
| `alias` | El usuario confirma el alias | Firma el registro en memoria; envía `PAIR_DONE true`. Si `otro_ok`, guarda y cierra | `emparejado` si `otro_ok`; si no, `cerrando` |
| `alias` | El usuario cancela | Envía `PAIR_DONE false` | `fallido` |
| `cerrando` | `PAIR_DONE true` | Guarda registro y secreto; cierra | `emparejado` |
| `alias` o `cerrando` | `PAIR_DONE false`, 5 min desde `4`, corte | Descarta | `fallido` |

A envía también `PAIR_INFO` al pasar a `alias`. B no lleva cuenta de quemados: el código lo gestiona A; tras `fallido`, el usuario de B vuelve a teclear el código que muestre A.

Un emparejamiento por equipo a la vez. Emparejar con un ID que ya es par activo: se trata como emparejar de nuevo (el registro nuevo sustituye al anterior con un `numero` mayor, 5.6). Con un ID revocado: el usuario debe confirmarlo expresamente.

## 4. Catálogo de mensajes (ARQ 7.6)

### 4.0 Tabla de tipos

"Conexión": C = control, D = datos, E = emparejamiento. "Clase": P = petición (lleva `req` y espera respuesta), R = respuesta (copia `req`), U = unilateral (sin `req`).

| Nº | Mensaje | Grupo ARQ 7.6 | Cap. | Conexión | Clase | Sentido |
|---|---|---|---|---|---|---|
| 1 | `HELLO` | Sesión | 1 | C | P / R | Cliente → servidor y respuesta |
| 2 | `SPACE_STATE` | Sesión | 1 | C | U | Anfitrión → miembro |
| 3 | `ERROR` **[añadido]** | Sesión | 1 | C, D, E | R / U | Cualquiera |
| 4 | `PING` **[añadido]** | Sesión | 1 | C | P | Cualquiera |
| 5 | `PONG` **[añadido]** | Sesión | 1 | C | R | Cualquiera |
| 6 | `AUTH` **[añadido]** | Sesión | 1 | C, D | P / R | Cliente → servidor y respuesta (2.2.1) |
| 7 | `IDENTIDAD` **[añadido]** | Sesión | 1 | C, D, E | U | Los dos (2.2.1) |
| 10 | `SYNC_REQUEST` | Catálogo | 2 | C | P | Miembro → anfitrión |
| 11 | `SYNC_BATCH` | Catálogo | 2 | C | R | Anfitrión → miembro |
| 12 | `CHECKPOINT` | Catálogo | 2 | C | R | Anfitrión → miembro |
| 13 | `ACK` | Catálogo | 2 | C | U | Miembro → anfitrión |
| 14 | `NOTIFY` | Catálogo | 2 | C | U | Anfitrión → miembro |
| 15 | `EPOCH_CHANGED` | Catálogo | 2 | C | R / U | Anfitrión → miembro |
| 16 | `LIST_CHILDREN` | Catálogo | 7 | C | P | Miembro → anfitrión |
| 17 | `CHILDREN` **[añadido]** | Catálogo | 7 | C | R | Anfitrión → miembro |
| 20 | `HISTORY_QUERY` | Consultas | 3 | C | P | Miembro → anfitrión |
| 21 | `HISTORY` **[añadido]** | Consultas | 3 | C | R | Anfitrión → miembro |
| 22 | `TRASH_QUERY` | Consultas | 3 | C | P | Miembro → anfitrión |
| 23 | `TRASH` **[añadido]** | Consultas | 3 | C | R | Anfitrión → miembro |
| 24 | `LOG_QUERY` | Consultas | 3 | C | P | Miembro → anfitrión |
| 25 | `LOG_PAGE` **[añadido]** | Consultas | 3 | C | R | Anfitrión → miembro |
| 30 | `PROPOSE` | Propuestas | 4 | C | P | Miembro → anfitrión |
| 31 | `PREFLIGHT` | Propuestas | 4 | C | R | Anfitrión → miembro |
| 32 | `OP_RESULT` | Propuestas | 4 | C | R / U | Anfitrión → miembro |
| 33 | `WITHDRAW` | Propuestas | 4 | C | P | Miembro → anfitrión |
| 40 | `GET_CONTENT` | Contenido | 5 | D | P | Miembro → anfitrión |
| 41 | `PUT_CONTENT` | Contenido | 5 | D | P / R | Miembro → anfitrión y respuesta (cuerpo vacío) |
| 42 | `CONTENT_BLOCK` | Contenido | 5 | D | U | Quien envía el contenido |
| 43 | `RESUME` | Contenido | 5 | D | P | Miembro → anfitrión |
| 44 | `CANCEL` **[añadido]** | Contenido | 5 | C | U | Cualquiera |
| 45 | `DATA_HELLO` **[añadido]** | Contenido | 5 | D | P / R | Cliente → servidor y respuesta |
| 46 | `DATA_OPEN` **[añadido]** | Contenido | 5 | C | U | Servidor de control → cliente (2.3) |
| 50 | `NOTICE` | Avisos | 6 | C | U | Anfitrión → miembro |
| 51 | `REVOCATION` | Avisos | 6 | C | U | Cualquiera |
| 52 | `RECEIPT` | Avisos | 6 | C | U | Miembro → anfitrión |
| 60 | `HOST_MOVED` | Nodo (fase 6) | 8 | C | U | Reservado |
| 61-69 | Espejo y buzón | Nodo (fase 6) | 8 | — | — | Reservados |
| 70 | `PAIR_INFO` **[añadido]** | Emparejamiento | — | E | U | Los dos |
| 71 | `PAIR_DONE` **[añadido]** | Emparejamiento | — | E | U | Los dos |

Los números no listados están reservados. Un tipo desconocido se trata como capacidad no acordada (`ERROR` `capacidad`).

**Regla general de los mensajes sobre un espacio.** Todo mensaje con `space_id` que recibe un anfitrión se comprueba así, en este orden: el espacio existe y lo aloja este equipo (si no, `espacio_desconocido`); el otro lado es miembro activo con registro de miembro válido (5.7) (si no, `sin_permiso`); el espacio no está retirado ni archivado (si no, `espacio_desconocido`); la `epoch`, si el mensaje la lleva, es la actual (si no, `epoca`); el permiso que pide la ficha (si no, `sin_permiso`). Los permisos se comprueban **en cada mensaje**, no solo al conectar (ARQ 9.2).

### 4.1 Sesión

#### `HELLO` (1)

| Clave | Campo | Tipo | Obligatorio | Notas |
|---|---|---|---|---|
| 1 | `versiones` | `[uint]` de 2 | Sí | `[min, max]` que admite |
| 2 | `capacidades` | `[uint]` | Sí | 2.4 |
| 3 | `modo` | `enum` | Sí | 1 = p2p, 2 = nodo (fase 6) |
| 4 | `token_datos` | bytes, 32 | Solo en la respuesta del servidor | 2.3 |
| 5 | `hora` | `ms` | Sí | Hora local. Si difiere en más de 5 min de la propia, se avisa (los certificados tienen 10 min de margen) |

Respuesta: `HELLO` con el mismo `req`. Errores: `version`, `capacidad`, `mal_formado`.

#### `SPACE_STATE` (2)

El anfitrión lo envía tras el `HELLO` y cada vez que cambia algo de esta tabla para ese miembro, **salvo `seq`** (de eso avisa `NOTIFY`, RP-35).

| Clave | Campo | Tipo | Obligatorio | Notas |
|---|---|---|---|---|
| 1 | `space_id` | `uuid` | Sí | |
| 2 | `estado` | `enum` | Sí | 1 = activo, 2 = congelado, 3 = no_disponible, 4 = retirado |
| 3 | `nombre` | `txt` | Si estado ≠ 4 | Nombre del espacio (ARQ 9.7) |
| 4 | `epoch` | `uuid` | Si estado ≠ 4 | |
| 5 | `generation` | `uint` | Si estado ≠ 4 | Crece con cada traspaso de anfitrión (fase 6) |
| 6 | `permisos` | `uint` | Si estado ≠ 4 | Máscara de 1.9 |
| 7 | `seq` | `uint` | Si estado ≠ 4 | Revisión actual |
| 8 | `revisar_cambios` | `bool` | No | Solo presente con `true`: las propuestas de este miembro esperan aprobación (1.9, `D-66`) |

**Un espacio remoto se identifica por `(anfitrión, space_id)`** (`D-65`), donde el anfitrión es el par de la conexión por la que llega el mensaje. Ningún mensaje de un par afecta a un espacio de otro anfitrión, aunque use el mismo `space_id` (RP-05).

**Qué hace el miembro:**
- `(anfitrión, space_id)` desconocido y estado ≠ 4: **pregunta al usuario** ("«alias» comparte contigo la carpeta «nombre»"). Si acepta, crea `remote_spaces` y pide la pasada completa; si rechaza o no contesta, no crea nada, no responde nada al anfitrión y vuelve a preguntar solo si el `SPACE_STATE` cambia.
- Si otro anfitrión ya usa ese mismo `space_id` en este equipo, son **dos espacios distintos**; la interfaz lo dice al aceptar (puede ser un error o un intento de confusión). Solo `HOST_MOVED` (fase 6) o una sustitución confirmada por el usuario (`D-31`) cambian el anfitrión de un espacio existente.
- Estado 2 o 3: actualiza `remote_spaces.state`; no envía propuestas (quedan retenidas) ni pide contenido; puede seguir navegando lo que tiene.
- Estado 4 (retirado): deja de sincronizar, marca el espacio como retirado, conserva su bandeja de salida y sus enviados (el usuario decide qué hacer con lo pendiente, DUD-25) y borra la caché de contenido de ese espacio.
- Cambio de `permisos`: aplica al momento. Si pierde `leer`, borra los `content_hash` de la réplica y la caché.

#### `ERROR` (3)

| Clave | Campo | Tipo | Obligatorio | Notas |
|---|---|---|---|---|
| 1 | `codigo` | `enum` | Sí | Tabla del apartado 7 |
| 2 | `space_id` | `uuid` | No | Si el error es de un espacio |
| 3 | `op_id` | `uuid` | No | Si es de una propuesta |
| 4 | `transfer_id` | `uuid` | No | Si es de una transferencia |
| 5 | `reintentar_en` | `ms` (duración) | No | Para `limite` y `ocupado` |

Lleva el `req` de la petición que falla, o ninguno si es un error de conexión. **No** lleva texto libre: quien lo recibe muestra sus propios mensajes (SEC-08). Si el código es fatal (7), el emisor cierra la conexión justo después de enviarlo.

#### `AUTH` (6) e `IDENTIDAD` (7)

Ver 2.2.1: campos, orden y comprobaciones. Son los únicos mensajes que se aceptan antes de `HELLO` (o de `DATA_HELLO`), y solo en ese orden.

#### `PING` (4) y `PONG` (5)

Cuerpo vacío. `PING` es petición; `PONG`, su respuesta. Sirven para mantener viva la conexión de control (1.7) y para medir el eco que pide `D-61` (objetivo de la fase 2: < 50 ms con la red llena).

### 4.2 Catálogo (ARQ 7.2)

#### La entrada del catálogo

Cada entrada de `SYNC_BATCH`, `CHILDREN` y `TRASH` es un mapa:

| Clave | Campo | Tipo | Cuándo | Notas |
|---|---|---|---|---|
| 1 | `file_id` | `uuid` | Siempre | |
| 2 | `parent_id` | `uuid` | Siempre salvo la raíz y las lápidas | La réplica se basa en `parent_id`, nunca en rutas |
| 3 | `nombre` | `txt` | Si no es lápida | La raíz se llama `""`; ninguna otra entrada puede tener nombre vacío |
| 4 | `clase` | `enum` | Si no es lápida | 1 = archivo, 2 = carpeta |
| 5 | `categoria` | `enum` | Archivos | 1 = texto, 2 = binario, 3 = asset |
| 6 | `version_id` | `uint` | Archivos | Identificador que asigna el anfitrión a la versión actual |
| 7 | `version_no` | `uint` | Archivos | Número de versión dentro del archivo |
| 8 | `content_hash` | `h32` (BLAKE3) | Archivos, **solo si el miembro tiene `leer`** (SEC-25) | |
| 9 | `tamano` | `uint` | Archivos | Bytes |
| 10 | `modificado` | `ms` | Archivos | Informativo |
| 11 | `protegida` | `bool` | Si no es lápida | |
| 12 | `con_contenido` | `bool` | Si no es lápida | `false` = el anfitrión no conserva el contenido |
| 13 | `changed_seq` | `uint` | Siempre | |
| 14 | `children_seq` | `uint` | Carpetas | |
| 15 | `borrada` | `bool` | Lápidas y papelera (`true`) | |

**Qué claves lleva cada forma de entrada (RP-26).** O = obligatoria, P = solo si aplica ("Archivos" = obligatoria en archivos y **prohibida** en carpetas; "Carpetas" = al revés), — = prohibida. Una clave prohibida presente es `mal_formado`.

| Clave | Activa (`SYNC_BATCH`, `CHILDREN`) | Lápida (`SYNC_BATCH`) | Papelera (`TRASH`) |
|---|---|---|---|
| 1, 13 | O | O | O |
| 2 | O (salvo la raíz) | — | O |
| 3, 4, 11, 12 | O | — | O |
| 5, 6, 7, 9, 10 | Archivos | — | Archivos |
| 8 | Archivos, solo con `leer` | — | Archivos, solo con `leer` |
| 14 | Carpetas | — | — |
| 15 | — | O (`true`) | O (`true`) |

**Qué entradas ve un miembro (la "vista compartida").** Las entradas no borradas cuyo `shareable` es 1 **y** el de todos sus antecesores también. Un archivo dentro de una carpeta con nombre no válido no se comparte, aunque su propio nombre lo sea: si se enviara, quedaría huérfano en la réplica [P-12]. Cuando una entrada sale de la vista compartida (se borra, deja de ser compartible o su carpeta deja de serlo), viaja como lápida.

#### `SYNC_REQUEST` (10)

Requiere `ver`.

| Clave | Campo | Tipo | Obligatorio | Notas |
|---|---|---|---|---|
| 1 | `space_id` | `uuid` | Sí | |
| 2 | `epoch` | `uuid` | No | Ausente si el miembro nunca sincronizó |
| 3 | `last_seq` | `uint` | Sí | 0 si no tiene réplica |
| 4 | `reanudar` | mapa | No | Para continuar una pasada cortada: `1` `seq_foto` (uint), `2` `modo` (1 incremental, 2 completa), `3` `cursor` = `[changed_seq (uint), file_id (uuid)]` de la última entrada de un lote confirmado, `4` `epoch` (uuid) de esa pasada. Las cuatro claves son obligatorias |
| 5 | `last_notice` | `uint` | Sí | Último `NOTICE.aviso_no` recibido de este espacio (0 si ninguno) |
| 6 | `perezosa` | `bool` | No | Solo con la capacidad 7 |
| 7 | `testigo` | `Firmado` | Si lo tiene (siempre, salvo la primera vez) | El punto de control del anfitrión que guarda el miembro (6.3, [P-7]). Con 4.2 `CHECKPOINT`, su `seq` es igual a `last_seq` |

**Qué hace el anfitrión,** en este orden, sobre una foto fija de su catálogo con revisión `S` (RP-08: la reanudación se mira primero):

1. **Con `reanudar`:** si `reanudar.epoch` es la actual, `reanudar.seq_foto ≤ S` y (en modo completa) `reanudar.seq_foto ≥ tombstone_floor_seq`, **continúa** la pasada desde `cursor` (`reanudada = true` en los lotes) y no aplica los pasos siguientes salvo el 2. Si no, la empieza de cero (`reanudada = false`) por el paso que corresponda.
2. Misma época y `last_seq > S`: el miembro dice haber visto algo que el anfitrión ya no tiene. **Solo** si `testigo` es un punto de control firmado por este anfitrión, de este espacio y época, con `seq > S`, se trata como retroceso (SEC-09): el anfitrión cambia de época para todos (6.4) y responde con `EPOCH_CHANGED` y pasada completa. Sin testigo válido, responde `ERROR` `mal_formado` y anota el intento: un miembro no puede forzar un cambio de época con una cifra inventada [P-7]. (Un miembro legítimo siempre tiene ese testigo, porque cada pasada cierra con un punto de `seq = S`; el que no lo tiene sale por el estado `error` de 6.3, que pide una pasada completa desde cero.)
3. `epoch` distinta de la actual (o ausente): envía `EPOCH_CHANGED` (si estaba presente) y una pasada **completa**.
4. `last_seq == S`: `SYNC_BATCH` vacío con `ultimo = true` (equivale a UP_TO_DATE) y `CHECKPOINT`.
5. `last_seq < tombstone_floor_seq` (las lápidas que necesitaría ya se retiraron) o el número de entradas con `changed_seq > last_seq` supera la mitad de la vista compartida: pasada **completa**.
6. Si no: pasada **incremental** desde `last_seq`.

**Contenido de cada pasada** (siempre en orden ascendente de `(changed_seq, file_id)`, comparando `file_id` byte a byte, y solo entradas con `changed_seq ≤ S`):

| Pasada | Entradas que envía |
|---|---|
| Incremental | Toda entrada (activa o lápida) con `changed_seq > last_seq` y `> cursor` si reanuda |
| Completa, desde cero | Solo las activas de la vista compartida |
| Completa, reanudada | Las activas con `(changed_seq, file_id) > cursor` **y** las lápidas con `changed_seq > reanudar.seq_foto` |
| Incremental, reanudada | Como la incremental, solo las que van después de `cursor` |

Tras el `CHECKPOINT`, el anfitrión envía los `NOTICE` (4.6) con `aviso_no > last_notice`.

#### `SYNC_BATCH` (11)

Respuesta a `SYNC_REQUEST` (todos los lotes de una pasada llevan su `req`).

| Clave | Campo | Tipo | Obligatorio | Notas |
|---|---|---|---|---|
| 1 | `space_id` | `uuid` | Sí | |
| 2 | `epoch` | `uuid` | Sí | |
| 3 | `seq_foto` | `uint` | Sí | `S` |
| 4 | `modo` | `enum` | Sí | 1 = incremental, 2 = completa |
| 5 | `lote_no` | `uint` | Sí | 0, 1, 2… |
| 6 | `entradas` | `[Entrada]` | Sí | Puede estar vacía solo en el último lote |
| 7 | `ultimo` | `bool` | Sí | |
| 8 | `reanudada` | `bool` | Sí | `true` = continúa la pasada de `reanudar`; `false` = empieza de cero y el miembro **vacía la copia aparte** antes de escribir el lote 0 (RP-08) |

El anfitrión envía el lote `n + 1` solo después de recibir el `ACK` del lote `n` (ARQ 7.2). Si en 60 s no llega, abandona la pasada.

**Qué comprueba el miembro en cada lote:** `epoch`, `seq_foto` y `modo` iguales en todos los lotes de la pasada; `lote_no` consecutivo; cada entrada bien formada (tabla anterior), con `changed_seq ≤ seq_foto` y en orden estrictamente creciente de `(changed_seq, file_id)` respecto a la anterior, también entre lotes; nombres válidos (1.8); con `modo = 2` y `reanudada = false`, ninguna lápida; con `reanudada = true`, `seq_foto ≥` la de la pasada cortada; límites de 1.7. Cualquier fallo: descarta la pasada, `ERROR` `mal_formado` y 6.3.

Las entradas se escriben en la **copia aparte** de la réplica (ARQ 7.2), no en la visible. Las comprobaciones que dependen del árbol entero (sin huérfanos, sin ciclos, sin dos nombres iguales en una carpeta, rutas de 200 caracteres como mucho) se hacen **al final de la pasada**, porque una carpeta renombrada puede llegar después que sus hijos.

**Nombres iguales.** `name_key` lo calcula el miembro: NFC y después plegado de mayúsculas completo (`CaseFolding.txt`, estados C y F) de **Unicode 15.1** [P-14]. Las dos puntas usan la misma versión; si cambia, sube la versión del protocolo.

#### `CHECKPOINT` (12)

Respuesta final de una pasada (mismo `req`), después del `ACK` del lote con `ultimo = true` (6.4).

| Clave | Campo | Tipo | Obligatorio | Notas |
|---|---|---|---|---|
| 1 | `space_id` | `uuid` | Sí | |
| 2 | `punto` | `Firmado` | Sí | Un punto de control (5.3) con **`seq = S`** exactamente. Si no existe, el anfitrión lo crea antes de enviarlo, con el `log_id` de la última entrada al tomar la foto (RP-06) |

El miembro lo comprueba como dice 6.3 (firma, campos, testigo, prueba de extensión y huella del catálogo) **antes** de publicar la réplica. Cuesta una firma de identidad por pasada con cambios (unos 12 ms); como `NOTIFY` limita las pasadas a una cada 250 ms y un mismo punto vale para todos los miembros con la misma `S`, el chip no se satura.

#### `ACK` (13)

| Clave | Campo | Tipo | Obligatorio | Notas |
|---|---|---|---|---|
| 1 | `space_id` | `uuid` | Sí | |
| 2 | `epoch` | `uuid` | Sí | |
| 3 | `seq_foto` | `uint` | Sí | |
| 4 | `lote_no` | `uint` | Si no es final | Confirma que ese lote está guardado en la copia aparte |
| 5 | `final` | `bool` | Sí | `true` = réplica publicada |
| 6 | `last_seq` | `uint` | Si es final | Igual a `seq_foto` |

Con el `ACK` final, el anfitrión guarda `last_seq` como lo último confirmado por ese miembro: lo "pendiente" en esta dirección es la diferencia entre su `seq` y ese valor (ARQ 7.2). Un `ACK` final con `last_seq` distinto de `seq_foto` es `mal_formado`.

#### `NOTIFY` (14)

| Clave | Campo | Tipo | Obligatorio |
|---|---|---|---|
| 1 | `space_id` | `uuid` | Sí |
| 2 | `epoch` | `uuid` | Sí |
| 3 | `seq` | `uint` | Sí |

Solo es un aviso: como mucho uno cada 250 ms por espacio y miembro, y solo a miembros con `ver`. El miembro responde con un `SYNC_REQUEST` si `seq > last_seq` o la época es otra, y no hay ya una pasada en curso. Un `NOTIFY` con `seq` menor que el propio `last_seq` en la misma época se ignora (el retroceso se detecta en `SYNC_REQUEST`, que exige testigo).

#### `EPOCH_CHANGED` (15)

Respuesta a un `SYNC_REQUEST` con época vieja (antes de los lotes, mismo `req`), o unilateral a los miembros conectados cuando la época cambia.

| Clave | Campo | Tipo | Obligatorio | Notas |
|---|---|---|---|---|
| 1 | `space_id` | `uuid` | Sí | |
| 2 | `epoch_anterior` | `uuid` | Sí | |
| 3 | `epoch_nueva` | `uuid` | Sí | |
| 4 | `motivo` | `enum` | Sí | 1 = retroceso (restauración de copia o testigo de un miembro), 2 = readopción (anfitrión reinstalado, `D-31`), 3 = traspaso (fase 6) |
| 5 | `seq_conservado` | `uint` | Si motivo = 1 | Revisión a la que volvió el anfitrión |
| 6 | `seq_perdido_hasta` | `uint` | Si motivo = 1 | Mayor revisión alcanzada antes (`max_seq_seen` o el testigo) |

No va firmado, y por eso **`motivo` solo decide el texto que se muestra, nunca si se acepta algo** (RP-07): lo que cuenta son los puntos de control de la época nueva, que sí van firmados, y el primero de cada época lleva firmados la época anterior y el motivo (5.3, claves 10 y 11). El miembro marca para **rehacer** las propuestas de la época anterior (6.5) y pide la pasada completa. Con motivo 1 muestra qué revisiones se perdieron; puede recuperar lo suyo de su archivo de enviados (ARQ 8.4).

#### `LIST_CHILDREN` (16) y `CHILDREN` (17) — capacidad 7

Para la réplica perezosa (iPhone, fase 7). Requiere `ver`.

`LIST_CHILDREN`: `1` `space_id`, `2` `epoch`, `3` `parent_id` (uuid), `4` `cursor` (uuid, opcional: el último `file_id` recibido), `5` `limite` (uint, ≤ 1 000).

`CHILDREN`: `1` `space_id`, `2` `epoch`, `3` `seq` (revisión de la foto), `4` `parent_id`, `5` `entradas` ([Entrada], activas, en orden de `file_id`), `6` `siguiente` (uuid, ausente si no hay más).

En modo perezoso, `SYNC_REQUEST` lleva `perezosa = true`: las pasadas son iguales, pero el miembro descarta las entradas cuya carpeta no tiene cargada (y aplica todas las lápidas). Un miembro perezoso **no** puede comprobar la huella del catálogo (5.3.2): lo dice en su pantalla de estado. El detalle se cierra en la fase 7.

### 4.3 Consultas

Todas son peticiones del miembro con respuesta paginada. `limite` ≤ 1 000 (≤ 30 000 en `LOG_QUERY` de modo 3). Un `cursor` ausente empieza por el principio; un `siguiente` ausente en la respuesta indica que no hay más.

#### `HISTORY_QUERY` (20) → `HISTORY` (21)

Requiere `leer`. Si el espacio está configurado "solo desde su alta" (`history_since_join`), solo devuelve versiones creadas después de la alta del miembro.

`HISTORY_QUERY`: `1` `space_id`, `2` `epoch`, `3` `file_id`, `4` `cursor` (uint: `version_no`; devuelve las anteriores a él), `5` `limite`.

`HISTORY`: `1` `space_id`, `2` `file_id`, `3` `versiones`: lista de mapas `{1 version_id, 2 version_no, 3 content_hash (h32), 4 tamano, 5 creada (ms), 6 autor (dev), 7 origen (enum: 1 local, 2 propuesta, 3 restauracion)}` de más nueva a más antigua, `4` `siguiente` (uint, opcional).

#### `TRASH_QUERY` (22) → `TRASH` (23)

Requiere `restaurar` (ARQ 9.4: ver la papelera).

`TRASH_QUERY`: `1` `space_id`, `2` `epoch`, `3` `cursor` (`[changed_seq, file_id]`), `4` `limite`.

`TRASH`: `1` `space_id`, `2` `entradas` ([Entrada] de las borradas, con todos sus campos y `borrada = true`; en orden **descendente** de `(changed_seq, file_id)`), `3` `siguiente` (opcional).

#### `LOG_QUERY` (24) → `LOG_PAGE` (25)

| Clave | Campo | Tipo | Obligatorio | Notas |
|---|---|---|---|---|
| 1 | `space_id` | `uuid` | Sí | |
| 2 | `epoch` | `uuid` | Sí | |
| 3 | `modo` | `enum` | Sí | 1 = completo (requiere `auditar`), 2 = propias (requiere `ver`: solo entradas cuyo dispositivo es el que pregunta), 3 = prueba (requiere `ver`) |
| 4 | `desde` | `uint` | Sí | `log_id` inicial, incluido |
| 5 | `hasta` | `uint` | Sí | `log_id` final, incluido. Debe ser ≤ el `log_id` del último punto de control enviado a ese miembro |
| 6 | `limite` | `uint` | Sí | |

`LOG_PAGE`: `1` `space_id`, `2` `modo`, `3` `desde` (el primer `log_id` de la página), y según el modo:
- Modos 1 y 2: `4` `entradas`: lista de los **cuerpos** de entrada (5.3.1) tal como se resumieron, cada uno como cadena de bytes CBOR.
- Modo 3: `5` `resumenes`: lista de `SHA-256(cuerpo)` (h32) de **todas** las entradas desde `desde`, sin huecos, hasta `limite` o `hasta`.

`6` `siguiente` (uint, opcional): el `log_id` por el que seguir.

El modo 3 no revela nada salvo cuántas entradas hay: es lo que usa el miembro para comprobar que el registro nuevo **continúa** el que vio (6.3). En el modo 2, el miembro puede resumir cada cuerpo y comprobar con la prueba que su entrada está en la cadena.

### 4.4 Propuestas (ARQ 7.3)

#### `PROPOSE` (30)

| Clave | Campo | Tipo | Obligatorio |
|---|---|---|---|
| 1 | `propuesta` | `Firmado` (5.2) | Sí |

Respuesta: `PREFLIGHT` (hay que subir contenido), `OP_RESULT` (resuelta o en espera) o `ERROR`. El anfitrión sigue el orden de 6.5.2. **Invariante:** si el anfitrión responde con `ERROR`, **no ha guardado nada** de esa propuesta (ni su `op_id` ni su contador); si responde con `PREFLIGHT` u `OP_RESULT`, sí.

El miembro envía las propuestas de un espacio **en orden de `contador`**, con como mucho 32 sin resolver, y una propuesta con `depende_de` solo cuando su dependencia ya tiene resultado final (6.5.1).

#### `PREFLIGHT` (31)

| Clave | Campo | Tipo | Obligatorio | Notas |
|---|---|---|---|---|
| 1 | `op_id` | `uuid` | Sí | |
| 2 | `transfer_id` | `uuid` | Sí | Lo elige el anfitrión |
| 3 | `faltan` | `tramos` | Sí | Tramos de esta propuesta que el anfitrión aún no ha recibido. Vacío = ya los tiene todos (subida anterior completa, o 0 bytes) |
| 4 | `caduca` | `ms` | Sí | Hasta cuándo guarda lo subido en `staging` |

El anfitrión solo lo envía después de comprobar permisos, cuota y espacio libre (ARQ 7.3, 2; SEC-15). Si el `op_id` ya tenía una subida a medias, `faltan` dice qué tramos quedan: así se reanuda una subida.

**El anfitrión no comprueba si ya tiene ese contenido** (P-15): siempre pide la subida completa, salvo los tramos que ya recibió de **esta misma** propuesta en una subida cortada. Así nunca le dice a nadie si un contenido está en el espacio. Subir algo que ya existe solo cuesta red: el almacén guarda cada bloque una sola vez. `faltan` vacío solo ocurre cuando una subida anterior de esta propuesta llegó completa (o con un archivo de 0 bytes); entonces el anfitrión sigue sin esperar nada y responde `OP_RESULT`.

#### `OP_RESULT` (32)

| Clave | Campo | Tipo | Obligatorio | Notas |
|---|---|---|---|---|
| 1 | `op_id` | `uuid` | Sí | |
| 2 | `estado` | `enum` | Sí | 1 = aplicada, 2 = retenida, 3 = pendiente de aprobación, 4 = conflicto, 5 = rechazada |
| 3 | `motivo` | `enum` | Si estado ∈ {2, 4, 5} | Tabla de 7.2 |
| 4 | `seq` | `uint` | Si el resultado cambió el catálogo | |
| 5 | `file_id` | `uuid` | En `create` aplicado o en conflicto | El definitivo (SEC-17) |
| 6 | `version_id` | `uint` | Si se creó una versión | |
| 7 | `copia_id` | `uuid` | Si se creó una copia en conflicto | |
| 8 | `justificante` | `Firmado` (5.4, tipo 1) | Si estado ∈ {1, 4, 5} | |
| 9 | `reintentar_en` | `ms` (duración) | Si estado = 2 | Orientativo |

Es la respuesta a `PROPOSE`, a la subida terminada (unilateral, tras el último tramo) y a `WITHDRAW`; y es unilateral cuando el propietario aprueba o deniega una propuesta pendiente con el miembro conectado. Los estados 1, 4 y 5 son **finales** y el anfitrión los guarda: un `PROPOSE` repetido con los mismos bytes recibe el mismo `OP_RESULT`, sin volver a aplicar (ARQ 7.3, 3). El estado 2 **no** se guarda: al repetir, se vuelve a evaluar. El 3 se guarda hasta que el propietario decide.

No hace falta un buzón de resultados: al conectar, el miembro vuelve a enviar todas sus propuestas sin resolver (6.5.1) y recibe el estado actual de cada una.

#### `WITHDRAW` (33)

| Clave | Campo | Tipo | Obligatorio |
|---|---|---|---|
| 1 | `op_id` | `uuid` | Sí |
| 2 | `space_id` | `uuid` | Sí |

Retirar una propuesta (H-18). Solo el autor (el par de la conexión debe ser `autor`). Respuesta: `OP_RESULT`. Si estaba pendiente de aprobación, el anfitrión la retira, lo anota y responde estado 5, motivo `retirada`, con justificante. Si ya era final, responde el resultado guardado. Si no la conoce, guarda una **marca de retirada** para `(autor, space_id, op_id)` y responde `OP_RESULT` 5 `retirada` con justificante: un `PROPOSE` posterior con ese `op_id` recibe ese mismo resultado y nunca se aplica (RP-19). El contador queda gastado en todos los casos.

### 4.5 Contenido (ARQ 7.5)

**Tramos.** El contenido se parte en **tramos** de 1 MiB (1 048 576 bytes); el tramo `i` va de `i · 2²⁰` a `min((i + 1) · 2²⁰, tamaño)`. Un archivo de 0 bytes tiene 0 tramos. El contenido se da por bueno **solo** si el BLAKE3 del contenido completo coincide con el `content_hash` pedido (INV-09). Los tramos no llevan hash propio: TLS ya protege el tránsito, y el hash final es lo que cuenta [nota en 9].

Cada transferencia va en **su propio flujo** de la conexión de datos. Quien envía el contenido manda los `CONTENT_BLOCK` pedidos en orden creciente y cierra su lado del flujo.

#### `DATA_HELLO` (45)

Primer mensaje del primer flujo de la conexión de datos. Petición: `1` `token` (bytes, 32). Respuesta: `DATA_HELLO` con cuerpo vacío, o `ERROR` `protocolo` y cierre (2.3).

#### `DATA_OPEN` (46)

Por la conexión de **control**, cuerpo vacío. Ver 2.3: el cliente debe abrir la conexión de datos y completar `DATA_HELLO` en menos de 10 s. Si ya hay una conexión de datos viva, se ignora.

#### `GET_CONTENT` (40)

Requiere `leer`.

| Clave | Campo | Tipo | Obligatorio | Notas |
|---|---|---|---|---|
| 1 | `transfer_id` | `uuid` | Sí | Lo elige el miembro |
| 2 | `space_id` | `uuid` | Sí | |
| 3 | `epoch` | `uuid` | Sí | |
| 4 | `file_id` | `uuid` | Sí | |
| 5 | `version_id` | `uint` | Sí | |
| 6 | `content_hash` | `h32` | Sí | |
| 7 | `tamano` | `uint` | Sí | |

El anfitrión comprueba que el archivo es de ese espacio y está en la vista compartida (o en la papelera, si el miembro tiene `restaurar`); si no, `version_no_disponible` (RP-21). Comprueba también que esa versión es de ese archivo, que su hash y tamaño son esos y que conserva el contenido (si no, `version_no_disponible`); que, si es una versión antigua, el miembro puede verla (`history_since_join`); y responde con todos los tramos. Si es la versión actual y el archivo cambia en disco durante el envío, el anfitrión puede cortar con `ERROR` `contenido_cambiado`; si no lo nota, el miembro lo detecta por el hash (ARQ 7.5).

#### `RESUME` (43)

Igual que `GET_CONTENT` más `8` `tramos` (`tramos`, obligatorio): los que faltan. Para continuar una descarga cortada; el miembro guarda qué tramos tiene (`transfers.bitmap`). El anfitrión no guarda estado de las descargas: `RESUME` es autosuficiente.

#### `PUT_CONTENT` (41)

| Clave | Campo | Tipo | Obligatorio | Notas |
|---|---|---|---|---|
| 1 | `transfer_id` | `uuid` | Sí | El del `PREFLIGHT` |
| 2 | `op_id` | `uuid` | Sí | |
| 3 | `content_hash` | `h32` | Sí | Debe ser el de la propuesta |
| 4 | `tamano` | `uint` | Sí | Debe ser el de la propuesta |

Respuesta en el mismo flujo: `PUT_CONTENT` con cuerpo vacío (el anfitrión está listo) o `ERROR` (`transferencia_desconocida` si caducó, no casa con la propuesta, el par de la conexión no es el `autor` de `op_id` o ya no tiene el permiso; RP-21). Después, el miembro envía un `CONTENT_BLOCK` por cada tramo de `faltan`, en orden, y cierra su lado. El anfitrión rechaza un tramo que no esté en `faltan` o con una longitud distinta de la que le toca (`mal_formado`); escribe en `staging`, nunca más allá del tamaño anunciado (SEC-15); al completar, calcula el BLAKE3 y:
- si coincide, aplica la propuesta (comprobando permisos **otra vez**, ARQ 9.4) y envía `OP_RESULT` por la conexión de control;
- si no, borra lo subido y envía `ERROR` `contenido_distinto` (con `op_id`) por la de control. No guarda nada de la propuesta.

#### `CONTENT_BLOCK` (42)

| Clave | Campo | Tipo | Obligatorio |
|---|---|---|---|
| 1 | `transfer_id` | `uuid` | Sí |
| 2 | `n` | `uint` | Sí |
| 3 | `datos` | bytes | Sí |

`datos` mide exactamente lo que le toca al tramo `n`.

#### `CANCEL` (44)

Por la conexión de **control**, para que llegue enseguida aunque la de datos esté llena (`D-61`): `1` `transfer_id`. Quien lo recibe deja de enviar y cierra el flujo de esa transferencia. `CANCEL` solo afecta a transferencias en las que el emisor es la otra punta, y `transfer_id` es único por pareja: quien lo elige comprueba que no esté en uso (RP-21). Cancelar una subida no retira la propuesta: lo subido queda en `staging` hasta `caduca`, y la propuesta vuelve a la cola del miembro.

### 4.6 Avisos

#### `NOTICE` (50)

| Clave | Campo | Tipo | Obligatorio | Notas |
|---|---|---|---|---|
| 1 | `aviso_no` | `uint` | Sí | Creciente por espacio y miembro |
| 2 | `space_id` | `uuid` | Sí | |
| 3 | `tipo` | `enum` | Sí | 1 = tu cambio llegó tarde (copia en conflicto), 2 = otro equipo creó una copia en conflicto de un archivo tuyo, 3 = tu propuesta espera aprobación, 4 = aprobada, 5 = denegada, 6 = espacio congelado, 7 = espacio descongelado |
| 4 | `op_id` | `uuid` | No | |
| 5 | `file_id` | `uuid` | No | |
| 6 | `seq` | `uint` | No | |
| 7 | `fecha` | `ms` | Sí | |

Los avisos se guardan en la actividad del anfitrión, y al conectar el anfitrión envía los que tengan `aviso_no > last_notice` (ARQ 7.6, DUD-11). Avisar a **los dos** autores de un conflicto (tipos 1 y 2) es lo que pide la fase 4. **No** llevan texto libre: el miembro arma el mensaje con sus propios textos y sus datos locales (alias, ruta en su réplica) (SEC-08) [P-16].

#### `REVOCATION` (51)

`1` `aviso` (`Firmado`, 5.5). Unilateral, en los dos sentidos. Qué hace quien lo recibe: 6.7.

#### `RECEIPT` (52)

`1` `justificante` (`Firmado`, 5.4, tipos 2 a 4). Del miembro al anfitrión: "recibí el catálogo hasta este punto" y "descargué estas versiones". El anfitrión comprueba la firma y que el firmante es el par de la conexión, y lo guarda en `receipts`. Los justificantes del anfitrión al miembro viajan dentro de `OP_RESULT`.

**Cuándo los envía el miembro:**
- `sincronizado`: tras publicar una réplica con un punto de control **nuevo** (distinto del anterior), como mucho uno por espacio cada 60 s; si se acumula más de uno, solo el del último punto.
- `descargado` / `exportado`: agrupados, como mucho uno por espacio cada 60 s y hasta 1 000 elementos (ESC-19).

Un miembro que no envía justificantes no rompe nada: solo deja al anfitrión con menos pruebas. El anfitrión no puede obligarle (residual, 8.2).

### 4.7 Nodo (fase 6)

#### `HOST_MOVED` (60) — reservado

Anuncio firmado de que un espacio cambia de anfitrión (ARQ 5.1). Su formato depende de decisiones de la fase 6 (nodo 24/7) y se especificará allí, con su propio texto de dominio. Un equipo sin la capacidad 8 nunca lo recibe. Los tipos 61 a 69 quedan para los mensajes de espejo y buzón.

## 5. Lo que se firma: bytes exactos

Cada tabla da la **lista completa** de claves de `signed_bytes`. El orden de los bytes lo fija la codificación determinista (1.2): claves en orden numérico ascendente. "Opcional" quiere decir que la clave se omite si no hay valor; si está, se firma. Cualquier clave no listada invalida la firma.

### 5.1 Certificado de clave de operación

Firmado por la **identidad** del equipo. La clave de operación vive en memoria, se renueva cada 24 h y firma propuestas y justificantes (ARQ 9.2, ESC-02: 0,08 ms por firma frente a ~12 ms en el chip).

| Clave | Campo | Tipo | Notas |
|---|---|---|---|
| 0 | `proto` | `txt` | `"atmosphere-opkey-v1"` |
| 1 | `equipo` | `dev` | Quien certifica |
| 2 | `clave` | `pub` | Clave pública de operación |
| 3 | `numero` | `uint` | Crece en cada clave nueva del equipo (empieza en 1) |
| 4 | `no_antes` | `ms` | |
| 5 | `no_despues` | `ms` | `no_despues − no_antes ≤ 24 h + 10 min` |

**Comprobación:** firma con la clave de identidad de `equipo` (la de `peers`, o la propia); `equipo` es quien dice el objeto que lo contiene; `clave` es un punto P-256 válido; duración dentro del límite. La caducidad se comprueba donde se usa (5.2, 5.4).

### 5.2 Propuesta (ARQ 7.3, SEC-06, D-29)

Firmada por la clave de **operación** del autor.

| Clave | Campo | Tipo | Notas |
|---|---|---|---|
| 0 | `proto` | `txt` | `"atmosphere-proposal-v1"` |
| 1 | `op_id` | `uuid` | Con el autor, clave de idempotencia (INV-07) |
| 2 | `autor` | `dev` | |
| 3 | `contador` | `uint` | ≥ 1; único por autor y espacio |
| 4 | `anfitrion` | `dev` | **Destino** |
| 5 | `space_id` | `uuid` | **Destino** |
| 6 | `epoch` | `uuid` | **Destino** |
| 7 | `tipo` | `enum` | 1 = create, 2 = put_version, 3 = move (renombrar es mover en la misma carpeta), 4 = delete, 5 = restore |
| 8 | `file_id` | `uuid` | En `create`, provisional (lo genera el miembro, UUID v7 nuevo) |
| 9 | `clase` | `enum` | 1 = archivo, 2 = carpeta **[añadido]** [P-11] |
| 10 | `destino_padre` | `uuid` | |
| 11 | `destino_nombre` | `txt` | ARQ 9.7 |
| 12 | `version_base` | `uint` | `version_id` sobre la que trabajó el miembro; nunca el hash |
| 13 | `version_restaurar` | `uint` | |
| 14 | `content_hash` | `h32` | BLAKE3 |
| 15 | `tamano` | `uint` | |
| 16 | `si_coincide` | `enum` | 1 = replace, 2 = keep_both, 3 = skip (assets, ARQ 6.9) |
| 17 | `depende_de` | `uuid` | `op_id` anterior del mismo autor y archivo |
| 18 | `creada` | `ms` | Informativo; no ordena nada |
| 19 | `clave` | `Firmado` (5.1) | Certificado de la clave de operación que firma esta propuesta; su `equipo` debe ser `autor` |

**Qué campos lleva cada tipo** (O = obligatorio, P = puede, — = prohibido; 0-8, 18 y 19 siempre son obligatorios):

| Campo | create | put_version | move | delete | restore |
|---|---|---|---|---|---|
| 9 `clase` | O | — | — | — | — |
| 10 `destino_padre` | O | — | O | — | — |
| 11 `destino_nombre` | O | — | O | — | — |
| 12 `version_base` | — | O | P (solo archivos) | O si es archivo, — si es carpeta | O si hay 13 |
| 13 `version_restaurar` | — | — | — | — | P: con él, volver a esa versión; sin él, sacar de la papelera |
| 14 `content_hash`, 15 `tamano` | O si archivo, — si carpeta | O | — | — | — |
| 16 `si_coincide` | P si archivo | — | — | — | — |
| 17 `depende_de` | P | P | P | P | P |

Un campo prohibido presente o uno obligatorio ausente: `ERROR` `mal_formado`. `si_coincide` solo se usa si el anfitrión clasifica el archivo como asset; si no, se ignora (el miembro no siempre sabe la categoría).

**`hash_propuesta`** = `SHA-256(signed_bytes)`. Es lo que guarda el anfitrión con el `op_id` para distinguir una repetición (mismos bytes) de un identificador reutilizado (ARQ 7.3, 3).

**Clave de operación caducada [P-5].** El miembro firma cada propuesta **al enviarla por primera vez** (no al crearla), con la clave de operación vigente. El anfitrión acepta el certificado si `no_antes ≤ ahora + 10 min` y `ahora ≤ no_despues + 7 días`: una propuesta firmada que no se pudo entregar (anfitrión apagado) sigue valiendo una semana. Fuera de eso responde `ERROR` `clave_caducada` (sin guardar nada) y el miembro **vuelve a firmar** la misma propuesta (mismo `op_id` y contador) con su clave actual.

**Autor = par de la conexión [P-12].** En la v1, el anfitrión solo acepta una propuesta si `autor` es el equipo del otro lado de la conexión TLS. Así, robar una clave de operación de la memoria no basta: además hace falta la conexión del equipo. Las entregas a través de otro equipo (buzón del nodo) son de la fase 6.

### 5.3 Punto de control del espacio (ARQ 7.2, 9.5, SEC-13)

Firmado por la **identidad** del anfitrión. Se crea cuando hay entradas del registro sin cubrir y se cumple una de estas: 1 000 entradas sin cubrir; 60 s desde la primera sin cubrir; al cerrar el espacio; al crear el espacio (el primero, con `log_id` de la primera entrada); al cambiar de época (el primero de la época nueva, con las claves 10 y 11); y **al cerrar una pasada de sincronización si no hay ya uno con `seq = S`** (4.2 `CHECKPOINT`). Dos puntos con el mismo `seq` y el mismo `log_id` son equivalentes; el anfitrión no crea uno nuevo si ya tiene uno que cubre exactamente lo mismo.

| Clave | Campo | Tipo | Notas |
|---|---|---|---|
| 0 | `proto` | `txt` | `"atmosphere-checkpoint-v1"` |
| 1 | `anfitrion` | `dev` | |
| 2 | `space_id` | `uuid` | |
| 3 | `epoch` | `uuid` | |
| 4 | `generation` | `uint` | |
| 5 | `seq` | `uint` | Revisión del espacio en ese momento |
| 6 | `log_id` | `uint` | Última entrada del registro que cubre |
| 7 | `log_head` | `h32` | `entry_hash` de esa entrada (5.3.1) |
| 8 | `catalog_hash` | `h32` | Huella de la vista compartida en `seq` (5.3.2) |
| 9 | `creado` | `ms` | |
| 10 | `epoch_anterior` | `uuid` | Solo en el primer punto de cada época, salvo la primera |
| 11 | `motivo` | `enum` | Con la 10: 1 retroceso, 2 readopción, 3 traspaso. Solo informativo (6.3) |

**`hash_punto`** = `SHA-256(signed_bytes)`.

**Fase 1 (`D-83`):** antes de que haya miembros, el anfitrión ya firma sus puntos con estas reglas, pero con `catalog_hash` a 32 bytes a cero (la huella de 5.3.2 llega con la fase 3, HU-3.02). Un punto así **no se envía nunca** a un miembro: para `CHECKPOINT` se crea uno nuevo con la huella real aunque cubra lo mismo.

#### 5.3.1 Cadena del registro

Cada entrada del registro del espacio (`space.sqlite`, tabla `log`) tiene un **cuerpo** CBOR determinista:

| Clave | Campo | Tipo | Notas |
|---|---|---|---|
| 1 | `log_id` | `uint` | |
| 2 | `fecha` | `ms` | |
| 3 | `equipo` | `dev` | El ID completo, no `device_no` (que es local) |
| 4 | `accion` | `txt` | Lista cerrada, abajo (RP-36) |
| 5 | `file_id` | `uuid` | Opcional |
| 6 | `ruta` | `txt` | Opcional (`target`) |
| 7 | `resultado` | `txt` | Lista cerrada, abajo (RP-36) |
| 8 | `seq` | `uint` | Opcional |
| 9 | `firmado` | bytes | Opcional: `signed_bytes` de la propuesta |
| 10 | `firma` | bytes | Opcional: su firma |

`log_id` empieza en 1 y crece de 1 en 1, sin huecos; nunca se borran entradas. `LOG_PAGE` en modo 3 devuelve exactamente un resumen por `log_id` (RP-32).

**Valores de `accion`** (ASCII): `crear`, `nueva_version`, `mover`, `borrar` (a la papelera), `restaurar`, `purgar` (borrado definitivo), `proteger`, `desproteger`, `retirar`, `aprobar`, `denegar`, `miembro` (alta, cambio o baja de permisos), `cambio_de_epoca`, `abrir_espacio` y `cerrar_espacio` (volver a compartir la carpeta y dejar de compartirla, `D-89`), `freno` (saltó el freno de seguridad, `D-91`; lo que se decide es un `aprobar`). **Valores de `resultado`:** `aplicada`, `conflicto`, `rechazada`, `pendiente`, `hecho`. Un valor desconocido que llega de otro equipo se muestra tal cual. Añadir valores exige una capacidad nueva.

```
resumen(e)      = SHA-256(cuerpo(e))
entry_hash(e)   = SHA-256("atmosphere-log-v1" ‖ prev_hash(e) ‖ resumen(e))
prev_hash(e)    = entry_hash de la entrada anterior;
                  para la primera: SHA-256("atmosphere-log-genesis-v1" ‖ space_id)
```

El registro **sigue la misma cadena** a través de los cambios de época (no vuelve a la génesis): eso es lo que permite comprobar, tras una readopción, que el registro nuevo continúa el viejo.

**Prueba de extensión [P-3].** Un miembro con un testigo `(log_id = a, log_head = h_a)` y un punto nuevo `(log_id = b, log_head = h_b)`, `b > a`, pide `LOG_QUERY` en modo 3 de `a + 1` a `b`, recibe los resúmenes `r_{a+1} … r_b` y calcula `h = h_a` y, para cada `r`, `h = SHA-256("atmosphere-log-v1" ‖ h ‖ r)`. El registro nuevo continúa el visto **si y solo si** al final `h = h_b`. Cuesta 32 bytes por entrada (unos 3 MB por cada 100 000 entradas) y no revela nombres.

El registro del dispositivo (`device.sqlite`) usa la misma construcción con la etiqueta `"atmosphere-device-log-v1"` y la génesis `SHA-256("atmosphere-device-log-genesis-v1" ‖ device_id)`. Su cuerpo: `1` `log_id` (uint), `2` `fecha` (ms), `3` `accion` (txt), `4` `space_id` (uuid, opcional), `5` `peer_id` (dev, opcional), `6` `target` (txt, opcional), `7` `resultado` (txt).

#### 5.3.2 Huella del catálogo [P-2]

Debe poder calcularla el miembro con lo que tiene, y no debe costar recorrer el catálogo entero en cada punto de control. Por eso es una **suma** que se actualiza entrada a entrada (LtHash, de la familia de hashes homomórficos publicada por Lewi y otros en 2019, con 1 024 carriles de 16 bits):

1. **Proyección** de una entrada activa de la vista compartida: la entrada de 4.2 **sin** las claves 8 (`content_hash`), 14 (`children_seq`) y 15, codificada en CBOR determinista. Sin el hash de contenido, la huella es la misma para todos los miembros, tengan o no `leer`, y no revela hashes a quien no puede leerlos (SEC-25).
2. **Valor** de la proyección `p`: los 2 048 bytes de `BLAKE3` en modo derivación de clave, con contexto `"atmosphere-catalog-v1 lthash16"`, sobre `p`, leídos como 1 024 enteros de 16 bits little-endian.
3. **Estado**: 1 024 enteros de 16 bits, al principio todos 0. Añadir una entrada suma su valor carril a carril módulo 2¹⁶; quitarla, lo resta. Cambiar una entrada es quitar la proyección vieja y añadir la nueva.
4. **`catalog_hash`** = `BLAKE3` en modo derivación de clave, con contexto `"atmosphere-catalog-v1 cierre"`, de los 2 048 bytes del estado (cada entero, little-endian), 32 bytes.

El anfitrión guarda el estado (2 KB) por espacio y lo actualiza en la misma transacción que cambia el catálogo. El miembro hace lo mismo con su réplica. Un miembro perezoso no puede calcularla (4.2).

### 5.4 Justificante (ARQ 9.5, D-29)

Firmado por la clave de **operación** del firmante [P-1]. ARQ 9.2 ponía los justificantes en la clave de identidad; con un justificante por propuesta aplicada, 5 000 propuestas serían un minuto de firmas en el chip, que es justo lo que la clave de operación evita.

| Clave | Campo | Tipo | Notas |
|---|---|---|---|
| 0 | `proto` | `txt` | `"atmosphere-receipt-v1"` |
| 1 | `tipo` | `enum` | 1 = resultado (lo firma el anfitrión), 2 = sincronizado, 3 = descargado, 4 = exportado (los firma el miembro) |
| 2 | `firmante` | `dev` | |
| 3 | `destinatario` | `dev` | La otra parte: un justificante para uno no vale para otro |
| 4 | `space_id` | `uuid` | |
| 5 | `epoch` | `uuid` | |
| 6 | `creado` | `ms` | |
| 7 | `clave` | `Firmado` (5.1) | Su `equipo` debe ser `firmante` |
| 10 | `op_id` | `uuid` | Tipo 1 |
| 11 | `contador` | `uint` | Tipo 1 |
| 12 | `hash_propuesta` | `h32` | Tipo 1 |
| 13 | `estado` | `enum` | Tipo 1: 1 aplicada, 4 conflicto, 5 rechazada |
| 14 | `motivo` | `enum` | Tipo 1, si estado ≠ 1 |
| 15 | `seq` | `uint` | Tipo 1 si cambió el catálogo; tipo 2 siempre |
| 16 | `file_id` | `uuid` | Tipo 1: el definitivo |
| 17 | `version_id` | `uint` | Tipo 1, si creó versión |
| 18 | `copia_id` | `uuid` | Tipo 1, si creó copia en conflicto |
| 20 | `hash_punto` | `h32` | Tipo 2: el punto de control que confirma |
| 30 | `elementos` | lista de `[file_id (uuid), version_id (uint), content_hash (h32)]` | Tipos 3 y 4; de 1 a 1 000 |
| 31 | `desde` | `ms` | Tipos 3 y 4 |
| 32 | `hasta` | `ms` | Tipos 3 y 4 |

Las claves de un tipo no pueden aparecer en otro.

**Comprobación:** firma con `clave`; `clave.equipo = firmante = el otro lado de la conexión`; `destinatario` = uno mismo; `space_id` y `epoch` los del espacio; certificado vigente en `creado` con 10 min de margen. Un justificante que no pasa se descarta y se anota; no rompe la operación.

### 5.5 Aviso de revocación (ARQ 9.2, SEC-04)

Firmado por la **identidad** del emisor [P-8]. No puede ser la de administración, porque la comprueban otros equipos y en Windows es RSA (`D-60`). Revocar sigue exigiendo presencia del usuario en el emisor: el registro de par que pasa a `revocado` (5.6) lleva firma de administración; el aviso solo informa a los demás.

| Clave | Campo | Tipo | Notas |
|---|---|---|---|
| 0 | `proto` | `txt` | `"atmosphere-revocation-v1"` |
| 1 | `aviso_id` | `uuid` | |
| 2 | `emisor` | `dev` | |
| 3 | `revocado` | `dev` | |
| 4 | `motivo` | `enum` | 1 = perdido o robado, 2 = sustituido (`D-31`), 3 = otro, 4 = anulación (RP-24) |
| 5 | `sustituto` | `dev` | Solo si motivo = 2 |
| 6 | `emitido` | `ms` | |
| 7 | `anula` | `uuid` | Solo con motivo 4: el `aviso_id` que anula, que debe ser del mismo emisor |

**Anulación (RP-24).** Cuando el emisor vuelve a emparejar (o reactiva) un equipo que había revocado, emite un aviso con motivo 4 que anula el anterior. Quien lo recibe: si el equipo seguía **suspendido** por ese aviso, levanta la suspensión y lo dice; si su usuario ya había **confirmado** la revocación, no deshace nada y solo lo muestra. Los avisos se reenvían solo durante **30 días** desde `emitido`.

### 5.6 Registro de par (ARQ 9.2, MODELO-DATOS 4.2)

Firmado por la clave de **administración** del propio equipo. Solo lo comprueba él: una fila de `peers` sin firma válida se ignora.

| Clave | Campo | Tipo | Notas |
|---|---|---|---|
| 0 | `proto` | `txt` | `"atmosphere-peer-v1"` |
| 1 | `propietario` | `dev` | Este equipo |
| 2 | `par` | `dev` | Debe ser `SHA-256(clave_publica)` |
| 3 | `clave_publica` | `pub` | Identidad del par |
| 4 | `alias` | `txt` | El que puso el usuario |
| 5 | `estado` | `enum` | 1 = activo, 2 = suspendido, 3 = revocado |
| 6 | `sustituye` | `dev` | Opcional (`D-31`) |
| 7 | `emparejado` | `ms` | |
| 8 | `numero` | `uint` | Crece con **cada** registro que firma la clave de administración del equipo (pares y miembros comparten la cuenta) |
| 9 | `alg` | `enum` | 1 = ECDSA P-256 SHA-256 (`r‖s`), 2 = RSA-2048 PKCS #1 v1.5 SHA-256 |

No se firman (y por tanto no protegen nada): `declared_name`, `pair_secret_ref`, `last_address`, `last_seen_at`. Para cambiar un registro (alias, estado) se firma uno nuevo con `numero` mayor; el núcleo usa, por par, el de mayor `numero` con firma válida.

**El algoritmo no lo elige `alg`** (RP-33): el verificador usa el de su propia clave de administración y rechaza el registro si `alg` no coincide.

**Contra volver a un registro anterior (RP-25).** Un programa con acceso a `device.sqlite` podría borrar un registro "revocado" y dejar el "activo" anterior, que también lleva firma válida. Por eso el equipo guarda en el almacén seguro del sistema (el del set E en Windows; el llavero o el archivo del Secure Enclave en macOS) el **mayor `numero`** que ha firmado con la clave de administración, y anota cada registro firmado en su registro del dispositivo, que va encadenado (5.3.1, 5.8). Al arrancar comprueba que existe un registro con ese `numero` y que, para cada par y cada miembro, el registro que usa es el último anotado. Si no cuadra, arranca en **modo seguro**: no acepta conexiones y avisa al usuario, que debe revisarlo con desbloqueo local.

### 5.7 Registro de miembro (ARQ 9.4)

Firmado por la clave de **administración** del anfitrión. Solo lo comprueba él.

| Clave | Campo | Tipo | Notas |
|---|---|---|---|
| 0 | `proto` | `txt` | `"atmosphere-member-v1"` |
| 1 | `anfitrion` | `dev` | Este equipo |
| 2 | `space_id` | `uuid` | |
| 3 | `miembro` | `dev` | Debe tener registro de par activo |
| 4 | `permisos` | `uint` | 0 a 127 |
| 5 | `cuota` | `uint` | Opcional (bytes) |
| 6 | `ritmo` | `uint` | Opcional (operaciones por minuto) |
| 7 | `alta` | `ms` | |
| 8 | `baja` | `ms` | Opcional |
| 9 | `numero` | `uint` | Misma cuenta que 5.6 |
| 10 | `alg` | `enum` | Como en 5.6 |
| 11 | `revisar_cambios` | `bool` | Opcional. **Solo se escribe con `true`**; con revisión automática se omite (así cada registro tiene una sola codificación). `D-66` |

### 5.8 Punto de control del registro del dispositivo

Firmado por la **identidad** del equipo, con la misma regla de 1 000 entradas o 60 s. No viaja en la v1; protege `device.sqlite` frente a alteraciones hechas sin la clave.

| Clave | Campo | Tipo |
|---|---|---|
| 0 | `proto` | `txt`: `"atmosphere-device-checkpoint-v1"` |
| 1 | `equipo` | `dev` |
| 2 | `log_id` | `uint` |
| 3 | `log_head` | `h32` |
| 4 | `creado` | `ms` |

### 5.9 Ejemplos en hexadecimal

**Faltan** (RP-30, se añaden al empezar la fase 2, con claves de prueba fijas y firmas deterministas RFC 6979): CPace (son los del borrador, B.3), secreto y huella de pareja, etiqueta mDNS, sesión, certificado de operación, propuesta, justificante, aviso de revocación, prueba de extensión con varias entradas y quitar una entrada de la huella.

Generados con `scripts/manuales/vectores_protocolo.py` (codificador propio comprobado contra `cbor2` en modo canónico). Valores de ejemplo: anfitrión `11…11` (32 bytes), `space_id` `0190f3a2b4c47d8e9a0b1c2d3e4f5061`, `epoch` `…5062`, raíz `…5063`, archivo `…5064`.

**Entrada 1 del registro** (crear `informe.md`):

```
cuerpo      a80101021b0000019ac9e7c10003582011111111111111111111111111111111
            111111111111111111111111111111110465637265617205500190f3a2b4c47d
            8e9a0b1c2d3e4f5064066a696e666f726d652e6d64076861706c696361646108
            01
génesis     1ac95d63b1309c2f308e3329f0b1114a3246c9805414db0e8b81ae21ba49b1ff
resumen     751c6ca02951671bb169df8c0d5962d62986011ff00097c2872d7c65a86d2d25
entry_hash  6a0d0e927123c1d7ad12b6c491313775137698f1a30d4984156c53f8f46b15f6
```

**Huella del catálogo** con la raíz y ese archivo:

```
proyección raíz     a601500190f3a2b4c47d8e9a0b1c2d3e4f5063036004020bf40cf50d01
proyección archivo  ac01500190f3a2b4c47d8e9a0b1c2d3e4f506402500190f3a2b4c47d8e9a
                    0b1c2d3e4f5063036a696e666f726d652e6d640401050106010701091904
                    d20a1b0000019ac9e7c1000bf40cf50d01
catalog_hash        96f903518b897fbde3d2f1eed28c0bd8b680c48683c50e9f3f4c0ea423366c1e
```

**Punto de control** (`seq` 1, `log_id` 1, `generation` 0), 185 bytes:

```
signed_bytes  aa00781861746d6f7370686572652d636865636b706f696e742d76310158201111
              111111111111111111111111111111111111111111111111111111111111025001
              90f3a2b4c47d8e9a0b1c2d3e4f506103500190f3a2b4c47d8e9a0b1c2d3e4f5062
              0400050106010758206a0d0e927123c1d7ad12b6c491313775137698f1a30d4984
              156c53f8f46b15f608582096f903518b897fbde3d2f1eed28c0bd8b680c48683c5
              0e9f3f4c0ea423366c1e091b0000019ac9e8ab60
hash_punto    94823c36194ba316239cef2a674b53544eeb09db1c54dc1b7fdfb3ea74cf1103
```

Lectura de los primeros bytes: `aa` = mapa de 10 pares; `00` = clave 0; `7818` = texto de 24 bytes; `61746d…7631` = `atmosphere-checkpoint-v1`; `01` = clave 1; `5820` = 32 bytes… La firma ECDSA no se muestra porque cambia en cada ejecución (lleva un número aleatorio).

## 6. Máquinas de estado

### 6.1 Emparejamiento

Ver 3.5.

### 6.2 Conexión con un par

| Estado | Evento | Acción | Siguiente |
|---|---|---|---|
| `sin_conexion` | El par aparece (mDNS o dirección guardada) y no hay conexión | Abre TCP + TLS (política normal) | `saludando` |
| `sin_conexion` | Llega una conexión del par | Acepta TLS | `saludando` |
| `saludando` | TLS correcto | `AUTH` e `IDENTIDAD` (2.2.1) | `autenticando` |
| `autenticando` | `IDENTIDAD` del otro válida | Cliente: envía `HELLO` | `hola` |
| `autenticando` | Ninguna etiqueta coincide (servidor), etiqueta o `IDENTIDAD` inválida, 10 s | Cierra sin enviar nada más; espera como en el fallo de TLS | `sin_conexion` |
| `saludando` | TLS falla o 5 s | Cierra; espera (1 s, doblando hasta 5 min, con ±20 % al azar) | `sin_conexion` |
| `hola` | `HELLO` correcto (los dos) | Aplica 2.3 (duplicadas) y 2.4, paso 6 | `activa` |
| `hola` | `ERROR` `version`/`capacidad`, o 10 s | Cierra; aviso visible si es `version` | `sin_conexion` (no reintenta hasta que cambie la versión de alguno) |
| `activa` | Hace falta transferir y no hay conexión de datos | El cliente abre la de datos (TLS, `AUTH`, `IDENTIDAD`, `DATA_HELLO`); el servidor envía `DATA_OPEN` | `activa` |
| `activa` | `DATA_OPEN` (cliente) | Abre la de datos si no hay una viva | `activa` |
| `activa` | 90 s sin recibir nada, error fatal, cierre del otro | Cierra control **y** datos; las pasadas y transferencias quedan a medias (se reanudan) | `sin_conexion` |
| `activa` | El par se revoca o suspende localmente | Cierra al momento | `sin_conexion` |
| `activa` | Se sale de una red "casa" | Cierra todo y deja de escuchar | `sin_conexion` |

### 6.3 Sincronización del catálogo: el miembro, por espacio

| Estado | Evento | Acción | Siguiente |
|---|---|---|---|
| `inactivo` | Sesión activa, `SPACE_STATE` activo, o `NOTIFY` con novedades | `SYNC_REQUEST` (con `reanudar` si hay una copia aparte a medias; con `testigo` si lo tiene) | `pidiendo` |
| `pidiendo` | `EPOCH_CHANGED` | Marca propuestas a rehacer (6.5.1); descarta la copia aparte | `pidiendo` (espera los lotes) |
| `inactivo`, `al_dia`, `recibiendo` o `esperando_punto` | `EPOCH_CHANGED` unilateral | Marca propuestas a rehacer; descarta la copia aparte; `SYNC_REQUEST` (RP-15) | `pidiendo` |
| `pidiendo` | Primer `SYNC_BATCH` con `reanudada = false` | Vacía la copia aparte antes de guardarlo | `recibiendo` |
| `pidiendo` o `recibiendo` | `SYNC_BATCH` válido | Lo guarda en la copia aparte; `ACK` con `lote_no` | `recibiendo` (o `comprobando` si `ultimo`) |
| `pidiendo` | `ERROR` `epoca` | Descarta la copia aparte; `SYNC_REQUEST` sin `epoch` ni `reanudar` | `pidiendo` |
| `pidiendo` | `ERROR` `sin_permiso` o `espacio_desconocido` | — | `inactivo` hasta un `SPACE_STATE` nuevo |
| `pidiendo` | `ERROR` `limite`, `ocupado` o `interno` | — | `inactivo`; reintenta con espera |
| `pidiendo` | `ERROR` `mal_formado` (o cualquier otro) | — | `error` |
| `comprobando` | — | Comprobaciones de árbol (4.2) | `esperando_punto` |
| `esperando_punto` | `CHECKPOINT` | Comprueba el punto (abajo) | `publicando` (con aviso si el registro no cuadra) o `error` |
| `publicando` | — | Cambia la réplica visible por la copia aparte de una vez; `last_seq = S`; guarda el testigo; `ACK` final; `RECEIPT` si toca (4.6) | `al_dia` |
| `al_dia` | `NOTIFY` con `seq > last_seq` **o con otra época** | `SYNC_REQUEST` | `pidiendo` |
| Cualquiera de la pasada | Lote inválido, árbol inválido | `ERROR` `mal_formado`; descarta la copia aparte; aviso | `error` |
| Cualquiera de la pasada | Corte de conexión o 60 s | Conserva la copia aparte y el cursor del último lote confirmado | `inactivo` |
| `error` | Nueva conexión, `NOTIFY` con otra época o `seq` mayor, o cada hora | Descarta copia aparte y testigo de esta época; `SYNC_REQUEST` sin `epoch`, con `last_seq = 0` (pasada completa desde cero). Espera entre intentos: 1 min, doblando hasta 24 h. Lo dice en la pantalla de estado (RP-09) | `pidiendo` |
| Cualquiera | `SPACE_STATE` retirado | 4.1 | `retirado` |

**Un nombre que este equipo no admite no invalida la pasada** (RP-09): si una entrada incumple 1.8 en este equipo pero el resto del árbol es correcto, entra en la copia aparte y en la huella del catálogo, pero no se muestra (ni sus descendientes), y la pantalla de estado la lista. Con la regla de 1.8 idéntica en los dos lados no debería pasar; si pasa, es un fallo de uno de los dos y no debe dejar el espacio parado. Los demás fallos de validación (árbol con ciclos o huérfanos, orden, límites) sí invalidan la pasada.

**Comprobar el punto de control** (en este orden; RP-06 y RP-07):

1. Firma (1.5) con la clave de identidad de `anfitrion`, que debe ser el anfitrión del espacio y el otro lado de la conexión; `proto`, `space_id` y `epoch` correctos; `seq = S`.
2. **Sin testigo** (primera sincronización de este espacio): se acepta (primer uso).
3. **Con testigo de la misma época:** `log_id ≥ testigo.log_id` y `seq ≥ testigo.seq`. Si `log_id` es igual, `log_head` también. Si es mayor, prueba de extensión (5.3.1) con `LOG_QUERY` modo 3.
4. **Con testigo de otra época:** prueba de extensión desde el testigo. Si sale bien, se acepta sin preguntar (el anfitrión no perdió nada de lo que este miembro vio). Si no sale bien, es un **registro que no cuadra** (abajo, `D-68`). **`EPOCH_CHANGED.motivo` y las claves 10 y 11 del punto nunca deciden**: solo sirven para el texto que se muestra.
5. **Anfitrión sustituido** (`D-31`): si el usuario de este equipo confirmó, después de guardar el testigo, que `anfitrion` sustituye al anfitrión anterior del espacio, la firma se comprueba con la clave del nuevo y la prueba de extensión se hace igual; si falla, también es un registro que no cuadra.
6. `catalog_hash` debe ser igual a la huella de la copia aparte (siempre, porque `seq = S`; salvo en modo perezoso, 4.2).

**Qué pasa si falla:**
- Firma o campos: `error` (puede ser un fallo del anfitrión; 6.3 dice cómo se reintenta).
- Prueba de extensión o regla 3: **registro que no cuadra** (`D-68`, que revisa `D-53`). El miembro **no bloquea la carpeta**:
  1. Guarda como prueba el testigo anterior y el punto nuevo (los dos firmados por el anfitrión) y lo anota en su registro.
  2. Publica la réplica recibida (si la huella del catálogo cuadra, regla 6), toma el punto nuevo como testigo y sigue funcionando con normalidad. Sus propuestas pendientes siguen su curso (si cambió la época, se rehacen, 6.5.1).
  3. Muestra en la carpeta un **aviso que no se cierra solo** hasta que el usuario lo mira: "El historial de «carpeta» en «alias» ha cambiado: lo que viste hasta el día X ya no coincide". Tiene dos acciones: **Ver qué cambió** (desde qué `log_id` dejan de coincidir y qué entradas, con `LOG_QUERY` modo 2 o 1 según permisos, y las revisiones perdidas si fue un retroceso) y **Dejar de confiar** (revoca al anfitrión, con desbloqueo local). Lo que el miembro envió y ya no está se puede recuperar de su archivo de enviados (ARQ 8.4).
- Huella del catálogo: se descarta la copia aparte y se pide una pasada completa; si la huella vuelve a no cuadrar, `error` (no se publica: lo recibido no es lo que el anfitrión firmó).

### 6.4 Sincronización del catálogo: el anfitrión, por miembro y espacio

| Estado | Evento | Acción | Siguiente |
|---|---|---|---|
| `quieto` | `SYNC_REQUEST` válido | Decide la pasada (4.2), toma la foto `S` (una foto fija; en pasadas completas, volcada a un archivo temporal sin mantener abierta la base, ARQ 7.2) | `enviando` |
| `enviando` | — | Envía el siguiente lote | `esperando_ack` |
| `esperando_ack` | `ACK` del lote | — | `enviando` o, si era el último, `cerrando` |
| `cerrando` | — | Envía `CHECKPOINT` y los `NOTICE` pendientes | `esperando_final` |
| `esperando_final` | `ACK` final | Guarda `last_seq` del miembro; anota en el registro de accesos | `quieto` |
| `esperando_final` | `LOG_QUERY` del mismo miembro y espacio | Lo atiende; el plazo de 60 s vuelve a empezar (la prueba de extensión puede tardar, RP-15) | `esperando_final` |
| `enviando` o `esperando_*` | Nuevo `SYNC_REQUEST` del mismo espacio | Abandona la pasada en curso y empieza la nueva (RP-15) | `enviando` |
| `esperando_*` | 60 s, `ERROR` o corte | Suelta la foto, pero recuerda su `seq_foto` | `quieto` |
| `quieto` | `ACK` final con la `seq_foto` de la última foto | Lo acepta igual que en `esperando_final` (llegó tarde) | `quieto` |
| `quieto` | El catálogo cambia | Programa `NOTIFY` (como mucho cada 250 ms) | `quieto` |

**Cambio de época en el anfitrión** (SEC-09): al abrir un espacio cuyo `seq` es menor que `hosted_spaces.max_seq_seen`, o al recibir un testigo válido con `seq` mayor (4.2), el anfitrión, antes de seguir: genera una `epoch` nueva; escribe en el registro una entrada `cambio_de_epoca` con la anterior, la nueva, el motivo y las revisiones perdidas; cierra como `OP_RESULT` 5 `epoca_cambiada` (con justificante) toda propuesta de la época anterior que estuviera pendiente de aprobación o esperando su subida, para que no se aplique dos veces cuando el miembro la rehaga (RP-20); crea un punto de control; y envía `EPOCH_CHANGED` a los miembros conectados. Los demás lo sabrán al conectar.

### 6.5 Propuestas

#### 6.5.1 En el miembro (bandeja de salida)

Los estados son los de ARQ 7.3 y `outbox.state`:

| Estado | Evento | Acción | Siguiente |
|---|---|---|---|
| `en_cola` | El usuario guarda otra vez el mismo archivo | Se sustituye el contenido; se conserva la versión base de la primera (DUD-33). **Solo en `en_cola`**: lo ya firmado no se toca | `en_cola` |
| `en_cola` | Hay conexión, el espacio está activo, es la siguiente por contador, su dependencia (si tiene) ya es final y aplicada | Si no está firmada: reserva el contador (`next_author_counter`, guardado antes de firmar), sustituye un `file_id` provisional por el definitivo si su dependencia era un `create`, firma (5.2) y guarda `signed_bytes`. `PROPOSE` | `enviando` |
| `en_cola` | Su dependencia terminó en conflicto o rechazada | — | `conflicto` (el usuario decide) |
| `enviando` o `retenida` | `PREFLIGHT` | Sube lo que falta (4.5) | `enviando` |
| Cualquiera | `OP_RESULT` final (1, 4 o 5) | **Manda siempre** (RP-16): guarda el justificante y pasa al estado que diga, aunque la propuesta estuviera en otro | según resultado |
| `enviando` | `ERROR` `sin_permiso` o `espacio_desconocido` | — (RP-16) | `retenida` hasta un `SPACE_STATE` nuevo; si el espacio queda retirado, lo que decida el usuario (DUD-25) |
| `enviando` | `ERROR` `capacidad` | Anota | `retenida` hasta otra sesión |
| `enviando` | `OP_RESULT` 1 | Comprueba y guarda el justificante; pasa a `sent`; el contenido cambia de papel a `enviado` sin copiarse (INV-10) | (sale de la bandeja) |
| `enviando` | `OP_RESULT` 2 | — | `retenida` |
| `enviando` | `OP_RESULT` 3 | — | `pendiente_aprobacion` |
| `enviando` | `OP_RESULT` 4 | Guarda el justificante; avisa | `conflicto` |
| `enviando` | `OP_RESULT` 5 | Guarda el justificante; el contenido se conserva | `rechazada` |
| `enviando` | `ERROR` `epoca`, o `EPOCH_CHANGED` | Tras la pasada completa, **rehace**: crea una propuesta nueva (`op_id` y contador nuevos, época nueva) sobre el catálogo nuevo, buscando la entrada por `file_id` o por ruta, con la misma versión base; si la entrada ya no existe, la convierte en un `create` con nombre de conflicto. La vieja sale de la bandeja (ARQ 7.3, SEC-24) | (la nueva, `en_cola`) |
| `enviando` | `ERROR` `clave_caducada` | Vuelve a firmar los mismos campos con la clave actual (mismo `op_id` y contador) | `enviando` |
| `enviando` | `ERROR` `limite`, `ocupado`, `interno`; `contenido_distinto` la primera vez | Espera `reintentar_en` o 1 s doblando hasta 5 min | `retenida` |
| `enviando` | `ERROR` `firma`, `mal_formado`, `identificador_reutilizado`, `contador_repetido`, `destino`, `dependencia`; `contenido_distinto` la segunda vez | Anota (es un fallo propio o una alteración); el contenido se conserva | `rechazada` (motivo `error_interno`) |
| `enviando` | Corte de conexión | — | `enviando` (se reenvía al conectar) |
| `retenida` o `pendiente_aprobacion` | Nueva sesión, o pasa `reintentar_en` | Reenvía **los mismos bytes** | `enviando` |
| `pendiente_aprobacion` | `OP_RESULT` unilateral | Como en `enviando` | según resultado |
| `pendiente_aprobacion`, `retenida` o `en_cola` | El usuario retira | `WITHDRAW` si ya se envió; si no, la borra sin más | (sale de la bandeja) |
| `conflicto` o `rechazada` | El usuario resuelve | Según la interfaz (fase 4) | — |

Al conectar, el miembro primero sincroniza el catálogo y después reenvía, en orden de contador, todas las propuestas en `enviando`, `retenida` y `pendiente_aprobacion` (ARQ 7.3, entrega 1).

#### 6.5.2 En el anfitrión, al recibir `PROPOSE`

En este orden; en cuanto un paso falla, se responde y se para:

| Paso | Comprobación | Si falla |
|---|---|---|
| 1 | `propuesta` es `Firmado`; `signed_bytes` canónicos (1.2); `proto` correcto | `ERROR` `mal_formado` / `firma` |
| 2 | `autor` = el par de la conexión, activo [P-12] | `ERROR` `sin_permiso` |
| 2b | **Ya conocida** (RP-14, RP-18): se busca `(autor, space_id, op_id)`. Si hay una guardada con el mismo `hash_propuesta`, o con unos `signed_bytes` iguales salvo la clave 19 (la misma propuesta firmada de nuevo), se responde lo guardado (resultado final, estado actual si está pendiente, o un `PREFLIGHT` nuevo con lo que falta si espera la subida) **sin mirar la caducidad**: esos bytes ya se comprobaron al guardarlos. Si hay una marca de retirada (4.4 `WITHDRAW`), se responde ese resultado. Si el `op_id` está guardado con otra propuesta distinta | `ERROR` `identificador_reutilizado` |
| 3 | `clave` (5.1): firmada por la identidad de `autor`, fechas válidas, vigente según 5.2. `numero` es **informativo**: no se exige que crezca (RP-23) | `ERROR` `firma` / `clave_caducada` |
| 4 | Firma de la propuesta con `clave.clave`, `s` bajo | `ERROR` `firma` |
| 5 | `anfitrion` = este equipo; `space_id` alojado | `ERROR` `destino` |
| 6 | Regla general de 4.0 (miembro, estado, `epoch`) | `ERROR` `sin_permiso` / `espacio_desconocido` / `epoca` |
| 7 | (Sin uso: la búsqueda de propuestas ya conocidas es el paso 2b) | — |
| 8 | `(autor, space_id, contador)` ya usado por otro `op_id` | `ERROR` `contador_repetido` |
| 9 | Campos según el tipo (5.2) y, en `create`, según `clase`; longitudes y límites. Lo que depende de si la entrada **existente** es archivo o carpeta se comprueba en el paso 15 (RP-27) | `ERROR` `mal_formado` |
| 10 | Ritmo del miembro (`ritmo`) y 32 en vuelo | `ERROR` `limite` |
| 11 | `depende_de`: debe ser un `op_id` del mismo autor ya resuelto | `ERROR` `dependencia` |
| 12 | Espacio congelado o no disponible | `OP_RESULT` 2 (`congelado` / `no_disponible`) |
| — | **A partir de aquí la propuesta queda guardada** con su `hash_propuesta` | |
| 13 | Dependencia terminada en conflicto o rechazada | `OP_RESULT` 5 `dependencia_fallida` |
| 14 | Nombre de destino según 1.8 | `OP_RESULT` 5 `nombre_invalido` |
| 15 | Entradas referidas existen (`file_id`, `destino_padre`, versiones), salvo los casos de 7.4 que lo resuelven; y los campos que dependen de la clase de la entrada casan con ella (si no, `OP_RESULT` 5 `clase_distinta`). `version_restaurar` debe ser una versión de ese `file_id` que el autor pueda ver: con `history_since_join`, una versión creada antes de su alta **se trata como inexistente** (RP-13) | `OP_RESULT` 5 `no_existe` (el mismo motivo, para no revelar que existe) |
| 16 | Permisos **por efecto** (ARQ 9.4, SEC-12) | `OP_RESULT` 5 `sin_permiso` |
| 17 | ¿Toca algo protegido (ARQ 9.4), o el miembro tiene `revisar_cambios` (1.9)? | `OP_RESULT` 3 y `NOTICE` 3; espera al propietario |
| 18 | Si lleva contenido y no está completo en `staging`: cuota, disco | `OP_RESULT` 2 `cuota` / `disco_lleno` |
| 19 | Si lleva contenido y falta | `PREFLIGHT`; la aplicación sigue al completar la subida |
| 20 | Archivo en uso en el anfitrión | `OP_RESULT` 2 `en_uso` |
| 21 | Aplicar, en una transacción con confirmación completa: reglas de conflicto de ARQ 7.4, entrada en el registro con `signed_bytes` y firma, resultado guardado, huella del catálogo actualizada | `OP_RESULT` 1 o 4 con justificante |

Las retenidas por los pasos 12, 18 y 20 **no** cuentan como guardadas: si el miembro repite, se vuelve a evaluar. Su contador tampoco se da por gastado hasta que la propuesta tenga un resultado guardado.

**Esperando la subida (RP-18).** Una propuesta que recibió `PREFLIGHT` está guardada en estado "subida": cuenta entre las 32 en vuelo; un `PROPOSE` repetido recibe un `PREFLIGHT` nuevo con lo que falta; `WITHDRAW` la cierra como 5 `retirada`; `contenido_distinto` la borra; y al llegar `caduca` se borra todo (lo subido, el registro y su contador) y deja de contar. Después de borrada, un `PROPOSE` con los mismos bytes empieza de cero.

**Al aprobar o denegar** (propietario, con desbloqueo local): se repiten el paso 6 (época), los pasos 14 a 16 (incluida la regla de `history_since_join`) y 18 a 21 con el estado de ese momento (los permisos se comprueban al aplicar, ARQ 9.4). Si el autor perdió el permiso o fue revocado, `OP_RESULT` 5.

### 6.6 Transferencias

**Descarga** (miembro, tabla `transfers`):

| Estado | Evento | Acción | Siguiente |
|---|---|---|---|
| `en_cola` | Hay conexión de datos | Flujo nuevo; `GET_CONTENT` (o `RESUME` si ya tiene tramos) | `en_curso` |
| `en_curso` | `CONTENT_BLOCK` | Comprueba `n` (pedido y en orden) y longitud; escribe; marca el tramo | `en_curso` |
| `en_curso` | Fin del flujo con todos los tramos | BLAKE3 del total | `hecha` o `fallida` |
| `en_curso` | Fin del flujo sin todos, corte, `CANCEL` | Conserva los tramos | `en_pausa` |
| `en_curso` | `ERROR` `version_no_disponible` | — | `fallida` (no reintenta hasta que cambie el catálogo) |
| `en_curso` | `ERROR` `contenido_cambiado`, o hash final distinto | Borra los tramos; pide sincronizar el catálogo; si la versión actual cambió, reintenta con la nueva; si no cambió, reintenta **una** vez y después `fallida` | `en_cola` o `fallida` |
| `en_pausa` | Vuelve la conexión | `RESUME` | `en_curso` |

**Subida**: igual en sentido contrario, empezando por el `PREFLIGHT`; reanudar es volver a enviar el mismo `PROPOSE` y subir los `faltan` que diga el anfitrión. El anfitrión borra de `staging` lo que pase de `caduca`.

### 6.7 Revocación y testigo

**Quien revoca** (con desbloqueo local y firma de administración): firma un registro de par con estado `revocado` (5.6); cierra al momento las conexiones con el revocado; firma el aviso (5.5) con la identidad y lo envía a todos los pares conectados y, a los demás, al conectar.

**Quien recibe `REVOCATION`:**

1. Comprueba la firma con la identidad de `emisor`, que **debe ser un par activo suyo**. Si no lo es, lo descarta sin reenviarlo.
2. Si ya tiene un aviso con ese `aviso_id`, no hace nada más. Si tiene uno del mismo emisor y revocado con `emitido` menor, lo sustituye.
3. Si `revocado` es un par suyo activo, queda **suspendido** al momento, **sin firmar nada** (RP-10): la suspensión no es un registro de par, sino el hecho de que exista en `revocations` un aviso válido que lo nombra, de un emisor que es par activo, sin decisión del usuario. Mientras dure, el par no supera `AUTH` (2.2.1: su secreto no se prueba) y se cierran sus conexiones: sin catálogo ni contenido. El equipo avisa al usuario, que **confirma** (firma un registro de par `revocado`, 5.6) o **descarta** (firma un registro `activo` con `numero` mayor y marca el aviso como descartado). Ambos con desbloqueo local, porque firman un registro de par. No revoca solo, para que un equipo comprometido no pueda usar avisos falsos para sabotear (ARQ 9.2).
4. Si `revocado` es él mismo: lo anota y lo muestra; no hace nada más.
5. Lo guarda y lo reenvía a sus pares al conectar (2.4, paso 6), salvo al emisor y al revocado.

**Con motivo `sustituido`** y `sustituto` presente, la interfaz ofrece directamente "este equipo sustituye a…" (`D-31`), que también exige desbloqueo local.

## 7. Errores: qué hace cada lado

### 7.1 Códigos de `ERROR`

"Fatal" = quien lo envía cierra la conexión justo después. En la columna del receptor, "reintenta" quiere decir con espera creciente (1 s, doblando hasta 5 min, ±20 % al azar) salvo que el error traiga `reintentar_en`.

| Nº | Código | Fatal | Quién lo envía y cuándo | Qué hace quien lo envía | Qué hace quien lo recibe |
|---|---|---|---|---|---|
| 1 | `mal_formado` | Sí en el saludo y en tramas ilegibles; no en una petición concreta | Cualquiera: CBOR inválido, tipo o longitud de campo erróneos, campo obligatorio ausente o prohibido presente, lote fuera de orden | Anota; descarta el mensaje | Anota. Es un fallo de programa o una alteración: no reintenta lo mismo. Si es su propuesta, 6.5.1 |
| 2 | `protocolo` | Sí | Cualquiera: mensaje antes de `HELLO`, `IDENTIDAD` o `DATA_HELLO` inválidos, tipo en la conexión equivocada. (Una etiqueta de `AUTH` que no coincide no recibe `ERROR`: se cierra sin enviar nada) | Cierra | Cierra y reconecta con espera |
| 3 | `version` | Sí | Servidor en `HELLO` | Cierra | Aviso visible; no reintenta hasta que cambie la versión de alguno |
| 4 | `capacidad` | Solo en `HELLO` | Cualquiera: falta una obligatoria, o un mensaje de capacidad no acordada | — | Si es en `HELLO`, como `version`. Si no, la función que lo necesitaba no está disponible con ese equipo |
| 5 | `sin_permiso` | No | Anfitrión: falta el permiso o el par no es miembro activo | Anota el intento | Actualiza la interfaz; no reintenta hasta un `SPACE_STATE` nuevo |
| 6 | `espacio_desconocido` | No | Anfitrión: no aloja ese espacio, o está retirado o archivado | — | Marca el espacio como no disponible y espera `SPACE_STATE` |
| 7 | `epoca` | No | Anfitrión: la `epoch` del mensaje no es la actual | — | Pasada completa (`SYNC_REQUEST` con su época vieja) y, para propuestas, rehacer (6.5.1) |
| 8 | `demasiado_grande` | Sí | Cualquiera: trama mayor que el límite | Cierra sin leer el resto | Anota; reconecta con espera |
| 9 | `limite` | No | Anfitrión: ritmo, 32 en vuelo, 32 peticiones | — | Reintenta tras `reintentar_en` |
| 10 | `version_no_disponible` | No | Anfitrión en `GET_CONTENT`/`RESUME`: versión que no es de ese archivo, hash o tamaño distintos, contenido no conservado | — | Descarga `fallida`; sincroniza el catálogo |
| 11 | `contenido_distinto` | No | Anfitrión: el BLAKE3 de lo subido no coincide | Borra lo subido; no guarda la propuesta | 6.5.1: reintenta una vez; después, `rechazada` |
| 12 | `transferencia_desconocida` | No | Anfitrión en `PUT_CONTENT`: `transfer_id` caducado o que no casa con la propuesta | — | Reenvía el `PROPOSE` para obtener un `PREFLIGHT` nuevo |
| 13 | `ocupado` | No | Anfitrión: no puede atender ahora (disco del espacio no montado, base bloqueada) | — | Reintenta |
| 14 | `interno` | No | Cualquiera: fallo propio inesperado | Anota con detalle local | Reintenta |
| 15 | `desconocida` | — | Reservado (ya no se usa: ver RP-19) | — | Como `interno` |
| 16 | `firma` | No | Anfitrión o miembro: firma inválida, `s` alto, `signed_bytes` no canónicos, clave desconocida en lo firmado | Anota (posible alteración); no guarda nada | Propuesta: `rechazada` (`error_interno`), 6.5.1 |
| 17 | `identificador_reutilizado` | No | Anfitrión: `op_id` conocido con otro `hash_propuesta` | No guarda nada | Como `firma` |
| 18 | `clave_caducada` | No | Anfitrión: certificado de operación fuera de plazo (5.2) | No guarda nada | Vuelve a firmar con la clave actual |
| 19 | `contador_repetido` | No | Anfitrión: contador usado por otro `op_id` | No guarda nada | Como `firma` |
| 20 | `destino` | No | Anfitrión: `anfitrion` no es él o no aloja `space_id` | No guarda nada | Como `firma` |
| 21 | `dependencia` | No | Anfitrión: `depende_de` desconocido o sin resolver | No guarda nada | Como `firma` (el miembro nunca debería enviarla así) |
| 22 | `contenido_cambiado` | No | Anfitrión en una descarga: el archivo cambió en disco mientras se enviaba | Corta el flujo | 6.6 |

Un código desconocido se trata como `interno`.

### 7.2 Motivos de `OP_RESULT`

| Nº | Motivo | Estado | Qué ve el usuario y qué hace el miembro |
|---|---|---|---|
| 1 | `cuota` | 2 retenida | "Sin espacio en tu cuota"; reintenta al conectar o tras `reintentar_en` |
| 2 | `disco_lleno` | 2 | "El equipo que guarda la carpeta no tiene espacio"; igual |
| 3 | `en_uso` | 2 | "El archivo está abierto en el otro equipo"; reintenta |
| 4 | `congelado` | 2 | "La carpeta está congelada"; espera `SPACE_STATE` activo |
| 5 | `no_disponible` | 2 | "La carpeta no está disponible"; igual |
| 10 | `copia_en_conflicto` | 4 conflicto | Se creó una copia en conflicto (`copia_id`); ARQ 7.4 |
| 11 | `cambio_desde_tu_vista` | 4 | `delete` o vuelta a versión sobre una versión superada: no se hizo; ARQ 7.4 |
| 12 | `nombre_ocupado` | 4 | `move` a un nombre ocupado: no se hizo |
| 20 | `sin_permiso` | 5 rechazada | Permisos por efecto (ARQ 9.4) |
| 21 | `nombre_invalido` | 5 | ARQ 9.7 |
| 22 | `no_existe` | 5 | La entrada, la carpeta de destino o la versión no existen y 7.4 no lo resuelve |
| 23 | `dependencia_fallida` | 5 | Su dependencia acabó en conflicto o rechazada |
| 24 | `retirada` | 5 | El autor la retiró (`WITHDRAW`) |
| 25 | `denegada` | 5 | El propietario no la aprobó |
| 26 | `epoca_cambiada` | 5 | Estaba pendiente cuando el anfitrión cambió de época; el miembro la rehace (6.5.1) (RP-20) |
| 27 | `clase_distinta` | 5 | Un campo que depende de si la entrada es archivo o carpeta no casa con ella (RP-27) |

`error_interno` no es un motivo del anfitrión: es el que pone el miembro en su propia bandeja cuando recibe un `ERROR` de los que indican fallo o alteración (6.5.1).

**En todos los casos el contenido propuesto se conserva** en el miembro (ARQ 7.3) o como copia en conflicto en el anfitrión (ARQ 7.4, INV-04).

## 8. Modelo de amenazas en las tres direcciones (ARQ 9.1, SEC-38)

Parte de ARQ 9.1: los equipos emparejados son de un núcleo de confianza, pero cualquiera puede estar infectado o ser robado, y la red de casa tiene dispositivos que no lo son. Fuera del alcance: quien controla como administrador el anfitrión, y un miembro que conserva lo que ya descargó (H-11). Como cada equipo es anfitrión y miembro a la vez, **cada lado valida todo lo que recibe** (INV-05).

### 8.1 De la red hacia cualquier equipo

Atacante: un dispositivo de la red de casa (televisor, invitado, equipo infectado no emparejado) que ve el tráfico, puede enviar paquetes y puede hacerse pasar por otra dirección.

| Ataque | Defensa | Apartado | Lo que queda |
|---|---|---|---|
| Escuchar el tráfico | TLS 1.3 con un único conjunto de algoritmos | 2.2 | Tamaños y momentos de los mensajes (análisis de tráfico) |
| Hacerse pasar por un par | Identidad fijada: el ID sale de la clave de identidad, que firma el certificado de conexión, cuya clave firma la sesión atada a esta conexión | 2.2.1 | — |
| Copiar el certificado de un par | Sin la clave privada del certificado de conexión no puede firmar la sesión | 2.2.1 | — |
| Intermediario en el emparejamiento | CPace atado al valor exportado de **esa** conexión TLS y a los dos ID, que cada uno firmó sobre esa conexión; confirmación en los dos sentidos (TT-0.07: un intermediario que reenvía todo no consigue emparejar) | 3 | Un intento por código: 3 entre 10⁸ por ventana |
| Adivinar el código | Un fallo quema el código; tres cierran la ventana | 3.2 | — |
| Quemar los códigos (denegación) | Ninguna en la v1: un dispositivo de la red puede cerrar la ventana | 3.2 | **Abierto** (SEC-03, 6), fase 2 |
| Rastrear un equipo por mDNS | Nombre aleatorio cada hora y etiquetas que solo reconocen los pares | 2.1 | Se ve cuántos pares tiene y que hay un Atmosphere |
| Saber cuándo se empareja | El anuncio de emparejamiento no lleva nombre ni ID | 2.1 | Se ve que alguien está emparejando |
| Sacar información antes de autenticar (RP-01) | El saludo TLS lleva un certificado efímero que no identifica a nadie; la identidad solo se muestra a quien demuestra el secreto de pareja (`AUTH`); sin SNI ni ALPN; el `HELLO` va dentro | 2.2, 2.2.1 | Se ve que hay un servicio TLS en ese puerto. Durante una ventana de emparejamiento, A muestra su identidad a quien se conecte al puerto de emparejamiento |
| Agotar recursos sin autenticar | 8 conexiones a medias (2 por IP), saludo de 5 s, tramas comprobadas antes de reservar memoria | 1.1, 1.7 | Puede llenar esos 8 huecos y retrasar conexiones legítimas |
| Repetir tráfico grabado | TLS sin reanudación ni datos tempranos | 2.2 | — |
| Rebajar la versión o los algoritmos | No se negocian algoritmos sueltos; la versión se acuerda dentro de TLS | 2.2, 2.4 | — |
| Abrir una conexión de datos ajena | `AUTH` + `IDENTIDAD` del mismo par, con el token de una sesión de control viva | 2.3 | — |
| Fuera de casa | Sin anuncio ni puerto abierto fuera de redes "casa" | 2.1 | Una red "casa" suplantada (misma puerta de enlace y SSID) haría anunciar al portátil; seguiría sin poder autenticarse |

### 8.2 Del miembro hacia el anfitrión

Atacante: un equipo emparejado y miembro de un espacio, comprometido (o con un programa malicioso en la sesión del usuario), que intenta cambiar más de lo que puede, rehacer cambios o tumbar al anfitrión.

| Ataque | Defensa | Apartado | Lo que queda |
|---|---|---|---|
| Repetir una propuesta ya aplicada | `op_id` + `hash_propuesta` guardados; contador único | 5.2, 6.5.2 | — |
| Llevar una propuesta a otro anfitrión, espacio o época | El destino va firmado | 5.2 | — |
| Firmar como otro miembro | La propuesta lleva su certificado; el autor debe ser el par de la conexión | 5.1, 5.2 | — |
| Usar una clave de operación robada | Sirve 24 h + 7 días, y solo desde la conexión del propio equipo | 5.2 | Con el equipo comprometido, puede firmar lo que quiera dentro de sus permisos (ARQ 9.1) |
| Cambiar más de lo permitido | Permisos por efecto, comprobados al aplicar; protegidas requieren aprobación | 6.5.2 | — |
| Rutas y nombres maliciosos | Validación en el anfitrión (ARQ 9.7); operaciones por manejador | 6.5.2 | — |
| Subir más de lo anunciado o llenar el disco | Preflight con cuota y espacio libre antes de aceptar bytes; tamaño exacto; `staging` con caducidad | 4.5 | Con cuotas desactivadas (por defecto, ARQ 9.1) puede llenar el disco dentro de lo que su permiso permite |
| Averiguar si el anfitrión tiene un contenido | El anfitrión nunca dice si ya lo tiene: siempre pide la subida completa (P-15) | 4.4 | — |
| Ver hashes sin `leer` | El catálogo no los lleva; la huella del catálogo no los incluye | 4.2, 5.3.2 | — |
| Forzar cambios de época para todos | Solo con un punto de control firmado por el propio anfitrión con `seq` mayor | 4.2 | — |
| Inundar de mensajes | 32 peticiones y 32 propuestas en vuelo; ritmo por miembro; tramas limitadas | 1.7 | Sin `ritmo` configurado, el límite es el del propio anfitrión |
| Enviar avisos de revocación falsos | Solo suspenden si el emisor es par del que recibe; la revocación la confirma una persona | 6.7 | **Un par comprometido puede suspender a otros hasta que el usuario lo descarte** (sabotaje recuperable) |
| No firmar justificantes | — | 4.6 | El anfitrión tiene menos pruebas de lo que recibió ese miembro |
| Contenido malicioso | El anfitrión nunca ejecuta ni interpreta lo recibido (ARQ 9.1) | — | Lo abre un usuario |
| Ransomware en el miembro | Freno de cambios masivos (`D-44`), versiones anteriores intactas | ARQ 6 | — |

### 8.3 Del anfitrión hacia el miembro

Atacante: el equipo que guarda un espacio, con fallos o comprometido, que intenta escribir fuera de la carpeta del miembro, engañarle sobre el catálogo o reescribir lo que ya le mostró.

| Ataque | Defensa | Apartado | Lo que queda |
|---|---|---|---|
| Nombres o rutas que salgan de la réplica | El miembro valida nombres, árbol sin ciclos ni huérfanos, rutas de 200 caracteres; la réplica se basa en `parent_id`; descargas por manejador | 4.2, ARQ 9.7 | — |
| Árbol incoherente a la vista | Copia aparte, comprobada entera antes de publicar (INV-08) | 6.3 | — |
| Catálogos enormes o lotes eternos | 1 000 entradas o 256 KiB por lote; 5 millones de entradas; 60 s por mensaje | 1.7 | Puede obligar a descargar un catálogo grande |
| Reescribir el pasado | Testigo + prueba de extensión del registro | 5.3.1, 6.3 | Si nadie vio aún algo, el anfitrión puede cambiarlo (ARQ 9.5) |
| Mostrar a cada miembro un catálogo distinto | Huella del catálogo firmada en el punto de control; los justificantes `sincronizado` guardan qué punto confirmó cada uno | 5.3.2, 5.4 | Cada miembro solo ve lo suyo; comparar entre miembros no es automático en la v1 |
| Servir otro contenido | BLAKE3 del total contra el hash del catálogo | 4.5 | Si el anfitrión miente también en el catálogo, el miembro recibe ese contenido (el anfitrión es la autoridad) |
| Negar haber aplicado un cambio | Justificante firmado en cada resultado final | 5.4 | Puede tenerla retenida para siempre sin firmar nada |
| Forzar resincronizaciones completas | — | 4.2 | **Puede hacerlo**: cuesta tiempo y red. La interfaz avisa si pasa más de 3 veces en un día |
| Engañar con avisos | `NOTICE` y `ERROR` sin texto libre; los nombres que se muestran son los de la réplica, validados | 4.6 | — |
| Apropiarse del espacio de otro anfitrión (RP-05) | Los espacios remotos se identifican por `(anfitrión, space_id)`; cada carpeta nueva la acepta el usuario | 4.1 | Un par puede ofrecer una carpeta con el mismo nombre que otra; el usuario ve quién la ofrece |
| Retroceder o reescribir el catálogo | Cada pasada cierra con un punto de `seq = S`, así que el testigo cubre todo lo que el miembro vio; si el registro no lo continúa, el miembro guarda las dos firmas como prueba, sincroniza y avisa al usuario (`D-68`) | 4.2, 6.3 | No se impide: un anfitrión comprometido puede reescribir lo que el miembro vio, pero queda probado y a la vista. El usuario puede dejar de confiar en él |
| Engañar con un cambio de época sin firmar | `EPOCH_CHANGED.motivo` nunca decide; solo la prueba de extensión (RP-07) | 6.3 | — |
| Recuperar versiones anteriores a la alta del miembro con `restore` | `history_since_join` también en `version_restaurar` (RP-13) | 6.5.2 | — |
| Leer lo que el miembro no propone | El anfitrión solo recibe lo que el miembro envía | — | — |

## 9. Decisiones que pide este documento

Lo que no estaba decidido en la arquitectura, o que la cambia. Cada punto lleva la propuesta con la que está escrito el texto. **Pendientes de decisión de los autores.** "Cambia el diseño" = contradice o amplía lo que dicen ARQ, `DECISIONES.md` o MODELO-DATOS; "concreta" = rellena un hueco sin contradecir nada.

| Nº | Qué | Propuesta | Tipo | Afecta a |
|---|---|---|---|---|
| P-1 | Qué clave firma los justificantes | **Decidido: `D-67`** (2026-11-28). La de **operación**, no la de identidad: uno por propuesta aplicada sería un minuto de chip por cada 5 000 | Cambia el diseño | ARQ 9.2 (tabla de claves), 9.5 |
| P-2 | Qué es `catalog_hash` | **Decidido** (2026-11-28). LtHash16 sobre la vista compartida sin hashes de contenido, actualizado entrada a entrada | Concreta (criptografía nueva combinada: revisar en la fase 2 con tests y, si se puede, con alguien de fuera) | ARQ 7.2, MODELO-DATOS (estado de 2 KB por espacio en anfitrión y réplica) |
| P-3 | Cómo comprueba el miembro que el registro continúa | **Decidido** (2026-11-28). Cadena de 5.3.1 y prueba con resúmenes (`LOG_QUERY` modo 3) | Concreta | ARQ 7.2, 9.5 |
| P-4 | Cómo se asocian las dos conexiones | **Decidido** (2026-11-28). Token de la sesión de control + mismo par + una sola de datos | Concreta (deja cerrado lo que `D-61` dejó abierto) | `D-61` |
| P-5 | Cuándo se firma una propuesta y qué pasa si caduca la clave | **Decidido** (2026-11-28). Al enviarla; el anfitrión tolera 7 días; si no, se vuelve a firmar. Las dependientes se firman y envían cuando su dependencia es final | Concreta | ARQ 7.3, `outbox` |
| P-6 | Tras un retroceso del anfitrión | **Decidido: `D-68`** (2026-11-28, revisa `D-53`). Si la prueba de extensión no cuadra, el miembro guarda las firmas como prueba, sincroniza y muestra un aviso con "Ver qué cambió" y "Dejar de confiar"; no bloquea la carpeta | Cambia el diseño (ARQ 7.2 solo hablaba de resincronizar) | ARQ 7.2, `D-53` |
| P-7 | Un miembro con `last_seq` mayor que el anfitrión | **Decidido** (2026-11-28). Solo provoca cambio de época si presenta un punto de control firmado por el anfitrión que lo demuestre | Cambia el diseño (endurece SEC-09) | ARQ 7.2 |
| P-8 | Revocación | **Decidido** (2026-11-28). Aviso firmado con la **identidad**; los suspendidos y revocados no superan `AUTH`; la suspensión no necesita firma (es el aviso pendiente); solo se actúa sobre avisos de pares propios | Cambia el diseño (ARQ 9.2 no decía la clave; `D-60` impide la de administración) | ARQ 9.2, `revocations` |
| P-9 | Cambios de esquema | **Decidido** (2026-11-28): se hacen en el set I, con migración probada (esquema v1.2). `receipts` (los dos): tipos `resultado`, `sincronizado`, `descargado`, `exportado` (hoy no coinciden entre `space.sqlite` y `device.sqlite`, y `servido` no se usa); `witness`: añadir `log_id`; `revocations`: `aviso_id` y `emitido`, unicidad por `aviso_id`; `peers` y `members`: `admin_numero`, `admin_alg`; `members`: `review_changes` (`D-66`); anfitrión: estado de la huella del catálogo, último `ACK` por miembro, contador de `NOTICE` por miembro y la entrada `cambio_de_epoca`; `remote_spaces`: clave `(host_device_id, space_id)` (P-18) y su uso en `outbox`, `witness`, `sent`, `blob_roles` y las réplicas; `log` del espacio: el cuerpo usa el ID completo del equipo | Cambia el diseño (esquema v1.1 → v1.2) | MODELO-DATOS, `esquema/*.sql` (fase 1 o TT-0.13) |
| P-10 | Dos conexiones de control a la vez | **Decidido** (2026-11-28). Gana la del cliente con ID menor; con el mismo cliente, la más nueva | Concreta | — |
| P-11 | Campo `clase` en `create` y mensajes añadidos | **Decidido** (2026-11-28). Sí: `create` debe decir si es archivo o carpeta. Mensajes añadidos: `ERROR`, `PING`, `PONG`, `CHILDREN`, `HISTORY`, `TRASH`, `LOG_PAGE`, `CANCEL`, `DATA_HELLO`, `PAIR_INFO`, `PAIR_DONE` | Concreta | ARQ 7.3, 7.6 |
| P-12 | Autor y vista compartida | **Decidido** (2026-11-28). El autor de una propuesta debe ser el par de la conexión (sin entregas indirectas hasta la fase 6). Un archivo no se comparte si una carpeta antecesora tiene nombre no válido | Concreta | ARQ 7.3, MODELO-DATOS (`shareable`) |
| P-13 | Forma de las firmas | **Decidido** (2026-11-28). `s` bajo obligatorio | Concreta | Fase 1 (claves) |
| P-14 | Versión de Unicode para `name_key` | **Decidido** (2026-11-28). Mayúsculas y minúsculas no distinguen dos nombres (INV-11); 15.1, fija en la versión del protocolo | Concreta | ARQ 9.7 |
| P-15 | Evitar subir lo que el anfitrión ya tiene | **Decidido** (2026-11-28): no se comprueba. Siempre se sube el contenido completo; el almacén ya deduplica por bloques | Concreta | ARQ 7.3 |
| P-16 | Texto en avisos | **Decidido** (2026-11-28). Ninguno: `NOTICE` y `ERROR` llevan códigos | Concreta | ARQ 7.6, SEC-08 |
| P-17 | La identidad no viaja en el saludo TLS (RP-01) | **Decidido: `D-64`** (2026-11-28). Certificado TLS efímero; dentro del canal, `AUTH` con el secreto de pareja e `IDENTIDAD` con la cadena y una firma de la clave de conexión sobre el valor exportado | **Cambia el diseño**: el verificador TLS de TT-0.08 (`net/src/tls.rs`) se rehace en la fase 2; el emparejamiento envía la identidad en un mensaje | ARQ 9.1, 9.2, 9.3, `D-61`, SEC-10, SEC-20 |
| P-18 | Identificar los espacios remotos (RP-05) | **Decidido: `D-65`** (2026-11-28). Por `(anfitrión, space_id)`, y el usuario acepta cada carpeta que le comparten | **Cambia el diseño** (un paso más en la interfaz; esquema: clave de `remote_spaces`) | ARQ 7.2, INTERFAZ, MODELO-DATOS |
| P-19 | Implicaciones de los permisos (RP-11) | **Decidido** (2026-11-28). Todo permiso exige `ver`; `auditar` exige `leer`. Coherente con los perfiles de `D-66` | Concreta (ARQ 9.4 no lo decía) | ARQ 9.4, `members` |
| — | Perfiles de permisos y revisión de cambios | **Decidido: `D-66`** (2026-11-28, idea del usuario). Cinco perfiles sobre los bits existentes (añadir y modificar son el mismo permiso) e interruptor por miembro "automática" / "revisar antes de aplicar" | Cambia el diseño (interfaz; campo nuevo firmado en `members`) | ARQ 9.4, INTERFAZ, MODELO-DATOS |

**Hallazgos medios y bajos de la revisión.** La revisión independiente ([revisiones/REVISION-PROTOCOLO.md](revisiones/REVISION-PROTOCOLO.md)) dejó 15 medios (RP-14 a RP-28) y 9 bajos (RP-29 a RP-37). Los autores los aceptaron todos, incluido RP-25 (2026-11-28), y están aplicados en este texto; cada cambio cita su `RP-nn`.

**Nota sin decisión:** los tramos no llevan hash propio (4.5). Con BLAKE3 se podría comprobar cada tramo al llegar (es un árbol), lo que permitiría descartar solo el tramo malo en vez de todo el archivo. Queda como mejora; no cambia los mensajes si se añade con una capacidad nueva.

**Para la fase 2 (sin decidir aquí):** la librería CBOR (ninguna está aún en `Cargo.lock`; debe permitir la comprobación de 1.2) y la de mDNS.

## 10. Qué no cubre esta versión

- **Nodo 24/7 (fase 6):** `HOST_MOVED`, espejo y buzón, y las entregas indirectas de propuestas.
- **iPhone (fase 7):** el detalle de la réplica perezosa.
- **Denegación del emparejamiento** (SEC-03, 6): un dispositivo de la red puede quemar los códigos.
- **Envío por diferencias** entre versiones (ARQ 7.5): optimización posterior.
- **Comparar catálogos entre miembros** para detectar vistas distintas: posible con los justificantes, no automático.

## Historial

| Versión | Fecha | Cambios |
|---|---|---|
| 1.0 | 2026-11-28 | Primera versión (set H, sesión 1). Revisión independiente (sesión 2): 0 críticos, 13 altos, 15 medios, 9 bajos. Corregidos los 13 altos (RP-01 a RP-13) y RP-29 |
| 1.1 | 2026-11-28 | Decisiones de los autores: `D-64` a `D-68`, P-1 a P-19 (P-6 y P-15 cambiados respecto a la propuesta). Aplicados los hallazgos medios y bajos RP-14 a RP-37 |
| 1.1 | 2026-12-17 | Aclaración sin cambio de formato: en la fase 1 los puntos de control llevan `catalog_hash` a cero y no se envían (5.3, `D-83`) |
| 1.1 | 2026-12-25 | Sin cambio de formato: valor `freno` de `accion` (5.3, `D-91`), antes de que exista ningún otro equipo que lo lea |
