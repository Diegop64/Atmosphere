---
id: HU-4.12
titulo: Aprobar cambios sobre lo protegido
fase: 4
epica: E4.3 Protecciones
tamano: M
estado: pendiente
depende_de: [HU-4.05, HU-1.38]
vistas: [V-10, V-09]
avisos: [A-09]
---

# HU-4.12 — Aprobar cambios sobre lo protegido

**Como** dueño de una carpeta compartida, **quiero** que los cambios de otros equipos sobre archivos protegidos esperen mi aprobación, **para** que lo importante no cambie sin que yo lo vea.

## Cómo se comprueba en la app

- [ ] Un miembro borra un archivo protegido: no se borra, y aparece en Aprobaciones con el alias del equipo, la operación y la ruta.
- [ ] Para un cambio de texto, la solicitud muestra las diferencias.
- [ ] Al aprobar (con desbloqueo local) se aplica; al rechazar, el miembro recibe el motivo.
- [ ] Si el archivo cambió desde que vi la solicitud, vuelve a pendiente.
- [ ] El miembro ve su cambio como "pendiente de aprobación".
- [ ] Las propuestas de un equipo con la revisión de cambios activada aparecen aquí aunque no toquen nada protegido, con el motivo "revisión de cambios" (`D-66`).

## Referencias

- Set I: D-66
- ARQ 6.7 · D-08 · SEC-16
- Pantallas (INTERFAZ.md): V-10, V-09
- Avisos (INTERFAZ.md, sección 6): A-09
- Depende de: HU-4.05, HU-1.38

## Notas de desarrollo

- 2026-11-28, set I: D-66.
