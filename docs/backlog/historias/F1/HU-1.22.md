---
id: HU-1.22
titulo: Renombrar y mover desde el Explorador sin perder el historial
fase: 1
epica: E1.4 Organizar
tamano: M
estado: hecha
depende_de: [HU-1.14]
vistas: [V-01, V-05]
avisos: []
---

# HU-1.22 — Renombrar y mover desde el Explorador sin perder el historial

**Como** dueño de una carpeta compartida, **quiero** que al renombrar o mover un archivo con el Explorador de Windows se conserve su historial, **para** organizar mis carpetas como siempre.

## Cómo se comprueba en la app

- [ ] Renombro un archivo con 3 versiones desde el Explorador: en la app aparece con el nombre nuevo y sus 3 versiones.
- [ ] Lo muevo a otra carpeta de la carpeta compartida: conserva el historial.
- [ ] Muevo una carpeta con 1 000 archivos: aparece en su sitio nuevo en menos de 5 segundos y cada archivo conserva su historial.
- [ ] La actividad muestra "renombrado" o "movido", no un borrado y un alta.

## Referencias

- ARQ 6.2, 6.5, 6.10 · D-03 · DUD-28
- Pantallas (INTERFAZ.md): V-01, V-05
- Depende de: HU-1.14

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-18, set J (`D-84`): lo que aparece con el `fs_id` de una entrada cuyo sitio de antes ya no existe es esa entrada, movida o renombrada (número de archivo de NTFS; inodo en macOS y Linux). Da igual que la desaparición llegue en el mismo grupo o antes («No está en el disco» ya no borra tamaño ni fecha). Una carpeta movida es **un** cambio (`mover`, «antes → después»), con lo de dentro. Cambiar solo mayúsculas también es renombrar. Lo movido se vuelve a mirar en su sitio, por si además cambió.
  - Código: `core::reconciliar` (`movido_de`, `Decision::Mover`, `CambioDisco::Mover`) y `core::cola::mover_en`. En la actividad, «renombrado» o «movido» (`core::actividad::tipo_de`); en el historial, «Renombrado de "a" a "b"» o «Movido de "x" a "y"».
  - Pruebas: `core/tests/reconciliar.rs` (`hu122_…`: renombrar, carpeta de 1 000 en 0,7 s, desaparición previa, renombrar y cambiar, mayúsculas, con la app cerrada, enlace duro) y la batería `fase1_set_j` (pasos 3 a 7). En el contenedor, la carpeta de 1 000 aparece en su sitio 3,1 s después del renombrado.
- 2026-12-31, set S: cambiar solo mayúsculas desde la app dejaba la entrada dos veces en Windows, si el aviso del nombre de antes llegaba tarde. Arreglado en `core::reconciliar` (`D-96`), con tres pruebas rápidas que fallan con el código de antes: `hu122_el_aviso_tardio_del_nombre_de_antes_no_duplica`, `hu122_los_dos_nombres_en_el_mismo_grupo` y `hu122_la_entrada_de_mas_se_quita_sola`.
