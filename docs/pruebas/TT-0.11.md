# TT-0.11 — Confirmar límites, objetivos y parámetros con mediciones

**Estado:** hecha (2026-11-28, set I). Funciona: todos los objetivos que se pueden medir sin el código de las fases siguientes se cumplen en el PC de pruebas, con dos hallazgos que pasan a la fase 1. La tabla de límites y objetivos de `FASES-DESARROLLO.md` (v0.11) ya no tiene estimaciones: cada fila dice si está medida, fijada o es un objetivo de una fase posterior, y de dónde sale su dato.

**Equipo de la prueba:** PC de pruebas con Windows 11 Pro, Defender activo, disco `F:` (NTFS), Rust 1.97.0, `--release`, 2026-11-28 (ejecución `target\pruebas-2026-11-28_190119.log`: 141 de 141). Antes, en el entorno Linux de la sesión, sin antivirus y con la vigilancia simulada.

## Qué se probó y cómo ejecutarlo

Batería `fase0_set_i` en dos módulos, con sus pruebas largas marcadas `#[ignore]`:

```
.\pruebas -Modo Completas -Fase 0 -Set i
cargo test --release -p atmosphere-platform --test fase0_set_i -- --ignored --nocapture --test-threads=1
cargo test --release -p atmosphere-core     --test fase0_set_i -- --ignored --nocapture --test-threads=1
```

Cada prueba deja su tabla en `target\tt011-<prueba>.md` (en la ejecución del PC quedaron en `atm-pruebas\target\`; corregido después).

| Prueba | Qué hace |
|---|---|
| `tt011_tormenta_50000_archivos` (`platform`) | Descomprime 50 000 archivos (1 GB) en una carpeta mientras la vigilancia de TT-0.04 (`ReadDirectoryChangesW`, búfer de 64 KB) recoge las rutas y un reconciliador las pasa al catálogo real (`space.sqlite`) en **lotes de 500**, con ventana de estabilidad de 2 s y comparación barata (tamaño y fecha). Fase larga fuera de la transacción (`stat` y huella BLAKE3); fase corta, una transacción por lote con `versions`, `entries`, `entry_revs`, `disk_state` y `log` encadenado. Otro hilo lista carpetas cada 100 ms, como la interfaz. Al final, catálogo y disco deben coincidir exactamente (rutas, tamaños y huellas) |
| `tt011_tormenta_50000_archivos_con_almacen` | Lo mismo guardando además la copia anticipada de todo en el almacén (como si todo fuera texto: el peor caso) |
| `tormenta_pequena_el_catalogo_coincide` | 2 000 archivos con modificaciones, borrados y una carpeta borrada entera; corre siempre (protege el banco de pruebas) |
| `tt011_viaje_en_el_tiempo` (`core`) | 100 000 entradas y 500 000 cambios con versiones, bloques, historia de entradas y registro: listar una carpeta en revisiones al azar, "qué cambió entre dos revisiones", tamaño de la base y verificación del registro |
| `tt011_diecinueve_versiones_de_40_mb` | 19 versiones de un CSV de 40 MB con 3 líneas insertadas y 2 cambiadas cada vez, con bloques de 16 KB y de 64 KB |
| `tt011_indexacion_de_una_carpeta` | Fases A y B de la indexación sobre una carpeta real (`ATM_SET_I_INDEXAR`); opcional |

Para poder recoger rutas sin parar la vigilancia se añadió `Vigilante::tomar_pendientes` (un solo bloqueo por lectura); además, `almacen::huella_de_archivo`, `almacen::huella_de_bytes` y `db::rusqlite` reexportado. Sin dependencias nuevas.

## Resultados

**Tormenta** (PC):

| Medida | Solo huella | Con copia anticipada | Objetivo |
|---|---|---|---|
| Extracción | 50 000 archivos, 1 052 MB en 76,3 s (655 archivos/s) | 48,3 s (1 036 archivos/s) | — |
| Vigilancia | 151 043 avisos, **0 desbordamientos** | 151 033, 0 | — |
| **Catálogo al día tras terminar la extracción** | **28,8 s** | **105,2 s** | < 3 min: cumple |
| **Listar una carpeta durante la tormenta** | **p95 3,8 ms**, mediana 0,2 ms, **máx. 4,6 s** | p95 5,2 ms, máx. 3,6 s | p95 < 1 s: cumple |
| **Fase corta, por operación** | **p95 0,2 ms**, máx. 88 ms | p95 0,2 ms, máx. 41 ms | p95 < 50 ms: cumple |
| Fase corta, por lote (transacción entera) | p95 1,27 s, **máx. 4,9 s** | p95 0,30 s, máx. 4,1 s | — |
| Fase larga, por lote | p95 0,40 s | p95 1,49 s, máx. 6,7 s | — |
| `space.sqlite` | 48,9 MB (1 015 bytes por entrada) | 57,1 MB (1 186) | — |
| Comprobación final | 50 000 archivos y 525 carpetas: **0 diferencias, 0 huellas distintas** | 0, 0; almacén bien reconstruido | todo 0 |

**Catálogo y almacén** (PC):

| Medida | Valor | Objetivo |
|---|---|---|
| Listar una carpeta de 1 000 hijos en una revisión al azar (100 000 entradas, 500 000 cambios) | **p95 3,2 ms**, máx. 4,3 ms | < 200 ms: cumple |
| Qué cambió entre dos revisiones (sin índice) | 62 ms para 1 000 revisiones, 112 ms para 100 000 (recorre toda la historia) | — |
| `space.sqlite` | 393 MB: **999 bytes por entrada** y **625 por cambio**. 1 M de entradas con 1,5 versiones (supuesto de ESC-12): **1,31 GB**; en el límite de 5 M de filas históricas: **4,1 GB** | ≤ 1,6 GB: cumple |
| Verificar el registro (rehacer la cadena) | **0,5 s por millón** de entradas, 0 rotas | 1 M < 30 s: cumple |
| 19 versiones de un archivo de 40 MB | **2,7 MB** con bloques de 16 KB (3,7 MB con 64 KB); las 20 versiones se reconstruyen | < 5 MB: cumple |
| Indexación de una carpeta real | No lanzada (opcional) | — |

En Linux (sin antivirus, vigilancia simulada), para comparar: catálogo al día 10 s y 20 s; listar una carpeta, p95 < 6 ms; poblar la base de 100 000 / 500 000, 67 s (en el PC, 927 s).

## Parámetros fijados

| Parámetro | Valor | Por qué |
|---|---|---|
| Umbral de archivo grande | 50 MB, configurable por carpeta | Con `D-58` solo decide la copia anticipada del texto y qué bloques se usan; un texto de 50 MB con bloques de 16 KB son ~3 200 bloques y ~190 KB de índice |
| Umbral de texto | 5 MB | Ninguna medida pide moverlo |
| Bloques | 4/16/64 KB bajo el umbral; 1 MiB de media por encima | TT-0.05 y las 19 versiones de arriba; 1 MiB sin medida propia (se comprueba en la fase 1) |
| Paquetes y compresión | 128 MB; zstd 3 | TT-0.05 |
| Ventana de autoguardado | 10 minutos (`D-36`) | Ninguna medida la mueve; lo que acota es que un archivo pequeño es otra copia comprimida por versión |
| Freno | Más de 100 borrados o modificaciones en 5 minutos (`D-44`) | Descomprimir 50 000 archivos no lo dispara: solo cuenta borrados y modificaciones |
| Ventana de estabilidad | 2 s | La tormenta se midió con ella |

## Limitaciones encontradas

- **Pausas de varios segundos.** La mediana y el p95 cumplen de sobra, pero algunas transacciones de lote tardaron hasta 4,9 s y algún listado de la interfaz hasta 4,6 s. Las operaciones en sí cuestan 0,2 ms: el tiempo se va en confirmar en disco (`fsync` del WAL), probablemente con Defender. **Decidido por el usuario:** se mide en la fase 1 (set E de `FASE-1.md`), probando `synchronous=NORMAL` para los cambios de origen disco.
- **Escrituras masivas lentas en el PC.** Poblar la base de prueba tardó 927 s frente a 67 s en Linux. Es preparación de la prueba, no un objetivo, pero apunta a lo mismo: SQLite con Defender en Windows.
- **"Qué cambió entre dos revisiones"** recorre toda la historia sin un índice sobre `seq_from` (del orden de 1 s con 5 M de filas). **Decidido:** índice `entry_revs_seq` en el esquema v1.2 (TT-0.13); con él, la consulta va directa (comprobado con el plan de SQLite).
- **La tabla de límites suponía 1,5 versiones por entrada** para los 1,6 GB; con el límite de 5 M de filas históricas la base ronda los 4,1 GB. Anotado en la tabla.
- **La indexación de una carpeta real no se ha medido.** Es el único objetivo en riesgo (34 MB/s necesarios frente a 24-35 MB/s medidos en frío en TT-0.05); pasa al set C de la fase 1.
- No se ha medido la memoria (fase B < 300 MB, escaneo < 200 MB): se mide en la fase 1.
- Lo que necesita red y protocolo (resincronización, propagación, puesta al día, transferencias) no se puede medir en la fase 0; queda como objetivo de su fase, con el dato de la fase 0 que lo respalda (TT-0.06, TT-0.08).

## Qué cambia en el diseño

- **`FASES-DESARROLLO.md` v0.11:** la tabla de límites y objetivos, fila a fila con su dato; S-07 corregido ("200 000 cambios seguidos", no "en un minuto": un programa no pasa de ~2 000 por segundo en el PC; ARQ 14).
- **Esquema v1.2:** índice `entry_revs_seq` (decidido por el usuario).
- **Plan de la fase 1:** medir las pausas de varios segundos (decidido por el usuario) y la indexación de una carpeta real.

## Pendiente

- Opcional: `tt011_indexacion_de_una_carpeta` con una carpeta real de 10-20 GB, mejor tras reiniciar (`$env:ATM_SET_I_INDEXAR = "<carpeta>"` y `.\pruebas -Modo Completas -Fase 0 -Set i -SoloLargas -Filtro tt011_indexacion`). Si no se hace, se hace en el set C de la fase 1.
