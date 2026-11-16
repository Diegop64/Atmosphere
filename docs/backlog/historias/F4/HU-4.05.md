---
id: HU-4.05
titulo: Borrar y restaurar a distancia
fase: 4
epica: E4.1 Cambiar a distancia
tamano: M
estado: pendiente
depende_de: [HU-4.01, HU-3.13]
vistas: [V-04, V-03]
avisos: []
---

# HU-4.05 — Borrar y restaurar a distancia

**Como** usuario de una carpeta compartida de otro equipo, **quiero** borrar un archivo de una carpeta compartida de otro equipo y poder recuperarlo, **para** gestionar la carpeta compartida completo desde cualquier equipo.

## Cómo se comprueba en la app

- [ ] Borrar un archivo remoto lo envía a la papelera del anfitrión.
- [ ] Con el permiso "restaurar" veo la papelera de la carpeta compartida de otro equipo y restauro desde ella.
- [ ] Puedo volver a una versión anterior de un archivo remoto.
- [ ] Sin el permiso correspondiente, cada acción aparece deshabilitada.

## Referencias

- ARQ 6.6, 9.4
- Pantallas (INTERFAZ.md): V-04, V-03
- Depende de: HU-4.01, HU-3.13

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
