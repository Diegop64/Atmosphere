---
id: HU-1.49
titulo: Aviso y cierre por inactividad
fase: 1
epica: E1.1 Esqueleto de la app
tamano: M
estado: pendiente
depende_de: [HU-1.48, HU-1.21]
vistas: [V-13, V-15]
avisos: [A-41]
---

# HU-1.49 — Aviso y cierre por inactividad

**Como** usuario de la app, **quiero** que la app me avise cuando lleva un rato sin hacer nada y se cierre sola si no la necesito, **para** que no se quede abierta sin motivo.

## Cómo se comprueba en la app

- [ ] Con la ventana cerrada y 5 minutos sin actividad, aparece una notificación con "Seguir abierta" y "Cerrar ahora".
- [ ] Sin respuesta, a los 20 minutos de inactividad la app se cierra sola.
- [ ] Mientras hay una tarea en curso o están cambiando archivos de una carpeta compartida, no cuenta como inactiva.
- [ ] "Seguir abierta" reinicia la cuenta.
- [ ] Los dos tiempos se cambian en Ajustes, y existe la opción "no cerrar nunca".
- [ ] Tras un cierre por inactividad, al volver a abrir la app se recogen los cambios hechos entretanto.

## Referencias

- ARQ 6.13 · D-48
- Pantallas (INTERFAZ.md): V-13, V-15
- Avisos (INTERFAZ.md, sección 6): A-41
- Depende de: HU-1.48, HU-1.21

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
