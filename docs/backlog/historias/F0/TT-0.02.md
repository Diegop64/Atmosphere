---
id: TT-0.02
titulo: Prueba de concepto: ventana Tauri 2 en Windows, macOS e iPhone
fase: 0
epica: E0.1 Cimientos técnicos
tamano: M
estado: pendiente
depende_de: []
vistas: []
avisos: []
---

# TT-0.02 — Prueba de concepto: ventana Tauri 2 en Windows, macOS e iPhone

**Como** equipo de desarrollo, **quiero** una ventana mínima de Tauri 2 que llame al núcleo en Rust en las tres plataformas, **para** confirmar que el framework elegido sirve antes de construir sobre él.

## Cómo se comprueba

- [ ] La misma app mínima arranca en Windows y en macOS y muestra un dato devuelto por el núcleo.
- [ ] Hay un resultado escrito sobre iPhone: funciona, funciona con estas limitaciones, o no funciona y esta es la alternativa.
- [ ] En iPhone se comprueba el acceso a la clave del Secure Enclave y el permiso de red local.

## Referencias

- ARQ 11, 5.4 · D-10 · SEC-36

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
