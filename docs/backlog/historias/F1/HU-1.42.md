---
id: HU-1.42
titulo: Comprobar la coherencia de una carpeta compartida
fase: 1
epica: E1.9 Robustez
tamano: M
estado: pendiente
depende_de: [HU-1.17, HU-1.26]
vistas: [V-13]
avisos: [A-39]
---

# HU-1.42 — Comprobar la coherencia de una carpeta compartida

**Como** dueño de una carpeta compartida, **quiero** un botón que compare lo que la app cree con lo que hay de verdad en el disco, **para** confirmar que todo está en orden, y usarlo como prueba en las demás historias.

## Cómo se comprueba en la app

- [ ] "Comprobar carpeta" termina con "correcto" cuando la lista, el disco y el historial coinciden.
- [ ] Tras dañar a mano un paquete del historial, señala qué versiones están afectadas y solo esas.
- [ ] Tras 10 000 operaciones aleatorias automatizadas, la comprobación da correcto.

## Referencias

- ARQ 6.1.1 · INV-09
- Pantallas (INTERFAZ.md): V-13
- Avisos (INTERFAZ.md, sección 6): A-39
- Depende de: HU-1.17, HU-1.26

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
