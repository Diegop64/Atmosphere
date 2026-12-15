---
id: HU-1.12
titulo: Guardar una versión al modificar un archivo desde otro programa
fase: 1
epica: E1.3 Versiones
tamano: L
estado: hecha
depende_de: [HU-1.06, TT-0.03, TT-0.04]
vistas: [V-01, V-03]
avisos: []
---

# HU-1.12 — Guardar una versión al modificar un archivo desde otro programa

**Como** dueño de una carpeta compartida, **quiero** que al guardar un documento desde su programa habitual se conserve la versión anterior, **para** poder volver atrás sin haber hecho nada especial.

## Cómo se comprueba en la app

- [x] Edito un `.txt` de la carpeta compartida con el Bloc de notas y guardo: en menos de 5 segundos el archivo muestra una versión más. — El usuario en la app; batería, paso 3 (el guardado más lento, 2,13 s).
- [x] La versión anterior se puede abrir y su contenido es el de antes de editar. — Batería, paso 11: las 13 versiones se reconstruyen idénticas a lo escrito. Abrirla desde la ventana llega con el set F (`D-78`).
- [x] Diez guardados con cambios, espaciados más que la ventana de autoguardado, dan diez versiones. — Batería, paso 3. El autoguardado (D-36) llega en el set H; hoy cada guardado es una versión.
- [x] Un `.docx` guardado desde Word (que guarda con un archivo temporal) conserva su historial: es el mismo archivo con una versión más. — El usuario con Word; batería, paso 5.
- [x] La vigilancia queda armada (primera lectura pedida) antes del escaneo inicial: un cambio hecho justo al arrancar no se pierde (TT-0.04). — Batería, pasos 2 y 12.
- [x] Los cambios detectados se aplican en lotes de hasta 500 en una transacción; ninguna operación de la interfaz espera más de 1 s mientras tanto. Se mide si confirmar cada lote en disco (`fsync` del WAL, con Defender) produce pausas de varios segundos como en TT-0.11, y si `synchronous=NORMAL` para los cambios de origen disco las quita.

## Referencias

- Set I: TT-0.04, TT-0.11 · ARQ 6.4.1, 6.5
- ARQ 6.1, 6.4, 6.5 · D-21, D-58 · INV-04 · H-27
- Pantallas (INTERFAZ.md): V-01, V-03
- Depende de: HU-1.06, TT-0.03, TT-0.04

## Notas de desarrollo

- 2026-11-16, D-58/D-59: la copia anticipada es solo para texto. El criterio del `.docx` guardado desde Word se cumple con el enlace duro (versión anterior conservada sin copia), si la prueba del set D con programas reales lo confirma; si no, ese criterio pasa a ser «queda registrado como contenido anterior no conservado». Añadir criterio: compartir documentos de Office no hace crecer el historial.
- 2026-11-28, set I: En TT-0.11 la transacción de un lote tardó p95 0,3-1,3 s y como mucho 4,9 s, y un listado llegó a 4,6 s, aunque cada operación cuesta 0,2 ms. Decidido medirlo aquí (FASE-1.md).
- 2026-12-14, set E: código hecho; **falta comprobarlo en el PC** (`.\pruebas -Completas 1a,1a2,1b,1c,1d,1e` y las casillas con el Bloc de notas y Word). Decisiones en `D-78`.
  - **Vigilancia** (`app::nucleo::vigilancia`): un hilo por carpeta compartida, armado antes del alta y de la lectura al abrir la app (TT-0.04); rutas → 2 s sin avisos → grupos de hasta 500. Si Windows pierde avisos, y al abrir la app, lectura completa comparada con la lista (`core::reconciliar::comparar_con_disco`).
  - **Núcleo** (`core::reconciliar`): decide por tamaño, fecha e identificador; lee lo que cambió con `indexar::procesar` y, con otra huella, versión de origen `disco` (`Cola::aplicar_disco`: una revisión y una transacción por grupo, entradas `nueva_version` y `crear`). Un guardado tipo Word es el mismo archivo con una versión más; un documento reescrito en su sitio deja su versión anterior como «contenido no conservado». Lo nuevo entra y se prepara; lo borrado queda «No está en el disco».
  - **Pausas (TT-0.11):** el escritor puede confirmar los grupos de origen disco con `synchronous=NORMAL` (`Cola::sincronia_disco_normal`); por defecto `FULL` hasta que decida el usuario con las cifras de la batería (paso 10).
  - En la ventana: la lista y el panel se actualizan solos; Tareas muestra «Cambios en el disco». Abrir una versión anterior desde la ventana llega con el set F; aquí la batería reconstruye cada versión.
  - Tests: `core/tests/reconciliar.rs` (8). Integración (`D-74`): `app\tests\fase1_set_e.rs`, 13 pasos.
- 2026-12-15, cierre del set E. En el PC: `.\pruebas -Completas 1a,1a2,1b,1c,1d,1e` (`pruebas-2026-12-14_213956`): 235 de 235, la batería `fase1_set_e` con los 13 pasos y la vigilancia de Windows. El usuario comprobó en la app que guardar un `.txt` y un documento de Word crea versiones. `synchronous`: se queda `FULL` (`D-78`). Medida con 5.000 cambios (batería, pasos 9 y 10): con `FULL`, interfaz p95 39 ms y máximo 114 ms, guardados en 4,6 s; con `NORMAL`, p95 57 ms y máximo 344 ms, en 5,0 s. Sin las pausas de varios segundos de TT-0.11.
