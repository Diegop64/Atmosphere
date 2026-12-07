---
id: HU-3.16
titulo: Detectar un equipo que vuelve a un estado anterior
fase: 3
epica: E3.3 Confianza y registro
tamano: M
estado: pendiente
depende_de: [HU-3.03]
vistas: [V-01, V-05]
avisos: [A-40]
---

# HU-3.16 — Detectar un equipo que vuelve a un estado anterior

**Como** usuario de una carpeta compartida de otro equipo, **quiero** que mi equipo detecte si el equipo que guarda una carpeta vuelve a un estado anterior o envía datos incorrectos, **para** no perder cambios en silencio.

## Cómo se comprueba en la app

- [ ] Tras restaurar el otro equipo desde una copia antigua, el mío avisa de que la carpeta volvió a un estado anterior y recarga la lista.
- [ ] Un equipo de prueba que envía rutas con `..`, ciclos o tamaños falsos no consigue escribir fuera de las carpetas de la app.
- [ ] Lo que tenía pendiente de entregar se conserva.
- [ ] Un equipo de prueba que dice ir por delante del anfitrión sin presentar un punto de control firmado por él no provoca un cambio de época (P-7).

## Referencias

- Set I: P-7 · PROTOCOLO 4.2
- ARQ 7.2, 9.7 · D-27 · INV-05 · SEC-01, SEC-09
- Pantallas (INTERFAZ.md): V-01, V-05
- Avisos (INTERFAZ.md, sección 6): A-40
- Depende de: HU-3.03

## Notas de desarrollo

- 2026-11-28, set I: P-7 (set H).
