---
id: HU-1.09
titulo: Reglas de la carpeta compartida y plantilla para carpetas de código
fase: 1
epica: E1.2 Crear y explorar una carpeta compartida
tamano: M
estado: pendiente
depende_de: [HU-1.06]
vistas: [V-06, V-07]
avisos: []
---

# HU-1.09 — Reglas de la carpeta compartida y plantilla para carpetas de código

**Como** dueño de una carpeta compartida, **quiero** decidir qué carpetas se versionan, cuáles no guardan historial y cuáles se excluyen, **para** que la carpeta compartida no se llene de archivos que no interesan.

## Cómo se comprueba en la app

- [ ] Al crear una carpeta compartida con `package.json` y `node_modules`, se ofrece la plantilla de código.
- [ ] Aceptada la plantilla, `node_modules` no aparece en la carpeta compartida y `.git` aparece como "sin historial".
- [ ] En Ajustes de la carpeta se añade, edita y borra una regla, y el cambio se ve en el explorador.
- [ ] Un archivo en una carpeta "sin historial" no acumula versiones al modificarlo.
- [ ] Al añadir una regla "excluir" sobre una carpeta que ya estaba en la lista, una vista previa indica cuántos elementos dejarán de compartirse; al aceptar, salen de la lista sin pasar por la papelera.
- [ ] Al quitar esa regla, los elementos vuelven con el historial que tenían.
- [ ] "Mostrar elementos ignorados" los enseña atenuados.

## Referencias

- ARQ 6.5 · D-34, D-54 · ESC-05
- Pantallas (INTERFAZ.md): V-06, V-07
- Depende de: HU-1.06

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
