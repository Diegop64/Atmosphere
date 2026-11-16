---
id: HU-3.17
titulo: Aviso cuando el registro de otro equipo no cuadra
fase: 3
epica: E3.3 Confianza y registro
tamano: M
estado: pendiente
depende_de: [HU-3.16, HU-3.15]
vistas: [V-01, V-05, V-08]
avisos: [A-30, A-09]
---

# HU-3.17 — Aviso cuando el registro de otro equipo no cuadra

**Como** usuario de una carpeta compartida de otro equipo, **quiero** que mi equipo me avise si el registro de otro equipo no coincide con lo que vi antes, me enseñe la diferencia y me deje decidir, **para** no fiarme de un registro manipulado ni cortar la relación por un fallo.

## Cómo se comprueba en la app

- [ ] Un equipo de prueba que reescribe su registro es detectado: aparece el aviso y la carpeta queda en solo lectura en mi equipo.
- [ ] El aviso muestra la diferencia: hasta qué punto coincidían los dos registros y qué entradas cambiaron o faltan.
- [ ] "Seguir confiando" (con desbloqueo local) devuelve la carpeta a la normalidad y deja constancia en la actividad.
- [ ] "Dejar de confiar" revoca al equipo.
- [ ] Mientras no decido, puedo seguir abriendo lo que ya tenía descargado.

## Referencias

- ARQ 7.2 · D-29, D-53 · SEC-13
- Pantallas (INTERFAZ.md): V-01, V-05, V-08
- Avisos (INTERFAZ.md, sección 6): A-30, A-09
- Depende de: HU-3.16, HU-3.15

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
