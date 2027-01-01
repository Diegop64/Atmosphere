# Atmosphere — El porqué de cada decisión

| | |
|---|---|
| **Para qué sirve** | Explicar por qué se tomó cada decisión de arquitectura: qué problema resolvía, qué alternativas había y qué se paga por ella. |
| **Corresponde a** | [ARQUITECTURA.md](ARQUITECTURA.md) v0.11 |
| **Documentos hermanos** | [GUIA-CONCEPTOS.md](GUIA-CONCEPTOS.md) (ejemplos) · [FASES-DESARROLLO.md](FASES-DESARROLLO.md) |
| **Fecha** | 2026-12-11 |

**Cómo leerlo.** La parte 1 cuenta cómo cambió el diseño, porque varias decisiones solo se entienden sabiendo de dónde venían. Las partes 2 a 7 recorren las decisiones por temas, en el orden en que una depende de otra. Cada una tiene la misma ficha:

- **Problema**: qué había que resolver.
- **Opciones**: qué se pudo hacer.
- **Elegido y por qué**.
- **Lo que cuesta**: toda decisión renuncia a algo.
- **Revisar si**: qué tendría que cambiar para reabrirla.

Los identificadores `D-xx` son los del registro de decisiones de la arquitectura (sección 13). Al final hay un índice.

---

## Parte 1 — Cómo llegó el diseño hasta aquí

El diseño dio tres giros. Cada uno invalidó parte del anterior.

### Giro 1: de servidor central a equipos iguales

**Punto de partida.** Un servidor en la red local con una aplicación web, una base de datos, usuarios con contraseña y los archivos guardados por hash. Era lo natural para la primera descripción: "una aplicación con base de datos que recibe archivos y guarda sus versiones".

**Qué lo cambió.** Dos aclaraciones: los archivos deben verse en el disco como carpetas normales, y no hay un servidor sino varios ordenadores que se comparten carpetas entre sí.

**Qué se descartó y por qué:**

| Descartado | Motivo |
|---|---|
| Servidor central con API web | No hay un equipo que sea "el servidor". Cada PC ofrece sus carpetas. |
| Usuarios con contraseña (Argon2, sesiones, 2FA) | No hay personas iniciando sesión en un servicio; hay equipos que se reconocen. Ver D-06. |
| PostgreSQL | Estaba pensado para muchos usuarios a la vez. Aquí cada equipo gestiona sus propios datos. |
| Docker, proxy inverso, autoridad certificadora propia | Infraestructura de servidor que ya no existe. |
| Archivos guardados solo por hash, ilegibles en disco | Se pidió ver el árbol real de carpetas. Ver D-02. |

**Qué sobrevivió:** identificar el archivo por su identidad y no por su checksum (D-03), el checksum para detectar cambios, restaurar sin borrar historial (D-07) y calcular los diffs al momento.

### Giro 2: de replicar a compartir espacio

**Punto de partida.** Sincronización al estilo Syncthing: cada equipo con copia completa de las carpetas compartidas, vectores de versión para ordenar cambios, modos "solo enviar" y "solo recibir".

**Qué lo cambió.** La aclaración de que tener acceso a un archivo no significa tener una copia: el objetivo es compartir espacio de almacenamiento.

**Qué se descartó y por qué:**

| Descartado | Motivo |
|---|---|
| Copia completa en cada equipo | Contradice el objetivo. Ver D-01. |
| Vectores de versión | Sirven para ordenar cambios cuando varios equipos pueden modificar su propia copia. Con una sola copia y un solo equipo que decide, basta un contador. Ver D-04. |
| Modos enviar / recibir | Describían la dirección de la réplica. Se sustituyen por permisos. |
| "No hace falta ninguna cola" | Era cierto replicando estado en ambos sentidos. Con un equipo que manda, los cambios de los demás tienen que esperar en algún sitio. Ver D-05. |

**Qué sobrevivió:** la identidad por dispositivo, el canal cifrado, sincronizar estado en vez de pasos, la papelera y las protecciones.

### Giro 3: correcciones al revisar

Tres fallos encontrados al contrastar el diseño con las respuestas:

- El historial no podía versionar cambios hechos en el Explorador (corregido en D-21).
- El emparejamiento comparando códigos era más débil de lo que parecía (corregido en D-06).
- Cada versión se guardaba como archivo completo (corregido en D-24).

---

## Parte 2 — Dónde viven los archivos

### D-01 — El contenido vive en un único equipo por carpeta · Decidido

**Problema.** Varios equipos necesitan acceder a los mismos archivos.

**Opciones.**
1. Replicar: cada equipo guarda su copia.
2. Una sola copia en un equipo (el anfitrión); los demás acceden bajo demanda.

**Elegido y por qué.** La opción 2, porque el objetivo declarado es compartir espacio de almacenamiento. Replicar multiplica el espacio por el número de equipos.

Tiene además un efecto que simplifica todo lo demás: con una sola copia hay un solo sitio donde se decide qué es lo actual. La mayoría de los problemas difíciles de la sincronización (dos copias que divergen, archivos borrados que reaparecen) dejan de existir.

**Lo que cuesta.**
- Con el anfitrión apagado, nadie accede a sus archivos salvo a lo que ya tuviera descargado.
- No hay redundancia: si el disco del anfitrión falla, se pierde todo. Hace falta copia de seguridad externa.

**Revisar si** la disponibilidad pasa a importar más que el espacio. La salida prevista no es replicar en todos los equipos, sino añadir un nodo siempre encendido (D-09).

### D-02 — Árbol legible en disco e historial aparte · Decidido

**Problema.** Dónde y cómo se guardan los archivos en el anfitrión.

**Opciones.**
1. Todo por hash en una carpeta interna, como hace Git por dentro. Solo la app sabe leerlo.
2. El árbol real de carpetas, y las versiones antiguas como `informe_v3.md` al lado.
3. El árbol real para lo actual, y el historial en una zona interna aparte.

**Elegido y por qué.** La opción 3. Se pidió expresamente que los archivos estén "físicamente en el PC" como en una carpeta normal: se pueden abrir sin la app, y si Atmosphere desaparece, los archivos siguen ahí. La opción 2 se descartó porque las versiones antiguas ensucian las carpetas y se descolocan al renombrar o mover.

**Lo que cuesta.**
- Las rutas que envían otros equipos acaban en el disco, así que hay que validarlas con mucho cuidado (alguien podría enviar `..\..\Windows\...`).
- Cualquier programa puede modificar los archivos sin que la app lo sepa, lo que obliga a vigilar la carpeta y complica el versionado (D-21).
- La app no puede cifrar esos archivos (D-16).

**Revisar si** se acepta que los archivos solo se puedan tocar a través de la app. Simplificaría mucho, pero dejaría de ser "una carpeta normal".

### D-03 — El archivo se identifica por un identificador propio, no por su ruta ni su checksum · Decidido

**Problema.** Cómo sabe el sistema que dos subidas son "el mismo archivo" para encadenar su historial.

**Opciones.**
1. Por checksum.
2. Por ruta.
3. Por un identificador interno que se asigna al crear el archivo.

**Elegido y por qué.** La opción 3.
- El checksum no sirve: cambia en cuanto cambia el contenido, así que una versión nueva nunca coincidiría con la anterior. Y dos archivos distintos con el mismo contenido se confundirían.
- La ruta funciona hasta que se renombra o se mueve el archivo; entonces se pierde el historial.
- Con un identificador propio, el archivo puede cambiar de nombre, de carpeta y de contenido y seguir siendo el mismo.

El checksum se queda con lo que sí hace bien: detectar si hubo cambios, comprobar que una transferencia llegó entera y no guardar dos veces lo mismo.

**Lo que cuesta.** Cuando el cambio se hace fuera de la app (en el Explorador), no hay identificador que seguir y hay que deducir qué pasó. Si un archivo se renombra y se modifica a la vez fuera de la app, se pierde el vínculo y aparece como un borrado y un alta.

### D-11 — El historial está en el mismo disco que la carpeta · Decidido

**Problema.** Dónde poner la zona interna de historial y papelera.

**Opciones.** En la carpeta de datos de la app (normalmente en `C:`) o en el mismo volumen que la carpeta compartida.

**Elegido y por qué.** En el mismo volumen. Mover un archivo dentro de un mismo disco es instantáneo y no puede quedar a medias; entre discos distintos es una copia lenta que sí puede interrumpirse. Enviar un vídeo de 4 GB a la papelera debe ser inmediato.

**Lo que cuesta.** El historial ocupa espacio en el mismo disco que los datos, y comparte su suerte: si ese disco falla, se pierden ambos.

---

## Parte 3 — Cómo se guardan las versiones

### D-07 — Borrar manda a la papelera; restaurar no reescribe el pasado · Decidido

**Problema.** Qué significa borrar, y qué significa volver a una versión anterior.

**Opciones.**
1. Borrar destruye; volver atrás elimina las versiones posteriores.
2. Borrar marca como borrado y conserva; volver atrás crea una versión nueva con el contenido antiguo.

**Elegido y por qué.** La opción 2. El principio es que ninguna acción normal destruye contenido. Si "restaurar la versión 3" borrase la 4 y la 5, un error al restaurar sería irreversible. Creando una versión 6 con el contenido de la 3, siempre se puede deshacer. Es lo que hace `git revert`.

**Lo que cuesta.** El espacio no se libera al borrar. Destruir de verdad es una acción aparte ("purgar") reservada al dueño del equipo anfitrión.

### D-12 — Se conservan todas las versiones · Decidido; limitado para documentos por D-59

> **Revisado el 2026-11-16 (D-59):** se conservan todas las versiones de los archivos de texto; de los documentos (categoría binario), las 10 últimas, número modificable.

**Problema.** Cuánto historial guardar.

**Opciones.** Todo; las últimas N versiones; por antigüedad (todo 30 días, luego una por semana).

**Elegido y por qué.** Todo, por decisión expresa: es lo más simple y no obliga a decidir ahora una política que no se sabe si hará falta.

**Lo que cuesta.** El historial solo crece. Por eso la app muestra desde la primera fase cuánto ocupa cada carpeta: para que el problema se vea venir.

**Revisar si** el espacio empieza a apretar. El diseño no impide añadir una política después.

### D-24 — Las versiones se guardan como bloques compartidos, no como archivos completos · Decidido

**Problema.** Guardar una copia entera por versión hace que el historial crezca con el tamaño del archivo, no con el tamaño del cambio.

**Opciones.**
1. Copias completas.
2. Parches encadenados entre versiones consecutivas.
3. Trocear el contenido en bloques y guardar cada bloque una sola vez.

**Elegido y por qué.** La opción 3.
- Frente a las copias completas, solo se guarda lo que cambió.
- Frente a los parches, cada versión se reconstruye sola leyendo sus bloques. Con parches, un parche dañado inutiliza todas las versiones que dependen de él, y recuperar una versión antigua obliga a aplicar toda la cadena.
- Los cortes entre bloques los decide el contenido y no la posición, para que insertar algo al principio no descoloque todos los demás.

**Lo que cuesta.**
- Es más complejo que copiar archivos.
- En formatos ya comprimidos (Office, PDF, zip) casi no ahorra: un cambio pequeño altera casi todo el archivo. Le pasa igual a Git.

**Revisar si** se versionan muchos documentos de Office grandes: existe una mejora posible (trocearlos por dentro), anotada en la sección 15 de la arquitectura.

Explicación detallada con ejemplos: GUIA-CONCEPTOS.md, apartado 2.

### D-21 — El historial guarda también la versión actual, por debajo de 50 MB · Corregido por D-58

> **Corregido el 2026-11-16 (D-58):** la copia anticipada se limita a los archivos de **texto**. Para los documentos (Office, PDF y demás binarios) duplicaba el espacio, lo contrario del objetivo del proyecto. Lo que sigue se conserva como historia de la decisión.

**Problema.** Si alguien modifica un archivo directamente en el Explorador, el programa sobrescribe el contenido antes de que Atmosphere se entere. La versión anterior ya no existe en ningún sitio y no se puede archivar.

**Opciones.**
1. Prohibir los cambios fuera de la app.
2. Aceptar que los cambios hechos fuera no se versionan.
3. Guardar por adelantado una copia de la versión actual.
4. Lo mismo, pero solo para archivos por debajo de cierto tamaño.

**Elegido y por qué.** La opción 4.
- La 1 contradice D-02.
- La 2 deja sin versionar justo el uso más natural: abrir un documento y guardarlo.
- La 3 funciona, pero un documento de 1 GB ocuparía 2 GB.
- La 4 protege lo habitual (textos, documentos, código) sin castigar los archivos enormes.

Es lo mismo que hace Git: cada archivo está en la carpeta de trabajo y, además, comprimido dentro de `.git`.

**Lo que cuesta.** Una copia comprimida de cada archivo de texto o documento. Y una regla que hay que recordar: por encima del umbral, solo están protegidos los cambios hechos a través de Atmosphere.

**Revisar si** el umbral de 50 MB resulta corto o largo en el uso real. Es configurable por carpeta.

### D-13 — Las fotos y archivos pesados no se versionan; si chocan, se pregunta · Decidido

**Problema.** Qué hacer cuando llega una foto con el nombre de otra que ya existe pero con contenido distinto.

**Opciones.**
1. Tratarla como una versión nueva de la misma foto.
2. Sustituir sin más.
3. Preguntar.

**Elegido y por qué.** La opción 3, por una observación sobre el uso real: una foto que "cambia" casi nunca es una edición. Suele ser otra foto distinta con el mismo nombre (`IMG_0001.jpg` de dos cámaras), o la misma foto con otro nombre. Versionarla mezclaría en un mismo historial dos fotos que no tienen nada que ver, y sustituirla en silencio puede hacer desaparecer una foto.

Detalles que se decidieron con ella:
- "Sustituir" manda la anterior a la papelera, por coherencia con D-07.
- La respuesta viaja con la subida, para que funcione aunque el equipo de destino esté apagado.
- Si al llegar la subida la situación ya no es la que vio el usuario, se conservan las dos.

**Lo que cuesta.** Una pregunta más al subir. Para subidas de muchos archivos hay "aplicar a todos".

### D-22 — Un asset o archivo grande sobrescrito en el Explorador no es recuperable · Decidido

**Problema.** Consecuencia directa de D-13 y D-21: de esos archivos no hay copia anticipada.

**Elegido y por qué.** Aceptarlo y dejarlo por escrito. La alternativa es duplicar las fotos y los vídeos, que es justo lo que más espacio ocupa y lo que el proyecto quiere evitar.

**Lo que cuesta.** Es la única excepción a "nada se destruye". Queda el registro de que ocurrió, pero no el contenido.

---

## Parte 4 — Cómo se coordinan los equipos

### D-04 — El anfitrión es la única autoridad; los demás proponen · Decidido

**Problema.** Quién decide el resultado cuando varios equipos quieren cambiar la misma carpeta.

**Opciones.**
1. Cualquiera aplica cambios y luego se reconcilian.
2. Solo el equipo que tiene los archivos aplica cambios; los demás se los piden.

**Elegido y por qué.** La opción 2. Como los archivos están en un solo equipo (D-01), es el único que puede cambiarlos de verdad. Hacerlo además la única autoridad trae tres ventajas:

- **Orden sin ambigüedad.** Un solo contador numera los cambios. No hace falta que los relojes de los equipos coincidan.
- **Conflictos fáciles de detectar.** Una pregunta: "¿la versión sobre la que trabajaste sigue siendo la actual?".
- **Seguridad en un solo punto.** Los permisos se comprueban donde están los datos. Da igual lo que haga el programa de otro equipo, aunque esté manipulado.

**Lo que cuesta.** Los cambios de los demás no son definitivos hasta que el anfitrión los acepta, y si está apagado tienen que esperar (D-05).

### D-05 — Se sincroniza el estado con un contador; los cambios de los miembros esperan en una bandeja de salida · Decidido

**Problema.** Cómo se pone al día un equipo que ha estado apagado, y dónde esperan sus cambios si el anfitrión no está.

**Opciones para ponerse al día.**
1. Guardar para cada equipo la lista de operaciones que se perdió y reproducirla.
2. Numerar los cambios y que cada equipo pida "todo lo posterior a mi número", recibiendo el estado final.

**Elegido y por qué.** La opción 2.
- Una lista de operaciones es frágil: si se pierde o se desordena una, el equipo queda con una imagen equivocada y no hay forma fácil de notarlo.
- Con estado, no hay pasos intermedios. Si un archivo cambió diez veces, se recibe una vez, como quedó.
- Se puede cortar y reanudar en cualquier punto, y recibir algo dos veces no hace daño.
- No hay que guardar nada por cada equipo ausente: lo pendiente es una resta entre dos números.

Se añade un identificador de "época" por si el anfitrión se restaura desde una copia antigua: sin él, los demás equipos creerían estar al día y perderían cambios en silencio.

**Para los cambios de los miembros** sí hace falta guardar algo: su contenido nuevo no puede estar en otro sitio mientras el anfitrión está apagado. Cada petición lleva un identificador único para que, si se envía dos veces por un corte, se aplique una sola.

**Lo que cuesta.** Un cambio pendiente de entregar existe solo en el equipo que lo hizo. Si ese equipo falla antes, se pierde.

### D-19 — En un conflicto se guardan las dos versiones · Decidido

**Problema.** Dos equipos modifican el mismo archivo sin saber el uno del otro.

**Opciones.**
1. Gana el último que llega.
2. Fusionar automáticamente.
3. Guardar ambas y avisar.

**Elegido y por qué.** La opción 3.
- "Gana el último" cambia el archivo sin avisar a nadie; el contenido no se pierde (está en el historial), pero nadie sabe que hay que ir a buscarlo.
- Fusionar automáticamente solo es posible con texto, falla en casos difíciles y es impensable con un Excel.
- Guardar las dos, con el conflicto a la vista en la carpeta, es lo único que no puede hacer daño.

Regla añadida: si uno borra y otro modifica, gana la modificación.

**Lo que cuesta.** El usuario tiene que resolver el conflicto a mano. Con un solo usuario habitual será raro.

### D-15 — Sin aviso de "lo estoy editando" · Descartado por ahora

**Problema.** Reducir conflictos en documentos que no se pueden fusionar.

**Elegido y por qué.** No hacerlo. Con un usuario habitual los conflictos serán raros y D-19 ya los resuelve sin pérdida. Añadir bloqueos trae sus propios problemas (un equipo que se apaga con un archivo "bloqueado").

**Revisar si** varias personas empiezan a editar los mismos documentos a menudo.

### D-23 — Cada equipo guarda copia de los cambios que hace en otros · Decidido

**Problema.** Se pidió que cada equipo conserve constancia de lo que cambia en otros y de lo que otros cambian en el suyo.

**Opciones.** Guardar solo el registro (quién, qué, cuándo), que ya existe; o guardar también el contenido de los cambios enviados.

**Propuesto y por qué.** Guardar también el contenido, con límite de tamaño y solo para archivos pequeños. Además de dejar constancia, da una segunda copia de lo último editado: si falla el disco del anfitrión, las ediciones recientes sobreviven en el equipo desde el que se hicieron.

**Lo que cuesta.** Espacio en cada equipo, que va algo en contra de D-01. Por eso tiene límite.

**Decidido:** el contenido. Las revisiones añadieron un motivo más: si el anfitrión se restaura desde una copia antigua, cada equipo puede ver qué cambios suyos se perdieron y reenviarlos.

### D-20 — Para editar un archivo de otro equipo, carpeta de trabajo primero · Decidido

**Problema.** Word solo abre archivos del propio disco. Cómo se edita un documento que vive en otro PC.

**Opciones.**
1. La app descarga el archivo a una carpeta local, lo abre y vigila cuándo se guarda.
2. Integrarse con el sistema para que las carpetas remotas aparezcan en el Explorador como una unidad, igual que OneDrive.

**Elegido y por qué.** Empezar por la 1 y dejar la 2 para después. La 2 es mucho más cómoda, pero usa mecanismos distintos en Windows, macOS e iOS: es casi un proyecto por plataforma. La 1 funciona igual en todas y permite tener el sistema completo antes.

**Lo que cuesta.** Al principio hay que abrir los archivos desde la ventana de Atmosphere.

### D-25 — Descarga independiente: llevarse una copia suelta · Decidido

**Problema.** A veces no se quiere trabajar sobre la carpeta de otro equipo, sino tener una copia propia para hacer cambios libremente, sin versiones, sin pendientes y sin afectar al original.

**Opciones.**
1. No ofrecerlo: quien lo quiera, que abra los archivos uno a uno y los guarde en otro sitio.
2. Una descarga que deja la copia vinculada al original (para poder "devolver" los cambios después).
3. Una descarga totalmente desvinculada.

**Elegido y por qué.** La opción 3. Es justo lo que se pidió: una copia sin control de versiones "ni nada". La opción 2 parece más potente, pero reintroduce por la puerta de atrás el problema que D-01 evita: dos copias vivas del mismo contenido que divergen y que alguien espera que se reconcilien. Una copia sin vínculo es fácil de entender: es tuya y ya está.

Dos detalles que la hacen fiable:
- La copia corresponde a un estado concreto de la carpeta, no a una mezcla de archivos de momentos distintos.
- Queda anotada en el registro del equipo de origen, porque es contenido que sale de su control.

**Lo que cuesta.**
- Ocupa su tamaño completo en el equipo que descarga.
- No hay vuelta automática: si luego se quieren devolver los cambios, se suben como archivos nuevos y nunca sobrescriben el original.

### D-14 — Solo nombres de archivo válidos en todos los sistemas · Decidido

**Problema.** Un Mac admite `informe: final?.txt`; Windows no puede crear ese archivo. En Windows, `Foto.jpg` y `foto.jpg` son el mismo archivo; en otros sistemas pueden ser dos.

**Opciones.**
1. Admitir lo que admita el equipo anfitrión y traducir los nombres al descargar en otro sistema.
2. Admitir solo nombres válidos en todos.

**Elegido y por qué.** La opción 2. Traducir nombres crea un problema peor: el mismo archivo se llama distinto según desde dónde se mire, y al subirlo de vuelta ya no se sabe cuál es. Con un conjunto común, un archivo se llama igual en todas partes. Si un nombre no vale, la app propone uno corregido.

**Lo que cuesta.** Algún nombre que el sistema permitiría no se admite.

---

## Parte 5 — Seguridad

### D-18 — Uso doméstico de alta confianza, sin rebajar la seguridad técnica · Decidido

**Problema.** Cuánto debe desconfiar un equipo de otro. De ello depende cuánta maquinaria de permisos hace falta.

**Elegido y por qué.** Los equipos emparejados son de la familia o de alta confianza, normalmente de una sola persona. Eso permite simplificar la gestión: permisos por carpeta compartida y no por subcarpeta, y límites de uso desactivados por defecto.

Pero se separan dos cosas que suelen confundirse: confiar en las **personas** no es confiar en los **equipos** ni en la **red**. Un equipo de confianza puede estar infectado o ser robado, y en la red de casa hay televisores, enchufes inteligentes e invitados. Por eso el cifrado, la autenticación, la validación de todo lo que llega y la posibilidad de deshacer cualquier cambio no se relajan.

**Revisar si** entran personas de menor confianza. Haría falta control más fino dentro de cada carpeta.

### D-06 — Identidad por dispositivo con claves; emparejar tecleando un código · Decidido

**Problema.** Cómo sabe un equipo que el otro es quien dice ser.

**Opciones para la identidad.**
1. Usuario y contraseña.
2. Una contraseña compartida por toda la red.
3. Un par de claves por dispositivo.

**Elegido y por qué.** La opción 3.
- Una contraseña se puede adivinar probando desde la red; una clave no.
- No hay un secreto común que, si se filtra, lo comprometa todo.
- Se puede retirar el acceso a un solo equipo (un portátil robado) sin tocar los demás.
- Cada acción queda firmada, así que el registro demuestra qué equipo hizo qué.
- Donde el equipo tiene chip de seguridad, la clave vive dentro y no se puede copiar.

**Opciones para emparejar.**
1. Comparar un código mostrado en las dos pantallas.
2. Teclear en un equipo el código que muestra el otro.

**Elegido y por qué.** La opción 2. Comparar se salta con facilidad (se pulsa "sí" sin mirar), y un código corto se puede forzar si el protocolo no se diseña con cuidado. Tecleándolo, el código pasa de verdad de un equipo al otro, nunca viaja por la red y quien intente interponerse tiene un solo intento.

Se añadió pedir Windows Hello, Touch ID o la contraseña del sistema para emparejar, revocar y cambiar permisos: un equipo desatendido con la sesión abierta no debe poder dar acceso a un tercero.

**Principio de fondo.** No inventar criptografía: se usan piezas estándar y ya probadas (TLS 1.3, un intercambio PAKE conocido). Lo propio es solo cómo se combinan, y eso se revisa en la fase 5.

**Lo que cuesta.** Si un equipo se reinstala, pierde su identidad y hay que emparejarlo de nuevo (ver D-31).

### D-08 — Protecciones: archivos protegidos, freno de cambios masivos, cuotas · Decidido

**Problema.** Un equipo con permiso de escritura puede hacer mucho daño, por error o porque está infectado.

**Elegido y por qué.** Tres mecanismos, cada uno contra un riesgo distinto:

- **Archivos protegidos.** Hay cosas que no deberían borrarse sin que el dueño lo vea. Los borrados propuestos por otros equipos esperan su aprobación.
- **Freno de cambios masivos.** El ransomware cifra todo lo que alcanza. Sin freno, un equipo infectado "actualizaría" todos los archivos del anfitrión con sus versiones cifradas. Si un equipo modifica o borra demasiado en poco tiempo, sus cambios quedan retenidos. Las versiones anteriores siguen intactas.
- **Cuotas.** Para que un equipo no llene el disco de otro. Desactivadas por defecto en casa (D-18).

**Lo que cuesta.** El freno puede saltar en usos legítimos (reorganizar una carpeta grande) y pedir una confirmación de más. Sus umbrales están por ajustar.

### D-16 — Cifrado de disco del sistema, sin cifrado propio de la app · Decidido

**Problema.** Proteger los datos guardados si alguien accede al disco.

**Opciones.**
1. Exigir el cifrado de disco del sistema (BitLocker, FileVault).
2. Además, cifrar desde la app el historial, la caché y los cambios pendientes.

**Elegido y por qué.** La opción 1. Como los archivos deben ser legibles en su carpeta (D-02), la versión actual de cada uno está en claro justo al lado del historial. Cifrar solo el historial protegería una parte de lo mismo que queda expuesto en la otra, y a cambio habría que gestionar claves: si se pierden, se pierde el historial.

El cifrado de disco cubre el caso realista, que es el robo o la pérdida del equipo apagado. La app comprueba que está activo y avisa si no.

**Lo que cuesta.** No protege de un programa malicioso que se ejecute con la sesión abierta. Ningún cifrado en reposo lo hace; para eso están D-08 y las copias externas.

**Revisar si** aparece una carpeta con datos muy sensibles para la que se acepte renunciar al árbol legible.

---

## Parte 6 — Topología: P2P y nodo siempre encendido

### D-09 — P2P primero; el nodo 24/7 queda pendiente pero previsto · Decidido

**Problema.** Con solo PCs, un archivo está disponible únicamente mientras su anfitrión esté encendido.

**Opciones.**
1. Solo P2P.
2. Exigir un equipo siempre encendido.
3. P2P, con el nodo como opción futura.

**Elegido y por qué.** La opción 3. Exigir un nodo obliga a comprar y mantener un equipo más para empezar. Pero ignorarlo ahora obligaría a rehacer el diseño después.

La clave es que el nodo no es "otro modo de la aplicación": es un equipo más con un papel distinto en cada carpeta. Por eso se prepara desde ya lo que necesitará: papeles por carpeta en vez de dados por supuestos, peticiones firmadas por su autor (para que un intermediario las transporte sin poder falsificarlas) y una base de datos por carpeta (para que mover una carpeta de equipo sea mover unos archivos).

**Lo que cuesta.** Algo de generalidad en el diseño que al principio no se usa.

### D-17 — El nodo ve los archivos en claro, con condiciones · Decidido

**Problema.** Si el nodo guarda carpetas, ¿puede leer su contenido?

**Opciones.**
1. Sí: funciona como un equipo más.
2. No ("nodo ciego"): el contenido va cifrado y solo los PCs tienen la clave.

**Elegido y por qué.** La opción 1, por sencillez: el nodo ciego exige cifrado por carpeta y renunciar al árbol legible en el nodo.

Pero un equipo que reúne los datos de todos, está siempre encendido y nadie mira es el objetivo más valioso de la red. Por eso la decisión va condicionada a las medidas de la sección 5.2 de la arquitectura: elegir carpeta por carpeta qué va al nodo, que los demás equipos vigilen su estado y detecten si reescribe el pasado, y copia de seguridad externa obligatoria.

**Lo que cuesta.** Si el nodo se ve comprometido, queda expuesto todo lo que aloja.

**Revisar si** al llegar a la fase 6 ese riesgo no se acepta.

---

## Parte 7 — Tecnología

### D-10 — Rust con Tauri 2 · Decidido

**Problema.** Un mismo programa debe funcionar en Windows, macOS y, más adelante, iPhone.

**Opciones.**
1. Python: rápido de escribir, pero difícil de distribuir como app de escritorio e inviable en iPhone.
2. Electron: una interfaz para todo el escritorio, pero pesado y sin iPhone.
3. Go con Wails: sencillo y con Syncthing como referencia en el mismo lenguaje, pero el iPhone exige rehacer la interfaz aparte.
4. Rust con Tauri 2: un núcleo para las tres plataformas y una interfaz común.

**Elegido y por qué.** La opción 4.
- Es la única que cubre iPhone sin duplicar trabajo.
- Rust impide por diseño la clase de errores de memoria que causa buena parte de los fallos de seguridad en programas que aceptan conexiones de red, y la seguridad es la prioridad del proyecto.
- No necesita instalar nada más en el equipo.

**Lo que cuesta.** Rust es más difícil de aprender y se avanza más despacio al principio.

**Revisar si** la fase 0 descubre que el soporte de iPhone no está maduro. *La prueba de iPhone se aplaza a la fase 7 (`D-62`).*

### Decisiones técnicas sin número

No están en el registro porque no se discutieron como alternativas, pero conviene saber por qué están ahí.

| Elección | Por qué |
|---|---|
| **SQLite, una base de datos por carpeta compartida** | No necesita servidor ni administración. Y al ir una por carpeta, un fallo en una no afecta a las demás, y mover una carpeta a otro equipo es mover su archivo. |
| **BLAKE3 como checksum** | Varias veces más rápido que SHA-256 en archivos grandes, y se calcula por bloques, que es como se guardan y se transfieren los archivos. Cada registro anota el algoritmo usado, por si hay que cambiarlo. |
| **Tipo de archivo por contenido, no por extensión** | La extensión la pone cualquiera: un `.exe` renombrado a `.jpg` se saltaría las reglas. Se miran los primeros bytes. |
| **Tres categorías (texto, binario, asset) en vez de dos** | Un `.docx` es técnicamente un binario pero cambia a menudo y conviene versionarlo; una foto no. Hacía falta distinguirlos. |
| **Los diffs se calculan al pedirlos** | Guardarlos ocuparía espacio y obligaría a decidir de antemano entre qué versiones. Calcularlos es rápido y permite comparar dos versiones cualesquiera. |
| **Todos los cambios pasan por una sola cola por carpeta** | Dos cambios simultáneos sobre el mismo archivo son una fuente clásica de corrupción. Con un único punto que aplica cambios de uno en uno, no pueden pisarse. |
| **Se anota la intención antes de tocar el disco** | El disco y la base de datos no se actualizan en el mismo instante. Si se va la luz entre uno y otro, la nota permite terminar o deshacer al arrancar. |
| **Vigilar la carpeta y, además, escanearla periódicamente** | Los avisos de cambio del sistema operativo se pueden perder. El escaneo los recupera. |
| **Descubrimiento automático en la red, con alternativa manual** | Lo cómodo es que los equipos se encuentren solos, pero algunas redes lo impiden. |
| **Permisos por carpeta compartida, no por archivo** | Más simple de entender y de comprobar. Si dos grupos de archivos necesitan accesos distintos, son dos carpetas. |
| **Registro encadenado y firmado** | Cada entrada incluye el hash de la anterior, así que no se puede alterar ni borrar una sin que se note. La firma demuestra qué equipo la escribió. |
| **Sin carpetas compartidas dentro de otras** | Habría dos autoridades sobre los mismos archivos, que es justo lo que D-04 evita. |

---

## Parte 8 — Lo que cambió con las revisiones externas (v0.7)

Dos revisiones independientes (seguridad, y escalabilidad con resolución de dudas) encontraron fallos en el diseño. Estas son las decisiones que salieron de ellas y de vuestras respuestas. El estado de cada hallazgo está en `revisiones/SEGUIMIENTO.md`.

### D-26 — Analizar la carpeta antes de compartirla · Decidido

**Problema.** Al compartir una carpeta existente se comparte todo lo que hay dentro, también lo que no se recuerda que estaba.

**Elegido y por qué.** Un análisis informativo antes de crear el espacio: inventario, archivos sensibles (claves, contraseñas, `.env`), enlaces que apuntan fuera, nombres problemáticos, ubicación dentro de carpetas de la nube, y en Windows un análisis con Microsoft Defender. Lo que más protege la privacidad no es buscar virus, sino no compartir por accidente una clave privada.

**Lo que cuesta.** Unos segundos al crear un espacio. En macOS no hay análisis antivirus porque el sistema no ofrece una forma pública de pedirlo.

### D-27 — Cada equipo valida lo que recibe, en los dos sentidos · Decidido

**Problema.** El diseño solo protegía al anfitrión de los miembros. Como cada PC es a la vez anfitrión y miembro, un PC con un fallo o infectado podía escribir archivos fuera de sus carpetas en los demás.

**Elegido y por qué.** El miembro aplica las mismas validaciones que el anfitrión a todo lo que le llega. No es desconfiar de la familia: es lo que evita que un fallo de programación o un dato corrupto escriba donde no debe.

### D-28 — Sin bloqueo de ejecutables · Descartado por ahora

**Problema.** Un archivo ejecutable subido desde un equipo infectado podría abrirse en otro.

**Por qué no.** En este uso casi no hay ejecutables, y la vía que preocupa (alguien ajeno metiendo un `.exe` en la red) ya está cerrada: para escribir en un espacio hay que estar emparejado y tener permiso de escritura. Queda como posible mejora.

### D-29 — Firma ligada al destino y registro en los dos lados · Decidido

**Problema.** Una propuesta firmada no decía para qué equipo ni para qué archivo era, así que se podía reenviar a otro sitio. Y un anfitrión podía reescribir su propio log sin que nadie lo notara.

**Elegido y por qué.** La firma cubre ahora el destino y un contador del autor, así que ni se reenvía ni se repite. Y, siguiendo vuestra idea de que cada uno es responsable de sus cambios, **los dos equipos anotan cada intercambio** y cada uno guarda un justificante firmado por el otro. Para manipular la historia habría que poner de acuerdo a los dos.

**Lo que cuesta.** Algo más de espacio en los logs.

### D-30 — Autenticación con tres claves por equipo · Decidido

**Problema.** El emparejamiento estaba descrito a grandes rasgos, y la clave en el chip de seguridad no impedía que un programa malicioso con la sesión abierta diera acceso a un tercero.

**Elegido y por qué.** Tres claves con usos separados:
- **Identidad**, en el chip: es el equipo y no se puede copiar.
- **Administración**, que exige Windows Hello o Touch ID: solo con ella se empareja, se revoca o se dan permisos. Un programa malicioso no puede usarla sin el usuario delante.
- **Operación**, en memoria y renovada cada día: firma los cambios, porque firmar en el chip es demasiado lento para subir miles de fotos.

El emparejamiento usa CPace (estándar) atado al canal cifrado, con confirmación en ambos sentidos. Sin contraseñas en ningún momento.

**Lo que cuesta.** Más piezas que una sola clave. Lo que soporta de verdad el hardware se comprueba en la fase 0.

### D-31 — Equipo reinstalado: identidad nueva y sustitución · Decidido

**Problema.** La v0.6 prometía a la vez claves imposibles de copiar y una "copia de recuperación" de esas claves. Las dos cosas no pueden ser ciertas: quien robara la copia se haría pasar por el equipo.

**Elegido y por qué.** Como describisteis: un equipo reinstalado se empareja de nuevo. Para no tener que rehacer los permisos a mano, desde otro equipo se indica "este equipo sustituye a PC2" y hereda sus permisos. Si se reinstala un anfitrión y su disco de datos sigue intacto, la app encuentra sus espacios y los **readopta**. No hay ninguna copia de claves que robar, y en casa siempre hay otro equipo a mano.

**Lo que cuesta.** Si se pierden a la vez todos los equipos emparejados, hay que empezar de cero (los archivos siguen en los discos).

### D-32 — Revocar avisa a los demás · Decidido

**Problema.** Revocar un portátil robado en un equipo no afectaba a los demás, y uno apagado nunca se enteraba.

**Elegido y por qué.** El equipo que revoca envía un aviso firmado que los demás se pasan entre sí al conectar. Quien lo recibe suspende al equipo señalado y pregunta al usuario. No revoca solo, para que un equipo comprometido no pueda echar a los demás con avisos falsos.

### D-33 — El historial vive en el disco de la carpeta, en paquetes · Decidido

**Problema.** El documento ponía el historial en la carpeta de la app (normalmente en `C:`) y a la vez exigía que estuviera en el mismo disco que la carpeta compartida. Además, guardar millones de bloques como archivos sueltos es lento en NTFS, y la papelera de fotos no tenía dónde vivir.

**Elegido y por qué.** Todo lo de un espacio va en `<disco>\.atmosphere\`, con los bloques agrupados en paquetes grandes y una zona aparte para archivos enteros (papelera de fotos y archivos grandes). No se puede compartir un disco entero, para que esa carpeta no quede dentro del espacio. Los permisos, en cambio, se quedan en el equipo: llevarse el disco no se lleva los accesos.

### D-34 — Reglas por espacio y plantilla para código · Decidido

**Problema.** Una sola carpeta `node_modules` tiene cientos de miles de archivos que no tiene sentido versionar ni compartir.

**Elegido y por qué.** Tres políticas por patrón (versionar, sin historial, excluir) y una plantilla que la app ofrece si detecta un proyecto de código. Se ofrece, no se impone.

### D-35 — Solo discos NTFS y APFS · Decidido

**Problema.** exFAT y FAT32 (memorias USB, algunos discos externos) no tienen permisos ni cifrado, y FAT32 no admite archivos de más de 4 GB.

**Elegido y por qué.** Solo NTFS en Windows y APFS en macOS. Coherente con que la seguridad va primero.

**Revisar si** se necesita compartir un disco externo formateado en exFAT.

### D-36 — Autoguardado: una versión cada 10 minutos · Decidido

**Problema.** Programas que guardan solos cada pocos segundos llenarían el historial de versiones casi idénticas, sobre todo en Office, donde cada versión ocupa casi el tamaño completo.

**Elegido y por qué.** Para cambios hechos en disco, de las versiones de un mismo archivo dentro de 10 minutos solo se conserva la última. Desactivable por espacio. Lo que se cambia desde la app o desde otro equipo siempre crea versión.

**Revisado por `D-80` (usuario, 2026-12-15):** lo que preocupaba aquí lo cubre la regla de las ráfagas, que no toca los guardados normales. La ventana de 10 minutos pasa a ser una opción, **«Ahorrar espacio», apagada por defecto**, en los ajustes de la carpeta (set H, HU-1.19).

### D-37 — Solo en la red de casa · Decidido

**Problema.** Un portátil en una cafetería anunciaría su presencia en una red ajena, y el identificador del anuncio permitiría seguirlo de red en red.

**Elegido y por qué.** La app solo funciona en redes marcadas como casa, y el anuncio no lleva un identificador fijo: solo vuestros equipos se reconocen entre sí.

### D-38 — Actualizaciones firmadas, única salida a Internet · Decidido

**Problema.** La forma de actualizar la app no estaba diseñada, y es una vía clásica para colar código malicioso.

**Elegido y por qué.** La única conexión a Internet de la app es comprobar actualizaciones, firmadas, sin aceptar versiones anteriores. La clave de firma se guarda fuera de línea.

### D-39 — La puesta al día se muestra de golpe · Decidido

**Problema.** Aplicando los cambios por lotes, un equipo podía mostrar durante un instante estados imposibles, como un archivo cuya carpeta aún no había llegado.

**Elegido y por qué.** La puesta al día se monta aparte y se publica entera al terminar. Si se corta, se continúa sin que se vea nada a medias.

### D-40 — Historia de dónde estaba cada archivo · Decidido

**Problema.** Con el esquema anterior no se podía reconstruir cómo estaba una carpeta en el pasado: se sabía qué contenido tenía cada archivo, pero no dónde estaba ni cómo se llamaba.

**Elegido y por qué.** Una tabla que guarda cada cambio de nombre y ubicación con el intervalo en que fue válido. Va desde la fase 1 porque añadirla después no recuperaría la historia ya perdida.

### D-41 — El freno congela, no deja a medias · Decidido

**Problema.** Si el freno de cambios masivos saltaba por cambios hechos en el disco, los miembros podían ver una mezcla de antes y después.

**Elegido y por qué.** Los miembros siguen viendo el estado anterior a la ráfaga hasta que el propietario acepta o revierte.

---

## Parte 9 — Protocolo, archivos grandes, interfaz y forma de trabajo (v0.8)

### D-35, D-36 y D-37 — Confirmadas

Solo discos NTFS y APFS, una versión cada 10 minutos en el autoguardado y funcionamiento solo en la red de casa: confirmadas por los autores.

### D-42 — TLS 1.3 sobre TCP, con varios flujos · Decidido

**Problema.** Sobre qué transporte viajan los mensajes y los archivos.

**Opciones.** TLS sobre TCP con varios flujos en una conexión, o QUIC.

**Elegido y por qué.** TLS sobre TCP. Es lo más probado y lo más fácil de depurar; la identidad con claves en el chip se integra directamente con la librería TLS; y los routers y cortafuegos domésticos lo tratan sin sorpresas. Las ventajas de QUIC (flujos que no se esperan entre sí cuando se pierde un paquete, reconexión al cambiar de red) pesan en Internet; en una red local, donde casi no se pierden paquetes, apenas se notan. QUIC va sobre UDP, que algunas redes Wi-Fi tratan peor.

El protocolo se define sobre "flujos" sin depender del transporte, así que cambiar a QUIC más adelante no tocaría los mensajes.

**Lo que cuesta.** Si se pierde un paquete, todas las transferencias de esa conexión esperan un instante.

**Revisar si** la prueba de la fase 0 muestra que las transferencias simultáneas se estorban de forma apreciable en Wi-Fi. *Revisado en el set F (TT-0.08): se estorban en la latencia del control (~200 ms por Wi-Fi con dos transferencias). Se mantiene TLS sobre TCP, con dos conexiones por pareja: `D-61`.*

### D-43 — Los archivos grandes se transfieren, con avisos · Decidido

**Problema.** El umbral de 50 MB podía entenderse como un límite de tamaño.

**Elegido y por qué.** No lo es: solo decide si se guarda la copia anticipada. Cualquier archivo se puede guardar, descargar y enviar (probado hasta 100 GB). Lo que se añade son avisos: tamaño y tiempo estimado antes de mover más de 1 GB, y una explicación, la primera vez, de que un archivo grande solo queda protegido si se cambia desde la app. En red local la velocidad acompaña, y las transferencias se reanudan si se cortan.

### D-44 — Umbral del freno de cambios masivos · Decidido

**Problema.** El freno necesita números: cuántos cambios en cuánto tiempo.

**Elegido y por qué.** Más de 100 archivos borrados o modificados en 5 minutos por un mismo origen. El número es un ajuste de la app que se puede cambiar (con 0, el freno se desactiva). En el uso previsto no se modifican tantos archivos de golpe, así que un valor bajo protege sin molestar; quien reorganice mucho puede subirlo. La regla del porcentaje se ha quitado: un solo número es más fácil de entender y de ajustar.

Como las versiones anteriores se conservan en cualquier caso, un umbral mal puesto cuesta molestias, no datos.

### D-45 — Interfaz tipo explorador de archivos · Decidido

**Problema.** Cómo se presenta la app.

**Elegido y por qué.** Como un explorador de archivos: lista en el centro, menús arriba y panel de detalles a la derecha. Es un modelo que todo el mundo conoce, encaja con que los espacios son carpetas reales, y deja sitio previsto para lo que llega en fases posteriores. El detalle está en INTERFAZ.md.

### D-46 — Desarrollo por historias comprobables y tablero · Decidido

**Problema.** Las fases eran bloques grandes: difíciles de repartir, de probar y de medir.

**Elegido y por qué.** 123 historias pequeñas, cada una con su comprobación desde la app, sus dependencias y sus referencias a la arquitectura. La primera historia de la fase 1 es la ventana vacía, para que siempre haya algo que abrir. Un tablero generado desde los propios archivos muestra el porcentaje de avance, así no puede desviarse de la realidad.

**Lo que cuesta.** Mantener el estado de cada historia al día.

---

## Parte 10 — Lo que salió al definir la interfaz (v0.9)

### D-47 — "Carpeta compartida" en la interfaz · Decidido

**Problema.** La palabra "espacio" choca con "espacio libre" y "espacio ocupado", que también salen en pantalla.

**Elegido y por qué.** El usuario ve "carpeta compartida". "Espacio" se queda como término del diseño y del código, donde hace falta una palabra corta y sin ambigüedad. Las historias del backlog usan las palabras de la interfaz.

### D-48 — Segundo plano, con cierre por inactividad · Decidido; el cierre, apagado de fábrica por D-97

**Problema.** Si la app solo trabaja con la ventana abierta, lo que se guarda desde Word con ella cerrada no se versiona al momento, y el equipo deja de ofrecer sus carpetas a los demás. Pero tampoco se quiere una app abierta para siempre sin motivo.

**Elegido y por qué.** Cerrar la ventana deja la app en segundo plano y arranca con el equipo (apagado de fábrica hasta que haya instalador, `D-96`). Si pasa 5 minutos sin nada que hacer, avisa; a los 20, se cierra sola. Los tiempos se pueden cambiar y existe "no cerrar nunca". Mientras haya una transferencia, cambios en las carpetas u otro equipo conectado, no cuenta como inactiva.

**Lo que cuesta.** Con la app cerrada por inactividad, las carpetas de ese equipo no están disponibles para los demás, y los cambios hechos en disco se recogen al volver a abrirla quedándose solo con el último estado. En un equipo que guarda carpetas que otros usan a diario, lo sensato es "no cerrar nunca".

### D-49 — Búsqueda por nombre en la fase 1 · Decidido

**Elegido y por qué.** Buscar por nombre es barato porque la lista de archivos ya está indexada, y sin ello un explorador se queda corto. No busca dentro del contenido.

### D-50 — Deshacer · Decidido

**Elegido y por qué.** Como ninguna acción destruye nada, deshacer es simplemente ejecutar la acción contraria. Cubre lo hecho desde la app en la sesión; los cambios hechos fuera se recuperan con el historial y la papelera.

### D-51 — Abrir no crea copias; fotos y vídeos no se editan · Decidido

**Problema.** Las copias de trabajo duplican espacio, y no tiene sentido tratar una foto o un `.iso` como algo que se edita.

**Elegido y por qué.**
- En el equipo que guarda la carpeta, "Abrir" lanza el archivo real, sin copia.
- Fotos, vídeos, audio, imágenes de disco y comprimidos están o no están: no hay "Abrir para editar", ni versiones, ni cambios pendientes.
- En otro equipo, lo descargado para abrir va a una caché temporal. La copia de trabajo de un documento existe solo mientras se edita y desaparece al entregar el cambio.

**Lo que no se puede evitar.** Si un archivo cambia de contenido, los demás equipos tienen que enterarse de que cambió (su tamaño y su huella), porque si no descargarían algo distinto de lo que esperan. Eso es un dato pequeño en la lista, no una copia del archivo.

### D-52 — Encontrar al equipo que muestra el código · Decidido

**Problema.** La regla de no revelar nada a desconocidos impedía que el segundo equipo encontrase al primero para emparejarse.

**Elegido y por qué.** Solo durante los 5 minutos de emparejamiento, el equipo se anuncia sin nombre ni identificador y enseña su dirección junto al código. El código se sigue tecleando a mano, que es lo que da la seguridad.

### D-53 — Cuando el registro de otro equipo no cuadra · Decidido

**Elegido y por qué.** La carpeta queda en solo lectura, se muestra en qué punto dejan de coincidir los dos registros y qué cambió, y el usuario elige seguir confiando o no. Puede ser manipulación, pero también una restauración mal hecha: por eso decide una persona viendo la diferencia.

*Revisado en el set H (`D-68`): la carpeta ya no se bloquea; se sincroniza, se guarda la prueba y se avisa al usuario, que puede dejar de confiar.*

### D-54 — Reglas nuevas sobre lo que ya existía · Decidido

**Elegido y por qué.** Al excluir una carpeta que ya estaba en la lista, sus archivos salen de la lista sin pasar por la papelera y conservan su historial; si se quita la regla, vuelven. Mandarlos a la papelera daría a entender que se han borrado, y no es así.

### D-55 — Devolver una carpeta entera a una fecha, más adelante · Decidido

**Elegido y por qué.** Fase 5. Mientras tanto se restauran archivos sueltos y lo borrado.

---

## Parte 11 — Lo que sale de las pruebas de la fase 0

### D-56 — Llamadas directas al sistema en `platform`, con `windows-sys` · Decidido (set C, pendiente de revisión)

**Problema.** La vigilancia de la carpeta (TT-0.04) tiene que saber cuándo Windows ha perdido avisos, porque ese es el momento de reescanear (6.5, ESC-10). La librería habitual en Rust para vigilar carpetas, `notify` 8.2, usa en Windows un búfer fijo de 16 KB y, cuando ese búfer se desborda, **no lo comunica**: los avisos se pierden en silencio. Además su licencia (CC0-1.0) no está en la lista permitida. El diario USN de NTFS tampoco tiene ninguna librería mantenida que encaje.

**Opciones.** Usar `notify` y reescanear siempre por si acaso; o llamar directamente a `ReadDirectoryChangesW` y `DeviceIoControl` con `windows-sys`.

**Elegido y por qué.** Llamadas directas con `windows-sys` 0.61 (de Microsoft, MIT o Apache-2.0, ya presente en `Cargo.lock` a través de Tauri, así que no entra ningún paquete nuevo). Permite elegir el tamaño del búfer, distinguir las dos formas de desbordamiento que documenta Microsoft (lectura vacía y `ERROR_NOTIFY_ENUM_DIR`) y medirlas.

**Lo que cuesta.** Código `unsafe` en `platform`. Se acota así: solo en los módulos que hablan con Windows (`vigilancia::windows`, `usn`), cada bloque con un comentario `SEGURIDAD:` que explica por qué es correcto, y todo lo demás (lista, generador, comparación) en código normal y probado en cualquier sistema. El resto de módulos sigue con `unsafe_code = "deny"`.

### D-57 — Las pruebas crecen con cada historia · Decidido

**Problema.** Si los tests se escriben "de lo que se pueda" y al final, la cobertura depende de quién haga cada historia, y la seguridad, que es la prioridad del proyecto, es lo primero que se queda sin probar: un test de "funciona" es fácil; uno que intenta romper una protección, no.

**Elegido y por qué.** Cada historia entrega, junto con su código, los tests que cubren **todo** lo que añade, en tres grupos:

1. **Funcionamiento:** el camino normal y cada caso límite de "Cómo se comprueba" (qué pasa si falla, si ya existe, si está en uso, si se corta a mitad).
2. **Seguridad:** por cada invariante (`INV-nn`), hallazgo de seguridad (`SEC-nn`) o riesgo (`H-nn`) que cite la historia, al menos un test que **intente romperlo** y compruebe que no se rompe (rutas con `..`, nombres reservados, mensajes alterados, claves ajenas, carreras…). El test lleva el identificador en su nombre o en un comentario `Cubre: INV-05, SEC-07`, para poder buscarlo.
3. **Pruebas largas o de sistema:** lo que tarda minutos o necesita hardware (avalanchas, muertes a mitad, chip de seguridad, red) va como test marcado `#[ignore]` en una batería por set o por fase, que se lanza con un script y deja un registro.

Además:

- **Un error corregido trae su test:** primero un test que lo reproduce y falla; después la corrección.
- **Ningún test se borra ni se afloja** (quitar un `assert`, subir un límite, marcarlo `#[ignore]`) sin escribir el motivo en las notas de la historia. Si un test falla porque su expectativa era errónea, se corrige la expectativa y se explica, como pasó con el desbordamiento de TT-0.04.
- **Antes de dar por terminada una historia**, pasan todos los tests anteriores, no solo los suyos.

**Lo que cuesta.** Cada historia tarda algo más. Se acepta: es más barato que descubrir un fallo de seguridad con datos reales.

### D-58 — La copia anticipada es solo para texto; los documentos no se duplican · Decidido (corrige D-21)

**Problema.** D-21 guardaba por adelantado una copia de todo archivo de texto o documento de menos de 50 MB, y anotaba como coste "una copia comprimida". Las medidas de TT-0.05 muestran que eso solo es cierto para texto: la copia de un texto ocupa en torno al 20 % del archivo, pero la de un `.docx`, `.xlsx` o PDF ocupa el **100 %** (ya vienen comprimidos) y la de un PSD, la mitad. Una carpeta con 50 GB de documentos de Word ocuparía 100 GB desde el primer día. Eso contradice el objetivo del proyecto (D-01: compartir espacio; D-22: duplicar "es justo lo que el proyecto quiere evitar").

**Opciones.**
1. Dejarlo como estaba y avisar del espacio.
2. Copia anticipada solo para texto; los documentos, sin copia.
3. Sin copia anticipada para nada.
4. Trocear Office por dentro (sección 15): no evita la primera copia.

**Elegido y por qué.** La opción 2, decidida por los autores.

- **Texto y código** (categoría texto): se mantiene la copia anticipada. Cuesta poco y es donde el historial con diferencias vale más.
- **Documentos** (categoría binario: Office, PDF, PSD…): **sin copia anticipada**. La carpeta ocupa lo que ocupan sus archivos. Siguen teniendo versiones cuando el cambio se hace desde la app o llega de otro equipo: en ese momento la app tiene delante el archivo anterior y lo guarda en el historial antes de sustituirlo, sin haberlo duplicado antes.
- **Cambio hecho directamente en el disco del equipo que guarda la carpeta** (abrir con Word desde el Explorador y guardar): se intenta conservar la versión anterior con un **enlace duro** en el historial en lugar de una copia. Un enlace duro es un segundo nombre para el mismo archivo: no ocupa espacio. Word, Excel y la mayoría de programas de documentos guardan escribiendo un archivo nuevo y poniéndolo en el lugar del antiguo; entonces el enlace sigue apuntando al antiguo y la versión anterior queda conservada gratis. Si un programa escribe encima del mismo archivo, el enlace cambia con él y la versión anterior se pierde: se detecta (la huella del enlace ya no coincide) y se registra como "contenido anterior no conservado", igual que hoy con una foto (D-22).

**Estado del enlace duro (set D, 2026-11-17).** Simulado en `platform/src/enlace.rs` y probado a mano en Windows con `--example enlace`:

| Programa | Versión anterior |
|---|---|
| Word, Excel | Conservada según el método de guardado que documenta Microsoft (temporal, borrar el original, renombrar); no comprobado en el PC de pruebas, sin licencia |
| PDF Gear | **Perdida**: escribe encima del mismo archivo |
| Bloc de notas, editores de código | Perdida (no afecta: los textos tienen copia anticipada) |

Se mantiene el enlace duro porque no cuesta espacio y protege a los programas que guardan con un archivo nuevo. Con los que escriben encima, la versión anterior del documento se pierde: se registra y se avisa, como con los archivos grandes. En macOS, valorar los clones de APFS en el set G.

**Descartado por los autores (2026-11-17): "Guardar versión" a mano** (copiar un documento al historial antes de editarlo). Funcionaría con cualquier programa, pero guarda el documento dos veces, que es lo que este proyecto quiere evitar. Uso previsto: una sola persona a la vez edita los documentos compartidos, como cualquier documento de su equipo; perder la versión anterior de un PDF anotado directamente en el equipo que lo guarda es aceptable.

**Lo que cuesta.**
- Un documento editado desde el Explorador con un programa que escriba encima pierde su versión anterior. Se avisa una vez al compartir la carpeta, como ya se hacía con los archivos grandes.
- El umbral de 50 MB pierde casi todo su papel para los documentos (ya no hay copia que evitar); sigue aplicándose al texto.
- El almacén por bloques (D-24) no cambia: cambia qué entra en él.

**Revisar si** los programas habituales de la familia escriben encima (como PDF Gear) y se echa en falta la versión anterior. Alternativa sin duplicar: los *oplocks* de Windows (copiar solo en el momento en que un programa abre el archivo para escribir), pendiente de prueba de concepto.

### D-59 — De cada documento se conservan las 10 últimas versiones · Decidido (revisa D-12)

**Problema.** Cada versión de un documento de Office o PDF ocupa casi su tamaño completo (medido en TT-0.05), y D-12 las conservaba todas para siempre.

**Elegido y por qué.** De cada archivo de categoría **binario** se conservan las **10 últimas versiones**; el número se cambia en la configuración (por carpeta compartida; 0 = sin límite). Decidido por los autores. Los archivos de texto conservan todas: cada versión ocupa solo lo que cambió.

Al superar el límite, la versión más antigua deja de tener contenido: sigue en el historial con su fecha, autor, tamaño y huella (`storage = none`), pero no se puede abrir ni restaurar. El registro de lo ocurrido no se toca.

**Lo que cuesta.**
- Es la primera purga del diseño. Con bloques compartidos, liberar espacio exige calcular qué bloques siguen en uso (ESC-07) y los paquetes de solo añadir no devuelven el hueco sin compactar. **A decidir en la fase 1 con las medidas de Windows:** guardar las versiones de documentos ya comprimidos (Office, PDF) como archivo entero en `whole\`, donde purgar es borrar un archivo, y dejar los bloques para texto y para binarios sin comprimir (PSD), que sí los aprovechan.
- Hace falta una columna nueva en `space` para el límite (migración 2 del esquema, junto con los parámetros del almacén de TT-0.05).

**Revisar si** 10 resulta corto o largo en el uso real.

### D-60 — En Windows, la clave de administración es RSA-2048 con Windows Hello · Decidido (excepción acotada a SEC-21)

**Problema.** ARQ 9.2 pide una clave de administración con presencia del usuario, y SEC-21 un único algoritmo (ECDSA P-256). En el set E (TT-0.06) se comprobó que Windows Hello solo crea claves RSA-2048: en Windows no se puede tener a la vez P-256 y Windows Hello.

**Opciones.**
1. RSA-2048 con Windows Hello, solo para esta clave y solo en Windows.
2. P-256 en el TPM con una contraseña propia de la clave (cambiable, la comprueba el TPM).
3. P-256 sin protección y un diálogo de Windows Hello aparte: el diálogo no protege la clave (no cumple SEC-11).

**Elegido y por qué.** La opción 1, decidida por los autores tras valorar la 2.

- La firma de la clave de administración **solo la comprueba el propio equipo**: protege su lista de emparejamientos y permisos (`device.sqlite`). Ningún otro equipo tiene que entenderla, así que da igual que en Windows sea RSA y en macOS P-256.
- **SEC-21 sigue valiendo para todo lo que verifican otros equipos**: claves de identidad y de operación, P-256 en todas las plataformas.
- Usa el PIN, la huella o la cara de Windows Hello, sin otra contraseña que recordar (la opción 2 añadía una, con el problema de olvidarla).
- Probado en el PC de pruebas: pide el PIN al crear la clave y en cada firma; aceptando firma, cancelando no firma.

**Detalles para la fase 1.**
- Firma RSA-2048 con **PKCS #1 v1.5 y SHA-256** (no PSS, aunque lo diga la documentación de Microsoft); clave pública en `BCRYPT_RSAPUBLIC_BLOB`.
- **Sin Windows Hello configurado** no hay clave de administración: la app pide configurarlo (basta un PIN) antes de la primera acción delicada. Se detecta con `KeyCredentialManager.IsSupportedAsync`, que en las pruebas respondió bien en los dos casos.
- Desde la app el diálogo puede aparecer detrás de la ventana (fallo de Windows): pedirlo con la ventana de la app como propietaria (`IKeyCredentialManagerInterop`).
- En macOS e iPhone, P-256 en el Secure Enclave con Touch ID o el código del equipo. En macOS, probado en el set G (`D-63`).

**Lo que cuesta.** Dos algoritmos para la clave de administración según la plataforma, en una verificación que solo hace el propio equipo.

**Revisar si** Windows Hello admite algún día claves P-256, o si alguna vez otro equipo tuviera que verificar firmas de administración. La opción 2 (contraseña propia de la clave, comprobada por el TPM) queda como añadido futuro, a petición del usuario (2026-12-11; ARQ 15).

### D-61 — Dos conexiones por pareja: una para el control y otra para los datos · Decidido (ajusta D-42)

**Problema.** En el set F (TT-0.08) se midió que, con una sola conexión, los mensajes de control esperan detrás de las transferencias. Entre un PC y un Mac por Wi-Fi, con dos transferencias en marcha, un mensaje de control tardaba ~200 ms en ir y volver (3 ms en reposo). Un `ping` a la vez daba ~45 ms: unos 150 ms eran nuestra propia cola. Cada transferencia adelanta datos hasta llenar su ventana de Yamux, y el control, que va por la misma conexión TCP, espera detrás. No se pierde nada, pero la navegación remota, los avisos y "cancelar" irían con retraso mientras se copian archivos grandes.

**Opciones.**
1. Una conexión, limitando lo que adelanta cada transferencia (ventanas más pequeñas, `TCP_NOTSENT_LOWAT`).
2. Una conexión, con prioridad para el flujo de control (Yamux no lo trae).
3. Dos conexiones TLS por pareja: una para el control y otra para los datos.
4. QUIC.

**Elegido y por qué.** La 3, decidida por los autores. Es la más fácil de entender y de comprobar: el control no comparte cola con los datos en ningún punto de nuestro programa, y no depende de afinar ventanas.

- **Conexión de control:** catálogo, avisos, propuestas y órdenes (cancelar, pausar). Siempre abierta mientras los equipos se ven.
- **Conexión de datos:** las transferencias, multiplexadas con Yamux como hasta ahora (uno o varios flujos). Se abre cuando hay algo que transferir y se cierra al quedar inactiva.
- Las dos con el mismo TLS 1.3 de identidad fijada (ARQ 9.3, SEC-10), y comprobando que **el otro extremo es el mismo par** en las dos. El protocolo sigue definido sobre "flujos" (ARQ 7.6): solo cambia por qué conexión va cada uno.
- La cola del Wi-Fi (~45 ms con la red llena) sigue ahí: es de la red, común a todo.

**Detalles para la fase 2.**
- Cómo se asocian las dos conexiones: la de datos se abre con un valor de un solo uso que da la de control, o simplemente se acepta por ser del mismo par; decidir al diseñar el protocolo.
- Si la conexión de control cae, la de datos se cierra (sin control no hay quien cancele).
- Los límites antes de autenticar (SEC-10) cuentan las conexiones por par: dos por par son normales.
- Medir otra vez con el programa `canal` (PC y Mac por Wi-Fi, dos transferencias): objetivo, eco del control por debajo de ~50 ms con la red llena. Si las transferencias, entre ellas, también se estorban demasiado, se puede añadir la opción 1 dentro de la conexión de datos.

**Lo que cuesta.** Dos saludos TLS por pareja (unos milisegundos con la clave de conexión en memoria) y algo más de estado que gestionar (dos conexiones que pueden caer por separado).

**Revisar si** la medida de la fase 2 sigue dando retrasos apreciables, o si se pasa a QUIC (que resuelve esto de otra forma).

### D-62 — La prueba de iPhone pasa a la fase 7 · Decidido (aplaza parte de D-10)

**Problema.** El plan de la fase 0 (set G) incluía la app mínima, una clave del Secure Enclave, la librería de emparejamiento y el permiso de red local en un iPhone, y no cerraba la fase 0 sin ellos: de esa prueba dependía confirmar que Tauri 2 sirve en iPhone (D-10). Los autores prefieren centrarse primero en la app de escritorio y dejar el iPhone como mejora al terminarla.

**Opciones.**
1. Hacer la prueba de iPhone ahora (set G), antes de construir la app.
2. Aplazarla a la fase 7 (iPhone e integración con el sistema) y cerrar la fase 0 sin ella.

**Elegido y por qué.** La 2, decidida por los autores (2026-11-20).

- Las fases 1 a 6 son de escritorio (Windows y macOS) y no necesitan el iPhone.
- El riesgo está acotado: el núcleo, la sincronización, la red y las claves están en Rust y no dependen de Tauri. La librería de red ya compila y funciona en macOS con chip Apple (set F). Si Tauri no sirviera en iPhone, se rehace solo la capa visual del iPhone, no la app.
- **La parte de macOS del set G se mantiene** en la fase 0 (app mínima en macOS, Secure Enclave y Touch ID): la fase 2 empareja PC y Mac.

**Qué se mueve a la fase 7.** De TT-0.02: la app mínima en iPhone, el acceso a la clave del Secure Enclave y el permiso de red local. De TT-0.06: la clave en el Secure Enclave del iPhone. De TT-0.07: compilar la librería de emparejamiento para iOS. Se hacen al empezar la fase 7, **antes** de escribir interfaz para el iPhone.

**Lo que cuesta.** Se construye la interfaz de escritorio sin saber si Tauri valdrá en iPhone. Si no vale, la interfaz del iPhone se hace aparte (por ejemplo, en Swift sobre el mismo núcleo en Rust), con más trabajo en la fase 7. Mientras tanto, conviene que la interfaz siga siendo una capa fina sobre el núcleo.

**Revisar si** Tauri 3 sale estable antes de la fase 7 (ver TT-0.02), o si se adelanta el iPhone.

### D-63 — En macOS, las claves se crean con CryptoKit y se guardan como bloque del Secure Enclave · Decidido (set G)

**Problema.** ARQ 9.2 pone las claves de identidad y de administración del Mac en el Secure Enclave. La forma habitual de guardar una clave así es el llavero, pero macOS solo lo permite a programas firmados con un perfil de Apple, que exige una cuenta de desarrollador; sin él responde -34018 (comprobado con una sonda en el set G). Además, los tests de `cargo test` son programas sueltos que no pueden llevar ese perfil.

**Opciones.**
1. El crate `security-framework`, guardando en el llavero.
2. El crate `objc2-security`, guardando en el llavero.
3. Llamadas directas a Security.framework, guardando en el llavero.
4. CryptoKit desde un archivo en Swift: el Secure Enclave entrega un bloque cifrado por él mismo, que solo ese chip sabe usar, y el programa lo guarda en un archivo.

**Elegido y por qué.** La 4, decidida por los autores (2026-11-28) tras la evaluación y la sonda.

- Funciona sin cuenta de Apple ni perfiles, también en los tests y en los programas de prueba. Las opciones 1 a 3 firman, pero no pueden guardar la clave sin el perfil.
- No entra ningún paquete nuevo: `swift-rs`, que compila la parte en Swift, ya estaba en `Cargo.lock` por Tauri.
- La protección es la misma que en Windows con el TPM, que también guarda en disco la clave cifrada por el chip: el archivo no sirve en otro Mac y la clave privada nunca sale del chip. La clave de administración exige Touch ID o la contraseña del Mac en cada firma, y eso lo aplica el Secure Enclave, no el archivo.
- Las tres claves del Mac son ECDSA P-256: en macOS no hace falta la excepción de D-60.

**Detalles para la fase 1.**
- Dónde vive el archivo: en la carpeta de datos de la app, con permisos 0600, como `device.sqlite`. Formato del set G: 8 bytes de cabecera (`ATMSE1`, uso, reservado) más el bloque.
- La firma recibe el mensaje, no un resumen (CryptoKit no admite resúmenes de fuera). Coincide con el rasgo `FirmanteIdentidad` del módulo net; Windows firma resúmenes y el rasgo común debe unificarlo.
- Cada firma de administración abre la clave con un contexto de autenticación nuevo, para que una autorización no sirva para la siguiente. Para la de identidad, que no pide nada, se puede mantener abierta (ahorra unos 2,4 ms de los 11,9 ms por firma).
- Sin Secure Enclave (Mac Intel sin chip T2, máquinas virtuales) se detecta y se dice; el plan B de ARQ 9.2 queda por decidir si se da soporte a esos Mac.
- Para compilar `platform` en el Mac hacen falta Xcode o las herramientas de línea de órdenes de Apple; desde Windows ya no se puede compilar `platform` para macOS (net sí).

**Lo que cuesta.** Swift entra en la compilación del Mac, con una frontera C entre Swift y Rust (`unsafe` acotado en `platform/src/claves/macos.rs`, D-56). Como en Windows, cualquier programa de la sesión del usuario puede usar la clave de identidad mientras esté en el equipo, cosa que ARQ 9.2 ya asume; con el llavero y una cuenta de desarrollador se podría limitar a la app.

**Revisar si** se contrata la cuenta de desarrollador de Apple (por ejemplo, para distribuir la app firmada y notarizada): entonces conviene valorar el llavero de protección de datos, que ata la clave a la firma de la app.

---

### D-64 — La identidad no viaja en el saludo TLS · Decidido (set H, ajusta TT-0.08 y D-61)

**Problema.** La revisión independiente del protocolo (RP-01) vio que, en TLS 1.3, el servidor envía su certificado antes de saber quién es el cliente. Con la identidad dentro del saludo, como se hizo en el set F, cualquier aparato de la red que se conecte al puerto recibe el ID fijo del equipo. No puede entrar, pero puede reconocerlo y saber cuándo está encendido y en casa, aunque el anuncio mDNS cambie cada hora. Contradice ARQ 9.1 ("un equipo no emparejado no recibe ni respuesta").

**Opciones.**
1. Dejar TLS como está y escribir en ARQ 9.1 y 9.3 que cualquiera que se conecte obtiene el ID del equipo.
2. TLS con un certificado efímero que no identifica a nadie. Dentro del canal, el que llama demuestra que conoce el secreto de pareja (`AUTH`), y solo entonces los dos se enseñan su identidad firmada (`IDENTIDAD`).

**Elegido y por qué.** La 2, decidida por el usuario (2026-11-28). La privacidad es prioridad del proyecto, y la 1 deja sin efecto las etiquetas rotativas de mDNS (SEC-20). Hacen falta las dos pruebas: el secreto de pareja esconde la identidad a los desconocidos, y la firma de la clave de conexión ata la conexión a la clave de identidad, que no sale del chip. Las dos van atadas al valor exportado de esa conexión TLS, así que no se pueden reenviar a otra. El chip sigue firmando una vez al día (el certificado de conexión de 24 h). Detalle en `PROTOCOLO.md` 2.2 y 2.2.1.

**Lo que cuesta.** Rehacer en la fase 2 el verificador TLS del set F (`net/src/tls.rs`) y el paso de identidades del emparejamiento (la identidad va en un mensaje, no en el certificado TLS). Dos mensajes más antes de `HELLO`. Durante una ventana de emparejamiento, el equipo que muestra el código sigue enseñando su identidad a quien se conecte a ese puerto, solo esos 5 minutos.

**Revisar si** la fase 2 encuentra un problema de rendimiento al probar los secretos de muchos pares (son pocos: uno por equipo emparejado).

---

### D-65 — Las carpetas remotas se identifican por quién las comparte, y el usuario acepta cada una · Decidido (set H)

**Problema.** La revisión independiente del protocolo (RP-05) vio que un equipo se fiaba del **primero** que le anunciaba el identificador de una carpeta (`space_id`). Un par comprometido que es miembro de una carpeta conoce su identificador y puede anunciarla antes que su anfitrión a otro equipo. Ese equipo ignoraría para siempre al anfitrión real y enviaría al impostor lo que guardara "en" esa carpeta.

**Opciones.**
1. Mantener "el primero que la anuncia" y confiar en `HOST_MOVED` o en la sustitución de `D-31` para corregirlo (no sirven: son para otra cosa).
2. Identificar cada carpeta remota por **(anfitrión, `space_id`)** y que el usuario acepte cada carpeta nueva que le comparten.

**Elegido y por qué.** La 2, decidida por el usuario (2026-11-28). Si dos equipos anuncian el mismo identificador, son dos carpetas distintas: el impostor no bloquea la real. La primera vez se muestra "«alias» quiere compartir contigo la carpeta «nombre»", con el alias que el usuario puso al emparejar (no el nombre que declara el otro). Hasta aceptar no se sincroniza nada ni se responde al anfitrión. Si ya hay otra carpeta con el mismo nombre o identificador, el aviso lo dice. Detalle en `PROTOCOLO.md` 4.1.

**Lo que cuesta.** Un clic por carpeta compartida (aviso nuevo en `INTERFAZ.md`). En el esquema, `remote_spaces` pasa a tener como clave `(host_device_id, space_id)`, y lo mismo las tablas que lo referencian (`outbox`, `witness`, `sent`, `blob_roles`) y el nombre de las réplicas.

**Revisar si** la fase 6 (nodo 24/7, traspaso de anfitrión con `HOST_MOVED`) necesita que una carpeta conserve su identidad al cambiar de anfitrión: entonces el traspaso debe mover la carpeta de una clave a otra con confirmación.

---

### D-66 — Permisos por perfiles y revisión de cambios opcional · Decidido (set H)

**Problema.** Los permisos eran siete casillas (ARQ 9.4). El usuario quiere que, tras emparejar, el equipo que comparte decida de forma sencilla si su carpeta es solo de lectura y descarga o también admite cambios y archivos nuevos. La revisión del protocolo (RP-11) pedía además definir qué permite cada bit.

**Opciones.**
1. Dejar las siete casillas.
2. Perfiles sobre los bits existentes, con una opción "Avanzado".
3. Perfiles y además separar "añadir archivos nuevos" de "modificar los existentes" (un bit nuevo), para un perfil tipo buzón.

**Elegido y por qué.** La 2, decidida por el usuario (2026-11-28): añadir y modificar son el mismo permiso (`escribir`). Perfiles: **Solo ver** (1), **Leer y descargar** (3, por defecto), **Añadir y modificar** (7), **Editar** (15: más renombrar y mover) y **Control total** (63: más papelera y restaurar). `auditar` es una casilla aparte. Y un interruptor por miembro: **revisión automática** (por defecto) o **revisar antes de aplicar**, que deja toda propuesta de ese miembro pendiente de aprobación, con el mismo mecanismo que ya usan las entradas protegidas. Detalle en `PROTOCOLO.md` 1.9.

**Lo que cuesta.** Un campo más, firmado, en el registro de miembro (`review_changes`) y en `SPACE_STATE`. La pantalla de permisos de `INTERFAZ.md` pasa a perfiles.

**Revisar si** aparece la necesidad de un perfil "buzón" (aportar sin poder modificar lo existente): entonces habría que separar `escribir` en dos bits (opción 3).

---

### D-67 — Los justificantes se firman con la clave de operación · Decidido (set H, ajusta ARQ 9.2)

**Problema.** ARQ 9.2 ponía los justificantes (ARQ 9.5, `D-29`: "apliqué tu cambio en la revisión N", "recibí el catálogo") en la clave de identidad, que vive en el chip. El protocolo (set H) da un justificante por cada propuesta aplicada: con unos 12 ms por firma en el TPM o el Secure Enclave (TT-0.06), 5 000 cambios serían un minuto solo en firmas.

**Opciones.** Clave de identidad, una por justificante; clave de identidad con justificantes por lotes; clave de operación.

**Elegido y por qué.** La clave de **operación**, decidida por el usuario (2026-11-28): está en memoria (0,08 ms por firma), la certifica la identidad cada 24 h y el justificante lleva su certificado, así que sigue siendo atribuible al equipo. Proteger la de identidad no aporta aquí: un programa con la sesión abierta puede usar las dos. Detalle en `PROTOCOLO.md` 5.4.

**Lo que cuesta.** La tabla de claves de ARQ 9.2 cambia: la identidad firma certificados, puntos de control y avisos de revocación; la operación, propuestas y justificantes.

**Revisar si** la clave de operación pasa a otro sitio menos protegido que la memoria del proceso.

---

### D-68 — Cuando el registro del anfitrión no cuadra: se sincroniza y se avisa · Decidido (set H, revisa D-53)

**Problema.** `D-53` dejaba la carpeta en solo lectura hasta que el usuario decidiera, cada vez que el registro del anfitrión no continuaba lo que el miembro había visto. Pasa en manipulaciones, pero también en restauraciones legítimas de una copia de seguridad, y bloquear la carpeta en ese caso es molesto.

**Opciones.** Solo lectura hasta que decida el usuario (`D-53`); sincronizar sin decir nada; sincronizar y avisar.

**Elegido y por qué.** Sincronizar y avisar, decidido por el usuario (2026-11-28). El miembro guarda como prueba las dos firmas del anfitrión (lo que vio y lo nuevo), publica la réplica nueva y sigue trabajando. En la carpeta aparece un aviso que no se cierra solo, con "Ver qué cambió" y "Dejar de confiar". La carpeta no se bloquea, pero el cambio queda probado y a la vista. Detalle en `PROTOCOLO.md` 6.3.

**Lo que cuesta.** Un anfitrión comprometido puede reescribir lo que el miembro vio y el miembro lo acepta; solo queda la prueba y el aviso. La defensa pasa a depender de que el usuario mire el aviso.

**Revisar si** se ve que el aviso se ignora, o si aparece un caso en que aceptar el historial nuevo cause pérdida de datos en el miembro.

---

### D-69 — Sustituir un archivo en dos pasos, con el diario de intenciones · Decidido (set I)

**Problema.** Antes de que una propuesta de un miembro sustituya un archivo, el anfitrión comprueba que nadie lo ha editado en disco sin que la app lo haya procesado todavía (DUD-38): si no, la sustitución destruiría esa edición. ARQ 6.4 lo hacía en dos renombrados: apartar el archivo actual, comprobar que es el esperado y colocar el nuevo. La prueba de TT-0.03 usó un solo renombrado y dejó la pregunta abierta: si el proceso muere entre los dos renombrados, la ruta queda vacía, y el reconciliador podría verlo como un borrado.

**Opciones.**
1. Un solo renombrado, comprobando antes tamaño, fecha e identificador del archivo. Es atómico, pero entre comprobar y sustituir queda un instante en el que otro programa podría escribir.
2. Dos renombrados (apartar y colocar), con el diario de intenciones anotando el apartado antes de hacerlo y cerrándolo al arrancar.

**Elegido y por qué.** La 2, decidida por el usuario (2026-11-28). Comprobar el archivo ya apartado es lo único que no deja hueco a una edición de última hora, que es lo que protege DUD-38. El hueco que crea (la ruta vacía si el proceso muere) lo cierra el diario: al arrancar, antes del escaneo inicial, cada intención abierta se termina (si el nuevo ya está colocado) o se deshace (el apartado vuelve a su sitio). Detalle en ARQ 6.4.

**Lo que cuesta.** Un renombrado más por sustitución (en Windows, unos 3 ms con picos de 200 ms por el antivirus, fuera de la fase corta) y que el arranque resuelva las intenciones antes de escanear. La prueba de apagado de la fase 1 (`H-15`) tiene que matar el proceso también entre los dos renombrados.

**Revisar si** la prueba de apagado encuentra un caso en que el diario no puede decidir (por ejemplo, el archivo apartado ya no está), o si Windows ofrece una forma atómica de sustituir comprobando a la vez.

---

### D-70 — El espacio de los archivos y el coste de gestionarlos, siempre a la vista · Decidido (set I, idea del usuario)

**Problema.** Atmosphere ocupa disco además de los propios archivos: el historial, la papelera, la base de datos con la lista y el registro, y algunos temporales (H-22). Hasta ahora eso solo se veía al abrir el resumen de una carpeta o los ajustes. El usuario quiere saber en todo momento cuánto ocupan sus archivos y cuánto le cuesta que Atmosphere los gestione, que es justo lo que decide si la app le ahorra disco o se lo gasta.

**Opciones.**
1. Dejarlo en los paneles (V-02-E16, V-13-E04), como estaba.
2. Mostrarlo siempre, en la barra de estado, con el desglose a un clic, y también por archivo.

**Elegido y por qué.** La 2, decidida por el usuario (2026-11-28). La barra de estado dice siempre, de la carpeta en la que se está, «archivos 120 GB · gestión 3,4 GB (2,8 %)»; fuera de una carpeta, el total. El desglose separa historial, papelera, lista y registro, y temporales. En una carpeta de otro equipo, lo que ocupa allí y lo que ocupa en este equipo (descargado y gestión). Al seleccionar un archivo, lo que ocupa su historial. Las cifras salen de lo que el índice ya guarda (tamaño de paquetes, archivos enteros y base), así que mantenerlas al día no cuesta nada. Detalle en INTERFAZ V-15-E03, V-02-E05 y V-02-E16, y en ARQ 6.1.

**Lo que cuesta.** El historial de un archivo no es una cifra exacta y única, porque sus versiones comparten trozos entre sí y a veces con otros archivos. Se muestra lo que ocupan sus versiones contando una vez los trozos compartidos entre ellas, y se avisa si hay trozos compartidos con otros archivos (borrar este archivo no liberaría esa parte). Calcularlo exige recorrer sus versiones al seleccionarlo.

**Revisar si** el cálculo por archivo resulta lento con miles de versiones (entonces, guardar el total por archivo en el índice), o si el usuario quiere también "cuánto se liberaría al borrar" como cifra aparte.

---

## Parte 12 — Lo que se decide al construir la fase 1

### D-71 — La clave de administración se crea al emparejar, no en el primer arranque · Decidido (set A de la fase 1)

**Problema.** La tabla `identity` exigía la clave pública de administración desde que existe el equipo, así que el asistente del primer arranque (V-11) tendría que crearla. En Windows es una clave de Windows Hello (`D-60`): crearla pide el PIN o la huella, y sin Hello configurado no se puede. Pero en la fase 1 ninguna acción la usa: firma emparejamientos, revocaciones y permisos (ARQ 9.2), que llegan en la fase 2.

**Opciones.**
1. Crearla en el asistente: un paso más con el diálogo de Hello. Sin Hello configurado, no se termina el asistente ni se usa la app.
2. Crearla la primera vez que haga falta, al emparejar el primer equipo. Hasta entonces `admin_public_key` queda vacía.

**Elegido y por qué.** La 2, decidida por el usuario (2026-12-10). La app de la fase 1 funciona en un equipo sin Windows Hello, y el usuario ve el diálogo de presencia cuando tiene sentido (al emparejar), no en un asistente donde aún no significa nada. No se pierde seguridad: sin la clave no se puede firmar ningún registro de pares o permisos, y el núcleo ignora los que no llevan firma (MODELO-DATOS 4.2). Esquema v1.3: `identity.admin_public_key` admite `NULL` (migración 3 de `device.sqlite`, MODELO-DATOS 4.5).

**Lo que cuesta.** La fase 2 tiene que crear la clave dentro del flujo de emparejar (V-08), con su error propio si Hello no está configurado, y guardarla en `identity` antes de firmar el primer registro.

**Revisar si** alguna acción de las fases 1 a 3 llega a necesitar presencia del usuario antes de emparejar.

### D-72 — Los Mac sin Secure Enclave no son compatibles, por ahora · Decidido (set A de la fase 1)

**Problema.** ARQ 9.2 prevé un plan B para equipos sin chip de seguridad: guardar la identidad en el almacén seguro del sistema. En Windows es el almacén de claves con DPAPI y ya está hecho (TT-0.06). En macOS sería el llavero, y quedó pendiente decidir si merece la pena (TT-0.06, «Sin Secure Enclave»). Tienen Secure Enclave todos los Mac con chip de Apple y los Intel con chip T2 (de 2018 en adelante); no lo tienen los Intel anteriores ni, en general, las máquinas virtuales.

**Opciones.**
1. Dar soporte con el llavero: más código, otra forma de guardar la clave y menos protección (la clave queda cifrada con la cuenta del usuario, no en un chip).
2. No dar soporte por ahora: en un Mac así, la app explica que no es compatible.

**Elegido y por qué.** La 2, decidida por el usuario (2026-12-10). Los Mac de la casa tienen chip de Apple y el plan B añadiría una forma de guardar la clave más débil solo para equipos de hace más de siete años. `atmosphere-platform` devuelve `NoCompatible` con la explicación (`claves::identidad`).

**Lo que cuesta.** Un Mac Intel anterior a 2018 de la familia no podrá usar Atmosphere. Las pruebas de macOS en máquinas virtuales (sin Secure Enclave) se saltan los tests del chip, como ya hacían.

**Revisar si** aparece en casa un Mac sin Secure Enclave que haga falta usar, o si la fase 7 (iPhone) pide un plan B común.

### D-73 — El aviso de disco sin cifrar llega en la fase 1, leyendo la propiedad del Explorador · Decidido (set A de la fase 1)

**Problema.** El plan ponía la comprobación del cifrado de disco en la fase 5, pero ARQ 9.6 dice que se comprueba al arrancar y en cada volumen, y HU-1.03 la pide ya (PA-03). Además, la consulta oficial de BitLocker (WMI, `Win32_EncryptableVolume`) exige ser administrador, y la app no se ejecuta como tal.

**Opciones.**
1. Esperar a la fase 5.
2. Adelantar a la fase 1 solo el aviso (A-10, EE-07, V-13-E02), leyendo la propiedad del shell `System.Volume.BitLockerProtection`, que es la que usa el Explorador para mostrar el candado a cualquier usuario.

**Elegido y por qué.** La 2, decidida por el usuario (2026-12-10), como recomendaba PA-03. Es barato y cambia desde el primer día lo que el usuario sabe de su riesgo. La propiedad no está documentada: solo se interpretan sus valores conocidos (1, 3 y 5, cifrado; 2, sin cifrar) y cualquier otro se muestra como «No se puede comprobar», nunca como aviso falso ni como «todo bien» falso (`platform::volumen`).

**Lo que cuesta.** Depender de una propiedad no documentada, que Windows podría cambiar. FileVault en macOS queda como «No se puede comprobar» hasta la versión de Mac.

**Revisar si** una actualización de Windows cambia los valores de la propiedad (el test de cada valor lo detectaría en el PC), o al hacer la versión de macOS.

### D-74 — Cada set trae sus tests de integración, completos, sin atajos y que cuentan lo que hacen · Decidido (usuario, 2026-12-11)

**Problema.** `D-57` pide que cada historia traiga sus tests, pero cada uno prueba su pieza: el núcleo con una identidad en memoria, la interfaz con datos de ejemplo. Una funcionalidad puede pasar todos sus tests unitarios y fallar al juntarse con lo demás: el chip de verdad, la base en disco, un reinicio de la app.

**Opciones.**
1. Confiar en los tests de cada historia y en la comprobación a mano del usuario.
2. Que cada set añada tests de integración que recorran sus funcionalidades juntas, como las usaría la app.

**Elegido y por qué.** La 2, decidida por el usuario (2026-12-11). Reglas:

- **Completos:** recorren las historias del set de principio a fin y juntas, por la misma capa que usa la ventana (`app::nucleo` desde el set A), incluido cerrar y volver a abrir la app.
- **Sin atajos:** nada simulado que cambie el resultado. Chip de seguridad, disco, bases de datos y sistema de verdad; nada de identidades en memoria ni respuestas fijas. Solo se aísla lo necesario para no tocar los datos reales del equipo: otra carpeta de datos y otro nombre de clave. Si el equipo no puede hacer la prueba, el test lo dice en grande y no cuenta como pasada (`SALTADO`).
- **Cuentan lo que hacen:** cada paso se escribe en la consola (qué se hace y qué se comprueba, con su resultado), para que quien lo ejecute vea lo que se ha probado sin leer el código.
- **Impecables:** comprueban resultados exactos, no «que no falle». Prueban también lo que no debe pasar (saltarse un paso, una clave borrada…), dejan el equipo como estaba aunque fallen y no dependen del orden ni de otras pruebas.
- Van en la batería del set, `<módulo>\tests\fase<n>_set_<letra>.rs`, que lanza `.\pruebas -Modo Completas -Fase <n> -Set <letra>` (con `--nocapture`).

**Lo que cuesta.** Más código de pruebas por set, que la capa de la app se pueda usar sin ventana (`app::nucleo`) y más tiempo de máquina al cerrar cada set.

**Revisar si** alguna batería tarda tanto que deja de lanzarse al cerrar el set: entonces, partirla, no recortarla.

### D-75 — Crear una carpeta compartida: una sola revisión, el selector desde el núcleo y sin carpetas del sistema · Decidido (usuario, set B de la fase 1, 2026-12-11)

**Problema.** Al montar HU-1.04 quedaban tres cosas por decidir: cómo se guarda el alta de una carpeta que ya tiene miles de archivos, cómo se elige la carpeta sin que la ventana toque rutas (ARQ 9.8) y si, además de lo que pide A-18, se rechazan las carpetas del sistema.

**Opciones.**
1. Alta: (a) una revisión por archivo, o (b) una sola revisión para toda la carpeta.
2. Selector: (a) el plugin oficial de Tauri (`tauri-plugin-dialog`), o (b) el selector de Windows con código propio.
3. Carpetas del sistema: (a) solo lo de A-18, o (b) rechazar también la de Windows, las de programas y la de datos de programas, y la carpeta de datos de Atmosphere.

**Elegido y por qué.** Decidido por el usuario (2026-12-11), lo recomendado en las tres:

- **1b.** El alta es **una sola revisión** (seq 1) con una operación (`op_id` en `applied_ops`) y una entrada `crear` en el registro. Por debajo entra en lotes de 5.000 elementos, cada uno en su transacción, para que la carpeta se navegue mientras se lee (ESC-09); la intención `alta_inicial` queda abierta hasta el final. Si la app se cierra a mitad, al abrirla el alta continúa donde iba, sin duplicar nada. Miles de revisiones no dirían nada a nadie y harían más lenta el alta y el historial.
- **2a.** El plugin oficial, **llamado solo desde Rust**: la ventana no recibe ningún permiso de plugins y nunca manda una ruta; recibe el texto de la ruta elegida y las comprobaciones. Trae `rfd` (que en Windows usa el selector del sistema) y `tauri-plugin-fs` (se compila, no se registra).
- **3b.** También se rechazan, dentro o conteniéndolas, la carpeta de Windows, las de programas (64 y 32 bits), la de datos de programas y la carpeta de datos de Atmosphere, preguntadas a Windows (HU-1.54).

Para probar el rechazo de un disco que no es NTFS, la batería crea un disco virtual FAT32 con `diskpart` (test de administrador).

**Lo que cuesta.** La historia no distingue el orden en que entraron los archivos al compartir. Dos paquetes más en `Cargo.lock`. No se puede compartir la carpeta de usuario entera (contiene la de datos de Atmosphere).

**Revisar si** alguien necesita compartir su carpeta de usuario entera, o si el plugin de Tauri cambia de forma que obligue a darle permisos a la ventana.

### D-76 — Preparar el historial: textos grandes, binarios sin firma, varios hilos y lo que ocupa · Decidido (set C de la fase 1, 2026-12-11)

**Problema.** Al montar HU-1.06 y HU-1.10 quedaban por decidir cuatro cosas: qué hacer con un texto de entre 5 y 50 MB (ARQ 6.3 proponía tratarlo como documento desde 5 MB, lo que le quitaba la copia anticipada), cómo leer 20 GB en menos de 10 minutos (en frío con Defender se midieron 24-35 MB/s), dónde ver el avance, y con cuántos datos probarlo.

**Opciones y elegido.** El usuario no contestó a las preguntas (2026-12-11) y se tomaron las recomendadas, que se pueden cambiar:

1. **Texto de 5 a 50 MB:** sigue siendo **texto con copia anticipada** hasta el umbral de archivo grande (50 MB). El umbral de 5 MB (`space.text_threshold`) solo quita las diferencias línea a línea, que es lo caro. Por encima de 50 MB, texto sin copia (`storage = none`).
2. **Varios hilos:** hasta 4 hilos leen, detectan el tipo, calculan la huella y trocean y comprimen los textos; **un solo escritor** guarda (P2). Lotes de 32 MB o 2 000 archivos, un `fsync` por lote. Se puede pausar entre archivo y archivo.
3. **Avance:** la vista **Tareas y transferencias** (V-12) en su versión de la fase 1, la barra de estado y la franja de la carpeta.
4. **Batería con 20 GB de verdad** (50 000 archivos), en el disco de las pruebas; si no hay 25 GB libres, se salta y lo dice.

Además, decidido al hacerlo:

- **Un binario sin firma conocida** (ni Office, ni PDF, ni foto, vídeo o comprimido) es **documento**, no asset: el enlace duro no cuesta nada y conserva versiones; tratarlo como asset las perdería.
- **El enlace duro va en `whole\<huella>`**: dos documentos iguales comparten uno.
- **Lo que ocupa la gestión (`D-70`)** sale del índice: paquetes, archivos enteros que ya no son el actual de nadie, `space.sqlite` y su `-wal`, y `staging\`. No cuenta los enlaces que comparten disco con un archivo de la carpeta ni el `-shm` de SQLite (índice en memoria que aparece y desaparece al abrir y cerrar).

**Lo que cuesta.** Un texto de 40 MB que cambia mucho ocupa historial; los textos no se purgan. Si un programa escribe encima de un documento, su enlace cambia con él (aceptado en `D-58`). Mientras la app no sepa que se ha borrado un documento de la carpeta, su enlace ocupa sin que la cifra lo diga (lo verá el reconciliador del set E).

**Revisar si** el usuario prefiere otra opción en alguno de los cuatro puntos, o si la medida en frío con una carpeta real (`tt011_indexacion_de_una_carpeta`) no llega a los 10 minutos con 4 hilos.

---

### D-77 — Análisis al compartir, antivirus y reglas: cómo se hacen · Decidido (set D de la fase 1, 2026-12-13)

**Problema.** Al montar HU-1.07, HU-1.08 y HU-1.09 había que decidir dónde se guarda que algo está ignorado, qué se hace con los nombres que darán problemas, si «Siguiente» espera al antivirus y qué entra en el catálogo de lo que se ignora al crear.

**Opciones y elegido.** El usuario eligió las recomendadas (2026-12-11):

1. **Migración 3 de `space.sqlite`:** columna `entries.excluded` (0/1) e índice `entries_excluded`. Se marca la entrada que casa con una regla «excluir» **y todo lo que tiene dentro**, para que los recuentos, la lista y la preparación del historial lo salten sin recorrer el árbol. Para los miembros es una retirada solo de la entrada más alta (`entry_revs` con `deleted = 1` y una entrada «retirar» en el registro), y al quitar la regla, una «restaurar» (`D-54`).
2. **Nombres que darán problemas en otros equipos: solo se muestran** en el análisis, con el motivo y un nombre propuesto. Corregirlos desde la app llega con HU-1.24 (set J).
3. **«Siguiente» no espera al antivirus.** Defender (`MpCmdRun.exe`, solo informar) sigue en segundo plano; su resultado se queda con la carpeta compartida creada y se ve en el panel y en Tareas. La actividad lo registrará en el set I. Si se cancela el asistente o se cierra la app, se para.
4. **Lo ignorado al crear entra solo como su carpeta (o archivo) más alto**, con `excluded = 1`, sin leer su contenido. Si después se quita la regla, se lee entonces y se prepara su historial.

Además, decidido al hacerlo:

- **Patrones** parecidos a `.gitignore`, sin distinguir mayúsculas: un nombre o `*.log` casa en cualquier nivel; con `/` al final, solo carpetas; con `/` dentro o al principio, la ruta desde la raíz; `*`, `?` y `**`. Manda **la primera regla que casa** con el elemento o con una carpeta que lo contiene. Un patrón vacío, con `..` o repetido se rechaza.
- **La plantilla de código** es la de ARQ 6.5 (`node_modules/`, `target/`, `build/`, `dist/`, `.venv/`, `__pycache__/` → excluir; `.git/` → sin historial). Se ofrece cuando hay `.git`, `package.json`, `Cargo.toml`, `pyproject.toml` y similares. Aceptada, se guardan **todas** sus reglas, también las de carpetas que aún no existen. Las «exclusiones sugeridas» de ARQ 6.5 (`*.pst`, `*.vhdx`…) no se ofrecen todavía.
- **Archivos sensibles:** carpetas `.ssh` y `.gnupg`; claves (`*.pem`, `*.key`, `*.p12`, `*.pfx`, `*.ppk`, `id_rsa*`, `id_ed25519*`, `id_ecdsa*`); credenciales (`.env`, `.env.*`, `credentials*`); archivos de contraseñas (`*.kdbx`…) y carteras. Cada uno propone una regla «excluir» por su ruta (`/claves/servidor.pem`), marcada por defecto.
- **Ubicación en la nube:** se avisa si alguna carpeta de la ruta se llama como las que crean OneDrive («OneDrive», «OneDrive - …»), Dropbox o iCloud.
- **Archivos de OneDrive y otros servicios de la nube:** un archivo descargado que el servicio marca con su etiqueta de reanclaje (`0x9000_x01A`) es un archivo normal y se lee. Hasta ahora el recorrido lo tomaba por un enlace y lo saltaba. Los que están solo en la nube se siguen sin leer y se cuentan aparte (ARQ 6.5).
- **«Sin historial»** guarda la huella del archivo, pero no su contenido (`storage = none`). Que no acumule versiones al modificarlo se comprobará cuando la app detecte los cambios hechos en disco (set E).
- **«Afecta a»** cuenta lo que hay en el catálogo. Lo ignorado al crear cuenta como un solo elemento, porque su contenido no se ha leído.
- **Cambiar las reglas** no se puede mientras la carpeta se está leyendo. Con la preparación del historial en marcha, sí: si llegan archivos nuevos, da otra vuelta.

**Lo que cuesta.** Una columna más en `entries`, que hay que poner a 1 en todo un subárbol al ignorarlo (una sola transacción). El análisis recorre la carpeta entera una vez antes de crearla, y después el alta la vuelve a recorrer. Defender puede tardar minutos en una carpeta grande, y su resultado solo dura lo que la sesión hasta el set I.

**Revisar si** recorrer dos veces tarda demasiado con carpetas muy grandes (se podría reutilizar el inventario del análisis), o si hace falta guardar el resultado del antivirus antes del set I.

---

### D-78 — Versionar lo que cambia en el disco: cómo se hace · Decidido (set E de la fase 1, 2026-12-14)

**Problema.** HU-1.12 y HU-1.13 piden que cada guardado desde otro programa sea una versión y que guardar sin cambios no lo sea. Borrar y renombrar desde el Explorador son de los sets J y K, la pantalla del historial del F y lo que cambia con la app cerrada del H. Había que decidir qué se hace mientras tanto con lo nuevo, lo borrado y lo renombrado; cómo se comprueba que una versión anterior se puede abrir; y si al abrir la app se mira lo que cambió con ella cerrada.

**Opciones y elegido.** El usuario eligió las recomendadas (2026-12-14):

1. **Lo nuevo entra** (como en el alta, y después se prepara su historial). **Lo borrado o renombrado se queda en la lista** con el estado «No está en el disco» (`disk_state.status = 'ausente'`), sin papelera ni revisión, hasta los sets J y K.
2. **Abrir una versión anterior:** en este set lo comprueba la batería, que reconstruye cada versión desde el almacén y la compara con lo escrito. Abrirla desde la ventana llega con el historial del set F.
3. **Lectura completa al abrir la app**, la misma que cuando Windows pierde avisos: se recorre la carpeta con las reglas y se compara con la lista (tamaño, fecha e identificador). El diario USN y la cifra de 10 s con 100.000 archivos quedan para el set H (HU-1.21).

Además, decidido al hacerlo:

- **Vigilancia:** un hilo por carpeta compartida, armado **antes** del alta y de la lectura al abrir (TT-0.04). Avisos de `ReadDirectoryChangesW` (1 MB de búfer) → rutas sin duplicados → **2 s sin avisos** → grupos de **hasta 500** → una revisión y una transacción (ARQ 6.4.1). Mientras se lee la carpeta (alta, o lo que vuelve al quitar una regla), solo se juntan. Fuera de Windows (hasta que el Mac tenga FSEvents), una lectura completa cada 3 s.
- **Comparar primero sin leer:** tamaño, fecha e identificador. Solo si cambian se calcula la huella; con la misma, no hay versión (HU-1.13).
- **Guardado «seguro»** (Word, muchos editores): se mira la ruta cuando lleva 2 s quieta, así que es el mismo archivo con una versión más, aunque cambie su identificador. Los temporales (`~$*`, `*.tmp`) no entran.
- **Documento reescrito en el mismo archivo:** su versión anterior compartía el contenido con su enlace en `whole\` (set C), así que se ha perdido. Pasa a «contenido no conservado» (`storage = none`) y se quita el enlace, en vez de fingir que sigue guardada. Un guardado con archivo nuevo (Word) la conserva.
- **«Sin historial»:** versión con su huella y sin contenido. Cierra la casilla pendiente de HU-1.09.
- **Registro:** una entrada `nueva_version` por versión y una `crear` por cada entrada nueva más alta.
- **Un cambio que no se deja leer** (en uso, o cambiando mientras se lee) se reintenta cada 2 s, hasta 30 veces. El estado «en uso» o «no deja de cambiar» en la ventana es de HU-1.25.
- **`synchronous` para los cambios de origen disco: se queda `FULL`** (usuario, 2026-12-15; lo cambia `D-94` para lo nuevo y lo renombrado). Medido en el PC con 5.000 cambios a la vez (`pruebas-2026-12-14_213956`): con `FULL`, interfaz p95 39 ms y máximo 114 ms, todo guardado en 4,6 s; con `NORMAL`, p95 57 ms y máximo 344 ms, en 5,0 s. No aparecieron las pausas de varios segundos de TT-0.11, y `NORMAL` puede perder los últimos grupos si se va la luz. El escritor conserva la opción (`Cola::sincronia_disco_normal`), apagada.

**Lo que cuesta.** Un hilo por carpeta compartida y una lectura completa al abrir la app (en el set H se medirá con 100.000 archivos). Las versiones de documentos reescritos en su sitio se pierden; es la limitación conocida de los enlaces duros (D-58).

**Revisar si** la lectura completa al abrir tarda demasiado con carpetas grandes (set H: diario USN), o si `NORMAL` pasa a ser el modo por defecto.

---

### D-79 — Historial y diferencias: cómo se guardan los documentos y cómo se compara · Decidido (set F de la fase 1, 2026-12-15)

**Problema.** HU-1.14, HU-1.15 y HU-1.16 piden ver el historial de cualquier archivo, comparar dos versiones de texto y recuperar versiones de documentos. Quedaba por decidir, con medidas (hallazgo 0 de TT-0.05), si las versiones de los documentos se guardan enteras en `whole\` (`D-58`) o por bloques; qué se usa para comparar textos; y dónde se guarda cuántas versiones de cada documento se conservan (`D-59`).

**Opciones y elegido.** El usuario eligió las recomendadas (2026-12-15):

1. **Medir con documentos de verdad antes de decidir.** Sin Office en el PC, el usuario instaló LibreOffice y guardó un `.docx` 6 veces con cambios pequeños. La medida la hace `core/examples/documentos.rs`, que lee las versiones de una carpeta compartida (en modo lectura, sin migrar la base, con la app abierta) y calcula lo que ocuparían enteras, por bloques al llegar y como enlace que pasa a bloques al sustituirse:

   | `PruebasLibreOffice.docx`, 6 versiones | Enteras (ahora) | Bloques al llegar | Enlace y bloques al sustituirse |
   |---|--:|--:|--:|
   | Bloques de 16 KB de media | 257 KB | 280 KB | 216 KB |
   | Bloques de 64 KB de media | 257 KB | 338 KB | 256 KB |

   LibreOffice escribe un archivo nuevo al guardar, así que **no se perdió ninguna versión**; cada guardado vuelve a comprimir el zip entero, así que los bloques nuevos por versión fueron 63 de 83 KB (16 KB de media) y los bloques ahorran poco. El PDF editado con el Bloc de notas, que escribe encima del mismo archivo, **perdió 5 de 6 versiones** (la limitación conocida de `D-58`). En toda la carpeta compartida, guardar por bloques los 236 MB de documentos actuales costaría 65 MB más.

   **Elegido: enteros, como ahora** (usuario, 2026-12-15): la versión actual no ocupa nada, se conservan las últimas `binary_versions_kept` y Office y LibreOffice no pierden versiones. Se vuelve a medir si aparece un Office de verdad (TT-0.05 midió un 2-9 % por versión con Word y PowerPoint) al hacer HU-1.18 (set G).
2. **Diferencias con la librería `similar`** (3.3, Apache-2.0; solo `std`, `text` e `inline`): líneas con Myers y un tope de tiempo; dentro de una línea modificada, la parte cambiada por caracteres. Lo propio está en `core::diferencias`: UTF-8 con y sin marca y UTF-16 LE/BE con marca; finales CRLF, LF, CR o mezclados, que no cuentan como cambio (si solo cambian ellos: «Solo cambian los finales de línea (CRLF → LF).»); por encima de `space.text_threshold` (5 MB) o sin codificación reconocida, la tabla de datos de los documentos (V-03-E13).
3. **Migración 4 de `space.sqlite` ahora:** `space.binary_versions_kept` (10 por defecto, 0 = todas, nunca negativo). Al llegar una versión de un documento que lo supera, la más antigua con contenido pasa a `storage = 'none'`, se quitan su fila de `contents` y su archivo de `whole\` y el registro lleva una entrada `purgar` («ruta (vN)»), dentro de la misma revisión. Cambiarlo desde la ventana llega con el set G.

Además, decidido al hacerlo:

- **Leer sin parar al escritor:** `Almacen::para_leer` y `Lector::solo_lectura` abren `space.sqlite` en modo lectura y **sin migrar** (`db::open_lectura`); una base más nueva que el programa se rechaza. Migrar es cosa del escritor.
- **Cifras de líneas:** se calculan al abrir el historial, fuera de la cola, con 200 ms por versión y un segundo en total (ARQ 6.3), y se guardan con `Cola::anotar_cifras` (dato derivado, no es una revisión). Las que no da tiempo a calcular se calculan la vez siguiente.
- **Comparar:** 2 s como mucho para emparejar líneas; si se pasa, la comparación es correcta pero puede no ser la más corta y se dice.
- **«Abrir esta versión»:** una copia en `versiones-abiertas\` de la carpeta de datos de la app, con el nombre «informe (v3, solo lectura).md» y el atributo de solo lectura, abierta por el Explorador de Windows con su programa. Las copias de más de un día se borran al arrancar. **«Guardar una copia…»:** el diálogo de guardar de Windows se abre desde el núcleo (la ruta no pasa por la ventana, ARQ 9.8), con el nombre «informe (v3).md»; se escribe un temporal al lado y se renombra encima.
- **Versión sin contenido, con su motivo:** «purgada» (más de las que se conservan) o «sobrescrita» (un programa escribió encima del archivo), por la entrada `purgar` del registro.
- **Restaurar** (V-03-E06, E14) se ve deshabilitado hasta el set G.

**Lo que cuesta.** Las versiones de documentos que un programa reescribe en el mismo archivo se siguen perdiendo, ahora con su motivo a la vista. Una dependencia más (`similar`, sin dependencias propias con esas funciones).

**Revisar si** aparece un programa de uso habitual que escriba encima de sus documentos, o si Word guardado por Word ocupa por bloques mucho menos que entero (HU-1.18, set G).

---

### D-80 — Restaurar en dos pasos y ráfagas de guardados · Decidido (set G de la fase 1, 2026-12-15)

**Problema.** HU-1.17 pide volver a una versión anterior y HU-1.25 que se vea cuándo un archivo está en uso o no deja de cambiar. Había que decidir qué pasa con una restauración que espera a que otro programa suelte el archivo si se cierra la app, cómo se sustituye el archivo, y qué hacer con un archivo que se guarda muchas veces seguidas (al proponer «cambia sin parar», el usuario propuso una regla mejor).

**Opciones y elegido.** El usuario eligió (2026-12-15):

1. **Una restauración en espera sigue al volver a abrir la app:** queda en el diario de intenciones (`intents`, `kind = 'restaurar'`, paso 0) y un hilo por carpeta (`atm-restaurar`) la reintenta cada vez más espaciado (1, 2, 4… 30 s) hasta que se completa o se cancela (A-13).
2. **Siempre en dos pasos (`D-69`):** el contenido se escribe antes en un temporal junto al archivo; el escritor apunta la intención, **aparta** el archivo actual, comprueba que es el que esperaba (tamaño y fecha de `disk_state` y la huella de la versión actual; hasta 64 MB) y **coloca** el temporal. Si no era el esperado, lo devuelve, se guarda antes ese cambio como versión (`DUD-38`) y se vuelve a intentar. Al abrir la cola, antes de leer la carpeta, una restauración cortada entre apartar y colocar se termina o se deshace. Un solo camino que probar.
3. **Ráfagas, siempre y con umbral, configurable por archivo o carpeta** (idea del usuario): si un archivo se guarda desde otro programa más de 5 veces en un minuto, mientras dure la ráfaga queda **una versión por minuto, la última de ese minuto**; el archivo del disco tiene siempre lo último. Los guardados normales siguen siendo una versión cada uno. El umbral es `space.burst_threshold` (5) y cada regla de la carpeta puede cambiarlo para lo que casa con su patrón (`rules.burst_threshold`: un número, o 0 para no agrupar nunca), en la migración 5 de `space.sqlite`. Un archivo que no se queda quieto nunca también se guarda una vez por minuto. Si la ráfaga o los cambios duran más de 5 minutos, «Cambia sin parar».
4. **El autoguardado de 10 minutos (`D-36`) pasa a ser la opción «Ahorrar espacio», apagada** (set H).
5. **La batería espera los tiempos de verdad** (un minuto por ráfaga, cinco para «cambia sin parar»).

Además, decidido al hacerlo:

- **El restaurado es una copia**, nunca un enlace a `whole\`: editarlo en su sitio estropearía la versión de la que viene. Lo que ocupa el historial cuenta ese contenido aunque sea el actual (`Lector::ocupacion`).
- **«En uso»** al restaurar: un renombrado que Windows rechaza por uso compartido o bloqueo (32, 33, 1224, y 5 como en TT-0.03). Al leer: un archivo abierto en exclusiva. En los dos casos el estado se pone sin revisión (`Cola::marcar_estado`) y lo que se lee se reintenta cada vez más espaciado (2, 4, 8, 16 y 30 s), sin rendirse (antes, 30 intentos).
- **Cuándo se mira cada ruta** lo decide `app::nucleo::ritmo`, lógica pura con pruebas de tiempos inventados: 2 s sin avisos y fecha en el disco de hace más de 2 s (para las lecturas completas, sin avisos); los guardados se cuentan cada vez que la ruta se queda quieta.
- **Morir a mitad**, en las pruebas: con la función `fallos` de `core` (solo en las dependencias de pruebas de `app`), `ATM_MORIR_EN` hace que el proceso aborte de verdad en un punto (`restaurar-apartado`, `restaurar-colocado`).
- **Registro:** una entrada `restaurar` («ruta (v3 → v6)»), una revisión y una fila en `applied_ops`.
- **«En uso» al leer, en Windows:** mientras otro programa escribe por un manejador abierto, Windows no avisa ni cambia el tamaño y la fecha que se leen de la carpeta, así que la app no se entera hasta que lo cierra. Lo que sí se ve es lo de un programa que guarda y se queda el archivo abierto en exclusiva: «En uso» hasta que lo suelta (lo comprobó la batería en el PC, 2026-12-16).

**Lo que cuesta.** Un hilo más por carpeta mientras hay restauraciones esperando. Restaurar un documento grande copia su contenido. En una ráfaga, los guardados intermedios no quedan en el historial (sí el último de cada minuto).

**Revisar si** el umbral de 5 resulta corto para algún programa de uso habitual (se cambia con una regla), o si conviene poder cambiar el de la carpeta desde la ventana.

### D-81 — Cambios hechos fuera de la app: «Ahorrar espacio», archivos grandes y el diario USN · Decidido (set H de la fase 1, 2026-12-16)

**Problema.** HU-1.19 pide que un programa que guarda cada pocos segundos no llene el historial (con `D-80`, una opción apagada), HU-1.20 que la app avise de los archivos que pasan del umbral de archivo grande y HU-1.21 que se recoja lo que cambió con la app cerrada, con el diario USN como atajo (TT-0.04). Había que decidir cuándo se guarda la versión con «Ahorrar espacio», cómo se prueba en la batería y si el diario sustituye a la lectura completa al abrir.

**Opciones y elegido.** El usuario eligió (2026-12-16):

1. **«Ahorrar espacio»: la versión, al cerrarse la ventana.** El primer cambio que hace un programa fuera de la app abre una ventana de 10 minutos (`space.autosave_window_s`) y al cerrarse se guarda lo último. Guardando cada 10 s durante una hora quedan 6 versiones (HU-1.19). Una versión aparece hasta 10 minutos después del cambio; si la app se cierra antes, la recoge la lectura del arranque. Si al cerrarse la ventana el archivo se sigue escribiendo, se espera a que se quede quieto, como mucho un minuto más. Manda sobre las ráfagas, salvo en lo que tiene la regla «nunca agrupar». Lo que se cambia desde la app siempre crea versión.
2. **La batería, a escala:** ventana de 2 minutos guardando cada 10 s durante 12 minutos (como mucho 6 versiones); la hora entera con 10 minutos la comprueban los tests de `app::nucleo::ritmo` con un reloj simulado.
3. **Al abrir la app, el diario y también la lectura completa:** primero el diario USN desde la marca guardada, que recoge los cambios en segundos; después, la lectura completa, que es la red de seguridad (ARQ 6.5). La lectura espera a que se haya mirado lo del diario, como mucho 10 s.

Además, decidido al hacerlo:

- **Migración 6 de `space.sqlite`:** `space.autosave` (0/1, apagado), `space.large_notices` (avisar de los archivos grandes, «No volver a avisar»), la tabla `large_notified` (de qué archivos ya se avisó, una vez por archivo) y la marca del diario (`usn_journal_id`, `usn_next`, `usn_marked_at`). Son ajustes que no cambian la lista: pasan por el escritor (`Cola::ajustar`), sin revisión.
- **La marca del diario** se toma con la vigilancia armada y se guarda cada 30 s y al cerrar, solo si no queda nada por mirar (así todo lo anterior a la marca está recogido). El diario se lee sin administrador y sin nombres; con los `fs_id` de `disk_state` se sabe qué archivos de la lista cambiaron, y lo que no está en la lista se busca en la carpeta que lo contiene. Si el diario se volvió a crear o ya descartó lo ocurrido, o el disco no lo tiene, solo la lectura completa. Además, una **lectura completa cada 6 horas** (ARQ 6.5).
- **Aviso A-02:** de los textos y documentos con historial por encima del umbral, ya preparados, una vez por archivo («Entendido» o cerrar lo guarda en `large_notified`); varios a la vez, un solo aviso. El texto distingue el texto (se pierde lo anterior si se cambia fuera de la app) del documento (se pierde si el programa escribe encima; Word lo conserva), como pedía la nota de `D-58`.
- **Umbral de archivo grande** en «Versiones y protección» (V-07-E11), de 1 MB a 100 GB; vale para las versiones que se guarden a partir de ahora. Al bajarlo, los que quedan por encima salen en A-02.
- **Lo perdido queda en el registro:** cuando un archivo sin copia previa (texto por encima del umbral, multimedia, documento escrito encima) cambia fuera de la app, su versión anterior queda «no conservada» y el registro lleva una entrada `purgar` con «ruta (vN, sobrescrita)», que el historial cuenta como «Contenido de la vN no conservado: se cambió fuera de Atmosphere sin copia previa». Lo que tiene la regla «sin historial», no.

**Lo que cuesta.** Con «Ahorrar espacio», las versiones intermedias de cada ventana no quedan. El diario no ahorra la lectura completa al abrir: solo adelanta lo cambiado. Se escribe la marca cada 30 s mientras la app está abierta y quieta.

**Revisar si** la lectura completa al abrir resulta pesada en carpetas muy grandes con el diario disponible (podría bajar de prioridad o espaciarse), o si se quiere poder cambiar la longitud de la ventana de «Ahorrar espacio» desde la ventana.


### D-82 — Set H2: refactorización visual de la app · Decidido (2026-12-16)

**Problema.** La ventana ha crecido set a set con un estilo sobrio y sin una guía común. El usuario pidió un set de refactorización visual general hecho con una skill especializada en diseño de interfaces. Había que decidir dónde va, hasta dónde llega y qué incluye.

**Opciones y elegido.** El usuario eligió (2026-12-16):

1. **Va ahora, como set H2**, entre el H y el I: deja una guía de estilo y las pantallas de los sets I a U nacen con el estilo nuevo (la alternativa era al final de la fase, rehaciendo todo de una vez).
2. **Estilo y distribución:** colores, tipografía, espaciados, componentes, iconos y retoques de distribución dentro de cada pantalla. Los flujos, los textos y lo que hace cada pantalla (INTERFAZ.md) no cambian.
3. **Primero 2 o 3 propuestas visuales** en maquetas, para que el usuario elija una o las mezcle; después se programa.
4. **Incluye modo oscuro** (según el ajuste de Windows), **guía de estilo escrita** (`docs/GUIA-ESTILO.md`, que siguen los sets siguientes) y **accesibilidad revisada** (contraste AA comprobado automáticamente, foco visible, zonas de clic mínimas). Iconos propios, no por ahora.

**Lo que cuesta.** Un set más en la fase 1 (HU-1.55, 3 puntos). La batería del set comprueba la hoja de estilo y la accesibilidad, no el aspecto: eso lo revisa el usuario y, en el entorno de Claude, capturas de cada pantalla.

**Revisar si** algún retoque de distribución resulta tocar el comportamiento de una pantalla: entonces se anota en su ficha de INTERFAZ.md y se avisa.

**Al hacerlo (usuario, 2026-12-16):** de las tres propuestas (A · Sereno, B · Técnico, C · Cálido; lienzo «Atmosphere · propuestas visuales del set H2») eligió **B · Técnico**. Pidió que lo importante fuera la colocación, para que menús y textos se entiendan solos. Tras repasar las pantallas, aprobó la «B revisada»:

- menús solo con lo que funciona;
- barra lateral con las carpetas arriba y los ajustes abajo;
- barra superior con la ruta, el buscador y Tareas;
- una cabecera común en cada vista;
- panel solo donde hay selección;
- historial con una fila de botones;
- ajustes con pestañas.

Lo que aún no funciona **se oculta hasta que funcione**, en lugar de verse apagado. Todo queda en [GUIA-ESTILO.md](GUIA-ESTILO.md) y en una nota de INTERFAZ.md (sección 2).

### D-83 — Registro de actividad: puntos de control, comprobación y poco espacio · Decidido (set I de la fase 1, 2026-12-17)

**Problema.** HU-1.36 pide ver la actividad de cada carpeta con filtros. HU-1.37 pide comprobar que nadie ha alterado el registro, también un millón de entradas en menos de 30 s. HU-1.40 pide avisar cuando el disco se queda por debajo de la reserva (ARQ 6.1, DUD-32) y seguir registrando sin copia. Había que decidir:

- qué hacer con la huella del catálogo de los puntos de control, que todavía no se calcula;
- qué pasa con lo que cambió mientras faltaba espacio;
- cómo se prueba el millón.

**Opciones y elegido.** El usuario eligió (2026-12-17):

1. **La huella del catálogo, a cero hasta la fase 3.** Los puntos de control siguen PROTOCOLO 5.3: firmados con la identidad, con la clave 8 (`catalog_hash`) a 32 bytes a cero. La huella solo la comprueban los miembros, y estos llegan en la fase 3 (HU-3.02). Un punto con la huella a cero nunca se envía a otro equipo: en la fase 3 se crea uno nuevo con la huella real. La otra opción era calcularla ya (LtHash, unos 2 puntos más) sin poder contrastarla con nadie.
2. **Al volver a haber espacio, se recupera la copia.** Un texto cuya versión actual quedó sin copia por falta de espacio recupera la copia si el archivo sigue siendo igual (misma huella): la versión pasa a `chunks`. Las versiones intermedias perdidas no vuelven.
3. **El millón, aparte.** La batería comprueba **100 000 entradas de verdad** y exige menos de 3 s, que es el mismo ritmo. El **millón de verdad** (10 000 textos cambiados 100 veces, unos 30 minutos) es una prueba extensa: solo se lanza con `.\pruebas -Completas 1i -Extensas`.
4. **Cada paso de las baterías dice cuánto ha tardado** (las diez de la fase 1 y las siguientes). Así se puede ver dónde se fue el tiempo de la batería H en la ejecución del 2026-12-16 (6 842 s frente a 982 s).

Además, decidido al hacerlo:

- **Cuándo se crea un punto:**
  - lo hace un hilo de la app (`atm-puntos`) que mira cada 250 ms lo que queda sin cubrir;
  - toca con la carpeta sin ningún punto (al crearla, o la primera vez que se abre una de antes), con 1 000 entradas sin cubrir, a los 60 s de la primera sin cubrir y al cerrar la app, cuando ya han parado la vigilancia y las lecturas;
  - se firma fuera del escritor (el chip tarda) y lo guarda la cola, que comprueba que la entrada sigue teniendo esa cabeza.
- **El testigo propio.** El último punto que firma este equipo se apunta también en `device.sqlite` (`settings`, clave `testigo:<carpeta>`: entrada, cabeza y número de puntos). Antes de firmar uno nuevo, la app comprueba que el registro sigue al testigo. Si no, **no firma nada encima**, porque si firmara daría por bueno lo que alguien ha cambiado: lo dice en Ajustes y estado y en Actividad.
- **«Comprobar el registro»** recorre todo de una pasada: la cadena, cada punto (sus bytes, la firma con `s` bajo y la cabeza igual a la de su entrada) y el testigo. Distingue tres casos:
  - una entrada cambiada sin rehacer la cadena: falla esa entrada;
  - una entrada cambiada con la cadena recalculada: falla el primer punto firmado posterior, y la alteración está entre el anterior y ese;
  - los puntos borrados: hay menos de los que dice el testigo.

  El resultado se guarda en `device.sqlite` (`registro_comprobado:<carpeta>`) para Ajustes y estado.
- **La actividad** lee el registro y pone cada entrada en palabras según su tipo (`core::actividad`: compartir, añadir, versión, versión sin copia, sustituido sin poder recuperar, versión antigua que deja de conservarse, restauración, deja de ignorarse, pasa a ignorarse).
  - Filtros: carpeta compartida (o todas), subcarpeta, tipo, fechas y «Solo avisos».
  - Páginas de 200. Con todas las carpetas, cada una sigue su propia posición.
  - La columna Equipo no se muestra en la fase 1 (D-82), porque siempre sería «Este equipo».
- **Sin espacio:**
  - la vigilancia mira el espacio libre al empezar, cada 30 s y antes de cada grupo (una llamada a Windows, sin coste);
  - los textos se guardan sin copia y el registro lleva «ruta (sin copia: falta espacio)»;
  - los documentos siguen con su enlace duro, que no ocupa;
  - la primera copia de lo nuevo espera a que haya espacio;
  - A-11 sale en la franja (con «Ver qué ocupa espacio» y «Entendido», que lo quita mientras dure), con «Poco espacio» en la carpeta y en Ajustes › Discos.
- **Arreglo encontrado al probar el millón:** un aviso de un archivo nuevo que se decidía mientras su primera copia aún se estaba preparando («indexando») podía llegar al escritor después de que la preparación lo dejara «ok», y lo devolvía a «indexando», donde se quedaba para siempre (la carpeta, «Preparando» sin acabar hasta reiniciar la app). Ahora el escritor no deshace un «ok»: si el archivo sigue igual no hace nada, y si ha cambiado, pide volver a mirarlo (`ResumenDisco.reintentar`).
- **Lo que aún no se registra:** que un archivo deje de estar en el disco solo cambia su estado («No está en el disco», `D-78`); entra en el registro con la papelera (sets J y K).

**Lo que cuesta.**

- Una firma del chip cada 1 000 entradas o cada minuto con actividad.
- Comprobar el registro relee todo. Medido en el contenedor (Linux): 101 277 entradas y 95 puntos en 274 ms; el millón de verdad (1 000 003 entradas y 947 puntos), en 1,8 s.
- Mientras falta espacio, cada cambio de un texto pierde la versión anterior.

**Revisar si**:

- la comprobación de carpetas muy grandes necesita hacerse en segundo plano con avance, o periódicamente (eso es la fase 5, `PA-04`);
- conviene registrar también lo que desaparece del disco antes de la papelera.

---

### D-84 — Renombrar y mover: nombres que no valen, choques y «Deshacer» · Decidido (set J de la fase 1, 2026-12-18)

**Problema.** HU-1.22 pide que renombrar o mover fuera de la app conserve el historial. HU-1.23 pide hacerlo desde la app. HU-1.24 pide avisar de los nombres que otro equipo no podría usar y proponer uno. Había que decidir:

- qué se propone en lugar de un carácter que Windows no admite;
- si el límite de 255 por nombre se comprueba también en el Mac;
- si «Deshacer» entra ya;
- qué hacer con dos nombres que, con la clave nueva de P-14, pasan a ser el mismo (`Straße` y `STRASSE`, o `Café` escrito de dos formas).

**Opciones y elegido.** El usuario eligió (2026-12-18):

1. **Los caracteres prohibidos pasan a «_».** `acta: final.txt` → `acta_ final.txt`. A un nombre reservado se le añade «_» antes de la extensión (`CON.txt` → `CON_.txt`). El punto o espacio final se quita. La otra opción era el guion del set D.
2. **El límite de 255 se comprueba también en el Mac en este set.** Mientras tanto, el nombre tiene que caber en los dos: como mucho 255 bytes en UTF-8 (APFS, ext4) y 255 unidades UTF-16 (NTFS). La prueba `limite_de_nombres` lo comprueba en el disco de cada equipo.
3. **«Deshacer» entra en este set.** `Ctrl+Z` y la notificación «Renombrado · Deshacer» deshacen la última acción de organizar de la sesión (renombrar, mover o crear una carpeta) con un cambio nuevo. Lo demás de HU-1.47 (papelera, protección) llega con esas historias.
4. **Un choque se marca y no se toca.** Si dos nombres de una carpeta tienen la misma clave, el que llegó antes sigue igual. El otro queda «Nombre no válido en otros equipos», solo local, con una propuesta como `STRASSE (2).txt`. Al renombrarlo (o al irse el primero), deja de chocar.

Además, decidido al hacerlo:

- **La clave de P-14 de verdad.** `nombres::clave` es NFC, plegado completo de Unicode 15.1 y NFC. La tabla de plegado (`core/src/plegado.rs`, 1 530 filas, estados C y F) la genera `scripts/generar_plegado.py` a partir de `CaseFolding-15.1.0.txt`. La normalización es `unicode-normalization` **0.1.23**, fijada con `=`, porque la 0.1.24 ya es Unicode 16.
- **Migración 7 de `space.sqlite`.** Rehace la clave de todas las entradas y añade `entries.name_problem`: el motivo (`caracter`, `invisibles`, `final`, `reservado`, `corto`, `largo`, `vacio` o `choque`). Con motivo, `shareable = 0`. El índice de nombres únicos (INV-11) pasa a cubrir solo lo compartible. La migración usa dos funciones de SQLite que registra la app (`atm_clave`, `atm_problema_nombre`), así que el SQL y Rust calculan lo mismo.
- **Qué es un movimiento.** Algo que aparece con el `fs_id` de una entrada de la lista que ya no está donde estaba (en Windows, el número de archivo de NTFS; en macOS y Linux, el inodo) es esa entrada movida o renombrada. Da igual que la desaparición llegue en el mismo grupo o antes. Si el sitio de antes sigue existiendo, no es un movimiento (un enlace duro, o un número reutilizado). Una carpeta movida es **un** cambio: lo de dentro va con ella. Lo movido se vuelve a mirar en su sitio nuevo, por si además cambió. Cambiar solo mayúsculas también es renombrar.
- **Lo que desaparece no pierde sus datos.** «No está en el disco» ya no borra el tamaño y la fecha guardados: si vuelve igual (dentro de una carpeta movida, por ejemplo) se reconoce sin leerlo.
- **En el registro.** Una entrada `mover` con «antes → después». La actividad la muestra como «renombrado» (misma carpeta) o «movido»; el historial, como «Renombrado de "a" a "b"» o «Movido de "x" a "y"».
- **Desde la app**, primero el disco y después la lista:
  - en Windows, el origen y la carpeta de destino se abren por manejador, sin seguir puntos de reanálisis, y el renombrado usa `RootDirectory` (SEC-07);
  - en macOS y Linux, cada carpeta se abre con `openat` y `O_NOFOLLOW`, y el renombrado nunca sustituye (`renameatx_np` con `RENAME_EXCL`, `renameat2` con `RENAME_NOREPLACE`);
  - lo que avisa después la vigilancia ya cuadra con la lista y no se repite;
  - mover varios es todo o nada.
- **Antes de tocar el disco** se comprueba que el nombre valga, que no haya otro con la misma clave en la carpeta y que ninguna ruta pase de 200 caracteres UTF-16, contando lo más largo de lo que lleva una carpeta (DUD-41).
- **Nombres raros en Windows.** Todo acceso a un archivo de la carpeta compartida usa el prefijo `\\?\` (`nombres::ruta_en_disco`). Sin él, Windows quitaría el punto final de `informe.` y no abriría `CON.txt`.

**Lo que cuesta.**

- Una consulta por índice (`disk_state_fs`) por cada elemento nuevo, para ver si es algo movido.
- Mover una carpeta de 1 000 archivos: 0,7 s en el reconciliador (contenedor). En la batería, 3,1 s desde el renombrado hasta verla en su sitio, con la ventana de estabilidad de 2 s.
- En Linux el inodo se reutiliza enseguida: un archivo nuevo podría tomarse por uno que desapareció antes con el mismo número. En NTFS y APFS no pasa en la práctica.

**Revisar si**:

- el Mac mide otro límite de nombre que 255 bytes;
- hace falta reconocer «mover encima de otro» (hoy es una versión nueva del que estaba ahí, como un guardado de Word).

### D-85 — La papelera: qué va a la papelera del sistema, qué se recupera y qué no · Decidido (set K de la fase 1, 2026-12-19)

**Problema.** HU-1.26 pide borrar desde la app y recuperar de la papelera; HU-1.27, saber qué pasa con lo que se borra en el Explorador; HU-1.28, tratar una carpeta como una unidad. ARQ 6.6 y 6.10 dicen qué es la papelera (lápidas, una vista) y que borrar una carpeta marca solo la carpeta. Había que decidir:

- si un multimedia borrado desde la app se puede recuperar (no tiene copia previa);
- qué pasa en el disco al borrar desde la app;
- cuándo entra en la papelera lo borrado en el Explorador;
- qué se restaura de una carpeta con fotos borrada fuera.

**Opciones y elegido.** El usuario eligió (2026-12-19):

1. **Un multimedia borrado desde la app se puede recuperar.** Antes de quitarlo del disco, la app le hace un enlace duro en `whole\<huella>` y su versión pasa a `storage = 'whole'`. Ocupa lo que ocupa el archivo y cuenta en «Papelera» de lo que ocupa la carpeta. Vale igual para un texto de más de 50 MB. No se hace con lo que tiene la regla «sin historial».
2. **Borrar desde la app es como borrar en Windows o en el Mac.** El archivo o la carpeta va a la papelera del sistema (`IFileOperation` con `FOFX_RECYCLEONDELETE` en Windows, `FileManager.trashItem` en macOS) **y** a la de Atmosphere, con su historial. Si el sistema no sabe enviar algo a su papelera (un nombre como `CON.txt`) y Atmosphere tiene todo su contenido, se quita del disco del todo; si no lo tiene, no se toca y se dice por qué.
3. **Lo borrado en el Explorador va a la papelera enseguida**, en el mismo grupo de cambios de disco: una revisión y una entrada `borrar` «ruta (fuera de Atmosphere)». Si después aparece en otro sitio (o en el mismo, al sacarlo de la papelera del sistema) con su identificador, sale de la papelera: es el mismo archivo, con su historial.

Para la carpeta con fotos borrada fuera no se eligió ninguna opción (la respuesta fue la del punto 2). Se aplica la recomendada: **se restaura lo que se puede** y lo que no tiene contenido sigue en la papelera, marcado «No: está en la Papelera de Windows», y la notificación lo dice.

Además, decidido al hacerlo:

- **Lo vivo.** Borrar una carpeta marca solo la carpeta (MODELO-DATOS, regla 3): lo de dentro sigue con `deleted = 0`. Las consultas que recorren la lista entera (recuentos, lo que falta por preparar, lo que ocupa, las rutas, el diario USN) cuentan solo las **entradas vivas**: las que llegan a la raíz sin pasar por una borrada. Para eso se calcula antes **lo oculto** (lo borrado y todo lo que cuelga de ello, `papelera::VIVAS`, una expresión `WITH RECURSIVE`) y se deja fuera con `NOT IN`. Las que bajan carpeta a carpeta desde la raíz ya solo ven lo vivo.
- **Qué hay en la papelera.** Las entradas con `deleted = 1`, menos la carpeta nueva que se deshizo («(deshecha)» en el registro, set J). Una carpeta es una fila con lo que tenía dentro. Su fecha es la de su revisión y «Por» sale de la entrada `borrar` del registro.
- **Qué se puede recuperar.** Un archivo cuya versión actual tiene huella y contenido guardado (`chunks` o `whole`). Una carpeta, si algo de dentro se puede (o está vacía).
- **Restaurar.** Una revisión. El elemento vuelve con su `file_id`, sus versiones y su historial. Si su carpeta ya no está, se crean carpetas nuevas con los mismos nombres, solo las que hacen falta, o se usan las que ya haya con ese nombre. La borrada sigue en la papelera sin ese elemento. Con el nombre ocupado, «nombre (restaurado).ext», y después «(restaurado 2)» (PA-05). En el registro, `restaurar` «ruta (de la papelera)» (con «, n sin copia» si algo de dentro se queda).
- **Cómo se escribe en el disco.** Todo se prepara en una carpeta temporal oculta junto a su sitio (`.atm-restaurar-…`, que la vigilancia no mira). Lo guardado en `whole\` se pone como estaba antes de borrarlo: un enlace duro (es lo que es un documento en la carpeta, `D-58`); un texto se reconstruye de sus bloques. Después se anota en la lista y al final se coloca con un renombrado sin sustituir. Una intención `papelera` en `intents` guarda el temporal y su destino. Si la app se cierra después de anotarlo, al abrir se coloca; si no se llegó a anotar, se quita el temporal. Si alguien ocupa el sitio entre medias, lo restaurado vuelve a la papelera.
- **Tras restaurar**, un multimedia o un texto grande vuelven a ser lo que eran: `storage = 'none'` y fuera de `whole\`. El archivo restaurado es ese mismo contenido (el enlace), así que no se pierde nada.
- **Lo que se borra dentro de otra cosa que se borra** va con ella. Si en el disco tampoco está la carpeta de un archivo que desaparece, el archivo no se anota aparte: lo hará la carpeta (o la lectura completa). En un mismo grupo, lo de dentro de una carpeta borrada se quita.
- **Lo que vuelve de la papelera del sistema** se reconoce por su `fs_id`. En la papelera, además, un archivo tiene que tener el mismo tamaño y la misma fecha que cuando se borró: el sistema puede reutilizar un identificador.
- **Lo que «No estaba en el disco» antes del set K** (estado `ausente` de una entrada viva) va a la papelera en la siguiente lectura completa.
- **A-15** sale en la app (notificación con «Ver en la actividad», agrupada) y en la actividad como aviso: «Eliminado fuera de Atmosphere sin poder recuperarlo». Cuenta lo que no tiene contenido y no tiene la regla «sin historial».
- **Ver el historial** de algo que está en la papelera se puede, también desde V-04.

**Lo que cuesta.**

- Las consultas de toda la lista calculan antes lo oculto: cuesta lo que hay en la papelera, no lo que hay en la carpeta. Con 100 000 entradas, contar lo vivo tarda 23 ms (17 ms con solo `deleted = 0`). Recorrer el árbol desde la raíz, que se probó primero, tardaba 130 ms, y dentro de una subconsulta correlacionada, más de 2 minutos: con eso la batería B no terminaba.
- Restaurar copia en el disco lo que no está en `whole\` (los textos). En el contenedor, 499 archivos en 0,1 s.
- En Linux (solo pruebas) la papelera es la de freedesktop.org, escrita a mano en `platform::papelera`.

**Revisar si**:

- el freno de cambios masivos (6.7) tiene que frenar también lo borrado en el Explorador;
- «Eliminar definitivamente» (fase 5) necesita quitar el enlace de `whole\` del multimedia en la papelera;
- hace falta restaurar varios elementos de la papelera a la vez.

### D-86 — Comprobar la carpeta y recuperarse de un cierre inesperado · Decidido (set L de la fase 1, 2026-12-22)

**Problema.** HU-1.42 pide un botón que compare lo que la app cree con lo que hay de verdad, y que sirva de prueba para las demás historias de robustez. HU-1.43 pide que la app se recupere sola si se cierra de golpe a mitad de una operación: sin carpetas incoherentes, sin archivos a medias ni desaparecidos, sin la ruta vacía entre los dos renombrados de `D-69` y sin temporales sueltos (ARQ 6.1.1, 6.4; TT-0.03, TT-0.05; `H-15`). Había que decidir dónde va el botón, cuánto se lee, si se comprueba solo y qué se hace con lo que no coincide.

**Opciones y elegido.** El usuario eligió (2026-12-22) las cuatro recomendadas:

1. **El botón, en los dos sitios:** «Comprobar carpeta» en Ajustes de la carpeta › General (V-07), para una, y «Comprobar todas» en Ajustes y estado › Estado (V-13), en el hueco de «Integridad del historial», con una tabla como la del registro.
2. **Se lee cada archivo entero.** La lista y el disco se comparan por la **huella** de cada archivo, no solo por tamaño y fecha. El historial se reconstruye entero: cada contenido guardado (por bloques o en `whole\`), una vez, con su huella (INV-09).
3. **Solo con el botón.** No hay comprobación periódica (la de integridad es de la fase 5). A-39 sale cuando la última comprobación encontró versiones dañadas.
4. **Lo que no coincide se dice y se ofrece «Arreglar»**, que lo trata como cambios hechos fuera de la app: lo que hay en el disco manda (lo que falta va a la papelera, lo nuevo entra, lo cambiado guarda una versión) y se vuelve a comprobar. Lo dañado del historial no se arregla ni se borra: se dice.

Además, decidido al hacerlo:

- **Qué se comprueba** (`core::coherencia`), en una transacción de solo lectura (una foto fija de la lista) mientras la app sigue en marcha:
  - **La lista con el disco.** Cada entrada viva (sin lo de la papelera ni lo ignorado por una regla) tiene su archivo o carpeta, del mismo tipo, con la huella de su versión actual; todo lo del disco que no se ignora está en la lista; ninguna entrada viva sigue «No está en el disco». Lo de dentro de una carpeta que falta (o que ahora es un archivo) no se repite: basta con la carpeta.
  - **El historial.** Un bloque dañado (no se lee, no casa con su huella, el registro del paquete es de otro bloque) señala **las versiones que lo usan y solo esas**.
  - **La lista por dentro.** Cada entrada cuelga de una carpeta, su versión actual es suya, tiene una sola revisión vigente que dice lo mismo que ella (lo más alto de lo ignorado, retirado para los demás, regla 12 de 3.3), su estado en el disco, y nada va por delante de la revisión del espacio. Cada paquete mide al menos lo confirmado.
  - No son fallos, pero se dicen: lo que otro programa tiene abierto o no deja de cambiar (no se puede leer igual), lo que aún no tiene historial preparado y las restauraciones que esperan.
- **Lo que está pasando no es un fallo.** Antes de empezar, la app le pide a la vigilancia una lectura completa y espera a que lo mire todo (como mucho 2 minutos). Si algo no coincide, espera otra vez y **vuelve a mirar solo eso**, hasta 3 veces: lo que sigue es lo que se dice.
- **Dónde se ve.** La comprobación va en su hilo, con su avance (esperando, disco, historial, lista) y «Cancelar»; también en Tareas. El resultado se guarda en `device.sqlite` (`coherencia:<carpeta>`), como el del registro, con hasta 2 000 diferencias y versiones dañadas con su detalle. Una versión dañada sale «Dañada» en su historial y no se abre, compara ni restaura.
- **«Arreglar»** olvida lo que se sabía del disco de los archivos con otro contenido (su fecha pasa a -1, `Cola::olvidar_disco`), le pide a la vigilancia que mire esas rutas y vuelve a comprobar.
- **Al arrancar** (HU-1.43), antes de que nadie lea la carpeta, el diario de intenciones termina o deshace lo cortado (ya estaba: restaurar, `D-69`, y la papelera, `D-85`). Después, en la primera lectura completa, se borran los temporales de la app que **sobran** (`core::temporales`): solo los que casan exactamente con sus nombres (`.<nombre>.atm-sust-<proceso>-<n>.tmp`, `.<nombre>.atm-apartado-<proceso>-<n>.tmp`, `.atm-restaurar-<proceso>-<n>`, `.atm-despertar-<proceso>`), de **otro** proceso y que **ninguna intención abierta** usa (una restauración que espera a que se suelte un archivo conserva el suyo). Se dicen en Tareas («Cambios con la app cerrada»). Los paquetes sin sellar salvo el último se sellan al abrir el almacén (ya estaba, TT-0.05). El apartado de una restauración tampoco lo mira nunca la vigilancia.
- **Encontrado al probar: lo que vuelve al quitar una regla** entraba por lotes, cada uno en su transacción con la revisión siguiente, y la revisión se cerraba al final. Si el proceso moría entre medias, quedaban entradas con una revisión por delante de la del espacio y la siguiente operación habría usado la misma. Ahora la incorporación apunta una intención `incorporar` (la revisión y la carpeta) y, al abrir la cola, se cierra con lo que entró; lo que no llegó a entrar lo encuentra la lectura completa.
- **Dónde muere la prueba** (`core::fallos`, solo en las pruebas): `bloques-escritos` y `bloques-confirmados` (cualquier lote del almacén), `paquete-nuevo`, `alta-lote`, `alta-antes-de-cerrar`, `reglas-confirmadas`, `incorporar-lote`, `restaurar-temporal`, `restaurar-apartado`, `restaurar-colocado`, `restaurar-confirmado`, `carpeta-creada`, `deshacer-carpeta`, `mover-uno`, `mover-todo`, `papelera-enlazados`, `papelera-enviados`, `papelera-temporal-escrito`, `papelera-anotada` y `papelera-colocada`.

**Lo que cuesta.**

- Comprobar lee la carpeta entera y el historial entero: unos minutos con carpetas de decenas de GB. Va en segundo plano y se puede cancelar.
- Los temporales del arranque salen del recorrido de la lectura completa, que ya se hacía: no hay un recorrido más.

**Revisar si**:

- con carpetas muy grandes conviene una comprobación «rápida» (tamaño, fecha e identificador) además de la completa;
- la fase 5 (integridad y copias) debe volver a usar esta comprobación, periódica y con aviso;
- hace falta guardar en `space.sqlite` las versiones dañadas, para que no dependan de la última comprobación de este equipo.

---

### D-87 — Añadir archivos y carpetas desde la app · Decidido (set M de la fase 1, 2026-12-23)

**Problema.** ARQ 6.9 y `D-13` dicen qué hacer cuando se añade una **foto** cuyo nombre o contenido ya está. Faltaba decidir qué pasa con un texto o un documento con el nombre de otro, si se añaden también carpetas enteras (la ficha V-01 las tiene, HU-1.29 solo habla de archivos) y si la pregunta enseña las fotos.

**Opciones y elegido.** El usuario eligió (2026-12-23) las tres recomendadas:

1. **Un texto o documento se sustituye con una versión nueva.** La pregunta es la misma (A-04), pero «Sustituir» conserva el archivo y su historial: lo que había queda como versión anterior. La alternativa, mandarlo a la papelera como una foto, partía el historial en dos.
2. **Se añaden carpetas enteras.** Si la carpeta ya existe, lo de dentro se junta con lo que hay, y se pregunta por cada archivo que choque.
3. **La pregunta lleva miniaturas** de los dos archivos, si son imágenes.

Además, decidido al hacerlo:

- **Añadir es copiar.** El original no se toca. Cada archivo se escribe en un temporal de su carpeta de destino, con su huella, su fecha y, en Windows, su marca «descargado de Internet» (sin ella, un programa descargado dejaría de avisar al abrirlo). Se coloca sin sustituir nada.
- **Se pregunta todo antes de copiar nada**: los nombres que cambian (A-12), los choques (A-04, A-05) y el tamaño (A-01, con más de 1 GB o más de 10 s). «Cancelar» en cualquiera de ellos no cambia nada. Con varios archivos se puede además no añadir uno y seguir.
- **Si entre la pregunta y la copia cambia algo**, se hace lo seguro (ARQ 6.9): si apareció otro con ese nombre, se conservan los dos y se dice; si cambió el original, no se añade.
- **Una carpeta nueva se monta entera en una temporal oculta** (`.atm-restaurar-…`) y se coloca con un solo renombrado: aparece completa o no aparece, y es una sola entrada en la actividad.
- **A-05 solo para multimedia.** Con textos y documentos saltaría con cada archivo vacío o cada licencia. Lo que está en la papelera no cuenta. Solo se leen enteros los archivos del mismo tamaño que otro.
- **Un multimedia, o algo con la regla «Sin historial», se sustituye por la papelera** (ARQ 6.9). Un texto por encima del umbral, que no tiene copia previa, se guarda entero en `whole\` antes de sustituirlo (ARQ 6.12).
- **Lo que se añade es de origen `interfaz`**, y la sustitución de un texto se anota «ruta (desde Atmosphere)».
- **Sustituir lleva su intención** (`anadir`) en el diario. Al abrir la cola se termina o se deshace: el sitio nunca se queda vacío ni falta lo que había sin que esté lo nuevo.
- **Las rutas no pasan por la ventana** (ARQ 9.8): el selector se abre desde Rust, y lo que se arrastra desde el Explorador lo recibe el núcleo, que a la ventana solo le dice dónde está el puntero y cuántos elementos son. Las miniaturas llegan como `data:` (la política de contenido admite `data:` solo en imágenes); el tipo se mira en el contenido, y SVG no se admite.
- **Mover dentro de la carpeta (HU-1.23) pasa a eventos del puntero.** Con la app recibiendo archivos del Explorador, WebView2 no entrega el arrastre de HTML5 que usaba el set J: en Windows, arrastrar una fila a una carpeta no funcionaba. El uso es el mismo.

**Lo que cuesta.**

- Mientras se añade una carpeta nueva, no se ve en la lista hasta que está entera; el avance va en la franja y en Tareas.
- Añadir no entra en «Deshacer»: lo añadido se quita enviándolo a la papelera.
- Con dos archivos del mismo tamaño hay que leer los dos para saber si son iguales.

**Revisar si**:

- hace falta enseñar miniaturas de HEIC, RAW o vídeo (hoy sale su extensión, con el tamaño y la fecha);
- en la fase 4, al subir desde otro equipo, un texto debe seguir la regla de copia en conflicto (PROTOCOLO) o esta.

---

### D-88 — Ver como estaba y comparar dos momentos · Decidido (sets N y O de la fase 1, 2026-12-24)

**Problema.** ARQ 6.8 y la ficha V-14 dicen qué se ve de un momento pasado. Quedaba una contradicción: `D-55` deja para la fase 5 devolver una carpeta entera a una fecha, y HU-1.35 pide ya que «Restaurar una carpeta del pasado» omita lo que no se conserva y lo liste al terminar. Faltaba también decidir qué cuenta como diferencia entre dos momentos.

**Opciones.** Para restaurar una carpeta:

- **A.** Cambiar la de hoy en su sitio: versiones nuevas de lo distinto y sacar lo que falta de la papelera. Es la mitad de `D-55`, sin su resumen previo ni «Deshacer».
- **B.** Dejarla **aparte**, al lado de la de hoy y con la fecha en el nombre. No toca nada, y si no hacía falta se envía a la papelera.

**Elegido: B.** El usuario pidió hacer los dos sets de una vez y se tomó la opción segura (2026-12-24). `D-55` sigue en la fase 5.

Además, decidido al hacerlo:

- **Una hora es el último cambio hasta el final de ese minuto.** El campo de la ventana llega al minuto, y lo que se hizo en él cuenta.
- **«Restaurar como estaba» un archivo** cambia su contenido, no su nombre ni su carpeta de hoy. Si está en la papelera, sale con el contenido de entonces en **un solo cambio**, aunque lo que tenía al borrarlo no se conservara.
- **Antes de restaurar sobre algo sin copia** (un texto grande, un multimedia), lo que hay ahora se guarda en `whole\`, como al sustituir desde la app (ARQ 6.12). Hasta ahora «Restaurar esta versión» lo perdía: es un arreglo del set G.
- **La comparación es la diferencia neta.** Lo creado y borrado entre medias no sale; lo que cambió y volvió a estar igual, tampoco. Una carpeta que entró o salió entera es **una fila** con cuántos elementos lleva dentro, como en la actividad.
- **Lo que entra o sale por una regla** se dice así («Pasó a ignorarse»), no como creado o borrado.
- **De dónde sale el contenido de entonces:** de su versión guardada; si no, del archivo de hoy si es la misma versión; si no, de otro archivo idéntico (DUD-19), que se dice cuál es. Lo que se saca del disco se comprueba con su huella.
- **Una carpeta de hoy que entonces no existía** enseña la de encima más cercana, y lo dice.
- **La carpeta que se restaura aparte** entra como carpeta nueva: sus archivos empiezan historial. El de siempre sigue en los originales.

**Lo que cuesta.**

- La carpeta restaurada ocupa su tamaño otra vez.
- Comparar el principio con hoy en una carpeta con 100 000 entradas y 500 000 cambios tarda unos 4 s (los últimos 5 000 cambios, 0,14 s). Listar 1 000 elementos en cualquier momento, menos de 50 ms.

**Revisar si**: al llegar la fase 5, devolver una carpeta a una fecha en su sitio hace innecesaria la copia aparte.

---

### D-89 — Protegidos, duplicados y dejar de compartir · Decidido (set O de la fase 1, 2026-12-24)

**Problema.** Dos documentos se contradecían: INTERFAZ decía que enviar a la papelera algo protegido desde este equipo «se aplica igual», porque la protección (`D-08`, ARQ 6.7) solo frena a otros equipos; HU-1.38 exige una confirmación adicional. Faltaba también concretar qué operaciones la piden, cuándo una copia hecha fuera es un duplicado y qué pasa al volver a compartir una carpeta (`PA-09`).

**Elegido.** Manda la historia, que es lo más seguro (2026-12-24, el usuario pidió hacerlo de una vez):

1. **Lo protegido pide una confirmación aparte** en este equipo para enviarlo a la papelera, sustituirlo al añadir o moverlo. La exige el núcleo, no solo la ventana. En el diálogo, lo que se pulsa con `Intro` es «Cancelar».
2. **Mover** la pide si lo que se mueve lleva la marca, tiene algo marcado dentro (ARQ 6.10) o sale de la carpeta que lo protege. Moverlo dentro de ella, no. Renombrar, tampoco: se deshace y no cambia el contenido.
3. **La protección se hereda al mirar cada operación** (DUD-10): no se copia. Al salir de la carpeta protegida, se pierde.
4. **Proteger es un cambio** con su nº (los otros equipos tendrán que verlo), pero no abre fila en la historia de entradas: nada cambia de sitio, de nombre ni de contenido.
5. **Posible duplicado:** un multimedia nuevo en el disco con el mismo contenido que otro que ya estaba. Se calcula al leer la actividad, porque cuando se anota la entrada todavía no se ha leído el archivo; el registro no se toca. Solo multimedia, sin contar lo de la papelera ni lo añadido desde la app, que ya preguntó (`D-87`).
6. **Dejar de compartir** para la vigilancia, lo anota, firma el último punto de control y marca la carpeta como `archivado` en las dos bases. No toca la carpeta ni su historial.
7. **Reanudar** se ofrece al elegir otra vez la carpeta, por su ruta o por su identificador en NTFS (se reconoce aunque cambie de nombre dentro de su disco). Vuelve con su historial, sus reglas, sus ajustes y sus protegidos, y la lectura completa recoge lo que cambió. «Empezar de cero» sigue disponible y no borra lo anterior.

**Lo que cuesta.**

- Lo que haga otro programa en el disco no se puede impedir: queda en la actividad.
- Lo que cambie mientras no se comparte no tiene versiones intermedias: al reanudar entra lo último. Un multimedia o un documento sobrescrito en ese tiempo puede perder lo anterior.

**Revisar si**: en la fase 4, las aprobaciones de otros equipos deben usar la misma regla para «mover».

### D-90 — El disco que se quita y la carpeta que cambia de sitio · Decidido (set P de la fase 1, 2026-12-25)

**Problema.** ARQ 6.5 dice que la carpeta se reconoce por su volumen y su identificador, y que una ausencia nunca es un borrado (`PA-10`). Hasta este set la app miraba solo la ruta: si la carpeta cambiaba de nombre con la app abierta, podía anotar todo su contenido como borrado. Faltaba también decidir qué hace Atmosphere cuando Windows pide expulsar el disco, porque la vigilancia y la base de datos lo tienen abierto y Windows contesta que está en uso.

**Elegido.**

1. **Expulsar el disco: Atmosphere lo suelta solo** (2026-12-25, elegido por el usuario). Al recibir el aviso de Windows guarda lo pendiente y cierra todo lo que tiene abierto en ese disco. Si al final no se quita, vuelve a usarlo solo, en unos segundos.
2. **La carpeta es la que tiene el mismo identificador en el mismo volumen**, no la que está en la ruta. Se comprueba al abrirla, cada 2 segundos y **antes de anotar cada grupo de cambios**: si la raíz no es la misma, no se anota nada.
3. **Si solo cambia la letra**, se actualiza sola. **Si la carpeta cambió de sitio dentro del disco**, se dice dónde está y se ofrece «Actualizar la ruta»: es el usuario quien la movió y quien decide.
4. **Otra carpeta en el mismo sitio** (una copia, por ejemplo) no se toma por la buena. Se avisa y se puede elegir «Usar esta carpeta», sabiendo que lo distinto se anotará como cambios.
5. **En la papelera del sistema** no cuenta como movida: se dice que está allí.
6. **Al volver**, lectura completa: lo que cambió mientras tanto se recoge entonces, sin versiones intermedias.
7. **Antes de anotar un borrado se vuelve a mirar el archivo**, con la carpeta en su sitio justo antes y justo después. Sin esto, algo visto mientras la carpeta faltaba un instante podía anotarse como borrado al volver ella.

**Encontrado al probar (2026-12-27).** La vigilancia de Windows solo se podía parar si algo cambiaba en la carpeta, y para eso escribía un archivo en su ruta. Con la carpeta movida, ese archivo no llegaba y la app se quedaba esperando. Ahora, si la carpeta no está en su ruta, se cancela la espera; y nunca se escribe en otra carpeta que ocupe su sitio.

**Lo que cuesta.**

- Mientras no está, la carpeta no se puede abrir ni se ve su historial: está en el mismo disco.
- Una carpeta llevada a **otro** disco no se encuentra: allí tiene otro identificador. Se dice que falta y se conserva su historial.
- En macOS, expulsar el disco todavía no lo suelta solo: hay que cerrar antes la app. Lo demás funciona igual.

**Alternativas descartadas.** Un botón «Soltar el disco» (hay que acordarse de él y Windows seguiría diciendo que está en uso). Cambiar la ruta sola al mover la carpeta (podría ser un error y no se notaría).

### D-91 — Cómo cuenta el freno de seguridad · Decidido (set P de la fase 1, 2026-12-25)

**Problema.** `D-44` fija el número (100 en 5 minutos) y ARQ 6.7 qué cuenta. Quedaba sin decidir si salta también con lo que se borra en la propia app, si los límites lentos entran ya, qué pasa con lo que cambia con la app cerrada y cómo no confundir una copia que se termina de escribir con una modificación.

**Elegido.**

1. **También salta con lo que se borra desde Atmosphere** (2026-12-25, elegido por el usuario). Cuenta aparte del disco: 60 de cada uno no hacen 120.
2. **Los límites lentos entran ya** (elegido por el usuario): 5 veces el número en un día y 20 veces en una semana. Solo avisan, como el rápido.
3. **Se cuentan archivos distintos**, no cambios: guardar cien veces el mismo es uno. Borrar una carpeta cuenta los archivos que tenía.
4. **No cuentan** los nuevos, lo restaurado, los renombrados que conservan la extensión ni los cambios de un archivo que entró hace menos de 5 minutos (es la copia, que se está terminando de escribir). Un texto que pasa a ser binario cuenta por diez.
5. **También con la app cerrada**: lo que cambió se recoge al abrir y, si pasa del número, avisa entonces.
6. **Una activación acaba** cuando pasan 5 minutos sin cambios o cuando el usuario decide. Lo que venga después empieza de cero.
7. **Cambiar el número** vale al momento y para todas las carpetas. Volver a activarlo no mira hacia atrás.
8. **«Restaurar lo eliminado»** se puede repetir: si algo falla o la app se cierra a mitad, la tarjeta sigue pendiente y la segunda vez sigue con lo que falta. Lo modificado no se toca: cada archivo tiene su historial.

**Lo que cuesta.**

- Ordenar muchos archivos a mano (borrar una carpeta grande) también avisa. Se quita con «Entendido».
- El freno no impide nada en el disco: avisa después (ARQ 6.7).
- La notificación de Windows con la ventana cerrada llega en el set R; hasta entonces se ve dentro de la app.

**Revisar si**: en la fase 4, cada equipo será un origen más y sus cambios quedarán retenidos (`D-41`).

### D-92 — Aguantar una avalancha de cambios · Decidido (set Q de la fase 1, 2026-12-27)

**Problema.** Descomprimir 50 000 archivos tiene que dejar la lista al día en menos de 3 minutos y la ventana respondiendo (ARQ 6.4.1, HU-1.44). Al medirlo con la app entera, cuatro cosas costaban más cuanto más grande era ya la carpeta:

- cada archivo nuevo iba en su propia transacción, con su espera al disco, y contaba la lista entera dos veces;
- cada grupo con algo nuevo volvía a leer la ruta de todas las carpetas;
- buscar un elemento por su nombre repasaba todos sus hermanos: el índice por nombre solo tiene lo compartible desde la migración 7;
- la ventana repetía cada segundo unas cuentas que recorren toda la lista, y la preparación del historial cargaba todos los nombres en cada vuelta.

**Elegido.**

1. **Un grupo, una transacción**: lo nuevo, las versiones, lo movido y lo borrado se confirman juntos. Si el proceso muere, el grupo está entero o no está.
2. **Un índice** por carpeta y nombre que incluye también lo marcado, y otro con lo que falta por preparar (migración 9).
3. **Las cuentas de la ventana no se repiten si el escritor no ha hecho nada.** Mientras no para de escribir, en una carpeta grande se repiten de vez en cuando.
4. **Se ve el avance**: «Recogiendo los cambios de «Casa»: 12.000 de 50.000», a partir de 500 cambios.

**Medido** (entorno de Claude, Linux): un grupo de 500 archivos nuevos en una carpeta de 500 000 pasa de 5,5 s a 0,07 s, y ya no depende del tamaño de la carpeta. En Windows lo mide la batería del set Q.

**Lo que cuesta.**

- En una carpeta muy grande, durante una avalancha, el número de archivos y el espacio ocupado que se ven pueden ir hasta 3 segundos por detrás. La lista de archivos, no.
- El índice por nombre ocupa algo más por entrada en `space.sqlite`.

**Alternativas descartadas.** Contadores guardados en la base (habría que mantenerlos bien en cada operación). Dejar la copia del historial para después de la avalancha (no hace falta: van a la vez y se cumple el objetivo).

### D-93 — Abrir archivos desde la app · Decidido (set Q de la fase 1, 2026-12-27)

**Problema.** `D-51` dice que «Abrir» lanza el archivo real, sin copias. Quedaba por decidir qué pasa con los programas, cuándo se avisa de un archivo grande sin copia previa (A-02) y dónde va el menú de clic derecho, que INTERFAZ 2.4 describe y no estaba en ningún set.

**Elegido** (por el usuario, 2026-12-27).

1. **Un programa o un script se abre como en el Explorador**, sin preguntas de Atmosphere. Windows sigue mostrando sus propios avisos. Es coherente con `D-28`.
2. **El aviso de archivo grande, una vez por archivo** al abrirlo desde la app, con «No volver a avisar en esta carpeta». Cuenta aparte del aviso de cuando apareció, que puede ser uno para muchos a la vez.
3. **El menú de clic derecho entra en este set**: archivos, carpetas, la zona vacía de la lista y las carpetas compartidas de la barra lateral. También con `Mayús+F10`.

Además, decidido al hacerlo:

- **La ruta se le da a Windows como dato, no en una línea de órdenes** (`ShellExecuteEx`): las comas, los espacios y `&` del nombre no confunden a nadie. Las versiones anteriores se abren ahora igual.
- **En Windows no se abre algo que se llame `CON.txt` o «informe.»**: Windows abriría otra cosa. Se dice y se propone renombrarlo.
- **Si el archivo ya no está**, se dice y la lista se pone al día.
- «Abrir con…» usa el cuadro de Windows. En el Mac no existe y no sale.

**Lo que cuesta.** «Abrir con…» y «Mostrar en el Explorador» dependen de Windows: con una ruta de más de 259 caracteres pueden no funcionar.

**Revisar si**: en la fase 4 alguien de otro equipo puede poner programas en la carpeta (`D-28`, ARQ 15).

---

### D-94 — Qué espera al disco durante una avalancha · Decidido (set Q de la fase 1, 2026-12-28)

**Problema.** En el PC, descomprimiendo 50 000 archivos, renombrar otro tardaba 3,0-3,6 s (p95) y había pausas sueltas de hasta 5 s al navegar (`pruebas-2026-12-27_231206` y `_233245`). HU-1.44 pide menos de 1 s y ninguna pausa de varios segundos. Medido aparte con 20 000 archivos (`diagnostico-avalancha.txt`): **forzar algo al disco (`fsync`) mientras otro programa copia tarda hasta 6 s**, sea la base o un paquete, y quien va a leer o escribir ese mismo archivo también espera. Pasar solo a `synchronous=NORMAL` no lo arregla: queda el volcado del diario (WAL), que lo fuerza igual. `-Suave` no era la causa.

**Elegido** (por el usuario, 2026-12-28; cambia lo que decía `D-78`). **No espera al disco lo que se puede volver a leer de la carpeta**: lo nuevo, con la preparación de su historial, y lo renombrado o movido. Las versiones, lo borrado, la papelera, los ajustes y lo demás siguen confirmándose siempre (`FULL`).

Además, decidido al hacerlo:

- **Lo que pide alguien en la ventana va delante** del trabajo de fondo en la cola del escritor. Dentro de cada una, en orden.
- **El escritor no fuerza los paquetes al preparar el historial.** Los escribe por partes de 64 archivos, los fuerza quien los preparó y después el escritor anota el índice. Entre medias atiende lo que no toca los paquetes; si llega algo que sí, termina él antes. El índice nunca va por delante de los paquetes.
- **El diario se vuelca en otro hilo**, cuando el escritor lleva 1 s quieto (10 s si antes ha habido más de 5 s de trabajo seguido), o si pasa de 384 MB (50 000 archivos nuevos son unos 260 MB). Desde ese volcado, lo confirmado sin esperar también aguanta un corte de luz. **La base se fuerza cada 256 KB**, descansando lo mismo que tarde: en el PC, forzarla de una vez tardó 39,5 s y en ese rato nadie podía abrirla (`pruebas-2026-12-28_164538`). Medido allí con 100 000 cambios a la vez, forzar 256 KB tarda 0,04 s, y 0,9 s como mucho (`diagnostico2.txt`). `NtFlushBuffersFileEx` y escribir directo no mejoran.
- **Las versiones y los borrados se confirman de 100 en 100**, aunque lleguen 500 juntos. Cada confirmación espera al disco (`FULL`) y la ventana no puede colarse en medio: con grupos de hasta 500, en el PC tardaba 3-4 s (`pruebas-2026-12-29_093931`).
- **Mientras la app renombra, mueve o borra algo, la vigilancia no lo toca** (`Cola::organizando`). Entre hacerlo en el disco y anotarlo pueden pasar segundos si el disco está ocupado, y en ese rato lo que falta en su sitio de antes parecía borrado: el elemento quedaba en la papelera de la lista, con el archivo intacto en la carpeta. Se mira después. Además, un borrado decidido antes y anotado después no cuenta si el elemento ya está en otro sitio.
- **La ventana no espera a contar toda la lista** (archivos, bytes, lo que ocupa) más de 0,25 s, ni otro tanto a leer lo demás de cada carpeta: si tarda, enseña lo anterior, y no dice que la carpeta ha terminado hasta tener las del final. Tampoco vuelve a leer de `device.sqlite` lo que ya sabe: allí se apunta cada firma del registro, y también se fuerza al disco.
- **El punto de control firmado sigue siendo `FULL`**: `device.sqlite` apunta el último, y si el espacio lo perdiera en un corte, parecería que alguien ha tocado el registro.
- **Un paquete que el índice perdió** (su número se vuelve a usar) se borra antes de crear el nuevo.

**Lo que cuesta.** Si se va la luz antes de que la app quede quieta 1 s (10 s después de una avalancha), al abrir se vuelve a leer lo que falte: puede verse como un cambio hecho fuera. **Si un archivo nuevo se cambia y se va la luz en ese rato, puede perderse su primera versión** (nunca el archivo). Un cierre o un fallo de la app no pierde nada: solo un corte de luz o de Windows. El diario puede ocupar hasta unos 400 MB mientras dura la avalancha.

**Comprobado.** `core/tests/corte_de_luz.rs` devuelve la base a como estaba antes y deja los archivos y los paquetes como quedaron. Con un disco lento fingido en Linux (cada `fsync`, 0,12 s y uno de cada seis, 1,8 s), renombrar pasa de 3,8 s a 0,9 ms (p95), y la batería Q entera pasa. En el PC (`pruebas-2026-12-28_100555`), renombrar durante la copia bajó a 0,11 s (p95) y 0,54 s (máximo); quedaba una pausa de 2,04 s al pedir las carpetas compartidas, que es lo que arregla lo de contar. El 29 (`pruebas-2026-12-29_093931`), la copia ya cumple (0,07 s de p95, 0,53 s de máximo) y quedaban pausas de unos 3 s con 102 000 cambios seguidos, que es lo que arreglan los grupos de 100: con el disco del PC imitado en Linux, 0,62 s de p95 y 0,87 s de máximo. Allí no bastó.

**Límite que se acepta (usuario, 2026-12-29).** Con más de 100 000 cambios seguidos, la ventana puede pararse unos 4 s alguna vez; no se pierde nada. Se probaron en el PC otras seis formas de guardar el diario (sin forzarlo, en trozos, con una copia en otro archivo y las tres con el sitio reservado de antemano) y ninguna lo mejora: el disco está al 100 % con unos 10 MB/s, y sin la app crear un archivo llega a 2,3 s y renombrarlo a 1,9 s. HU-1.44 pide el tiempo de respuesta con 50 000 archivos copiados, y eso se cumple (cinco pasadas en el PC entre el 29 y el 30: renombrar, 1,37 s la pausa más larga); con 200 000 avisos pide que lista y disco coincidan. La batería exigía también menos de 2 s en ese caso, algo que no estaba en la historia: ahora enseña los tiempos y falla con una pausa de 10 s o más. Si algún día molesta, lo que queda es que la ventana enseñe el cambio al momento y lo termine por detrás. Con un disco mucho más lento (5 MB/s forzando), en Linux, la copia también tiene alguna pausa de más de 10 s.

**Revisar si**: en la fase 3 un número de revisión sale a otro equipo. Antes de decirlo, esa revisión tiene que estar forzada al disco: si no, tras un corte se volvería a usar para otra cosa.

---

### D-95 — Buscar por nombre, barra de estado y notificaciones · Decidido (set R de la fase 1, 2026-12-30)

**Problema.** HU-1.45 y HU-1.46 dejan abierto dónde se busca, qué pasa con varias palabras, cuándo sale una notificación de Windows y de qué versiones se avisa.

**Elegido** (por el usuario, 2026-12-30):

- **Se busca en la carpeta abierta y lo que tiene dentro**, con un botón para buscar en toda la carpeta compartida.
- **Varias palabras valen en cualquier orden**: «informe 2026» encuentra «2026 - Informe final.docx».
- **Notificaciones de Windows solo si la ventana no está delante**, y solo por el freno, algo eliminado que no se puede recuperar y la falta de espacio. Con la ventana delante, lo mismo sale dentro.
- **«Guardada la versión 8 de informe.md» sale solo de lo que se abrió desde Atmosphere** en esa sesión.

Además, decidido al hacerlo:

- **La eñe no es una ene con tilde.** «ano» encuentra también «año» (hay teclados sin eñe); «año» no encuentra «ano».
- **Sin índice de texto.** Se recorre la lista entera: con 100 000 elementos, 36 ms de media y 69 ms de p95 en Linux. Un índice habría que mantenerlo en cada cambio. ARQ 6.14 lo dejaba para si las mediciones lo pedían.
- **La ventana espera 120 ms tras la última letra**, no 300 como decía V-01-E10: HU-1.45 pide los resultados en menos de 300 ms desde que se deja de escribir, y con esa espera era imposible.
- **Lo más parecido, delante**: el nombre entero, los que empiezan así, los que tienen una palabra que empieza así y los demás; dentro de cada grupo, por nombre.
- **«Pendientes» y «Red» no se enseñan apagados con «próximamente»**, aunque HU-1.46 lo pedía: manda `D-82` (lo que no funciona no se ve). La red sigue en la barra de estado.
- **La ventana pregunta una sola cosa cada poco** (`al_dia`): las carpetas, la tarea más importante, cuántas hay, lo que espera en Aprobaciones y el espacio libre. No se mira nada más en el disco.
- **Las notificaciones de la ventana duran 6 s**, como mucho tres a la vez. Dos duran más, porque importan y no se repiten: A-15, 12 s, y el freno, 20 s. El freno sigue en Aprobaciones y nunca se quita para hacer sitio a otra.
- **Windows necesita un nombre para enseñar notificaciones de una app sin instalador**: se apunta en `HKCU\Software\Classes\AppUserModelId\app.atmosphere.desktop`. Es del usuario y no pide administrador. Si las tiene apagadas, Atmosphere no cambia ese ajuste.

**Pendiente.** En el Mac no hay notificaciones del sistema (solo las admite de una app empaquetada y firmada) ni se mira el espacio libre: allí todo se ve dentro de la ventana.

**Revisar si**: con carpetas de más de un millón de elementos la búsqueda se nota (500 000, 143-336 ms en Linux).

---

### D-96 — Deshacer 20 acciones y seguir en segundo plano · Decidido (set S de la fase 1, 2026-12-30)

**Problema.** HU-1.47 y HU-1.48 dejan abierto qué deshace `Ctrl+Z`, qué pasa si lo renombrado se ha editado después, y qué hacer con el arranque del equipo mientras no hay instalador.

**Elegido** (por el usuario, 2026-12-30):

- **`Ctrl+Z` deshace también añadir archivos y restaurar una versión**, como dice ARQ 6.15; la historia solo nombraba papelera, renombrar, mover y crear carpeta.
- **Un archivo renombrado o movido que después se ha editado vuelve a su nombre y su sitio, con lo editado.** La historia decía que cualquier cambio posterior lo impide; aquí no se pierde nada. Se sigue negando si se ha movido, se ha borrado o el nombre está ocupado.
- **Abrir Atmosphere al iniciar Windows, apagado de fábrica hasta que haya instalador** (cambia `D-48` y `PA-02`): la app se ejecuta desde la carpeta de compilar.
- **Al cerrar la ventana se libera su memoria.** Se quita del todo y, al abrirla, vuelve a la carpeta donde se estaba.

Además, decidido al hacerlo:

- **Se comprueba todo antes de tocar nada.** Se compara cómo está con cómo quedó, no si algo lo ha tocado: un cambio ya deshecho no impide deshacer lo anterior. Lo añadido y lo restaurado sí exigen que no haya cambiado nada, tampoco dentro de una carpeta.
- **Lo que ya no se puede deshacer se olvida** y el siguiente `Ctrl+Z` va a la acción anterior. Si es algo del momento (otro programa lo tiene abierto), se queda; a la tercera se olvida, para no tapar a las demás.
- **También se deshacen** sacar de la papelera, proteger y restaurar una carpeta como estaba. Lo que se añade o se saca de la papelera vuelve a la papelera. No entra una restauración que se quedó esperando a que otro programa soltara el archivo.
- **El «Deshacer» de una notificación deshace esa acción**, no la última que haya.
- **Una sola Atmosphere a la vez** sobre los mismos datos (`platform::instancia`): dos vigilarían y escribirían las mismas carpetas. La segunda pide a la primera que enseñe su ventana y se va. `atmosphere --cerrar` cierra la que esté abierta; hará falta al actualizar.
- **Al salir se cierra en orden.** Hasta ahora, al cerrar la ventana el proceso terminaba sin parar nada, así que el último punto de control no se firmaba hasta la siguiente vez. No se perdía nada: esa parte ya aguantaba un corte.
- **El icono** se distingue por la forma y por el texto, no solo por el color. Lo que necesita atención va antes que lo que está en marcha.
- **Si Windows tiene apagado el arranque** (Administrador de tareas), se dice y no se cambia.
- **`ATMOSPHERE_CLAVE`** cambia el nombre de la clave de identidad, solo en depuración, como `ATMOSPHERE_DATOS` (HU-1.54): la batería abre la app de verdad con una identidad de prueba.

**Arreglo (2026-12-31, lo encontró la batería del set S en Windows).** Al renombrar desde la app «Compra.md» a «COMPRA.md», la lista acababa con los dos. En Windows y macOS el nombre de antes sigue abriendo el mismo archivo, y su aviso, que llega después, se tomaba por un archivo nuevo. El fallo estaba desde el set J. Ahora solo es nuevo lo que se llama así en el disco, letra por letra. La entrada de más que pudiera quedar pasa a la papelera de Atmosphere cuando se vuelve a mirar la carpeta; el archivo no se toca.

**Pendiente.** En el Mac no se abre con el equipo (lo exige empaquetada y firmada).

**Revisar si** llega el instalador: entonces, activado de fábrica.

---

### D-97 — El cierre por inactividad viene apagado, y la ayuda solo cuenta lo que ya pasa · Decidido (set T de la fase 1, 2027-01-01)

**Problema.** `D-48` cerraba la app sola a los 20 minutos sin actividad. Cerrada no guarda cada versión: al abrirla solo recoge cómo ha quedado cada archivo. Y sin ventana ocupa unos 60 MB, medidos en el set S. Además, HU-1.49 no dice qué hacer si no se puede avisar.

**Elegido** (por el usuario, 2027-01-01):

- **De fábrica, no cerrar nunca** (cambia `D-48` y `PA-02`). Quien quiera el cierre lo activa en Ajustes y estado › General, con 5 y 20 minutos ya puestos.
- **Si no se puede avisar, no se cierra**: con las notificaciones apagadas en Windows, sigue abierta y Ajustes lo explica.
- **Al volver a abrir la ventana se dice una vez** cuándo se cerró sola, con «Cambiarlo».

Además, decidido al hacerlo:

- **Desde el aviso pasa siempre el plazo entero.** Si se cambian los minutos, o el aviso sale tarde, no se cierra antes.
- **El tiempo suspendido no cuenta**: si no, la app se cerraría al despertar el equipo.
- **También es actividad** una restauración en espera, una tarea en pausa y un aviso perdido del disco. Lo que se ignora por las reglas, no.
- **El aviso se queda en la pantalla** hasta que se contesta o deja de hacer falta: quien tiene que verlo puede no estar delante. Pulsarlo fuera de los botones abre la ventana.
- **«Cerrar ahora»** pregunta si hay algo a medias, como «Salir», y no cuenta como cierre por inactividad.
- **Fuera de Windows no hay cierre**, porque todavía no hay notificaciones. Para probarlo en Linux, `ATMOSPHERE_AVISOS` las escribe en un archivo, solo en depuración.
- **La ayuda enseña las filas que ya se cumplen** en la fase actual (`D-82`). La tabla es la del apartado 7 de GUIA-CONCEPTOS, ahora con las palabras de la app y con la fase de cada fila; una prueba compara las dos. Se ponen al día las que cambiaron con la papelera (`D-85`) y las 10 versiones de los documentos (`D-59`).

**Revisar si** otros equipos usan las carpetas de este (fase 3): el aviso tiene que decirlo (A-41).

---

## Índice de decisiones

| ID | Decisión | Estado | Parte |
|---|---|---|---|
| D-01 | Una sola copia, en un anfitrión | Decidido | 2 |
| D-02 | Árbol legible e historial aparte | Decidido | 2 |
| D-03 | Identificador propio por archivo | Decidido | 2 |
| D-04 | El anfitrión es la única autoridad | Decidido | 4 |
| D-05 | Sincronizar estado; bandeja de salida | Decidido | 4 |
| D-06 | Claves por dispositivo; código tecleado | Decidido | 5 |
| D-07 | Papelera; restaurar no reescribe | Decidido | 3 |
| D-08 | Protecciones | Decidido | 5 |
| D-09 | P2P primero; nodo previsto | Decidido | 6 |
| D-10 | Rust con Tauri 2 | Decidido; prueba de iPhone aplazada por D-62 | 7 |
| D-11 | Historial en el mismo disco | Decidido | 2 |
| D-12 | Conservar todas las versiones | Decidido; limitado por D-59 | 3 |
| D-13 | Assets: preguntar al chocar | Decidido | 3 |
| D-14 | Nombres válidos en todos los sistemas | Decidido | 4 |
| D-15 | Aviso de "lo estoy editando" | Descartado | 4 |
| D-16 | Cifrado de disco del sistema | Decidido | 5 |
| D-17 | El nodo ve en claro | Decidido | 6 |
| D-18 | Confianza doméstica | Decidido | 5 |
| D-19 | Conflicto: guardar ambas | Decidido | 4 |
| D-20 | Carpeta de trabajo | Decidido | 4 |
| D-21 | Copia de la versión actual bajo 50 MB | Corregido por D-58 | 3 |
| D-22 | Assets sobrescritos en disco no recuperables | Decidido | 3 |
| D-23 | Copia local de cambios propios | Decidido | 4 |
| D-24 | Versiones por bloques | Decidido | 3 |
| D-25 | Descarga independiente, sin vínculo | Decidido | 4 |
| D-26 | Análisis al compartir | Decidido | 8 |
| D-27 | Validación en los dos sentidos | Decidido | 8 |
| D-28 | Bloqueo de ejecutables | Descartado | 8 |
| D-29 | Firma con destino; registro bilateral | Decidido | 8 |
| D-30 | Tres claves por equipo | Decidido | 8 |
| D-31 | Sustitución de equipos reinstalados | Decidido | 8 |
| D-32 | Aviso de revocación | Decidido | 8 |
| D-33 | Historial en el disco, en paquetes | Decidido | 8 |
| D-34 | Reglas por espacio | Decidido | 8 |
| D-35 | Solo NTFS y APFS | Decidido | 8 |
| D-36 | Autoguardado cada 10 min | Decidido | 8 |
| D-37 | Solo en la red de casa | Decidido | 8 |
| D-38 | Actualizaciones firmadas | Decidido | 8 |
| D-39 | Puesta al día de golpe | Decidido | 8 |
| D-40 | Historia de entradas | Decidido | 8 |
| D-41 | El freno congela | Decidido | 8 |
| D-42 | TLS sobre TCP con varios flujos | Decidido; ajustado por D-61 | 9 |
| D-43 | Archivos grandes con avisos | Decidido | 9 |
| D-44 | Umbral del freno (100, modificable) | Decidido | 9 |
| D-45 | Interfaz tipo explorador | Decidido | 9 |
| D-46 | Historias y tablero | Decidido | 9 |
| D-47 | "Carpeta compartida" en la interfaz | Decidido | 10 |
| D-48 | Segundo plano e inactividad | Decidido; el cierre, apagado de fábrica por D-97 | 10 |
| D-49 | Búsqueda por nombre | Decidido | 10 |
| D-50 | Deshacer | Decidido | 10 |
| D-51 | Abrir sin copias; assets no editables | Decidido | 10 |
| D-52 | Descubrimiento al emparejar | Decidido | 10 |
| D-53 | Registro que no cuadra | Decidido; revisado por D-68 | 10 |
| D-54 | Reglas sobre lo existente | Decidido | 10 |
| D-55 | Restaurar una carpeta entera | Decidido | 10 |
| D-56 | Llamadas directas al sistema en `platform` | Decidido | 11 |
| D-57 | Las pruebas crecen con cada historia | Decidido | 11 |
| D-58 | Copia anticipada solo para texto; documentos sin duplicar | Decidido (corrige D-21) | 11 |
| D-59 | 10 últimas versiones de cada documento | Decidido (revisa D-12) | 11 |
| D-60 | Clave de administración en Windows: RSA-2048 con Windows Hello | Decidido (excepción acotada a SEC-21) | 11 |
| D-61 | Dos conexiones por pareja: control y datos | Decidido (ajusta D-42) | 11 |
| D-62 | La prueba de iPhone pasa a la fase 7 | Decidido (aplaza parte de D-10) | 11 |
| D-63 | Claves de macOS con CryptoKit, guardadas como bloque del Secure Enclave | Decidido (set G) | 11 |
| D-64 | La identidad no viaja en el saludo TLS | Decidido (set H, ajusta TT-0.08 y D-61) | 11 |
| D-65 | Carpetas remotas por quién las comparte; el usuario acepta cada una | Decidido (set H) | 11 |
| D-66 | Permisos por perfiles y revisión de cambios opcional | Decidido (set H) | 11 |
| D-67 | Justificantes con la clave de operación | Decidido (set H, ajusta ARQ 9.2) | 11 |
| D-68 | Registro del anfitrión que no cuadra: se sincroniza y se avisa | Decidido (set H, revisa D-53) | 11 |
| D-69 | Sustituir en dos pasos, con el diario de intenciones | Decidido (set I) | 11 |
| D-70 | Espacio de los archivos y coste de gestión, siempre a la vista | Decidido (set I, idea del usuario) | 11 |
| D-71 | La clave de administración se crea al emparejar | Decidido (set A de la fase 1) | 12 |
| D-72 | Mac sin Secure Enclave: no compatible por ahora | Decidido (set A de la fase 1) | 12 |
| D-73 | Aviso de disco sin cifrar en la fase 1, sin administrador | Decidido (set A de la fase 1) | 12 |
| D-74 | Tests de integración por set: completos, sin atajos y que cuentan lo que hacen | Decidido (usuario) | 12 |
| D-75 | Crear una carpeta compartida: una revisión, selector desde el núcleo, sin carpetas del sistema | Decidido (usuario, set B de la fase 1) | 12 |
| D-76 | Preparar el historial: textos grandes, binarios sin firma, varios hilos y lo que ocupa | Decidido (set C de la fase 1) | 12 |
| D-77 | Análisis al compartir, antivirus y reglas: cómo se hacen | Decidido (set D de la fase 1) | 12 |
| D-78 | Versionar lo que cambia en el disco: cómo se hace | Decidido (set E de la fase 1) | 12 |
| D-79 | Historial y diferencias: documentos enteros, `similar` y cuántas versiones se conservan | Decidido (set F de la fase 1) | 12 |
| D-80 | Restaurar en dos pasos y ráfagas de guardados | Decidido (usuario, set G de la fase 1; revisa D-36) | 12 |
| D-81 | Cambios hechos fuera de la app: «Ahorrar espacio», archivos grandes y el diario USN | Decidido (usuario, set H de la fase 1) | 12 |
| D-82 | Set H2: refactorización visual de la app | Decidido (usuario, 2026-12-16) | 12 |
| D-83 | Registro de actividad: puntos de control, comprobación y poco espacio | Decidido (usuario, 2026-12-17) | 12 |
| D-84 | Renombrar y mover: nombres que no valen, choques y «Deshacer» | Decidido (usuario, set J de la fase 1) | 12 |
| D-85 | La papelera: papelera del sistema, multimedia recuperable y borrado en el Explorador | Decidido (usuario, set K de la fase 1) | 12 |
| D-86 | Comprobar la carpeta y recuperarse de un cierre inesperado | Decidido (usuario, set L de la fase 1) | 12 |
| D-87 | Añadir archivos y carpetas desde la app | Decidido (usuario, set M de la fase 1) | 12 |
| D-88 | Ver como estaba y comparar dos momentos | Decidido (sets N y O de la fase 1) | 12 |
| D-89 | Protegidos, duplicados y dejar de compartir | Decidido (set O de la fase 1) | 12 |
| D-90 | El disco que se quita y la carpeta que cambia de sitio | Decidido (set P de la fase 1) | 12 |
| D-91 | Cómo cuenta el freno de seguridad | Decidido (set P de la fase 1) | 12 |
| D-92 | Aguantar una avalancha de cambios | Decidido (set Q de la fase 1) | 12 |
| D-93 | Abrir archivos desde la app | Decidido (set Q de la fase 1) | 12 |
| D-94 | Qué espera al disco durante una avalancha | Decidido (set Q de la fase 1) | 3 |
| D-95 | Buscar por nombre, barra de estado y notificaciones | Decidido (set R de la fase 1) | 10 |
| D-96 | Deshacer 20 acciones y seguir en segundo plano | Decidido (set S de la fase 1) | 10 |
| D-97 | Cierre por inactividad, apagado de fábrica; ayuda dentro de la app | Decidido (set T de la fase 1) | 10 |
