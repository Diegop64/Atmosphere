---
id: HU-1.35
titulo: Contenido no conservado en el pasado
fase: 1
epica: E1.7 Viaje en el tiempo
tamano: S
estado: hecha
depende_de: [HU-1.33, HU-1.32]
vistas: [V-14]
avisos: [A-14]
---

# HU-1.35 — Contenido no conservado en el pasado

**Como** dueño de una carpeta compartida, **quiero** que la app me diga con claridad cuándo un archivo del pasado ya no tiene contenido guardado, **para** no creer que puedo recuperar algo que no se puede.

## Cómo se comprueba en la app

- [ ] En una revisión pasada, una foto que se sobrescribió después desde el Explorador aparece como "contenido no conservado".
- [ ] Si esa misma foto existe en otra parte de la carpeta compartida, se ofrece abrir esa copia.
- [ ] Restaurar una carpeta del pasado omite esos archivos y los lista al terminar.

## Referencias

- ARQ 6.8 · DUD-19
- Pantallas (INTERFAZ.md): V-14
- Avisos (INTERFAZ.md, sección 6): A-14
- Depende de: HU-1.33, HU-1.32

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-24, set O (`D-88`): la carpeta del pasado se restaura aparte, con la fecha en el nombre y sin tocar la de hoy; `D-55` sigue en la fase 5.
  - Código: `core::pasado::Contenido`, `app::nucleo::pasado` (`restaurar_carpeta_como_estaba`), `app::nucleo::anadir` (`carpeta_del_pasado`).
  - Pruebas: `core/tests/pasado.rs` y la batería `fase1_set_o` (pasos 4, 5 y 12).
