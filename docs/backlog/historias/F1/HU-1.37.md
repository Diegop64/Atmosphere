---
id: HU-1.37
titulo: Verificar que el registro no se ha manipulado
fase: 1
epica: E1.8 Actividad y protecciones
tamano: M
estado: pendiente
depende_de: [HU-1.36]
vistas: [V-13, V-05]
avisos: []
---

# HU-1.37 — Verificar que el registro no se ha manipulado

**Como** dueño de una carpeta compartida, **quiero** comprobar que nadie ha alterado el registro de actividad, **para** poder fiarme de él.

## Cómo se comprueba en la app

- [ ] "Verificar registro" recorre la cadena y muestra "correcto" con el número de entradas.
- [ ] Tras alterar a mano una entrada en la base de datos, la verificación señala cuál falla.
- [ ] Verificar un millón de entradas tarda menos de 30 segundos.

## Referencias

- ARQ 9.5 · D-29 · ESC-02
- Pantallas (INTERFAZ.md): V-13, V-05
- Depende de: HU-1.36

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
