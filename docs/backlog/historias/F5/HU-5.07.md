---
id: HU-5.07
titulo: Comportamiento ante fallos del sistema
fase: 5
epica: E5.1 Endurecimiento
tamano: L
estado: pendiente
depende_de: [HU-4.15]
vistas: [V-13]
avisos: []
---

# HU-5.07 — Comportamiento ante fallos del sistema

**Como** usuario de la app, **quiero** que la app me explique qué ocurre cuando algo falla y no pierda datos, **para** poder resolverlo.

## Cómo se comprueba en la app

- [ ] Disco lleno, permisos denegados, base de datos dañada y reloj cambiado muestran cada uno un mensaje claro con qué hacer.
- [ ] Ninguno de esos fallos pierde contenido ni deja la app en un estado del que no salga sola.
- [ ] Cortar la red en cada mensaje del protocolo nunca deja una carpeta compartida incoherente.

## Referencias

- ARQ 6.4 · ESC-20
- Pantallas (INTERFAZ.md): V-13
- Depende de: HU-4.15

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
