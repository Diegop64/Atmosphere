---
id: HU-3.10
titulo: Mantener archivos disponibles sin conexión
fase: 3
epica: E3.2 Descargar
tamano: M
estado: pendiente
depende_de: [HU-3.08]
vistas: [V-01, V-02]
avisos: []
---

# HU-3.10 — Mantener archivos disponibles sin conexión

**Como** usuario de una carpeta compartida de otro equipo, **quiero** marcar archivos o carpetas para tenerlos siempre en mi equipo, **para** usarlos aunque el otro equipo esté apagado.

## Cómo se comprueba en la app

- [ ] Al marcar un archivo como disponible sin conexión, se descarga y muestra el indicador.
- [ ] Al marcar una carpeta, se muestra el tamaño a descargar y lo que se añada después dentro también se descarga.
- [ ] Con el anfitrión apagado, lo marcado se abre; lo no descargado muestra "no disponible".
- [ ] Al cambiar un archivo marcado en el anfitrión, se actualiza solo al conectar.

## Referencias

- ARQ 8.2 · H-05 · ESC-18
- Pantallas (INTERFAZ.md): V-01, V-02
- Depende de: HU-3.08

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
