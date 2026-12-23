---
id: HU-1.30
titulo: Foto con el mismo nombre y distinto contenido
fase: 1
epica: E1.6 Fotos y archivos pesados
tamano: M
estado: hecha
depende_de: [HU-1.29, HU-1.26]
vistas: [V-01]
avisos: [A-04]
---

# HU-1.30 — Foto con el mismo nombre y distinto contenido

**Como** dueño de una carpeta compartida, **quiero** que la app me pregunte qué hacer cuando añado una foto cuyo nombre ya existe, **para** no perder una foto por otra que se llama igual.

## Cómo se comprueba en la app

- [ ] Al añadir `IMG_0001.jpg` distinta de la que ya hay, se pregunta: sustituir, conservar ambas o cancelar.
- [ ] "Sustituir": la nueva ocupa el nombre y la anterior aparece en la Papelera, restaurable.
- [ ] "Conservar ambas": quedan `IMG_0001.jpg` e `IMG_0001 (2).jpg`.
- [ ] "Cancelar": no cambia nada.

## Referencias

- ARQ 6.9 · D-13
- Pantallas (INTERFAZ.md): V-01
- Avisos (INTERFAZ.md, sección 6): A-04
- Depende de: HU-1.29, HU-1.26

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-23, set M (`D-87`): A-04 con las dos miniaturas. Sustituir una foto manda la que había a la papelera (la del sistema y la de Atmosphere); un texto o documento se sustituye con una versión nueva, guardando antes un cambio que la app aún no hubiera visto.
  - Código: `Cola::sustituir_version`, `core::cola::anadir` (intención `anadir`, `recuperar_anadir`), `app::nucleo::anadir::Tanda`.
  - Pruebas: `core/tests/anadir.rs` (`hu130_…`, `d87_…`) y la batería `fase1_set_m` (pasos 7, 8 y 13: el proceso muere en cada paso).
