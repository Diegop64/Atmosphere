---
id: HU-1.31
titulo: Foto que ya está en la carpeta compartida con otro nombre
fase: 1
epica: E1.6 Fotos y archivos pesados
tamano: M
estado: hecha
depende_de: [HU-1.30]
vistas: [V-01]
avisos: [A-05]
---

# HU-1.31 — Foto que ya está en la carpeta compartida con otro nombre

**Como** dueño de una carpeta compartida, **quiero** que la app detecte que una foto que añado ya existe con otro nombre, **para** no acumular duplicados sin saberlo.

## Cómo se comprueba en la app

- [ ] Al añadir una foto idéntica a otra de la carpeta compartida con distinto nombre, se indica cuál es y se pregunta: omitir, renombrar la existente o conservar ambas.
- [ ] Cada opción deja el resultado esperado en el explorador.
- [ ] Al añadir 20 fotos con varios choques, "aplicar a todas" evita repetir la pregunta.
- [ ] Añadir la misma foto con el mismo nombre no hace nada ni pregunta.

## Referencias

- ARQ 6.9 · D-13
- Pantallas (INTERFAZ.md): V-01
- Avisos (INTERFAZ.md, sección 6): A-05
- Depende de: HU-1.30

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-23, set M (`D-87`): A-05, solo para multimedia; busca por tamaño y después por huella, también entre los que se añaden a la vez. «Aplicar a los siguientes» vale para los del mismo tipo donde esa respuesta se puede dar.
  - Código: `core::anadir::analizar`; `preguntarChoques` en `app/ui/main.js`.
  - Pruebas: `core/tests/anadir.rs` (`hu130_y_hu131_…`) y la batería `fase1_set_m` (pasos 9 y 10).
