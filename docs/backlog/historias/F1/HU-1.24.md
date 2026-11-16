---
id: HU-1.24
titulo: Nombres que no valen en otros sistemas
fase: 1
epica: E1.4 Organizar
tamano: S
estado: pendiente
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
