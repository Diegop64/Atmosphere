# Atmosphere — Fases de desarrollo

| | |
|---|---|
| **Estado** | v0.11 |
| **Fecha** | 2026-11-28 |
| **Documento hermano** | [ARQUITECTURA.md](ARQUITECTURA.md) |

Los identificadores `D-xx`, `INV-xx`, `H-xx` y `S-xx` remiten al documento de arquitectura.

**Este documento da la visión por fases. El trabajo del día a día está en el [backlog](backlog/README.md):** 124 historias pequeñas con su comprobación, y un [tablero](backlog/TABLERO.md) con el porcentaje de avance. Si una fase y sus historias discrepan en el detalle, valen las historias.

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

## Límites y objetivos de rendimiento

Sustituyen al supuesto S-04. Proceden de la revisión de escalabilidad (ESC-24). **Desde el set I de la fase 0 (TT-0.11) ninguna cifra es una estimación:** cada una está **medida** en la fase 0, **fijada** como parámetro (con la medida que la justifica) o es un **objetivo** que solo se puede comprobar con el código de una fase posterior; en ese caso se da el dato de la fase 0 que lo respalda, si lo hay. La columna "Dato de la fase 0" dice cuál es cada caso y de dónde sale (`pruebas/TT-0.nn.md`). Cada objetivo es un criterio de salida de la fase indicada, aunque no se repita en la lista de esa fase.

**Equipos de referencia** (para que los objetivos sean comprobables):

| Nombre | Configuración |
|---|---|
| **Escritorio de referencia (SSD)** | x86-64 de 4 núcleos o más (2020 o posterior), 16 GB de RAM, SSD SATA (~500 MB/s), Windows 11 con el antivirus del sistema activo; equivalente en un Mac con Apple Silicon |
| **Escritorio de referencia (HDD)** | El anterior con el espacio en un disco mecánico de 7 200 rpm |
| **Red de referencia** | Gigabit cableado; y Wi-Fi 5 GHz con ≥ 30 MB/s útiles |
| **Nodo de referencia** | ARM64 de 4 núcleos, 4 GB de RAM, datos en SSD o HDD por USB 3 (ESC-22) |

Las medidas de la fase 0 se tomaron en el PC de pruebas (Windows 11, Defender activo, disco `F:` y disco mecánico `E:`) y en un Mac M1; las de TT-0.11 son del PC de pruebas (2026-11-28, `F:`, Defender activo).

### Límites soportados

"Soportado" significa probado en la fase indicada; por encima, la app avisa y no garantiza los objetivos.

| Magnitud | Límite soportado | Objetivo de diseño (uso cómodo) | Dato de la fase 0 | Origen | Se prueba en |
|---|---|---|---|---|---|
| Entradas activas por espacio | 1 000 000 | 100 000 | Objetivo. Con 100 000 entradas y 500 000 cambios, listar una carpeta en cualquier revisión tarda 3,2 ms (p95, TT-0.11) | ESC-12, ESC-13 | Fase 5 |
| Filas históricas por espacio (versiones + lápidas + historia de entradas) | 5 000 000 | — | Objetivo. Cada cambio ocupa 625 bytes en `space.sqlite` (TT-0.11): en el límite, la base ronda los **4,1 GB** | ESC-06, ESC-24 | Fase 5 |
| Tamaño de un archivo | 100 GB | — | Objetivo. El troceo y la huella van en streaming, con memoria constante (TT-0.05) | ESC-16, D-43 | Fase 1 (local), fase 4 (subida) |
| Umbral de archivo grande | **50 MB** (configurable por espacio) | — | **Fijado.** Con `D-58` solo decide la copia anticipada del texto y qué bloques se usan. Un texto de 50 MB con bloques de 16 KB son ~3 200 bloques y ~190 KB de índice (TT-0.05: 1,2 %) | D-21, D-58 | Fase 0 (hecho) |
| Umbral de texto | **5 MB** | — | **Fijado.** Por encima, un texto se trata como binario (sin diferencias línea a línea). Ninguna medida pide moverlo | 6.3 | Fase 0 (hecho) |
| Espacios por anfitrión | 32 | ≤ 10 | Objetivo | ESC-20 | Fase 5 |
| Espacios remotos por miembro | 32 | ≤ 10 | Objetivo | ESC-12 | Fase 5 |
| Miembros por espacio | 8 | ≤ 4 | Objetivo | S-03, ESC-14 | Fase 4 |
| Dispositivos emparejados por dispositivo | 16 | — | Objetivo. El anuncio mDNS reparte sus etiquetas para que quepan (RP-28) | S-03 | Fase 2 |
| Réplica completa en iPhone | 100 000 entradas (por encima, catálogo perezoso) | — | Objetivo (fase 7, `D-62`) | ESC-21 | Fase 7 |
| Ráfaga de cambios en disco | **200 000 cambios seguidos, sin pérdida** | — | **Medido** (TT-0.04): 200 000 cambios en ~100 s, 0 avisos perdidos con búfer de 64 KB y de 1 MB. Un solo programa no pasa de ~2 000 cambios/s en el PC de pruebas, así que "en 1 minuto" no se puede generar (S-07 corregido) | ESC-24 (S-07) | Fase 1 |
| Ritmo sostenido aplicado por el escritor | 100 operaciones/s en SSD | — | Objetivo. La fase corta del catálogo cuesta 0,2 ms por operación (p95) en lotes de 500 (TT-0.11); lo que pesa es confirmar cada lote en disco (ver "Fase corta del escritor") | ESC-13 | Fase 3 |
| Ruta relativa al espacio | 200 caracteres UTF-16; componente 255 (como mucho 255 bytes UTF-8 y 255 UTF-16) | — | **Medido** (set J de la fase 1, `D-84`): `platform/tests/limite_de_nombres.rs` crea los nombres más largos que se dan por válidos y no puede crear uno de 256 en NTFS (PC) ni en APFS (Mac). La ruta de 200 la comprueba la app antes de renombrar o mover | DUD-41 | Fase 1 |
| Propuestas en la bandeja de un miembro | 10 000 por espacio; aviso con más de 5 GB de contenido pendiente | — | Objetivo | DUD-33 | Fase 4 |
| Bloques (bajo el umbral) | **Mín. 4 KB / media 16 KB / máx. 64 KB** | — | **Medido y fijado** (TT-0.05): las versiones ocupan entre la mitad y la cuarta parte que con 64 KB, a la misma velocidad (también en disco mecánico); índice del 1,2 % del contenido. TT-0.11: 19 versiones de un archivo de 40 MB, 2,7 MB (3,7 MB con 64 KB) | ESC-04 | Fase 0 (hecho) |
| Bloques (sobre el umbral) y lista de hashes de contenido no troceado | Media 1 MiB | — | **Fijado sin medida propia.** Con `D-58` por encima del umbral no hay copia anticipada; solo se trocean así las versiones de documentos grandes que pasan por la app y las listas de hashes de las transferencias. Se comprueba en la fase 1 (HU del almacén) | ESC-04, ESC-17 | Fase 1 |
| Paquetes del almacén | **128 MB** | — | **Medido y fijado** (TT-0.05): +7 % de espacio frente a +78-113 % con un archivo por bloque; con Defender, 5,5 veces más rápidos al escribir y sin coste al recorrer o borrar | ESC-04 | Fase 0 (hecho) |
| Compresión | **zstd nivel 3**; sin comprimir si no ahorra un 5 % | — | **Medido y fijado** (TT-0.05): el nivel 1 deja el almacén un 17 % mayor sin ganar velocidad | ESC-04 | Fase 0 (hecho) |
| Caducidad de `staging` sin actividad | 7 días | — | Objetivo | ESC-17 | Fase 4 |
| Transferencias simultáneas por miembro | 2-4 flujos; < 64 MB de búfer por transferencia | — | Objetivo. Los flujos se reparten el caudal por igual (TT-0.08); el control va en su propia conexión (`D-61`) | ESC-17 | Fase 3 |
| Sistemas de archivos de un espacio | NTFS, APFS (ext4 en el nodo); no exFAT, FAT32 ni red | — | Objetivo. La sustitución atómica está probada en NTFS (TT-0.03) | ESC-20, D-35 | Fase 1 |
| Reserva de espacio libre | máx(5 % del volumen, 10 GB) | — | Objetivo | ESC-15, DUD-32 | Fase 1 |

**Parámetros de comportamiento fijados en la fase 0:** ventana de autoguardado **10 minutos** (`D-36`; ninguna medida la mueve: un texto con un cambio pequeño cuesta 0,0-0,5 % por versión, pero un archivo pequeño es otra copia comprimida del 20-45 %, TT-0.05, y eso es lo que acota); freno **más de 100 entradas borradas o modificadas en 5 minutos** (`D-44`; descomprimir 50 000 archivos no lo dispara, porque solo cuenta borrados y modificaciones, TT-0.11); ventana de estabilidad **2 s** y espera máxima **5 min** (ARQ 6.5; la tormenta de TT-0.11 se mide con ellas); conservación de **10 versiones** por documento (`D-59`).

### Objetivos de rendimiento

Cada uno es un criterio de salida en la fase indicada, medido en el equipo de referencia correspondiente.

| Objetivo | Valor | Dato de la fase 0 | Origen | Criterio de salida en |
|---|---|---|---|---|
| Tormenta: 50 000 archivos (1 GB) descomprimidos en un espacio | Catálogo al día < 3 min tras terminar la extracción (SSD); operación de interfaz durante la tormenta < 1 s (p95) | **Medido** (TT-0.11), con lotes de 500 y la vigilancia de TT-0.04 (151 000 avisos, 0 desbordamientos). Catálogo al día **29 s** tras la extracción (76 s para 1 GB); guardando además la copia anticipada de todo, **105 s**. Listar una carpeta: **p95 3,8-5,2 ms**, pero **con pausas aisladas de hasta 4,6 s**. Catálogo y disco coinciden exactamente | ESC-01, ESC-03 | Fase 1 |
| Fase corta del escritor | < 50 ms por operación (p95) | **Medido** (TT-0.11): **p95 0,2 ms por operación** (máx. 88 ms). Pero la transacción entera de un lote tarda p95 0,3-1,3 s y como mucho 4,9 s: casi todo es confirmar en disco (`fsync` del WAL con Defender). La sustitución en disco (2,9 ms de media y picos de 216 ms, TT-0.03) queda fuera de la fase corta, como dice 6.4 | ESC-03 | Fase 1 |
| Indexación, fase A (solo metadatos) | 100 000 archivos navegables < 60 s | **Medido**: un escaneo de 60 709 entradas tarda 0,15 s con la caché caliente (TT-0.04) | ESC-09 | Fase 1 |
| Indexación, fase B | ≥ 70 % del caudal secuencial en archivos grandes; 50 000 archivos / 20 GB < 10 min (SSD); < 300 MB de memoria | **En riesgo.** 20 GB en 10 min piden 34 MB/s. El almacén da 110-120 MB/s con los archivos en memoria, pero leyendo del disco en frío con Defender se midieron 24-35 MB/s (TT-0.05). La medida de una carpeta real (TT-0.11, opcional) no se ha lanzado. Si no llega, la fase 1 lee con varios hilos (hallazgo 4 de TT-0.05). La memoria no se ha medido | ESC-09 | Fase 1 |
| Escaneo completo sin cambios | 100 000 entradas < 10 s; 1 M < 2 min (SSD, caché caliente); < 200 MB de memoria | **Medido**: ~400 000 entradas/s con la caché caliente (TT-0.04). La memoria no se ha medido | ESC-10 | Fase 1 (100 000), fase 5 (1 M) |
| Pérdida de eventos | Tras 200 000 eventos, catálogo y disco coinciden sin esperar al escaneo periódico | **Medido** (TT-0.04): 0 avisos perdidos en 200 000 cambios; un desbordamiento forzado se avisa y el reescaneo recupera todo | ESC-10 | Fase 1 |
| Viaje en el tiempo | Con 1 M de entradas y 5 M de cambios, listar una carpeta de 1 000 hijos en cualquier revisión < 200 ms | **Medido** con 100 000 entradas y 500 000 cambios (TT-0.11): **p95 3,2 ms**. "Qué cambió entre dos revisiones" recorre toda la historia (62-112 ms con 600 000 filas): con 5 M, del orden de 1 s, salvo que se añada un índice sobre `seq_from` | ESC-06 | Fase 1 (con 100 000 / 500 000), fase 5 (completo) |
| Almacén con cambios pequeños | 19 versiones adicionales de un archivo de 40 MB con cambios de pocas líneas < 5 MB | **Medido** (TT-0.11): **2,7 MB** con bloques de 16 KB (3,7 MB con 64 KB) | DUD-03 | Fase 1 |
| Metadatos por entrada | `space.sqlite` ≤ 1,6 GB con 1 M de entradas y 1,5 versiones por entrada (con log, historia de entradas y bloques) | **Medido** (TT-0.11): 999 bytes por entrada y 625 por cambio, es decir, **1,31 GB** con ese supuesto. En el límite de 5 M de filas históricas, **4,1 GB** | ESC-12 | Fase 5 |
| Verificación del log | 1 M de entradas < 30 s | **Medido** (TT-0.11): rehacer la cadena de huellas cuesta **0,5 s por millón**. Las firmas de los puntos de control son pocas (una por punto) | ESC-19 | Fase 5 |
| Resincronización | 100 000 entradas < 15 s; 1 M < 3 min (Gigabit), con el anfitrión aplicando 100 operaciones/s y el WAL < 200 MB | Objetivo; sin dato de la fase 0 (necesita el protocolo de la fase 3) | ESC-13 | Fase 3 (100 000), fase 5 (1 M) |
| Propagación de un cambio a un miembro conectado | < 2 s en LAN (p95) | Objetivo. Eco de un mensaje de control: 5-34 ms para el saludo TLS por Wi-Fi; con transferencias en la misma conexión, ~200 ms, por eso el control va en otra (`D-61`, TT-0.08) | ESC-14 | Fase 3 |
| Puesta al día tras 1 000 cambios | < 5 s en LAN | Objetivo; sin dato de la fase 0 | 7.2, ESC-14 | Fase 3 |
| Transferencia de archivos grandes | ≥ 80 % del caudal del enlace (≥ 1 GB); < 150 MB de memoria con 50 GB; una reanudación repite ≤ 4 MiB | Objetivo. El cifrado da 535-860 MB/s en un núcleo (TT-0.08): no limita un enlace Gigabit (~118 MB/s). Por Wi-Fi, 14-20 MB/s entre el PC y el Mac; por cable no se ha medido | ESC-17 | Fase 3 |
| Transferencia de archivos pequeños | 10 000 archivos de 10 KB a ≥ 500 archivos/s (cableado) | Objetivo; sin dato de la fase 0 | ESC-17 | Fase 3 |
| Aplicación de una propuesta sin contenido | < 1 s desde que llega hasta su confirmación (p95) | Objetivo. La parte del catálogo cuesta 0,2 ms (TT-0.11) | ESC-03 | Fase 4 |
| Firma de propuestas | La firma no supera el 5 % del tiempo total al subir 5 000 fotos | **Medido** (TT-0.06): con la clave de operación en memoria, 0,03-0,08 ms por firma; 5 000 firmas, menos de 0,5 s | ESC-02 | Fase 4 |
| Nodo de referencia | La mitad del caudal de los objetivos de escritorio | Objetivo (fase 6) | ESC-22 | Fase 6 |
| Pruebas con entradas aleatorias | 24 h de CPU por analizador sin caídas | Objetivo | DUD-39 | Fase 5 |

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
3. **Especificación escrita del protocolo** (SEC-38): mensajes, bytes exactos que se firman, máquinas de estado del emparejamiento y de la sincronización, y modelo de amenazas en las tres direcciones (red → equipo, miembro → anfitrión, anfitrión → miembro). Se revisa antes de programar la fase 2.
4. Pruebas de concepto añadidas por las revisiones:
   - Paquetes del almacén frente a un archivo por bloque en NTFS; tamaños de bloque (ESC-04).
   - Coste de una firma en TPM y Secure Enclave, y clave de administración con Windows Hello y Touch ID (ESC-02, SEC-11, SEC-21).
   - Librería CPace para Rust, mantenida y utilizable en iOS (SEC-03).
   - TLS sobre TCP con flujos multiplexados (`D-42`).
   - Tormenta de 50 000 archivos con lotes de 500 cambios (ESC-01).
   - Análisis con Microsoft Defender lanzado desde la app (`D-26`).
5. Montar el repositorio: estructura de módulos (arquitectura, sección 11), formato, linter, tests, auditoría de dependencias (`cargo audit`, `cargo deny`) e integración continua para Windows.
4. Definir el formato del registro de decisiones (un archivo corto por decisión en `docs/decisiones/`).

**Fuera de alcance:** cualquier funcionalidad de usuario.

**Criterios de salida:**

- [x] Ninguna de las decisiones listadas sigue en estado Abierto o Propuesto.
- [x] Cada prueba de concepto tiene un resultado escrito: funciona, funciona con esta limitación, o no funciona y esta es la alternativa.
- [x] La integración continua compila y pasa un test vacío en Windows.
- [x] La especificación del protocolo está escrita y revisada.
- [x] Las cifras de la tabla de límites y objetivos están confirmadas o corregidas con mediciones.
- [x] Los cinco documentos (arquitectura, decisiones, fases, guía y seguimiento) declaran la misma versión y una pasada de coherencia no encuentra contradicciones (SEC-37, DUD-40).

---

## Fase 1 — Motor local (Windows, sin conexión)

**Objetivo:** una aplicación de Windows que versiona carpetas del propio equipo. Es el motor del anfitrión completo, sin red.

**Clave de diseño:** aunque solo haya un dispositivo, todo cambio pasa por la cola de operaciones y lleva `device_id`, `op_id`, `seq` y `epoch` (principio P2). Así la red se añade después sin migrar datos ni reescribir el motor.

**Alcance:**

1. **Espacios**: crear un espacio sobre una carpeta existente, listarlos, quitarlos. Rechazar espacios anidados (INV-12) y comprobar que el almacén queda en el mismo volumen.
2. **Indexación inicial** de una carpeta ya poblada: catálogo, hashes y versión 1 de cada archivo, con progreso y reanudable si se interrumpe.
3. **Categorías** por contenido real: texto, binario, asset (arquitectura 6.3).
4. **Cola de operaciones** con un único escritor y diario de intenciones (6.4).
5. **Almacén por bloques** en paquetes, en `<volumen>\.atmosphere\` (`D-24`, `D-33`), con zona de archivos enteros y campo `storage` por versión, que guarda también la versión actual de los archivos de texto por debajo del umbral (`D-21`, `D-58`); los documentos no se duplican (enlace duro, `D-58`) y conservan las 10 últimas versiones (`D-59`). Reserva de espacio libre.
5b. **Historia de entradas** (`entry_revs`) para el viaje en el tiempo (`D-40`), y **carpetas** como entradas (arquitectura 6.10).
5c. **Cola con lotes, prioridades y orden por archivo** (6.4.1), y comprobación del disco antes de sustituir (6.4).
6. **Reconciliador**: vigilancia, escaneo periódico, ventana de estabilidad, guardados seguros de editores, detección de renombrados, exclusiones, **reglas por espacio con plantilla para código** (`D-34`), **autoguardado** (`D-36`), indexación en dos pasos y nombres no compartibles (6.5).
6b. **Análisis al compartir una carpeta** (`D-26`, arquitectura 6.11).
6c. Solo se admiten espacios en NTFS (y APFS en la fase 2); no se admite la raíz de un volumen (`D-33`, `D-35`).
7. **Historial y diferencias**: lista de versiones de un archivo, diff de texto lado a lado, comparación de metadatos para binarios.
8. **Restaurar** una versión anterior y **viaje en el tiempo**: ver el espacio en una revisión pasada y comparar dos revisiones (6.8).
9. **Papelera**: borrar, ver, restaurar (6.6).
9b. **Assets**: al añadir uno desde la app, pregunta de sustituir, conservar ambas u omitir, con "aplicar a todos" (6.9).
10. **Entradas protegidas** y **freno de cambios masivos** para el origen `disco`, en modo aviso (6.7).
11. **Log del espacio** encadenado por hash, con **puntos de control firmados** (9.5), con la identidad del dispositivo ya generada. Formato preparado para la purga futura (SEC-34).
12. **Interfaz**: explorador de espacios, historial, visor de diferencias, papelera, registro de actividad y espacio ocupado por cada espacio (`H-22`).
13. **Pantalla inicial de modo**: "P2P" y "Con nodo 24/7", esta última visible y marcada como pendiente (`D-09`). En esta fase no cambia el comportamiento.

**Fuera de alcance:** red, emparejamiento, miembros, permisos, macOS, purga, cifrado desde la app.

**Criterios de salida:**

- [ ] Modificar un archivo de texto diez veces desde su editor crea diez versiones, y cada una se recupera con el hash correcto.
- [ ] Guardar sin cambios no crea versión.
- [ ] Diecinueve versiones adicionales de un archivo de 40 MB con cambios de pocas líneas ocupan menos de 5 MB en el almacén (DUD-03).
- [ ] Dañar un bloque del almacén se detecta al reconstruir, y solo afecta a las versiones que lo usan.
- [ ] Un archivo de texto sobrescrito desde otro programa, con la app cerrada, conserva su versión anterior recuperable al volver a abrirla (`H-27`).
- [ ] Añadir desde la app una foto distinta con un nombre ya usado pregunta; "sustituir" deja la anterior en la papelera y "conservar ambas" deja las dos.
- [ ] Añadir una foto cuyo contenido ya existe con otro nombre lo detecta y pregunta.
- [ ] Un documento por encima del umbral de archivo grande no se duplica en el almacén, y sigue creando versiones al cambiarlo desde la app.
- [ ] Compartir una carpeta de documentos de Office y PDF no hace crecer el historial: el espacio ocupado es el de los archivos (`D-58`).
- [ ] Un documento con más de 10 versiones conserva el contenido de las 10 últimas; las anteriores siguen en el historial como no disponibles (`D-59`).
- [ ] Sobrescribir un asset desde el Explorador queda registrado en la actividad como sustitución no recuperable.
- [ ] Renombrar y mover desde el Explorador conserva el historial (mismo `file_id`).
- [ ] Borrar desde la app envía a la papelera, y restaurar devuelve el archivo idéntico. Borrar desde el Explorador un texto bajo el umbral se puede restaurar desde Atmosphere; un asset no, y así se indica (DUD-05).
- [ ] Al compartir una carpeta con una clave `.ssh` y un enlace que apunta fuera, el análisis avisa de ambos; en Windows muestra el resultado de Defender.
- [ ] Al compartir una carpeta con `node_modules`, se ofrece la plantilla y, aceptada, esas entradas no aparecen en el catálogo.
- [ ] Un programa que guarda cada 10 segundos durante una hora deja como máximo 6 versiones.
- [ ] Una propuesta simulada sobre un archivo editado en disco y aún no procesado no destruye la edición (DUD-38).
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
3. **Emparejamiento** según la especificación de la fase 0: código de 8 dígitos tecleado, CPace atado al canal TLS, confirmación en ambos sentidos, alias local (9.2).
3b. **Tres claves por equipo** (identidad, administración con presencia, operación) y registros de pares firmados (`D-30`).
3c. **Revocación con aviso firmado** y suspensión hasta confirmar (`D-32`); **sustitución de un equipo reinstalado** (`D-31`).
3d. **Redes de casa** y mDNS sin identidad visible (`D-37`).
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
- [ ] Emparejar, revocar y cambiar permisos piden el desbloqueo local, y un registro de pares añadido a mano en la base de datos se ignora.
- [ ] Un aviso de revocación llega a un tercer equipo que estaba apagado y lo suspende hasta confirmar.
- [ ] Un equipo reinstalado sustituye al antiguo desde otro equipo emparejado; la identidad antigua deja de ser aceptada.
- [ ] En una red no marcada como casa, la app no anuncia nada ni acepta conexiones.
- [ ] Dos anuncios mDNS del mismo equipo separados una hora no se pueden enlazar sin el secreto de pareja.
- [ ] Un par malicioso simulado no consigue emparejarse ni obtener información antes de autenticarse.
- [ ] Tras revocar, la conexión se corta al momento y no se restablece.
- [ ] Dos versiones de protocolo incompatibles se rechazan con un mensaje comprensible.
- [ ] Una captura de tráfico no muestra nombres de archivos ni de espacios en claro.

**Riesgos:** cortafuegos de Windows y permisos de red local de macOS; diferencias de sistema de archivos entre plataformas.

---

## Fase 3 — Acceso remoto de lectura

**Objetivo:** un miembro explora y descarga espacios de otro equipo. Aquí se implementa la sincronización de estado.

**Alcance:**

1. **Compartir un espacio** con un dispositivo emparejado y asignarle permisos `ver` y `leer` (9.4).
2. **Sincronización del catálogo** por `seq` y `epoch`: saludo, lotes montados aparte y publicados de una vez (`D-39`), puntos de control firmados y testigo, detección de retroceso, resincronización completa y empuje en vivo (7.2).
2b. **Validación en el miembro** de todo lo recibido (INV-05, `D-27`).
2c. **Registro bilateral con justificantes** (`D-29`).
3. **Explorador de espacios remotos** en el miembro, con el estado de cada entrada.
4. **Descarga bajo demanda** por bloques, verificada y reanudable (7.5).
5. **Caché** con tamaño máximo, desalojo y **fijado sin conexión** (8.2).
6. **Historial remoto**: ver versiones y diferencias de un archivo alojado en otro equipo.
7. **Indicador de pendientes** en el anfitrión: qué miembros van por detrás y cuánto.
8. **Registro de descargas** en el log del espacio.
8b. **Descarga independiente** de una carpeta o archivo a un destino local, de la revisión actual o de una pasada, sin vínculo con el original (8.5, `D-25`).
9. **Simulador de red** para tests: varios dispositivos en memoria, con cortes, retrasos y reinicios controlados.

**Fuera de alcance:** cualquier cambio iniciado desde un miembro.

**Criterios de salida:**

- [ ] Un miembro apagado durante 1 000 cambios se pone al día al conectar y su réplica coincide con el catálogo del anfitrión.
- [ ] Cortar la conexión en cualquier punto de la sincronización nunca deja la réplica **visible** en un estado que el anfitrión no haya tenido (INV-08), comprobado en el simulador con cortes aleatorios.
- [ ] Un anfitrión malicioso simulado que envía rutas con `..`, nombres inválidos, ciclos o tamaños falsos no consigue escribir nada fuera de las carpetas del miembro.
- [ ] Un anfitrión que reescribe su log o retrocede su catálogo sin cambiar de época es detectado por el testigo del miembro.
- [ ] Tras una descarga, los dos equipos tienen la entrada en su log y el justificante firmado del otro.
- [ ] Recibir el mismo lote dos veces no cambia la réplica.
- [ ] Restaurar el catálogo del anfitrión desde una copia antigua provoca resincronización completa en los miembros, sin cambios perdidos (`H-17`).
- [ ] Una descarga interrumpida se reanuda desde donde quedó, y un bloque alterado se detecta y se rechaza (INV-09).
- [ ] Un archivo que cambia en el anfitrión durante su descarga acaba descargado en su versión nueva, nunca en una mezcla.
- [ ] Un dispositivo sin permiso sobre un espacio no recibe ni su existencia.
- [ ] Con el anfitrión apagado, los archivos fijados se abren y los no descargados muestran "no disponible".
- [ ] Una descarga independiente produce una carpeta idéntica al original en la revisión elegida (comparación de hashes), sin archivos añadidos por la app.
- [ ] Modificar el original durante una descarga independiente no produce una copia mezclada.
- [ ] Modificar la copia descargada no genera ningún cambio pendiente ni tráfico hacia el anfitrión.
- [ ] La exportación aparece en el log del anfitrión, y un equipo sin permiso `leer` no puede hacerla.
- [ ] El caso de tres equipos funciona: un espacio visible solo para PC2 y otro visible para PC2 y PC3.

**Riesgos:** tamaño de la réplica con catálogos grandes; gestión del espacio de la caché.

---

## Fase 4 — Escritura remota

**Objetivo:** los miembros modifican, organizan y borran a distancia, con el anfitrión conectado o no.

**Alcance:**

1. Permisos `escribir`, `organizar`, `borrar` y `restaurar`.
2. **Bandeja de salida** con todos sus estados, dependencias entre propuestas y reintentos (7.3).
3. **Subida** de contenido al área de preparación del anfitrión, verificada.
4. **Aplicación de propuestas** con los campos completos de 7.3 (destino firmado, contador del autor, `file_id` asignado por el anfitrión), idempotencia por autor y `op_id` (INV-07), autorización antes de la subida, estados "retenida" y "rechazada", y rehacer propuestas tras un cambio de época.
4b. **Permisos por efecto** (9.4, SEC-12).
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
- [ ] Una propuesta firmada para un anfitrión o espacio, reenviada a otro, se rechaza; una propuesta repetida con un contador ya visto se rechaza.
- [ ] Tras restaurar el anfitrión desde una copia antigua, el miembro ve qué cambios suyos se perdieron y puede reenviarlos desde su archivo de enviados.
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

1. **Readopción de espacios** por un anfitrión reinstalado con el disco de datos intacto (`D-31`).
1b. **Purga** con definición precisa (SEC-34).
2. **Guía y comprobación de copias de seguridad externas** de espacios y almacenes (`H-03`).
3. **Verificación de integridad** periódica: recalcular hashes del almacén y del árbol, y avisar de corrupción.
4. **Herramienta de verificación de logs** accesible desde la interfaz.
5. **Comprobación del cifrado de disco** del sistema con aviso visible si falta, y permisos restringidos de la carpeta de datos de la app (9.6, `D-16`).
6. **Pruebas de fallo**: disco lleno, permisos denegados, base de datos dañada, reloj del sistema cambiado, cortes de red en cada mensaje del protocolo.
7. **Revisión de seguridad de la implementación** (la del diseño del protocolo ya se hizo en la fase 0); pruebas con entradas aleatorias sobre cada analizador, empezadas en la fase en que nace cada uno.
8. **Rendimiento** con espacios grandes (`S-04`) y transferencia de solo los bloques modificados si las medidas lo justifican.
9. **Migraciones** de esquema y de protocolo probadas entre versiones.
10. **Instaladores** firmados para Windows y macOS, y **actualización** firmada con rechazo de versiones anteriores (`D-38`, arquitectura 9.9).

**Criterios de salida:**

- [ ] Un anfitrión reinstalado readopta sus espacios con época nueva; los miembros, tras confirmar la sustitución, resincronizan y rehacen sus propuestas sin perder ninguna.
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

**Antes de empezar (aplazado desde la fase 0, `D-62`):** la prueba de iPhone: app mínima de Tauri, clave del Secure Enclave, librería de emparejamiento compilada para iOS y permiso de red local denegado. De ella depende si Tauri sirve en iPhone o hace falta interfaz nativa (Swift sobre el mismo núcleo).

---

## Historial del documento

| Versión | Fecha | Cambios |
|---|---|---|
| 0.1 | 2026-11-14 | Primera versión. |
| 0.2 | 2026-11-14 | Decisiones D-10, D-13 y D-18 cerradas. Añadidos el almacén con versión actual (D-21), el diálogo de assets y sus criterios de salida. |
| 0.3 | 2026-11-14 | Retirado el bloqueo voluntario (D-15). Cifrado en reposo según D-16. Fase 6 condicionada a las medidas de seguridad del nodo (arquitectura 5.2). |
| 0.4 | 2026-11-14 | Emparejamiento con código tecleado y PAKE, claves ligadas al hardware y desbloqueo local, con sus pruebas de concepto y criterios. Umbral de archivo grande. Archivo de enviados condicionado a D-23. |
| 0.5 | 2026-11-14 | Almacén por bloques (D-24): prueba de concepto, alcance y criterios de salida. |
| 0.6 | 2026-11-14 | Descarga independiente (D-25) en la fase 3. |
| 0.7 | 2026-11-14 | Tabla de límites y objetivos de rendimiento. Especificación del protocolo en la fase 0. Trabajo y criterios nuevos de las revisiones en las fases 0 a 5. Copia de recuperación sustituida por readopción. |
| 0.8 | 2026-11-15 | El detalle de cada fase pasa al backlog de historias. Transporte decidido (D-42). |
| 0.9 | 2026-11-15 | 12 historias nuevas (búsqueda, segundo plano, inactividad, deshacer, accesibilidad, ayuda, registro que no cuadra, restaurar una carpeta entera). En la interfaz, "espacio" se llama "carpeta compartida". |
| 0.10 | 2026-11-20 | La prueba de iPhone pasa de la fase 0 a la fase 7 (D-62). (Numerada antes como 1.0 por error.) |
| 0.11 | 2026-11-28 | Set I (TT-0.11): la tabla de límites y objetivos deja de tener estimaciones; cada fila dice su dato de la fase 0. Bloques de 4/16/64 KB, paquetes de 128 MB y zstd 3 fijados; S-07 corregido. |
