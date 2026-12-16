---
id: HU-1.21
titulo: Recoger los cambios hechos con la app cerrada
fase: 1
epica: E1.3 Versiones
tamano: M
estado: hecha
depende_de: [HU-1.12]
vistas: [V-01, V-05]
avisos: []
---

# HU-1.21 — Recoger los cambios hechos con la app cerrada

**Como** dueño de una carpeta compartida, **quiero** que al abrir la app se detecte lo que cambió mientras estaba cerrada, **para** no perder versiones por no tenerla abierta.

## Cómo se comprueba en la app

- [ ] Con la app cerrada modifico un texto, creo un archivo y borro otro: al abrirla, los tres cambios aparecen en menos de un minuto.
- [ ] El texto modificado tiene una versión más y su versión anterior se puede abrir.
- [ ] Con 100 000 archivos sin cambios, la comprobación al arrancar termina en menos de 10 segundos.
- [ ] Si el volumen tiene el diario USN activado y la marca guardada sigue dentro, los cambios con la app cerrada se recogen por identificador sin escaneo completo; si no, escaneo completo (que sigue siendo obligatorio como red de seguridad).

## Referencias

- Set I: TT-0.04 · ARQ 6.5
- ARQ 6.5 · ESC-10
- Pantallas (INTERFAZ.md): V-01, V-05
- Depende de: HU-1.12

## Notas de desarrollo

- 2026-11-28, set I: Diario USN confirmado como atajo opcional, sin administrador (TT-0.04).
- 2026-12-16, set H (`D-81`): al abrir, primero el diario USN desde la marca y después la lectura completa igualmente (decisión del usuario). La marca se guarda cada 30 s y al cerrar (`space.usn_*`, migración 6). Lectura completa también cada 6 horas. En Tareas, «Cambios con la app cerrada». Código: `app::nucleo::arranque::que_mirar` (lógica, con tests), `app::nucleo::vigilancia` (`desde_el_diario`, `InfoArranque`), `Lector::{identificadores, marca_usn}`, `usn::todos_desde` sin recorrer la carpeta. Batería `app/tests/fase1_set_h.rs`, pasos 8 a 10.
- 2026-12-16, cierre: `.\pruebas -Completas 1h` en el PC (`pruebas-2026-12-16_132834`), 278 de 278; batería H 11 pasos sin saltar, con el diario USN de `F:` sin administrador. Las casillas en la app, sin revisar a mano.
  Con la app cerrada: los tres cambios en 2,2 s, recogidos por el diario en 5 ms y la lectura completa sin nada más; diario recreado → lectura completa; 100 000 archivos sin cambios, lectura al arrancar en 291 ms.
