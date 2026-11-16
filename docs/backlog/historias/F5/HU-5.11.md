---
id: HU-5.11
titulo: Devolver una carpeta entera a como estaba en una fecha
fase: 5
epica: E5.1 Endurecimiento
tamano: L
estado: pendiente
depende_de: [HU-1.33, HU-5.02]
vistas: [V-14]
avisos: [A-07, A-14]
---

# HU-5.11 — Devolver una carpeta entera a como estaba en una fecha

**Como** dueño de una carpeta compartida, **quiero** restaurar de una vez una carpeta completa al estado de un momento pasado, **para** recuperarme de un desastre sin ir archivo por archivo.

## Cómo se comprueba en la app

- [ ] Desde "Ver como estaba" elijo una carpeta y una fecha: un resumen indica cuántos archivos volverán, cuántos se restaurarán a una versión anterior y cuántos se enviarán a la papelera.
- [ ] Al confirmar, la carpeta queda como en esa fecha; nada se destruye: lo actual queda en el historial y en la papelera.
- [ ] Los archivos cuyo contenido no se conservó se omiten y se listan al terminar.
- [ ] La restauración entera se puede deshacer.

## Referencias

- ARQ 6.8 · D-55 · INTERFAZ PA-12
- Pantallas (INTERFAZ.md): V-14
- Avisos (INTERFAZ.md, sección 6): A-07, A-14
- Depende de: HU-1.33, HU-5.02

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
