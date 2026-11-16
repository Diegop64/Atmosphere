# TT-0.12 — Esquema de datos v1 y sistema de migraciones

**Estado:** funciona. Probado en Linux; falta repetir `cargo test` en Windows.

**Equipo de la prueba:** entorno Linux de la sesión, Rust 1.97.0, SQLite incluido en `rusqlite` 0.43.0.

## Qué se ha hecho

- `core/src/db/`: abre, crea y migra las tres clases de base (`Space`, `Device`, `Replica`).
- El esquema 1 de cada una **es** el archivo de `docs/esquema/`, incrustado al compilar. El documento y el código no pueden desviarse.
- Migraciones numeradas: la versión se guarda en `PRAGMA user_version`, y cada migración se aplica en una transacción junto con su número.
- Al abrir se ponen los ajustes de conexión: modo WAL, claves foráneas activadas y espera de 5 segundos si la base está ocupada.

## Cómo ejecutarlo

```
cargo test -p atmosphere-core
```

## Resultados

14 tests, todos pasan (2 unitarios y 12 de integración en `core/tests/db.rs`):

| Qué comprueba | Test |
|---|---|
| Las tres bases se crean con 20, 20 y 2 tablas y pasan la comprobación de integridad | `crea_las_tres_bases_desde_el_esquema` |
| En disco se usa WAL y reabrir no cambia nada | `en_disco_usa_wal_y_reabrir_no_cambia_nada` |
| No caben dos nombres iguales en una carpeta, ni cambiando mayúsculas (INV-11) | `no_admite_dos_nombres_iguales_en_una_carpeta` |
| Una carpeta no tiene versión y un archivo siempre tiene | `una_carpeta_no_tiene_version_y_un_archivo_siempre_tiene` |
| Una versión sin su archivo no se puede guardar | `una_version_sin_su_entrada_no_se_puede_confirmar` |
| El registro, las versiones y la historia no se pueden modificar ni borrar | `el_registro_las_versiones_y_la_historia_son_de_solo_anadir` |
| Los valores de lista cerrada se comprueban | `los_valores_de_lista_cerrada_se_comprueban` |
| Una migración de la versión 1 a la 2 conserva los datos | `una_migracion_conserva_los_datos` |
| Una migración que falla a mitad no deja nada aplicado | `una_migracion_que_falla_no_deja_nada_a_medias` |
| Una base más nueva que el programa no se toca | `una_base_mas_nueva_que_el_programa_no_se_toca` |
| Las consultas de referencia localizan sus filas por índice | `las_consultas_de_referencia_usan_indice` |
| Ver una carpeta en una revisión pasada devuelve lo correcto | `el_viaje_en_el_tiempo_devuelve_cada_revision` |

**El test de índices se ha comprobado a sí mismo:** quitando el índice de la papelera, o volviendo a la consulta antigua de duplicados, falla y dice cuál.

## Limitaciones encontradas

- **El esquema del documento tenía dos consultas lentas** que la prueba manual anterior no detectó, porque solo miraba dos de las ocho:
  - La **papelera** recorría toda la lista de archivos. Corregido con un índice parcial nuevo, `entries_trash`.
  - **"¿Existe ya este contenido?"** recorría toda la lista. Corregido reescribiendo la consulta para que enlace por el identificador del archivo.
- Los archivos de `docs/esquema/` empiezan con tres líneas `PRAGMA` que no pueden ejecutarse dentro de una transacción. El programa las ignora y pone esos ajustes él mismo. Se pueden seguir ejecutando a mano tal cual.
- No se ha medido el rendimiento con volumen real. Es la tarea TT-0.11.

## Qué cambia en el diseño

- `docs/esquema/space.sql`: índice nuevo `entries_trash`.
- `docs/MODELO-DATOS.md` pasa a la v1.1: consulta de duplicados corregida, aclarado qué consultas usan índice, y sección nueva sobre cómo se cambia el esquema.

## Pendiente

- Repetir `cargo test` en Windows.
