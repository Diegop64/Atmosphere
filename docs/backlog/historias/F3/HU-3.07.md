---
id: HU-3.07
titulo: Abrir un archivo de otro equipo
fase: 3
epica: E3.2 Descargar
tamano: M
estado: pendiente
depende_de: [HU-3.02]
vistas: [V-01, V-12]
avisos: [A-38]
---

# HU-3.07 — Abrir un archivo de otro equipo

**Como** usuario de una carpeta compartida de otro equipo, **quiero** abrir un archivo que está en otro equipo, **para** consultarlo sin copiarlo a mano.

## Cómo se comprueba en la app

- [ ] Al abrir un archivo remoto se descarga y se abre con su programa, en solo lectura.
- [ ] El archivo pasa al estado "descargado".
- [ ] Si se altera un tramo durante la transferencia, se detecta y se vuelve a pedir.
- [ ] Si el archivo cambia en el anfitrión mientras se descarga, se obtiene la versión nueva, nunca una mezcla.

## Referencias

- ARQ 7.5 · INV-09
- Pantallas (INTERFAZ.md): V-01, V-12
- Avisos (INTERFAZ.md, sección 6): A-38
- Depende de: HU-3.02

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
