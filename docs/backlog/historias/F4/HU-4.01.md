---
id: HU-4.01
titulo: Dar permisos de cambio a un equipo
fase: 4
epica: E4.1 Cambiar a distancia
tamano: S
estado: pendiente
depende_de: [HU-3.01]
vistas: [V-07]
avisos: [A-46]
---

# HU-4.01 — Dar permisos de cambio a un equipo

**Como** dueño de una carpeta compartida, **quiero** elegir qué puede cambiar cada equipo en mi carpeta compartida, **para** dar solo el acceso necesario.

## Cómo se comprueba en la app

- [ ] En Ajustes de la carpeta elijo por equipo un perfil: Añadir y modificar, Editar o Control total; en "Avanzado", los permisos sueltos (`D-66`).
- [ ] Un registro de miembro con un permiso sin `ver`, o con `auditar` sin `leer`, no se puede guardar (P-19).
- [ ] Con "Revisar sus cambios antes de aplicarlos", toda propuesta de ese equipo espera en Aprobaciones; su app le dice que sus cambios se revisan (`D-66`, A-46).
- [ ] Lo que el miembro no puede hacer aparece deshabilitado en su app, con el motivo.
- [ ] Un cliente de prueba que intenta una operación sin permiso es rechazado por el anfitrión y queda en la actividad.

## Referencias

- Set I: D-66, P-19 · PROTOCOLO 1.9, 5.7 · INTERFAZ V-07-E16, V-07-E22
- ARQ 9.4 · SEC-12
- Pantallas (INTERFAZ.md): V-07
- Depende de: HU-3.01
- Avisos (INTERFAZ.md, sección 6): A-46

## Notas de desarrollo

- 2026-11-28, set I: D-66 (set H, idea del usuario).
