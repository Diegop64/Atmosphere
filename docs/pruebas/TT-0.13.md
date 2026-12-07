# TT-0.13 — Pasada de coherencia de la documentación

**Estado:** hecha (2026-11-28, set I). Funciona. Todos los documentos declaran la arquitectura v0.11; `scripts/comprobar_referencias.py` no encuentra ningún identificador ni ninguna sección de la arquitectura citados que no existan; cada funcionalidad de la arquitectura tiene historia o consta como pendiente de la fase 6; y todo lo que los resultados de la fase 0 y las decisiones del set H cambiaban en el diseño está llevado a la arquitectura, a `DECISIONES.md`, a la interfaz, al esquema y a las historias.

**Equipo de la prueba:** ninguno para los documentos (scripts en el entorno de Claude y en el equipo del usuario). El esquema v1.2 se probó con `cargo test -p atmosphere-core` en Linux; en Windows, con `.\pruebas`.

## Cómo se comprobó

| Verificación de la historia | Resultado |
|---|---|
| Todos los documentos declaran la misma versión | **Sí.** Arquitectura v0.11 (índice y los 11 módulos), `DECISIONES.md`, `FASES-DESARROLLO.md`, `GUIA-CONCEPTOS.md` y `revisiones/SEGUIMIENTO.md` (los cinco del criterio de salida de la fase 0), y los que dependen de ella: `INTERFAZ.md` (v0.3), `MODELO-DATOS.md` (v1.2), `PROTOCOLO.md` (v1.1), `backlog/README.md` y los planes. El script lo comprueba en cada cabecera |
| Cada identificador citado (D, INV, H, S, SEC, ESC, DUD, RP, P, V, A, EA, EE, EQ, F, PA, HU, TT) existe | **Sí.** `python scripts/comprobar_referencias.py`: 736 identificadores definidos, 57 secciones de la arquitectura, **sin fallos**. Se comprobó que el script detecta lo que no existe (un archivo de prueba con una decisión, una historia, un elemento de pantalla y una sección de la arquitectura inventados da exactamente esos cuatro fallos) |
| Cada funcionalidad de la arquitectura tiene al menos una historia, o consta como pendiente de la fase 6 o 7 | **Sí.** Sin historia solo quedan 5.1 a 5.3 (nodo 24/7, fase 6, marcadas como pendientes) y 7.1, que es el resumen de 7.2 a 7.5 |
| (Plan del set I) Cada archivo de resultado tiene su "Qué cambia en el diseño" y, si no es "nada", el cambio está hecho | **Sí.** Se añadió el apartado a TT-0.05, TT-0.06 (Windows), TT-0.07 y TT-0.08, que no lo tenían. Tabla de abajo |

## Qué se llevó a dónde

**Resultados de la fase 0 que no estaban en la arquitectura:**

| Resultado | Dónde quedó |
|---|---|
| Sustitución atómica en Windows y limpieza de temporales (TT-0.03) | ARQ 6.4 |
| Pregunta abierta de TT-0.03: uno o dos renombrados | **`D-69`** (decidido por el usuario: dos, con el diario de intenciones), ARQ 6.4, HU-1.17, HU-1.43 |
| Vigilancia armada antes del escaneo; diario USN como atajo opcional; desbordamiento raro (TT-0.04) | ARQ 6.5, HU-1.12, HU-1.21 |
| Bloques de 4/16/64 KB, paquetes de 128 MB, zstd 3; hallazgos de arranque; Office guardado por el mismo programa (TT-0.05) | ARQ 6.1, 6.1.1, tabla de límites, HU-1.06, HU-1.43 |
| Clave de administración RSA en Windows; 12 ms por firma en el chip (TT-0.06) | Ya estaba (`D-60`, ARQ 9.2); "Qué cambia" escrito |
| CPace propio; identidades de CPace (TT-0.07) | Ya estaba (ARQ 9.2); "Qué cambia" escrito |
| Dos conexiones por pareja (TT-0.08) | Ya estaba (`D-61`); HU-2.14 |
| Mediciones de TT-0.11 | Tabla de límites, S-07 (ARQ 14), MODELO-DATOS 8 |
| Tabla de decisiones de ARQ 13, que se quedaba en D-60 | Completa hasta `D-70` |

**Lo decidido en el set H (TT-0.10, `PROTOCOLO.md` apartado 9):**

| Decisión | Arquitectura | Interfaz | Esquema v1.2 | Historias |
|---|---|---|---|---|
| `D-64` identidad fuera del saludo TLS | 7.6, 9.1, 9.2, 9.3 | — | — | HU-2.04, **HU-2.14** (nueva) |
| `D-65` carpetas por (anfitrión, `space_id`) y aceptarlas | 7.2, 9.1 | A-42, EE-17, V-01-E04, V-07 | `remote_spaces` y sus dependientes; nombre de la réplica | HU-3.01 |
| `D-66` perfiles y revisión de cambios | 9.4 | V-07-E16, V-07-E22, EE-19, A-46, vocabulario | `members.review_changes`; `approvals.reason = revision` | HU-3.01, HU-3.05, HU-4.01, HU-4.12 |
| `D-67` justificantes con la clave de operación | 9.2, 9.5 | — | `receipts` con los cuatro tipos | HU-3.15 |
| `D-68` registro que no cuadra: sincronizar y avisar | 7.2, 9.1, 9.5 | A-30, EE-18, PA-14 | `witness.log_id` | HU-3.17 (reescrita) |
| P-7 cambio de época solo con punto firmado | 7.2 | — | — | HU-3.16 |
| P-8 revocación firmada con la identidad; RP-24 anulación | 9.2 | A-23, V-08-E16 | `revocations` | HU-2.08, HU-2.09 |
| P-19 implicaciones de los permisos | 9.4 | V-07-E16 | `CHECK` en `members` | HU-4.01 |
| RP-25 modo seguro | 9.1, 9.2 | A-43, V-08-E18 | `admin_numero`, `admin_alg` | HU-2.07 |
| RP-37 reloj desajustado | 9.2, 9.3 | A-45, EQ-09 | — | HU-2.06 |
| Emparejamiento a medias ("no te reconoce") | 9.2 | A-44, EQ-08 | — | HU-2.04, HU-2.14 |
| P-2 huella del catálogo, P-3 prueba de extensión, punto de control con `seq = S` | 7.2, 9.5 | — | `space.catalog_lthash`, `meta.catalog_lthash` | HU-3.02 |
| P-9 resto del esquema | — | — | `notices`, `member_state.acked_at`, `next_notice_no` | — |

**Decidido en el set I por el usuario:** `D-69` (dos renombrados), `D-70` (espacio de los archivos y coste de gestión siempre a la vista: ARQ 6.1, INTERFAZ V-15-E03, V-02-E05, V-02-E16, V-13-E04, HU-1.10, HU-1.46), parámetros del almacén en `space.sqlite`, índice `entry_revs_seq`, medir en la fase 1 las pausas de varios segundos, versión común v0.11 y S-07.

## Esquema v1.2

Migración 2 de las tres bases (`docs/esquema/migraciones/`), descrita en MODELO-DATOS 3.5, 4.4 y 5. Las tablas que cambian de clave se rehacen (nueva, copiar, borrar, renombrar). `core/src/db/migrate.rs` desactiva las claves foráneas mientras migra y las comprueba todas (`PRAGMA foreign_key_check`) antes de confirmar; si alguna fila no cuadra, la migración se deshace entera (error nuevo `DbError::ForeignKeys`).

Tests nuevos (`core/tests/esquema_v2.rs`, 8) y actualizados (`core/tests/db.rs`, versión 2 y la consulta "qué cambió entre dos revisiones" con índice):

| Qué comprueba | Test |
|---|---|
| Una `device.sqlite` v1 con datos en todas las tablas que se rehacen pasa a la v2 sin perder filas, con el anfitrión rellenado, la dependencia entre propuestas, los justificantes con su tipo nuevo y las claves foráneas comprobadas y activadas | `una_device_v1_con_datos_migra_a_la_v2_sin_perder_nada` |
| `space.sqlite` y una réplica v1 migran con sus columnas nuevas vacías | `una_space_y_una_replica_v1_migran_a_la_v2` |
| Una migración que deja filas sin su referencia se deshace entera | `una_migracion_que_rompe_una_clave_foranea_se_deshace` |
| `D-65`: dos anfitriones con el mismo `space_id` son dos carpetas; lo que cuelga de una no se confunde con la otra | `d65_dos_anfitriones_pueden_usar_el_mismo_space_id` |
| P-19 y `D-66` | `p19_los_permisos_cumplen_sus_implicaciones` |
| P-8 y RP-24 | `p8_un_aviso_de_revocacion_es_unico_por_su_identificador` |
| Parámetros del almacén completos, coherentes e inmutables (SEC-31) | `los_parametros_del_almacen_no_cambian_despues_de_crearlo` |
| `D-66` y P-9: motivo `revision`, avisos numerados, justificantes | `d66_y_p9_revision_avisos_y_justificantes` |

En Linux, `cargo test -p atmosphere-core -p atmosphere-platform` y `clippy -D warnings`: todo bien.

## Limitaciones encontradas

- El script comprueba que lo citado existe, no que lo que dice cada documento sea correcto. La revisión de contenido es la de los agentes (abajo, en "Pendiente").
- Las revisiones originales (`REVISION-SEGURIDAD.md`, `REVISION-ESCALABILIDAD-Y-DUDAS.md`) se dejan como están: son el registro de lo que se encontró; su estado actual está en `SEGUIMIENTO.md` y al final de `REVISION-PROTOCOLO.md`.
- El código de la app aún usa `parametros.txt` para el almacén y el esquema 1 en `net`: se cambia en la fase 1 (set C) y en la fase 2 (HU-2.14).

## Qué cambia en el diseño

Todo lo de las tablas de arriba. Además: historia nueva **HU-2.14** (conectar sin revelar quién es el equipo, `D-64`), sacada de HU-2.04 y HU-2.06 porque rehacer `net/src/tls.rs` no cabía en una historia pequeña; el backlog pasa a 124 historias. Plan de la fase 1 en `docs/backlog/planes/FASE-1.md` (21 sets, 95 puntos).

## Pendiente

- Análisis completo de la fase 0 y de todas las fases con varios revisores independientes (pedido por el usuario el 2026-11-28), con sus conclusiones para decidir.
