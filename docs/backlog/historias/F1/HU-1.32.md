---
id: HU-1.32
titulo: Foto sobrescrita desde el Explorador
fase: 1
epica: E1.6 Fotos y archivos pesados
tamano: S
estado: hecha
depende_de: [HU-1.30]
vistas: [V-05, V-03]
avisos: [A-15]
---

# HU-1.32 — Foto sobrescrita desde el Explorador

**Como** dueño de una carpeta compartida, **quiero** que quede constancia cuando una foto se sustituye fuera de la app, **para** saber que la anterior no se puede recuperar.

## Cómo se comprueba en la app

- [ ] Sobrescribo una foto desde el Explorador: en la actividad aparece "sustituida fuera de la app; contenido anterior no conservado".
- [ ] El historial de la foto muestra la entrada anterior sin contenido.
- [ ] Una copia idéntica con otro nombre creada desde el Explorador aparece en la actividad como duplicado.

## Referencias

- ARQ 6.5, 6.9 · D-22
- Pantallas (INTERFAZ.md): V-05, V-03
- Avisos (INTERFAZ.md, sección 6): A-15
- Depende de: HU-1.30

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-24, set O (`D-89`): la sustitución ya se anotaba (set H); ahora dice que fue fuera de Atmosphere. El duplicado se calcula al leer la actividad, solo para multimedia.
  - Código: `core::actividad` (`DUPLICADO`); `verLosDos` en `app/ui/main.js`.
  - Pruebas: `core/tests/pasado.rs` (`lo_que_no_se_conserva_se_dice`) y la batería `fase1_set_o` (pasos 2 y 3).
