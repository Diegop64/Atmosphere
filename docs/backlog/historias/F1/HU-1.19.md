---
id: HU-1.19
titulo: Autoguardado: una versión cada diez minutos
fase: 1
epica: E1.3 Versiones
tamano: S
estado: hecha
depende_de: [HU-1.12]
vistas: [V-07, V-03]
avisos: []
---

# HU-1.19 — Autoguardado: una versión cada diez minutos

**Como** dueño de una carpeta compartida, **quiero** que un programa que guarda solo cada pocos segundos no llene el historial, **para** tener versiones útiles y no cientos casi iguales.

## Cómo se comprueba en la app

- [ ] Con «Ahorrar espacio» encendido en Ajustes de la carpeta (Versiones y protección), un archivo guardado cada 10 segundos durante una hora deja como máximo 6 versiones.
- [ ] Con «Ahorrar espacio» apagado (lo normal), cada guardado suelto crea versión; si un programa guarda el mismo archivo más de 5 veces en un minuto, una por minuto (`D-80`); con la regla «Nunca agrupar», cada guardado.
- [ ] La versión de cada ventana es siempre lo último guardado.

## Referencias

- ARQ 6.5 · D-36
- Pantallas (INTERFAZ.md): V-07, V-03
- Depende de: HU-1.12

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-15, set G (`D-80`, revisa `D-36`): la ventana de 10 minutos pasa a ser la opción **«Ahorrar espacio», apagada por defecto**. Las ráfagas de guardados (una versión por minuto) ya están, desde el set G.
- 2026-12-16, set H (`D-81`): las casillas se reescriben con `D-80` (apagado, una ráfaga ya deja una versión por minuto). El primer cambio abre la ventana y la versión se guarda al cerrarse, con lo último (decisión del usuario): 6 en una hora. Código: `app::nucleo::ritmo` (`listas` con la ventana de ahorro; tests con reloj simulado de una hora), `space.autosave` (migración 6), `Cola::ajustar(Ajuste::AhorrarEspacio)`, `Nucleo::{ajustes_carpeta, cambiar_ajustes_carpeta}`, V-07 «Versiones y protección». Batería `app/tests/fase1_set_h.rs`, paso 7: ventana de 2 minutos durante 12 (a escala, decisión del usuario).
- 2026-12-16, cierre: `.\pruebas -Completas 1h` en el PC (`pruebas-2026-12-16_132834`), 278 de 278; batería H 11 pasos sin saltar, con el diario USN de `F:` sin administrador. Las casillas en la app, sin revisar a mano.
  6 versiones de 72 guardados (ventana de 2 min), la primera a los 122 s; «nunca agrupar», cada guardado.
