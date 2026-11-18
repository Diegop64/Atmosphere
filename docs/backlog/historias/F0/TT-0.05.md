---
id: TT-0.05
titulo: Prueba de concepto: almacén por bloques en paquetes
fase: 0
epica: E0.1 Cimientos técnicos
tamano: L
estado: hecha
depende_de: []
vistas: []
avisos: []
---

# TT-0.05 — Prueba de concepto: almacén por bloques en paquetes

**Como** equipo de desarrollo, **quiero** un prototipo que trocea, comprime y guarda versiones en paquetes, medido con archivos reales, **para** fijar los tamaños de bloque y confirmar cuánto ahorra de verdad.

## Cómo se comprueba

- [x] Se mide el tamaño de cada versión nueva con código, texto, .docx, .xlsx, PDF y PSD reales. (Windows, 2026-11-17, con `atm-pruebas\permanentes\`: código real; Office y PDF generados con formato real. Conviene repetirlo añadiendo documentos guardados con Office.)
- [x] Se comparan paquetes frente a un archivo por bloque en NTFS con un millón de bloques. (Con un millón, los sueltos no terminaron de recorrerse en más de una hora; tabla completa con 100 000.)
- [x] Quedan fijados los tamaños mínimo, medio y máximo de bloque y el tamaño de paquete: 4/16/64 KB y 128 MB (`docs/pruebas/TT-0.05.md`); el disco mecánico no penaliza los 16 KB.
- [x] Se mide la velocidad de indexación en SSD y en disco mecánico. (`F:`: ~35 MB/s en frío con Defender, ~80-120 MB/s con los archivos en memoria. Mecánico `E:`: 60-80 MB/s, 2026-11-18.)
- [x] (Añadido, D-58) Se comprueba con Word, Excel y un lector de PDF reales si un enlace duro conserva la versión anterior al guardar. (PDF Gear y Bloc de notas: no, escriben encima. Word y Excel: sí según Microsoft, sin licencia para probarlo. Decidido en D-58: se acepta, sin copias.)

## Pruebas automáticas

- [x] Funcionamiento (`core/tests/almacen.rs`): ida y vuelta de todos los tamaños, deduplicación (misma versión, entre archivos, insertar al principio), ahorro en texto, lote sin confirmar, sellado de paquetes, parámetros.
- [x] Casos límite: recorte tras apagado simulado, paquete más corto que lo confirmado, muerte del proceso (6 veces), byte cambiado en bloque comprimido y sin comprimir.
- [x] SEC-31 (`Cubre: SEC-31`): bomba de descompresión, tamaños imposibles, índice fuera del paquete, bloque envenenado, manifiesto manipulado, troceo adversario, parámetros manipulados.
- [x] Largas (`core/tests/fase0_set_d.rs`): `tt005_medir_corpus_sintetico`, `tt005_medir_carpeta_real`, `tt005_un_millon_de_bloques`, `tt005_muerte_a_mitad_200_veces`, `tt005_bytes_cambiados_en_los_paquetes`. Pasan en Linux y en Windows (2026-11-17).

## Referencias

- ARQ 6.1.1 · D-24, D-33 · ESC-04 · SEC-31

## Notas de desarrollo

- Código: `core/src/almacen/` (almacén y comparación de variantes), `core/examples/almacen.rs` (herramienta), `core/tests/almacen.rs`, `core/tests/fase0_set_d.rs`, `core/tests/comun/` (medición y muerte, compartidos). Resultado: `docs/pruebas/TT-0.05.md`.
- Dependencias nuevas: `fastcdc` 5, `zstd` 0.14, `blake3` 1.8; para los tests, `zip` y `flate2` (sin las opciones por defecto). `deny.toml` admite BSD-2-Clause por `zstd-sys`.
- Error encontrado y corregido durante el desarrollo: al llenarse un paquete se volvía a abrir el mismo, porque en la base seguía sin sellar hasta confirmar el lote. Lo detectó `los_paquetes_se_sellan_al_llenarse`; ahora el paquete nuevo se crea en el momento.
- Set D (2026-11-16): todo probado en Linux. Hallazgos para la fase 1 (parámetros fuera del esquema, paquete sin sellar tras morir al cambiar de paquete, coste de índice por bloque, un solo hilo) en el resultado.
- Las medidas destaparon que la copia anticipada duplicaba los documentos (H-33). Decisiones D-58 (copia solo para texto; enlace duro para documentos, a prueba) y D-59 (10 últimas versiones por documento). Prueba del enlace: `platform/src/enlace.rs` y `platform/examples/enlace.rs`.
- 2026-11-18: pruebas rápidas en Windows (83/83) y medición en el disco mecánico. Historia cerrada.
