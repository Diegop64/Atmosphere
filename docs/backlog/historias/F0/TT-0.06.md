---
id: TT-0.06
titulo: Prueba de concepto: claves en el chip de seguridad y presencia del usuario
fase: 0
epica: E0.1 Cimientos técnicos
tamano: L
estado: pendiente
depende_de: []
vistas: []
avisos: []
---

# TT-0.06 — Prueba de concepto: claves en el chip de seguridad y presencia del usuario

**Como** equipo de desarrollo, **quiero** crear y usar claves P-256 en el TPM y en el Secure Enclave, y una clave que exija Windows Hello o Touch ID, **para** confirmar el esquema de tres claves antes de programar el emparejamiento.

## Cómo se comprueba

- [ ] Se crea una clave no exportable en un PC con TPM y en un Mac con Secure Enclave, y se firma con ella.
- [ ] Se mide cuánto tarda una firma en cada plataforma.
- [ ] Una clave de administración solo firma tras Windows Hello o Touch ID.
- [ ] Queda escrito el comportamiento en equipos sin chip compatible.

## Referencias

- ARQ 9.2 · D-30 · SEC-11, SEC-21, ESC-02

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
