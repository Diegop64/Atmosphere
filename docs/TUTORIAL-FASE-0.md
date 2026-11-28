# Atmosphere — Tutorial de la fase 0: qué se ha hecho, cómo funciona y por qué

> Para entender **desde cero** todo lo que se construyó y probó en la fase 0 (sets A a H). No repite la arquitectura (eso está en `ARQUITECTURA.md` y en `GUIA-CONCEPTOS.md`): explica las **piezas técnicas** que hay debajo, cómo funcionan por dentro, qué se midió y qué decisiones salieron de ahí.
>
> Escrito el 2026-11-28, al cerrar el set H. Las cifras salen de `docs/pruebas/TT-0.nn.md`, donde están con todo detalle.

## Cómo leer este tutorial

- La **parte 1** explica las ideas básicas (qué es un hash, una firma, TLS…) con ejemplos. Si ya las conoces, sáltala; el resto la da por sabida.
- Las **partes 2 a 8** van set por set, en el orden en que se hicieron. Cada una responde a tres preguntas: **qué problema había**, **cómo funciona la solución** y **qué dijeron las pruebas**.
- La **parte 9** explica cómo se trabaja y cómo se prueba.
- Al final hay un **glosario**.

**El mapa de la fase 0:**

| Set | Tarea | La pregunta | La respuesta corta |
|---|---|---|---|
| A | TT-0.01, TT-0.12 | ¿Hay una base sobre la que trabajar? ¿El esquema del documento es el del código? | Sí. La auditoría de dependencias encontró un fallo real el primer día |
| B | TT-0.02, TT-0.09 | ¿Sirve Tauri? ¿Se puede lanzar Defender desde la app? | Sí a los dos: ventana en 280 ms; Defender sin ser administrador |
| C | TT-0.03, TT-0.04 | ¿Se puede sustituir un archivo sin dejarlo a medias? ¿Se pierden avisos de cambios? | Sí; Word lo bloquea y se detecta. Ningún aviso perdido en 200 000 cambios |
| D | TT-0.05 | ¿Cuánto ahorra el almacén de versiones? | Casi todo en texto grande; poco en Office. Cambió el diseño (D-58, D-59) |
| E | TT-0.06 | ¿Funcionan las tres claves en el chip de Windows? | Sí, pero Windows Hello solo hace RSA (D-60) |
| F | TT-0.07, TT-0.08 | ¿Se puede emparejar con un código? ¿Vale la conexión cifrada? | Sí; CPace programado a mano. El control espera detrás de las transferencias (D-61) |
| G | macOS de TT-0.02, 0.06, 0.07 | ¿Funciona todo igual en el Mac? | Sí, guardando la clave del chip en un archivo (D-63) |
| H | TT-0.10 | ¿Está definido cada mensaje antes de programarlo? | `PROTOCOLO.md`, revisado por un revisor independiente |

---

# Parte 1. Las ideas básicas

## 1.1 Hash: la huella de unos datos

Un **hash** es una función que convierte cualquier cantidad de datos (un archivo de 3 GB o la palabra "hola") en un número de tamaño fijo, normalmente 32 bytes, que se escribe como 64 letras hexadecimales:

```
SHA-256("hola")  = b221d9dbb083a7f33428d7c2a3c3198ae925614d70210e28716ccaa7cd4ddb79
SHA-256("hola.") = 3b952738efe124f6b34181cb9e608432741ab05df195462dc98b26f50f9ef217  (completamente distinto)
```

Tres propiedades lo hacen útil:

1. **Mismo dato, mismo hash**, siempre y en cualquier equipo.
2. **Un cambio mínimo da un hash completamente distinto** (el efecto avalancha).
3. **Es imposible en la práctica** encontrar dos datos con el mismo hash, o fabricar un dato que dé un hash elegido.

Por eso un hash funciona como una **huella dactilar**: si dos equipos tienen archivos con el mismo hash, tienen el mismo archivo, sin necesidad de compararlos byte a byte. Atmosphere usa dos:

| Hash | Para qué | Por qué ese |
|---|---|---|
| **BLAKE3** | Contenido de archivos y bloques del almacén | Muy rápido (más de 1 GB/s por núcleo) y moderno. El contenido es lo que más se hashea |
| **SHA-256** | ID de los equipos, firmas, cadenas del registro | Es el estándar que entienden el TPM, el Secure Enclave y TLS |

## 1.2 Cifrado simétrico: una sola llave

Cifrar es convertir un mensaje en algo ilegible que solo se puede volver a leer con una **clave**. En el cifrado **simétrico**, la misma clave cifra y descifra, como la llave de un candado. Atmosphere usa **AES-128-GCM**: AES es el cifrado; GCM añade una **etiqueta de autenticación**, de modo que si alguien cambia un solo bit por el camino, el receptor lo detecta y descarta el mensaje.

El problema del cifrado simétrico es **cómo se ponen de acuerdo los dos equipos en la clave** sin que nadie la vea. Para eso está lo siguiente.

## 1.3 Criptografía de clave pública: dos llaves

Cada equipo tiene una **pareja de claves**: una **privada**, que no sale nunca de él, y una **pública**, que puede ver cualquiera. Lo que hace una, solo lo deshace o lo comprueba la otra. Sirve para dos cosas:

**a) Acordar una clave en público (intercambio Diffie-Hellman, aquí X25519).** Cada lado combina **su** privada con la pública **del otro**, y los dos obtienen el mismo número secreto. Alguien que escuche ve las dos públicas, pero sin ninguna privada no puede calcular el secreto. Es como mezclar pinturas: cada uno añade su color secreto a una base común y se intercambian las mezclas; separar los colores de una mezcla es imposible.

**b) Firmar (aquí ECDSA P-256).** Con la clave privada se produce una **firma** de unos datos; con la pública, cualquiera comprueba que la firma es de esa clave y que los datos no han cambiado ni un bit. Nadie sin la privada puede fabricar una firma válida. Es la diferencia entre "alguien me dijo esto" y "**este equipo concreto** dijo **exactamente** esto".

En Atmosphere, **un equipo es su clave**: su identificador (ID) es el SHA-256 de su clave pública. No hay nombres de usuario ni contraseñas: si un equipo demuestra que tiene la clave privada de ese ID, es ese equipo.

**Las curvas.** "P-256" y "X25519" son dos curvas elípticas: el terreno matemático donde viven las claves. P-256 se usa para firmar porque es **la única que entienden a la vez el TPM de Windows y el Secure Enclave de Apple** (SEC-21). X25519 se usa para el acuerdo de claves dentro de TLS porque es la más rápida y segura para eso.

## 1.4 Certificados

Un **certificado** es una clave pública con datos (nombre, fechas de validez, para qué sirve) y una firma de alguien que responde por ella. En la web, ese alguien es una autoridad (Let's Encrypt, por ejemplo). En Atmosphere **no hay autoridad**: cada equipo firma sus propios certificados con su clave de identidad, y el otro lado acepta o no esa identidad porque la tiene **apuntada** de antes (la "identidad fijada", ver parte 7).

## 1.5 TLS 1.3: el canal seguro

**TLS** es el protocolo que protege casi todo el tráfico de Internet (el candado del navegador). En una conexión TLS:

1. Los dos lados hacen un **saludo** (handshake): intercambian claves públicas efímeras (X25519) y acuerdan un secreto.
2. Cada uno **firma el saludo** con la clave de su certificado, para demostrar que es quien dice.
3. Del secreto salen las claves de cifrado simétrico (AES-GCM) para todo lo demás.

Desde ese momento todo va cifrado y autenticado. La versión 1.3 (2018) quitó todo lo inseguro de las anteriores. Atmosphere la usa con **autenticación mutua** (los dos presentan certificado, no solo el servidor) y con un único conjunto de algoritmos.

**Exportar un valor del canal.** TLS permite sacar, de una conexión concreta, un número que solo conocen los dos extremos de **esa** conexión (el "exportador", RFC 5705/8446). Si un intermediario hace dos conexiones (una con cada lado), cada una exporta un número distinto. Es la pieza que usa el emparejamiento para "atarse" a la conexión (parte 7).

## 1.6 HMAC y HKDF

- **HMAC** es un hash con clave: `HMAC(clave, mensaje)`. Sin la clave no se puede calcular. Sirve para demostrar que se conoce una clave sin revelarla.
- **HKDF** deriva claves nuevas a partir de un secreto: "de este secreto, sácame 32 bytes para esto otro". Así, de un solo secreto salen varias claves independientes, cada una para un uso.

## 1.7 El chip de seguridad

Los equipos modernos llevan un pequeño procesador aparte para guardar claves: el **TPM** en los PC con Windows y el **Secure Enclave** en los Mac con chip de Apple. La gracia es que **la clave privada se crea dentro del chip y nunca sale**: el programa le pide "firma esto" y el chip devuelve la firma. Aunque un virus copie todo el disco, no se lleva la clave. Lo que sí puede hacer un programa malicioso que esté funcionando en el equipo es **pedir firmas** mientras esté ahí; por eso las acciones delicadas exigen además la **presencia** del usuario (PIN, huella), que el chip comprueba.

## 1.8 Escribir en disco sin dejar cosas a medias

Un archivo no se escribe de golpe: el sistema lo va escribiendo por partes, y además guarda una parte en memoria antes de mandarla al disco. Si el programa muere o se va la luz a mitad, el archivo puede quedar **vacío o a medias**. Dos herramientas lo evitan:

- **`fsync`** (en Windows `FlushFileBuffers`): "no vuelvas hasta que esto esté de verdad en el disco".
- **Renombrar es atómico**: cambiar el nombre de un archivo, dentro del mismo disco, ocurre entero o no ocurre. Así que se escribe el contenido nuevo en un **temporal**, se hace `fsync` y se **renombra** encima del original. Quien mire verá el archivo viejo o el nuevo, nunca una mezcla.

## 1.9 SQLite y el modo WAL

**SQLite** es una base de datos en un solo archivo, sin servidor. Atmosphere tiene tres (MODELO-DATOS): `space.sqlite` (lo que **es** un espacio, viaja con el disco), `device.sqlite` (la confianza de **este** equipo) y una réplica por cada espacio ajeno. En modo **WAL** (registro de escritura anticipada), los cambios se añaden primero a un archivo aparte (`-wal`) y luego se integran: los lectores no esperan a los escritores, y un corte a mitad no corrompe la base.

## 1.10 CBOR

**CBOR** es como JSON pero en binario: mapas, listas, números, textos y bytes, compacto y rápido de leer. Lo usa el protocolo (parte 8) porque permite meter bytes sin convertirlos a texto y porque tiene una **forma determinista**: los mismos datos dan siempre los mismos bytes, cosa imprescindible para firmar.

---

# Parte 2. Set A — La base del repositorio (TT-0.01, TT-0.12)

## 2.1 El problema

Antes de probar nada hace falta un sitio donde el código compile igual en todos los equipos, se compruebe solo en cada cambio y no meta dependencias peligrosas sin que nadie se entere.

## 2.2 Cómo está montado

**Rust, en un "espacio de trabajo" con seis módulos** (los de ARQ 11), cada uno un paquete (crate) con su responsabilidad:

| Módulo | Qué hace | Estado tras la fase 0 |
|---|---|---|
| `core` | El corazón: bases de datos, almacén de versiones | Esquema, migraciones y almacén |
| `sync` | La lógica de sincronización | Vacío (fases 3-4) |
| `net` | Red: TLS, emparejamiento, flujos | TLS, CPace, canal y medidas |
| `platform` | Lo que depende del sistema: disco, claves, antivirus | Sustitución, vigilancia, USN, enlaces, claves, Defender |
| `app` | La ventana (Tauri) | Ventana mínima |
| `daemon` | El proceso en segundo plano | Vacío |

**¿Por qué Rust?** Seguridad de memoria sin recolector de basura: el compilador impide los fallos que más agujeros de seguridad causan (leer fuera de un búfer, usar memoria ya liberada). Y una sola base de código para Windows, macOS y, más adelante, iPhone.

**Reglas comunes** (`Cargo.toml`, `clippy.toml`, `rustfmt.toml`):
- La versión de Rust está fijada (`rust-toolchain.toml`, 1.97.0): todos compilan con el mismo compilador.
- **`unsafe` prohibido** salvo permiso expreso. `unsafe` es la puerta para hablar directamente con el sistema operativo, donde el compilador ya no puede proteger; cada uso lleva un comentario `SEGURIDAD:` que explica por qué es correcto (D-56).
- Los avisos del linter (Clippy) son errores.

**Integración continua** (`.github/workflows/ci.yml`): en cada subida a GitHub, una máquina de Windows comprueba formato, linter y tests, y una de Linux pasa la auditoría.

## 2.3 La auditoría de dependencias

Un programa en Rust usa decenas o cientos de paquetes ajenos. Dos herramientas los vigilan:

- **`cargo audit`** cruza `Cargo.lock` (la lista exacta de versiones) con la base de datos pública de vulnerabilidades de Rust (RustSec).
- **`cargo deny`** comprueba además que los paquetes vienen del registro oficial y que sus **licencias** están en una lista permitida.

**El primer día ya encontró algo real:** la versión de `rusqlite` instalada llevaba un SQLite con un fallo (RUSTSEC-2026-0459): con una base y su `-wal` manipulados, una consulta podía devolver restos de memoria. A Atmosphere le afecta de lleno, porque abre bases que vienen en discos de otros equipos (readopción). Se subió de versión y la auditoría pasó. Es justo para lo que estaba.

Desde entonces, cuando un aviso solo afecta a un paquete que no se compila para nuestras plataformas (por ejemplo, librerías de Linux que arrastra Tauri), se ignora **con su motivo escrito** en `deny.toml` y `.cargo/audit.toml`. Y cuando un aviso nuevo aparece en algo que sí se usa (`url` y `cookie` en el set G), se sube de versión.

## 2.4 El esquema y las migraciones (TT-0.12)

**El problema:** el documento `MODELO-DATOS.md` describe las tablas, pero si el código crea las suyas por su cuenta, tarde o temprano no coinciden.

**La solución:** el código **no tiene su propio esquema**. Los archivos `docs/esquema/*.sql` se **incrustan** en el programa al compilar, y es exactamente eso lo que se ejecuta. Si alguien cambia el documento, cambia el programa.

**Migraciones.** Cuando el esquema cambie (pasará: la parte 8 ya pide cambios), las bases existentes deben actualizarse sin perder datos. Cada base guarda su versión en `PRAGMA user_version`. Cada cambio es una **migración numerada** que se aplica dentro de una transacción **junto con** el cambio de número: o se aplica todo, o nada. Una base más nueva que el programa no se toca (podría romperla).

**Lo que se probó** (14 tests): que no caben dos nombres iguales en una carpeta (ni cambiando mayúsculas, INV-11), que el registro y las versiones son de **solo añadir** (unos disparadores de SQLite impiden modificarlos o borrarlos), que una migración que falla no deja nada a medias, y que las consultas importantes usan índices. Este último test encontró **dos consultas lentas** en el documento (la papelera y "¿existe ya este contenido?"), que se corrigieron con un índice nuevo y una consulta reescrita.

---

# Parte 3. Set B — La ventana y el antivirus (TT-0.02, TT-0.09)

## 3.1 Tauri: la ventana (TT-0.02)

**El problema:** hace falta una interfaz en Windows, macOS y (más adelante) iPhone, sin escribirla tres veces.

**Cómo funciona Tauri.** La ventana es una **página web** (HTML, CSS, JavaScript) que se muestra con el motor web que ya trae el sistema: WebView2 en Windows, WebKit en macOS. El "cerebro" es Rust. La página no puede hacer nada por sí misma: solo puede llamar a **comandos** que el programa en Rust declara expresamente. En la prueba hay uno, `cmd_info_nucleo`, que crea las tres bases y devuelve sus versiones.

A diferencia de Electron, Tauri no mete un navegador entero en cada app: por eso el ejecutable ocupa **10 MB** (Windows) y no 100.

**Seguridad de partida:** política de contenido estricta (la página solo carga recursos propios, sin scripts incrustados), ningún complemento de Tauri activado y la página solo puede llamar a nuestros comandos.

**Resultados:** la ventana muestra el dato del núcleo y cambia al cambiar el dato en Rust; arranque de **280 ms** en Windows y **287 ms** en el Mac (1,1 s la primera vez tras compilar, porque macOS revisa el ejecutable nuevo). En el Mac funcionó **sin cambiar una línea**.

## 3.2 Microsoft Defender desde la app (TT-0.09)

**El problema:** al compartir una carpeta, ARQ 6.11 quiere analizarla con el antivirus. ¿Se puede pedir eso desde un programa normal?

**Cómo funciona.** Windows trae `MpCmdRun.exe`, la herramienta de línea de órdenes de Defender. La app la lanza así:

```
MpCmdRun.exe -Scan -ScanType 3 -File <carpeta> -DisableRemediation
```

`-DisableRemediation` hace que Defender **solo informe**: no borra ni pone en cuarentena (D-26: se informa y el usuario decide). El resultado se traduce a tres respuestas: **sin detecciones** (código 0), **detecciones** (código 2, con amenaza y archivo) o **no se pudo analizar**.

**La regla de seguridad importante:** cualquier otra cosa (otro código, no encontrar el programa, que falle al lanzarse) es **"no se pudo analizar", nunca "sin detecciones"**. Un fallo silencioso que dijera "limpio" sería peor que no analizar. Hay tests que lo comprueban.

**Cómo se prueba sin un virus.** Con **EICAR**, un archivo de texto inofensivo que todos los antivirus del mundo detectan a propósito para pruebas. Está guardado **cifrado** en el código: si estuviera tal cual, Defender pondría en cuarentena nuestro propio código fuente.

**Resultados:** funciona **sin ser administrador**; carpeta limpia en 0,07 s; EICAR detectado. En macOS no hay forma pública de pedir un análisis, así que allí ese paso no existe.

---

# Parte 4. Set C — El disco en Windows (TT-0.03, TT-0.04)

## 4.1 Sustituir un archivo sin dejarlo a medias (TT-0.03)

**El problema:** cuando otro equipo cambia un archivo, el anfitrión tiene que poner la versión nueva en su sitio. Si lo hace escribiendo encima y se corta, el archivo queda roto. Y en Windows, además, otro programa puede tener el archivo abierto.

**Cómo funciona** (`platform/src/sustitucion.rs`), con las ideas de 1.8:

1. Escribe el contenido nuevo en un **temporal en la misma carpeta** (el mismo disco: si no, renombrar no es atómico), con un nombre que el resto del programa sabe ignorar (`.<nombre>.atm-sust-….tmp`).
2. `fsync` del temporal.
3. **Renombra** el temporal encima del original con `SetFileInformationByHandle(FileRenameInfoEx)` y dos opciones: "sustituir si existe" y **semántica POSIX**.

**¿Qué es la semántica POSIX y por qué importa?** En Windows, cada programa que abre un archivo dice qué permite hacer a los demás mientras lo tiene abierto ("modos de compartir"). Con la semántica POSIX (Windows 10 1607 o posterior), un programa que tiene el archivo abierto **permitiendo borrarlo** (el Explorador, un visor, el antivirus) no impide sustituirlo: sigue viendo el contenido antiguo hasta que lo cierra, como en Linux. Solo lo impiden los programas que lo abren **sin permitir borrar**, como **Word**.

**Distinguir "en uso" de "sin permiso".** Windows responde "acceso denegado" (código 5) en los dos casos. El programa lo resuelve con una segunda pregunta: intenta abrir el destino pidiendo permiso de borrar; si eso falla por "violación de uso compartido", está en uso. Así la app puede decir "el archivo está abierto en Word" y reintentar más tarde (H-14).

**Resultados en Windows:** 1 000 sustituciones (media 2,9 ms; picos de 216 ms, probablemente el antivirus); **500 muertes del proceso a mitad: 500 archivos completos, 0 a medias**; con Word abierto, error "en uso" (código 32) y el archivo intacto. El test de muerte **se comprobó a sí mismo**: cambiando la sustitución por una escritura directa, fallaba en 4 de 40. Un test que no puede fallar no prueba nada.

**Qué dejó:** los temporales huérfanos (si se muere entre escribir y renombrar) hay que borrarlos al arrancar; y una pregunta abierta sobre otro paso del diseño que usaba dos renombrados.

## 4.2 Vigilar una carpeta bajo una avalancha (TT-0.04)

**El problema:** la app tiene que enterarse de cada cambio que el usuario hace en sus carpetas con cualquier programa. Windows avisa, pero ¿qué pasa si llegan miles de cambios por segundo (descomprimir un zip enorme, `npm install`, un ransomware)?

**Cómo avisa Windows.** `ReadDirectoryChangesW` es una llamada que dice "despiértame cuando cambie algo en esta carpeta". Windows va dejando los avisos en un **búfer** (una zona de memoria) que el programa vacía. Si los avisos llegan más rápido de lo que se vacían, el búfer se llena y Windows **tira los avisos** y lo dice ("desbordamiento"): ya no se sabe qué cambió.

**Cómo está hecho** (`platform/src/vigilancia/`):

- Un **hilo dedicado** que solo hace una cosa: vaciar el búfer y apuntar las rutas en un **conjunto de pendientes sin duplicados**. Si un archivo cambia 10 veces, queda una sola ruta. Cada archivo producía unos 4,7 avisos; 472 000 avisos se quedaron en 100 632 rutas.
- Otro proceso revisa las rutas pendientes: mira cómo está cada una en el disco y actualiza la lista.
- Si Windows dice que desbordó, se **reescanea** la carpeta entera. Es la red de seguridad.
- Se usan llamadas directas al sistema (`windows-sys`) y no la librería habitual (`notify`), porque esa, en Windows, usa un búfer fijo de 16 KB y **no avisa de los desbordamientos**: perdería cambios sin decirlo (D-56).

**Resultados:** 200 000 cambios con búferes de 64 KB y 1 MB: **0 avisos perdidos, 0 desbordamientos, la lista final idéntica al disco** (60 509 archivos). El escaneo completo, 0,15 s (400 000 entradas por segundo). Forzando el desbordamiento (parando el hilo), Windows avisa y el reescaneo recupera todo.

**El fallo que encontró la prueba.** En una de las ejecuciones, un test recibió **cero** avisos y ningún aviso de pérdida. Causa: Windows solo guarda avisos **desde la primera llamada** a `ReadDirectoryChangesW`, y el programa daba la vigilancia por iniciada antes de hacerla. Lo que cambiara en ese hueco se perdía **en silencio**. Se corrigió (la vigilancia no se da por iniciada hasta que la primera lectura está pedida), se añadió un test que lo repite 50 veces, y **cambió el diseño**: la vigilancia debe estar armada **antes** del escaneo inicial, no después.

**El diario USN.** NTFS lleva un diario de todos los cambios del disco. Serviría para saber qué cambió **con la app cerrada** sin reescanear. Resultado: se puede leer **sin administrador** (con una variante poco conocida), pero solo si el disco lo tiene activado (en `F:` no estaba), no da nombres (sí identificadores) y olvida lo antiguo. Conclusión: **atajo opcional**; el escaneo completo al arrancar sigue siendo obligatorio.

---

# Parte 5. Set D — El almacén de versiones (TT-0.05)

## 5.1 El problema

Guardar 10 versiones de un archivo de 20 MB como 10 copias son 200 MB. Pero entre una versión y la siguiente suele cambiar muy poco. ¿Cómo guardar **solo lo que cambia**?

## 5.2 Trocear por contenido (FastCDC)

La idea: partir cada archivo en **bloques**, guardar cada bloque una sola vez (identificado por su hash) y describir cada versión como una **lista de bloques** (el "manifiesto"). Si la versión 2 comparte 95 bloques de 100 con la 1, solo se guardan 5 nuevos.

**¿Por qué no bloques de tamaño fijo?** Porque basta insertar una letra al principio para que **todos** los bloques se desplacen y cambien:

```
Versión 1:  [ABCD][EFGH][IJKL]
Versión 2: [xABC][DEFG][HIJK][L]   ← una "x" al principio: todos los bloques son nuevos
```

**Troceo por contenido.** En vez de cortar cada N bytes, se corta donde **el propio contenido** lo dice: se pasa una ventana deslizante por los datos calculando un hash rápido, y se corta cuando ese hash cumple una condición (por ejemplo, que sus últimos 14 bits sean cero). Como el corte depende de los bytes de alrededor y no de la posición, insertar algo al principio solo cambia **el primer bloque**; los cortes siguientes caen en el mismo sitio:

```
Versión 1:  [ABCDEF][GHIJK][L]
Versión 2: [xABCDEF][GHIJK][L]   ← solo cambia el primer bloque
```

**FastCDC** es una versión rápida de esa idea, con tamaño mínimo y máximo para que no salgan bloques diminutos ni gigantes. Hay un test que lo comprueba (`insertar_al_principio_solo_cambia_el_primer_bloque`) y otro que demuestra que un contenido hecho a propósito (todo ceros, patrones) no fuerza bloques diminutos (SEC-31).

## 5.3 Comprimir, guardar en paquetes y verificar

- **Compresión zstd nivel 3** de cada bloque. Si no ahorra al menos un 5 % (fotos, documentos de Office, que ya vienen comprimidos), el bloque se guarda tal cual: no se paga descomprimir para nada.
- **Paquetes de 128 MB** de solo añadir (`packs/000001.pack`…). ¿Por qué no un archivo por bloque? Se midió con un millón de bloques: los archivos sueltos ocupan casi **el doble** (cada uno gasta un clúster de 4 KB aunque mida 1 KB), recorrerlos pasa de la hora y borrar 100 000 tarda 107 s. Con paquetes: +7 % de espacio y borrar es instantáneo. Y en Windows, con Defender revisando cada archivo nuevo, los paquetes fueron además **5,5 veces más rápidos** al escribir.
- **Índice** en `space.sqlite`: qué bloque está en qué paquete y en qué posición.
- **Apagados:** los bloques se escriben primero, se hace `fsync` y **luego** se confirma el índice en una transacción. Si el proceso muere a mitad, al abrir se recorta el paquete hasta el último punto confirmado: lo no confirmado desaparece, lo confirmado está intacto. Probado con **200 muertes**: 7 567 contenidos confirmados, 0 fallos.
- **Verificación:** cada bloque se comprueba contra su hash al leerlo. Si se estropea un byte del disco, se sabe qué bloque es y qué archivos lo usan (probado con 20 bytes cambiados al azar: encontrados exactamente).
- **Defensas (SEC-31):** un disco puede venir de otro equipo, así que el almacén no se fía de su propio índice: una "bomba de descompresión" (64 MB de ceros en 2 KB) se rechaza, un índice que apunta fuera del paquete da error sin leer fuera, y unos parámetros manipulados no suben los límites.

## 5.4 Lo que midió y lo que cambió

| Tipo de archivo | Coste de una versión con un cambio pequeño |
|---|---|
| Texto grande, CSV, registros, PSD sin comprimir, bases SQLite | **0,0-0,5 %** del tamaño: casi gratis |
| PDF (cuando se guarda añadiendo al final) | 1-3 % |
| Código y texto pequeño (pocos bloques) | 6-40 %: es otra copia comprimida |
| Word, PowerPoint guardados dos veces por el mismo programa | **2-9 %** (sorpresa buena) |
| Excel | ~50 % |
| Office la primera vez que lo guarda otro programa | 100 % |

**Tamaño de bloque:** con bloques de 16 KB de media, las versiones ocupan entre la mitad y la cuarta parte que con 64 KB, a cambio de un índice tres veces mayor.

**El cambio de diseño (D-58 y D-59).** La arquitectura guardaba por adelantado una copia de la versión actual de textos **y documentos**, contando con la compresión. Pero un documento de Office ya va comprimido: la copia ocupaba el 100 %, y 50 GB de documentos habrían sido 100 GB. Decidido:

- **D-58:** copia anticipada **solo para texto y código**. Para los documentos, un **enlace duro**: un segundo nombre para el mismo archivo en disco, que no ocupa espacio. Si el programa que edita guarda creando un archivo nuevo (Word: temporal y renombrar), el enlace conserva la versión anterior gratis. Si escribe encima (PDF Gear, el Bloc de notas), la versión anterior se pierde: se acepta, se registra y se avisa.
- **D-59:** de cada documento se guardan las 10 últimas versiones (modificable); del texto, todas.

---

# Parte 6. Sets E y G — Las tres claves (TT-0.06, D-60, D-63)

## 6.1 Por qué tres claves

ARQ 9.2 reparte el trabajo entre tres claves, cada una con un equilibrio distinto entre seguridad y comodidad:

| Clave | Dónde vive | Qué firma | Por qué así |
|---|---|---|---|
| **Identidad** | En el chip (TPM / Secure Enclave) | Sus certificados de conexión, los puntos de control, los avisos de revocación | **Es** el equipo: no puede salir de él |
| **Administración** | En el chip, **con presencia** (PIN, huella) | Emparejar, revocar, dar permisos | Un virus con la sesión abierta no puede dar acceso a nadie sin el usuario delante (SEC-11) |
| **Operación** | En memoria, renovada cada 24 h, certificada por la identidad | Las propuestas de cambios (y, si se aprueba P-1, los justificantes) | El chip es lento para firmar miles de cosas |

## 6.2 Windows (set E)

- **Identidad:** en el TPM, con el proveedor de claves de Windows (`Microsoft Platform Crypto Provider`). Se crea con política de exportación 0: **no exportable**. La prueba intenta exportarla en dos formatos y el TPM ni siquiera admite la petición. Tras reiniciar, la misma clave sigue ahí.
- **Plan B sin TPM:** el almacén de claves por software de Windows, cifrado con la cuenta del usuario. Funciona igual, pero la protección es menor.
- **Administración:** Windows Hello (`KeyCredentialManager`). Cada firma abre el diálogo y pide el PIN; **cancelando, no firma**.

**El hallazgo: Windows Hello solo crea claves RSA-2048**, y el diseño pedía P-256 para todo (SEC-21). Opciones: RSA solo para esta clave, P-256 con una contraseña propia (va contra "sin contraseñas"), o P-256 con un diálogo aparte (que no protege la clave). **Decidido D-60: RSA-2048 en Windows** para la clave de administración. No importa que sea distinta porque **su firma solo la comprueba el propio equipo** (protege su lista de pares y permisos). Detalle curioso: la documentación de Microsoft dice que firma con PSS, pero en realidad firma con PKCS #1 v1.5; la prueba lo descubrió.

**La velocidad, que justifica la clave de operación:** una firma en el TPM tarda **11,9 ms**; en memoria, **0,08 ms** (140-160 veces menos). 5 000 propuestas serían un minuto solo en firmas en el chip.

## 6.3 macOS (set G)

**El problema:** la forma habitual de guardar una clave del Secure Enclave es el **llavero**, pero macOS solo lo permite a programas firmados con un perfil de Apple (cuenta de desarrollador). Sin él responde con el error -34018. Y los tests de `cargo test` son programas sueltos que no pueden llevar perfil.

**La solución (D-63):** usar **CryptoKit** (la librería de criptografía de Apple, solo para Swift). CryptoKit crea la clave en el Secure Enclave y devuelve un **bloque cifrado por el propio chip**, que solo ese chip sabe usar. El programa guarda ese bloque en un archivo (permisos 0600) y con él vuelve a abrir la clave. Es lo mismo que hace Windows con el TPM, que también guarda en disco la clave cifrada por el chip. Copiar el archivo a otro Mac no sirve de nada.

La parte en Swift (`platform/swift/ClavesSE`, ~280 líneas) se compila con `swift-rs` y solo intercambia punteros y números con Rust; el `unsafe` está acotado en `platform/src/claves/macos.rs`.

**Resultados:** las tres claves son P-256 (en el Mac no hace falta la excepción de D-60); firma en el chip **11,9 ms**, igual que el TPM (450 veces la de memoria); exportar, negado; Touch ID firma aceptando y no cancelando; **100 de 100** intentos sin permitir el diálogo, negados.

**Un detalle que enseñó la sonda:** en las dos primeras pruebas, "cancelar" **firmó**. El diálogo duraba lo mismo que al aceptar: el dedo seguía en el sensor. Con una espera y cancelando con el botón, no firma. Por eso las instrucciones de la prueba a mano dicen "cancela con el botón, sin tocar el sensor".

---

# Parte 7. Set F — Emparejar y conectar (TT-0.07, TT-0.08)

Este set resuelve las dos preguntas de red: **¿cómo se conocen dos equipos la primera vez?** (emparejamiento) y **¿cómo se hablan después de forma segura?** (la conexión).

## 7.1 El problema del emparejamiento

Dos equipos que nunca se han visto quieren apuntarse mutuamente la clave pública del otro. Si simplemente se las envían por la red, un dispositivo en medio (un "intermediario") podría interceptarlas y sustituirlas por las suyas: cada equipo creería hablar con el otro y en realidad hablaría con el intruso.

Hace falta algo que los dos conozcan y el intruso no: el **código de 8 dígitos** que muestra A y el usuario teclea en B. Pero 8 dígitos son solo 100 millones de posibilidades. Si el protocolo dejara al intruso **comprobar códigos sin hablar con nadie** (por ejemplo, si enviara un hash del código), un ordenador normal los probaría todos en segundos. Es lo que se llama un **ataque de diccionario fuera de línea**.

## 7.2 La solución: un PAKE (CPace)

Un **PAKE** (intercambio de claves autenticado por contraseña) es un protocolo que permite a dos partes que comparten una contraseña débil acordar una clave fuerte, con una propiedad clave: **quien no conoce la contraseña solo puede probar un código por cada intento real contra uno de los dos lados**, y lo que ve pasar por la red no le sirve para probar códigos por su cuenta.

**CPace** es el PAKE que está terminando de estandarizar el grupo de criptografía de Internet (CFRG). Cómo funciona, simplificado:

1. **Del código sale un punto de partida.** Los dos lados convierten el código (más un contexto: los ID de los dos equipos y un identificador de sesión) en un **generador**: un punto de la curva Ristretto255 que nadie puede relacionar con otros puntos sin conocer el código.
2. **Cada uno elige un número secreto al azar** (`a` en B, `b` en A) y envía su punto multiplicado por él: B envía `Ya = a·G`, A envía `Yb = b·G`.
3. **Cada uno calcula la clave compartida**: B hace `a·Yb`, A hace `b·Ya`. Las dos dan `a·b·G`, el mismo resultado. Es el Diffie-Hellman de la parte 1, pero sobre un generador que depende del código.
4. **Si los códigos no coincidían**, los generadores eran distintos y las claves también. Nadie se entera de **cuál** era el código bueno.

Lo que ve un espía son `Ya` e `Yb`, que parecen números al azar. Para comprobar un código tendría que conocer `a` o `b`, que nunca viajan. Un test lo comprueba: con todo lo grabado **y el código correcto**, no se puede rehacer la etiqueta de confirmación.

**Confirmación en los dos sentidos.** Tras calcular la clave, cada lado envía una **etiqueta** (`Ta`, `Tb`): un HMAC que solo puede calcular quien tenga la misma clave. Si no cuadra, se aborta (mensaje `9`) y **fallan los dos**. Sin esta confirmación, un lado podría creer que el emparejamiento salió bien sin que fuera así.

**Por qué se programó a mano (decidido 2026-11-19).** Se evaluaron las librerías de Rust: una seguía una versión de 2020 del borrador, otra pedía expresamente que no se usara, la mejor tenía un solo mantenedor y ninguna tenía auditoría. Se decidió **seguir el texto del estándar con piezas auditadas** (la curva de `curve25519-dalek`, auditada; SHA-512 y HMAC de `ring`, el mismo motor que TLS) en unas 200 líneas (`net/src/cpace.rs`), y comprobarlo **byte a byte con los vectores de prueba oficiales del borrador**. Coincide en todos.

## 7.3 Atar el emparejamiento a la conexión

Queda un hueco: un intermediario podría abrir **dos** conexiones, una con A y otra con B, y reenviar los mensajes de CPace de una a otra sin entenderlos. ¿Saldría bien?

No, por dos detalles del contexto de CPace:

- El **identificador de sesión (sid)** son 32 bytes **exportados de la conexión TLS** (parte 1.5). La conexión A-intermediario y la conexión intermediario-B exportan valores distintos, así que A y B calculan generadores distintos y las claves no coinciden.
- Los **ID de los dos equipos** (los que cada uno demostró en el saludo TLS) entran en el contexto. Si el intermediario presenta su propia clave, el ID no es el que espera el otro.

Hay un test exactamente de eso: `un_intermediario_que_reenvia_todo_no_consigue_emparejar`.

## 7.4 La ventana y el código

- A abre la "ventana" con desbloqueo local: **5 minutos, una sesión a la vez**.
- **Cualquier fallo quema el código** (también una conexión cortada a mitad): se genera otro. Con **tres quemados**, se cierra. Así, un atacante tiene como mucho **3 intentos entre 100 millones** por ventana. La prueba con 10 intentos al azar: se atienden 3, fallan, y los otros 7 no reciben respuesta.
- Después, cada lado deriva un **secreto de pareja** (con HKDF) que se usa para reconocerse en la red sin anunciar la identidad, y muestra una huella corta para comparar a ojo.

**Resultado real:** el PC con Windows y el Mac, por Wi-Fi: con un código malo fallan los dos y sale otro código; con el bueno, emparejados, con la misma huella en los dos (`9FE2-9036-97F0-7F8E`).

**Lo que queda abierto:** cualquier dispositivo de la red puede **quemar** los tres códigos a propósito y cerrar la ventana (molestia, no robo). Se aborda en la fase 2.

## 7.5 La conexión de todos los días: TLS con identidad fijada (TT-0.08)

Ya emparejados, cada equipo tiene apuntado el ID del otro. Al conectar:

**La cadena de certificados.** Cada equipo presenta dos certificados:
1. **El de identidad:** autofirmado por la clave del chip. Solo sirve para transportar la clave pública; de ella sale el ID.
2. **El de conexión:** una clave en **memoria** con un certificado de **24 h** firmado por la identidad.

¿Por qué no usar directamente la clave del chip en el saludo TLS? Porque cada firma en el chip son 12 ms y habría una por conexión. Así, el chip firma **una vez al día** (el certificado de conexión) y los saludos usan la clave en memoria.

**El verificador propio.** En la web, el navegador acepta un certificado si lo firmó una autoridad. Aquí no hay autoridades: se programó un verificador (`net/src/tls.rs`) que comprueba:

| Qué | Cómo |
|---|---|
| Que es un par conocido | El ID sale de la clave del certificado de identidad (no de lo que diga el otro) y debe estar en la lista de pares |
| Que tiene la clave de verdad | La firma del saludo con la clave de conexión, y que esa clave la firmó la identidad, en fecha |
| Solo TLS 1.3 | La librería se compila sin TLS 1.2 |
| Un único juego de algoritmos | AES-128-GCM, X25519 y ECDSA P-256. Ni se ofrece ni se acepta otra cosa: no hay nada que "rebajar" |
| Sin reanudación | Cada conexión hace el saludo completo (la reanudación saltaría parte de la comprobación) |
| Nada identificativo fuera | Sin SNI ni ALPN (dos campos que viajan sin cifrar en el saludo) |

**Resultados:** un equipo con otra clave es **rechazado en el saludo sin recibir datos de la aplicación**, aunque use el mismo nombre; un certificado copiado de un par, sin su clave privada, no sirve; un mensaje que anuncia 4 GB se rechaza **antes** de reservar la memoria. Saludo completo: 0,5 ms en local, 5-34 ms por Wi-Fi.

**Lo que encontró después la revisión del protocolo (set H).** En TLS 1.3 el servidor envía su certificado **antes** de saber quién es el cliente. Con la cadena de identidad en el saludo, cualquier aparato de la red que se conecte al puerto recibe el ID fijo del equipo y puede seguirlo en el tiempo, aunque no pueda hacer nada más. La propuesta (P-17, parte 8.4) es sacar la identidad del saludo. Es un cambio sobre lo construido en este set.

## 7.6 Varios flujos en una conexión: Yamux

Por una misma conexión tienen que ir a la vez los mensajes de control (catálogo, avisos) y varias transferencias de archivos. **Yamux** es un **multiplexor**: parte la conexión en "flujos" independientes, cada uno con su propio orden, troceando los datos en tramas pequeñas que se intercalan. Como los carriles de una autopista.

**Medidas:** en el mismo equipo, el cifrado da 535-860 MB/s (sobra para una red de 1 Gbit/s, unos 118 MB/s). Entre el PC y el Mac por Wi-Fi, 13-20 MB/s (el límite es el Wi-Fi), con el SHA-256 igual al llegar.

## 7.7 El hallazgo: el control esperaba detrás de los datos (D-61)

Por Wi-Fi, con dos transferencias en marcha, un mensaje de control tardaba **~200 ms** en ir y volver, cuando un `ping` daba 3 ms. ¿Por qué?

Cada flujo de Yamux puede adelantar datos hasta llenar su "ventana". Esos datos esperan en la cola de envío de **nuestra** conexión TCP. El mensaje de control, que va por la misma conexión, entra **detrás** de ellos. Los carriles de Yamux son carriles de dibujo: debajo hay una sola cola. Con dos transferencias hay el doble de datos delante.

No se pierde nada, pero con archivos grandes copiándose, navegar por una carpeta remota o pulsar "cancelar" iría con 0,2 s de retraso. **Decidido D-61: dos conexiones TLS por pareja**: una para el control, siempre abierta, y otra para los datos, que se abre cuando hace falta. Así el control no comparte cola con los datos en ningún punto de nuestro programa. En la fase 2 se volverá a medir; objetivo, menos de 50 ms con la red llena.


---

# Parte 8. Set H — El protocolo (TT-0.10, `PROTOCOLO.md`)

## 8.1 Para qué un documento antes que el código

Hasta el set G había piezas sueltas que funcionan: un canal cifrado, un emparejamiento, un almacén. Pero dos equipos solo se entienden si están de acuerdo, **byte a byte**, en qué se dicen: qué mensajes hay, qué lleva cada uno, qué se firma exactamente y qué hace cada lado cuando algo sale mal. Si eso se decide mientras se programa, cada parte del código lo resuelve a su manera y los huecos de seguridad aparecen tarde, cuando corregirlos obliga a migrar datos ya guardados (SEC-38).

Por eso la fase 0 termina con `docs/PROTOCOLO.md`, y con una **revisión independiente**: un revisor que solo ve el documento (no cómo se escribió) y busca fallos. Quien escribe un texto no ve sus propios huecos.

## 8.2 Cómo viaja un mensaje

```
[ 4 bytes: longitud ][ mapa CBOR: { 0: tipo, 1: número de petición, 2: { campos… } } ]
```

- **La longitud va delante** y se comprueba **antes** de reservar memoria (máximo 1 MiB en el control): un mensaje que dice "voy a ocupar 4 GB" se rechaza sin más.
- **Los campos van numerados**, no con nombre: `{1: space_id, 3: last_seq}`. Es compacto y sin ambigüedad.
- **Petición y respuesta** se emparejan por un número (`req`). Los avisos que nadie pidió (por ejemplo, "hay novedades") no lo llevan.

## 8.3 Lo que se firma, y por qué el CBOR "determinista"

Una firma vale para **unos bytes concretos**. Si los mismos datos se pudieran escribir de dos formas (las claves en otro orden, un número con más bytes de la cuenta), un mismo mensaje tendría dos versiones distintas y una firma válida solo para una; o, peor, alguien podría presentar los mismos datos con otros bytes para engañar a un sistema que compara bytes. El **CBOR determinista** fija una única forma: números en la forma más corta, claves en orden y sin repetir. El receptor **vuelve a codificar** lo que recibe y exige que salga idéntico. Además:

- **Se guardan los bytes que se firmaron**, tal cual, nunca se reconstruyen.
- **Cada tipo de objeto lleva un texto de dominio** en su primer campo (`"atmosphere-proposal-v1"`, `"atmosphere-checkpoint-v1"`…): una firma de un tipo no puede hacerse pasar por otro.
- **Cada firma tiene una sola forma válida** (la "s baja" de ECDSA): una firma ECDSA se puede transformar matemáticamente en otra igual de válida, y eso permitiría tener dos versiones del mismo objeto firmado.

**Qué se firma y con qué clave:**

| Objeto | Clave | Para qué |
|---|---|---|
| Certificado de la clave de operación | Identidad | "Esta clave en memoria es mía durante 24 h" |
| **Propuesta** de cambio | Operación | "Yo, este equipo, pido este cambio en este espacio de este anfitrión" |
| **Punto de control** | Identidad del anfitrión | "Mi registro y mi catálogo están así en esta revisión" |
| **Justificante** | Operación | "Confirmo que apliqué tu cambio" / "confirmo que recibí esto" |
| **Aviso de revocación** | Identidad | "He dejado de confiar en este equipo" |
| Registros de par y de miembro | Administración | La lista de confianza y los permisos del propio equipo |

## 8.4 La sesión

1. **Dos conexiones TLS** (D-61): la de control, siempre abierta, y la de datos, cuando hay transferencias. Cualquiera de los dos lados puede necesitar transferir; si es el que no abrió la conexión, se lo pide al otro con `DATA_OPEN`.
2. **Quién eres, sin decírselo a extraños (P-17).** El saludo TLS ya no lleva la identidad: el servidor presenta un certificado de usar y tirar. Dentro del canal cifrado, el que llama envía `AUTH`: un HMAC del **secreto de pareja** sobre un valor exportado de **esa** conexión. El servidor prueba los secretos de sus pares. Si ninguno coincide, cierra sin decir nada: un desconocido no se lleva ni el ID. Si coincide, responde con su propio HMAC y los dos se enseñan su identidad (`IDENTIDAD`): la cadena de certificados y una firma de la clave de conexión sobre el valor exportado. Hacen falta las dos pruebas: el secreto esconde la identidad, y la firma ata la conexión a la clave que no sale del chip.
3. **`HELLO`**: los dos dicen qué versiones del protocolo y qué **capacidades** (grupos de mensajes) admiten. Se usa la mayor versión común. Así, en el futuro se pueden añadir mensajes sin romper a los equipos viejos.
4. El anfitrión envía un **`SPACE_STATE`** por cada espacio del que el otro es miembro. Un espacio remoto se identifica por **(anfitrión, espacio)**, y el usuario **acepta** cada carpeta nueva que le comparten (P-18): así nadie puede "reservar" el identificador de la carpeta de otro.
5. Como miembro, cada equipo pone al día sus réplicas y reenvía sus propuestas pendientes.

## 8.5 Poner al día el catálogo: revisiones y foto fija

Cada cambio en un espacio sube su número de revisión, **`seq`**. Cada entrada del catálogo guarda la revisión de su último cambio (`changed_seq`). El miembro recuerda hasta dónde está al día (`last_seq`).

**Ejemplo.** El miembro está en `last_seq = 40`. Mientras estaba apagado, el anfitrión renombró un archivo (revisión 41), cambió otro dos veces (42 y 45) y borró un tercero (47). Al conectar:

```
Miembro   → SYNC_REQUEST { last_seq: 40 }
Anfitrión: hace una foto fija de su catálogo en S = 47 y envía las entradas con changed_seq > 40:
          → SYNC_BATCH [ renombrado (41), cambiado (45, solo el estado final), lápida (47) ] último
          → CHECKPOINT (el punto de control firmado más reciente)
Miembro: comprueba todo, publica la réplica nueva de una vez
          → ACK final { last_seq: 47 }
```

Fíjate en que el archivo cambiado dos veces llega **una sola vez**, con su estado final: se sincroniza **estado, no pasos**. Las entradas se escriben en una **copia aparte** y la réplica visible se cambia de golpe al terminar: el usuario nunca ve un árbol a medias (un archivo cuya carpeta aún no llegó). Si la conexión se corta, la copia aparte guarda un **cursor** y la siguiente vez se continúa desde ahí.

**El miembro no se fía de nada de lo que recibe:** comprueba nombres, que el árbol no tenga ciclos ni huérfanos, que las revisiones crezcan y no superen la anunciada, y los límites de tamaño. Un anfitrión con fallos o comprometido no puede escribir fuera de la carpeta del miembro.

## 8.6 Detectar que el anfitrión reescribe su pasado

El anfitrión lleva un **registro** de todo lo que pasa en el espacio. Cada entrada incluye el hash de la anterior, formando una **cadena**: cambiar una entrada antigua cambia todos los hashes posteriores.

```
génesis ──► h1 = H(génesis ‖ entrada1) ──► h2 = H(h1 ‖ entrada2) ──► … ──► h100
```

Cada 1 000 entradas o 60 s, el anfitrión **firma** el último hash: un **punto de control**. Además, cada puesta al día termina con un punto que corresponde **exactamente** a la revisión enviada (si no lo hay, el anfitrión lo crea): así el testigo cubre todo lo que el miembro ha visto. El miembro guarda el último que vio: su **testigo**.

La próxima vez, el anfitrión presenta un punto nuevo (`h250`). ¿Cómo sabe el miembro que la cadena nueva **continúa** la que vio, sin descargar el registro (que tiene nombres de archivos que quizá no puede ver)? Pide solo los **resúmenes** de las entradas 101 a 250 (32 bytes cada una, sin contenido) y rehace la cadena desde su `h100`:

```
h = h100;  para cada resumen r: h = H(h ‖ r);   ¿al final h == h250?
```

Si coincide, la historia nueva contiene la vieja tal cual. Si no, el anfitrión ha reescrito algo que este miembro ya vio (o se restauró de una copia). El miembro guarda las dos firmas como prueba, sincroniza y muestra un aviso con "Ver qué cambió" y "Dejar de confiar" (D-68).

## 8.7 La huella del catálogo

El punto de control también firma una **huella del catálogo**, para que el miembro compruebe que su réplica es **exactamente** lo que el anfitrión dice tener. El reto: el catálogo puede tener cientos de miles de entradas y no se puede recorrer entero cada minuto.

La solución propuesta (pendiente de decisión, P-2) es una huella que **se suma**: cada entrada se convierte en un vector de 1 024 números; la huella del catálogo es la **suma** de los vectores de todas sus entradas. Añadir una entrada es sumar su vector; quitarla, restarlo; cambiarla, restar el viejo y sumar el nuevo. Así, el anfitrión y el miembro la mantienen al día con cada cambio, sin recorrer nada. Es una técnica publicada (LtHash) diseñada para que sea imposible en la práctica fabricar dos catálogos distintos con la misma suma.

La huella **no incluye los hashes de contenido**: así es la misma para todos los miembros y no revela hashes a quien solo tiene permiso de ver nombres (SEC-25).

## 8.8 Proponer un cambio

Un miembro no cambia nada por su cuenta: **propone**, y el anfitrión decide. La propuesta firmada lleva:

- **El destino** (anfitrión, espacio y época): firmada para un sitio, no vale en otro.
- **Un contador** del autor que no se repite: no se puede reenviar.
- **Un identificador (`op_id`)**: si la respuesta se pierde y el miembro la reenvía, el anfitrión reconoce los mismos bytes y devuelve el mismo resultado sin aplicarla dos veces. Si alguien reutiliza el identificador con otro contenido, se rechaza.
- **La versión sobre la que trabajó** (por número, nunca por hash: un archivo puede volver a un contenido anterior).

**El anfitrión comprueba, en un orden fijo**: firma y certificado; que el autor es el equipo de la conexión; destino y época; si ya la conoce; campos; ritmo; permisos **por el efecto** (no por el nombre de la operación); si toca algo protegido (espera aprobación); si hay sitio para el contenido. Una regla importante del documento: **si responde con error, no ha guardado nada**, así que el miembro puede corregir y reenviar sin miedo.

Si lleva contenido, el anfitrión responde con un **`PREFLIGHT`** que autoriza la subida, por tramos de 1 MiB, hasta el tamaño exacto anunciado. Al final comprueba el hash del contenido completo y aplica. La respuesta final lleva un **justificante firmado**: el miembro tiene la prueba de que el anfitrión aplicó su cambio en tal revisión (D-29).

**La clave de operación caduca a las 24 h**, pero una propuesta puede pasar días en la bandeja si el anfitrión está apagado. Por eso se firma **al enviarla**, y el anfitrión acepta firmas de hasta 7 días; si es más vieja, el miembro la vuelve a firmar.

## 8.9 Descargar y subir contenido

Por la conexión de datos, un flujo por transferencia, en **tramos de 1 MiB**. El receptor apunta qué tramos tiene; si se corta, pide solo los que faltan (`RESUME`). El contenido solo se da por bueno si el **hash del total** coincide con el del catálogo. `CANCEL` va por la conexión de control, para que llegue al momento aunque la de datos esté llena (la razón de D-61).

## 8.10 Revocar

Revocar es decisión de cada equipo, con presencia del usuario. El que revoca corta al momento y envía un **aviso firmado** a sus pares, que lo reenvían a los que estaban apagados. Quien lo recibe **suspende** al equipo señalado y **pregunta al usuario**: no revoca solo, para que un equipo comprometido no pueda usar avisos falsos para echar a los demás. El aviso se firma con la clave de identidad, no con la de administración, porque lo comprueban otros equipos y en Windows la de administración es RSA (D-60).

## 8.11 Las amenazas, en tres direcciones

El documento repasa cada ataque en las tres direcciones (SEC-38), con su defensa y **lo que queda sin cubrir**:

- **De la red hacia un equipo** (un televisor, un invitado, un equipo infectado no emparejado): no puede escuchar ni suplantar; solo ve un anuncio anónimo que cambia cada hora; puede quemar los códigos de emparejamiento (abierto para la fase 2).
- **Del miembro hacia el anfitrión**: no puede repetir ni reenviar propuestas, ni cambiar más de lo que permiten sus permisos, ni salirse de la carpeta, ni forzar un cambio de época sin pruebas; sí puede suspender a otros con avisos falsos hasta que el usuario lo descarte.
- **Del anfitrión hacia el miembro**: no puede escribir fuera de la carpeta del miembro, ni reescribir lo que el miembro ya vio sin que se note, ni servir otro contenido; sí puede forzar resincronizaciones o retener propuestas.

## 8.12 La revisión independiente

Un agente aparte, sin ver cómo se escribió, leyó solo `PROTOCOLO.md` y el modelo de amenazas (ARQ 9.1). Resultado: **0 críticos, 13 altos, 15 medios y 9 bajos** (`docs/revisiones/REVISION-PROTOCOLO.md`). No encontró forma de falsificar nada firmado ni de escribir sin permiso. Los altos eran de tres tipos:

- **Privacidad antes de autenticar:** la identidad viajaba en el saludo TLS (RP-01).
- **Estados sin salida o ambiguos:** el testigo podía quedarse por detrás de lo visto (RP-06), un campo sin firmar decidía si se aceptaba un punto (RP-07), una pasada cortada no sabía si se había reanudado (RP-08), el estado de error no tenía salida (RP-09), la suspensión por revocación necesitaba una firma con el usuario delante (RP-10), y en el emparejamiento faltaba una transición (RP-04) y el lado que no abrió la conexión no podía transferir (RP-02).
- **Cosas que el documento daba por sabidas:** la versión exacta de CPace (RP-03), qué permite cada permiso (RP-11), las reglas de nombres (RP-12) y un `restore` que se saltaba "solo desde su alta" (RP-13).

Los 13 están corregidos en el documento, y los 24 medios y bajos también, tras aceptarlos todos.

## 8.13 Lo que decidiste

| Decisión | Qué cambia |
|---|---|
| **D-64** | La identidad no viaja en el saludo TLS: un desconocido que se conecta no se lleva ni el ID del equipo |
| **D-65** | Una carpeta remota se identifica por quién la comparte, y aceptas cada carpeta nueva |
| **D-66** | Permisos por perfiles (Solo ver, Leer y descargar, Añadir y modificar, Editar, Control total) y un interruptor para revisar los cambios de un equipo antes de aplicarlos |
| **D-67** | Los justificantes los firma la clave de operación (rápida), no la del chip |
| **D-68** | Si el historial del anfitrión no cuadra con lo que viste (por ejemplo, tras restaurar una copia), tu equipo sincroniza igual, guarda la prueba y te avisa, en vez de bloquear la carpeta |
| P-15 | No se comprueba si el anfitrión ya tiene un archivo: siempre se sube entero (el almacén no lo duplica) |

El resto de puntos (P-1 a P-19) se aceptaron como estaban. Todo está en `PROTOCOLO.md` v1.1, apartado 9, y en `docs/pruebas/TT-0.10.md`. El set I lo lleva a la arquitectura y al esquema.

---

# Parte 9. Cómo se trabaja y cómo se prueba

## 9.1 Una prueba que no puede fallar no prueba nada

La regla que más se repite en la fase 0: **cada test de seguridad se comprueba a sí mismo**, rompiendo a propósito lo que protege y viendo que falla. Ejemplos reales:

- Test de sustitución atómica: cambiando la sustitución por una escritura directa, falla en 4 de 40 muertes.
- Test de índices de la base: quitando el índice de la papelera, falla y dice cuál.
- Test de CPace: con el código distinto, fallan los dos; con una confirmación alterada, se rechaza.

## 9.2 Los tres tipos de test (D-57)

Cada historia entrega:

1. **Tests de funcionamiento** rápidos (`cargo test`), que corren en cada cambio.
2. **Tests de seguridad**: uno que intenta romper cada regla citada (INV, SEC, H), marcado con `Cubre: …` para saber qué regla protege.
3. **Baterías largas** marcadas `#[ignore]` (`fase0_set_x.rs`), que solo corren a mano: 200 000 cambios, 500 muertes, un millón de bloques. Dejan sus cifras en `target/`.

Y **un error corregido trae su test**, para que no vuelva (el de la vigilancia que perdía avisos al arrancar, el de Defender que fallaba en el Mac si no existía una carpeta).

## 9.3 Dónde se ejecuta cada cosa

- **En el PC con Windows:** `.\pruebas` (rápidas: formato, linter, tests, `deny`, `audit`) y `.\pruebas -Modo Completas -Set x` (baterías).
- **En el Mac:** comandos `cargo` sueltos, que ejecuta el usuario.
- **En GitHub:** formato, linter y tests en Windows; auditoría en Linux.
- **En el entorno de Claude** (Linux): se escribe y se prueba lo portable, pero **no se puede compilar para Windows ni para macOS**: lo específico de cada sistema se compila por primera vez en vuestro equipo. Por eso los resultados que cuentan son los de vuestras máquinas.

## 9.4 Lo aprendido se escribe

Cada tarea deja `docs/pruebas/TT-0.nn.md` con un formato fijo: estado, equipo, cómo ejecutarlo, cifras, limitaciones, **qué cambia en el diseño** y pendiente. La sesión siguiente lee ese archivo (corto) en vez de la conversación (larga). Y cada decisión con consecuencias va a `DECISIONES.md` con su número: las decisiones las toman los autores; Claude propone y avisa.

## 9.5 Lo que queda de la fase 0

**Set I** (TT-0.11 y TT-0.13): sustituir las estimaciones de la tabla de límites por medidas (incluida una prueba nueva: la tormenta de 50 000 archivos en lotes de 500, en el PC), aplicar a la arquitectura todo lo que las pruebas dicen que cambia (entre ello, lo que se decida de `PROTOCOLO.md`), comprobar las referencias cruzadas y escribir el plan de la fase 1.

---

# Glosario

| Término | Qué es |
|---|---|
| **AES-GCM** | Cifrado simétrico con etiqueta que detecta cualquier alteración |
| **Anfitrión** | El equipo que guarda un espacio; es la única autoridad sobre él |
| **Atómico** | Que ocurre entero o no ocurre: nunca a medias |
| **BLAKE3** | Hash muy rápido; el de los contenidos |
| **Bloque** | Trozo de un archivo en el almacén, guardado una sola vez |
| **CBOR determinista** | Codificación binaria en la que los mismos datos dan siempre los mismos bytes |
| **Certificado** | Clave pública con datos y una firma que responde por ella |
| **CPace** | Protocolo para acordar una clave fuerte a partir de un código corto, sin permitir probar códigos fuera de línea |
| **ECDSA P-256** | El algoritmo de firma común a TPM, Secure Enclave y TLS |
| **Enlace duro** | Un segundo nombre para el mismo archivo en disco; no ocupa espacio |
| **Época** | Identificador que cambia cuando el catálogo de un anfitrión retrocede o cambia de manos |
| **Exportador TLS** | Valor que solo conocen los dos extremos de una conexión TLS concreta |
| **FastCDC** | Troceo por contenido: corta donde lo dicen los datos, no cada N bytes |
| **fsync** | Esperar a que lo escrito esté de verdad en el disco |
| **Hash** | Huella de tamaño fijo de unos datos |
| **HKDF / HMAC** | Derivar claves de un secreto / hash con clave |
| **Identidad fijada** | Aceptar a un equipo solo si su clave es la apuntada al emparejar |
| **Intermediario** | Quien se pone en medio de una conexión haciéndose pasar por cada lado ante el otro |
| **LtHash** | Huella de un conjunto que se puede actualizar sumando y restando elementos |
| **Miembro** | Equipo con permisos sobre un espacio ajeno |
| **Multiplexor (Yamux)** | Reparte una conexión en varios flujos |
| **Paquete** | Archivo de 128 MB donde se guardan muchos bloques seguidos |
| **PAKE** | Familia de protocolos de acuerdo de claves con contraseña |
| **Punto de control** | Firma periódica del anfitrión sobre el estado de su registro y su catálogo |
| **`seq`** | Número de revisión de un espacio; ordena los cambios |
| **Secure Enclave / TPM** | Chip de seguridad del Mac / del PC |
| **Testigo** | El último punto de control que guarda un miembro, para detectar si el anfitrión reescribe su pasado |
| **TLS 1.3** | Protocolo de canal cifrado y autenticado |
| **USN** | Diario de cambios de un disco NTFS |
| **WAL** | Modo de SQLite que escribe primero en un archivo aparte |
| **X25519** | Curva para acordar claves (Diffie-Hellman) |
| **zstd** | Compresor rápido |
