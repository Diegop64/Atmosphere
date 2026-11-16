---
id: HU-3.18
titulo: Disponible para otros equipos con la ventana cerrada
fase: 3
epica: E3.3 Confianza y registro
tamano: S
estado: pendiente
depende_de: [HU-1.49, HU-3.11]
vistas: [V-13, V-15]
avisos: [A-41]
---

# HU-3.18 — Disponible para otros equipos con la ventana cerrada

**Como** dueño de una carpeta compartida, **quiero** que mis carpetas compartidas sigan disponibles para mis otros equipos aunque cierre la ventana, **para** no tener que dejarla abierta.

## Cómo se comprueba en la app

- [ ] Con la ventana cerrada en el equipo que guarda la carpeta, otro equipo sigue pudiendo navegar y descargar.
- [ ] Mientras otro equipo está conectado o hay una transferencia, la app no cuenta como inactiva.
- [ ] Antes de cerrarse por inactividad, avisa de que las carpetas dejarán de estar disponibles para los demás.
- [ ] Tras el cierre, los otros equipos ven la carpeta como "equipo no disponible".

## Referencias

- ARQ 6.13 · D-48
- Pantallas (INTERFAZ.md): V-13, V-15
- Avisos (INTERFAZ.md, sección 6): A-41
- Depende de: HU-1.49, HU-3.11

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
