---
id: HU-4.14
titulo: Cuotas y disco lleno
fase: 4
epica: E4.3 Protecciones
tamano: S
estado: pendiente
depende_de: [HU-4.03]
vistas: [V-07, V-09]
avisos: [A-28]
---

# HU-4.14 — Cuotas y disco lleno

**Como** dueño de una carpeta compartida, **quiero** limitar cuánto puede ocupar un equipo en mi disco, **para** que no me lo llenen.

## Cómo se comprueba en la app

- [ ] Con una cuota fijada, una subida que la supera queda retenida en el miembro, con el motivo.
- [ ] Con el disco del anfitrión por debajo de la reserva, las subidas quedan retenidas y no se pierde nada.
- [ ] Al liberar espacio o subir la cuota, se entregan solas.

## Referencias

- ARQ 6.7 · H-21 · SEC-15
- Pantallas (INTERFAZ.md): V-07, V-09
- Avisos (INTERFAZ.md, sección 6): A-28
- Depende de: HU-4.03

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
