---
id: HU-1.06
titulo: Indexar el contenido en segundo plano
fase: 1
epica: E1.2 Crear y explorar una carpeta compartida
tamano: L
estado: en_revision
depende_de: [HU-1.05, TT-0.05]
vistas: [V-01, V-12]
avisos: []
---

# HU-1.06 — Indexar el contenido en segundo plano

**Como** dueño de una carpeta compartida, **quiero** que la app calcule y guarde el contenido de los archivos sin bloquear la ventana, **para** que la carpeta compartida quede protegido aunque sea grande.

## Cómo se comprueba en la app

- [ ] Tras crear una carpeta compartida, cada archivo pasa de "indexando" a "al día" y una barra muestra el avance.
- [ ] Cerrar la app a mitad y volver a abrirla continúa donde lo dejó.
- [ ] Durante la indexación se puede navegar sin esperas apreciables.
- [ ] Una carpeta compartida de 50 000 archivos y 20 GB termina en menos de 10 minutos en SSD.
- [ ] Los parámetros del almacén (bloques de 4/16/64 KB, 1 MiB de media por encima del umbral, paquetes de 128 MB, zstd 3) se guardan en `space.sqlite` al crear la carpeta y no se pueden cambiar después; una base migrada desde la v1 los copia una vez de `parametros.txt` (MODELO-DATOS 3.3, punto 4 del set I).
- [ ] Indexar 50 000 archivos / 20 GB leyendo del disco en frío con Defender termina en menos de 10 minutos; si un solo hilo no llega (en TT-0.05 se midieron 24-35 MB/s en frío), se lee y se calcula la huella con varios hilos.

## Referencias

- Set I: TT-0.05 (recomendación y hallazgos 2 a 4), TT-0.11 · MODELO-DATOS 3.5
- ARQ 6.1.1, 6.5 · D-21, D-24, D-58 · ESC-09
- Pantallas (INTERFAZ.md): V-01, V-12
- Depende de: HU-1.05, TT-0.05

## Notas de desarrollo

- 2026-11-16, D-58/D-59: la indexación solo guarda en el almacén los archivos de texto; de los documentos calcula la huella y crea el enlace duro. El objetivo de 20 GB en 10 minutos se alivia: hay mucho menos que escribir.
- 2026-11-28, set I: Los parámetros del almacén pasan a la base (decidido por el usuario). Objetivo de la fase B en riesgo: medirlo con `tt011_indexacion_de_una_carpeta` (`ATM_SET_I_INDEXAR`) antes de cerrar la historia.
- 2026-12-11, set C: código hecho; falta comprobarlo en el PC (`en_revision`).
  - **Fase B** (`core::indexar`): al terminar el alta, la app prepara el historial sola, en segundo plano. Hasta 4 hilos leen cada archivo **una vez**: tipo por el contenido (`core::categoria`, ARQ 6.3), huella BLAKE3 y, en los textos hasta 50 MB, trocear y comprimir. Un solo escritor (`core::cola`) guarda por lotes: bloques en los paquetes, un `fsync`, y en una transacción el índice, la versión 1 completada y `disk_state` a `ok` (MODELO-DATOS 3.3, regla 11). Documentos: enlace duro en `whole\<huella>` (`D-58`). Fotos, vídeos y textos de más de 50 MB: solo la huella. Extensión engañosa: documento, con `mime = sospechoso:<tipo>`. Decisiones en `D-76`.
  - Se puede pausar (V-12) y cerrar la app a mitad: lo confirmado se queda y al abrir continúa con lo que falta. Un archivo que cambia mientras se lee se repite al final; uno en uso o desaparecido queda `en_uso` / `ausente`.
  - **Almacén:** se abre con los parámetros de `space.sqlite` (`Almacen::abrir_espacio`; en una base de la v1 se copian una vez de `parametros.txt`); al abrir sella los paquetes que quedaron sin sellar (TT-0.05, hallazgo 2); los bloques se preparan fuera del escritor (`almacen::preparar`) y el escritor único comparte su conexión con el almacén.
  - Tests: `core/tests/indexar.rs` (también el sellado y los parámetros) y `core::categoria`. Integración (`D-74`): `app\tests\fase1_set_c.rs`, pasos 2 a 10, con 50 000 archivos y unos 20 GB.
  - Pendiente: `tt011_indexacion_de_una_carpeta` con una carpeta real en frío; la batería lee archivos recién escritos (caché de Windows).
