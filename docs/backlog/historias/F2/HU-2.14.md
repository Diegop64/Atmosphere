---
id: HU-2.14
titulo: Conectar sin revelar quién es el equipo
fase: 2
epica: E2.2 Emparejar equipos
tamano: M
estado: pendiente
depende_de: [HU-2.04]
vistas: [V-08]
avisos: [A-44]
---

# HU-2.14 — Conectar sin revelar quién es el equipo

**Como** usuario de la app, **quiero** que mis equipos se conecten entre ellos sin enseñar su identidad a cualquier aparato de la red, **para** que nadie pueda reconocer mis equipos ni saber cuándo están en casa.

## Cómo se comprueba en la app

- [ ] Un equipo no emparejado que se conecta al puerto de la app solo ve un certificado TLS efímero, distinto en cada conexión, y la conexión se cierra sin recibir nada más (`D-64`).
- [ ] Dos equipos emparejados se conectan: primero `AUTH` (prueba del secreto de pareja sobre el valor exportado de esa conexión) y después `IDENTIDAD` (cadena de certificados y firma de la clave de conexión); los dos ven al otro como "Conectado".
- [ ] Una prueba `AUTH` o `IDENTIDAD` copiada de otra conexión no sirve: está atada al valor exportado de la suya.
- [ ] Un equipo revocado o en suspenso no supera `AUTH` (P-8); un equipo cuyo emparejamiento quedó a medias ve "el otro equipo no te reconoce" (A-44).
- [ ] El control y los datos van en dos conexiones (`D-61`, P-4): con dos transferencias en marcha por Wi-Fi, el eco de un mensaje de control queda por debajo de 50 ms (en TT-0.08, compartiendo conexión, unos 200 ms).
- [ ] El chip de seguridad firma como mucho una vez al día por equipo (el certificado de conexión de 24 h), no una vez por conexión.

## Pruebas automáticas

Se rellena al desarrollar (D-57). Cada línea, con el nombre del test.

- [ ] Funcionamiento: conexión entre dos pares, reconexión y dos conexiones asociadas por token.
- [ ] Seguridad: un desconocido no obtiene la identidad (`D-64`); repetición de `AUTH`/`IDENTIDAD` en otra conexión; par revocado; conexión de datos sin token válido (con `Cubre: …`).
- [ ] Largas o de sistema: la medida de TT-0.08 (`net/examples/canal`) repetida con las dos conexiones.

## Referencias

- ARQ 9.1, 9.2, 9.3, 7.6 · D-61, D-64 · SEC-10, SEC-20 · P-4, P-17
- PROTOCOLO 2.2, 2.2.1, 2.3 · TT-0.08
- Pantallas (INTERFAZ.md): V-08
- Avisos (INTERFAZ.md, sección 6): A-44
- Depende de: HU-2.04

## Notas de desarrollo

- 2026-11-28, set I: historia nueva. `D-64` obliga a rehacer el verificador TLS del set F (`net/src/tls.rs`) y a mover la identidad a un mensaje; antes estaba repartido en HU-2.04 y HU-2.06. Al empezar: vectores de prueba de RP-30 y, si se puede, una revisión externa de la autenticación dentro del canal.
