# TT-0.05 — Prueba de concepto: almacén por bloques en paquetes

**Estado:** hecha (2026-11-18). Probado en Linux (2026-11-16) y en Windows (2026-11-17 y 18), en `F:` y en el disco mecánico `E:`: todas las pruebas pasan. Tamaños fijados (sección "Recomendación"). Enlace duro probado y decidido (D-58).

**Equipo de la prueba (Linux):** entorno de la sesión, 2 núcleos, ext4, Rust 1.97.0, `--release`. Sin antivirus: las cifras de velocidad y, sobre todo, las de archivos sueltos, serán peores en Windows con Defender.

## Qué se ha hecho

**Almacén** (`core/src/almacen/mod.rs`), siguiendo ARQ 6.1.1, D-24, D-33 y ESC-04:

- **Troceo** con FastCDC (`fastcdc` 5, variante 2020), en streaming: memoria constante aunque el archivo sea grande.
- **Huella** BLAKE3 de cada bloque y del contenido completo.
- **Compresión** zstd (nivel 3 por defecto). Si zstd no ahorra al menos un 5 %, el bloque se guarda sin comprimir (ESC-04): así no se paga descomprimir JPEG, docx, etc.
- **Paquetes de solo añadir** (`packs\000001.pack` …), con cabecera `ATMPAQ01`. Cada registro lleva `tipo · huella del bloque · datos`; la huella dentro del paquete permite detectar un índice que apunta al registro equivocado y, en el futuro, rehacer el índice si se perdiera la base. Al llegar al tamaño de paquete, se sella y se abre otro.
- **Índice** en las tablas reales `packs`, `chunks` y `contents` de `space.sqlite` (se crea con `db::open(DbKind::Space)`, el mismo esquema de `docs/esquema/space.sql`). Manifiesto: huella (32 B) + longitud (u32) por bloque; `NULL` si el contenido es un solo bloque (entonces la huella del contenido es la del bloque).
- **Lotes**: los bloques se escriben antes y fuera de la transacción; `confirmar` hace un único `fsync` por paquete tocado y después una transacción con el índice y el nuevo `packs.size`. Un lote que se suelta sin confirmar deja los paquetes como estaban.
- **Apagado**: al abrir, cada paquete sin sellar se recorta a su `packs.size` (último punto confirmado). Si un paquete mide **menos** de lo confirmado, faltan datos y se dice (`PaqueteIncompleto`), no se tapa.
- **Lectura** (SEC-31): todo bloque se verifica contra su huella al leerlo y el contenido entero al terminar. La descompresión tiene como límite de salida el tamaño que dice el índice, que no puede pasar del máximo de bloque. Un índice que apunta fuera de lo confirmado, a la cabecera, a otro registro, o declara tamaños imposibles da error sin leer fuera ni reservar memoria sin límite.
- **Verificación completa** (`verificar`): lee todos los bloques y dice cuáles están dañados y qué contenidos los usan.
- Los parámetros (tamaños de bloque, de paquete y nivel de zstd) se fijan al crear el almacén y se guardan en `parametros.txt`; un archivo manipulado (límites fuera de rango) impide abrirlo.

**Comparación de variantes** (`core/src/almacen/variantes.rs`): los mismos bloques (pseudoaleatorios, de 512 a 4096 bytes, que no se comprimen: el peor caso de ESC-04) guardados en paquetes (el almacén real), en un archivo por bloque (`chunks\ab\<huella>`, un nivel) y como BLOB en una base SQLite aparte. Mide escritura, lectura de 10 000 al azar, recorrer todo (lo que haría una copia de seguridad), espacio en disco y borrado. En Windows el espacio de los archivos sueltos es una **estimación** (clústeres de 4 KB más 1 KB de MFT por archivo); en Linux es el real.

**Medición por tipo de archivo** (`core/tests/comun/medicion.rs`): guarda la versión 1 de cada archivo leyéndolo del disco y dos versiones más con un cambio pequeño simulado **en memoria** (la carpeta no se toca):

| Tipo | Cambio simulado |
|---|---|
| Texto y código | v2: una línea insertada hacia la mitad. v3: otra hacia el primer cuarto y unas letras cambiadas al final |
| `.docx`, `.xlsx`, `.pptx`, OpenDocument | Se abre el zip, se inserta un texto en el XML principal y se vuelve a comprimir **entero**, como Office. v2 cambia también la forma de comprimir respecto al original; **v3 frente a v2** es la medida justa ("el mismo programa guarda dos veces") |
| PDF | Actualización incremental (se añade al final), como guardan anotaciones y formularios |
| PSD y otros binarios | 4 KB sobrescritos en un punto (v2) y en otro (v3), sin cambiar el tamaño |
| Fotos, vídeo, audio, `.iso`, `.zip`… | No se versionan (ARQ 6.3): se cuentan, no se guardan |

Los archivos por encima de 50 MB no se miden (sin copia anticipada, ARQ 6.1). Al final se reabre el almacén y se reconstruyen **todos** los contenidos guardados, comparando huellas.

## Cómo ejecutarlo

**Herramienta** (`core/examples/almacen.rs`):

```
cargo run --release -p atmosphere-core --example almacen -- medir <carpeta>
    [--almacen <dir>] [--medios 16,64,256] [--nivel 3] [--paquete-mb 128] [--salida informe.md]
cargo run --release -p atmosphere-core --example almacen -- millon [--almacen <dir>] [--bloques 1000000]
cargo run --release -p atmosphere-core --example almacen -- corpus <carpeta> [--escala 1]
… crear <almacén> · guardar <almacén> <archivos o carpetas> · verificar <almacén>
… estropear <almacén> [--bloque N] · reconstruir <almacén> <huella> <destino> · info <almacén>
```

`--almacen` elige dónde se crean los almacenes: para medir en el disco mecánico, una carpeta de ese disco.

**Tests rápidos** (`cargo test -p atmosphere-core`), en `core/tests/almacen.rs` y en los propios módulos:

| Qué comprueba | Test |
|---|---|
| Ida y vuelta: vacío, 1 byte, menos que el mínimo, justo el máximo, 3 MB, ceros, texto; también desde archivo en streaming | `ida_y_vuelta_de_contenidos_de_todos_los_tamanos` |
| Lo mismo dos veces (en el mismo lote y en otro) no ocupa más | `guardar_lo_mismo_dos_veces_no_ocupa_mas` |
| Verificación 2: texto con una línea más, menos del 5 % de la v1 | `texto_con_un_cambio_pequeno_ocupa_una_fraccion_minima` |
| Insertar un byte al principio solo cambia el primer bloque | `insertar_al_principio_solo_cambia_el_primer_bloque` |
| Deduplica entre archivos distintos | `deduplica_entre_archivos_distintos` |
| Un lote sin confirmar no deja rastro | `un_lote_sin_confirmar_no_deja_rastro` |
| Los paquetes se sellan al llenarse | `los_paquetes_se_sellan_al_llenarse` |
| Los parámetros viajan con el almacén | `los_parametros_se_guardan_con_el_almacen` |
| Verificación 5 simulada: recorte al último punto confirmado | `tras_un_apagado_se_recorta_al_ultimo_punto_confirmado` |
| Paquete más corto que lo confirmado: error, no silencio | `un_paquete_mas_corto_que_lo_confirmado_da_error_al_abrir` |
| Verificación 5 con procesos de verdad (6 muertes) | `matar_el_proceso_mientras_guarda_no_pierde_nada_confirmado` |
| Verificación 4: un byte cambiado (bloque comprimido y sin comprimir) se detecta, se sabe qué bloque y a quién afecta, lo demás sigue bien | `un_byte_cambiado_en_un_paquete_se_detecta_y_se_sabe_a_quien_afecta` |
| **SEC-31** bomba de descompresión (64 MB de ceros en 2 KB, con y sin tamaño declarado) | `sec31_una_bomba_de_descompresion_se_rechaza` |
| **SEC-31** índice con tamaños imposibles | `sec31_un_indice_con_tamanos_imposibles_se_rechaza` |
| **SEC-31** índice que apunta fuera del paquete, a la cabecera, desbordando, negativo | `sec31_un_indice_que_apunta_fuera_del_paquete_no_lee_fuera` |
| **SEC-31** bloque envenenado (índice hacia otro registro, datos que no son de su huella, tipo desconocido) | `sec31_un_bloque_envenenado_se_detecta` |
| **SEC-31** manifiesto cortado, cuenta o suma que no cuadra, orden cambiado | `sec31_un_manifiesto_manipulado_da_error` |
| **SEC-31** contenido adversario (ceros, patrón alterno) no fuerza bloques diminutos | `sec31_el_troceo_respeta_minimo_y_maximo_con_contenido_adversario` |
| **SEC-31** `parametros.txt` manipulado no sube el límite de descompresión | `sec31_parametros_manipulados_no_se_aceptan` |
| Variantes: las tres guardan lo mismo; generador determinista | `variantes::tests::*` (2) |
| Parámetros: válidos, imposibles, ida y vuelta en texto; hexadecimal | `almacen::tests::*` (3) |

**Batería larga** (`core/tests/fase0_set_d.rs`, `#[ignore]`):

| Test | Qué hace |
|---|---|
| `tt005_medir_corpus_sintetico` | Corpus sintético (~60 MB) con los tres tamaños medios; exige ida y vuelta completa |
| `tt005_medir_carpeta_real` | Lo mismo con los archivos de muestra de `atm-pruebas\permanentes\` (o con la carpeta de `ATM_SET_D_CARPETA`); si no existen, se salta y lo dice |
| `tt005_un_millon_de_bloques` | Paquetes, sueltos y BLOB con 100 000 bloques (`ATM_SET_D_BLOQUES` lo cambia; la medida se hizo con 1 000 000, que en Windows pasa de una hora) |
| `tt005_muerte_a_mitad_200_veces` | 200 muertes del proceso mientras guarda (paquetes de 1 MB para morir también al cambiar de paquete) |
| `tt005_bytes_cambiados_en_los_paquetes` | 20 bytes cambiados al azar: se detectan exactamente esos bloques y los contenidos que los usan |

Cada una deja su tabla en `target\tt005-<prueba>.md`.

**Todo seguido en Windows:**

```
.\pruebas -Modo Completas -Fase 0 -Set d                        # en el SSD
.\pruebas -Modo Completas -Fase 0 -Set d -Carpeta E:\atm-pruebas-temporales -SoloLargas -Filtro tt005_medir   # en el disco mecánico
```

**A mano** (verificaciones 4 y 5, con la herramienta):

```
almacen crear E:\alm ; almacen guardar E:\alm D:\mis-archivos
almacen estropear E:\alm ; almacen verificar E:\alm      → dice el bloque y los archivos afectados
almacen guardar E:\alm D:\otra-carpeta   (Ctrl+C o matarlo desde el Administrador de tareas a mitad)
almacen verificar E:\alm                 → "Paquete N recortado…" y "Todo bien"
```

## Archivos de muestra permanentes

`atm-pruebas\permanentes\` (299 MB, generados con `python scripts\datos\generar_permanentes.py`; ver su LEEME): código real (librerías Rust de cargo, biblioteca estándar de Python, el propio proyecto), la documentación del proyecto como texto, un registro de 15 MB, CSV/JSON/XML, 10 `.docx` (algunos con imágenes), 5 `.xlsx` (hasta 200 000 filas), 3 `.pptx`, 8 PDF, 3 PSD sin comprimir, una base SQLite, fotos JPG/PNG, un `.zip` y un archivo de 70 MB (por encima del umbral). Los tests solo los leen. Se pueden añadir documentos propios de Office para afinar la medida.

Primera medida en Linux (64 KB): ida y vuelta de **1989 de 1989** contenidos; v1 de Office al 100 %, texto y código al 17-44 %, PSD al 90 % y la SQLite al 20 %; versiones nuevas: CSV, registro, PSD y SQLite 0,1-0,5 %; PDF 3 %; Office v2 100 % (recomprimido) y v3 6-54 %. 184 MB/s.

## Resultados (Linux)

Todos los tests pasan: 20 de `almacen.rs`, 5 de los módulos y las 5 pruebas largas.

**Muerte a mitad de guardar** (verificación 5): 200 muertes en 85 s; en 192 el hijo había confirmado algo, en 159 la apertura tuvo que recortar el paquete abierto (79 MB en total). Se comprobaron los **17 850 contenidos** confirmados: todos se reconstruyen bien. La verificación final leyó 218 205 bloques en 4115 paquetes: **0 fallos**.

**Bytes cambiados** (verificación 4): 20 bytes cambiados al azar dañaron 19 bloques distintos (dos cayeron en el mismo); `verificar` encontró exactamente esos 19, señaló los 6 contenidos que los usan y los 62 restantes se reconstruyen bien.

**Corpus sintético** (escala 4: 131 archivos versionables, 45 MB; verificaciones 1, 2, 3 y 6). Ida y vuelta: **393 de 393** contenidos (3 versiones de 131 archivos) en cada tamaño. Crecimiento del almacén por tipo, con bloques de 64 KB de media (16/64/256):

| Tipo | Archivos | Tamaño | Almacén v1 | v1 / tamaño | Crece v2 | v2 / tamaño | Crece v3 | v3 / tamaño |
|---|---|---|---|---|---|---|---|---|
| .csv | 1 | 11,6 MB | 2,3 MB | 19,5 % | 17,6 KB | 0,1 % | 35,5 KB | 0,3 % |
| .json | 1 | 1,8 MB | 311 KB | 16,6 % | 58,3 KB | 3,1 % | 45,2 KB | 2,4 % |
| .md | 20 | 5,4 MB | 963 KB | 17,5 % | 367 KB | 6,7 % | 681 KB | 12,3 % |
| .rs | 80 | 1,8 MB | 354 KB | 19,0 % | 349 KB | 18,7 % | 357 KB | 19,1 % |
| .psd | 1 | 22,0 MB | 11,4 MB | 51,7 % | 34,9 KB | 0,2 % | 50,8 KB | 0,2 % |
| .pdf | 8 | 1,2 MB | 1,2 MB | 100,1 % | 551 KB | 45,7 % | 563 KB | 46,3 % |
| .docx | 12 | 633 KB | 633 KB | 100,1 % | 634 KB | 100,1 % | 634 KB | 100,1 % |
| .xlsx | 8 | 358 KB | 358 KB | 100,1 % | 358 KB | 100,1 % | 358 KB | 100,1 % |
| .jpg | 1 | 2 MB | no se versiona | | | | | |

Lectura:

- **Texto y binarios sin comprimir: se cumple lo esperado.** Un cambio en un CSV de 11,6 MB o en un PSD de 22 MB añade un 0,1-0,3 %. Los `.md` de ~280 KB (4-5 bloques) añaden más porque el cambio cae en uno de pocos bloques grandes.
- **Archivos más pequeños que unos pocos bloques no deduplican**: cada versión de un `.rs` de 20 KB es otra copia comprimida (19 %). Es lo que anticipaba ESC-04; con texto, la compresión ya deja la copia en una quinta parte.
- **Office: casi el tamaño completo, como prevé el diseño** (verificación 3). En los `.xlsx` sintéticos v2 bajó al 24 % con bloques de 16 KB, pero solo porque el original lo había comprimido el mismo programa que la simulación: con archivos de Office reales no hay que contar con ello. Hay que confirmarlo con los reales.
- **PDF con actualización incremental**: deduplica bien si los bloques son pequeños respecto al archivo (12 % con 16 KB, 46 % con 64 KB, 100 % con 256 KB en PDF de 150 KB).
- **zstd nivel 1 frente a 3** (64 KB): almacén un 17 % mayor (20,4 frente a 17,4 MB) sin ganar velocidad apreciable. Se queda el 3.

**Los tres tamaños medios** (y tres más, para ver la tendencia), mismo corpus:

| Medio (mín./máx. = ÷4/×4) | Almacén v1 | Crece v2 | Crece v3 | Bloques | Índice | MB/s v1 |
|---|---|---|---|---|---|---|
| 8 KB | 18,5 MB | 0,99 MB | 1,17 MB | 5271 | 1,1 MB | 116 |
| **16 KB** | 18,0 MB | 1,22 MB | 1,41 MB | 2787 | 0,6 MB | 124 |
| 32 KB | 17,6 MB | 1,53 MB | 1,76 MB | 1605 | 0,4 MB | 110 |
| **64 KB** | 17,4 MB | 2,31 MB | 2,66 MB | 979 | 0,3 MB | 135 |
| 128 KB | 17,0 MB | 3,27 MB | 3,52 MB | 678 | 0,3 MB | 142 |
| **256 KB** | 17,1 MB | 3,76 MB | 4,06 MB | 533 | 0,2 MB | 137 |

De cada versión nueva, ~1 MB es Office, que no depende del tamaño de bloque; lo que cambia es la parte de texto, PDF y PSD, que con 16 KB ocupa **entre 4 y 6 veces menos** que con 64 KB. El precio son ~3 veces más bloques en el índice (~126 bytes por bloque entre fila y entrada de manifiesto). La velocidad apenas cambia: la marcan zstd y BLAKE3, en un solo hilo.

**Un millón de bloques** (de 512 a 4096 bytes, 2,2 GB útiles; el peor caso de ESC-04):

| Variante | Archivos | En disco | Sobrecoste | Escribir | Bloques/s | Leer 10 000 al azar | Recorrer todo | Borrar |
|---|---|---|---|---|---|---|---|---|
| **paquetes** | 20 | 2343 MB | **+7 %** | 67,5 s | 14 820 | 0,14 s | **0,6 s** | **1,5 s** |
| sueltos | 1 000 000 | 3906 MB | +78 % | 41,5 s | 24 098 | 0,21 s | 30,9 s | 113,7 s |
| BLOB en SQLite | 1 | 3046 MB | +39 % | 39,6 s | 25 251 | 0,10 s | 0,5 s | 2,1 s |

- **Espacio:** los sueltos ocupan un 78 % más de lo útil (clústeres de 4 KB medio vacíos); los paquetes, un 7 % (el índice incluido). Coincide con ESC-04.
- **Recorrer y borrar** (lo que hace una copia de seguridad o una purga): 50-75 veces más lento con sueltos.
- **Escribir:** en Linux, sin antivirus, los paquetes son **los más lentos** (68 s frente a 40 s). No es el disco: por cada bloque el almacén consulta dos veces el índice (¿existe el bloque? ¿existe el contenido?) y escribe dos filas (bloque y contenido, porque aquí cada bloque es un contenido), y la variante BLOB solo una. Con bloques de 64 KB de verdad son ~900 MB/s de capacidad de índice, muy por encima de zstd y BLAKE3; aun así se apunta como mejora para la fase 1 (ver abajo). En Windows, con Defender revisando cada archivo nuevo, se espera que los sueltos sean mucho más lentos: es lo que hay que medir.
- **BLOB en SQLite** escribe y lee bien, pero ocupa un 39 % más (páginas de 4 KB con filas de 2 KB) y mete todos los datos en una base que hay que copiar entera; no ofrece nada que los paquetes no den.

**Conclusión de Linux:** paquetes, como proponía ESC-04. Los archivos sueltos quedan descartados por espacio y por coste de recorrer y borrar, aunque escriban rápido.

## Lo que estas medidas han cambiado en el diseño (D-58 y D-59)

La arquitectura guardaba por adelantado una copia de la versión actual de textos **y documentos** (D-21), contando con que iba comprimida. La tabla de arriba muestra que la copia de un Office o un PDF ocupa el 100 % y la de un PSD el 50 %: una carpeta de 50 GB de documentos habría ocupado 100 GB. Decidido el 2026-11-16:

- **D-58:** copia anticipada solo para texto (~20 %). Los documentos no se duplican; tienen versión cuando el cambio pasa por la app y, frente a cambios hechos en disco, el historial guarda un **enlace duro** (no ocupa espacio).
- **D-59:** de cada documento se conservan las 10 últimas versiones (modificable).

**Prueba del enlace duro** (`platform/src/enlace.rs`, tests `enlace::tests::*`, pasan en Linux): con las formas de guardar simuladas, guardar con un archivo nuevo (temporal y renombrar, el método de Word, borrar y crear) **conserva** la versión anterior en el enlace; escribir encima la **pierde**, y se detecta.

**Resultado en Windows:** el enlace duro no protege a los programas que escriben encima, y PDF Gear lo hace. Decidido (D-58): se acepta; se registra y se avisa. Descartado guardar una copia a mano antes de editar, porque duplica el documento. Programas reales: Con una COPIA de un documento, para Word, Excel y el lector de PDF que uséis:

```
cargo run -p atmosphere-platform --example enlace -- preparar F:\Atmosphere\atm-pruebas\temporales\prueba.docx
   (abrirlo con Word, cambiar algo, guardar y cerrar)
cargo run -p atmosphere-platform --example enlace -- comprobar F:\Atmosphere\atm-pruebas\temporales\prueba.docx
```

| Programa | Resultado (CONSERVADA / PERDIDA) |
|---|---|
| Word (.docx) | Sin probar (no hay licencia en el PC de pruebas). Microsoft documenta que guarda en un temporal, borra el original y renombra: es el caso que en la simulación da CONSERVADA |
| Excel (.xlsx) | Sin probar. Mismo método documentado que Word |
| PowerPoint (.pptx) | Sin probar |
| PDF Gear (.pdf, anotación guardada con Ctrl+G) | **PERDIDA** (2026-11-17): escribe encima del mismo archivo |
| Bloc de notas (.txt) | PERDIDA (2026-11-17), como se esperaba. Un editor de código, también |

## Resultados (Windows)

**Equipo:** PC de pruebas con Windows, `F:` (NTFS; se ha supuesto SSD sin comprobar el tipo), Defender activo, Rust 1.97.0, `--release`. Fecha: 2026-11-17. Lanzado con `cargo test --release -p atmosphere-core --test fase0_set_d -- --ignored --nocapture --test-threads=1`.

| Test | Resultado |
|---|---|
| `tt005_bytes_cambiados_en_los_paquetes` | **ok.** 19 bloques dañados de 372 detectados exactamente; 6 contenidos afectados; 62 sanos reconstruidos bien |
| `tt005_medir_carpeta_real` (`atm-pruebas\permanentes\`, 678 archivos) | **ok.** Ida y vuelta **1989 de 1989** en los tres tamaños, 0 fallos |
| `tt005_medir_corpus_sintetico` | **ok.** Ida y vuelta 393 de 393 en los tres tamaños |
| `tt005_muerte_a_mitad_200_veces` | **ok.** 200 muertes en 126 s; en 186 el hijo había confirmado algo; 109 aperturas recortaron el paquete abierto (70 MB en total); **7567 contenidos confirmados comprobados, 98 023 bloques verificados en 1864 paquetes, 0 fallos** |
| `tt005_un_millon_de_bloques` | Con 1 000 000: cortado a mano (ver abajo). Con 100 000: **ok** |

**Ahorro por tipo con los archivos de muestra** (versión 2 y 3 = lo que crece el almacén al guardar una versión con un cambio pequeño; v1 = la primera copia):

| Tipo | v1 / tamaño | v2 con 16 KB | v2 con 64 KB | v2 con 256 KB | v3 con 16 KB | v3 con 64 KB |
|---|---|---|---|---|---|---|
| CSV 19 MB | 25 % | 0,0 % | 0,1 % | 0,8 % | 0,1 % | 0,3 % |
| Registro 15 MB | 23 % | 0,0 % | 0,2 % | 0,2 % | 0,1 % | 0,2 % |
| JSON / XML | 7-10 % | 0,0 % | 0,1-0,2 % | 0,4-1,7 % | 0,1-0,2 % | 0,3-0,9 % |
| Código `.rs` (349) | 17-19 % | 6,3 % | 11,7 % | 16,2 % | 9,3 % | 14,3 % |
| Código `.py` (98) | 28-30 % | 18,3 % | 27,1 % | 28,7 % | 24,7 % | 28,5 % |
| Markdown, `.txt` (pequeños) | 40-45 % | 23-38 % | 32-43 % | 40-44 % | 29-43 % | 38-43 % |
| PSD sin comprimir 53 MB | 90 % | 0,2 % | 0,5 % | 2,3 % | 0,1 % | 0,5 % |
| SQLite 20 MB | 21 % | 0,1 % | 0,2 % | 0,3 % | 0,0 % | 0,1 % |
| PDF | 81 % | 1,1 % | 2,8 % | 8,6 % | 1,3 % | 3,0 % |
| `.docx` | 100 % | 98,6 % | 100 % | 100 % | **4,5 %** | 8,6 % |
| `.pptx` | 100 % | 99,6 % | 99,7 % | 100 % | **1,6 %** | 5,9 % |
| `.xlsx` | 100 % | 100 % | 100 % | 100 % | 50 % | 54 % |

Lectura:

- **Texto grande, PSD y bases de datos: casi gratis**, como prevé el diseño. Una versión con un cambio pequeño cuesta un 0,0-0,5 %.
- **Archivos de texto pequeños** (por debajo de unos pocos bloques) no deduplican: cada versión es otra copia comprimida (20-45 %). Con 16 KB mejora, porque caben más bloques en cada archivo.
- **Office:** v2 (recomprimido por otro programa) ocupa el 100 %; **v3, guardado por el mismo programa que v2, solo el 2-9 % en Word y PowerPoint** con bloques de 16-64 KB. Es una buena noticia que el diseño no esperaba (verificación 3): cuando el mismo programa guarda dos veces, las partes del zip que no cambian (imágenes, estilos) salen iguales. En Excel, la mitad. **Con D-58 los documentos no tienen copia anticipada, pero sus versiones sí se guardan en el almacén**, así que este ahorro se aprovecha. Hay que confirmarlo con documentos guardados por Office de verdad (los de muestra los crea Python).
- **Con 16 KB, todas las versiones ocupan entre la mitad y una cuarta parte que con 64 KB.**

**Velocidad de guardado de la v1** (162 MB): 34 MB/s con 16 KB, 109 MB/s con 64 KB, 115 MB/s con 256 KB. **La diferencia no es del tamaño de bloque, sino de la caché del disco**: la pasada de 16 KB fue la primera y leyó los archivos de `F:` en frío; las siguientes los encontraron ya en memoria. Con el corpus sintético, recién creado y por tanto en memoria, los tres tamaños dan lo mismo (112, 124 y 121 MB/s). Así que: **~110-120 MB/s con los archivos en memoria y ~35 MB/s leyendo del SSD en frío con Defender**. Para la indexación inicial manda el disco y el antivirus, no el almacén. (Comprobable lanzando `almacen medir atm-pruebas\permanentes --medios 64,16`: debería salir lenta la de 64.)

**Paquetes frente a archivos sueltos frente a SQLite.**

Con 100 000 bloques (220 MB útiles):

| Variante | Archivos | En disco | Sobrecoste | Escribir | Bloques/s | Leer 10 000 al azar | Recorrer todo | Borrar |
|---|---|---|---|---|---|---|---|---|
| **paquetes** | 4 | 234 MB | **+7 %** | **10,0 s** | 10 036 | 0,17 s | **0,0 s** | **0,0 s** |
| sueltos | 100 000 | 468 MB | +113 % | 55,4 s | 1806 | 0,47 s | 4,1 s | **107,1 s** |
| BLOB en SQLite | 1 | 304 MB | +39 % | 25,6 s | 3912 | 0,16 s | 0,0 s | 0,0 s |

(En Windows el espacio en disco es una estimación: clústeres de 4 KB más 1 KB de MFT por archivo.)

Con 1 000 000 de bloques (2,2 GB útiles), cortado a mano tras más de una hora; tiempos sacados de las fechas de las carpetas:

| Fase | Tiempo |
|---|---|
| Paquetes: escribir | 320 s (5 min) |
| Sueltos: escribir 1 000 000 de archivos | ~10 min |
| Sueltos: medir el espacio y leerlos todos | **más de 57 min, sin terminar** (con 100 000 tardó 4 s: con un millón, el sistema ya no los tiene en memoria y Defender revisa cada uno al abrirlo) |
| Sueltos: borrar y BLOB | no llegaron a empezar |

- **En Windows, los paquetes son además los más rápidos al escribir**: 5,5 veces más que los sueltos y 2,5 veces más que SQLite. En Linux era al revés; aquí pesa crear archivos con Defender.
- **Los sueltos son inviables**: el doble de espacio, borrar 100 000 tarda 107 s (los paquetes, nada), y recorrer un millón pasa de la hora. Es lo que haría una copia de seguridad del historial.
- **Paquetes con 1 millón: 3125 bloques/s, frente a 10 036 con 100 000.** El índice de 1 millón de filas ya no cabe en la caché de SQLite y cada bloque cuesta dos búsquedas. Con bloques de 16 KB de verdad, 3125 bloques/s siguen siendo ~50 MB/s, por encima de lo que da el disco en frío; queda como mejora para la fase 1 (hallazgo 3).

**Disco mecánico `E:`** (2026-11-18; `.\pruebas -Modo Completas -Fase 0 -Set d -Carpeta E:\atm-pruebas-temporales -SoloLargas -Filtro tt005_medir`; los archivos de muestra se leen de `F:` y los almacenes se crean en `E:`). Las dos mediciones pasan, con ida y vuelta completa (1989/1989 y 393/393) en los tres tamaños:

| Velocidad de guardado de la v1 | 16 KB | 64 KB | 256 KB |
|---|---|---|---|
| `F:`, archivos en memoria (repetición del 2026-11-18) | 24 MB/s (en frío) | 83 MB/s | 85 MB/s |
| **`E:` mecánico**, archivos de muestra | **76 MB/s** | 58 MB/s | 65 MB/s |
| **`E:` mecánico**, corpus sintético | 63 MB/s | 82 MB/s | 72 MB/s |

El mecánico es algo más lento (60-80 MB/s frente a 80-120), pero **no penaliza los bloques de 16 KB**: las diferencias entre tamaños son ruido, en un sentido o en otro. La escritura va en orden (paquetes de solo añadir), que es lo que mejor lleva un disco mecánico. La batería entera, que incluye leer todas las versiones de vuelta (bloques salteados), tardó lo mismo en `E:` que en `F:` (37,5 s frente a 36,3 s).

## Recomendación

- **Paquetes de 128 MB.** Decidido por las medidas: un millón de bloques de 2 KB son 20 archivos; más rápidos que las otras dos variantes en Windows y sin coste al recorrer o borrar.
- **Bloques de 16 KB de media (4 / 16 / 64 KB)** por debajo del umbral de 50 MB. Las versiones ocupan entre la mitad y una cuarta parte que con 64 KB (también en Office, el 2-5 %), y la velocidad es la misma, también en el disco mecánico (la lentitud medida la primera vez era la caché, no el bloque). A cambio, el índice es 2,3 veces mayor: 1,2 % del contenido (1,9 MB por cada 162 MB), frente al 0,5 %. Por encima de 50 MB, la propuesta de ESC-04 (media de 1 MiB).
- **zstd nivel 3**, sin comprimir si no ahorra un 5 %.

## Qué cambia en el diseño

- **`D-58` y `D-59`** (arriba): copia anticipada solo para texto; documentos sin duplicar, con enlace duro frente a cambios en disco y las 10 últimas versiones. Cambian ARQ 6.1, 6.3, 6.5 e INV-04 (arquitectura v0.10).
- **`D-24`, parámetros fijados:** paquetes de 128 MB; bloques de 4/16/64 KB por debajo del umbral y 1 MiB de media por encima; zstd 3, sin comprimir si no ahorra un 5 %. Están en ARQ 6.1.1 y en la tabla de límites desde el set I.
- **Set I:** los parámetros pasan de `parametros.txt` a `space.sqlite` (migración 2, hallazgo 1); los hallazgos 0 y 2 a 5 están en ARQ 6.1.1 y en el plan de la fase 1.

## Hallazgos para la fase 1

0. **Cómo guardar las versiones de documentos (D-59).** Office y PDF no deduplican (100 % por versión) y ahora se purgan al pasar de 10 versiones. Guardarlos como archivo entero en `whole\` hace que purgar sea borrar un archivo; en bloques habría que compactar paquetes. Los PSD sí deduplican (0,2 % por versión): conviene decidir por si el contenido se comprime o no, no por la extensión. Decidir con las medidas de archivos reales.

1. **Los parámetros del almacén no están en el esquema.** El prototipo los guarda en `parametros.txt`. Propuesta: columnas `chunk_min`, `chunk_avg`, `chunk_max`, `pack_size` y `zstd_level` en `space` (migración 2 de `space.sql`). Deben ser inmutables tras crear el espacio: cambiarlos no rompe lo guardado (cada bloque lleva su longitud) pero el máximo es el límite de descompresión.
2. **Paquete sin sellar tras morir justo al cambiar de paquete.** Si el proceso muere entre abrir el paquete nuevo y confirmar, el anterior queda sin sellar en el índice (bien recortado, pero sin `sealed = 1`). No pierde nada; en la fase 1, al abrir, sellar todos los paquetes sin sellar menos el último.
3. **Coste de índice por bloque.** Dos consultas por bloque (bloque y contenido) en el camino de guardar. Mejoras posibles si hiciera falta: un filtro en memoria de huellas conocidas, o consultar por lotes.
4. **Un solo hilo.** Trocear, BLAKE3 y zstd van en serie: ~120-140 MB/s en este entorno. Con varios archivos a la vez (o zstd en otro hilo) se puede multiplicar si la indexación inicial de una carpeta grande resulta lenta en Windows.
5. **La huella va también en el paquete**: permite rehacer el índice entero leyendo los paquetes si `space.sqlite` se perdiera (no implementado; anotarlo en la recuperación, ARQ 6.8).
