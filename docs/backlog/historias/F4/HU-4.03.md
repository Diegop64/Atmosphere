---
id: HU-4.03
titulo: Añadir archivos a una carpeta compartida de otro equipo
fase: 4
epica: E4.1 Cambiar a distancia
tamano: M
estado: pendiente
depende_de: [HU-4.01, HU-3.08]
vistas: [V-01, V-12]
avisos: [A-01]
---

# HU-4.03 — Añadir archivos a una carpeta compartida de otro equipo

**Como** usuario de una carpeta compartida de otro equipo, **quiero** subir archivos desde mi equipo a una carpeta compartida que vive en otro, **para** guardar cosas en el equipo que tiene sitio.

## Cómo se comprueba en la app

- [ ] Al añadir archivos a una carpeta compartida de otro equipo, aparecen en el anfitrión, en el explorador y en el disco.
- [ ] Con más de 1 GB se muestra el aviso de tamaño y tiempo.
- [ ] Un archivo de 5 GB se envía y, si se corta la red, continúa al volver.
- [ ] Sin permiso de escritura, el anfitrión no acepta ni un byte.

## Referencias

- ARQ 6.12, 7.3 · D-43 · SEC-15
- Pantallas (INTERFAZ.md): V-01, V-12
- Avisos (INTERFAZ.md, sección 6): A-01
- Depende de: HU-4.01, HU-3.08

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
