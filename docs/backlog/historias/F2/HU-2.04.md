---
id: HU-2.04
titulo: Emparejar dos equipos con un código
fase: 2
epica: E2.2 Emparejar equipos
tamano: L
estado: pendiente
depende_de: [HU-2.03, TT-0.07, TT-0.08, TT-0.10]
vistas: [V-08]
avisos: [A-09, A-21]
---

# HU-2.04 — Emparejar dos equipos con un código

**Como** usuario de la app, **quiero** emparejar dos de mis equipos tecleando en uno el código que muestra el otro, **para** que se reconozcan de forma segura sin contraseñas.

## Cómo se comprueba en la app

- [ ] En el equipo A pulso Emparejar (pide Windows Hello o Touch ID) y muestra un código de 8 dígitos y su dirección en la red durante 5 minutos.
- [ ] En el equipo B tecleo el código a mano: los dos piden un alias para el otro y lo muestran en su lista.
- [ ] Un código erróneo no empareja; al tercero, A cierra el modo emparejar.
- [ ] Un código caducado o ya usado se rechaza.
- [ ] Si A no está en modo emparejar, B no lo puede iniciar.

## Referencias

- ARQ 9.2 · D-06, D-30, D-52 · SEC-03
- Pantallas (INTERFAZ.md): V-08
- Avisos (INTERFAZ.md, sección 6): A-09, A-21
- Depende de: HU-2.03, TT-0.07, TT-0.08, TT-0.10

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
