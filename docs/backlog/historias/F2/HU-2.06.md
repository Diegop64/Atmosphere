---
id: HU-2.06
titulo: Ver mis equipos y si están conectados
fase: 2
epica: E2.2 Emparejar equipos
tamano: S
estado: pendiente
depende_de: [HU-2.04]
vistas: [V-08]
avisos: [A-45]
---

# HU-2.06 — Ver mis equipos y si están conectados

**Como** usuario de la app, **quiero** una lista de mis equipos emparejados con su estado, **para** saber cuáles están disponibles ahora.

## Cómo se comprueba en la app

- [ ] Dispositivos lista cada equipo con su alias, huella corta y estado: conectado, no disponible.
- [ ] Al apagar el otro equipo, pasa a "no disponible" en menos de 30 segundos.
- [ ] Al reiniciar ambos, se reconectan solos.
- [ ] Puedo cambiar el alias.
- [ ] Con más de 10 minutos de diferencia de hora, el equipo aparece como "Hora desajustada" y se explica cómo arreglarlo; con más de 5, se avisa (RP-37).

## Referencias

- Set I: RP-37 · PROTOCOLO 2.4 · INTERFAZ EQ-08, EQ-09
- ARQ 9.2 · SEC-18
- Pantallas (INTERFAZ.md): V-08
- Depende de: HU-2.04
- Avisos (INTERFAZ.md, sección 6): A-45

## Notas de desarrollo

- 2026-11-28, set I: RP-37 (set H). La conexión nueva de `D-64` y las dos conexiones de `D-61` van en HU-2.14.
