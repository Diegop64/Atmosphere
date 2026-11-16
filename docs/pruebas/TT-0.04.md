# TT-0.04 — Prueba de concepto: vigilancia de carpetas bajo avalancha

**Estado:** funciona con limitaciones. Hecha (2026-11-16). La vigilancia está comprobada en Windows (2026-11-16): ningún aviso perdido en 200 000 cambios, y el camino del desbordamiento (forzado) recupera todo con el reescaneo. El diario USN se puede leer **sin administrador** en un volumen que lo tenga activado, aunque sin nombres de archivo.

**Equipo de la prueba:** PC con Windows del equipo, carpetas de prueba en `F:` (NTFS), Rust 1.97.0, compilado en modo `--release`. La lógica portable, también en el entorno Linux de la sesión.

## Qué se probó y cómo ejecutarlo

**Vigilancia** (`platform/src/vigilancia/`), siguiendo 6.5 y ESC-10:

- `windows.rs`: un hilo dedicado llama a `ReadDirectoryChangesW` **síncrona**, con subcarpetas y el filtro `FILE_NOTIFY_CHANGE_FILE_NAME | DIR_NAME | SIZE | LAST_WRITE`, sobre la carpeta abierta con `CreateFileW(FILE_LIST_DIRECTORY, compartir todo, OPEN_EXISTING, FILE_FLAG_BACKUP_SEMANTICS)`. El tamaño del búfer se elige. Cada aviso solo añade su ruta a un **conjunto de pendientes** sin duplicados. Cuenta por separado las dos formas en que Windows dice que perdió avisos: **lectura con 0 bytes** y **`ERROR_NOTIFY_ENUM_DIR`**.
- `mod.rs`: la lista del programa, el escaneo (sin seguir enlaces ni uniones), la revisión de pendientes (si no existe, sale con todo su subárbol; si es carpeta, se reescanea ese subárbol; si es archivo, se anota su tamaño y sus carpetas) y la comparación con el disco.
- `generador.rs`: crea, modifica (siempre cambiando el tamaño) y borra archivos al ritmo pedido, en 200 subcarpetas que crea sobre la marcha, y anota lo que debe quedar.

Se usan llamadas directas con `windows-sys` y no la librería `notify`, porque esta, en Windows, usa un búfer fijo de 16 KB y **no avisa** de los desbordamientos (D-56).

**Diario USN** (`platform/src/usn.rs`): marca (identificador del diario, USN siguiente e identificadores NTFS de las carpetas), lectura desde la marca con `FSCTL_READ_USN_JOURNAL` y filtro por carpeta (una carpeta creada dentro pasa a contar como de dentro). Abre el volumen `\\.\F:` con `GENERIC_READ`; si se le niega el acceso, prueba sin privilegios con la propia carpeta y `FSCTL_READ_UNPRIVILEGED_USN_JOURNAL`. Detecta si el diario se recreó (otro identificador) o si ya descartó lo ocurrido desde la marca.

**Tests automáticos** (`cargo test -p atmosphere-platform`):

| Qué comprueba | Test | Dónde corre |
|---|---|---|
| El escaneo coincide con lo que dice el generador (3000 operaciones) | `el_escaneo_coincide_con_lo_que_dice_el_generador` | todos |
| Con todos los avisos, la lista coincide sin reescanear | `con_todos_los_avisos_la_lista_coincide_sin_reescanear` | todos |
| Perdiendo uno de cada tres avisos quedan diferencias, y el reescaneo las recupera | `si_se_pierden_avisos_quedan_diferencias_y_el_reescaneo_las_recupera` | todos |
| Carpeta borrada se lleva su contenido; carpeta nueva se recorre | `una_carpeta_borrada_se_lleva_su_contenido_y_una_nueva_se_recorre` | todos |
| El aviso de un archivo anota sus carpetas | `el_aviso_de_un_archivo_anota_sus_carpetas` | todos |
| Lectura del búfer de avisos, y un búfer roto da error sin leer fuera | `interpreta_una_cadena_de_avisos`, `un_bufer_roto_da_error_y_no_lee_fuera` | todos |
| El generador es determinista y respeta el ritmo | `la_misma_semilla_da_lo_mismo_y_respeta_el_ritmo` | todos |
| Registros USN: lectura, filtro por carpeta, registro roto, marca, motivos | `usn::tests::*` (5) | todos |
| Sin desbordamiento, los avisos bastan (2000 cambios en 2 s, búfer 1 MB) | `sin_desbordamiento_los_avisos_bastan` | **solo Windows** |
| Con el lector parado durante 20 000 cambios (búfer de 4 KB), Windows avisa del desbordamiento y el reescaneo recupera todo | `con_el_lector_parado_windows_avisa_y_el_reescaneo_recupera_todo` | **solo Windows** |
| A toda velocidad (20 000 cambios, 4 KB, lector sin parar): el resultado final es correcto, haya desbordamiento o no | `a_toda_velocidad_el_resultado_final_es_correcto` | **solo Windows** |

El vigilante tiene `pausar` y `reanudar`, solo para pruebas: simulan un lector lento para forzar el desbordamiento sin depender de la velocidad del equipo.

**Batería larga** (`platform/tests/fase0_set_c.rs`, marcada `#[ignore]`, solo Windows): `tt004_avalancha_200000_cambios_bufer_64_kb`, `tt004_avalancha_200000_cambios_bufer_1024_kb` (fallan si la lista final no coincide o si se pierden avisos sin que Windows lo diga) y `tt004_diario_usn` (como la app, sin administrador: acepta "acceso denegado" como resultado y lo imprime) y `tt004_admin_diario_usn` (con administrador: exige los cuatro cambios). Usan las mismas funciones que los programas (`medir_avalancha`, `usn::prueba_automatica`). La carpeta de trabajo se elige con la variable `ATM_CARPETA_PRUEBAS`.

**Todo seguido en Windows:** `.\scripts\pruebas.ps1 -Modo Completas -Fase 0 -Set c` (o el atajo `.\scripts\pruebas-set-c.ps1`): fmt, clippy, tests rápidos, deny, audit, la batería larga del set C y la prueba manual de Word (`scripts\manuales\fase0_set_c.ps1`). Sin permisos de administrador salta `tt004_admin_diario_usn` y al final ofrece lanzarla en una ventana elevada. La salida queda en `target\pruebas-<fecha>.log`.

**Programas de prueba** (en Windows; `--release` porque el generador escribe mucho):

```
cargo run --release -p atmosphere-platform --example avalancha -- F:\atm-avalancha
    [--operaciones 200000] [--segundos 60] [--bufer-kb 64] [--carpetas 200] [--conservar]
cargo run -p atmosphere-platform --example usn -- estado|marcar|cambios|prueba <carpeta>
```

`avalancha` exige una carpeta nueva o vacía y la borra al terminar. Informa de: operaciones y tiempo real del generador; avisos recibidos por tipo; rutas tocadas sin ningún aviso; desbordamientos que señaló Windows (de cada tipo); diferencias si solo se usaran los avisos; si reescaneó y cuánto tardó; y la comparación final de la lista con la carpeta (archivos, carpetas y bytes). Termina con 0 si coinciden exactamente.

## Resultados (Linux)

Todos los tests que corren en Linux pasan (11 de vigilancia y 5 de USN). Los programas `avalancha` y `usn` dicen que no están disponibles fuera de Windows, como deben.

## Resultados (Windows)

Primera ejecución de `cargo test` (2026-11-16): el test antiguo, que esperaba un desbordamiento con un búfer de 4 KB y 20 000 cambios seguidos, **falló porque no hubo desbordamiento**: el hilo vació el búfer a tiempo. Es un dato útil (con un lector dedicado, incluso 4 KB aguanta la velocidad de este generador), pero no se puede exigir, así que el test se ha cambiado para forzarlo parando al lector.

Resultados de `.\pruebas -Modo Completas` (2026-11-16):

| Búfer | Generador | Avisos | Rutas sin aviso | Desbordamientos (vacía / ENUM_DIR) | Diferencias solo con avisos | Reescaneo | Diferencias finales |
|---|---|---|---|---|---|---|---|
| 64 KB | 200 000 operaciones en 105,8 s | 472 297 en 471 394 lecturas | **0** de 100 632 | **0** (0 / 0) | **ninguna** | no hizo falta | **ninguna** |
| 1024 KB | 200 000 operaciones en 100,9 s | 472 296 en 471 366 lecturas | **0** de 100 632 | **0** (0 / 0) | **ninguna** | no hizo falta | **ninguna** |

- Resultado final: 60 509 archivos, 200 carpetas y 123 786 790 bytes, idénticos en la carpeta, en la lista del programa y en lo que dejó el generador.
- Escaneo completo de esas 60 709 entradas: **0,15 s** con la caché caliente (unas 400 000 entradas por segundo; ESC-10 pedía 100 000 en menos de 10 s).
- Revisar las 100 632 rutas pendientes: unos 2 s.
- Desbordamiento forzado (`con_el_lector_parado_windows_avisa_y_el_reescaneo_recupera_todo`, lector parado durante 20 000 cambios con 4 KB): Windows avisa y el reescaneo deja la lista exacta. Pasa.
- A toda velocidad con 4 KB y 20 000 cambios: sin desbordamiento y sin diferencias.

**Lo que dicen las cifras:**

- Con un hilo dedicado que solo anota rutas, **Windows no llegó a desbordarse nunca**, ni con 64 KB, ni con 4 KB a toda velocidad. El desbordamiento existe (la prueba forzada lo provoca y Windows lo avisa), pero en la práctica aparecerá cuando el hilo se retrase (equipo cargado, disco lento), no por la avalancha en sí.
- **El generador no llegó a 200 000 cambios en un minuto:** hizo unos 1 950 por segundo y tardó 101-106 s. El límite está en escribir archivos en este disco (con el antivirus revisándolos, sin confirmar), no en la vigilancia. S-07 habla de ráfagas de 200 000 en un minuto: en este equipo no se pueden generar tan rápido con un solo hilo, así que tampoco llegarían tan rápido de un programa real.
- Cada archivo creado o modificado produce varios avisos (unos 4,7 por operación de media: alta y varias modificaciones al escribir). Por eso el conjunto de rutas pendientes sin duplicados es imprescindible: 472 000 avisos se quedan en 100 632 rutas.

Primera ejecución de `cargo test`: el test antiguo que exigía desbordamiento con 4 KB falló porque no lo hubo. Se cambió por el de desbordamiento forzado.

**Diario USN:** en `F:` la lectura falla con `ERROR_JOURNAL_NOT_ACTIVE` (1179): **ese volumen no tiene el diario activado**. Los tests aceptan ahora ese resultado y lo imprimen. Después se activó el diario en `F:` (`fsutil usn createjournal m=33554432 a=4194304 F:`) y, **como administrador**, `tt004_diario_usn` (en `F:`) y `tt004_admin_diario_usn` (en el volumen del sistema) pasan: el diario recoge **creación, modificación, renombrado (nombre viejo y nuevo) y borrado**. **Sin administrador** (`tt004_diario_usn` desde una consola normal, con el diario de `F:` ya activado), Windows deja leerlo con `FSCTL_READ_UNPRIVILEGED_USN_JOURNAL`, abriendo solo la carpeta:

- 10 registros desde la marca, **todos de los archivos de la prueba**: solo devuelve cambios de archivos a los que el usuario tiene acceso.
- **No trae los nombres** de los archivos; **sí** el identificador del archivo y el de su carpeta.
- Por identificador, recoge los cuatro cambios: creación, modificación, renombrado (nombre viejo y nuevo) y borrado.

La primera versión de la prueba buscaba por nombre y falló por eso; se cambió para buscar por identificador.

## ¿Sirve el diario USN?

**Respuesta: sí, como atajo opcional; no como mecanismo principal.**

- **Sirve sin administrador** cuando el volumen tiene el diario activado: dice qué archivos (por identificador) se crearon, cambiaron, renombraron o borraron con la app cerrada, y en qué carpeta (por identificador). Los nombres no vienen, pero no hacen falta: la app guardará el identificador de cada archivo (`fs_id`, ESC-10) y con él sabe de cuál se trata; el nombre nuevo se lee del disco.
- **No se puede dar por disponible:** en `F:` no estaba activado, y activarlo exige administrador (`fsutil usn createjournal`). Las carpetas compartidas estarán a menudo en discos de datos como ese.
- **Puede haber olvidado cosas:** tiene tamaño limitado (32 MB en `F:`) y descarta lo antiguo; también se puede borrar y recrear. La prueba lo detecta (`Recortado`, `DiarioDistinto`) y entonces hace falta el escaneo completo.

- Según la documentación de Microsoft, todas las operaciones del diario exigen ser administrador. Atmosphere funciona como usuario normal, así que esa vía no le sirve. Existe una variante sin privilegios (`FSCTL_READ_UNPRIVILEGED_USN_JOURNAL`); la prueba dirá si se puede usar desde una consola normal en vuestro equipo.
- Aunque se pueda leer, el diario tiene tamaño limitado y Windows descarta lo antiguo; también se puede borrar y recrear. Tras un tiempo largo con la app cerrada, o en un disco con mucho movimiento, la marca puede quedar fuera, y entonces hace falta el escaneo completo igualmente. El programa lo detecta (`Recortado` o `DiarioDistinto`).
- El diario es de todo el volumen: hay que leer los cambios de todo el disco y filtrar por carpeta.
- Conclusión provisional: el escaneo completo al arrancar (6.5) sigue siendo obligatorio. El diario solo ahorraría tiempo si funciona sin privilegios; si exige administrador, se descarta.

**Error encontrado y corregido (2026-11-16, ejecución completa de las 20:12):** el test del lector parado, que había pasado a las 19:49, recibió **0 avisos** y ningún aviso de pérdida. Causa: Windows solo guarda avisos a partir de la **primera** llamada a `ReadDirectoryChangesW`, y `Vigilante::iniciar` volvía al abrir la carpeta, antes de que el hilo hiciera esa llamada. Lo que cambiara en ese hueco se perdía **sin aviso**; en el test, la pausa caía justo ahí. Corrección: la lectura es ahora asíncrona (`FILE_FLAG_OVERLAPPED` + evento + `GetOverlappedResult`) y `iniciar` no vuelve hasta que la primera está pedida. Test de regresión: `un_cambio_justo_despues_de_iniciar_nunca_se_pierde` (50 rondas).

## Limitaciones encontradas

- Los nombres de los avisos se leen como UTF-16 con sustitución de caracteres no válidos; un nombre de Windows con UTF-16 mal formado se vería distinto. Para la prueba no importa; para el motor hay que usar `OsString`.
- La vigilancia sigue una sola carpeta; "reescanear el subárbol afectado" equivale aquí a reescanear la carpeta entera. Windows no dice qué subárbol perdió avisos.
- El diario USN solo se prueba en unidades con letra.

## Qué cambia en el diseño

- **6.5, arranque de la vigilancia:** la vigilancia tiene que estar **armada** (primera lectura pedida) **antes** del escaneo inicial, y no al revés; si no, lo que cambie entre el escaneo y la primera lectura se pierde sin aviso.
- **D-56** (nueva): llamadas directas a Windows en `platform` con `windows-sys` y `unsafe` acotado. La librería habitual pierde avisos en silencio.
- **6.5 y ESC-10:** se confirma la forma (hilo que solo vacía el búfer en un conjunto de pendientes; desbordamiento → reescaneo) a falta de las cifras de Windows. Si `avalancha` mostrara diferencias **sin** desbordamiento avisado, el diseño tendría que cambiar (escaneos más frecuentes).
- **6.5, diario USN "a confirmar en la fase 0":** confirmado como **atajo opcional** al arrancar: si el volumen tiene el diario y la marca guardada sigue dentro, se leen los cambios por identificador; si no, escaneo completo, que sigue siendo obligatorio como red de seguridad. Requiere guardar el `fs_id` de cada entrada (ya previsto en ESC-10). Que el instalador ofrezca activar el diario es una idea para más adelante, no una decisión.
- **6.5, desbordamiento:** se mantiene el reescaneo, pero las cifras muestran que es un camino raro con un lector dedicado. Conviene vigilar que el hilo lector no haga nada más que anotar rutas (como ya está).

## Pendiente

Nada. Ejecución completa final (2026-11-16, 20:30): 58 tests, 58 pasan.
