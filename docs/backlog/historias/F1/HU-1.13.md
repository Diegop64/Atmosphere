---
id: HU-1.13
titulo: No crear versiones sin cambios
fase: 1
epica: E1.3 Versiones
tamano: S
estado: hecha
depende_de: [HU-1.12]
vistas: [V-03]
avisos: []
---

# HU-1.13 — No crear versiones sin cambios

**Como** dueño de una carpeta compartida, **quiero** que guardar un archivo sin modificarlo no añada una versión, **para** que el historial solo tenga cambios reales.

## Cómo se comprueba en la app

- [x] Abro un archivo, lo guardo sin cambiar nada: el número de versiones no cambia. — Batería, paso 4.
- [x] Cambio un archivo y vuelvo a dejarlo exactamente como estaba: hay dos versiones nuevas, y la última tiene el mismo contenido que la original. — Batería, paso 4.
- [x] Copiar un archivo sobre sí mismo no crea versión. — Batería, paso 4.

## Referencias

- ARQ 6.4
- Pantallas (INTERFAZ.md): V-03
- Depende de: HU-1.12

## Notas de desarrollo

- 2026-12-14, set E: código hecho; **falta comprobarlo en el PC**. Un archivo que la vigilancia ve cambiado se lee y, si tiene la misma huella que su versión actual, solo se anota su tamaño y su fecha: no hay versión ni revisión (`core::reconciliar::leido`, `D-78`). Tests: `core/tests/reconciliar.rs` (`hu113_sin_cambios_no_hay_version`). Integración: `app\tests\fase1_set_e.rs`, paso 4 (guardar sin cambios, copiar encima, cambiar y volver).
- 2026-12-15, cierre del set E. En el PC: `.\pruebas -Completas 1a,1a2,1b,1c,1d,1e` (`pruebas-2026-12-14_213956`): 235 de 235, la batería `fase1_set_e` con los 13 pasos y la vigilancia de Windows. El usuario comprobó en la app que guardar un `.txt` y un documento de Word crea versiones. `synchronous`: se queda `FULL` (`D-78`).
