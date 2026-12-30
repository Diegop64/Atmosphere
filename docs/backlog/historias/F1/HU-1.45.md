---
id: HU-1.45
titulo: Buscar por nombre
fase: 1
epica: E1.2 Crear y explorar una carpeta compartida
tamano: M
estado: hecha
depende_de: [HU-1.05]
vistas: [V-01]
avisos: []
---

# HU-1.45 — Buscar por nombre

**Como** dueño de una carpeta compartida, **quiero** escribir parte de un nombre y ver los archivos y carpetas que coinciden, **para** encontrar algo sin recorrer las carpetas.

## Cómo se comprueba en la app

- [ ] Al escribir en el buscador, aparecen los elementos de la carpeta actual y sus subcarpetas cuyo nombre contiene el texto, sin distinguir mayúsculas ni tildes.
- [ ] Cada resultado muestra en qué carpeta está y permite ir a ella.
- [ ] En una carpeta compartida de 100 000 archivos, los resultados aparecen en menos de 300 ms tras dejar de escribir.
- [ ] `Esc` limpia la búsqueda y vuelve a la lista.
- [ ] Lo que está en la papelera no aparece.

## Referencias

- ARQ 6.14 · D-49
- Pantallas (INTERFAZ.md): V-01
- Depende de: HU-1.05

## Notas de desarrollo

- 2026-12-30, set R (`D-95`): varias palabras en cualquier orden, «ano» encuentra «año» y no al revés, y un botón para buscar en toda la carpeta compartida. Sin índice: se recorre la lista. La ventana espera 120 ms tras la última letra, no 300. Código: `core/src/buscar.rs`, `app/src/nucleo/buscar.rs`.
