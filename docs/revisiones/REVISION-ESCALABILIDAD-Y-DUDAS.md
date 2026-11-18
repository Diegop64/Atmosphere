# Atmosphere — Revisión de escalabilidad y resolución de dudas

| | |
|---|---|
| **Documentos revisados** | `v08/ARQUITECTURA.md` (cabecera interna: "Borrador v0.6"), `v08/DECISIONES.md` ("corresponde a v0.6"), `v08/FASES-DESARROLLO.md` ("Borrador v0.6"), `v06/GUIA-CONCEPTOS.md` ("corresponde a Arquitectura v0.5") |
| **Fecha** | 2026-11-14 |
| **Alcance** | (A) escalabilidad y rendimiento; (B) contradicciones, vacíos, invariantes no garantizados y fases |
| **Naturaleza** | Revisión sobre documentos; no hay código. Los documentos revisados no se han modificado. |

**Convenciones.** `ESC-nn` = hallazgo de escalabilidad; `DUD-nn` = duda. **[V]** = dato verificado en una fuente (URL en la sección "Datos verificados"). **[E]** = estimación propia, con el supuesto indicado; hay que medirla en la fase 0 antes de darla por buena. Las cifras sin marca en una ficha son aritmética sobre las anteriores.

---

## Resumen ejecutivo

- **Veredicto.** El modelo (anfitrión único, `seq` + `epoch`, propuestas idempotentes, almacén por bloques) es sólido y escala bien en lo conceptual: mover una carpeta de 100 000 descendientes toca 1 entrada. Lo que no escala es la **mecánica por operación** tal como está descrita, y hay un grupo de vacíos de especificación que bloquean la fase 1.
- **Primer cuello de botella previsible:** el camino *reconciliador → cola de un escritor → almacén* durante una tormenta de eventos (descomprimir un zip, `git checkout`, `node_modules`, una compilación). Cada archivo cuesta hoy 3 transacciones con `fsync`, un archivo nuevo en disco por bloque y una firma. Estimación: 15-30 operaciones/s en disco mecánico y unos cientos en SSD; 50 000 archivos son entre minutos y casi una hora, con la interfaz y los miembros bloqueados detrás (ESC-01, ESC-02, ESC-03, ESC-05).
- **A largo plazo** el problema es el crecimiento: versiones completas de Office con autoguardado, artefactos de compilación tratados como "binario" y lápidas eternas de archivos efímeros (ESC-05, ESC-15).
- **Las 5 dudas más importantes:**
  1. **DUD-37** — INV-08 no se cumple con lotes ordenados por `changed_seq`: la réplica pasa por estados que el anfitrión nunca tuvo.
  2. **DUD-01 / DUD-02** — el almacén está dibujado en `<datos de la app>` pero debe estar en el volumen del espacio, y la papelera de assets no tiene dónde vivir en un almacén de bloques comprimidos.
  3. **DUD-38** — una propuesta aplicada sobre un archivo modificado en disco y aún no reconciliado destruye ese cambio (viola INV-04).
  4. **DUD-12 / DUD-13** — las carpetas no están especificadas y a la propuesta le faltan campos (destino, nombre, tipo, versión a restaurar).
  5. **DUD-03 / DUD-18** — el criterio de salida de "20 versiones de un texto de 100 MB" contradice los umbrales de 5 MB y 50 MB; no está definido qué es una versión cuyo contenido no se guardó.
- **En cifras.** Parte A: 24 hallazgos (7 de impacto alto, 14 medio, 3 bajo). Parte B: 41 dudas (10 contradicciones, 22 sin definir, 6 de invariante, 3 de fase); el resumen de invariantes afectados está en DUD-31. La sección "Límites y objetivos propuestos" sustituye a S-04 y da los criterios de rendimiento por fase, y "Decisiones que necesitan a los autores" reúne 18 preguntas cerradas.

---

# Parte A — Escalabilidad y rendimiento

## Supuestos de cálculo

Salvo que se diga otra cosa, todas las cifras de esta parte usan estos supuestos **[E]**:

| Magnitud | Valor supuesto | Comentario |
|---|---|---|
| UUID e identificadores | 16 bytes como BLOB | Si se guardan como texto (36 caracteres), sumar ~60 B por fila y por índice |
| Nombre medio de archivo | 25 bytes UTF-8 | |
| Fila de `entries` con sus 3 índices | ~220 B | PK `file_id`, único parcial `(parent_id, name_key)`, `changed_seq` |
| Fila de `versions` con 2 índices | ~230 B | `author_device_id` normalizado a entero; si es el hash de 32 B en cada fila, +30 B |
| Fila de `chunks` | ~90 B | |
| Fila de `manifests` | 80-150 B | `content_hash` de 32 B repetido en cada fila (ver ESC-08) |
| Fila de `log` | ~300 B | 2 hashes de 32 B + firma de 64 B + texto de destino |
| Fila de `remote_entries` (miembro) con 2 índices | ~280 B | Incluye `content_hash` y `space_id` repetido |
| Entrada serializada en la red | 110-200 B | ~80 B son identificadores y hash, incompresibles |
| `fsync` de una transacción | 0,2-2 ms en SSD de consumo; 10-20 ms en disco mecánico | Depende mucho del disco; medir |
| Lectura secuencial | HDD 100-200 MB/s; SSD SATA ~500 MB/s; NVMe 2-5 GB/s | |
| Wi-Fi doméstico, caudal útil | 5 MB/s (2,4 GHz malo) a 30-50 MB/s (5 GHz bueno) | Gigabit cableado: ~110 MB/s |
| zstd nivel 1 | 530 MB/s compresión, 1700 MB/s descompresión en un i7-9700K, corpus Silesia **[V]** | En portátil o Raspberry, bastante menos **[E]** |
| BLAKE3 | "Mucho más rápido que SHA-2"; `b3sum` multihilo, un orden de magnitud más rápido que `sha256sum` **[V, cualitativo]**. Supongo 1-3 GB/s por núcleo en x86 de escritorio y 0,3-0,8 GB/s en ARM tipo Raspberry **[E]** | No encontré cifra absoluta en la fuente consultada |
| FastCDC | ~10x más rápido que CDC con Rabin, ~3x que Gear/AE **[V]**. Supongo ≥1 GB/s por núcleo **[E]** | |

## Tabla de hallazgos

| ID | Impacto | Sección | Título |
|---|---|---|---|
| ESC-01 | Alto | 6.4, 6.5 | Tres transacciones con `fsync` por operación: las tormentas de eventos no caben |
| ESC-02 | Alto | 9.5, 7.3, INV-03 | Una firma por entrada de log y por propuesta, con clave ligada al hardware |
| ESC-03 | Alto | 6.4 | Bloqueo de cabeza de línea en la cola de un escritor |
| ESC-04 | Alto | 6.1, 10 | Un archivo por bloque en NTFS: sobrecoste y lentitud; hacen falta paquetes |
| ESC-05 | Alto | 6.5, 6.3 | Carpetas de desarrollo (`node_modules`, `.git`, `target`): explosión de entradas, versiones y lápidas |
| ESC-06 | Alto | 6.8, 10 | El viaje en el tiempo no es reconstruible con el esquema propuesto |
| ESC-07 | Medio | 10 | `refcount` por bloque: amplificación de escritura sin utilidad con retención infinita |
| ESC-08 | Medio | 10 | `manifests` con una fila por bloque: metadatos que crecen con el tamaño del archivo, no con el cambio |
| ESC-09 | Alto | 6.5, fase 1 | Indexación inicial de cientos de GB: sin fases, sin objetivo y con doble lectura |
| ESC-10 | Medio | 6.5 | Escaneo completo periódico y arranque con la app cerrada; desbordamiento del vigilante |
| ESC-11 | Medio | 6.5 | Ventana de estabilidad y archivos que no dejan de cambiar |
| ESC-12 | Medio | 7.2, 10 | Tamaño del catálogo y de la réplica; `device.sqlite` único para todo |
| ESC-13 | Medio | 7.2 | Resincronización completa: coste y lector largo que impide el checkpoint del WAL |
| ESC-14 | Medio | 7.2 | Empuje en vivo con N miembros y miembros lentos |
| ESC-15 | Medio | 6.1, D-12 | Crecimiento con retención infinita: autoguardado y formatos comprimidos |
| ESC-16 | Medio | 6.4, 7.3 | Archivos de decenas de GB: trabajo pesado dentro del escritor y `staging` en otro volumen |
| ESC-17 | Medio | 7.5, 8.5 | Transferencias: hashes por bloque de assets, reanudación, muchos archivos pequeños |
| ESC-18 | Bajo | 8.2, 8.3 | Caché: triple copia al editar, archivo mayor que la caché, fijado de carpetas |
| ESC-19 | Bajo | 9.5, 10 | Crecimiento del log y de `applied_ops`; las descargas escriben por el escritor único |
| ESC-20 | Medio | 11, 10 | SQLite: durabilidad, volúmenes externos, exFAT y red; muchos espacios |
| ESC-21 | Medio | fase 7 | iPhone: la réplica completa no sirve para catálogos grandes |
| ESC-22 | Medio | 5, fase 6 | Nodo de poca potencia; el espejo necesita replicar historia, no solo estado |
| ESC-23 | Bajo | 10, 6.3 | `lines_added`/`lines_removed`: un diff por cada versión creada |
| ESC-24 | Medio | 14 | S-03 y S-04 miden la magnitud equivocada |

## Fichas

### ESC-01 — Tres transacciones con `fsync` por operación (Alto)

**Qué dice el diseño.** 6.4: cada operación anota la intención (paso 5), cambia el disco (6), hace la transacción de catálogo + versión + log + `seq` (7) y borra la intención (8). 6.5: cada cambio detectado en disco es una operación de origen `disco` por esa misma cola.

**Análisis.** Son 3 confirmaciones de SQLite por operación, más la escritura duradera de cada bloque nuevo. Con `synchronous=FULL` cada confirmación es un `fsync` del WAL.

| Disco | Coste por operación **[E]** | Operaciones/s | Descomprimir 50 000 archivos |
|---|---|---|---|
| Mecánico (10-20 ms por `fsync`) | 30-60 ms + bloque | 15-30 | 28-55 min |
| SSD de consumo (0,2-2 ms) | 1-6 ms + bloque | 150-1000 | 1-6 min |

Durante ese tiempo la cola está ocupada y lo que haga la interfaz o un miembro espera detrás (ESC-03). `git checkout` de una rama con 10 000 archivos distintos o `npm install` (50 000-200 000 archivos) dan la misma situación varias veces al día en una carpeta de código.

**A partir de qué tamaño duele.** Cualquier ráfaga de más de ~1 000 archivos en disco mecánico o ~20 000 en SSD.

**Cambio recomendado (fase 1).**
1. **Las operaciones de origen `disco` no necesitan diario de intenciones**: el disco ya cambió y no hay paso 6. Si el proceso muere, el siguiente escaneo lo vuelve a detectar. Escribirlo así en 6.4.
2. **Agrupar**: el reconciliador entrega lotes (hasta 500 entradas o 200 ms) y el escritor los aplica en **una** transacción. 50 000 archivos pasan a ser ~100 transacciones.
3. **Escribir los bloques antes y fuera de la transacción** (son direccionados por hash e idempotentes), con un único `fsync` por lote o por paquete (ESC-04).
4. Para operaciones que sí tocan el árbol (interfaz, miembros): intención y limpieza de la anterior en la misma transacción, de modo que queden 2 confirmaciones y no 3.
5. Fijar `synchronous` explícitamente (ESC-20).

**Criterio de salida propuesto.** Descomprimir 50 000 archivos (1 GB) en un espacio: catálogo al día en menos de 3 min tras terminar la extracción en el SSD de referencia, y una operación de interfaz lanzada en mitad tarda menos de 1 s (p95).

### ESC-02 — Una firma por entrada de log y por propuesta (Alto)

**Qué dice el diseño.** 9.5: "cada entrada incluye el hash de la anterior y va firmada por el dispositivo que la escribe". INV-03: el log se escribe en la misma transacción que el cambio. 9.2: la clave vive preferentemente en TPM o Secure Enclave. 7.3: cada propuesta lleva `signature`.

**Análisis.** Firmar con una clave que no sale del chip es lento. Supongo 50-300 ms por firma en un TPM 2.0 **[E, no verificado: es justo lo que debe medir la prueba de concepto de claves de la fase 0]**. *Medido en TT-0.06 (2026-11-18): 11,9 ms de media en el PC de pruebas (84 firmas/s), frente a 0,08 ms en memoria. Menos de lo supuesto, pero la conclusión se mantiene: 5 000 firmas en el chip son un minuto.* Con esa cifra:

- 50 000 operaciones de disco × 100 ms = 83 min solo en firmas, por encima incluso de ESC-01.
- Subir 5 000 fotos desde un miembro = 5 000 firmas ≈ 8 min de TPM antes de enviar un byte.
- Si la clave está protegida con desbloqueo biométrico, cada firma puede además pedir presencia del usuario.

Verificar es el problema simétrico: 1 millón de firmas P-256 o Ed25519 en software, a 50-150 µs cada una **[E]**, son 1-3 min de CPU.

**Cambio recomendado (fase 0 decide, fase 1 implementa).**
- **Log:** encadenar cada entrada por hash (BLAKE3, microsegundos) y **firmar puntos de control**: la cabeza de la cadena cada N entradas o cada T segundos (propuesta: 1 000 entradas o 60 s, y siempre al cerrar). La manipulación se sigue detectando; lo único que cambia es que las últimas entradas sin punto de control no están firmadas todavía.
- **Propuestas:** clave de operación en software, certificada por la clave de identidad del chip y rotada (propuesta: cada 24 h o por sesión). El anfitrión guarda el certificado junto a la propuesta. Alternativa: firmar por lote la raíz de un árbol de hashes de las propuestas.
- Añadir a la prueba de concepto de claves de la fase 0: **firmas por segundo** medidas en el TPM y en el Secure Enclave de los equipos reales.

### ESC-03 — Bloqueo de cabeza de línea en la cola de un escritor (Alto)

**Qué dice el diseño.** 6.4: una cola con un único escritor por espacio; un archivo en uso "se reintenta con espera creciente".

**Análisis.** No se dice si la espera ocurre dentro de la cola. Si es así, un Excel abierto en el anfitrión detiene todo el espacio. Tampoco se dice dónde se hace el trabajo largo: verificar el hash de una subida de 20 GB son 2-3 min de lectura en disco mecánico; trocear y comprimir un archivo de 10 GB, 20-35 s de CPU a 300-500 MB/s **[E]** y bastante más si lectura y escritura comparten disco mecánico.

**Cambio recomendado (fase 1).**
1. El escritor solo ejecuta la **fase corta**: comprobar base, renombrado atómico y transacción. Presupuesto: menos de 50 ms por operación.
2. Todo lo largo va **antes** y en paralelo: recepción, hash (calculado mientras se recibe, sin releer), troceo, compresión y escritura de bloques.
3. Una operación que choca con un archivo en uso se **aparca** y la cola sigue. Orden garantizado **por `file_id`** (y por carpeta ancestro en renombrados y movimientos), no global: las operaciones posteriores sobre el mismo archivo esperan; las demás no.
4. **Tres prioridades**: interfaz local > propuestas de miembros > lotes del reconciliador. Los lotes del reconciliador ceden el turno entre transacciones.
5. Comprobación previa barata (*preflight*) antes de subir contenido: permisos, cuota, colisión y base. Evita subir 20 GB para recibir un rechazo. La comprobación definitiva sigue siendo la del escritor.

### ESC-04 — Un archivo por bloque en NTFS (Alto)

**Qué dice el diseño.** 6.1: `chunks\ab\cd\abcdef…`, un archivo comprimido por bloque, con dos niveles de directorios (65 536 carpetas).

**Datos.** NTFS admite 4 294 967 295 archivos por volumen, así que el límite duro no es el problema **[V]**. Cada archivo ocupa un registro de MFT de 1 KB; solo los de menos de ~700-900 bytes caben dentro del registro; el clúster por defecto es de 4 KB **[V]**. restic agrupa los bloques en paquetes ("A Pack combines one or more Blobs") y apunta a bloques de 512 KiB a 8 MiB, media 1 MiB **[V]**. Syncthing usa bloques de 128 KiB a 16 MiB según el tamaño del archivo **[V]**.

**Análisis para 100 GB de contenido versionado ya comprimido:**

| Tamaño medio de bloque | Bloques | MFT (1 KB c/u) | Relleno de clúster (~2 KB c/u) **[E]** | Tablas SQLite (`chunks` + `manifests`) | Sobrecoste total |
|---|---|---|---|---|---|
| 8 KB (valor típico del artículo de FastCDC) | 12,5 M | 12,5 GB | ~25 GB | 2-3 GB | ~40 % |
| 64 KB | 1,6 M | 1,6 GB | ~3,2 GB | 270-400 MB | ~5 % |
| 1 MiB (restic) | 100 000 | 0,1 GB | 0,2 GB | ~20 MB | <1 % |

Además:
- **Archivos pequeños.** Un archivo de 2 KB genera su propio bloque: 1 archivo extra en disco con 1 KB de MFT + 4 KB de clúster para guardar ~1 KB comprimido. La copia anticipada de 100 000 archivos de código pequeños son 100 000 archivos más y ~0,5 GB de relleno. El troceo no ahorra nada dentro de un archivo menor que un bloque: cada versión es una copia comprimida entera (las cifras de la guía, apartado 2.7, siguen cuadrando, pero por compresión, no por deduplicación).
- **Creación.** Supongo 1 000-5 000 archivos pequeños creados por segundo en NTFS con el antivirus en tiempo real activo **[E]**. Es el techo real de ingestión en tormentas.
- **Abanico de carpetas.** `ab\cd` crea hasta 65 536 directorios aunque el espacio tenga 10 000 bloques. Con un nivel (256 carpetas) hay holgura hasta ~2,5 M de bloques.
- **Copia de seguridad externa** (obligatoria según H-03): copiar millones de archivos diminutos es lento y cualquier herramienta lo sufre.

**Cambio recomendado (decisión en fase 0, implementación en fase 1).**
- **Paquetes de solo añadir** de 64-256 MB (`packs\NNNNNN.pack`) con el índice en SQLite: `chunks(chunk_hash, pack_id, offset, stored_len, raw_len)`. Con D-12 (no se purga) nunca hay que compactar, así que el caso es el más favorable posible. Un `fsync` por lote, pocos archivos grandes e inmutables (la copia externa incremental solo copia paquetes nuevos), y el criterio "dañar un bloque solo afecta a las versiones que lo usan" se mantiene porque cada bloque se verifica por hash al leerlo.
- Recuperación tras apagado: truncar el paquete abierto al último desplazamiento confirmado en SQLite.
- **Tamaño de bloque** propuesto para medir en la fase 0: mín. 16 KB / media 64 KB / máx. 256 KB hasta el umbral de archivo grande; media 1 MiB por encima.
- No comprimir si no compensa: si zstd ahorra menos del 5 %, guardar el bloque sin comprimir (evita descomprimir JPEG, MP4, docx al leer).
- La prueba de concepto de la fase 0 debe comparar tres variantes con los mismos datos: archivo por bloque, paquetes, y bloques pequeños como BLOB en una base aparte.

### ESC-05 — Carpetas de desarrollo: `node_modules`, `.git`, `target` (Alto)

**Qué dice el diseño.** 6.5: las exclusiones son solo temporales y basura del sistema. 6.3: todo lo que no sea texto ni asset es "binario" y se versiona completo. D-12: se conserva todo. 6.6: los borrados son lápidas.

**Análisis.**
- `node_modules`: 50 000-200 000 archivos. A ~1,4 KB de metadatos por entrada (ESC-12), 150-300 MB de base por proyecto, más su copia anticipada (ESC-04).
- **Artefactos de compilación** (`.o`, `.dll`, `.exe`, `.rlib` por debajo de 50 MB): son "binario", así que **cada compilación guarda versiones completas**. Un `target/` de Rust de 5-20 GB que se reescribe en parte en cada compilación llena el disco en días.
- **Archivos efímeros**: una compilación que crea y borra 10 000 temporales deja 10 000 lápidas y 10 000 versiones para siempre. 20 compilaciones al día = 200 000 lápidas/día ≈ 44 MB/día de catálogo en el anfitrión, que además viajan a cada miembro.
- **Cambio de rama**: 10 000 archivos modificados crean 10 000 filas de `versions` (~2,3 MB) aunque los bloques ya existan. 20 cambios al día ≈ 46 MB/día ≈ 17 GB/año solo de metadatos.
- `.git` dentro de un espacio: los *packfiles* se reescriben enteros al hacer `gc` (cientos de MB por versión si quedan bajo el umbral) y los objetos ya van comprimidos, así que no deduplican.
- El freno de cambios masivos (6.7) saltará en cada `git checkout`.

**A partir de qué tamaño duele.** En cuanto se comparte una carpeta de código real. Es el escenario natural de un equipo de ingenieros.

**Cambio recomendado (fase 1; la política por defecto necesita decisión, ver preguntas).**
1. **Reglas por espacio** con tres políticas por patrón: `versionar` (por defecto), `sin historial` (se cataloga y se sirve, pero no se guardan versiones ni copia anticipada: se comporta como asset) y `excluir` (no entra en el catálogo). Syncthing resuelve lo mismo con patrones de exclusión por carpeta.
2. **Plantilla "carpeta de código"** ofrecida al crear el espacio si se detecta `.git`, `package.json`, `Cargo.toml`, etc.: `node_modules/`, `target/`, `build/`, `dist/`, `.venv/`, `__pycache__/` → `excluir`; `.git/` → `sin historial`.
3. **Lápidas de entradas que nunca tuvieron contenido guardado** (política `sin historial`): se pueden retirar con el mecanismo de DUD-24 sin tocar D-12.
4. Añadir al freno una excepción explícita para altas (no cuentan) y un umbral relativo (DUD-36).

### ESC-06 — El viaje en el tiempo no es reconstruible con el esquema (Alto)

**Qué dice el diseño.** 6.8: el estado en la revisión N es, para cada archivo, su última versión con `seq ≤ N`, descartando los borrados hasta N; comparar dos revisiones da lo añadido, modificado, **movido** y borrado. Esquema (10): `entries` guarda solo el nombre, el padre y el borrado **actuales**; `versions` solo contenido.

**Análisis.** Con `versions` se sabe qué contenido tenía cada archivo en N, pero no cómo se llamaba, en qué carpeta estaba ni si estaba borrado. Renombrados, movimientos, borrados y restauraciones no dejan fila en ninguna tabla consultable (el `log` tiene `action` y `target` como texto libre). Tal como está, "ver el espacio en una revisión pasada" y la descarga de una revisión pasada (8.5) no se pueden implementar; y derivarlo del log obliga a reproducirlo entero: O(operaciones totales) por consulta.

**Cambio recomendado (fase 1, afecta al esquema desde el primer día).** Tabla de historia de entradas con intervalos de validez:

```
entry_revs (file_id, seq_from, seq_to, parent_id, name, version_id, deleted)
  -- seq_to NULL = vigente.  Índices: (parent_id, seq_from) y (file_id, seq_from)
```

- Cada cambio de una entrada cierra su fila vigente (`seq_to = seq`) y abre otra. Coste: ~110 B por cambio.
- Listar una carpeta en N: `parent_id = P AND seq_from <= N AND (seq_to IS NULL OR seq_to > N)`. Coste O(hijos históricos de esa carpeta): milisegundos.
- Estado completo en N (para 8.5): recorrido del árbol desde la raíz, O(entradas vivas en N).
- Comparar N1 y N2: filas con `seq_from` en (N1, N2], O(cambios entre ambas).
- Con 1 M de entradas y 5 M de revisiones: ~550 MB más en `space.sqlite`.

**Criterio de salida propuesto.** Con 1 M de entradas y 5 M de cambios, listar una carpeta de 1 000 hijos en una revisión cualquiera tarda menos de 200 ms.

### ESC-07 — `refcount` por bloque (Medio)

**Qué dice el diseño.** `chunks(…, refcount, …)`.

**Análisis.** Cada versión nueva incrementa el contador de **todos** sus bloques, también los que no cambiaron. Un archivo de 1 GB a 64 KB son ~16 000 actualizaciones por versión, repartidas al azar por el árbol B (los hashes son aleatorios): hasta 16 000 páginas sucias ≈ 64 MB de WAL por versión, cuando el checkpoint automático salta a las 1 000 páginas **[V]**. Y con D-12 el contador nunca baja a cero: no sirve para nada hoy.

**Cambio recomendado (fase 1).** Eliminar `refcount`. Cuando exista la purga, calcular qué bloques siguen vivos con marcado y barrido (recorrer los manifiestos: segundos o pocos minutos incluso con 10 M de bloques).

### ESC-08 — `manifests` con una fila por bloque (Medio)

**Análisis.** `manifests(content_hash, position, chunk_hash, offset, length)` repite el `content_hash` de 32 B en cada fila. Un archivo de 1 GB a 64 KB: 16 000 filas ≈ 1,3-2,4 MB **por versión**, aunque solo cambie un bloque. 100 versiones de ese archivo: 130-240 MB de manifiestos para 100 cambios pequeños. Para la mayoría de archivos (un solo bloque) la fila es redundante: el hash del bloque es el hash del contenido.

**Cambio recomendado (fase 1).** `contents(content_hash PK, size, chunk_count, manifest BLOB)` con el manifiesto empaquetado (hash de 32 B + longitud) solo si hay más de un bloque: ~36 B por bloque en vez de 80-150, y cero filas extra para archivos de un bloque. Para archivos muy grandes, manifiesto en dos niveles (lista de sublistas direccionadas por hash) para que una versión nueva solo añada las sublistas que cambian.

### ESC-09 — Indexación inicial de cientos de GB (Alto)

**Qué dice el diseño.** Fase 1: "catálogo, hashes y versión 1 de cada archivo, con progreso y reanudable"; criterio: "50 000 archivos y 20 GB termina".

**Análisis [E].**

| Caso | Disco mecánico | SSD SATA |
|---|---|---|
| 500 GB de fotos y vídeo (solo hash) | 500 GB / 150 MB/s ≈ 55 min | ≈ 17 min |
| 1 M de archivos pequeños (limitado por búsquedas, 100-200 archivos/s) | 1,5-3 h | 5-15 min |
| 20 GB de documentos bajo el umbral (hash + troceo + zstd + escribir la copia en el mismo disco) | 6-10 min | 1-3 min |

- Con el hash limitado por el disco, BLAKE3 no es el cuello de botella en ningún caso salvo NVMe.
- Leer cada archivo **dos veces** (una para el hash, otra para trocear) duplica los tiempos: debe ser una sola pasada.
- Durante esas horas el espacio no existe para el usuario.
- La copia anticipada puede casi **duplicar** el espacio de una carpeta de PDF y Office (6.1 lo reconoce), y el usuario no lo sabe antes de pulsar "crear".

**Cambio recomendado (fase 1).**
1. **Dos fases.** Fase A, solo metadatos (nombre, tamaño, fecha, identificador del sistema de archivos): el catálogo es navegable en segundos o minutos. Fase B, en segundo plano y con límite de E/S: hash y copia anticipada. Requiere admitir `content_hash` pendiente en `versions` y definir qué ve un miembro (propuesta: la entrada aparece como "indexando"; si la pide, el anfitrión calcula el hash al servirla).
2. Una sola lectura por archivo: hash completo, troceo y hashes de bloque en el mismo recorrido.
3. **Estimación previa** al crear el espacio: número de archivos, tamaño, espacio extra estimado para la copia anticipada y tiempo.
4. Paralelismo: varios lectores en SSD, uno en disco mecánico (detectable midiendo, no preguntando).

**Criterios de salida propuestos.** Fase A: 100 000 archivos navegables en menos de 60 s. Fase B: al menos el 70 % del caudal secuencial medido del disco en archivos grandes; 50 000 archivos / 20 GB en menos de 10 min en el SSD de referencia; memoria del proceso por debajo de 300 MB.

### ESC-10 — Escaneo periódico, arranque y desbordamiento del vigilante (Medio)

**Datos.** En Windows, si el búfer de `ReadDirectoryChangesW` se desborda se descarta **todo** su contenido y la llamada devuelve cero bytes; o falla con `ERROR_NOTIFY_ENUM_DIR`. En ambos casos Microsoft indica enumerar el directorio o subárbol. El límite de 64 KB de búfer solo aplica a directorios en red **[V]**. En macOS, FSEvents puede fundir eventos y marcar `MustScanSubDirs` (hay que reescanear recursivamente esa ruta); con eventos perdidos hay que reescanear todo; informa a nivel de directorio; los identificadores de evento persisten entre reinicios y permiten pedir "lo ocurrido desde X", con carácter orientativo **[V]**. Syncthing acumula 10 s los avisos, retrasa un minuto más los borrados y reescanea completo cada hora por defecto **[V]**.

**Análisis [E].**
- Un evento ocupa ~130 B (cabecera + ruta relativa en UTF-16). En 64 KB caben ~500. Descomprimir 50 000 archivos genera 150 000-200 000 eventos en segundos: **el desbordamiento es el caso normal**, no el raro.
- Escaneo completo sin cambios (solo enumerar y comparar tamaño y fecha): supongo 50 000-200 000 entradas/s en SSD con caché caliente y 2 000-10 000/s en disco mecánico en frío. 1 M de archivos: 5-20 s en SSD; 2-8 min en mecánico; 5-15 min en una Raspberry con disco USB.
- Cargar el catálogo entero en memoria para comparar: 1 M × ~150 B = 150 MB. Mejor recorrer carpeta a carpeta ordenando por `name_key`.
- El esquema **no guarda** fecha de modificación ni tamaño observados en disco (DUD-29), así que la "comparación barata" no tiene con qué comparar.
- Sin identificador del sistema de archivos, renombrar una carpeta de 100 000 archivos con la app cerrada se ve como 100 000 desapariciones y 100 000 apariciones, y emparejarlas por hash obliga a **releer todo el contenido** (DUD-28).

**Cambio recomendado (fase 1).**
1. Hilo dedicado que solo vacía el búfer hacia un **conjunto de rutas sucias** (sin duplicados); nunca una operación por evento.
2. Desbordamiento = reescanear el subárbol afectado, de inmediato. Tratarlo como camino principal y probarlo.
3. Tabla local `disk_state(file_id, fs_id, size, mtime_ns, checked_at)`, con `fs_id` = número de referencia de archivo en NTFS o inodo en APFS. Renombrados y movimientos se detectan por `fs_id` sin leer contenido; el hash queda como confirmación y como recurso en sistemas sin identificador estable.
4. Al arrancar, antes del escaneo completo: en macOS pedir a FSEvents los eventos desde el último identificador guardado; en Windows valorar el diario USN de NTFS (**no verificado en esta revisión**; añadir a las pruebas de concepto de la fase 0). El escaneo completo sigue existiendo como red de seguridad.
5. Intervalo de escaneo completo configurable; propuesta: cada 6 h y al arrancar, con prioridad de E/S baja.

**Criterio de salida propuesto.** Escaneo completo sin cambios: 100 000 entradas en menos de 10 s y 1 M en menos de 2 min (SSD de referencia, caché caliente), con menos de 200 MB de memoria. Prueba de pérdida de eventos: tras una ráfaga de 200 000 eventos, catálogo y disco coinciden sin esperar al escaneo periódico.

### ESC-11 — Ventana de estabilidad y archivos que no dejan de cambiar (Medio)

**Análisis.** "Unos segundos sin cambiar" no cubre:
- **Archivos que cambian continuamente**: `.pst` de Outlook, imágenes de máquinas virtuales, bases SQLite, logs. Nunca están estables, o lo están unos segundos entre escritura y escritura. Un `.pst` de 10 GB (binario por encima del umbral) obliga a releer 10 GB (≈1 min en mecánico) cada vez que se detecta un cambio.
- **Lectura durante la escritura**: el hash calculado no corresponde a ningún estado real del archivo.
- **Copias largas**: copiar 20 GB tarda minutos; algunas herramientas fijan la fecha al principio o reservan el tamaño final de antemano.

**Cambio recomendado (fase 1).**
1. Ventana de 2 s para archivos pequeños; para los grandes, además, comprobar que nadie lo tiene abierto para escritura (en Windows, intento de apertura sin compartir escritura).
2. Comprobar tamaño y fecha **antes y después** de leer; si cambiaron, descartar y reprogramar.
3. **Espera máxima** (propuesta: 5 min) tras la cual el archivo pasa a estado "cambia sin parar" visible en la interfaz, en vez de reintentarse en silencio.
4. **Intervalo mínimo entre relecturas proporcional al tamaño**: propuesta, no más de una relectura por cada 10 × (tiempo que costó leerlo).
5. Añadir a las exclusiones sugeridas: `*.pst`, `*.ost`, `*.vhdx`, `*.vmdk`, `*-wal`, `*-shm`, `*.lock`, `*.crdownload`, `*.part`.

### ESC-12 — Tamaño del catálogo y de la réplica (Medio)

**Estimación [E]** con los supuestos del principio, 1,5 versiones y 2 bloques por entrada de media:

| Entradas | `space.sqlite` sin log | con log | con historia de entradas (ESC-06) | Réplica en cada miembro | Catálogo completo por la red |
|---|---|---|---|---|---|
| 10 000 | ~10 MB | ~14 MB | ~16 MB | ~3 MB | 1-2 MB |
| 100 000 | ~100 MB | ~140 MB | ~160 MB | ~28 MB | 11-20 MB |
| 1 000 000 | ~1 GB | ~1,4 GB | ~1,6 GB | ~280 MB | 110-200 MB |
| 10 000 000 | ~10 GB | ~14 GB | ~16 GB | ~2,8 GB | 1,1-2 GB |

Desglose por entrada: 220 B (`entries`) + 345 B (1,5 × `versions`) + ~400 B (bloques y manifiestos) + 450 B (log). Con UUID como texto, +30-40 %.

**Observaciones.**
- El índice para "entradas con `changed_seq > N`" es `entries(changed_seq, file_id)`. La consulta cuesta O(log n + resultados). Como varias entradas pueden compartir `changed_seq` (DUD-12), el cursor de paginación debe ser el par `(changed_seq, file_id)`.
- Hace falta `(parent_id, name_key)` único parcial (`WHERE deleted = 0`) para INV-11 y para listar carpetas; ya está descrito.
- **Mover o renombrar una carpeta con 100 000 descendientes cambia 1 entrada** con el modelo `parent_id` (la carpeta). Es la mayor ventaja del modelo y conviene decirlo en 7.2. El precio: resolver una ruta son tantas búsquedas como niveles (~10), y ninguna tabla guarda rutas completas.
- En el miembro, `device.sqlite` mezcla en un solo archivo las réplicas de todos los espacios, la bandeja de salida, la caché y el log: **un solo escritor para todo**, y una resincronización de 1 M de entradas borra e inserta 1 M de filas en la base que también guarda las propuestas pendientes. `space_id` se repite en cada fila.

**Cambio recomendado (fase 3).** Una base por espacio remoto en el miembro (`replicas/<space_id>.sqlite`). La resincronización construye un archivo nuevo y lo cambia por el anterior de forma atómica, lo que además resuelve DUD-37. Guardar los identificadores como BLOB de 16 B y normalizar `author_device_id` a una tabla pequeña.

### ESC-13 — Resincronización completa (Medio)

**Análisis [E].**

| Entradas | Datos | Red (Gigabit / Wi-Fi bueno / Wi-Fi malo) | Inserción en el miembro (100 000-300 000 filas/s) |
|---|---|---|---|
| 100 000 | 11-20 MB | <1 s / <1 s / 4 s | <1 s |
| 1 000 000 | 110-200 MB | 2 s / 5 s / 40 s | 3-10 s |
| 10 000 000 | 1,1-2 GB | 20 s / 1 min / 7 min | 30-100 s |

Hasta 1 M de entradas es aceptable. El riesgo está en el anfitrión: para que el envío sea coherente hace falta una transacción de lectura abierta durante todo el envío. En modo WAL, un lector antiguo impide completar el checkpoint, y el rendimiento de lectura se degrada cuando el WAL crece **[V]**. Un miembro en Wi-Fi malo (7 min para 10 M) coincidiendo con una tormenta de escrituras hace crecer el WAL sin límite.

**Cambio recomendado (fase 3).**
- El anfitrión no mantiene la transacción mientras dura la red: vuelca la instantánea a un archivo temporal (1 M de entradas ≈ 150 MB, 2-5 s) y envía desde ahí. Varios miembros que resincronizan a la vez comparten el volcado.
- Una resincronización envía **solo entradas activas**, sin lápidas.
- Si un miembro atrasado tiene que recibir más de la mitad del catálogo, usar directamente el camino de resincronización.
- Límite de tiempo para cualquier transacción de lectura (propuesta: 5 s) y `wal_autocheckpoint` con vigilancia del tamaño del WAL.

**Criterio de salida propuesto.** Resincronización de 100 000 entradas en menos de 15 s y de 1 M en menos de 3 min en LAN Gigabit, mientras el anfitrión aplica 100 operaciones/s sin que el WAL supere 200 MB.

### ESC-14 — Empuje en vivo con N miembros (Medio)

**Qué dice el diseño.** 7.2: "el anfitrión empuja cada cambio nuevo por la misma conexión".

**Análisis.** El volumen no es el problema (50 000 cambios × 5 miembros × 200 B = 50 MB). Lo es el estado por miembro: si el anfitrión encola mensajes por conexión, un miembro lento (un iPhone suspendido, un portátil con mala cobertura) acumula memoria sin límite, y hay dos caminos de código (lotes al conectar, empuje después) que deben dar el mismo resultado.

**Cambio recomendado (fase 3).** El empuje es solo un aviso: "`seq` ahora es X". El miembro responde pidiendo "entradas con `changed_seq > last_seq`", que es la misma consulta que al conectar. El anfitrión no guarda nada por miembro salvo una marca de "hay novedades", agrupa avisos (uno cada 250 ms como máximo) y hay un único camino de código. Lotes de hasta 1 000 entradas o 256 KB, lo que llegue antes, con confirmación antes del siguiente.

### ESC-15 — Crecimiento con retención infinita (Medio)

**Análisis [E].**

| Patrón de uso | Crecimiento del almacén |
|---|---|
| 30 guardados/día de documentos Office de 2 MB (sin deduplicación, 6.1.1) | 60 MB/día ≈ 22 GB/año |
| Una presentación de 45 MB con autoguardado, 20 versiones/día | 900 MB/día ≈ 330 GB/año |
| Código y texto, 500 guardados/día de archivos de 20 KB | ~3 MB/día ≈ 1 GB/año |
| Artefactos de compilación sin excluir | Decenas de GB por semana (ESC-05) |

El criterio de la fase 1 "modificar diez veces desde su editor crea diez versiones" convierte cada Ctrl+S, y cada autoguardado, en una versión completa cuando el formato va comprimido. Además el almacén comparte volumen con los datos (D-11): cuando se llena, **fallan los guardados del usuario en sus propios programas**, fuera del control de la app. H-22 solo propone medir y mostrar.

**Cambio recomendado.**
1. **Reserva de espacio** (fase 1): por debajo de un umbral (propuesta: 5 % del volumen o 10 GB, lo mayor) la app deja de crear copias anticipadas y versiones de origen `disco`, lo avisa de forma permanente y lo registra. Ver DUD-32.
2. **Consolidación de versiones de origen `disco`** (decisión de autores, ver preguntas): dentro de una ventana (propuesta: 10 min) solo se conserva la última versión de cada archivo. No toca las versiones hechas a través de la app ni las de otros equipos.
3. Mostrar por espacio no solo el tamaño, sino **el ritmo** (GB/semana) y los 10 archivos que más historial acumulan.
4. Dejar previsto el mecanismo de purga y compactación aunque la política sea "todo" (ESC-04, ESC-07).

### ESC-16 — Archivos de decenas de GB (Medio)

**Análisis.**
- `staging\` está dibujado en `<datos de la app>` (normalmente `C:`). Si el espacio vive en otro volumen, el "renombrado atómico" del paso 4 de 6.4 es una **copia** de 20 GB entre discos, no atómica, y `C:` puede llenarse (DUD-01).
- Un archivo de texto o binario por encima del umbral "sigue teniendo versiones cuando se cambia a través de la app" (6.1). Eso obliga a trocear el contenido **anterior** (el que está en el árbol) justo antes de sustituirlo: 10 GB a 300-500 MB/s son 20-35 s de CPU, y en disco mecánico 2-3 min porque se lee y se escribe en el mismo disco **[E]**. Si eso ocurre dentro del escritor, bloquea el espacio (ESC-03).
- 7.3 dice que el anfitrión "verifica el hash completo antes de aplicarla": si se hace releyendo, son otros 2-3 min por cada 20 GB.

**Cambio recomendado (fase 1 para el troceo; fase 4 para subidas).** `staging` en el mismo volumen que la raíz (DUD-01). Hash verificado mientras se recibe. Archivado del contenido anterior fuera del escritor, tomando antes una referencia estable (tamaño, fecha, `fs_id`) y comprobándola al confirmar. Límite documentado y probado de tamaño de archivo (propuesta: 100 GB).

### ESC-17 — Transferencias (Medio)

**Análisis.**
- **Hashes por bloque de los assets.** 7.5 dice que la transferencia "va por bloques con hash", pero los assets no están troceados en el almacén. Para dar hashes por bloque de un vídeo de 50 GB el anfitrión tendría que leerlo entero antes de enviar el primer byte (≈5 min en disco mecánico).
- **Estado de reanudación.** No hay tabla para transferencias en curso en ninguno de los dos esquemas, ni caducidad de subidas a medias en `staging` del anfitrión: una subida abandonada de 30 GB se queda para siempre y no está claro si cuenta para la cuota.
- **Muchos archivos pequeños.** La descarga independiente (8.5) de una carpeta de 50 000 archivos, con una petición y una respuesta por archivo y 2-5 ms de ida y vuelta en Wi-Fi, son 100-250 s solo de latencia.
- **Wi-Fi.** 20 GB a 30 MB/s son 11 min; a 5 MB/s, 67 min. El portátil se suspenderá a mitad: la reanudación es el caso normal.
- **Archivo que cambia siempre** (7.5: "reintenta con la versión nueva"): un log que crece no termina de descargarse nunca.
- "TLS sobre TCP o QUIC" sigue abierto (DUD-36).

**Cambio recomendado (fase 3).**
1. Para contenido no troceado de más de 16 MB, guardar al calcular su hash una **lista de hashes de bloques fijos de 1 MiB** (50 GB → 1,6 MB de lista). Se obtiene en la misma pasada.
2. Tabla `transfers(transfer_id, dirección, file_id, content_hash, bitmap, bytes, updated_at)` en ambos lados; caducidad de `staging` a los 7 días sin actividad; lo que hay en `staging` cuenta para la cuota.
3. Transporte multiplexado con varias peticiones en vuelo; para archivos pequeños, agrupar muchos en una respuesta.
4. Concurrencia: 2-4 flujos por miembro; búferes acotados (propuesta: menos de 64 MB por transferencia).
5. Tras 3 reintentos por cambio durante la descarga, el anfitrión sirve desde una instantánea (copia a `staging`, o desde el almacén si existe la versión).
6. Límite de velocidad opcional para no saturar el Wi-Fi.

**Criterios de salida propuestos.** Archivo de 1 GB o más: al menos el 80 % del caudal del enlace medido con una herramienta de referencia. 10 000 archivos de 10 KB: al menos 500 archivos/s en LAN cableada. Transferencia de 50 GB con menos de 150 MB de memoria. Una reanudación repite como mucho 4 MiB.

### ESC-18 — Caché y edición remota (Bajo)

- Editar un archivo remoto de 1 GB puede ocuparlo **tres veces** en el miembro: caché, carpeta de trabajo y área de preparación con el contenido pendiente (DUD-17). En APFS se evita con clonado; en NTFS no hay clonado **[V: NTFS no tiene copia en escritura; el clonado de bloques de Microsoft está documentado para ReFS]**. Recomendación: al abrir para editar, mover (no copiar) de caché a carpeta de trabajo si el archivo no está fijado.
- Un archivo mayor que el tamaño máximo de la caché: comportamiento sin definir. Propuesta: se permite el exceso temporal y se desaloja en cuanto se cierra, con aviso.
- Fijar una carpeta: `cache.pinned` es por archivo. Hace falta una tabla de reglas de fijado por carpeta para que los archivos nuevos se fijen solos, y un límite: fijar 200 GB dispara 200 GB de descarga al conectar. Propuesta: confirmación con el tamaño y descarga con prioridad baja.

### ESC-19 — Log y `applied_ops` (Bajo)

- `log`: ~300 B por entrada. 1 M de operaciones = 300 MB. Verificar la cadena de hashes de 1 M de entradas: 2-5 s (lectura + BLAKE3) **[E]**; con firma por entrada, 1-3 min más (ESC-02).
- `applied_ops`: ~80-100 B por operación. 500 operaciones/día = 180 000/año ≈ 18 MB/año. No es un problema de tamaño; ver DUD-24 para la política.
- 9.5 registra **cada descarga** en el log del espacio: un miembro que recorre 5 000 fotos genera 5 000 escrituras por el escritor único, encadenadas y firmadas. Recomendación: las descargas van a un registro aparte, agrupadas (una entrada por lote o por minuto), fuera de la cola de operaciones.

### ESC-20 — SQLite (Medio)

**Datos.** WAL no funciona sobre sistemas de archivos en red y exige que todos los procesos estén en la misma máquina; un solo escritor a la vez; checkpoint automático a las 1 000 páginas; el rendimiento de lectura empeora si el WAL crece **[V]**. Máximo de páginas 4 294 967 294 (17,6 TB con páginas de 4 KB) y 10 bases adjuntas por defecto, 125 como máximo **[V]**.

**Análisis.**
- El tamaño máximo no es una restricción. Sí lo es que una base de varios GB en un archivo único se copia entera en cada copia de seguridad externa: otro motivo para no meter bloques dentro de `space.sqlite`.
- No se fija `synchronous`. Con `FULL`, ESC-01. Con `NORMAL` en WAL, entiendo que tras un corte de luz se pueden perder las últimas transacciones sin corromper la base (**no verificado en esta revisión**); eso es aceptable para origen `disco` (se vuelve a escanear) pero no para confirmar a un miembro que su propuesta está aplicada.
- Si la base vive en un disco externo, un tirón del cable a mitad de escritura depende del sistema de archivos. exFAT y FAT32 no tienen diario, ni identificadores de archivo estables, y FAT32 limita a 4 GB por archivo (**conocimiento general, no verificado en esta revisión**).
- Una base por espacio: cada una cuesta 3 descriptores, su caché de páginas, una tarea escritora y un vigilante. Con 10-30 espacios es irrelevante; con cientos, no. El límite de bases adjuntas impide consultas SQL entre espacios: la búsqueda global y la actividad global se hacen en la aplicación.

**Cambio recomendado (fase 0 documenta, fase 1 aplica).**
- `synchronous=FULL` para transacciones que confirman una propuesta de miembro o una intención; `NORMAL` admisible para lotes de origen `disco`. Confirmar la semántica exacta en la fase 0.
- **Sistemas de archivos admitidos para alojar un espacio**: NTFS y APFS (ext4 en el nodo). Rechazar al crear el espacio exFAT, FAT32 y unidades de red, con mensaje claro.
- Base, almacén y `staging` juntos en el volumen del espacio (DUD-01).
- Límite documentado: 32 espacios por anfitrión.

### ESC-21 — iPhone (Medio)

**Análisis.** Una réplica completa de 1 M de entradas son ~280 MB y 110-200 MB por la red en cada resincronización, y iOS solo deja trabajar con la app abierta (H-24). Una extensión de File Provider corre en un proceso aparte con muy poca memoria y comparte la base con la app (WAL lo permite: misma máquina **[V]**). Subir 2 000 fotos son 2 000 propuestas y, si se copian al área de preparación, las fotos ocupan el doble en el teléfono hasta entregarse.

**Cambio recomendado.** Reservar ya en la negociación de capacidades (fase 2) y especificar en la fase 3, aunque se use en la 7:
- **Catálogo perezoso**: el miembro pide "hijos de la carpeta P" y solo mantiene al día las carpetas visitadas y fijadas. Para que funcione hace falta un campo `children_seq` en cada carpeta (el `seq` del último alta, baja, renombrado o movimiento entre sus hijos directos): coste, una escritura más por operación.
- Las consultas de historial y papelera ya deben ser bajo demanda (DUD-34), lo que deja la réplica en "entradas activas".
- En iOS, el contenido pendiente de fotos se referencia en la fototeca en vez de copiarse, verificando el hash al enviar.
- Límite documentado: réplica completa hasta 100 000 entradas en móvil; por encima, catálogo perezoso.

### ESC-22 — Nodo 24/7 de poca potencia (Medio)

**Análisis [E].**
- **Tarjeta SD**: escritura aleatoria de pocos MB/s y desgaste. La base y el almacén deben ir en el disco de datos, nunca en la SD. Con DUD-01 resuelto sale solo.
- **CPU**: zstd y BLAKE3 en ARM rinden varias veces menos que en escritorio; con disco USB a 100-150 MB/s el disco sigue siendo el límite para assets, y la CPU para contenido versionado.
- **Concentración**: el nodo suma las entradas de todos los espacios. 10 espacios de 200 000 entradas son 2 M de entradas y ~3 GB de bases.
- **Vigilancia en Linux**: inotify necesita una vigilancia por directorio y tiene un límite configurable por usuario (**no verificado en esta revisión**); 100 000 directorios exigen subirlo y documentarlo.
- **Traspaso** (5.1): copiar un almacén de millones de archivos pequeños por red es lentísimo; con paquetes (ESC-04) son pocos archivos grandes.
- **Espejo**: la sincronización de estado de 7.2 no le basta. Un espejo que sirve lecturas e historial necesita `versions`, manifiestos, bloques y log: es decir, **historia**. El esquema lo permite si se cuida desde ahora: `versions` ya lleva `seq`, los manifiestos se direccionan por hash y el log tiene `id`; `entry_revs` (ESC-06) lleva `seq_from`. Todas se pueden replicar por rangos. Mantener esas tablas **solo de añadir** es lo que hay que preservar desde la fase 1.

**Cambio recomendado.** Añadir a "por definir antes de empezar" de la fase 6: hardware mínimo (propuesta: 4 núcleos ARM64, 4 GB de RAM, datos en SSD o HDD por USB 3, nunca SD), y objetivos reducidos para esa plataforma (la mitad del caudal de escritorio).

### ESC-23 — `lines_added` / `lines_removed` (Bajo)

`versions` guarda líneas añadidas y quitadas, lo que implica calcular un diff en **cada** versión de texto, dentro o cerca del escritor. Con el límite de 5 MB por archivo de texto el coste suele ser de milisegundos, pero un diff de dos archivos de 5 MB muy distintos puede tardar segundos. Recomendación: calcularlo fuera del escritor, con límite de tiempo (propuesta: 200 ms; si se supera, dejar los campos vacíos y calcularlos al abrir el historial). Además contradice en espíritu "el anfitrión nunca interpreta lo recibido" (9.1); conviene aclarar que un diff de texto acotado es la única excepción.

### ESC-24 — S-03 y S-04 miden la magnitud equivocada (Medio)

- **S-04** ("hasta cientos de miles de entradas") cuenta entradas vivas. Lo que crece sin límite es `entradas + versiones + lápidas + bloques + log`. Un espacio de 100 000 archivos vivos con 3 años de uso puede tener 2 M de versiones y 1 M de lápidas (ESC-05). Y "cientos de miles" se alcanza con un solo proyecto con `node_modules` o una fototeca familiar.
- **S-03** ("pocos dispositivos, pocos espacios") es razonable. Lo que falta es un supuesto sobre el **ritmo de cambios**: el diseño asume implícitamente pocos cambios por minuto, y las ráfagas de decenas de miles son habituales.

**Cambio recomendado (fase 0).** Sustituir S-04 por la tabla de límites de la sección "Límites y objetivos propuestos" y añadir un supuesto nuevo, S-07: "ráfagas de hasta 200 000 cambios en disco en un minuto deben absorberse sin pérdida y sin bloquear la interfaz más de 1 s".

---

# Parte B — Resolución de dudas

Lectura cruzada de los cuatro documentos. Cada duda indica qué dicen los documentos (con su sección), por qué es un problema, una resolución concreta y si es una **recomendación clara** (se puede aplicar sin más) o **requiere decisión** de los autores (hay opciones legítimas; la pregunta cerrada está en "Decisiones que necesitan a los autores"). Cuando una duda se apoya en un hallazgo de la Parte A, lo cita en vez de repetirlo.

Tipos: **contradicción** (dos textos dicen cosas incompatibles), **sin definir** (el caso existe y ningún texto dice qué pasa), **invariante** (un `INV-xx` que algún mecanismo viola o no garantiza), **fase** (alcance o criterios del plan de fases).

## Tabla de dudas

| ID | Tipo | Sección afectada | Título |
|---|---|---|---|
| DUD-01 | contradicción | 6.1, D-11, INV-12 | El almacén, `staging` y `space.sqlite` están dibujados en `<datos de la app>`, pero deben estar en el volumen del espacio |
| DUD-02 | contradicción | 6.1, 6.6, D-11, D-21, D-24 | La papelera de assets y archivos grandes no cabe en un almacén de bloques comprimidos |
| DUD-03 | contradicción | Fase 1, 6.3, D-21, guía 2.7 | "Veinte versiones de un texto de 100 MB" contradice los umbrales de 5 MB y 50 MB |
| DUD-04 | sin definir | 6.1, 6.3, D-21 | Archivos que cambian de categoría o cruzan los umbrales de 5 MB y 50 MB |
| DUD-05 | contradicción | Fase 1, 6.5, D-22 | "Borrar desde el Explorador… restaurar devuelve el archivo idéntico" es falso para assets y archivos grandes |
| DUD-06 | contradicción | H-23, 9.2, D-06, fase 5 | Copia de recuperación de la identidad frente a claves que no se pueden sacar del chip |
| DUD-07 | contradicción | D-21, D-24, 6.1 | "Clonado sin coste" no tiene sentido en un almacén de bloques comprimidos |
| DUD-08 | contradicción | 7.3, INV-10, H-21, fase 4 | Rechazos definitivos y reintentables: cuota y disco lleno sacan o no la propuesta de la bandeja |
| DUD-09 | sin definir | 7.4 | `put_version` sobre un archivo borrado: ruta ocupada, carpeta borrada, permiso `restaurar` |
| DUD-10 | sin definir | 6.7 | Protección de carpetas: herencia, movimientos y borrado de una carpeta que contiene protegidos |
| DUD-11 | sin definir | 7.3, H-18, 5.1 | Mensajes de protocolo que faltan |
| DUD-12 | sin definir | 2, 6.2, 7.2, 10 | Carpetas: `kind`, carpetas vacías, borrar, mover y restaurar una carpeta entera; `changed_seq` de los descendientes |
| DUD-13 | sin definir | 7.3, 10 | A la propuesta le faltan campos (destino, nombre, tipo, versión a restaurar) |
| DUD-14 | sin definir | 7.3, 7.4, 10 | Qué identificador de versión conoce el miembro: `version_id`, `base_version` o `version_no` |
| DUD-15 | sin definir | 6.2, 7.3 | `file_id` en un `create` propuesto: asignación y colisiones |
| DUD-16 | sin definir | 7.2, 7.3, 5.1, INV-10 | Propuestas en la bandeja cuando cambia la época |
| DUD-17 | sin definir | 8.1-8.4, D-20, D-23 | Carpeta de trabajo, caché, área de preparación y archivo de enviados: cuatro copias sin reglas comunes |
| DUD-18 | sin definir | 6.3, 6.5, 6.6, 10 | Qué es una versión cuyo contenido no se guardó, y cómo se "restaura" |
| DUD-19 | contradicción | 6.8, 8.5, D-25, fase 3 | Viaje en el tiempo y descarga de una revisión pasada para entradas sin contenido guardado |
| DUD-20 | sin definir | 9.4, 6.9 | Permisos: qué ve un miembro con `ver` sin `leer`, y qué permisos exige cada operación |
| DUD-21 | contradicción | 6.5, 6.7, fase 1 | Protecciones y aprobaciones cuando el origen es `disco` |
| DUD-22 | invariante | 6.7, 7.2, INV-08 | "Pausar la propagación" del freno para el origen `disco` frente a INV-08 |
| DUD-23 | fase | 6.6, H-26, 9.6, fases 1-5 | Funcionalidades de la arquitectura sin fase, y fases con funciones sin arquitectura |
| DUD-24 | sin definir | INV-07, 7.2, 10, D-12 | Si `applied_ops` y las lápidas se purgan, y cómo |
| DUD-25 | sin definir | Fase 1, 9.4 | Eliminar o abandonar un espacio; quitar un miembro de un espacio |
| DUD-26 | sin definir | 6.5, 10 | Raíz del espacio movida o renombrada; disco desconectado o con otra letra |
| DUD-27 | sin definir | 7.4, 6.8, 9.5 | Reloj y zona horaria: nombres de copias en conflicto, "fecha → revisión", marcas del log |
| DUD-28 | sin definir | 6.5, H-08 | Detección de renombrados por hash cuando no hay copia anticipada |
| DUD-29 | sin definir | 6.5, 10 | El esquema no guarda tamaño, fecha ni identificador observados en disco |
| DUD-30 | invariante | INV-11, 9.7, D-14, 6.5 | INV-11 y el conjunto portable de nombres no se pueden imponer a los cambios hechos en disco |
| DUD-31 | invariante | 4 | Resumen: invariantes que algún mecanismo viola o no garantiza |
| DUD-32 | invariante | 6.5, D-21, H-21, INV-04 | Disco lleno con origen `disco`: la protección de D-21 se pierde en silencio |
| DUD-33 | sin definir | 7.3, 8.3 | Muchas ediciones pendientes del mismo archivo en la bandeja |
| DUD-34 | sin definir | 7.2, 8.1, 9.4 | Papelera e historial en el miembro: qué guarda la réplica y qué se pide bajo demanda |
| DUD-35 | sin definir | 6.7, D-08 | Freno de cambios masivos: lo ya aplicado, deshacer una ráfaga, qué es un "origen" |
| DUD-36 | fase | 13, 6.3, 6.5, 9.2, 11, fase 0 | Decisiones "decididas" con parámetros abiertos |
| DUD-37 | invariante | 7.2, INV-08 | INV-08 no se cumple con lotes ordenados por `changed_seq` |
| DUD-38 | invariante | 6.4, 6.5, INV-04 | Una propuesta aplicada sobre un cambio en disco aún no reconciliado lo destruye |
| DUD-39 | fase | Fases 0-5 | Criterios de salida no comprobables o contradictorios |
| DUD-40 | contradicción | Guía, DECISIONES, ARQUITECTURA | Documentos desalineados entre sí |
| DUD-41 | sin definir | 9.7, D-14, 8.3, 8.5 | Longitud máxima de ruta sin fijar |

**Recuento:** 10 contradicciones, 22 sin definir, 6 de invariante, 3 de fase.

## Fichas

### DUD-01 — Almacén, `staging` y base fuera del volumen del espacio (contradicción)

**Qué dicen los documentos.** 6.1 dibuja `<datos de la app>\spaces\<space_id>\` con `space.sqlite`, `chunks\` y `staging\`, y a la vez dice que "el almacén debe estar en el mismo volumen que la raíz del espacio" (D-11). INV-12: el almacén no puede estar dentro de un espacio. 6.4 paso 4: el contenido nuevo "se coloca en la ruta real con un renombrado atómico" desde `staging\`. 9.6: la carpeta de datos de la app tiene permisos restringidos.

**Por qué es un problema.** `<datos de la app>` está normalmente en `C:`; un espacio en `F:` deja almacén y `staging` en otro volumen. Entonces el renombrado atómico es una copia no atómica (ESC-16), la papelera de assets deja de ser instantánea (D-11), `C:` se llena con el historial de `F:` y la base de un espacio vive separada de su almacén (un traspaso o una copia de seguridad "de la carpeta" queda incompleta). Además, si el usuario comparte la raíz de un volumen (`F:\`), cualquier carpeta interna del mismo volumen queda dentro del espacio y viola INV-12.

**Resolución propuesta.**
- Todo lo que pertenece a un espacio (base, almacén, `staging`, área de objetos enteros de DUD-02) va en `<raíz del volumen>\.atmosphere\spaces\<space_id>\`, con permisos restringidos como dice 9.6 y atributo oculto. En `<datos de la app>` (normalmente `C:`) solo queda `device.sqlite` y lo que es del dispositivo.
- Prohibido crear un espacio en la raíz de un volumen. Alternativa avanzada: el usuario elige otra carpeta del mismo volumen, fuera de cualquier espacio, y la app lo comprueba (mismo identificador de volumen).
- Escribir en 6.1 que el directorio del espacio es **portable**: contiene todo lo necesario para reabrirlo (base, almacén, marcador con `space_id` y `epoch`). Esto simplifica el traspaso (5.1), DUD-25 y DUD-26.
- En macOS, el equivalente es `<punto de montaje>/.atmosphere/`; en el volumen del sistema, una carpeta dentro de la biblioteca del usuario sirve porque comparte volumen con su carpeta personal.

**Naturaleza.** Requiere decisión (dónde exactamente; recomendación: raíz del volumen y prohibir espacios en la raíz). Relación: ESC-16, ESC-20, ESC-22.

### DUD-02 — Papelera de assets y archivos grandes en un almacén de bloques (contradicción)

**Qué dicen los documentos.** 6.1: los assets "solo entran [en el almacén] cuando se envían a la papelera" y enviar un asset a la papelera "es un renombrado instantáneo y atómico, no una copia" (D-11). El mismo diagrama: "no hay carpeta de papelera: es una vista". 6.1.1 y D-24: el almacén son bloques troceados, direccionados por hash y comprimidos. 6.6: borrar "mueve el contenido al almacén". 6.1: un texto o binario por encima del umbral "sigue teniendo versiones cuando se cambia a través de la app".

**Por qué es un problema.** Un renombrado no convierte un vídeo de 4 GB en bloques comprimidos; trocearlo y comprimirlo es leerlo y escribirlo entero (minutos), justo lo que D-11 quería evitar. Y un archivo renombrado a algún sitio del almacén no es "una vista": es una carpeta de papelera con otro nombre. Lo mismo ocurre con la versión anterior de un archivo grande sustituido desde la app (ESC-16).

**Resolución propuesta.** Dos formas de guardar contenido, explícitas en el esquema:
- **Bloques** (`chunks`/paquetes, ESC-04): texto y binarios por debajo del umbral.
- **Objetos enteros** (`whole\<content_hash>`): el archivo tal cual, sin trocear ni comprimir, llevado allí por renombrado. Se usa para: asset enviado a la papelera o sustituido (6.9), y versión anterior de un archivo por encima del umbral sustituido o borrado a través de la app.
- `versions` gana `storage ∈ {chunks, whole, none}` (ver DUD-18). La papelera sigue siendo una vista: lista entradas borradas; su contenido está en `chunks` o en `whole` según el caso.
- El hash del objeto entero se conoce de antes (catálogo) y se comprueba al restaurar, no al enviar a la papelera, para que el envío siga siendo instantáneo. Si al restaurar no coincide, se avisa (el archivo se modificó entre la última lectura y el borrado).
- Dos objetos enteros con el mismo hash (la misma foto borrada dos veces) se guardan una vez.

**Naturaleza.** Recomendación clara. Relación: ESC-04, ESC-16; DUD-07, DUD-18.

### DUD-03 — "Veinte versiones de un texto de 100 MB" (contradicción)

**Qué dicen los documentos.** Criterio de la fase 1: "Veinte versiones de un archivo de texto de 100 MB con cambios pequeños ocupan en el almacén poco más que una sola". 6.3: un texto de más de 5 MB se trata como binario. 6.1 y D-21: por encima de 50 MB no hay copia anticipada y los cambios en disco no se versionan. Guía 2.7: "CSV grande, 100 MB → poco más que una copia comprimida".

**Por qué es un problema.** En la fase 1 no hay miembros ni editor dentro de la app: **todo cambio de contenido llega por el disco**. Un archivo de 100 MB modificado desde un editor no genera ninguna versión recuperable (6.5), así que el criterio no se puede cumplir. Además "poco más que una sola" no es medible (DUD-39).

**Resolución propuesta.** Reescribir el criterio: "Veinte versiones de un archivo de texto de 40 MB (se trata como binario por superar 5 MB y tiene copia anticipada por no superar 50 MB), modificado desde un editor con cambios de pocas líneas: el almacén crece menos de 5 MB por las 19 versiones posteriores a la primera, y cada versión se reconstruye con su hash." Con bloques de media 64 KB (ESC-04), cada versión añade 1-3 bloques. Corregir la fila de la guía 2.7 para que diga que la cifra vale para cambios hechos a través de la app o por debajo del umbral.

**Naturaleza.** Recomendación clara.

### DUD-04 — Archivos que cambian de categoría o cruzan umbrales (sin definir)

**Qué dicen los documentos.** 6.3: la categoría se decide por el contenido real; texto de más de 5 MB o codificación no reconocida → binario; los assets no tienen versiones. 6.1: el umbral de archivo grande (50 MB, configurable por espacio). `entries.category` es un valor por entrada.

**Por qué es un problema.** Los casos frecuentes no tienen regla: un log que pasa de 4 a 6 MB, un CSV que cruza 50 MB y vuelve a bajar, un `.txt` sustituido por un PDF con el mismo nombre (texto → binario), un binario convertido en asset por contenido (un `.dat` que en realidad es un vídeo), una foto renombrada a `.txt` (extensión y contenido dejan de coincidir → "sospechoso"), o un cambio del umbral del espacio. Cada uno decide si hay historial, copia anticipada y pregunta de colisión.

**Resolución propuesta.**
- **La categoría es de cada versión** (`versions.category`); la de la entrada es la de su versión actual. Lo que decide si se guarda una versión es la categoría **del contenido nuevo**.
- Texto ↔ binario: el `file_id` y el historial continúan; solo cambia si hay diff de líneas (que se ofrece cuando ambas versiones comparadas son texto).
- Versionable → asset: la entrada conserva su historial anterior; las versiones nuevas se registran con `storage = none`. La pregunta de 6.9 solo se hace si **el contenido existente y el nuevo** son assets.
- Asset → versionable: empieza a versionarse con la primera versión versionable (y su copia anticipada).
- Cruzar 50 MB hacia arriba: la última versión por debajo del umbral ya está en el almacén; la nueva no se copia. Hacia abajo: se toma la copia anticipada en ese momento.
- Cambiar el umbral de un espacio no es retroactivo hacia abajo (lo ya guardado se queda); hacia arriba, ofrecer un trabajo en segundo plano que copie los archivos que pasan a estar protegidos, con estimación de espacio.
- Renombrar no recalcula la categoría (no cambia el contenido); la marca "sospechoso" sí se recalcula y se muestra.

**Naturaleza.** Recomendación clara.

### DUD-05 — Borrado desde el Explorador y restauración "idéntica" (contradicción)

**Qué dicen los documentos.** Criterio de la fase 1: "Borrar desde el Explorador envía a la papelera, y restaurar devuelve el archivo idéntico". 6.5: un asset borrado desde el Explorador va a la papelera del sistema, no a la de Atmosphere; un archivo por encima del umbral pierde su contenido anterior. D-22 lo acepta.

**Por qué es un problema.** El criterio solo es cierto para texto y binarios bajo el umbral. Tal como está, o falla, o empuja a implementar copia anticipada de assets, que D-13 y D-22 descartan.

**Resolución propuesta.** Dividir el criterio: (a) texto y binario bajo el umbral: restaurar devuelve el archivo idéntico (hash); (b) asset o archivo grande borrado desde el Explorador: la entrada aparece en la papelera de Atmosphere marcada "contenido no conservado", con su hash, tamaño y fecha, sin opción de restaurar, y la actividad lo registra. Mismo tratamiento para "sobrescrito" (ya está como criterio).

**Naturaleza.** Recomendación clara. Relación: DUD-18.

### DUD-06 — Copia de recuperación frente a claves no exportables (contradicción)

**Qué dicen los documentos.** 9.2: la clave privada, preferentemente "ligada al hardware…: no se puede copiar fuera del equipo ni siquiera con acceso de administrador". H-23 y fase 5: "copia de recuperación exportable (identidad y catálogos)"; criterio: "un equipo reinstalado recupera su identidad… y sus miembros lo reconocen". D-06: "Si un equipo se reinstala, pierde su identidad… salvo que se haya exportado una copia de recuperación".

**Por qué es un problema.** Si la clave está en TPM o Secure Enclave, no se puede exportar: Apple documenta que el Secure Enclave no tiene forma de sacar ni introducir claves en claro **[V]**. Si se hace exportable, se renuncia a la protección por hardware. Y una identidad exportada y reimportada en un segundo equipo mientras el primero sigue vivo da dos dispositivos con el mismo ID: dos anfitriones del mismo espacio (INV-01) y dos cadenas de log que divergen.

**Resolución propuesta.** La recuperación no es exportar la clave, sino **sucesión**:
- Al instalar se genera también una **clave de recuperación** en software, que se muestra o se guarda una vez fuera del equipo (papel, gestor de contraseñas) y no se queda en él.
- La clave de identidad (en hardware) va certificada por la de recuperación.
- Tras reinstalar, el equipo genera una identidad nueva y la clave de recuperación firma un **certificado de sucesión** "el dispositivo X pasa a ser Y". Los pares lo aceptan, revocan X y conservan permisos e historial. Un X que reaparezca está revocado: no hay dos anfitriones.
- La "copia de recuperación" de catálogos se vuelve innecesaria si se adopta DUD-01: el directorio del espacio ya contiene su base.

**Naturaleza.** Requiere decisión (sucesión con clave de recuperación / claves en software exportables / sin recuperación). Relación: DUD-31 (INV-01).

### DUD-07 — "Clonado sin coste" frente a bloques comprimidos (contradicción)

**Qué dicen los documentos.** D-21 (registro, sección 13): "Clonado sin coste donde el sistema de archivos lo permita". D-24 y 6.1.1: la copia de la versión actual se guarda troceada y comprimida.

**Por qué es un problema.** Clonar (copia en escritura) solo sirve para copiar un archivo entero dentro del mismo volumen. No hay nada que clonar en un almacén de bloques comprimidos. En Windows, además, el clonado de bloques documentado es solo de ReFS, no de NTFS **[V]**.

**Resolución propuesta.** Retirar la frase de D-21. Mover la idea al área de objetos enteros (DUD-02): en APFS (y en ReFS, si algún día se admite) llevar un objeto al área se puede hacer clonando en vez de renombrando cuando el original debe seguir en su sitio. En NTFS no aplica.

**Naturaleza.** Recomendación clara.

### DUD-08 — Rechazos definitivos y reintentables (contradicción)

**Qué dicen los documentos.** 7.3, estados: "rechazada (motivo) → permisos, cuota, ruta inválida, época". INV-10: la propuesta sale de la bandeja cuando el anfitrión la rechaza "de forma definitiva". H-21: "Si el disco se llena, la propuesta se rechaza y se queda en la bandeja del miembro". Criterio de la fase 4: "Superar la cuota o llenar el disco rechaza la propuesta sin perder el cambio en el miembro".

**Por qué es un problema.** No se dice qué rechazos son definitivos. Si la cuota lo es, la propuesta sale de la bandeja y, sin D-23, su contenido se pierde; si no lo es, el estado "rechazada" de 7.3 es incorrecto. Además, incluso un rechazo legítimo (permisos) no debería borrar en silencio el trabajo del usuario.

**Resolución propuesta.**
- **Retenida** (se queda en la bandeja, con motivo, y se reintenta sola o a petición): cuota, disco lleno, archivo en uso, cuarentena del freno, pendiente de aprobación, anfitrión con el espacio no disponible (DUD-26), época cambiada (DUD-16).
- **Rechazo definitivo** (sale de la bandeja): sin permiso, ruta o nombre inválidos, `file_id` duplicado (DUD-15), firma inválida, retirada por el usuario.
- En un rechazo definitivo con contenido, el contenido pasa a una carpeta local de **"cambios no entregados"** visible para el usuario y no se borra sin su acción. Añadir esa frase a INV-10.

**Naturaleza.** Recomendación clara.

### DUD-09 — `put_version` sobre un archivo borrado (sin definir)

**Qué dicen los documentos.** 7.4: "`put_version` sobre un archivo borrado: la modificación gana: el archivo se restaura con el contenido propuesto". 9.4: restaurar requiere el permiso `restaurar`.

**Por qué es un problema.** Faltan los casos que lo hacen difícil: (a) la ruta original ya está ocupada por otra entrada creada después del borrado; (b) el archivo se borró como parte de una carpeta (DUD-12); (c) el autor tiene `escribir` pero no `restaurar`; (d) la entrada se purgó.

**Resolución propuesta.** (a) Se restaura con nombre de conflicto en la misma carpeta (regla de DUD-27). (b) Se restaura la cadena mínima de carpetas antecesoras (solo las carpetas, no sus otros hijos). (c) Basta `escribir`: no se recupera contenido antiguo, se conserva contenido nuevo; el log lo anota como "restaurado por modificación". (d) Si la entrada ya no existe, se trata como `create` en la ruta que conocía el miembro.

**Naturaleza.** Recomendación clara.

### DUD-10 — Protección de carpetas (sin definir)

**Qué dicen los documentos.** 6.7: "Entrada protegida: marca sobre un archivo o carpeta. Los borrados y sustituciones propuestos por miembros quedan en espera". DECISIONES D-08 solo menciona borrados.

**Por qué es un problema.** No se dice si la marca de una carpeta protege a sus descendientes, si mover un archivo protegido fuera de su carpeta (o mover la carpeta) requiere aprobación, ni qué pasa al borrar una carpeta no protegida que **contiene** un archivo protegido: con la lápida de carpeta de DUD-12, ese borrado eliminaría el protegido sin aprobación. Un miembro malicioso tiene un atajo: mover el protegido a otra carpeta y borrarla.

**Resolución propuesta.**
- La marca de una carpeta protege todo su subárbol (se comprueba subiendo por los antecesores: O(profundidad)).
- Requieren aprobación, si los propone un miembro: borrar o sustituir una entrada protegida o con un antecesor protegido; **borrar una carpeta que contiene entradas protegidas**; mover una entrada protegida, o una carpeta que las contiene, fuera de su subárbol protegido.
- Para lo tercero hace falta saber si una carpeta contiene protegidos sin recorrerla: tabla `protected(file_id)` (normalmente pocas filas) y comprobar si alguno desciende de la carpeta afectada, O(protegidos × profundidad).
- Igualar el texto de D-08 al de 6.7 ("borrados y sustituciones").

**Naturaleza.** Recomendación clara.

### DUD-11 — Mensajes de protocolo que faltan (sin definir)

**Qué dicen los documentos.** 7.2 define `HELLO`, lotes y `ACK`; 7.3, la entrega de propuestas. H-18: "el miembro puede retirarlo". Fase 4: "ambos autores reciben aviso" en un conflicto. 5.1: anuncio firmado del nuevo anfitrión.

**Por qué es un problema.** Varias funciones descritas no tienen mensaje: retirar una propuesta en espera; comunicar más tarde el resultado de una aprobación; avisar al autor cuya versión **ganó** un conflicto (7.4 solo avisa al que llegó tarde, el criterio de la fase 4 pide avisar a los dos); comprobación previa antes de subir (ESC-03); cambio de época o de anfitrión; espacio retirado o acceso revocado (DUD-25); espacio pausado o no disponible (DUD-22, DUD-26); consultas de historial y papelera (DUD-34); catálogo perezoso (ESC-21).

**Resolución propuesta.** Añadir a la fase 0 un catálogo de mensajes con su bandera de capacidad: `WITHDRAW`, `OP_RESULT` (asíncrono, también para aprobaciones), `NOTICE` (conflicto, aprobación, pausa, espacio retirado), `PREFLIGHT`, `EPOCH_CHANGED`/`HOST_MOVED`, `SPACE_STATE` (activo, pausado, no disponible, retirado), `HISTORY_QUERY`, `TRASH_QUERY`, `LIST_CHILDREN`. Los avisos van también a la actividad del anfitrión, que se lee al conectar, para no depender de que el miembro esté conectado en ese momento.

**Naturaleza.** Recomendación clara.

### DUD-12 — Carpetas (sin definir)

**Qué dicen los documentos.** 2: el catálogo lista "archivos y carpetas". 10: `entries(…, parent_id, …, kind, …)`. 6.2 habla solo de archivos. 7.2: `changed_seq` cambia con "alta, nueva versión, renombrado, movimiento, borrado, cambio de protección". 7.3: los tipos de operación no incluyen nada propio de carpetas.

**Por qué es un problema.** Nada dice si una carpeta es una entrada con `file_id`, si se registran las carpetas vacías, ni qué hace borrar, mover o restaurar una carpeta con 100 000 descendientes. La elección tiene consecuencias en todo lo demás: papelera, INV-11, sincronización, viaje en el tiempo y protecciones (DUD-10).

**Resolución propuesta.**
- Una carpeta es una entrada `kind = dir` con `file_id`, sin versiones de contenido. Las carpetas vacías se registran y se sincronizan.
- **Mover o renombrar una carpeta**: cambia una sola entrada; los descendientes no cambian su `changed_seq` porque su `parent_id` sigue siendo el mismo (ESC-12). Escribirlo en 7.2: la réplica se basa en `parent_id`, nunca en rutas.
- **Borrar una carpeta** (recomendado: **lápida solo en la carpeta**): una operación y un `seq`; los descendientes no cambian. "Activa" pasa a significar "no borrada y sin antecesor borrado". La papelera muestra la carpeta como un elemento con su recuento. INV-11 se mantiene, porque la unicidad es por carpeta padre. El miembro, al recibir la lápida, oculta el subárbol y desaloja su caché recorriéndolo localmente.
- **Restaurar una carpeta**: quita la lápida de la carpeta (O(1)); vuelven los descendientes que estaban activos cuando se borró; los que ya se habían borrado antes siguen en la papelera porque tienen su propia lápida anterior. Si el nombre está ocupado, regla de DUD-27.
- **Restaurar un archivo de una carpeta borrada**: restaura la cadena mínima de antecesores (DUD-09).
- **Borrar una carpeta desde el Explorador**: el reconciliador lo agrupa en una sola operación sobre la carpeta (antes de tratar cada desaparición por separado). Lo que había dentro se conserva según DUD-18 (assets y archivos grandes: no).
- Una ruta que pasa de archivo a carpeta (o al revés) es un borrado y un alta.
- La alternativa (lápida en cascada sobre cada descendiente) hace que 100 000 entradas compartan un mismo `changed_seq`, viajen a cada miembro y ocupen 100 000 filas de historia. Incluso con la opción recomendada, una operación puede tocar dos entradas (sustituir un asset: el viejo a la papelera y el nuevo creado), de ahí el cursor `(changed_seq, file_id)` de ESC-12.

**Naturaleza.** Recomendación clara (con alternativa documentada). Relación: ESC-06, ESC-12; DUD-09, DUD-10.

### DUD-13 — Campos que faltan en la propuesta (sin definir)

**Qué dicen los documentos.** 7.3 enumera `op_id`, `space_id`, `epoch`, `type`, `file_id`, `base_version`, `content_hash`, `size`, `on_collision`, `depends_on`, `created_at`, `signature`. La tabla `outbox` de 10 tiene además `state` y `reason`, pero no `epoch`, `size` ni `on_collision`.

**Por qué es un problema.** Con esos campos no se puede expresar: dónde se crea un archivo y con qué nombre (`create`), a dónde se mueve o cómo se llama ahora (`rename`/`move`), si se crea una carpeta o un archivo, qué versión se quiere recuperar (`restore` de una versión) o qué entrada de la papelera (`restore` de un borrado), ni con qué nombre se restaura si el original está ocupado.

**Resolución propuesta.** Campos por tipo (el resto, como en 7.3):

| Tipo | Campos propios |
|---|---|
| `create` | `file_id` (DUD-15), `kind`, `parent_id`, `name`, `content_hash` y `size` si es archivo, `on_collision` si es asset |
| `put_version` | `file_id`, `base_version` (DUD-14), `content_hash`, `size` |
| `move` (sustituye a `rename` y `move`) | `file_id`, `new_parent_id`, `new_name`, `base_entry_seq` (el `changed_seq` que vio el miembro, solo informativo) |
| `delete` | `file_id`, `base_version` (archivos) o `base_entry_seq` (carpetas) |
| `restore` | `file_id`, y `version_id` si es volver a una versión; opcional `target_parent_id`/`target_name` si se restaura en otro sitio |

Comunes nuevos: `op_seq` (contador por dispositivo, para DUD-24), `author_device_id`, certificado de clave de operación (ESC-02). Alinear la tabla `outbox` de 10 con esta lista. Un único tipo `move` para renombrar y mover simplifica permisos (los dos son `organizar`) y conflictos (7.4 los trata igual).

**Naturaleza.** Recomendación clara.

### DUD-14 — Qué identificador de versión conoce el miembro (sin definir)

**Qué dicen los documentos.** 10: `entries.current_version_id`; `versions(version_id, file_id, version_no, …)`; en el miembro `remote_entries.version_id` y `outbox.base_version`. 7.4: hay conflicto cuando "`base_version` ya no es la versión actual". 6.3: los assets no tienen versiones. Guía 4: "sobre qué versión se trabajó (la 7)".

**Por qué es un problema.** Hay tres candidatos (`version_id`, `version_no` y `content_hash`) y no se dice cuál es `base_version`. Si los assets no tienen filas en `versions`, `current_version_id` es nulo para ellos y un `delete` de un asset no tiene base. Usar el hash falla en el caso A→B→A (dos cambios que vuelven al contenido de partida pasan por "sin cambios"). Y una cadena de propuestas del mismo miembro (crear y luego editar sin conexión) tiene una base que aún no existe en el anfitrión.

**Resolución propuesta.**
- **Todo cambio de contenido de cualquier categoría crea una fila en `versions`**, también los de assets (con `storage = none`, DUD-18). Así toda entrada de archivo tiene versión actual.
- `version_id`: identificador opaco que asigna el anfitrión (entero de la tabla), único en el espacio. Es lo que viaja en `remote_entries.version_id` y lo que se usa como `base_version`.
- `version_no`: solo para mostrar ("v7"), contador por archivo.
- `content_hash` sirve para verificar y deduplicar, nunca como base.
- Base de una propuesta encadenada: `pending:<op_id>`; el anfitrión la resuelve al aplicar, con `depends_on`.

**Naturaleza.** Recomendación clara.

### DUD-15 — `file_id` en un `create` propuesto (sin definir)

**Qué dicen los documentos.** 6.2: `file_id` es un UUID interno. 7.3: "en `create` lo genera el miembro". 6.9: "Sustituir": el nuevo ocupa la ruta "como archivo nuevo (`file_id` nuevo)".

**Por qué es un problema.** Una colisión accidental entre UUID aleatorios es despreciable, pero un miembro defectuoso o manipulado puede enviar un `create` con el `file_id` de una entrada existente (activa o en la papelera) y engancharse a su historial, o reutilizar uno de otro espacio. Tampoco se dice qué `file_id` tiene la copia en conflicto que resulta de un `create` sobre una ruta ocupada, ni qué pasa con las propuestas que dependen de un `create` resuelto como "omitir".

**Resolución propuesta.**
- El anfitrión rechaza de forma definitiva un `create` cuyo `file_id` ya existe en el espacio en cualquier estado, salvo que sea la misma propuesta reenviada (mismo `op_id`, INV-07).
- La entrada creada conserva el `file_id` del miembro también si acaba como copia en conflicto o "conservar ambas", para que sus propuestas dependientes (`depends_on`) sigan apuntando a ella.
- Con `on_collision = skip`, el `create` se confirma como "omitido" y las propuestas que dependen de él se rechazan con ese motivo.
- UUID versión 7 (ordenado por tiempo) en vez de versión 4: mismas garantías y mejor localidad en los índices de SQLite.

**Naturaleza.** Recomendación clara.

### DUD-16 — Propuestas en la bandeja cuando cambia la época (sin definir)

**Qué dicen los documentos.** 7.2: época distinta → `RESYNC`. 7.3: las propuestas llevan `epoch` y pueden rechazarse por "época". INV-10: salen de la bandeja si se rechazan de forma definitiva. 5.1: traspaso con época nueva. H-17: restauración desde copia.

**Por qué es un problema.** Tras restaurar el anfitrión desde una copia, todas las propuestas pendientes de todos los miembros llevan la época antigua. Si "época" es un rechazo definitivo, se borran de las bandejas (H-06 dice justo lo contrario: lo pendiente no se pierde). Peor: las propuestas que el anfitrión aplicó **después** de la copia y antes del fallo ya salieron de las bandejas, y la restauración las ha perdido sin que nadie lo sepa.

**Resolución propuesta.**
- "Época" es motivo de **retención**, no de rechazo (DUD-08).
- Tras `RESYNC`, el miembro **rebasa** cada propuesta: si su `file_id` y su `base_version` existen en el catálogo nuevo, la vuelve a emitir con la época nueva (nuevo `op_id`, nueva firma); si no, la convierte en `create` en la ruta que conocía, que el anfitrión resolverá como copia en conflicto si hace falta. Nunca se descarta contenido.
- **Huecos tras restaurar:** en el `HELLO` el miembro indica el último `seq` que el anfitrión le confirmó para sus propias propuestas. Si es mayor que el `seq` de la copia restaurada, el miembro sabe qué cambios suyos se perdieron. Con el archivo de enviados (D-23) puede ofrecer volver a proponerlos. Este es un argumento fuerte a favor de D-23.
- En el traspaso (5.1) el anfitrión antiguo entrega su `applied_ops` al nuevo, de modo que las propuestas reenviadas se reconocen y no hace falta rebasarlas.

**Naturaleza.** Rebasar: recomendación clara. Volver a proponer desde el archivo de enviados: requiere decisión (automático con revisión o manual). Relación: DUD-08.

### DUD-17 — Carpeta de trabajo, caché, área de preparación y archivo de enviados (sin definir)

**Qué dicen los documentos.** 8.1: el miembro guarda réplica, bandeja con "el contenido asociado, en un área de preparación", caché y log. 8.2: caché con fijado y desalojo; "lo que tiene cambios pendientes nunca se desaloja". 8.3: la carpeta de trabajo, donde Atmosphere "descarga" y "vigila". 8.4: archivo de enviados con su propio límite.

**Por qué es un problema.** Son cuatro sitios con contenido del mismo archivo y ninguna regla dice cuál es la fuente de cada cosa: si la carpeta de trabajo es la caché, si la propuesta apunta al archivo de la carpeta de trabajo (que Word sigue escribiendo) o a una copia, quién limpia la carpeta de trabajo, qué ocurre si llega una versión nueva del anfitrión con el archivo abierto, y cuántas copias ocupa un archivo de 1 GB (hasta cuatro; ESC-18 cuenta tres).

**Resolución propuesta.** Un único almacén local de contenido por hash (`blobs\`) y **papeles** que lo referencian:

| Papel | Qué es | Se desaloja | Notas |
|---|---|---|---|
| Caché | Versión descargada | Sí, por antigüedad de uso | |
| Fijado | Caché que no se desaloja y se actualiza al conectar | No | Reglas por carpeta (ESC-18) |
| Pendiente | Contenido de una propuesta de la bandeja | No, hasta que sale de la bandeja (INV-10) | **Instantánea inmutable**: se toma del archivo de trabajo al detectar un guardado estable; nunca se apunta al archivo vivo |
| Enviado | Contenido de una propuesta ya aplicada (D-23) | Sí, con su propio presupuesto | |
| Copia de trabajo | Archivo materializado en la carpeta de trabajo para que lo abra otro programa | Cuando se cierra y su propuesta está aplicada | No es un blob: es el único duplicado necesario. Se crea copiando (o clonando en APFS), nunca con enlace duro, porque el editor lo modificaría en sitio |

Reglas: una propuesta entregada convierte su blob de "pendiente" en "enviado" (o en caché) sin copiar. Si llega una versión nueva con la copia de trabajo abierta, la copia no se toca: se marca "desactualizada" y un guardado posterior se propone sobre la base antigua (conflicto según 7.4). Al arrancar, la app compara los hashes de las copias de trabajo con su base por si se editaron con la app cerrada.

**Naturaleza.** Recomendación clara. Relación: ESC-18.

### DUD-18 — Versiones sin contenido guardado (sin definir)

**Qué dicen los documentos.** 6.3: los assets no tienen versiones. 6.5 y D-22: un asset o un archivo grande sobrescrito o borrado en disco "no es recuperable"; "queda registrado su hash". 6.6: "restaurar la v3 crea una v6 con el contenido de la v3". 10: `versions` no indica si el contenido existe.

**Por qué es un problema.** Hay entradas con historia pero sin contenido: assets sustituidos en disco, archivos grandes cambiados desde un editor, contenido cuya copia falló por disco lleno (DUD-32). La interfaz de historial y de restauración no sabe distinguirlos, y "restaurar" fallaría al reconstruir.

**Resolución propuesta.**
- `versions.storage ∈ {chunks, whole, none}` (DUD-02). `none` = se sabe que existió (hash, tamaño, fecha, origen) pero no se conserva.
- Historial: las versiones `none` se muestran con "contenido no conservado" y el motivo. "Restaurar" y "comparar" no se ofrecen para ellas.
- Antes de declarar un contenido irrecuperable, buscarlo por hash en todo el espacio: puede estar en el árbol actual (el asset no cambió desde entonces), en la papelera o en otro archivo (copia). Si existe, se puede restaurar aunque su propia versión sea `none`.
- Assets: "volver a una versión anterior" no existe (D-13); lo que existe es restaurar desde la papelera lo que "Sustituir" envió allí (`whole`).

**Naturaleza.** Recomendación clara. Relación: DUD-02, DUD-19, DUD-32.

### DUD-19 — Viaje en el tiempo y descarga de una revisión pasada sin contenido (contradicción)

**Qué dicen los documentos.** 6.8: el estado en la revisión N es "para cada archivo, su última versión con `seq ≤ N`". 8.5 paso 2: la copia corresponde a "un estado concreto de la carpeta… Para lo que no tenga versión guardada (assets que cambien a mitad), se descarga lo actual y se avisa". 8.5 paso 4: se puede pedir una revisión pasada. Fase 3: "Modificar el original durante una descarga independiente no produce una copia mezclada" y "produce una carpeta idéntica al original en la revisión elegida… sin archivos añadidos por la app".

**Por qué es un problema.** Dos contradicciones. (1) 8.5 admite descargar "lo actual" de un asset que cambió, lo que **es** una copia mezclada, y el criterio de la fase 3 lo prohíbe. (2) En una revisión pasada, los assets y archivos grandes que cambiaron después no tienen el contenido de entonces: la copia no puede ser "idéntica al original en la revisión elegida". Además ESC-06 muestra que hoy ni siquiera se puede reconstruir la estructura de la revisión.

**Resolución propuesta.**
- Para cada entrada de la revisión: si el contenido de esa versión está disponible (por su `storage` o por hash, DUD-18), se descarga; si no, **se omite** y se informa en la interfaz al terminar (lista de omitidos con motivo). No se añade ningún archivo de aviso a la carpeta, para respetar "sin archivos añadidos por la app".
- Para assets que cambian durante una descarga de la revisión actual: se omite el archivo y se ofrece reintentar, en vez de mezclar.
- Reescribir los criterios de la fase 3: "idéntica en la revisión elegida para todas las entradas con contenido conservado; las demás se listan como omitidas" y "nunca se mezclan contenidos de revisiones distintas".
- Viaje en el tiempo (vista): las entradas con contenido no conservado aparecen, con metadatos y la marca "no conservado".

**Naturaleza.** Omitir frente a abortar: requiere decisión (recomendación: omitir y listar). Relación: ESC-06, DUD-18.

### DUD-20 — Permisos: `ver` sin `leer` y requisitos de cada operación (sin definir)

**Qué dicen los documentos.** 9.4: `ver` = recibir el catálogo; `leer` = descargar contenido y versiones anteriores; `escribir`, `organizar`, `borrar`, `restaurar`. 9.5: los logs contienen nombres y "un miembro solo ve los del espacio si tiene permiso para ello". 6.9: "Sustituir" envía el existente a la papelera; "Renombrar la existente". 8.5: requiere `leer`.

**Por qué es un problema.** No se dice: si `ver` incluye el historial (fechas, autores, tamaños), la papelera, el log del espacio o las diferencias; si la réplica de un miembro con solo `ver` lleva `content_hash` (con él puede comprobar si un archivo concreto está en el espacio); qué combinaciones son válidas (`escribir` sin `leer` permite pisar a ciegas); y qué permisos exige cada respuesta de 6.9 ("Sustituir" es un borrado; "Renombrar la existente" es organizar).

**Resolución propuesta.**
- Dependencias: `leer` ⇒ `ver`; `escribir` ⇒ `leer`; `organizar` y `borrar` ⇒ `ver`; `restaurar` ⇒ `leer`. La interfaz no permite otras combinaciones; el anfitrión las normaliza.
- `ver`: catálogo actual, historial (solo metadatos), papelera (lista), log del espacio. Sin hashes de contenido: la réplica de un miembro sin `leer` no lleva `content_hash`.
- `leer`: además contenido, versiones, diferencias y descarga independiente.
- Por operación: `create` → `escribir`; con `on_collision = replace` → además `borrar`; "Renombrar la existente" → `organizar`; `put_version` → `escribir`; `move` → `organizar`; `delete` → `borrar`; `restore` → `restaurar` (salvo el caso de DUD-09); copias en conflicto → ninguno adicional. Si falta un permiso para la respuesta elegida, la interfaz no la ofrece y el anfitrión aplica la opción segura (conservar ambas).

**Naturaleza.** Matriz: recomendación clara. Si `ver` incluye log e historial: requiere decisión (recomendación: sí, son metadatos).

### DUD-21 — Protecciones y aprobaciones con origen `disco` (contradicción)

**Qué dicen los documentos.** 6.7: la entrada protegida afecta a "borrados y sustituciones propuestos por miembros"; el freno, para el origen `disco`, "avisa y pausa la propagación, pero no puede impedir el cambio". 6.5: los cambios en disco "no pasan por permisos ni aprobaciones… pero sí por el freno". Fase 1, alcance 10: "Entradas protegidas y freno de cambios masivos para el origen `disco`, en modo aviso".

**Por qué es un problema.** La fase 1 pide entradas protegidas para el origen `disco`, que según 6.5 y 6.7 no les afecta, y no hay miembros en la fase 1. Y en la bandeja de aprobaciones no está definido qué significa "aprobar" un cambio que ya ocurrió en el disco, ni qué significa "rechazarlo".

**Resolución propuesta.**
- Entrada protegida modificada o borrada en disco: el cambio se registra (ya ocurrió) con una alerta destacada y la acción **"Deshacer"**, que crea una restauración de la versión anterior si está conservada (DUD-18).
- Freno con origen `disco`: crea un **evento de revisión** en la bandeja de aprobaciones, con dos acciones: "Aceptar" (reanuda la propagación, DUD-22) y "Revertir" (restaura todo lo revertible de la ráfaga, DUD-35, y después reanuda).
- Reescribir el alcance de la fase 1: "entradas protegidas (marca, alerta y deshacer) y freno para el origen `disco` (evento de revisión, sin propagación porque aún no hay miembros)". El criterio "borrar el 50 % dispara el freno" pasa a "crea un evento de revisión".
- Origen `interfaz` del propio anfitrión: sin aprobaciones (es el propietario), pero sí cuenta para el freno si es una acción masiva de la interfaz.

**Naturaleza.** Recomendación clara.

### DUD-22 — "Pausar la propagación" frente a INV-08 (invariante)

**Qué dicen los documentos.** 6.7: para el origen `disco`, el freno "avisa y pausa la propagación". INV-02: solo el anfitrión cambia el catálogo y `seq` crece de uno en uno. INV-08: la réplica es siempre un estado real del anfitrión. 7.2: los miembros reciben las entradas con `changed_seq > last_seq`.

**Por qué es un problema.** Hay tres formas de leer "pausar" y dos rompen algo:
- (a) Aplicar las operaciones al catálogo pero no enviarlas: las propuestas de miembros aplicadas después tienen `seq` mayores; enviar esas y no las pausadas da a los miembros un estado que el anfitrión nunca tuvo (rompe INV-08), y al reanudar, `last_seq` ya está por delante de las pausadas, que no llegarían nunca.
- (b) No aplicarlas al catálogo: el catálogo deja de reflejar el disco; una propuesta posterior sobre esos archivos los pisaría (DUD-38).
- (c) Aplicarlas y **congelar lo que ven los miembros** en la última revisión anterior a la ráfaga (`S0`).

**Resolución propuesta.** La (c). Mientras dura la pausa:
- `HELLO` y avisos devuelven `SPACE_STATE = paused(S0)`; los miembros se quedan en `S0` (un estado real: INV-08 se cumple).
- Las descargas sirven la versión vigente en `S0` si está conservada; si no, "no disponible durante la revisión".
- Las propuestas de miembros se retienen en su bandeja ("espacio en revisión", DUD-08); no se aplican, para no construir sobre un estado que puede revertirse.
- Al aceptar o revertir (DUD-21), se reanuda y los miembros reciben el estado neto.

**Naturaleza.** Requiere decisión (congelar el espacio entero frente a solo avisar sin pausar; recomendación: congelar). Relación: ESC-06 (necesita la historia de entradas para servir `S0`).

### DUD-23 — Funcionalidades sin fase y fases sin arquitectura (fase)

**Qué dicen los documentos.** Ver la lista.

**Por qué es un problema.** El plan dice que "lo que una fase deja fuera está escrito, para que no se cuele"; lo que ninguna fase recoge tampoco se hará, o se colará sin criterios.

**Resolución propuesta.**

| Elemento | Dónde está | Situación | Propuesta |
|---|---|---|---|
| **Purga** | 6.6, 5.2, 9.2 (desbloqueo local para purgar) | La fase 1 la excluye y ninguna otra la incluye | Fase 5: purga manual de una entrada, de una versión y de la papelera, con desbloqueo local; marcado y barrido (ESC-07). Desde la fase 1, el esquema la admite |
| **Migraciones de esquema** | H-26: "desde la primera versión" | Fase 5, punto 9 | Fase 1: `schema_version`, ejecutor de migraciones y prueba de actualización entre cada par de fases |
| **Eliminar, abandonar, dejar de compartir, quitar miembro** | Fase 1: "quitarlos"; 9.4 | Sin semántica ni criterios | Fases 1 y 3, según DUD-25 |
| **Retirar una propuesta** | H-18 | Sin fase ni mensaje | Fase 4 (DUD-11) |
| **Reglas de exclusión y "sin historial"** | ESC-05 | No existen | Fase 1 |
| **Comprobación del cifrado de disco** | 9.6: "al arrancar" | Fase 5 | Aviso simple en la fase 1; comprobación completa en la 5 |
| **Copia de seguridad consistente del espacio** | H-03 | Fase 5: "guía y comprobación" | Fase 5: exportación de una instantánea coherente (base con la API de copia de SQLite + paquetes del almacén) |
| **Actualización de la app** | Fase 5, punto 10 | Sin arquitectura; y "nada sale de la LAN" (objetivo 1) | Escribir la excepción: la comprobación de actualizaciones contacta con un servidor externo; desactivable, firmada, y sin enviar nada del usuario |
| **Linux** | 11: `notify` "en Windows y macOS" | La fase 6 añade Linux sin decir cómo vigila | Fase 6: inotify y sus límites (ESC-22) |

**Naturaleza.** Fase de la purga: requiere decisión (recomendación: fase 5). Resto: recomendación clara.

### DUD-24 — Purga de `applied_ops` y de lápidas (sin definir)

**Qué dicen los documentos.** INV-07: aplicar dos veces el mismo `op_id` da el mismo resultado. 7.3: el anfitrión "guarda los `op_id` aplicados". 7.2: los borrados viajan como lápidas. D-12: se conserva todo.

**Por qué es un problema.** Para INV-07 parece necesario recordar todo `op_id` para siempre. Las lápidas también parecen eternas, también las de archivos efímeros sin historial (ESC-05). Ninguna de las dos cosas tiene política, y la única forma de retirarlas sin romper nada no está descrita.

**Resolución propuesta.**
- **`applied_ops`**: cada propuesta lleva `op_seq`, contador por dispositivo (DUD-13). En el `HELLO`, el miembro envía el menor `op_seq` que sigue en su bandeja. Todo `op_id` de ese dispositivo con `op_seq` menor ya no se puede reenviar, y su fila puede borrarse. Por prudencia, conservar al menos 90 días. Tamaño: irrelevante (ESC-19); lo importante es que la regla esté escrita y probada.
- **Lápidas**: con D-12, la lápida de una entrada con contenido conservado **es** la papelera y no se retira. Se pueden retirar las de entradas sin contenido conservado y "sin historial" (ESC-05), y las de entradas purgadas. Al retirar, el anfitrión sube `tombstone_floor_seq`; un miembro con `last_seq` menor recibe `RESYNC`, que es lo que hacen otros sistemas: Syncthing 2.0, por ejemplo, olvida los registros de borrados tras quince meses **[V]**.
- **En el miembro**: al aplicar una lápida, la fila se borra de la réplica (DUD-34).

**Naturaleza.** Recomendación clara. Relación: ESC-05, ESC-19.

### DUD-25 — Eliminar o abandonar un espacio; quitar un miembro (sin definir)

**Qué dicen los documentos.** Fase 1: "crear un espacio…, listarlos, quitarlos". 9.4: el propietario del anfitrión gestiona los permisos. 9.2: revocar un dispositivo "lo elimina de todos los espacios". Fase 3: "un dispositivo sin permiso sobre un espacio no recibe ni su existencia".

**Por qué es un problema.** "Quitar" no dice si se borran el historial y la papelera (que pueden ser cientos de GB), si se avisa a los miembros, qué pasa con sus réplicas, cachés, copias de trabajo y propuestas pendientes, ni qué ocurre si luego se vuelve a crear un espacio sobre la misma carpeta. Tampoco hay "dejar de compartir con un miembro" ni "abandonar" desde el miembro.

**Resolución propuesta.** Cuatro acciones:

| Acción | Dónde | Efecto |
|---|---|---|
| **Quitar un miembro de un espacio** | Anfitrión | Corta su acceso al momento; le envía `SPACE_STATE = retirado`. El miembro borra la réplica; conserva las copias de trabajo y el contenido pendiente, que pasa a "cambios no entregados" (DUD-08) |
| **Abandonar un espacio** | Miembro | Igual, por iniciativa propia; avisa si hay propuestas pendientes y ofrece entregarlas antes |
| **Dejar de alojar (archivar)** | Anfitrión | Retira a todos los miembros y deja de vigilar. El árbol no se toca. El directorio del espacio (DUD-01) se conserva; si se vuelve a crear un espacio sobre esa carpeta, se ofrece reanudarlo (mismo `space_id`, época nueva) |
| **Eliminar el historial** | Anfitrión | Purga (DUD-23) del directorio del espacio, con desbloqueo local y estimación del espacio liberado. El árbol nunca se toca |

**Naturaleza.** Requiere decisión (si "quitar" archiva por defecto o elimina; recomendación: archivar por defecto y eliminar como acción aparte).

### DUD-26 — Raíz del espacio movida, renombrada o en un disco desconectado (sin definir)

**Qué dicen los documentos.** 10: `space.root_path`. 6.5: vigilancia y escaneo periódico; las desapariciones son borrados. Nada más.

**Por qué es un problema.** Si el usuario renombra `F:\Compartido\Proyectos` en el Explorador, desconecta el disco USB o Windows le asigna otra letra, el escaneo ve que **todo** ha desaparecido y lo convertiría en borrados. El freno saltaría, pero el resultado correcto no es "revisar 100 000 borrados" sino "el espacio no está". FSEvents avisa de este caso con un evento propio de raíz cambiada y pide reescanear porque la raíz puede no existir **[V]**.

**Resolución propuesta.**
- Identificar la raíz por **volumen e identificador de la carpeta** (en Windows, ruta de volumen por GUID e identificador de archivo de la carpeta raíz, que NTFS mantiene hasta que se borra **[V]**; en macOS, UUID del volumen e inodo) y guardar `root_path` solo como último valor conocido.
- Si la raíz no existe o no es la misma carpeta: el espacio pasa a **"no disponible"**, nunca se generan borrados, y los miembros reciben `SPACE_STATE = no disponible` (sus propuestas se retienen).
- Si la carpeta aparece en otra ruta del mismo volumen (mismo identificador): se ofrece actualizar la ruta. Si cambia la letra de unidad: se actualiza sola.
- Al volver: escaneo completo antes de admitir propuestas; si hay cambios masivos, freno (DUD-21).
- Un disco extraíble con su directorio `.atmosphere` (DUD-01) conectado en otro equipo: fuera de alcance; detectarlo por `host_device_id` y no abrirlo como anfitrión sin un traspaso (5.1).

**Naturaleza.** Recomendación clara.

### DUD-27 — Reloj y zona horaria (sin definir)

**Qué dicen los documentos.** 7.4: copia en conflicto `informe (conflicto PC2 2026-11-14).md`. P1 y D-04: "no hacen falta relojes sincronizados". 7.3: `created_at` es informativo. 9.5: el log lleva `ts`. 6.8 y 8.5: "el estado en un momento anterior". Fase 5: prueba de "reloj del sistema cambiado".

**Por qué es un problema.** No se dice qué reloj pone la fecha del nombre (anfitrión o miembro), en qué zona horaria, qué pasa con dos conflictos del mismo dispositivo el mismo día (mismo nombre), ni si el nombre del dispositivo puede llevar caracteres prohibidos por D-14. Elegir "un momento anterior" en la interfaz necesita convertir una fecha en un `seq`, y si el reloj del anfitrión retrocede, las fechas del log no son monótonas.

**Resolución propuesta.**
- El nombre lo construye **el anfitrión al aplicar**, con su hora local: `nombre (conflicto <dispositivo> AAAA-MM-DD HHmm).ext`. `<dispositivo>` se pasa por el conjunto portable y se recorta a 24 caracteres. Si el nombre ya existe, se añade ` 2`, ` 3`… El resultado respeta INV-11 y el límite de ruta (DUD-41), y conserva la extensión para que se abra con su programa. Syncthing, como referencia, usa `<nombre>.sync-conflict-<fecha>-<hora>-<dispositivo>.<ext>` **[V]**.
- La copia en conflicto es una entrada nueva con su `file_id` y un campo `conflict_of` que apunta al original.
- `seq` ordena; las fechas solo se muestran. Cada `seq` guarda `applied_at` con la hora del anfitrión. "Fecha → revisión" = mayor `seq` con `applied_at ≤ fecha`; si las fechas no son monótonas (reloj atrasado), se avisa y se usa la primera aparición.
- El log guarda la hora del anfitrión y, en las propuestas, también `created_at` del miembro, nunca para ordenar.

**Naturaleza.** Recomendación clara.

### DUD-28 — Renombrados por hash sin copia anticipada (sin definir)

**Qué dicen los documentos.** 6.5: "si desaparece una ruta y aparece otra con el mismo hash, es un renombrado. Si la original sigue, es una copia". H-08: limitación aceptada si además cambia el contenido.

**Por qué es un problema.** El hash del archivo que aparece hay que calcularlo leyéndolo entero. Para assets y archivos grandes, eso es lo caro: renombrar con la app cerrada una carpeta de 200 GB de vídeo obliga a releer 200 GB solo para saber que es un renombrado (ESC-10). Con duplicados (la misma foto en dos sitios) el emparejamiento por hash es ambiguo. Y no se dice cuánto tiempo puede separar la desaparición de la aparición.

**Resolución propuesta.**
- **Primero el identificador del sistema de archivos** (`fs_id`, DUD-29): en NTFS se mantiene hasta que el archivo se borra **[V]**, así que renombrar o mover dentro del volumen conserva el `fs_id` y se detecta sin leer nada. Esto además reduce la limitación de H-08: renombrar y modificar a la vez conserva el vínculo si el programa escribe en el mismo archivo.
- **Después, tamaño y fecha** como filtro; el hash solo para confirmar candidatos con el mismo tamaño.
- Los guardados "seguros" que sustituyen el archivo cambian el `fs_id` (con `ReplaceFile`, Windows conserva el del archivo **sustituto** **[V]**); esos los resuelve la ventana de 6.5 por ruta, no el `fs_id`.
- Duplicados ambiguos: emparejar por nombre más parecido en la misma carpeta; si no hay criterio, borrado y alta. No se pierde contenido: el archivo sigue en disco.
- Ventana de emparejamiento: los borrados se retienen unos segundos (Syncthing los retrasa un minuto **[V]**) y, en un escaneo completo, se emparejan todas las desapariciones con todas las apariciones del mismo escaneo.

**Naturaleza.** Recomendación clara. Relación: ESC-10.

### DUD-29 — El esquema no guarda el estado observado en disco (sin definir)

**Qué dicen los documentos.** 6.5: "comparación barata primero: tamaño y fecha de modificación. Solo si cambian se recalcula el hash". 10: `entries` y `versions` no guardan fecha de modificación del disco ni identificador del sistema de archivos.

**Por qué es un problema.** La comparación barata no tiene con qué comparar; sin ella, cada escaneo recalcula todos los hashes. Tampoco hay `fs_id` para DUD-28 y DUD-26.

**Resolución propuesta.** Tabla `disk_state(file_id, fs_id, size, mtime_ns, ctime_ns, checked_at)` en `space.sqlite` (ESC-10). Comparar tamaño, fecha de modificación **y** `fs_id` (algunas herramientas de copia conservan la fecha original). Tener en cuenta la precisión de cada sistema (100 ns en NTFS) al comparar. No va en `versions`, porque es un dato del disco local y no de la versión.

**Naturaleza.** Recomendación clara. Relación: ESC-10.

### DUD-30 — INV-11 y nombres portables frente a cambios en disco (invariante)

**Qué dicen los documentos.** INV-11: no hay dos entradas activas cuya ruta coincida tras normalizar Unicode y mayúsculas. 9.7 y D-14: solo se admiten nombres válidos en todos los sistemas; "si un nombre no lo es… se propone un nombre corregido". 6.5: los cambios en disco no pasan por permisos ni aprobaciones.

**Por qué es un problema.** El anfitrión no puede impedir lo que se hace en su disco: en un Mac se crea `informe: final?.txt`; en Windows, una carpeta marcada como sensible a mayúsculas admite `Foto.jpg` y `foto.jpg` a la vez **[V]**, y lo mismo un volumen APFS sensible a mayúsculas. El reconciliador no puede rechazarlos ni crear dos entradas activas sin violar INV-11 y su índice único. Renombrar en disco los archivos del usuario sin preguntar sería peor. Además, en macOS el nombre en disco puede no estar en NFC: hace falta conservar el nombre real para encontrar el archivo.

**Resolución propuesta.**
- Las entradas de origen `disco` con nombre no portable o que chocan con otra se registran en estado **"nombre no válido"**: visibles en el anfitrión, con aviso y una acción "renombrar"; **no se sirven a los miembros** (no aparecen en su réplica) hasta que se corrijan. Para las que chocan, la primera en llegar es la activa y la segunda queda en ese estado.
- Reformular INV-11: "…dos entradas activas **servidas a los miembros**…". El índice único se aplica a las entradas en estado normal.
- Guardar `disk_name` (bytes reales en disco) además de `name` (NFC) y `name_key`.

**Naturaleza.** Requiere decisión (no servir hasta renombrar, frente a renombrar automáticamente en disco; recomendación: no servir).

### DUD-31 — Invariantes que algún mecanismo viola o no garantiza (invariante)

**Qué dicen los documentos.** Sección 4: "son la base de los tests".

**Por qué es un problema.** Un invariante que el diseño no puede cumplir produce tests que nunca pasan o que se relajan sin decirlo. Resumen de la lectura cruzada:

| Invariante | Qué lo rompe o no lo garantiza | Duda | Arreglo |
|---|---|---|---|
| INV-01 | Identidad duplicada por copia de recuperación; espejo promovido (fase 6) | DUD-06 | Sucesión con revocación del anterior |
| INV-02 | "Pausar la propagación" si se lee como aplicar sin enviar | DUD-22 | Congelar en `S0` |
| INV-04 | Propuesta aplicada sobre un cambio en disco no reconciliado; disco lleno; rechazo definitivo que borra la bandeja; cambio de época | DUD-38, DUD-32, DUD-08, DUD-16 | Ver cada duda |
| INV-07 | Si se purga `applied_ops` sin regla | DUD-24 | Marca de agua por `op_seq` |
| INV-08 | Lotes por `changed_seq`; pausa del freno | DUD-37, DUD-22 | Puesta al día atómica |
| INV-10 | Rechazo por cuota, disco lleno o época | DUD-08, DUD-16 | Retenidas frente a definitivas |
| INV-11 | Cambios en disco con nombres no portables o que solo difieren en mayúsculas | DUD-30 | Estado "nombre no válido" |
| INV-12 | Espacio en la raíz de un volumen; almacén en `<datos de la app>` | DUD-01 | Prohibir la raíz del volumen |

INV-03, INV-05, INV-06 e INV-09 se sostienen con el diseño actual (INV-03, con el coste que describe ESC-01 y ESC-02).

**Naturaleza.** Recomendación clara: añadir a cada invariante el test de la fase que lo comprueba y, donde cambie su texto, actualizar la sección 4.

### DUD-32 — Disco lleno con origen `disco` (invariante)

**Qué dicen los documentos.** D-21: los cambios en disco de texto y binarios se versionan gracias a la copia anticipada. H-21: si el disco se llena, la propuesta de un miembro se rechaza. D-11: almacén y datos comparten volumen. H-22: medir y mostrar.

**Por qué es un problema.** Cuando el volumen está lleno, el reconciliador no puede guardar los bloques de la versión nueva que el usuario acaba de escribir con su editor. Esa versión queda en el árbol sin copia, y el siguiente guardado la destruye: la garantía de D-21 (y por tanto INV-04 para texto y binarios) se pierde **sin aviso** y justo cuando el usuario está trabajando.

**Resolución propuesta.**
- Reserva de espacio (ESC-15): por debajo del umbral, la app deja de crear copias anticipadas y versiones de origen `disco`.
- Estado del espacio **"protección degradada"**: aviso permanente, y las versiones afectadas se registran con `storage = none` y motivo "disco lleno" (DUD-18).
- Las propuestas de miembros se retienen (DUD-08), no se rechazan.
- Al recuperar espacio, el reconciliador toma copia de lo actual de todo lo que quedó sin ella.

**Naturaleza.** Recomendación clara. Relación: ESC-15.

### DUD-33 — Muchas ediciones pendientes del mismo archivo (sin definir)

**Qué dicen los documentos.** 7.3: `depends_on` encadena propuestas del mismo archivo. 8.3: cada guardado en la carpeta de trabajo "envía el cambio… como una versión nueva".

**Por qué es un problema.** Trabajando sin conexión con Excel durante una tarde, con autoguardado, se acumulan decenas de `put_version` encadenadas, cada una con su contenido completo en el área de preparación (formatos comprimidos: sin ahorro, 6.1.1) y cada una firmada. Al reconectar se suben y se versionan todas.

**Resolución propuesta.** Las `put_version` **aún no enviadas** del mismo archivo se fusionan: queda la última, con la `base_version` de la primera. Lo mismo para `move` consecutivos. Una propuesta ya enviada o en espera de aprobación no se fusiona. Opción por espacio para desactivarlo. Coherente con la consolidación de versiones de origen `disco` de ESC-15.

**Naturaleza.** Requiere decisión (fusionar frente a conservar todas; recomendación: fusionar).

### DUD-34 — Papelera e historial en el miembro (sin definir)

**Qué dicen los documentos.** 7.2: "los borrados viajan como lápidas… El miembro la retira de la vista y elimina su copia en caché"; "el historial completo de versiones se pide aparte, cuando se abre". 8.1: la réplica guarda "solo metadatos". Fase 3: "historial remoto".

**Por qué es un problema.** No se dice si la réplica guarda las lápidas (para mostrar la papelera sin conexión) ni cómo se pide la papelera o el historial. Si las guarda, la réplica crece con todo lo borrado (ESC-05); si no, la papelera del miembro necesita el anfitrión encendido.

**Resolución propuesta.** La réplica solo guarda entradas activas; al aplicar una lápida, la fila se borra. Papelera e historial se piden bajo demanda (`TRASH_QUERY`, `HISTORY_QUERY`, paginados) y solo están disponibles con el anfitrión encendido, lo cual es coherente con H-05. La resincronización envía solo entradas activas (ESC-13). Permisos según DUD-20.

**Naturaleza.** Recomendación clara. Relación: ESC-13, ESC-21.

### DUD-35 — Freno de cambios masivos: lo ya aplicado y qué es un origen (sin definir)

**Qué dicen los documentos.** 6.7: "si un origen borra o modifica más de un umbral de entradas en poco tiempo, sus operaciones **siguientes** quedan en cuarentena". D-08: umbrales por ajustar.

**Por qué es un problema.** Las operaciones anteriores al disparo ya se aplicaron: si el umbral es 200, un ransomware en un miembro ha "actualizado" 200 archivos antes de que salte. Son reversibles (hay versiones), pero no hay una acción para revertirlas en bloque. Tampoco se dice qué es un "origen": un miembro es un dispositivo, pero en el disco del anfitrión no se distinguen programas. Ni si cuentan las altas o los renombrados (un ransomware que renombra a `.locked` aparece en disco como borrados y altas).

**Resolución propuesta.**
- Origen = dispositivo autor para propuestas; "disco del anfitrión" como un único origen para `disco`; "interfaz" para acciones masivas de la interfaz.
- Cuentan borrados y cambios de contenido; las altas no; los renombrados cuentan solo si cambian la extensión.
- Acción **"Revertir ráfaga"**: para cada entrada cambiada por ese origen desde el inicio de la ráfaga, una restauración a su versión anterior (operaciones nuevas, respetando D-07). Disponible en la bandeja de aprobaciones junto al evento del freno.
- Umbrales en DUD-36.

**Naturaleza.** Recomendación clara.

### DUD-36 — Decisiones "decididas" con parámetros abiertos (fase)

**Qué dicen los documentos.** Sección 13 y fase 0. La fase 0 solo exige cerrar D-23, el umbral de D-21 y lo de D-06.

**Por qué es un problema.** Varios parámetros de los que depende el comportamiento (y los criterios de salida) no están en ninguna lista de cosas por cerrar, así que la fase 0 puede terminar con ellos abiertos.

**Resolución propuesta.** Añadir esta tabla a la fase 0, con el valor propuesto y la fase que lo fija:

| Parámetro | Dónde | Estado actual | Propuesta | Se fija en |
|---|---|---|---|---|
| Umbral de archivo grande | D-21, 6.1 | Decidido / "propuesto 50 MB" | 50 MB | Fase 0 |
| Umbral de texto | 6.3 | "Propuesto: 5 MB"; no está en el registro | 5 MB; registrarlo | Fase 0 |
| Freno de cambios masivos | D-08 | Abierto | Más de máx(200 entradas, 5 % de las activas) borradas o modificadas por un origen en 5 min; las altas no cuentan (DUD-35) | Fase 1 (`disco`), fase 4 (miembros) |
| Cuota y límite de ritmo | D-08, D-18 | Desactivados por defecto | Valores sugeridos al activarlos: cuota 10 % del volumen; 600 operaciones/min y 100 MB/s por miembro | Fase 4 |
| Ventana de estabilidad | 6.5 | "Unos segundos" | 2 s; espera máxima 5 min (ESC-11) | Fase 1 |
| Escaneo completo | 6.5 | Sin valor | Cada 6 h y al arrancar (ESC-10) | Fase 1 |
| Tamaño de bloque y paquetes | D-24 | Fase 0 | Ver ESC-04 | Fase 0 |
| Algoritmo de firma, PAKE | D-06 | Fase 0 | P-256 si hay hardware (el Secure Enclave solo admite P-256 **[V]**) | Fase 0 |
| Firma por entrada o por puntos de control | 9.5 | Implícito: por entrada | Puntos de control (ESC-02) | Fase 0 |
| Código y ventana de emparejamiento | 9.2 | "Por ejemplo, 8 dígitos", "unos minutos" | 8 dígitos, 5 min, 3 intentos | Fase 2 |
| Transporte | 11 | "Sobre TCP o QUIC" | QUIC (multiplexación nativa, necesaria para ESC-17) si la prueba de concepto lo confirma en Windows y macOS; si no, TCP con multiplexación propia | Fase 0 |
| `synchronous` de SQLite | 11 | Sin valor | ESC-20 | Fase 0 |
| Tamaño de caché y de archivo de enviados | 8.2, 8.4 | "Configurable" | Caché: mín(10 % del disco, 20 GB); enviados: 2 GB | Fase 3 / fase 4 |
| Mecanismo de sincronización | D-05 | "Mecanismo detallado: propuesto" | Con DUD-37 resuelto | Fase 0 |
| Soporte de iOS en Tauri | D-10 | Fase 0 | — | Fase 0 |

Y corregir el criterio de la fase 0 "Ninguna de las decisiones listadas sigue en estado Abierto o Propuesto" para que la lista sea esta tabla.

**Naturaleza.** Los valores son recomendación; el transporte requiere decisión.

### DUD-37 — INV-08 no se cumple con lotes ordenados por `changed_seq` (invariante)

**Qué dicen los documentos.** INV-08: la réplica es siempre "un estado que el anfitrión tuvo de verdad en algún `seq` (nunca una mezcla)". 7.2: el anfitrión envía las entradas con `changed_seq > last_seq` en orden, por lotes; el miembro aplica cada lote y avanza `last_seq`; "tras cada lote la réplica refleja un estado real del anfitrión". P3: se sincroniza estado, no historia.

**Por qué es un problema.** Al enviar solo el **estado final** de cada entrada, los estados intermedios no se pueden reconstruir, y tras un lote parcial la réplica mezcla estados. Dos ejemplos con un miembro en `last_seq = 50`:

- **Padre inexistente.** `seq 51`: se crea la carpeta `B`. `seq 52`: se mueve `x.txt` a `B`. `seq 53`: se renombra `B` a `C`. En orden de `changed_seq`, `x.txt` (52) llega antes que la carpeta (53). Tras ese lote, la réplica tiene un archivo cuyo padre no existe: ningún `seq` del anfitrión tuvo ese estado.
- **Nombre duplicado.** `seq 51`: `a.txt` se renombra a `viejo.txt`. `seq 52`: `b.txt` se renombra a `a.txt`. `seq 53`: se modifica `viejo.txt`. Llega `b.txt` (52) con nombre `a.txt` mientras la réplica aún tiene la otra entrada llamada `a.txt` (su cambio es de 53). Si la réplica tiene el índice único de INV-11, **el lote no se puede aplicar**; si no lo tiene, muestra dos archivos con el mismo nombre.

El propio 7.2 lo deja ver: "una entrada que cambia durante el envío reaparece más adelante con su `changed_seq` nuevo"; mientras tanto, la réplica es una mezcla. Con lotes por `changed_seq` solo se garantiza un estado real **al terminar** la puesta al día, y solo si el anfitrión envía desde una instantánea coherente.

**Resolución propuesta.**
1. El anfitrión envía la puesta al día desde una **instantánea coherente** en `S` (transacción de lectura acotada o volcado, ESC-13), y lo anuncia: "voy a enviarte hasta `S`".
2. El miembro aplica los lotes en una **réplica sombra** (tablas de preparación o un archivo nuevo, ESC-12) y la **publica de una vez** al llegar a `S`. La interfaz sigue mostrando la réplica anterior, que es un estado real.
3. **Reanudable**: la sombra y el cursor `(changed_seq, file_id)` persisten. Si al reconectar el anfitrión ya va por `S' > S`, se continúa con el mismo cursor y la nueva instantánea: las entradas que cambiaron después de `S` tienen `changed_seq > S` y volverán a llegar, así que al terminar la sombra es el estado en `S'`.
4. La unicidad y el padre existente se comprueban al publicar, no por lote.
5. El empuje en vivo (ESC-14) es el mismo camino con rangos pequeños: cada rango `(last_seq, S]` se aplica en una transacción.
6. Reformular INV-08: "La réplica **visible** de un miembro es siempre un estado que el anfitrión tuvo en algún `seq`; los estados intermedios de una puesta al día no son visibles". Añadir el test: cortes aleatorios en mitad de la puesta al día con los dos escenarios de arriba (la fase 3 ya tiene un criterio parecido, que hoy no pasaría).

**Naturaleza.** Requiere decisión (reformular INV-08 con réplica sombra, recomendada, o mantenerlo literal enviando historia, que contradice P3). Relación: ESC-12, ESC-13, ESC-14.

### DUD-38 — Propuesta aplicada sobre un cambio en disco aún no reconciliado (invariante)

**Qué dicen los documentos.** 6.4 paso 3: "comprobar versión base → ¿conflicto?" contra el **catálogo**. 6.5: el reconciliador procesa un archivo tras la ventana de estabilidad, por la misma cola. INV-04: ninguna operación de la app elimina contenido.

**Por qué es un problema.** Escenario: `informe.md` está en v5. A las 10:00:00 el usuario del anfitrión lo guarda desde el Bloc de notas (contenido v5′). El reconciliador aún no lo ha procesado (ventana de estabilidad, o cola ocupada por una tormenta, ESC-01). A las 10:00:01 llega una propuesta de PC2 con base v5: el catálogo dice que v5 es la actual, no hay conflicto, y el renombrado atómico del paso 6 coloca el contenido de PC2 encima de v5′. El cambio del usuario **desaparece sin dejar rastro**: nunca entró en el almacén. Lo mismo con un `delete` o un `move` propuestos sobre un archivo que se acaba de editar en disco.

**Resolución propuesta.** Comprobación de **frescura del disco** dentro del escritor, antes del paso 6, para cada ruta que la operación toca:
1. Si la ruta está en el conjunto de rutas sucias del reconciliador (ESC-10), o su `fs_id`, tamaño y fecha no coinciden con `disk_state` (DUD-29), primero se ingiere ese cambio como operación de origen `disco` (obtiene su `seq` y pasa a ser la versión actual).
2. Se vuelve a evaluar la propuesta: ahora su base está superada y se resuelve como conflicto (7.4). No se pierde nada.
3. Para cerrar la ventana entre comprobar y sustituir: **apartar** el archivo actual con un renombrado atómico a `staging\` del espacio, comprobar que su `fs_id`/tamaño/fecha (y su hash si está bajo el umbral) siguen siendo los del catálogo, y solo entonces colocar el nuevo. Si no coinciden, el apartado se ingiere como versión de origen `disco` y la propuesta pasa a conflicto.

Añadir a la prueba de simulación de la fase 4 escrituras en disco concurrentes con propuestas.

**Naturaleza.** Recomendación clara. Relación: ESC-01, ESC-03, ESC-10.

### DUD-39 — Criterios de salida no comprobables o contradictorios (fase)

**Qué dicen los documentos.** FASES: "Cada criterio de salida es comprobable: un test automático o una prueba manual descrita".

**Por qué es un problema.** Varios no lo son, o contradicen la arquitectura:

| Fase | Criterio | Problema | Propuesta |
|---|---|---|---|
| 0 | "ARQUITECTURA.md actualizado a v0.2" | El documento ya va por v0.6 | "…a la versión siguiente a la revisada, con todos los parámetros de DUD-36 fijados" |
| 0 | "Ninguna de las decisiones listadas sigue en Abierto o Propuesto" | La lista no incluye D-08 ni varios parámetros | Usar la tabla de DUD-36 |
| 1 | "Veinte versiones… de 100 MB… poco más que una sola" | Imposible (DUD-03) y no medible | Ver DUD-03 |
| 1 | "Indexar… 50 000 archivos y 20 GB termina" | Sin tiempo ni equipo | Objetivo de ESC-09 en el equipo de referencia |
| 1 | "Borrar desde el Explorador… restaurar devuelve el archivo idéntico" | Falso para assets (DUD-05) | Ver DUD-05 |
| 1 | "Borrar el 50 %… dispara el freno" | Umbral sin definir; "disparar" con origen disco no está definido | Evento de revisión con el umbral de DUD-36 (DUD-21) |
| 1 | Entradas protegidas para origen `disco` (alcance 10) | 6.5 dice que no aplican | DUD-21 |
| 3 | "Restaurar el catálogo… provoca resincronización… sin cambios perdidos" | Los cambios posteriores a la copia **se pierden** en el anfitrión por definición | "…los miembros no se saltan ningún cambio posterior a la restauración y detectan qué cambios propios se perdieron" (DUD-16) |
| 3 | "Cortar la conexión… nunca deja la réplica en un estado que el anfitrión no haya tenido" | No se cumple con 7.2 (DUD-37) | Mantener el criterio y cambiar el mecanismo |
| 3 | "Modificar el original durante una descarga independiente no produce una copia mezclada" | 8.5 lo admite para assets (DUD-19) | Ver DUD-19 |
| 4 | "Miles de secuencias aleatorias… todos los invariantes" | INV-08 e INV-11 tal como están no se pueden cumplir | Con DUD-30 y DUD-37 resueltos; fijar número de secuencias (propuesta: 10 000) y semilla registrada |
| 5 | "Pruebas con entradas aleatorias… tras un tiempo acordado" | Tiempo sin acordar | 24 h de CPU por analizador de mensajes, sin caídas |
| 5 | "Ninguna prueba de fallo produce… un estado del que no se salga solo" | No enumerable | Lista cerrada de fallos (los de la fase 5, punto 6) y, para cada uno, el estado final esperado |
| 5 | "Uso real durante varias semanas… sin incidencias de datos" | Sin duración ni definición de incidencia | 4 semanas, ≥ 3 equipos, ≥ 1 espacio de 100 000 entradas; incidencia = cualquier diferencia entre catálogo, disco y almacén en la verificación semanal |
| 2 | "Dos versiones de protocolo incompatibles se rechazan con un mensaje comprensible" | "Comprensible" | El mensaje nombra ambas versiones y qué equipo debe actualizarse |
| Todas | Rendimiento | Ningún criterio cuantitativo salvo los propuestos en la Parte A | Sección "Límites y objetivos propuestos" |

**Naturaleza.** Recomendación clara.

### DUD-40 — Documentos desalineados entre sí (contradicción)

**Qué dicen los documentos y por qué es un problema.**
- GUIA-CONCEPTOS dice corresponder a la arquitectura v0.5: no recoge la descarga independiente (D-25) y está en la carpeta `v06` mientras los demás están en `v08`.
- DECISIONES D-08: la protección afecta a "los borrados propuestos"; ARQUITECTURA 6.7: "borrados y sustituciones" (DUD-10).
- DECISIONES D-06: el desbloqueo local se pide "para emparejar, revocar y cambiar permisos"; ARQUITECTURA 9.2 añade "purgar".
- DECISIONES titula D-21 "por debajo de 50 MB · Decidido"; ARQUITECTURA lo da como "valor del umbral: propuesto 50 MB", y la fase 0 lo tiene como pendiente.
- ARQUITECTURA 6.1 dice que los assets "solo entran [en el almacén] cuando se envían a la papelera", y el diagrama de la misma sección dice que no hay carpeta de papelera (DUD-02).

**Resolución propuesta.** Una sola fuente por dato: los valores y estados de decisión, solo en la sección 13 de ARQUITECTURA; DECISIONES remite a ella y no repite estados. Actualizar la guía a la misma versión y añadir un apartado breve de D-25. Corregir las tres discrepancias de redacción.

**Naturaleza.** Recomendación clara.

### DUD-41 — Longitud máxima de ruta (sin definir)

**Qué dicen los documentos.** 9.7: se rechazan "las rutas que superen la longitud máxima". D-14: conjunto portable. 8.3 y 8.5: el contenido se escribe en carpetas locales del miembro (carpeta de trabajo, destino de la descarga).

**Por qué es un problema.** No se fija la longitud, y la ruta final depende de dónde la escribe **cada** equipo: la misma ruta relativa cabe en el anfitrión (`F:\P\…`) y no en la carpeta de trabajo de un miembro (`C:\Users\<nombre largo>\Atmosphere\<espacio>\…`). En Windows el límite clásico es MAX_PATH, 260 caracteres; las rutas largas requieren activarlas en el registro **y** que cada aplicación se declare compatible; el componente suele limitarse a 255 **[V]**. Atmosphere puede declararse compatible, pero el programa que abre el archivo de la carpeta de trabajo (Word, Excel) es otra aplicación.

**Resolución propuesta.**
- Límite de **ruta relativa al espacio**: 200 caracteres UTF-16 **[E: deja ~60 para la raíz local]**; componente: 255. El anfitrión rechaza (o propone acortar, como D-14) las propuestas que lo superan; los archivos de origen `disco` que lo superan pasan a "nombre no válido" (DUD-30).
- Atmosphere usa rutas extendidas (`\\?\`) internamente, para no fallar nunca él mismo.
- La carpeta de trabajo se crea con una raíz corta (por ejemplo `C:\Atm\<id corto>\`) y, si aun así la ruta supera 260, se avisa antes de abrir el archivo.

**Naturaleza.** Recomendación clara (el valor de 200 es una estimación a confirmar en la fase 0).

---

## Límites y objetivos propuestos

Sustituyen a S-04 y completan S-03 (ESC-24). Los valores son propuestas coherentes con las estimaciones de la Parte A; todos son **[E]** salvo los marcados **[V]**, y deben confirmarse con las pruebas de concepto de la fase 0 antes de convertirse en compromisos.

**Equipos de referencia** (para que los objetivos sean comprobables):

| Nombre | Configuración |
|---|---|
| **Escritorio de referencia (SSD)** | x86-64 de 4 núcleos o más (2020 o posterior), 16 GB de RAM, SSD SATA (~500 MB/s), Windows 11 con el antivirus del sistema activo; equivalente en un Mac con Apple Silicon |
| **Escritorio de referencia (HDD)** | El anterior con el espacio en un disco mecánico de 7 200 rpm |
| **Red de referencia** | Gigabit cableado; y Wi-Fi 5 GHz con ≥ 30 MB/s útiles |
| **Nodo de referencia** | ARM64 de 4 núcleos, 4 GB de RAM, datos en SSD o HDD por USB 3 (ESC-22) |

### Límites soportados

"Soportado" significa probado en la fase indicada; por encima, la app avisa y no garantiza los objetivos.

| Magnitud | Límite soportado | Objetivo de diseño (uso cómodo) | Origen | Se prueba en |
|---|---|---|---|---|
| Entradas activas por espacio | 1 000 000 | 100 000 | ESC-12, ESC-13 | Fase 5 |
| Filas históricas por espacio (versiones + lápidas + historia de entradas) | 5 000 000 | — | ESC-06, ESC-24 | Fase 5 |
| Tamaño de un archivo | 100 GB | — | ESC-16 | Fase 1 (local), fase 4 (subida) |
| Umbral de archivo grande | 50 MB (configurable por espacio) | — | D-21 | Fase 0 |
| Umbral de texto | 5 MB | — | 6.3 | Fase 0 |
| Espacios por anfitrión | 32 | ≤ 10 | ESC-20 | Fase 5 |
| Espacios remotos por miembro | 32 | ≤ 10 | ESC-12 | Fase 5 |
| Miembros por espacio | 8 | ≤ 4 | S-03, ESC-14 | Fase 4 |
| Dispositivos emparejados por dispositivo | 16 | — | S-03 | Fase 2 |
| Réplica completa en iPhone | 100 000 entradas (por encima, catálogo perezoso) | — | ESC-21 | Fase 7 |
| Ráfaga de cambios en disco | 200 000 cambios en 1 min, sin pérdida | — | ESC-24 (S-07) | Fase 1 |
| Ritmo sostenido aplicado por el escritor | 100 operaciones/s en SSD | — | ESC-13 | Fase 3 |
| Ruta relativa al espacio | 200 caracteres UTF-16; componente 255 **[V el de 255 como valor habitual]** | — | DUD-41 | Fase 1 |
| Propuestas en la bandeja de un miembro | 10 000 por espacio; aviso con más de 5 GB de contenido pendiente | — | DUD-33 | Fase 4 |
| Bloques (bajo el umbral) | Mín. 16 KB / media 64 KB / máx. 256 KB | — | ESC-04 | Fase 0 |
| Bloques (sobre el umbral) y lista de hashes de contenido no troceado | Media 1 MiB | — | ESC-04, ESC-17 | Fase 0 |
| Paquetes del almacén | 64-256 MB | — | ESC-04 | Fase 0 |
| Caducidad de `staging` sin actividad | 7 días | — | ESC-17 | Fase 4 |
| Transferencias simultáneas por miembro | 2-4 flujos; < 64 MB de búfer por transferencia | — | ESC-17 | Fase 3 |
| Sistemas de archivos de un espacio | NTFS, APFS (ext4 en el nodo); no exFAT, FAT32 ni red | — | ESC-20 | Fase 1 |
| Reserva de espacio libre | máx(5 % del volumen, 10 GB) | — | ESC-15, DUD-32 | Fase 1 |

### Objetivos de rendimiento

Cada uno es un criterio de salida en la fase indicada, medido en el equipo de referencia correspondiente.

| Objetivo | Valor | Origen | Criterio de salida en |
|---|---|---|---|
| Tormenta: 50 000 archivos (1 GB) descomprimidos en un espacio | Catálogo al día < 3 min tras terminar la extracción (SSD); operación de interfaz durante la tormenta < 1 s (p95) | ESC-01, ESC-03 | Fase 1 |
| Fase corta del escritor | < 50 ms por operación (p95) | ESC-03 | Fase 1 |
| Indexación, fase A (solo metadatos) | 100 000 archivos navegables < 60 s | ESC-09 | Fase 1 |
| Indexación, fase B | ≥ 70 % del caudal secuencial en archivos grandes; 50 000 archivos / 20 GB < 10 min (SSD); < 300 MB de memoria | ESC-09 | Fase 1 |
| Escaneo completo sin cambios | 100 000 entradas < 10 s; 1 M < 2 min (SSD, caché caliente); < 200 MB de memoria | ESC-10 | Fase 1 (100 000), fase 5 (1 M) |
| Pérdida de eventos | Tras 200 000 eventos, catálogo y disco coinciden sin esperar al escaneo periódico | ESC-10 | Fase 1 |
| Viaje en el tiempo | Con 1 M de entradas y 5 M de cambios, listar una carpeta de 1 000 hijos en cualquier revisión < 200 ms | ESC-06 | Fase 1 (con 100 000 / 500 000), fase 5 (completo) |
| Almacén con cambios pequeños | 19 versiones adicionales de un archivo de 40 MB con cambios de pocas líneas < 5 MB | DUD-03 | Fase 1 |
| Metadatos por entrada | `space.sqlite` ≤ 1,6 GB con 1 M de entradas (con log e historia de entradas) | ESC-12 | Fase 5 |
| Verificación del log | 1 M de entradas < 30 s | ESC-19 | Fase 5 |
| Resincronización | 100 000 entradas < 15 s; 1 M < 3 min (Gigabit), con el anfitrión aplicando 100 operaciones/s y el WAL < 200 MB | ESC-13 | Fase 3 (100 000), fase 5 (1 M) |
| Propagación de un cambio a un miembro conectado | < 2 s en LAN (p95) | ESC-14 | Fase 3 |
| Puesta al día tras 1 000 cambios | < 5 s en LAN | 7.2, ESC-14 | Fase 3 |
| Transferencia de archivos grandes | ≥ 80 % del caudal del enlace (≥ 1 GB); < 150 MB de memoria con 50 GB; una reanudación repite ≤ 4 MiB | ESC-17 | Fase 3 |
| Transferencia de archivos pequeños | 10 000 archivos de 10 KB a ≥ 500 archivos/s (cableado) | ESC-17 | Fase 3 |
| Aplicación de una propuesta sin contenido | < 1 s desde que llega hasta su confirmación (p95) | ESC-03 | Fase 4 |
| Firma de propuestas | La firma no supera el 5 % del tiempo total al subir 5 000 fotos | ESC-02 | Fase 4 |
| Nodo de referencia | La mitad del caudal de los objetivos de escritorio | ESC-22 | Fase 6 |
| Pruebas con entradas aleatorias | 24 h de CPU por analizador sin caídas | DUD-39 | Fase 5 |

---

## Datos verificados

Fuentes consultadas el 2026-11-14. **[V]** en el texto remite a esta lista. Lo que no aparece aquí es estimación **[E]** o conocimiento general señalado como "no verificado".

**Fuentes que ya usaba la Parte A (comprobadas de nuevo):**

| Dato | Fuente | Observación |
|---|---|---|
| zstd nivel 1 en un i7-9700K, corpus Silesia: 530 MB/s compresión, 1 700 MB/s descompresión (zstd 1.5.1) | README de zstd, versión de 1.5.1: https://android.googlesource.com/platform/external/zstd/+show/refs/heads/android14-release/README.md | Es la cifra que cita la Parte A |
| La versión actual del README da para zstd 1.5.7 nivel 1: 510 MB/s y 1 550 MB/s, misma CPU y corpus | https://github.com/meta/zstd | Diferencia pequeña; el orden de magnitud de la Parte A se mantiene |
| BLAKE3: "mucho más rápido que MD5, SHA-1, SHA-2, SHA-3 y BLAKE2"; `b3sum` multihilo, "un orden de magnitud más rápido que `sha256sum`"; árbol de Merkle, flujo verificable | https://github.com/BLAKE3-team/BLAKE3 | Sin cifras absolutas, como dice la Parte A |
| FastCDC: unas 10 veces más rápido que el mejor CDC con Rabin de código abierto y unas 3 veces más que Gear y AE, con casi la misma deduplicación | https://www.usenix.org/conference/atc16/technical-sessions/presentation/xia | |
| NTFS: máximo de 4 294 967 295 archivos por volumen; sin límite por carpeta; clúster por defecto de 4 KB; archivo máximo de 16 TB − 64 KB (Windows Server 2003) | https://learn.microsoft.com/en-us/previous-versions/windows/it-pro/windows-server-2003/cc780559(v=ws.10)?redirectedfrom=MSDN | |
| NTFS: registros de archivo de 1 KB en la MFT; archivos y carpetas pequeños ("normalmente 900 bytes o menos") caben enteros en su registro | https://learn.microsoft.com/en-us/previous-versions/windows/it-pro/windows-server-2003/cc781134(v=ws.10)?redirectedfrom=MSDN | La Parte A dice "~700-900 bytes"; la fuente da "normalmente ≤ 900" |
| restic: "A Pack combines one or more Blobs"; archivos de menos de 512 KiB no se trocean; bloques de 512 KiB a 8 MiB, media buscada 1 MiB; Rabin; solo `prune` elimina datos | https://restic.readthedocs.io/en/latest/design.html | |
| Syncthing: bloques de 128 KiB a 16 MiB en potencias de dos, el menor que deja menos de 2 000 bloques; los borrados son entradas con `deleted` y lista de bloques vacía | https://docs.syncthing.net/specs/bep-v1 | |
| Syncthing: el vigilante acumula 10 s, los borrados se retrasan 1 min más, escaneo completo cada hora por defecto (con variación de ±25 %); recomienda mantener el escaneo porque el vigilante puede perder cambios; nombre de las copias en conflicto | https://docs.syncthing.net/users/syncing | Usado en ESC-10, DUD-27, DUD-28 |
| `ReadDirectoryChangesW`: si el búfer se desborda, devuelve éxito con 0 bytes y se descarta todo su contenido; con `ERROR_NOTIFY_ENUM_DIR` o 0 bytes hay que enumerar el directorio o subárbol; el límite de 64 KB solo aplica a directorios en red | https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-readdirectorychangesw | `ERROR_NOTIFY_ENUM_DIR` se documenta como una condición distinta del desbordamiento |
| FSEvents: eventos fundidos con `MustScanSubDirs` (reescanear recursivamente); eventos perdidos → escaneo completo; identificadores persistentes entre reinicios pero "orientativos"; comprobar el UUID del volumen; evento de raíz cambiada | https://developer.apple.com/library/mac/documentation/Darwin/Conceptual/FSEvents_ProgGuide/UsingtheFSEventsFramework/UsingtheFSEventsFramework.html | El evento de raíz se usa en DUD-26 |
| SQLite WAL: no funciona en sistemas de archivos en red; checkpoint automático a las 1 000 páginas; un lector largo impide completar el checkpoint y el WAL puede crecer sin límite; la lectura empeora al crecer el WAL | https://www.sqlite.org/wal.html | |
| SQLite: máximo de páginas por defecto 4 294 967 294; bases adjuntas: 10 por defecto, 125 como máximo | https://www.sqlite.org/src/doc/tip/src/sqliteLimit.h | |
| El clonado de bloques de Windows solo existe en ReFS, en el mismo volumen | https://learn.microsoft.com/en-us/windows/win32/FileIO/block-cloning | Base de ESC-18 y DUD-07 |

**Fuentes nuevas de esta revisión:**

| Dato | Fuente | Usado en |
|---|---|---|
| SQLite WAL con `synchronous=NORMAL`: no se sincroniza en cada confirmación; "las transacciones dejan de ser duraderas y pueden deshacerse tras un corte de luz o un reinicio forzado" | https://www.sqlite.org/wal.html | Confirma lo que ESC-20 marcaba como "no verificado" |
| FAT32: archivo máximo de 4 GiB; exFAT y FAT32 sin diario de metadatos ni registro de cambios; NTFS con ambos; nombre de 255 caracteres en los tres | https://learn.microsoft.com/en-ca/Windows/win32/fileio/filesystem-functionality-comparison | Confirma lo que ESC-20 marcaba como "no verificado" |
| NTFS: un archivo conserva su identificador hasta que se borra; `ReplaceFile` conserva el del archivo sustituto; en FAT el identificador puede cambiar (desfragmentación, renombrado a un nombre más largo); identificador + número de serie del volumen identifican un archivo | https://learn.microsoft.com/en-us/windows/win32/api/fileapi/ns-fileapi-by_handle_file_information?redirectedfrom=MSDN | ESC-10, DUD-26, DUD-28 |
| Diario de cambios USN: NTFS registra en él cada cambio de archivo o directorio de un volumen | https://learn.microsoft.com/en-us/windows/win32/fileio/change-journals?redirectedfrom=MSDN | La página no aclara persistencia, pérdida de registros ni privilegios: sigue pendiente de la prueba de concepto de la fase 0 (ESC-10) |
| inotify no es recursivo (hace falta una vigilancia por subdirectorio) | https://manpages.debian.org/trixie/manpages/inotify.7.en.html | Confirma ESC-22 |
| `max_user_watches` limita las vigilancias por usuario; si se supera `max_queued_events` se descartan eventos y se genera `IN_Q_OVERFLOW` | https://man.archlinux.org/man/core/man-pages/proc_sys_fs_inotify.5.en | Confirma ESC-22 |
| Windows: MAX_PATH = 260; rutas extendidas `\\?\` hasta ~32 767; componente normalmente 255; las rutas largas requieren el valor de registro **y** el manifiesto de cada aplicación | https://learn.microsoft.com/windows/win32/fileio/maximum-file-path-limitation | DUD-41 |
| NTFS admite carpetas sensibles a mayúsculas (`fsutil file setCaseSensitiveInfo`), donde pueden coexistir nombres que solo difieren en mayúsculas | https://learn.microsoft.com/windows/wsl/case-sensitivity | DUD-30 |
| Secure Enclave: solo claves P-256; no hay forma de introducir ni sacar claves en claro | https://developer.apple.com/tutorials/data/documentation/security/protecting-keys-with-the-secure-enclave.md | DUD-06, DUD-36 |
| Syncthing 2.0: base de datos en SQLite; los borrados ya no se guardan para siempre, se olvidan tras quince meses (configurable) | https://newreleases.io/project/github/syncthing/syncthing/release/v2.0.15-rc.1 | DUD-24 |
| Firma ECDSA P-256 en TPM: el estudio de Chrome citado da una latencia de 200 ms (p50) y 600 ms (p95); "cabe esperar firmas por segundo de una cifra en la mayoría de sistemas" | https://stiankri.substack.com/p/tpm-performance | **Fuente secundaria** (blog que cita un estudio de Chrome, sin el hardware). Respalda el orden de magnitud de ESC-02 (50-300 ms), que sigue debiendo medirse en la fase 0 |

**Siguen sin verificar** (marcados así en el texto): firmas por segundo en los equipos reales (ESC-02), persistencia y permisos del diario USN (ESC-10), normalización Unicode de nombres en APFS (DUD-30), y todas las cifras de rendimiento marcadas **[E]**.

---

## Decisiones que necesitan a los autores

Ordenadas por prioridad: las primeras bloquean el esquema de la fase 1 o la fase 0. Cada pregunta es cerrada, con opciones y la recomendación de esta revisión.

1. **INV-08 y la puesta al día del miembro** (DUD-37). ¿(a) Reformular INV-08 como "la réplica **visible** es siempre un estado real" y aplicar la puesta al día en una réplica sombra que se publica de una vez; o (b) mantener INV-08 literal enviando historia en vez de estado? **Recomendación: (a).** (b) contradice P3.
2. **Dónde vive el directorio del espacio** (DUD-01). ¿(a) `<raíz del volumen>\.atmosphere\`, prohibiendo espacios en la raíz de un volumen; (b) carpeta elegida por el usuario en el mismo volumen; o (c) `<datos de la app>`, renunciando a D-11? **Recomendación: (a), con (b) como opción avanzada.**
3. **Forma del almacén** (ESC-04, DUD-02). ¿(a) Paquetes de solo añadir más área de objetos enteros para papelera de assets y archivos grandes; (b) un archivo por bloque más objetos enteros; o (c) bloques dentro de SQLite? **Recomendación: (a)**, a confirmar con la prueba de concepto de la fase 0 que compara las tres.
4. **Historia de entradas en el esquema** (ESC-06). ¿(a) Añadir `entry_revs` desde la fase 1; o (b) renunciar al viaje en el tiempo con estructura y a la descarga de revisiones pasadas (6.8, 8.5)? **Recomendación: (a).**
5. **Firma** (ESC-02). ¿(a) Log encadenado con firma de puntos de control y propuestas firmadas con una clave de operación certificada por la del chip; o (b) firma con la clave del chip en cada entrada y cada propuesta? **Recomendación: (a).**
6. **Carpetas de código** (ESC-05). ¿(a) Ofrecer la plantilla de exclusiones al crear el espacio si se detecta un proyecto; (b) aplicarla siempre sin preguntar; o (c) no tener exclusiones configurables? **Recomendación: (a).**
7. **Consolidación de versiones de origen `disco`** (ESC-15) **y de ediciones pendientes del miembro** (DUD-33). ¿(a) Conservar solo la última versión dentro de una ventana de 10 min (disco) y fusionar `put_version` no enviadas (miembro); o (b) conservar todas? **Recomendación: (a), desactivable por espacio.**
8. **D-23, archivo de enviados.** ¿(a) Guardar el contenido, con límite; o (b) solo el registro? **Recomendación: (a)**: además es lo que permite recuperar cambios perdidos tras restaurar un anfitrión (DUD-16). Y, si (a): ¿volver a proponer esos cambios tras una restauración de forma (a1) automática con revisión o (a2) manual? **Recomendación: (a2).**
9. **Pausa del freno con origen `disco`** (DUD-22). ¿(a) Congelar lo que ven los miembros en la revisión anterior a la ráfaga y retener sus propuestas; o (b) solo avisar, sin pausar? **Recomendación: (a).**
10. **Recuperación de la identidad** (DUD-06). ¿(a) Clave de recuperación guardada fuera del equipo que firma un certificado de sucesión; (b) claves en software exportables, renunciando al chip; o (c) sin recuperación (volver a emparejar)? **Recomendación: (a).**
11. **Transporte** (DUD-36). ¿(a) QUIC; o (b) TCP con multiplexación propia? **Recomendación: (a)** si la prueba de concepto de la fase 0 lo confirma en Windows y macOS.
12. **Sistemas de archivos admitidos** (ESC-20). ¿(a) Solo NTFS y APFS (ext4 en el nodo), rechazando exFAT, FAT32 y unidades de red; o (b) permitirlos con aviso y sin garantías? **Recomendación: (a).**
13. **Nombres no válidos creados en disco** (DUD-30). ¿(a) Registrarlos como "nombre no válido" y no servirlos a los miembros hasta que se renombren; o (b) renombrarlos automáticamente en disco? **Recomendación: (a).**
14. **Descarga de una revisión pasada con contenido no conservado** (DUD-19). ¿(a) Omitir esas entradas y listarlas al terminar; o (b) abortar la descarga? **Recomendación: (a).**
15. **Permiso `ver`** (DUD-20). ¿Incluye historial (solo metadatos), lista de la papelera y log del espacio? (a) Sí, sin hashes de contenido; (b) solo el catálogo actual. **Recomendación: (a).**
16. **Quitar un espacio** (DUD-25). ¿(a) Archivar por defecto (se conserva el historial y se puede reanudar) y eliminar el historial como acción aparte; o (b) eliminarlo todo al quitar? **Recomendación: (a).**
17. **Purga** (DUD-23). ¿Entra en (a) la fase 5, con el esquema preparado desde la fase 1; (b) la fase 1, en versión mínima; o (c) ninguna fase por ahora? **Recomendación: (a).**
18. **Tabla de límites y objetivos.** ¿Se adopta la sección "Límites y objetivos propuestos" como sustituta de S-04 y fuente de los criterios de rendimiento? **Recomendación: sí**, revisando las cifras tras las pruebas de concepto de la fase 0.
