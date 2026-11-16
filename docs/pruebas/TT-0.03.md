# TT-0.03 — Prueba de concepto: sustituir un archivo de forma atómica en Windows

**Estado:** funciona con limitaciones (las de abajo). Hecha (2026-11-16). Comprobado en Linux y en Windows (2026-11-16), también con Word.

**Equipo de la prueba:** PC con Windows del equipo, disco `F:` (NTFS), Rust 1.97.0. Antes, entorno Linux de la sesión (ext4).

## Qué se probó y cómo ejecutarlo

Código en `platform/src/sustitucion.rs`; programa de prueba en `platform/examples/sustituir.rs`.

**Llamadas del sistema y opciones** (las hace `std::fs::rename` de Rust 1.97 en Windows 10 1607 o posterior):

1. Temporal en **la misma carpeta** que el destino, con "crear solo si no existe" (`CREATE_NEW`). Nombre: `.<nombre>.atm-sust-<proceso>-<n>.tmp`, que el reconciliador ya excluye por acabar en `.tmp`.
2. Escritura completa y `File::sync_all` → `FlushFileBuffers`.
3. `CreateFileW` del **temporal** con acceso `DELETE` y `FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS`.
4. `SetFileInformationByHandle(FileRenameInfoEx)` con `FILE_RENAME_FLAG_REPLACE_IF_EXISTS | FILE_RENAME_FLAG_POSIX_SEMANTICS`. Si el sistema de archivos no admite esa clase, repite con `FileRenameInfo` y `ReplaceIfExists`.
5. Si falla: se borra el temporal y se clasifica el error. "Acceso denegado" (5) es ambiguo en Windows, así que se distingue así: si el destino es de solo lectura → `SoloLectura`; si abrir el destino pidiendo `DELETE` y compartiéndolo todo falla con violación de uso compartido → `EnUso`. Los códigos 32, 33 y 1224 son siempre `EnUso`.

Con la semántica POSIX, un programa que tiene el archivo abierto **permitiendo borrar** (visores, el Explorador, antivirus) no impide sustituirlo: sigue viendo el contenido antiguo. Solo bloquean los que lo abren **sin** permitir borrar, como Word.

**Tests automáticos** (`cargo test -p atmosphere-platform`):

| Qué comprueba | Test | Dónde corre |
|---|---|---|
| Sustituye y no deja temporales | `sustituye_y_no_deja_temporales` | todos |
| Mil sustituciones seguidas dejan la última versión | `mil_sustituciones_seguidas_dejan_la_ultima` | todos |
| Carpeta inexistente → error claro | `sin_carpeta_da_un_error_claro` | todos |
| Las versiones de prueba se reconocen y un trozo no | `las_versiones_se_reconocen_y_un_trozo_no` | todos |
| Clasificación de los códigos de Windows | `clasifica_los_codigos_de_windows` | todos |
| Matar el proceso a mitad, 40 veces: siempre una versión completa | `matar_a_mitad_deja_siempre_una_version_completa` | todos |
| Un archivo abierto como lo abre Word (solo compartir lectura) no se sustituye, da `EnUso` y queda intacto | `un_archivo_abierto_sin_permitir_borrar_no_se_sustituye` | **solo Windows** |
| Un lector que permite borrar no impide sustituir y sigue viendo lo antiguo | `un_lector_que_permite_borrar_no_impide_sustituir` | **solo Windows** |

El test de muerte se ha comprobado a sí mismo: cambiando la sustitución por una escritura directa (`fs::write`), falla en 4 de 40 muertes (archivo vacío o a medias).

**Batería larga** (`platform/tests/fase0_set_c.rs`, marcada `#[ignore]`): `tt003_mil_sustituciones_de_64_kb` y `tt003_muerte_a_mitad_500_veces_de_4_mb`, con las cifras del plan. Se lanza con `cargo test --release -p atmosphere-platform --test fase0_set_c -- --ignored --nocapture --test-threads=1`. En Linux: media 0,6 ms; 500 muertes, 0 a medias.

**Todo seguido en Windows:** `.\scripts\pruebas-set-c.ps1` (ver `TT-0.04.md`).

**Programa de prueba:**

```
cargo run --release -p atmosphere-platform --example sustituir -- mil <archivo> [--kb 64]
cargo run --release -p atmosphere-platform --example sustituir -- abierto <archivo.docx>
cargo run --release -p atmosphere-platform --example sustituir -- muerte <archivo> [--veces 500] [--kb 4096]
```

`mil` y `muerte` sobrescriben el archivo: usad uno de prueba. `abierto` lo sustituye por su mismo contenido, así que no lo cambia aunque lo consiga.

## Resultados (Linux)

| Prueba | Resultado |
|---|---|
| `mil`, 64 KB | 1000 de 1000; media 0,91 ms; la más lenta 3,9 ms; 0 temporales |
| `mil`, 4 MB | 1000 de 1000; media 6,6 ms; la más lenta 29 ms; 0 temporales |
| `muerte`, 500 veces, 4 MB | 500 de 500 completas, 0 vacías o a medias; en 481 el hijo llegó a sustituir; quedaron 279 temporales (el hijo murió antes de renombrar); 26 s |
| `abierto` | En Linux nada bloquea: sustituye y el archivo queda igual. No aplica. |

## Resultados (Windows, 2026-11-16)

| Prueba | Resultado |
|---|---|
| `cargo test` (incluye los dos tests solo de Windows: archivo abierto como Word y lector que permite borrar) | Todos pasan |
| `tt003_mil_sustituciones_de_64_kb` | 1000 de 1000; media **2,9 ms**; la más lenta **216 ms**; 0 temporales |
| `tt003_muerte_a_mitad_500_veces_de_4_mb` | **500 de 500 completas, 0 vacías o a medias**; en 403 el hijo llegó a sustituir; quedaron 482 temporales; 61 s |
| Word de verdad (`sustituir -- abierto` con un `.docx` abierto) | **Error [EN USO], código 32** (`ERROR_SHARING_VIOLATION`); el archivo sigue intacto; 0 temporales |

La sustitución tarda unas tres veces más que en Linux y tiene picos de 200 ms; lo más probable es el antivirus revisando cada archivo nuevo (sin confirmar). Para la cola de operaciones (6.4.1, objetivo de menos de 50 ms por operación en la fase corta) importa: el temporal debe escribirse **antes** y fuera de la fase corta, como ya dice el diseño.

En Windows quedan muchos más temporales tras una muerte (482 de 500 frente a 279 en Linux): escribir 4 MB tarda más, así que la muerte cae más a menudo durante la escritura. Confirma que hay que limpiarlos al arrancar.

## Limitaciones encontradas

- **Corte de luz:** matar el proceso no es lo mismo que un apagado. Tras un apagado puede perderse el último renombrado si el diario de NTFS no llegó al disco: el archivo quedaría con el contenido **antiguo** completo, no a medias. No se puede probar sin cortar la luz; lo cubre el diario de intenciones (6.4, paso 5).
- **Temporales huérfanos:** si el proceso muere entre escribir el temporal y renombrarlo, el temporal queda en la carpeta del usuario. En la prueba de 500 muertes quedaron 279.
- "Acceso denegado" no siempre significa "en uso"; la prueba con `DELETE` lo resuelve en los casos conocidos, pero un archivo sin permisos para el usuario seguirá saliendo como `Otro`.
- La prueba no comprueba la identidad del destino antes de sustituir (DUD-38, SEC-07): es de la fase 1.

## Qué cambia en el diseño

- **6.4, paso 4:** queda fijado el mecanismo (temporal en el mismo volumen + `FileRenameInfoEx` con semántica POSIX) y el error "bloqueado por archivo en uso" (H-14) se detecta con la regla del punto 5 de arriba.
- **6.1 / 6.4:** el temporal tiene que estar en el **mismo volumen** que la carpeta compartida; si `staging\` pudiera estar en otro, el último paso no sería atómico. Conviene que el diseño lo diga expresamente.
- **Arranque:** hay que borrar los temporales `*.atm-sust-*.tmp` que queden en la carpeta compartida.
- **Pregunta abierta (no resuelta aquí):** 6.4 "Comprobar el disco antes de sustituir", punto 3, aparta el archivo actual con un renombrado y **después** coloca el nuevo. Si el proceso muere entre los dos renombrados, la ruta queda vacía, y el reconciliador lo vería como un borrado, salvo que el diario de intenciones lo repare al arrancar. La sustitución probada aquí (un solo renombrado) no tiene ese hueco. Hay que decidir cuál se usa.

## Pendiente

Nada. (Word devuelve directamente 32, así que la prueba adicional con `DELETE` para el código 5 no hizo falta en este caso; se mantiene para otros programas.)
