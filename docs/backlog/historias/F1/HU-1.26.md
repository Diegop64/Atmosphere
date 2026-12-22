---
id: HU-1.26
titulo: Borrar desde la app y recuperar de la papelera
fase: 1
epica: E1.5 Borrar y recuperar
tamano: M
estado: hecha
depende_de: [HU-1.14]
vistas: [V-04, V-01]
avisos: [A-06]
---

# HU-1.26 — Borrar desde la app y recuperar de la papelera

**Como** dueño de una carpeta compartida, **quiero** que lo que borro vaya a una papelera de la que puedo recuperarlo, **para** que borrar no sea irreversible.

## Cómo se comprueba en la app

- [ ] Borro un archivo desde la app: desaparece del explorador y del disco, y aparece en la Papelera.
- [ ] Lo restauro: vuelve a su carpeta con el mismo contenido y todo su historial.
- [ ] Si su nombre ya está ocupado al restaurar, se restaura con un nombre alternativo y se avisa.
- [ ] Funciona igual con una foto de 20 MB y con un texto.

## Referencias

- ARQ 6.6 · D-07 · INV-04
- Pantallas (INTERFAZ.md): V-04, V-01
- Avisos (INTERFAZ.md, sección 6): A-06
- Depende de: HU-1.14

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-19, set K (`D-85`): borrar desde la app (`Supr`, «Enviar a la papelera») manda el elemento a la papelera del sistema (Windows o macOS) y a la de Atmosphere. Antes, lo que no tiene copia previa (multimedia, texto de más de 50 MB) recibe un enlace duro en `whole\`: así una foto de 20 MB se recupera igual que un texto. Una revisión y `borrar` en el registro. Restaurar devuelve el mismo archivo (`file_id`) con todas sus versiones; con el nombre ocupado, «nombre (restaurado).ext» y la notificación lo dice. `Ctrl+Z` justo después lo restaura. Más de 20 elementos o una carpeta con más de 100 dentro piden confirmar (A-06).
  - Código: `core::papelera` (lista, `sin_copia`, `enlazar`, `restaurar`), `core::cola::papelera` (escritor), `platform::papelera` (papelera del sistema), `app::nucleo::papelera` y la vista V-04 en `app/ui/main.js`.
  - Pruebas: `core/tests/papelera.rs` (`hu126_…`, `pa05_…`, la restauración cortada), `platform/tests/papelera_del_sistema.rs` y la batería `fase1_set_k` (pasos 4 a 9).
