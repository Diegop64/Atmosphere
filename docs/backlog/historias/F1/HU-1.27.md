---
id: HU-1.27
titulo: Borrar desde el Explorador
fase: 1
epica: E1.5 Borrar y recuperar
tamano: S
estado: pendiente
depende_de: [HU-1.26]
vistas: [V-04]
avisos: [A-15]
---

# HU-1.27 — Borrar desde el Explorador

**Como** dueño de una carpeta compartida, **quiero** saber qué pasa con lo que borro fuera de la app, **para** no llevarme sorpresas.

## Cómo se comprueba en la app

- [ ] Borro un texto de menos de 50 MB desde el Explorador: aparece en la Papelera de Atmosphere y se puede restaurar idéntico.
- [ ] Borro una foto desde el Explorador: aparece en la Papelera marcada como "contenido no conservado" y no se puede restaurar desde Atmosphere.
- [ ] En ese caso se indica que puede estar en la papelera de Windows.

## Referencias

- ARQ 6.5 · D-22 · DUD-05
- Pantallas (INTERFAZ.md): V-04
- Avisos (INTERFAZ.md, sección 6): A-15
- Depende de: HU-1.26

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
