---
id: HU-1.25
titulo: Archivos en uso o que no dejan de cambiar
fase: 1
epica: E1.4 Organizar
tamano: S
estado: pendiente
depende_de: [HU-1.17]
vistas: [V-01]
avisos: [A-13]
---

# HU-1.25 — Archivos en uso o que no dejan de cambiar

**Como** dueño de una carpeta compartida, **quiero** ver cuándo la app no puede procesar un archivo porque otro programa lo tiene ocupado, **para** entender por qué algo no se actualiza.

## Cómo se comprueba en la app

- [ ] Un archivo abierto en exclusiva por otro programa muestra el estado "en uso" si hay una operación esperando.
- [ ] Al cerrarlo, la operación se completa sola y el estado desaparece.
- [ ] Un archivo que cambia sin parar durante más de 5 minutos muestra "cambia sin parar".
- [ ] Mientras tanto, el resto de la carpeta compartida sigue funcionando.

## Referencias

- ARQ 6.4, 6.5 · H-14 · ESC-03, ESC-11
- Pantallas (INTERFAZ.md): V-01
- Avisos (INTERFAZ.md, sección 6): A-13
- Depende de: HU-1.17

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
