---
id: HU-1.40
titulo: Aviso de poco espacio libre
fase: 1
epica: E1.8 Actividad y protecciones
tamano: S
estado: pendiente
depende_de: [HU-1.12]
vistas: [V-13, V-01]
avisos: [A-11]
---

# HU-1.40 — Aviso de poco espacio libre

**Como** dueño de una carpeta compartida, **quiero** que la app me avise cuando el disco se queda sin espacio para guardar versiones, **para** saber que mis cambios ya no están protegidos.

## Cómo se comprueba en la app

- [ ] Con menos espacio libre que la reserva, aparece un aviso permanente.
- [ ] Los cambios hechos mientras tanto se registran como "contenido no conservado".
- [ ] Al liberar espacio, el aviso desaparece y las versiones vuelven a guardarse.

## Referencias

- ARQ 6.1 · DUD-32
- Pantallas (INTERFAZ.md): V-13, V-01
- Avisos (INTERFAZ.md, sección 6): A-11
- Depende de: HU-1.12

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
