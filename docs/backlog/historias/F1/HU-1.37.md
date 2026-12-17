---
id: HU-1.37
titulo: Verificar que el registro no se ha manipulado
fase: 1
epica: E1.8 Actividad y protecciones
tamano: M
estado: hecha
depende_de: [HU-1.36]
vistas: [V-13, V-05]
avisos: []
---

# HU-1.37 — Verificar que el registro no se ha manipulado

**Como** dueño de una carpeta compartida, **quiero** comprobar que nadie ha alterado el registro de actividad, **para** poder fiarme de él.

## Cómo se comprueba en la app

- [ ] "Verificar registro" recorre la cadena y muestra "correcto" con el número de entradas.
- [ ] Tras alterar a mano una entrada en la base de datos, la verificación señala cuál falla.
- [ ] Verificar un millón de entradas tarda menos de 30 segundos.

## Referencias

- ARQ 9.5 · D-29 · ESC-02
- Pantallas (INTERFAZ.md): V-13, V-05
- Depende de: HU-1.36

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-17, set I (`D-83`): **puntos de control** firmados con la identidad (PROTOCOLO 5.3).
  - **Cuándo.** Al crear la carpeta o abrir una sin puntos, con 1 000 entradas sin cubrir, a los 60 s de la primera sin cubrir y al cerrar la app.
  - **Huella del catálogo** a cero hasta la fase 3.
  - **Testigo** en `device.sqlite`. Con el registro cambiado, la app no firma encima.
  - **«Comprobar el registro»** (V-05-E06/E07 y Ajustes y estado › Registro de actividad) recorre la cadena, los puntos y el testigo. Señala la entrada cambiada, o el tramo entre dos puntos si la cadena se recalculó, o los puntos que faltan.
  - **El millón.** La batería comprueba 100 000 entradas de verdad en menos de 3 s. El millón de verdad es una prueba extensa: `.\pruebas -Completas 1i -Extensas`.
  - Código: `core/src/puntos.rs`, `Cola::guardar_punto`, `Equipo::{testigo_registro, guardar_testigo_registro}` y `app/src/nucleo/puntos.rs` (hilo `atm-puntos` y `Nucleo::comprobar_registro`).
  - Pruebas: `core/tests/puntos.rs` (vector de PROTOCOLO 5.3 y las tres manipulaciones) y la batería (pasos 2 y 6 a 11).
- 2026-12-17, cierre: `.\pruebas -Completas 1i,1h` en el PC (`pruebas-2026-12-17_123125`), 296 de 296. Batería I, 12 pasos: punto a los 0,1 s del alta, con 1 000 entradas en 4,8 s y a los 60,2 s con una sola; las tres manipulaciones detectadas; 106 591 entradas y 103 puntos comprobados en 192 ms. La de administrador, 5 pasos: disco virtual NTFS de 11 GB; A-11 en 29,9 s; sin espacio, sin copia; al liberarlo, copia recuperada en 17,9 s. La revisión en la app, sin confirmar por el usuario.
