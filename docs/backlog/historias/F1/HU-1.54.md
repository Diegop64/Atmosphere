---
id: HU-1.54
titulo: Endurecer arranque, claves del chip, procesos y ventana
fase: 1
epica: E1.1 Esqueleto de la app
tamano: M
estado: hecha
depende_de: [HU-1.03]
vistas: [V-01, V-11, V-13]
avisos: [A-10]
---

# HU-1.54 — Endurecer arranque, claves del chip, procesos y ventana

**Como** usuario de Atmosphere, **quiero** que el arranque, la creación de la identidad en el chip, la ejecución de herramientas del sistema y la ventana de Tauri apliquen defensas estrictas contra carreras, sobrescritura accidental, secuestro de ejecutables y navegación no prevista, **para** asegurar la fiabilidad de la app desde el primer set.

## Alcance (revisión de seguridad de 2026-12-11)

1. **Rutas absolutas al lanzar ejecutables de Windows (`app/src/lib.rs`, `platform/src/defender.rs`):** en `ayuda_cifrado()` (`control.exe`, `explorer.exe`) y en `defender::estado()` (`powershell.exe`), resolver siempre la ruta absoluta bajo `%SystemRoot%` (`System32\control.exe`, `explorer.exe`, `System32\WindowsPowerShell\v1.0\powershell.exe`), o usar APIs nativas, para evitar secuestro por CWD o `PATH`.
2. **Protección frente a claves huérfanas y sobrescritura en el chip (`app/src/lib.rs`, `platform/src/claves/windows.rs`, `platform/src/claves/identidad.rs`):**
   - En `crear_identidad`, comprobar primero dentro de `estado.con_equipo` que `device.sqlite` está abierta y sin otra identidad antes de crear la clave en el TPM / Secure Enclave.
   - Retirar `NCRYPT_OVERWRITE_KEY_FLAG` de `ClaveGuardada::crear` (o separarlo en creación estricta sin sobrescritura y método explícito cuando haga falta) para igualar la garantía `YaExiste` de macOS.
   - En `identidad::sistema::abrir` (Windows), no hacer *fallback* silencioso a `Almacen::Sistema` si `device.sqlite` ya registró la identidad en `hardware`.
3. **Comandos asíncronos sin bloqueo y exclusión mutua (`app/src/lib.rs`):** mover las operaciones síncronas potencialmente lentas (`crear_identidad`, `volumenes`, `ajustes`, `avisos`) a `tauri::async_runtime::spawn_blocking` y serializar `crear_identidad` frente a llamadas concurrentes.
4. **Restringir `ATMOSPHERE_DATOS` fuera de pruebas (`core/src/equipo.rs`):** limitar la lectura automática de `ATMOSPHERE_DATOS` a compilaciones de prueba o depuración (`#[cfg(any(test, debug_assertions))]`) para que el binario de producción use siempre la carpeta fija del sistema.
5. **Endurecimiento de WebView y limpieza de memoria (`app/src/lib.rs`, `app/tauri.conf.json`, `platform/src/claves/windows.rs`):**
   - Añadir bloqueo explícito en Rust (`on_navigation` / `on_new_window`) contra cualquier navegación externa o apertura de ventanas secundarias (ARQ 9.8) y revisar `withGlobalTauri`.
   - En `ClaveGuardada::intentar_exportar_privada`, sustituir la puesta a cero manual por `zeroize::Zeroize` para evitar eliminación por optimización del compilador.

## Cómo se comprueba en la app

- [x] Al pulsar «Cómo activarlo» en el aviso de disco sin cifrar (A-10) o en Ajustes, se abre la configuración de BitLocker incluso si en el directorio de trabajo actual existe un `control.exe` o `explorer.exe` falso (no se ejecuta el falso). — Comprobado con la batería (paso 2: con un `powershell.exe` falso en el `PATH` y en la carpeta de trabajo, se usa el de verdad; `control.exe` sale de la carpeta de Windows). En la app, el usuario dio el set por bueno.
- [x] Si `device.sqlite` no se puede abrir o ya tiene otra identidad, intentar crear la identidad no crea una clave nueva en el TPM ni en `identidad.se`. — Batería, pasos 5 a 7.
- [x] Llamadas rápidas o repetidas a crear la identidad no bloquean la interfaz ni crean claves duplicadas. — Batería, paso 4 (ocho hilos, una sola clave); los comandos lentos van con `spawn_blocking`.
- [x] Un binario compilado en `--release` ignora la variable de entorno `ATMOSPHERE_DATOS` y usa `%LOCALAPPDATA%\Atmosphere` (o `~/Library/Application Support/Atmosphere`). — Batería, paso 8 (en `--release`, con la variable puesta).
- [x] Cualquier intento de navegar fuera de la app o abrir una ventana nueva desde la WebView queda bloqueado en el núcleo Rust. — `navegacion::permitida` (tests y batería, paso 9) y `on_new_window` que deniega. La app abre con normalidad en el PC.

## Pruebas automáticas

Se rellena al desarrollar (D-57). Cada línea, con el nombre del test.

- [x] Funcionamiento: las rutas absolutas de herramientas del sistema (`control.exe`, `explorer.exe`, `powershell.exe`) resuelven bajo la carpeta de Windows y mantienen su comportamiento normal — `sistema::tests::hu154_los_programas_del_sistema_tienen_ruta_completa`; batería `fase1_set_a2`, pasos 1 y 2 (con un `powershell.exe` falso en el `PATH` y en la carpeta de trabajo, el estado de Defender sale del de verdad).
- [x] Funcionamiento: `ClaveGuardada::crear` rechaza crear una clave si ya existe con el mismo nombre (sin sobrescribirla), equivalente a `YaExiste` en macOS — batería `fase1_set_a2`, paso 3 (almacén del sistema y TPM: `YaExiste`, misma clave pública y firma, sin exportar).
- [x] Funcionamiento: `crear_identidad` es idempotente ante llamadas concurrentes y falla limpiamente sin tocar el chip si `device.sqlite` no está disponible — batería `fase1_set_a2`, pasos 4 (ocho hilos), 5 (sin `device.sqlite`), 6 (otra identidad registrada) y 7 (registrada en el TPM, impostora en el almacén); `nucleo::tests::sin_datos_del_equipo_no_se_crea_la_identidad`.
- [x] Seguridad: `Cubre: ARQ 9.8, SEC-08` — intento de navegación a origen externo y de apertura de nueva ventana rechazados en el backend de Tauri — `navegacion::tests::seguridad_ninguna_otra_direccion_se_carga`; batería `fase1_set_a2`, paso 9. Las ventanas nuevas se deniegan siempre (`NewWindowResponse::Deny`); comprobarlo en la app (casilla de arriba).
- [x] Seguridad: `Cubre: ARQ 9.2, ARQ 9.6` — en build sin `test`/`debug_assertions`, `carpeta_de_datos()` ignora `ATMOSPHERE_DATOS` — batería `fase1_set_a2`, paso 8 (en `--release`, con la variable puesta de verdad en el proceso); `equipo::tests::la_variable_de_la_carpeta_solo_vale_en_depuracion`.

## Referencias

- ARQ 9.2 · ARQ 9.6 · ARQ 9.8 · D-57 · D-71 · D-72 · SEC-08 · SEC-21
- Pantallas (INTERFAZ.md): V-01, V-11, V-13
- Avisos (INTERFAZ.md, sección 6): A-10
- Depende de: HU-1.03

## Notas de desarrollo

- 2026-12-11: creada a partir del informe de revisión de seguridad y fiabilidad sobre el cierre de la fase 0 y el set A de la fase 1.
- 2026-12-11, set A2: **cerrada**. En el PC: `.\pruebas` (informe `pruebas-2026-12-11_111435`, 179 de 179), batería `fase1_set_a2` con los 9 pasos y ninguno saltado (`pruebas-2026-12-11_111755`, 180 de 180) y la del set A sin cambios (`pruebas-2026-12-11_112158`). Commit hecho por el usuario. Decisiones del usuario: **`withGlobalTauri` se mantiene**, porque la interfaz no tiene empaquetador y la política de contenido ya impide ejecutar otros scripts; queda anotado en ARQ 9.8. **MpCmdRun.exe entra en el set**: se localizaba con `%ProgramFiles%` y `%ProgramData%`.
  1. `platform::sistema` pide las carpetas a Windows: `GetSystemWindowsDirectoryW` y `SHGetKnownFolderPath` (Program Files, ProgramData y AppData\Local). `ayuda_cifrado` y `defender::estado` lanzan sus programas con la ruta completa y comprueban que existen. Por el mismo motivo, la carpeta de datos se calcula a partir de la carpeta local de aplicaciones que da la API, no de `%LOCALAPPDATA%`.
  2. `ClaveGuardada::crear` ya no usa `NCRYPT_OVERWRITE_KEY_FLAG`: con `NTE_EXISTS` devuelve `ErrorClaves::YaExiste`. `claves::identidad::abrir` recibe dónde está registrada la identidad y solo busca ahí. `abrir_o_crear` se usa solo sin identidad registrada y, si otro proceso crea la clave a la vez, abre la suya. `Nucleo::crear_identidad` comprueba primero `device.sqlite` y, si ya hay identidad, solo abre su clave, nunca crea otra. El paso del asistente solo avanza si estaba en «Este equipo» o antes.
  3. Un cerrojo `creando` en `Nucleo` hace que se cree de una en una. `crear_identidad`, `volumenes`, `ajustes` y `avisos` se ejecutan con `tauri::async_runtime::spawn_blocking` (`en_segundo_plano` en `app/src/lib.rs`).
  4. `equipo::ACEPTA_VARIABLE_CARPETA = cfg!(debug_assertions)`. `carpeta_de_datos_con` recibe el entorno como función para poder probarlo.
  5. La ventana se crea en Rust (`crear_ventana`, con `create: false` en `tauri.conf.json`), con `on_navigation(navegacion::permitida)`, que solo admite `tauri://localhost` y `http(s)://tauri.localhost` sin puerto, y `on_new_window`, que lo deniega todo. `intentar_exportar_privada` borra con `zeroize`.
  - Batería (`D-74`): `app\tests\fase1_set_a2.rs`, 9 pasos narrados, en `--release`. En Windows ningún paso se puede saltar: si se salta alguno, la batería falla.
