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

- [ ] Un equipo de prueba que reescribe su registro es detectado: aparece la franja "El historial ha cambiado", que no se cierra hasta que la miro, y **la carpeta sigue funcionando** (`D-68`).
- [ ] Mi equipo guarda como prueba las dos firmas del anfitrión (lo que vi y lo nuevo) y lo anota en su registro.
- [ ] "Ver qué cambió" muestra hasta qué punto coincidían los dos registros y qué entradas cambiaron o faltan; si fue un retroceso, enlaza con Enviados.
- [ ] "Dejar de confiar" (con desbloqueo local) revoca al equipo.
- [ ] Un punto de control mal firmado o con una huella de catálogo que no cuadra no es este caso: no se publica nada y se trata como error.

## Referencias

- Set I: D-68 (revisa D-53) · PROTOCOLO 6.3 · INTERFAZ EE-18
- ARQ 7.2 · D-29, D-53 · SEC-13
- Pantallas (INTERFAZ.md): V-01, V-05, V-08
- Avisos (INTERFAZ.md, sección 6): A-30, A-09
- Depende de: HU-3.16, HU-3.15

## Notas de desarrollo

- 2026-11-28, set I: D-68 sustituye el solo lectura de D-53 (set H).
