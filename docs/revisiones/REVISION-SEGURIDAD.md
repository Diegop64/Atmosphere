# Atmosphere — Revisión de seguridad independiente

| | |
|---|---|
| **Fecha** | 2026-11-14 |
| **Tipo** | Revisión de diseño (no hay código). Objetivo: encontrar fallos, no validar. |
| **Documentos revisados** | `v08/ARQUITECTURA.md` (se declara "Borrador v0.6"), `v08/DECISIONES.md` ("corresponde a v0.6"), `v08/FASES-DESARROLLO.md` ("Borrador v0.6"), `v06/GUIA-CONCEPTOS.md` ("corresponde a Arquitectura v0.5") |
| **Nota de versión** | Las carpetas (`v08`, `v06`) no coinciden con la versión que declaran los documentos, y la guía va una versión por detrás (no recoge D-25). Ver SEC-37. |

**Cómo leer las severidades**

- **Crítica**: implementado tal como está escrito, un atacante que el propio modelo de amenazas contempla (9.1: equipo emparejado pero infectado, dispositivo hostil en la LAN) rompe un objetivo de seguridad declarado sin necesitar nada improbable.
- **Alta**: hueco de diseño que hay que cerrar antes de escribir el código de la fase afectada; explotable por un atacante contemplado, o una garantía/invariante que el diseño afirma y no da.
- **Media**: debilidad real con impacto acotado, o que depende de condiciones adicionales, o que afecta a fases pendientes (6-7).
- **Baja**: endurecimiento, precisión o coherencia documental.

**Lo verificado y lo razonado.** Lo que comprobé en fuentes externas está en la sección "Afirmaciones verificadas", con su URL. Todo lo demás es razonamiento mío sobre el texto de los documentos; donde me apoyo en conocimiento general no comprobado en esta revisión lo marco con *(no verificado aquí)*.

---

## Resumen ejecutivo

**Veredicto: la arquitectura es sólida en su núcleo (autoridad única, propuestas firmadas, TLS mutuo con claves fijadas, PAKE con código tecleado), pero no está lista para implementar las fases 2-4 tal como está escrita.** El modelo de amenazas solo mira en una dirección (el anfitrión se defiende del miembro) y trata varias garantías como dadas cuando el texto no las construye. 38 hallazgos: 2 críticos, 10 altos, 18 medios, 8 bajos. Los cinco más importantes:

1. **SEC-01** — El miembro no valida nada de lo que le envía el anfitrión (nombres, rutas, tamaños). Como todo equipo es a la vez anfitrión y miembro, un PC infectado escribe archivos donde quiera en los demás.
2. **SEC-02** — "Abrir" descarga y lanza con el programa por defecto contenido que subió otro equipo, sin marca de procedencia: es un camino de propagación de malware de un solo clic entre todos los equipos.
3. **SEC-04** — La revocación es local a cada pareja de equipos y no hay forma de que llegue a un equipo apagado; un portátil robado sigue siendo de confianza para todos los que no lo revoquen a mano.
4. **SEC-06** — La firma de las propuestas no cubre el destino (ni el anfitrión ni la ruta/nombre) y no hay defensa contra repetición que permita acotar `applied_ops`; es justo la garantía en la que se apoyan el buzón y el espejo.
5. **SEC-03 / SEC-05** — El emparejamiento no especifica cómo se atan las claves al PAKE ni la confirmación de clave, y la "copia de recuperación" de identidad contradice las claves no exportables.

---

## Tabla de hallazgos

| ID | Severidad | Sección afectada | Título |
|---|---|---|---|
| SEC-01 | Crítica | 9.7, 9.1, 7.2, 8.2, 8.3, 8.5, INV-05 | El miembro no valida lo que recibe del anfitrión |
| SEC-02 | Crítica | 8.3, 9.1, 6.3, 6.5 | "Abrir" y el árbol real como vector de ejecución entre equipos |
| SEC-03 | Alta | 9.2, D-06 | Emparejamiento subespecificado: vinculación de claves, confirmación, canal |
| SEC-04 | Alta | 9.2, 9.1, H-11 | La revocación no se propaga ni alcanza a equipos apagados |
| SEC-05 | Alta | 9.2, D-06, H-23, Fase 5 | La copia de recuperación contradice las claves ligadas al hardware y permite clonar identidades |
| SEC-06 | Alta | 7.3, 10, 5 | Firma de propuestas incompleta y sin defensa de repetición acotable |
| SEC-07 | Alta | 9.7, INV-05, INV-11, 6.4 | Resolución de rutas: carrera validar/escribir, uniones preexistentes, nombres 8.3, plegado de mayúsculas |
| SEC-08 | Alta | 11, 9.1 | Webview de Tauri: cadenas no confiables junto a un IPC con todos los poderes |
| SEC-09 | Alta | 7.2, INV-08, INV-02, H-17 | Catálogo que retrocede sin cambiar de época: no se detecta |
| SEC-10 | Alta | 9.3, 5.2, INV-06 | Transporte: verificador propio, reanudación de sesión y superficie antes de autenticar |
| SEC-11 | Alta | 9.2, 9.6, 10, H-31 | Lista de pares y permisos sin integridad; el desbloqueo local es solo de interfaz |
| SEC-12 | Alta | 9.4, 7.4, 6.9, 6.7 | Escalada entre permisos y evasión de la entrada protegida |
| SEC-13 | Media | 9.5, 5.2, 10 | Los logs no dan lo que prometen: truncado, reescritura, bifurcación |
| SEC-14 | Media | 6.7, 9.1 | Freno de cambios masivos eludible y sin herramienta de reversión masiva |
| SEC-15 | Media | 6.7, 7.3, 9.1, H-21 | Cuotas desactivadas por defecto; subida a `staging` antes de autorizar |
| SEC-16 | Media | 6.7, H-18 | La bandeja de aprobaciones se puede usar para engañar al propietario |
| SEC-17 | Media | 7.3, INV-07, 10 | `op_id` y `file_id` elegidos por el miembro; `depends_on` sin límites |
| SEC-18 | Media | 7.4, 10 | Nombre de dispositivo controlado por el par, inyectado en nombres de archivo e interfaz |
| SEC-19 | Media | 9.7, D-14, INV-11 | Unicode: bidi, invisibles, homoglifos y límites de longitud distintos por sistema |
| SEC-20 | Media | 9.3, H-16 | mDNS: identificador estable rastreable y anuncio fuera de casa |
| SEC-21 | Media | 9.2, 9.6 | Claves en TPM / Secure Enclave: afirmaciones más fuertes que la realidad |
| SEC-22 | Media | 6.1, D-11, 9.6, INV-12 | Almacén "en el mismo volumen": contradicción de ubicación, volúmenes sin ACL ni cifrado |
| SEC-23 | Media | 8.2–8.5, 9.6, 1 | Residuos y fugas fuera de la LAN: caché, carpeta de trabajo, enviados, copias del sistema |
| SEC-24 | Media | 7.2, 7.3, 8.2, INV-10, H-06 | Lápida, RESYNC o rechazo por época pueden destruir trabajo pendiente del miembro |
| SEC-25 | Media | 9.4, 7.2, 6.9, 10 | Fuga de metadatos: hash de contenido con solo `ver`, lápidas, historial, papelera |
| SEC-26 | Media | 5.1, INV-01 | Traspaso de anfitrión: confianza transitiva, repetición y cerebro dividido |
| SEC-27 | Media | 5, 5.2 | Espejo y buzón: catálogo sin firmar, cifrado con la clave de firma, metadatos |
| SEC-28 | Media | 5.2, Fase 6 | Nodo 24/7: riesgos que faltan y testigo insuficiente |
| SEC-29 | Media | Fase 5 (10), 11, 1 | Actualización y cadena de suministro sin diseño |
| SEC-30 | Media | 9.2, 9.3, H-26 | Negociación de versión y de algoritmo: degradación; definición del ID de dispositivo |
| SEC-31 | Baja | 6.1.1, 7.5 | Almacén por bloques: verificación por bloque, límites de zstd, purga con deduplicación |
| SEC-32 | Baja | 6.3 | La categoría de archivo la decide el atacante |
| SEC-33 | Baja | 6.5 | Reconciliador ante archivos especiales, marcadores de nube y nombres no portables |
| SEC-34 | Baja | 6.6, Fases | La purga no está en ninguna fase; residuos en SQLite |
| SEC-35 | Baja | 9.5, 9.4 | Privacidad del log: permiso indefinido, vigilancia entre familiares, relojes |
| SEC-36 | Baja | Fase 7 | iOS: copia en iCloud, extensión File Provider, permiso de red local |
| SEC-37 | Baja | Los cuatro documentos | Incoherencias documentales con efecto en seguridad |
| SEC-38 | Baja | Fases 2-5 | La revisión de seguridad del protocolo llega demasiado tarde |

---

## Fichas

### SEC-01 — El miembro no valida lo que recibe del anfitrión · Crítica

**Problema.** Toda la validación de entradas no confiables está escrita desde el punto de vista del anfitrión. 9.7 dice literalmente "Toda ruta recibida se valida **en el anfitrión**". Pero el miembro también recibe datos por red y los lleva a su disco: nombres y jerarquía del catálogo (7.2), que acaban como rutas en la caché (8.2), en la carpeta de trabajo (8.3) y en el destino de una descarga independiente (8.5); además de tamaños, `changed_seq`, número de entradas y épocas. El modelo de amenazas (9.1) no tiene ninguna fila "anfitrión comprometido" para el modo P2P; solo aparece para el nodo (5.2).

**Escenario.** PC2 se infecta. PC2 es anfitrión de un espacio que PC1 tiene fijado (o simplemente explora). El malware de PC2 modifica su `space.sqlite` o habla el protocolo directamente y publica una entrada cuyo `name` es `..\..\..\AppData\Roaming\Microsoft\Windows\Start Menu\Programs\Startup\x.lnk`, o una cadena `parent_id` que forma un ciclo, o un nombre `CON`. PC1, al actualizar lo fijado o al hacer una descarga independiente, escribe fuera de su caché. Resultado: ejecución de código en PC1 al siguiente inicio de sesión, sin que nadie haya abierto nada. Variantes sin escritura: `changed_seq = 2^63-1` congela para siempre la réplica; un catálogo de cien millones de entradas llena el disco del miembro; alternar la época fuerza RESYNC y borrado de caché en bucle.

**Por qué el diseño no lo cubre.** INV-05 habla de "la raíz del espacio", que solo existe en el anfitrión; 9.7 restringe la validación al anfitrión; el criterio de salida de la fase 4 ("propuestas con rutas maliciosas se rechazan") solo prueba el sentido miembro→anfitrión; la fase 3 no tiene ningún criterio con anfitrión hostil.

**Recomendación.**
- Reescribir INV-05: "Ningún nombre o ruta recibido por red, **en cualquiera de los dos sentidos**, llega a un disco sin validarse con las reglas de 9.7 y resolverse dentro de una raíz local (raíz del espacio, caché, carpeta de trabajo o destino de descarga)".
- Añadir a 9.1 la fila "Un anfitrión legítimo pero comprometido ataca a sus miembros" y a 9.7 un apartado "Validación en el miembro": mismas reglas de nombre, árbol sin ciclos y con profundidad máxima, `changed_seq` ≤ `seq` anunciado y creciente, límites de número de entradas y de tamaño de réplica por espacio, tamaño de descarga ≤ tamaño anunciado.
- En la caché no usar nunca nombres remotos: guardar por `content_hash`. Los nombres remotos solo se materializan en carpeta de trabajo y descarga independiente, con el mismo código de resolución segura de SEC-07.
- **Fase 3**, con criterio de salida nuevo: "un anfitrión de prueba hostil (rutas con `..`, absolutas, reservadas, ciclos, `seq` absurdos, catálogo gigante) no consigue escribir fuera de la caché/destino ni dejar al miembro inservible". El simulador de red de la fase 3 debe incluir un anfitrión malicioso, no solo cortes.

---

### SEC-02 — "Abrir" y el árbol real como vector de ejecución entre equipos · Crítica

**Problema.** 9.1 despacha el "contenido malicioso subido por un miembro" con "el anfitrión nunca ejecuta ni interpreta lo recibido". Es cierto para el proceso de Atmosphere y falso para el sistema: (a) 8.3 hace que la propia app descargue el archivo y lo **lance con el programa asociado**; (b) el archivo aterriza en el árbol real del anfitrión (D-02), donde el Explorador, Finder, el indexador, el generador de miniaturas y el antivirus sí lo interpretan; (c) al no llegar por un navegador, el archivo no lleva la marca de procedencia del sistema (Zone.Identifier en Windows; atributo de cuarentena en macOS *(esto último no verificado aquí)*), de la que dependen SmartScreen y la Vista protegida de Office (verificado, ver V-11). No hay en ningún documento una política sobre tipos ejecutables: 6.3 solo dice que un archivo cuyo contenido no casa con la extensión "se trata como binario", es decir, se almacena y se sirve igual.

**Escenario.** El ransomware de 9.1 corre en PC2, que tiene `escribir` en "Proyectos". Sube `Presupuesto 2027.xlsx.lnk` (o `.exe`, `.scr`, `.js`, `.hta`, `.url`, un `.docm` con macros, o en macOS un `.command`/`.app` empaquetado), con icono de Excel. En PC1 el usuario pulsa **Abrir** en la ventana de Atmosphere: la app lo descarga a la carpeta de trabajo y lo ejecuta, sin aviso del sistema porque no hay marca de procedencia. El freno de cambios masivos no interviene: es un alta de un archivo. Segunda variante sin clic: archivos `.lnk`, `.url`, `.scf`, `.library-ms` o un `desktop.ini` cuyo icono apunta a una ruta UNC hacen que el Explorador del anfitrión intente autenticarse contra el atacante solo con mostrar la carpeta *(técnica conocida de fuga de credenciales NTLM; no verificada aquí)*. `desktop.ini` está en las exclusiones del reconciliador (6.5), pero nada impide que un miembro lo **proponga** como `create`.

**Por qué el diseño no lo cubre.** 9.1 considera solo al proceso propio; 8.3 no distingue tipos; D-18 confía en las personas pero el propio D-18 reconoce que "un equipo de confianza puede estar infectado"; el objetivo del freno (6.7) es proteger datos, no impedir la propagación.

**Recomendación.**
- Nueva sección 9.8 "Contenido activo" con estas reglas:
  1. Todo archivo que Atmosphere escribe en un disco con contenido originado en **otro** dispositivo (caché, carpeta de trabajo, descarga independiente y árbol real del anfitrión cuando `origin = miembro`) recibe la marca de procedencia del sistema: `Zone.Identifier` (ZoneId=3) en Windows y `com.apple.quarantine` en macOS. Así vuelven a aplicar SmartScreen, Gatekeeper y la Vista protegida.
  2. "Abrir" nunca lanza directamente tipos ejecutables o de script (lista por extensión **y** por magic bytes: PE, Mach-O, ELF, `.lnk`, `.url`, `.scf`, `.hta`, `.js/.vbs/.wsf/.ps1/.bat/.cmd`, `.msi`, `.jar`, `.app`, `.command`, `.docm/.xlsm/.pptm`…): muestra "este archivo lo subió <dispositivo> y es un programa" y ofrece solo "mostrar en carpeta".
  3. El anfitrión rechaza por defecto en `create`/`rename` de miembros los nombres de las exclusiones de 6.5 y los de configuración de carpeta (`desktop.ini`, `autorun.inf`, `.DS_Store`, `Thumbs.db`, `*.lnk`, `*.url`, `*.scf`, `*.library-ms`, `*.search-ms`), con opción por espacio para permitirlos.
  4. La interfaz muestra siempre la extensión real y el dispositivo autor de la versión que se va a abrir.
- Corregir la fila de 9.1: "La app no ejecuta ni interpreta lo recibido; el sistema operativo sí puede hacerlo cuando el usuario lo abre o cuando el explorador muestra la carpeta. Medidas: 9.8".
- **Fase 3** (marca de procedencia y regla de "Abrir" en descargas) y **fase 4** (reglas de alta en el anfitrión). Criterio de salida: "un `.exe` subido por un miembro y abierto desde otro equipo dispara el aviso de SmartScreen/Gatekeeper; un `.docm` se abre en Vista protegida".

---

### SEC-03 — Emparejamiento subespecificado · Alta

**Problema.** El paso 4-5 de 9.2 ("ejecutan un PAKE… por ese canal intercambian sus claves públicas") deja sin definir justo lo que suele romperse:

1. **Vinculación de las claves al PAKE.** No se dice que las identidades (claves públicas / ID de dispositivo) entren en la transcripción del PAKE. RFC 9382 solo permite omitir identidades cuando son implícitas y advierte de ataques de *unknown key-share* si no (V-03).
2. **Confirmación de clave.** No se menciona. RFC 9382 exige que ninguna parte dé el protocolo por terminado sin verificar la confirmación del otro (V-03), y la librería candidata `spake2` no la incluye: hay que construirla encima (V-02).
3. **Prueba de posesión.** Nadie demuestra que posee la clave privada de la clave pública que entrega. Un par puede registrar como suya la clave pública de otro dispositivo.
4. **Qué es "ese canal".** No se define el cifrado que protege el intercambio tras el PAKE (¿AEAD con qué derivación?, ¿sobre TLS sin autenticar?, ¿en claro con MAC?). 9.1 afirma "no hay tráfico en claro salvo el anuncio", lo que no encaja con un PAKE previo a TLS.
5. **Intentos.** 9.2 dice a la vez "un único intento por código; si falla, el emparejamiento se aborta" y "tres intentos fallidos cierran la ventana". No queda claro si un fallo quema el código (correcto) o si hay tres intentos sobre el mismo código.
6. **Denegación.** Cualquier dispositivo de la LAN puede gastar los intentos y cerrar la ventana cada vez que se abre: emparejar se vuelve imposible con un televisor hostil en la red.
7. **Librería.** `spake2` 0.4.0 declara que nunca ha tenido auditoría independiente (V-02); CPace sigue siendo borrador en cola del RFC Editor (V-04). "Piezas estándar y ya probadas" (9.2) es más optimista que la realidad en Rust.

La entropía sí es suficiente: 8 dígitos con un intento por código dan 10⁻⁸ por intento; el problema no es ese, siempre que (5) se resuelva como "un fallo quema el código".

**Escenario.** (3)+(1): PC3, ya emparejado con PC1, empareja con PC2 y durante el intercambio entrega la clave pública de PC1 en vez de la suya. PC2 anota "PC3 = clave de PC1". Cuando el propietario de PC2 concede permisos a "PC3", en realidad se los concede a PC1, y el log los atribuye mal. Con (2)+(4) mal resueltos en la implementación (por ejemplo, cifrar las claves con una clave derivada sin confirmar y aceptar el primer mensaje que descifre "algo"), el fallo típico es aceptar un emparejamiento a medias.

**Por qué el diseño no lo cubre.** 9.2 lo deja para "validar con código" en la fase 0/2; pero esto es diseño de protocolo, no una prueba de concepto. El criterio de la fase 2 ("un intermediario que no conoce el código no consigue emparejarse") no detecta 1, 3 ni 5.

**Recomendación.** Sustituir los pasos 4-5 de 9.2 por un protocolo cerrado:

1. A y B abren **TLS 1.3 con sus certificados autofirmados definitivos, sin fijar todavía** (canal cifrado pero no autenticado). Así no hay un segundo protocolo de cifrado propio.
2. Dentro corren el PAKE (CPace preferible por ser simétrico y no necesitar roles; o SPAKE2 con roles fijos "quien muestra el código = A") con: contraseña = código; identidades = huellas SHA-256 de **ambos** certificados; contexto = `"atmosphere-pair-v1"` ‖ exportador TLS (RFC 5705/8446 *exporter*) de esa conexión. Esto ata la clave PAKE a las dos claves públicas y a esa sesión TLS concreta.
3. Confirmación de clave explícita en ambos sentidos (MAC sobre la transcripción completa). Como la sesión TLS ya la firmó cada extremo con su clave (CertificateVerify), eso es la prueba de posesión.
4. Solo tras verificar la confirmación del otro se guarda su clave; se muestra en ambas pantallas "Emparejado con <nombre>, huella XXXX-XXXX" como comprobación opcional.
5. Texto normativo: "cualquier fallo del PAKE o de la confirmación invalida el código; se genera uno nuevo; tres códigos quemados cierran la ventana"; la ventana acepta **una** sesión de emparejamiento a la vez; caducidad concreta (propuesta: 2 minutos); el código se genera con el generador criptográfico del sistema.
6. Contra la denegación: tras cerrar la ventana por fallos, ofrecer emparejamiento por dirección manual con un código más largo.
- **Fase 0**: elegir librería sabiendo que habrá que escribir la confirmación y la vinculación; registrar como riesgo aceptado que no está auditada, fijar versión y revisar su código. **Fase 2**: criterios nuevos: "un par que presenta una clave pública cuya privada no posee no consigue emparejar"; "un fallo quema el código"; "vectores de prueba del RFC pasan".

---

### SEC-04 — La revocación no se propaga ni alcanza a equipos apagados · Alta

**Problema.** 9.2: "Revocar un dispositivo corta sus conexiones al momento y lo elimina de todos los espacios". Eso solo puede referirse a los espacios **de quien revoca**: no existe ninguna raíz de confianza común (D-06 descarta CA y secretos compartidos), así que PC1 no tiene forma de ordenar a PC3 que deje de confiar en el portátil. Tampoco se dice qué ocurre con: equipos apagados en el momento de revocar; el caso inverso (el equipo robado es **anfitrión** y los demás son sus miembros); las propuestas del revocado que están en cola o en la bandeja de aprobaciones; las sesiones TLS reanudables (SEC-10); el iPhone perdido.

**Escenario.** Roban el portátil con la sesión suspendida (el cifrado de disco no ayuda con el equipo encendido). El propietario lo revoca en PC1. PC3 estaba apagado; al encenderse sigue aceptando al portátil como miembro de sus espacios, y sigue aceptándolo como anfitrión de los espacios que el portátil aloja: el ladrón (o el malware que traía) puede servirle archivos trampa (SEC-01, SEC-02) y leer lo que PC3 comparte. Nadie avisa a PC3.

**Por qué el diseño no lo cubre.** 9.1 lista "revocación del dispositivo" como defensa ante robo sin definir alcance. H-11 solo trata lo ya descargado. La fase 2 prueba "tras revocar, la conexión se corta" entre dos equipos.

**Recomendación.**
- Decir la verdad en 9.2: "revocar es una decisión de cada equipo sobre sus propios emparejamientos".
- Añadir un **aviso de revocación firmado**: `{revocado: device_id, por: device_id, motivo, fecha}` firmado por quien revoca. Cada equipo lo reenvía a todos sus pares al conectar (los equipos apagados lo reciben al volver). El receptor no revoca automáticamente (un equipo comprometido podría usarlo para sabotear), pero **suspende** al dispositivo señalado —sin tráfico de catálogo ni contenido— hasta que su usuario confirme o descarte con desbloqueo local.
- Definir la revocación en los dos sentidos: al revocar a un dispositivo se le quita de `members` de los espacios propios **y** se dejan de usar los espacios que él aloja (réplica, bandeja y caché se marcan como huérfanas; se ofrece borrarlas).
- Las propuestas del revocado: las no aplicadas se rechazan; las que están en la bandeja de aprobaciones se retiran de la vista normal a una sección "de un dispositivo revocado".
- Función "he perdido este equipo" en cualquier dispositivo: revoca y emite el aviso en un paso.
- **Fase 2** (aviso y suspensión), **fase 4** (propuestas en cola). Criterio: "con tres equipos, revocar C en A hace que B, que estaba apagado, suspenda a C la primera vez que conecta con A".

---

### SEC-05 — La copia de recuperación contradice las claves ligadas al hardware · Alta

**Problema.** 9.2 pone como primera opción una clave que "no se puede copiar fuera del equipo ni siquiera con acceso de administrador". D-06, H-23 y la fase 5 prometen "exportar e importar la identidad del dispositivo", con el criterio "un equipo reinstalado recupera su identidad… y sus miembros lo reconocen". Las dos cosas no pueden ser ciertas a la vez: el Secure Enclave no permite sacar ni meter claves (V-01) y una clave de TPM no exportable muere con la reinstalación, el borrado del TPM o el cambio de placa. Si para poder exportar se usa una clave de software, se renuncia a la protección principal; y una copia de recuperación exportada es, literalmente, la identidad del anfitrión en un archivo: quien la obtenga suplanta al equipo ante todos sus pares y puede firmar logs.

**Escenario.** El usuario exporta la copia de recuperación a un USB o a su nube personal. Un atacante la obtiene: levanta un dispositivo con la identidad de PC1, y los miembros se conectan a él (basta suplantar el anuncio mDNS, SEC-20) y le entregan sus propuestas pendientes, con contenido incluido.

**Por qué el diseño no lo cubre.** Son frases en secciones distintas que nadie ha contrastado; "Lo que cuesta" de D-06 presenta la copia como un detalle.

**Recomendación.**
- Separar **identidad de dispositivo** (no exportable, se pierde con el equipo) de **continuidad de un espacio**. Eliminar "exportar identidad" de H-23 y de la fase 5.
- Recuperación por **sucesión**, no por clonación: el equipo reinstalado genera identidad nueva y presenta a cada miembro una "declaración de sucesión" firmada con una **clave de recuperación del espacio**, generada al crear el espacio, mostrada una vez como frase o código imprimible y nunca guardada en el equipo. El miembro la acepta solo con confirmación del usuario y desbloqueo local. Alternativa mínima: reemparejar y "readoptar" el espacio (el miembro asocia el `space_id` al nuevo anfitrión tras confirmación), con cambio de época.
- La copia de recuperación pasa a ser solo de **datos** (catálogo, almacén), ya cubierta por H-03.
- **Fase 0**: cerrar esta decisión (afecta al formato de identidad). **Fase 5**: implementar la sucesión; cambiar el criterio de salida a "un equipo reinstalado recupera sus espacios con identidad nueva y sus miembros lo aceptan tras confirmación".

---

### SEC-06 — Firma de propuestas incompleta y sin defensa de repetición acotable · Alta

**Problema.** La firma del autor es el pilar de tres promesas: atribución en el log (9.5), buzón/espejo que "transporta sin poder falsificar" (5) y límite al anfitrión deshonesto (5.2). Según la tabla de 7.3:

1. **No hay campo de destino.** La tabla no tiene `path`/`parent_id`/`name` para `create`, `rename` y `move`, ni la versión objetivo para `restore`; tampoco aparecen en `outbox` (10). Si el nombre y la carpeta destino no están en lo firmado, un transportista o el propio anfitrión pueden cambiar adónde va un archivo sin invalidar la firma.
2. **No hay destinatario.** La firma no incluye `host_device_id`. Tras un traspaso (5.1) o con un espejo promocionado, una propuesta es válida ante cualquiera que aloje ese `space_id`.
3. **No hay separación de dominio ni serialización canónica.** "Firma sobre todo lo anterior" no define bytes. La misma clave firma además entradas de log y el saludo TLS.
4. **La defensa de repetición es `applied_ops` para siempre.** Si esa tabla se poda alguna vez (crece sin límite: una fila por operación de por vida, y D-12 no borra nada), una propuesta antigua vuelve a ser aplicable. `epoch` protege tras una restauración, pero dentro de una época no hay caducidad ni orden por autor.
5. **`on_collision`, `depends_on` y `base_version`** sí están; bien. Pero `created_at` es "informativo" y lo fija el autor: no sirve para caducar.

**Escenario.** Fase 6, nodo como buzón comprometido: guarda la propuesta firmada `delete` de PC2 sobre `borrador.md`. Meses después el archivo ha sido restaurado con la misma versión (restaurar crea versión nueva, así que este caso concreto fallaría por `base_version`); el caso que sí funciona es reenviar un `create` antiguo (reaparece un archivo que se borró a propósito, atribuido a PC2 con firma válida) o un `rename/move`, que 7.4 aplica aunque la versión base esté superada. Si (1) no se corrige, el buzón además elige el nombre destino.

**Por qué el diseño no lo cubre.** 7.3 define la idempotencia pensando en reintentos honestos (confirmación perdida), no en un transportista malicioso; 10 no prevé poda de `applied_ops`; 5 afirma la propiedad sin comprobar qué cubre la firma.

**Recomendación.** Reescribir la tabla de 7.3:
- Campos nuevos firmados: `proto = "atmosphere-proposal-v1"` (separación de dominio), `host_device_id`, `author_device_id`, `author_counter` (entero creciente por autor y espacio), `target_parent_id` + `target_name` (para `create`/`rename`/`move`), `target_version_id` (para `restore`), `expires_at` opcional.
- Serialización canónica definida (por ejemplo, CBOR determinista o campos con longitud prefijada en orden fijo); se firma el hash de esos bytes y esos mismos bytes se guardan en el log (SEC-13).
- El anfitrión guarda por `(space, author)` el mayor `author_counter` aplicado y rechaza los menores o iguales que no estén en `applied_ops`. Con eso `applied_ops` puede podarse (por ejemplo, conservar 90 días) sin reabrir la repetición.
- `applied_ops` con clave `(author_device_id, op_id)` y con el hash de la propuesta: un `op_id` repetido con contenido distinto es un error, no "el mismo resultado" (SEC-17).
- **Fase 1** (el formato de operación ya se usa localmente por P2) y **fase 4**. Criterios: "una propuesta válida reenviada tras podar `applied_ops` se rechaza"; "alterar nombre destino o anfitrión invalida la firma".

---

### SEC-07 — Resolución de rutas: carrera, uniones preexistentes, 8.3, plegado · Alta

**Problema.** 9.7 enumera comprobaciones correctas pero como validación de cadenas seguida de uso por ruta ("la ruta final, ya resuelta, debe quedar dentro… No se atraviesan enlaces"). Así descrito, INV-05 e INV-11 no quedan garantizados:

1. **Carrera validar/escribir (TOCTOU).** Entre "resolver y comprobar" (paso 2 de 6.4) y "cambiar el disco" (paso 6) cualquier programa local puede cambiar un componente por una unión. Además el paso 6 se reintenta "con espera creciente" (H-14), lo que alarga la ventana.
2. **Uniones y enlaces que ya están dentro del espacio.** Son habituales en carpetas de desarrollo (`node_modules` con uniones, repos con symlinks). 6.5 dice que el reconciliador "no los sigue", pero no qué pasa si un miembro propone `create` con `parent` dentro de un directorio que en disco es una unión, o si se sirve una **lectura** de una ruta cuyo componente intermedio es ahora un enlace (fuga de archivos de fuera del espacio hacia un miembro).
3. **Nombres cortos 8.3.** Un `create` llamado `INFORM~1.MD` es un nombre "portable" válido según 9.7, pero en un volumen NTFS con nombres cortos activos designa el mismo archivo que `informe largo final.md`. `name_key` los considera distintos; el sistema, el mismo: sobrescritura fuera del control de INV-11.
4. **Plegado de mayúsculas.** `name_key` = "NFC y sin mayúsculas", sin decir qué tabla. NTFS usa su propia tabla de mayúsculas por volumen y APFS su propio plegado, insensible además a la normalización *(no verificado aquí)*. Donde la app y el sistema discrepen, dos entradas "distintas" son un solo archivo, o al revés.
5. **Reservados incompletos.** Faltan en la lista de 9.7: caracteres de control (0x00-0x1F), reservados con extensión (`NUL.txt`, `COM1.tar.gz`), `CONIN$`/`CONOUT$`, y las variantes con superíndice `COM¹`/`LPT²` *(no verificado aquí)*.
6. **Enlaces duros.** Un archivo del espacio con más de un enlace apunta a datos que también viven fuera; si alguna ruta de escritura no es "temporal + renombrado" (por ejemplo, restauraciones o escritura reanudable in situ), se modifica el archivo de fuera.

**Escenario.** El espacio `F:\Proyectos` contiene `web\node_modules\.bin`, que es una unión a `C:\Users\ana\AppData\Roaming\npm`. PC2 (con `escribir`, infectado) propone `create` de `web/node_modules/.bin/npm.cmd`. La cadena no contiene `..` ni es absoluta; si la comprobación de "no atravesar enlaces" se hace sobre la ruta y luego se abre por ruta, o si la unión se crea entre comprobación y escritura, el archivo acaba en el perfil del usuario y se ejecuta la próxima vez que use `npm`.

**Por qué el diseño no lo cubre.** 9.7 no prescribe el **mecanismo** (por manejadores) ni menciona carrera, 8.3, tabla de plegado ni lecturas. El criterio de la fase 4 prueba cadenas maliciosas, no el estado del disco.

**Recomendación.** Añadir a 9.7 un apartado "Mecanismo":
- Las operaciones de disco se hacen **por manejadores, no por rutas**: se abre la raíz una vez; se desciende componente a componente sin seguir puntos de reanálisis (`FILE_FLAG_OPEN_REPARSE_POINT` y rechazo si el atributo de reanálisis está presente, salvo las etiquetas de marcador de nube si se decide soportarlas, ver SEC-33; `openat` con `O_NOFOLLOW` en macOS/Linux); se crea, renombra y sustituye relativo al manejador del directorio padre. En Rust existe la librería `cap-std` para esto *(no verificado aquí; evaluarla en la fase 0)*.
- Altas siempre con semántica "crear si no existe" (`CREATE_NEW`/`O_EXCL`): si el sistema dice que ya existe y el catálogo decía que no, se trata como colisión (conflicto), nunca como sobrescritura. Esto neutraliza de golpe 8.3 y las discrepancias de plegado.
- Sustituciones solo si la identidad del archivo abierto (identificador de archivo NTFS / inodo, guardado en `entries`) coincide con la esperada y su número de enlaces es 1.
- Rechazar nombres que casen con el patrón de nombre corto (`~` seguido de dígitos antes de la extensión, en nombres ≤ 8+3) y completar la lista de reservados y de control.
- Las **lecturas** para servir a miembros usan el mismo descenso por manejadores.
- **Fase 0**: prueba de concepto del descenso seguro en Windows y macOS. **Fase 1**: implementarlo en el motor. **Fase 4**: ampliar el criterio de salida con casos de **estado de disco** (unión preexistente, unión creada en carrera, colisión 8.3, enlace duro, colisión solo visible para el sistema).

---

### SEC-08 — Webview de Tauri: cadenas no confiables junto a un IPC con todos los poderes · Alta

**Problema.** Los documentos no dicen nada sobre la superficie de la interfaz. En Tauri la interfaz es una página web con acceso por IPC a los comandos del núcleo (V-08). Esa página va a pintar cadenas elegidas por otros dispositivos: nombres de archivo y carpeta, nombres de dispositivo (`peers.name`), motivos de rechazo, entradas de log, nombres de copias en conflicto y, sobre todo, **contenido de archivos** en el visor de diferencias (6.3, fase 1) y, a futuro, miniaturas (15). Una sola inyección de HTML/JS en esa página equivale a control total: emparejar, conceder permisos, aprobar, purgar, leer cualquier espacio.

**Escenario.** PC2 infectado sube `notas.md` con una línea `<img src=x onerror=…>` o renombra un archivo a una cadena con marcado. Cuando el propietario de PC1 abre el diff o el registro de actividad, el script corre en la webview e invoca los comandos IPC de "aprobar propuesta" y "conceder permisos".

**Por qué el diseño no lo cubre.** 9.1 dice "el anfitrión nunca ejecuta ni interpreta lo recibido"; el visor de diferencias y el registro de actividad lo interpretan para mostrarlo. 11 elige Tauri sin requisitos de endurecimiento. El "desbloqueo local" (9.2) no está definido como control del núcleo (SEC-11).

**Recomendación.** Nueva sección 9.9 "Interfaz":
- CSP estricta sin `unsafe-inline` ni `unsafe-eval`, sin orígenes remotos; navegación y apertura de ventanas bloqueadas; ningún contenido remoto cargado nunca.
- Capacidades de Tauri mínimas por ventana; ningún plugin genérico de sistema de archivos ni de shell expuesto a la webview; los comandos reciben identificadores (`space_id`, `file_id`), nunca rutas.
- Los comandos delicados (emparejar, revocar, permisos, aprobar, purgar, exportar) exigen en el **núcleo Rust** un testigo de desbloqueo local reciente; una webview comprometida no puede saltárselo.
- Prohibido insertar HTML con cadenas de datos (regla de linter); el diff y cualquier vista previa se pintan como texto; no se renderiza Markdown, HTML ni SVG de los archivos; límites de tamaño y de longitud de línea en el diff; los caracteres bidi e invisibles se muestran como marcas visibles (SEC-19).
- Evaluar el patrón de aislamiento de Tauri en la fase 0.
- **Fase 1** (ya hay visor de diferencias y actividad). Criterio de salida: "un archivo y un nombre de archivo con marcado HTML/JS se muestran como texto y no ejecutan nada; una llamada IPC a un comando delicado sin desbloqueo se rechaza en el núcleo".

---

### SEC-09 — Catálogo que retrocede sin cambiar de época: no se detecta · Alta

**Problema.** La época "cambia si el anfitrión restaura una copia" (2), pero ningún documento dice **cómo sabe el anfitrión que ha sido restaurado**. Una restauración con Time Machine, Historial de archivos, una instantánea de volumen o copiar a mano `space.sqlite` devuelve el catálogo a un `seq` anterior con la **misma** época. El protocolo de 7.2 solo reacciona ante el miembro concreto que llega con `last_seq > seq`, y solo con él (RESYNC individual).

**Escenario.** Anfitrión en `seq` 500, restaurado a 430. Miembro A (iba por 500) conecta: RESYNC, correcto. El anfitrión sigue trabajando y llega a 460 con cambios nuevos. Miembro C, que iba por 450 y estaba apagado, conecta: `last_seq (450) < seq (460)`, misma época, recibe solo lo de `changed_seq > 450`. Se queda con entradas fantasma de los antiguos 431-450 y **nunca** recibe los nuevos 431-450. INV-08 e INV-02 violados en silencio; es exactamente el caso que H-17 dice resolver. Además `applied_ops` también retrocedió: las propuestas aplicadas entre 431 y 500 ya no constan (y los miembros ya las sacaron de su bandeja, INV-10), así que ese trabajo desaparece sin aviso a su autor.

**Por qué el diseño no lo cubre.** 7.2 da por hecho que la época cambia; el criterio de la fase 3 ("restaurar el catálogo desde una copia antigua provoca resincronización") se cumple trivialmente si la prueba cambia la época a mano.

**Recomendación.**
- Detección local: guardar fuera de `space.sqlite` (almacén de claves del sistema o `device.sqlite`, idealmente ambos) el par `(space_id, epoch, seq máximo alcanzado)`. Al abrir un espacio, si `seq` en la base es menor que el guardado → **nueva época obligatoria** antes de aceptar conexiones.
- Detección por miembros: si **cualquier** miembro presenta `last_seq > seq` con la época actual, el anfitrión rota la época para todos, no solo responde RESYNC a ese.
- Al rotar época por retroceso, avisar: "este espacio volvió a un estado anterior; los cambios 431-500 se han perdido en el anfitrión". Los miembros que tengan en su archivo de enviados (8.4) contenidos de ese tramo los ofrecen para reenviar.
- El testigo de SEC-13 (seq + hash de cabeza por miembro) convierte esto en una comprobación criptográfica.
- **Fase 1** (contador externo) y **fase 3**. Criterio: "restaurar `space.sqlite` por fuera de la app, sin tocar nada más, provoca cambio de época en el siguiente arranque; el escenario de tres miembros descrito arriba termina con las tres réplicas iguales al anfitrión".

---

### SEC-10 — Transporte: verificador propio, reanudación y superficie antes de autenticar · Alta

**Problema.** 9.3 es correcto en la idea y omite cuatro cosas que deciden la seguridad real:

1. **El verificador de certificados es código propio.** Con certificados autofirmados hay que sustituir la verificación estándar de `rustls` por una propia (V-05). El error clásico es comparar el certificado con el fijado y no verificar la **firma del saludo**: los certificados son públicos (el servidor se los enseña a cualquiera, punto 3), así que quien copie el certificado de un par entraría sin tener su clave.
2. **Reanudación y datos tempranos.** No se menciona. Un tique de reanudación emitido antes de revocar permite reconectar sin pasar por la comprobación de "emparejado y no revocado" si esa comprobación vive solo en el verificador de certificados. Con QUIC (11 lo deja abierto), 0-RTT es además repetible.
3. **Qué ve un no emparejado.** 5.2 afirma que el puerto "no responde nada a dispositivos no emparejados". No es posible con TLS: el servidor responde con su saludo y su certificado antes de saber quién es el cliente. Un no emparejado obtiene la clave pública (identidad estable) del equipo y confirma que ejecuta Atmosphere. La fase 2 lo formula bien ("no pasa del saludo TLS"); 5.2 e INV-06 sobreprometen.
4. **Denegación antes de autenticar.** Cada saludo obliga al servidor a firmar. Si la clave está en un TPM, cada firma es lenta (V-06): cualquier dispositivo de la LAN puede saturar el equipo abriendo conexiones. No hay límites de conexiones ni de tiempo de saludo en 9.3; "límite de ritmo" (6.7) es por miembro ya autenticado y viene desactivado.

**Escenario.** (1) Un televisor hostil obtiene el certificado de PC2 conectándose a PC2 (punto 3), y se presenta ante PC1 con ese certificado; si el verificador solo compara huellas, PC1 lo acepta como PC2. (2) El portátil robado se revoca en PC1 a las 10:00; a las 10:05 reanuda sesión con un tique de las 9:50.

**Por qué el diseño no lo cubre.** 9.3 tiene tres viñetas; los criterios de la fase 2 no incluyen "certificado correcto sin clave privada" ni reanudación tras revocar.

**Recomendación.** Ampliar 9.3:
- "El verificador propio comprueba: (a) que la clave pública del certificado está fijada y no revocada, (b) **la firma del saludo con esa clave** usando las funciones de verificación de la librería, (c) solo TLS 1.3, y (d) un único algoritmo de firma permitido por versión de protocolo."
- "Reanudación de sesión, tiques y datos tempranos (0-RTT): desactivados." (Los saludos entre pocos equipos domésticos no justifican el riesgo.) Además, la comprobación de emparejamiento y permisos se repite en la capa de aplicación en cada conexión y al cambiar `peers`/`members`.
- No poner identificadores en SNI ni en ALPN.
- Para no firmar con el TPM en cada saludo: la clave de hardware firma un **certificado de corta vida** (por ejemplo 24 h) para una clave TLS de software; el par verifica la cadena de dos eslabones hasta la clave fijada. Reduce carga, latencia y exposición a denegación.
- Límites antes de autenticar: conexiones simultáneas sin autenticar (p. ej. 8), por IP (2), tiempo máximo de saludo (5 s), retroceso exponencial por IP.
- Corregir 5.2: "no intercambia ningún dato de aplicación con no emparejados; el saludo TLS revela su certificado".
- **Fase 2**. Criterios nuevos: "un cliente que presenta el certificado de un par emparejado sin su clave privada es rechazado"; "tras revocar, un cliente con estado de sesión previo no consigue reconectar"; "1 000 saludos por segundo desde un no emparejado no impiden que un par legítimo conecte".

---

### SEC-11 — Lista de pares y permisos sin integridad; desbloqueo local solo de interfaz · Alta

**Problema.** Las anclas de confianza del sistema son filas de SQLite: `peers(device_id, public_key…)` en `device.sqlite` y `members(device_id, permissions…)` en cada `space.sqlite` (10). Están protegidas solo por permisos de carpeta "restringidos al usuario" (9.6). El desbloqueo local (H-31) se describe como algo que la app "pide"; no se dice que esté ligado criptográficamente a nada. Cualquier programa que corra como el usuario puede insertar una fila en `peers` y otra en `members` con todos los permisos, sin Windows Hello ni Touch ID, y sin dejar entrada en el log (o dejando una firmada, porque también puede usar la clave del dispositivo, SEC-21).

**Escenario.** Un programa malicioso se ejecuta una vez en PC1 con la sesión abierta (9.6 lo declara no cubierto, pero solo pensando en confidencialidad en ese momento). Añade la clave del atacante —un dispositivo cualquiera de la LAN, por ejemplo una Raspberry escondida o un equipo de invitado— como par y miembro. Tras limpiar el malware, el acceso remoto persiste indefinidamente y la lista de dispositivos puede mostrarlo con el nombre "iPhone de Ana".

**Por qué el diseño no lo cubre.** 9.6 asume que ante código local "no hay cifrado en reposo que valga"; cierto para leer archivos, pero aquí se trata de **persistencia y elevación** a acceso de red permanente, que sí se puede dificultar.

**Recomendación.**
- Clave de administración separada de la de transporte, creada con requisito de **presencia de usuario** (Secure Enclave con control de acceso biométrico/código; Windows Hello/KeyCredentialManager *(API no verificada aquí)*). Cada alta en `peers` y cada cambio en `members` se guarda como **registro firmado** por esa clave; el núcleo, al cargar, ignora filas sin firma válida. Así el desbloqueo local deja de ser un diálogo y pasa a ser una firma que el malware no puede obtener sin el usuario.
- Donde no haya hardware con presencia de usuario, documentar que H-31 queda como mitigación de interfaz y mostrar en la lista de dispositivos cualquier par añadido desde la última revisión ("nuevo desde…").
- El log de dispositivo registra altas de pares y cambios de permisos enlazando al registro firmado.
- **Fase 0** (prueba de concepto de claves con presencia de usuario en Windows y macOS), **fase 2** (pares) y **fase 3** (miembros). Criterio: "insertar a mano una fila en `peers` o `members` no da acceso".

---

### SEC-12 — Escalada entre permisos y evasión de la entrada protegida · Alta

**Problema.** La tabla de 9.4 separa seis permisos, pero las reglas de 6.9 y 7.4 permiten obtener el efecto de uno con otro:

| Acción permitida por las reglas | Permiso que parece bastar | Efecto real |
|---|---|---|
| `put_version` sobre archivo borrado → "se restaura" (7.4) | `escribir` | `restaurar` |
| `create` de asset con `on_collision = replace` → "el existente va a la papelera" (6.9) | `escribir` | `borrar` |
| "Renombrar la existente" al subir un duplicado (6.9) | `escribir` | `organizar` |
| `restore` a una versión antigua (crea versión nueva) | `restaurar` | `escribir` |
| `move` de una entrada protegida fuera de su carpeta protegida, luego `delete` | `organizar` + `borrar` | saltarse la aprobación |
| `rename` de un archivo protegido y `create` de otro con su nombre | `organizar` + `escribir` | sustitución efectiva sin aprobación |

Además 6.7 no dice si la protección de una carpeta se hereda por ruta o va pegada al `file_id`, ni si `rename`/`move`/`restore` sobre protegidos requieren aprobación (solo menciona "borrados y sustituciones"). Y no se dice si los permisos se evalúan al **llegar** la propuesta o al **aplicarla** (relevante con propuestas en espera de aprobación o en cuarentena mientras el propietario cambia permisos).

**Escenario.** El propietario da a la tableta de los niños `ver`+`leer`+`escribir` (sin `borrar`) sobre "Fotos". Subiendo imágenes con nombres existentes y `replace`, la tableta manda a la papelera todas las fotos. O bien: `Contratos\` está protegida; un miembro con `organizar` mueve `Contratos\hipoteca.pdf` a la raíz y allí lo borra sin aprobación.

**Por qué el diseño no lo cubre.** 9.4 define permisos por verbo; 6.9 y 7.4 definen efectos compuestos sin cruzarlos con 9.4. El criterio de la fase 4 solo prueba "propuestas sin permiso".

**Recomendación.**
- Añadir a 9.4 una **matriz operación × efecto → permisos requeridos**, evaluando el **efecto**: `replace` exige `escribir`+`borrar`; `put_version` sobre lápida exige `escribir`+`restaurar` (si falta, se convierte en copia en conflicto, que no destruye nada); "renombrar la existente" exige `organizar`; `restore` exige `restaurar`+`escribir`. Si falta el permiso para la opción elegida en `on_collision`, se aplica `keep_both`.
- Protección: va en el `file_id` y se hereda de la carpeta en el momento de evaluar; **cualquier** operación de un miembro que cambie contenido, nombre, ubicación o estado de borrado de una entrada protegida (o que saque/meta entradas de una carpeta protegida) requiere aprobación.
- Regla explícita: "los permisos se comprueban en el momento de aplicar, con el estado de `members` vigente; si entre la llegada y la aprobación el autor perdió el permiso o fue revocado, la propuesta se rechaza".
- **Fase 4**. Criterio: batería automatizada que recorra la matriz completa con un cliente de prueba.

---

### SEC-13 — Los logs no dan lo que prometen · Media

**Problema.** 9.5 afirma que la herramienta "detecta entradas alteradas o eliminadas" y 9.1 lo presenta como defensa contra "manipulación de registros". Con cadena de hashes firmada por el mismo equipo que la guarda:

1. **Truncar el final** no se detecta: una cadena más corta es una cadena válida.
2. **Reescritura por el propio anfitrión**: quien tiene la clave del dispositivo (el propietario, o malware con su sesión, SEC-21) puede regenerar la cadena entera. 5.2 lo reconoce para el nodo y propone el "testigo" para la fase 6; en P2P (fases 1-5) no hay nada.
3. **Bifurcación**: el testigo de 5.2 (cada miembro recuerda su último `seq` y hash) detecta que **su** historia se reescribe, no que a otro miembro se le muestre una historia distinta.
4. **La firma del autor no está en el modelo de datos.** 9.5 dice que "las propuestas conservan la firma de su autor", pero `log` (10) tiene una sola columna `signature` y no guarda los bytes de la propuesta; sin los bytes exactos firmados la firma no se puede volver a verificar.
5. **El catálogo no está ligado al log.** La sincronización de estado (7.2) envía entradas sin compromiso criptográfico; un miembro no puede comprobar que lo que ve corresponde a la cabeza del log. En 7.2 ni siquiera viaja el hash de log que el testigo necesitaría.
6. Los cambios de origen `disco` e `interfaz` los firma solo el anfitrión: "atribuible sin depender de la palabra del anfitrión" vale solo para propuestas de miembros. Y la firma prueba **dispositivo**, no persona ni intención (la carpeta de trabajo genera propuestas firmadas automáticamente, 8.3).

**Escenario.** Tras una exportación masiva (descarga independiente) hecha desde el propio anfitrión por alguien con la sesión abierta, esa persona borra las últimas entradas del log. La verificación sale correcta.

**Por qué el diseño no lo cubre.** 9.5 describe el mecanismo sin delimitar contra quién sirve; el testigo está aplazado a la fase 6 y solo para el nodo.

**Recomendación.**
- Rebajar la afirmación en 9.1/9.5: "detecta alteraciones hechas por quien no tiene la clave del dispositivo y cualquier reescritura de lo que un miembro ya vio; no detecta truncado ni reescritura por el propio equipo salvo por los testigos".
- **Adelantar el testigo a la fase 3 y para todo anfitrión**: cada lote de 7.2 y cada `UP_TO_DATE` termina con un punto de control firmado por el anfitrión `{space_id, epoch, seq, hash_cabeza_log, hash_catalogo}`. El miembro guarda el último y exige que el siguiente lo extienda (el anfitrión envía los hashes de entrada intermedios, no su contenido). Un retroceso o una cadena distinta es alarma visible.
- Contra bifurcación: los miembros incluyen su último punto de control en el `HELLO`/`ACK`; el anfitrión honesto los guarda en `member_state`, y cualquier miembro puede pedir los puntos de control de los demás para compararlos. Dos puntos de control firmados e incompatibles son una prueba.
- Contra truncado local: anclar la cabeza del log en el contador externo de SEC-09.
- Modelo de datos: tabla `proposals(op_id, author_device_id, canonical_bytes, signature)` referenciada desde `log`.
- **Fase 1** (formato, tabla, anclaje) y **fase 3** (puntos de control). La herramienta de verificación de la fase 5 debe verificar también las firmas de autor.

---

### SEC-14 — Freno de cambios masivos eludible y sin reversión masiva · Media

**Problema.** 6.7: "si un origen borra o modifica más de un umbral de entradas en poco tiempo, sus operaciones **siguientes** quedan en cuarentena".
- **Lento y por debajo del umbral**: un ransomware que cifra N-1 archivos por ventana no lo dispara nunca. No hay presupuesto acumulado (hora/día/semana) ni proporción del espacio.
- **Por origen**: dos dispositivos comprometidos (o el mismo usando varios espacios) duplican el presupuesto.
- **Solo cuenta "borra o modifica"**: no se dice que cuente `rename`/`move` (renombrar todo a `*.locked`), `create` (inundar), ni `replace` de assets.
- **Lo ya aplicado queda aplicado**: las operaciones anteriores al disparo se quedan. Son recuperables versión a versión, pero no existe ninguna función "revertir todo lo que hizo el dispositivo X desde T" ni se lista en ninguna fase. Con miles de archivos, la recuperación manual es inviable.
- **Efecto secundario**: con D-12 (retención infinita) y cuotas apagadas, cifrar archivos comprimibles llena el disco de versiones incompresibles (SEC-15).
- **Origen `disco`**: en la fase 1 el freno está "en modo aviso"; y "pausar la propagación" no evita que los miembros con archivos fijados reciban el estado dañado si el aviso se ignora.
- Los umbrales siguen "abiertos" (D-08).

**Escenario.** Malware en PC2 cifra 30 documentos por hora durante una semana de vacaciones: unos 5 000 archivos, todos como versiones legítimas firmadas por PC2, ninguno en cuarentena.

**Por qué el diseño no lo cubre.** 6.7 define un único disparador de ráfaga; 9.1 lo cita como la defensa contra ransomware en un miembro.

**Recomendación.**
- Tres contadores por origen y espacio: ráfaga (minutos), diario y semanal, en número de entradas **y** en porcentaje del espacio; cuentan `put_version`, `delete`, `rename`, `move`, `replace` y `create`.
- Señal de contenido independiente del ritmo: una versión cuyo tipo detectado deja de casar con la extensión o con el tipo de la versión anterior (texto → datos de alta entropía, cabecera Office → desconocida) cuenta diez veces o va directa a aprobación.
- Al dispararse, la cuarentena incluye la opción "revertir también lo aplicado por este origen en las últimas X horas".
- Función de **reversión masiva** por autor e intervalo (restaurar cada entrada a su última versión anterior a T que no sea de ese autor), implementada sobre el viaje en el tiempo de 6.8.
- **Fase 4**, con criterio: "un miembro que modifica 20 archivos por hora durante 48 h simuladas acaba en cuarentena; la reversión masiva devuelve el espacio al estado previo con una acción".

---

### SEC-15 — Cuotas desactivadas por defecto; subida a `staging` antes de autorizar · Media

**Problema.** H-21 ("un miembro llena el disco del anfitrión") se da por resuelto con "cuotas y límite de ritmo (6.7)", pero 9.1 dice que ambos "vienen desactivados por defecto". Además, 7.3 describe la subida a `staging\` **antes** de aplicar la propuesta, y 6.4 pone la comprobación de permisos en el paso 1 de la cola, es decir, después de que el contenido ya esté en el disco del anfitrión. No hay límites para: tamaño de `staging` y limpieza de subidas abandonadas; número de propuestas en espera de aprobación (cada una reteniendo contenido, H-18 "sin caducidad"); copias en conflicto (un miembro que envía `put_version` con base antigua en bucle crea archivos `(conflicto …)` ilimitados **en el árbol real**); entradas de log por propuestas rechazadas; historial (D-12). Como el almacén comparte volumen con los datos (D-11), llenarlo impide también el trabajo local del propietario.

**Escenario.** Un miembro con solo `ver` abre mil subidas de 4 GB a `staging` y no las completa. O un miembro con `escribir` genera 100 000 copias en conflicto de un archivo de 10 MB.

**Por qué el diseño no lo cubre.** La resolución de H-21 depende de mecanismos apagados; 7.3 no ordena autorización antes de transferencia.

**Recomendación.**
- Orden normativo en 7.3: "(1) el miembro envía la propuesta firmada con `size` y `content_hash`; (2) el anfitrión comprueba permisos, cuota, espacio libre y tamaño máximo y responde con una autorización de subida; (3) solo entonces acepta bloques, hasta `size` exactos". Subidas incompletas se borran pasado un plazo.
- Límites **no desactivables** con valores por defecto generosos: reserva mínima de espacio libre del volumen (p. ej. 10 %), tope de `staging` por miembro, tope de propuestas pendientes de aprobación por miembro, tope de copias en conflicto por archivo y autor (a partir de la tercera, la propuesta queda retenida en el miembro como "conflicto" sin materializarse), tope de entradas de log de rechazo por minuto (se agregan).
- Las cuotas de 6.7 siguen siendo opcionales; la reserva de disco no.
- **Fase 4**. Ampliar el criterio existente de H-21 con "un miembro sin `escribir` no consigue ocupar ni un byte en `staging`".

---

### SEC-16 — La bandeja de aprobaciones se puede usar para engañar al propietario · Media

**Problema.** 6.7 y H-18 definen la bandeja pero no qué ve el propietario ni a qué queda ligada su aprobación.
- **Identidad mostrada**: si se muestra `peers.name`, y ese nombre lo declara el propio par (SEC-18), un dispositivo comprometido puede llamarse como otro.
- **Qué se aprueba**: no se dice que la aprobación quede ligada al hash de la propuesta ni a la versión actual del archivo. Entre la petición y la aprobación (sin caducidad) el archivo puede haber cambiado.
- **Fatiga y aprobación en bloque**: un miembro que genera cien peticiones triviales y una dañina cuenta con que el propietario pulse "aprobar todo". La cuarentena del freno (6.7) va a la misma bandeja, así que tras un falso positivo legítimo (reorganizar una carpeta, D-08 "lo que cuesta") el propietario aprende a aprobar.
- **Nombres engañosos**: caracteres bidi/invisibles en el nombre (SEC-19) hacen que "borrar `notas.txt`" sea otro archivo.
- **`depends_on`**: aprobar una propuesta desbloquea automáticamente a las que dependen de ella (7.3) sin que se muestren.

**Escenario.** El propietario protege `Fiscal\`. PC2 infectado envía 40 sustituciones de archivos de `Fiscal\` con contenido cifrado, con nombre de dispositivo "PC1 (este equipo)". La bandeja muestra 40 líneas "modificar … — PC1 (este equipo)" y un botón de aprobar todo.

**Por qué el diseño no lo cubre.** No hay especificación de la bandeja más allá de sus estados.

**Recomendación.** Añadir a 6.7:
- La bandeja muestra el **alias que el propietario puso al emparejar** más la huella corta del dispositivo, nunca el nombre declarado; para cada propuesta: operación, ruta con extensión real, tamaño antes/después, y para texto el diff; las dependientes aparecen agrupadas.
- La aprobación se guarda como `(op_id, hash_propuesta, version_actual_vista)` y solo vale si al aplicar la versión actual sigue siendo esa; si no, vuelve a pendiente.
- "Aprobar todo" exige desbloqueo local y muestra un resumen (cuántos borrados, cuántas sustituciones, de qué dispositivos); las propuestas en cuarentena por el freno van en una vista separada con "rechazar todo" como acción destacada.
- Caducidad por defecto de las pendientes (p. ej. 30 días → vuelven al miembro como "caducada").
- **Fase 4**.

---

### SEC-17 — `op_id` y `file_id` elegidos por el miembro; `depends_on` sin límites · Media

**Problema.**
- `applied_ops(op_id, …)` tiene como clave solo `op_id` (10) y 7.3 dice que ante un `op_id` repetido el anfitrión "devuelve el mismo resultado sin volver a aplicarlo". Si un dispositivo registra primero el `op_id` de otro, la propuesta legítima se trata como duplicada: su autor recibe "aplicada" y la **saca de su bandeja** (INV-10) sin que el cambio exista. Adivinar un UUID aleatorio no es viable, pero un buzón (5) o cualquier transportista **ve** los `op_id` antes que el anfitrión.
- El mismo mecanismo, sin malicia: `op_id` repetido con contenido distinto (error de implementación, reloj/RNG clonado en una máquina virtual restaurada) descarta en silencio un cambio.
- `file_id` de `create` "lo genera el miembro": puede elegir el `file_id` de una entrada existente o de una lápida. Si el anfitrión no lo rechaza, un `create` se cuelga del historial de otro archivo o resucita una lápida.
- `depends_on`: sin regla contra ciclos, cadenas muy largas o dependencias de `op_id` de otro autor.

**Escenario.** Nodo-buzón comprometido que además es miembro con `escribir`: recibe de PC2 la propuesta P (op_id = X) para entregar; envía antes al anfitrión una propuesta propia trivial con op_id = X; luego entrega P. El anfitrión responde a PC2 "X: aplicada, seq N". PC2 borra su copia pendiente. La edición de PC2 se ha perdido con todas las confirmaciones en verde.

**Por qué el diseño no lo cubre.** INV-07 solo piensa en reenvíos honestos.

**Recomendación.**
- Clave `(author_device_id, op_id)` + `proposal_hash` en `applied_ops`; el resultado solo se devuelve si autor y hash coinciden; mismo `op_id` con otro hash → error explícito "identificador reutilizado", y la propuesta **no** sale de la bandeja.
- En `create`, el `file_id` definitivo lo asigna el anfitrión; el del miembro es un identificador provisional que el resultado traduce. Como mínimo: rechazar `create` cuyo `file_id` ya exista en `entries` (activo o lápida).
- `depends_on` solo puede referirse a propuestas del mismo autor y espacio; profundidad máxima; ciclos → rechazo.
- **Fase 4** (y formato en fase 1).

---

### SEC-18 — Nombre de dispositivo controlado por el par, inyectado en nombres de archivo e interfaz · Media

**Problema.** `peers.name` (10) no tiene origen definido; lo natural es que cada equipo declare su nombre. 7.4 construye con él un nombre de archivo en el anfitrión: `informe (conflicto PC2 2026-11-14).md`. 9.7 valida "rutas **recibidas**", no nombres que el anfitrión compone con cadenas de terceros. Lo mismo vale para `viaje (2).jpg` (6.9) respecto a la longitud máxima.

**Escenario.** Un par se llama `..\..\Inicio\x` o `a:b` (flujo alternativo de datos en NTFS) o contiene U+202E. Al generar la copia en conflicto, el anfitrión crea un archivo fuera de la carpeta, un flujo oculto, o un nombre que se lee al revés. En la interfaz, el mismo nombre suplanta a otro dispositivo (SEC-16).

**Por qué el diseño no lo cubre.** Es entrada no confiable que no pasa por el camino "ruta recibida".

**Recomendación.**
- El nombre visible de un par es un **alias local** que elige el usuario al emparejar (el nombre declarado es solo sugerencia, saneada y truncada a, p. ej., 32 caracteres del conjunto portable).
- Todo nombre de archivo generado por la app (conflicto, sufijo, restaurado) pasa por el mismo validador de 9.7 y por el alta "crear si no existe" de SEC-07.
- Preferible: el nombre de conflicto usa el alias local o la huella corta, nunca el nombre declarado.
- **Fase 2** (alias) y **fase 4** (conflictos).

---

### SEC-19 — Unicode: bidi, invisibles, homoglifos y límites de longitud · Media

**Problema.** 9.7 normaliza a NFC y pliega mayúsculas. Eso no trata:
- **Controles de dirección** (U+202A–202E, U+2066–2069): `factura‮fdp.exe` se muestra como `facturaexe.pdf`.
- **Invisibles y de formato** (anchura cero, U+00AD, selectores de variación, etiquetas U+E0000…): dos nombres visualmente idénticos y distintos para INV-11.
- **Homoglifos** (cirílico/latino): `Сontrato.pdf` junto a `Contrato.pdf`.
- **NFC no es suficiente para compatibilidad**: caracteres de compatibilidad (ligaduras, anchura completa) quedan distintos; puntos de código no asignados cambian de normalización entre versiones de Unicode (un nombre "normalizado" hoy puede no serlo con otra versión de la tabla en otro equipo).
- **Longitudes**: "rutas que superen la longitud máxima" no dice cuál. Los límites difieren: 255 unidades UTF-16 por componente en NTFS frente a 255 bytes UTF-8 en APFS/ext4 *(no verificado aquí)*; 260 caracteres de ruta total en Windows sin prefijo largo. Y el prefijo local cambia: una ruta válida bajo `F:\P\` puede no caber bajo la carpeta de trabajo del miembro.

**Escenario.** Refuerza SEC-02 (extensión falsa) y SEC-16 (aprobación engañosa). Y funcional con efecto de seguridad: un nombre de 100 caracteres CJK se acepta en un anfitrión Windows y no se puede materializar en un Mac; si el código trunca, dos archivos colisionan en el miembro.

**Por qué el diseño no lo cubre.** D-14 pensó en caracteres prohibidos por Windows, no en categorías Unicode.

**Recomendación.** Añadir a 9.7:
- Rechazar en nombres: categorías Cc, Cf (incluye bidi y anchura cero), Cs, Co, Cn (no asignados en la versión de Unicode **fijada** por la versión de protocolo), y espacios distintos de U+0020.
- Límite por componente: 255 bytes en UTF-8 **y** 255 unidades UTF-16; límite de ruta relativa: p. ej. 400 bytes; profundidad máxima: p. ej. 32. El núcleo usa siempre rutas con prefijo largo en Windows.
- La interfaz muestra la extensión real en un campo aparte y marca nombres con mezcla de alfabetos dentro de una misma palabra.
- `name_key`: NFC + plegado completo de Unicode (versión fijada); la unicidad real en disco la garantiza el alta exclusiva de SEC-07, no esta clave.
- **Fase 1** (el validador es del motor local). Añadir estos casos a la batería de la fase 4.

---

### SEC-20 — mDNS: identificador estable rastreable y anuncio fuera de casa · Media

**Problema.** 9.3: "el anuncio solo contiene el ID del dispositivo y el puerto". El ID es el hash de la clave pública: un identificador **permanente y único** emitido en claro por multidifusión. RFC 8882 describe exactamente este riesgo: identificadores persistentes en el descubrimiento permiten rastrear el dispositivo y a su dueño, y basta escuchar en el enlace (V-10). Además no se dice **en qué redes** anuncia y escucha la app: un portátil o iPhone con Atmosphere en la Wi-Fi de una cafetería anunciaría su ID y tendría el puerto abierto. Tampoco hay autenticación del anuncio (V-10): cualquiera puede anunciar el ID de otro; TLS impide la suplantación, pero no que el atacante atraiga las conexiones (denegación, y observación de cuándo intenta conectar cada equipo), ni que en la pantalla de emparejar aparezca un "PC-Salón" falso.

**Escenario.** El mismo ID visto en la red de casa, en la de la oficina y en un hotel permite correlacionar a la persona. En casa, el televisor responde a las consultas con el ID de PC1 y su propia IP: los miembros no consiguen conectar con PC1 hasta que alguien mete la dirección a mano.

**Por qué el diseño no lo cubre.** 9.3 solo consideró que el anuncio no llevara nombres de espacios.

**Recomendación.**
- No anunciar el ID. Anunciar un nombre de instancia aleatorio que rota (p. ej. cada hora y en cada cambio de red) y, para que los pares se reconozcan, una etiqueta por par `HMAC(secreto_de_pareja, intervalo)` truncada; el secreto de pareja se deriva en el emparejamiento. Un tercero no puede enlazar anuncios ni saber qué equipos están emparejados entre sí.
- **Redes de confianza**: la app solo anuncia y escucha en redes que el usuario marcó como "casa" (identificadas por perfil de red privado + dirección física de la puerta de enlace/SSID). En cualquier otra red: sin anuncio y sin puerto abierto. Esto además da contenido real al objetivo "nada sale de la LAN".
- Probar varias respuestas mDNS para el mismo par y guardar la última dirección que autenticó bien (`last_address`) como primera opción.
- En modo emparejamiento sí se anuncia un servicio visible, solo durante la ventana.
- **Fase 2**. Criterio: "dos capturas de tráfico mDNS del mismo equipo en horas distintas no comparten ningún identificador; en una red no marcada como casa el equipo no emite ni escucha".

---

### SEC-21 — Claves en TPM / Secure Enclave: afirmaciones más fuertes que la realidad · Media

**Problema.**
- "La clave no se puede copiar… ni siquiera con acceso de administrador" (9.2) es cierto para **extraerla**, pero cualquier proceso que corra como el usuario puede **usarla**: pedir firmas al TPM/SE. Como el transporte necesita firmar en segundo plano, la clave de identidad no puede exigir presencia del usuario. Para un atacante con código en la sesión, la clave ligada al hardware es un oráculo de firma: puede firmar propuestas y entradas de log mientras siga en el equipo. La protección real es "no sobrevive fuera del equipo", no "no se puede abusar".
- Secure Enclave: solo P-256, solo claves generadas dentro, y solo en Macs con chip T2/Touch ID o Apple Silicon (V-01). Los Mac Intel antiguos caen al Llavero.
- TPM en Windows: Chromium usa ECDSA P-256 o RSA con el proveedor de plataforma según lo que el TPM declare soportar, y trata esas operaciones como lentas (V-06). No pude confirmar en documentación de Microsoft la lista de algoritmos del proveedor (V-06); Ed25519 no aparece en ninguna de las fuentes consultadas. Hay que contar con equipos donde solo haya RSA.
- Uso desde TLS: `rustls` permite delegar la firma en una implementación propia (V-05), así que es viable, pero es código propio por plataforma, y hay que acotar el algoritmo de firma de TLS 1.3 al de la clave.
- macOS: usar el Secure Enclave y el llavero de protección de datos exige que la app esté firmada con las autorizaciones adecuadas *(no verificado aquí)*; condiciona el empaquetado de Tauri y los binarios de desarrollo.
- Alternativa "DPAPI": protege frente a otros usuarios y frente al disco en frío, no frente a procesos del mismo usuario *(no verificado aquí)*. Y contradice "las claves privadas… nunca en archivos" (9.6): un secreto DPAPI es un archivo cifrado con una clave derivada del inicio de sesión.
- Nodo Linux (fase 6): no se dice dónde vive la clave; sin TPM será un archivo.

**Escenario.** Malware en PC2 firma con la clave del TPM propuestas y entradas del log de dispositivo. El log "firmado" atribuye todo a PC2 correctamente, pero no distingue al usuario del malware; tras limpiar el equipo no hay forma de saber qué firmó quién.

**Por qué el diseño no lo cubre.** 9.2 presenta la ligadura al hardware como garantía absoluta y aplaza los detalles a la fase 0.

**Recomendación.**
- Reescribir la viñeta: "ligada al hardware: la clave no puede salir del equipo. Un programa con la sesión del usuario puede usarla mientras esté en el equipo".
- Tres claves con usos separados: (1) identidad de dispositivo en hardware, que solo firma certificados TLS de corta vida y puntos de control (SEC-10, SEC-13); (2) clave de administración con presencia de usuario (SEC-11); (3) claves TLS efímeras en software.
- P-256/ECDSA como algoritmo base del protocolo v1 (es el único común a SE y TPM); RSA-2048 de TPM como alternativa declarada; Ed25519 solo en software.
- Fase 0: la prueba de concepto debe medir latencia de firma en TPM, comportamiento tras suspender/reanudar, tras actualización de firmware del TPM y tras borrar el TPM, y documentar el caso "identidad perdida" (enlaza con SEC-05).
- Corregir 9.6 para describir honestamente la alternativa sin hardware.

---

### SEC-22 — Almacén "en el mismo volumen": contradicción de ubicación, volúmenes sin ACL ni cifrado · Media

**Problema.**
- 6.1 dibuja el almacén en `<datos de la app>\spaces\<space_id>\` y a la vez exige (D-11) que esté "en el mismo volumen que la raíz del espacio". Con el espacio en `F:` y los datos de la app en `C:`, es imposible. En la práctica el almacén tendrá que vivir en `F:\<algo>`, fuera del perfil del usuario.
- Entonces fallan tres afirmaciones de 9.6: "permisos restringidos al usuario" (un disco externo en exFAT/FAT32 no tiene permisos; en NTFS extraíble, otro equipo los ignora), "cifrado de disco comprobado al arrancar" (BitLocker/FileVault del disco del sistema no cubren `F:`; la comprobación debe ser **por volumen de cada espacio**), y el almacén, `staging` y `space.sqlite` —con la lista de miembros y sus permisos (SEC-11)— quedan en un disco que se puede enchufar a otro equipo y modificar.
- INV-12 ("el almacén no puede estar dentro de un espacio") + D-11 (mismo volumen) no se pueden cumplir si la raíz del espacio es la raíz del volumen (`F:\`).
- `staging` contiene contenido de terceros **sin verificar** en el mismo volumen que los datos.

**Escenario.** El espacio "Fotos" vive en un disco USB sin cifrar. Quien se lo lleve tiene árbol, historial completo, papelera, log con nombres y la lista de dispositivos autorizados; y puede devolverlo con `members` modificado.

**Por qué el diseño no lo cubre.** 6.1 y D-11 se escribieron en momentos distintos (v0.1 y v0.4) y no se reconciliaron; 9.6 asume un único disco.

**Recomendación.**
- Definir la ubicación: `<raíz del volumen>\.atmosphere\<space_id>\` (o equivalente oculto), creado con ACL explícita al usuario donde el sistema de archivos lo permita; prohibir crear un espacio cuya raíz sea la raíz del volumen (o aceptar ahí la excepción a INV-12 con el directorio excluido por regla fija).
- `members`, `peers` y el estado de autorización **no** viajan con el volumen: viven en `device.sqlite` (o firmados, SEC-11). El volumen lleva datos e historial, no confianza.
- La comprobación de cifrado es por volumen de cada espacio, en cada montaje; un espacio en volumen sin cifrar o sin permisos (FAT/exFAT) muestra aviso permanente y exige confirmación al crearlo.
- Al montar un volumen con un espacio, comprobar el contador externo y la cabeza de log (SEC-09, SEC-13) antes de servirlo.
- **Fase 1**.

---

### SEC-23 — Residuos y fugas fuera de la LAN · Media

**Problema.** El objetivo nº 1 dice "nada sale de la LAN". El diseño crea copias en claro de contenido ajeno en cada miembro y no dice dónde, ni cuánto duran, ni quién más las lee:
- **Caché, carpeta de trabajo, área de preparación, archivo de enviados (8.4), descarga independiente (8.5).** La carpeta de trabajo es "una carpeta local" sin ubicación definida; si cae bajo Documentos/Escritorio con copia en OneDrive o iCloud Drive activada, cada archivo abierto se sube a la nube. Lo mismo si la **raíz de un espacio** está dentro de una carpeta sincronizada.
- **Copias del sistema**: Time Machine, Historial de archivos e instantáneas copian la carpeta de datos de la app (catálogos con nombres, caché, bandeja, enviados) a discos que pueden no estar cifrados.
- **Indexadores y miniaturas**: Spotlight y Windows Search indexan el contenido de caché y carpeta de trabajo; las cachés de miniaturas guardan vistas de las fotos abiertas.
- **Temporales de los editores** en la carpeta de trabajo (`~$*.docx`, autoguardados): 6.5 los excluye de la sincronización, así que nunca se limpian.
- **Tras borrar o purgar en el anfitrión**: 7.2 elimina la copia en caché, pero no la de la carpeta de trabajo ni la del archivo de enviados (que D-23 conserva a propósito). "Purgar" en el anfitrión no purga nada en los miembros.
- **Tras bajar permisos** (quitar `leer` sin revocar): no se dice que el miembro borre caché y enviados.
- Windows: si los datos de la app van en el perfil **móvil** (`%APPDATA%`) en vez del local, pueden replicarse a otros equipos de un dominio *(no verificado aquí)*.

**Escenario.** El propietario sube por error `renta.pdf` a un espacio familiar, lo borra y lo purga a los cinco minutos. PC2 lo había abierto: sigue en su carpeta de trabajo (dentro de Documentos, sincronizada con OneDrive), en su índice de búsqueda y en su copia de Time Machine.

**Por qué el diseño no lo cubre.** 9.6 trata solo el robo del equipo apagado; H-11 solo la revocación.

**Recomendación.** Nueva subsección en 9.6 "Copias en los miembros":
- Caché, preparación, enviados y carpeta de trabajo viven bajo la carpeta de datos **local** de la app (`%LOCALAPPDATA%`, `~/Library/Application Support`), marcadas como excluidas de copia de seguridad y de indexación (atributo "no indexar contenido" en Windows; exclusión de Time Machine y `.metadata_never_index` en macOS *(mecanismos no verificados aquí)*).
- Al crear un espacio o elegir destino de descarga, detectar y avisar si la ruta está bajo una carpeta sincronizada con la nube conocida.
- Carpeta de trabajo: una subcarpeta por archivo abierto; se borra (incluidos temporales) cuando el archivo se cierra y su cambio está confirmado, o a los N días.
- Lápida, pérdida de `leer`, revocación recibida o purga: el miembro honesto borra caché, carpeta de trabajo y enviados de esas entradas. Para la purga, el anfitrión emite una lápida de tipo "purgado". Documentar que es cooperación, no garantía (H-11).
- D-23 (aún Propuesto): decidirlo sabiendo que el archivo de enviados es una réplica parcial persistente; si se acepta, con caducidad temporal además de por tamaño.
- **Fase 3** (caché, descargas) y **fase 4** (carpeta de trabajo, enviados).

---

### SEC-24 — Lápida, RESYNC o rechazo por época pueden destruir trabajo pendiente · Media

**Problema.** Tres reglas chocan con H-06/INV-04:
- 7.2: al recibir una lápida, el miembro "elimina su copia en caché"; con RESYNC, "réplica descartada". 8.2 dice que "lo que tiene cambios pendientes nunca se desaloja", pero habla de desalojo por espacio, no de lápidas ni de RESYNC. 7.4 promete que un `put_version` sobre archivo borrado gana: para eso el contenido pendiente tiene que sobrevivir a la lápida.
- 7.3: "rechazada (motivo)… época" es un estado terminal, e INV-10 dice que una propuesta rechazada de forma definitiva **sale de la bandeja**. Tras cualquier cambio de época (restauración, traspaso), todas las propuestas pendientes de todos los miembros se rechazan y su contenido deja de estar protegido contra desalojo.
- Un anfitrión comprometido (SEC-01) puede usar las tres cosas para borrar a distancia el trabajo no entregado de los miembros.

**Escenario.** PC2 edita sin conexión cinco documentos. Mientras, PC1 restaura una copia (época nueva). PC2 conecta: RESYNC, cinco propuestas rechazadas por época, salen de la bandeja; el área de preparación se limpia. Cinco ediciones perdidas sin conflicto ni copia.

**Por qué el diseño no lo cubre.** Las reglas están en secciones distintas; la simulación de la fase 4 comprueba INV-04 en el anfitrión, no en los miembros.

**Recomendación.**
- Regla en 7.3: "una propuesta con época antigua no se rechaza: el miembro la **re-basa**: tras el RESYNC busca el `file_id` (o la ruta) en el catálogo nuevo y la reemite con la época nueva y la `base_version` que tenía; el anfitrión la resolverá como aplicación o como conflicto (7.4)". Si la entrada ya no existe, se convierte en `create` con copia en conflicto.
- Regla en 7.2/8.2: "lápidas y RESYNC nunca eliminan contenido referenciado por la bandeja de salida ni por la carpeta de trabajo con cambios sin confirmar".
- INV-10 ampliado: "…y el contenido de una propuesta rechazada se conserva en el miembro, visible como 'rechazado', hasta que el usuario lo descarte".
- Nuevo invariante: "ningún mensaje del anfitrión puede hacer que un miembro borre contenido que el usuario creó y aún no ha sido confirmado como aplicado".
- **Fase 4**. Criterio: "cambio de época con propuestas pendientes: ninguna edición se pierde".

---

### SEC-25 — Fuga de metadatos · Media

**Problema.**
- **Hash con solo `ver`.** 9.4 define `ver` como "nombres, tamaños, fechas". Pero `remote_entries` (10) incluye `content_hash`, y 6.9 necesita que el miembro detecte duplicados por contenido antes de subir. Un miembro con `ver` y sin `leer` puede **confirmar** si un documento concreto que él tiene está en el espacio (hash BLAKE3 sin clave), y distinguir qué archivos son idénticos entre sí.
- **Oráculo de existencia por deduplicación.** "Transferir solo los bloques que faltan" (15) hará que el anfitrión diga a un miembro con `escribir` y sin `leer` qué bloques ya tiene. El almacén es por espacio (`spaces/<space_id>/chunks`), así que **no** hay fuga entre espacios: eso está bien.
- **Lápidas e historial previos.** No se dice si el primer envío completo incluye lápidas (nombres de archivos borrados antes de que el miembro entrara) ni si `leer` da acceso a versiones anteriores a su alta. 9.4 dice "versiones anteriores" sin límite.
- **Papelera.** No se dice quién puede leer el contenido de entradas borradas. Si es `leer`, **borrar no retira el acceso**: lo borrado sigue descargable por cualquier lector hasta una purga que no está en ninguna fase (SEC-34).
- **Quién más es miembro.** `author_device_id` en versiones y los nombres de copias en conflicto revelan a cada miembro la lista de dispositivos.
- **Existencia de espacios.** Bien cubierto en el criterio de la fase 3 ("no recibe ni su existencia"); falta exigir que la respuesta a un `space_id` desconocido y a uno sin permiso sea idéntica en contenido y tiempo.

**Escenario.** A la tableta de un invitado frecuente se le da `ver` sobre "Casa" para que vea qué hay. Con el catálogo puede comprobar si un PDF concreto (una nómina de plantilla conocida, un documento filtrado) está en la carpeta, y ver los nombres de todo lo que se borró alguna vez.

**Por qué el diseño no lo cubre.** S-05 acepta que un miembro vea todos los **nombres**; no los hashes, lo borrado ni el pasado.

**Recomendación.**
- `content_hash` solo viaja a miembros con `leer`. Para la detección de duplicados de 6.9 con solo `escribir`, la comprobación la hace el anfitrión al recibir la propuesta y aplica `on_collision` (el miembro sin `leer` no recibe el nombre del duplicado).
- El envío completo inicial y los RESYNC no incluyen lápidas; las lápidas solo viajan en incrementales, para entradas que el miembro llegó a ver.
- Decidir y escribir en 9.4: si `leer` incluye historial anterior al alta (propuesta: sí por defecto, con opción por espacio "solo desde su alta") y que el contenido de la papelera exige `restaurar`.
- La negociación de bloques faltantes solo se ofrece a miembros con `leer`.
- **Fase 3** (catálogo) y **fase 4**.

---

### SEC-26 — Traspaso de anfitrión: confianza transitiva, repetición y cerebro dividido · Media

**Problema.** 5.1: el traspaso se anuncia "con un mensaje firmado por el antiguo" y los miembros resincronizan con el nuevo.
- **Confianza transitiva.** Un miembro solo conoce las claves de los equipos con los que se emparejó. Si acepta al nuevo anfitrión porque lo dice el antiguo, el antiguo está presentando a un tercero, lo que 9.2/9.4 prohíben ("un miembro no puede dar acceso a terceros", "emparejar es el único momento…"). Un anfitrión comprometido o robado puede **traspasar el espacio a un equipo del atacante** y todos los miembros le seguirán, entregándole sus propuestas.
- **Repetición.** Un mensaje de traspaso antiguo (A→B), reenviado después de un traspaso posterior (B→C), devuelve a los miembros a B. No hay número de generación.
- **Cerebro dividido.** Nada impide que el antiguo siga sirviendo con la época vieja a los miembros que no recibieron el anuncio: dos anfitriones a la vez (INV-01).
- **`applied_ops`, contadores de autor y puntos de control** deben viajar con el traspaso, o se reabre SEC-06.

**Por qué el diseño no lo cubre.** 5.1 es un párrafo marcado como pendiente; pero "lo que se hace ya para que encaje" (épocas, firmas) fija formatos ahora.

**Recomendación.** Antes de la fase 6, y reservando ya los campos:
- Registro de traspaso `{space_id, epoch_anterior, epoch_nueva, generación n, anfitrión_antiguo, anfitrión_nuevo, punto_de_control_final}` firmado por el antiguo **y** aceptado con firma del nuevo.
- El miembro solo lo sigue si (a) ya está emparejado con el nuevo anfitrión, y (b) el usuario lo confirma con desbloqueo local ("PC1 quiere pasar 'Proyectos' a Nodo-Casa"). Nunca automático.
- La generación solo crece; el miembro guarda la mayor vista.
- El antiguo marca el espacio como "traspasado" de forma persistente y se niega a servirlo; un miembro que vea al antiguo servir tras haber aceptado el traspaso lo trata como alarma.
- **Fase 6**; el campo `host_device_id` firmado en propuestas (SEC-06) entra en la **fase 1/4**.

---

### SEC-27 — Espejo y buzón: catálogo sin firmar, cifrado con la clave de firma, metadatos · Media

**Problema.**
- **Espejo.** "Sirve lecturas cuando el anfitrión está apagado" (5). Las propuestas van firmadas, pero el **catálogo** y el contenido que sirve el espejo no llevan ninguna prueba de que el anfitrión los publicó: un espejo comprometido puede servir un catálogo inventado, omitir archivos, o servir versiones antiguas. La integridad por hash (INV-09) solo ata el contenido al catálogo, y el catálogo es el que da el espejo.
- **Buzón.** "El contenido se puede cifrar para la clave del anfitrión… ciego sin coste" (5.2): (a) usar la clave de **firma** de identidad para cifrar es reutilizar una clave para dos fines; el Secure Enclave permite acuerdo de claves con P-256 (V-01), en TPM es menos uniforme *(no verificado aquí)*; (b) sin secreto perfecto hacia delante: quien comprometa después la clave del anfitrión descifra todo lo que el buzón guardó; (c) el buzón sigue viendo quién escribe a quién, cuándo, cuánto y los `op_id`, y puede descartar, retrasar, reordenar y repetir (SEC-06, SEC-17); (d) el miembro no puede dar por entregado lo que solo aceptó el buzón: INV-10 debe mantenerse hasta la confirmación **del anfitrión**, firmada, reenviada por el buzón.
- El nodo-espejo necesita recibir todo el contenido: equivale a `leer` total y permanente, y hereda SEC-23.

**Por qué el diseño no lo cubre.** 5 lo lista como "pendiente", pero afirma propiedades ("sin poder falsificarlas", "ciego sin coste") que condicionan el formato de hoy.

**Recomendación.**
- Los puntos de control firmados por el anfitrión (SEC-13) son el requisito para el espejo: el espejo solo puede servir un catálogo cuyo `hash_catalogo` figure en un punto de control firmado, y el miembro lo verifica y comprueba que no retrocede respecto al suyo. La interfaz indica "visto por última vez en el anfitrión: fecha".
- Buzón: clave de **cifrado** del anfitrión separada (par de acuerdo de claves, publicada firmada por la identidad y rotada), sellado con un esquema estándar de clave pública híbrida (HPKE, RFC 9180 *(no verificado aquí)*), firma del autor **dentro** del sobre, y acuse de recibo firmado por el anfitrión como única condición de INV-10.
- Texto de 5.2: cambiar "ciego sin coste" por "ciego al contenido; ve metadatos de tráfico".
- **Fase 6**; puntos de control en **fase 3**.

---

### SEC-28 — Nodo 24/7: riesgos que faltan y testigo insuficiente · Media

**Problema.** La tabla de 5.2 es buena, pero faltan:
1. **Emparejar un equipo sin pantalla ni teclado.** El flujo de 9.2 exige mostrar un código en uno y teclearlo en el otro. Sin definirlo, la implementación tenderá a un código impreso en un log, fijo, o a una interfaz web local.
2. **Desbloqueo "desde otro equipo emparejado".** Antes de descifrar el disco, el nodo no tiene acceso a su identidad de Atmosphere (está en el disco cifrado) ni a `peers`. Hace falta una pila de red y una identidad de **pre-arranque** en claro en la partición de arranque: un segundo protocolo, manipulable por quien tenga acceso físico (sustituir el arranque para capturar la clave).
3. **Administración remota.** "Confirmación en el equipo que administra" no añade nada si ese equipo es el comprometido. El permiso de administración convierte a cualquier PC administrador en un camino para tomar el nodo.
4. **Testigo insuficiente** (ver SEC-13): no detecta bifurcación; no detecta alteraciones de origen `disco`/`interfaz` del propio nodo (el nodo puede publicar como "cambio local" una versión manipulada de cualquier archivo); no detecta omisión de propuestas ni retención de contenido. Solo detecta reescritura de lo ya visto por ese miembro.
5. **Actualización automática de la app en el nodo**: la clave de firma de actualizaciones (SEC-29) pasa a ser la llave de todos los datos concentrados.
6. **Clave de identidad en Linux** sin TPM: en archivo (SEC-21).
7. **Copia externa "obligatoria"**: no se dice cómo se comprueba, ni que la copia en claro hereda todos los datos concentrados.
8. "Equipo dedicado, sin otros servicios" es un requisito documental en hardware (NAS) donde no se cumple casi nunca.

**Recomendación.** Para la revisión previa a la fase 6:
1. Emparejamiento del nodo: el nodo genera el código y lo muestra **solo** por consola local/pantalla HDMI en el primer arranque, o va impreso como QR en el asistente de instalación ejecutado localmente; nunca por red.
2. Desbloqueo: TPM **y** presencia de red: el secreto de disco se sella en el TPM y además requiere una respuesta de un equipo emparejado de la LAN (esquema tipo Tang/Clevis *(no verificado aquí)*). Quien se lleve la caja pierde el segundo factor; tras un corte de luz vuelve solo si hay algún equipo de la casa encendido. La identidad de pre-arranque es distinta de la de Atmosphere y solo sirve para eso.
3. Administración: las acciones destructivas exigen confirmación en **un segundo dispositivo** emparejado con permiso de administración (dos de N), o presencia física (botón/consola).
4. En un nodo anfitrión, los cambios de origen `disco`/`interfaz` deberían estar deshabilitados: en un nodo sin usuario todo cambio legítimo viene de un miembro y va firmado; cualquier versión sin firma de miembro es alarma. Esto convierte "anfitrión deshonesto" en detectable para contenido, no solo para historial.
5. Canal de actualización del nodo con retraso (p. ej. 7 días tras publicarse) y aprobación desde un equipo administrador.
- **Fase 6**; decisiones (2) y (4) antes de empezarla.

---

### SEC-29 — Actualización y cadena de suministro sin diseño · Media

**Problema.** Todo lo que hay es una línea en la fase 5: "Instaladores firmados para Windows y macOS, y actualización de la app". Falta:
- **Contradicción con el objetivo nº 1** ("nada sale de la LAN"): un actualizador contacta con Internet. Hay que decir qué sale (versión, IP, frecuencia) y poder desactivarlo.
- **Clave de actualización.** El actualizador de Tauri exige firma y no se puede desactivar; perder la clave privada impide publicar más actualizaciones (V-07). Quien la robe distribuye código a todos los equipos, incluido el nodo. No hay plan de custodia, rotación ni protección contra **degradación** a una versión vulnerable.
- **Dependencias.** Rust evita errores de memoria en código propio, pero el proyecto depende de: una librería PAKE sin auditar (V-02), un analizador mDNS que procesa paquetes de **cualquier** dispositivo de la LAN antes de toda autenticación, detección de tipos, zstd (código C enlazado), SQLite (C), y todo el árbol de paquetes JavaScript de la interfaz. No hay política de bloqueo de versiones, revisión ni auditoría de avisos.
- **Instalación.** Si la app se instala en una carpeta escribible por el usuario, cualquier programa del usuario puede sustituir el binario o plantar una biblioteca, y heredar la identidad del dispositivo.
- Firma de código en Windows y notarización en macOS no están en ninguna prueba de concepto; en iOS la actualización es de la tienda (V-09).

**Recomendación.** Nueva sección 9.10 "Distribución y actualización":
- Actualización: comprobación manual o automática configurable; solo HTTPS; metadatos firmados con número de versión monótono (rechazo de versiones menores que la instalada); clave de firma fuera de línea o en un módulo de hardware, nunca en el servicio de integración continua en claro; procedimiento escrito de pérdida/robo de clave.
- Dependencias: archivo de bloqueo versionado, `cargo audit`/`cargo deny` en la integración continua desde la fase 0, lista corta y revisada de paquetes de interfaz, compilaciones reproducibles como objetivo.
- Pruebas con entradas aleatorias del analizador mDNS y del saludo de emparejamiento desde la **fase 2** (es superficie sin autenticar), no en la fase 5.
- Instalación por máquina en ruta no escribible por el usuario; comprobación de integridad del binario en el arranque donde el sistema lo dé (firma de código).
- **Fase 0** (política de dependencias, decisión sobre actualizaciones) y **fase 5** (implementación).

---

### SEC-30 — Negociación de versión y de algoritmo: degradación; definición del ID · Media

**Problema.**
- 9.2: "el protocolo lleva un campo de algoritmo para no quedar atado"; 9.3/H-26: versión y capacidades "negociadas al conectar". No se dice que la negociación ocurra **dentro** del canal autenticado, ni que haya un mínimo. Un campo de algoritmo que el par elige es una vía de degradación: aceptar firmas con el algoritmo más débil que se haya soportado alguna vez, o confusión de claves entre algoritmos.
- El emparejamiento también necesita versión (SEC-03): un atacante en medio no debe poder forzar un emparejamiento "v0" más débil.
- "ID de dispositivo = hash de la clave pública": sin función, longitud ni codificación de la clave. Si el ID se trunca para mostrarlo o anunciarlo y luego se **compara** truncado, se abre la puerta a colisiones buscadas. Tampoco se liga el ID al algoritmo.
- `hash_algo` por versión de archivo (10): mismo problema si un miembro puede elegirlo.

**Recomendación.**
- Regla: "toda negociación ocurre después del saludo TLS y queda cubierta por él; la versión y el conjunto de algoritmos del emparejamiento entran en la transcripción del PAKE".
- Cada versión de protocolo fija **un** conjunto (firma, hash, PAKE); no se negocian algoritmos sueltos. Versión mínima aceptada configurable y creciente; un par que ofrece menos se rechaza con aviso visible.
- ID = SHA-256 completo de `algoritmo ‖ clave pública en codificación canónica (SubjectPublicKeyInfo DER)`; siempre se compara completo; lo que se muestra al usuario es una forma corta solo para leer.
- `hash_algo` lo fija el anfitrión por espacio; una propuesta con otro algoritmo se rechaza.
- **Fase 2**.

---

### SEC-31 — Almacén por bloques: verificación por bloque, límites de zstd, purga · Baja

**Problema.**
- **Envenenamiento.** Hoy el anfitrión trocea él mismo el contenido ya verificado en `staging` (6.4), así que un miembro no puede insertar un bloque con hash falso. La optimización prevista ("pedir los bloques que faltan", 15; "transferencia por bloques con hash", 7.5) cambia eso: los bloques llegarán de la red y uno falso bajo un hash compartido dañaría todas las versiones que lo usan. Falta la regla.
- **zstd.** Hoy la app solo descomprime lo que ella comprimió. Deja de ser cierto con espejo, traspaso (5.1 copia el almacén), copia de recuperación importada o si el protocolo transporta bloques comprimidos. Sin límite de salida, es una bomba de descompresión.
- **Lectura.** 6.1.1 verifica "el hash completo" al reconstruir; verificar además cada bloque al leerlo localiza el daño y evita entregar a un miembro megabytes de datos corruptos antes de detectarlo.
- **Purga y deduplicación.** Purgar una versión no elimina los bloques que comparte con otras (correcto), pero entonces "purgado" no significa "ya no está en el disco". `refcount` es además un punto único de pérdida de datos si se desincroniza.
- **Parámetros de troceado.** Sin tamaño mínimo y máximo de bloque, un contenido adversario puede forzar muchos bloques diminutos e inflar `manifests`.

**Recomendación.** Añadir a 6.1.1: "todo bloque recibido de otro equipo se verifica contra su hash antes de escribirse; todo bloque se verifica al leerse; la descompresión usa siempre un límite de salida igual al tamaño máximo de bloque y rechaza tramas que declaren más; tamaños mínimo/medio/máximo fijados (p. ej. 16 KB/64 KB/256 KB); el protocolo transporta bloques sin comprimir o los comprime en tránsito con el mismo límite". Recolección de bloques por recuento recalculado desde `manifests`, no solo por `refcount`. **Fase 1** (límites y verificación) y **fase 5/6** (bloques por red).

---

### SEC-32 — La categoría de archivo la decide el atacante · Baja

**Problema.** 6.3 decide la categoría por los primeros bytes, que elige quien sube. La categoría tiene consecuencias de protección: un asset no se versiona (6.3) y sobrescrito en disco se pierde (D-22); un "texto" entra en el visor de diferencias (SEC-08). No se dice si la categoría es de la entrada o de cada versión, ni qué pasa si una versión nueva cambia de tipo. DECISIONES afirma que mirar los bytes evita que "un `.exe` renombrado a `.jpg` se salte las reglas", pero no existe ninguna regla sobre ejecutables (SEC-02). La detección por cabecera no resiste archivos políglotas (válidos como dos formatos a la vez).

**Escenario.** Un miembro envía como nueva versión de `tesis.docx` un archivo con cabecera JPEG. Si eso convierte la entrada en asset, las siguientes modificaciones ya no crean versiones.

**Recomendación.** La categoría se fija al crear la entrada y solo la cambia el propietario del anfitrión; una versión cuyo tipo detectado no casa con la categoría se acepta como versión (se conserva lo anterior) y cuenta como señal para el freno (SEC-14). Dejar escrito que la detección de tipo es una heurística de comodidad y no un control de seguridad. **Fase 1**.

---

### SEC-33 — Reconciliador: archivos especiales, marcadores de nube y nombres no portables · Baja

**Problema.** 6.5 no dice qué hace el reconciliador con:
- Archivos que no son regulares (tuberías con nombre, dispositivos, sockets en macOS/Linux): abrirlos para calcular el hash puede bloquear al escritor único del espacio.
- **Marcadores de nube** dentro del espacio: en Windows son puntos de reanálisis (V-12); "no seguir puntos de reanálisis" los excluiría, y leerlos provocaría descargas masivas desde la nube. El propio plan de la fase 7 creará marcadores así.
- Nombres presentes en el disco del anfitrión que no pasan 9.7 (creados con Finder: `a:b.txt`, bidi, demasiado largos) o que chocan por plegado en un volumen sensible a mayúsculas: ¿se ignoran, se listan, rompen INV-11?
- Enlaces duros a archivos de fuera del espacio: su contenido se indexa y se sirve a los miembros.
- Archivos sin permiso de lectura o bloqueados en exclusiva.

**Recomendación.** Tabla en 6.5 "qué indexa el reconciliador": solo archivos regulares y directorios; puntos de reanálisis excluidos salvo decisión expresa sobre marcadores de nube (propuesta: excluidos y avisados); nombres no portables → entrada en estado "no compartible" visible solo en el anfitrión, con propuesta de renombrado (coherente con D-14); enlaces duros con más de un enlace → aviso; lectura con tiempo límite. **Fase 1**.

---

### SEC-34 — La purga no está en ninguna fase; residuos en SQLite · Baja

**Problema.** 6.6 y 9.2 definen "purgar" (con desbloqueo local). La fase 1 la deja fuera de alcance y ninguna fase posterior la incluye. Con D-12 (se conserva todo) no existe forma de eliminar de verdad un archivo compartido por error, y lo borrado sigue accesible (SEC-25). Cuando exista: los nombres quedan en el log (9.5, que no se puede editar sin romper la cadena), en páginas libres y en el WAL de SQLite, en bloques compartidos (SEC-31) y en los miembros (SEC-23).

**Recomendación.** Incluir la purga en la **fase 5** con definición precisa: elimina versiones, manifiestos y bloques sin otras referencias; sustituye el nombre en las entradas de log por un marcador (el hash de la entrada se calcula sobre un campo de nombre **ya cifrado o resumido con sal**, de modo que se pueda olvidar la sal sin romper la cadena); `secure_delete` y compactación de la base; lápida de tipo "purgado" hacia los miembros. Diseñar el formato del log con esto en mente desde la **fase 1**.

---

### SEC-35 — Privacidad del log: permiso indefinido, vigilancia, relojes · Baja

**Problema.**
- 9.5: "un miembro solo ve los [logs] del espacio si tiene permiso para ello", pero la tabla de 9.4 no tiene ningún permiso de log.
- El log registra **cada descarga** con dispositivo y hora: en un contexto familiar es un registro de quién abre qué y cuándo. Es una decisión legítima, pero debe ser explícita y visible para los miembros.
- `ts` y `created_at` vienen del reloj local; no sirven como prueba de orden entre dispositivos (el orden lo da `seq`), y un reloj manipulado falsea la línea temporal que ve el usuario.
- El log de dispositivo guarda direcciones y horarios de conexión de los pares.

**Recomendación.** Añadir el permiso `auditar` a 9.4 (por defecto solo el propietario); un miembro ve siempre sus propias entradas. Indicar en la interfaz del miembro que sus descargas quedan registradas. La interfaz ordena por `seq` y marca marcas de tiempo incoherentes con el orden. **Fase 3**.

---

### SEC-36 — iOS: copia en iCloud, extensión File Provider, permiso de red local · Baja

**Problema.** (Fase 7, pendiente.) Tres puntos con efecto de seguridad *(conocimiento general de la plataforma, no verificado aquí)*: el contenedor de la app entra por defecto en la copia de iCloud del dispositivo (catálogos, caché y bandeja saldrían de la LAN); la extensión File Provider es otro proceso que necesitaría acceso a la identidad (grupo de llavero compartido y clase de protección de datos acorde con ejecución en segundo plano); la app necesita el permiso de red local y los servicios mDNS declarados. El actualizador de Tauri no aplica (V-09: distribución por tienda).

**Recomendación.** En la prueba de concepto de iOS de la **fase 0**, comprobar: clave en Secure Enclave usable desde app y extensión; exclusión de copia de seguridad de todo el contenedor de datos; comportamiento de mDNS con el permiso de red local denegado.

---

### SEC-37 — Incoherencias documentales con efecto en seguridad · Baja

| # | Dónde | Incoherencia | Riesgo |
|---|---|---|---|
| 1 | Carpetas `v08`/`v06` frente a "Borrador v0.6"/"v0.5"; FASES fase 0: "ARQUITECTURA.md actualizado a v0.2" | Tres numeraciones distintas | Revisar o implementar contra una versión equivocada |
| 2 | 9.2 y Guía §6: "un único intento por código" / "tres intentos fallidos" | SEC-03 | Implementar tres intentos sobre el mismo código |
| 3 | 5.2: "no responde nada a no emparejados" / fase 2: "no pasa del saludo TLS" | SEC-10 | Falsa sensación de invisibilidad |
| 4 | 9.2 (clave no exportable) / D-06, H-23, fase 5 (exportar identidad) | SEC-05 | Implementar exportación de clave |
| 5 | 6.1 (almacén en datos de la app) / D-11 (mismo volumen) / INV-12 | SEC-22 | Almacén en volumen sin ACL ni cifrado |
| 6 | 9.1 (cuotas y ritmo desactivados) / H-21 y 6.7 (son la resolución) | SEC-15 | H-21 queda sin resolver por defecto |
| 7 | 9.6 ("claves… nunca en archivos") / 9.2 (alternativa DPAPI) / nodo Linux | SEC-21 | — |
| 8 | 1 ("nada sale de la LAN") / fase 5 (actualización) / fase 7 (VPN) / copias del sistema | SEC-23, SEC-29 | Promesa que no se cumple |
| 9 | 9.5 ("detecta entradas… eliminadas") / truncado | SEC-13 | Confianza indebida en el log |
| 10 | 9.4 (`ver` = nombres, tamaños, fechas) / 10 (`remote_entries.content_hash`) | SEC-25 | Fuga de hash |
| 11 | 7.2 (lápida elimina caché) / 8.2 (pendiente nunca se desaloja) / 7.4 (modificación gana) | SEC-24 | Pérdida de trabajo |
| 12 | 9.2 (purgar pide desbloqueo) / FASES (purga en ninguna fase; el criterio de la fase 2 no la lista) | SEC-34 | — |
| 13 | 6.6 ("borrar… mueve el contenido al almacén") / 6.1 (la versión actual de texto/binario ya está; no hay carpeta de papelera) | Ambiguo para assets > umbral | Borrado de asset como copia lenta o no atómica |
| 14 | 7.3 (tabla de campos sin ruta/nombre destino) / 9.7 ("toda ruta recibida") | SEC-06 | No queda claro qué ruta se valida ni si está firmada |
| 15 | Guía (v0.5) no recoge D-25 ni nada de 5.2 | Guía obsoleta | Quien lea solo la guía no ve la descarga independiente ni sus riesgos |

**Recomendación.** Cabecera de versión única en los cuatro documentos y una pasada de coherencia como criterio de salida de la **fase 0**.

---

### SEC-38 — La revisión de seguridad del protocolo llega demasiado tarde · Baja

**Problema.** El plan pone la "revisión de seguridad del protocolo y del manejo de entradas no confiables" y las pruebas con entradas aleatorias en la fase 5, después de implementar emparejamiento (2), sincronización (3) y escritura remota (4). Varios hallazgos de este informe cambian **formatos** (propuesta firmada, log, puntos de control, anuncio mDNS, identidad): corregirlos en la fase 5 obliga a migrar datos y protocolo ya desplegados. Además, ningún criterio de salida de las fases 2-4 incluye un anfitrión hostil.

**Recomendación.**
- **Fase 0**: añadir como trabajo "especificación escrita del protocolo (mensajes, bytes firmados, máquinas de estado de emparejamiento y sincronización) y modelo de amenazas con las tres direcciones: LAN→equipo, miembro→anfitrión, anfitrión→miembro", y como criterio de salida su revisión.
- Pruebas con entradas aleatorias desde la fase en que nace cada analizador (2: saludo, emparejamiento, mDNS; 3: catálogo; 4: propuestas).
- Cada fase 2-4 incluye en su simulador un par malicioso en ambos roles.
- La fase 5 queda como revisión de la **implementación**.

---

## Afirmaciones verificadas

Comprobado en la web durante esta revisión (2026-11-14). Fuera de esta lista, lo dicho en el informe es razonamiento o conocimiento general marcado como no verificado.

| # | Afirmación | Resultado | Fuente |
|---|---|---|---|
| V-01 | "Los chips de seguridad suelen admitir P-256 y no Ed25519" (9.2), para Secure Enclave | **Confirmado.** La documentación de Apple indica que el Secure Enclave solo trabaja con claves de curva elíptica NIST P-256 (firma y acuerdo de claves), que no admite claves creadas fuera, y que requiere iOS con A7 o posterior, o un Mac con Touch Bar/Touch ID o con M1 o posterior. | https://developer.apple.com/tutorials/data/documentation/security/protecting-keys-with-the-secure-enclave.md |
| V-02 | Existe "librería PAKE mantenida y auditada" para Rust (9.2, fase 0) | **No para `spake2`.** La documentación del crate (v0.4.0) avisa de que nunca ha recibido una auditoría independiente; solo implementa el grupo Ed25519; la confirmación de clave no está incluida (requiere una ida y vuelta adicional); el modo simétrico usa una sola cadena de identidad. | https://docs.rs/spake2 |
| V-03 | SPAKE2 como "pieza estándar" | **Matizado.** RFC 9382 es Informativo (no estándar). Exige confirmación de clave (ninguna parte da el protocolo por completo sin verificar la confirmación de la otra) y solo permite omitir identidades cuando son implícitas, por riesgo de *unknown key-share*. | https://datatracker.ietf.org/doc/rfc9382/ |
| V-04 | CPace como alternativa | **Aún borrador.** `draft-irtf-cfrg-cpace-21`, enviado al RFC Editor, sin número de RFC; categoría prevista Informativa. | https://datatracker.ietf.org/doc/draft-irtf-cfrg-cpace/ |
| V-05 | TLS mutuo con claves fijadas es realizable con `rustls`, también con clave en hardware | **Plausible.** `rustls` expone los rasgos públicos `SigningKey`/`Signer`, que permiten una implementación propia de la firma (el mensaje se entrega sin resumir y la implementación lo firma); y admite verificadores de certificado propios a través de su API "dangerous". Que sirva con TPM/SE concretos es inferencia mía, no lo he probado. | https://docs.rs/rustls/0.23.35/src/rustls/crypto/signer.rs.html · https://docs.rs/rustls-dangerous |
| V-06 | Algoritmos del TPM en Windows | **Parcial.** El código de Chromium para claves no exportables usa el proveedor de plataforma (TPM) con ECDSA P-256 o RSA, elige según lo que el proveedor declare soportar, y trata esas operaciones como lentas/bloqueantes. La página de Microsoft sobre proveedores de almacenamiento de claves **no** lista algoritmos para el proveedor de plataforma: la lista oficial no quedó verificada. Ed25519 no aparece en ninguna de las dos fuentes. | https://chromium.googlesource.com/chromium/src/+/913eaefa55beab765aa1d99da170db474d8c63ca/crypto/unexportable_key_win.cc · https://learn.microsoft.com/windows/win32/seccertenroll/cng-key-storage-providers |
| V-07 | Actualizador de Tauri 2 | **Confirmado.** La firma de las actualizaciones es obligatoria y no se puede desactivar; si se pierde la clave privada no se pueden publicar actualizaciones para instalaciones existentes; TLS obligatorio en producción salvo que se active una opción "dangerous". | https://v2.tauri.app/plugin/updater/ |
| V-08 | Superficie IPC de Tauri 2 | **Confirmado.** Las capacidades delimitan el acceso de ventanas y webviews a los comandos del núcleo; una webview que no casa con ninguna capacidad no tiene acceso al IPC; se pueden habilitar orígenes remotos, con advertencia expresa. La página no aclara si los comandos propios de la app requieren permiso por defecto. | https://v2.tauri.app/reference/acl/capability/ |
| V-09 | Soporte de iOS en Tauri 2 | **Existe documentación oficial de distribución** en App Store (requiere macOS, Xcode, programa de desarrolladores y firma). No he verificado la madurez de los plugins ni el acceso a Secure Enclave/File Provider desde Tauri: sigue siendo tarea de la fase 0. | https://v2.tauri.app/distribute/app-store/ |
| V-10 | "El anuncio mDNS solo contiene el ID… no revela nombres" (9.3) como suficiente para privacidad | **Insuficiente según RFC 8882:** lo emitido por multidifusión lo obtiene cualquier atacante en el enlace; los identificadores persistentes permiten rastrear el dispositivo y a su dueño; no hay autenticación para reclamar un nombre de instancia. | https://datatracker.ietf.org/doc/rfc8882/ |
| V-11 | Marca de procedencia en Windows | **Confirmado.** Los archivos descargados de Internet se marcan con un flujo alternativo NTFS `Zone.Identifier`; de esa marca dependen la Vista protegida de Office y la comprobación de SmartScreen; los archivos sin marca se tratan como locales. | https://attack.mitre.org/techniques/T1553/005/ |
| V-12 | Cloud Files API (8.3, fase 7) | **Confirmado.** Disponible desde Windows 10 1709; solo volúmenes NTFS; los marcadores se implementan como puntos de reanálisis gestionados por el controlador `cldflt.sys`. Consecuencia para 6.5/9.7: "no seguir puntos de reanálisis" debe distinguir etiquetas. | https://learn.microsoft.com/windows/win32/cfapi/build-a-cloud-file-sync-engine |

---

## Lo que está bien resuelto

- **Autoridad única por espacio (P1, D-04).** Elimina la clase entera de problemas de reconciliación y deja un solo punto de control de permisos. Es la decisión que más seguridad aporta.
- **Los miembros proponen; nada se aplica sin pasar por la cola (P2).** Un único camino de código para validar es lo correcto.
- **Código tecleado + PAKE en vez de comparación (D-06, H-29).** La elección es la buena; lo que falta es el detalle (SEC-03).
- **Sin contraseñas ni secreto de red compartido.** Revocación por dispositivo posible por construcción.
- **Emparejar no concede acceso (9.2).** Separa confianza de autorización.
- **Nada se destruye en el camino normal (P4, D-07) y restaurar crea versión nueva.** Es la mejor defensa real contra un miembro comprometido; solo necesita la reversión masiva (SEC-14).
- **Almacén de bloques por espacio.** Evita la fuga por deduplicación entre espacios sin haberlo buscado.
- **El contenido se verifica por hash completo antes de aplicarse (INV-09) y el anfitrión trocea él mismo.** Sin envenenamiento de bloques en el diseño actual.
- **Épocas (H-17).** La idea es correcta; falta el disparador (SEC-09).
- **Honestidad sobre lo no cubierto:** ransomware en el anfitrión, H-03, H-11, D-22. Y la tabla de riesgos del nodo (5.2) es un buen punto de partida.
- **Criterios de salida comprobables**, incluida la prueba con cliente manipulado en la fase 4.
- **"No hay permisos por carpeta dentro de un espacio".** Menos superficie de error de autorización.

---

## Preguntas para los autores

1. **Formato de propuesta.** ¿Dónde viajan el nombre y la carpeta destino en `create`/`rename`/`move`? ¿Están dentro de lo firmado? (SEC-06)
2. **Canal del emparejamiento.** ¿El PAKE corre antes de TLS, dentro de TLS sin autenticar, o sustituye a TLS en esa conexión? ¿Qué protege el intercambio de claves públicas? (SEC-03)
3. **Intentos.** ¿Un fallo quema el código o hay tres intentos sobre el mismo? ¿Cuánto dura la ventana? (SEC-03)
4. **Alcance de "revocar".** ¿Se pretendía que revocar en un equipo afectara a los demás? ¿Con qué autoridad? (SEC-04)
5. **Copia de recuperación.** ¿Contiene la clave privada? Si sí, ¿se renuncia a la clave en hardware en los anfitriones? (SEC-05)
6. **Detección de restauración.** ¿Quién y cómo decide que hay que cambiar de época? (SEC-09)
7. **Ubicación real del almacén** cuando el espacio está en un volumen distinto del de la app, y si se admiten espacios en discos extraíbles o en FAT/exFAT. (SEC-22)
8. **Ubicación de la carpeta de trabajo** y vida de sus archivos. (SEC-23)
9. **Nombre de dispositivo.** ¿Lo declara el par o lo pone el usuario local? (SEC-18)
10. **Permisos al aplicar o al recibir**, y qué pasa con lo que está en cola al revocar. (SEC-12, SEC-04)
11. **Herencia de la protección** de carpeta y operaciones que cubre. (SEC-12)
12. **Quién lee la papelera y el historial anterior al alta** de un miembro; qué permiso da acceso al log. (SEC-25, SEC-35)
13. **Redes.** ¿La app debe estar activa en cualquier red a la que se conecte un portátil, o solo en la de casa? (SEC-20)
14. **Actualizaciones.** ¿Se acepta que la app contacte con Internet para actualizarse? ¿Quién custodia la clave? (SEC-29)
15. **Anfitrión hostil en P2P.** ¿Se acepta incorporarlo al modelo de amenazas (SEC-01)? Es la premisa de que "un equipo de confianza puede estar infectado" aplicada en el otro sentido.
16. **Tipos ejecutables.** ¿Hay casos de uso legítimos de compartir programas/scripts/accesos directos que impidan bloquearlos por defecto? (SEC-02)
17. **D-23 (archivo de enviados).** Sigue en Propuesto; su resolución cambia SEC-23 y SEC-24.
18. **TCP o QUIC.** 11 lo deja abierto; cambia el análisis de denegación y de datos tempranos. (SEC-10)
19. **Umbrales del freno** (D-08 "abierto"): sin valores no se puede evaluar la tasa de falsos positivos, que es lo que determina si el propietario aprende a aprobar sin mirar. (SEC-14, SEC-16)
20. **Plataformas del nodo** y si se exigirá TPM. (SEC-28)
