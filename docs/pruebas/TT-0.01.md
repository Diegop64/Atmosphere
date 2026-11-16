# TT-0.01 — Repositorio, integración continua y auditoría de dependencias

**Estado:** funciona en local. **Falta ver la integración continua en verde en GitHub**, que solo se puede comprobar al subir los cambios.

**Equipo de la prueba:** entorno Linux de la sesión, Rust 1.97.0. No se ha ejecutado en Windows.

## Qué se ha hecho

- Espacio de trabajo de Rust con los seis módulos de ARQ 11: `core`, `sync`, `net`, `platform`, `app`, `daemon`. Solo `core` tiene código; los demás son marcadores con su descripción.
- Versión de Rust fijada en `rust-toolchain.toml` (1.97.0), para que todos los equipos y la integración continua compilen igual.
- Reglas comunes en `Cargo.toml`: código `unsafe` prohibido salvo permiso expreso, y avisos de Clippy tratados como errores.
- `deny.toml`: solo dependencias del registro oficial, solo licencias de una lista corta, y fallo ante cualquier vulnerabilidad conocida o paquete retirado.
- `.github/workflows/ci.yml`: en cada subida, formato, linter y tests en Windows; y `cargo audit` y `cargo deny` en Linux.

## Cómo ejecutarlo

```
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo deny check          (instalar antes con: cargo install cargo-deny --locked)
cargo audit --deny warnings   (instalar antes con: cargo install cargo-audit --locked)
```

## Resultados

| Comprobación | Resultado |
|---|---|
| `cargo build` | Sin errores ni avisos |
| `cargo fmt --check` | Correcto |
| `cargo clippy -D warnings` | Correcto |
| `cargo test` | 14 tests, todos pasan |
| `cargo deny check` | advisories ok, bans ok, licenses ok, sources ok |
| `cargo audit --deny warnings` | Sin vulnerabilidades (40 dependencias) |

**La auditoría encontró un problema real nada más empezar.** La primera versión de `rusqlite` que se instaló (0.40.2) incluía un SQLite con una vulnerabilidad conocida (RUSTSEC-2026-0459): con una base de datos y su archivo `-wal` manipulados, las consultas pueden devolver restos de memoria del proceso. Atmosphere abre bases que están en discos que pueden venir de otro equipo (ARQ 9.2, readopción), así que le afecta de lleno. Se ha subido a `rusqlite` 0.43.0, que ya incluye el SQLite corregido. Con la versión antigua, tanto `cargo audit` como `cargo deny` fallan; con la nueva, pasan. Es la prueba de que la auditoría hace su trabajo.

## Limitaciones encontradas

- **No se ha probado en Windows.** `rusqlite` compila SQLite desde su código en C, así que en Windows necesita las herramientas de compilación de Visual Studio.
- **La integración continua no se ha ejecutado**: hay que subir los cambios a GitHub para verla.
- Las acciones de GitHub están referenciadas por versión (`@v4`, `@v2`), no por huella exacta. La revisión de seguridad (SEC-29) recomienda fijarlas por huella; queda pendiente.

## Qué cambia en el diseño

Nada.

## Pendiente (para dar la tarea por hecha)

1. Ejecutar los cinco comandos de arriba en el PC de Windows.
2. Subir los cambios y comprobar que los dos trabajos de la integración continua terminan en verde.
3. Introducir un fallo a propósito en un test, subirlo y comprobar que se pone en rojo. Deshacerlo.
4. Fijar las acciones de GitHub por huella.
