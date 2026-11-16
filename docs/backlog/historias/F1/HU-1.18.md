---
id: HU-1.18
titulo: El historial ocupa solo lo que cambia
fase: 1
epica: E1.3 Versiones
tamano: M
estado: pendiente
depende_de: [HU-1.10, HU-1.12]
vistas: [V-02]
avisos: []
---

# HU-1.18 — El historial ocupa solo lo que cambia

**Como** dueño de una carpeta compartida, **quiero** que guardar muchas versiones de un archivo que cambia poco no multiplique la carpeta compartida, **para** poder conservar todo el historial.

## Cómo se comprueba en la app

- [ ] Un archivo de texto de 40 MB con 19 versiones adicionales de pocas líneas hace crecer el tamaño del historial menos de 5 MB.
- [ ] Dos copias del mismo archivo en carpetas distintas no duplican el tamaño del historial.
- [ ] El tamaño del historial del panel de detalles coincide con lo que ocupa `.atmosphere` en disco, con un margen del 5 %.

## Referencias

- ARQ 6.1.1 · D-24, D-33
- Pantallas (INTERFAZ.md): V-02
- Depende de: HU-1.10, HU-1.12

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
