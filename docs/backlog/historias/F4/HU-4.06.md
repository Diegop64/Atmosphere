---
id: HU-4.06
titulo: Cambios pendientes con el otro equipo apagado
fase: 4
epica: E4.2 Pendientes y conflictos
tamano: L
estado: pendiente
depende_de: [HU-4.02, HU-4.04, HU-4.05]
vistas: [V-09, V-01]
avisos: [A-35]
---

# HU-4.06 — Cambios pendientes con el otro equipo apagado

**Como** usuario de una carpeta compartida de otro equipo, **quiero** seguir trabajando cuando el equipo que guarda la carpeta compartida está apagado, y que mis cambios se entreguen al volver, **para** no depender de que esté encendido.

## Cómo se comprueba en la app

- [ ] Con el anfitrión apagado edito un archivo descargado, renombro otro y borro otro: los tres aparecen en Pendientes como "no entregado".
- [ ] El explorador muestra el resultado previsto con el indicador de pendiente.
- [ ] Al encender el anfitrión, los tres se aplican en orden y Pendientes queda vacío.
- [ ] Varios guardados del mismo archivo sin entregar cuentan como un solo cambio pendiente.

## Referencias

- ARQ 7.3 · D-05 · INV-07, INV-10 · H-06
- Pantallas (INTERFAZ.md): V-09, V-01
- Avisos (INTERFAZ.md, sección 6): A-35
- Depende de: HU-4.02, HU-4.04, HU-4.05

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
