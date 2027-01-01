# Atmosphere — Plan de la fase 1: Motor local (Windows, sin conexión)

| | |
|---|---|
| **Fase** | 1 · Motor local |
| **Historias** | 55 (HU-1.01 a HU-1.55), 100 puntos, en 23 sets |
| **Resultado** | Una aplicación de Windows que versiona carpetas del propio equipo. Es el motor del anfitrión completo, sin red. |
| **Corresponde a** | [ARQUITECTURA.md](../../ARQUITECTURA.md) v0.11 · [FASES-DESARROLLO.md](../../FASES-DESARROLLO.md), fase 1 · [backlog](../README.md) |
| **Escrito** | 2026-11-28, al cerrar la fase 0 (set I, TT-0.13) |

## Para qué sirve esta fase

La fase 0 probó cada pieza por separado. La fase 1 las junta en la app que una persona usaría sin otro equipo: crear una carpeta compartida, ver cómo se guardan solas las versiones de lo que cambia, compararlas, restaurarlas, recuperar de la papelera y ver la carpeta como estaba en cualquier momento. Todo cambio pasa ya por la cola de operaciones con `device_id`, `op_id`, `seq` y `epoch` (principio P2), para que la red de la fase 2 se añada sin migrar datos ni reescribir el motor.

> Cada set tiene una fila **Estado** (`pendiente`, `en curso` o `hecho`). Se cambia al cerrar el set y `tablero.py` la lleva al README.

## 1. Lo que la fase 0 deja para esta fase

| Qué | De dónde | Set |
|---|---|---|
| ~~Firma de identidad con la misma forma en Windows y macOS~~ Hecho: `core::identidad` (set A) | TT-0.06 | A |
| ~~¿Soporte para Mac sin Secure Enclave (plan B de ARQ 9.2)?~~ No, por ahora (`D-72`) | TT-0.06 | A |
| Escritor único y cola de operaciones desde la primera historia que escribe | ARQ 6.4, principio P2 | B |
| Almacén real con los parámetros en `space.sqlite` (esquema 2) y los hallazgos 2 a 5 | TT-0.05, set I | C |
| Indexación fase B en riesgo (34 MB/s necesarios; 24-35 MB/s medidos en frío) | TT-0.05, TT-0.11 | C |
| Espacio de los archivos y coste de gestión siempre a la vista | `D-70` | C, R |
| Pausas de varios segundos al confirmar lotes; probar `synchronous=NORMAL` | TT-0.11 (medido en el set E: no hay pausas; se queda `FULL`, `D-78`) | E |
| Versiones de documentos: archivo entero o bloques. Decisión del usuario | TT-0.05, hallazgo 0 (medido en el set F con LibreOffice: se quedan enteros, `D-79`) | F |
| Sustitución en dos renombrados con el diario de intenciones | `D-69`, TT-0.03 | G, L |
| Diario USN como atajo opcional | TT-0.04 | H |
| Limpieza de temporales y sellado de paquetes al arrancar | TT-0.03, TT-0.05 | L |
| Componente de ruta de 255: confirmar el valor en NTFS y APFS (marca "[V …]" de la tabla de límites) | FASES-DESARROLLO.md | J |
| Escrituras masivas en SQLite mucho más lentas en el PC que en Linux (927 s frente a 67 s al poblar la base de prueba) | TT-0.11 | E, Q |
| Al borrar mucho, el historial no encoge solo; purgar dentro de paquetes exige compactarlos (fase 5) | TT-0.05, set I | — |

## 2. Antes de empezar

- El PC con Windows de la fase 0: Rust 1.97, Build Tools de Visual Studio, Windows Hello configurado, Defender activo y `.\pruebas` funcionando.
- La fase 0 cerrada: `.\pruebas` en verde (con el esquema 2) y la integración continua en verde en GitHub.
- Node.js solo si la interfaz pasa a usar herramientas de compilación; hasta ahora `app/ui` es HTML, CSS y JavaScript sin compilar.

## 3. Cómo se trabaja en esta fase

Valen las reglas de la fase 0 (`FASE-0.md`, apartado 3): un set por sesión, lo aprendido en archivos y no en la conversación, cargar solo lo que cita la historia, y cortar en un punto limpio si un set se alarga. Además:

1. **Cada historia entrega sus tests (`D-57`):** de funcionamiento, de seguridad (uno que intente romper cada INV, SEC o H citado, con `Cubre: …`) y, si hace falta, baterías largas `#[ignore]` en `<módulo>\tests\fase1_set_<letra>.rs`, que `.\pruebas -Modo Completas -Fase 1 -Set <letra>` encuentra solo. Un error corregido trae su test.
2. **Lo que se aprende va a la historia** (apartado "Notas de desarrollo") y, si cambia el diseño, a la arquitectura y a `DECISIONES.md`, avisando al usuario. Las decisiones las toma el usuario.
3. **Al cerrar cada set:** `estado: hecha` en sus historias, fila **Estado** del set, `python tablero.py` en `docs\backlog`, `python scripts\comprobar_referencias.py` sin fallos y el mensaje del commit en `target\commit-fase1-set-<letra>.txt`. El usuario hace el commit y el push.
4. **Cada set trae su batería de integración (`D-74`)**, en `<módulo>\tests\fase1_set_<letra>.rs`: recorre las historias del set juntas, por la capa que usa la ventana (`app::nucleo`), con chip, disco y bases de verdad, sin nada simulado. Escribe en la consola cada paso y lo que comprueba, comprueba resultados exactos (también lo que no debe pasar) y deja el equipo como estaba. Si el equipo no puede hacer la prueba, lo dice como `SALTADO`. Se lanza con `.\pruebas -Modo Completas -Fase 1 -Set <letra>` y forma parte de «Cómo verificarlo» de cada set. Para lanzar varias de una vez: `.\pruebas -Completas 1a,1a2,1b` (o `-Completas` solo, todas; `-Completas 1`, todas las de la fase 1).
5. **El esquema se cambia por migraciones** (`docs\esquema\migraciones\`, MODELO-DATOS sección 10), cada una con su test con datos de la versión anterior.

## 4. Los sets

Van en orden: cada set solo depende de historias de sets anteriores o del mismo (comprobado con las dependencias del backlog). H2 (refactorización visual, añadido el 2026-12-16, `D-82`) va antes del I para que las pantallas de los sets siguientes nazcan con el estilo nuevo. L (coherencia y cierres inesperados) va justo después de la papelera porque su herramienta es la que verifica las historias de robustez que vienen después.

```
A → A2 → B → C → D → E → F → G → H → H2 → I → J → K → L → M → N → O → P → Q → R → S → T → U
```


---

### Set A — La ventana y el equipo

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2026-12-11: `.\pruebas -Modo Completas -Fase 1 -Set a`, 176 de 176 tests, con la batería de integración en el PC (TPM de verdad). Pendiente aparte: los tests de identidad en el Mac (HU-1.02) |
| **Historias** | [HU-1.01](../historias/F1/HU-1.01.md) Abrir la app y ver la ventana principal (M) · [HU-1.02](../historias/F1/HU-1.02.md) Primer arranque: identidad del equipo y modo (M) · [HU-1.03](../historias/F1/HU-1.03.md) Ver el estado de la app y del equipo (S) — 5 puntos |
| **Necesita de vosotros** | El PC con Windows Hello configurado (para la identidad, TT-0.06) |
| **Cargar** | Las historias · `arquitectura\` secciones 9.2, 9.6, 9.8 · `INTERFAZ.md`, solo las fichas V-01, V-02, V-11, V-13 |

**Texto de arranque:**

> Set A de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.01.md`, `HU-1.02.md`, `HU-1.03.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. Empieza la app de verdad: la ventana vacía (HU-1.01) y la identidad del equipo en el chip. La firma de identidad tiene la misma forma en Windows y en macOS (en Windows hoy recibe el resumen; en macOS, el mensaje: TT-0.06). Decide con el usuario si se da soporte a Mac sin Secure Enclave (plan B de ARQ 9.2, TT-0.06).

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. La app abre en el PC; la identidad persiste tras reiniciar y no se puede exportar (repetir la verificación 3 de TT-0.06 desde la app).
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `.\pruebas -Modo Completas -Fase 1 -Set a` en verde y sin `SALTADO`: la batería de integración `app\tests\fase1_set_a.rs` (`D-74`) recorre las tres historias con el chip y el disco de verdad, reinicia la app entre pasos y comprueba también qué pasa si se borra la clave del chip o se cambia por otra.
5. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set A2 — Endurecimiento del arranque, claves y procesos

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2026-12-11: batería `fase1_set_a2` con los 9 pasos (ninguno saltado), `.\pruebas` 180 de 180 y la batería del set A en verde, en el PC con TPM |
| **Historias** | [HU-1.54](../historias/F1/HU-1.54.md) Endurecer arranque, claves del chip, procesos y ventana (M) — 2 puntos |
| **Necesita de vosotros** | El PC con Windows y BitLocker/TPM para comprobar la apertura de configuración e identidad |
| **Cargar** | La historia · `arquitectura\` secciones 9.2, 9.6, 9.8 · `INTERFAZ.md`, solo las fichas V-01, V-11, V-13 |

**Texto de arranque:**

> Set A2 de la fase 1. Lee `claude/estado-del-proyecto.md` y la historia `HU-1.54.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. Aplica los cinco endurecimientos sobre el arranque y el set A: rutas absolutas en `%SystemRoot%` para subprocesos de Windows (`ayuda_cifrado` y `defender::estado`), validación previa de `device.sqlite` y eliminación de `NCRYPT_OVERWRITE_KEY_FLAG` al crear la identidad, `spawn_blocking` y serialización en comandos asíncronos de Tauri, restricción de `ATMOSPHERE_DATOS` a compilaciones de prueba/depuración, y bloqueo nativo de navegación/ventanas en Tauri más `zeroize` en `intentar_exportar_privada`.

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de `HU-1.54`, hecha en el PC.
2. `.\pruebas` en verde, con los tests nuevos de funcionamiento y seguridad (`D-57`).
3. `.\pruebas -Modo Completas -Fase 1 -Set a2` en verde y **sin pasos saltados**: la batería `app\tests\fase1_set_a2.rs` (`D-74`), en `--release`, con el TPM, Defender y un `powershell.exe` falso de verdad. Y la del set A (`-Set a`), que tiene que seguir en verde.
4. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set B — Crear y explorar una carpeta compartida

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2026-12-11: `.\pruebas -Completas 1a,1a2,1b`, 206 de 206, con la batería `fase1_set_b` (14 pasos, ninguno saltado: 100.002 archivos navegables en 4,1 s) y el disco FAT32 de administrador, en el PC |
| **Historias** | [HU-1.04](../historias/F1/HU-1.04.md) Crear una carpeta compartida sobre una carpeta (M) · [HU-1.05](../historias/F1/HU-1.05.md) Explorar el contenido de una carpeta compartida (M) — 4 puntos |
| **Necesita de vosotros** | Un disco NTFS con una carpeta de prueba |
| **Cargar** | Las historias · `arquitectura\` secciones 6.1, 6.5, 6.10 · `INTERFAZ.md`, solo las fichas V-01, V-06 |

**Texto de arranque:**

> Set B de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.04.md`, `HU-1.05.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. Aquí se monta el **escritor único y la cola de operaciones** (ARQ 6.4, principio P2): aunque solo cree la carpeta compartida, todo cambio pasa ya por ella con `device_id`, `op_id`, `seq` y `epoch`. Abre las bases con `core::db` (esquema 2, MODELO-DATOS v1.2). Rechaza espacios anidados (INV-12), la raíz de un volumen y lo que no sea NTFS (`D-33`, `D-35`).

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. Crear una carpeta compartida deja `space.sqlite` en `<volumen>\.atmosphere\` con el esquema 2 y los parámetros del almacén puestos.
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `.\pruebas -Completas 1a,1a2,1b` en verde y **sin pasos saltados**: la batería `app\tests\fase1_set_b.rs` (`D-74`), en `--release`, con 100.002 archivos en el disco de las pruebas, el chip de verdad y un cierre de la app a mitad de leer. Y la prueba de administrador `fase1_set_b_admin_disco_fat32` (disco virtual FAT32 con `diskpart`), que el script ofrece lanzar en una ventana elevada. En la misma ejecución, las baterías de los sets A y A2, que tienen que seguir en verde.
5. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set C — Indexar y ver los detalles

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2026-12-11: `.\pruebas -Completas 1a,1a2,1b,1c`, 216 de 216, con la batería `fase1_set_c` (11 pasos, ninguno saltado: 50 000 archivos / 21,57 GB preparados en 68 s) en el PC. Pendiente opcional: medir en frío con `tt011` |
| **Historias** | [HU-1.06](../historias/F1/HU-1.06.md) Indexar el contenido en segundo plano (L) · [HU-1.10](../historias/F1/HU-1.10.md) Panel de detalles (M) — 5 puntos |
| **Necesita de vosotros** | Opcional: una carpeta grande real (10-20 GB) para la indexación |
| **Cargar** | Las historias · `arquitectura\` secciones 6.1, 6.1.1, 6.3, 6.5 · `INTERFAZ.md`, solo las fichas V-01, V-02, V-12, V-15 |

**Texto de arranque:**

> Set C de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.06.md`, `HU-1.10.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. El almacén deja de ser un prototipo: sale de `core/src/almacen` con los parámetros en `space.sqlite` (punto 4 del set I; hoy están en `parametros.txt`) y los hallazgos 2 a 5 de TT-0.05 (sellar paquetes sin sellar al abrir, coste de índice por bloque, varios hilos). **Riesgo medido:** la fase B necesita 34 MB/s y en frío con Defender se midieron 24-35 MB/s; lanzar `tt011_indexacion_de_una_carpeta` antes de cerrar la historia. El panel de detalles incluye el espacio de `D-70`, con contadores que salen del índice.

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. Indexar 50 000 archivos / 20 GB termina en menos de 10 minutos, se puede interrumpir y reanudar; el panel da tamaño y gestión, y la cifra de gestión cuadra con lo que ocupa `.atmosphere`.
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `.\pruebas -Completas 1a,1a2,1b,1c` en verde y **sin pasos saltados**: la batería `app\tests\fase1_set_c.rs` (`D-74`) con 50 000 archivos y unos 20 GB (hacen falta 25 GB libres), un cierre a mitad, una pausa y todo comprobado por otro camino. Las de los sets anteriores, que sigan en verde.
5. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set D — Análisis al compartir y reglas

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2026-12-14: `.\pruebas -Completas 1a,1a2,1b,1c,1d`, 226 de 226, con la batería `fase1_set_d` (16 pasos, ninguno saltado; Defender detectó el EICAR) en el PC. La casilla de HU-1.09 «sin historial no acumula versiones al modificarlo» pasa al set E |
| **Historias** | [HU-1.07](../historias/F1/HU-1.07.md) Análisis al compartir: inventario y avisos (M) · [HU-1.08](../historias/F1/HU-1.08.md) Análisis al compartir: antivirus del sistema (S) · [HU-1.09](../historias/F1/HU-1.09.md) Reglas de la carpeta compartida y plantilla para carpetas de código (M) — 5 puntos |
| **Necesita de vosotros** | Microsoft Defender activo (TT-0.09) |
| **Cargar** | Las historias · `arquitectura\` secciones 6.5, 6.11 · `INTERFAZ.md`, solo las fichas V-06, V-07 |

**Texto de arranque:**

> Set D de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.07.md`, `HU-1.08.md`, `HU-1.09.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. El análisis de Defender ya está probado (TT-0.09, `platform/src/defender.rs`): en segundo plano y cancelable. Las reglas sacan de la lista lo que ya existía conservando su historial (`D-54`).

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. Compartir una carpeta con una clave `.ssh` y un enlace que apunta fuera avisa de los dos y muestra el resultado de Defender; con `node_modules` se ofrece la plantilla.
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `.\pruebas -Completas 1a,1a2,1b,1c,1d` en verde: la batería `app\tests\fase1_set_d.rs` (`D-74`) con un proyecto de código de verdad, Defender y el archivo EICAR (si la protección en tiempo real lo quita al escribirlo, ese paso sale como saltado y lo dice). Las de los sets anteriores, que sigan en verde.
5. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set E — Versionar lo que cambia en disco

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2026-12-15: `.\pruebas -Completas 1a,1a2,1b,1c,1d,1e` (`pruebas-2026-12-14_213956`), 235 de 235, con la batería `fase1_set_e` (13 pasos) y la vigilancia de Windows; el usuario comprobó el Bloc de notas y Word. `synchronous` se queda en `FULL` (en el PC, `NORMAL` no mejoraba nada) |
| **Historias** | [HU-1.12](../historias/F1/HU-1.12.md) Guardar una versión al modificar un archivo desde otro programa (L) · [HU-1.13](../historias/F1/HU-1.13.md) No crear versiones sin cambios (S) — 4 puntos |
| **Necesita de vosotros** | Programas reales para editar (Bloc de notas, un editor de código, Word si hay) |
| **Cargar** | Las historias · `arquitectura\` secciones 6.1, 6.4, 6.4.1, 6.5 · `INTERFAZ.md`, solo las fichas V-01, V-03 |

**Texto de arranque:**

> Set E de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.12.md`, `HU-1.13.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. El reconciliador real sobre la vigilancia de TT-0.04: armada antes del escaneo inicial, hilo que solo anota rutas, `tomar_pendientes`, ventana de estabilidad de 2 s y lotes de hasta 500. **Decidido medir aquí** las pausas de varios segundos de TT-0.11 (lotes de hasta 4,9 s y listados de hasta 4,6 s, por el `fsync` del WAL con Defender) y probar `synchronous=NORMAL` para los cambios de origen disco; el resultado lo decide el usuario.

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. Diez guardados desde el editor crean diez versiones con su huella; guardar sin cambios no crea versión; ninguna operación de la interfaz espera más de 1 s mientras se aplican lotes.
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `.\pruebas -Completas 1a,1a2,1b,1c,1d,1e` en verde: la batería `app\tests\fase1_set_e.rs` (`D-74`) con la vigilancia de Windows de verdad, 5.000 cambios medidos con `FULL` y con `NORMAL`, y el cierre y la reapertura de la app.
5. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set F — Historial y diferencias

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2026-12-15: `.\pruebas -Completas 1a,1a2,1b,1c,1d,1e,1f` (`pruebas-2026-12-15_230808`), 250 de 250, con la batería `fase1_set_f` (12 pasos); el usuario comprobó el historial y la comparación de un `.txt` y de un `.docx`. Documentos: se siguen guardando enteros, medido con LibreOffice (`D-79`) |
| **Historias** | [HU-1.14](../historias/F1/HU-1.14.md) Ver el historial de un archivo (M) · [HU-1.15](../historias/F1/HU-1.15.md) Ver las diferencias entre dos versiones de texto (M) · [HU-1.16](../historias/F1/HU-1.16.md) Historial de documentos y otros binarios (S) — 5 puntos |
| **Necesita de vosotros** | Documentos de Office guardados por Office de verdad, si los hay |
| **Cargar** | Las historias · `arquitectura\` secciones 6.3, 6.8 · `INTERFAZ.md`, solo las fichas V-03 |

**Texto de arranque:**

> Set F de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.14.md`, `HU-1.15.md`, `HU-1.16.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. Decidir con medidas reales cómo se guardan las versiones de documentos (hallazgo 0 de TT-0.05): archivo entero en `whole\` (purgar es borrar un archivo) o bloques (Word y PowerPoint guardados por el mismo programa solo ocupan el 2-9 % por versión). Es una decisión del usuario; conviene decidir por si el contenido se comprime, no por la extensión.

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. El visor muestra bien diferencias en UTF-8, UTF-16 y con finales de línea mezclados; un documento con más de 10 versiones conserva el contenido de las 10 últimas.
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `.\pruebas -Completas 1a,1a2,1b,1c,1d,1e,1f` en verde: la batería `app\tests\fase1_set_f.rs` (`D-74`), con 13 versiones de un texto y sus cifras, las filas exactas de una comparación, UTF-16 y finales mezclados, un texto de más de 5 MB, un `.docx` con 13 versiones (se conservan 10), las copias de «Abrir» y «Guardar una copia…» y el cierre y la reapertura de la app.
5. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set G — Restaurar y lo que ocupa el historial

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2026-12-16: `.\pruebas -Completas 1a,1a2,1b,1c,1d,1e,1f,1g` (`pruebas-2026-12-16_105907`, 268 de 269: falló la prueba de «en uso» al leer, que estaba mal planteada) y `.\pruebas -Completas 1g` (`pruebas-2026-12-16_114341`, 261 de 261, la batería G con sus 11 pasos). Restaurar en dos pasos, pendiente aunque se cierre la app; ráfagas configurables por regla (`D-80`). Las casillas de la app, sin revisar a mano |
| **Historias** | [HU-1.17](../historias/F1/HU-1.17.md) Restaurar una versión anterior (M) · [HU-1.18](../historias/F1/HU-1.18.md) El historial ocupa solo lo que cambia (M) · [HU-1.25](../historias/F1/HU-1.25.md) Archivos en uso o que no dejan de cambiar (S) — 5 puntos |
| **Necesita de vosotros** | Un archivo abierto en Word (o en un programa que no permita borrarlo) |
| **Cargar** | Las historias · `arquitectura\` secciones 6.1.1, 6.4, 6.5, 6.6 · `INTERFAZ.md`, solo las fichas V-01, V-02, V-03 |

**Texto de arranque:**

> Set G de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.17.md`, `HU-1.18.md`, `HU-1.25.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. Restaurar usa la sustitución de TT-0.03 (temporal en la misma carpeta, `FileRenameInfoEx` con semántica POSIX) y, cuando hay que comprobar el disco, los **dos renombrados de `D-69`** con el diario de intenciones.

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. 19 versiones de un archivo de 40 MB con cambios de pocas líneas ocupan menos de 5 MB (TT-0.11 midió 2,7 MB); un archivo abierto en Word da "en uso" sin perder datos; una edición en disco aún no procesada no se destruye (DUD-38).
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `.\pruebas -Completas 1a,1a2,1b,1c,1d,1e,1f,1g` en verde: la batería `app\tests\fase1_set_g.rs` (`D-74`, unos 9 minutos), con restaurar, un cambio sin guardar que no se pierde, un documento restaurado como copia, un archivo abierto sin dejar borrarlo (también tras cerrar y abrir la app), el proceso muerto a mitad de restaurar en dos puntos, una ráfaga y una regla «nunca agrupar», 5 minutos de cambios sin parar, 40 MB con 19 versiones y el historial comparado con el disco.
5. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set H — Cambios hechos fuera de la app

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2026-12-16: `.\pruebas -Completas 1h` (`pruebas-2026-12-16_132834`), 278 de 278; batería H 11 pasos sin saltar (diario USN de `F:` en 5 ms; 100 000 archivos, lectura al arrancar en 291 ms). Decisiones en `D-81`. |
| **Historias** | [HU-1.19](../historias/F1/HU-1.19.md) Autoguardado: una versión cada diez minutos (S) · [HU-1.20](../historias/F1/HU-1.20.md) Archivos grandes: aviso y protección (M) · [HU-1.21](../historias/F1/HU-1.21.md) Recoger los cambios hechos con la app cerrada (M) — 5 puntos |
| **Necesita de vosotros** | Un programa que guarde cada pocos segundos (o el generador de las baterías) |
| **Cargar** | Las historias · `arquitectura\` secciones 6.1, 6.5, 6.12 · `INTERFAZ.md`, solo las fichas V-01, V-03, V-05, V-07 |

**Texto de arranque:**

> Set H de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.19.md`, `HU-1.20.md`, `HU-1.21.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. Autoguardado de 10 minutos (`D-36`). Cambios con la app cerrada: diario USN como atajo opcional, sin administrador, y escaneo completo como red de seguridad (TT-0.04).

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. Un programa que guarda cada 10 s durante una hora deja como mucho 6 versiones; un texto sobrescrito con la app cerrada conserva su versión anterior.
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set H2 — Refactorización visual de la app

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2026-12-16: `.\pruebas -Completas 1` (`pruebas-2026-12-16_190949`), 288 de 288, con las diez baterías de la fase 1; la H2 con sus 8 pasos (contraste AA en claro y en oscuro). Propuesta B · Técnico con la colocación revisada; lo que no funciona, oculto (`D-82`); guía en `docs\GUIA-ESTILO.md`. La revisión en la app, en claro y en oscuro, sin confirmar por el usuario. |
| **Historias** | [HU-1.55](../historias/F1/HU-1.55.md) Refactorización visual de la app, con modo oscuro y guía de estilo (L) — 3 puntos |
| **Necesita de vosotros** | Elegir entre 2 o 3 propuestas visuales antes de programar y revisar la app en el PC, en claro y en oscuro |
| **Cargar** | La historia · `D-82` · `arquitectura\` sección 9.8 (política de contenido) · `INTERFAZ.md`, apartados 1 a 3 y las fichas de las pantallas hechas (V-01, V-02, V-03, V-06, V-07, V-11, V-12, V-13) · `app\ui\` |

**Texto de arranque:**

> Set H2 de la fase 1. Lee `claude/estado-del-proyecto.md` y la historia `HU-1.55.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Usa la skill de diseño de interfaces (`frontend-design`). Antes de nada, dame el plan y cómo se verificará cada parte. Primero 2 o 3 propuestas visuales (ventana principal y un diálogo, en claro y en oscuro) para que elija; después, aplicar la elegida a todas las pantallas hechas hasta el set H, con modo oscuro según Windows, la guía de estilo en `docs\GUIA-ESTILO.md` y la accesibilidad revisada (`D-82`). Cambian el estilo y la distribución dentro de cada pantalla; no cambian los flujos, los textos ni lo que hace cada una.

**Cómo verificarlo:**

1. El usuario elige la propuesta antes de programar, y revisa en el PC cada casilla de "Cómo se comprueba en la app" de `HU-1.55`, en claro y en oscuro.
2. La batería `app\tests\fase1_set_h2.rs` (`D-74`): fichas de color de la guía, los dos modos completos, contraste AA calculado aparte, foco visible y sin estilos en línea. En el entorno de Claude, además, capturas de cada pantalla en los dos modos.
3. `.\pruebas -Completas 1` en verde (ninguna funcionalidad cambia).
4. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set I — Registro de actividad

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2026-12-17: `.\pruebas -Completas 1i,1h` (`pruebas-2026-12-17_123125`), 296 de 296, con la batería I (12 pasos), la de administrador (poco espacio en un disco virtual de 11 GB, 5 pasos) y la H otra vez (998 s; los 6 842 s del 2026-12-16 no se repiten, y el paso 7 se lleva 843 s, como está pensado). El millón de verdad, solo en el contenedor (1 000 003 entradas en 1,8 s). Decisiones en `D-83`. La revisión en la app, sin confirmar por el usuario. |
| **Historias** | [HU-1.36](../historias/F1/HU-1.36.md) Registro de actividad (M) · [HU-1.37](../historias/F1/HU-1.37.md) Verificar que el registro no se ha manipulado (M) · [HU-1.40](../historias/F1/HU-1.40.md) Aviso de poco espacio libre (S) — 5 puntos |
| **Necesita de vosotros** | Nada |
| **Cargar** | Las historias · `arquitectura\` secciones 6.1, 9.5 · `INTERFAZ.md`, solo las fichas V-01, V-05, V-13 |

**Texto de arranque:**

> Set I de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.36.md`, `HU-1.37.md`, `HU-1.40.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. El registro sigue la construcción de PROTOCOLO 5.3.1 (cuerpo con el ID completo del equipo, cadena que no vuelve a la génesis, puntos de control firmados con la identidad; también al cerrar cada pasada). Verificarlo cuesta 0,5 s por millón de entradas (TT-0.11).

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. La verificación del registro detecta una entrada alterada a mano.
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set J — Renombrar y mover

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2026-12-19: `.\pruebas -Completas 1j` (`pruebas-2026-12-19_124116`), 307 de 307, con la batería J (15 pasos en Windows: carpeta de 1 000 movida en 2,1 s, cambios con la app cerrada por el diario USN, nombres que Windows no deja escribir creados con `\\?\` y corregidos) y `limite_de_nombres` en NTFS; en el Mac, `limite_de_nombres` y los tests de `platform::organizar` en verde. Antes, tres arreglos de Windows (número de archivo en los tests de `core`, renombrar con `NtSetInformationFile`, aviso tardío del nombre de antes de un choque). Decisiones en `D-84`. La revisión en la app, sin confirmar por el usuario. |
| **Historias** | [HU-1.22](../historias/F1/HU-1.22.md) Renombrar y mover desde el Explorador sin perder el historial (M) · [HU-1.23](../historias/F1/HU-1.23.md) Renombrar, mover y crear carpetas desde la app (M) · [HU-1.24](../historias/F1/HU-1.24.md) Nombres que no valen en otros sistemas (S) — 5 puntos |
| **Necesita de vosotros** | Nada |
| **Cargar** | Las historias · `arquitectura\` secciones 6.2, 6.5, 6.10, 9.7 · `INTERFAZ.md`, solo las fichas V-01, V-02, V-05 |

**Texto de arranque:**

> Set J de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.22.md`, `HU-1.23.md`, `HU-1.24.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. Renombrados del Explorador detectados por `fs_id` (ESC-10). `name_key` con Unicode 15.1 sin distinguir mayúsculas (P-14). Confirmar el límite de 255 por componente de ruta en NTFS y en APFS (la tabla de límites lo tiene marcado "[V …]") y quitar la marca.

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. Renombrar y mover desde el Explorador conserva el historial (mismo `file_id`).
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set K — Papelera

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2026-12-22: `.\pruebas -Completas 1k,1e,1h,1j` (`pruebas-2026-12-22_105221`), 319 de 319, con la batería K (17 pasos en Windows: lo enviado desde la app, encontrado de verdad en `$Recycle.Bin`; carpeta de 500 archivos en una sola entrada en 0,18 s y restaurada en 0,85 s, cada archivo con su `file_id`; foto de 20 MB recuperada idéntica; lo borrado en el Explorador, a la papelera; A-15) y las baterías E, H y J adaptadas. Al probar en Linux, un arreglo de rendimiento: lo vivo se calcula quitando lo oculto (D-85). Decisiones en `D-85`. En el Mac (2026-12-22), `papelera_del_sistema` en verde: la parte en Swift (`FileManager.trashItem`) funciona. La revisión en la app, sin confirmar por el usuario. |
| **Historias** | [HU-1.26](../historias/F1/HU-1.26.md) Borrar desde la app y recuperar de la papelera (M) · [HU-1.27](../historias/F1/HU-1.27.md) Borrar desde el Explorador (S) · [HU-1.28](../historias/F1/HU-1.28.md) Borrar y restaurar una carpeta entera (M) — 5 puntos |
| **Necesita de vosotros** | Nada |
| **Cargar** | Las historias · `arquitectura\` secciones 6.5, 6.6, 6.10 · `INTERFAZ.md`, solo las fichas V-01, V-04 |

**Texto de arranque:**

> Set K de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.26.md`, `HU-1.27.md`, `HU-1.28.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. Papelera de texto en el almacén; de assets, en `whole\` (ARQ 6.1).

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. Borrar desde la app envía a la papelera y restaurar devuelve el archivo idéntico; borrar desde el Explorador un texto bajo el umbral se puede restaurar desde Atmosphere y un asset no, y así se indica.
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set L — Coherencia y cierres inesperados

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2026-12-22: `.\pruebas -Completas 1` (`pruebas-2026-12-22_203723`), 342 de 342, con las 14 baterías de la fase 1 sin pasos saltados y las dos de administrador. Batería L (10 pasos en Windows, 1 329 s): un bloque dañado señala solo la v1; 10 000 operaciones aleatorias en 483 s y todo coincide; el proceso muere en cada punto y 25 veces a ciegas, y al abrir (unos 8 s) todo correcto y nada desaparecido. Encontrado con la batería: la incorporación cortada entre lotes, que ahora lleva la intención `incorporar`. Decisiones en `D-86`. En el Mac, todas las pruebas en verde (2026-12-23, según el usuario). La revisión en la app, sin confirmar por el usuario. |
| **Historias** | [HU-1.42](../historias/F1/HU-1.42.md) Comprobar la coherencia de una carpeta compartida (M) · [HU-1.43](../historias/F1/HU-1.43.md) Recuperarse de un cierre inesperado (L) — 5 puntos |
| **Necesita de vosotros** | Tiempo de máquina: la prueba de apagado y la de coherencia son largas |
| **Cargar** | Las historias · `arquitectura\` secciones 6.1.1, 6.4 · `INTERFAZ.md`, solo las fichas V-13 |

**Texto de arranque:**

> Set L de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.42.md`, `HU-1.43.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. La herramienta de coherencia (HU-1.42) es la que verifica todas las historias de robustez: se hace antes que el resto de las de protección. La prueba de apagado mata el proceso en cada paso, también **entre los dos renombrados de `D-69`**, y al arrancar se borran los temporales `*.atm-sust-*.tmp` y se sellan los paquetes que quedaron sin sellar (TT-0.03, TT-0.05).

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. Tras 10 000 operaciones aleatorias, un escaneo completo confirma que catálogo y disco coinciden y que cada versión es recuperable; matar el proceso en cada paso, en bucle, deja siempre disco y catálogo coincidiendo al arrancar; dañar un bloque se detecta y solo afecta a las versiones que lo usan.
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set M — Añadir archivos y fotos

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2026-12-24: `.\pruebas -Completas 1m,1h` (`pruebas-2026-12-23_233137`), 339 de 339, con la batería M (14 pasos en Windows, ninguno saltado, 355 s): copias idénticas y con su fecha, una carpeta de 302 archivos en 0,74 s y una sola entrada, 1,1 GB cancelado a mitad sin dejar nada, los choques con cada respuesta y el proceso muerto en 15 puntos. Las demás baterías de la fase 1 y las de administrador, en verde en la pasada anterior (`pruebas-2026-12-23_100316`, 352 de 354: falló la M, por la propia prueba, y la H, con unos 20 min sin actividad en el equipo; repetidas aquí). Después de esa pasada solo cambiaron la prueba de la M y `app::nucleo::anadir` (reintentos por el antivirus). Arreglo del set J: arrastrar dentro de la lista, rehecho con eventos del puntero. Decisiones en `D-87`. Sin probar todavía en el Mac. La revisión en la app (arrastrar, selector, miniaturas), sin confirmar por el usuario. |
| **Historias** | [HU-1.29](../historias/F1/HU-1.29.md) Añadir archivos a la carpeta compartida desde la app (S) · [HU-1.30](../historias/F1/HU-1.30.md) Foto con el mismo nombre y distinto contenido (M) · [HU-1.31](../historias/F1/HU-1.31.md) Foto que ya está en la carpeta compartida con otro nombre (M) — 5 puntos |
| **Necesita de vosotros** | Fotos de prueba |
| **Cargar** | Las historias · `arquitectura\` secciones 6.9, 6.12 · `INTERFAZ.md`, solo las fichas V-01 |

**Texto de arranque:**

> Set M de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.29.md`, `HU-1.30.md`, `HU-1.31.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. Colisiones de assets (6.9): sustituir, conservar ambas u omitir, con "aplicar a todos".

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. Añadir una foto distinta con un nombre ya usado pregunta; "sustituir" deja la anterior en la papelera y "conservar ambas" deja las dos; una foto cuyo contenido ya existe con otro nombre se detecta.
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set N — Viaje en el tiempo

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2026-12-25, junto con el set O. Batería N (10 pasos, ninguno saltado) en `pruebas-2026-12-24_183554` y `pruebas-2026-12-25_013357`: listar 1 000 elementos con 100 000 entradas y 500 000 cambios, 81 ms el peor de 60 momentos (límite, 200 ms); 78 parejas de momentos iguales a las calculadas a mano; el proceso muerto al sacar un archivo de la papelera como estaba. Todas las demás baterías de la fase 1 y las dos de administrador, en verde en `pruebas-2026-12-24_184214` (17 de 19: fallaron la A y la N por las propias pruebas, corregidas y repetidas en `pruebas-2026-12-25_013357`, 351 de 351, con los tests rápidos; la app no cambió entre medias). Todo con `.\pruebas -Suave`. Sin probar todavía en el Mac. La revisión en la app, sin confirmar por el usuario. Decisiones en `D-88`. |
| **Historias** | [HU-1.33](../historias/F1/HU-1.33.md) Ver la carpeta compartida como estaba en el pasado (L) · [HU-1.34](../historias/F1/HU-1.34.md) Comparar dos momentos de la carpeta compartida (M) — 5 puntos |
| **Necesita de vosotros** | Nada |
| **Cargar** | Las historias · `arquitectura\` secciones 6.8 · `INTERFAZ.md`, solo las fichas V-14 |

**Texto de arranque:**

> Set N de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.33.md`, `HU-1.34.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. La consulta "qué cambió entre dos revisiones" ya tiene su índice (`entry_revs_seq`, esquema 2). TT-0.11 midió 3,2 ms para listar una carpeta de 1 000 hijos en cualquier revisión con 100 000 entradas y 500 000 cambios.

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. Con 100 000 entradas y 500 000 cambios, listar una carpeta de 1 000 hijos en cualquier revisión tarda menos de 200 ms.
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set O — Lo que no se conserva, protegidos y dejar de compartir

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2026-12-25, junto con el set N. Batería O (13 pasos, ninguno saltado) en `pruebas-2026-12-24_183554` y `pruebas-2026-12-24_184214`: lo que no se conserva se dice, la carpeta del pasado se restaura aparte, lo protegido pide confirmación y una carpeta que se dejó de compartir vuelve con su historial, también si cambió de nombre (NTFS). Todas las demás baterías de la fase 1 y las dos de administrador, en verde en `pruebas-2026-12-24_184214` (17 de 19: fallaron la A y la N por las propias pruebas, corregidas y repetidas en `pruebas-2026-12-25_013357`, 351 de 351, con los tests rápidos; la app no cambió entre medias). Todo con `.\pruebas -Suave`. Sin probar todavía en el Mac. La revisión en la app, sin confirmar por el usuario. Arreglo del set G: restaurar una versión sobre un archivo sin copia ya no pierde lo que había. Decisiones en `D-88` (HU-1.35) y `D-89`. |
| **Historias** | [HU-1.32](../historias/F1/HU-1.32.md) Foto sobrescrita desde el Explorador (S) · [HU-1.35](../historias/F1/HU-1.35.md) Contenido no conservado en el pasado (S) · [HU-1.38](../historias/F1/HU-1.38.md) Marcar archivos y carpetas como protegidos (S) · [HU-1.11](../historias/F1/HU-1.11.md) Dejar de compartir una carpeta y reanudar (S) — 4 puntos |
| **Necesita de vosotros** | Nada |
| **Cargar** | Las historias · `arquitectura\` secciones 6.5, 6.6, 6.7, 6.8, 6.9, 6.10 · `INTERFAZ.md`, solo las fichas V-02, V-03, V-05, V-07, V-14 |

**Texto de arranque:**

> Set O de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.32.md`, `HU-1.35.md`, `HU-1.38.md`, `HU-1.11.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. Lo que no se conserva (`storage = none`) se ve como tal; dejar de compartir conserva el historial (PA-09).

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. Sobrescribir un asset desde el Explorador queda registrado como sustitución no recuperable.
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set P — Freno y disco desconectado

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2026-12-30, junto con el set Q, en `pruebas-2026-12-29_225427` (`.\pruebas -Suave -Completas 1`: 408 de 408, las 19 baterías de la fase 1 y las de administrador, ningún paso saltado). Batería P, 14 pasos: el freno avisa con la lista exacta y restaura lo eliminado; una carpeta que falta, se mueve o la sustituye otra nunca cuenta como borrado. La de administrador, 5 pasos con un disco virtual NTFS que se desconecta, vuelve en otra letra y se expulsa. Arreglos encontrados por el camino: la vigilancia no se podía parar si la carpeta se había movido, un borrado falso al quitar y poner la carpeta muy deprisa, y «No se encuentra» con la carpeta ya de vuelta. Sin confirmar por el usuario: la revisión en la app y un disco externo de verdad. Sin probar en el Mac. Decisiones en `D-90` y `D-91`. |
| **Historias** | [HU-1.39](../historias/F1/HU-1.39.md) Freno de seguridad ante cambios masivos (M) · [HU-1.41](../historias/F1/HU-1.41.md) Disco desconectado o carpeta movida (M) — 4 puntos |
| **Necesita de vosotros** | Un disco externo para desconectar |
| **Cargar** | Las historias · `arquitectura\` secciones 6.5, 6.7 · `INTERFAZ.md`, solo las fichas V-01, V-07, V-10 |

**Texto de arranque:**

> Set P de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.39.md`, `HU-1.41.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. Freno de 100 en 5 minutos (`D-44`), en modo aviso para el origen disco. Un disco desconectado nunca se interpreta como borrado (PA-10).

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. Borrar el 50 % de una carpeta desde el Explorador dispara el freno.
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set Q — Avalancha y abrir archivos

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2026-12-30, junto con el set P, en `pruebas-2026-12-29_225427` (408 de 408). Batería Q, 11 pasos: 50 000 archivos (1 GB) en la lista 2,3 s después de terminar la copia; mientras tanto, lo que pide la ventana responde en 0,21 s como mucho (p95) y la pausa más larga es de 1,67 s; con 102 000 cambios seguidos, lista y disco coinciden y no se pierde ningún aviso; seis muertes a mitad, sin faltar ni sobrar nada; abrir archivos y «Mostrar en el Explorador», de verdad en Windows. Límite aceptado por el usuario: con esos 102 000 cambios seguidos la ventana se para a veces unos 4 s (4,12 s en esta pasada), y ahí la batería solo falla con 10 s o más (`D-94`). Sin confirmar por el usuario: un zip grande y abrir un texto, una foto y un vídeo en la app. Sin probar en el Mac. Decisiones en `D-92`, `D-93` y `D-94`. |
| **Historias** | [HU-1.44](../historias/F1/HU-1.44.md) Aguantar una avalancha de cambios (L) · [HU-1.53](../historias/F1/HU-1.53.md) Abrir archivos desde la app (S) — 4 puntos |
| **Necesita de vosotros** | Tiempo de máquina y unos 2 GB libres |
| **Cargar** | Las historias · `arquitectura\` secciones 6.4.1, 6.16 · `INTERFAZ.md`, solo las fichas V-01, V-02, V-12 |

**Texto de arranque:**

> Set Q de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.44.md`, `HU-1.53.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. La avalancha se mide con la tormenta de TT-0.11 (`platform/tests/fase0_set_i.rs`) adaptada al reconciliador real; los datos de partida son 29 s y 3,8-5,2 ms (p95) con pausas aisladas que el set E habrá investigado.

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. 50 000 archivos (1 GB) descomprimidos dejan el catálogo al día en menos de 3 minutos y la interfaz responde en menos de 1 s (p95); tras 200 000 eventos, catálogo y disco coinciden sin esperar al escaneo periódico.
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set R — Barra de estado, avisos y búsqueda

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2026-12-30, en `pruebas-2026-12-30_124030` (397 de 397, con las baterías R e I y la de administrador; nada saltado). Batería R, 9 pasos, con 100 000 archivos: 17 búsquedas distintas dan exactamente lo que hay en el disco; la búsqueda tarda 46 ms de media y 72 ms de p95, 192 ms contando la espera de la ventana; las notificaciones llegan al centro de notificaciones de Windows con su texto exacto. El aviso de poco espacio, con un disco casi lleno de verdad. Sin confirmar por el usuario: el recorrido a mano en la app. En el Mac no hay notificaciones del sistema ni espacio libre del disco. Decisión en `D-95`. |
| **Historias** | [HU-1.46](../historias/F1/HU-1.46.md) Notificaciones, barra de estado e indicadores (M) · [HU-1.45](../historias/F1/HU-1.45.md) Buscar por nombre (M) — 4 puntos |
| **Necesita de vosotros** | Nada |
| **Cargar** | Las historias · `arquitectura\` secciones 6.14 · `INTERFAZ.md`, solo las fichas V-01, V-15 |

**Texto de arranque:**

> Set R de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.46.md`, `HU-1.45.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. La barra de estado muestra siempre el espacio de la carpeta actual (`D-70`).

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. Las notificaciones dejan rastro en la actividad; la barra de estado da archivos y gestión de la carpeta actual.
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set S — Deshacer y segundo plano

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2027-01-01, en `pruebas-2027-01-01_113516` (404 de 404, con la batería S; nada saltado); la J, en `pruebas-2026-12-31_154452`. Batería S, 11 pasos, con la app de verdad en su proceso: 20 veces `Ctrl+Z` y el disco vuelve a cada momento byte a byte; con la ventana cerrada la app pasa de 394 a 60 MB y sigue guardando versiones (2,1 s); abrirla otra vez enseña la que ya había. Encontró un fallo del set J en Windows (cambiar solo mayúsculas dejaba el archivo dos veces en la lista), arreglado con tres pruebas rápidas. La propia prueba miraba mal si había ventana y se corrigió. Sin confirmar por el usuario, a mano: el menú del icono, la pregunta de «Salir» con algo a medias y reiniciar con «abrir con Windows». En el Mac no se abre con el equipo. Decisión en `D-96`. |
| **Historias** | [HU-1.47](../historias/F1/HU-1.47.md) Deshacer la última acción (M) · [HU-1.48](../historias/F1/HU-1.48.md) Seguir funcionando al cerrar la ventana (M) — 4 puntos |
| **Necesita de vosotros** | Nada |
| **Cargar** | Las historias · `arquitectura\` secciones 6.13, 6.15 · `INTERFAZ.md`, solo las fichas V-01, V-13, V-15 |

**Texto de arranque:**

> Set S de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.47.md`, `HU-1.48.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. Deshacer solo lo hecho desde la app (`D-50`). Segundo plano y arranque con el equipo (`D-48`).

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. Cerrar la ventana deja la app en segundo plano y sigue registrando versiones.
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set T — Inactividad y ayuda

| | |
|---|---|
| **Estado** | hecho |
| **Cerrado** | 2027-01-01, en `pruebas-2027-01-01_131608` (413 de 413, con las baterías S y T). Batería T, 8 pasos, con la app de verdad en su proceso y 1 y 2 minutos puestos en Ajustes: con archivos cambiando o con la ventana abierta no se cierra; sin nada que hacer, a los 125 s del último cambio y a los 121 s de cerrar la ventana, en orden; al volver recoge lo que cambió. Saltado en Windows: pulsar los dos botones de la notificación, que una prueba no puede (en Linux, con las notificaciones escritas en un archivo, pasa). Los 5 y 20 minutos de verdad, comprobados en Linux (302 y 1 204 s). La batería encontró que se cerraba hasta 2 s antes de tiempo; arreglado. **Pendiente del usuario:** los botones, a mano, y en Windows la prueba extensa (`-Completas 1t -Extensas`). En el Mac no hay cierre: todavía no hay notificaciones. Decisión en `D-97`. |
| **Historias** | [HU-1.49](../historias/F1/HU-1.49.md) Aviso y cierre por inactividad (M) · [HU-1.52](../historias/F1/HU-1.52.md) Ayuda dentro de la app (S) — 3 puntos |
| **Necesita de vosotros** | Nada |
| **Cargar** | Las historias · `arquitectura\` secciones 6.13 · `INTERFAZ.md`, solo las fichas V-13, V-15 |

**Texto de arranque:**

> Set T de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.49.md`, `HU-1.52.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. Aviso a los 5 minutos de inactividad y cierre a los 20, modificable (`D-48`, A-41).

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. Activado en Ajustes (de fábrica no se cierra nunca, `D-97`), con la ventana cerrada y sin actividad, avisa a los 5 minutos y se cierra a los 20 (`-Extensas`).
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `python scripts\comprobar_referencias.py` sin fallos.

---

### Set U — Teclado y accesibilidad

| | |
|---|---|
| **Estado** | pendiente |
| **Historias** | [HU-1.50](../historias/F1/HU-1.50.md) Usar la app con el teclado (M) · [HU-1.51](../historias/F1/HU-1.51.md) Lector de pantalla, contraste y tamaño de texto (M) — 4 puntos |
| **Necesita de vosotros** | El Narrador de Windows |
| **Cargar** | Las historias · `INTERFAZ.md`, solo las fichas V-01, V-13, V-15 |

**Texto de arranque:**

> Set U de la fase 1. Lee `claude/estado-del-proyecto.md` y las historias `HU-1.50.md`, `HU-1.51.md`; carga solo lo que dice la fila "Cargar" de este set en `docs\backlog\planes\FASE-1.md`. Repositorio en F:\Atmosphere; no ejecutes git. Antes de nada, dame el plan y cómo se verificará cada parte. INTERFAZ.md, sección 8.

**Cómo verificarlo:**

1. Cada casilla de "Cómo se comprueba en la app" de las historias del set, hecha en el PC.
2. Todo se puede hacer con el teclado; el Narrador lee cada estado con su texto, no solo con el color.
3. `.\pruebas` en verde, con los tests nuevos de cada historia (`D-57`).
4. `python scripts\comprobar_referencias.py` sin fallos.

---

## 5. Cómo verificar la fase completa

La fase 1 está terminada cuando se cumple todo esto (criterios de salida de FASES-DESARROLLO.md, fase 1):

| Criterio | Set |
|---|---|
| Diez modificaciones desde el editor crean diez versiones recuperables con su huella; guardar sin cambios no crea versión | E |
| 19 versiones adicionales de un archivo de 40 MB con cambios de pocas líneas ocupan menos de 5 MB | G |
| Dañar un bloque se detecta al reconstruir y solo afecta a las versiones que lo usan | L |
| Un texto sobrescrito con la app cerrada conserva su versión anterior | H |
| Colisiones de fotos: preguntar, sustituir, conservar ambas; contenido ya existente con otro nombre | M |
| Un documento por encima del umbral no se duplica y sigue creando versiones desde la app | H |
| Compartir una carpeta de Office y PDF no hace crecer el historial (`D-58`) | C |
| Un documento con más de 10 versiones conserva las 10 últimas (`D-59`) | F |
| Sobrescribir un asset desde el Explorador queda registrado como no recuperable | O |
| Renombrar y mover desde el Explorador conserva el historial | J |
| Papelera desde la app y desde el Explorador (DUD-05) | K |
| Análisis al compartir: `.ssh`, enlace que apunta fuera, Defender; plantilla con `node_modules` | D |
| Un programa que guarda cada 10 s durante una hora deja como mucho 6 versiones | H |
| Una propuesta simulada sobre una edición no procesada no la destruye (DUD-38, `D-69`) | G |
| Prueba de apagado en bucle y prueba de coherencia con 10 000 operaciones | L |
| Sustituir un archivo abierto en otro programa no pierde datos y muestra "en uso" | G |
| Indexar 50 000 archivos y 20 GB termina y se puede interrumpir y reanudar | C |
| Diferencias en UTF-8, UTF-16 y con finales de línea mezclados | F |
| La verificación del registro detecta una entrada alterada a mano | I |
| Borrar el 50 % de una carpeta desde el Explorador dispara el freno | P |
| Objetivos de rendimiento de la fase 1 (tabla de límites): tormenta, fase corta, indexación A y B, escaneo, pérdida de eventos, viaje en el tiempo, almacén con cambios pequeños | Q, E, C, N, G |

Además: el tablero marca la fase 1 al 100 %, `.\pruebas -Modo Completas -Fase 1` en verde, la integración continua en verde y la arquitectura recoge lo aprendido (con su versión subida).
