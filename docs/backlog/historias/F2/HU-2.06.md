---
id: HU-2.06
titulo: Ver mis equipos y si están conectados
fase: 2
epica: E2.2 Emparejar equipos
tamano: S
estado: pendiente
depende_de: [HU-2.04]
vistas: [V-08]
avisos: []
---

# HU-2.06 — Ver mis equipos y si están conectados

**Como** usuario de la app, **quiero** una lista de mis equipos emparejados con su estado, **para** saber cuáles están disponibles ahora.

## Cómo se comprueba en la app

- [ ] Dispositivos lista cada equipo con su alias, huella corta y estado: conectado, no disponible.
- [ ] Al apagar el otro equipo, pasa a "no disponible" en menos de 30 segundos.
- [ ] Al reiniciar ambos, se reconectan solos.
- [ ] Puedo cambiar el alias.

## Referencias

- ARQ 9.2 · SEC-18
- Pantallas (INTERFAZ.md): V-08
- Depende de: HU-2.04

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
