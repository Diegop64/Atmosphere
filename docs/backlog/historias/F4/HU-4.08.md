---
id: HU-4.08
titulo: Borrar frente a modificar
fase: 4
epica: E4.2 Pendientes y conflictos
tamano: S
estado: pendiente
depende_de: [HU-4.07]
vistas: [V-09]
avisos: []
---

# HU-4.08 — Borrar frente a modificar

**Como** usuario de una carpeta compartida de otro equipo, **quiero** que si borro un archivo que otro acaba de modificar, no se borre, **para** no eliminar cambios que no he visto.

## Cómo se comprueba en la app

- [ ] PC2 borra sin conexión un archivo que PC3 modificó después: al entregar, el archivo no se borra y PC2 recibe el motivo.
- [ ] PC2 modifica sin conexión un archivo que PC3 borró: el archivo se restaura con el contenido de PC2.

## Referencias

- ARQ 7.4 · H-13 · DUD-09
- Pantallas (INTERFAZ.md): V-09
- Depende de: HU-4.07

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
