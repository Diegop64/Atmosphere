# TT-0.02 — Ventana Tauri 2 que habla con el núcleo

**Estado:** funciona en Windows (2026-11-16), en Linux y en macOS (Mac M1, 2026-11-28, set G): la ventana muestra los datos del núcleo y cambia al cambiar el dato en Rust. **Hecha.** La parte de iPhone pasa a la fase 7 (`D-62`).

**Equipo de la prueba:** entorno Linux de la sesión (Ubuntu 24.04, WebKitGTK 2.52, pantalla virtual), Rust 1.97.0, Tauri 2.12.5. En Windows: PC de sobremesa con placa Gigabyte B650 EAGLE AX, Windows 11 Pro N (10.0.26200), WebView2 157.0.4341.46.

## Qué se ha hecho

- `app/` deja de ser un marcador: es una app de Tauri 2 con un ejecutable, `atmosphere`.
- `app/src/lib.rs` define el comando `cmd_info_nucleo`. Crea en memoria las tres bases (`space`, `device`, `replica`) con las migraciones de `atmosphere-core`, lee su versión de esquema y la devuelve junto con la versión de SQLite y los milisegundos desde que arrancó el proceso. Es una ida y vuelta real al núcleo, no un texto fijo.
- `app/ui/` es la ventana: HTML, CSS y JavaScript sin herramientas de compilación (no hace falta Node para esta prueba). Llama al comando y pinta una tabla.
- Seguridad de partida: CSP estricta (solo recursos propios, sin scripts en línea), ningún plugin de Tauri, y la ventana solo puede llamar a los comandos propios (`capabilities/default.json` vacío).
- `run()` está en la biblioteca y `main.rs` solo la llama: es la forma que pide Tauri para compilar luego para iPhone (set G).
- Un test (`el_nucleo_devuelve_las_tres_versiones_de_esquema`) comprueba el comando sin abrir ventana; corre en la integración continua.
- Icono provisional propio en `app/icons/` (en Windows es obligatorio para compilar).

## Cómo ejecutarlo (en el PC de Windows)

```
cargo run -p atmosphere-app                   # versión de depuración, con consola
cargo build -p atmosphere-app --release       # ejecutable final: target\release\atmosphere.exe
```

Windows 10 y 11 traen WebView2; si faltara, la app no abre ventana y el error lo dice.

**Verificación del set B:**

1. Arrancar la app: la ventana muestra versión de la app, SQLite, "versión 1" para las tres bases y el tiempo hasta la respuesta.
2. **Cambiar el dato en Rust:** en `app/src/lib.rs`, en `info_nucleo`, cambiar `version_app: env!("CARGO_PKG_VERSION")` por `version_app: "prueba"`, recompilar y comprobar que la ventana muestra "prueba". Deshacerlo.
3. **Tamaño del ejecutable:** el de `target\release\atmosphere.exe`.
4. **Tiempo de arranque:** el valor "Desde el arranque hasta esta respuesta" con la versión `--release`, cinco veces, en frío (primera tras reiniciar) y en caliente.

## Resultados

| Medida | Linux (sesión) | Windows |
|---|---|---|
| Compila sin avisos (`clippy -D warnings`) | Sí | Sí |
| La ventana muestra el dato del núcleo | Sí (captura comprobada) | Sí: versión de la app, SQLite 3.54.1 y versión 1 en las tres bases |
| Cambiar el dato en Rust cambia la ventana | — | Sí: con `version_app: "prueba"` la ventana muestra "prueba" |
| Tamaño del ejecutable `--release` | — | 10,02 MB |
| Arranque hasta la primera respuesta | 956 ms (depuración, pantalla virtual sin aceleración: no es representativo) | **Versión `--release`, cinco aperturas seguidas: 280, 320, 320, 220 y 260 ms (media 280 ms).** Depuración (`cargo run`): 286 ms. El arranque en frío (primera tras reiniciar) no se ha medido. |
| Dependencias que añade Tauri para Windows | 270 paquetes en el árbol de `atmosphere-app` | — |

## Limitaciones encontradas

- **Tauri trae licencias nuevas.** Para que `cargo deny` pase se han añadido a la lista permitida, como decisión consciente: `BSD-3-Clause` (brotli), `MPL-2.0` (cssparser, selectors, option-ext) y `Apache-2.0 WITH LLVM-exception` (target-lexicon). MPL-2.0 obliga a publicar solo los cambios que se hagan *a esos archivos*; usarlos sin modificar no impone nada al resto del programa.
- **Dos avisos de seguridad que solo afectan a Linux.** Tauri usa gtk-rs 0.18 en Linux, que arrastra `proc-macro-error` (sin mantenimiento, RUSTSEC-2024-0370) y `glib` 0.18 (uso inseguro en `VariantStrIter`, RUSTSEC-2024-0429). Comprobado con `cargo tree --target` que **no se compilan** para Windows, macOS ni iPhone, que son las plataformas de D-10. Se ignoran con su motivo en `deny.toml` y `.cargo/audit.toml`; hay que revisarlo al subir de Tauri.
- **Ya existe Tauri 3 en alfa** (3.0.0-alpha.6, noviembre de 2026). D-10 dice Tauri 2 y se mantiene: una alfa no sirve de base. Conviene vigilarla; si sale estable antes de la fase 7 (iPhone), puede merecer la pena saltar antes de tener mucha interfaz escrita.
- Compilar la app por primera vez tarda unos 3–4 minutos; la caché de la integración continua lo amortigua.
- El empaquetado (instalador) está desactivado (`bundle.active: false`). No hace falta hasta tener algo que distribuir.

- El ejecutable `--release` ocupa 10 MB sin ninguna optimización de tamaño. Se puede reducir (`opt-level = "s"`, `lto`, `strip`) cuando haya que distribuirlo; ahora no hace falta.

## Qué cambia en el diseño

Nada en la arquitectura. Cambia la política de dependencias (licencias y dos avisos ignorados), explicada arriba y en `deny.toml`.

## macOS (set G, 2026-11-28)

**Equipo:** MacBook Air con chip M1, macOS 14.6.1 (Sonoma), Xcode 16.2, Rust 1.97.0, Tauri 2.12.5 (WebKit del sistema).

**Sin cambios en el código:** la misma app de `app/` compila y funciona en macOS tal cual.

**Cómo ejecutarlo (en el Mac):**

```
cargo run -p atmosphere-app                   # versión de depuración
cargo build -p atmosphere-app --release       # ejecutable final: target/release/atmosphere
./target/release/atmosphere
```

| Medida | macOS (Mac M1) |
|---|---|
| Compila sin avisos (`clippy -D warnings`) | Sí |
| Test `el_nucleo_devuelve_las_tres_versiones_de_esquema` | Correcto |
| La ventana muestra el dato del núcleo | Sí: versión de la app, SQLite y versión 1 en las tres bases |
| Cambiar el dato en Rust cambia la ventana | Sí: con `version_app: "prueba"` la ventana muestra "prueba" |
| Tamaño del ejecutable `--release` | 12 MB (Windows: 10 MB), también sin optimizar el tamaño |
| Arranque hasta la primera respuesta (`--release`) | **Primera apertura tras compilar: 1133 ms. Siguientes: 282, 286 y 292 ms (media 287 ms)**, lo mismo que en Windows (280 ms) |

- **La primera apertura tarda más** (1,1 s) porque es la primera vez que se ejecuta ese ejecutable recién compilado: macOS lo revisa antes de abrirlo y carga desde el disco el motor web (WebKit). La comparación justa con Windows son las siguientes. El arranque en frío tras reiniciar no se ha medido.
- **Basta con las herramientas de línea de órdenes de Apple.** Para la app de escritorio, Tauri no necesita Xcode completo (lo dice su guía de requisitos); Xcode solo hace falta para el iPhone (fase 7). En el Mac de pruebas había que seleccionar Xcode con `xcode-select -s` porque estaban activas las herramientas de línea de órdenes.
- Tras subir `url` (2.5.9) y `cookie` (0.18.3) por dos avisos de seguridad nuevos que llegan por Tauri (ver abajo), la app compila y arranca igual en el Mac.

**Dos avisos de seguridad nuevos en paquetes de Tauri (set G, 2026-11-28).** Se publicaron después del set F y hacían fallar `cargo deny` y `cargo audit` sin que el código cambiara: `url` 2.5.8 (RUSTSEC-2026-0592: una dirección con miles de prefijos `blob:` agota la pila y cierra el programa) y `cookie` 0.18.2 (RUSTSEC-2026-0594: cookies cifradas en procesos que se duplican con `fork`). Los dos llegan solo a través de Tauri (`cargo tree -i`), no los usan core, net ni platform, y en la práctica no afectan a Atmosphere (la ventana solo carga páginas propias; no hay cookies ni `fork`). **Decidido por el usuario: subir a las versiones corregidas** (`url` 2.5.9, `cookie` 0.18.3 y `form_urlencoded` 1.2.3, que sube con `url`): solo cambia `Cargo.lock`, sin paquetes nuevos. De paso, dos excepciones de `deny.toml` (glib, RUSTSEC-2024-0429, y chrono, RUSTSEC-2026-0543) se quitan porque `cargo deny` ya no las detecta; siguen en `.cargo/audit.toml`, porque `cargo audit` revisa `Cargo.lock` entero sin mirar el sistema de destino.

**Qué cambia en el diseño (macOS):** nada.

## Pendiente

- Opcional: el arranque en frío (primera apertura tras reiniciar el equipo), en Windows y en macOS.
- iPhone: fase 7 (`D-62`).
