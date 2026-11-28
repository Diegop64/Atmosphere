# Atmosphere — Arquitectura · El miembro: caché, edición remota, enviados y descarga independiente

> Parte de [ARQUITECTURA.md](../ARQUITECTURA.md) v0.11 · secciones 8. Los identificadores (`D-xx`, `INV-xx`, `H-xx`, `S-xx`) se explican en el índice.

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

**Un solo almacén local y varios papeles (DUD-17, ESC-18).** El miembro guarda cada contenido una vez, por hash, y lo que cambia es el papel que cumple:

| Papel | Qué es | ¿Se desaloja? |
|---|---|---|
| Caché | Versión descargada | Sí, por antigüedad de uso |
| Fijado | Caché que se mantiene y se actualiza al conectar | No |
| Pendiente | Contenido de un cambio aún no entregado. Es una copia fija, tomada cuando el guardado es estable; nunca apunta al archivo que se está editando. | No, hasta que sale de la bandeja (INV-10) |
| Enviado | Contenido de un cambio ya aplicado (8.4) | Sí, con su propio límite |
| Copia de trabajo | El archivo real en la carpeta de trabajo, para que lo abra otro programa | Al cerrarse, si su cambio está aplicado |

- Un cambio entregado pasa de "pendiente" a "enviado" sin copiar nada.
- Al abrir para editar un archivo no fijado, se mueve de la caché a la carpeta de trabajo en vez de copiarse, para no ocupar el doble.
- Un archivo mayor que el tamaño máximo de la caché se admite de forma temporal y se desaloja al cerrarlo, con aviso.
- Fijar una carpeta es una regla: lo que se añada después dentro de ella también se fija.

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

**Las copias de trabajo son siempre temporales (`D-51`).** No duplican espacio de forma permanente: la copia de trabajo es el propio archivo de la caché, movido; y en cuanto el cambio se ha entregado y el archivo se cierra, desaparece. Para fotos, vídeos y demás archivos no editables no existe "Abrir para editar" (6.16).

### 8.4 Archivo de enviados (`D-23`)

Cada equipo conserva constancia de dos cosas:

- **Lo que otros cambian en sus carpetas.** Ya está cubierto: el anfitrión guarda todas las versiones y el log del espacio.
- **Lo que él cambia en carpetas de otros equipos.** Esto es nuevo. Hoy, una vez entregado un cambio, el miembro podría borrar su copia.

Propuesta: cada miembro guarda un **archivo de enviados** con el contenido de los cambios que hizo en otros equipos, además de su registro en el log.

- Activado por defecto para texto y binarios por debajo del umbral de archivo grande; desactivado para assets y archivos grandes, para no ir contra el objetivo de ahorrar espacio.
- Con tamaño máximo configurable; al llenarse se desaloja lo más antiguo.
- **Ventaja añadida:** es una segunda copia de lo último que cada uno editó. Si el disco del anfitrión falla, los cambios recientes de cada miembro sobreviven en su equipo. No sustituye a una copia de seguridad (`H-03`), pero reduce el daño.

Decidido: se guarda el **contenido**. Además de la segunda copia, permite volver a proponer los cambios que se perdieron si el anfitrión se restaura desde una copia antigua (7.2). Esa reposición es manual: la app muestra qué cambios propios ya no están en el anfitrión y el usuario decide cuáles reenviar.

### 8.5 Descarga independiente (`D-25`)

Además de trabajar sobre una carpeta compartida, un miembro puede **llevarse una copia suelta**: descargar una carpeta (o un archivo) de otro equipo a su disco y hacer con ella lo que quiera, fuera de Atmosphere.

**Qué es:**

- Una copia normal de archivos en la carpeta de destino que elija el usuario. Sin historial, sin vigilancia, sin marcas ni archivos ocultos.
- **Desvinculada**: Atmosphere no recuerda de dónde salió. Lo que se cambie en ella no se envía a ningún sitio, y lo que cambie en el original no le llega.
- Equivale a "Descargar" en un Drive, o a exportar un repositorio sin su `.git`.

**Cómo funciona:**

1. El usuario elige la carpeta remota y un destino local. La app muestra el tamaño total y comprueba que cabe.
2. La copia corresponde a **un estado concreto de la carpeta** (una revisión `seq`), no a una mezcla: si el original cambia durante la descarga, la copia refleja cómo estaba al empezar. Para lo que no tenga versión guardada (assets que cambien a mitad), se descarga lo actual y se avisa.
3. Se transfiere por bloques, verificada por hash y reanudable, igual que cualquier descarga (7.5). Si el anfitrión se apaga a mitad, continúa cuando vuelva.
4. También se puede pedir la copia de una **revisión pasada**: la carpeta tal como estaba en un momento anterior (6.8).

**Reglas:**

- Requiere el permiso `leer`. No requiere ningún permiso de escritura, porque no cambia nada en el anfitrión.
- Queda **registrada en el log del anfitrión** como exportación: qué equipo se llevó qué y cuándo. Es el único rastro; a partir de ahí el anfitrión no controla esa copia (misma limitación que `H-11`).
- Ocupa su tamaño completo en el equipo que descarga. Es una excepción voluntaria al objetivo de ahorrar espacio.
- **El destino no debería estar dentro de una carpeta compartida propia.** Si lo está, la app avisa: los archivos pasarían a versionarse allí como cualquier otro.
- **No hay camino de vuelta automático.** Si más adelante se quieren devolver los cambios al original, se suben como archivos nuevos y pasan por las reglas normales: copia en conflicto para texto y documentos (7.4), pregunta para assets (6.9). La app no puede saber sobre qué versión se trabajó, así que nunca sobrescribe.
