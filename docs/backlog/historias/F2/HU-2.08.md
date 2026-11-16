---
id: HU-2.08
titulo: Revocar un equipo
fase: 2
epica: E2.3 Gestionar equipos
tamano: M
estado: pendiente
depende_de: [HU-2.06, HU-2.07]
vistas: [V-08]
avisos: [A-22]
---

# HU-2.08 — Revocar un equipo

**Como** usuario de la app, **quiero** retirar la confianza a un equipo perdido o robado, **para** que deje de tener acceso al momento.

## Cómo se comprueba en la app

- [ ] Al revocar un equipo conectado, su conexión se corta al instante y pasa a "revocado".
- [ ] El equipo revocado no consigue volver a conectar.
- [ ] La revocación queda en el registro del equipo.

## Referencias

- ARQ 9.2 · D-32 · INV-06
- Pantallas (INTERFAZ.md): V-08
- Avisos (INTERFAZ.md, sección 6): A-22
- Depende de: HU-2.06, HU-2.07

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
