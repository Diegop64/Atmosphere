# Atmosphere — Guía de estilo de la ventana

| | |
|---|---|
| **Estado** | v1.9 (set H2 de la fase 1, 2026-12-16, `D-82`, HU-1.55; ampliada en los sets I, `D-83`, J, `D-84`, K, `D-85`, L, `D-86`, M, `D-87`, N y O, `D-88` y `D-89`, P, `D-90` y `D-91`, Q, `D-93`, y R, `D-95`) |
| **Dónde vive** | `app/ui/estilo.css` (las fichas, al principio); esta guía explica cómo se usan |
| **Lo comprueba** | `app/tests/fase1_set_h2.rs` (fichas, modo oscuro, contraste, foco, sin estilos en línea) |
| **Se apoya en** | [INTERFAZ.md](INTERFAZ.md) (qué hay en cada pantalla y sus textos) · ARQ 9.8 (política de contenido de la ventana) |

## 1. La dirección

**B · Técnico**, elegida por el usuario entre tres propuestas el 2026-12-16. Es densa como un buen gestor de archivos, con cifras alineadas, líneas finas y un verde azulado para lo que se pulsa. Las versiones de cada archivo se ven como una barrita.

Lo que más importa es la **colocación**: menús claros, cada cosa en su sitio y la misma forma en todas las pantallas. El color va después.

Cada pantalla nueva (sets I a U) se hace con esta guía y sus fichas. Si una pantalla necesita algo que la guía no tiene, se añade aquí primero: una ficha o un componente. Nunca se pone un valor suelto en la hoja.

## 2. Colocación (lo que siempre está igual)

```
┌ Menús: Archivo · Ver · Carpeta · Ir · Ayuda (solo lo que funciona) ───────────┐
├ ← → ↑  Ruta › actual        [ Buscar ]                           [Tareas ①] ┤
├────────────────┬───────────────────────────────────────────┬──────────────────┤
│ CARPETAS       │ Título de la vista            [acciones]  │ Panel (solo en   │
│ COMPARTIDAS    │ Dónde estás, en una línea                 │ explorador e     │
│ ▌Proyectos   ✓ │───────────────────────────────────────────│ historial)       │
│  Notas       ✓ │ (barra de botones de la vista, si tiene)  │ Nombre           │
│ [+ Añadir …]   │ NOMBRE ↑      ESTADO   …        VERSIONES │ estado · tipo    │
│                │ ▌fila seleccionada                ▬▬▬  7  │ [Acción principal]│
│ VISTAS         │  fila                             ▬▬  13  │ ETIQUETA         │
│  Tareas      ① │                                           │ clave   valor    │
│────────────────│                                           │                  │
│ Ajustes y estado                                           │                  │
│ ✓ Todo bien    │                                           │                  │
├────────────────┴───────────────────────────────────────────┴──────────────────┤
│ 7 elementos · Proyectos: archivos 141 MB · gestión 11 MB (7,8 %)  Red: … │
└───────────────────────────────────────────────────────────────────────────────┘
```

1. **Lo que todavía no funciona no se muestra.** Esto vale para menús, barra lateral, pestañas y ajustes (`D-82`). Cada set añade sus entradas cuando las hace. En los menús, una entrada sin acción (`["Texto", "Atajo"]`) o con `PROX` no sale. Una con acción `undefined` funciona pero no ahora, por ejemplo con nada seleccionado, y sale apagada.
2. **Barra superior:**
   - A la izquierda, la navegación y la ruta.
   - En el centro, el buscador.
   - A la derecha, solo lo que funciona (hoy, **Tareas** con su número). La red va en la barra de estado.
3. **Barra lateral:**
   - Arriba, «Carpetas compartidas»: cada carpeta con su estado y debajo el botón de añadir, con borde de rayas.
   - Luego, «Vistas».
   - Abajo, fijos: «Ajustes y estado» y su resumen.
4. **Cabecera de vista** (`cabeceraVista(título, sub, …acciones)` en `main.js`):
   - Título de 20 px.
   - Una línea de dónde estás (`.cv-sub`).
   - Las acciones de la vista a la derecha.
   - Si la vista se cierra, la ✕ va al final de las acciones.

   La llevan el explorador, el historial, la comparación, Tareas, los ajustes de la carpeta y Ajustes y estado.
5. **Barra de botones de la vista**, debajo de la cabecera (`.his-acciones`): lo de consultar a la izquierda y lo que cambia algo a la derecha, separado con `.separa`.
6. **Panel derecho:**
   - Solo donde hay algo que seleccionar: explorador, historial y comparación.
   - Orden: nombre (15 px), estado y tipo, la acción principal (botón `primario`), y después bloques con etiqueta en mayúsculas (`h3`) y pares clave-valor.
   - Bajo 1180 px de ancho se oculta solo (INTERFAZ 8.4).
7. **Ajustes:** pestañas arriba (`.pestanas-ajustes`), igual en los de la app y en los de la carpeta. El contenido empieza por sus datos, sin repetir el nombre de la pestaña.
8. **Tablas:**
   - Cabecera con etiquetas en mayúsculas y filas de 28 px con línea fina.
   - Cifras alineadas a la derecha y con `tabular-nums`.
   - Lo seleccionado lleva fondo `--acento-suave` y una raya de 2 px de `--acento` a la izquierda.

## 3. Fichas

### Color

Cada color tiene un **papel**, nunca un tono suelto. El modo oscuro (`@media (prefers-color-scheme: dark)`, según el ajuste de Windows) cambia solo los valores y tiene exactamente las mismas fichas.

| Ficha | Papel | Claro | Oscuro |
|---|---|---|---|
| `--fondo` | Detrás de todo | `#FAFAFA` | `#15171A` |
| `--superficie` | Zona central, panel, menús, diálogos | `#FFFFFF` | `#1C1F23` |
| `--superficie-2` | Barra lateral, cajas secundarias | `#F4F5F6` | `#181A1E` |
| `--sobre` | Fila o botón bajo el puntero | `#EEF0F2` | `#262A30` |
| `--borde` | Separación de zonas | `#D9DCE0` | `#30353B` |
| `--borde-suave` | Líneas entre filas | `#ECEEF0` | `#262A30` |
| `--borde-control` | Borde de campos y botones secundarios | `#7A818B` | `#6B737D` |
| `--texto` | Texto | `#15181C` | `#E6E8EB` |
| `--tenue` | Texto secundario, etiquetas | `#5A616B` | `#9AA3AE` |
| `--apagado` | Texto deshabilitado (sin mínimo de contraste) | `#8C939C` | `#6B737D` |
| `--acento` | Lo que se pulsa, lo seleccionado, el foco | `#0B6E76` | `#4FC6CF` |
| `--sobre-acento` | Texto encima del acento | `#FFFFFF` | `#08282B` |
| `--acento-suave` | Fondo de lo seleccionado | `#E3F2F3` | `#173338` |
| `--bien`, `--bien-fondo` | Al día, todo bien, líneas añadidas | `#1A7333`, `#E8F5EC` | `#5BD27A`, `#16301F` |
| `--aviso`, `--aviso-fondo`, `--aviso-borde` | En uso, cambia sin parar, avisos | `#8A5300`, `#FFF4D6`, `#E8C66B` | `#E9B949`, `#2E2610`, `#5C4A1A` |
| `--peligro`, `--peligro-fondo`, `--peligro-borde` | Errores, líneas quitadas | `#B42318`, `#FDECEA`, `#F0B4AD` | `#FF8A80`, `#3A1C1A`, `#6B2D28` |
| `--rayado-1`, `--rayado-2` | Hueco en las diferencias | `#F6F7F8`, `#ECEEF0` | `#1F2226`, `#262A30` |
| `--velo`, `--sombra` | Detrás de los diálogos, sombra de menús | negro al 40 % y 16 % | negro al 55 % y 45 % |

**Parejas** (las que comprueba la batería; si se añade una combinación nueva, se añade aquí y en `PAREJAS` de `fase1_set_h2.rs`):

| Texto o borde | Sobre | Mínimo |
|---|---|---|
| `--texto` | fondo, superficie, superficie-2, sobre, acento-suave, aviso-fondo, peligro-fondo, bien-fondo | 4,5:1 |
| `--tenue` | fondo, superficie, superficie-2, sobre, acento-suave | 4,5:1 |
| `--acento` | fondo, superficie, superficie-2, acento-suave | 4,5:1 |
| `--sobre-acento` | acento | 4,5:1 |
| `--bien` | superficie, superficie-2, bien-fondo | 4,5:1 |
| `--aviso` | superficie, aviso-fondo | 4,5:1 |
| `--peligro` | superficie, peligro-fondo | 4,5:1 |
| `--borde-control` | fondo, superficie, superficie-2 | 3:1 |

**Nunca solo el color:**
- Cada estado lleva palabra («Al día», «En uso») o signo («✓», «(!)»).
- Lo seleccionado lleva, además del fondo, la raya de la izquierda.
- Las diferencias llevan + y −.

### Letra

Segoe UI (en Windows 11, Segoe UI Variable). Para huellas, patrones y diferencias, Cascadia Mono (o Consolas). Son **cuatro tamaños**, más uno pequeño para la barra de estado:

| Ficha | Tamaño | Para |
|---|---|---|
| `--t-titulo` | 20 px, semi-negrita | Título de cada vista, de diálogos y asistentes |
| `--t-seccion` | 15 px, semi-negrita | Secciones de ajustes, nombre en el panel |
| `--t-texto` | 13 px | Todo el texto |
| `--t-etiqueta` | 11 px, semi-negrita, mayúsculas con espaciado | Cabeceras de tabla, grupos de la barra lateral, bloques del panel, insignias |
| `--t-pequeno` | 12 px | Barra de estado, atajos de los menús, cifras de diferencias |

El interlineado es 1,4 (1,5 en párrafos de diálogos). Las cifras que se comparan llevan `font-variant-numeric: tabular-nums` y van a la derecha. Los signos de los botones de icono (← → ↑ ✕) van a 15 px.

### Espacio, forma y movimiento

- **Espacio:** múltiplos de 4 (`--e1` a `--e6`: 4, 8, 12, 16, 20, 24 px). Lo relacionado va más junto que lo que no lo está, y los grupos se separan con espacio antes que con líneas.
- **Márgenes de las vistas:** 20 px a los lados (`--e5`).
- **Alturas:** filas de tabla de 28 px (`--fila`) y controles de 28 px (`--control`). Ninguna zona de clic baja de 24 × 24 px (la flecha de desplegar, 24 × 24).
- **Radios:** 4 px (`--radio`) en botones, campos y cajas; 6 px (`--radio-grande`) en menús y diálogos.
- **Movimiento:** 150 ms como mucho (`--movimiento`), y ninguno si Windows pide reducirlo.

## 4. Componentes

| Componente | Clase | Cuándo |
|---|---|---|
| Botón principal | `primario` | Una por vista o diálogo: la acción que termina la tarea («Historial», «Entendido», «Añadir carpeta compartida…») |
| Botón secundario | `secundario` | El resto de acciones |
| Botón de texto | `boton-texto` | Acciones dentro de una línea de texto o de una tabla («Editar», «Quitar», «Cómo activarlo») |
| Cabecera de vista | `cabecera-vista` (`cabeceraVista`) | Arriba de cada vista |
| Pestañas | `pestanas`, `pestanas-ajustes` | Secciones de un mismo sitio (ajustes) |
| Filtros | `filtro` | Elegir qué se ve de una lista (Tareas) |
| Tabla de archivos o versiones | `tabla`, `fila`, `celda`; `his-tabla`, `his-fila` | Listas que se ordenan y seleccionan |
| Tabla de registro | `act-tabla`, `act-fila` (`.aviso`, `.con-carpeta`) | Listas por fecha que se filtran y se seleccionan (Actividad); las filas de aviso llevan `aviso-fondo` y «(!)» |
| Barra de filtros | `act-filtros`; etiquetas `act-etiquetas`, `act-etiqueta` con ✕ | Filtros de una lista larga, con los activos como etiquetas que se quitan |
| Resultado de una comprobación | `act-resultado` (`.bien`, `.peligro`) | Lo que dice una acción que comprueba algo, encima de la lista |
| Aviso en el panel | `panel-aviso` (`aviso-titulo`) | Qué pasó y qué se puede hacer, en el detalle de una entrada de aviso o de un elemento que necesita atención (V-02-E18: «Nombre no válido en otros equipos» con «Renombrar a "x"») |
| Tabla de la papelera | `pap-tabla`, `pap-fila` (`nivel-N`, `.no-recuperable`), `pap-desplegar`; `pap-acciones` | Lo que se puede recuperar (V-04): las carpetas se despliegan con ▸/▾ (y `→`/`←`); lo que no se puede recuperar lleva el texto de «¿Se puede recuperar?» en el color de aviso, nunca solo el color |
| Ver como estaba | `pas-franja` (borde entero y raya de 4 px a la izquierda: el modo se nota por la forma), `pas-selector` con `pas-momento`, línea de tiempo `pas-linea` (marcas `marca-0` a `marca-4` por altura y un mando), `pas-tabla`, `pas-fila` (`.estado-…`) | La carpeta en un momento pasado (V-14.a). «Contenido no conservado» lleva «(!)» delante, nunca solo el color |
| Comparar dos momentos | `mom-resumen` (con `filtro`), `mom-tabla`, `mom-fila` | Las diferencias de V-14.b; cada número del resumen filtra |
| Aprobaciones | `apr-tarjeta` (`.activa`: raya de 4 px a la izquierda y «(!)»), `apr-cambios` (tabla sencilla que se desplaza), `apr-resueltas` (plegado) | Lo que espera una decisión del dueño (V-10) |
| Menú contextual | `menu-lista contextual` | El mismo aspecto que los menús de arriba, junto al ratón o bajo la fila (`--menu-x`, `--menu-y`, que pone `main.js`). Solo entradas que se pueden usar; flechas, Inicio, Fin y Esc |
| Carpeta que no está | `vacio-central falta` | Ocupa el sitio de la lista: título, qué pasa y hasta tres botones (EE-08). No se repinta mientras no cambie, para no perder el foco |
| Protegido | `etiqueta protegido` junto al nombre; `tabla-simple protegidos` en los ajustes | EA-06 y V-07-E14 |
| Comprobar la carpeta | `tabla-simple coherencia` (dos columnas: Ruta o Archivo · Qué no coincide o Versión y motivo), `ruta-larga` (corta con «…» y la ruta entera en la descripción emergente); la `barra` de avance de la preparación | El resultado de «Comprobar carpeta» (V-07-E23, V-13-E06): «✓» o «(!)» delante, nunca solo el color; una versión dañada sale «Dañada» en el color de aviso y con la explicación en el panel |
| Nombre en la fila | `campo-nombre`, `error-nombre` | Renombrar en la lista (`F2`): el campo ocupa el nombre y el error, con su propuesta, sale debajo (A-12) |
| Notificación | `notificacion` | Lo que acaba de pasar, abajo a la derecha, con «Deshacer» si se puede (V-15-E05). Como mucho tres. Se va sola a los 6 s; la de algo que no se puede recuperar (A-15), a los 12 s y con «Ver en la actividad»; la del freno (`importante`), a los 20 s. Con el ratón encima no se va |
| Resultados de una búsqueda | `resultados` | La lista, con «Ubicación» en vez de «Estado» y lo buscado marcado con `mark` (fondo, negrita y subrayado: no solo color). Si la ubicación no cabe se corta por delante: la última carpeta se ve siempre |
| Opción de ajustes | `opcion-ajuste` | Casilla con su texto y, debajo, qué cambia al ponerla. Se guarda al momento y lo dice («Guardado.») |
| Icono junto al reloj | `bandeja.rs` | El de la app a 32 px; abajo a la derecha, un aro si hay algo en marcha o un disco con «!» si hay algo que revisar. Se distinguen por la forma, no solo por el color |
| Anillo de avance | `anillo` | En «Tareas», mientras hay algo en curso; `girando` si no se sabe cuánto falta |
| Barra de avance pequeña | `barra-mini` | En la barra de estado, junto a la tarea en curso |
| Arrastrar | `cortada`, `destino` | Lo cortado (`Ctrl+X`) se ve apagado; el sitio donde se suelta, con borde de puntos del acento |
| Tabla sencilla | `tabla-simple`, `ts-fila` | Datos de solo lectura (discos, espacio por carpeta, registro) |
| Clave-valor | `linea` (`linea()`) | Detalles en el panel y en los ajustes |
| Etiqueta | `etiqueta` | Marcas cortas («Actual») |
| Insignia | `insignia`, `cuenta` | Números que piden atención (Tareas) |
| Barra | `barra` + `barra-relleno pN`; `barra-ocupacion`; `barra-v ancho-N` | Progreso; archivos frente a gestión; versiones de cada fila |
| Franja | `franja`, `franja-carpeta` | Avisos de toda la ventana o de la carpeta abierta |
| Nota | `his-nota` (`.aviso`) | Un aviso dentro de una vista |
| Diálogo | `dialogo-caja`; `confirmar()` | Preguntas y avisos que piden respuesta |

**Estados:** cada vista tiene pensados el vacío (por qué está vacío y qué hacer), el de carga, el de error (qué ha pasado y cómo seguir, junto a lo que falló) y el de sin datos.

## 5. Reglas técnicas

- **Sin estilos en línea.** La política de contenido de la ventana no deja `style=` (ARQ 9.8). Los anchos que cambian van por clases en pasos de 5 % (`ancho-N`, `pN`, `nivel-N`). La única excepción son las variables `--ancho-lateral` y `--ancho-panel`, que `main.js` pone por CSSOM al arrastrar los separadores.
- **Ningún color fuera de las fichas**, ni en la hoja ni en el HTML ni en el JavaScript.
- **Sin recursos de fuera:** ni fuentes ni imágenes de internet. Los signos son texto.
- **Accesibilidad:**
  - Controles de verdad (`button`, `input`, `label`), cada campo con su etiqueta y foco visible en todo (2 px de `--acento`).
  - Los diálogos se llevan el foco y lo devuelven al cerrarse.
  - Las tablas tienen `role` de tabla y de fila.

## 6. Historial

| Versión | Fecha | Cambios |
|---|---|---|
| 1.0 | 2026-12-16 | Set H2 de la fase 1: propuesta B · Técnico con la colocación revisada (`D-82`). |
| 1.1 | 2026-12-17 | Set I: tabla de registro, barra de filtros con etiquetas, resultado de una comprobación y aviso en el panel (Actividad, `D-83`). |
| 1.2 | 2026-12-18 | Set J: nombre en la fila, notificación con «Deshacer», arrastrar y el aviso de nombre no válido en el panel (`D-84`). |
| 1.3 | 2026-12-19 | Set K: tabla de la papelera y notificación A-15 (`D-85`). |
| 1.3 | 2026-12-23 | Set M: «Añadir ▾» en la barra de acciones, la zona de soltar, la etiqueta fija de abajo que dice qué se arrastra y dónde caería, los dos archivos de un choque con su miniatura (150 px) y la tabla de nombres que cambian (`D-87`). Sin fichas nuevas. |
| 1.3 | 2026-12-22 | Set L: «Comprobar la carpeta» y la versión «Dañada» (`D-86`). Sin fichas nuevas. |
| 1.4 | 2026-12-24 | Sets N y O: ver como estaba, comparar dos momentos (`D-88`), la etiqueta «Protegido» y su tabla (`D-89`). El panel sale también en esas dos vistas. Sin fichas nuevas. |
| 1.5 | 2026-12-25 | Set P: tarjetas de Aprobaciones y la carpeta que no está en su sitio (`D-90`, `D-91`). Sin fichas nuevas. |
| 1.6 | 2026-12-27 | Set Q: menú contextual (`D-93`). |
| 1.7 | 2026-12-30 | Set R: resultados de búsqueda, anillo y barra de avance pequeña, y cuánto duran las notificaciones (`D-95`). |
| 1.8 | 2026-12-30 | Set S: opciones de Ajustes › General (`opcion-ajuste`) y las marcas del icono junto al reloj (`D-96`). |
| 1.9 | 2027-01-01 | Set T: números dentro de una frase (`opcion-minutos`), un aviso dentro de los ajustes (`aviso-linea`) y la tabla de la ayuda (`perder`), con «Sí» y «No» escritos además del color (`D-97`). |
