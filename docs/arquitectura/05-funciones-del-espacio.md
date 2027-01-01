# Atmosphere — Arquitectura · El anfitrión: viaje en el tiempo, assets, carpetas, análisis y archivos grandes

> Parte de [ARQUITECTURA.md](../ARQUITECTURA.md) v0.11 · secciones 6.8 a 6.16. Los identificadores (`D-xx`, `INV-xx`, `H-xx`, `S-xx`) se explican en el índice.

### 6.8 Viaje en el tiempo

`seq` hace de número de revisión del espacio. Para poder reconstruir cómo estaba una carpeta en la revisión `N`, no basta con las versiones: hace falta saber también **dónde estaba y cómo se llamaba** cada entrada en cada momento. Para eso el anfitrión guarda una **historia de entradas** (`entry_revs`, ESC-06): cada cambio de una entrada cierra su fila vigente y abre otra, con el intervalo de `seq` en que fue válida.

- Listar una carpeta en la revisión `N` es una consulta indexada (milisegundos).
- Comparar dos revisiones da la lista de entradas añadidas, modificadas, movidas y borradas.
- **Contenido no conservado:** si una versión de la revisión pedida es `storage = none` (asset o archivo grande sobrescrito en disco), antes se busca el mismo contenido por hash en el resto del espacio. Si no está, la entrada aparece como "contenido no conservado"; al restaurar o descargar esa revisión (8.5) se omite y se lista aparte, nunca se sustituye por otro contenido (DUD-19).

- **Restaurar una carpeta aparte (`D-88`).** Una carpeta del pasado se puede recuperar como carpeta nueva, al lado de la de hoy y con la fecha en el nombre, sin tocar nada.
- **Devolver una carpeta entera a una fecha (`D-55`, fase 5).** Hasta entonces se restauran archivos sueltos, lo borrado y carpetas aparte. La restauración completa será un lote de operaciones con resumen previo (cuántos archivos vuelven, cuántos cambian de versión, cuántos van a la papelera), sin destruir nada y deshacible.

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
- **Textos y documentos** (`D-87`): al añadir desde la app uno con el nombre de otro distinto se hace la misma pregunta, pero «Sustituir» crea su versión siguiente, con su historial. Que el contenido ya esté con otro nombre no se pregunta.
- **Subidas de muchos archivos**: la pregunta ofrece "aplicar a todos los de esta subida".
- **Cambios hechos en el disco del anfitrión**: no hay a quién preguntar. Un asset sobrescrito se registra como sustituido sin recuperación (6.5); una copia con el mismo contenido y otro nombre se registra como duplicado y aparece en la actividad para revisarla.

### 6.10 Carpetas (DUD-12)

- Una carpeta es una entrada más (`kind = folder`), con su `file_id`. Las carpetas vacías existen y se comparten.
- **Mover o renombrar una carpeta** cambia una sola entrada: los descendientes cuelgan de ella por `parent_id` y no cambian. Mover una carpeta con 100 000 archivos es un único cambio.
- **Borrar una carpeta** marca solo la carpeta. Su contenido deja de verse porque cuelga de ella. Para los miembros es una sola lápida.
- **Restaurar una carpeta** devuelve lo que estaba activo dentro en el momento de borrarla. Restaurar un archivo suelto cuya carpeta fue borrada recrea solo las carpetas necesarias para llegar a él.
- Si una carpeta contiene entradas protegidas, borrarla o moverla entera requiere la misma aprobación que la entrada protegida; en el propio equipo, la misma confirmación aparte (`D-89`). La protección se hereda de las carpetas antecesoras en el momento de evaluar cada operación (DUD-10).

### 6.11 Análisis al compartir una carpeta (`D-26`)

Antes de crear un espacio sobre una carpeta (nueva o existente), la app la analiza y muestra un resumen. Nada se bloquea: se informa y el usuario decide.

| Comprobación | Qué muestra |
|---|---|
| **Inventario** | Número de archivos y carpetas, tamaño total, tipos más frecuentes. Si parece código, ofrece la plantilla de reglas (6.5). |
| **Archivos sensibles** | Archivos que no se suelen querer compartir: claves privadas (`.ssh\`, `*.pem`, `*.key`, `*.p12`), archivos de entorno y credenciales (`.env`, `credentials*`), bases de contraseñas (`*.kdbx`), carteras. Ofrece excluirlos con una regla. |
| **Enlaces y especiales** | Enlaces simbólicos, uniones y accesos que apuntan fuera de la carpeta; marcadores de nube. Se excluirán. |
| **Nombres** | Nombres no válidos en otros sistemas o que chocan entre sí sin distinguir mayúsculas. Ofrece corregirlos. |
| **Ubicación** | Avisa si la carpeta está dentro de otra sincronizada con la nube (OneDrive, iCloud, Dropbox) o en un sistema de archivos no admitido (`D-35`). |
| **Antivirus del sistema** | En Windows, pide a Microsoft Defender un análisis de la carpeta y muestra el resultado. En macOS no existe una forma pública de pedirlo, así que este paso no se hace. |

El mismo análisis, sin el antivirus, se puede repetir desde la ficha del espacio.

### 6.12 Archivos grandes (`D-43`)

**Los archivos grandes se pueden guardar, descargar y enviar como cualquier otro.** El umbral de 50 MB no limita el tamaño: solo decide si se guarda la copia anticipada. Límite probado: 100 GB por archivo.

| Situación | Aviso |
|---|---|
| Descargar, enviar o exportar más de 1 GB (un archivo o el total de una selección) | Antes de empezar: tamaño total, tiempo estimado con la velocidad medida de la red y espacio libre en destino. Se puede continuar, cancelar o dejarlo en segundo plano. |
| Añadir a un espacio un archivo por encima del umbral | Una vez por archivo: "Este archivo es grande. Atmosphere guardará sus versiones si lo cambias desde la app, pero no si lo modificas directamente desde el Explorador". |
| Fijar una carpeta sin conexión | Tamaño que se va a descargar; la descarga va con prioridad baja. |
| El destino no tiene espacio | Se impide antes de empezar, no a mitad. |

**Cómo se transfieren (ESC-16, ESC-17):**

- En streaming, con memoria acotada (menos de 64 MB por transferencia) y el hash calculado mientras se recibe, sin releer.
- **Reanudables:** de cada contenido de más de 16 MB se guarda una lista de hashes por tramos de 1 MiB. Si la transferencia se corta, continúa desde el último tramo verificado; una reanudación repite como mucho 4 MiB.
- Entre 2 y 4 transferencias simultáneas por equipo. Límite de velocidad opcional para no saturar la Wi-Fi.
- Las subidas incompletas en el anfitrión caducan a los 7 días sin actividad.
- Si un archivo cambia tres veces durante su descarga, el anfitrión lo sirve desde una copia fija.
- El trabajo pesado de un archivo grande (recibir, trocear, archivar la versión anterior) ocurre fuera de la cola, que solo hace el paso final.
- Objetivo: al menos el 80 % de la velocidad del enlace con archivos de 1 GB o más.

### 6.13 Segundo plano e inactividad (`D-48`)

**Cerrar la ventana no cierra la app.** Sigue en segundo plano, con un icono junto al reloj, y puede arrancar con el equipo (apagado de fábrica hasta que haya instalador, `D-96`). Solo hay una Atmosphere abierta a la vez sobre los mismos datos. Es necesario por dos motivos:

- **Versiones:** solo con la app en marcha se registra cada guardado de un archivo. Con la app cerrada, los cambios se recogen al volver a abrirla y de varios guardados solo queda el último estado.
- **Disponibilidad:** un equipo con la app cerrada no ofrece sus carpetas compartidas a los demás.

**Cierre por inactividad.** De fábrica, la app no se cierra nunca sola (`D-97`). Quien no quiera tenerla abierta sin motivo lo activa en Ajustes, con estos tiempos ya puestos:

| Momento | Qué ocurre |
|---|---|
| 5 minutos inactiva | Notificación: "Atmosphere lleva 5 minutos sin actividad. Se cerrará en 15 minutos", con **Seguir abierta** y **Cerrar ahora**. |
| 20 minutos inactiva, sin respuesta | La app termina lo que tenga a medias y se cierra. |

- **Inactiva** significa, a la vez: ventana cerrada, ninguna tarea ni transferencia en curso, ningún cambio detectado en las carpetas compartidas, y ningún otro equipo conectado o pidiendo algo.
- Cualquier actividad reinicia la cuenta. "Seguir abierta" también.
- Los dos tiempos son ajustes de la app. **"No cerrar nunca"** es lo que viene puesto.
- **Nunca se cierra sin haber avisado:** si no puede enseñar la notificación, sigue abierta. El tiempo con el equipo suspendido no cuenta.
- Al volver a abrir la ventana, dice una vez cuándo se cerró sola.
- Si el equipo guarda carpetas que usan otros equipos, el aviso lo dice: al cerrarse, esas carpetas dejan de estar disponibles para ellos hasta que se vuelva a abrir. Para ese equipo lo recomendable es "no cerrar nunca".
- Al volver a abrir, se recogen los cambios hechos entretanto (6.5).

### 6.14 Búsqueda por nombre (`D-49`)

- Busca en la carpeta actual y sus subcarpetas, o en toda la carpeta compartida si se pide, los elementos cuyo nombre contiene todas las palabras escritas, en cualquier orden y sin distinguir mayúsculas ni tildes (sobre `name_key`). «ano» encuentra «año»; «año» no encuentra «ano» (`D-95`).
- Solo nombres: no busca dentro del contenido.
- No incluye la papelera ni lo excluido por reglas.
- En carpetas de otros equipos busca sobre la lista local, así que funciona con el otro equipo apagado.
- Objetivo: resultados en menos de 300 ms con 100 000 entradas. Se cumple recorriendo la lista entera, así que no hay índice de texto (`D-95`). Código: `core::buscar`.

### 6.15 Deshacer (`D-50`)

- Se deshacen las acciones hechas **desde la app, en esta sesión**: enviar a la papelera y restaurar de ella, renombrar, mover, crear carpeta, añadir archivos, restaurar una versión o una carpeta como estaba, y proteger (`D-96`). Hasta las últimas 20, de la más reciente a la más antigua.
- Deshacer es una operación nueva e inversa (`D-07`): queda en el registro y no borra historial.
- Si el elemento cambió después de la acción, deshacer se rechaza y explica por qué. Excepción: lo renombrado o movido que solo se ha editado vuelve a su sitio con lo editado.
- No deshace cambios hechos fuera de la app ni por otros equipos: para eso están el historial y la papelera.

### 6.16 Abrir archivos (`D-51`)

**Abrir nunca crea una copia que se quede.**

- **En el equipo que guarda la carpeta**, "Abrir" lanza el archivo real con su programa. Los programas, también, como en el Explorador (`D-93`). Si es un texto o un documento y se guarda, la vigilancia de la carpeta registra la versión nueva (6.5). No hay copias de trabajo en este equipo.
- **Fotos, vídeos, audio, imágenes de disco y comprimidos se tratan como no editables**: están o no están. La app solo ofrece "Abrir", nunca "Abrir para editar". No generan versiones ni cambios pendientes. Si un programa llega a modificarlos, queda registrado como sustitución sin contenido anterior (6.5); para cambiar uno a propósito se añade el archivo nuevo (6.9).
- **En otro equipo**, "Abrir" descarga el archivo a la caché, que es temporal y se desaloja sola (8.2). "Abrir para editar" solo existe para textos y documentos, y su copia de trabajo desaparece en cuanto el cambio se ha entregado (8.3).
