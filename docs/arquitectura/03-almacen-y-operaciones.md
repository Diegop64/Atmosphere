# Atmosphere — Arquitectura · El anfitrión: disco, almacén de versiones y cola de operaciones

> Parte de [ARQUITECTURA.md](../ARQUITECTURA.md) v0.11 · secciones 6.1 a 6.4. Los identificadores (`D-xx`, `INV-xx`, `H-xx`, `S-xx`) se explican en el índice.

## 6. El anfitrión: almacenamiento y versionado

### 6.1 Disposición en disco

```
F:\                                    ← volumen del espacio (NTFS o APFS, D-35)
├── Proyectos\                         ← raíz del espacio: árbol REAL, legible desde el Explorador
│     informe.md
│     fotos\viaje.jpg
└── .atmosphere\<space_id>\             ← interno, oculto, permisos solo para el usuario de la app
      space.sqlite                      ← catálogo, versiones, historia de entradas, log
      packs\000001.pack …               ← bloques de contenido, agrupados en paquetes de solo añadir
      whole\ab\cd\abcdef…               ← archivos enteros: papelera de assets y archivos grandes
      staging\                          ← contenidos entrantes aún sin verificar

%LOCALAPPDATA%\Atmosphere\             ← (macOS: ~/Library/Application Support/Atmosphere)
      device.sqlite                     ← pares, permisos firmados, réplicas de catálogos ajenos,
                                          bandeja de salida
      cache\  work\  sent\  outbox\        ← caché, carpetas de trabajo, enviados, contenido pendiente
```

**Por qué así (`D-11`, `D-33`):**

- Todo lo de un espacio vive **en su mismo volumen**, en `<raíz del volumen>\.atmosphere\`. Así enviar algo a la papelera o al almacén es un renombrado instantáneo, y si el disco se lleva a otro equipo el historial va con él.
- **No se puede compartir la raíz de un volumen** (`F:\` entero), porque `.atmosphere` quedaría dentro del espacio (INV-12).
- La **confianza no viaja con el disco**: quién está emparejado y con qué permisos vive en `device.sqlite`, firmado (9.2). Un disco conectado a otro equipo lleva datos e historial, no accesos.
- Lo que un equipo guarda de **espacios ajenos** (caché, carpetas de trabajo, enviados, pendientes) vive en su carpeta de datos local, marcada como excluida de indexación y de copias en la nube del sistema (SEC-23).

**Qué guarda el almacén:**

- La **versión actual** de cada archivo está en su ruta real con su nombre real.
- **Texto y código:** el almacén guarda todas sus versiones, **incluida la actual** (copia anticipada, `D-21` corregida por `D-58`), como **bloques deduplicados** (6.1.1, `D-24`). Dos versiones que comparten el 95 % del contenido comparten el 95 % de los bloques.
  - La copia de la versión actual es imprescindible para versionar cambios hechos en disco: si alguien modifica el archivo directamente, el contenido anterior ya está sobrescrito cuando la app se entera (`H-27`). Git hace lo mismo con `.git`.
  - **Coste, medido en TT-0.05:** en torno al 20 % del tamaño del archivo.
  - **Umbral de archivo grande** (50 MB, configurable por espacio): por encima no hay copia anticipada.
- **Documentos** (categoría binario: Office, PDF, PSD…): **no hay copia anticipada** (`D-58`). Su copia ocuparía el 100 % del archivo (el 50 % en un PSD) y duplicaría la carpeta, que es lo que el proyecto quiere evitar.
  - Tienen versión cuando el cambio se hace **desde la app o llega de otro equipo**: la app guarda el archivo anterior en el historial antes de sustituirlo.
  - Frente a **cambios hechos en disco**, el historial guarda un **enlace duro** al archivo (no ocupa espacio). Si el programa guarda con un archivo nuevo (Word, Excel), el enlace conserva la versión anterior; si escribe encima, se pierde y se registra (6.5). *Probado en TT-0.05:* PDF Gear y el Bloc de notas escriben encima (versión perdida, aceptado en `D-58`); Word y Excel documentan guardar con un archivo nuevo, pero no se han podido probar.
  - **Retención (`D-59`):** se conservan las 10 últimas versiones de cada documento (modificable por espacio; 0 = sin límite). Las más antiguas pasan a `storage = none`.
- Los **assets** no se copian al almacén. Cuando se sustituyen o se borran a través de la app, el archivo entero se mueve a `whole\`, sin trocear ni comprimir, que es lo que permite hacerlo con un renombrado.
- **Espacio a la vista (`D-70`).** La app muestra siempre, por carpeta y en total, lo que ocupan los archivos y lo que cuesta gestionarlos (historial, papelera, base de datos y temporales). Las cifras salen de lo que el índice ya sabe (tamaño de cada paquete, de cada archivo entero y de la base), se actualizan con cada lote del escritor y no obligan a recorrer el disco. Lo de un archivo concreto (sus versiones, contando una vez los trozos que comparten) se calcula al pedirlo.
- Cada versión indica **cómo está guardada** (`storage`): `chunks` (bloques), `whole` (archivo entero) o `none` (contenido no conservado). Una versión `none` existe en el historial con su hash, tamaño y fecha, pero no se puede abrir ni restaurar (6.8).
- **Reserva de espacio libre:** el máximo entre el 5 % del volumen y 10 GB. Si se agota, la app sigue registrando cambios hechos en disco pero ya no puede guardar su copia: lo avisa de forma visible y marca esas versiones como `none` (DUD-32).

#### 6.1.1 Cómo se guardan las versiones: bloques, no copias completas (`D-24`)

Una versión nueva no guarda el archivo entero otra vez: guarda solo lo que cambió.

Explicación paso a paso, con ejemplos y comparación con Git: [GUIA-CONCEPTOS.md](../GUIA-CONCEPTOS.md), apartado 2.

1. Cada contenido se corta en **bloques de tamaño variable**, con los cortes decididos por el propio contenido (*content-defined chunking*, FastCDC). Así, insertar una línea al principio de un archivo solo altera el bloque donde cae; los demás quedan idénticos.
2. Cada bloque se identifica por su hash, se comprime (zstd) y se guarda **una sola vez**, dentro de un **paquete** de 128 MB de solo añadir (TT-0.05). Guardar millones de bloques como archivos sueltos haría el almacén lento y muy pesado en NTFS (ESC-04). El índice (qué bloque está en qué paquete y en qué posición) vive en `space.sqlite`.
3. Una versión es una lista ordenada de hashes de bloque (su *manifiesto*), más el hash del archivo completo.
4. Para recuperar una versión se leen sus bloques en orden y se comprueba el hash completo.

Por qué bloques y no "parches" encadenados de una versión a la siguiente:

- **Cada versión se reconstruye por sí sola.** Con parches encadenados, para llegar a la versión 3 hay que aplicar todos los intermedios, y un parche dañado inutiliza todo lo que depende de él.
- **Memoria constante**: un archivo de varios GB se procesa en streaming.
- **Deduplica también entre archivos distintos** y entre copias del mismo archivo.
- Los archivos más pequeños que un bloque se guardan como un único bloque comprimido. Cien versiones de un texto de 10 KB ocupan unos cientos de KB.

**Dónde ahorra y dónde no.** Hay que saberlo antes de contar con ello:

| Tipo | Ahorro entre versiones |
|---|---|
| Texto, código, CSV, JSON, formatos sin comprimir (PSD, volcados, imágenes de disco) | Alto: solo se guarda lo que cambió |
| Office (`.docx`, `.xlsx`, `.pptx`), PDF comprimido, `.zip` | **Bajo en general.** Por dentro están comprimidos, y un cambio pequeño altera casi todos los bytes del archivo. Le pasa igual a Git. **Excepción medida (TT-0.05):** cuando el mismo programa guarda dos veces, las partes del zip que no cambian salen iguales y una versión de Word o PowerPoint ocupa el 2-9 % (Excel, la mitad). Falta confirmarlo con documentos guardados por Office de verdad. |
| Fotos, vídeo, audio | Ninguno; por eso no se versionan |

Para los formatos de Office existe una mejora posible (descomprimirlos antes de trocearlos), recogida en la sección 15.

Este mecanismo no afecta a ver diferencias: el diff de texto se calcula al momento comparando dos versiones reconstruidas.

**Reglas del almacén:**

- **Tamaños de bloque (fijados en TT-0.05 y TT-0.11):** mínimo 4 KB, medio 16 KB, máximo 64 KB por debajo del umbral de archivo grande; media de 1 MiB por encima. Con 16 KB las versiones ocupan entre la mitad y la cuarta parte que con 64 KB, a la misma velocidad, a cambio de un índice del 1,2 % del contenido. **zstd nivel 3**, y sin comprimir si no ahorra un 5 %.
- Los parámetros (tamaños de bloque y de paquete, nivel de zstd) se fijan al crear el almacén y no cambian: el tamaño máximo de bloque es también el límite de descompresión (SEC-31).
- Todo bloque se verifica contra su hash al escribirlo y al leerlo. Si llega de otro equipo, antes de escribirlo.
- La descompresión tiene siempre un límite de salida igual al tamaño máximo de bloque.
- Los bloques se escriben antes y fuera de la transacción, con un único `fsync` por lote. Tras un apagado, el paquete abierto se recorta al último punto confirmado; si un paquete mide menos de lo confirmado, se dice, no se tapa. Al abrir, los paquetes sin sellar, salvo el último, se sellan (TT-0.05, hallazgo 2).
- Cada registro del paquete lleva también la huella de su bloque: permite detectar un índice que apunta al registro equivocado y rehacer el índice entero leyendo los paquetes si `space.sqlite` se perdiera (6.8).
- No hay contador de referencias por bloque. El texto no se purga; para la purga de versiones de documentos (`D-59`) se decide en la fase 1 si esas versiones se guardan como archivo entero en `whole\` (purgar es borrar un archivo) o como bloques, calculando qué bloques siguen vivos recorriendo los manifiestos (ESC-07).

### 6.2 Identidad de un archivo

Un archivo se identifica por un `file_id` interno (UUID), no por su ruta ni por su hash:

- La **ruta** puede cambiar (renombrar, mover) sin perder el historial.
- El **hash** identifica contenidos: sirve para detectar cambios, deduplicar y verificar transferencias.

### 6.3 Categorías de archivo

La categoría se decide por el **contenido real** (primeros bytes), contrastado con la extensión. Si no coinciden, el archivo se marca como sospechoso y se trata como binario.

| Categoría | Ejemplos | Versiones | Diferencias |
|---|---|---|---|
| **Texto** | `.md`, `.txt`, código, `.json`, `.csv` | Todas | Línea a línea |
| **Binario** | `.docx`, `.xlsx`, `.pdf`, `.psd` | Las 10 últimas (`D-59`); sin copia anticipada (`D-58`) | Solo metadatos (tamaño, hash, fecha) |
| **Asset** | imagen, vídeo, audio, `.zip`, `.iso` | No. Si el contenido cambia, se pregunta (6.9) | Solo metadatos |

- Un archivo de texto mayor que un umbral (propuesto: 5 MB) o con codificación no reconocida se trata como binario.
- El seguimiento de renombrados y movimientos se aplica a **todas** las categorías, porque depende del `file_id` y no del tipo (`H-08`).

**Reglas de categoría (DUD-04, SEC-32):**

- **La categoría es de cada versión**; la de la entrada es la de su versión actual. Lo que decide si se guarda una versión es la categoría del contenido nuevo.
- Texto ↔ binario: el historial continúa; el diff de líneas solo se ofrece cuando las dos versiones comparadas son texto.
- Versionable → asset: la entrada conserva su historial; las versiones nuevas se registran sin contenido (`storage = none`). La pregunta de 6.9 solo se hace si el contenido existente y el nuevo son assets.
- Asset → versionable: empieza a versionarse con la primera versión versionable.
- (Solo texto, `D-58`.) Cruzar el umbral de 50 MB hacia arriba: la última versión por debajo ya está guardada; la nueva no se copia. Hacia abajo: se toma la copia en ese momento.
- Cambiar el umbral de un espacio no borra lo ya guardado; si se sube, se ofrece copiar en segundo plano los archivos que pasan a estar protegidos, con estimación de espacio.
- La detección de tipo es una comodidad, no un control de seguridad. Una versión cuyo tipo detectado deja de casar con su extensión o con la versión anterior se acepta (lo anterior se conserva) y cuenta como señal para el freno (6.7).
- Las estadísticas de líneas añadidas y quitadas se calculan fuera de la cola, con un límite de 200 ms; si se supera, se dejan vacías y se calculan al abrir el historial (ESC-23).

### 6.4 Camino de una operación

Todas las operaciones de un espacio pasan por una cola con **un único escritor**:

```
 Orígenes:  interfaz local │ cambios detectados en disco │ propuestas de miembros
                           ▼
              ┌──────── cola del espacio (un escritor) ────────┐
              │ 1. Autenticar origen y comprobar permisos       │
              │ 2. Validar ruta y nombre (INV-05, INV-11)       │
              │ 3. Comprobar versión base → ¿conflicto?         │
              │ 4. Aplicar protecciones (6.7) → ¿aprobación?    │
              │ 5. Anotar la intención (diario)                 │
              │ 6. Cambiar el disco (atómico)                   │
              │ 7. Transacción: catálogo + versión + log + seq  │
              │ 8. Borrar la intención y notificar a miembros   │
              └─────────────────────────────────────────────────┘
```

**Coherencia entre disco y base de datos.** El disco y SQLite no comparten transacción, así que un apagado entre los pasos 6 y 7 los dejaría desalineados. Por eso el paso 5 anota antes qué se va a hacer; al arrancar, las intenciones sin cerrar se completan o se deshacen comparando hashes.

**Escritura de una nueva versión (texto y binario):**

1. El contenido nuevo llega a `staging\` y se verifica su hash.
2. Si el hash es igual al actual, la operación termina sin crear versión.
3. El contenido nuevo se trocea y se guardan en el almacén solo los bloques que no existían (6.1.1). La versión anterior ya está allí desde que se creó.
4. El contenido nuevo se coloca en la ruta real con un renombrado atómico.

**Cómo es el renombrado atómico en Windows (TT-0.03).** El temporal se escribe en **la misma carpeta** que el destino (y por tanto en el mismo volumen), con un nombre `.<nombre>.atm-sust-<proceso>-<n>.tmp` que el reconciliador excluye; se fuerza a disco (`FlushFileBuffers`) y se renombra sobre el destino con `SetFileInformationByHandle(FileRenameInfoEx)`, `REPLACE_IF_EXISTS` y semántica POSIX (si el sistema de archivos no la admite, `FileRenameInfo`). Con semántica POSIX, quien tiene el archivo abierto permitiendo borrarlo (visores, el Explorador, el antivirus) no impide sustituirlo y sigue viendo lo antiguo; Word, que no lo permite, da "en uso" (código 32). Probado con 500 muertes del proceso a mitad: siempre queda una versión completa. **Al arrancar se borran los temporales `*.atm-sust-*.tmp`** que hayan quedado en la carpeta compartida. En Windows la sustitución tarda unos 3 ms de media, con picos de 200 ms (probablemente el antivirus): por eso el temporal se escribe antes y fuera de la fase corta (6.4.1).

Los assets siguen el camino de 6.9.

En Windows, un archivo abierto por otro programa puede impedir el paso 4. La operación se aparca, se reintenta con espera creciente y, si persiste, queda como "bloqueada por archivo en uso", visible en la interfaz (`H-14`). **La cola no se detiene** por ello.

**Comprobar el disco antes de sustituir (DUD-38).** Si alguien acaba de editar un archivo en el anfitrión y la app aún no lo ha procesado, aplicar encima una propuesta de un miembro destruiría esa edición. Por eso, antes del paso 4:

1. Se comparan tamaño, fecha e identificador del archivo en disco con los últimos registrados.
2. Si no coinciden, primero se registra ese cambio como versión de origen `disco` y la propuesta se evalúa contra ella (normalmente acaba en conflicto).
3. El archivo actual se aparta con un renombrado, se comprueba que es el que se esperaba y solo entonces se coloca el nuevo. Así no queda hueco entre comprobar y sustituir.

**Dos renombrados, con el diario de intenciones (`D-69`).** Apartar y colocar son dos pasos: si el proceso muere entre ellos, la ruta queda vacía un momento. Por eso el diario de intenciones (paso 5) anota el apartado antes de hacerlo, y al arrancar, **antes del escaneo inicial**, cada intención abierta se cierra: si el nuevo ya está colocado, se termina; si no, el archivo apartado vuelve a su sitio. Así el reconciliador nunca ve ese hueco como un borrado. Se prueba en la prueba de apagado de la fase 1 (`H-15`). Un solo renombrado (TT-0.03) no tiene ese hueco, pero deja un instante entre comprobar y sustituir en el que otro programa podría escribir: es lo que `DUD-38` quiere evitar.

#### 6.4.1 Rendimiento de la cola (ESC-01, ESC-03)

Con un escritor que hace tres escrituras forzadas a disco y una firma por operación, descomprimir un zip de 50 000 archivos tardaría de minutos a casi una hora. Reglas para evitarlo:

- **Las operaciones de origen `disco` no usan diario de intenciones**: el disco ya cambió; si el proceso muere, el siguiente escaneo lo detecta otra vez.
- **Lotes:** el reconciliador entrega grupos (hasta 500 cambios o 200 ms) y el escritor los aplica en **una** transacción, también lo nuevo; lo que cuesta no depende de lo grande que sea la carpeta (`D-92`). Medido en TT-0.11 con la tormenta de 50 000 archivos: ver la tabla de límites de FASES-DESARROLLO.md.
- **Fase corta:** el escritor solo comprueba, renombra y confirma (objetivo: menos de 50 ms por operación). Todo lo largo (recibir, calcular el hash mientras se recibe, trocear, comprimir, escribir bloques) ocurre antes y en paralelo.
- **Orden por archivo, no global:** las operaciones sobre un mismo archivo (o sobre una carpeta y sus descendientes en movimientos) esperan su turno; las demás no.
- **Prioridades:** interfaz local, después propuestas de miembros, después cambios detectados en disco.
- **Qué espera al disco** (`D-94`): lo que se puede volver a leer de la carpeta (lo nuevo y lo renombrado) se confirma sin forzarlo; todo lo demás, forzado. El escritor no fuerza los paquetes al preparar el historial ni vuelca el diario de la base: lo hacen otros hilos.
- **Firmas por punto de control, no por entrada** (9.5): firmar cada entrada con una clave dentro del chip de seguridad costaría unos 12 ms cada una en el PC de pruebas (TT-0.06), unas 140 veces más que en memoria, y más en TPM lentos (ESC-02).
