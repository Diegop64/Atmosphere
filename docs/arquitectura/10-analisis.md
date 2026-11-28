# Atmosphere — Arquitectura · Análisis de lo hablado: fallos, vacíos y ambigüedades

> Parte de [ARQUITECTURA.md](../ARQUITECTURA.md) v0.11 · secciones 12. Los identificadores (`D-xx`, `INV-xx`, `H-xx`, `S-xx`) se explican en el índice.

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
| H-23 | **Pérdida de la identidad de un dispositivo** (reinstalación). El equipo vuelve con un ID nuevo; si era anfitrión, sus miembros ya no lo reconocen. | Sustitución y readopción (9.2, `D-31`). La «copia de recuperación» de la v0.6 se elimina: contradecía las claves no exportables (SEC-05). |

### Revisiones externas (v0.7)

Dos revisiones independientes, de seguridad (38 hallazgos) y de escalabilidad y dudas (24 hallazgos y 41 dudas), están en `revisiones/`. El estado de cada uno (integrado, asignado a una fase, descartado o pendiente) está en `revisiones/SEGUIMIENTO.md`.

### Riesgos técnicos

| ID | Hallazgo | Resolución |
|---|---|---|
| H-16 | **mDNS y cortafuegos.** Redes con aislamiento de clientes, perfil de red "pública" en Windows o cortafuegos corporativos impiden el descubrimiento. | Conexión manual por dirección y diagnóstico de red en la app. |
| H-24 | **iPhone no puede ser un par completo**: iOS limita la ejecución en segundo plano. | En este modelo encaja bien: el iPhone es solo miembro, sincroniza el catálogo al abrir y entrega pendientes entonces. Nunca anfitrión. |
| H-25 | **Vigilar carpetas no es fiable al 100 %**: avisos perdidos, guardados en varios pasos, escrituras a medias. | Escaneo periódico, ventana de estabilidad y reglas de 6.5. |
| H-26 | **Protocolo y esquema evolucionarán.** Equipos con versiones distintas de la app deben entenderse o rechazarse limpiamente. | Negociación de versión y migraciones de esquema desde la primera versión. |
| H-33 | **La copia anticipada duplicaba los documentos.** D-21 contaba con que la copia iba comprimida; Office y PDF ya lo están, así que ocupaba el 100 % (medido en TT-0.05): 50 GB de documentos pasaban a 100 GB. Contradecía el objetivo de ahorrar espacio. | Copia anticipada solo para texto, enlace duro para documentos (`D-58`) y límite de 10 versiones por documento (`D-59`). |
