---
id: HU-f.nn
titulo: Título corto, en infinitivo o como resultado
fase: 1
epica: E1.x Nombre de la épica
tamano: M
estado: pendiente
depende_de: []
vistas: []
avisos: []
---

# HU-f.nn — Título corto

**Como** (quién), **quiero** (qué), **para** (para qué).

## Cómo se comprueba en la app

- [ ] Una comprobación que cualquiera pueda repetir: qué hago y qué veo.
- [ ] Incluye los casos límite que importan (qué pasa si falla, si ya existe, si está en uso).
- [ ] Si hay un objetivo de rendimiento, con su cifra.

## Pruebas automáticas

Se rellena al desarrollar (D-57). Cada línea, con el nombre del test.

- [ ] Funcionamiento: el camino normal.
- [ ] Funcionamiento: cada caso límite de "Cómo se comprueba".
- [ ] Seguridad: un test que intenta romper cada `INV`, `SEC` o `H` de las referencias (con `Cubre: …`).
- [ ] Largas o de sistema, si las hay: en la batería de la fase, con `#[ignore]`.

## Referencias

- ARQ x.y · D-nn · INV-nn
- Pantallas (INTERFAZ.md): V-nn
- Avisos (INTERFAZ.md, sección 6): A-nn
- Depende de: HU-f.nn

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

<!--
Antes de darla por escrita, comprueba:
- Se puede terminar en una semana como mucho (si no, pártela).
- Se comprueba por sí sola, sin esperar a otra historia posterior.
- Usa las palabras de la interfaz (carpeta compartida, no espacio).
- Todo lo que cita existe: secciones, decisiones, pantallas, avisos e historias.
- Al terminarla: el apartado "Pruebas automáticas" está completo y todos los tests pasan (D-57).
-->
