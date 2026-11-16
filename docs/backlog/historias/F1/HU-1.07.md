---
id: HU-1.07
titulo: Análisis al compartir: inventario y avisos
fase: 1
epica: E1.2 Crear y explorar una carpeta compartida
tamano: M
estado: pendiente
depende_de: [HU-1.04]
vistas: [V-06]
avisos: []
---

# HU-1.07 — Análisis al compartir: inventario y avisos

**Como** usuario de la app, **quiero** que antes de crear la carpeta compartida la app me enseñe qué hay en la carpeta y qué convendría no compartir, **para** no compartir por accidente algo privado.

## Cómo se comprueba en la app

- [ ] El análisis muestra número de archivos, tamaño total y tipos más frecuentes.
- [ ] Una carpeta con `.ssh`, un `.env` y un `.pem` muestra los tres como archivos sensibles y ofrece excluirlos.
- [ ] Un enlace que apunta fuera de la carpeta y un nombre no válido en otros sistemas aparecen en su apartado.
- [ ] Una carpeta dentro de OneDrive muestra el aviso de ubicación.
- [ ] Se puede continuar sin aceptar ninguna sugerencia.

## Referencias

- ARQ 6.11 · D-26
- Pantallas (INTERFAZ.md): V-06
- Depende de: HU-1.04

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
