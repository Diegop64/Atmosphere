---
id: HU-3.05
titulo: Solo ver, sin descargar
fase: 3
epica: E3.1 Compartir y explorar
tamano: S
estado: pendiente
depende_de: [HU-3.02]
vistas: [V-07, V-01]
avisos: []
---

# HU-3.05 — Solo ver, sin descargar

**Como** dueño de una carpeta compartida, **quiero** poder dar a un equipo permiso para ver los nombres pero no el contenido, **para** compartir un índice sin compartir los archivos.

## Cómo se comprueba en la app

- [ ] Un miembro con solo "ver" navega la carpeta compartida, pero Abrir y Descargar están deshabilitados y explican por qué.
- [ ] Un cliente de prueba con solo "ver" que pide contenido es rechazado por el anfitrión.
- [ ] Al añadirle "leer", puede abrir archivos sin reiniciar.
- [ ] El perfil "Solo ver" muestra nombres, tamaños y fechas, pero ningún contenido ni hash (`D-66`, SEC-25).

## Referencias

- Set I: D-66
- ARQ 9.4 · SEC-25
- Pantallas (INTERFAZ.md): V-07, V-01
- Depende de: HU-3.02

## Notas de desarrollo

- 2026-11-28, set I: D-66.
