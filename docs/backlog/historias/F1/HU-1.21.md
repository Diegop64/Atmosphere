---
id: HU-1.21
titulo: Recoger los cambios hechos con la app cerrada
fase: 1
epica: E1.3 Versiones
tamano: M
estado: pendiente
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
