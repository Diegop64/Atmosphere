# Atmosphere — Modelo de datos

| | |
|---|---|
| **Estado** | v2.6 (`space.sqlite` en el esquema 9, `device.sqlite` en el 3, réplicas en el 2) — corresponde a [ARQUITECTURA.md](ARQUITECTURA.md) v0.11 |
| **Fecha** | 2026-12-28 |
| **Archivos SQL** | Versión 1: [esquema/space.sql](esquema/space.sql) · [esquema/device.sql](esquema/device.sql) · [esquema/replica.sql](esquema/replica.sql). Migración 2: [space-2.sql](esquema/migraciones/space-2.sql) · [device-2.sql](esquema/migraciones/device-2.sql) · [replica-2.sql](esquema/migraciones/replica-2.sql). Migración 3: [space-3.sql](esquema/migraciones/space-3.sql) · [device-3.sql](esquema/migraciones/device-3.sql). Migración 4: [space-4.sql](esquema/migraciones/space-4.sql). Migración 5: [space-5.sql](esquema/migraciones/space-5.sql). Migración 6: [space-6.sql](esquema/migraciones/space-6.sql). Migración 7: [space-7.sql](esquema/migraciones/space-7.sql). Migración 8: [space-8.sql](esquema/migraciones/space-8.sql). Migración 9: [space-9.sql](esquema/migraciones/space-9.sql) |
| **Comprobado** | Los tests de `core/tests/db.rs` crean las tres bases desde estos archivos y comprueban las restricciones, las tablas de solo añadir, las migraciones y que las consultas de la sección 6 usan índice. `core/tests/esquema_v2.rs` comprueba la migración 2 con datos y sus reglas nuevas; `core/tests/esquema_v3.rs`, la 3 de `device.sqlite`, `core/tests/esquema_space_v3.rs`, la 3 de `space.sqlite`, `core/tests/esquema_space_v4.rs`, la 4 (y que leer no migra), `core/tests/esquema_space_v5.rs`, la 5, `core/tests/esquema_space_v6.rs`, la 6, y `core/tests/esquema_space_v7.rs`, la 7 (claves de P-14, motivos y choques), y `core/tests/avalancha.rs`, la 9 (que buscar por nombre usa su índice). Con volumen real (TT-0.11): 999 bytes por entrada y 625 por cambio; listar una carpeta en cualquier revisión, 3,2 ms con 100 000 entradas y 500 000 cambios. |

Este documento manda sobre los datos. Si la arquitectura y este documento discrepan en un nombre de tabla o de campo, vale este.

---

## 1. Las tres bases de datos

| Base | Dónde vive | Cuántas | Quién la escribe | Qué contiene |
|---|---|---|---|---|
| **`space.sqlite`** | En el disco del espacio: `<volumen>\.atmosphere\<space_id>\` | Una por carpeta compartida | El equipo anfitrión | Todo lo que **es** el espacio: catálogo, versiones, historial, registro. Viaja con el disco. |
| **`device.sqlite`** | En la carpeta de datos del equipo | Una por equipo | Ese equipo | Todo lo que es **confianza y trabajo propio**: identidad, equipos emparejados, permisos, cambios pendientes. No viaja con ningún disco. |
| **`replicas/<anfitrión>-<space_id>.sqlite`** | En la carpeta de datos del equipo | Una por espacio de otro equipo, identificado por quién lo comparte (`D-65`) | Ese equipo | La lista de archivos de un espacio ajeno, para poder explorarlo. Se puede borrar y reconstruir. |

Por qué tres y no una:

- **Los datos y la confianza se separan.** Quien se lleve el disco de un espacio se lleva archivos e historial, pero no la lista de equipos autorizados ni sus permisos.
- **Cada espacio es independiente.** Un fallo en una base no afecta a las demás, y mover un espacio a otro equipo es mover una carpeta.
- **La réplica es desechable.** Una resincronización completa construye un archivo nuevo y lo cambia por el anterior de una vez, así nunca se ve a medias.

## 2. Convenciones

| Tema | Regla |
|---|---|
| Identificadores (`space_id`, `file_id`, `op_id`, `epoch`, `transfer_id`) | UUID versión 7, guardado como BLOB de 16 bytes. La versión 7 lleva la fecha delante, así que los identificadores nuevos quedan juntos en los índices. |
| Hashes de contenido y de bloque | BLAKE3, BLOB de 32 bytes. El campo `hash_algo` permite cambiar de algoritmo sin romper el historial. |
| Identificador de dispositivo | SHA-256 de la clave pública de identidad, BLOB de 32 bytes. Dentro de `space.sqlite` se abrevia con `device_no`. |
| Fechas | INTEGER, milisegundos desde 1970 en UTC. Nunca se usan para ordenar cambios: el orden lo da `seq`. |
| Booleanos | INTEGER 0 o 1, con `CHECK`. |
| Valores de lista cerrada | TEXT con `CHECK (… IN (…))`, en español y sin tildes. |
| Nombres | `name` es el nombre tal cual; `name_key` es la clave de PROTOCOLO P-14 (NFC, plegado completo de mayúsculas de Unicode 15.1 y NFC; desde la v2.0) y es la que garantiza que no haya dos iguales en una carpeta. `name_problem` dice por qué un nombre no vale en otros equipos (v2.0). |
| Lo firmado | Se guardan los bytes exactos que se firmaron (`signed_bytes`) junto a la firma. Nunca se reconstruyen. |
| Versión del esquema | `PRAGMA user_version`. Cada cambio de esquema es una migración numerada y probada. |
| Ajustes de SQLite | Modo WAL. Claves foráneas activadas. Confirmación completa (`synchronous=FULL`) en todo, salvo lo que se puede volver a leer de la carpeta: lo nuevo, con su primera preparación, y lo renombrado (`NORMAL`, `D-94`). El diario (WAL) lo vuelca un hilo aparte cuando no hay nada que escribir. |

**Permisos** (campo `permissions`, suma de valores):

| Permiso | Valor |
|---|---|
| `ver` | 1 |
| `leer` | 2 |
| `escribir` | 4 |
| `organizar` | 8 |
| `borrar` | 16 |
| `restaurar` | 32 |
| `auditar` | 64 |

## 3. `space.sqlite`

### 3.1 Tablas

| Tabla | Para qué sirve | Crece con | ¿Solo añadir? |
|---|---|---|---|
| `space` | Identidad, revisión actual (`seq`), época y ajustes del espacio; desde la v1.2, también los parámetros del almacén (inmutables) y el estado de la huella del catálogo. Una fila. | — | No |
| `rules` | Reglas por patrón: versionar, sin historial o excluir. | Reglas | No |
| `devices` | Equipos que aparecen en el espacio, con un número corto. | Equipos | Sí |
| `entries` | **Catálogo**: el estado actual de cada archivo y carpeta. | Archivos | No |
| `entry_revs` | **Historia de entradas**: nombre, carpeta y versión de cada entrada en cada intervalo de revisiones. Hace posible ver el espacio en el pasado. | Cambios | Sí (solo se cierra la fila vigente) |
| `disk_state` | Lo último que se vio en disco de cada archivo: tamaño, fecha e identificador del sistema de archivos. | Archivos | No |
| `versions` | **Versiones** de cada archivo: hash, tamaño, autor, origen y cómo está guardada. | Cambios de contenido | Sí |
| `contents` | Cada contenido completo y su lista de bloques. | Contenidos distintos | Sí |
| `packs` | Paquetes donde se guardan los bloques. | Datos guardados | Sí |
| `chunks` | Dónde está cada bloque: paquete y posición. | Bloques distintos | Sí |
| `member_state` | Hasta dónde está al día cada miembro (último `ACK` y cuándo llegó) y sus contadores, incluido el de sus `NOTICE`. | Miembros | No |
| `notices` | Avisos para cada miembro (`NOTICE`), que se reenvían al conectar los que no ha recibido (v1.2). | Avisos | No |
| `applied_ops` | Propuestas ya resueltas, para no aplicarlas dos veces. | Propuestas (se limpia a los 90 días) | No |
| `approvals` | Propuestas que esperan aprobación: por protección, por el freno o porque el miembro tiene la revisión de cambios activada (`revision`, `D-66`). | Pendientes | No |
| `brake_events` | Cada vez que salta el freno de cambios masivos. | Eventos | No |
| `intents` | Diario de lo que se está haciendo, para recuperarse de un apagado. | Operaciones en curso | No |
| `transfers` | Subidas y descargas en curso con otros equipos. | Transferencias activas | No |
| `log` | **Registro de actividad**, encadenado por hash. | Operaciones | Sí |
| `access_log` | Descargas y exportaciones, agrupadas. | Lotes de lectura | Sí |
| `checkpoints` | Puntos de control firmados del registro y del catálogo. | Tiempo | Sí |
| `receipts` | Justificantes firmados por otros equipos. | Intercambios | Sí |
| `large_notified` | Archivos por encima del umbral de archivo grande de los que ya se avisó (A-02; v1.8). | Archivos grandes | No |

### 3.2 Reglas que el esquema garantiza por sí mismo

- **Una sola raíz:** `space.root_file_id` apunta a la carpeta raíz; es la única entrada con `parent_id` vacío.
- **Sin nombres repetidos en una carpeta** (INV-11): índice único sobre `(parent_id, name_key)` entre las entradas no borradas y compartibles (`shareable = 1`; desde la v2.0). Un nombre que choca con otro queda fuera, marcado y solo local (regla 18).
- **Una carpeta no tiene versión y un archivo siempre tiene una:** `CHECK` en `entries`.
- **Una versión no existe sin su entrada:** clave foránea diferida, porque la entrada y su primera versión se crean en la misma transacción.
- **El registro, las versiones y la historia no se modifican ni se borran:** disparadores que abortan la operación. En `entry_revs` solo se permite cerrar la fila vigente. La purga futura (fase 5) será una operación de mantenimiento aparte que los desactiva de forma explícita.

### 3.3 Reglas que debe cumplir el código

Estas no las puede imponer SQLite; son responsabilidad de la cola de operaciones y se comprueban con pruebas:

1. Toda operación aplicada sube `space.seq` en uno y, **en la misma transacción**: actualiza `entries`, cierra y abre fila en `entry_revs`, añade a `versions` si cambia el contenido, añade a `log` y sube `children_seq` de la carpeta padre.
2. `entries.changed_seq` y `entry_revs.seq_from` de un cambio son el nuevo `seq`.
3. Mover o borrar una carpeta cambia solo la fila de esa carpeta, nunca las de sus descendientes.
4. `versions.storage` vale `none` cuando el contenido no se pudo conservar; entonces no hay fila en `contents`.
5. Los bloques se escriben en el paquete **antes** de la transacción; `packs.size` solo avanza al confirmarla.
6. `devices`, `versions`, `contents`, `chunks`, `entry_revs` y `log` nunca se reescriben: es lo que permitirá a un espejo copiarlas por tramos.
7. **El estado de la huella del catálogo** (`space.catalog_lthash`, P-2) se actualiza en la misma transacción que cambia el catálogo. Si está vacío (base migrada desde la v1), se calcula entero al abrir el espacio.
8. **Los parámetros del almacén** (`chunk_*`, `pack_size`, `zstd_level`) se ponen al crear el espacio; en una base migrada desde la v1 se copian una vez de `parametros.txt`, que después deja de usarse. El esquema impide cambiarlos (SEC-31).
9. **El cuerpo de cada entrada de `log`** usa el identificador completo del equipo (32 bytes), no `device_no`, para que la cadena sea la misma en cualquier copia (PROTOCOLO 5.3.1). `action` y `result` son de la lista cerrada de PROTOCOLO 5.3.1 (RP-36), entre ellos `cambio_de_epoca`.
10. **Una propuesta retirada** por su autor se guarda en `applied_ops` con resultado `rechazada` y detalle `retirada`, para que no se aplique si reaparece (RP-19).
11. **Preparar el historial** (indexación, fase B; set C de la fase 1) no es una operación y no sube `seq`: completa la versión que creó el alta. En la misma transacción que el índice del almacén, rellena `content_hash`, `size`, `category`, `storage` y `mime` de la versión y pasa `disk_state` a `ok` (o a `en_uso` / `ausente`). `mime` guarda el tipo detectado por el contenido (`texto`, `pdf`, `office`, `jpeg`…) y, si la extensión decía otra cosa, `sospechoso:<tipo>`. Un documento con `storage = 'whole'` es un enlace duro en `whole\<huella>` y su fila de `contents` lleva `storage = 'whole'` (`D-58`, `D-76`). Un archivo con regla «sin historial» guarda su huella con `storage = 'none'`.
12. **Lo ignorado por una regla** (`entries.excluded = 1`, set D de la fase 1, `D-77`) no es un borrado: `deleted` sigue a 0 y no va a la papelera. Al ignorar algo que ya estaba (`D-54`), se pone `excluded = 1` en la entrada y en **todo lo que tiene dentro** (a diferencia de mover o borrar, regla 3), en una sola operación que sube `seq`: la entrada más alta cierra y abre su fila de `entry_revs` con `deleted = 1` y lleva una entrada «retirar» en `log`; las de dentro no tocan `entry_revs` ni `log`. Al quitar la regla, lo mismo al revés, con «restaurar». Lo ignorado al crear la carpeta entra solo como su entrada más alta, con `excluded = 1`, `entry_revs.deleted = 1` y `disk_state = 'ok'`, sin su contenido; si después vuelve, su contenido se lee entonces y se da de alta con «crear». Los recuentos, la lista (salvo «Mostrar elementos ignorados») y la preparación del historial saltan `excluded = 1`.
13. **Lo que cambia en el disco** (set E de la fase 1, `D-78`). Un grupo de hasta 500 rutas revisadas es **una revisión** (`seq` + 1, una fila en `applied_ops`) y una transacción, solo si cambia algo que se comparte. Un archivo leído con **la misma huella** que su versión actual no crea versión: solo se actualiza `disk_state` (tamaño, fecha, `fs_id`). Con otra huella, una versión de origen `disco` (`version_no` + 1), `entry_revs` cierra y abre su fila con el nuevo `version_id` y el registro lleva una entrada `nueva_version`. Lo nuevo entra como en el alta (versión 1 en `indexando`), con una entrada `crear` por cada entrada nueva más alta. Lo que ya no está en el disco va a la papelera (regla 19). Un documento con `storage = 'whole'` reescrito **en el mismo archivo** pierde su contenido (compartía el enlace duro): su versión pasa a `storage = 'none'`, se quita su fila de `contents` y su archivo de `whole\` (lo único de `versions` que puede cambiar, además de completar la versión al prepararla).
14. **Historial de los documentos y cifras de líneas** (set F de la fase 1, `D-59`, `D-79`). De cada archivo de categoría `binario` se conservan con contenido las últimas `space.binary_versions_kept` versiones (10; 0 = todas). Cuando una versión nueva lo supera, en la misma transacción, la más antigua con contenido pasa a `storage = 'none'`, se quitan su fila de `contents` (si ninguna otra versión la usa) y su archivo de `whole\`, y el registro lleva una entrada `purgar` con «ruta (vN)». `lines_added` y `lines_removed` de una versión de texto se rellenan después, al abrir el historial, sin subir `seq` (dato derivado que se podría volver a calcular). Con la regla 13, son lo único de `versions` que cambia después de crear y preparar la versión. Leer el historial abre la base en modo lectura y sin migrarla (`db::open_lectura`).
15. **Restaurar una versión** (set G de la fase 1, `D-69`, `D-80`). Restaurar la v3 crea una versión de origen `restauracion` con `restored_from_version_id` = la v3, la misma huella, tamaño, categoría y `storage`, una revisión, una fila en `applied_ops` y una entrada `restaurar` («ruta (v3 → v6)»). El disco se cambia antes, en dos renombrados, con una fila en `intents` (`kind = 'restaurar'`; `payload`, texto `clave=valor` con los valores en hexadecimal: versión, ruta, apartado, temporal y huella): paso 0, pendiente (el archivo estaba en uso; se reintenta, también tras cerrar la app); paso 1, apartando o colocando. La fila se borra en la misma transacción que crea la versión. Al abrir la cola, las de paso 1 se terminan (si el restaurado ya está colocado) o vuelven al paso 0 (con el apartado de vuelta). En un documento, el restaurado es una copia: `whole\` no comparte nombre con él. `disk_state.status` pasa a `en_uso` o `cambia_sin_parar` sin revisión (HU-1.25), y con `mtime_ns = -1` se obliga al reconciliador a leer un archivo que cambió sin cambiar tamaño ni fecha.
16. **Cambios hechos fuera de la app** (set H de la fase 1, `D-80`, `D-81`). «Ahorrar espacio» (`space.autosave`), el umbral de archivo grande, los avisos de archivo grande (`space.large_notices`, `large_notified`) y la marca del diario USN (`usn_journal_id`, `usn_next`, `usn_marked_at`) son ajustes: se cambian por el escritor, sin revisión ni registro. El umbral vale para las versiones que se guarden después; las de antes no cambian. Cuando un archivo cuya versión actual tiene `storage = 'none'` (texto por encima del umbral, multimedia) cambia en el disco, o un documento con `storage = 'whole'` se reescribe en el mismo archivo (regla 13), el registro lleva, en la misma transacción que la versión nueva, una entrada `purgar` con «ruta (vN, sobrescrita)» por la versión anterior, cuyo contenido se ha perdido. No la lleva lo que tiene la regla «sin historial». `usn_next` solo se guarda cuando todo lo ocurrido antes en la carpeta ya está recogido.
17. **Registro: puntos de control y poco espacio** (set I de la fase 1, `D-83`; PROTOCOLO 5.3).
   - **Puntos de control.** La app los firma con la identidad fuera del escritor, y el escritor los guarda en `checkpoints` en su propia transacción, sin revisión. Antes de guardarlo, comprueba que la entrada `log_id` existe y tiene ese `log_head`. Uno con la misma `seq` y el mismo `log_id` que otro ya guardado no se repite. En la fase 1, `catalog_hash` va a cero.
   - **El testigo en `device.sqlite`.** Va en `settings`, clave `testigo:<space_id en hexadecimal>`, con el valor «`log_id`:`log_head` en hexadecimal:número de puntos». Solo avanza, y no se sobrescribe con otra cabeza para la misma entrada. La última comprobación del registro va en `registro_comprobado:<space_id>` (JSON de la app).
   - **Sin espacio por encima de la reserva** (ARQ 6.1). Una versión de texto que, con espacio, se habría guardado por bloques se guarda con `storage = 'none'`. Su entrada `nueva_version` lleva «ruta (sin copia: falta espacio)».
   - **Al volver el espacio.** Si la versión actual de ese archivo sigue con esa marca en su última `nueva_version` y el archivo tiene su misma huella, el escritor guarda sus bloques y la pasa a `chunks`, sin revisión ni registro: el catálogo no cambia, solo cómo se guarda una versión que ya existía.
18. **Renombrar, mover y nombres que no valen** (set J de la fase 1, `D-84`; HU-1.22, HU-1.23, HU-1.24).
   - **Mover o renombrar** (desde fuera o desde la app) es una revisión: la entrada cambia `parent_id`, `name`, `name_key`, `name_problem`, `shareable` y `changed_seq`; `entry_revs` cierra y abre su fila con la misma versión; `children_seq` sube en la carpeta de antes y en la nueva; `disk_state` sigue con sus datos (`status = 'ok'`); el registro lleva `mover` con «antes → después». Una carpeta se mueve con lo de dentro sin tocar sus filas (regla 3).
   - **Qué es un movimiento** lo decide el reconciliador: lo que aparece con el `fs_id` de una entrada cuyo sitio de antes ya no existe. Si el sitio de antes sigue, es una entrada nueva.
   - **`name_problem`**: `caracter`, `invisibles`, `final`, `reservado`, `corto`, `largo` o `vacio` según el nombre (`core::nombres::motivo`), o `choque` si otra entrada compartible de la carpeta tiene la misma clave. Con motivo, `shareable = 0`. La raíz no se mira. Cuando la que era compartible se va (se mueve o se renombra), la marcada más antigua con esa clave deja de chocar.
   - **«No está en el disco»** solo cambia `status` y `checked_at`: tamaño, fecha y `fs_id` se conservan para reconocerlo si vuelve o aparece en otro sitio.
   - **Deshacer una carpeta nueva** (vacía, en la misma sesión) la marca `deleted = 1`, con revisión, fila en `applied_ops` y entrada `borrar` «ruta (deshecha)» (no sale en la papelera).
19. **La papelera** (set K de la fase 1, `D-85`; HU-1.26, HU-1.27, HU-1.28).
   - **Lo vivo.** Lo que se ve en la carpeta son las entradas que llegan a la raíz sin pasar por una con `deleted = 1`. Las consultas que recorren la lista entera (recuentos, lo que falta por preparar, lo que ocupa, las rutas, los identificadores para el diario USN) dejan fuera lo oculto: lo borrado y todo lo que cuelga de ello (`core::papelera::VIVAS`, `WITH RECURSIVE ocultas`, con `e.file_id NOT IN ocultas`).
   - **Enviar a la papelera** (desde la app o borrado fuera) es una revisión: la entrada más alta queda con `deleted = 1` y `changed_seq` (regla 3: lo de dentro no se toca); `entry_revs` cierra y abre su fila con `deleted = 1`; sube `children_seq` de su carpeta; `disk_state` pasa a `ausente` conservando sus datos; el registro lleva `borrar` con la ruta (desde la app), «ruta (fuera de Atmosphere)» o «ruta (fuera de Atmosphere, sin copia)» si algo no se puede recuperar. Lo que choca con su nombre puede dejar de chocar (regla 18).
   - **Sin copia previa.** Un archivo de lo que se envía desde la app cuya versión actual tiene huella pero `storage = 'none'` (multimedia, texto grande; no la regla «sin historial»), y está en el disco como se leyó, recibe antes un enlace duro en `whole\<huella>`: su versión pasa a `storage = 'whole'` y entra en `contents`, en la misma transacción. Lo borrado fuera cuyo contenido ya esté en `whole\` (la app lo enlazó y se cerró antes de anotarlo) se aprovecha igual.
   - **Restaurar** es una revisión: las carpetas que falten para llegar a su sitio entran nuevas (`crear`, con su `disk_state`); el elemento vuelve con `deleted = 0`, su carpeta y su nombre final (con «(restaurado)» si estaba ocupado) y su fila de `entry_revs`; sube `children_seq` de la carpeta de antes y de la nueva; lo de dentro que no se puede recuperar se queda en la papelera con su propia lápida (`deleted = 1`, `entry_revs`, sin entrada en el registro); `disk_state` de todo lo restaurado, `ok` con lo que hay en el disco; el registro lleva `restaurar` «ruta (de la papelera)» o «ruta (de la papelera, n sin copia)». Antes se apunta una intención `papelera` (`payload`: temporal, destino y ruta, en hexadecimal) que se borra al colocarlo, junto con lo que solo tenía copia por la papelera: un multimedia o un texto grande vuelven a `storage = 'none'`, sin fila en `contents` ni archivo en `whole\` (lo único de `versions` que cambia aquí, además de lo de arriba).
   - **Lo que vuelve con su identificador** (movido de vuelta, o sacado de la papelera del sistema) es un movimiento de la regla 18 que además pone `deleted = 0`. Si vuelve a su mismo sitio, el registro lleva `restaurar` «ruta (de la papelera)» en vez de `mover`. En la papelera, un archivo tiene que tener además el tamaño y la fecha de cuando se borró.
20. **Comprobar la carpeta y los cierres inesperados** (set L de la fase 1, `D-86`; HU-1.42, HU-1.43).
   - **Comprobar no escribe en `space.sqlite`.** Lee en una transacción de solo lectura; el resultado va en `device.sqlite`, `settings`, clave `coherencia:<space_id>` (JSON de la app, con el detalle de hasta 2 000 diferencias y versiones dañadas). Lo que comprueba de la lista por dentro: cada entrada cuelga de una carpeta; la versión actual de un archivo existe y es suya; una sola fila vigente en `entry_revs` (`seq_to IS NULL`) con el mismo nombre, carpeta y versión, y `deleted` igual al de la entrada o 1 en lo más alto de lo ignorado (regla 12); cada archivo vivo no ignorado con su `disk_state`; ningún `changed_seq` ni `versions.seq` por encima de `space.seq`; cada versión `chunks` con su fila en `contents`; cada paquete mide al menos `packs.size`.
   - **«Arreglar»** pone `disk_state.mtime_ns = -1` (y `status = 'ok'`) en los archivos con otro contenido: la siguiente mirada del reconciliador los lee aunque tamaño y fecha coincidan. Lo demás lo hace el reconciliador como un cambio hecho fuera (reglas 13, 18 y 19). Sin revisión propia.
   - **Lo que vuelve al quitar una regla** (la incorporación) apunta antes una intención `incorporar` (`step` = la revisión con la que entra, `payload` = la ruta de su carpeta). Cada lote entra en su transacción con esa revisión; al final, una transacción la cierra (`applied_ops`, `children_seq`, `crear` en `log`, `space.seq`) y quita la intención. Si se corta, al abrir la cola se cierra con lo que entró (si entró algo).
   - **Al arrancar**, después del diario de intenciones (`intents`), se borran del disco los temporales de la app que no son de este proceso ni de una intención abierta (`core::temporales`). No cambia ninguna fila.
21. **Añadir desde la app** (set M de la fase 1, `D-87`; HU-1.29 a HU-1.31).
   - **Lo nuevo** entra como un cambio de disco ya conocido, con `versions.origin = 'interfaz'`: una revisión por grupo y una entrada `crear` por archivo suelto o por carpeta nueva (lo de dentro va con ella).
   - **Sustituir un texto o documento**: una versión de origen `interfaz` del mismo `file_id`, con una entrada `nueva_version` «ruta (desde Atmosphere)». Si la que había tenía `storage = 'none'` (por encima del umbral), pasa antes a `whole`.
   - **Sustituir un multimedia**: el que había va a la papelera (regla 19) y el nuevo tiene otro `file_id`.
   - **`intents.kind = 'anadir'`**, solo al sustituir: la ruta, el temporal, el apartado y la huella de lo nuevo. Al abrir la cola se termina o se deshace, antes de leer la carpeta.
   - En `device.sqlite`, `settings` guarda `anadir_sin_aviso:<carpeta>` si se marcó «No volver a avisar en esta carpeta» (A-01).
22. **Ver como estaba** (set N de la fase 1, `D-88`; HU-1.33 a HU-1.35).
   - **Un momento** es un valor de `space.seq`. Su fecha es la de su entrada en `log`; una hora se convierte en el último cambio hasta ella buscando por mitades en `log_seq`.
   - **Lo que se ve en N** es lo que llega a la raíz por filas de `entry_revs` vigentes en N sin pasar por ninguna `deleted`: borrar una carpeta solo marca la carpeta (regla 3).
   - **Hoy** es la misma consulta con el último `seq`.
   - **Restaurar como estaba** algo de la papelera crea, en la misma revisión que lo saca, una versión de origen `restauracion` con `restored_from_version_id`. En el registro, las dos entradas `restaurar` de siempre.
   - **Restaurar sobre una versión actual con `storage = 'none'`** enlaza antes su contenido en `whole\` y la pasa a `whole`.
23. **Protegidos y dejar de compartir** (set O de la fase 1, `D-89`; HU-1.38, HU-1.11).
   - **`entries.protected`** es la marca propia; la heredada se calcula subiendo por `parent_id`. Ponerla o quitarla es una revisión: `changed_seq` y una entrada `proteger` o `desproteger`, sin fila en `entry_revs`.
   - **Dejar de compartir** pone `space.state = 'archivado'` y `hosted_spaces.state = 'archivado'`, con una entrada `cerrar_espacio` sin `seq`; reanudar, `activo` y `abrir_espacio`. Si la app muere entre las dos bases manda `device.sqlite`: al abrir una carpeta registrada como activa, `space.state` se vuelve a poner en `activo`.
   - **Un posible duplicado** no se guarda: sale de comparar la v1 de un multimedia (`origin = 'disco'`) con las versiones vigentes en esa revisión.
24. **Dónde está la carpeta** (set P de la fase 1, `D-90`; HU-1.41).
   - **La raíz** es `space.root_folder_fs_id` en `space.root_volume_id`; `root_path_last` es el último sitio conocido. Las rutas de `hosted_spaces` (`device.sqlite`) y de `space` se cambian juntas; si la app muere entre las dos, se vuelve a ofrecer.
   - **Antes de confirmar un grupo de cambios de origen `disco`** se comprueba que la raíz sigue siendo esa. Si no, el grupo entero se rechaza y no se anota nada.
   - **«No disponible» no se guarda**: se calcula al mirar el disco.
25. **El freno de seguridad** (set P de la fase 1, `D-91`; HU-1.39).
   - **Lo cuenta el escritor** leyendo el `log` tras cada petición, por origen (`disco`, `interfaz`). No hay contadores guardados: al abrir se rehacen leyendo la última semana.
   - **Un `brake_events`** por activación. Sus cambios son las entradas de `log` de su origen entre `start_log` y `end_log`; mientras está `activo` y no ha acabado, `end_log`, `counted`, `deleted` y `modified` crecen. Al saltar, una entrada `freno` sin `seq`.
   - **Decidir** lo pasa a `aceptado` o `revertido` con una entrada `aprobar`, «freno de seguridad: …». Restaurar escribe `recovered` y `lost`; hasta que termina sigue `activo`.
   - **El número** es `brake_count` en `settings` de `device.sqlite`, y `brake_since` el momento desde el que cuenta (el último cambio del número).

### 3.4 Esquema

```sql
-- space.sqlite — una por espacio, en <volumen>\.atmosphere\<space_id>\
-- Convenciones: identificadores UUIDv7 como BLOB de 16 bytes; hashes e ID de dispositivo como BLOB de 32 bytes;
-- fechas como INTEGER en milisegundos desde 1970 (UTC); booleanos como INTEGER 0/1.

PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
PRAGMA user_version = 1;               -- versión del esquema (migraciones)

-- 1. El espacio y su configuración (una sola fila)
CREATE TABLE space (
  id                    INTEGER PRIMARY KEY CHECK (id = 1),
  space_id              BLOB    NOT NULL CHECK (length(space_id) = 16),
  name                  TEXT    NOT NULL,
  host_device_id        BLOB    NOT NULL CHECK (length(host_device_id) = 32),
  epoch                 BLOB    NOT NULL CHECK (length(epoch) = 16),
  generation            INTEGER NOT NULL DEFAULT 0,      -- crece con cada traspaso de anfitrión
  seq                   INTEGER NOT NULL DEFAULT 0,      -- revisión actual del espacio
  tombstone_floor_seq   INTEGER NOT NULL DEFAULT 0,      -- lápidas anteriores ya retiradas
  root_file_id          BLOB    NOT NULL CHECK (length(root_file_id) = 16),
  root_volume_id        TEXT    NOT NULL,                -- identidad del volumen
  root_folder_fs_id     BLOB,                            -- identidad de la carpeta raíz en el sistema de archivos
  root_path_last        TEXT    NOT NULL,                -- última ruta conocida (informativa)
  state                 TEXT    NOT NULL DEFAULT 'activo'
                        CHECK (state IN ('activo','congelado','no_disponible','archivado')),
  large_file_threshold  INTEGER NOT NULL DEFAULT 52428800,   -- 50 MB
  text_threshold        INTEGER NOT NULL DEFAULT 5242880,    -- 5 MB
  autosave_window_s     INTEGER NOT NULL DEFAULT 600,        -- 0 = desactivado
  brake_count           INTEGER,                             -- NULL = usa el ajuste de la app (100 por defecto); 0 = freno desactivado
  brake_window_s        INTEGER NOT NULL DEFAULT 300,
  history_since_join    INTEGER NOT NULL DEFAULT 0 CHECK (history_since_join IN (0,1)),
  created_at            INTEGER NOT NULL
);

-- 2. Reglas por patrón de ruta
CREATE TABLE rules (
  rule_id   INTEGER PRIMARY KEY,
  position  INTEGER NOT NULL,                             -- orden de evaluación; gana la primera que casa
  pattern   TEXT    NOT NULL,
  policy    TEXT    NOT NULL CHECK (policy IN ('versionar','sin_historial','excluir')),
  source    TEXT    NOT NULL CHECK (source IN ('fija','plantilla','usuario')),
  UNIQUE (pattern)
);

-- 3. Dispositivos que aparecen en este espacio (para no repetir 32 bytes en cada fila)
CREATE TABLE devices (
  device_no  INTEGER PRIMARY KEY,
  device_id  BLOB NOT NULL UNIQUE CHECK (length(device_id) = 32)
);

-- 4. Catálogo: estado actual de cada archivo y carpeta
CREATE TABLE entries (
  file_id             BLOB    PRIMARY KEY CHECK (length(file_id) = 16),
  parent_id           BLOB    REFERENCES entries(file_id),   -- NULL solo en la raíz
  name                TEXT    NOT NULL,
  name_key            TEXT    NOT NULL,                      -- NFC + plegado de mayúsculas
  kind                TEXT    NOT NULL CHECK (kind IN ('archivo','carpeta')),
  current_version_id  INTEGER,                               -- NULL en carpetas
  protected           INTEGER NOT NULL DEFAULT 0 CHECK (protected IN (0,1)),
  shareable           INTEGER NOT NULL DEFAULT 1 CHECK (shareable IN (0,1)),  -- 0 = nombre no válido, solo local
  deleted             INTEGER NOT NULL DEFAULT 0 CHECK (deleted IN (0,1)),
  created_seq         INTEGER NOT NULL,
  changed_seq         INTEGER NOT NULL,                      -- seq del último cambio de esta entrada
  children_seq        INTEGER NOT NULL DEFAULT 0,            -- seq del último cambio entre sus hijos directos
  CHECK ((kind = 'carpeta') = (current_version_id IS NULL))
) WITHOUT ROWID;

CREATE UNIQUE INDEX entries_name   ON entries (parent_id, name_key) WHERE deleted = 0;  -- INV-11
CREATE INDEX        entries_parent ON entries (parent_id);
CREATE INDEX        entries_seq    ON entries (changed_seq);                            -- "cambios desde N"
CREATE INDEX        entries_trash  ON entries (changed_seq) WHERE deleted = 1;          -- papelera

-- 5. Historia de entradas: dónde estaba y cómo se llamaba cada entrada en cada revisión
CREATE TABLE entry_revs (
  file_id     BLOB    NOT NULL REFERENCES entries(file_id),
  seq_from    INTEGER NOT NULL,
  seq_to      INTEGER,                                       -- NULL = fila vigente
  parent_id   BLOB,
  name        TEXT    NOT NULL,
  version_id  INTEGER,
  deleted     INTEGER NOT NULL CHECK (deleted IN (0,1)),
  PRIMARY KEY (file_id, seq_from)
) WITHOUT ROWID;

CREATE INDEX entry_revs_parent ON entry_revs (parent_id, seq_from);

-- 6. Lo último observado en disco para cada archivo (no se comparte con nadie)
CREATE TABLE disk_state (
  file_id     BLOB    PRIMARY KEY REFERENCES entries(file_id),
  fs_id       BLOB,                                          -- referencia de archivo NTFS / inodo APFS
  size        INTEGER NOT NULL,
  mtime_ns    INTEGER NOT NULL,
  checked_at  INTEGER NOT NULL,
  status      TEXT    NOT NULL DEFAULT 'ok'
              CHECK (status IN ('ok','indexando','en_uso','cambia_sin_parar','ausente'))
) WITHOUT ROWID;

CREATE INDEX disk_state_fs ON disk_state (fs_id);

-- 7. Versiones (solo añadir)
CREATE TABLE versions (
  version_id                INTEGER PRIMARY KEY AUTOINCREMENT,
  file_id                   BLOB    NOT NULL REFERENCES entries(file_id) DEFERRABLE INITIALLY DEFERRED,
                            -- diferida: la entrada y su primera versión se crean en la misma transacción
  version_no                INTEGER NOT NULL,                -- 1, 2, 3… dentro del archivo
  content_hash              BLOB    CHECK (content_hash IS NULL OR length(content_hash) = 32),  -- NULL mientras se indexa
  hash_algo                 TEXT    NOT NULL DEFAULT 'blake3',
  size                      INTEGER NOT NULL,
  mime                      TEXT,
  category                  TEXT    NOT NULL CHECK (category IN ('texto','binario','asset')),
  storage                   TEXT    NOT NULL CHECK (storage IN ('chunks','whole','none')),
  seq                       INTEGER NOT NULL,                -- revisión del espacio en que se creó
  author_device_no          INTEGER NOT NULL REFERENCES devices(device_no),
  origin                    TEXT    NOT NULL CHECK (origin IN ('interfaz','disco','miembro','restauracion')),
  op_id                     BLOB,                            -- propuesta que la creó, si vino de un miembro
  restored_from_version_id  INTEGER REFERENCES versions(version_id),
  lines_added               INTEGER,
  lines_removed             INTEGER,
  created_at                INTEGER NOT NULL,
  UNIQUE (file_id, version_no)
);

CREATE INDEX versions_file_seq ON versions (file_id, seq);
CREATE INDEX versions_hash     ON versions (content_hash);   -- duplicados y búsqueda de contenido conservado

-- 8. Almacén de contenido
CREATE TABLE contents (                                       -- un contenido completo
  content_hash  BLOB    PRIMARY KEY CHECK (length(content_hash) = 32),
  size          INTEGER NOT NULL,
  storage       TEXT    NOT NULL CHECK (storage IN ('chunks','whole')),
  chunk_count   INTEGER NOT NULL DEFAULT 0,
  manifest      BLOB,                                         -- lista empaquetada (hash 32 B + longitud); NULL si es un solo bloque o 'whole'
  tile_hashes   BLOB,                                         -- hashes por tramos de 1 MiB, para reanudar transferencias (> 16 MB)
  stored_at     INTEGER NOT NULL
) WITHOUT ROWID;

CREATE TABLE packs (
  pack_id     INTEGER PRIMARY KEY,
  size        INTEGER NOT NULL DEFAULT 0,                     -- bytes confirmados; al arrancar se recorta a este valor
  sealed      INTEGER NOT NULL DEFAULT 0 CHECK (sealed IN (0,1)),
  created_at  INTEGER NOT NULL
);

CREATE TABLE chunks (
  chunk_hash  BLOB    PRIMARY KEY CHECK (length(chunk_hash) = 32),
  pack_id     INTEGER NOT NULL REFERENCES packs(pack_id),
  offset      INTEGER NOT NULL,
  stored_len  INTEGER NOT NULL,                               -- comprimido
  raw_len     INTEGER NOT NULL
) WITHOUT ROWID;

-- 9. Miembros: estado de sincronización (los permisos viven firmados en device.sqlite)
CREATE TABLE member_state (
  device_no           INTEGER PRIMARY KEY REFERENCES devices(device_no),
  acked_seq           INTEGER NOT NULL DEFAULT 0,
  max_author_counter  INTEGER NOT NULL DEFAULT 0,             -- mayor contador de propuesta visto: defensa de repetición
  min_outbox_counter  INTEGER NOT NULL DEFAULT 0,             -- lo anterior ya no se puede reenviar
  staging_bytes       INTEGER NOT NULL DEFAULT 0,
  last_seen_at        INTEGER
);

-- 10. Propuestas aplicadas (idempotencia)
CREATE TABLE applied_ops (
  device_no       INTEGER NOT NULL REFERENCES devices(device_no),
  op_id           BLOB    NOT NULL CHECK (length(op_id) = 16),
  author_counter  INTEGER NOT NULL,
  proposal_hash   BLOB    NOT NULL CHECK (length(proposal_hash) = 32),
  result          TEXT    NOT NULL CHECK (result IN ('aplicada','sin_cambios','conflicto','rechazada')),
  result_detail   TEXT,
  assigned_file_id BLOB,                                      -- file_id definitivo en un alta
  seq             INTEGER,
  applied_at      INTEGER NOT NULL,
  PRIMARY KEY (device_no, op_id)
) WITHOUT ROWID;

CREATE INDEX applied_ops_counter ON applied_ops (device_no, author_counter);

-- 11. Propuestas en espera de aprobación o retenidas por el freno
CREATE TABLE approvals (
  device_no        INTEGER NOT NULL REFERENCES devices(device_no),
  op_id            BLOB    NOT NULL CHECK (length(op_id) = 16),
  signed_bytes     BLOB    NOT NULL,                          -- la propuesta tal como se firmó
  signature        BLOB    NOT NULL,
  reason           TEXT    NOT NULL CHECK (reason IN ('protegido','freno')),
  state            TEXT    NOT NULL DEFAULT 'pendiente'
                   CHECK (state IN ('pendiente','aprobada','rechazada','caducada','retirada')),
  seen_version_id  INTEGER,                                   -- versión que vio el propietario al aprobar
  brake_event_id   INTEGER REFERENCES brake_events(event_id),
  received_at      INTEGER NOT NULL,
  expires_at       INTEGER NOT NULL,
  decided_at       INTEGER,
  PRIMARY KEY (device_no, op_id)
) WITHOUT ROWID;

CREATE INDEX approvals_state ON approvals (state, received_at);

-- 12. Freno de cambios masivos
CREATE TABLE brake_events (
  event_id     INTEGER PRIMARY KEY,
  origin_kind  TEXT    NOT NULL CHECK (origin_kind IN ('miembro','disco','interfaz')),
  device_no    INTEGER REFERENCES devices(device_no),
  period       TEXT    NOT NULL CHECK (period IN ('rafaga','dia','semana')),
  start_seq    INTEGER NOT NULL,                              -- desde aquí actúa "Revertir ráfaga"
  counted      INTEGER NOT NULL,
  state        TEXT    NOT NULL DEFAULT 'activo' CHECK (state IN ('activo','aceptado','revertido')),
  started_at   INTEGER NOT NULL,
  decided_at   INTEGER
);

-- 13. Diario de intenciones (recuperación tras un apagado)
CREATE TABLE intents (
  intent_id   INTEGER PRIMARY KEY,
  kind        TEXT    NOT NULL,
  file_id     BLOB,
  step        INTEGER NOT NULL,
  payload     BLOB    NOT NULL,
  created_at  INTEGER NOT NULL
);

-- 14. Transferencias en curso con otros equipos
CREATE TABLE transfers (
  transfer_id   BLOB    PRIMARY KEY CHECK (length(transfer_id) = 16),
  direction     TEXT    NOT NULL CHECK (direction IN ('entrada','salida')),
  device_no     INTEGER NOT NULL REFERENCES devices(device_no),
  file_id       BLOB,
  content_hash  BLOB    NOT NULL CHECK (length(content_hash) = 32),
  size          INTEGER NOT NULL,
  bitmap        BLOB,                                         -- tramos de 1 MiB ya verificados
  bytes_done    INTEGER NOT NULL DEFAULT 0,
  updated_at    INTEGER NOT NULL,
  expires_at    INTEGER NOT NULL
) WITHOUT ROWID;

-- 15. Registro de actividad (solo añadir, encadenado por hash)
CREATE TABLE log (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  ts            INTEGER NOT NULL,
  device_no     INTEGER NOT NULL REFERENCES devices(device_no),
  action        TEXT    NOT NULL,
  file_id       BLOB,
  target        TEXT,                                         -- ruta legible en ese momento
  result        TEXT    NOT NULL,
  seq           INTEGER,
  signed_bytes  BLOB,                                         -- propuesta original firmada, si la hubo
  signature     BLOB,
  prev_hash     BLOB    NOT NULL CHECK (length(prev_hash) = 32),
  entry_hash    BLOB    NOT NULL CHECK (length(entry_hash) = 32)
);

CREATE INDEX log_file ON log (file_id, id);
CREATE INDEX log_seq  ON log (seq);

-- 16. Descargas y exportaciones, agrupadas (fuera de la cola de operaciones)
CREATE TABLE access_log (
  id         INTEGER PRIMARY KEY AUTOINCREMENT,
  ts_from    INTEGER NOT NULL,
  ts_to      INTEGER NOT NULL,
  device_no  INTEGER NOT NULL REFERENCES devices(device_no),
  kind       TEXT    NOT NULL CHECK (kind IN ('descarga','exportacion','historial','papelera')),
  items      INTEGER NOT NULL,
  bytes      INTEGER NOT NULL,
  detail     TEXT                                             -- carpeta o archivo de referencia
);

-- 17. Puntos de control firmados
CREATE TABLE checkpoints (
  checkpoint_id  INTEGER PRIMARY KEY AUTOINCREMENT,
  log_id         INTEGER NOT NULL REFERENCES log(id),
  epoch          BLOB    NOT NULL,
  seq            INTEGER NOT NULL,
  log_head       BLOB    NOT NULL CHECK (length(log_head) = 32),
  catalog_hash   BLOB    NOT NULL CHECK (length(catalog_hash) = 32),
  signed_bytes   BLOB    NOT NULL,
  signature      BLOB    NOT NULL,
  created_at     INTEGER NOT NULL
);

-- 18. Justificantes firmados por otros equipos
CREATE TABLE receipts (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  device_no     INTEGER NOT NULL REFERENCES devices(device_no),
  kind          TEXT    NOT NULL CHECK (kind IN ('sincronizado','descargado','exportado')),
  seq           INTEGER,
  signed_bytes  BLOB    NOT NULL,
  signature     BLOB    NOT NULL,
  received_at   INTEGER NOT NULL
);

-- 19. Tablas de solo añadir: se impide modificar o borrar
CREATE TRIGGER log_no_update         BEFORE UPDATE ON log         BEGIN SELECT RAISE(ABORT, 'log es de solo añadir'); END;
CREATE TRIGGER log_no_delete         BEFORE DELETE ON log         BEGIN SELECT RAISE(ABORT, 'log es de solo añadir'); END;
CREATE TRIGGER checkpoints_no_update BEFORE UPDATE ON checkpoints BEGIN SELECT RAISE(ABORT, 'checkpoints es de solo añadir'); END;
CREATE TRIGGER checkpoints_no_delete BEFORE DELETE ON checkpoints BEGIN SELECT RAISE(ABORT, 'checkpoints es de solo añadir'); END;
CREATE TRIGGER versions_no_delete    BEFORE DELETE ON versions    BEGIN SELECT RAISE(ABORT, 'versions es de solo añadir'); END;
CREATE TRIGGER versions_immutable    BEFORE UPDATE OF file_id, version_no, seq, author_device_no, origin, created_at ON versions
                                     BEGIN SELECT RAISE(ABORT, 'una versión no cambia de identidad'); END;
CREATE TRIGGER entry_revs_no_delete  BEFORE DELETE ON entry_revs  BEGIN SELECT RAISE(ABORT, 'entry_revs es de solo añadir'); END;
CREATE TRIGGER entry_revs_close_only BEFORE UPDATE ON entry_revs
                                     WHEN OLD.seq_to IS NOT NULL OR NEW.file_id IS NOT OLD.file_id OR NEW.seq_from IS NOT OLD.seq_from
                                       OR NEW.parent_id IS NOT OLD.parent_id OR NEW.name IS NOT OLD.name
                                       OR NEW.version_id IS NOT OLD.version_id OR NEW.deleted IS NOT OLD.deleted
                                     BEGIN SELECT RAISE(ABORT, 'en entry_revs solo se puede cerrar la fila vigente'); END;
```

### 3.5 Migración 2 (esquema v1.2)

Archivo: [esquema/migraciones/space-2.sql](esquema/migraciones/space-2.sql). Lo que cambia:

| Qué | Por qué |
|---|---|
| `space`: `chunk_min`, `chunk_avg`, `chunk_max`, `chunk_large_avg`, `pack_size`, `zstd_level`, con disparadores que exigen los seis juntos y coherentes, e impiden cambiarlos una vez puestos | Parámetros del almacén dentro de la base (set I, punto 4; TT-0.05, hallazgo 1). Valores de un espacio nuevo: 4 096 / 16 384 / 65 536 / 1 048 576 / 134 217 728 / 3 |
| `space.catalog_lthash` (2 048 bytes) | Estado de la huella del catálogo (P-2) |
| `member_state.acked_at`, `member_state.next_notice_no` y la tabla `notices` | Último `ACK` de cada miembro y sus avisos numerados (P-9) |
| `approvals.reason` admite `revision` | Revisión de cambios del miembro (`D-66`) |
| `receipts.kind`: `resultado`, `sincronizado`, `descargado`, `exportado` | Los mismos tipos en las dos bases (P-9) |
| Índice `entry_revs_seq` sobre `entry_revs (seq_from)` | "Qué cambió entre dos revisiones" sin recorrer toda la historia (TT-0.11) |

### 3.6 Migración 3 (esquema v1.4)

Archivo: [esquema/migraciones/space-3.sql](esquema/migraciones/space-3.sql). Lo que cambia:

| Qué | Por qué |
|---|---|
| `entries.excluded` (0/1, por defecto 0) | Lo ignorado por una regla «excluir» sale de la lista sin ser un borrado y vuelve al quitar la regla (`D-34`, `D-54`, `D-77`; regla 12 de 3.3) |
| Índice parcial `entries_excluded` sobre `entries (parent_id) WHERE excluded = 1` | «Mostrar elementos ignorados» y quitar una regla, sin recorrer la tabla |

### 3.7 Migración 4 (esquema v1.6)

Archivo: [esquema/migraciones/space-4.sql](esquema/migraciones/space-4.sql). Lo que cambia:

| Qué | Por qué |
|---|---|
| `space.binary_versions_kept` (entero ≥ 0, por defecto 10; 0 = sin límite) | Cuántas versiones de cada documento conservan su contenido (`D-59`, `D-79`; regla 14 de 3.3). Cambiarlo desde la ventana llega con el set G |

### 3.8 Migración 5 (esquema v1.7)

Archivo: [esquema/migraciones/space-5.sql](esquema/migraciones/space-5.sql). Lo que cambia:

| Qué | Por qué |
|---|---|
| `space.burst_threshold` (entero ≥ 0, por defecto 5; 0 = nunca agrupar) | Ráfagas de guardados de origen `disco`: con más de tantos guardados en un minuto, una versión por minuto (`D-80`) |
| `rules.burst_threshold` (entero ≥ 0 o `NULL`) | Lo mismo por regla, para lo que casa con su patrón; `NULL` = el de la carpeta (`D-80`) |

### 3.9 Migración 6 (esquema v1.8)

Archivo: [esquema/migraciones/space-6.sql](esquema/migraciones/space-6.sql). Lo que cambia:

| Qué | Por qué |
|---|---|
| `space.autosave` (0/1, por defecto 0) | «Ahorrar espacio»: lo que cambia fuera de la app deja como mucho una versión por ventana de `autosave_window_s` (600 s), la última (`D-80`, `D-81`; HU-1.19). `autosave_window_s` queda como la longitud de la ventana |
| `space.large_notices` (0/1, por defecto 1) | Avisar de los archivos grandes (A-02); 0 = «No volver a avisar» en esa carpeta (HU-1.20) |
| Tabla `large_notified` (`file_id`, `size`, `notified_at`) | De qué archivos grandes ya se avisó: una vez por archivo (HU-1.20) |
| `space.usn_journal_id`, `space.usn_next`, `space.usn_marked_at` | Marca del diario USN: hasta dónde está recogido lo que cambió en el disco, para leer lo ocurrido con la app cerrada (HU-1.21, TT-0.04). El identificador del diario se guarda con sus mismos 64 bits |

### 3.10 Migración 7 (esquema v2.0)

Archivo: [esquema/migraciones/space-7.sql](esquema/migraciones/space-7.sql). Usa dos funciones de SQLite que registra la app en cada conexión (`core::db::configure`): `atm_clave(nombre)`, la clave de P-14, y `atm_problema_nombre(nombre)`, el motivo o `NULL`. Lo que cambia:

| Qué | Por qué |
|---|---|
| `entries.name_key` de todas las entradas, rehecha con `atm_clave` | Hasta la v1.8 era el nombre en minúsculas (provisional). Ahora es la de P-14: `Straße` y `STRASSE` tienen la misma (`D-84`) |
| `entries.name_problem` (texto o `NULL`, con `CHECK` de los ocho motivos) | Por qué el nombre no vale en otros equipos (HU-1.24, EA-07); regla 18 de 3.3 |
| Choques: con la clave nueva, de cada grupo con la misma clave en una carpeta se queda compartible la más antigua (`file_id` menor, que es un UUIDv7); las demás, `name_problem = 'choque'` | «Marcarlo, no tocarlo» (`D-84`) |
| `entries.shareable` = `name_problem IS NULL` | Lo marcado es solo local |
| Índice `entries_name` sobre `(parent_id, name_key) WHERE deleted = 0 AND shareable = 1` | INV-11 entre lo compartible; lo marcado puede repetir clave hasta que se renombre |

### 3.11 Migración 8 (esquema v2.4)

Archivo: [esquema/migraciones/space-8.sql](esquema/migraciones/space-8.sql). `brake_events` estaba vacía hasta ahora. Lo que cambia:

| Qué | Por qué |
|---|---|
| `brake_events.start_log`, `end_log` | Qué parte del registro es la activación, para la lista de cambios (V-10-E03) |
| `brake_events.ended_at` | Cuándo fue su último cambio |
| `brake_events.deleted`, `modified` | El resumen de la tarjeta (V-10-E02) |
| `brake_events.recovered`, `lost` | Lo que devolvió «Restaurar lo eliminado» y lo que no se pudo; `NULL` si no se ha pedido |

### 3.12 Migración 9 (esquema v2.5)

Archivo: [esquema/migraciones/space-9.sql](esquema/migraciones/space-9.sql) (`D-92`, `D-93`). No cambia ningún dato.

| Qué | Por qué |
|---|---|
| Índice `entries_parent`, ahora por (`parent_id`, `name_key`) | Encontrar un elemento por su nombre en su carpeta sin repasar a sus hermanos, también lo marcado como «solo local», que no está en `entries_name` |
| Índice `disk_state_indexando` (solo lo que está `indexando`) | Saber qué falta por preparar sin recorrer la lista |
| `large_notified.opened_at` | Cuándo se avisó de un archivo grande al abrirlo desde la app (A-02, `D-93`); `NULL` si no se ha abierto |

## 4. `device.sqlite`

### 4.1 Tablas

| Tabla | Para qué sirve |
|---|---|
| `identity` | Este equipo: identificador, claves públicas, nombre y modo. Una fila. La clave de administración queda vacía hasta el primer emparejamiento (`D-71`). |
| `operation_keys` | Claves de operación, que firman las propuestas y se renuevan cada 24 h. |
| `peers` | **Equipos emparejados**, con el alias que les pone el usuario. Cada fila va firmada con la clave de administración, con su número y su algoritmo (`admin_numero`, `admin_alg`). |
| `revocations` | Avisos de revocación emitidos o recibidos, únicos por `aviso_id`, y si se han confirmado, descartado o anulado (P-8, RP-24). |
| `home_networks` | Redes marcadas como "casa". Fuera de ellas la app no anuncia ni escucha. |
| `hosted_spaces` | Espacios que este equipo aloja, y la mayor revisión vista de cada uno, para detectar un retroceso. |
| `members` | **Quién accede a qué espacio y con qué permisos**, y si sus cambios se revisan antes de aplicarlos (`review_changes`, `D-66`). Cada fila va firmada con la clave de administración. |
| `remote_spaces` | Espacios de otros equipos, por **(anfitrión, `space_id`)** (`D-65`): los ofrecidos sin aceptar, los rechazados y aquellos a los que este tiene acceso. |
| `witness` | Último punto de control visto de cada espacio remoto, con su `log_id`, para detectar que su anfitrión reescribe el pasado. |
| `blobs`, `blob_roles` | Contenido de espacios ajenos guardado aquí, y el papel que cumple: caché, fijado, pendiente o enviado. |
| `pin_rules` | Archivos y carpetas marcados para tener sin conexión. |
| `work_copies` | Archivos de otros equipos abiertos para editar. |
| `outbox` | **Bandeja de salida**: cambios propuestos aún no resueltos por el anfitrión. |
| `sent` | **Archivo de enviados**: cambios ya aplicados cuyo contenido se conserva. |
| `transfers` | Descargas, subidas y exportaciones en curso. |
| `log`, `checkpoints`, `receipts` | Registro del equipo, sus puntos de control y los justificantes recibidos. |
| `settings` | Ajustes de la app. |

### 4.2 Reglas

- **Un registro de `peers` o `members` sin firma de administración válida se ignora.** Añadir una fila a mano en la base no da acceso a nadie.
- **Las claves privadas no están en la base.** Viven en el chip de seguridad o en el almacén del sistema; aquí solo hay claves públicas y referencias.
- **Una propuesta sale de `outbox` solo cuando el anfitrión la resuelve** (INV-10). Si lleva contenido y se aplica, pasa a `sent` y su contenido cambia de papel sin copiarse.
- **`outbox.author_counter` no se repite por espacio remoto** (anfitrión y `space_id`): es lo que impide que una propuesta se aplique dos veces o se reenvíe.
- **Permisos (P-19):** el esquema rechaza un permiso sin `ver` y `auditar` sin `leer`.
- **Una carpeta ofrecida no se usa hasta aceptarla** (`D-65`): con `state = 'ofrecida'` no hay réplica, ni bandeja, ni testigo. Al aceptar pasa a `activo`; al rechazar, a `rechazada`, y solo se vuelve a preguntar si su `SPACE_STATE` cambia.
- **Contra volver a un registro anterior (RP-25):** el mayor `admin_numero` firmado no se guarda aquí, sino en el almacén seguro del sistema, y se compara al arrancar.
- **Ajustes de la app en `settings`** (clave y valor por defecto): `brake_count` = 100 (archivos en 5 minutos; 0 desactiva el freno), `brake_since` (desde cuándo cuenta, `D-91`), `idle_close` = 0 (no cerrar nunca; 1, cerrarse sola, `D-97`), `idle_warn_min` = 5, `idle_close_min` = 20, `idle_closed_at` (cuándo se cerró sola, hasta que se dice), `run_in_background` = 1 (y `run_in_background_told` = 1 cuando ya se ha explicado, A-20), `start_with_system` (sin usar: abrir con el equipo se guarda donde lo mira el sistema; en Windows, `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`, `D-96`), `cache_max_bytes`, `sent_max_bytes`.

### 4.3 Esquema

```sql
-- device.sqlite — una por equipo, en la carpeta de datos local de la app
PRAGMA journal_mode = WAL;
PRAGMA foreign_keys = ON;
PRAGMA user_version = 1;

-- 1. Este equipo (una sola fila). Las claves privadas viven en el chip o en el almacén del sistema.
CREATE TABLE identity (
  id                INTEGER PRIMARY KEY CHECK (id = 1),
  device_id         BLOB    NOT NULL CHECK (length(device_id) = 32),    -- SHA-256 de la clave pública de identidad
  public_key        BLOB    NOT NULL,
  admin_public_key  BLOB    NOT NULL,
  key_algo          TEXT    NOT NULL DEFAULT 'ecdsa-p256',
  key_storage       TEXT    NOT NULL CHECK (key_storage IN ('hardware','sistema')),
  name              TEXT    NOT NULL,                                   -- nombre que este equipo propone a los demás
  mode              TEXT    NOT NULL DEFAULT 'p2p' CHECK (mode IN ('p2p','nodo')),
  created_at        INTEGER NOT NULL
);

-- 2. Claves de operación (firman propuestas; se renuevan cada 24 h)
CREATE TABLE operation_keys (
  key_id        INTEGER PRIMARY KEY,
  public_key    BLOB    NOT NULL,
  certificate   BLOB    NOT NULL,                                       -- firmado por la clave de identidad
  not_before    INTEGER NOT NULL,
  not_after     INTEGER NOT NULL
);

-- 3. Equipos emparejados. Cada fila es un registro firmado con la clave de administración;
--    el núcleo ignora las filas cuya firma no valida.
CREATE TABLE peers (
  device_id         BLOB    PRIMARY KEY CHECK (length(device_id) = 32),
  public_key        BLOB    NOT NULL,
  alias             TEXT    NOT NULL,                                   -- nombre que le pone el usuario local
  declared_name     TEXT,                                               -- nombre que propone el otro equipo (solo sugerencia)
  pair_secret_ref   TEXT    NOT NULL,                                   -- referencia al secreto de pareja en el almacén del sistema
  state             TEXT    NOT NULL DEFAULT 'activo' CHECK (state IN ('activo','suspendido','revocado')),
  replaces          BLOB,                                               -- device_id del equipo al que sustituye
  paired_at         INTEGER NOT NULL,
  last_address      TEXT,
  last_seen_at      INTEGER,
  admin_signed_bytes BLOB   NOT NULL,
  admin_signature   BLOB    NOT NULL
) WITHOUT ROWID;

-- 4. Avisos de revocación recibidos o emitidos
CREATE TABLE revocations (
  id                 INTEGER PRIMARY KEY,
  revoked_device_id  BLOB    NOT NULL CHECK (length(revoked_device_id) = 32),
  by_device_id       BLOB    NOT NULL CHECK (length(by_device_id) = 32),
  reason             TEXT,
  signed_bytes       BLOB    NOT NULL,
  signature          BLOB    NOT NULL,
  state              TEXT    NOT NULL DEFAULT 'pendiente' CHECK (state IN ('pendiente','confirmada','descartada','propia')),
  received_at        INTEGER NOT NULL,
  UNIQUE (revoked_device_id, by_device_id)
);

-- 5. Redes marcadas como "casa"
CREATE TABLE home_networks (
  network_id   INTEGER PRIMARY KEY,
  label        TEXT    NOT NULL,
  gateway_mac  TEXT    NOT NULL,
  ssid         TEXT,
  added_at     INTEGER NOT NULL,
  UNIQUE (gateway_mac, ssid)
);

-- 6. Espacios que este equipo aloja (registro local y marca contra retrocesos)
CREATE TABLE hosted_spaces (
  space_id        BLOB    PRIMARY KEY CHECK (length(space_id) = 16),
  name            TEXT    NOT NULL,
  volume_id       TEXT    NOT NULL,
  root_path_last  TEXT    NOT NULL,
  epoch           BLOB    NOT NULL,
  max_seq_seen    INTEGER NOT NULL DEFAULT 0,                           -- si space.sqlite va por detrás: época nueva
  state           TEXT    NOT NULL DEFAULT 'activo' CHECK (state IN ('activo','no_disponible','archivado')),
  added_at        INTEGER NOT NULL
) WITHOUT ROWID;

-- 7. Miembros y permisos de los espacios alojados (registros firmados con la clave de administración)
--    permissions es una máscara: ver=1, leer=2, escribir=4, organizar=8, borrar=16, restaurar=32, auditar=64
CREATE TABLE members (
  space_id           BLOB    NOT NULL REFERENCES hosted_spaces(space_id),
  device_id          BLOB    NOT NULL REFERENCES peers(device_id),
  permissions        INTEGER NOT NULL CHECK (permissions BETWEEN 0 AND 127),
  quota_bytes        INTEGER,                                           -- NULL = sin cuota
  rate_ops_per_min   INTEGER,                                           -- NULL = sin límite
  added_at           INTEGER NOT NULL,
  revoked_at         INTEGER,
  admin_signed_bytes BLOB    NOT NULL,
  admin_signature    BLOB    NOT NULL,
  PRIMARY KEY (space_id, device_id)
) WITHOUT ROWID;

-- 8. Espacios de otros equipos a los que este tiene acceso
CREATE TABLE remote_spaces (
  space_id        BLOB    PRIMARY KEY CHECK (length(space_id) = 16),
  host_device_id  BLOB    NOT NULL REFERENCES peers(device_id),
  name            TEXT    NOT NULL,
  epoch           BLOB    NOT NULL,
  generation      INTEGER NOT NULL DEFAULT 0,
  last_seq        INTEGER NOT NULL DEFAULT 0,
  permissions     INTEGER NOT NULL,
  state           TEXT    NOT NULL DEFAULT 'activo'
                  CHECK (state IN ('activo','congelado','no_disponible','retirado')),
  replica_mode    TEXT    NOT NULL DEFAULT 'completa' CHECK (replica_mode IN ('completa','perezosa')),
  next_author_counter INTEGER NOT NULL DEFAULT 1,
  joined_at       INTEGER NOT NULL
) WITHOUT ROWID;

-- 9. Testigo: último punto de control visto de cada espacio remoto
CREATE TABLE witness (
  space_id      BLOB    PRIMARY KEY REFERENCES remote_spaces(space_id),
  epoch         BLOB    NOT NULL,
  seq           INTEGER NOT NULL,
  log_head      BLOB    NOT NULL,
  catalog_hash  BLOB    NOT NULL,
  signed_bytes  BLOB    NOT NULL,
  signature     BLOB    NOT NULL,
  seen_at       INTEGER NOT NULL
) WITHOUT ROWID;

-- 10. Almacén local de contenido de espacios ajenos y los papeles que cumple cada contenido
CREATE TABLE blobs (
  content_hash  BLOB    PRIMARY KEY CHECK (length(content_hash) = 32),
  size          INTEGER NOT NULL,
  last_used_at  INTEGER NOT NULL
) WITHOUT ROWID;

CREATE TABLE blob_roles (
  content_hash  BLOB    NOT NULL REFERENCES blobs(content_hash),
  role          TEXT    NOT NULL CHECK (role IN ('cache','fijado','pendiente','enviado')),
  space_id      BLOB    NOT NULL,
  file_id       BLOB    NOT NULL,
  op_id         BLOB,                                                   -- para 'pendiente' y 'enviado'
  PRIMARY KEY (content_hash, role, space_id, file_id)
) WITHOUT ROWID;

CREATE INDEX blob_roles_file ON blob_roles (space_id, file_id);

CREATE TABLE pin_rules (                                                -- "mantener disponible sin conexión"
  space_id  BLOB NOT NULL,
  file_id   BLOB NOT NULL,                                              -- archivo o carpeta
  added_at  INTEGER NOT NULL,
  PRIMARY KEY (space_id, file_id)
) WITHOUT ROWID;

-- 11. Copias de trabajo: archivos remotos abiertos para editar
CREATE TABLE work_copies (
  work_id          INTEGER PRIMARY KEY,
  space_id         BLOB    NOT NULL,
  file_id          BLOB    NOT NULL,
  base_version_id  INTEGER NOT NULL,
  base_hash        BLOB    NOT NULL,
  local_path       TEXT    NOT NULL UNIQUE,
  state            TEXT    NOT NULL DEFAULT 'abierta' CHECK (state IN ('abierta','con_cambios','cerrada')),
  opened_at        INTEGER NOT NULL
);

-- 12. Bandeja de salida: propuestas aún no resueltas por el anfitrión
CREATE TABLE outbox (
  op_id               BLOB    PRIMARY KEY CHECK (length(op_id) = 16),
  space_id            BLOB    NOT NULL REFERENCES remote_spaces(space_id),
  author_counter      INTEGER NOT NULL,
  epoch               BLOB    NOT NULL,
  type                TEXT    NOT NULL CHECK (type IN ('create','put_version','move','delete','restore')),
  file_id             BLOB    NOT NULL,
  target_parent_id    BLOB,
  target_name         TEXT,
  base_version_id     INTEGER,
  restore_version_id  INTEGER,
  content_hash        BLOB,
  size                INTEGER,
  on_collision        TEXT    CHECK (on_collision IN ('replace','keep_both','skip')),
  depends_on          BLOB    REFERENCES outbox(op_id),
  state               TEXT    NOT NULL DEFAULT 'en_cola'
                      CHECK (state IN ('en_cola','enviando','retenida','pendiente_aprobacion','conflicto','rechazada')),
  reason              TEXT,
  signed_bytes        BLOB,                                             -- se rellena al firmar
  signature           BLOB,
  created_at          INTEGER NOT NULL,
  updated_at          INTEGER NOT NULL,
  UNIQUE (space_id, author_counter)
) WITHOUT ROWID;

CREATE INDEX outbox_file ON outbox (space_id, file_id);

-- 13. Archivo de enviados: propuestas ya aplicadas cuyo contenido se conserva
CREATE TABLE sent (
  op_id         BLOB    PRIMARY KEY CHECK (length(op_id) = 16),
  space_id      BLOB    NOT NULL,
  file_id       BLOB    NOT NULL,
  path_at_send  TEXT    NOT NULL,
  content_hash  BLOB,
  applied_seq   INTEGER NOT NULL,
  epoch         BLOB    NOT NULL,                                       -- para detectar cambios perdidos tras un retroceso
  sent_at       INTEGER NOT NULL
) WITHOUT ROWID;

CREATE INDEX sent_space ON sent (space_id, applied_seq);

-- 14. Transferencias en curso (lado de este equipo)
CREATE TABLE transfers (
  transfer_id   BLOB    PRIMARY KEY CHECK (length(transfer_id) = 16),
  direction     TEXT    NOT NULL CHECK (direction IN ('descarga','subida','exportacion')),
  space_id      BLOB    NOT NULL,
  file_id       BLOB,
  content_hash  BLOB    NOT NULL,
  size          INTEGER NOT NULL,
  dest_path     TEXT,                                                   -- solo en exportaciones
  bitmap        BLOB,
  bytes_done    INTEGER NOT NULL DEFAULT 0,
  state         TEXT    NOT NULL DEFAULT 'en_curso' CHECK (state IN ('en_cola','en_curso','en_pausa','hecha','fallida')),
  updated_at    INTEGER NOT NULL
) WITHOUT ROWID;

-- 15. Registro del dispositivo (solo añadir), puntos de control y justificantes
CREATE TABLE log (
  id          INTEGER PRIMARY KEY AUTOINCREMENT,
  ts          INTEGER NOT NULL,
  action      TEXT    NOT NULL,
  space_id    BLOB,
  peer_id     BLOB,
  target      TEXT,
  result      TEXT    NOT NULL,
  prev_hash   BLOB    NOT NULL CHECK (length(prev_hash) = 32),
  entry_hash  BLOB    NOT NULL CHECK (length(entry_hash) = 32)
);

CREATE TABLE checkpoints (
  checkpoint_id  INTEGER PRIMARY KEY AUTOINCREMENT,
  log_id         INTEGER NOT NULL REFERENCES log(id),
  log_head       BLOB    NOT NULL,
  signed_bytes   BLOB    NOT NULL,
  signature      BLOB    NOT NULL,
  created_at     INTEGER NOT NULL
);

CREATE TABLE receipts (
  id            INTEGER PRIMARY KEY AUTOINCREMENT,
  peer_id       BLOB    NOT NULL,
  space_id      BLOB,
  kind          TEXT    NOT NULL CHECK (kind IN ('aplicada','servido','sincronizado')),
  op_id         BLOB,
  signed_bytes  BLOB    NOT NULL,
  signature     BLOB    NOT NULL,
  received_at   INTEGER NOT NULL
);

CREATE TRIGGER log_no_update BEFORE UPDATE ON log BEGIN SELECT RAISE(ABORT, 'log es de solo añadir'); END;
CREATE TRIGGER log_no_delete BEFORE DELETE ON log BEGIN SELECT RAISE(ABORT, 'log es de solo añadir'); END;

-- 16. Ajustes de la app
CREATE TABLE settings (
  key    TEXT PRIMARY KEY,
  value  TEXT NOT NULL
) WITHOUT ROWID;
```

### 4.4 Migración 2 (esquema v1.2)

Archivo: [esquema/migraciones/device-2.sql](esquema/migraciones/device-2.sql). Lo que cambia:

| Qué | Por qué |
|---|---|
| `peers`: `admin_numero`, `admin_alg` | Número y algoritmo de cada registro firmado (PROTOCOLO 5.6; RP-25) |
| `members`: `admin_numero`, `admin_alg`, `review_changes` y la comprobación de las implicaciones de los permisos | PROTOCOLO 5.7, `D-66`, P-19 |
| `revocations`: `aviso_id` (único), `motivo`, `sustituto`, `anula`, `emitido`, estado `anulada` | PROTOCOLO 5.5 (P-8, RP-24) |
| `remote_spaces`: clave `(host_device_id, space_id)`, estados `ofrecida` y `rechazada`, `last_notice`, `review_changes` | `D-65` (P-18), PROTOCOLO 4.1 y 4.2 |
| `witness`, `outbox`, `sent`, `blob_roles`: con `host_device_id`; `witness.log_id` | `D-65`; prueba de extensión del registro (P-3) |
| `receipts.kind`: los cuatro tipos comunes (`aplicada` pasa a `resultado`; `servido`, a `descargado`) | P-9 |

Las tablas que cambian de clave se rehacen: una nueva con el sufijo `_v2`, se copian las filas (con el anfitrión sacado de `remote_spaces`), se borra la vieja y se renombra la nueva. Una carpeta remota que ya se usaba queda `activo`: no hay que volver a aceptarla.

### 4.5 Migración 3 (esquema v1.3)

Archivo: [esquema/migraciones/device-3.sql](esquema/migraciones/device-3.sql). Solo cambia `device.sqlite`; `space.sqlite` y las réplicas siguen en el esquema 2.

| Qué | Por qué |
|---|---|
| `identity.admin_public_key` admite `NULL` | La clave de administración se crea al emparejar el primer equipo, no en el primer arranque (`D-71`) |
| `identity.public_key` de 65 bytes y `identity.name` de 1 a 64 caracteres | Lo que ya validaba la app (`core::equipo`), ahora también en el esquema |

SQLite no cambia una columna de `NOT NULL` a `NULL`, así que `identity` se rehace (`identity_v3`, copiar, borrar y renombrar). Ajustes nuevos en `settings` desde el set A de la fase 1: `asistente_paso` (paso del primer arranque, V-11) y `ventana` (ancho, alto y si estaba maximizada, HU-1.01).

## 5. `replicas/<anfitrión>-<space_id>.sqlite`

Lo que un miembro sabe de un espacio ajeno. Solo guarda entradas activas: cuando el anfitrión borra algo, la fila desaparece de aquí. La papelera y el historial se piden al anfitrión cuando se abren.

- Con permiso `ver` pero sin `leer`, `content_hash` llega vacío.
- En modo perezoso (iPhone con espacios grandes), `children_loaded_seq` indica de qué carpetas se han cargado los hijos.
- `meta.seq` es la revisión del anfitrión que refleja la réplica entera. Nunca hay una mezcla de dos revisiones.
- Desde la v1.2, `meta.host_device_id` dice quién la comparte (`D-65`; el nombre del archivo lleva los dos identificadores en hexadecimal) y `meta.catalog_lthash` guarda la huella del catálogo calculada sobre la réplica, para comprobar el punto de control antes de publicarla (P-2).

```sql
-- replicas/<space_id>.sqlite — una por espacio remoto, en el miembro.
-- Solo contiene entradas activas. Una resincronización completa construye un archivo nuevo y lo cambia por este.
PRAGMA journal_mode = WAL;
PRAGMA user_version = 1;

CREATE TABLE meta (
  id        INTEGER PRIMARY KEY CHECK (id = 1),
  space_id  BLOB    NOT NULL CHECK (length(space_id) = 16),
  epoch     BLOB    NOT NULL,
  seq       INTEGER NOT NULL                                  -- revisión del anfitrión que refleja esta réplica
);

CREATE TABLE remote_entries (
  file_id       BLOB    PRIMARY KEY CHECK (length(file_id) = 16),
  parent_id     BLOB,
  name          TEXT    NOT NULL,
  name_key      TEXT    NOT NULL,
  kind          TEXT    NOT NULL CHECK (kind IN ('archivo','carpeta')),
  category      TEXT    CHECK (category IN ('texto','binario','asset')),
  version_id    INTEGER,
  version_no    INTEGER,
  content_hash  BLOB,                                         -- NULL si el miembro no tiene permiso de lectura
  size          INTEGER,
  modified_at   INTEGER,
  protected     INTEGER NOT NULL DEFAULT 0,
  has_content   INTEGER NOT NULL DEFAULT 1,                   -- 0 = contenido no conservado en el anfitrión
  changed_seq   INTEGER NOT NULL,
  children_seq  INTEGER NOT NULL DEFAULT 0,
  children_loaded_seq INTEGER                                 -- réplica perezosa: hasta dónde se cargaron sus hijos
) WITHOUT ROWID;

CREATE UNIQUE INDEX remote_entries_name   ON remote_entries (parent_id, name_key);
CREATE INDEX        remote_entries_parent ON remote_entries (parent_id);
```

## 6. Consultas de referencia

Son las que el diseño necesita que sean rápidas. Las seis primeras localizan sus filas por índice, y un test lo comprueba con `EXPLAIN QUERY PLAN` en cada cambio (`las_consultas_de_referencia_usan_indice`). Las dos últimas recorren tablas enteras a propósito; se indica en cada una.

**Listar una carpeta ahora:**

```sql
SELECT file_id, name, kind, current_version_id
FROM entries
WHERE parent_id = :carpeta AND deleted = 0
ORDER BY kind DESC, name_key;
```

**Qué ha cambiado desde la revisión N** (lo que pide un miembro al conectar):

```sql
SELECT * FROM entries
WHERE changed_seq > :n AND shareable = 1
ORDER BY changed_seq
LIMIT 1000;
```

**Listar una carpeta tal como estaba en la revisión N** (viaje en el tiempo):

```sql
SELECT file_id, name, version_id
FROM entry_revs
WHERE parent_id = :carpeta
  AND seq_from <= :n AND (seq_to IS NULL OR seq_to > :n)
  AND deleted = 0;
```

**Qué cambió entre dos revisiones:**

```sql
SELECT file_id, seq_from, parent_id, name, version_id, deleted
FROM entry_revs
WHERE seq_from > :n1 AND seq_from <= :n2
ORDER BY seq_from;
```

Usa el índice `entry_revs_seq` (v1.2). Sin él recorría toda la historia: 62-112 ms con 600 000 filas en el PC de pruebas (TT-0.11), del orden de 1 s con 5 millones.

**Historial de un archivo:**

```sql
SELECT version_no, size, storage, origin, author_device_no, created_at, lines_added, lines_removed
FROM versions
WHERE file_id = :archivo
ORDER BY version_no DESC;
```

**Papelera** (usa el índice parcial `entries_trash`, que solo contiene lo borrado):

```sql
SELECT file_id, name, parent_id, changed_seq
FROM entries
WHERE deleted = 1
ORDER BY changed_seq DESC;
```

**¿Existe ya este contenido en el espacio?** (duplicados al subir una foto, y búsqueda de contenido conservado):

```sql
SELECT e.file_id, e.name
FROM versions v
JOIN entries e ON e.file_id = v.file_id AND e.current_version_id = v.version_id
WHERE v.content_hash = :hash AND e.deleted = 0;
```

**Espacio que ocupa el historial** (suma tablas enteras; se calcula en segundo plano y se guarda, no en cada consulta):

```sql
SELECT (SELECT COALESCE(SUM(stored_len), 0) FROM chunks)
     + (SELECT COALESCE(SUM(size), 0) FROM contents WHERE storage = 'whole') AS bytes;
```

## 7. Qué filas cambia cada operación

| Operación | `entries` | `entry_revs` | `versions` | Almacén | `log` |
|---|---|---|---|---|---|
| Crear archivo | +1 | +1 | +1 | Bloques nuevos (si se versiona) | +1 |
| Crear carpeta | +1 | +1 | — | — | +1 |
| Nueva versión | 1 modificada | cierra 1, abre 1 | +1 | Solo los bloques que cambian | +1 |
| Cambios en el disco (un grupo de hasta 500, regla 13) | las que cambian | cierra 1, abre 1 por versión nueva | +1 por archivo con otra huella; 0 si es igual | Los bloques de los textos; enlace en `whole\` de los documentos | +1 por versión (`nueva_version`) y por entrada nueva más alta (`crear`) |
| Documento que pasa de `binary_versions_kept` (dentro de la anterior, regla 14) | — | — | la más antigua con contenido pasa a `storage = 'none'` | Se quita su archivo de `whole\` | +1 (`purgar`) |
| Abrir el historial (cifras de líneas, regla 14) | — | — | `lines_added`, `lines_removed` de las que falten | — | — |
| Renombrar o mover (archivo o carpeta entera, regla 18) | 1 modificada (y la marcada más antigua que deja de chocar, si la hay) | cierra 1, abre 1 | — | — | +1 (`mover`, «antes → después») |
| Borrar (archivo o carpeta entera, regla 19) | 1 marcada | cierra 1, abre 1 | Lo sin copia enviado desde la app pasa a `storage = 'whole'` | Su enlace duro en `whole\` | +1 (`borrar`) |
| Restaurar de la papelera (regla 19) | 1 modificada, +1 por carpeta recreada; lápida de lo que no se puede recuperar | cierra 1, abre 1 por cada una | Lo que solo tenía copia por la papelera vuelve a `storage = 'none'` | Nada (los enlaces y bloques ya están; se quita el enlace que sobra) | +1 (`restaurar`) y +1 por carpeta recreada (`crear`) |
| Cambio en el disco de un archivo sin copia previa (regla 16) | 1 modificada | cierra 1, abre 1 | +1; la anterior queda sin contenido | Nada (el texto grande no se guarda; el documento escrito encima pierde su enlace) | +1 (`nueva_version`) y +1 (`purgar`, «ruta (vN, sobrescrita)») |
| Ajustes de la carpeta y marca del diario USN (regla 16) | — | — | — | — | — |
| Punto de control del registro (regla 17) | — | — | — | — | — (+1 en `checkpoints`) |
| Cambio en el disco de un texto sin espacio libre por encima de la reserva (regla 17) | 1 modificada | cierra 1, abre 1 | +1 con `storage = 'none'` | Nada | +1 (`nueva_version`, «ruta (sin copia: falta espacio)») |
| Recuperar la copia al volver el espacio (regla 17) | — | — | la versión pasa a `chunks` | Sus bloques | — |
| Volver a una versión anterior (restaurar, regla 15) | 1 modificada | cierra 1, abre 1 | +1 (apunta a la restaurada) | Nada: los bloques ya existen; en un documento, el restaurado es una copia en el disco | +1 (`restaurar`), y la fila de `intents` se borra |
| Salta el freno de seguridad (regla 25) | — | — | — | — | +1 (`freno`), y una fila en `brake_events` |
| Decidir sobre el freno (regla 25) | — (las de restaurar, aparte) | — | — | — | +1 (`aprobar`) |
| Cambiar de sitio la carpeta compartida (regla 24) | — | — | — | — | — |
| Guardar sin cambios | — | — | — | — | — |
| Propuesta rechazada o en conflicto | — | — | — | — | +1, y fila en `applied_ops` |
| Cambiar las reglas: ignorar lo que estaba (o quitar la regla) | `excluded` en la entrada y todo lo de dentro | cierra 1, abre 1 por cada entrada más alta | — | — | +1 por cada entrada más alta («retirar» o «restaurar») |

En todas las que cambian algo: `space.seq` sube en uno y `children_seq` de la carpeta padre se actualiza.

## 8. Tamaño esperado

Estimaciones de la revisión de escalabilidad, por fila. **Medido en TT-0.11** (PC de pruebas, esquema 1): **999 bytes por entrada** (con su primera versión, dos bloques, su historia y su registro) y **625 bytes por cambio** (versión, dos bloques, historia y registro). El índice `entry_revs_seq` de la v1.2 añade unos 20 bytes por fila de historia.

| Dato | Tamaño aproximado por fila |
|---|---|
| Entrada del catálogo, con índices | 220 bytes |
| Fila de historia de entradas | 110 bytes |
| Versión, con índices | 230 bytes |
| Bloque | 90 bytes |
| Entrada del registro | 300 bytes |
| Entrada en la réplica de un miembro | 280 bytes |

Ejemplo medido: un espacio con 100 000 archivos y 500 000 cambios acumulados ocupa **393 MB** de base de datos (se estimaban 250 MB), sin contar el contenido. Límite soportado: 1 000 000 de entradas activas y 5 000 000 de filas históricas por espacio, unos **4,1 GB** de base.

## 9. Lo que queda abierto

| Qué | Cuándo se cierra |
|---|---|
| Formato exacto de `contents.manifest` y de los paquetes | Implementado en el prototipo de TT-0.05 (32 bytes de huella + u32 de longitud por bloque; paquetes `ATMPAQ01`); se escribe aquí en la fase 1 |
| ~~Formato de los bytes firmados de propuestas, puntos de control, justificantes y registros de pares~~ | Hecho: `PROTOCOLO.md` apartado 5 (TT-0.10) |
| Dónde espera una propuesta a que termine su subida (estado "subida", RP-18) | Fase 4 |
| ~~Índice adicional para comparar dos revisiones en espacios grandes~~ | Hecho en la v1.2: `entry_revs_seq` (TT-0.11) |
| Tablas de espejo, buzón y traspaso de anfitrión | Antes de la fase 6 |
| Procedimiento de purga (desactiva los disparadores de solo añadir) | Fase 5 |

## 10. Cómo se cambia el esquema

El código crea las bases a partir de los archivos de `esquema/`, incrustados al compilar (`core/src/db/schema.rs`). La versión del esquema se guarda en `PRAGMA user_version`.

- **Desde el set I de la fase 0 (v1.2) cada cambio es una migración**, aunque aún no haya ninguna versión publicada: así el sistema de migraciones se prueba con cambios de verdad antes de que haga falta. Los archivos de la versión 1 (`esquema/*.sql`) quedan congelados; cada migración es un archivo `esquema/migraciones/<base>-<n>.sql`, añadido al final de la lista en `schema.rs`, y su descripción aquí.
- Cada migración se aplica en una transacción: o entra entera, o la base queda como estaba. Mientras dura, las claves foráneas están desactivadas (lo pide SQLite para rehacer una tabla: crear la nueva, copiar, borrar la vieja y renombrar), y antes de confirmar se comprueban todas con `PRAGMA foreign_key_check`; si alguna fila no cuadra, la migración se deshace. Una base creada por una versión más nueva de la app no se abre.
- Cada migración trae su test con datos de la versión anterior (`core/tests/esquema_v2.rs` para la 2, `core/tests/esquema_v3.rs` para la 3).

## Historial del documento

| Versión | Fecha | Cambios |
|---|---|---|
| 1.0 | 2026-11-15 | Primera versión del esquema. |
| 1.1 | 2026-11-15 | Al escribir los tests (TT-0.12) aparecieron dos consultas que recorrían la tabla entera: se añade el índice parcial `entries_trash` para la papelera y se corrige la consulta de contenido ya existente. Nueva sección 10. |
| 1.2 | 2026-11-28 | Set I (TT-0.13): esquema 2 por migración (secciones 3.5, 4.4 y 5), con lo que pide el protocolo (P-9 de `PROTOCOLO.md`: `D-65`, `D-66`, P-2, P-3, P-8, P-19, RP-24), los parámetros del almacén dentro de `space.sqlite` y el índice `entry_revs_seq`. Las migraciones desactivan y comprueban las claves foráneas (sección 10). |
| 1.3 | 2026-12-10 | Set A de la fase 1: migración 3 de `device.sqlite` (sección 4.5): la clave de administración se crea al emparejar (`D-71`); comprobaciones de tamaño en `identity`. Ajustes `asistente_paso` y `ventana`. |
| 1.4 | 2026-12-13 | Set D de la fase 1: migración 3 de `space.sqlite` (sección 3.6), `entries.excluded` para lo ignorado por una regla (`D-77`). Reglas 11 y 12 de 3.3 (preparar el historial, del set C, y lo ignorado). Fila de cambiar las reglas en la sección 7. |
| 1.5 | 2026-12-14 | Set E de la fase 1: regla 13 de 3.3 (lo que cambia en el disco, `D-78`) y su fila en la sección 7. Sin cambios en el esquema. |
| 1.6 | 2026-12-15 | Set F de la fase 1: migración 4 de `space.sqlite` (sección 3.7), `space.binary_versions_kept` (`D-59`, `D-79`). Regla 14 de 3.3 (documentos que pasan del límite, cifras de líneas, leer sin migrar) y sus filas en la sección 7. |
| 1.7 | 2026-12-15 | Set G de la fase 1: migración 5 de `space.sqlite` (sección 3.8), umbral de ráfagas en `space` y en `rules` (`D-80`). Regla 15 de 3.3 (restaurar con el diario de intenciones, estados `en_uso` y `cambia_sin_parar`) y su fila en la sección 7. |
| 1.8 | 2026-12-16 | Set H de la fase 1: migración 6 de `space.sqlite` (sección 3.9): «Ahorrar espacio», avisos de archivo grande y marca del diario USN (`D-80`, `D-81`). Regla 16 de 3.3 (ajustes sin revisión y lo perdido sin copia previa en el registro) y sus filas en la sección 7. |
| 1.9 | 2026-12-17 | Set I de la fase 1: regla 17 de 3.3 (puntos de control con la huella del catálogo a cero, testigo y última comprobación en `device.sqlite`, versiones sin copia por falta de espacio y su recuperación, `D-83`) y sus filas en la sección 7. Sin cambios en el esquema. |
| 2.0 | 2026-12-18 | Set J de la fase 1: migración 7 de `space.sqlite` (sección 3.10): la clave de nombre de P-14 de verdad y `entries.name_problem` (`D-84`). INV-11 entre lo compartible (3.2). Regla 18 de 3.3 (renombrar y mover, motivos y choques, «No está en el disco» conserva sus datos, deshacer una carpeta nueva) y su fila en la sección 7. |
| 2.1 | 2026-12-19 | Set K de la fase 1: regla 19 de 3.3 (la papelera: lo vivo, enviar, sin copia previa, restaurar y lo que vuelve con su identificador, `D-85`), la regla 13 ya no deja «No está en el disco» y sus filas en la sección 7. Sin cambios en el esquema. |
| 2.2 | 2026-12-23 | Set M de la fase 1: regla 21 de 3.3 (añadir desde la app, intención `anadir`, `D-87`). Sin cambios en el esquema. |
| 2.3 | 2026-12-24 | Sets N y O de la fase 1: reglas 22 y 23 de 3.3 (ver como estaba, `D-88`; protegidos, duplicados y dejar de compartir, `D-89`). Sin cambios en el esquema. |
| 2.2 | 2026-12-22 | Set L de la fase 1: regla 20 de 3.3 (comprobar la carpeta, «Arreglar» y los temporales del arranque, `D-86`). Sin cambios en el esquema. |
| 2.4 | 2026-12-25 | Set P de la fase 1: migración 8 de `space.sqlite` (sección 3.11), qué es cada activación del freno en `brake_events` (`D-91`). Reglas 24 y 25 de 3.3 (dónde está la carpeta, `D-90`; el freno) y sus filas en la sección 7. Ajuste `brake_since`. |
| 2.5 | 2026-12-27 | Set Q de la fase 1: migración 9 de `space.sqlite` (sección 3.12): índices por nombre y de lo que falta por preparar (`D-92`) y `large_notified.opened_at` (`D-93`). |
| 2.6 | 2026-12-28 | Set Q de la fase 1: qué se confirma sin esperar al disco y quién vuelca el diario (`D-94`). Sin migración. |
