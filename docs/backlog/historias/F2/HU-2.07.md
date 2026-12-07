---
id: HU-2.07
titulo: Las acciones delicadas piden mi confirmación en persona
fase: 2
epica: E2.2 Emparejar equipos
tamano: M
estado: pendiente
depende_de: [HU-2.04]
vistas: [V-08]
avisos: [A-09, A-43]
---

# HU-2.07 — Las acciones delicadas piden mi confirmación en persona

**Como** usuario de la app, **quiero** que emparejar, revocar y dar permisos exijan Windows Hello o Touch ID, **para** que nadie pueda dar acceso desde mi equipo si lo dejo desatendido.

## Cómo se comprueba en la app

- [ ] Emparejar, revocar y cambiar el alias piden el desbloqueo local.
- [ ] Cancelar el desbloqueo cancela la acción.
- [ ] Un equipo añadido a mano en la base de datos no aparece en la lista ni puede conectarse.
- [ ] Cada registro firmado por la clave de administración lleva su número; el mayor se guarda en el almacén seguro del sistema. Si al arrancar `device.sqlite` presenta un registro anterior (por ejemplo, "activo" en vez de "revocado"), la app arranca en modo seguro y no se conecta con nadie hasta que lo reviso (RP-25).

## Referencias

- Set I: RP-25 · PROTOCOLO 5.6 · INTERFAZ V-08-E18
- ARQ 9.2, 9.8 · D-30 · SEC-11
- Pantallas (INTERFAZ.md): V-08
- Avisos (INTERFAZ.md, sección 6): A-09, A-43
- Depende de: HU-2.04

## Notas de desarrollo

- 2026-11-28, set I: RP-25 aceptado en el set H.
