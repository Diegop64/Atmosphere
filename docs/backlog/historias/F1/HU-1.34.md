---
id: HU-1.34
titulo: Comparar dos momentos de la carpeta compartida
fase: 1
epica: E1.7 Viaje en el tiempo
tamano: M
estado: hecha
depende_de: [HU-1.33, HU-1.15]
vistas: [V-14]
avisos: []
---

# HU-1.34 — Comparar dos momentos de la carpeta compartida

**Como** dueño de una carpeta compartida, **quiero** ver qué cambió en la carpeta compartida entre dos fechas, **para** repasar lo ocurrido en un periodo.

## Cómo se comprueba en la app

- [ ] Al elegir dos momentos se listan los elementos añadidos, modificados, movidos y borrados entre ambos.
- [ ] Desde un elemento modificado de texto se abre su comparación de versiones.
- [ ] El resultado coincide con la actividad registrada en ese periodo.

## Referencias

- ARQ 6.8
- Pantallas (INTERFAZ.md): V-14
- Depende de: HU-1.33, HU-1.15

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-24, set N (`D-88`): diferencia neta entre los dos momentos; una carpeta que entró o salió entera es una fila, como en la actividad.
  - Código: `core::pasado::diferencias`, `app::nucleo::pasado::comparar_momentos`; «Comparar dos momentos» en `app/ui/main.js`.
  - Pruebas: `core/tests/pasado.rs` (`diferencias_entre_dos_momentos`) y la batería `fase1_set_n` (pasos 5 y 6).
