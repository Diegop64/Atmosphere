---
id: TT-0.07
titulo: Prueba de concepto: emparejamiento CPace
fase: 0
epica: E0.1 Cimientos técnicos
tamano: M
estado: pendiente
depende_de: []
vistas: []
avisos: []
---

# TT-0.07 — Prueba de concepto: emparejamiento CPace

**Como** equipo de desarrollo, **quiero** ejecutar CPace entre dos procesos, atado a un canal TLS, con una librería mantenida, **para** no depender de una pieza criptográfica sin comprobar.

## Cómo se comprueba

- [ ] Dos procesos con el mismo código obtienen la misma clave; con códigos distintos, el intercambio falla.
- [ ] La librería elegida compila para Windows, macOS e iOS, y queda anotado su estado de mantenimiento y auditoría.
- [ ] Si no hay librería adecuada, queda escrita la alternativa (SPAKE2 con roles fijos).

## Referencias

- ARQ 9.2 · D-30 · SEC-03

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
