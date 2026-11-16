---
id: HU-4.13
titulo: Freno de seguridad ante cambios masivos de otro equipo
fase: 4
epica: E4.3 Protecciones
tamano: L
estado: pendiente
depende_de: [HU-4.12, HU-1.39]
vistas: [V-10]
avisos: [A-16]
---

# HU-4.13 — Freno de seguridad ante cambios masivos de otro equipo

**Como** dueño de una carpeta compartida, **quiero** que si un equipo modifica o borra demasiado en poco tiempo, sus cambios queden retenidos, **para** que un equipo infectado no destroce mis archivos.

## Cómo se comprueba en la app

- [ ] Un equipo modifica 300 archivos en un minuto: a partir del número configurado, sus cambios quedan retenidos y aparece el aviso.
- [ ] "Deshacer estos cambios" devuelve a su versión anterior lo que ya se había aplicado, también las modificaciones.
- [ ] Un equipo que modifica 20 archivos por hora durante dos días simulados también acaba retenido.
- [ ] Las versiones anteriores de todos los archivos siguen intactas.

## Referencias

- ARQ 6.7 · D-44 · SEC-14
- Pantallas (INTERFAZ.md): V-10
- Avisos (INTERFAZ.md, sección 6): A-16
- Depende de: HU-4.12, HU-1.39

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
