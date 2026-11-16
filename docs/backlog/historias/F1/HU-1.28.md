---
id: HU-1.28
titulo: Borrar y restaurar una carpeta entera
fase: 1
epica: E1.5 Borrar y recuperar
tamano: M
estado: pendiente
depende_de: [HU-1.26]
vistas: [V-04]
avisos: []
---

# HU-1.28 — Borrar y restaurar una carpeta entera

**Como** dueño de una carpeta compartida, **quiero** borrar una carpeta con todo su contenido y poder recuperarla completa, **para** tratar una carpeta como una unidad.

## Cómo se comprueba en la app

- [ ] Borro una carpeta con 500 archivos: en la Papelera aparece una sola entrada, la carpeta.
- [ ] La restauro: vuelven la carpeta y sus 500 archivos, cada uno con su historial.
- [ ] Restauro un solo archivo de una carpeta borrada: se recrean solo las carpetas necesarias para llegar a él.

## Referencias

- ARQ 6.10 · DUD-12
- Pantallas (INTERFAZ.md): V-04
- Depende de: HU-1.26

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
