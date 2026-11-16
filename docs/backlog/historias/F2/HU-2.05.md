---
id: HU-2.05
titulo: Encontrar el equipo que muestra el código
fase: 2
epica: E2.2 Emparejar equipos
tamano: M
estado: pendiente
depende_de: [HU-2.04]
vistas: [V-08]
avisos: []
---

# HU-2.05 — Encontrar el equipo que muestra el código

**Como** usuario de la app, **quiero** que al emparejar mi equipo encuentre solo al que muestra el código, y poder indicar su dirección si no, **para** emparejar aunque la red bloquee el descubrimiento.

## Cómo se comprueba en la app

- [ ] Mientras A está en modo emparejar, B lo ve como "equipo esperando emparejamiento", sin nombre ni identificador.
- [ ] Fuera de esos 5 minutos, A no aparece para ningún equipo no emparejado.
- [ ] Si B no lo ve, puedo escribir la dirección que A muestra junto al código.
- [ ] Una captura de red no muestra nombres de equipo, de carpetas ni identificadores fijos.

## Referencias

- ARQ 9.2, 9.3 · D-52 · H-16 · SEC-20
- Pantallas (INTERFAZ.md): V-08
- Depende de: HU-2.04

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
