---
id: HU-1.19
titulo: Autoguardado: una versión cada diez minutos
fase: 1
epica: E1.3 Versiones
tamano: S
estado: pendiente
depende_de: [HU-1.12]
vistas: [V-07, V-03]
avisos: []
---

# HU-1.19 — Autoguardado: una versión cada diez minutos

**Como** dueño de una carpeta compartida, **quiero** que un programa que guarda solo cada pocos segundos no llene el historial, **para** tener versiones útiles y no cientos casi iguales.

## Cómo se comprueba en la app

- [ ] Un archivo guardado cada 10 segundos durante una hora deja como máximo 6 versiones.
- [ ] Con el autoguardado desactivado en Ajustes de la carpeta, cada guardado crea versión.
- [ ] La última versión de cada ventana es siempre la más reciente.

## Referencias

- ARQ 6.5 · D-36
- Pantallas (INTERFAZ.md): V-07, V-03
- Depende de: HU-1.12

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-15, set G (`D-80`, revisa `D-36`): la ventana de 10 minutos pasa a ser la opción **«Ahorrar espacio», apagada por defecto**. Las ráfagas de guardados (una versión por minuto) ya están, desde el set G.
