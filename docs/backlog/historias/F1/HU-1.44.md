---
id: HU-1.44
titulo: Aguantar una avalancha de cambios
fase: 1
epica: E1.9 Robustez
tamano: L
estado: pendiente
depende_de: [HU-1.42, TT-0.11]
vistas: [V-01, V-12]
avisos: []
---

# HU-1.44 — Aguantar una avalancha de cambios

**Como** dueño de una carpeta compartida, **quiero** que descomprimir miles de archivos en una carpeta compartida no bloquee la app, **para** poder trabajar con normalidad con carpetas grandes.

## Cómo se comprueba en la app

- [ ] Descomprimo 50 000 archivos (1 GB) en una carpeta compartida: el explorador los muestra todos en menos de 3 minutos tras terminar.
- [ ] Mientras tanto, navegar y abrir el historial de otro archivo responde en menos de 1 segundo.
- [ ] Al terminar, "Comprobar carpeta" da correcto y no falta ningún archivo.

## Referencias

- ARQ 6.4.1 · S-07 · ESC-01, ESC-03
- Pantallas (INTERFAZ.md): V-01, V-12
- Depende de: HU-1.42, TT-0.11

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
