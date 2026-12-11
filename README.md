# Atmosphere

Nube personal con versionado para la red local de casa. Cada carpeta compartida vive en un solo equipo; los demás la exploran, descargan bajo demanda y proponen cambios. Todo queda versionado.

Aún no hay aplicación que usar: se están probando las piezas de las que depende (fase 0).

<!-- estado:inicio -->
<!-- Este bloque lo escribe docs/backlog/tablero.py: no lo edites a mano. -->

## Estado del proyecto

**Avance global: 13 %** · `████░░░░░░░░░░░░░░░░░░░░░░░░░░` · 31 de 236 puntos · 16 de 125 historias · actualizado el 2026-12-11

```mermaid
flowchart LR
    F0["✅ Fase 0<br/>Cimientos<br/>100 %"]:::hecho
    F1["🔄 Fase 1<br/>Motor local (Windows)<br/>5 %"]:::curso
    F2["⏳ Fase 2<br/>Identidad y enlace<br/>0 %"]:::pend
    F3["⏳ Fase 3<br/>Lectura remota<br/>0 %"]:::pend
    F4["⏳ Fase 4<br/>Escritura remota<br/>0 %"]:::pend
    F5["⏳ Fase 5<br/>Endurecimiento<br/>0 %"]:::pend
    F6["⏳ Fase 6<br/>Nodo 24/7<br/>sin desglosar"]:::pend
    F7["⏳ Fase 7<br/>iPhone<br/>sin desglosar"]:::pend
    F0 --> F1 --> F2 --> F3 --> F4 --> F5 --> F6 --> F7
    subgraph S1["Fase 1 · sets"]
        direction TB
        S1A["✅ A · La ventana y el equipo"]:::hecho
        S1A2["⏳ A2 · Endurecimiento del arranque, claves y procesos"]:::pend
        S1B["⏳ B · Crear y explorar una carpeta compartida"]:::pend
        S1C["⏳ C · Indexar y ver los detalles"]:::pend
        S1D["⏳ D · Análisis al compartir y reglas"]:::pend
        S1E["⏳ E · Versionar lo que cambia en disco"]:::pend
        S1F["⏳ F · Historial y diferencias"]:::pend
        S1G["⏳ G · Restaurar y lo que ocupa el historial"]:::pend
        S1H["⏳ H · Cambios hechos fuera de la app"]:::pend
        S1I["⏳ I · Registro de actividad"]:::pend
        S1J["⏳ J · Renombrar y mover"]:::pend
        S1K["⏳ K · Papelera"]:::pend
        S1L["⏳ L · Coherencia y cierres inesperados"]:::pend
        S1M["⏳ M · Añadir archivos y fotos"]:::pend
        S1N["⏳ N · Viaje en el tiempo"]:::pend
        S1O["⏳ O · Lo que no se conserva, protegidos y dejar de compartir"]:::pend
        S1P["⏳ P · Freno y disco desconectado"]:::pend
        S1Q["⏳ Q · Avalancha y abrir archivos"]:::pend
        S1R["⏳ R · Barra de estado, avisos y búsqueda"]:::pend
        S1S["⏳ S · Deshacer y segundo plano"]:::pend
        S1T["⏳ T · Inactividad y ayuda"]:::pend
        S1U["⏳ U · Teclado y accesibilidad"]:::pend
    end
    F1 -.- S1
    classDef hecho fill:#2da44e,stroke:#1a7f37,color:#fff
    classDef curso fill:#d4a72c,stroke:#9a6700,color:#000
    classDef pend fill:#eaeef2,stroke:#8c959f,color:#57606a
```

| Fase | Estado | Avance | Historias |
|---|---|---|---|
| **0** · Cimientos | ✅ hecho | `███████████████` 100 % | 13 / 13 |
| **1** · Motor local (Windows) | 🔄 en curso | `█░░░░░░░░░░░░░░` 5 % | 3 / 54 |
| **2** · Identidad y enlace | ⏳ pendiente | `░░░░░░░░░░░░░░░` 0 % | 0 / 14 |
| **3** · Lectura remota | ⏳ pendiente | `░░░░░░░░░░░░░░░` 0 % | 0 / 18 |
| **4** · Escritura remota | ⏳ pendiente | `░░░░░░░░░░░░░░░` 0 % | 0 / 15 |
| **5** · Endurecimiento | ⏳ pendiente | `░░░░░░░░░░░░░░░` 0 % | 0 / 11 |
| **6** · Nodo 24/7 | ⏳ sin desglosar | | |
| **7** · iPhone | ⏳ sin desglosar | | |

**Fase 1 · Motor local (Windows), por sets** (un set = una sesión de trabajo; plan en [docs/backlog/planes/FASE-1.md](docs/backlog/planes/FASE-1.md))

| Set | Estado | Tareas | Necesita |
|---|---|---|---|
| **A** · La ventana y el equipo | ✅ hecho |  | — |
| **A2** · Endurecimiento del arranque, claves y procesos | ⏳ pendiente |  | El PC con Windows y BitLocker/TPM para comprobar la apertura de configuración e identidad |
| **B** · Crear y explorar una carpeta compartida | ⏳ pendiente |  | Un disco NTFS con una carpeta de prueba |
| **C** · Indexar y ver los detalles | ⏳ pendiente |  | Opcional: una carpeta grande real (10-20 GB) para la indexación |
| **D** · Análisis al compartir y reglas | ⏳ pendiente |  | Microsoft Defender activo (TT-0.09) |
| **E** · Versionar lo que cambia en disco | ⏳ pendiente |  | Programas reales para editar (Bloc de notas, un editor de código, Word si hay) |
| **F** · Historial y diferencias | ⏳ pendiente |  | Documentos de Office guardados por Office de verdad, si los hay |
| **G** · Restaurar y lo que ocupa el historial | ⏳ pendiente |  | Un archivo abierto en Word (o en un programa que no permita borrarlo) |
| **H** · Cambios hechos fuera de la app | ⏳ pendiente |  | Un programa que guarde cada pocos segundos (o el generador de las baterías) |
| **I** · Registro de actividad | ⏳ pendiente |  | Nada |
| **J** · Renombrar y mover | ⏳ pendiente |  | Nada |
| **K** · Papelera | ⏳ pendiente |  | Nada |
| **L** · Coherencia y cierres inesperados | ⏳ pendiente |  | Tiempo de máquina: la prueba de apagado y la de coherencia son largas |
| **M** · Añadir archivos y fotos | ⏳ pendiente |  | Fotos de prueba |
| **N** · Viaje en el tiempo | ⏳ pendiente |  | Nada |
| **O** · Lo que no se conserva, protegidos y dejar de compartir | ⏳ pendiente |  | Nada |
| **P** · Freno y disco desconectado | ⏳ pendiente |  | Un disco externo para desconectar |
| **Q** · Avalancha y abrir archivos | ⏳ pendiente |  | Tiempo de máquina y unos 2 GB libres |
| **R** · Barra de estado, avisos y búsqueda | ⏳ pendiente |  | Nada |
| **S** · Deshacer y segundo plano | ⏳ pendiente |  | Nada |
| **T** · Inactividad y ayuda | ⏳ pendiente |  | Nada |
| **U** · Teclado y accesibilidad | ⏳ pendiente |  | El Narrador de Windows |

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
