---
id: HU-2.10
titulo: Sustituir un equipo reinstalado
fase: 2
epica: E2.3 Gestionar equipos
tamano: M
estado: pendiente
depende_de: [HU-2.08]
vistas: [V-08]
avisos: [A-24]
---

# HU-2.10 — Sustituir un equipo reinstalado

**Como** usuario de la app, **quiero** indicar que un equipo recién emparejado es el sustituto de uno que formateé, **para** no tener que rehacer sus permisos.

## Cómo se comprueba en la app

- [ ] Tras reinstalar B y emparejarlo de nuevo, en A elijo "sustituye a" y el B antiguo.
- [ ] El B nuevo hereda el alias y los permisos del antiguo, y el antiguo queda revocado.
- [ ] La identidad antigua ya no puede conectar.

## Referencias

- ARQ 9.2 · D-31 · SEC-05
- Pantallas (INTERFAZ.md): V-08
- Avisos (INTERFAZ.md, sección 6): A-24
- Depende de: HU-2.08

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
