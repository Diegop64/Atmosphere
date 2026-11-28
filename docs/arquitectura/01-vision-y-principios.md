# Atmosphere — Arquitectura · Visión, conceptos, principios e invariantes

> Parte de [ARQUITECTURA.md](../ARQUITECTURA.md) v0.11 · secciones 1 a 4. Los identificadores (`D-xx`, `INV-xx`, `H-xx`, `S-xx`) se explican en el índice.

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

**Palabras de la interfaz (`D-47`).** Estos términos son los del diseño y del código. Lo que ve el usuario usa otras palabras, definidas en INTERFAZ.md 1.2; las principales:

| En el diseño | En la interfaz |
|---|---|
| Espacio | Carpeta compartida |
| Anfitrión | El equipo que guarda la carpeta |
| Miembro | Equipo con acceso |
| Propuesta / bandeja de salida | Cambio pendiente / Pendientes |
| Freno de cambios masivos | Freno de seguridad |

Las historias del backlog están escritas con las palabras de la interfaz, porque describen lo que se comprueba en pantalla.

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
| INV-04 | Ninguna operación hecha a través de la app (sustitución, borrado o conflicto) elimina contenido: el anterior queda en el almacén o en la papelera. Antes de sustituir un archivo se comprueba que el disco no cambió desde la última vez que se registró (6.4). Única excepción, documentada en 6.5: un asset, un archivo grande o un documento sin versión anterior conservada (`D-58`) sobrescrito directamente en el disco del anfitrión; las versiones de documentos que superan el límite de `D-59`; o cualquier cambio en disco con la reserva de espacio agotada. |
| INV-05 | Ningún nombre, ruta o metadato recibido por red, **en cualquiera de los dos sentidos** (de miembro a anfitrión y de anfitrión a miembro), llega a un disco sin validarse con las reglas de 9.7 y resolverse dentro de una raíz local permitida (raíz del espacio, caché, carpeta de trabajo o destino de descarga). |
| INV-06 | Ningún dispositivo no emparejado, o revocado, intercambia un solo byte de catálogo o contenido. |
| INV-07 | Aplicar dos veces la misma propuesta (mismo `op_id`) produce el mismo resultado que aplicarla una vez. |
| INV-08 | La réplica **visible** de un miembro es siempre un estado que el anfitrión tuvo de verdad en algún `seq` (nunca una mezcla). Una puesta al día se monta aparte y se publica de una vez (7.2). |
| INV-09 | Un contenido solo se da por recibido si su hash coincide con el anunciado. |
| INV-10 | Una propuesta sale de la bandeja de salida únicamente cuando el anfitrión confirma que la aplicó o la rechazó de forma definitiva. El contenido de una propuesta rechazada se conserva hasta que el usuario decide qué hacer con él. |
| INV-11 | Dentro de un espacio no hay dos entradas activas cuya ruta coincida tras normalizar Unicode y mayúsculas. |
| INV-12 | Un espacio no puede estar dentro de otro espacio, ni el almacén dentro de un espacio. |
