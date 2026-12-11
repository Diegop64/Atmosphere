---
id: HU-1.05
titulo: Explorar el contenido de una carpeta compartida
fase: 1
epica: E1.2 Crear y explorar una carpeta compartida
tamano: M
estado: hecha
depende_de: [HU-1.04]
vistas: [V-01]
avisos: []
---

# HU-1.05 — Explorar el contenido de una carpeta compartida

**Como** dueño de una carpeta compartida, **quiero** navegar por las carpetas y archivos de la carpeta compartida como en un explorador, **para** encontrar cualquier archivo.

## Cómo se comprueba en la app

- [x] Una carpeta compartida de 100 000 archivos se puede navegar en menos de 60 segundos desde que se crea. — Batería, paso 5, en el PC: 100.002 archivos, primera página a los 0,19 s y la carpeta entera a los 4,1 s.
- [x] Se entra y se sale de carpetas con doble clic y con la ruta de navegación. — Batería, paso 10 (`listar` y `camino`, lo que usan el doble clic y la ruta).
- [x] La lista muestra nombre, tamaño, fecha y estado, y se puede ordenar por cada columna. — Batería, pasos 6 y 9.
- [x] Las carpetas vacías aparecen. — Batería, paso 6.

## Referencias

- ARQ 6.5, 6.10 · ESC-09
- Pantallas (INTERFAZ.md): V-01
- Depende de: HU-1.04

## Notas de desarrollo

- 2026-12-11, set B: código hecho. **Cerrada el 2026-12-11** (ver la última nota).
  - V-01: la carpeta compartida aparece en la barra lateral con su estado («Leyendo… 12.400», «✓», «No encontrada»), se abre en la zona central y se navega mientras se lee (la franja V-01-E11 dice cuántos elementos lleva). Columnas Nombre, Estado, Modificado y Tamaño; clic en la cabecera ordena (otra vez, al revés), siempre con las carpetas primero. Doble clic o `Intro` entra; la ruta (V-01-E09) tiene un botón por tramo; Atrás, Adelante y Subir (`Alt+←`, `Alt+→`, `Alt+↑`, `Retroceso`). La lista pide páginas de 200 al desplazarse. Las carpetas vacías aparecen, con el texto de INTERFAZ.
  - Estado de los archivos: «Preparando historial» (EA-02) hasta que el set C calcule su contenido; las carpetas, «Al día». La columna Versiones llega con el set C.
  - 100.002 archivos se leen y quedan navegables en unos 4 s, tanto en Linux como en el PC con Defender.
  - Código: `core::espacio::Lector` (`listar`, `camino`), `app::nucleo::espacios` (`listar`), `app/ui/main.js`.
  - Integración (`D-74`): `app\tests\fase1_set_b.rs`, pasos 5, 6, 9, 10 y 12.
- 2026-12-11, cierre del set B. En el PC: `.\pruebas -Completas 1a,1a2,1b` (informe `pruebas-2026-12-11_145135`): 206 de 206, la batería `fase1_set_b` con los 14 pasos y ninguno saltado, y el disco FAT32 en la ventana de administrador. Los dos fallos de la primera vuelta (`_140054`) eran de los tests y están en la nota de arriba. El usuario dio el set por bueno sin pedir más comprobaciones en la ventana.
