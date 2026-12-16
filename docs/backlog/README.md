# Atmosphere — Backlog

El desarrollo está troceado en **historias pequeñas, cada una comprobable por sí sola**, casi siempre desde la propia app. El tablero muestra el porcentaje de avance.

| | |
|---|---|
| **Tablero** | [TABLERO.md](TABLERO.md) (texto) · [tablero.html](tablero.html) (visual, tipo kanban; ábrelo con doble clic) |
| **Historias** | `historias/F0` … `historias/F5`, un archivo por historia |
| **Corresponde a** | [ARQUITECTURA.md](../ARQUITECTURA.md) v0.11 · [INTERFAZ.md](../INTERFAZ.md) · [MODELO-DATOS.md](../MODELO-DATOS.md) |

## Cómo se trabaja

1. Abre el tablero y elige una historia de **"Listas para empezar"** (todas sus dependencias están hechas).
2. En su archivo, cambia `estado: pendiente` por `estado: en_curso`.
3. Desarrolla solo lo que pide esa historia. Lee las secciones citadas en "Referencias"; no hace falta leer toda la arquitectura.
4. Comprueba cada punto de **"Cómo se comprueba en la app"** y márcalo (`- [x]`).
5. Cambia el estado a `en_revision`; otra persona repite la comprobación y, si pasa, lo cambia a `hecha`.
6. Si cierras un set, cambia su fila `| **Estado** |` en `planes/FASE-n.md` (`pendiente`, `en curso` o `hecho`).
7. Ejecuta `python tablero.py` en esta carpeta para regenerar el tablero y el bloque de estado del README de la raíz (diagrama de fases y sets, y tablas de avance).

Si una historia no puede avanzar, ponla en `bloqueada` y escribe el motivo en sus notas.

## Antes de empezar cada fase

Cada fase tiene un plan en `planes/FASE-n.md`, que se escribe justo antes de empezarla (no antes, para que recoja lo aprendido en la anterior). Contiene:

1. **Las tareas** de la fase, en lenguaje llano.
2. **Los sets**: grupos de historias pensados para hacerse en una sola sesión de trabajo, sin agotar su contexto. Cada set indica qué documentos cargar, qué necesita de vosotros y con qué texto empezar la sesión.
3. **Cómo verificar** cada set y la fase completa.

Plan vigente: [planes/FASE-0.md](planes/FASE-0.md).

## Estados

| Estado | Significa |
|---|---|
| `pendiente` | Sin empezar. En el tablero, borde verde si ya se puede empezar; atenuada si espera a otra. |
| `en_curso` | Alguien está con ella. |
| `en_revision` | Terminada por quien la hizo; falta que otra persona la compruebe. |
| `hecha` | Comprobada. Es lo único que cuenta para el avance. |
| `bloqueada` | No puede avanzar; el motivo está en sus notas. |

## Cuándo una historia está hecha

- Todos los puntos de "Cómo se comprueba" están marcados y los ha repetido otra persona.
- Tiene sus tests (D-57): de **funcionamiento** (camino normal y casos límite), de **seguridad** (al menos uno que intente romper cada `INV`, `SEC` o `H` que cite) y, si hace falta, **largos** en la batería de su fase. Están listados y marcados en su apartado "Pruebas automáticas".
- Pasan todos los tests, los suyos y los anteriores, en la integración continua y en la batería larga de la fase.
- No se ha borrado ni aflojado ningún test sin escribir el motivo en sus notas.
- No rompe ninguna historia ya hecha (las comprobaciones anteriores siguen pasando).
- Cumple los invariantes citados en sus referencias.
- Si al hacerla hubo que cambiar algo del diseño, la arquitectura y el documento de decisiones están actualizados.

## Cómo se lanzan las pruebas

Todo con `scripts\pruebas.ps1`, o con el atajo `pruebas` desde la raíz del repositorio (`.\pruebas -Modo Completas`), que no necesita cambiar la configuración de PowerShell. Al terminar muestra un **informe**: lo que fue bien (con cuántos tests pasaron), lo saltado y lo que falló, con el detalle para localizarlo (tests que fallan y su mensaje, errores de compilación, archivos sin formato, vulnerabilidades). El informe queda en `target\pruebas-<fecha>.informe.txt` y la salida completa en `target\pruebas-<fecha>.log`.

| Orden | Qué lanza | Cuándo |
|---|---|---|
| `.\pruebas` | **Rápidas:** fmt, clippy, todos los tests normales, `cargo deny` y `cargo audit` | Siempre, antes de dar nada por terminado. Unos minutos. |
| `.\pruebas -Modo Completas` | **Todo:** las rápidas, todas las baterías largas y sus pruebas manuales | Antes de cerrar una fase. |
| `… -Modo Completas -Fase 0` | Las rápidas y las baterías de la fase 0 | Al cerrar la fase 0. |
| `… -Modo Completas -Fase 0 -Set c` | Las rápidas y la batería del set C | Al cerrar un set. |
| `… -Modo Completas -Fase 0 -Set d` | Las rápidas y la batería del set D. Mide los archivos de muestra de `atm-pruebas\permanentes\` (u otra carpeta con `$env:ATM_SET_D_CARPETA`) | Al cerrar el set D. |
| `… -SoloLargas -Filtro <texto>` | Solo los tests largos cuyo nombre contenga el texto | Para repetir uno. |
| `… -SinManuales` | Sin las pruebas que piden algo (como abrir un archivo en Word) | Para dejarlo corriendo solo. |

Los tests rápidos no se filtran por fase: se lanzan siempre todos, porque tardan poco y son los que avisan si algo ya hecho se ha roto.

**Dónde va cada test** (D-57): los rápidos, junto al código (`#[cfg(test)]`) o en `<módulo>\tests\`. Los largos o de sistema, en `<módulo>\tests\fase<N>_set_<letra>.rs`, marcados `#[ignore]` y con el identificador de la historia al principio del nombre (`tt004_…`, `hu112_…`). El script encuentra las baterías por ese nombre de archivo.

- **Carpeta de trabajo de los tests:** `atm-pruebas\`, en la raíz del proyecto, con dos partes. `temporales\`: lo que crean los tests; se vacía sola. `permanentes\`: archivos de muestra de varios tipos que los tests **solo leen**; se generan una vez con `python scripts\datos\generar_permanentes.py` y el script de pruebas nunca los toca. La carpeta está en el repositorio; lo de dentro no se sube (su `.gitignore`). En código: `atmosphere_core::pruebas::CarpetaDePrueba::nueva("nombre")`, que crea una carpeta vacía y única en `temporales\` y la borra al terminar, `atmosphere_core::pruebas::raiz()` (temporales) y `atmosphere_core::pruebas::permanentes()` (puede no existir, por ejemplo en la integración continua: quien la use se salta si falta). La variable `ATM_CARPETA_PRUEBAS` (o `-Carpeta` en el script) la cambia de sitio. Excepción justificada: la prueba del diario USN con administrador usa la carpeta temporal de Windows porque necesita el volumen del sistema.
- **Tests que necesitan administrador:** llevan `admin` en el nombre (`tt004_admin_diario_usn`). Si no sois administradores, el script los salta y al final ofrece lanzarlos en una ventana elevada (Windows pide confirmación; esa ventana deja su propio registro).
- **Pruebas manuales** (las que necesitan algo del equipo, como Word; mejor automatizadas, como la de Word del set C, que abre el documento ella sola): un script `scripts\manuales\<batería>.ps1` con los parámetros `-Carpeta` (dónde trabajar) y `-Registro` (archivo donde apunta cada paso). El script principal lo lanza después de su batería, **en un proceso aparte y con tiempo máximo** (`-TiempoManual`, 90 s por defecto): si se pasa, lo corta, cierra solo los programas que abrió la prueba y la marca como **SALTADA** con el último paso apuntado (es un problema del programa del equipo, no de Atmosphere). Un resultado incorrecto sí cuenta como fallo. Sale con 0 si va bien, 2 si falta algo en el equipo (se salta) y otro código si falla.

## Tamaño y avance

| Tamaño | Puntos | Orientación |
|---|---|---|
| S | 1 | Un día o menos |
| M | 2 | Unos pocos días |
| L | 3 | Hasta una semana. Si parece más, hay que partirla antes de empezar. |

El avance es **puntos de historias hechas entre puntos totales**, global, por fase y por épica. Los tamaños son una estimación inicial sin datos de velocidad real: ajústalos cuando los tengáis.

## Formato de una historia

```
---
id: HU-1.12
titulo: Guardar una versión al modificar un archivo desde otro programa
fase: 1
epica: E1.3 Versiones
tamano: L
estado: pendiente
depende_de: [HU-1.06, TT-0.03, TT-0.04]
vistas: [V-01, V-03]
avisos: []
---
```

- `HU-f.nn`: historia de usuario de la fase `f`. `TT-0.nn`: tarea técnica de la fase 0 (pruebas de concepto y especificación; no se comprueban en la app, sino con un resultado escrito).
- `depende_de`: historias que deben estar hechas antes. El tablero avisa si alguna no existe o si hay un ciclo.
- `vistas`: pantallas de INTERFAZ.md donde se comprueba.
- `avisos`: diálogos y avisos de INTERFAZ.md (sección 6) que intervienen. Su texto exacto está allí.
- En "Referencias", `ARQ 6.5` es la sección 6.5 de la arquitectura; `D-21`, `INV-04`, `H-27`, `SEC-14`… son los identificadores de decisiones, invariantes y hallazgos.

Para añadir una historia: copia [PLANTILLA.md](PLANTILLA.md) a la carpeta de su fase, rellénala y regenera el tablero. Para partir una: crea las nuevas con sufijo (`HU-1.12a`, `HU-1.12b`), ajusta las dependencias de las que dependían de ella y borra la original.

## Palabras

Las historias usan las palabras que ve el usuario: **carpeta compartida** (en el diseño y el código, "espacio"), **el equipo que guarda la carpeta** ("anfitrión"), **cambio pendiente** ("propuesta"), **freno de seguridad**. La tabla completa está en INTERFAZ.md 1.2.

## Cómo coger una historia sin leerlo todo

1. Lee la historia entera: qué se quiere y cómo se comprueba.
2. Abre solo las secciones de arquitectura de "Referencias" (`ARQ 6.5` → el índice de [ARQUITECTURA.md](../ARQUITECTURA.md) dice en qué módulo está).
3. Mira sus pantallas y avisos en INTERFAZ.md.
4. Si toca datos, mira las tablas en MODELO-DATOS.md.
5. Si algo no queda claro o contradice otra cosa, **no lo resuelvas por tu cuenta**: anótalo en "Notas de desarrollo", ponla en `bloqueada` y pregunta. Una decisión nueva se escribe en DECISIONES.md antes de programarla.

## Orden pensado

La fase 1 empieza por la ventana vacía (HU-1.01) para que **desde la primera historia haya algo que abrir y probar**. Cada historia siguiente añade una capacidad visible sobre esa ventana. El tablero incluye un **orden sugerido** por fase que respeta todas las dependencias. `HU-1.42 Comprobar la coherencia de una carpeta compartida` es además la herramienta con la que se verifican las historias de robustez.

## Épicas

| Épica | Fase | Objetivo | Historias |
|---|---|---|---|
| E0.1 Cimientos técnicos | 0 | Repositorio, pruebas de concepto y especificación antes de programar funcionalidad. | 13 |
| E1.1 Esqueleto de la app | 1 | La ventana existe y se puede probar todo lo demás sobre ella. | 10 |
| E1.2 Crear y explorar una carpeta compartida | 1 | Compartir una carpeta del equipo y ver su contenido. | 10 |
| E1.3 Versiones | 1 | Cada cambio de un archivo queda guardado y se puede consultar y recuperar. | 10 |
| E1.4 Organizar | 1 | Renombrar, mover y crear carpetas sin perder el historial. | 5 |
| E1.5 Borrar y recuperar | 1 | Nada se pierde al borrar. | 3 |
| E1.6 Fotos y archivos pesados | 1 | Añadir archivos y resolver choques de nombre o de contenido. | 4 |
| E1.7 Viaje en el tiempo | 1 | Ver la carpeta compartida como estaba en el pasado. | 3 |
| E1.8 Actividad y protecciones | 1 | Saber qué ha pasado y frenar los cambios peligrosos. | 6 |
| E1.9 Robustez | 1 | La app aguanta apagados y avalanchas de cambios. | 3 |
| E2.1 macOS | 2 | La app de la fase 1 funciona en Mac. | 2 |
| E2.2 Emparejar equipos | 2 | Dos equipos se reconocen de forma segura. | 5 |
| E2.3 Gestionar equipos | 2 | Revocar, sustituir y diagnosticar. | 6 |
| E3.1 Compartir y explorar | 3 | Ver desde un equipo las carpetas compartidas de otro. | 6 |
| E3.2 Descargar | 3 | Traer archivos bajo demanda y tenerlos sin conexión. | 8 |
| E3.3 Confianza y registro | 3 | Los dos equipos dejan constancia y detectan anomalías. | 4 |
| E4.1 Cambiar a distancia | 4 | Editar, añadir, organizar y borrar en una carpeta compartida de otro equipo. | 5 |
| E4.2 Pendientes y conflictos | 4 | Qué pasa cuando el otro equipo está apagado o alguien más tocó lo mismo. | 6 |
| E4.3 Protecciones | 4 | Aprobaciones, freno y límites frente a otros equipos. | 4 |
| E5.1 Endurecimiento | 5 | Recuperación, mantenimiento, distribución y pruebas de fallo. | 11 |

Las fases 6 (nodo 24/7) y 7 (iPhone e integración con el sistema) se desglosarán en historias cuando la fase 5 esté cerca de terminar; no cuentan en el avance.

## Requisito

`tablero.py` solo necesita Python 3.8 o posterior, sin instalar nada más.
