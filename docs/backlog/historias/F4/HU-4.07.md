---
id: HU-4.07
titulo: Conflicto: dos equipos cambian el mismo archivo
fase: 4
epica: E4.2 Pendientes y conflictos
tamano: L
estado: pendiente
depende_de: [HU-4.06]
vistas: [V-09, V-03]
avisos: [A-27]
---

# HU-4.07 — Conflicto: dos equipos cambian el mismo archivo

**Como** usuario de una carpeta compartida de otro equipo, **quiero** que si otro equipo cambió el archivo mientras yo lo editaba sin conexión, se guarden las dos versiones, **para** no perder el trabajo de nadie.

## Cómo se comprueba en la app

- [ ] PC2 y PC3 editan el mismo archivo sin conexión: tras entregar ambos, en el anfitrión hay el archivo y una copia en conflicto con el alias del equipo y la fecha.
- [ ] El equipo cuyo cambio entró en conflicto recibe el aviso y lo ve en Pendientes.
- [ ] Para texto, puedo comparar la versión original, la del otro y la mía.
- [ ] Ningún contenido se pierde.

## Referencias

- ARQ 7.4 · D-19 · INV-04
- Pantallas (INTERFAZ.md): V-09, V-03
- Avisos (INTERFAZ.md, sección 6): A-27
- Depende de: HU-4.06

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
