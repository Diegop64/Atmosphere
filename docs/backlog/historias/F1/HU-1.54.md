---
id: HU-1.54
titulo: Endurecer arranque, claves del chip, procesos y ventana
fase: 1
epica: E1.1 Esqueleto de la app
tamano: M
estado: pendiente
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

- [ ] Al pulsar «Cómo activarlo» en el aviso de disco sin cifrar (A-10) o en Ajustes, se abre la configuración de BitLocker incluso si en el directorio de trabajo actual existe un `control.exe` o `explorer.exe` falso (no se ejecuta el falso).
- [ ] Si `device.sqlite` no se puede abrir o ya tiene otra identidad, intentar crear la identidad no crea una clave nueva en el TPM ni en `identidad.se`.
- [ ] Llamadas rápidas o repetidas a crear la identidad no bloquean la interfaz ni crean claves duplicadas.
- [ ] Un binario compilado en `--release` ignora la variable de entorno `ATMOSPHERE_DATOS` y usa `%LOCALAPPDATA%\Atmosphere` (o `~/Library/Application Support/Atmosphere`).
- [ ] Cualquier intento de navegar fuera de la app o abrir una ventana nueva desde la WebView queda bloqueado en el núcleo Rust.

## Pruebas automáticas

Se rellena al desarrollar (D-57). Cada línea, con el nombre del test.

- [ ] Funcionamiento: las rutas absolutas de herramientas del sistema (`control.exe`, `explorer.exe`, `powershell.exe`) resuelven bajo `%SystemRoot%` y mantienen su comportamiento normal.
- [ ] Funcionamiento: `ClaveGuardada::crear` rechaza crear una clave si ya existe con el mismo nombre (sin sobrescribirla), equivalente a `YaExiste` en macOS.
- [ ] Funcionamiento: `crear_identidad` es idempotente ante llamadas concurrentes y falla limpiamente sin tocar el chip si `device.sqlite` no está disponible.
- [ ] Seguridad: `Cubre: ARQ 9.8, SEC-08` — intento de navegación a origen externo y de apertura de nueva ventana rechazados en el backend de Tauri.
- [ ] Seguridad: `Cubre: ARQ 9.2, ARQ 9.6` — en build sin `test`/`debug_assertions`, `carpeta_de_datos()` ignora `ATMOSPHERE_DATOS`.

## Referencias

- ARQ 9.2 · ARQ 9.6 · ARQ 9.8 · D-57 · D-71 · D-72 · SEC-08 · SEC-21
- Pantallas (INTERFAZ.md): V-01, V-11, V-13
- Avisos (INTERFAZ.md, sección 6): A-10
- Depende de: HU-1.03

## Notas de desarrollo

- 2026-12-11: creada a partir del informe de revisión de seguridad y fiabilidad sobre el cierre de la fase 0 y el set A de la fase 1.
