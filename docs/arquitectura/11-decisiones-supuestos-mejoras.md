# Atmosphere — Arquitectura · Registro de decisiones, supuestos y posibles mejoras

> Parte de [ARQUITECTURA.md](../ARQUITECTURA.md) v0.9 · secciones 13 a 15. Los identificadores (`D-xx`, `INV-xx`, `H-xx`, `S-xx`) se explican en el índice.

## 13. Registro de decisiones

| ID | Decisión | Estado |
|---|---|---|
| D-01 | El contenido vive en un único anfitrión por espacio; no se replica. | Decidido |
| D-02 | El árbol actual es legible en el disco del anfitrión; el historial va en un almacén por hash. | Decidido |
| D-03 | La identidad de un archivo es un `file_id`; el hash identifica contenidos. | Decidido |
| D-04 | El anfitrión es la única autoridad; los miembros proponen. | Decidido |
| D-05 | Sincronización de estado por `seq` y `epoch` para el catálogo; bandeja de salida para propuestas. | Decidido (mecanismo detallado: propuesto) |
| D-06 | Identidad por dispositivo con claves, ligadas al hardware donde se pueda; emparejamiento con código tecleado y PAKE; sin contraseñas (9.2). | Decidido; concretado en D-30 |
| D-07 | Borrar envía a la papelera; restaurar y revertir crean operaciones nuevas. | Decidido |
| D-08 | Protecciones: entradas protegidas, freno de cambios masivos, cuotas. | Decidido (umbrales: D-44) |
| D-09 | Modo P2P primero; nodo 24/7 visible como opción pendiente, con la arquitectura preparada. | Decidido |
| D-10 | Lenguaje y framework: Rust con Tauri 2. | Decidido (soporte real de iOS a comprobar en la fase 0) |
| D-11 | El almacén está en el mismo volumen que la raíz del espacio. | Decidido |
| D-12 | Retención: se conserva todo el historial de los archivos de texto. De los documentos, las 10 últimas versiones (D-59). | Decidido; limitado por D-59 |
| D-13 | Assets sin versionado de contenido. Ante una colisión se pregunta al subir: sustituir (el anterior va a la papelera) o conservar ambas (6.9). | Decidido |
| D-14 | Nombres restringidos a un conjunto portable entre Windows y macOS. | Decidido |
| D-15 | Bloqueo voluntario ("lo estoy editando") para binarios. | Descartado por ahora — posible mejora |
| D-16 | Datos en reposo: cifrado de disco del sistema como requisito comprobado; sin cifrado propio de la app (9.6). | Decidido |
| D-17 | El nodo 24/7 ve los archivos en claro, condicionado a las medidas de 5.2. Nodo ciego: posible mejora. | Decidido (medidas de 5.2: a validar antes de la fase 6) |
| D-18 | Uso doméstico: los dispositivos son de un núcleo familiar o de alta confianza, normalmente un solo usuario. La seguridad técnica no se relaja (9.1). | Decidido |
| D-19 | Conflicto de `put_version`: copia en conflicto junto al original. | Decidido |
| D-20 | Edición remota mediante carpeta de trabajo primero; integración con el sistema operativo después (8.3). | Decidido |
| D-21 | El almacén guarda también la versión actual, para poder versionar cambios hechos en disco. **Solo de archivos de texto** (D-58), como bloques comprimidos (D-24) y por debajo del umbral de archivo grande. | Corregido por D-58 |
| D-22 | Un asset, o un archivo por encima del umbral de archivo grande, sobrescrito o borrado directamente en el disco del anfitrión no es recuperable desde Atmosphere. | Decidido |
| D-24 | Las versiones se guardan como bloques deduplicados y comprimidos, no como archivos completos (6.1.1). | Decidido (parámetros de troceado: fase 0) |
| D-23 | Cada miembro conserva una copia local del contenido de los cambios que hace en otros equipos; reposición manual tras un retroceso del anfitrión (8.4). | Decidido |
| D-25 | Descarga independiente: copia suelta de una carpeta remota, sin versionado ni vínculo con el original (8.5). | Decidido |
| D-26 | Análisis al compartir una carpeta: inventario, archivos sensibles, enlaces, nombres, ubicación y antivirus del sistema en Windows (6.11). | Decidido |
| D-27 | Validación de todo lo recibido en ambos sentidos, también en el miembro (INV-05, 9.7). | Decidido |
| D-28 | Sin bloqueo ni marca de ejecutables recibidos de otro equipo. | Descartado por ahora — posible mejora |
| D-29 | Propuestas firmadas con su destino; registro bilateral con justificantes y puntos de control firmados (7.3, 9.5). | Decidido |
| D-30 | Autenticación: tres claves por equipo (identidad, administración con presencia, operación), CPace atado a TLS, P-256 (9.2). | Decidido (librerías y soporte de hardware: fase 0) |
| D-31 | Equipo reinstalado: identidad nueva, sustitución desde otro equipo y readopción de espacios; sin exportar claves (9.2). | Decidido |
| D-32 | Revocación local con aviso firmado propagado que suspende hasta confirmar (9.2). | Decidido |
| D-33 | Datos del espacio en `<volumen>\.atmosphere\`; no se comparte la raíz de un volumen; bloques en paquetes; zona de archivos enteros (6.1). | Decidido |
| D-34 | Reglas por espacio (versionar, sin historial, excluir) y plantilla ofrecida para carpetas de código (6.5). | Decidido |
| D-35 | Sistemas de archivos de un espacio: solo NTFS y APFS (ext4 en el nodo). | Decidido (confirmado por los autores) |
| D-36 | Autoguardado: de los cambios en disco en 10 minutos solo se conserva la última versión; desactivable (6.5). | Decidido (confirmado por los autores) |
| D-37 | La app solo anuncia y escucha en redes marcadas como casa; mDNS sin identidad visible (9.3). | Decidido (confirmado por los autores) |
| D-38 | Única conexión a Internet: actualizaciones firmadas (9.9). | Decidido |
| D-39 | INV-08 se cumple montando la puesta al día aparte y publicándola de una vez (7.2). | Decidido |
| D-40 | Historia de entradas (`entry_revs`) en el esquema desde la fase 1 (6.8). | Decidido |
| D-41 | Freno con origen disco: congela el espacio hacia los miembros hasta que el propietario decide (6.5). | Decidido |
| D-42 | Protocolo: TLS 1.3 sobre TCP con flujos multiplexados; mensajes en CBOR, determinista para lo firmado (7.6). | Decidido |
| D-43 | Los archivos grandes se transfieren sin límite práctico (probado hasta 100 GB), con avisos de tamaño, tiempo y protección (6.12). | Decidido |
| D-44 | Umbral del freno: más de 100 entradas borradas o modificadas en 5 minutos; el número es un ajuste modificable de la app (6.7). | Decidido |
| D-45 | Interfaz inicial tipo explorador de archivos, con menús arriba y panel a la derecha (INTERFAZ.md). | Decidido |
| D-46 | El desarrollo se organiza en historias de usuario comprobables desde la interfaz, con un tablero de avance (backlog/). | Decidido |
| D-47 | En la interfaz, un espacio se llama "carpeta compartida"; "espacio" queda como término de diseño y de código (sección 2). | Decidido |
| D-48 | La app sigue en segundo plano al cerrar la ventana y arranca con el equipo; avisa a los 5 minutos de inactividad y se cierra a los 20, modificable (6.13). | Decidido |
| D-49 | Búsqueda por nombre, en la fase 1 (6.14). | Decidido |
| D-50 | Deshacer las acciones hechas desde la app (6.15). | Decidido |
| D-51 | Abrir no crea copias permanentes; los assets son no editables; las copias de trabajo son temporales (6.16, 8.3). | Decidido |
| D-52 | Durante el emparejamiento, el equipo se anuncia sin identidad y muestra su dirección; el código se teclea a mano (9.2). | Decidido |
| D-53 | Si el registro de otro equipo no cuadra: solo lectura, mostrar la diferencia y elegir seguir confiando o no (7.2). | Decidido |
| D-54 | Una regla nueva saca de la lista lo que ya existía, conservando su historial (6.5). | Decidido |
| D-55 | Devolver una carpeta entera a una fecha: fase 5 (6.8). | Decidido |
| D-58 | La copia anticipada es solo para texto. Los documentos (binarios) no se duplican: tienen versión cuando el cambio pasa por la app y, frente a cambios en disco, se prueba un enlace duro (6.1, 6.5). | Decidido (enlace duro: a prueba en el set D) |
| D-59 | De cada documento (binario) se conservan las 10 últimas versiones, número modificable por carpeta; el texto conserva todas (6.1). | Decidido |
| D-60 | En Windows, la clave de administración es RSA-2048 con Windows Hello (PKCS #1 v1.5, SHA-256), porque Windows Hello no admite P-256 (TT-0.06). Solo la verifica el propio equipo; SEC-21 sigue para todo lo que verifican otros. En macOS, P-256 con Touch ID (9.2). | Decidido |

---

## 14. Supuestos

| ID | Supuesto | Si es falso |
|---|---|---|
| S-01 | Cada espacio tiene un único anfitrión y no se quiere que dos equipos alojen el mismo espacio a la vez. | Volvería la replicación y con ella los vectores de versión. |
| S-02 | Los archivos del anfitrión se pueden modificar directamente desde su sistema, fuera de la app. **Confirmado por ahora.** | Sin reconciliador el diseño se simplifica, pero el árbol tendría que ser de solo lectura. |
| S-03 | La red es una LAN doméstica o de oficina pequeña: pocos dispositivos, pocos espacios. | Con decenas de miembros habría que revisar el empuje de cambios y los límites. |
| S-04 | Sustituido por la tabla de límites y objetivos de rendimiento de FASES-DESARROLLO.md, que se confirma en la fase 0. | — |
| S-07 | Las ráfagas de hasta 200 000 cambios en disco en un minuto (descomprimir, `git checkout`, compilar) se absorben sin pérdida y sin bloquear la interfaz más de 1 s. | Habría que limitar el tamaño de los espacios con código. |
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
| **Política de retención para texto** (`D-12`) | Limitar el crecimiento del historial de texto. | Los documentos ya tienen límite (D-59); el texto ocupa poco por versión y se conserva todo. |
| **Trocear Office por dentro** | Que las versiones de `.docx` y `.xlsx` también ocupen solo lo que cambia, descomprimiéndolos antes de trocearlos. | Hay que reconstruir el archivo idéntico byte a byte, y eso es delicado. Solo si se versionan muchos documentos de Office grandes. |
| **Marca de procedencia y bloqueo de ejecutables** (`D-28`) | Que un ejecutable o documento con macros llegado de otro equipo se abra con las advertencias del sistema (SmartScreen, Gatekeeper). | En este uso casi no hay ejecutables y solo pueden llegar desde un equipo emparejado. |
| **Miniaturas generadas por el anfitrión** | Ver fotos de otro equipo sin descargarlas enteras. | Comodidad, no núcleo. |
