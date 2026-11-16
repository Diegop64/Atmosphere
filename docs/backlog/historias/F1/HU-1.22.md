---
id: HU-1.22
titulo: Renombrar y mover desde el Explorador sin perder el historial
fase: 1
epica: E1.4 Organizar
tamano: M
estado: pendiente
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
