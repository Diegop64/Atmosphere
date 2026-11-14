# Atmosphere — Arquitectura

| | |
|---|---|
| **Estado** | Borrador v0.5 — pendiente de revisión |
| **Fecha** | 2026-11-14 |
| **Documentos hermanos** | [FASES-DESARROLLO.md](FASES-DESARROLLO.md) · [GUIA-CONCEPTOS.md](GUIA-CONCEPTOS.md) (explicación con ejemplos) |

**Cómo revisar este documento.** Cada elemento tiene un identificador estable para poder discutirlo sin ambigüedad:

- `D-xx` — decisiones (sección 13). Estado: **Decidido**, **Propuesto** (recomendación a confirmar), **Abierto** o **Descartado**.
- `INV-xx` — invariantes: reglas que el sistema debe cumplir siempre (sección 4). Son la base de los tests.
- `H-xx` — hallazgos del análisis de lo hablado: fallos, vacíos y ambigüedades (sección 12).
- `S-xx` — supuestos tomados donde no había respuesta (sección 14). Si alguno es falso, hay que revisar el diseño.

---

## 1. Qué es y qué no es

**Atmosphere** es una nube personal para red local con versionado. Cada ordenador puede ofrecer carpetas de su propio disco a otros ordenadores concretos de la red, que pueden explorarlas, descargar archivos, modificarlos o borrarlos según sus permisos. Todo cambio queda versionado y registrado.

**Objetivos, por orden de prioridad:**

1. **Privacidad y seguridad** en la red local: nada sale de la LAN, todo va cifrado y autenticado, cada acción queda registrada.
2. **Compartir espacio de almacenamiento**: un archivo vive en un solo equipo; los demás acceden a él bajo demanda.
3. **Versionado tipo Git simplificado**: historial por archivo, vuelta atrás, diferencias entre versiones y estado de una carpeta en el pasado.
4. **Robustez**: nunca se pierde contenido por un conflicto, un corte de red o un apagado.

**No es** (y no debe derivar hacia ello sin decidirlo expresamente):

- **No es replicación tipo Syncthing o Dropbox.** Que PC2 tenga acceso a un archivo de PC1 no crea una copia en PC2.
- **No es un sistema de copias de seguridad.** Hay una sola copia de cada archivo. Ver `H-03`.
- **No es multiusuario colaborativo.** No hay edición simultánea ni fusión automática.
- **No es accesible desde Internet.** El acceso remoto, si llega, será por VPN (fase futura).

---

## 2. Conceptos

| Término | Definición |
|---|---|
| **Dispositivo** | Una instalación de Atmosphere (un PC, un Mac, un iPhone). Tiene identidad criptográfica propia. |
| **Espacio** | Una carpeta compartida. Es la unidad de permisos, de versionado y de sincronización. |
| **Anfitrión** | El dispositivo en cuyo disco vive físicamente un espacio. Cada espacio tiene exactamente un anfitrión. |
| **Miembro** | Dispositivo al que el anfitrión ha dado acceso a un espacio, con unos permisos concretos. |
| **Catálogo** | La lista de entradas (archivos y carpetas) de un espacio con sus metadatos. El anfitrión tiene el original; cada miembro, una réplica. |
| **Versión** | Un contenido concreto de un archivo en un momento dado, identificado por su hash. |
| **Almacén (vault)** | Zona interna del anfitrión donde se guardan las versiones anteriores, por hash. |
| **Operación (op)** | Una petición de cambio: crear, nueva versión, renombrar, mover, borrar, restaurar. |
| **Propuesta** | Una operación enviada por un miembro al anfitrión. El anfitrión la acepta, la rechaza o la deja a la espera. |
| **Bandeja de salida** | Cola local de un miembro con sus propuestas aún no confirmadas por el anfitrión. |
| **Secuencia (`seq`)** | Contador del espacio que el anfitrión incrementa con cada cambio aplicado. |
| **Época (`epoch`)** | Identificador aleatorio de la "vida" de un catálogo. Cambia si el anfitrión restaura una copia o traspasa el espacio. |

---

## 3. Principios de arquitectura

Estos cuatro principios explican casi todas las decisiones del resto del documento.

**P1. Una sola autoridad por espacio.** El anfitrión es el único que aplica cambios a un espacio. Los miembros no modifican nada: proponen. Consecuencias:

- El orden de los cambios lo fija un único contador (`seq`). No hacen falta relojes sincronizados ni vectores de versión.
- Los conflictos se detectan en un solo punto, con una comparación simple: "¿la versión sobre la que trabajaste sigue siendo la actual?".
- Los permisos se comprueban en un solo sitio. Lo que haga la interfaz de un miembro nunca es una garantía de seguridad.

**P2. Todo cambio es una operación que pasa por el mismo camino.** Un cambio hecho desde la interfaz del anfitrión, uno detectado en su disco y una propuesta de un miembro entran por la misma cola y se aplican con el mismo código. Así el modo sin conexión de la primera fase ya ejercita el camino que luego usarán los miembros remotos.

**P3. Se sincroniza estado, no historia.** Al reconectar, un miembro recibe cómo están ahora las entradas que han cambiado, no la lista de pasos que las llevó hasta ahí. Detalle en la sección 7.

**P4. El contenido nunca se destruye en el camino normal.** Sustituir, borrar o entrar en conflicto siempre conserva el contenido anterior (almacén o papelera). Destruir de verdad es una acción aparte, explícita y solo del propietario del anfitrión.

---

## 4. Invariantes

| ID | Invariante |
|---|---|
| INV-01 | Cada espacio tiene exactamente un anfitrión en cada momento. |
| INV-02 | Solo el anfitrión cambia el catálogo. `seq` solo crece, de uno en uno, dentro de una época. |
| INV-03 | Toda operación aplicada se registra en el log del espacio en la misma transacción que el cambio. |
| INV-04 | Ninguna operación hecha a través de la app (sustitución, borrado o conflicto) elimina contenido: el anterior queda en el almacén o en la papelera. Única excepción, documentada en 6.5: un asset o un archivo grande sobrescrito directamente en el disco del anfitrión. |
| INV-05 | Ninguna ruta recibida por red llega al disco sin validarse y resolverse dentro de la raíz del espacio. |
| INV-06 | Ningún dispositivo no emparejado, o revocado, intercambia un solo byte de catálogo o contenido. |
| INV-07 | Aplicar dos veces la misma propuesta (mismo `op_id`) produce el mismo resultado que aplicarla una vez. |
| INV-08 | La réplica de catálogo de un miembro es siempre un estado que el anfitrión tuvo de verdad en algún `seq` (nunca una mezcla). |
| INV-09 | Un contenido solo se da por recibido si su hash coincide con el anunciado. |
| INV-10 | Una propuesta sale de la bandeja de salida únicamente cuando el anfitrión confirma que la aplicó o la rechazó de forma definitiva. |
| INV-11 | Dentro de un espacio no hay dos entradas activas cuya ruta coincida tras normalizar Unicode y mayúsculas. |
| INV-12 | Un espacio no puede estar dentro de otro espacio, ni el almacén dentro de un espacio. |

---

## 5. Topologías: P2P y nodo 24/7

El usuario elige el modo al configurar la red. **No son dos aplicaciones ni dos protocolos**: es la misma aplicación con roles distintos por espacio.

| Rol (por espacio) | Qué hace | Disponible |
|---|---|---|
| **Anfitrión** | Guarda el contenido y es la autoridad | Fase 1 |
| **Miembro** | Explora, descarga y propone cambios | Fases 3-4 |
| **Espejo** | Guarda una copia completa de un espacio ajeno; sirve lecturas cuando el anfitrión está apagado | Pendiente |
| **Buzón** | Guarda propuestas pendientes para entregarlas al anfitrión cuando vuelva | Pendiente |

### Modo P2P (el que se desarrolla primero)

Solo existen anfitriones y miembros. Un espacio está disponible mientras su anfitrión esté encendido.

```
   PC1 (anfitrión de A y B)          PC2 (miembro de A y B)
        │  espacio A ──────────────────►│
        │  espacio B ──────────────────►│
        │              └───────────────►PC3 (miembro de B)
```

### Modo con nodo 24/7 — PENDIENTE

Un equipo siempre encendido (mini PC, NAS, Raspberry) ejecuta la misma aplicación sin interfaz. Hay tres formas de usarlo, de menor a mayor complejidad:

1. **Nodo como anfitrión.** Los espacios viven en el nodo y todos los PCs son miembros. No requiere nada nuevo en el protocolo: es un anfitrión que no se apaga. Para pasar un espacio de un PC al nodo hace falta el **traspaso de anfitrión** (sección 5.1).
2. **Nodo como espejo.** El anfitrión sigue siendo el PC, y el nodo mantiene una copia completa. Da lecturas con el anfitrión apagado y, de paso, redundancia.
3. **Nodo como buzón.** Guarda las propuestas de los miembros hasta que el anfitrión vuelve.

**Qué se hace ya para que encaje después:**

- Los roles son un campo por espacio y dispositivo, no una suposición del código.
- El protocolo anuncia qué roles soporta cada extremo (negociación de capacidades).
- El catálogo lleva `epoch`, que es lo que permite traspasar un espacio o restaurarlo sin corromper las réplicas.
- Las propuestas van firmadas por su autor, así que un buzón o un espejo puede transportarlas sin poder falsificarlas.
- La base de datos de cada espacio es un archivo independiente, de modo que mover un espacio de equipo es mover una carpeta, un almacén y un archivo.

**El nodo ve los archivos en claro (`D-17`).** Un nodo anfitrión o espejo funciona como un equipo más: guarda el árbol legible. Sus riesgos y las medidas que los acompañan están en 5.2.

### 5.1 Traspaso de anfitrión — PENDIENTE

Mover un espacio de un anfitrión a otro: copiar contenido, almacén y catálogo, verificar por hash, generar una época nueva, y anunciar a los miembros el nuevo anfitrión con un mensaje firmado por el antiguo. Los miembros con la época antigua hacen una resincronización completa.

### 5.2 Riesgos de seguridad del nodo 24/7 — a resolver antes de la fase 6

Un nodo que ve los archivos en claro cambia el perfil de riesgo de la red. Estas son las vulnerabilidades que introduce y cómo se tratan.

| Riesgo | Por qué aparece | Medida |
|---|---|---|
| **Concentración** | El nodo reúne los espacios de varios equipos. Comprometerlo expone todo lo que aloja o refleja, no un solo PC. | Se elige **por espacio** si va al nodo. Los espacios sensibles pueden quedarse fuera. El nodo no recibe ni el nombre de los espacios que no tiene asignados. |
| **Exposición permanente** | Está siempre encendido y escuchando; un PC solo lo está mientras se usa. | Un único puerto abierto, solo hacia la LAN, que no responde nada a dispositivos no emparejados (INV-06). Equipo dedicado, sin otros servicios. |
| **Desatendido** | Nadie lo mira: una intrusión o un fallo puede pasar semanas sin verse, y las actualizaciones se retrasan. | El nodo informa de su estado a los demás equipos, que avisan si deja de verse, si su versión está anticuada o si su log no cuadra. Actualizaciones de seguridad automáticas del sistema. |
| **Robo físico** | Es pequeño y está en un sitio fijo. | Cifrado de disco obligatorio. Ver el dilema del arranque más abajo. |
| **Administración remota** | Sin pantalla, se gestiona desde otro equipo: es un canal nuevo que atacar. | Solo desde dispositivos emparejados con un permiso de administración aparte, por el mismo canal cifrado. Las acciones destructivas (purgar, revocar, traspasar) requieren confirmación en el equipo que administra y quedan en el log. |
| **Anfitrión deshonesto** | Si el nodo es anfitrión, es la autoridad: comprometido, puede alterar o borrar archivos y reescribir su propio log. | No puede falsificar cambios de otros equipos, porque van firmados por su autor. Para el resto: cada miembro guarda el último `seq` y hash de log que vio (**testigo**) y detecta si el nodo reescribe el pasado. |
| **Ransomware en el nodo** | Cifra de una vez árbol e historial de todo lo que aloja. | Copia de seguridad externa y desconectada, obligatoria para usar el modo nodo. Es el único remedio real. |
| **Hardware y sistema débiles** | Suelen ser NAS o mini PCs con software de fábrica y servicios expuestos. | Requisitos mínimos documentados: sistema mantenido, usuario propio sin privilegios de administrador, cortafuegos, nada más instalado. |

**El dilema del arranque.** Un disco cifrado necesita una clave para arrancar:

- **Desbloqueo automático** (TPM): el nodo vuelve solo tras un corte de luz, pero quien se lleve el equipo entero se lleva también la forma de abrirlo.
- **Desbloqueo manual** (frase al arrancar, o enviada desde otro equipo emparejado): resiste el robo, pero tras un corte de luz el nodo no vuelve hasta que alguien lo desbloquea.

Propuesta para casa: desbloqueo desde otro equipo emparejado. Se decide en la fase 6.

**Lo que el diseño actual ya aporta:** propuestas firmadas por su autor, logs encadenados, permisos por espacio y época para detectar un catálogo que retrocede. **Lo que hay que añadir en la fase 6:** el testigo en los miembros, el informe de estado del nodo, el permiso de administración y la asignación de espacios al nodo.

**Rol de buzón.** No necesita ver nada: el contenido de las propuestas que transporta se puede cifrar para la clave del anfitrión de destino. Un buzón es ciego sin coste.

**Nodo ciego para anfitrión o espejo** (cifrado de extremo a extremo por espacio) queda como posible mejora (sección 15).

---

## 6. El anfitrión: almacenamiento y versionado

### 6.1 Disposición en disco

```
F:\Compartido\Proyectos\            ← raíz del espacio: árbol REAL, legible desde el Explorador
    informe.md
    fotos\viaje.jpg

<datos de la app>\spaces\<space_id>\   ← interno; fuera de cualquier espacio (INV-12)
    space.sqlite                       ← catálogo, versiones, log, miembros
    chunks\ab\cd\abcdef…               ← bloques de contenido, por hash, comprimidos
    staging\                           ← contenidos entrantes aún sin verificar
                                         (no hay carpeta de papelera: es una vista, ver 6.6)

<datos de la app>\device.sqlite        ← identidad, dispositivos emparejados, réplicas de
                                         catálogos ajenos, bandeja de salida, caché
```

- La **versión actual** de cada archivo está en su ruta real con su nombre real.
- El almacén guarda **todas las versiones de los archivos de texto y binarios, incluida la actual** (`D-21`), pero **no como archivos completos: como bloques deduplicados** (6.1.1, `D-24`). Dos versiones que comparten el 95 % del contenido comparten el 95 % de los bloques.
- La copia de la versión actual es imprescindible: si alguien modifica el archivo directamente en el disco, el contenido anterior ya está sobrescrito cuando la app se entera. Para saber qué cambió hay que tener guardado lo que había (`H-27`). Git hace lo mismo: cada archivo confirmado está en la carpeta de trabajo y, además, comprimido dentro de `.git`.
- **Coste de esa copia:** el tamaño del archivo una vez comprimido. En texto y código es una fracción del original; en formatos ya comprimidos (Office, PDF) es casi el tamaño completo.
- **Umbral de archivo grande:** para que un documento de 1 GB no ocupe 2 GB, la copia anticipada solo se hace por debajo de un tamaño (propuesto: 50 MB, configurable por espacio). Por encima, un archivo de texto o binario **sigue teniendo versiones** cuando se cambia a través de la app, pero no tiene copia anticipada: se comporta como un asset frente a cambios hechos directamente en disco (6.5).
- Los **assets no se copian** al almacén: no tienen versionado de contenido y son los que pesan. Solo entran en él cuando se envían a la papelera.
- El almacén debe estar **en el mismo volumen** que la raíz del espacio: así enviar un asset a la papelera es un renombrado instantáneo y atómico, no una copia (`D-11`).

#### 6.1.1 Cómo se guardan las versiones: bloques, no copias completas (`D-24`)

Una versión nueva no guarda el archivo entero otra vez: guarda solo lo que cambió.

Explicación paso a paso, con ejemplos y comparación con Git: [GUIA-CONCEPTOS.md](GUIA-CONCEPTOS.md), apartado 2.

1. Cada contenido se corta en **bloques de tamaño variable**, con los cortes decididos por el propio contenido (*content-defined chunking*, FastCDC). Así, insertar una línea al principio de un archivo solo altera el bloque donde cae; los demás quedan idénticos.
2. Cada bloque se identifica por su hash, se comprime (zstd) y se guarda **una sola vez**.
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
| Office (`.docx`, `.xlsx`, `.pptx`), PDF comprimido, `.zip` | **Bajo.** Por dentro están comprimidos, y un cambio pequeño altera casi todos los bytes del archivo. Cada versión ocupa cerca de su tamaño completo. Le pasa igual a Git. |
| Fotos, vídeo, audio | Ninguno; por eso no se versionan |

Para los formatos de Office existe una mejora posible (descomprimirlos antes de trocearlos), recogida en la sección 15.

Este mecanismo no afecta a ver diferencias: el diff de texto se calcula al momento comparando dos versiones reconstruidas.

### 6.2 Identidad de un archivo

Un archivo se identifica por un `file_id` interno (UUID), no por su ruta ni por su hash:

- La **ruta** puede cambiar (renombrar, mover) sin perder el historial.
- El **hash** identifica contenidos: sirve para detectar cambios, deduplicar y verificar transferencias.

### 6.3 Categorías de archivo

La categoría se decide por el **contenido real** (primeros bytes), contrastado con la extensión. Si no coinciden, el archivo se marca como sospechoso y se trata como binario.

| Categoría | Ejemplos | Versiones | Diferencias |
|---|---|---|---|
| **Texto** | `.md`, `.txt`, código, `.json`, `.csv` | Todas | Línea a línea |
| **Binario** | `.docx`, `.xlsx`, `.pdf`, `.psd` | Todas | Solo metadatos (tamaño, hash, fecha) |
| **Asset** | imagen, vídeo, audio, `.zip`, `.iso` | No. Si el contenido cambia, se pregunta (6.9) | Solo metadatos |

- Un archivo de texto mayor que un umbral (propuesto: 5 MB) o con codificación no reconocida se trata como binario.
- El seguimiento de renombrados y movimientos se aplica a **todas** las categorías, porque depende del `file_id` y no del tipo (`H-08`).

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

Los assets siguen el camino de 6.9.

En Windows, un archivo abierto por otro programa puede impedir el paso 4. La operación se reintenta con espera creciente y, si persiste, queda como "bloqueada por archivo en uso", visible en la interfaz (`H-14`).

### 6.5 Cambios hechos directamente en el disco del anfitrión

El árbol real se puede tocar con el Explorador o con cualquier programa (`S-02`). Un **reconciliador** convierte esos cambios en operaciones de origen `disco`:

- **Vigilancia en tiempo real** de la carpeta, más un **escaneo completo periódico**, porque los avisos del sistema operativo se pueden perder.
- **Comparación barata primero**: tamaño y fecha de modificación. Solo si cambian se recalcula el hash.
- **Ventana de estabilidad**: un archivo no se procesa hasta que lleva unos segundos sin cambiar, para no versionar escrituras a medias.
- **Guardados "seguros" de los editores**: muchos programas guardan escribiendo un temporal, borrando el original y renombrando. Si una ruta desaparece y reaparece dentro de la ventana, es una modificación del mismo `file_id`, no un borrado y un alta.
- **Renombrados**: si desaparece una ruta y aparece otra con el mismo hash, es un renombrado. Si la original sigue, es una copia. Si un archivo se renombra y se modifica a la vez fuera de la app, el vínculo se pierde y se registran un borrado y un alta (limitación aceptada, `H-08`).
- **Exclusiones**: temporales y basura del sistema (`~$*`, `*.tmp`, `Thumbs.db`, `.DS_Store`, `desktop.ini`). Los enlaces simbólicos y las uniones no se siguen.

**Qué se conserva cuando el cambio se hace en disco:**

- **Texto y binario:** el contenido anterior sigue en el almacén, porque se copió allí cuando se creó esa versión (6.1). El reconciliador solo tiene que guardar el contenido nuevo como versión siguiente.
- **Texto y binario por encima del umbral de archivo grande:** no hay copia anticipada, así que el contenido anterior se pierde, igual que en un asset. Se registra y se avisa.
- **Asset sobrescrito:** el contenido anterior se pierde. Queda registrado su hash y el aviso en la actividad, pero no es recuperable. Es la única excepción a INV-04 y es coherente con que los assets no se versionan.
- **Asset borrado desde el Explorador:** igual; el archivo va a la papelera de Windows o macOS, no a la de Atmosphere.

Para no depender de esto, la recomendación de uso es hacer los cambios de assets a través de la app, que sí conserva lo anterior en la papelera.

Los cambios hechos en disco no pasan por permisos ni aprobaciones (los hace el dueño del equipo), pero sí por el freno de cambios masivos (6.7).

### 6.6 Borrado y papelera

- **Borrar** marca la entrada como borrada (lápida), mueve el contenido al almacén y aumenta `seq`. No destruye nada.
- **La papelera** es una vista: las entradas borradas de un espacio, restaurables. No duplica contenido.
- **Restaurar** crea una operación nueva; no reescribe el historial. Lo mismo vale para volver a una versión anterior: "restaurar la v3" crea una v6 con el contenido de la v3.
- **Purgar** (destruir de verdad) solo lo puede hacer el propietario del anfitrión, desde el propio anfitrión, y queda registrado. Con la retención actual (`D-12`) nada se purga solo.
- **"Quitar de este equipo"** en un miembro no es un borrado: solo elimina su copia en caché (sección 8.2).

### 6.7 Protecciones

| Protección | Comportamiento |
|---|---|
| **Entrada protegida** | Marca sobre un archivo o carpeta. Los borrados y sustituciones propuestos por miembros quedan en espera hasta que el propietario del anfitrión los aprueba. |
| **Freno de cambios masivos** | Si un origen borra o modifica más de un umbral de entradas en poco tiempo, sus operaciones siguientes quedan en cuarentena hasta aprobación. Protege frente a ransomware o a un error en un miembro. Para el origen `disco`, el freno avisa y pausa la propagación, pero no puede impedir el cambio. |
| **Cuota por miembro** | Límite de espacio que las propuestas de un miembro pueden ocupar en el anfitrión. Evita llenar el disco ajeno. |
| **Límite de ritmo** | Tope de operaciones y de bytes por minuto y por miembro. |

Las propuestas en espera de aprobación aparecen en una **bandeja de aprobaciones** del anfitrión. El miembro las ve como "pendiente de aprobación", distinto de "pendiente de entrega".

### 6.8 Viaje en el tiempo

`seq` hace de número de revisión del espacio. El estado del espacio en la revisión `N` es, para cada archivo, su última versión con `seq ≤ N`, descartando los borrados hasta `N`. Comparar dos revisiones da la lista de entradas añadidas, modificadas, movidas y borradas.

### 6.9 Assets: sustituir o conservar ambas

Una foto que "cambia" casi nunca es una edición: suele ser otra foto con el mismo nombre, o la misma foto con otro nombre. Por eso los assets no crean versiones; **se pregunta a quien hace la subida** (`D-13`).

| Situación al subir | Se pregunta | Opciones |
|---|---|---|
| Ya existe un asset en esa ruta con **otro contenido** | "Ya hay un archivo con este nombre y es distinto" | **Sustituir**: el existente va a la papelera y el nuevo ocupa la ruta como archivo nuevo (`file_id` nuevo). **Conservar ambas**: el nuevo se guarda con sufijo (`viaje (2).jpg`). **Cancelar**. |
| El mismo contenido ya existe en el espacio con **otro nombre** | "Esta foto ya está aquí como `X`" | **Omitir**: no se sube nada. **Renombrar la existente** al nombre nuevo. **Conservar ambas**: dos copias reales en disco. |
| Mismo nombre y mismo contenido | No se pregunta | No se hace nada. |

Reglas:

- **"Sustituir" no destruye**: el archivo anterior queda en la papelera y se puede restaurar (`D-07`). Destruirlo de verdad es purgar, que sigue siendo una acción aparte.
- **La pregunta se hace en el dispositivo que sube, en el momento de subir.** La respuesta viaja dentro de la propuesta (campo `on_collision`), así que el anfitrión nunca tiene que preguntar a nadie y la subida funciona aunque esté apagado.
- **Si al entregarse la propuesta el anfitrión ya no está como lo vio el usuario** (la ruta ahora tiene otro contenido, o apareció una colisión que no existía), se aplica la opción segura: conservar ambas, y se avisa.
- **Subidas de muchos archivos**: la pregunta ofrece "aplicar a todos los de esta subida".
- **Cambios hechos en el disco del anfitrión**: no hay a quién preguntar. Un asset sobrescrito se registra como sustituido sin recuperación (6.5); una copia con el mismo contenido y otro nombre se registra como duplicado y aparece en la actividad para revisarla.

---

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

**En el miembro.** Por cada espacio guarda `(epoch, last_seq)`: hasta dónde está al día.

**Al conectar:**

```
Miembro  ──►  HELLO { space_id, epoch, last_seq }
Anfitrión:
   · epoch distinta, o last_seq > seq del anfitrión  →  RESYNC (réplica descartada, envío completo)
   · last_seq == seq                                 →  UP_TO_DATE
   · en otro caso                                    →  entradas con changed_seq > last_seq,
                                                        en orden de changed_seq, por lotes
Miembro: aplica cada lote en una transacción y avanza last_seq al último del lote.
Miembro  ──►  ACK { last_seq }
```

**Mientras siguen conectados**, el anfitrión empuja cada cambio nuevo por la misma conexión.

**Propiedades:**

- **Estado, no pasos.** Si un archivo cambió diez veces mientras el miembro estaba apagado, recibe una sola entrada con su estado final. El historial completo de versiones se pide aparte, cuando se abre.
- **Reanudable.** Si la conexión se corta a mitad, el miembro se queda en el último lote aplicado y continúa desde ahí.
- **Idempotente.** Recibir una entrada dos veces no cambia nada: se ignora si su `changed_seq` no es mayor que el ya aplicado.
- **Coherente (INV-08).** Los lotes van en orden de `changed_seq`, así que tras cada lote la réplica refleja un estado real del anfitrión. Una entrada que cambia durante el envío reaparece más adelante con su `changed_seq` nuevo.
- **Los borrados viajan como lápidas**: una entrada marcada como borrada, con su `changed_seq`. El miembro la retira de la vista y elimina su copia en caché.
- **Sin resurrecciones.** Como la réplica del miembro es solo una vista, un miembro desactualizado no puede "devolver" al anfitrión un archivo borrado. Lo máximo que puede hacer es proponer un cambio sobre una versión antigua, que se resuelve como conflicto.

**La época** cubre el caso en que el catálogo del anfitrión "retrocede" (restauración de una copia de seguridad) o cambia de manos (traspaso). Sin ella, un miembro con `last_seq = 500` frente a un anfitrión restaurado en `seq = 430` se saltaría para siempre los cambios 431-500 nuevos.

**Qué significa "pendiente" en esta dirección.** No hay cola: es la diferencia entre el `seq` del anfitrión y el último `ACK` de cada miembro, calculada al momento. Si PC1 añade un archivo con PC2 apagado, no se guarda ninguna tarea; PC2 lo verá al conectar porque su `last_seq` va por detrás.

### 7.3 Propuestas: de los miembros al anfitrión

Un miembro no cambia su réplica por su cuenta. Crea una propuesta, la guarda en su bandeja de salida y la muestra en la interfaz como cambio pendiente superpuesto al catálogo.

**Contenido de una propuesta:**

| Campo | Uso |
|---|---|
| `op_id` | UUID. Clave de idempotencia (INV-07). |
| `space_id`, `epoch` | Espacio y época para los que se creó. |
| `type` | `create`, `put_version`, `rename`, `move`, `delete`, `restore`. |
| `file_id` | Entrada afectada (en `create` lo genera el miembro). |
| `base_version` | Versión sobre la que trabajó el miembro. |
| `content_hash`, `size` | Solo si lleva contenido. |
| `on_collision` | Solo para assets: `replace`, `keep_both` o `skip`, según lo que respondió el usuario (6.9). |
| `depends_on` | `op_id` anterior del mismo archivo en la bandeja, si lo hay. |
| `created_at` | Informativo; no se usa para ordenar. |
| `signature` | Firma del dispositivo autor sobre todo lo anterior. |

**Estados en la bandeja de salida:**

```
en cola ──► enviando ──► aplicada (seq N)            → sale de la bandeja
                    ├──► pendiente de aprobación     → espera al propietario del anfitrión
                    ├──► conflicto                   → requiere decisión del usuario
                    └──► rechazada (motivo)          → permisos, cuota, ruta inválida, época
```

**Entrega:**

1. Al conectar, el miembro primero pone al día su catálogo (7.2) y después envía sus propuestas en orden.
2. Si la propuesta lleva contenido, lo sube por bloques a `staging\` del anfitrión, que verifica el hash completo antes de aplicarla.
3. El anfitrión guarda los `op_id` aplicados. Si recibe uno repetido (porque se perdió la confirmación), devuelve el mismo resultado sin volver a aplicarlo.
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

### 7.5 Contenido bajo demanda

- **Descarga**: el miembro pide una versión concreta por `file_id` y hash. La transferencia va por bloques con hash, es reanudable y solo se da por buena si el hash completo coincide (INV-09).
- **Si el archivo cambia en el anfitrión durante la descarga**, el hash final no coincidirá: el miembro actualiza el catálogo y reintenta con la versión nueva. Las versiones del almacén son inmutables y no tienen este problema.
- **Subida**: igual, en sentido contrario, hacia `staging\`.
- Una optimización posterior es enviar solo los bloques que cambian entre dos versiones. No es necesaria al principio.

---

## 8. El miembro

### 8.1 Qué guarda un miembro

- La **réplica del catálogo** de cada espacio al que tiene acceso (solo metadatos).
- Su **bandeja de salida** y el contenido asociado, en un área de preparación.
- Una **caché** con los archivos que ha descargado.
- Su **log local** de acciones.

### 8.2 Caché y disponibilidad sin conexión

Como el contenido vive solo en el anfitrión, con el anfitrión apagado un miembro solo puede abrir lo que tenga en caché.

- **Descargado**: copia en caché, se puede desalojar automáticamente si falta espacio.
- **Fijado ("mantener disponible sin conexión")**: no se desaloja y se actualiza al conectar.
- **Tamaño máximo de caché** configurable; desalojo por antigüedad de uso. Lo fijado y lo que tiene cambios pendientes nunca se desaloja.
- Cada entrada muestra su estado: solo en el anfitrión, en caché, fijada, desactualizada, con cambios pendientes.

Fijar archivos es la respuesta de este diseño a "el anfitrión no está". Va contra el objetivo de ahorrar espacio, así que es una elección por archivo o carpeta, no un valor por defecto.

### 8.3 Cómo se edita un archivo que está en otro equipo

El problema: un documento vive en PC1 y se quiere modificar desde PC2 con Word, que solo sabe abrir archivos del propio disco.

**Primera versión (fases 3-4): carpeta de trabajo (`D-20`).**

Ejemplo con `presupuesto.xlsx`, que está en PC1:

1. En Atmosphere de PC2 se pulsa **Abrir** sobre `presupuesto.xlsx`.
2. Atmosphere lo descarga a una carpeta local de PC2 (la *carpeta de trabajo*) y lo abre con Excel, como cualquier archivo.
3. Se edita y se guarda con normalidad. Excel no sabe nada de Atmosphere.
4. Atmosphere vigila esa carpeta, ve que el archivo cambió y envía el cambio a PC1 como una versión nueva.
5. Si PC1 está apagado, el cambio queda pendiente y se envía cuando vuelva.

Limitación: hay que entrar por la ventana de Atmosphere para abrir los archivos; no aparecen en el Explorador de Windows ni en Finder.

**Versión posterior (fase 7): integración con el sistema.** Las carpetas compartidas aparecerían en el Explorador y en Finder como una unidad más, con los archivos visibles pero sin ocupar espacio hasta abrirlos, igual que hacen OneDrive o iCloud. Se abre con doble clic y el resto ocurre solo. Usa mecanismos propios de cada sistema (Cloud Files API en Windows, File Provider en macOS e iOS), así que es trabajo distinto para cada plataforma y se deja para cuando el núcleo sea estable.

### 8.4 Copia local de los cambios propios — PROPUESTO (`D-23`)

Cada equipo conserva constancia de dos cosas:

- **Lo que otros cambian en sus carpetas.** Ya está cubierto: el anfitrión guarda todas las versiones y el log del espacio.
- **Lo que él cambia en carpetas de otros equipos.** Esto es nuevo. Hoy, una vez entregado un cambio, el miembro podría borrar su copia.

Propuesta: cada miembro guarda un **archivo de enviados** con el contenido de los cambios que hizo en otros equipos, además de su registro en el log.

- Activado por defecto para texto y binarios por debajo del umbral de archivo grande; desactivado para assets y archivos grandes, para no ir contra el objetivo de ahorrar espacio.
- Con tamaño máximo configurable; al llenarse se desaloja lo más antiguo.
- **Ventaja añadida:** es una segunda copia de lo último que cada uno editó. Si el disco del anfitrión falla, los cambios recientes de cada miembro sobreviven en su equipo. No sustituye a una copia de seguridad (`H-03`), pero reduce el daño.

Pendiente de confirmar si esto es lo que se pedía: copia del **contenido**, o solo del **registro** de qué se cambió (que ya existe en 9.5).

---

## 9. Seguridad

### 9.1 Modelo de amenazas

**Nivel de confianza (`D-18`).** Los dispositivos emparejados pertenecen a un núcleo familiar o de alta confianza. Esto relaja la gestión, no la seguridad:

- **Lo que no se relaja:** cifrado y autenticación de todo el tráfico, emparejamiento verificado, permisos comprobados en el anfitrión, validación de rutas, logs firmados y reversibilidad de todo cambio. Un equipo de confianza puede estar infectado o ser robado, y la red de casa incluye dispositivos que no son de confianza (televisores, domótica, invitados).
- **Lo que sí se simplifica:** no hay permisos por carpeta dentro de un espacio, las cuotas y el límite de ritmo vienen desactivados por defecto, y no se defiende contra un miembro que conserva lo que ya descargó.
- El freno de cambios masivos y las entradas protegidas vienen activados, porque protegen de errores y de ransomware, no de personas.

| Amenaza | Defensa |
|---|---|
| Otro dispositivo de la LAN escucha o suplanta | Cifrado y autenticación mutua con claves fijadas (9.2). No hay tráfico en claro salvo el anuncio de descubrimiento. |
| Un miembro legítimo, pero comprometido, intenta dañar | Permisos mínimos por espacio, protecciones (6.7), todo cambio es reversible, validación estricta de rutas. |
| Robo o pérdida de un equipo | Cifrado de disco del sistema operativo, claves en el almacén seguro del sistema, revocación del dispositivo. |
| Manipulación de registros | Logs encadenados por hash y firmados (9.5). |
| Ransomware en un miembro | Freno de cambios masivos y versiones anteriores intactas en el anfitrión. |
| Ransomware en el anfitrión | **No cubierto por la app**: puede cifrar árbol y almacén. Solo lo cubren las copias de seguridad externas (`H-03`). |
| Contenido malicioso subido por un miembro | El anfitrión nunca ejecuta ni interpreta lo recibido. La detección de tipo usa solo los primeros bytes. |

**Fuera del alcance:** un atacante con control de administrador del anfitrión, y un miembro que conserva lo que ya descargó tras ser revocado (`H-11`).

### 9.2 Identidad y emparejamiento

**Identidad (`D-06`).**

- Cada dispositivo genera un par de claves en su primer arranque. Su **ID de dispositivo** es el hash de la clave pública.
- **No hay contraseñas**: nada que adivinar por fuerza bruta desde la red, nada que reutilizar entre equipos y nada que robar de una base de datos.
- La clave privada no se guarda en un archivo. Por orden de preferencia:
  1. **Ligada al hardware** (TPM en Windows, Secure Enclave en Mac e iPhone): la clave no se puede copiar fuera del equipo ni siquiera con acceso de administrador.
  2. Si no hay hardware compatible: almacén seguro del sistema (DPAPI en Windows, Keychain en macOS).
- Los chips de seguridad suelen admitir curvas P-256 y no Ed25519. El algoritmo de firma se elige en la fase 0 según lo que soporte el hardware real; el protocolo lleva un campo de algoritmo para no quedar atado.

**Emparejamiento.** Es el único momento en que dos equipos que no se conocen tienen que fiarse el uno del otro, y por tanto el punto más delicado.

1. En el equipo A se abre el modo de emparejamiento. Solo entonces acepta peticiones, durante unos minutos. Fuera de esa ventana, un equipo ignora cualquier intento.
2. A muestra un **código de un solo uso** (por ejemplo, 8 dígitos).
3. El usuario **teclea ese código en el equipo B**.
4. Los dos equipos ejecutan un intercambio de claves autenticado por contraseña (PAKE: SPAKE2 o CPace). El código nunca viaja por la red y de él sale una clave de sesión que solo comparten si ambos conocen el mismo código.
5. Por ese canal intercambian sus claves públicas y cada uno guarda la del otro.

Por qué así y no comparando un código en dos pantallas:

- **Comparar es fácil de saltarse**: la gente pulsa "sí, coincide" sin mirar. Teclear obliga a que el código pase de verdad de un equipo al otro.
- **Un código corto comparado se puede forzar** si el protocolo no se diseña con cuidado: un atacante intermedio prueba claves hasta que el código coincide. Con PAKE, un atacante tiene un único intento por código; si falla, el emparejamiento se aborta.
- **Límites:** tres intentos fallidos cierran la ventana; el código caduca; un código no se reutiliza.

Tras emparejar:

- Emparejar no da acceso a nada: solo permite que después se concedan permisos sobre espacios concretos.
- **Revocar** un dispositivo corta sus conexiones al momento y lo elimina de todos los espacios.
- **Desbloqueo local para acciones delicadas** (Windows Hello, Touch ID o la contraseña del sistema): emparejar, revocar, cambiar permisos y purgar lo piden. Así un equipo desatendido con la sesión abierta no puede usarse para dar acceso a un tercero.

**Qué queda por validar.** El diseño usa piezas estándar y ya probadas (TLS 1.3 mutuo con claves fijadas, PAKE para el emparejamiento), que es lo más seguro que se puede hacer: no inventar criptografía. Lo que hay que comprobar con código, no sobre el papel:

- Fase 0: qué soporta de verdad el TPM y el Secure Enclave de los equipos, y qué librería PAKE mantenida y auditada existe para Rust.
- Fase 2: pruebas con un intermediario simulado.
- Fase 5: revisión de seguridad del protocolo completo.

### 9.3 Transporte

- **TLS 1.3 con autenticación mutua.** Cada extremo presenta un certificado autofirmado con su clave, y el otro lo acepta solo si el ID coincide con uno emparejado. No hay autoridad certificadora ni contraseñas en la red.
- **Descubrimiento** por mDNS en la LAN. El anuncio solo contiene el ID del dispositivo y el puerto; no revela nombres de espacios ni de archivos. Como alternativa, dirección y puerto introducidos a mano, porque algunas redes bloquean mDNS (`H-16`).
- **Versión de protocolo y capacidades** negociadas al conectar, para que versiones distintas de la app convivan o se rechacen con un mensaje claro.

### 9.4 Permisos

Los permisos se conceden por **espacio y dispositivo**. Solo el propietario del anfitrión los gestiona; un miembro no puede dar acceso a terceros.

| Permiso | Permite |
|---|---|
| `ver` | Recibir el catálogo (nombres, tamaños, fechas) |
| `leer` | Descargar contenido y versiones anteriores |
| `escribir` | Crear y modificar |
| `organizar` | Renombrar y mover |
| `borrar` | Enviar a la papelera |
| `restaurar` | Restaurar de la papelera y volver a versiones anteriores |

No hay permisos por archivo dentro de un espacio, salvo la marca de protegido. Si dos grupos de archivos necesitan accesos distintos, son dos espacios.

### 9.5 Registro de actividad

- **Log del espacio (en el anfitrión):** una entrada por operación aplicada, rechazada o en conflicto, y también por cada **descarga**. Incluye quién (ID de dispositivo), qué, cuándo, resultado y `seq`. Las propuestas conservan la firma de su autor, así que cada cambio remoto es atribuible sin depender de la palabra del anfitrión.
- **Log del dispositivo (en cada equipo):** emparejamientos, conexiones, cambios de permisos y sus propias acciones.
- Cada entrada incluye el hash de la anterior y va firmada por el dispositivo que la escribe. Una herramienta de verificación recorre la cadena y detecta entradas alteradas o eliminadas.
- Los logs contienen nombres de archivo: son datos privados y un miembro solo ve los del espacio si tiene permiso para ello.

### 9.6 Datos en reposo

La app **no cifra por su cuenta** los datos en disco; se apoya en el cifrado de disco del sistema (`D-16`).

- **Requisito:** cifrado de disco del sistema operativo (BitLocker, FileVault) en todos los equipos. La app lo comprueba al arrancar y avisa de forma visible si falta.
- **Por qué no cifrado propio:** el árbol real debe ser legible desde el sistema, así que la versión actual de cada archivo está en claro justo al lado. Cifrar solo el historial y la caché protegería una parte de lo mismo que queda expuesto en la otra, a cambio de gestionar claves y de poder perder datos si se pierden.
- **Lo que sí hace la app:**
  - Las claves privadas viven en el almacén seguro del sistema, nunca en archivos.
  - La carpeta de datos de la app (historial, caché, cambios pendientes, bases de datos) tiene permisos restringidos al usuario que la ejecuta.
  - Todo lo que sale por la red va cifrado siempre (9.3).
- **Qué cubre y qué no:** el cifrado de disco protege del robo o la pérdida del equipo apagado. No protege de un programa malicioso que se ejecute con la sesión abierta; frente a eso no hay cifrado en reposo que valga, y las defensas son las de 6.7 y las copias externas.
- Los espacios cifrados desde la app, para datos especialmente sensibles, quedan como posible mejora (sección 15).

### 9.7 Validación de rutas y nombres

Toda ruta recibida se valida en el anfitrión antes de tocar el disco (INV-05):

- Sin `..`, sin rutas absolutas, sin letras de unidad, sin separadores mezclados.
- La ruta final, ya resuelta, debe quedar dentro de la raíz del espacio. No se atraviesan enlaces simbólicos ni uniones.
- Nombres normalizados a Unicode NFC. Unicidad sin distinguir mayúsculas (INV-11).
- **Conjunto portable de nombres** (`D-14`). Cada sistema tiene reglas distintas para nombrar archivos:
  - Un Mac permite `informe: versión final?.txt`; Windows no puede crear ese archivo.
  - En Windows, `Foto.jpg` y `foto.jpg` son el mismo archivo; en otros sistemas pueden ser dos.

  Para que cualquier archivo se pueda descargar en cualquier equipo, Atmosphere solo admite nombres válidos en todos. Si un nombre no lo es, no se rechaza el archivo sin más: se propone un nombre corregido. En concreto, se rechazan los caracteres prohibidos en Windows (`< > : " / \ | ? *`), los nombres reservados (`CON`, `NUL`, `COM1`…), los nombres terminados en punto o espacio y las rutas que superen la longitud máxima.

---

## 10. Modelo de datos (borrador)

**`space.sqlite` — una por espacio, en el anfitrión**

```
space        (space_id, name, root_path, epoch, seq, host_device_id, created_at)
members      (device_id, permissions, quota_bytes, added_at, revoked_at)
entries      (file_id, parent_id, name, name_key, kind, category, current_version_id,
              protected, deleted, changed_seq)
versions     (version_id, file_id, version_no, content_hash, hash_algo, size, mime,
              seq, author_device_id, origin, lines_added, lines_removed, created_at)
manifests    (content_hash, position, chunk_hash, offset, length)   -- bloques de cada contenido, en orden
chunks       (chunk_hash, size, stored_size, refcount, stored_at)
applied_ops  (op_id, result, seq, applied_at)
approvals    (op_id, reason, state, decided_at)
intents      (intent_id, op_id, step, payload)              -- diario para recuperación
member_state (device_id, acked_seq, last_seen_at)
log          (id, ts, device_id, action, target, result, seq, prev_hash, entry_hash, signature)
```

- `name_key` es el nombre normalizado (NFC y sin mayúsculas) con índice único por carpeta entre las entradas no borradas (INV-11).
- `origin` distingue `interfaz`, `disco`, `miembro` y `restauración`.
- `hash_algo` permite cambiar de algoritmo de hash en el futuro sin romper el historial.

**`device.sqlite` — una por dispositivo**

```
identity       (device_id, public_key, name)                 -- la clave privada va al almacén del SO
peers          (device_id, public_key, name, paired_at, revoked_at, last_address)
remote_spaces  (space_id, host_device_id, epoch, last_seq, permissions)
remote_entries (space_id, file_id, parent_id, name, kind, category, version_id,
                content_hash, size, protected, deleted, changed_seq)
cache          (space_id, file_id, content_hash, local_path, pinned, last_used_at)
outbox         (op_id, space_id, type, file_id, base_version, content_hash,
                depends_on, state, reason, created_at, signature)
log            (id, ts, action, target, result, prev_hash, entry_hash, signature)
```

---

## 11. Tecnología

El requisito de Windows, macOS e iPhone con un solo núcleo condiciona la elección.

| Pieza | Propuesta | Qué aporta |
|---|---|---|
| Núcleo | **Rust** | Seguridad de memoria en un programa que acepta conexiones de red; un mismo núcleo compilado para Windows, macOS e iOS; sin entorno de ejecución que instalar. |
| Interfaz | **Tauri 2** con interfaz web | Una interfaz para escritorio y móvil; instaladores pequeños. |
| Base de datos | **SQLite** en modo WAL | Sin servidor, transaccional, un archivo por espacio. |
| Transporte | TLS 1.3 mutuo (`rustls`), sobre TCP o QUIC | Cifrado y autenticación con claves fijadas. |
| Hash | **BLAKE3** | Muy rápido en archivos grandes y verificable por bloques. |
| Almacén de versiones | Troceado **FastCDC** y compresión **zstd** | Guardar solo lo que cambia entre versiones, sin cadenas de parches. |
| Vigilancia de carpetas | `notify` | Avisos de cambios en Windows y macOS. |
| Descubrimiento | mDNS (`mdns-sd`) | Encontrar equipos en la LAN sin configuración. |
| Diferencias | `similar` en el núcleo; visor lado a lado en la interfaz | Diff de texto línea a línea. |
| Tipo de archivo | `infer` | Detección por contenido, no por extensión. |

**Alternativa:** Go con Wails. Curva de aprendizaje más suave y Syncthing como referencia en el mismo lenguaje, pero el camino a iOS es peor (interfaz aparte en Swift).

El lenguaje está decidido: Rust con Tauri 2 (`D-10`). Go con Wails queda como alternativa solo si la fase 0 descubre un bloqueo. Las versiones concretas de cada librería y su soporte real en cada plataforma se verifican en la fase 0, antes de comprometerse.

**Estructura del código (independiente del lenguaje):**

```
core/        motor del anfitrión: cola de operaciones, catálogo, almacén, reconciliador
sync/        sincronización de estado, bandeja de salida, transferencias
net/         identidad, emparejamiento, transporte, descubrimiento
platform/    lo específico de cada sistema: almacén de claves, vigilancia, rutas
app/         interfaz
daemon/      ejecución sin interfaz (para el nodo 24/7)
```

El núcleo no depende de la interfaz ni de la red: se puede probar entero con dispositivos simulados en memoria.

---

## 12. Análisis de lo hablado: fallos, vacíos y ambigüedades

### Cambios de rumbo que dejan obsoleto lo anterior

| ID | Hallazgo | Resolución |
|---|---|---|
| H-01 | **La propuesta de la conversación anterior ya no vale.** Describía replicación tipo Syncthing: cada PC con copia completa, vectores de versión, modos "solo enviar / solo recibir". El requisito real es el contrario: una sola copia y acceso bajo demanda. | Sustituida por el modelo de anfitrión único (P1). Los vectores de versión desaparecen: con una sola autoridad basta `seq` y `base_version`. Los modos enviar/recibir se sustituyen por permisos (9.4). |
| H-02 | **El primer diseño (servidor central, API web, usuarios y contraseñas, Docker) también queda obsoleto.** Sobrevive solo el motor de versionado. | Las contraseñas se sustituyen por identidad de dispositivo. No hay servidor ni web. |
| H-04 | **"Sincronizar estado" se había explicado para un modelo que ya no aplica.** Además, dije que no hacía falta ninguna cola, y con un anfitrión único sí hace falta una. | Sección 7: el estado se sincroniza del anfitrión al miembro (sin cola), y los cambios del miembro viajan como propuestas en una bandeja de salida pequeña, idempotente y firmada. |

### Consecuencias del modelo que hay que aceptar a sabiendas

| ID | Hallazgo | Resolución |
|---|---|---|
| H-03 | **Una sola copia significa cero redundancia.** Si el disco del anfitrión falla, se pierden los archivos y todo su historial. El versionado no protege de esto. | Fuera del alcance de la app por ahora; se documenta como requisito operativo hacer copias externas. El rol de espejo (pendiente) lo resolvería dentro de la app. |
| H-05 | **Disponibilidad.** Con el anfitrión apagado, nadie accede a sus archivos. "Pendiente" no arregla las lecturas, solo las escrituras. | Fijar archivos sin conexión (8.2). A futuro, nodo 24/7 como anfitrión o espejo. |
| H-06 | **Un cambio pendiente es frágil.** Mientras el anfitrión no lo recibe, el cambio existe solo en el miembro que lo hizo. | Estado visible "aún no entregado"; el contenido pendiente nunca se desaloja de la caché. |
| H-07 | **Para modificar sin conexión hace falta tener el archivo.** Un miembro solo puede editar con el anfitrión apagado lo que ya tenía descargado, y esa copia puede estar anticuada. | `base_version` detecta el caso y lo trata como conflicto (7.4). |
| H-11 | **Revocar no recupera lo ya descargado.** Un dispositivo revocado conserva su caché. | Limitación inherente; se documenta. El log de descargas permite saber qué tenía. |

### Vacíos de lógica

| ID | Hallazgo | Resolución |
|---|---|---|
| H-08 | **"Tener en cuenta el renombrado solo en imágenes y archivos pesados" no es necesario como excepción.** Con `file_id` y una operación explícita de renombrar, el historial sobrevive a un renombrado en cualquier tipo. La detección por hash solo hace falta para cambios hechos fuera de la app, y ahí falla si además cambió el contenido. | Renombrado uniforme para todas las categorías (6.3, 6.5). |
| H-09 | **Qué ocurre si un asset sí cambia de contenido** quedó sin responder. | Resuelto: se pregunta al subir, sustituir o conservar ambas (6.9). |
| H-10 | **"Perfil" era ambiguo**: persona, equipo o carpeta. | El concepto desaparece. Hay dispositivos y espacios. El nivel de confianza entre dispositivos queda fijado en `D-18`. |
| H-12 | **El borrado remoto no tenía dueño.** ¿Quién decide si un borrado de PC2 se aplica en PC1? | El anfitrión, según permisos y protecciones (6.6, 6.7). El miembro propone. |
| H-13 | **Borrado frente a modificación simultáneos** no estaba definido. | La modificación gana; nunca se borra algo que cambió sin que el autor del borrado lo viera (7.4). |
| H-14 | **Archivos en uso en Windows.** Un archivo abierto en Word no se puede sustituir ni mover. | Reintento y estado "bloqueado por archivo en uso" (6.4). |
| H-15 | **Disco y base de datos pueden desalinearse** por un apagado a mitad de operación. | Diario de intenciones y recuperación al arrancar (6.4). |
| H-17 | **Catálogo restaurado desde una copia.** Los miembros quedarían por delante del anfitrión y perderían cambios en silencio. | Época (7.2). |
| H-18 | **Aprobaciones con el propietario ausente.** Un borrado protegido puede quedar en espera indefinidamente. | Estado propio "pendiente de aprobación", sin caducidad por ahora; el miembro puede retirarlo. |
| H-19 | **Espacios anidados o solapados.** Compartir `F:\Docs` con PC2 y `F:\Docs\Privado` solo con PC3 crea dos autoridades sobre los mismos archivos. | Prohibido (INV-12). |
| H-20 | **Nombres entre sistemas.** Un nombre válido en macOS puede ser inválido en Windows, y dos nombres distintos en un sistema pueden ser el mismo en otro. | Conjunto portable y unicidad normalizada (9.7). |
| H-21 | **Llenado del disco del anfitrión** por un miembro, por error o mala fe. | Cuotas y límite de ritmo (6.7). Si el disco se llena, la propuesta se rechaza y se queda en la bandeja del miembro. |
| H-22 | **Retención infinita con papelera y conflictos** hace crecer el almacén sin límite ni aviso. A esto se suma la copia de la versión actual de texto y binarios (`D-21`). | Medir y mostrar el espacio usado por espacio desde la fase 1; la política de retención queda para cuando haga falta (`D-12`). |
| H-27 | **Fallo de la v0.1: los cambios hechos en disco no se podían versionar.** El almacén solo recibía una versión cuando la app la sustituía. Si el cambio lo hacía un editor directamente, el contenido anterior ya estaba sobrescrito y no había de dónde sacarlo. | El almacén guarda también la versión actual de texto y binarios (6.1, `D-21`). Para assets se acepta la pérdida y se documenta (6.5). |
| H-28 | **"Preguntar al subir" no siempre es posible**: el anfitrión puede estar apagado, o el cambio puede venir del disco, donde no hay nadie a quien preguntar. | La respuesta viaja en la propuesta; si la situación cambió, se conservan ambas; los cambios en disco se registran sin preguntar (6.9). |
| H-29 | **El emparejamiento por comparación de códigos era más débil de lo que parecía**: se confirma sin mirar, y un código corto se puede forzar si el protocolo no lo impide. | Código tecleado e intercambio PAKE, con ventana de emparejamiento e intentos limitados (9.2). |
| H-30 | **La copia anticipada duplicaba cualquier documento, también uno de 1 GB.** | Umbral de archivo grande (6.1). Queda documentado que cada versión conservada ocupa su tamaño completo. |
| H-31 | **Un equipo con la sesión abierta y desatendido** podía emparejar o dar permisos a un tercero. | Desbloqueo local para acciones delicadas (9.2). |
| H-32 | **Cada versión se guardaba como archivo completo**, así que el historial crecía con el tamaño del archivo y no con el tamaño del cambio. | Almacén por bloques deduplicados y comprimidos (6.1.1). Límite conocido: formatos ya comprimidos. |
| H-23 | **Pérdida de la identidad de un dispositivo** (reinstalación). El equipo vuelve con un ID nuevo; si era anfitrión, sus miembros ya no lo reconocen. | Copia de recuperación exportable (identidad y catálogos), en la fase de endurecimiento. |

### Riesgos técnicos

| ID | Hallazgo | Resolución |
|---|---|---|
| H-16 | **mDNS y cortafuegos.** Redes con aislamiento de clientes, perfil de red "pública" en Windows o cortafuegos corporativos impiden el descubrimiento. | Conexión manual por dirección y diagnóstico de red en la app. |
| H-24 | **iPhone no puede ser un par completo**: iOS limita la ejecución en segundo plano. | En este modelo encaja bien: el iPhone es solo miembro, sincroniza el catálogo al abrir y entrega pendientes entonces. Nunca anfitrión. |
| H-25 | **Vigilar carpetas no es fiable al 100 %**: avisos perdidos, guardados en varios pasos, escrituras a medias. | Escaneo periódico, ventana de estabilidad y reglas de 6.5. |
| H-26 | **Protocolo y esquema evolucionarán.** Equipos con versiones distintas de la app deben entenderse o rechazarse limpiamente. | Negociación de versión y migraciones de esquema desde la primera versión. |

---

## 13. Registro de decisiones

| ID | Decisión | Estado |
|---|---|---|
| D-01 | El contenido vive en un único anfitrión por espacio; no se replica. | Decidido |
| D-02 | El árbol actual es legible en el disco del anfitrión; el historial va en un almacén por hash. | Decidido |
| D-03 | La identidad de un archivo es un `file_id`; el hash identifica contenidos. | Decidido |
| D-04 | El anfitrión es la única autoridad; los miembros proponen. | Decidido |
| D-05 | Sincronización de estado por `seq` y `epoch` para el catálogo; bandeja de salida para propuestas. | Decidido (mecanismo detallado: propuesto) |
| D-06 | Identidad por dispositivo con claves, ligadas al hardware donde se pueda; emparejamiento con código tecleado y PAKE; sin contraseñas (9.2). | Decidido (algoritmo de firma y librería PAKE: fase 0) |
| D-07 | Borrar envía a la papelera; restaurar y revertir crean operaciones nuevas. | Decidido |
| D-08 | Protecciones: entradas protegidas, freno de cambios masivos, cuotas. | Decidido (umbrales: abierto) |
| D-09 | Modo P2P primero; nodo 24/7 visible como opción pendiente, con la arquitectura preparada. | Decidido |
| D-10 | Lenguaje y framework: Rust con Tauri 2. | Decidido (soporte real de iOS a comprobar en la fase 0) |
| D-11 | El almacén está en el mismo volumen que la raíz del espacio. | Decidido |
| D-12 | Retención: se conserva todo; sin purga automática. | Decidido (revisable si crece) |
| D-13 | Assets sin versionado de contenido. Ante una colisión se pregunta al subir: sustituir (el anterior va a la papelera) o conservar ambas (6.9). | Decidido |
| D-14 | Nombres restringidos a un conjunto portable entre Windows y macOS. | Decidido |
| D-15 | Bloqueo voluntario ("lo estoy editando") para binarios. | Descartado por ahora — posible mejora |
| D-16 | Datos en reposo: cifrado de disco del sistema como requisito comprobado; sin cifrado propio de la app (9.6). | Decidido |
| D-17 | El nodo 24/7 ve los archivos en claro, condicionado a las medidas de 5.2. Nodo ciego: posible mejora. | Decidido (medidas de 5.2: a validar antes de la fase 6) |
| D-18 | Uso doméstico: los dispositivos son de un núcleo familiar o de alta confianza, normalmente un solo usuario. La seguridad técnica no se relaja (9.1). | Decidido |
| D-19 | Conflicto de `put_version`: copia en conflicto junto al original. | Decidido |
| D-20 | Edición remota mediante carpeta de trabajo primero; integración con el sistema operativo después (8.3). | Decidido |
| D-21 | El almacén guarda también la versión actual de texto y binarios, para poder versionar cambios hechos en disco. Clonado sin coste donde el sistema de archivos lo permita. Solo por debajo del umbral de archivo grande. | Decidido (valor del umbral: propuesto 50 MB) |
| D-22 | Un asset, o un archivo por encima del umbral de archivo grande, sobrescrito o borrado directamente en el disco del anfitrión no es recuperable desde Atmosphere. | Decidido |
| D-24 | Las versiones se guardan como bloques deduplicados y comprimidos, no como archivos completos (6.1.1). | Decidido (parámetros de troceado: fase 0) |
| D-23 | Cada miembro conserva una copia local del contenido de los cambios que hace en otros equipos (8.4). | **Propuesto** — pendiente de confirmar la interpretación |

---

## 14. Supuestos

| ID | Supuesto | Si es falso |
|---|---|---|
| S-01 | Cada espacio tiene un único anfitrión y no se quiere que dos equipos alojen el mismo espacio a la vez. | Volvería la replicación y con ella los vectores de versión. |
| S-02 | Los archivos del anfitrión se pueden modificar directamente desde su sistema, fuera de la app. **Confirmado por ahora.** | Sin reconciliador el diseño se simplifica, pero el árbol tendría que ser de solo lectura. |
| S-03 | La red es una LAN doméstica o de oficina pequeña: pocos dispositivos, pocos espacios. | Con decenas de miembros habría que revisar el empuje de cambios y los límites. |
| S-04 | Los espacios tienen hasta cientos de miles de entradas, no decenas de millones. | Habría que paginar y particionar el catálogo de otra forma. |
| S-05 | Un miembro puede ver todos los nombres de un espacio al que tiene acceso. | Harían falta permisos por carpeta dentro de un espacio. |
| S-06 | La primera fase, "sin conectar" en Windows, es un anfitrión que versiona sus propias carpetas. | Habría que redefinir qué entrega la fase 1. |

---

## 15. Posibles mejoras

Ideas valoradas y dejadas fuera a propósito. No forman parte de ninguna fase.

| Mejora | Qué aportaría | Por qué no ahora |
|---|---|---|
| **Aviso "lo estoy editando"** (`D-15`) | Evitar conflictos en documentos que no se pueden fusionar. | Con un solo usuario habitual, los conflictos serán raros y ya se resuelven sin pérdida. |
| **Espacios cifrados desde la app** (`D-16`) | Proteger datos muy sensibles aunque el equipo esté encendido y con la sesión abierta. | Obliga a renunciar al árbol legible en ese espacio y a gestionar claves. |
| **Nodo ciego** (`D-17`) | Que un nodo comprometido o robado no exponga contenido. | Mismo coste que la anterior, y el modo nodo aún no existe. |
| **Transferir solo los bloques modificados** | Subidas y descargas más rápidas de archivos grandes que cambian poco. | Con el almacén por bloques (`D-24`) queda casi hecho: basta pedir los bloques que faltan. Se activa en la fase 5 si las medidas lo justifican. |
| **Política de retención** (`D-12`) | Limitar el crecimiento del historial. | Se decidió conservar todo hasta que el espacio sea un problema. |
| **Trocear Office por dentro** | Que las versiones de `.docx` y `.xlsx` también ocupen solo lo que cambia, descomprimiéndolos antes de trocearlos. | Hay que reconstruir el archivo idéntico byte a byte, y eso es delicado. Solo si se versionan muchos documentos de Office grandes. |
| **Miniaturas generadas por el anfitrión** | Ver fotos de otro equipo sin descargarlas enteras. | Comodidad, no núcleo. |

---

## 16. Historial del documento

| Versión | Fecha | Cambios |
|---|---|---|
| 0.1 | 2026-11-14 | Primera versión, a partir de la conversación de diseño. |
| 0.2 | 2026-11-14 | Decididos D-10 (Rust con Tauri 2), D-13 (assets: preguntar al subir) y D-18 (confianza doméstica). Corregido H-27: el almacén guarda la versión actual de texto y binarios. Nuevos: sección 6.9, D-21, D-22, H-28. |
| 0.3 | 2026-11-14 | D-15 descartado (posible mejora). D-16 decidido: cifrado de disco del sistema, sin cifrado propio. D-17 decidido: el nodo ve en claro, con el análisis de riesgos de la nueva sección 5.2. Nueva sección 15, posibles mejoras. |
| 0.4 | 2026-11-14 | Decididos D-04, D-06, D-11, D-13, D-14, D-19, D-20, D-21 y D-22. Emparejamiento rediseñado: código tecleado y PAKE, claves ligadas al hardware, desbloqueo local (9.2). Umbral de archivo grande (6.1). Sección 8.3 reescrita. Nuevos: 8.4 y D-23 (propuesto), H-29, H-30, H-31. |
| 0.5 | 2026-11-14 | Las versiones dejan de guardarse como archivos completos: almacén por bloques deduplicados y comprimidos (6.1.1, D-24, H-32). |
