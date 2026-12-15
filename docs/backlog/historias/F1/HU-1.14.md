---
id: HU-1.14
titulo: Ver el historial de un archivo
fase: 1
epica: E1.3 Versiones
tamano: M
estado: hecha
depende_de: [HU-1.12]
vistas: [V-03]
avisos: []
---

# HU-1.14 — Ver el historial de un archivo

**Como** dueño de una carpeta compartida, **quiero** ver la lista de versiones de un archivo con su fecha, tamaño y origen, **para** saber cuándo y cómo cambió.

## Cómo se comprueba en la app

- [ ] El historial lista las versiones de la más reciente a la más antigua, con fecha, tamaño y origen (este equipo, desde otro programa, restauración).
- [ ] En archivos de texto se muestran las líneas añadidas y quitadas de cada versión.
- [ ] Cualquier versión se puede abrir en modo solo lectura y guardar como copia aparte.

## Referencias

- ARQ 6.8 · INTERFAZ V-03
- Pantallas (INTERFAZ.md): V-03
- Depende de: HU-1.12

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-15, set F: código hecho; **falta comprobarlo en el PC** (`.\pruebas -Completas 1a,1a2,1b,1c,1d,1e,1f` y las casillas). Decisiones en `D-79`.
  - **Núcleo:** `Lector::versiones` y `Lector::eventos` (`core::espacio`); el almacén se lee con la app en marcha con `Almacen::para_leer` (modo lectura, sin migrar). Las cifras de líneas se calculan al abrir el historial (200 ms por versión, un segundo en total) y se guardan con `Cola::anotar_cifras`.
  - **App:** `app::nucleo::historial` (comandos `historial`, `comparar`, `abrir_version`, `guardar_version`). «Abrir esta versión» escribe «informe (v3, solo lectura).md» en `versiones-abiertas\` de la carpeta de datos y la abre el Explorador; «Guardar una copia…» abre el diálogo de Windows desde el núcleo con «informe (v3).md».
  - **Ventana (V-03.a):** botón «Historial» en el panel, Archivo › Historial y `Ctrl+H`; tabla con casillas (dos como mucho), Nº, Fecha, Origen, Cambios y Tamaño, «Actual» y los hechos del registro intercalados; panel derecho con la versión seleccionada; `Esc` vuelve. Restaurar, deshabilitado hasta el set G.
  - Tests: `core/tests/historial.rs` (3), `app/src/nucleo/historial.rs` (2). Integración (`D-74`): `app\tests\fase1_set_f.rs`, 12 pasos.
- 2026-12-15, cierre del set F. En el PC: `.\pruebas -Completas 1a,1a2,1b,1c,1d,1e,1f` (`pruebas-2026-12-15_230808`): 250 de 250, con la batería `fase1_set_f` (12 pasos). El usuario comprobó en la app el historial y la comparación de un `.txt` y de un `.docx` (este, con «Abrir las dos»).
