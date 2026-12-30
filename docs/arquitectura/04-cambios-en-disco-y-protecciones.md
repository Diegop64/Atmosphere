# Atmosphere — Arquitectura · El anfitrión: vigilancia de la carpeta, papelera y protecciones

> Parte de [ARQUITECTURA.md](../ARQUITECTURA.md) v0.11 · secciones 6.5 a 6.7. Los identificadores (`D-xx`, `INV-xx`, `H-xx`, `S-xx`) se explican en el índice.

### 6.5 Cambios hechos directamente en el disco del anfitrión

El árbol real se puede tocar con el Explorador o con cualquier programa (`S-02`). Un **reconciliador** convierte esos cambios en operaciones de origen `disco`:

- **Vigilancia en tiempo real** de la carpeta, más un **escaneo completo periódico**, porque los avisos del sistema operativo se pueden perder.
- **Comparación barata primero**: tamaño y fecha de modificación. Solo si cambian se recalcula el hash.
- **Ventana de estabilidad**: un archivo no se procesa hasta que lleva unos segundos sin cambiar, para no versionar escrituras a medias.
- **Guardados "seguros" de los editores**: muchos programas guardan escribiendo un temporal, borrando el original y renombrando. Si una ruta desaparece y reaparece dentro de la ventana, es una modificación del mismo `file_id`, no un borrado y un alta.
- **Renombrados**: si desaparece una ruta y aparece otra con el mismo hash, es un renombrado. Si la original sigue, es una copia. Si un archivo se renombra y se modifica a la vez fuera de la app, el vínculo se pierde y se registran un borrado y un alta (limitación aceptada, `H-08`).
- **Exclusiones fijas**: temporales y basura del sistema (`~$*`, `*.tmp`, `Thumbs.db`, `.DS_Store`, `desktop.ini`). Solo se indexan archivos normales y carpetas: enlaces simbólicos, uniones, marcadores de archivos en la nube y archivos especiales se excluyen y se avisa (SEC-33).
- **Reglas por espacio (`D-34`)**, con tres políticas por patrón de ruta:
  - `versionar` (por defecto).
  - `sin historial`: se cataloga y se comparte, pero no se guardan versiones ni copia anticipada (como un asset).
  - `excluir`: no entra en el catálogo ni se comparte.

  Al crear un espacio que parece código (contiene `.git`, `package.json`, `Cargo.toml`…), la app **ofrece** una plantilla: `node_modules/`, `target/`, `build/`, `dist/`, `.venv/`, `__pycache__/` → `excluir`; `.git/` → `sin historial`. Sin ella, un solo proyecto de JavaScript añade cientos de miles de entradas y versiones inútiles (ESC-05).
- **Ráfagas (`D-80`)**: para cambios de origen `disco`, si un archivo se guarda más de 5 veces en un minuto, mientras dure la ráfaga se guarda una versión por minuto, la última; los guardados normales, uno a uno. El umbral se cambia por carpeta y, con las reglas, por archivo o carpeta (0 = nunca agrupar). Evita que un programa que guarda cada pocos segundos llene el historial. **Autoguardado (`D-36`, revisado por `D-80`)**: la ventana de 10 minutos (de varias versiones, solo la última) queda como la opción «Ahorrar espacio», apagada por defecto. El primer cambio abre la ventana y la versión se guarda al cerrarse, con lo último (`D-81`): guardando cada 10 s durante una hora, 6 versiones. Los cambios hechos a través de la app o enviados por miembros siempre crean versión.
- **Nombres no válidos** creados en disco (por ejemplo, desde un Mac, con caracteres que Windows no admite): la entrada queda como "no compartible", visible solo en el anfitrión, con una propuesta de nombre corregido. No se envía a los miembros hasta que se renombre (DUD-30).
- **Indexación inicial en dos pasos** (ESC-09): primero solo nombres, tamaños y fechas, para que la carpeta sea navegable en segundos; después, en segundo plano y con límite de uso de disco, los hashes y la copia anticipada (solo texto, `D-58`). Cada archivo se lee una sola vez.

**Reglas nuevas sobre lo que ya existía (`D-54`).** Al añadir una regla `excluir` o `sin historial` que afecta a entradas ya catalogadas:

- Con `excluir`, las entradas **salen de la lista sin pasar por la papelera** y dejan de compartirse. Su historial se conserva. Los archivos en disco no se tocan.
- Con `sin historial`, siguen en la lista, conservan las versiones que ya tenían y dejan de acumular nuevas.
- Antes de aplicar la regla se muestra cuántos elementos afecta.
- Al quitar la regla, las entradas vuelven con el historial que tenían.
- Para los miembros, una entrada excluida desaparece como si se hubiera retirado (lápida sin papelera).

**Mecánica (ESC-10, ESC-11, DUD-28):**

- Los avisos del sistema solo alimentan un **conjunto de rutas pendientes de revisar**, sin duplicados. Nunca se genera una operación por aviso. Un **hilo dedicado** solo vacía el búfer del sistema en ese conjunto y no hace nada más (TT-0.04: cada archivo produce ~4,7 avisos; 472 000 avisos quedan en 100 632 rutas).
- En Windows: `ReadDirectoryChangesW` asíncrona, con llamadas directas al sistema (`D-56`), porque la librería habitual pierde avisos sin decirlo.
- **La vigilancia se arma antes del escaneo inicial, nunca después** (TT-0.04). Windows solo guarda avisos a partir de la primera lectura pedida; lo que cambie entre escanear y armar la vigilancia se perdería sin aviso.
- Si el sistema avisa de que se perdieron eventos, se reescanea de inmediato el subárbol afectado (en Windows, que no dice cuál, la carpeta vigilada entera). Es un camino normal y se prueba como tal. Con un hilo dedicado es **raro**: en TT-0.04, 200 000 cambios con búferes de 64 KB y 1 MB no desbordaron nunca; solo se desborda si el hilo se retrasa (se probó forzándolo, y el reescaneo recupera todo).
- **Identificador del sistema de archivos** (`fs_id`: referencia de archivo en NTFS, inodo en APFS): un renombrado o movimiento dentro del volumen lo conserva, así que se detecta sin leer el contenido. El hash queda como confirmación. Los guardados "seguros" de los editores cambian el `fs_id`; esos los resuelve la ventana por ruta.
- **Ventana de estabilidad:** 2 segundos. Para archivos grandes se comprueba además que nadie los tiene abiertos para escritura, y se comparan tamaño y fecha antes y después de leer.
- **Espera máxima:** 5 minutos. Un archivo que no deja de cambiar (o en ráfaga) pasa al estado visible "cambia sin parar" en lugar de reintentarse en silencio; mientras tanto se guarda una versión por minuto (`D-80`). Las relecturas de lo que no se pudo leer se espacian (2, 4, 8, 16 y 30 s).
- **Escaneo completo:** al arrancar y cada 6 horas, con prioridad baja; es **obligatorio** y es la red de seguridad. Al arrancar se intenta antes recuperar los cambios ocurridos con la app cerrada: eventos guardados de FSEvents en macOS; en Windows, el **diario USN como atajo opcional** (TT-0.04). Se lee sin administrador (`FSCTL_READ_UNPRIVILEGED_USN_JOURNAL`) y trae por identificador los archivos creados, modificados, renombrados y borrados, sin sus nombres (que se leen del disco por `fs_id`). Solo sirve si el volumen tiene el diario activado (activarlo exige administrador, y en el disco de datos del PC de pruebas no lo estaba) y si la marca guardada sigue dentro del diario; si se recreó o ya descartó lo ocurrido, escaneo completo. Que el instalador ofrezca activarlo queda como idea, no como decisión. **Cómo se hace (`D-81`):** la marca (identificador del diario y USN) se guarda en `space.sqlite` cada 30 s y al cerrar, solo cuando no queda nada por mirar; al abrir, los archivos de la lista que cambiaron se reconocen por su `fs_id` y lo nuevo se busca en la carpeta que lo contiene; después, la lectura completa igualmente, que espera como mucho 10 s a que se mire lo del diario.
- **Exclusiones sugeridas añadidas:** `*.pst`, `*.ost`, `*.vhdx`, `*.vmdk`, `*-wal`, `*-shm`, `*.lock`, `*.crdownload`, `*.part`.
- **Emparejar desapariciones y apariciones:** los borrados se retienen unos segundos antes de registrarse, y en un escaneo completo se emparejan todas las desapariciones con todas las apariciones.

**Raíz del espacio movida o disco desconectado (DUD-26):**

- La raíz se identifica por volumen e identificador de la carpeta, no por su ruta; la ruta es solo el último valor conocido.
- Si la raíz no está o no es la misma carpeta, el espacio pasa a **"no disponible"**. Nunca se interpretan como borrados: se comprueba otra vez antes de anotar cada grupo de cambios (`D-90`). Los miembros lo ven así y sus propuestas se retienen.
- Si la carpeta aparece en otra ruta del mismo volumen, se ofrece actualizar la ruta. Si solo cambia la letra de unidad, se actualiza sola.
- Cuando el sistema pide expulsar el disco, la app guarda lo pendiente y lo suelta sola; si no se quita, vuelve a usarlo (`D-90`; en macOS, pendiente).
- Al volver: escaneo completo antes de admitir propuestas.
- Un disco con `.atmosphere` conectado a **otro** equipo no se abre como anfitrión (lo delata el identificador del anfitrión guardado).

**Qué se conserva cuando el cambio se hace en disco:**

- **Texto:** el contenido anterior sigue en el almacén, porque se copió allí cuando se creó esa versión (6.1). El reconciliador solo tiene que guardar el contenido nuevo como versión siguiente.
- **Texto por encima del umbral de archivo grande:** no hay copia anticipada, así que el contenido anterior se pierde, igual que en un asset. Se registra (una entrada `purgar` «ruta (vN, sobrescrita)», `D-81`) y se avisa (A-02, una vez por archivo, al aparecer en la carpeta).
- **Documento (binario), `D-58`:** no hay copia anticipada. Si el programa guardó con un archivo nuevo, el enlace duro del historial conserva el contenido anterior y pasa a ser esa versión; se crea un enlace nuevo al archivo actual. Si el programa escribió encima, el contenido anterior se pierde: se registra y se avisa. *(Probado en TT-0.05: PDF Gear y el Bloc de notas escriben encima; aceptado en `D-58`.)*
- **Asset sobrescrito:** el contenido anterior se pierde. Queda registrado su hash y el aviso en la actividad, pero no es recuperable. Es la única excepción a INV-04 y es coherente con que los assets no se versionan.
- **Asset borrado desde el Explorador:** igual; el archivo va a la papelera de Windows o macOS, no a la de Atmosphere.

Para no depender de esto, la recomendación de uso es hacer los cambios de assets a través de la app, que sí conserva lo anterior en la papelera.

Los cambios hechos en disco no pasan por permisos ni aprobaciones (los hace el dueño del equipo), pero sí por el freno de cambios masivos (6.7). Si el freno salta con origen `disco`, el espacio se **congela** hacia los miembros: siguen viendo el estado anterior a la ráfaga y sus propuestas esperan, hasta que el propietario acepta o revierte. Así los miembros nunca ven un estado a medias (DUD-22, INV-08).

### 6.6 Borrado y papelera

- **Borrar** marca la entrada como borrada (lápida), mueve el contenido al almacén y aumenta `seq`. No destruye nada.
- **La papelera** es una vista: las entradas borradas de un espacio, restaurables. No duplica contenido.
- **Restaurar** crea una operación nueva; no reescribe el historial. Lo mismo vale para volver a una versión anterior: "restaurar la v3" crea una v6 con el contenido de la v3.
- **Purgar** (destruir de verdad) solo lo puede hacer el propietario del anfitrión, desde el propio anfitrión, y queda registrado. Con la retención actual (`D-12`) nada se purga solo.
- **"Quitar de este equipo"** en un miembro no es un borrado: solo elimina su copia en caché (sección 8.2).

**Nombre al restaurar con el sitio ocupado.** Si al restaurar algo su nombre ya está en uso, se restaura como `nombre (restaurado).ext`, o `nombre (restaurado 2).ext` si ese también existe, y se avisa.

**Quitar miembros y espacios (DUD-25):**

| Acción | Dónde | Efecto |
|---|---|---|
| Quitar un miembro de un espacio | Anfitrión | Corta su acceso al momento. El miembro borra su réplica; conserva sus copias de trabajo, y lo que tenía pendiente pasa a "cambios no entregados". |
| Abandonar un espacio | Miembro | Igual, por iniciativa propia. Avisa si hay cambios pendientes y ofrece entregarlos antes. |
| Dejar de compartir (archivar) | Anfitrión | Retira a todos los miembros y deja de vigilar. La carpeta no se toca y el historial se conserva. Si se vuelve a compartir esa carpeta, se ofrece reanudar, y lo que cambió mientras tanto se recoge entonces (`D-89`). |
| Eliminar el historial | Anfitrión | Purga, con desbloqueo local y estimación del espacio liberado. La carpeta nunca se toca. |

**Lo que se limpia aunque se conserve todo (DUD-24):**

- **Propuestas ya aplicadas:** al conectar, cada miembro indica el menor contador que aún tiene en su bandeja. Lo anterior ya no se puede reenviar y su registro se borra pasados 90 días.
- **Lápidas:** la de una entrada con contenido conservado **es** la papelera y no se retira. Sí se retiran las de entradas sin contenido conservado o "sin historial". Un miembro que lleve más tiempo desconectado que la lápida más antigua retirada hace una resincronización completa.

### 6.7 Protecciones

| Protección | Comportamiento |
|---|---|
| **Entrada protegida** | Marca sobre un archivo o carpeta. En el equipo donde está, la app pide una confirmación aparte para borrarla, sustituirla o moverla (`D-89`). Los borrados y sustituciones propuestos por miembros quedan en espera hasta que el propietario del anfitrión los aprueba. |
| **Freno de cambios masivos** | Si un origen borra o modifica más de un umbral de entradas en poco tiempo, sus operaciones siguientes quedan en cuarentena hasta aprobación. Protege frente a ransomware o a un error en un miembro. Para el origen `disco`, el freno avisa y pausa la propagación, pero no puede impedir el cambio. |
| **Cuota por miembro** | Límite de espacio que las propuestas de un miembro pueden ocupar en el anfitrión. Evita llenar el disco ajeno. |
| **Límite de ritmo** | Tope de operaciones y de bytes por minuto y por miembro. |

Las propuestas en espera de aprobación aparecen en una **bandeja de aprobaciones** del anfitrión. El miembro las ve como "pendiente de aprobación", distinto de "pendiente de entrega".

**Freno de cambios masivos, en detalle (`D-44`, SEC-14, DUD-35):**

- **Origen:** cada dispositivo autor es un origen; el disco del anfitrión es otro; la interfaz local, otro.
- **Qué cuenta:** borrados y cambios de contenido, en archivos distintos. Las altas no cuentan, ni los cambios de un archivo en sus primeros 5 minutos (`D-91`). Los renombrados cuentan solo si cambian la extensión. Una versión cuyo tipo deja de casar con su extensión cuenta por diez.
- **Umbral (`D-44`):** más de **100** entradas borradas o modificadas en 5 minutos por un mismo origen. El número es un ajuste de la app, modificable; con 0 el freno queda desactivado. En el uso previsto no se modifican tantos archivos de golpe, así que un valor bajo apenas molesta.
- **Umbrales lentos:** contadores diario y semanal derivados del mismo número (5 y 20 veces), para un ransomware que cifra despacio. Solo avisan.
- **Al saltar, en la fase 1** (cambios hechos en el disco del propio equipo o desde su interfaz, `D-91`): aviso con el recuento y la lista, y dos acciones: **"Entendido"** y **"Restaurar lo eliminado"**, que recupera de la papelera lo recuperable y lista lo que no.
- **Al saltar, desde la fase 4** (cambios de otro equipo): las operaciones siguientes de ese origen quedan retenidas, y **"Deshacer estos cambios"** restaura cada entrada cambiada por ese origen desde el inicio de la ráfaga a su versión anterior, también las modificaciones, como operaciones nuevas (`D-07`).

**Bandeja de aprobaciones (SEC-16):**

- Muestra el alias local del equipo y su huella corta, nunca el nombre que declara.
- Para cada propuesta: operación, ruta con su extensión real, tamaño antes y después, y el diff si es texto. Las dependientes van agrupadas.
- Una aprobación vale para la versión que el propietario vio. Si el archivo cambió entretanto, vuelve a pendiente.
- "Aprobar todo" pide desbloqueo local y muestra un resumen. Lo retenido por el freno va aparte, con "Rechazar todo" como acción destacada.
- Las pendientes caducan a los 30 días y vuelven al miembro como "caducada".

**Límites que no se pueden desactivar (SEC-15):** la reserva de espacio libre (6.1), un tope de contenido en preparación por miembro, un tope de propuestas pendientes de aprobación por miembro y un tope de copias en conflicto por archivo y autor (a partir de la tercera, la propuesta se queda en el miembro como conflicto).
