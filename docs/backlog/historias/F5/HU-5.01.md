---
id: HU-5.01
titulo: Recuperar mis carpetas compartidas tras reinstalar el equipo
fase: 5
epica: E5.1 Endurecimiento
tamano: L
estado: pendiente
depende_de: [HU-2.10, HU-4.11]
vistas: [V-06, V-08]
avisos: [A-36]
---

# HU-5.01 — Recuperar mis carpetas compartidas tras reinstalar el equipo

**Como** dueño de una carpeta compartida, **quiero** que al reinstalar un equipo con el disco de datos intacto, la app encuentre mis carpetas compartidas, **para** no perder el historial por formatear el sistema.

## Cómo se comprueba en la app

- [ ] Tras reinstalar, la app detecta `.atmosphere` en el disco y ofrece recuperar cada carpeta compartida.
- [ ] El historial completo sigue disponible.
- [ ] Los otros equipos, tras emparejarse y confirmar la sustitución, resincronizan y entregan lo que tenían pendiente.
- [ ] Un disco con `.atmosphere` de otro equipo no se abre como propio sin esa confirmación.

## Referencias

- ARQ 9.2 · D-31 · DUD-26
- Pantallas (INTERFAZ.md): V-06, V-08
- Avisos (INTERFAZ.md, sección 6): A-36
- Depende de: HU-2.10, HU-4.11

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
