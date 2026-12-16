---
id: HU-1.20
titulo: Archivos grandes: aviso y protección
fase: 1
epica: E1.3 Versiones
tamano: M
estado: hecha
depende_de: [HU-1.12]
vistas: [V-01, V-07]
avisos: [A-01, A-02]
---

# HU-1.20 — Archivos grandes: aviso y protección

**Como** dueño de una carpeta compartida, **quiero** que la app me avise de cómo protege un archivo de más de 50 MB, **para** saber que solo guarda sus versiones si lo cambio desde la app.

## Cómo se comprueba en la app

- [ ] Al aparecer en la carpeta compartida un archivo de más de 50 MB, se muestra una vez el aviso de archivo grande.
- [ ] Ese archivo no hace crecer el historial al indexarse.
- [ ] Modificarlo desde el Explorador registra el cambio en la actividad como "contenido anterior no conservado".
- [ ] Cambiar el umbral en Ajustes de la carpeta se refleja en los archivos nuevos.

## Referencias

- ARQ 6.1, 6.12 · D-21, D-22, D-43, D-58
- Pantallas (INTERFAZ.md): V-01, V-07
- Avisos (INTERFAZ.md, sección 6): A-01, A-02
- Depende de: HU-1.12

## Notas de desarrollo

- 2026-11-16, D-58/D-59: el aviso de «solo se guardan versiones si lo cambias desde la app» deja de ser exclusivo de los archivos grandes: revisar el texto del aviso para que cubra también los documentos editados con un programa que escribe encima.
- 2026-12-16, set H (`D-81`): A-02 una vez por archivo (tabla `large_notified`, migración 6), con un texto para el texto y otro para el documento (Word conserva la anterior; un programa que escribe encima, no). «Contenido anterior no conservado»: la actividad llega en el set I; de momento queda en el registro como `purgar` «ruta (vN, sobrescrita)» y en los hechos del historial. Código: `espacio::Lector::{ajustes, grandes}`, `Cola::ajustar(Ajuste::{UmbralGrande, GrandesAvisados, AvisarGrandes})`, `CambioDisco::Version.sin_copia`, `app::nucleo::grandes`, `InfoEspacio.grandes`. Batería `app/tests/fase1_set_h.rs`, pasos 2 a 5.
- 2026-12-16, cierre: `.\pruebas -Completas 1h` en el PC (`pruebas-2026-12-16_132834`), 278 de 278; batería H 11 pasos sin saltar, con el diario USN de `F:` sin administrador. Las casillas en la app, sin revisar a mano.
  A-02 una vez por archivo (2,5 s al aparecer uno de 55 MB); historial en disco 0,00 MB con los archivos grandes; v1 «no conservada» y en el registro.
