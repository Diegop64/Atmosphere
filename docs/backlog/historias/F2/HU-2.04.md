---
id: HU-2.04
titulo: Emparejar dos equipos con un código
fase: 2
epica: E2.2 Emparejar equipos
tamano: L
estado: pendiente
depende_de: [HU-2.03, TT-0.07, TT-0.08, TT-0.10]
vistas: [V-08]
avisos: [A-09, A-21, A-44]
---

# HU-2.04 — Emparejar dos equipos con un código

**Como** usuario de la app, **quiero** emparejar dos de mis equipos tecleando en uno el código que muestra el otro, **para** que se reconozcan de forma segura sin contraseñas.

## Cómo se comprueba en la app

- [ ] En el equipo A pulso Emparejar (pide Windows Hello o Touch ID) y muestra un código de 8 dígitos y su dirección en la red durante 5 minutos.
- [ ] En el equipo B tecleo el código a mano: los dos piden un alias para el otro y lo muestran en su lista.
- [ ] Un código erróneo no empareja; al tercero, A cierra el modo emparejar.
- [ ] Un código caducado o ya usado se rechaza.
- [ ] Si A no está en modo emparejar, B no lo puede iniciar.
- [ ] Las identidades se intercambian en un mensaje dentro del canal (`IDENTIDAD`), no en el certificado TLS, que es efímero (`D-64`); fuera de la ventana de 5 minutos, quien se conecta no ve la identidad del equipo.
- [ ] Si el emparejamiento se corta cuando un equipo ya guardó al otro y el otro no, el primero muestra "el otro equipo no te reconoce" con Emparejar de nuevo o Quitar.

## Referencias

- Set I: D-64 · PROTOCOLO 2.2, 3 · RP-30 (vectores de prueba, al empezar la fase)
- ARQ 9.2 · D-06, D-30, D-52 · SEC-03
- Pantallas (INTERFAZ.md): V-08
- Avisos (INTERFAZ.md, sección 6): A-09, A-21, A-44
- Depende de: HU-2.03, TT-0.07, TT-0.08, TT-0.10

## Notas de desarrollo

- 2026-11-28, set I: D-64 cambia el paso de identidades del emparejamiento. Al empezar la fase 2: vectores de prueba que faltan (RP-30) y revisión externa de las tres combinaciones hechas a mano (CPace, LtHash, autenticación dentro del canal).
