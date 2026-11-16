---
id: HU-1.41
titulo: Disco desconectado o carpeta movida
fase: 1
epica: E1.8 Actividad y protecciones
tamano: M
estado: pendiente
depende_de: [HU-1.21]
vistas: [V-01]
avisos: [A-17]
---

# HU-1.41 — Disco desconectado o carpeta movida

**Como** dueño de una carpeta compartida, **quiero** que al desconectar el disco de una carpeta compartida la app no crea que lo he borrado todo, **para** no perder el historial por un cable suelto.

## Cómo se comprueba en la app

- [ ] Al desconectar el disco, la carpeta compartida aparece como "no disponible" y no se registra ningún borrado.
- [ ] Al volver a conectarlo, aunque con otra letra de unidad, la carpeta compartida vuelve solo.
- [ ] Si muevo la carpeta dentro del mismo disco, la app la encuentra y ofrece actualizar la ruta.
- [ ] Los cambios hechos mientras estaba desconectado se recogen al volver.

## Referencias

- ARQ 6.5 · DUD-26
- Pantallas (INTERFAZ.md): V-01
- Avisos (INTERFAZ.md, sección 6): A-17
- Depende de: HU-1.21

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
