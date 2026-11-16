---
id: HU-1.12
titulo: Guardar una versión al modificar un archivo desde otro programa
fase: 1
epica: E1.3 Versiones
tamano: L
estado: pendiente
depende_de: [HU-1.06, TT-0.03, TT-0.04]
vistas: [V-01, V-03]
avisos: []
---

# HU-1.12 — Guardar una versión al modificar un archivo desde otro programa

**Como** dueño de una carpeta compartida, **quiero** que al guardar un documento desde su programa habitual se conserve la versión anterior, **para** poder volver atrás sin haber hecho nada especial.

## Cómo se comprueba en la app

- [ ] Edito un `.txt` de la carpeta compartida con el Bloc de notas y guardo: en menos de 5 segundos el archivo muestra una versión más.
- [ ] La versión anterior se puede abrir y su contenido es el de antes de editar.
- [ ] Diez guardados con cambios, espaciados más que la ventana de autoguardado, dan diez versiones.
- [ ] Un `.docx` guardado desde Word (que guarda con un archivo temporal) conserva su historial: es el mismo archivo con una versión más.

## Referencias

- ARQ 6.1, 6.4, 6.5 · D-21 · INV-04 · H-27
- Pantallas (INTERFAZ.md): V-01, V-03
- Depende de: HU-1.06, TT-0.03, TT-0.04

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
