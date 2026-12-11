# Atmosphere — Arquitectura · Seguridad: amenazas, identidad, transporte, permisos, registro y validación

> Parte de [ARQUITECTURA.md](../ARQUITECTURA.md) v0.11 · secciones 9. Los identificadores (`D-xx`, `INV-xx`, `H-xx`, `S-xx`) se explican en el índice.

## 9. Seguridad

### 9.1 Modelo de amenazas

**Nivel de confianza (`D-18`).** Los dispositivos emparejados pertenecen a un núcleo familiar o de alta confianza. Esto relaja la gestión, no la seguridad:

- **Lo que no se relaja:** cifrado y autenticación de todo el tráfico, emparejamiento verificado, permisos comprobados en el anfitrión, validación de rutas, logs firmados y reversibilidad de todo cambio. Un equipo de confianza puede estar infectado o ser robado, y la red de casa incluye dispositivos que no son de confianza (televisores, domótica, invitados).
- **Lo que sí se simplifica:** no hay permisos por carpeta dentro de un espacio, las cuotas y el límite de ritmo vienen desactivados por defecto, y no se defiende contra un miembro que conserva lo que ya descargó.
- El freno de cambios masivos y las entradas protegidas vienen activados, porque protegen de errores y de ransomware, no de personas.

| Amenaza | Defensa |
|---|---|
| Otro dispositivo de la LAN escucha o suplanta | Cifrado y autenticación mutua con claves fijadas (9.2). No hay tráfico en claro salvo el anuncio de descubrimiento. |
| Otro dispositivo de la LAN intenta reconocer o seguir al equipo | Ni el anuncio mDNS ni el saludo TLS llevan su identidad: solo la enseña dentro del canal a quien demuestra antes que es un par (`D-64`, 9.3). |
| Un par comprometido se hace pasar por el anfitrión de una carpeta ajena | Las carpetas remotas se identifican por quién las comparte y el usuario acepta cada una (`D-65`, 7.2). |
| El anfitrión reescribe lo que un miembro ya vio | El testigo y la prueba de extensión lo detectan; el miembro guarda la prueba firmada y avisa (`D-68`, 7.2). |
| Un programa malicioso del propio equipo vuelve a un registro de par firmado anterior ("activo" en vez de "revocado") | El mayor número firmado por la clave de administración se guarda en el almacén seguro y se comprueba al arrancar; si no cuadra, **modo seguro** (9.2, RP-25). |
| Un miembro legítimo, pero comprometido, intenta dañar | Permisos mínimos por espacio, protecciones (6.7), todo cambio es reversible, validación estricta de rutas. |
| Robo o pérdida de un equipo | Cifrado de disco del sistema operativo, claves en el almacén seguro del sistema, revocación del dispositivo. |
| Manipulación de registros | Logs encadenados por hash y firmados (9.5). |
| Ransomware en un miembro | Freno de cambios masivos y versiones anteriores intactas en el anfitrión. |
| Ransomware en el anfitrión | **No cubierto por la app**: puede cifrar árbol y almacén. Solo lo cubren las copias de seguridad externas (`H-03`). |
| Contenido malicioso subido por un miembro | El anfitrión nunca ejecuta ni interpreta lo recibido. La detección de tipo usa solo los primeros bytes. |

**Fuera del alcance:** un atacante con control de administrador del anfitrión, y un miembro que conserva lo que ya descargó tras ser revocado (`H-11`).

**Las amenazas van en las tres direcciones:** de la red hacia cualquier equipo, del miembro hacia el anfitrión y del anfitrión hacia el miembro. Como todo equipo puede ser ambas cosas, cada uno valida lo que recibe del otro (INV-05). El modelo detallado, mensaje a mensaje, está en `PROTOCOLO.md` apartado 8 (TT-0.10, revisado por un revisor independiente).

**Quién puede escribir en un espacio.** Solo un dispositivo emparejado, con permiso de escritura en ese espacio. Un equipo que no esté emparejado (otro PC de la casa, un móvil de un invitado, un dispositivo conectado a la Wi-Fi) no recibe ni respuesta. Un equipo emparejado pero sin permiso de escritura en ese espacio tampoco puede escribir. Desde Internet no se llega, porque no se abren puertos en el router.

**Ejecutables (`D-28`).** No se bloquean ni se marcan los ejecutables que llegan de otro equipo: en este uso casi no existen, y la vía para que alguien ajeno los introduzca ya está cerrada por el emparejamiento. Queda como posible mejora (sección 15).

### 9.2 Identidad, autenticación y emparejamiento (`D-06`, `D-30`)

**No hay contraseñas.** Una contraseña se puede adivinar probando desde la red, reutilizar entre equipos o robar de una base de datos. Cada equipo se identifica con claves.

**Tres claves por equipo, cada una con un uso:**

| Clave | Dónde vive | Para qué | Por qué separada |
|---|---|---|---|
| **Identidad** | Chip de seguridad (TPM, Secure Enclave) si existe; si no, almacén seguro del sistema (solo en Windows: un Mac sin Secure Enclave no es compatible, `D-72`) | Es el equipo. Firma sus certificados de conexión de corta duración y los de su clave de operación, los puntos de control del log y los avisos de revocación (P-8). | No se puede copiar fuera del equipo. Su ID es el hash SHA-256 completo de la clave pública. |
| **Administración** | Chip o almacén del sistema, **con presencia del usuario**: en Windows, Windows Hello (RSA-2048, porque Hello no admite P-256; `D-60`); en macOS, Secure Enclave con Touch ID o la contraseña del Mac (P-256; el chip entrega la clave como un bloque cifrado que solo él sabe usar y que se guarda en un archivo, `D-63`) | Firma cada emparejamiento, revocación y cambio de permisos. El núcleo ignora cualquier registro de pares o permisos sin esa firma. Se crea al emparejar el primer equipo, no en el primer arranque (`D-71`). | Un programa malicioso con la sesión abierta no puede dar acceso a nadie sin que el usuario lo autorice en persona (SEC-11). |
| **Operación** | Memoria, rotada cada 24 h, certificada por la clave de identidad | Firma las propuestas y los justificantes (`D-67`). Cada firma lleva su certificado, así que sigue siendo atribuible al equipo. | Firmar en el chip es lento: unos 12 ms por firma en el TPM del PC de pruebas y en el Secure Enclave del Mac M1 (TT-0.06), entre 140 y 450 veces más que en memoria; 5 000 propuestas serían un minuto solo en firmas. Depende del fabricante del TPM (ESC-02). |

Algoritmo base: ECDSA P-256, el único común a TPM y Secure Enclave (SEC-21). Excepción: la clave de administración en Windows es RSA-2048, porque Windows Hello no admite otra; como su firma solo la verifica el propio equipo, no afecta a lo que intercambian los equipos (`D-60`). La versión del protocolo fija un único conjunto de algoritmos; no se negocian sueltos.

Una precisión honesta: "ligada al hardware" significa que la clave **no puede salir** del equipo. Un programa que se ejecute con la sesión del usuario sí puede usarla mientras esté en él. Por eso las acciones delicadas usan la clave de administración, que exige presencia.

**Emparejamiento, paso a paso (SEC-03).**

1. En el equipo A se pulsa "emparejar" (pide desbloqueo local). A acepta peticiones solo durante 5 minutos y muestra un **código de 8 dígitos** de un solo uso.
2. B se conecta a A y abren un canal TLS 1.3 con un certificado efímero que no identifica a nadie (`D-64`): cifrado, pero no autenticado. Dentro del canal, cada uno muestra su identidad en un mensaje (`IDENTIDAD`): su certificado de identidad y una firma de su clave de conexión sobre un valor que exporta esa conexión TLS concreta.
3. Dentro de ese canal ejecutan **CPace**, un intercambio de claves autenticado por contraseña estándar, con:
   - contraseña = el código tecleado en B;
   - identidades = los ID de A y de B: el SHA-256 de su clave pública de identidad, que cada uno demuestra tener con su mensaje `IDENTIDAD` (no la huella de los certificados de conexión, que se renuevan cada 24 h; set F, 2026-11-19);
   - contexto = `"atmosphere-pair-v1"` más un valor que exporta esa conexión TLS concreta.

   Esto ata el resultado a las dos claves y a esa conexión: alguien en medio, aunque esté en la red, tendría que conocer el código, y solo tiene un intento.
4. **Confirmación en ambos sentidos:** cada equipo demuestra al otro que obtuvo la misma clave. Si falla, se aborta y cuenta como intento. Con tres intentos fallidos se cierra la ventana.
5. Ya autenticados, intercambian su clave pública de identidad. En cada equipo el usuario pone un **alias local** ("Portátil de Ana"); el nombre que propone el otro equipo es solo una sugerencia. Se confirma con desbloqueo local y queda firmado con la clave de administración.
6. Ambos derivan un **secreto de pareja**, que sirve para reconocerse en la red sin anunciar su identidad y para demostrar, al conectar, que se es un par (9.3).

Si la conexión se corta justo cuando un lado ya guardó al otro y el otro no, el emparejamiento queda **a medias**: el primero no supera `AUTH` al conectar y muestra "el otro equipo no te reconoce; empareja de nuevo o quítalo". No da acceso a nada.

**Cómo encuentra B a A (`D-52`).** Fuera del emparejamiento, un equipo no revela nada a quien no conoce (9.3). Durante los 5 minutos de emparejamiento, y solo entonces, A se anuncia en la red de casa como "equipo esperando emparejamiento", sin nombre ni identificador, y muestra en pantalla su dirección junto al código. B lo ve en su lista o, si la red bloquea el descubrimiento, se escribe esa dirección a mano. El código se teclea siempre a mano.

Emparejar no da acceso a nada: solo permite conceder después permisos sobre espacios concretos.

**Conexiones posteriores (`D-64`).** TLS 1.3 con certificado efímero, sin reanudación de sesión ni datos tempranos. Dentro del canal, antes de nada más:

1. El que llama demuestra que conoce el **secreto de pareja** (`AUTH`, un HMAC sobre el valor exportado de esa conexión). El otro lo compara con el de cada par activo; si no coincide ninguno, cierra sin enviar nada. El que responde demuestra lo mismo.
2. Solo entonces se enseñan su **identidad** (`IDENTIDAD`): la cadena de certificados (conexión de corta duración firmada por la identidad) y una firma de la clave de conexión sobre el valor exportado. Se acepta solo si es el par cuyo secreto coincidió, sigue activo y tiene registro firmado válido.

Hacen falta las dos pruebas: el secreto esconde la identidad a los desconocidos; la firma ata la conexión a la clave de identidad, que no sale del chip (robar el secreto no basta para hacerse pasar por el equipo). El chip firma una vez al día, no en cada conexión. Si lo único que falla son las fechas del certificado, se avisa de que **el reloj de uno de los dos equipos está desajustado** (más de 10 minutos; con menos, avisa `HELLO`, RP-37). Los permisos se comprueban de nuevo en cada operación, no solo al conectar.

**Revocar (SEC-04, P-8).** Revocar es una decisión de cada equipo sobre sus emparejamientos, con desbloqueo local y firma de administración: corta al momento las conexiones con el revocado. Para que el resto se entere, el equipo que revoca envía un **aviso firmado con su clave de identidad** (no con la de administración, que solo se verifica en el propio equipo y en Windows es RSA, `D-60`) a todos sus pares, que lo reenvían al conectar durante 30 días, de modo que llega también a los que estaban apagados. Quien lo recibe, y solo si el emisor es un par suyo activo, **suspende** al dispositivo señalado: no supera `AUTH`, así que no recibe catálogo ni contenido. La suspensión no necesita firma: es el propio aviso pendiente. El usuario **confirma** o **descarta**, con desbloqueo local. No revoca solo, para que un equipo comprometido no pueda usar avisos falsos para sabotear. Si el emisor vuelve a emparejar al revocado, emite un aviso de **anulación** que levanta las suspensiones (RP-24).

**Contra volver a un registro anterior (RP-25).** Cada cambio de pares o permisos firma un registro nuevo con un número que crece. Un programa con acceso a `device.sqlite` podría borrar el registro "revocado" y dejar el "activo" anterior, que también lleva firma válida. Por eso el equipo guarda **en el almacén seguro del sistema el mayor número firmado** y anota cada registro en su registro del dispositivo, que va encadenado. Al arrancar lo comprueba; si no cuadra, arranca en **modo seguro**: no acepta conexiones y avisa al usuario, que lo revisa con desbloqueo local.

**Equipo reinstalado o formateado (`D-31`).** Al reinstalar, el equipo genera una identidad nueva: las claves no se exportan ni hay copia de recuperación que robar.

- **Si se reinstala un miembro (PC2):** se empareja de nuevo con algún equipo. Después, en cada anfitrión, se indica con desbloqueo local "este equipo sustituye a PC2": hereda su alias y sus permisos, y la identidad antigua queda revocada. Lo que PC2 tuviera pendiente de entregar se pierde con el formateo.
- **Si se reinstala un anfitrión (PC1) y el disco de datos sobrevive** (por ejemplo, se formatea `C:` y los espacios están en `F:`): la app nueva encuentra `.atmosphere` en el volumen y ofrece **readoptar** los espacios. Lo hace con época nueva, porque es otra identidad. Los miembros se emparejan con el PC1 nuevo y confirman "este equipo sustituye a PC1"; entonces resincronizan y rehacen sus propuestas pendientes (7.3). Los permisos se vuelven a conceder desde el PC1 nuevo, con la lista anterior como propuesta.
- **Si el disco de datos no sobrevive:** los archivos y su historial se pierden. Solo los recuperan una copia de seguridad externa y, en parte, los archivos de enviados de los miembros (8.4).

**Qué queda por validar con código.** No se inventa criptografía: TLS 1.3, CPace y ECDSA son piezas estándar. Lo propio es cómo se combinan, y eso está escrito como especificación (`PROTOCOLO.md`) y revisado por un revisor independiente en la fase 0 (TT-0.10, SEC-38). Comprobado en la fase 0: claves en el TPM y en el Secure Enclave, que no se pueden exportar (TT-0.06); Windows Hello y Touch ID (TT-0.06, `D-60`, `D-63`); CPace implementado sobre piezas auditadas y contrastado con los vectores del borrador, porque ninguna librería de Rust está auditada (TT-0.07). Queda: tres combinaciones hechas a mano (CPace, la huella del catálogo con LtHash y la autenticación dentro del canal) que conviene revisar con alguien de fuera antes de la fase 2; los vectores de prueba que faltan (RP-30, al empezar la fase 2); y, en la fase 2, pruebas con un intermediario simulado y un par malicioso.

### 9.3 Transporte

- **TLS 1.3 con certificado efímero y autenticación dentro del canal** (9.2, `D-64`): primero `AUTH` con el secreto de pareja y después `IDENTIDAD`, las dos atadas al valor exportado de la conexión. Solo TLS 1.3 y un único conjunto de algoritmos por versión de protocolo (`TLS_AES_128_GCM_SHA256`, X25519, ECDSA P-256). Sin reanudación ni datos tempranos. El saludo TLS y `AUTH` tienen tiempo límite, y los intentos fallidos cuentan contra un límite por dirección.
- **Antes de autenticar no se revela nada**: ni nombres de espacios, ni de archivos, ni del equipo, **ni su identidad**: un dispositivo no emparejado solo ve un certificado efímero, y si no supera `AUTH` la conexión se cierra sin enviarle nada. Las conexiones sin completar se cortan rápido para no agotar recursos. La única excepción son los 5 minutos de una ventana de emparejamiento, en los que el equipo que muestra el código enseña su identidad a quien se conecte a ese puerto (`D-64`).
- **Descubrimiento por mDNS sin identidad visible (SEC-20).** El anuncio no lleva el ID del equipo, que permitiría rastrearlo: lleva un nombre aleatorio que cambia cada hora y, para cada par, una etiqueta derivada del secreto de pareja. Solo los equipos emparejados se reconocen entre sí. Como alternativa, dirección y puerto introducidos a mano, porque algunas redes bloquean mDNS (`H-16`).
- **Solo en redes de casa (`D-37`).** La app solo anuncia y escucha en redes que el usuario marcó como "casa" (perfil de red privado y puerta de enlace reconocida). En cualquier otra red, un portátil no anuncia nada ni abre puerto.
- **Versión de protocolo** acordada en `HELLO`, ya dentro del canal autenticado. Versión mínima configurable; un equipo que ofrece menos se rechaza con un aviso visible. `HELLO` lleva la hora de cada equipo: si difieren en más de 5 minutos, se avisa de que el reloj está desajustado.
- **Transporte**: TLS 1.3 sobre TCP con flujos multiplexados, en dos conexiones por pareja (control y datos), las dos con la identidad fijada y del mismo par (7.6, `D-42`, `D-61`).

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
| `auditar` | Ver el log completo del espacio (por defecto, solo el propietario). Un miembro ve siempre sus propias entradas. |

No hay permisos por archivo dentro de un espacio, salvo la marca de protegido. Si dos grupos de archivos necesitan accesos distintos, son dos espacios.

**Implicaciones (P-19).** Todo permiso exige `ver`, y `auditar` exige `leer`, porque el registro completo contiene propuestas firmadas con hashes de contenido que no se pueden recortar (SEC-25). Un registro de miembro que no lo cumpla es inválido.

**Perfiles (`D-66`).** En la interfaz no se muestran casillas, sino cinco perfiles sobre esos mismos permisos, por equipo y por carpeta:

| Perfil | Qué puede hacer el otro equipo | Permisos |
|---|---|---|
| Solo ver | Ver nombres, tamaños y fechas; no puede abrir nada | `ver` |
| **Leer y descargar** (por defecto) | Además, abrir, descargar y ver versiones anteriores | + `leer` |
| Añadir y modificar | Además, crear archivos y carpetas y modificar los existentes. Añadir y modificar son el mismo permiso | + `escribir` |
| Editar | Además, renombrar y mover | + `organizar` |
| Control total | Además, mandar a la papelera y restaurar | + `borrar`, `restaurar` |

`auditar` es una casilla aparte, desactivada por defecto, que solo se puede marcar con un perfil que incluya `leer`. En "Avanzado" se ven y cambian los permisos sueltos; si la combinación no es la de ningún perfil, se muestra como "Personalizado". Cambiar de perfil firma un registro de miembro nuevo y se aplica al momento.

**Revisión de cambios (`D-66`).** Además del perfil, cada miembro tiene un interruptor: **revisión automática** (por defecto: sus propuestas se aplican sin esperar, salvo lo protegido) o **revisar antes de aplicar** (toda propuesta suya que cambie algo espera la aprobación del propietario, con el mismo mecanismo que las entradas protegidas, 6.7). Va firmado en el registro de miembro y el miembro lo conoce, para que su interfaz le diga "tus cambios esperan aprobación". La marca de protegido y la congelación del espacio siguen funcionando igual con cualquier valor del interruptor.

**Se evalúa el efecto, no el nombre de la operación (SEC-12).** Sustituir un asset exige `escribir` y `borrar`; modificar un archivo que estaba en la papelera exige `escribir` y `restaurar` (si falta, se crea una copia en conflicto). Si al miembro le falta el permiso para la opción que eligió al subir una foto, se aplica "conservar ambas". La matriz completa está en la ficha de SEC-12.

**Matriz de permisos por efecto:**

| Lo que ocurre | Permisos necesarios |
|---|---|
| Recibir el catálogo | `ver` |
| Descargar, ver versiones, descarga independiente | `leer` |
| Crear un archivo o carpeta | `escribir` |
| Modificar un archivo | `escribir` |
| Modificar un archivo que estaba en la papelera | `escribir` |
| Renombrar o mover | `organizar` |
| Enviar a la papelera | `borrar` |
| Sustituir un asset (el anterior va a la papelera) | `escribir` y `borrar` |
| "Renombrar la existente" al subir un duplicado | `organizar` |
| Restaurar de la papelera | `restaurar` |
| Volver a una versión anterior | `restaurar` y `escribir` |
| Ver la papelera y su contenido | `restaurar` |
| Ver el log completo | `auditar` |

- Los permisos se comprueban **en el momento de aplicar**, no al recibir. Si entre la llegada y la aprobación el autor perdió el permiso o fue revocado, la propuesta se rechaza.
- Cualquier operación de un miembro que cambie el contenido, el nombre, la ubicación o el estado de borrado de una entrada protegida, o que saque o meta entradas en una carpeta protegida, requiere aprobación.
- `leer` incluye el historial anterior a la fecha de alta del miembro, salvo que el espacio se configure como "solo desde su alta".

**Con `ver` y sin `leer`** el miembro ve nombres, tamaños y fechas, pero no recibe hashes de contenido ni puede descargar nada (SEC-25).

### 9.5 Registro de actividad (`D-29`)

**Cada equipo es responsable de lo que hace, y ambos lados lo anotan.**

- **Log del espacio (en el anfitrión):** una entrada por operación aplicada, rechazada o en conflicto, y por cada descarga. Las propuestas se guardan con la firma de su autor, así que cada cambio remoto es atribuible sin depender de la palabra del anfitrión.
- **Log del dispositivo (en cada equipo):** emparejamientos, conexiones, cambios de permisos, y todo lo que ese equipo hace en espacios ajenos: propuestas enviadas, descargas, exportaciones.
- **Registro bilateral con justificantes.** Cuando PC2 descarga algo de PC1 o le envía un cambio, **los dos lo anotan**, y cada uno guarda un justificante firmado por el otro: PC1 guarda "PC2 confirma que recibió X" y PC2 guarda "PC1 confirma que aplicó Y en la revisión N". Ningún equipo puede borrar o alterar su log sin que el otro conserve la prueba. Los justificantes se firman con la **clave de operación** (`D-67`): hay uno por propuesta aplicada, y en el chip serían un minuto de firmas por cada 5 000. Hay cuatro tipos: resultado (de una propuesta), sincronizado, descargado y exportado.
- **Cadena y puntos de control.** Cada entrada incluye el hash de la anterior. Cada 1 000 entradas o 60 segundos (y siempre al cerrar) el equipo firma la cabeza de la cadena con su clave de identidad; además, **cada pasada de sincronización cierra con un punto de control de su revisión exacta** (`seq = S`), creado si no existe. Ese punto de control es el que se envía a los miembros (7.2) y el que estos guardan como testigo. Para comprobar que un registro continúa otro, el anfitrión da una **prueba de extensión** con resúmenes encadenados (P-3), sin enviar el registro entero. El registro del dispositivo tiene sus propios puntos de control, que no viajan y protegen `device.sqlite`.
- **Qué detecta y qué no.** Detecta cualquier alteración hecha por quien no tiene la clave del equipo, y cualquier reescritura de algo que otro equipo ya vio. No puede impedir que un equipo trunque o reescriba **su propio** log antes de que nadie lo vea: eso solo lo delatan los justificantes y testigos que guardan los demás. Cuando un miembro detecta una reescritura, no bloquea la carpeta: guarda las dos firmas como prueba y avisa (`D-68`, 7.2).
- Los logs contienen nombres de archivo: son datos privados. El log completo de un espacio requiere `auditar` (9.4).

- **Las descargas se registran agrupadas** (una entrada por lote o por minuto) en un registro aparte que no pasa por la cola de operaciones: un equipo que recorre 5 000 fotos no debe generar 5 000 escrituras en cadena (ESC-19).

### 9.6 Datos en reposo

La app **no cifra por su cuenta** los datos en disco; se apoya en el cifrado de disco del sistema (`D-16`).

- **Requisito:** cifrado de disco del sistema operativo (BitLocker, FileVault) en todos los equipos. La app lo comprueba al arrancar y **en cada volumen que aloja un espacio**, y avisa de forma visible si falta.
- **Por qué no cifrado propio:** el árbol real debe ser legible desde el sistema, así que la versión actual de cada archivo está en claro justo al lado. Cifrar solo el historial y la caché protegería una parte de lo mismo que queda expuesto en la otra, a cambio de gestionar claves y de poder perder datos si se pierden.
- **Lo que sí hace la app:**
  - Las claves privadas viven en el chip de seguridad o en el almacén seguro del sistema, nunca en archivos.
  - La carpeta de datos de la app (historial, caché, cambios pendientes, bases de datos) tiene permisos restringidos al usuario que la ejecuta.
  - Todo lo que sale por la red va cifrado siempre (9.3).
- **Qué cubre y qué no:** el cifrado de disco protege del robo o la pérdida del equipo apagado. No protege de un programa malicioso que se ejecute con la sesión abierta; frente a eso no hay cifrado en reposo que valga, y las defensas son las de 6.7 y las copias externas.
- Los espacios cifrados desde la app, para datos especialmente sensibles, quedan como posible mejora (sección 15).

### 9.7 Validación de rutas y nombres

Toda ruta y todo nombre recibidos se validan **en quien los recibe**, sea anfitrión o miembro, antes de tocar el disco (INV-05):

- Sin `..`, sin rutas absolutas, sin letras de unidad, sin separadores mezclados.
- **Las operaciones de disco se hacen por manejadores, no por rutas** (SEC-07): se abre la raíz una vez, se desciende carpeta a carpeta sin seguir enlaces ni uniones, y se crea o renombra relativo a la carpeta padre ya abierta. Así no hay hueco entre validar una ruta y usarla. Las altas usan "crear solo si no existe".
- Se rechazan nombres con caracteres de control, invisibles o de dirección de texto, nombres cortos de Windows del tipo `ARCHIV~1.TXT` y flujos alternativos (`archivo:secreto`) (SEC-19).
- Longitud máxima: 255 por nombre y 200 caracteres por ruta relativa al espacio, para que quepa en cualquier equipo (DUD-41).
- La ruta final, ya resuelta, debe quedar dentro de la raíz del espacio. No se atraviesan enlaces simbólicos ni uniones.
- Nombres normalizados a Unicode NFC. Unicidad sin distinguir mayúsculas (INV-11).
- **Conjunto portable de nombres** (`D-14`). Cada sistema tiene reglas distintas para nombrar archivos:
  - Un Mac permite `informe: versión final?.txt`; Windows no puede crear ese archivo.
  - En Windows, `Foto.jpg` y `foto.jpg` son el mismo archivo; en otros sistemas pueden ser dos.

  Para que cualquier archivo se pueda descargar en cualquier equipo, Atmosphere solo admite nombres válidos en todos. Si un nombre no lo es, no se rechaza el archivo sin más: se propone un nombre corregido. En concreto, se rechazan los caracteres prohibidos en Windows (`< > : " / \ | ? *`), los nombres reservados (`CON`, `NUL`, `COM1`…), los nombres terminados en punto o espacio y las rutas que superen la longitud máxima.
- **Todo nombre que genera la propia app** (copias en conflicto, sufijos, restaurados) pasa por el mismo validador. Las copias en conflicto usan el alias local del equipo y la fecha en formato `2026-11-14 1032`, nunca el nombre que declara el otro equipo (SEC-18, DUD-27).

### 9.8 Interfaz (SEC-08)

La interfaz de Tauri muestra nombres y textos que vienen de otros equipos, así que se trata como no confiable:

- Política de contenido estricta, sin código en línea ni contenido remoto; navegación y ventanas nuevas bloqueadas **en el núcleo**: la ventana se crea desde Rust con `on_navigation` (solo las páginas propias de la app) y `on_new_window` (siempre denegado) (HU-1.54). `withGlobalTauri` sigue activo porque la interfaz no tiene empaquetador; no amplía nada, porque la política de contenido solo deja ejecutar los scripts de la app.
- Los programas del sistema se lanzan con su ruta completa, sacada de la API de Windows, nunca por el `PATH` ni con variables de entorno (HU-1.54).
- La interfaz no tiene acceso directo al disco ni a la consola: llama al núcleo con identificadores (`space_id`, `file_id`), nunca con rutas.
- Las acciones delicadas las autoriza el **núcleo** con la clave de administración (9.2), no un diálogo de la interfaz. Aunque la interfaz fuera manipulada, no podría saltárselo.
- Los nombres de archivo se muestran siempre como texto, nunca como HTML.

### 9.9 Actualizaciones (`D-38`)

Es la **única conexión a Internet** de la app.

- Comprobación de actualizaciones manual o automática (configurable), solo por HTTPS.
- Paquetes y metadatos firmados. Se rechaza cualquier versión menor que la instalada.
- La clave de firma se guarda fuera de línea, nunca en el servidor de integración continua.
- Dependencias fijadas y auditadas en la integración continua desde la fase 0 (`cargo audit`, `cargo deny`).
