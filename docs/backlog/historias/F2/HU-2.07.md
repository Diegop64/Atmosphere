---
id: HU-2.07
titulo: Las acciones delicadas piden mi confirmación en persona
fase: 2
epica: E2.2 Emparejar equipos
tamano: M
estado: pendiente
depende_de: [HU-2.04]
vistas: [V-08]
avisos: [A-09]
---

# HU-2.07 — Las acciones delicadas piden mi confirmación en persona

**Como** usuario de la app, **quiero** que emparejar, revocar y dar permisos exijan Windows Hello o Touch ID, **para** que nadie pueda dar acceso desde mi equipo si lo dejo desatendido.

## Cómo se comprueba en la app

- [ ] Emparejar, revocar y cambiar el alias piden el desbloqueo local.
- [ ] Cancelar el desbloqueo cancela la acción.
- [ ] Un equipo añadido a mano en la base de datos no aparece en la lista ni puede conectarse.

## Referencias

- ARQ 9.2, 9.8 · D-30 · SEC-11
- Pantallas (INTERFAZ.md): V-08
- Avisos (INTERFAZ.md, sección 6): A-09
- Depende de: HU-2.04

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
