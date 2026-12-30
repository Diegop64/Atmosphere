---
id: HU-1.02
titulo: Primer arranque: identidad del equipo y modo
fase: 1
epica: E1.1 Esqueleto de la app
tamano: M
estado: hecha
depende_de: [HU-1.01, TT-0.06]
vistas: [V-11, V-13]
avisos: []
---

# HU-1.02 — Primer arranque: identidad del equipo y modo

**Como** usuario de la app, **quiero** que la primera vez la app me pida un nombre para el equipo y me deje elegir el modo, **para** que el equipo tenga identidad propia desde el principio.

## Cómo se comprueba en la app

- [x] La primera vez aparece el asistente: nombre del equipo y modo.
- [x] "Con nodo 24/7" se ve, marcado como "próximamente", y no se puede elegir.
- [x] Al terminar, Ajustes muestra el identificador del equipo y dónde se guarda su clave (chip de seguridad o sistema).
- [x] Al reiniciar la app no vuelve a aparecer el asistente y el identificador es el mismo.
- [ ] La firma de la clave de identidad tiene la misma forma en Windows y en macOS: el rasgo común recibe el mensaje (en Windows hoy recibe el resumen) y verifica con ECDSA P-256 y `s` bajo (TT-0.06, P-13). — **Windows comprobado** (TPM, batería y `identidad_equipo`). **macOS: pendiente** de `cargo test -p atmosphere-platform --test identidad_equipo` en el Mac; el código es el mismo rasgo con el Secure Enclave.

## Referencias

- Set I: TT-0.06 · PROTOCOLO 1.5
- ARQ 5, 9.2 · D-09, D-30
- Pantallas (INTERFAZ.md): V-11, V-13
- Depende de: HU-1.01, TT-0.06

## Notas de desarrollo

- 2026-12-10, set A: código hecho. **Cerrada el 2026-12-11** (ver la última nota).
  - **Firma unificada:** el rasgo común es `atmosphere_core::identidad::FirmanteIdentidad`. Recibe el mensaje y devuelve `r ‖ s` con `s` bajo (P-13); se verifica con `identidad::verificar`, que rechaza `s` alto. `platform::claves::identidad` envuelve el TPM (o el almacén del sistema) en Windows, que calcula el SHA-256 por dentro, y el Secure Enclave en macOS. `net` acepta cualquier firmante del rasgo común.
  - **Clave de administración al emparejar** (`D-71`, decidido por el usuario): el asistente no pide Windows Hello. Migración 3 de `device.sqlite` (`admin_public_key` admite `NULL`).
  - **Mac sin Secure Enclave: no compatible por ahora** (`D-72`, decidido por el usuario).
  - La identidad se guarda en `%LOCALAPPDATA%\Atmosphere\device.sqlite`. En Windows la carpeta hereda los permisos de `%LOCALAPPDATA%` (el usuario, el sistema y los administradores); en macOS y Linux se deja en `0700`. La clave del TPM se llama `Atmosphere-identidad`.
  - Antes de guardarla se comprueba que firma y que su firma se verifica con `s` bajo. Al arrancar se comprueba que la clave del chip es la guardada; si falta o es otra, aparece un aviso de peligro en la franja.
  - El asistente guarda su paso en `settings.asistente_paso` y no deja pasar de «Este equipo» sin identidad. Si se cierra a mitad, se retoma ahí, y la clave se abre en vez de crearse otra (misma huella).
  - Código: `core/src/identidad.rs`, `core/src/equipo.rs`, `platform/src/claves/identidad.rs`, `app/src/lib.rs`. Tests: `core/tests/equipo.rs` (`hu102_…` y `seguridad_…`), `core/tests/esquema_v3.rs`, `core/src/identidad.rs` (`s` bajo), `net/src/identidad.rs` y, con el chip de verdad, `platform/tests/identidad_equipo.rs` (sin tocar la identidad real del equipo).

- 2026-11-28, set I: Unificar la firma de las dos plataformas (TT-0.06, "Qué cambia en el diseño (macOS)").
  - Integración (`D-74`): `app\tests\fase1_set_a.rs`, pasos 1 a 9, 14 y 15: asistente completo con la clave del chip de verdad, reinicios, la clave borrada del chip y una clave distinta con el mismo nombre.
- 2026-12-11, cierre del set A. En el PC con Windows: `.\pruebas -Modo Completas -Fase 1 -Set a` (informe `pruebas-2026-12-11_090148`) con 176 de 176 tests. La batería `fase1_set_a` hizo los 15 pasos con el TPM de verdad (huella de prueba `E6F5-2AD1-E7D3-1417`, borrada al terminar). El usuario comprobó la ventana a mano.
  - Pendiente aparte: ejecutar en el Mac los tests de la identidad (`platform/tests/identidad_equipo.rs`) para dejar comprobada la mitad de macOS de la firma unificada.
- 2026-12-27, sets P y Q: en el PC con Windows el TPM rechazó una vez crear la clave (`0x80284002`, `TBS_E_BAD_PARAMETER`) en la batería Q, justo después de que otra batería la creara y borrara sin problema. Es la única vez en todas las pasadas y la causa no está comprobada. Desde ahora, crear la clave se repite hasta 4 veces (3,75 s en total) cuando el error es de los que el servicio del TPM puede dar de paso (`platform::claves::pasajero`). Nunca se pasa al almacén de software ni se sustituye una clave; si sigue fallando, se dice con su código. Cada reintento se escribe en la salida, para que se vea si se repite.
