---
id: TT-0.08
titulo: Prueba de concepto: TLS mutuo con identidad fijada y flujos multiplexados
fase: 0
epica: E0.1 Cimientos técnicos
tamano: M
estado: pendiente
depende_de: []
vistas: []
avisos: []
---

# TT-0.08 — Prueba de concepto: TLS mutuo con identidad fijada y flujos multiplexados

**Como** equipo de desarrollo, **quiero** una conexión TLS 1.3 sobre TCP entre dos procesos que solo se aceptan por su clave, con varios flujos, **para** validar el transporte elegido.

## Cómo se comprueba

- [ ] Una conexión con una clave no fijada se rechaza en el saludo.
- [ ] Por una misma conexión viajan un flujo de control y dos transferencias a la vez.
- [ ] Se mide el caudal con un archivo de 1 GB en red cableada y en Wi-Fi.

## Referencias

- ARQ 7.6, 9.3 · D-42 · SEC-10

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
