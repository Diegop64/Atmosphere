---
id: HU-5.02
titulo: Verificación periódica del historial
fase: 5
epica: E5.1 Endurecimiento
tamano: M
estado: pendiente
depende_de: [HU-1.42]
vistas: [V-13]
avisos: [A-39]
---

# HU-5.02 — Verificación periódica del historial

**Como** dueño de una carpeta compartida, **quiero** que la app compruebe de vez en cuando que el historial no se ha corrompido, **para** enterarme antes de necesitarlo.

## Cómo se comprueba en la app

- [ ] La verificación se ejecuta sola con la periodicidad configurada y deja su resultado en Ajustes.
- [ ] Un bit alterado en un paquete se detecta y se indica qué versiones afecta.
- [ ] No ralentiza de forma apreciable el uso normal.

## Referencias

- ARQ 6.1.1 · SEC-31
- Pantallas (INTERFAZ.md): V-13
- Avisos (INTERFAZ.md, sección 6): A-39
- Depende de: HU-1.42

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
