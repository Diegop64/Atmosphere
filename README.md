# Atmosphere

Nube personal con versionado para la red local de casa. Cada carpeta compartida vive en un solo equipo; los demás la exploran, descargan bajo demanda y proponen cambios. Todo queda versionado.

Aún no hay aplicación que usar: se están probando las piezas de las que depende (fase 0).

<!-- estado:inicio -->
<!-- Este bloque lo escribe docs/backlog/tablero.py: no lo edites a mano. -->

## Estado del proyecto

**Avance global: 5 %** · `██░░░░░░░░░░░░░░░░░░░░░░░░░░░░` · 11 de 232 puntos · 6 de 123 historias · actualizado el 2026-11-18

```mermaid
flowchart LR
    F0["🔄 Fase 0<br/>Cimientos<br/>42 %"]:::curso
    F1["⏳ Fase 1<br/>Motor local (Windows)<br/>0 %"]:::pend
    F2["⏳ Fase 2<br/>Identidad y enlace<br/>0 %"]:::pend
    F3["⏳ Fase 3<br/>Lectura remota<br/>0 %"]:::pend
    F4["⏳ Fase 4<br/>Escritura remota<br/>0 %"]:::pend
    F5["⏳ Fase 5<br/>Endurecimiento<br/>0 %"]:::pend
    F6["⏳ Fase 6<br/>Nodo 24/7<br/>sin desglosar"]:::pend
    F7["⏳ Fase 7<br/>iPhone<br/>sin desglosar"]:::pend
    F0 --> F1 --> F2 --> F3 --> F4 --> F5 --> F6 --> F7
    subgraph S0["Fase 0 · sets"]
        direction TB
        S0A["✅ A · La base del repositorio"]:::hecho
        S0B["✅ B · Ventana y antivirus"]:::hecho
        S0C["✅ C · El disco en Windows"]:::hecho
        S0D["✅ D · El almacén de versiones"]:::hecho
        S0E["✅ E · Claves y presencia"]:::hecho
        S0F["⏳ F · Emparejar y conectar"]:::pend
        S0G["⏳ G · Mac e iPhone"]:::pend
        S0H["⏳ H · La especificación del protocolo"]:::pend
        S0I["⏳ I · Mediciones y cierre"]:::pend
    end
    F0 -.- S0
    classDef hecho fill:#2da44e,stroke:#1a7f37,color:#fff
    classDef curso fill:#d4a72c,stroke:#9a6700,color:#000
    classDef pend fill:#eaeef2,stroke:#8c959f,color:#57606a
```

| Fase | Estado | Avance | Historias |
|---|---|---|---|
| **0** · Cimientos | 🔄 en curso | `██████░░░░░░░░░` 42 % | 6 / 13 |
| **1** · Motor local (Windows) | ⏳ pendiente | `░░░░░░░░░░░░░░░` 0 % | 0 / 53 |
| **2** · Identidad y enlace | ⏳ pendiente | `░░░░░░░░░░░░░░░` 0 % | 0 / 13 |
| **3** · Lectura remota | ⏳ pendiente | `░░░░░░░░░░░░░░░` 0 % | 0 / 18 |
| **4** · Escritura remota | ⏳ pendiente | `░░░░░░░░░░░░░░░` 0 % | 0 / 15 |
| **5** · Endurecimiento | ⏳ pendiente | `░░░░░░░░░░░░░░░` 0 % | 0 / 11 |
| **6** · Nodo 24/7 | ⏳ sin desglosar | | |
| **7** · iPhone | ⏳ sin desglosar | | |

**Fase 0 · Cimientos, por sets** (un set = una sesión de trabajo; plan en [docs/backlog/planes/FASE-0.md](docs/backlog/planes/FASE-0.md))

| Set | Estado | Tareas | Necesita |
|---|---|---|---|
| **A** · La base del repositorio | ✅ hecho | [TT-0.01](docs/backlog/historias/F0/TT-0.01.md), [TT-0.12](docs/backlog/historias/F0/TT-0.12.md) | — |
| **B** · Ventana y antivirus | ✅ hecho | [TT-0.02](docs/backlog/historias/F0/TT-0.02.md), [TT-0.09](docs/backlog/historias/F0/TT-0.09.md) | — |
| **C** · El disco en Windows | ✅ hecho | [TT-0.03](docs/backlog/historias/F0/TT-0.03.md), [TT-0.04](docs/backlog/historias/F0/TT-0.04.md) | — |
| **D** · El almacén de versiones | ✅ hecho | [TT-0.05](docs/backlog/historias/F0/TT-0.05.md) | — |
| **E** · Claves y presencia | ✅ hecho | [TT-0.06](docs/backlog/historias/F0/TT-0.06.md) | — |
| **F** · Emparejar y conectar | ⏳ pendiente | [TT-0.07](docs/backlog/historias/F0/TT-0.07.md), [TT-0.08](docs/backlog/historias/F0/TT-0.08.md) | Para la medición de velocidad, un segundo equipo en la red, por cable y por Wi-Fi |
| **G** · Mac e iPhone | ⏳ pendiente | [TT-0.02](docs/backlog/historias/F0/TT-0.02.md), [TT-0.06](docs/backlog/historias/F0/TT-0.06.md), [TT-0.07](docs/backlog/historias/F0/TT-0.07.md) | Un Mac con Xcode y un iPhone |
| **H** · La especificación del protocolo | ⏳ pendiente | [TT-0.10](docs/backlog/historias/F0/TT-0.10.md) | Nada de hardware. Los sets E y F terminados |
| **I** · Mediciones y cierre | ⏳ pendiente | [TT-0.11](docs/backlog/historias/F0/TT-0.11.md), [TT-0.13](docs/backlog/historias/F0/TT-0.13.md) | Todos los sets anteriores terminados |

Detalle de todas las historias: [tablero de avance](docs/backlog/TABLERO.md) (o `docs/backlog/tablero.html` en el navegador).

<!-- estado:fin -->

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
