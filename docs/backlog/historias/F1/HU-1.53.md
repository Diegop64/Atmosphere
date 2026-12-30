---
id: HU-1.53
titulo: Abrir archivos desde la app
fase: 1
epica: E1.2 Crear y explorar una carpeta compartida
tamano: S
estado: hecha
depende_de: [HU-1.12]
vistas: [V-01, V-02]
avisos: [A-02]
---

# HU-1.53 — Abrir archivos desde la app

**Como** dueño de una carpeta compartida, **quiero** abrir un archivo con su programa habitual desde la app, sin que se cree ninguna copia, **para** trabajar con mis archivos sin ocupar más espacio.

## Cómo se comprueba en la app

- [ ] "Abrir" lanza el archivo real con su programa; no aparece ninguna copia en ninguna carpeta.
- [ ] Si edito y guardo un texto abierto así, la app registra la versión nueva.
- [ ] "Mostrar en el Explorador" abre su carpeta con el archivo seleccionado.
- [ ] Una foto o un vídeo se abren igual; si un programa llega a modificarlos, la actividad lo registra como sustitución sin contenido anterior.

## Referencias

- ARQ 6.16 · D-51
- Pantallas (INTERFAZ.md): V-01, V-02
- Avisos (INTERFAZ.md, sección 6): A-02
- Depende de: HU-1.12

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-27, set Q (`D-93`): el archivo real, también los programas; A-02 una vez por archivo al abrir; menú de clic derecho y `Ctrl+Mayús+E`. Código: `platform/src/abrir.rs`, `app/src/nucleo/abrir.rs`.
