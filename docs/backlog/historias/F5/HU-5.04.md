---
id: HU-5.04
titulo: Eliminar el historial de una carpeta compartida
fase: 5
epica: E5.1 Endurecimiento
tamano: M
estado: pendiente
depende_de: [HU-5.02]
vistas: [V-07]
avisos: [A-08]
---

# HU-5.04 — Eliminar el historial de una carpeta compartida

**Como** dueño de una carpeta compartida, **quiero** poder borrar de verdad el historial y la papelera de una carpeta compartida, **para** liberar espacio cuando lo decida.

## Cómo se comprueba en la app

- [ ] "Eliminar el historial" muestra cuánto espacio se liberará y pide desbloqueo local.
- [ ] Tras eliminarlo, los archivos actuales siguen intactos y el espacio en disco se libera.
- [ ] La acción queda en el registro y los miembros ven que el historial ya no está.

## Referencias

- ARQ 6.6 · SEC-34 · DUD-24
- Pantallas (INTERFAZ.md): V-07
- Avisos (INTERFAZ.md, sección 6): A-08
- Depende de: HU-5.02

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
