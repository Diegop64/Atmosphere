# Atmosphere — Plan de la fase 0: Cimientos

| | |
|---|---|
| **Fase** | 0 · Cimientos |
| **Historias** | 13 tareas técnicas (TT-0.01 a TT-0.13), 26 puntos |
| **Resultado** | Ninguna función para el usuario. Un repositorio que compila, las piezas arriesgadas probadas en vuestros equipos, y el protocolo escrito. |
| **Corresponde a** | [ARQUITECTURA.md](../../ARQUITECTURA.md) v0.9 · [backlog](../README.md) |

## Para qué sirve esta fase

El diseño se apoya en varias piezas que sobre el papel funcionan pero que nadie ha probado en vuestros equipos: el chip de seguridad, la vigilancia de carpetas, el almacén por bloques, el emparejamiento. Si alguna falla, es mucho más barato descubrirlo ahora, con un programa de prueba de cien líneas, que con media aplicación construida encima.

Al terminar la fase, cada supuesto es un dato medido, o hay una alternativa escrita.

> Cada set tiene una fila **Estado** (`pendiente`, `en curso` o `hecho`). Se cambia al cerrar el set y `tablero.py` la lleva al README.

## 1. Las tareas

| Tarea | Qué se hace | Qué responde |
|---|---|---|
| TT-0.01 | Montar el repositorio: estructura, formato, tests, integración continua, auditoría de dependencias | ¿Hay una base común sobre la que trabajar? |
| TT-0.12 | Que el programa cree las tres bases de datos desde `esquema\*.sql` y sepa migrarlas | ¿El esquema del documento es el del código? |
| TT-0.02 | Una ventana mínima de Tauri que hable con el núcleo, en Windows, macOS e iPhone | ¿Sirve el framework elegido? |
| TT-0.09 | Lanzar un análisis de Microsoft Defender desde un programa | ¿Puede incluirlo el análisis al compartir? |
| TT-0.03 | Sustituir un archivo sin dejarlo a medias, también si otro programa lo tiene abierto | ¿Cómo se comporta Windows? |
| TT-0.04 | Vigilar una carpeta donde cambian 200 000 archivos en un minuto | ¿Cuándo se pierden avisos y cómo se recuperan? |
| TT-0.05 | Prototipo del almacén: trocear, comprimir y guardar versiones en paquetes | ¿Cuánto ahorra de verdad con vuestros archivos? |
| TT-0.06 | Crear y usar claves en el chip de seguridad; una clave que exija Windows Hello | ¿Funciona el esquema de tres claves? |
| TT-0.07 | Emparejamiento con código (CPace) entre dos programas | ¿Hay una librería fiable? |
| TT-0.08 | Conexión cifrada entre dos programas que solo se aceptan por su clave, con varios flujos | ¿Vale el transporte elegido y a qué velocidad? |
| TT-0.10 | Escribir la especificación del protocolo y revisarla | ¿Está definido cada mensaje antes de programarlo? |
| TT-0.11 | Sustituir estimaciones por mediciones en la tabla de límites | ¿Son reales los objetivos de las fases siguientes? |
| TT-0.13 | Pasada de coherencia de toda la documentación | ¿Se puede empezar la fase 1 sin contradicciones? |

## 2. Antes de empezar

**En el PC de Windows:**

- Rust (versión estable actual), con el compilador de Visual Studio (Build Tools, carga "Desarrollo para el escritorio con C++").
- Node.js (versión LTS actual), para la interfaz de Tauri.
- Git, y decidir dónde vive el repositorio remoto (hace falta para la integración continua de TT-0.01).
- Un disco NTFS con al menos 20 GB libres para las pruebas.
- Para TT-0.05: una carpeta con archivos **reales vuestros** de varios tipos: código, texto, `.docx`, `.xlsx`, PDF y, si tenéis, PSD. Copias; las pruebas no las modifican, pero mejor no usar originales.

**Para los sets que lo indican:** un Mac (a ser posible con Apple Silicon o chip T2) y un iPhone, y un segundo equipo en la misma red.

**Importante:** casi todas las pruebas de esta fase tocan hardware y sistema (chip de seguridad, Windows Hello, Defender, disco, red). **Hay que ejecutarlas en vuestros equipos.** Una sesión que no corra en el PC puede escribir el código y explicar qué esperar, pero el resultado solo vale si sale de vuestra máquina.

## 3. Cómo no gastar de más en cada sesión

Estas reglas valen para todas las fases:

1. **Un set por sesión.** Al terminar un set, se cierra la sesión y el siguiente empieza en una nueva. El contexto no se arrastra.
2. **Lo aprendido se guarda en archivos, no en la conversación.** Cada prueba deja su resultado en `docs\pruebas\TT-0.nn.md`. La sesión siguiente lee ese archivo (corto) en vez de la conversación anterior (larga).
3. **Cargar solo lo que cita la historia.** Los documentos grandes cuestan mucho contexto:

   | Documento | Tamaño | Cuándo cargarlo |
   |---|---|---|
   | `INTERFAZ.md` | 179 KB | Nunca entero. Solo la ficha de la pantalla que se esté haciendo. En la fase 0, nunca. |
   | `revisiones\REVISION-*.md` | 257 KB | Solo la ficha de un hallazgo concreto, buscándola por su identificador. |
   | `DECISIONES.md` | 52 KB | Solo la decisión citada. |
   | Módulos de `arquitectura\` | 4 a 20 KB cada uno | Solo los que contengan las secciones citadas. |
   | La historia | 1 KB | Siempre. |

4. **Empezar cada sesión con el texto de arranque** que da cada set. Dice exactamente qué leer y qué entregar.
5. **Si un set se alarga, se corta en un punto limpio:** se guarda lo que haya en el archivo de resultado, con un apartado "Pendiente", y se sigue en otra sesión.

**Formato del archivo de resultado** (`docs\pruebas\TT-0.nn.md`):

```
# TT-0.nn — Título
Estado: funciona / funciona con limitaciones / no funciona
Equipo de la prueba: (modelo, sistema, disco)
Qué se probó y cómo ejecutarlo:
Resultados (con cifras):
Limitaciones encontradas:
Qué cambia en el diseño (secciones y decisiones afectadas), o "nada":
Pendiente:
```

## 4. Los sets

Orden: **A** primero. Después **B, C, D, E y F** en cualquier orden (no dependen entre sí). **G** cuando haya un Mac a mano. **H** después de E y F. **I** al final.

```
A ──┬── B ──┐
    ├── C ──┤
    ├── D ──┼── I
    ├── E ──┼── H ──┘
    ├── F ──┘
    └── G (cuando haya Mac)
```

---

### Set A — La base del repositorio

| | |
|---|---|
| **Estado** | hecho |
| **Tareas** | TT-0.01, TT-0.12 (4 puntos) |
| **Necesita de vosotros** | Rust y Node instalados; saber dónde está el repositorio remoto |
| **Cargar** | Las dos historias · `arquitectura\09-datos-y-tecnologia.md` · `esquema\*.sql` · `MODELO-DATOS.md` secciones 2, 3.2 y 3.3 |

**Texto de arranque:**

> Vamos a hacer el set A de la fase 0 de Atmosphere. Lee `docs\backlog\historias\F0\TT-0.01.md` y `TT-0.12.md`, y solo los documentos que citan. Crea el espacio de trabajo de Rust con los módulos core, sync, net, platform, app y daemon; configura formato, linter, tests, `cargo audit` y `cargo deny`, y la integración continua para Windows. Después haz que el módulo core cree las tres bases de datos a partir de `docs\esquema\*.sql`, con un sistema de migraciones numeradas, y escribe los tests que piden las historias. Deja el resultado en `docs\pruebas\TT-0.01.md` y `TT-0.12.md`.

**Cómo verificarlo:**

1. `cargo build` termina sin errores ni avisos.
2. `cargo test` pasa. Entre los tests hay uno que crea las tres bases y comprueba: que no admite dos nombres iguales en una carpeta, que no deja borrar ni modificar el registro, y que una migración de prueba conserva los datos.
3. `cargo audit` y `cargo deny check` se ejecutan y terminan en verde.
4. Introducid a propósito un fallo (por ejemplo, cambiad un `assert` de un test) y subid el cambio: la integración continua debe ponerse en rojo. Deshacedlo.
5. Las carpetas del repositorio coinciden con las de ARQ 11.

---

### Set B — Ventana y antivirus

| | |
|---|---|
| **Estado** | hecho |
| **Tareas** | TT-0.02 (parte de Windows), TT-0.09 (3 puntos) |
| **Necesita de vosotros** | Windows con Defender activo |
| **Cargar** | Las dos historias · `arquitectura\05-funciones-del-espacio.md` sección 6.11 |

**Texto de arranque:**

> Set B de la fase 0. Lee `TT-0.02.md` y `TT-0.09.md`. Primero: una app mínima de Tauri 2 dentro del módulo app, cuya ventana muestre un dato que le devuelve el núcleo en Rust (por ejemplo, la versión del esquema de datos). Solo Windows; la parte de macOS e iPhone va en el set G. Segundo: un programa de prueba que lance un análisis de Microsoft Defender sobre una carpeta y lea si hubo detecciones. Deja los resultados en `docs\pruebas\TT-0.02.md` y `TT-0.09.md`.

**Cómo verificarlo:**

1. La app arranca y la ventana muestra el dato que viene del núcleo. Cambiad ese dato en el código de Rust, recompilad y comprobad que cambia en la ventana.
2. Anotad el tamaño del ejecutable y el tiempo de arranque.
3. El programa de Defender, sobre una carpeta limpia, dice "sin detecciones".
4. Cread en una carpeta el archivo de prueba EICAR (una cadena de texto inofensiva que todos los antivirus detectan a propósito): el programa debe informar de la detección. Es posible que Defender lo borre antes; anotad qué ocurre.
5. **Sin Defender disponible:** el programa debe indicar que no pudo analizar, nunca "sin detecciones". Esto ocurre con otro antivirus instalado (Defender queda en modo pasivo o desactivado) o con Defender deshabilitado por directiva. Desactivar solo la protección en tiempo real **no** sirve de prueba: un análisis lanzado a mano funciona igual y dirá "sin detecciones", que en ese caso es lo correcto. Si no tenéis un equipo con otro antivirus, este caso queda verificado por el test del programa que simula la ausencia de Defender, y se anota así en el resultado.

---

### Set C — El disco en Windows

| | |
|---|---|
| **Estado** | hecho |
| **Tareas** | TT-0.03, TT-0.04 (3 puntos) |
| **Necesita de vosotros** | Un disco NTFS con 20 GB libres; Word o cualquier programa que bloquee archivos |
| **Cargar** | Las dos historias · `arquitectura\03-almacen-y-operaciones.md` sección 6.4 · `arquitectura\04-cambios-en-disco-y-protecciones.md` sección 6.5 |

**Texto de arranque:**

> Set C de la fase 0. Lee `TT-0.03.md` y `TT-0.04.md` y las secciones 6.4 y 6.5 de la arquitectura. Escribe dos programas de prueba en el módulo platform. Uno sustituye un archivo de forma atómica y comprueba qué pasa si está abierto por otro programa y si el proceso muere a mitad. El otro vigila una carpeta mientras un generador crea, modifica y borra 200 000 archivos en un minuto, cuenta cuántos avisos llegan y cuántos se pierden, y prueba que un reescaneo recupera todo. Investiga también si el diario USN de NTFS permite saber qué cambió con el programa cerrado. Resultados en `docs\pruebas\TT-0.03.md` y `TT-0.04.md`.

**Cómo verificarlo:**

1. **Sustitución:** el programa sustituye un archivo mil veces seguidas; al final el contenido es el esperado.
2. **Archivo abierto:** abrid un `.docx` en Word y lanzad la sustitución sobre él: debe fallar con un error claro, y el archivo debe seguir intacto.
3. **Muerte a mitad:** el programa incluye un modo que se mata a sí mismo en mitad de la sustitución, en bucle. Tras 500 repeticiones, el archivo es siempre el antiguo completo o el nuevo completo, nunca uno parcial ni vacío.
4. **Avalancha:** el informe indica cuántos de los 200 000 cambios llegaron como aviso y si el sistema avisó del desbordamiento.
5. **Recuperación:** tras el reescaneo, la lista del programa coincide exactamente con la carpeta (mismo número de archivos y mismos tamaños).
6. El resultado dice, con un sí o un no razonado, si el diario USN sirve.

---

### Set D — El almacén de versiones

| | |
|---|---|
| **Estado** | hecho |
| **Tareas** | TT-0.05 (3 puntos) |
| **Necesita de vosotros** | Nada obligatorio: los archivos de muestra están en `atm-pruebas\permanentes\` (se pueden añadir documentos propios). Si podéis, un disco mecánico además del SSD |
| **Cargar** | La historia · `arquitectura\03-almacen-y-operaciones.md` secciones 6.1 y 6.1.1 · `GUIA-CONCEPTOS.md` apartado 2 |

**Texto de arranque:**

> Set D de la fase 0. Lee `TT-0.05.md` y las secciones 6.1 y 6.1.1 de la arquitectura. Escribe en el módulo core un prototipo del almacén: trocea con FastCDC, comprime con zstd, identifica con BLAKE3 y guarda los bloques en paquetes de solo añadir con su índice en SQLite. Añade una herramienta que, dada una carpeta, guarde cada archivo, luego le aplique cambios pequeños simulados y guarde la versión nueva, y mida cuánto crece el almacén por tipo de archivo. Compara paquetes frente a un archivo por bloque con un millón de bloques. Prueba tres tamaños medios de bloque. Resultado en `docs\pruebas\TT-0.05.md`, con una tabla por tipo de archivo.

**Cómo verificarlo:**

1. **Ida y vuelta:** cada archivo guardado se reconstruye y su huella coincide con la del original. El programa debe hacerlo con todos y decir cuántos comprobó.
2. **Ahorro en texto:** para un archivo de texto o código, la segunda versión con un cambio pequeño ocupa una fracción mínima de la primera.
3. **Ahorro en Office:** para `.docx` y `.xlsx`, anotad cuánto ocupa la segunda versión. El diseño espera que sea casi el tamaño completo; si resulta ser mucho menos, es una buena noticia que hay que anotar.
4. **Bloque dañado:** cambiad a mano un byte de un paquete: al reconstruir, el programa detecta el fallo y dice qué archivos afecta.
5. **Apagado:** matad el programa mientras guarda; al reabrir, el almacén se recorta al último punto confirmado y lo anterior se reconstruye bien.
6. La tabla de resultados incluye la velocidad de guardado en MB/s y la recomendación de tamaño de bloque.
7. **Enlace duro (D-58, añadido el 2026-11-16):** con una copia de un documento en `atm-pruebas\temporales\`, `--example enlace -- preparar <archivo>`, editarlo y guardarlo con su programa, y `-- comprobar <archivo>`. Con Word, Excel y el lector de PDF debe decir CONSERVADA; con el Bloc de notas, PERDIDA. Anotad el resultado de cada programa en `docs\pruebas\TT-0.05.md`.

---

### Set E — Claves y presencia

| | |
|---|---|
| **Estado** | hecho |
| **Tareas** | TT-0.06, parte de Windows (3 puntos) |
| **Necesita de vosotros** | Un PC con TPM 2.0 y Windows Hello configurado (PIN, huella o cara). Si tenéis otro PC sin TPM, también |
| **Cargar** | La historia · `arquitectura\08-seguridad.md` sección 9.2 |

**Texto de arranque:**

> Set E de la fase 0. Lee `TT-0.06.md` y la sección 9.2 de la arquitectura. Escribe en el módulo platform un programa de prueba para Windows que: cree una clave P-256 no exportable en el TPM, firme con ella y verifique la firma; mida cuánto tarda cada firma (mil firmas); cree una segunda clave que solo firme tras Windows Hello; y compruebe qué ocurre en un equipo sin TPM. Resultado en `docs\pruebas\TT-0.06.md`. La parte de Mac va en el set G.

**Cómo verificarlo:**

1. El programa crea la clave, firma un texto y verifica la firma con la clave pública.
2. Reiniciad el PC y ejecutadlo de nuevo en modo "usar clave existente": la clave sigue ahí y firma.
3. **No exportable:** el programa intenta exportar la clave privada y el sistema se lo niega.
4. **Presencia:** al firmar con la segunda clave aparece el diálogo de Windows Hello. Cancelad: no debe firmar.
5. El resultado da el tiempo por firma. Es el dato que confirma por qué las propuestas se firman con una clave de operación y no con la del chip.
6. Queda escrito qué pasa sin TPM y con Windows Hello sin configurar.

---

### Set F — Emparejar y conectar

| | |
|---|---|
| **Estado** | pendiente |
| **Tareas** | TT-0.07, TT-0.08 (4 puntos) |
| **Necesita de vosotros** | Para la medición de velocidad, un segundo equipo en la red, por cable y por Wi-Fi |
| **Cargar** | Las dos historias · `arquitectura\08-seguridad.md` secciones 9.2 y 9.3 · `arquitectura\06-sincronizacion-y-protocolo.md` sección 7.6 |

**Texto de arranque:**

> Set F de la fase 0. Lee `TT-0.07.md` y `TT-0.08.md`, y las secciones 9.2, 9.3 y 7.6 de la arquitectura. En el módulo net: primero, dos procesos que abran un canal TLS 1.3 sobre TCP con certificados propios, aceptándose solo si la clave del otro es la esperada, con varios flujos multiplexados. Segundo, sobre ese canal, el emparejamiento con CPace usando un código de 8 dígitos, atado al canal y con confirmación en ambos sentidos. Antes de escribir código, evalúa las librerías CPace disponibles para Rust (mantenimiento, auditorías, soporte de iOS) y, si ninguna convence, propón la alternativa. Mide la velocidad con un archivo de 1 GB. Resultados en `docs\pruebas\TT-0.07.md` y `TT-0.08.md`.

**Cómo verificarlo:**

1. **Clave correcta:** los dos procesos se conectan y se envían un mensaje.
2. **Clave incorrecta:** un tercer proceso con otra clave es rechazado en el saludo y no recibe ningún dato.
3. **Varios flujos:** por una conexión viajan a la vez un flujo de mensajes y dos archivos; los tres llegan completos.
4. **Mismo código:** los dos procesos obtienen la misma clave de sesión (el programa compara sus huellas).
5. **Código distinto:** el emparejamiento falla en los dos lados, y ninguno aprende el código del otro.
6. **Velocidad:** MB/s con 1 GB, por cable y por Wi-Fi, entre dos equipos reales.
7. El resultado nombra la librería elegida y por qué, o la alternativa.

---

### Set G — Mac e iPhone

| | |
|---|---|
| **Estado** | pendiente |
| **Tareas** | Las partes de macOS e iPhone de TT-0.02, TT-0.06 y TT-0.07 (sin puntos propios: cierra esas tres) |
| **Necesita de vosotros** | Un Mac con Xcode y un iPhone |
| **Cargar** | Los resultados `docs\pruebas\TT-0.02.md`, `TT-0.06.md` y `TT-0.07.md` · `arquitectura\02-topologias.md` sección 5.4 |

**Texto de arranque:**

> Set G de la fase 0, en el Mac. Lee los resultados de TT-0.02, TT-0.06 y TT-0.07 y la sección 5.4 de la arquitectura. Compila la app mínima de Tauri en macOS y comprueba que funciona igual. Repite la prueba de claves con el Secure Enclave y Touch ID. Compila para iPhone: la app mínima, el acceso a una clave del Secure Enclave y la librería de emparejamiento. Comprueba qué pasa si se deniega el permiso de red local. Añade un apartado "macOS" y otro "iPhone" a cada uno de los tres archivos de resultado.

**Cómo verificarlo:**

1. La app mínima arranca en macOS y muestra el dato del núcleo.
2. En el Mac, la clave se crea en el Secure Enclave y la segunda clave pide Touch ID o la contraseña.
3. En el iPhone, la app mínima arranca; el resultado dice con claridad si funciona, con qué limitaciones, o qué alternativa hay.
4. Con el permiso de red local denegado, queda escrito qué ve la app.

Las tres tareas no se marcan como hechas hasta que este set esté completo. Si no hay Mac disponible, se pueden dejar en revisión y seguir con el resto; la fase 1 es solo Windows y no las necesita, pero **la fase 0 no se cierra sin ellas**, porque de la prueba de iPhone depende la elección de framework.

---

### Set H — La especificación del protocolo

| | |
|---|---|
| **Estado** | pendiente |
| **Tareas** | TT-0.10 (3 puntos), en **dos sesiones** |
| **Necesita de vosotros** | Nada de hardware. Los sets E y F terminados |
| **Cargar, sesión 1** | La historia · `arquitectura\06-sincronizacion-y-protocolo.md` entero · `arquitectura\08-seguridad.md` secciones 9.2 a 9.5 · `MODELO-DATOS.md` sección 4 · resultados de TT-0.06, 0.07 y 0.08 |
| **Cargar, sesión 2** | Solo `docs\PROTOCOLO.md` y `arquitectura\08-seguridad.md` sección 9.1 |

**Texto de arranque, sesión 1 (escribir):**

> Set H de la fase 0, sesión 1. Lee `TT-0.10.md`, el módulo 06 de la arquitectura entero, las secciones 9.2 a 9.5 del módulo 08 y los resultados de las pruebas TT-0.06, 0.07 y 0.08. Escribe `docs\PROTOCOLO.md`: cada mensaje del catálogo de la sección 7.6 con sus campos, tipos y codificación; los bytes exactos que se firman en propuestas, puntos de control, justificantes, avisos de revocación y registros de pares; las máquinas de estado del emparejamiento y de la sincronización; qué hace cada lado ante cada error; y el modelo de amenazas en las tres direcciones.

**Texto de arranque, sesión 2 (revisar, en una sesión nueva):**

> Eres un revisor de seguridad independiente. Lee `docs\PROTOCOLO.md` y la sección 9.1 de `docs\arquitectura\08-seguridad.md`. No has visto cómo se escribió. Busca fallos: mensajes que se puedan repetir o reenviar a otro destino, campos sin firmar que deberían estarlo, estados sin salida, información que se revela antes de autenticar, y ambigüedades que dos programadores resolverían distinto. Entrega una lista de hallazgos con severidad y cambio concreto.

La revisión va en una sesión aparte a propósito: quien escribe un texto no ve sus propios huecos.

**Cómo verificarlo:**

1. Cada mensaje de la tabla de ARQ 7.6 tiene su ficha en `PROTOCOLO.md`.
2. **Prueba de la ambigüedad:** elegid tres mensajes al azar. Para cada uno, ¿podrían dos personas escribir, por separado, programas que se entiendan, solo con el documento? Si hay que preguntar algo, falta especificarlo.
3. Todo lo que se firma tiene su lista exacta de campos y su orden.
4. Los hallazgos críticos y altos de la revisión están corregidos en el documento, y la revisión queda guardada en `docs\revisiones\`.

---

### Set I — Mediciones y cierre

| | |
|---|---|
| **Estado** | pendiente |
| **Tareas** | TT-0.11, TT-0.13 (3 puntos) |
| **Necesita de vosotros** | Todos los sets anteriores terminados |
| **Cargar** | Las dos historias · todos los `docs\pruebas\TT-0.*.md` · `FASES-DESARROLLO.md` sección "Límites y objetivos" · `arquitectura\11-decisiones-supuestos-mejoras.md` |

**Texto de arranque:**

> Set I de la fase 0, cierre. Lee `TT-0.11.md` y `TT-0.13.md` y todos los archivos de `docs\pruebas\`. Primero: actualiza la tabla de límites y objetivos de `FASES-DESARROLLO.md` sustituyendo cada estimación por el valor medido, y fija los parámetros abiertos (umbral de archivo grande, tamaño de bloque, ventana de autoguardado). Segundo: por cada resultado que diga que algo cambia en el diseño, actualiza la sección de arquitectura y la decisión afectadas, y las historias de fases posteriores que dependan de ello. Tercero: ejecuta la comprobación de referencias cruzadas entre todos los documentos y corrige lo que falle. Escribe el plan de la fase 1 en `docs\backlog\planes\FASE-1.md`.

**Cómo verificarlo:**

1. En la tabla de límites no queda ninguna cifra marcada como estimación.
2. Cada archivo de resultado tiene su apartado "Qué cambia en el diseño" y, si no es "nada", el cambio está hecho en la arquitectura y en `DECISIONES.md`.
3. La comprobación de referencias no encuentra identificadores que no existan.
4. Existe `planes\FASE-1.md`.

## 5. Cómo verificar la fase completa

La fase 0 está terminada cuando se cumple todo esto:

- [ ] El tablero marca la fase 0 al 100 % (26 de 26 puntos). Recordad ejecutar `python tablero.py`.
- [ ] Existen los 13 archivos `docs\pruebas\TT-0.nn.md` (los de TT-0.10 y TT-0.13 pueden ser una nota breve que apunte al documento resultante), cada uno con su estado.
- [ ] Ninguno dice "no funciona" sin una alternativa escrita **y aceptada por vosotros**.
- [ ] `cargo test` pasa y la integración continua está en verde.
- [ ] `docs\PROTOCOLO.md` existe y su revisión no deja hallazgos críticos ni altos abiertos.
- [ ] La arquitectura refleja lo aprendido (habrá subido de versión).

**Lo que puede salir mal y qué se haría:**

| Si resulta que… | Entonces… |
|---|---|
| Tauri no funciona bien en iPhone | La app de escritorio no cambia. Para el iPhone se haría la interfaz aparte, sobre el mismo núcleo en Rust. Se decide antes de la fase 7. |
| El chip no admite las claves como están diseñadas | Las claves pasan al almacén seguro del sistema, que es el plan B ya previsto en ARQ 9.2. Se pierde "no exportable"; el resto del diseño no cambia. |
| No hay librería CPace fiable | SPAKE2, que tiene librería en Rust más asentada. Cambia un paso del emparejamiento, no su uso. |
| Los avisos de cambios se pierden a menudo | El escaneo periódico pasa a ser más frecuente. Ya está previsto como red de seguridad. |
| El almacén ahorra menos de lo esperado | Se revisan los tamaños de bloque. En el peor caso, el historial ocupa más; no afecta a que funcione. |
| Defender no se puede lanzar desde la app | El análisis al compartir se queda sin ese paso en Windows, igual que en macOS. |

Ninguno de estos resultados tumba el diseño. Para eso sirve hacer la fase 0 antes que ninguna otra.
