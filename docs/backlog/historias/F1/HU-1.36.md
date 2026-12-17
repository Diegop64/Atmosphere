---
id: HU-1.36
titulo: Registro de actividad
fase: 1
epica: E1.8 Actividad y protecciones
tamano: M
estado: hecha
depende_de: [HU-1.12]
vistas: [V-05]
avisos: []
---

# HU-1.36 — Registro de actividad

**Como** dueño de una carpeta compartida, **quiero** ver la lista de todo lo que ha pasado en una carpeta compartida, **para** saber qué cambió, cuándo y desde dónde.

## Cómo se comprueba en la app

- [ ] La actividad lista cada operación con fecha, tipo, elemento y origen.
- [ ] Se puede filtrar por tipo, por fechas y por carpeta.
- [ ] Desde una entrada se salta al archivo o a su historial.
- [ ] Las operaciones de las historias anteriores aparecen todas.

## Referencias

- ARQ 9.5 · INV-03
- Pantallas (INTERFAZ.md): V-05
- Depende de: HU-1.12

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-17, set I (`D-83`): vista **Actividad** (V-05) en «Vistas» de la barra lateral, en Ir › Actividad (Ctrl+Mayús+L) y desde el explorador (botón «Actividad» y Carpeta › Actividad de esta carpeta).
  - **Tipos.** `core::actividad` pone un tipo a cada entrada del registro: compartir, añadir, versión, versión sin copia, sustituido sin poder recuperar, versión antigua que deja de conservarse, restauración, deja de ignorarse, pasa a ignorarse. Separa también el elemento de la marca («v3», «v2, sobrescrita», «v1 → v3»).
  - **Filtros.** Carpeta compartida (o todas), subcarpeta, tipo, fechas y «Solo avisos», con etiquetas para quitarlos.
  - **Páginas de 200.** Con todas las carpetas, cada una sigue su propia posición.
  - **Panel.** Detalle de la entrada, con **Ir al elemento** y **Ver el historial**.
  - La columna Equipo no se muestra en la fase 1 (D-82).
  - Lo que desaparece del disco aún no entra en el registro: entra con la papelera (sets J y K).
  - Código: `core/src/actividad.rs`, `Lector::actividad`, `app/src/nucleo/actividad.rs` (comandos `actividad` y `ubicar`) y la sección «Actividad» de `app/ui/main.js`.
  - Pruebas: `core/tests/actividad.rs` y la batería `app/tests/fase1_set_i.rs` (pasos 3 a 5).
- 2026-12-17, cierre: `.\pruebas -Completas 1i,1h` en el PC (`pruebas-2026-12-17_123125`), 296 de 296. Batería I, 12 pasos: punto a los 0,1 s del alta, con 1 000 entradas en 4,8 s y a los 60,2 s con una sola; las tres manipulaciones detectadas; 106 591 entradas y 103 puntos comprobados en 192 ms. La de administrador, 5 pasos: disco virtual NTFS de 11 GB; A-11 en 29,9 s; sin espacio, sin copia; al liberarlo, copia recuperada en 17,9 s. La revisión en la app, sin confirmar por el usuario.
