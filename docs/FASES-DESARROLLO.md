# Atmosphere — Fases de desarrollo

| | |
|---|---|
| **Estado** | Borrador v0.5 — pendiente de revisión |
| **Fecha** | 2026-11-14 |
| **Documento hermano** | [ARQUITECTURA.md](ARQUITECTURA.md) |

Los identificadores `D-xx`, `INV-xx`, `H-xx` y `S-xx` remiten al documento de arquitectura.

**Reglas del plan:**

- Una fase no empieza hasta que la anterior cumple **todos** sus criterios de salida.
- Cada criterio de salida es comprobable: un test automático o una prueba manual descrita.
- Lo que una fase deja fuera está escrito, para que no se cuele.
- No hay fechas: el plan ordena y delimita, no estima.

## Resumen

| Fase | Nombre | Plataformas | Resultado |
|---|---|---|---|
| 0 | Cimientos | — | Decisiones cerradas y riesgos técnicos comprobados |
| 1 | Motor local | Windows | App sin conexión que versiona carpetas propias |
| 2 | Identidad y enlace | Windows, macOS | Dos equipos emparejados con canal seguro |
| 3 | Acceso remoto de lectura | Windows, macOS | Explorar y descargar espacios de otro equipo |
| 4 | Escritura remota | Windows, macOS | Modificar y borrar a distancia, con pendientes, conflictos y protecciones |
| 5 | Endurecimiento | Windows, macOS | Recuperación, límites, pruebas de fallo, verificación de logs |
| 6 | Nodo 24/7 | + Linux sin interfaz | **Pendiente** — espejo, buzón, traspaso de anfitrión |
| 7 | iPhone e integración con el sistema | + iOS | **Pendiente** — cliente móvil, archivos bajo demanda nativos, acceso por VPN |

```
0 ──► 1 ──► 2 ──► 3 ──► 4 ──► 5 ──┬──► 6
                                   └──► 7      (6 y 7 son independientes entre sí)
```

---

## Fase 0 — Cimientos

**Objetivo:** empezar a programar sin decisiones estructurales abiertas y sin sorpresas de plataforma.

**Trabajo:**

1. Revisar ARQUITECTURA.md y cerrar lo que queda: `D-23` (copia local de cambios propios), el valor del umbral de archivo grande (`D-21`) y, con las pruebas de concepto de abajo, el algoritmo de firma y la librería PAKE (`D-06`). El resto de decisiones estructurales ya está cerrado. Confirmar o corregir los supuestos `S-01` a `S-06`.
2. Pruebas de concepto, desechables, sobre los riesgos de plataforma:
   - Sustitución atómica de un archivo en Windows, incluido el caso de archivo abierto por otro programa (`H-14`).
   - Vigilancia de una carpeta con miles de cambios seguidos: ¿se pierden avisos? (`H-25`)
   - Hash en streaming de un archivo de varios GB: tiempo y memoria.
   - Almacén por bloques (`D-24`): medir con archivos reales (código, texto, `.docx`, `.xlsx`, PDF, PSD) cuánto ocupa cada versión nueva, y fijar el tamaño de bloque. Confirmar con datos el ahorro bajo en formatos comprimidos.
   - Claves ligadas al hardware: qué algoritmos admite el TPM de los equipos Windows y el Secure Enclave de los Mac, y cómo se usan desde Rust. Alternativa con el almacén seguro del sistema.
   - Librería PAKE (SPAKE2 o CPace) para Rust: mantenida, auditada y utilizable en iOS.
   - Compilar un "hola mundo" del framework elegido para Windows y macOS, y comprobar el estado real de su soporte de iOS.
3. Montar el repositorio: estructura de módulos (arquitectura, sección 11), formato, linter, tests e integración continua para Windows.
4. Definir el formato del registro de decisiones (un archivo corto por decisión en `docs/decisiones/`).

**Fuera de alcance:** cualquier funcionalidad de usuario.

**Criterios de salida:**

- [ ] Ninguna de las decisiones listadas sigue en estado Abierto o Propuesto.
- [ ] Cada prueba de concepto tiene un resultado escrito: funciona, funciona con esta limitación, o no funciona y esta es la alternativa.
- [ ] La integración continua compila y pasa un test vacío en Windows.
- [ ] ARQUITECTURA.md actualizado a v0.2 con lo decidido.

---

## Fase 1 — Motor local (Windows, sin conexión)

**Objetivo:** una aplicación de Windows que versiona carpetas del propio equipo. Es el motor del anfitrión completo, sin red.

**Clave de diseño:** aunque solo haya un dispositivo, todo cambio pasa por la cola de operaciones y lleva `device_id`, `op_id`, `seq` y `epoch` (principio P2). Así la red se añade después sin migrar datos ni reescribir el motor.

**Alcance:**

1. **Espacios**: crear un espacio sobre una carpeta existente, listarlos, quitarlos. Rechazar espacios anidados (INV-12) y comprobar que el almacén queda en el mismo volumen.
2. **Indexación inicial** de una carpeta ya poblada: catálogo, hashes y versión 1 de cada archivo, con progreso y reanudable si se interrumpe.
3. **Categorías** por contenido real: texto, binario, asset (arquitectura 6.3).
4. **Cola de operaciones** con un único escritor y diario de intenciones (6.4).
5. **Almacén por bloques** deduplicados y comprimidos (`D-24`), que guarda también la versión actual de texto y binarios por debajo del umbral (`D-21`).
6. **Reconciliador**: vigilancia, escaneo periódico, ventana de estabilidad, guardados seguros de editores, detección de renombrados, exclusiones (6.5).
7. **Historial y diferencias**: lista de versiones de un archivo, diff de texto lado a lado, comparación de metadatos para binarios.
8. **Restaurar** una versión anterior y **viaje en el tiempo**: ver el espacio en una revisión pasada y comparar dos revisiones (6.8).
9. **Papelera**: borrar, ver, restaurar (6.6).
9b. **Assets**: al añadir uno desde la app, pregunta de sustituir, conservar ambas u omitir, con "aplicar a todos" (6.9).
10. **Entradas protegidas** y **freno de cambios masivos** para el origen `disco`, en modo aviso (6.7).
11. **Log del espacio** encadenado por hash y firmado, con la identidad del dispositivo ya generada (9.5).
12. **Interfaz**: explorador de espacios, historial, visor de diferencias, papelera, registro de actividad y espacio ocupado por cada espacio (`H-22`).
13. **Pantalla inicial de modo**: "P2P" y "Con nodo 24/7", esta última visible y marcada como pendiente (`D-09`). En esta fase no cambia el comportamiento.

**Fuera de alcance:** red, emparejamiento, miembros, permisos, macOS, purga, cifrado desde la app.

**Criterios de salida:**

- [ ] Modificar un archivo de texto diez veces desde su editor crea diez versiones, y cada una se recupera con el hash correcto.
- [ ] Guardar sin cambios no crea versión.
- [ ] Veinte versiones de un archivo de texto de 100 MB con cambios pequeños ocupan en el almacén poco más que una sola.
- [ ] Dañar un bloque del almacén se detecta al reconstruir, y solo afecta a las versiones que lo usan.
- [ ] Un archivo de texto sobrescrito desde otro programa, con la app cerrada, conserva su versión anterior recuperable al volver a abrirla (`H-27`).
- [ ] Añadir desde la app una foto distinta con un nombre ya usado pregunta; "sustituir" deja la anterior en la papelera y "conservar ambas" deja las dos.
- [ ] Añadir una foto cuyo contenido ya existe con otro nombre lo detecta y pregunta.
- [ ] Un documento por encima del umbral de archivo grande no se duplica en el almacén, y sigue creando versiones al cambiarlo desde la app.
- [ ] Sobrescribir un asset desde el Explorador queda registrado en la actividad como sustitución no recuperable.
- [ ] Renombrar y mover desde el Explorador conserva el historial (mismo `file_id`).
- [ ] Borrar desde el Explorador envía a la papelera, y restaurar devuelve el archivo idéntico.
- [ ] **Prueba de apagado:** matar el proceso en cada paso de una operación, en bucle automatizado; al arrancar, disco y catálogo coinciden siempre (`H-15`).
- [ ] **Prueba de coherencia:** tras 10 000 operaciones aleatorias (crear, modificar, renombrar, mover, borrar, restaurar), un escaneo completo confirma que cada entrada del catálogo coincide con el disco y que cada versión es recuperable.
- [ ] Sustituir un archivo abierto en otro programa no pierde datos y muestra el estado "en uso".
- [ ] Indexar una carpeta de 50 000 archivos y 20 GB termina, y se puede interrumpir y reanudar.
- [ ] El visor muestra correctamente diferencias en UTF-8, UTF-16 y con finales de línea mezclados.
- [ ] La verificación del log detecta una entrada alterada a mano.
- [ ] Borrar el 50 % de un espacio desde el Explorador dispara el freno.

**Riesgos:** comportamiento de los editores al guardar; rendimiento del hash en la indexación inicial; archivos bloqueados.

---

## Fase 2 — Identidad y enlace (Windows y macOS)

**Objetivo:** dos equipos se reconocen de forma segura. Todavía no comparten nada.

**Alcance:**

1. **Portar el motor de la fase 1 a macOS**: rutas, vigilancia de carpetas, almacén de claves (Keychain), normalización Unicode de nombres.
2. **Descubrimiento** por mDNS y conexión manual por dirección (`H-16`).
3. **Emparejamiento** con código de un solo uso tecleado e intercambio PAKE; ventana de emparejamiento, caducidad e intentos limitados (9.2).
3b. **Claves ligadas al hardware** donde exista, y **desbloqueo local** para emparejar, revocar y cambiar permisos.
4. **Transporte**: TLS 1.3 mutuo con claves fijadas (9.3).
5. **Negociación** de versión de protocolo y capacidades, incluidos los roles soportados (`H-26`).
6. **Gestión de dispositivos**: lista, nombre, estado de conexión, revocación.
7. **Diagnóstico de red**: por qué no veo al otro equipo (cortafuegos, perfil de red, mDNS bloqueado).
8. **Log del dispositivo** (9.5).

**Fuera de alcance:** compartir espacios, catálogos remotos, transferencias.

**Criterios de salida:**

- [ ] Todos los criterios de la fase 1 pasan también en macOS.
- [ ] Un Windows y un Mac se emparejan en ambos sentidos y se reconectan solos tras reiniciar.
- [ ] Un dispositivo no emparejado no pasa del saludo TLS (INV-06), comprobado con un cliente de prueba.
- [ ] Un intermediario simulado que no conoce el código no consigue emparejarse, y el intento aborta el emparejamiento.
- [ ] Tres códigos erróneos cierran la ventana de emparejamiento; un código caducado o ya usado se rechaza.
- [ ] Fuera de la ventana de emparejamiento, un equipo no responde a peticiones de emparejamiento.
- [ ] El código no aparece en una captura del tráfico.
- [ ] Emparejar, revocar y cambiar permisos piden el desbloqueo local.
- [ ] Tras revocar, la conexión se corta al momento y no se restablece.
- [ ] Dos versiones de protocolo incompatibles se rechazan con un mensaje comprensible.
- [ ] Una captura de tráfico no muestra nombres de archivos ni de espacios en claro.

**Riesgos:** cortafuegos de Windows y permisos de red local de macOS; diferencias de sistema de archivos entre plataformas.

---

## Fase 3 — Acceso remoto de lectura

**Objetivo:** un miembro explora y descarga espacios de otro equipo. Aquí se implementa la sincronización de estado.

**Alcance:**

1. **Compartir un espacio** con un dispositivo emparejado y asignarle permisos `ver` y `leer` (9.4).
2. **Sincronización del catálogo** por `seq` y `epoch`: saludo, lotes, confirmación, resincronización completa y empuje en vivo (7.2).
3. **Explorador de espacios remotos** en el miembro, con el estado de cada entrada.
4. **Descarga bajo demanda** por bloques, verificada y reanudable (7.5).
5. **Caché** con tamaño máximo, desalojo y **fijado sin conexión** (8.2).
6. **Historial remoto**: ver versiones y diferencias de un archivo alojado en otro equipo.
7. **Indicador de pendientes** en el anfitrión: qué miembros van por detrás y cuánto.
8. **Registro de descargas** en el log del espacio.
9. **Simulador de red** para tests: varios dispositivos en memoria, con cortes, retrasos y reinicios controlados.

**Fuera de alcance:** cualquier cambio iniciado desde un miembro.

**Criterios de salida:**

- [ ] Un miembro apagado durante 1 000 cambios se pone al día al conectar y su réplica coincide con el catálogo del anfitrión.
- [ ] Cortar la conexión en cualquier punto de la sincronización nunca deja la réplica en un estado que el anfitrión no haya tenido (INV-08), comprobado en el simulador con cortes aleatorios.
- [ ] Recibir el mismo lote dos veces no cambia la réplica.
- [ ] Restaurar el catálogo del anfitrión desde una copia antigua provoca resincronización completa en los miembros, sin cambios perdidos (`H-17`).
- [ ] Una descarga interrumpida se reanuda desde donde quedó, y un bloque alterado se detecta y se rechaza (INV-09).
- [ ] Un archivo que cambia en el anfitrión durante su descarga acaba descargado en su versión nueva, nunca en una mezcla.
- [ ] Un dispositivo sin permiso sobre un espacio no recibe ni su existencia.
- [ ] Con el anfitrión apagado, los archivos fijados se abren y los no descargados muestran "no disponible".
- [ ] El caso de tres equipos funciona: un espacio visible solo para PC2 y otro visible para PC2 y PC3.

**Riesgos:** tamaño de la réplica con catálogos grandes; gestión del espacio de la caché.

---

## Fase 4 — Escritura remota

**Objetivo:** los miembros modifican, organizan y borran a distancia, con el anfitrión conectado o no.

**Alcance:**

1. Permisos `escribir`, `organizar`, `borrar` y `restaurar`.
2. **Bandeja de salida** con todos sus estados, dependencias entre propuestas y reintentos (7.3).
3. **Subida** de contenido al área de preparación del anfitrión, verificada.
4. **Aplicación de propuestas** en la cola del anfitrión, con idempotencia por `op_id` (INV-07).
5. **Conflictos** según la tabla de 7.4: copia en conflicto, comparación a tres bandas para texto.
6. **Carpeta de trabajo**: abrir un archivo remoto, editarlo con su programa y generar la propuesta al guardar (8.3).
7. **Protecciones para miembros**: entradas protegidas con bandeja de aprobaciones, freno de cambios masivos con cuarentena, cuotas y límite de ritmo (6.7).
7b. **Archivo de enviados** en el miembro, si `D-23` se confirma (8.4).
8. **Interfaz de pendientes** en el miembro: qué no se ha entregado, qué espera aprobación, qué está en conflicto, qué se rechazó y por qué.

**Fuera de alcance:** fusión automática de contenido; integración con el explorador de archivos del sistema.

**Criterios de salida:**

- [ ] Un miembro sube una foto que colisiona, con el anfitrión apagado: su respuesta se aplica al entregarse, y si el anfitrión cambió entretanto se conservan ambas.
- [ ] Un miembro modifica, renombra y borra con el anfitrión apagado; al encenderlo todo se aplica en orden y la bandeja queda vacía.
- [ ] Perder la confirmación de una propuesta y reenviarla no la aplica dos veces.
- [ ] Dos miembros modifican el mismo archivo sin conexión: se conservan ambos contenidos y ambos autores reciben aviso.
- [ ] Borrar un archivo que otro modificó entretanto no lo borra.
- [ ] Un miembro sin el permiso necesario es rechazado **por el anfitrión**, aunque su interfaz esté manipulada (cliente de prueba que envía propuestas sin permiso).
- [ ] Propuestas con rutas maliciosas (`..`, absolutas, nombres reservados, enlaces simbólicos) se rechazan sin tocar el disco (INV-05), con una batería de casos automatizada.
- [ ] Un borrado sobre una entrada protegida queda en espera y solo se aplica tras aprobarlo en el anfitrión.
- [ ] Un miembro que modifica cientos de archivos en un minuto queda en cuarentena, y las versiones anteriores siguen intactas.
- [ ] Superar la cuota o llenar el disco rechaza la propuesta sin perder el cambio en el miembro (`H-21`).
- [ ] **Prueba de simulación:** miles de secuencias aleatorias con varios miembros, cortes y reinicios terminan siempre con todos los invariantes cumplidos y sin contenido perdido (INV-04).

**Riesgos:** es la fase con más casos límite; la simulación es lo que da confianza y debe existir desde el principio de la fase.

---

## Fase 5 — Endurecimiento

**Objetivo:** que se pueda confiar en ello a diario.

**Alcance:**

1. **Copia de recuperación**: exportar e importar identidad del dispositivo y catálogos (`H-23`).
2. **Guía y comprobación de copias de seguridad externas** de espacios y almacenes (`H-03`).
3. **Verificación de integridad** periódica: recalcular hashes del almacén y del árbol, y avisar de corrupción.
4. **Herramienta de verificación de logs** accesible desde la interfaz.
5. **Comprobación del cifrado de disco** del sistema con aviso visible si falta, y permisos restringidos de la carpeta de datos de la app (9.6, `D-16`).
6. **Pruebas de fallo**: disco lleno, permisos denegados, base de datos dañada, reloj del sistema cambiado, cortes de red en cada mensaje del protocolo.
7. **Revisión de seguridad** del protocolo y del manejo de entradas no confiables; pruebas con entradas aleatorias sobre el analizador de mensajes.
8. **Rendimiento** con espacios grandes (`S-04`) y transferencia de solo los bloques modificados si las medidas lo justifican.
9. **Migraciones** de esquema y de protocolo probadas entre versiones.
10. **Instaladores** firmados para Windows y macOS, y actualización de la app.

**Criterios de salida:**

- [ ] Un equipo reinstalado recupera su identidad y sus espacios desde la copia de recuperación, y sus miembros lo reconocen.
- [ ] Un bit alterado en un objeto del almacén se detecta en la verificación.
- [ ] Ninguna prueba de fallo produce pérdida de contenido ni un estado del que no se salga solo.
- [ ] Las pruebas con entradas aleatorias no encuentran caídas tras un tiempo de ejecución acordado.
- [ ] Actualizar desde la versión de la fase 4 conserva todos los datos.
- [ ] Uso real durante varias semanas en los equipos propios sin incidencias de datos.

---

## Fase 6 — Nodo 24/7 — PENDIENTE

**Objetivo:** disponibilidad y redundancia con un equipo siempre encendido.

**Requisitos previos:** fase 5 completa y las medidas de la sección 5.2 de la arquitectura revisadas y aceptadas, incluida la forma de desbloquear el disco del nodo.

**Alcance previsto, por orden de complejidad:**

1. **Ejecución sin interfaz** y administración remota desde un dispositivo emparejado.
2. **Nodo como anfitrión**: no requiere cambios de protocolo.
3. **Traspaso de anfitrión** de un PC al nodo, con cambio de época (arquitectura 5.1).
4. **Rol de buzón**: transportar propuestas firmadas hacia un anfitrión apagado.
5. **Rol de espejo**: copia completa de un espacio ajeno, lecturas con el anfitrión apagado y reglas de qué pasa si el anfitrión desaparece para siempre.
6. **Medidas de seguridad del nodo** (arquitectura 5.2): asignación de espacios al nodo, permiso de administración, informe de estado y alertas en los demás equipos, y testigo de `seq` y hash de log en los miembros.
7. Activar la opción "Con nodo 24/7" de la pantalla inicial.

**Por definir antes de empezar:** el desbloqueo del disco del nodo, cómo se promociona un espejo a anfitrión, y qué plataformas de nodo se soportan.

---

## Fase 7 — iPhone e integración con el sistema — PENDIENTE

**Objetivo:** usarlo desde el móvil y desde el explorador de archivos de cada sistema.

**Alcance previsto:**

1. **Cliente iOS** como miembro: catálogo, descarga, fijado, subida de fotos y documentos, pendientes entregados al abrir la app (`H-24`).
2. **Integración con la app Archivos** de iOS y con Finder mediante File Provider.
3. **Archivos bajo demanda en Windows** mediante Cloud Files API: los espacios como una unidad con marcadores que se descargan al abrir.
4. **Acceso desde fuera de casa** a través de una VPN propia, sin abrir puertos.

**Por definir antes de empezar:** viabilidad del framework elegido en iOS (se comprueba en la fase 0) y si hace falta interfaz nativa.

---

## Historial del documento

| Versión | Fecha | Cambios |
|---|---|---|
| 0.1 | 2026-11-14 | Primera versión. |
| 0.2 | 2026-11-14 | Decisiones D-10, D-13 y D-18 cerradas. Añadidos el almacén con versión actual (D-21), el diálogo de assets y sus criterios de salida. |
| 0.3 | 2026-11-14 | Retirado el bloqueo voluntario (D-15). Cifrado en reposo según D-16. Fase 6 condicionada a las medidas de seguridad del nodo (arquitectura 5.2). |
| 0.4 | 2026-11-14 | Emparejamiento con código tecleado y PAKE, claves ligadas al hardware y desbloqueo local, con sus pruebas de concepto y criterios. Umbral de archivo grande. Archivo de enviados condicionado a D-23. |
| 0.5 | 2026-11-14 | Almacén por bloques (D-24): prueba de concepto, alcance y criterios de salida. |
