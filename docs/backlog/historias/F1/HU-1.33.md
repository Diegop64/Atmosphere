---
id: HU-1.33
titulo: Ver la carpeta compartida como estaba en el pasado
fase: 1
epica: E1.7 Viaje en el tiempo
tamano: L
estado: hecha
depende_de: [HU-1.22, HU-1.26]
vistas: [V-14]
avisos: []
---

# HU-1.33 — Ver la carpeta compartida como estaba en el pasado

**Como** dueño de una carpeta compartida, **quiero** elegir un momento anterior y ver qué había en la carpeta compartida entonces, **para** encontrar algo que ya no está o que estaba en otro sitio.

## Cómo se comprueba en la app

- [ ] Elijo una fecha y la app muestra la carpeta compartida en modo solo lectura tal como estaba.
- [ ] Un archivo que entonces tenía otro nombre o estaba en otra carpeta aparece donde y como estaba.
- [ ] Un archivo borrado después aparece; uno creado después, no.
- [ ] Listar una carpeta de 1 000 elementos en una revisión pasada tarda menos de 200 ms.
- [ ] Desde ahí puedo abrir un archivo o restaurarlo al presente.

## Referencias

- ARQ 6.8 · D-40 · ESC-06
- Pantallas (INTERFAZ.md): V-14
- Depende de: HU-1.22, HU-1.26

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-24, set N (`D-88`): un momento es un nº de cambio o una hora (el último cambio hasta el final de ese minuto). Listar 1 000 elementos con 100 000 entradas y 500 000 cambios: 81 ms el peor de 60 momentos en Windows, en modo suave (48 ms en Linux).
  - Código: `core::pasado` (`Foto`), `app::nucleo::pasado`, `core::papelera::restaurar_version`; «Ver como estaba» en `app/ui/main.js`.
  - Pruebas: `core/tests/pasado.rs` y la batería `fase1_set_n` (pasos 3, 4, 7, 8 y 9).
