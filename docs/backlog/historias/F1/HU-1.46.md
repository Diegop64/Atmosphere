---
id: HU-1.46
titulo: Notificaciones, barra de estado e indicadores
fase: 1
epica: E1.1 Esqueleto de la app
tamano: M
estado: hecha
depende_de: [HU-1.10]
vistas: [V-15]
avisos: []
---

# HU-1.46 — Notificaciones, barra de estado e indicadores

**Como** usuario de la app, **quiero** ver siempre en la ventana qué está haciendo la app y si algo necesita mi atención, **para** no tener que ir pantalla por pantalla para enterarme.

## Cómo se comprueba en la app

- [ ] La barra de estado muestra la tarea en curso con su avance, el número de elementos de la lista y el espacio libre del disco.
- [ ] Arriba a la derecha hay indicadores de Aprobaciones y Tareas con su número; Pendientes y Red aparecen deshabilitados con "próximamente".
- [ ] Una acción como enviar a la papelera muestra una notificación breve con su resultado.
- [ ] Un aviso de la app (disco sin cifrar, poco espacio, disco no encontrado) aparece como franja bajo los menús hasta que se resuelve.
- [ ] La barra de estado muestra siempre el espacio de la carpeta actual: archivos y coste de gestión (`D-70`; el desglose y su comprobación, en HU-1.10).

## Referencias

- Set I: D-70 · INTERFAZ V-15-E03
- INTERFAZ V-15
- Pantallas (INTERFAZ.md): V-15
- Depende de: HU-1.10

## Notas de desarrollo

- 2026-11-28, set I: D-70, idea del usuario.
- 2026-12-30, set R (`D-95`): «Pendientes» y «Red» no se enseñan apagados con «próximamente», al contrario de lo que dice la segunda casilla: manda `D-82`. La red está en la barra de estado. Notificaciones de Windows si la ventana no está delante; en el Mac, ni notificaciones del sistema ni espacio libre todavía. Código: `app/src/nucleo/marco.rs`, `platform/src/notificaciones.rs`.
