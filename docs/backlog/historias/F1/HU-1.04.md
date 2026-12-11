---
id: HU-1.04
titulo: Crear una carpeta compartida sobre una carpeta
fase: 1
epica: E1.2 Crear y explorar una carpeta compartida
tamano: M
estado: hecha
depende_de: [HU-1.02, TT-0.12]
vistas: [V-06, V-01]
avisos: [A-18]
---

# HU-1.04 — Crear una carpeta compartida sobre una carpeta

**Como** usuario de la app, **quiero** elegir una carpeta de mi equipo y convertirla en una carpeta compartida, **para** empezar a versionar su contenido.

## Cómo se comprueba en la app

- [x] Tras elegir una carpeta y un nombre, la carpeta compartida aparece en la barra lateral. — Batería, pasos 4, 5 y 13 (`espacios` es lo que pinta la barra lateral).
- [x] No se puede elegir una carpeta dentro de otra carpeta compartida, ni la raíz de un disco, ni un disco que no sea NTFS; cada caso muestra su motivo. — Batería, pasos 3 y 11, y `fase1_set_b_admin_disco_fat32` (disco FAT32 de verdad con `diskpart`).
- [x] En el disco aparece la carpeta oculta `.atmosphere` y la carpeta elegida no se modifica. — Batería, paso 7 (oculta, permisos solo del usuario y del sistema; nombres, tamaños, fechas y contenido iguales).
- [x] Al reiniciar la app, la carpeta compartida sigue ahí. — Batería, pasos 12 y 13 (también cerrando a mitad de leer).

## Referencias

- ARQ 6.1 · D-33, D-35 · INV-12
- Pantallas (INTERFAZ.md): V-06, V-01
- Avisos (INTERFAZ.md, sección 6): A-18
- Depende de: HU-1.02, TT-0.12

## Notas de desarrollo

- 2026-12-11, set B: código hecho. **Cerrada el 2026-12-11** (ver la última nota).
  - **Crear** (V-06, cuatro pasos): el selector de carpetas de Windows se abre desde el núcleo con el plugin oficial `tauri-plugin-dialog` y la ventana solo recibe el texto de la ruta y las comprobaciones (ARQ 9.8, `D-75`). Al elegir se comprueba en el momento (V-06-E02, A-18): que existe y se lee, que no es la raíz del disco, que no está dentro de otra carpeta compartida ni la contiene (INV-12), que el disco es NTFS y no de red (`D-33`, `D-35`), que hay espacio por encima de la reserva (10 GB o el 5 %) y que no es una carpeta del sistema ni la de datos de Atmosphere (`D-75`). Al crear se vuelve a comprobar. El paso V-06.b (análisis) llega en el set D.
  - **Por dentro:** `<disco>\.atmosphere` se crea oculta y con permisos solo para el usuario y el sistema, heredados (ARQ 6.1; `platform::carpetas`). `space.sqlite` nace con los parámetros del almacén y la revisión 0; se registra en `device.sqlite` (`hosted_spaces`). El alta inicial va por el **escritor único** (`core::cola`, ARQ 6.4): un hilo recorre el disco (`GetFileInformationByHandleEx` con `FileIdBothDirectoryInfo`, una llamada por carpeta) y entrega lotes de 5.000 elementos; cada lote es una transacción, así que la carpeta se navega mientras se lee (ESC-09). Al terminar, **una sola revisión** (seq 1) con su operación (`op_id`, `applied_ops`) y una entrada `crear` en el registro encadenado (PROTOCOLO 5.3.1) (`D-75`). Si la app se cierra a mitad, al abrirla continúa sin duplicar nada.
  - Fechas de las carpetas: se toman de la propia carpeta al abrirla, no de la lista de la carpeta madre, porque Windows actualiza esa lista con retraso cuando cambia lo de dentro (lo vio el test `hu104_crear_deja_la_carpeta_interna_y_no_toca_la_compartida` en el PC, 2026-12-11).
  - No se recorren los enlaces ni las uniones, ni los archivos solo en la nube, ni los temporales y del sistema (ARQ 6.5): se cuentan y el panel de la carpeta lo dice.
  - Provisional: la clave de nombre (`name_key`) es el nombre en minúsculas; la normalización completa (NFC, P-14) llega con el set J. La categoría por extensión, hasta que el set C mire el contenido.
  - Código: `core::{espacio, cola, registro, cbor, nombres, comprobar}`, `core::equipo` (carpetas registradas), `platform::carpetas`, `app::nucleo::espacios`, `app/ui`. Tests: `core/tests/espacio.rs`, `platform/tests/carpetas.rs`.
  - Integración (`D-74`): `app\tests\fase1_set_b.rs`, pasos 1 a 8 y 11 a 14; el disco FAT32 en `fase1_set_b_admin_disco_fat32` (administrador, con `diskpart`).
- 2026-12-11, cierre del set B. En el PC: `.\pruebas -Completas 1a,1a2,1b` (informe `pruebas-2026-12-11_145135`): 206 de 206, la batería `fase1_set_b` con los 14 pasos y ninguno saltado, y el disco FAT32 en la ventana de administrador. Los dos fallos de la primera vuelta (`_140054`) eran de los tests y están en la nota de arriba. El usuario dio el set por bueno sin pedir más comprobaciones en la ventana.
