---
id: HU-1.06
titulo: Indexar el contenido en segundo plano
fase: 1
epica: E1.2 Crear y explorar una carpeta compartida
tamano: L
estado: pendiente
depende_de: [HU-1.05, TT-0.05]
vistas: [V-01, V-12]
avisos: []
---

# HU-1.06 — Indexar el contenido en segundo plano

**Como** dueño de una carpeta compartida, **quiero** que la app calcule y guarde el contenido de los archivos sin bloquear la ventana, **para** que la carpeta compartida quede protegido aunque sea grande.

## Cómo se comprueba en la app

- [ ] Tras crear una carpeta compartida, cada archivo pasa de "indexando" a "al día" y una barra muestra el avance.
- [ ] Cerrar la app a mitad y volver a abrirla continúa donde lo dejó.
- [ ] Durante la indexación se puede navegar sin esperas apreciables.
- [ ] Una carpeta compartida de 50 000 archivos y 20 GB termina en menos de 10 minutos en SSD.

## Referencias

- ARQ 6.1.1, 6.5 · D-21, D-24 · ESC-09
- Pantallas (INTERFAZ.md): V-01, V-12
- Depende de: HU-1.05, TT-0.05

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
