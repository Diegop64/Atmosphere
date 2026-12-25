---
id: HU-1.38
titulo: Marcar archivos y carpetas como protegidos
fase: 1
epica: E1.8 Actividad y protecciones
tamano: S
estado: hecha
depende_de: [HU-1.26]
vistas: [V-02, V-07]
avisos: [A-06]
---

# HU-1.38 — Marcar archivos y carpetas como protegidos

**Como** dueño de una carpeta compartida, **quiero** marcar lo importante como protegido, **para** que no se borre o sustituya sin una confirmación expresa.

## Cómo se comprueba en la app

- [ ] Marco un archivo como protegido: muestra el indicador en el explorador y en el panel.
- [ ] Borrarlo o sustituirlo desde la app pide una confirmación adicional.
- [ ] Marcar una carpeta protege también lo que hay dentro, incluido lo que se añada después.

## Referencias

- ARQ 6.7, 6.10 · D-08
- Pantallas (INTERFAZ.md): V-02, V-07
- Avisos (INTERFAZ.md, sección 6): A-06
- Depende de: HU-1.26

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-24, set O (`D-89`): la confirmación aparte la exige el núcleo, también al mover. INTERFAZ decía lo contrario y se ha corregido.
  - Código: `core::proteccion`, `core/src/cola/proteger.rs`, `app::nucleo::proteger`; `confirmarProtegido` en `app/ui/main.js`.
  - Pruebas: `core/tests/pasado.rs` (`lo_protegido_se_hereda`) y la batería `fase1_set_o` (pasos 7 y 8).
