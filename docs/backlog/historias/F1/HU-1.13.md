---
id: HU-1.13
titulo: No crear versiones sin cambios
fase: 1
epica: E1.3 Versiones
tamano: S
estado: pendiente
depende_de: [HU-1.12]
vistas: [V-03]
avisos: []
---

# HU-1.13 — No crear versiones sin cambios

**Como** dueño de una carpeta compartida, **quiero** que guardar un archivo sin modificarlo no añada una versión, **para** que el historial solo tenga cambios reales.

## Cómo se comprueba en la app

- [ ] Abro un archivo, lo guardo sin cambiar nada: el número de versiones no cambia.
- [ ] Cambio un archivo y vuelvo a dejarlo exactamente como estaba: hay dos versiones nuevas, y la última tiene el mismo contenido que la original.
- [ ] Copiar un archivo sobre sí mismo no crea versión.

## Referencias

- ARQ 6.4
- Pantallas (INTERFAZ.md): V-03
- Depende de: HU-1.12

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
