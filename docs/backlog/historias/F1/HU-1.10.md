---
id: HU-1.10
titulo: Panel de detalles
fase: 1
epica: E1.2 Crear y explorar una carpeta compartida
tamano: M
estado: pendiente
depende_de: [HU-1.06]
vistas: [V-02, V-15]
avisos: []
---

# HU-1.10 — Panel de detalles

**Como** dueño de una carpeta compartida, **quiero** ver a la derecha los detalles de lo que selecciono, **para** saber qué es cada cosa y cuánto ocupa.

## Cómo se comprueba en la app

- [ ] Al seleccionar un archivo: tipo, tamaño, fecha, número de versiones, categoría y estado.
- [ ] Al seleccionar una carpeta: número de elementos y tamaño.
- [ ] Al seleccionar la carpeta compartida: ruta, número de archivos, tamaño del contenido y **tamaño del historial**.
- [ ] Sin selección, el panel muestra el resumen de la carpeta compartida.
- [ ] `D-70`: la barra de estado muestra **siempre** el espacio de la carpeta actual: lo que ocupan los archivos y lo que cuesta gestionarlos («archivos 120 GB · gestión 3,4 GB (2,8 %)»); fuera de una carpeta, el total. Cambia al momento al añadir, modificar o borrar algo, sin recorrer el disco.
- [ ] El desglose de la gestión (historial, papelera, lista y registro, temporales) suma lo que ocupa de verdad en el disco lo de esa carpeta: se comprueba contra el tamaño real de sus archivos en `.atmosphere`.
- [ ] Al seleccionar un archivo de texto o documento: «Su historial: `x` en `n` versiones», contando una vez los trozos compartidos entre sus versiones.

## Referencias

- ARQ 6.1, 6.3 · H-22 · D-70
- Pantallas (INTERFAZ.md): V-02, V-15-E03
- Depende de: HU-1.06

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
