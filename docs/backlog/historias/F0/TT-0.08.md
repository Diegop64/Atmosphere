---
id: TT-0.08
titulo: Prueba de concepto: TLS mutuo con identidad fijada y flujos multiplexados
fase: 0
epica: E0.1 Cimientos técnicos
tamano: M
estado: hecha
depende_de: []
vistas: []
avisos: []
---

# TT-0.08 — Prueba de concepto: TLS mutuo con identidad fijada y flujos multiplexados

**Como** equipo de desarrollo, **quiero** una conexión TLS 1.3 sobre TCP entre dos procesos que solo se aceptan por su clave, con varios flujos, **para** validar el transporte elegido.

## Cómo se comprueba

- [x] Una conexión con una clave no fijada se rechaza en el saludo. (También entre el PC y el Mac, 2026-11-19.)
- [x] Por una misma conexión viajan un flujo de control y dos transferencias a la vez.
- [x] Se mide el caudal con un archivo de 1 GB en red cableada y en Wi-Fi. (Wi-Fi: 14-20 MB/s entre el PC y el Mac. Cable sin medir, no había cable; el usuario lo da por bueno: el cifrado da más de 500 MB/s, muy por encima de 1 Gbit/s.)

## Referencias

- ARQ 7.6, 9.3 · D-42 · SEC-10

## Notas de desarrollo

- Set F (2026-11-19): `net/src/identidad.rs` (certificados de conexión de 24 h firmados por la identidad), `net/src/tls.rs` (TLS 1.3 con identidad fijada, un solo algoritmo, sin reanudación), `net/src/canal.rs` (Yamux), `net/src/velocidad.rs` y el programa `net/examples/canal.rs`. Tests en `net/tests/conexion.rs` y batería en `net/tests/fase0_set_f.rs`. Resultado en `docs/pruebas/TT-0.08.md`.
- Dependencias nuevas: rustls 0.23 (ring), tokio-rustls, rcgen 0.14, yamux 0.13.10 y curve25519-dalek 5. Se añade la licencia ISC a `deny.toml`.
- Hallazgo para D-42: con la conexión llena, los mensajes de control tardan ~200 ms por Wi-Fi (~150 ms los pone nuestra cola de envío). Opciones para la fase 2 en el resultado; decisión de los autores.
- 2026-11-19: el usuario da por buena la medida por Wi-Fi sin la de cable. Hecha.
