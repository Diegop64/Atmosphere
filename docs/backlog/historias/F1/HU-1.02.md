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
- [ ] La firma de la clave de identidad tiene la misma forma en Windows y en macOS: el rasgo común recibe el mensaje (en Windows hoy recibe el resumen) y verifica con ECDSA P-256 y `s` bajo (TT-0.06, P-13).

## Referencias

- Set I: TT-0.06 · PROTOCOLO 1.5
- ARQ 5, 9.2 · D-09, D-30
- Pantallas (INTERFAZ.md): V-11, V-13
- Depende de: HU-1.01, TT-0.06

## Notas de desarrollo

- 2026-11-28, set I: Unificar la firma de las dos plataformas (TT-0.06, "Qué cambia en el diseño (macOS)").
