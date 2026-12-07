---
id: HU-2.09
titulo: El aviso de revocación llega a los demás equipos
fase: 2
epica: E2.3 Gestionar equipos
tamano: M
estado: pendiente
depende_de: [HU-2.08]
vistas: [V-08]
avisos: [A-23]
---

# HU-2.09 — El aviso de revocación llega a los demás equipos

**Como** usuario de la app, **quiero** que al revocar un equipo en uno, los demás se enteren, **para** no tener que revocarlo uno por uno ni olvidarme de alguno.

## Cómo se comprueba en la app

- [ ] Revoco C desde A con B apagado: al encender B, C aparece "suspendido" y B me pregunta si confirmo.
- [ ] Al confirmar, C queda revocado en B; al descartar, vuelve a activo.
- [ ] Mientras está suspendido, C no intercambia nada con B.
- [ ] Solo se atienden avisos de revocación de equipos emparejados con este; un aviso se reenvía durante 30 días; la anulación levanta la suspensión (RP-24).

## Referencias

- Set I: P-8, RP-24 · PROTOCOLO 6.7
- ARQ 9.2 · D-32 · SEC-04
- Pantallas (INTERFAZ.md): V-08
- Avisos (INTERFAZ.md, sección 6): A-23
- Depende de: HU-2.08

## Notas de desarrollo

- 2026-11-28, set I: P-8 y RP-24 (set H).
