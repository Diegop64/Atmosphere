---
id: HU-1.08
titulo: Análisis al compartir: antivirus del sistema
fase: 1
epica: E1.2 Crear y explorar una carpeta compartida
tamano: S
estado: pendiente
depende_de: [HU-1.07, TT-0.09]
vistas: [V-06]
avisos: []
---

# HU-1.08 — Análisis al compartir: antivirus del sistema

**Como** usuario de la app, **quiero** que el análisis incluya el resultado de Microsoft Defender, **para** saber si la carpeta contiene algo detectado como malicioso.

## Cómo se comprueba en la app

- [ ] En Windows, el análisis muestra "sin detecciones" o la lista de archivos detectados.
- [ ] Con el archivo de prueba EICAR en la carpeta, aparece como detección.
- [ ] Si Defender no está disponible, se indica y el resto del análisis continúa.

## Referencias

- ARQ 6.11 · D-26
- Pantallas (INTERFAZ.md): V-06
- Depende de: HU-1.07, TT-0.09

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
