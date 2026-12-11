---
id: HU-1.10
titulo: Panel de detalles
fase: 1
epica: E1.2 Crear y explorar una carpeta compartida
tamano: M
estado: en_revision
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

- 2026-12-11, set C: código hecho; falta comprobarlo en el PC (`en_revision`).
  - Panel (V-02): archivo con tipo, tamaño, fecha, versión («v1 de 1»), estado, «Su historial: x en n versiones» (cada bloque una vez), «Cómo se protege» (V-02-E06), aviso de extensión engañosa e información técnica; carpeta con archivos, carpetas y tamaño de todo lo que tiene dentro; la carpeta compartida con el espacio ocupado desglosado (V-02-E16). La lista tiene la columna Versiones.
  - `D-70`: la barra de estado muestra siempre «<carpeta>: archivos x · gestión y (z %)» o, fuera de una carpeta, el total. Sale del índice (`Lector::ocupacion`), sin recorrer el disco salvo `staging\`. La batería la compara con lo que mide en la carpeta interna, sin los enlaces que comparten disco con un archivo de la carpeta ni el `-shm` de SQLite (`D-76`).
  - Código: `core::espacio::Lector` (`detalle`, `historial_de`, `resumen_carpeta`, `ocupacion`), `app::nucleo::espacios` (`detalle`, `pausar`, `reanudar`), `app/ui`. Integración (`D-74`): `app\tests\fase1_set_c.rs`, pasos 6 y 11.
