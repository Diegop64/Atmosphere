# Atmosphere

Nube personal con versionado para la red local de casa. Cada carpeta compartida vive en un solo equipo; los demás la exploran, descargan bajo demanda y proponen cambios. Todo queda versionado.

**Estado:** fase 0 (cimientos). Aún no hay aplicación que usar.

## Documentación

Empieza por [docs/ARQUITECTURA.md](docs/ARQUITECTURA.md) (índice) y [docs/GUIA-CONCEPTOS.md](docs/GUIA-CONCEPTOS.md) (las ideas, con ejemplos). El trabajo está en [docs/backlog](docs/backlog/README.md), con su [tablero de avance](docs/backlog/TABLERO.md).

## Desarrollo

Hace falta [Rust](https://rustup.rs) (la versión exacta se instala sola, la fija `rust-toolchain.toml`) y, en Windows, las herramientas de compilación de Visual Studio con "Desarrollo para el escritorio con C++".

```
cargo test --workspace                                  # compila y pasa los tests
cargo fmt --all --check                                 # formato
cargo clippy --workspace --all-targets -- -D warnings   # linter
cargo deny check                                        # política de dependencias
cargo audit --deny warnings                             # vulnerabilidades conocidas
```

Probar la ventana y el análisis con Defender (set B de la fase 0, solo en Windows):

```
cargo run -p atmosphere-app                                          # ventana mínima de Tauri
cargo run -p atmosphere-platform --example defender -- estado        # estado de Defender
cargo run -p atmosphere-platform --example defender -- analizar <carpeta>
```

Las dos últimas comprobaciones de la lista anterior se instalan una vez con `cargo install cargo-deny cargo-audit --locked`. La integración continua ejecuta las cinco en cada subida.

## Estructura

| Carpeta | Contenido |
|---|---|
| `core/` | Núcleo: bases de datos, catálogo, almacén de versiones y cola de operaciones |
| `sync/` | Sincronización entre equipos |
| `net/` | Identidad, emparejamiento, transporte y descubrimiento |
| `platform/` | Lo específico de cada sistema operativo |
| `app/` | Interfaz (Tauri 2; la ventana está en `app/ui/`) |
| `daemon/` | Ejecución sin interfaz |
| `docs/` | Arquitectura, decisiones, modelo de datos, interfaz y backlog |
