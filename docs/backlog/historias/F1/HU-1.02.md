---
id: HU-1.02
titulo: Primer arranque: identidad del equipo y modo
fase: 1
epica: E1.1 Esqueleto de la app
tamano: M
estado: pendiente
depende_de: [HU-1.01, TT-0.06]
vistas: [V-11, V-13]
avisos: []
---

# HU-1.02 — Primer arranque: identidad del equipo y modo

**Como** usuario de la app, **quiero** que la primera vez la app me pida un nombre para el equipo y me deje elegir el modo, **para** que el equipo tenga identidad propia desde el principio.

## Cómo se comprueba en la app

- [ ] La primera vez aparece el asistente: nombre del equipo y modo.
- [ ] "Con nodo 24/7" se ve, marcado como "próximamente", y no se puede elegir.
- [ ] Al terminar, Ajustes muestra el identificador del equipo y dónde se guarda su clave (chip de seguridad o sistema).
- [ ] Al reiniciar la app no vuelve a aparecer el asistente y el identificador es el mismo.

## Referencias

- ARQ 5, 9.2 · D-09, D-30
- Pantallas (INTERFAZ.md): V-11, V-13
- Depende de: HU-1.01, TT-0.06

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
