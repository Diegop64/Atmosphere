---
id: HU-1.24
titulo: Nombres que no valen en otros sistemas
fase: 1
epica: E1.4 Organizar
tamano: S
estado: hecha
depende_de: [HU-1.23]
vistas: [V-01, V-02]
avisos: [A-12]
---

# HU-1.24 — Nombres que no valen en otros sistemas

**Como** dueño de una carpeta compartida, **quiero** que la app me avise de un nombre que otro equipo no podría usar y me proponga uno corregido, **para** que mis archivos se puedan abrir desde cualquier equipo.

## Cómo se comprueba en la app

- [ ] Al escribir en la app un nombre con `:` o `?`, o reservado como `CON`, se rechaza y se propone uno corregido.
- [ ] Un nombre no válido creado fuera de la app aparece marcado como "no compartible" con la propuesta de corrección.
- [ ] Aceptar la propuesta renombra el archivo y quita la marca.

## Referencias

- ARQ 9.7 · D-14 · DUD-30
- Pantallas (INTERFAZ.md): V-01, V-02
- Avisos (INTERFAZ.md, sección 6): A-12
- Depende de: HU-1.23

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-18, set J (`D-84`): `core::nombres` valida y propone (caracteres prohibidos → «_», invisibles fuera, punto o espacio final fuera, reservados con «_», nombres cortos de Windows, más de 255 bytes o 255 UTF-16 recortados por delante de la extensión). La clave de P-14 es la de verdad (Unicode 15.1, tabla generada por `scripts/generar_plegado.py`) y la migración 7 añade `entries.name_problem`.
  - Lo creado fuera con un nombre así, o que choca con otro de la misma clave, queda «Nombre no válido en otros equipos» (EA-07), solo local, con el aviso V-02-E18 y su botón «Renombrar a "x"», que lo corrige en el disco y quita la marca. Al escribirlo en la app, el error sale debajo del campo con la propuesta (A-12).
  - En Windows todo acceso a la carpeta usa `\\?\` (`nombres::ruta_en_disco`), para poder abrir y corregir `CON.txt` o `informe.`.
  - El límite de 255: la prueba `platform/tests/limite_de_nombres.rs` crea en el disco los nombres más largos que se dan por válidos (en verde en NTFS, en el PC, y en APFS, en el Mac, 2026-12-19).
  - Pruebas: `core::nombres` (claves y propuestas), `core/tests/esquema_space_v7.rs` (migración), `core/tests/reconciliar.rs` (`hu124_…`) y la batería `fase1_set_j` (pasos 11 a 15, con la migración de una carpeta antigua de verdad).
