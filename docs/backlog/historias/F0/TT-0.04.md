---
id: TT-0.04
titulo: Prueba de concepto: vigilancia de carpetas bajo avalancha
fase: 0
epica: E0.1 Cimientos técnicos
tamano: M
estado: hecha
depende_de: []
vistas: []
avisos: []
---

# TT-0.04 — Prueba de concepto: vigilancia de carpetas bajo avalancha

**Como** equipo de desarrollo, **quiero** medir qué ocurre al vigilar una carpeta donde cambian 200 000 archivos en un minuto, **para** diseñar la vigilancia sabiendo cuándo se pierden avisos.

## Cómo se comprueba

- [x] Se mide cuántos avisos se pierden y cómo lo comunica el sistema.
- [x] El reescaneo del subárbol afectado recupera todos los cambios.
- [x] Queda escrito si el diario USN de NTFS sirve para recuperar cambios hechos con la app cerrada.

## Pruebas automáticas

- [x] Funcionamiento: los 9 tests de `vigilancia::tests` y `generador::tests` (lista, revisión de pendientes, subárboles, comparación, lectura del búfer de avisos).
- [x] Casos límite: `si_se_pierden_avisos_quedan_diferencias_y_el_reescaneo_las_recupera`, `un_bufer_roto_da_error_y_no_lee_fuera`, `usn::tests::un_registro_roto_da_error`.
- [x] ESC-10 y S-07 (solo Windows; pasan en Windows): `sin_desbordamiento_los_avisos_bastan`, `con_el_lector_parado_windows_avisa_y_el_reescaneo_recupera_todo`, `a_toda_velocidad_el_resultado_final_es_correcto`.
- [x] Largas (`platform/tests/fase0_set_c.rs`, solo Windows; pasan en Windows): `tt004_avalancha_200000_cambios_bufer_64_kb`, `…_1024_kb`, `tt004_diario_usn`, `tt004_admin_diario_usn` (necesita administrador).

## Referencias

- ARQ 6.5 · S-07 · ESC-10

## Notas de desarrollo

- Código: `platform/src/vigilancia/`, `platform/src/usn.rs`, `platform/examples/avalancha.rs`, `platform/examples/usn.rs`, `platform/tests/vigilancia_windows.rs`. Resultado: `docs/pruebas/TT-0.04.md`.
- Error corregido: `iniciar` volvía antes de la primera lectura y se podían perder cambios sin aviso; ahora la lectura es asíncrona y se pide antes. Test: `un_cambio_justo_despues_de_iniciar_nunca_se_pierde`.
- Decisión D-56: llamadas directas a Windows con `windows-sys`; `notify` pierde avisos sin decirlo.
- Set C (2026-11-16): lógica probada en Linux; la vigilancia real y el diario USN solo existen en Windows. Diario USN: se lee sin administrador si el volumen lo tiene activado, sin nombres pero con identificadores. Sirve como atajo opcional; el escaneo al arrancar sigue siendo obligatorio.
