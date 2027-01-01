# Atmosphere — Especificación de interfaz

| | |
|---|---|
| **Estado** | v0.7 — alineada con la arquitectura v0.11 |
| **Fecha** | 2026-12-10 |
| **Corresponde a** | [ARQUITECTURA.md](ARQUITECTURA.md) v0.11 · [backlog](backlog/README.md) (cada historia cita sus pantallas y avisos) |
| **Documentos hermanos** | [ARQUITECTURA.md](ARQUITECTURA.md) (manda) · [FASES-DESARROLLO.md](FASES-DESARROLLO.md) · [GUIA-CONCEPTOS.md](GUIA-CONCEPTOS.md) · [DECISIONES.md](DECISIONES.md) |

**Qué es.** La estructura, el contenido, los estados y el comportamiento de la interfaz de Atmosphere. No define estilo visual (colores exactos, tipografías, iconografía concreta): solo qué hay, dónde, qué dice y qué pasa al usarlo. Si algo de aquí contradice la arquitectura, manda la arquitectura y el conflicto va a la sección 9.

**Identificadores estables** (para que el backlog de historias los cite):

| Prefijo | Qué identifica | Ejemplo |
|---|---|---|
| `V-xx` | Vista | `V-03` Historial y diferencias |
| `V-xx.y` | Subvista | `V-03.b` Diferencias lado a lado |
| `V-xx-Enn` | Elemento de una vista (la numeración es por vista, no por subvista) | `V-01-E09` Barra de ruta |
| `A-xx` | Aviso o diálogo | `A-04` Ya hay un archivo con este nombre |
| `EA-xx`, `EE-xx`, `EQ-xx` | Estado de archivo, de carpeta compartida, de equipo | `EA-05` En uso |
| `F-xx` | Flujo de prueba paso a paso | `F-03` Ver diferencias y restaurar |
| `PA-xx` | Pregunta abierta | `PA-01` |

Las referencias a la arquitectura usan sus propios identificadores (`D-xx`, `INV-xx`, sección `6.9`…).

**Índice**

1. Principios de diseño y vocabulario
2. Estructura general de la ventana
3. Fichas de las vistas (V-01 a V-15)
4. Indicadores de estado
5. Flujos principales
6. Avisos y diálogos
7. Qué se construye en cada fase
8. Accesibilidad y adaptación
9. Preguntas abiertas

---

## 1. Principios de diseño y vocabulario

### 1.1 Principios

| ID | Principio | Consecuencia práctica |
|---|---|---|
| PD-1 | **Parece un explorador de archivos.** Lo que funciona en el Explorador de Windows funciona igual aquí. | Doble clic abre, `F2` renombra, `Supr` envía a la papelera, arrastrar desde el Explorador añade, clic derecho da el menú contextual. Menús arriba, detalles a la derecha. |
| PD-2 | **Todo lo que hace el sistema se ve.** Cada acción tiene un resultado observable en la lista, en el panel derecho o en la actividad, y cada proceso en segundo plano tiene un estado con texto. | Quien prueba una historia siempre tiene dónde mirar. El panel derecho tiene una sección plegada «Información técnica» con identificadores y hashes. |
| PD-3 | **Nunca solo color.** Cada estado tiene icono con forma distinta **y** texto. | La columna «Estado» de la lista siempre lleva palabras, no solo un icono. |
| PD-4 | **Dónde está y si ha llegado.** Siempre se ve en qué equipo vive un archivo y si un cambio ya está aplicado o solo existe en este equipo (`H-06`). | Las carpetas de otros equipos llevan el nombre del equipo; los cambios por entregar se marcan en la fila y en la bandeja de pendientes. |
| PD-5 | **El hueco existe desde el principio.** Las secciones, bandejas y pestañas de fases futuras se ven desde la fase 1, vacías o deshabilitadas con una explicación. Las acciones sobre elementos que aún no pueden existir (por ejemplo «Abrir para editar» un archivo remoto) no se muestran. | La estructura de la ventana no cambia entre fases; solo se rellena. Ver sección 7. |
| PD-6 | **La opción por defecto nunca pierde nada.** En cualquier diálogo, el botón que se activa con `Intro` es el que no destruye ni sustituye contenido. | Ver la columna «Por defecto» de la sección 6. |
| PD-7 | **Lo irrecuperable se avisa antes y se explica después.** Los únicos casos en que se pierde contenido (`D-22`, reserva agotada) se avisan al hacer la operación cuando la hace la app, y se registran con texto claro en la actividad cuando ocurren fuera. | Avisos `A-02`, `A-14`, `A-15`, `A-11`. |
| PD-8 | **Palabras de casa, detalle técnico plegado.** El usuario no ve jerga interna; el detalle técnico está disponible para quien prueba, pero no en el camino principal. | Tabla 1.2. |

### 1.2 Vocabulario: término interno → texto en la interfaz

Regla: en la interfaz se usa siempre la columna central. Si una palabra no está en esta tabla, no debe aparecer en la interfaz sin añadirla antes aquí.

| Término interno | Texto en la interfaz | Notas |
|---|---|---|
| Espacio | **carpeta compartida** (en la barra lateral, solo su nombre) | También en la fase 1, aunque aún no se comparta con nadie: es lo que será. Las subcarpetas son «carpetas». Ver `PA-01`. |
| Raíz del espacio | «ubicación en el disco» | |
| Dispositivo | **equipo** | |
| Anfitrión | «el equipo que la guarda»; en etiquetas: **Guardada en** `<alias>` · **Este equipo** si es local | Nunca «anfitrión» ni «host». |
| Miembro | «equipos con acceso»; etiqueta: **Compartida con** | |
| Alias local | **nombre del equipo** | |
| Catálogo / réplica | «la lista de archivos» | No se nombra salvo al ponerse al día: «Actualizando la lista…». |
| Versión | **versión** (v1, v2…) | |
| Almacén (vault), paquetes, bloques | **historial** | Espacio ocupado: «Historial: 2,3 GB». |
| Todo lo que ocupa gestionar una carpeta (historial, papelera, base de datos, temporales) | **gestión** («espacio de gestión») | Siempre junto al de los archivos (`D-70`): «archivos 120 GB · gestión 3,4 GB». |
| Copia anticipada de la versión actual | «protegido frente a cambios hechos fuera de Atmosphere» | |
| Categoría texto | **Texto** — «historial completo, con diferencias línea a línea» | |
| Categoría binario | **Documento** — «se guardan las 10 últimas versiones, sin comparar el contenido» | El número sale de la configuración (D-59). |
| Categoría asset | **Multimedia o comprimido** — «sin historial de versiones» | |
| Archivo sospechoso (contenido ≠ extensión) | «el contenido no coincide con la extensión» | |
| Umbral de archivo grande | **archivo grande** (más de 50 MB) | |
| `storage = none` | **contenido no conservado** | |
| Operación (op) | **cambio** | |
| Origen `interfaz` | «desde Atmosphere» | |
| Origen `disco` | «fuera de Atmosphere» (con el Explorador u otro programa) | |
| Origen `miembro` | «desde `<alias>`» | |
| Origen `restauración` | «restaurada de la v`N`» | |
| Propuesta | **cambio enviado** | |
| Bandeja de salida | **Pendientes** | |
| Estados de propuesta: en cola / enviando / retenida | «Por entregar» · «Enviando» · «Esperando a `<alias>`: `<motivo>`» | |
| Pendiente de aprobación | «Esperando aprobación de `<alias>`» | |
| Rechazada | **No aplicado** + motivo | |
| Conflicto / copia en conflicto | **conflicto** / **copia en conflicto** | El nombre del archivo lo genera la arquitectura (7.4). |
| `seq` | **nº de cambio** (secundario; lo principal es fecha y hora) | «cambio nº 1.234». |
| Época | No se muestra | Al cambiar: «La lista se ha vuelto a cargar desde `<alias>`». |
| Resincronización completa | «Recargando la lista desde `<alias>`» | |
| Lápida, borrado | **en la papelera** | |
| Purgar | **Eliminar definitivamente** | |
| Restaurar | **Restaurar** | |
| Viaje en el tiempo / revisión | **Ver como estaba** / «el `<fecha>` a las `<hora>`» | |
| Historia de entradas | No se muestra | Se ve como filas «Renombrado», «Movido» en el historial. |
| Reconciliador, escaneo | No se muestra | Estados «Detectando cambio…», «Revisando la carpeta…». |
| Indexación fase A / fase B | «Leyendo la carpeta…» / «Preparando el historial…» | |
| Reglas: versionar / sin historial / excluir | **Guardar versiones** / **Sin historial** / **Ignorar** | |
| Exclusiones fijas | «Siempre ignorados (temporales del sistema)» | |
| Autoguardado (`D-36`, revisado por `D-80`) | **Ahorrar espacio** («una versión cada 10 minutos como máximo»), apagado por defecto | Las ráfagas (`D-80`) se agrupan siempre: «Ráfagas» en cada regla de la carpeta (V-07) |
| Entrada protegida | **Protegido** | |
| Freno de cambios masivos | **freno de seguridad** | |
| Cuarentena | «retenidos por el freno de seguridad» | |
| Espacio congelado | **en pausa por seguridad** | |
| Bandeja de aprobaciones | **Aprobaciones** | |
| Cuota por miembro / límite de ritmo | **Límite de espacio** / **Límite de cambios por minuto** | |
| Reserva de espacio libre | «espacio reservado» | |
| Caché | «descargado en este equipo» | |
| Fijado | **Disponible sin conexión** | |
| Desalojar | **Liberar espacio** / **Quitar de este equipo** | Nunca «borrar»: no borra nada en el otro equipo. |
| Carpeta de trabajo | No se muestra | La acción es **Abrir para editar**. |
| Archivo de enviados (`D-23`) | **Enviados** | |
| Descarga independiente (`D-25`) | **Descargar una copia** («copia suelta, sin vínculo con el original») | |
| Exportación (log) | «descargó una copia» | |
| Log del espacio / del dispositivo | **Actividad** de la carpeta / **Actividad** de este equipo | |
| Verificación del log | **Comprobar el registro** | |
| Punto de control, justificante | «confirmado por `<alias>`» | Solo como marca en la actividad. |
| Testigo (detección de reescritura) | «el historial de `<carpeta>` en `<alias>` ha cambiado» | `D-68`: no bloquea la carpeta; avisa y guarda la prueba. |
| Aceptar una carpeta remota (`D-65`) | «`<alias>` quiere compartir contigo `<carpeta>`» · **Aceptar** | `<alias>` es siempre el nombre que puso el usuario al emparejar, nunca el que declara el otro equipo. |
| Modo seguro (RP-25) | **modo seguro** | «Este equipo no se conecta con ningún otro hasta que lo revises». |
| Emparejamiento a medias o par que ya no reconoce a este equipo | «`<alias>` no reconoce a este equipo» | Desde fuera no se distingue si se cortó el emparejamiento o si `<alias>` te quitó. |
| Desfase de reloj | «la hora de este equipo o de `<alias>` está mal» | |
| Emparejar | **emparejar** | Palabra conocida por Bluetooth. |
| Código de emparejamiento | **código** de 8 cifras | |
| Revocar | **Revocar acceso** | |
| Suspendido por aviso de revocación | **En suspenso** | |
| Sustituir equipo reinstalado | **Este equipo sustituye a…** | |
| Readoptar | **Recuperar carpetas compartidas** encontradas en el disco | |
| Red de casa (`D-37`) | **red de casa** | |
| Clave de administración + presencia | «Confirma que eres tú» (Windows Hello / Touch ID) | Nunca «clave de administración». |
| Clave de identidad en TPM | «protegida por el chip de seguridad del equipo» | Solo en V-13. |
| Modo P2P | **Entre mis equipos** | |
| Modo con nodo 24/7 | **Con un equipo siempre encendido** (Próximamente) | |
| Espejo / buzón | No se muestran hasta la fase 6 | |
| Permisos `ver`, `leer`, `escribir`, `organizar`, `borrar`, `restaurar`, `auditar` | **Ver la lista**, **Abrir y descargar**, **Añadir y modificar**, **Renombrar y mover**, **Enviar a la papelera**, **Restaurar**, **Ver toda la actividad** | Solo se ven en «Avanzado» de V-07-E16. Lo normal son los perfiles (`D-66`). |
| Perfiles de permisos (`D-66`) | **Solo ver** · **Leer y descargar** (por defecto) · **Añadir y modificar** · **Editar** · **Control total**; «Personalizado» si no coincide con ninguno | Cada perfil incluye al anterior. «Ver toda la actividad» es una casilla aparte. |
| Revisión de cambios (`D-66`) | **Aplicar sus cambios sin revisar** (por defecto) / **Revisar sus cambios antes de aplicarlos** | En el otro equipo: «`<alias>` revisa tus cambios antes de aplicarlos». |
| Nombre no portable | «nombre no válido en otros equipos» | |
| Bloqueado por archivo en uso | **En uso por otro programa** | |

---

## 2. Estructura general de la ventana

> **Set H2 de la fase 1 (2026-12-16, `D-82`), cómo se ve y dónde va cada cosa.** El estilo y la colocación los fija [GUIA-ESTILO.md](GUIA-ESTILO.md) (propuesta «B · Técnico», con modo oscuro según Windows). Además, en toda la ventana:
>
> - **Lo que todavía no funciona no se muestra**: ni en los menús, ni en la barra lateral, ni en pestañas ni ajustes. Cada set lo añade al hacerlo. Lo que funciona pero ahora no se puede usar (nada seleccionado) sale deshabilitado.
> - **Barra superior:** a la izquierda la navegación y la ruta, en el centro el buscador y a la derecha solo los indicadores que funcionan (en la fase 1, Tareas con su número). La red se ve en la barra de estado.
> - **Barra lateral:** «Carpetas compartidas» (V-01-E01, antes «En este equipo») con el botón de añadir debajo; «Vistas» con las bandejas que funcionan (desde el set I, «Actividad» y «Tareas y transferencias»); abajo, fijos, «Ajustes y estado» y su resumen (V-01-E07). Una carpeta sin espacio por encima de la reserva lleva «(!) Poco espacio» (EE-06, set I).
> - **Cada vista empieza por una cabecera común**: título, una línea de dónde estás y sus acciones a la derecha. El explorador la tiene con «Ajustes de la carpeta».
> - **El panel derecho solo aparece donde hay algo que seleccionar** (explorador e historial). En Tareas y Ajustes no se muestra.
> - **Ajustes y estado (V-13) va con pestañas**, como los de la carpeta (V-07). Cifrado y espacio libre van juntos en una tabla de discos, y el espacio de cada carpeta compartida (V-13-E04), en otra.
> - **Historial (V-03.a):** los botones en una fila, comparar a la izquierda y restaurar a la derecha; abrir y guardar una copia, en el panel.

### 2.1 Disposición

```
┌──────────────────────────────────────────────────────────────────────────────────────────┐
│ Archivo  Editar  Ver  Carpeta  Equipos  Ir  Ayuda                              (V-15-E01) │
├──────────────────────────────────────────────────────────────────────────────────────────┤
│ (!) Franja de aviso global, solo si hay algo: disco sin cifrar, poco espacio… (V-15-E04)  │
├──────────────────────────────────────────────────────────────────────────────────────────┤
│ ← → ↑ │ Proyectos › fotos › 2026       (V-01-E09) │ Buscar en «2026»  │ Pend 0  Aprob 1  │
│(E08)  │                                           │ (V-01-E10)        │ Tareas 1  Red -  │
├───────────────────────┬───────────────────────────────────────────┬──────────────────────┤
│ EN ESTE EQUIPO        │ Franja de aviso de la carpeta (V-01-E11)  │ informe.md           │
│ ▸ Proyectos        ✓  │ Añadir · Nueva carpeta · Renombrar ·      │ Texto · v7 · Al día  │
│ ▸ Fotos     Preparando│ Mover · Eliminar · Historial   (V-01-E12) │ [Abrir] [Historial]  │
│ + Añadir carpeta…     │──────────────────────────────────────────│ [Más acciones ▾]     │
│                       │ Nombre        Estado     Modificado Tamaño│──────────────────────│
│ EN OTROS EQUIPOS      │ ▸ capítulos   Al día     hoy 10:30   —    │ Detalles│Versiones│  │
│  Próximamente         │   informe.md  Nueva ver. hoy 10:32  12 KB │ Actividad            │
│                       │   plano.psd   Al día     ayer       80 MB │                      │
│ BANDEJAS              │   viaje.jpg   Al día     12/11       4 MB │  (V-02)              │
│  Pendientes        0  │                                           │                      │
│  Aprobaciones      1  │   (V-01-E13 lista)                        │                      │
│  Tareas y transfer.   │                                           │                      │
│                       │                                           │                      │
│ REGISTRO              │                                           │                      │
│  Actividad            │                                           │                      │
│  Papelera             │                                           │                      │
│───────────────────────│                                           │                      │
│  Equipos              │                                           │                      │
│  Ajustes y estado     │                                           │                      │
├───────────────────────┴───────────────────────────────────────────┴──────────────────────┤
│ Preparando «Fotos»: 45 % · 4 elementos, 1 seleccionado · F: 120 GB libres · Red: desactivada │
└──────────────────────────────────────────────────────────────────────────────────────────┘
  Barra lateral (V-01)    Zona central (V-01 o la vista abierta)     Panel derecho (V-02)
  Barra de estado (V-15-E03)
```

| Zona | Qué contiene | Ancho |
|---|---|---|
| **Barra de menús** (V-15-E01) | Menús de texto de la app. En macOS se convierte en la barra de menús del sistema. | Toda la ventana |
| **Franja de aviso global** (V-15-E04) | Un aviso de nivel de aplicación a la vez, el más grave, con acción. Desaparece si no hay ninguno. | Toda la ventana |
| **Barra superior** | Navegación (V-01-E08), ruta (V-01-E09), búsqueda (V-01-E10) e indicadores globales (V-15-E02): Pendientes, Aprobaciones, Tareas y transferencias, Red. Cada indicador es un botón que abre su vista. | Toda la ventana |
| **Barra lateral** (V-01-E01 a E07) | Carpetas compartidas propias y de otros equipos, bandejas, registro, equipos y ajustes. | 220-280 px, redimensionable |
| **Zona central** | La vista activa: el explorador (V-01) por defecto, o la vista elegida en la barra lateral (V-04, V-05, V-09, V-10, V-12…), o una vista a pantalla de zona central (V-03, V-14). Los asistentes (V-06, V-11) y la vista de emparejar (V-08.b) se abren como ventana modal. | El resto |
| **Panel derecho** (V-02) | Detalles, versiones y actividad del elemento seleccionado; si no hay selección, de la carpeta actual; en vistas como Papelera, Pendientes o Actividad, del elemento seleccionado en esa vista. Se oculta con `Ctrl+I`. | 300-380 px, redimensionable |
| **Barra de estado** (V-15-E03) | Tarea en curso más importante, recuento de elementos y selección, espacio libre del volumen actual, estado de la red. | Toda la ventana |

**Navegación.** La zona central tiene historial propio (Atrás/Adelante) que incluye cambios de vista: desde el explorador, abrir la Papelera y pulsar Atrás devuelve a la carpeta. `Esc` cierra una vista de zona central (V-03, V-14) y vuelve a la anterior.

**Selección.** Un clic selecciona; `Ctrl`+clic y `Mayús`+clic seleccionan varios. El panel derecho siempre refleja la selección actual (PD-2).

### 2.2 Menús de la barra superior

Las entradas de fases futuras se muestran deshabilitadas con el sufijo «(próximamente)» si pertenecen a un menú que ya existe; los menús enteros de fases futuras (Equipos) se muestran con todas sus entradas deshabilitadas.

| Menú | Entradas (atajo) | Fase |
|---|---|---|
| **Archivo** | Añadir carpeta compartida… (`Ctrl+Mayús+O`) · Añadir archivos… (`Ctrl+U`) · Nueva carpeta (`Ctrl+Mayús+N`) · ─ · Abrir (`Intro`) · Abrir para editar (`Ctrl+Intro`) · Mostrar en el Explorador (`Ctrl+Mayús+E`) · ─ · Descargar una copia… · Guardar una copia de esta versión… · ─ · Ajustes y estado (`Ctrl+,`) · Cerrar ventana (`Ctrl+W`) · Salir de Atmosphere (`Ctrl+Q`) | 1 · «Abrir para editar» y «Descargar una copia», 3-4 |
| **Editar** | Deshacer (`Ctrl+Z`) · ─ · Renombrar (`F2`) · Mover a… (`Ctrl+Mayús+M`) · Enviar a la papelera (`Supr`) · ─ · Proteger / Quitar protección · ─ · Seleccionar todo (`Ctrl+A`) · Buscar (`Ctrl+F`) | 1 |
| **Ver** | Mostrar panel de detalles (`Ctrl+I`) · Mostrar barra lateral (`Ctrl+B`) · ─ · Columnas… · Ordenar por ▸ · Mostrar elementos ignorados · ─ · Ver como estaba… (`Ctrl+Mayús+H`) · ─ · Actualizar (`F5`) · Tamaño del texto ▸ (`Ctrl++`, `Ctrl+-`, `Ctrl+0`) | 1 |
| **Carpeta** (la carpeta compartida actual) | Ajustes de la carpeta compartida… · Compartir con… · ─ · Ver como estaba… · Comparar dos momentos… · ─ · Papelera de esta carpeta · Actividad de esta carpeta · Aprobaciones de esta carpeta · ─ · Analizar de nuevo · Quitar carpeta compartida… | 1 · «Compartir con…», 3 |
| **Equipos** | Equipos emparejados · Emparejar un equipo… · Conectar por dirección… · ─ · Redes de casa… · Diagnóstico de red… | 2 (en la fase 1, todo deshabilitado) |
| **Ir** | Explorador (`Ctrl+1`) · Pendientes (`Ctrl+Mayús+P`) · Aprobaciones (`Ctrl+Mayús+A`) · Tareas y transferencias (`Ctrl+J`) · Actividad (`Ctrl+Mayús+L`) · Papelera (`Ctrl+Mayús+Supr`) · ─ · Siguiente carpeta compartida (`Ctrl+Av Pág`) / anterior (`Ctrl+Re Pág`) | 1 (Pendientes, deshabilitado hasta 4) |
| **Ayuda** | Guía rápida · Qué se puede perder y qué no · Atajos de teclado (`F1`) · ─ · Buscar actualizaciones · Acerca de Atmosphere | 1 · «Buscar actualizaciones», 5 |

«Guía rápida» y «Qué se puede perder y qué no» abren la vista **Ayuda**, con una pestaña para cada una (`D-97`). La primera, cinco pasos: elegir una carpeta, trabajar como siempre, volver atrás, recuperar lo eliminado y hacer una copia de seguridad. La segunda, la tabla del apartado 7 de GUIA-CONCEPTOS.md con las filas que ya se cumplen en la fase actual, las fotos y archivos grandes, y el freno de seguridad. «Atajos de teclado» llega con el set U (HU-1.50).

### 2.3 Menús del panel derecho

El panel derecho (V-02) tiene en su cabecera dos o tres botones con las acciones más probables y un botón **Más acciones ▾** con el resto. El contenido depende de lo seleccionado:

| Selección | Botones visibles | «Más acciones» |
|---|---|---|
| Archivo de una carpeta de este equipo | Abrir · Historial | Mostrar en el Explorador · Renombrar · Mover a… · Proteger · Ver como estaba… · Guardar una copia… · Enviar a la papelera |
| Carpeta de este equipo | Abrir · Ver como estaba | Mostrar en el Explorador · Renombrar · Mover a… · Proteger · Enviar a la papelera |
| Carpeta compartida (raíz, sin selección) | Ajustes · Compartir con… (fase 3) | Ver como estaba · Comparar dos momentos · Papelera · Actividad · Analizar de nuevo · Quitar carpeta compartida… |
| Archivo de otro equipo (fase 3) | Abrir · Abrir para editar (fase 4) | Disponible sin conexión · Quitar de este equipo · Historial · Descargar una copia… · Renombrar, Mover, Enviar a la papelera (fase 4, según permisos) |
| Elemento en la papelera | Restaurar | Historial · Eliminar definitivamente (fase 5, solo en el equipo que la guarda) |
| Cambio en Pendientes (fase 4) | Reintentar ahora / Ver conflicto | Retirar el cambio · Guardar el contenido como… · Ir al archivo |
| Selección múltiple | Las acciones comunes a todos | Las comunes; las demás no aparecen |

Las acciones para las que falta permiso (carpetas de otros equipos) **no se ocultan**: se muestran deshabilitadas con el motivo al pasar el ratón o al enfocarlas («Necesitas el permiso Enviar a la papelera»). Así quien prueba permisos ve el efecto.

### 2.4 Menú contextual (clic derecho, `Mayús+F10` o tecla de menú)

> **Set Q (`D-93`).** Están los de archivo, carpeta, carpeta compartida y zona vacía, con las entradas que ya funcionan; con «Cortar» y «Pegar» (como en el Explorador) y «Añadir carpetas…». Sin «Copiar ruta» ni «Ordenar por». Los de la papelera y la actividad, pendientes. De lo ignorado, solo «Mostrar en el Explorador». «Abrir con…» solo en Windows.

| Sobre | Entradas, en este orden |
|---|---|
| Archivo de este equipo | Abrir · Abrir con… · Mostrar en el Explorador · ─ · Historial · Ver como estaba… · ─ · Renombrar · Mover a… · Copiar ruta · ─ · Proteger / Quitar protección · ─ · Enviar a la papelera |
| Carpeta de este equipo | Abrir · Mostrar en el Explorador · ─ · Nueva carpeta · Añadir archivos aquí… · ─ · Ver como estaba… · ─ · Renombrar · Mover a… · ─ · Proteger / Quitar protección · ─ · Enviar a la papelera |
| Carpeta compartida en la barra lateral | Abrir · Mostrar en el Explorador · ─ · Ajustes… · Compartir con… · ─ · Papelera · Actividad · Ver como estaba… · ─ · Quitar carpeta compartida… |
| Archivo de otro equipo | Abrir · Abrir para editar · ─ · Disponible sin conexión (casilla) · Quitar de este equipo · ─ · Historial · Descargar una copia… · ─ · Renombrar · Mover a… · Enviar a la papelera |
| Carpeta de otro equipo | Abrir · ─ · Disponible sin conexión (casilla) · Quitar de este equipo · Descargar una copia… · ─ · Renombrar · Mover a… · Enviar a la papelera |
| Equipo en la barra lateral (fase 3) | Ver equipo · Diagnóstico de red |
| Elemento de la papelera | Restaurar · Historial · ─ · Eliminar definitivamente |
| Fila de la actividad | Ir al elemento · Filtrar por este equipo · Filtrar por este elemento · Copiar detalle |
| Zona vacía de la lista | Nueva carpeta · Añadir archivos… · ─ · Ordenar por ▸ · Actualizar |

### 2.5 Atajos de teclado básicos

| Atajo | Acción |
|---|---|
| `Intro` / doble clic | Abrir (archivo con su programa; carpeta, entrar) |
| `Ctrl+Intro` | Abrir para editar (archivo de otro equipo, fase 4) |
| `Alt+Intro` | Llevar el foco al panel de detalles |
| `F2` | Renombrar |
| `Supr` | Enviar a la papelera (con `A-06` si son muchos) |
| `Ctrl+Z` | Deshacer la última acción de esta sesión, y así hasta 20: renombrar, mover, crear una carpeta, papelera, añadir, restaurar y proteger (`D-96`). Vale en cualquier vista. El menú dice cuál toca: «Deshacer: renombrar «a.md» a «b.md»». Deshacer crea un cambio nuevo, igual que restaurar. Si algo ha cambiado después, «No se ha deshecho» y por qué. |
| `Ctrl+Mayús+E` | Mostrar en el Explorador lo seleccionado o, sin selección, la carpeta abierta |
| `Ctrl+H` | Historial del archivo seleccionado (V-03) |
| `Ctrl+Mayús+H` | Ver como estaba (V-14) |
| `Ctrl+F` | Buscar en la carpeta actual |
| `Ctrl+L` | Editar la ruta |
| `Alt+←` / `Alt+→` | Atrás / Adelante |
| `Alt+↑` o `Retroceso` | Subir a la carpeta superior |
| `F5` | Actualizar la vista |
| `F6` / `Mayús+F6` | Mover el foco entre zonas: barra lateral → lista → panel derecho → barra superior |
| `Ctrl+I` / `Ctrl+B` | Mostrar u ocultar panel derecho / barra lateral |
| `Ctrl+1` | Volver al explorador |
| `Ctrl+J` | Tareas y transferencias |
| `Ctrl+,` | Ajustes y estado |
| `F7` / `Mayús+F7` | Siguiente / anterior diferencia (en V-03.b) |
| `Esc` | Cerrar diálogo o vista de zona central; cancelar renombrado |
| `F1` | Lista de atajos |

---

## 3. Fichas de las vistas

**Convenciones de todas las fichas.**

- **Fase** es la primera fase en la que la vista existe. Lo que se activa después se indica por elemento.
- **Estados comunes.** Salvo que la ficha diga otra cosa:
  - *Cargando*: la estructura de la vista se dibuja al momento; las listas muestran filas de marcador y el texto «Cargando…». Si tarda más de 2 s, se añade lo que se está haciendo («Leyendo el historial de informe.md…»).
  - *Error*: franja roja en la vista con el texto del error, un botón **Reintentar** y **Copiar detalle** (texto técnico para el informe del fallo). Nunca un diálogo bloqueante para un error de lectura.
  - *Sin conexión*: solo aplica a carpetas de otros equipos (fase 3 en adelante). En la fase 1 todo es local y este estado no existe.
  - *Deshabilitado por fase*: el elemento se ve atenuado, con la etiqueta «Próximamente» y, al pasar el ratón o enfocarlo, el texto «Llegará cuando Atmosphere pueda `<capacidad>`» (por ejemplo «…conectar con tus otros equipos»). No reacciona a clics. Para lectores de pantalla se anuncia como «no disponible todavía».
- **Resultado observable** describe lo que tiene que poder ver quien prueba, inmediatamente o en el plazo indicado.

### V-01 Explorador

**Propósito.** La vista principal: navegar por las carpetas compartidas propias y de otros equipos, ver el estado de cada archivo y actuar sobre ellos.

**Fase.** 1 (carpetas de este equipo). Fase 3: carpetas de otros equipos (V-01.b). Fase 4: cambios por entregar superpuestos.

**Subvistas.**

- **V-01.a** Carpeta compartida de este equipo.
- **V-01.b** Carpeta compartida de otro equipo (fase 3).
- **V-01.c** Resultados de búsqueda.

```
┌ Barra lateral ───────┐┌ Zona central ─────────────────────────────────────────────────────┐
│ EN ESTE EQUIPO  (E01)││ ← → ↑ (E08) │ Proyectos › informe (E09)     │ Buscar… (E10)      │
│ ▸ Proyectos   ✓ (E02)││──────────────────────────────────────────────────────────────────│
│ ▸ Fotos  Preparando  ││ (E11) Preparando el historial: 12.400 de 50.000 archivos (25 %)   │
│ + Añadir carpeta…(E03)│──────────────────────────────────────────────────────────────────│
│ EN OTROS EQUIPOS(E04)││ Añadir ▾ · Nueva carpeta · Renombrar · Mover · Eliminar ·         │
│  ▾ PC-Salón  Conect. ││ Historial                                   Ver ▾ (E19)  (E12)   │
│     Música   ✓       ││──────────────────────────────────────────────────────────────────│
│     Fotos    3 pend. ││ Nombre            │ Estado (E14)      │ Modificado │ Tamaño│Vers.│
│ BANDEJAS        (E05)││ ▸ capítulos       │ Al día            │ hoy 10:30  │   —   │  —  │
│  Pendientes       3  ││   informe.md      │ Nueva versión     │ hoy 10:32  │ 12 KB │  7  │
│  Aprobaciones     0  ││   plano.psd       │ Archivo grande    │ ayer       │ 80 MB │  3  │
│  Tareas y transf. 1  ││   viaje.jpg       │ Sin historial     │ 12/11      │  4 MB │  —  │
│ REGISTRO        (E06)││   informe:v2.txt  │ Nombre no válido  │ 12/11      │  1 KB │  1  │
│  Actividad           ││                         (E13, E15)                                │
│  Papelera            ││                                                                   │
│ ─────────────── (E07)││                      Suelta aquí para añadir (E18)                │
│  Equipos             ││                                                                   │
│  Ajustes y estado    │└───────────────────────────────────────────────────────────────────┘
└──────────────────────┘
```

**Elementos.**

| ID | Elemento | Contenido y comportamiento | Fase |
|---|---|---|---|
| V-01-E01 | Sección «En este equipo» | Lista de las carpetas compartidas que guarda este equipo, en el orden en que se crearon (reordenables arrastrando). Cada una se expande para mostrar su árbol de subcarpetas. | 1 |
| V-01-E02 | Entrada de carpeta compartida | Nombre + indicador de estado de la carpeta (sección 4.2) con texto corto a la derecha: «✓», «Preparando 45 %», «En pausa», «Disco no encontrado»… En las de otros equipos, además el contador de cambios por entregar («3 pend.»). | 1 |
| V-01-E03 | Botón «Añadir carpeta compartida…» | Abre V-06. | 1 |
| V-01-E04 | Sección «En otros equipos» | Agrupada por equipo: cabecera con el nombre del equipo y su estado (sección 4.3), y debajo las carpetas que comparte con este equipo. En la fase 1-2 muestra una sola línea atenuada: «Cuando otro equipo comparta una carpeta contigo, aparecerá aquí.» (fase 1 añade «Próximamente»). Una carpeta que un equipo te ofrece y aún no has aceptado aparece en su grupo, atenuada, como «`<nombre>` · Te la ofrece» con **Aceptar…** (A-42): hasta aceptarla no se sincroniza nada (`D-65`). Si la rechazas desaparece, y solo vuelve si `<alias>` cambia algo de ella. | 3 (hueco desde 1) |
| V-01-E05 | Sección «Bandejas» | **Pendientes** (contador de cambios no aplicados, fase 4), **Aprobaciones** (contador de cosas que esperan tu decisión, fase 1), **Tareas y transferencias** (contador de tareas en curso, fase 1). Un contador a cero no se muestra; uno con algo que requiere acción va resaltado (con forma distinta, no solo color). | 1 (Pendientes: hueco hasta 4) |
| V-01-E06 | Sección «Registro» | **Actividad** (V-05) y **Papelera** (V-04). | 1 |
| V-01-E07 | Pie de la barra lateral | **Equipos** (V-08; hueco deshabilitado en la fase 1) y **Ajustes y estado** (V-13), este con un indicador si hay algún aviso de salud pendiente. | 1 |
| V-01-E08 | Atrás / Adelante / Subir | Comportamiento de explorador. Subir en la raíz de una carpeta compartida no hace nada (deshabilitado). | 1 |
| V-01-E09 | Barra de ruta | Segmentos clicables: `<carpeta compartida> › subcarpeta › …`. En carpetas de otro equipo, el primer segmento lleva delante el equipo: `PC-Salón › Música › …`. Con `Ctrl+L` se puede escribir una ruta relativa; si no existe: «No existe "x" en Proyectos.» | 1 |
| V-01-E10 | Búsqueda | Busca por nombre en la carpeta actual y sus subcarpetas mientras se escribe (tras 120 ms, `D-95`). Varias palabras valen en cualquier orden. `Ctrl+F` va al buscador, `Esc` limpia y vuelve. Muestra V-01.c, con **Buscar en todo «`x`»** si se está en una subcarpeta. | 1 |
| V-01-E11 | Franja de aviso de la carpeta | Una línea, encima de la lista, con el estado más importante de la carpeta compartida actual que no sea «al día» (sección 4.2), con su acción: «Preparando el historial… (Ver detalle)», «En pausa por seguridad (Revisar)», «PC-Salón no está conectado (Qué puedo hacer)». Desaparece si no hay nada. Set Q: con 500 cambios o más por recoger, «Recogiendo los cambios de «Casa»: 12.000 de 50.000 (Ver detalle)» (`D-92`). | 1 |
| V-01-E12 | Barra de acciones | Botones con texto: **Añadir ▾** (Archivos… / Carpetas…), **Nueva carpeta**, **Renombrar**, **Mover**, **Eliminar**, **Historial**. Se habilitan según la selección y los permisos. En carpetas de otro equipo se añaden **Abrir para editar** (fase 4) y **Descargar una copia** (fase 3). | 1 |
| V-01-E13 | Lista de elementos | Tabla con columnas: **Nombre** (icono de tipo + nombre), **Estado** (E14), **Modificado**, **Tamaño**, **Versiones** (E15), y en carpetas de otro equipo **Disponibilidad** (E16). Columnas opcionales (menú Ver › Columnas): **Último cambio por**, **Tipo**, **Nº de cambio**. Carpetas primero, orden alfabético por defecto; clic en la cabecera ordena. La flecha de una carpeta la **despliega en la misma lista**, con sangría, como el árbol del Explorador (`→` despliega, `←` pliega o sube a la carpeta que la contiene); doble clic en carpeta entra; en archivo, abre. Las carpetas ignoradas no se despliegan (su contenido no se ha leído). Las carpetas y los archivos se cargan por páginas al desplazarse (carpetas con miles de elementos). | 1 |
| V-01-E14 | Columna «Estado» | Icono + texto corto del estado de archivo (sección 4.1). Si hay varios, se muestra el de mayor prioridad y el resto en el panel derecho. | 1 |
| V-01-E15 | Columna «Versiones» | Número de versiones guardadas. «—» en carpetas y en elementos sin historial (multimedia, regla «Sin historial»). | 1 |
| V-01-E16 | Columna «Disponibilidad» | Solo en carpetas de otro equipo: «Solo en PC-Salón», «Descargado», «Disponible sin conexión», «Desactualizado», «Descargando 40 %». | 3 |
| V-01-E17 | Filas con cambios por entregar | Un cambio no aplicado aún se superpone a la lista: un archivo añadido aparece con estado «Por entregar»; uno renombrado aparece con el nombre nuevo y el estado «Renombrado, por entregar»; uno enviado a la papelera aparece tachado con «Eliminado, por entregar». Nunca desaparece de la lista hasta que el equipo que la guarda lo aplica. | 4 |
| V-01-E18 | Zona de soltar | Al arrastrar archivos o carpetas del Explorador de Windows sobre la lista aparece el texto «Suelta para añadir a `<carpeta>`». Soltar equivale a **Añadir** (copia, no mueve el original). Sobre una carpeta de la lista, un tramo de la ruta o una carpeta compartida de la barra lateral, se añade ahí (`D-87`). | 1 |
| V-01-E19 | Menú «Ver» de la lista | Columnas, orden, **Mostrar elementos ignorados** (muestra atenuados los que excluyen las reglas, con el estado «Ignorado»). | 1 |
| V-01-E20 | Mensaje de lista vacía | Texto y acción según el caso (ver Estados). | 1 |

**Acciones.**

| Acción | Dónde | Resultado observable |
|---|---|---|
| Abrir una carpeta compartida | Clic en V-01-E02 | La lista muestra su raíz; la ruta (E09) muestra su nombre; el panel derecho muestra el resumen de la carpeta compartida (V-02-E14). |
| Entrar en una subcarpeta | Doble clic o `Intro` | Lista y ruta cambian; Atrás se habilita. |
| Desplegar una subcarpeta | Clic en su flecha, o `→` | Su contenido aparece debajo, con sangría; la ruta no cambia. Otro clic, o `←`, la pliega. |
| Abrir un archivo de este equipo | Doble clic o `Intro` | Se abre con el programa predeterminado de Windows. No cambia nada en Atmosphere hasta que se guarde. |
| Añadir archivos | E12 «Añadir › Archivos…», `Ctrl+U` o soltar (E18) | Se valida cada nombre (A-12 si alguno no vale). Si alguno es grande o la copia tardará más de 10 s, A-01. Si choca un multimedia, A-04 o A-05. Se añaden archivos y carpetas enteras; una carpeta que ya existe se junta con la que hay. Todo se pregunta antes de copiar nada (`D-87`). Durante la copia aparece una tarea en V-12 y, en E11, «Añadiendo «viaje.jpg»: 3 de 20 archivos · 40 %» con **Cancelar**; cada archivo sale en la lista cuando está entero. Al terminar, la fila pasa a «Nueva versión» con «Versiones: 1» (texto o documento) o «Sin historial» (multimedia), y la actividad registra «Añadió». |
| Nueva carpeta | E12 o `Ctrl+Mayús+N` | Aparece una fila «Nueva carpeta» en modo edición de nombre. Al confirmar, la fila queda con «Al día». La actividad registra «Creó la carpeta». |
| Renombrar | `F2`, E12 o menú contextual | Edición en línea. Si el nombre no es válido, el texto de error aparece debajo del campo y no se puede confirmar (A-12). Si ya existe (sin distinguir mayúsculas): «Ya hay un elemento llamado "x" aquí». Al confirmar: la fila muestra el nombre nuevo, el número de versiones no cambia y el historial muestra una fila «Renombrado de "a" a "b"». Aparece una notificación (V-15-E05) «Renombrado · Deshacer». |
| Mover | Arrastrar dentro de la lista o a una carpeta de la barra lateral, o «Mover a…» (selector de carpeta dentro de la misma carpeta compartida) | El elemento desaparece de la carpeta origen y aparece en la destino con el mismo número de versiones. Notificación «Movido a `<carpeta>` · Deshacer». No se puede mover entre carpetas compartidas distintas: el destino aparece deshabilitado con el texto «Solo dentro de la misma carpeta compartida». |
| Enviar a la papelera | `Supr`, E12 o menú contextual | Con más de 20 elementos o una carpeta con más de 100, A-06. La fila desaparece; el contador de la Papelera de la barra lateral sube; notificación «Enviado a la papelera · Deshacer». Si el elemento, una carpeta superior o algo de dentro está protegido, se pide antes una confirmación aparte, «Está protegido», que dice cuál es (`D-89`). |
| Proteger / Quitar protección | Menú Editar o interruptor V-02-E07 | La fila muestra la etiqueta «Protegido» junto al nombre y el panel lo refleja. Las subcarpetas y archivos dentro muestran «Protegido (por la carpeta `x`)» en el panel. La actividad registra «Protegió». |
| Mostrar en el Explorador | Menú contextual o `Ctrl+Mayús+E` | Se abre el Explorador de Windows con el archivo seleccionado. |
| Ver el historial | `Ctrl+H`, E12 o V-02 | Abre V-03.a del archivo en la zona central. |
| Mostrar elementos ignorados | E19 | Aparecen atenuados los elementos excluidos por reglas, con estado «Ignorado (regla `node_modules/`)». No se pueden seleccionar para acciones de Atmosphere salvo «Mostrar en el Explorador». |
| Buscar | E10 | V-01.c: lista plana con una columna añadida **Ubicación**. Encabezado «12 resultados para "informe" en Proyectos». Sin resultados: «No hay nada llamado "x" en Proyectos.» Lo buscado se marca en cada nombre, y la ubicación es un enlace que abre esa carpeta con el elemento seleccionado; Atrás vuelve a los resultados. En ellos se puede abrir, renombrar, mover y enviar a la papelera como en la lista (`D-95`). |

**Estados.**

| Estado | Qué se ve |
|---|---|
| Sin carpetas compartidas (primer uso) | Zona central con el texto «Todavía no hay ninguna carpeta compartida. Elige una carpeta de este equipo y Atmosphere empezará a guardar sus versiones.» y el botón **Añadir carpeta compartida…**. Panel derecho oculto. |
| Carpeta vacía | «Esta carpeta está vacía. Arrastra archivos aquí o usa Añadir.» |
| Leyendo la carpeta (indexación, fase A) | La lista se va llenando; E11: «Leyendo la carpeta… 12.400 elementos». Se puede navegar desde el primer momento. |
| Preparando el historial (indexación, fase B) | Lista completa; los archivos aún no procesados muestran el estado «Preparando historial» (EA-02); E11 con progreso y enlace a V-12. |
| Cargando | Ver estados comunes. |
| Error al leer la carpeta | Franja: «No se puede leer esta carpeta: `<motivo>`» con Reintentar. Motivos: «Acceso denegado por Windows», «El disco F: no está conectado» (EE-08). |
| Sin conexión (V-01.b) | E11: «PC-Salón no está conectado. Puedes abrir lo que tengas descargado y hacer cambios: se entregarán cuando vuelva.» La lista sigue visible con el último estado conocido; los archivos no descargados muestran «No disponible ahora». |
| Carpeta en pausa por seguridad | E11 en aviso: «Freno de seguridad: se han detectado muchos cambios seguidos. Revisar». En la fase 1, informativo; desde la fase 4, los otros equipos siguen viendo la lista anterior. |
| Deshabilitado por fase | E04 y Pendientes (E05) según la convención común. |

---

### V-02 Panel derecho de detalles

**Propósito.** Mostrar todo lo que se sabe del elemento seleccionado (o de la carpeta actual si no hay selección) y ofrecer sus acciones. Es la principal fuente de estados observables para quien prueba.

**Fase.** 1. Fase 3: bloques de disponibilidad y «Compartida con». Fase 4: cambios por entregar.

```
┌ informe.md ────────────────────────── (E01) ┐
│ Texto · Versión 7 · Al día                  │
│ Proyectos › capítulos                       │
│ [Abrir] [Historial] [Más acciones ▾] (E02-3)│
├─────────────────────────────────────────────┤
│ Detalles │ Versiones │ Actividad      (E04) │
├─────────────────────────────────────────────┤
│ Tamaño           12 KB                 (E05)│
│ Modificado       hoy 10:32                  │
│ Último cambio    fuera de Atmosphere        │
│ Versión actual   v7 (de 7)                  │
│ Tipo             Texto                      │
│                                             │
│ Cómo se protege                        (E06)│
│ Historial completo, con diferencias         │
│ línea a línea. También se guardan los       │
│ cambios hechos fuera de Atmosphere.         │
│                                             │
│ [ ] Protegido                          (E07)│
│                                             │
│ ▸ Información técnica                  (E10)│
└─────────────────────────────────────────────┘
```

**Elementos.**

| ID | Elemento | Contenido y comportamiento | Fase |
|---|---|---|---|
| V-02-E01 | Cabecera | Icono de tipo, nombre (seleccionable como texto), línea «`<Tipo>` · Versión `N` · `<estado>`», ruta dentro de la carpeta compartida. En archivos de otro equipo, añade «Guardado en `<alias>`». | 1 |
| V-02-E02 | Botones principales | Dos o tres según la tabla 2.3. | 1 |
| V-02-E03 | «Más acciones ▾» | Resto de acciones según 2.3. | 1 |
| V-02-E04 | Pestañas | **Detalles**, **Versiones**, **Actividad**. La pestaña elegida se mantiene al cambiar de selección. | 1 |
| V-02-E05 | Bloque de detalles de archivo | Tamaño · Modificado · Último cambio (origen y equipo: «fuera de Atmosphere», «desde Atmosphere», «desde PC-Salón») · Versión actual («v7 de 7») · Tipo (Texto / Documento / Multimedia o comprimido) · si procede, «El contenido no coincide con la extensión: se trata como documento». Y el espacio (`D-70`): **Tamaño** (lo que ocupa el archivo en el disco) y **Su historial** («1,1 MB en 12 versiones»), contando una vez los trozos que comparten sus versiones; si además comparte trozos con otros archivos, «una parte se comparte con otros archivos». Multimedia: «Sin historial: no ocupa nada más». Se calcula al seleccionarlo. | 1 |
| V-02-E06 | Bloque «Cómo se protege» | Una frase según el caso: **Texto o documento bajo el umbral**: «Historial completo. También se guardan los cambios hechos fuera de Atmosphere.» (texto añade «con diferencias línea a línea»). **Archivo grande**: «Archivo grande (más de 50 MB). Sus versiones se guardan si lo cambias desde Atmosphere. Si lo cambias directamente en el Explorador, la versión anterior no se puede recuperar.» **Multimedia**: «Sin historial de versiones. Si lo sustituyes desde Atmosphere, el anterior va a la papelera. Si lo sobrescribes o lo borras en el Explorador, no se puede recuperar desde Atmosphere.» **Regla «Sin historial»**: «Sin historial por la regla `<patrón>`.» **Preparando**: «Todavía se está preparando su historial. Hasta que termine, un cambio hecho fuera de Atmosphere no se podría deshacer.» | 1 |
| V-02-E07 | Interruptor «Protegido» | Marca o desmarca. Si la protección viene de una carpeta superior: interruptor activo y bloqueado, con «Protegido por la carpeta `x`». Debajo, una línea de ayuda: «Atmosphere pedirá una confirmación aparte antes de borrarlo, sustituirlo o moverlo.» (`D-89`). Desde la fase 4 se añade: «Otros equipos necesitarán tu aprobación.» En archivos de otro equipo es solo lectura. | 1 |
| V-02-E08 | Bloque «Disponibilidad» | Solo en archivos de otro equipo: estado («Solo en PC-Salón», «Descargado, al día», «Descargado, desactualizado»), casilla **Disponible sin conexión**, «Ocupa en este equipo: 12 KB», botón **Quitar de este equipo**. | 3 |
| V-02-E09 | Bloque «Cambios por entregar» | Solo si el elemento tiene cambios en Pendientes: lista corta («Nueva versión · Por entregar · creado hoy 10:40»), y el texto «Este cambio solo existe en este equipo hasta que PC-Salón lo reciba.» Enlace a V-09. | 4 |
| V-02-E10 | «Información técnica» (plegado) | Identificador del archivo (`file_id`), hash de la versión actual, cómo está guardada la versión actual (`bloques` / `archivo entero` / `no conservado`), nº de cambio de su última modificación, y en archivos remotos la versión base que tiene este equipo. Cada valor con botón Copiar. Se recuerda si está plegado o no. | 1 |
| V-02-E11 | Pestaña «Versiones» | Las últimas 10 versiones (nº, fecha, origen, +/− líneas) y el botón **Ver todo el historial** (V-03.a). Clic en una versión abre V-03.b comparándola con la anterior. | 1 |
| V-02-E12 | Pestaña «Actividad» | Las últimas 10 entradas de la actividad de ese elemento, y **Ver toda** (V-05 filtrada por el elemento). | 1 |
| V-02-E13 | Resumen de carpeta | Para una subcarpeta: nº de archivos y carpetas dentro, tamaño total (se calcula al seleccionarla: «Calculando…»), protegida o no. | 1 |
| V-02-E14 | Resumen de carpeta compartida | Sin selección en la raíz, o al seleccionar la carpeta compartida en la barra lateral: Guardada en (Este equipo / alias) · Ubicación en el disco (con **Mostrar en el Explorador**) · Archivos y carpetas · Estado (sección 4.2) · Último cambio (fecha y nº de cambio) · Reglas activas (n, enlace a V-07) · Freno de seguridad (Activado). | 1 |
| V-02-E15 | Bloque «Compartida con» | Lista de equipos con acceso, con su perfil («Editar»; si revisas sus cambios, «Editar · revisas sus cambios») y si están al día: «Al día» o «Va por detrás: 37 cambios (visto por última vez ayer 22:10)». En la fase 1-2: «Aún no la compartes con ningún equipo.» con el botón **Compartir con…** deshabilitado por fase. | 3 (hueco desde 1) |
| V-02-E16 | Bloque «Espacio ocupado» (`D-70`) | En el resumen de carpeta compartida, dos cifras y su desglose: **Archivos** (lo que ocupan los archivos actuales en el disco) y **Gestión** (lo que cuesta gestionarlos, con el porcentaje sobre los archivos): Historial (versiones guardadas) · Papelera · Lista y registro (la base de datos) · Temporales en curso; y **Total**. Nota: «Todo vive en el mismo disco (F:)». Para una carpeta de otro equipo: «En PC-Salón: 120 GB · Descargado en este equipo: 1,2 GB · Gestión en este equipo: 30 MB (lista, cambios enviados)». | 1 |
| V-02-E17 | Resumen de selección múltiple | «5 elementos · 34 MB» y las acciones comunes. | 1 |
| V-02-E18 | Aviso contextual | Una caja de aviso, sobre el bloque de detalles, cuando el elemento está en un estado que requiere atención: en uso, nombre no válido (con **Renombrar a "x"**), contenido no conservado, copia en conflicto (con **Comparar**). | 1 |

**Acciones.** Las del explorador (V-01) más:

| Acción | Resultado observable |
|---|---|
| Activar «Protegido» (E07) | El interruptor queda activado, la fila de la lista muestra el estado «Protegido» y la actividad registra «Protegió `<elemento>`». |
| Marcar «Disponible sin conexión» (E08) | Si no estaba descargado, aparece la tarea en V-12 y el estado pasa a «Descargando 0 %» y luego a «Disponible sin conexión». |
| «Quitar de este equipo» (E08) | El estado pasa a «Solo en `<alias>`»; «Ocupa en este equipo» pasa a 0. Si tiene cambios por entregar, la acción está deshabilitada con el motivo (A-31). |
| Desplegar «Información técnica» (E10) | Se ven los identificadores; Copiar deja el valor en el portapapeles y muestra «Copiado». |

**Estados.**

| Estado | Qué se ve |
|---|---|
| Sin selección y sin carpeta abierta | «Selecciona un archivo o una carpeta para ver sus detalles.» |
| Cargando | Cabecera con el nombre al momento; bloques con «Cargando…». |
| Error | En el bloque afectado: «No se ha podido leer el historial de este archivo» + Reintentar. El resto del panel sigue funcionando. |
| Sin conexión (archivo de otro equipo) | Las pestañas Versiones y Actividad muestran «Necesitas que `<alias>` esté conectado para ver el historial completo.» con lo que hubiera en memoria. |
| Deshabilitado por fase | E15 en la fase 1-2 según la convención común. |

---

### V-03 Historial y diferencias

**Propósito.** Ver todas las versiones de un archivo, compararlas y restaurar una anterior.

**Fase.** 1. Fase 3: historial de archivos de otro equipo. Fase 4: comparación a tres bandas de un conflicto (V-03.c).

**Subvistas.**

- **V-03.a** Lista de versiones.
- **V-03.b** Diferencias lado a lado (texto) o comparación de datos (documento).
- **V-03.c** Comparar un conflicto: original, actual y tu versión (fase 4).

Se abre en la zona central, con el panel derecho mostrando la versión seleccionada. `Esc` vuelve al explorador.

```
V-03.a
┌ Historial de informe.md                                         [Cerrar ✕] ┐
│ Texto · Proyectos › capítulos · Historial completo, con diferencias  (E01) │
│ [Comparar seleccionadas] [Comparar con la actual] [Restaurar esta versión] │
│ [Abrir esta versión] [Guardar una copia…]                            (E06) │
├────────────────────────────────────────────────────────────────────────────┤
│ [ ] Nº │ Fecha          │ Origen                  │ Cambios  │ Tamaño       │
│ [ ] v7 │ hoy 10:32      │ fuera de Atmosphere     │ +12 −3   │ 12 KB Actual │
│ [x] v6 │ hoy 09:15      │ desde Atmosphere        │ +1 −1    │ 11 KB        │
│     ── │ ayer 18:00     │ Renombrado de "borrador.md" a "informe.md"   (E03) │
│ [x] v5 │ ayer 17:40     │ restaurada de la v3     │ +40 −2   │ 11 KB        │
│ [ ] v1 │ 10/11 12:00    │ versión inicial         │          │  8 KB        │
└────────────────────────────────────────────────────────────────────────────┘

V-03.b
┌ informe.md: v6 ⇄ v7                                              [Cerrar ✕] ┐
│ Izquierda [v6 hoy 09:15 ▾]   Derecha [v7 hoy 10:32 (actual) ▾]       (E08) │
│ ◂ Anterior  Cambio 2 de 5  Siguiente ▸   (●) Solo cambios ( ) Todo (E09-10)│
├─────────────────────────────────────┬──────────────────────────────────────┤
│ 12   El presupuesto es de 300 €.    │ 12   El presupuesto es de 300 €.     │
│ 13 − Plazo: marzo.                  │ 13 + Plazo: abril.                   │
│                                     │ 14 + Revisado por Ana.               │
├─────────────────────────────────────┴──────────────────────────────────────┤
│ Izquierda: UTF-8, CRLF · Derecha: UTF-8, CRLF          (E12)               │
│                                   [Restaurar la versión de la izquierda] (E14)│
└────────────────────────────────────────────────────────────────────────────┘
```

**Elementos.**

| ID | Elemento | Contenido y comportamiento | Fase |
|---|---|---|---|
| V-03-E01 | Cabecera | Nombre actual, tipo, ruta y la frase de «Cómo se protege» (V-02-E06). Para archivos de otro equipo: «Guardado en `<alias>`». | 1 |
| V-03-E02 | Tabla de versiones | Columnas: casilla, **Nº** (v1…vN), **Fecha**, **Origen** («versión inicial», «desde Atmosphere», «fuera de Atmosphere», «desde `<alias>`», «restaurada de la v`N`»), **Cambios** (`+líneas −líneas`, solo texto), **Tamaño**. La más reciente arriba. | 1 |
| V-03-E03 | Filas de evento | Filas sin número, intercaladas por fecha: «Renombrado de "a" a "b"», «Movido de `x` a `y`», «Enviado a la papelera», «Restaurado de la papelera», «Protegido». | 1 |
| V-03-E04 | Marca «Actual» | En la versión actual, etiqueta «Actual». | 1 |
| V-03-E05 | Selección para comparar | Casillas; como máximo dos. Con dos marcadas se habilita «Comparar seleccionadas». | 1 |
| V-03-E06 | Acciones | **Comparar seleccionadas** · **Comparar con la actual** · **Abrir esta versión** (abre una copia temporal de solo lectura con su programa) · **Guardar una copia…** (diálogo de guardar de Windows) · **Restaurar esta versión** (A-07). Deshabilitadas en versiones con contenido no conservado. | 1 |
| V-03-E07 | Fila de contenido no conservado | La versión aparece con el estado «Contenido no conservado» (EA-08), sin casilla y con la explicación al seleccionarla: «Este contenido se sobrescribió fuera de Atmosphere y no se guardó. Queda constancia de su tamaño, su fecha y su huella.» | 1 |
| V-03-E08 | Selectores de versión | Izquierda y derecha, desplegables con todas las versiones. Cambiarlos recalcula la comparación. | 1 |
| V-03-E09 | Navegación de cambios | «◂ Anterior · Cambio `i` de `n` · Siguiente ▸» (`F7` / `Mayús+F7`). Con 0 cambios: «Las dos versiones son idénticas.» | 1 |
| V-03-E10 | Modo de vista | **Solo cambios** (con 3 líneas de contexto, bloques plegados «… 120 líneas iguales …» que se despliegan con clic) o **Todo el archivo**. | 1 |
| V-03-E11 | Paneles lado a lado | Números de línea a ambos lados. Cada línea cambiada lleva un signo en el margen además del fondo: `−` eliminada (izquierda), `+` añadida (derecha), `~` modificada (en ambos lados, con la parte cambiada de la línea subrayada). Las líneas se alinean; los huecos se rellenan con una banda vacía. Desplazamiento sincronizado. | 1 |
| V-03-E12 | Pie de codificación | Codificación y final de línea de cada lado («UTF-16 LE, CRLF»). Si solo cambian los finales de línea: «Solo cambian los finales de línea (CRLF → LF).» | 1 |
| V-03-E13 | Comparación de datos (documentos) | Para documentos y multimedia: tabla de dos columnas con Tamaño, Fecha, Origen, Equipo, Huella (hash abreviado). Encima: «Este tipo de archivo no se puede comparar por dentro. Ábrelos para ver la diferencia.» con **Abrir las dos**. | 1 |
| V-03-E14 | «Restaurar la versión de la izquierda» | Igual que «Restaurar esta versión» (A-07). Oculto si la izquierda es la actual. | 1 |
| V-03-E15 | Comparación a tres bandas | Tres columnas: **Original** (la versión sobre la que se trabajó), **Actual** (la del otro equipo), **Tu versión** (la copia en conflicto). Mismas marcas que E11, cada una respecto al Original. Para documentos, la tabla de datos de E13 con tres columnas. | 4 |
| V-03-E16 | Acciones de resolución | **Quedarme con la actual** (la copia en conflicto va a la papelera) · **Usar la mía** (crea una versión nueva del original con el contenido de la copia y envía la copia a la papelera) · **Dejar las dos** (cierra la vista sin cambios) · **Abrir las dos para juntarlas a mano**. Cada acción, desde un equipo que no la guarda, se convierte en cambios normales sujetos a permisos. | 4 |

**Acciones.**

| Acción | Resultado observable |
|---|---|
| Comparar con la actual | Se abre V-03.b con la versión elegida a la izquierda y la actual a la derecha. |
| Restaurar esta versión (tras A-07) | Aparece una versión nueva arriba de la tabla: «v8 · ahora · restaurada de la v3», marcada como Actual, con el mismo tamaño y la misma huella (E10 del panel) que la v3. El archivo del disco tiene ese contenido. La actividad registra «Restauró la v3 (nueva v8)». La v4 a v7 siguen en la lista. |
| Restaurar con el archivo abierto en otro programa | La restauración queda en espera: la fila del explorador muestra «En uso por otro programa» (EA-05) y aparece A-13. Al cerrar el programa se aplica sola y aparece la v8. |
| Abrir esta versión | Se abre una copia temporal con su programa; el título de la ventana del programa muestra el nombre con «(v3, solo lectura)». Modificarla no afecta a nada. |
| Guardar una copia… | Diálogo de guardar; el nombre propuesto es `informe (v3).md`. Si el destino está dentro de una carpeta compartida, aparece allí como archivo nuevo. |

**Estados.**

| Estado | Qué se ve |
|---|---|
| Una sola versión | La tabla con v1 y el texto «Este archivo solo tiene una versión. Las siguientes aparecerán aquí cuando cambie.» Comparar, deshabilitado. |
| Archivo sin historial (multimedia o regla) | En lugar de la tabla: «`<nombre>` no tiene historial de versiones porque `<es un archivo multimedia / lo indica la regla x>`.» Se muestran igualmente las filas de evento (renombrados, movimientos). |
| Cargando la comparación | «Comparando…»; en archivos de más de 5 MB, barra de progreso. |
| Texto demasiado grande o codificación desconocida | Se trata como documento: tabla E13 y el texto «No se puede comparar línea a línea: el archivo es demasiado grande o su codificación no se reconoce.» |
| Error al reconstruir una versión | «No se ha podido recuperar la v3: el historial está dañado en esa parte. Las demás versiones no se ven afectadas.» y entrada de aviso en la actividad. (Criterio de salida de la fase 1: bloque dañado.) Set L (`D-86`): lo encuentra «Comprobar carpeta»; la versión sale «Dañada» en la lista, con este texto en el panel, y no se abre, compara ni restaura. La entrada en la actividad queda para cuando falle al usarla (sin hacer). |
| Sin conexión (archivo de otro equipo) | «`<alias>` no está conectado. El historial se verá cuando vuelva.» |
| Deshabilitado por fase | V-03.c no existe hasta la fase 4; en conflictos de la fase 4 se abre desde V-09 o desde la copia en conflicto. |

---

### V-04 Papelera

> **Set K de la fase 1 (2026-12-19, `D-85`).**
>
> - **Cómo se abre:** «Papelera», en «Vistas» de la barra lateral; Ir › Papelera (Ctrl+Mayús+Supr); Carpeta › Papelera de esta carpeta (con la carpeta como filtro).
> - **Enviar a la papelera** (V-01): `Supr`, Editar › Enviar a la papelera o el botón de la barra de acciones. El archivo o la carpeta va también a la papelera del sistema, como al borrar en el Explorador o el Finder. A-06 si son más de 20 elementos o una carpeta con más de 100 dentro. La notificación «Enviado a la papelera · Deshacer» (y `Ctrl+Z`) lo restaura.
> - **«Por»** es «desde Atmosphere» o «fuera de Atmosphere» (el equipo, «Este equipo», va en la descripción emergente: en la fase 1 siempre es este).
> - **¿Se puede recuperar?:** «Sí», «Sí (n elementos)», «No: está en la Papelera de Windows» («en la Papelera» en el Mac) o, de una carpeta, «En parte: x de n archivos se pueden recuperar». Restaurar una carpeta «en parte» devuelve lo que se puede y la notificación dice cuántos siguen en la papelera.
> - **La tabla:** doble clic o `Intro` restaura; en una carpeta, doble clic o `→` / `←` la despliegan y pliegan (E04). Lo de dentro no repite fecha ni origen. «Ubicación original» lleva delante la carpeta compartida solo con «Todas» y más de una.
> - **E07** suma el tamaño de lo que hay en la papelera. E08 es de las fases 3 y 4.
> - **El panel** dice de dónde es, cuándo y desde dónde se envió, su tamaño y si se puede recuperar; si no, por qué y dónde buscarlo.
> - **A-15** sale como notificación (agrupada si llegan varias a la vez) con «Ver en la actividad», y en la actividad como aviso.

**Propósito.** Ver lo enviado a la papelera y recuperarlo.

**Fase.** 1. Fase 3-4: papelera de carpetas de otros equipos según permisos. Fase 5: eliminar definitivamente.

```
┌ Papelera                       Carpeta: [Todas ▾] (E01)  Buscar… (E02)        ┐
│ 14 elementos · ocupan 220 MB en el historial                           (E07)  │
│ [Restaurar] [Ver historial] [Eliminar definitivamente (próximamente)]  (E06)  │
├────────────────────────────────────────────────────────────────────────────────┤
│ Nombre          │ Ubicación original    │ Enviado      │ Por            │ ¿Se puede recuperar? │
│ ▸ fotos-2024    │ Fotos ›               │ hoy 11:00    │ desde Atmosphere│ Sí (230 elementos)  │
│   informe.md    │ Proyectos › capítulos │ ayer 18:00   │ fuera de Atmos. │ Sí                  │
│   viaje.jpg     │ Fotos › 2026          │ ayer 17:00   │ fuera de Atmos. │ No: está en la Papelera de Windows │
└────────────────────────────────────────────────────────────────────────────────┘
```

**Elementos.**

| ID | Elemento | Contenido y comportamiento | Fase |
|---|---|---|---|
| V-04-E01 | Selector de carpeta compartida | «Todas» o una concreta. Al entrar desde el menú Carpeta, viene filtrado. | 1 |
| V-04-E02 | Búsqueda | Por nombre. | 1 |
| V-04-E03 | Tabla | Columnas: **Nombre**, **Ubicación original**, **Enviado** (fecha), **Por** (origen y equipo), **Tamaño**, **¿Se puede recuperar?**. Orden: más reciente primero. | 1 |
| V-04-E04 | Fila de carpeta borrada | Una sola fila con «(n elementos)»; se despliega para ver su contenido tal como estaba al borrarla y restaurar un elemento suelto. | 1 |
| V-04-E05 | Fila no recuperable | Multimedia o archivo grande borrado en el Explorador: «No: está en la Papelera de Windows» (o «No: se sobrescribió fuera de Atmosphere»). Seleccionable para ver el detalle, sin la acción Restaurar. | 1 |
| V-04-E06 | Acciones | **Restaurar** · **Ver historial** · **Eliminar definitivamente** (fase 5, solo en carpetas de este equipo; antes, visible y deshabilitada). | 1 (Eliminar: 5) |
| V-04-E07 | Resumen | «`n` elementos · ocupan `x` en el historial». | 1 |
| V-04-E08 | Papelera de una carpeta de otro equipo | Al filtrar por una carpeta de otro equipo: la lista que envía ese equipo. Restaurar se convierte en un cambio enviado (requiere el permiso Restaurar). Sin «Eliminar definitivamente». | 4 (ver: 3) |

**Acciones.**

| Acción | Resultado observable |
|---|---|
| Restaurar | La fila desaparece de la papelera; el elemento aparece en su ubicación original en el explorador con todas sus versiones y una fila de evento «Restaurado de la papelera». Si la carpeta original ya no existe, se recrean solo las carpetas necesarias (6.10), que aparecen en el explorador. Si el nombre está ocupado, se restaura con el nombre que genere el núcleo (ver `PA-05`) y la notificación lo dice: «Restaurado como "informe (restaurado).md" porque ya había otro con ese nombre». |
| Restaurar una carpeta | Vuelve con lo que tenía dentro al borrarla (el contador «n elementos» coincide con lo que aparece). |
| Restaurar un elemento de una carpeta borrada | Aparece el archivo y las carpetas mínimas para llegar a él; la carpeta borrada sigue en la papelera sin ese elemento. |
| Eliminar definitivamente (fase 5) | A-08 con desbloqueo local (A-09). La fila desaparece; el resumen E07 baja; la actividad registra «Eliminó definitivamente». |

**Estados.**

| Estado | Qué se ve |
|---|---|
| Vacía | «La papelera está vacía. Lo que elimines desde Atmosphere aparecerá aquí y se podrá recuperar.» |
| Cargando / error | Estados comunes. |
| Sin conexión (carpeta de otro equipo) | «`<alias>` no está conectado. La papelera de esta carpeta se verá cuando vuelva.» |
| Deshabilitado por fase | «Eliminar definitivamente» hasta la fase 5. |

---

### V-05 Actividad

> **Set I de la fase 1 (2026-12-17, `D-83`).**
>
> - **Cómo se abre:** «Actividad», en «Vistas» de la barra lateral; Ir › Actividad (Ctrl+Mayús+L); el botón «Actividad» de la cabecera del explorador y Carpeta › Actividad de esta carpeta (con la subcarpeta abierta como filtro).
> - **Lo que no sale en la fase 1** (`D-82`): el ámbito «Este equipo», el filtro y la columna Equipo (sería siempre «Este equipo»; se ve en el panel) y la columna Resultado (todo es «hecho» o «aplicada»).
> - **Los filtros (E02):** carpeta compartida (o todas, que añade la columna Carpeta), acción, desde, hasta y «Solo avisos». La subcarpeta sale como etiqueta con ✕.
> - **Las acciones de E03 en la fase 1:** «Compartió la carpeta», «Añadió», «Nueva versión (fuera de Atmosphere)», «Nueva versión sin copia: falta espacio», «Sustituido sin poder recuperar la vN», «Dejó de conservar la vN (límite de versiones)», «Restauró la vN (ahora es la vM)», «Dejó de ignorarse», «Pasó a ignorarse (reglas)»; desde el set K, «Envió a la papelera», «Eliminado fuera de Atmosphere (en la papelera)», «Eliminado fuera de Atmosphere sin poder recuperarlo» (aviso, A-15) y «Restauró de la papelera».
> - **El panel (E05):** **Ir al elemento** (con doble clic o Intro) y **Ver el historial**.
> - **«Comprobar el registro» (E06):** comprueba también los puntos de control firmados y el testigo de `device.sqlite`. Si dura más de 2 s, sale en Tareas como «Comprobando el registro».

**Propósito.** Registro de quién hizo qué, cuándo y desde dónde, en cada carpeta compartida y en este equipo. Es el sitio donde se ven los cambios hechos fuera de Atmosphere, los irrecuperables y los duplicados.

**Fase.** 1 (actividad de las carpetas de este equipo). Fase 2: actividad de este equipo (emparejamientos, conexiones). Fase 3: confirmaciones de otros equipos.

```
┌ Actividad   Ámbito: (●) Carpeta [Proyectos ▾]  ( ) Este equipo (E01)                 ┐
│ Equipo [Todos ▾] Acción [Todas ▾] Desde [  ] Hasta [  ] [ ] Solo avisos  (E02)        │
│                                                       [Comprobar el registro] (E06)  │
├────────────────────────────────────────────────────────────────────────────────────────┤
│ Fecha       │ Equipo     │ Acción                         │ Elemento      │ Nº cambio │
│ hoy 10:32   │ Este equipo│ Nueva versión (fuera de Atm.)  │ informe.md    │ 1.234     │
│ hoy 10:20 (!)│ Este equipo│ Sustituido sin poder recuperar │ viaje.jpg     │ 1.233     │
│ hoy 09:00   │ PC-Salón   │ Descargó · confirmado          │ plano.psd     │ —         │
└────────────────────────────────────────────────────────────────────────────────────────┘
```

**Elementos.**

| ID | Elemento | Contenido y comportamiento | Fase |
|---|---|---|---|
| V-05-E01 | Ámbito | **Carpeta** (con selector de carpeta compartida; «Todas» combina) o **Este equipo**. «Este equipo» está deshabilitado por fase en la fase 1. | 1 (Este equipo: 2) |
| V-05-E02 | Filtros | Equipo, tipo de acción, rango de fechas, «Solo avisos». Los filtros activos se muestran como etiquetas con ✕. | 1 |
| V-05-E03 | Tabla | **Fecha**, **Equipo** («Este equipo» o alias), **Acción** (verbo + origen: «Nueva versión (fuera de Atmosphere)», «Añadió», «Renombró», «Movió», «Envió a la papelera», «Restauró», «Restauró la v3», «Protegió», «Sustituyó» , «Descargó», «Descargó una copia», «No aplicado», «Conflicto», «Freno de seguridad», «Emparejó», «Revocó»…), **Elemento**, **Resultado** (si no es «hecho»), **Nº de cambio**. Más reciente arriba; carga por páginas. | 1 |
| V-05-E04 | Entradas de aviso | Llevan el icono de aviso y forma de fila destacada: «Sustituido sin poder recuperar», «Eliminado fuera de Atmosphere (no recuperable)», «Posible duplicado de `x`», «Freno de seguridad activado», «Contenido no conservado: falta espacio», «No aplicado». Al seleccionarlas, el panel derecho explica qué pasó y qué se puede hacer. | 1 |
| V-05-E05 | Detalle en el panel derecho | Todos los campos de la entrada, el texto del aviso si lo es, y en la sección plegada «Información técnica»: identificador de la entrada y del cambio, firma («firmada por `<equipo>`»), confirmación («confirmado por PC-Salón», fase 3). Botón **Ir al elemento**. | 1 |
| V-05-E06 | «Comprobar el registro» | Comprueba la cadena del registro de la carpeta (o de todas). Muestra una tarea en V-12 si dura más de 2 s. | 1 (básica, ver `PA-04`) |
| V-05-E07 | Resultado de la comprobación | Franja: «Registro correcto: 12.345 entradas comprobadas, la última hoy 10:32.» o, en peligro, «El registro de Proyectos se ha modificado fuera de Atmosphere a partir de la entrada del 12/11 18:00. Las entradas anteriores son correctas.» con **Ver la entrada**. | 1 |
| V-05-E08 | Marca de confirmación | En entradas de intercambio con otro equipo: «confirmado por `<alias>`» o «sin confirmar todavía». | 3 |

**Acciones.**

| Acción | Resultado observable |
|---|---|
| Filtrar | La tabla se reduce y el encabezado muestra «`n` entradas con estos filtros». |
| Ir al elemento | Abre el explorador en la carpeta y selecciona el elemento; si está en la papelera, abre V-04 con él seleccionado; si ya no existe, «Este elemento ya no existe» con **Ver como estaba** (V-14 en ese nº de cambio). |
| Comprobar el registro | Resultado E07. Con una entrada alterada a mano, aparece el aviso de peligro (criterio de salida de la fase 1). |
| Posible duplicado › Ver los dos | Enseña los dos archivos, dónde está cada uno hoy, su tamaño y su fecha, con **Ir a este** en cada uno (el explorador solo selecciona uno). |

**Estados.**

| Estado | Qué se ve |
|---|---|
| Vacío | «Todavía no hay actividad en `<carpeta>`.» |
| Sin resultados con filtros | «Ninguna entrada coincide con estos filtros.» + **Quitar filtros**. |
| Cargando / error | Comunes. |
| Sin conexión | No aplica: la actividad de una carpeta de otro equipo muestra lo que este equipo registró (sus propias acciones); la completa requiere el permiso «Ver toda la actividad» y conexión: «Para ver toda la actividad, `<alias>` tiene que estar conectado.» |
| Deshabilitado por fase | Ámbito «Este equipo» (fase 1). |

---

### V-06 Crear carpeta compartida y análisis de la carpeta

**Propósito.** Convertir una carpeta de este equipo en carpeta compartida, después de enseñar qué contiene y qué conviene no compartir (`D-26`, 6.11).

**Fase.** 1. Se abre como ventana modal sobre la principal, en cuatro pasos. «Analizar de nuevo» (V-07) reutiliza V-06.b sin el antivirus y sin crear nada.

**Subvistas.**

- **V-06.a** Elegir carpeta.
- **V-06.b** Análisis.
- **V-06.c** Nombre y opciones.
- **V-06.d** Resumen.

```
V-06.b
┌ Añadir carpeta compartida · Paso 2 de 4: Análisis ─────────────────────────────┐
│ F:\Proyectos                                                                   │
│  ✓ Contenido               12.400 archivos · 830 carpetas · 4,2 GB      (E04) │
│                            Más frecuentes: .js (8.000), .md (900), .png (300)  │
│  (!) Parece un proyecto de código                                       (E06) │
│      [x] Ignorar carpetas generadas: node_modules/, dist/ … (10.900 archivos) │
│      [x] Guardar .git/ sin historial                                           │
│  (!) Archivos que no se suelen compartir (2)                            (E05) │
│      [x] Ignorar  .env                                                         │
│      [x] Ignorar  claves\servidor.pem                                          │
│  ✓ Enlaces y accesos directos: ninguno                                  (E07) │
│  (!) Nombres que darán problemas en otros equipos (1)                   (E08) │
│      "notas: final.txt" → [notas - final.txt]   [Corregir] [Dejar así]         │
│  ✓ Ubicación: no está dentro de OneDrive, iCloud ni Dropbox            (E09) │
│  ⧗ Antivirus de Windows: analizando… 40 %                              (E10) │
│                                                    [Atrás] [Siguiente] (E15)   │
└────────────────────────────────────────────────────────────────────────────────┘
```

**Elementos.**

| ID | Elemento | Contenido y comportamiento | Fase |
|---|---|---|---|
| V-06-E01 | Selector de carpeta | Botón **Elegir carpeta…** (selector nativo de Windows) o arrastrar una carpeta sobre la ventana. Muestra la ruta elegida. | 1 |
| V-06-E02 | Comprobaciones inmediatas | Al elegir, en menos de 1 s, sin analizar el contenido: la carpeta existe y se puede leer; no es la raíz de un disco; no está dentro de otra carpeta compartida ni contiene una; el disco es NTFS; hay espacio libre por encima de la reserva. Las que fallan impiden seguir (A-18) con el motivo; las que avisan dejan seguir. | 1 |
| V-06-E03 | Progreso del análisis | Cada comprobación de E04 a E10 tiene su línea con estado: pendiente, analizando (con %), ✓ correcto, (!) aviso. El botón Siguiente se habilita cuando terminan todas salvo el antivirus, que puede seguir en segundo plano (su resultado se verá en la actividad). | 1 |
| V-06-E04 | Inventario | Nº de archivos y carpetas, tamaño total, 3 extensiones más frecuentes, nº de archivos grandes («12 archivos de más de 50 MB», enlace a A-02). | 1 |
| V-06-E05 | Archivos sensibles | Lista con casilla **Ignorar** marcada por defecto en cada uno, y el tipo detectado («clave privada», «archivo de contraseñas», «credenciales»). Cada casilla marcada crea una regla «Ignorar» para esa ruta. | 1 |
| V-06-E06 | Plantilla para proyectos de código | Solo si se detecta (`.git`, `package.json`, `Cargo.toml`…): casilla **Ignorar carpetas generadas** (lista de patrones y nº de archivos afectados) y casilla **Guardar .git/ sin historial**. Marcadas por defecto. | 1 |
| V-06-E07 | Enlaces y especiales | Lista informativa: «Se ignorarán: 2 accesos que apuntan fuera de la carpeta, 1 archivo de OneDrive no descargado». | 1 |
| V-06-E08 | Nombres problemáticos | Por cada nombre no portable o que choca con otro sin distinguir mayúsculas: nombre propuesto editable, **Corregir** (renombra en el disco al crear) o **Dejar así** (quedará como «Nombre no válido en otros equipos», EA-07). | 1 |
| V-06-E09 | Ubicación | Aviso si está dentro de OneDrive, iCloud o Dropbox: «Esta carpeta también la sincroniza OneDrive. Puede funcionar, pero los dos programas verán los cambios del otro.» | 1 |
| V-06-E10 | Antivirus de Windows | Estado del análisis con Microsoft Defender: «Sin amenazas», «Defender ha encontrado `n` amenazas: revísalas en Seguridad de Windows» (botón **Abrir Seguridad de Windows**), «No se ha podido analizar: `<motivo>`». En macOS esta línea no aparece. | 1 |
| V-06-E11 | Nombre visible | Por defecto, el nombre de la carpeta. Es el que aparece en la barra lateral y verán otros equipos. Validado como cualquier nombre. | 1 |
| V-06-E12 | Opciones avanzadas (plegadas) | **Umbral de archivo grande** (50 MB), **Agrupar guardados automáticos** (activado). Con su explicación de una línea. | 1 |
| V-06-E13 | Resumen | Qué se va a compartir («11.400 archivos, 1,1 GB»), qué se ignora (reglas creadas), qué nombres se corrigen, y una línea con el espacio estimado del historial inicial. Texto final: «Los archivos se quedan donde están. Atmosphere guardará su historial en F:\.atmosphere.» | 1 |
| V-06-E14 | Botón «Crear carpeta compartida» | En el paso 4. | 1 |
| V-06-E15 | Navegación del asistente | **Atrás**, **Siguiente**, **Cancelar**. Cancelar en cualquier paso no deja nada creado (comprobable: la barra lateral no cambia y no existe `.atmosphere\<id>` nuevo). | 1 |

**Acciones.**

| Acción | Resultado observable |
|---|---|
| Elegir la raíz de un disco, una carpeta dentro de otra compartida, o un disco exFAT/FAT32 | E02 marca la comprobación como fallida, A-18 con el motivo, Siguiente deshabilitado. |
| Analizar una carpeta con una clave `.ssh` y un enlace que apunta fuera | E05 lista la clave, E07 lista el enlace (criterio de salida de la fase 1). |
| Analizar una carpeta con `node_modules` | Aparece E06; aceptado, tras crear, esas entradas no aparecen en el explorador y sí con «Mostrar elementos ignorados». |
| Crear carpeta compartida | La ventana se cierra; la carpeta aparece en V-01-E01 con «Leyendo la carpeta…» y se abre en la zona central; aparece una tarea en V-12; la actividad registra «Creó la carpeta compartida» y una entrada por cada regla creada. |

**Estados.**

| Estado | Qué se ve |
|---|---|
| Análisis en curso | E03 con progreso por línea; Siguiente deshabilitado hasta terminar lo obligatorio. |
| Carpeta vacía | Inventario: «La carpeta está vacía.» El resto ✓. Se puede crear. |
| Error de lectura durante el análisis | La línea afectada: «No se ha podido leer `x` (acceso denegado)»; el análisis sigue con el resto. |
| Antivirus no disponible | E10: «No se ha podido usar el antivirus de Windows (está desactivado o lo gestiona otro programa).» No impide seguir. |
| Sin conexión | No aplica. |
| Deshabilitado por fase | No aplica. |

---

### V-07 Ajustes de la carpeta compartida

**Propósito.** Configurar una carpeta compartida: reglas, umbrales, agrupación de guardados, protegidos, y equipos con acceso y permisos.

**Fase.** 1 (General, Reglas, Versiones y protección). Fase 3: Equipos con acceso con «Ver la lista» y «Abrir y descargar». Fase 4: resto de permisos, límites. En carpetas de otro equipo se muestra V-07.e en su lugar.

Se abre en la zona central con pestañas.

**Subvistas.**

- **V-07.a** General.
- **V-07.b** Reglas.
- **V-07.c** Versiones y protección.
- **V-07.d** Equipos con acceso.
- **V-07.e** Esta carpeta en este equipo (carpetas de otro equipo, fase 3).

```
V-07.b
┌ Ajustes de «Proyectos»   General │ Reglas │ Versiones y protección │ Equipos con acceso ┐
├──────────────────────────────────────────────────────────────────────────────────────────┤
│ Qué hacer con cada archivo. Por defecto, se guardan sus versiones.                       │
│ Patrón              │ Qué hacer           │ Afecta a        │                     (E07) │
│ node_modules/       │ Ignorar             │ 10.200 archivos │ [Editar] [Quitar]         │
│ .git/               │ Sin historial       │ 400 archivos    │ [Editar] [Quitar]         │
│ [+ Añadir regla]  [Aplicar plantilla de código]                                (E08,E10)│
│ ▸ Siempre ignorados (temporales del sistema): ~$*, *.tmp, Thumbs.db…            (E09) │
└──────────────────────────────────────────────────────────────────────────────────────────┘
```

**Elementos.**

| ID | Elemento | Contenido y comportamiento | Fase |
|---|---|---|---|
| V-07-E01 | Pestañas | General · Reglas · Versiones y protección · Equipos con acceso (deshabilitada por fase hasta la 3). | 1 |
| V-07-E02 | Nombre visible | Editable. Cambiarlo no cambia el nombre de la carpeta en el disco. | 1 |
| V-07-E03 | Ubicación | Ruta en el disco (solo lectura), sistema de archivos, estado del cifrado de ese disco (`D-73`), **Mostrar en el Explorador**. | 1 |
| V-07-E04 | Espacio ocupado | Archivos · Historial · Papelera · Total, y el espacio libre del disco con el espacio reservado: «F: 120 GB libres (10 GB reservados para el historial)». | 1 |
| V-07-E05 | «Analizar de nuevo» | Abre V-06.b sin antivirus; las sugerencias que se acepten crean reglas o renombran. | 1 |
| V-07-E06 | «Quitar carpeta compartida…» | A-19. | 1 |
| V-07-E07 | Tabla de reglas | **Patrón**, **Qué hacer** (Guardar versiones / Sin historial / Ignorar), **Afecta a** (nº de elementos actuales), Editar, Quitar. | 1 |
| V-07-E08 | «Añadir regla» | Diálogo en línea: patrón (con ejemplos: `carpeta/`, `*.log`), qué hacer, y vista previa «Afectaría a `n` elementos» con los 5 primeros. **Guardar** / **Cancelar**. | 1 |
| V-07-E09 | Siempre ignorados | Lista fija, solo lectura, plegada. | 1 |
| V-07-E10 | «Aplicar plantilla de código» | Añade las reglas de 6.5 que falten, con vista previa. | 1 |
| V-07-E23 | Comprobar la carpeta (set L, HU-1.42, `D-86`) | En General: última comprobación (fecha y lo que tardó), resultado («✓ Correcto: `n` archivos y `m` versiones del historial» o «(!) `n` diferencias con el disco · `m` versiones dañadas · `k` problemas en la lista») y **Comprobar carpeta**. Mientras va: qué hace (esperando los últimos cambios, disco, historial, lista, volviendo a mirar), barra de avance por bytes y **Cancelar**. Con diferencias, la tabla Ruta · Qué no coincide (las 50 primeras) y **Arreglar** («lo que hay en el disco manda»). Con versiones dañadas, la tabla Archivo (abre su historial) · Versión y motivo. Lo que otro programa tenía abierto, en una línea aparte. | 1 |
| V-07-E11 | Umbral de archivo grande | Número en MB (por defecto 50, de 1 a 102 400) con **Guardar**, la explicación: «Por encima de este tamaño, Atmosphere no guarda copia previa: los cambios hechos fuera de Atmosphere no se pueden deshacer. Vale para las versiones que se guarden a partir de ahora. Ahora hay `n` archivos por encima.», la casilla **Avisar cuando aparezca uno** (A-02) y la lista de los que pasan (ruta, tipo, tamaño). Al bajarlo, los que quedan por encima salen en A-02 (`D-81`). | 1 |
| V-07-E12 | Ahorrar espacio (`D-80`, `D-81`) | Casilla **Ahorrar espacio: una versión cada 10 minutos como máximo** (apagada) y la frase. Encendida: «Si un programa cambia un archivo fuera de Atmosphere, se espera 10 minutos desde el primer cambio y se guarda lo último: como mucho una versión cada 10 minutos. Lo que cambias desde Atmosphere siempre crea versión. No se aplica a lo que tiene la regla «Nunca agrupar».» Apagada: «Cada guardado crea versión, salvo que un programa guarde el mismo archivo más de 5 veces en un minuto; entonces se guarda una por minuto, la última.» | 1 |
| V-07-E13 | Freno de seguridad | Estado («Activado») y su regla en palabras: «Se activa si se borran o modifican más de `n` elementos en `t` minutos». Set P: es un solo número para todas las carpetas (`D-44`), así que se ve y se cambia en V-13-E14. | 1 |
| V-07-E14 | Elementos protegidos | Lista de entradas protegidas en esta carpeta (ruta, desde cuándo) con **Quitar protección** e **Ir**. | 1 |
| V-07-E15 | Lista de equipos con acceso | Por equipo: nombre, perfil, revisión de cambios si está activada, estado («Esperando a que acepte» / «Al día» / «Va por detrás: `n` cambios»), última conexión. | 3 |
| V-07-E16 | Permisos (`D-66`) | Al editar un equipo, cinco opciones, cada una con una frase de lo que permite: **Solo ver** («ve nombres, tamaños y fechas; no puede abrir nada»), **Leer y descargar** (por defecto; «además puede abrir, descargar y ver versiones anteriores»), **Añadir y modificar** («además puede crear archivos y carpetas y cambiar los que hay»), **Editar** («además puede renombrar y mover»), **Control total** («además puede enviar a la papelera y restaurar»). Debajo, la casilla **Ver toda la actividad** (desactivada; solo se puede marcar si el perfil permite abrir). **Avanzado ▸** despliega los siete permisos sueltos; una combinación que no es ningún perfil se muestra como «Personalizado». Los perfiles con escritura están deshabilitados por fase en la 3. Guardar pide A-09. | 3 (escritura: 4) |
| V-07-E22 | Revisión de cambios (`D-66`) | Solo con un perfil que permita cambiar algo. Dos opciones: **Aplicar sus cambios sin revisar** (por defecto) y **Revisar sus cambios antes de aplicarlos** («cada cambio que haga esperará tu aprobación en Aprobaciones»). Las carpetas y archivos **protegidos** piden aprobación con cualquiera de las dos. Guardar pide A-09. | 4 |
| V-07-E17 | Límites | **Límite de espacio** (desactivado por defecto) y **Límite de cambios por minuto** (desactivado por defecto), por equipo. | 4 |
| V-07-E18 | «Compartir con…» | Lista de equipos emparejados que aún no tienen acceso; elegir uno abre E16 con el perfil «Leer y descargar» preseleccionado. Pide A-09. El otro equipo tiene que aceptar la carpeta (A-42): hasta entonces aparece en E15 como «Esperando a que acepte». | 3 |
| V-07-E19 | «Quitar acceso» | Por equipo. Pide A-09. El equipo deja de recibir la lista al momento. | 3 |
| V-07-E20 | Mis permisos (V-07.e) | Lo que este equipo puede hacer en la carpeta de otro equipo, con el nombre del perfil y en palabras, solo lectura: «Añadir y modificar: puedes ver, abrir, añadir y modificar. No puedes enviar a la papelera.» Si el otro equipo revisa tus cambios: «PC-Salón revisa tus cambios antes de aplicarlos.» (fase 4). | 3 |
| V-07-E21 | Esta carpeta en este equipo (V-07.e) | Espacio que ocupa lo descargado, **Disponible sin conexión: toda la carpeta**, **Liberar espacio** (quita lo descargado que no está fijado ni tiene cambios por entregar). | 3 |

**Acciones.**

| Acción | Resultado observable |
|---|---|
| Añadir regla «Ignorar» `*.log` | La tabla muestra la regla con «Afecta a `n`»; en el explorador esos archivos dejan de verse (y se ven con «Mostrar elementos ignorados»); la actividad registra «Añadió la regla». Ver `PA-07` sobre qué pasa con su historial. |
| Cambiar el umbral a 10 MB | E11 actualiza «Ahora hay `n` archivos por encima»; los archivos afectados muestran «Archivo grande» en la columna Estado. |
| Desactivar «Agrupar guardados» | Desde ese momento, cada guardado de un programa crea versión (comprobable con F-02). |
| Quitar protección de un elemento | Desaparece de E14 y del estado de la fila. |
| Compartir con un equipo (fase 3) | Tras A-09, el equipo aparece en E15 con «Esperando a que acepte»; en el otro equipo aparece A-42. Cuando acepta: «Poniéndose al día…» y luego «Al día», y la carpeta aparece en su V-01-E04. |
| Cambiar el perfil o la revisión de cambios | Tras A-09, se aplica al momento; el otro equipo recibe A-46 y su V-07-E20 cambia. |

**Estados.**

| Estado | Qué se ve |
|---|---|
| Sin reglas | «No hay reglas: se guardan las versiones de todo.» |
| Sin protegidos | «No hay elementos protegidos. Puedes proteger un archivo o carpeta desde su menú.» |
| Sin equipos con acceso (fase 3) | «Aún no la compartes con ningún equipo.» + **Compartir con…** (deshabilitado si no hay equipos emparejados: «Primero empareja otro equipo» con enlace a V-08). |
| Guardando | El botón Guardar muestra «Guardando…»; al terminar «Guardado». |
| Error | «No se ha podido guardar el cambio: `<motivo>`.» Los valores vuelven a los anteriores. |
| Desbloqueo cancelado | «No se ha confirmado que eres tú. No se ha cambiado nada.» |
| Deshabilitado por fase | Pestaña Equipos con acceso (fases 1-2); E17 y casillas de escritura (fase 3). |

---

### V-08 Equipos

**Propósito.** Emparejar este equipo con otros, ponerles nombre, revocarlos, sustituir uno reinstalado, elegir las redes de casa y diagnosticar por qué no se ve un equipo.

**Fase.** 2. En la fase 1, la entrada «Equipos» de la barra lateral y el menú Equipos se ven deshabilitados por fase; si se abre la vista (por ejemplo desde Ajustes), muestra solo la tarjeta «Este equipo» (E01) y el texto «Emparejar equipos llegará en una próxima versión.»

**Subvistas.**

- **V-08.a** Lista de equipos.
- **V-08.b** Emparejar (ventana modal).
- **V-08.c** Redes de casa.
- **V-08.d** Diagnóstico de red.
- **V-08.e** Sustituir un equipo reinstalado.
- **V-08.f** Avisos de revocación recibidos.

```
V-08.a
┌ Equipos                                     [Emparejar un equipo…] (E04) [Conectar por dirección…] (E05) ┐
│ Red actual: «MiCasa» · Red de casa ✓                                                         (E06)       │
├──────────────────────────────────────────────────────────────────────────────────────────────────────────┤
│ ESTE EQUIPO                                                                                   (E01)      │
│   Portátil de Ana · Windows 11 · Atmosphere 1.0 · Huella 4F2A-91C0                                       │
├──────────────────────────────────────────────────────────────────────────────────────────────────────────┤
│ Nombre          │ Estado          │ Visto por última vez │ Te comparte   │ Le compartes │          (E02)  │
│ PC-Salón        │ Conectado       │ ahora                │ Música, Fotos │ Proyectos    │ [⋯] (E03)       │
│ Mac de Luis     │ No visible      │ ayer 22:10           │ —             │ Proyectos    │ [⋯]             │
│ PC-viejo        │ En suspenso     │ 01/11                │ —             │ —            │ [Revisar]       │
└──────────────────────────────────────────────────────────────────────────────────────────────────────────┘

V-08.b (en el equipo que muestra el código)        V-08.b (en el equipo que lo escribe)
┌ Emparejar un equipo ───────────────┐             ┌ Emparejar un equipo ─────────────────────┐
│ Escribe este código en el otro     │             │ Equipos esperando emparejamiento: (E09)  │
│ equipo:                            │             │  (●) Equipo en 192.168.1.20              │
│                                    │             │  ( ) Escribir una dirección…             │
│        4827 1953          (E08)    │             │ Código: [____ ____]            (E10)     │
│                                    │             │                                          │
│ Caduca en 4:12 · Intentos: 3       │             │            [Cancelar] [Emparejar]        │
│                      [Cancelar]    │             └──────────────────────────────────────────┘
└────────────────────────────────────┘
```

**Elementos.**

| ID | Elemento | Contenido y comportamiento | Fase |
|---|---|---|---|
| V-08-E01 | Tarjeta «Este equipo» | Nombre, sistema, versión de Atmosphere, huella corta (8 caracteres del identificador, en grupos de 4) con **Copiar** y **Cambiar nombre**. | 1 |
| V-08-E02 | Lista de equipos emparejados | Nombre (alias local), Estado (sección 4.3), Visto por última vez, carpetas que te comparte, carpetas que le compartes. Clic: el panel derecho muestra su detalle (huella, emparejado el, dirección conocida, versión, roles en fase 6). | 2 |
| V-08-E03 | Acciones por equipo (`⋯`) | **Cambiar nombre** · **Revocar acceso…** (A-22) · **Este equipo sustituye a…** (V-08.e) · **Diagnóstico**. | 2 |
| V-08-E04 | «Emparejar un equipo…» | Abre V-08.b. | 2 |
| V-08-E05 | «Conectar por dirección…» | Campo de dirección y puerto para redes que bloquean el descubrimiento. Solo conecta con equipos ya emparejados o en ventana de emparejamiento. | 2 |
| V-08-E06 | Franja de red actual | «Red actual: `<nombre>` · Red de casa ✓» o «Red actual: `<nombre>` · No es una red de casa: Atmosphere no se conecta aquí» con **Es mi casa…** (A-25). | 2 |
| V-08-E07 | Elección de papel | Primer paso de V-08.b: **Mostrar un código en este equipo** o **Escribir el código de otro equipo**. | 2 |
| V-08-E08 | Código y cuenta atrás | 8 cifras en dos grupos de 4, grandes; «Caduca en m:ss»; «Intentos que quedan: 3». Antes de mostrarlo, A-09. Al caducar: «El código ha caducado.» + **Generar otro**. | 2 |
| V-08-E09 | Equipos esperando emparejamiento | Lista de equipos de la red que están mostrando un código (por dirección, sin nombre: antes de emparejar no se revela, ver `PA-11`) y **Escribir una dirección…**. Vacía: «No se ve ningún equipo mostrando un código. Comprueba que el otro equipo está en "Mostrar un código" y en la misma red.» | 2 |
| V-08-E10 | Campo de código | 8 cifras, admite pegar con o sin espacio. **Emparejar** se habilita con 8 cifras. | 2 |
| V-08-E11 | Paso «Nombre del otro equipo» | Tras el éxito, en los dos equipos: «Emparejado con un equipo que se presenta como "PC-Salón". ¿Cómo quieres llamarlo?» con el nombre sugerido editable y **Guardar** (pide A-09). | 2 |
| V-08-E12 | Resultado | Éxito: «PC-Salón está emparejado. Todavía no comparte nada contigo ni tú con él.» con **Compartir una carpeta con PC-Salón…**. Fallo: A-21. | 2 |
| V-08-E13 | Redes de casa (V-08.c) | Lista de redes conocidas: nombre, perfil de Windows (Privada/Pública), puerta de enlace, interruptor **Es mi casa**. Texto: «Atmosphere solo se anuncia y acepta conexiones en redes de casa.» Activar en una red con perfil Público: «Windows trata esta red como pública. Cámbiala a privada en Configuración de Windows.» | 2 |
| V-08-E14 | Diagnóstico (V-08.d) | Lista de comprobaciones con ✓/(!): red marcada como casa; perfil de red privado; Atmosphere permitido en el Firewall de Windows; descubrimiento en la red local funcionando; el otro equipo responde en su última dirección conocida. Cada fallo con su arreglo en una frase y botón cuando se puede («Abrir Firewall de Windows»). | 2 |
| V-08-E15 | Sustituir (V-08.e) | «El equipo nuevo»: lista de equipos emparejados recientes; «sustituye a»: lista de los demás. Texto: «El equipo nuevo heredará el nombre y los permisos de `<antiguo>`, y `<antiguo>` quedará revocado. Lo que `<antiguo>` tuviera por entregar se perdió con la reinstalación.» **Sustituir** (A-24, pide A-09). | 2 |
| V-08-E16 | Avisos de revocación (V-08.f) | Equipos en suspenso: «`<A>` ha revocado a `<B>` el `<fecha>`. Mientras decides, `<B>` no recibe nada de este equipo.» **Revocar también** (A-09) / **Mantener a `<B>`** (A-09). Solo se atienden avisos de equipos emparejados con este. Si `<A>` vuelve a emparejar a `<B>`, el aviso se anula: «`<A>` ha vuelto a emparejar a `<B>`; ya no está en suspenso» (si ya lo habías revocado, no se deshace). | 2 |
| V-08-E18 | Modo seguro (RP-25) | Al arrancar en modo seguro (A-43): lista de equipos y permisos cuyo registro firmado no es el último que este equipo confirmó, con lo que dice ahora y lo último confirmado. Por cada uno, **Confirmar el último** o **Revocar**; las dos piden A-09. Cuando no queda ninguno, el equipo sale del modo seguro. El detalle se cierra en la fase 2. | 2 |
| V-08-E17 | Papeles del equipo | En el detalle de un equipo: «Guarda carpetas», «Accede a carpetas», y en la fase 6 «Espejo de…», «Buzón para…». | 6 (hueco) |

**Acciones.**

| Acción | Resultado observable |
|---|---|
| Mostrar un código | Tras A-09, aparece el código y la cuenta atrás desde 5:00; en el otro equipo, este aparece en E09 en menos de 5 s. |
| Escribir el código correcto | En ambos equipos aparece E11; tras guardar, el equipo aparece en E02 como «Conectado» y la actividad de este equipo registra «Emparejó con PC-Salón». |
| Escribir un código incorrecto | A-21 «Código incorrecto»; en el equipo que muestra el código, «Intentos que quedan» baja en 1; con 3 fallos la ventana se cierra en los dos. |
| Revocar acceso (tras A-22 y A-09) | El equipo pasa a «Revocado» y sale de la lista principal a la sección plegada «Revocados»; sus carpetas desaparecen de V-01-E04; las carpetas que le compartías lo quitan de «Compartida con». La actividad lo registra. |
| Sustituir | El equipo nuevo toma el nombre del antiguo y sus permisos en V-07-E15; el antiguo aparece como «Revocado (sustituido por…)». |
| Marcar una red como casa | La franja E06 pasa a «Red de casa ✓» y los equipos emparejados pasan de «En otra red» a «Conectado» o «No visible». |
| Cambiar el nombre de un equipo | El nombre nuevo aparece en la barra lateral, la actividad y los nombres de las copias en conflicto futuras. Solo en este equipo. |
| Conectar con un equipo que no te reconoce | El equipo pasa a EQ-08 y aparece A-44. |
| Conectar con la hora desajustada más de 10 min | El equipo pasa a EQ-09 y aparece A-45. |

**Estados.**

| Estado | Qué se ve |
|---|---|
| Sin equipos emparejados | «Todavía no has emparejado ningún equipo. Empareja otro ordenador de casa para compartir carpetas con él.» + **Emparejar un equipo…**. |
| Red no de casa | E06 en aviso; todos los equipos aparecen como «En otra red»; Emparejar deshabilitado con el motivo. |
| Cargando | Estados comunes. |
| Error | «No se puede usar la red: `<motivo>`» con **Diagnóstico**. |
| Sin conexión | Cada equipo muestra su estado; no hay estado global de «sin conexión». |
| Deshabilitado por fase | Toda la vista salvo E01 en la fase 1; E17 hasta la 6. |

---

### V-09 Pendientes

**Propósito.** La bandeja de los cambios hechos en este equipo sobre carpetas de otros equipos que aún no se han aplicado: por entregar, esperando aprobación, en conflicto o no aplicados. Y el archivo de enviados.

**Fase.** 4. En la fase 1-3 la entrada de la barra lateral se ve deshabilitada por fase.

**Subvistas.**

- **V-09.a** Bandeja.
- **V-09.b** Enviados.

```
V-09.a
┌ Pendientes        Bandeja │ Enviados                                                         ┐
│ (!) 3 cambios solo existen en este equipo hasta que PC-Salón los reciba (12 MB).        (E01) │
│ [Todos 5] [Por entregar 3] [Esperando aprobación 1] [En conflicto 1] [No aplicados 0]   (E02) │
├────────────────────────────────────────────────────────────────────────────────────────────────┤
│ Elemento        │ Cambio          │ Carpeta (equipo)    │ Hecho       │ Estado                   │
│ presupuesto.xlsx│ Nueva versión   │ Proyectos (PC-Salón)│ hoy 10:40   │ Esperando a PC-Salón: no está conectado │
│ borrador.md     │ Renombrar       │ Proyectos (PC-Salón)│ hoy 10:41   │ Por entregar · espera a «presupuesto.xlsx» (E06) │
│ plano.psd       │ Enviar a papel. │ Proyectos (PC-Salón)│ ayer        │ Esperando aprobación de PC-Salón │
│ informe.md      │ Nueva versión   │ Proyectos (PC-Salón)│ ayer        │ En conflicto · [Ver conflicto] │
└────────────────────────────────────────────────────────────────────────────────────────────────┘
```

**Elementos.**

| ID | Elemento | Contenido y comportamiento | Fase |
|---|---|---|---|
| V-09-E01 | Franja de resumen | Si hay algo sin aplicar con contenido: «`n` cambios solo existen en este equipo hasta que `<alias>` los reciba (`tamaño`).» Si todo está entregado: «Todo entregado.» | 4 |
| V-09-E02 | Filtros por estado | Todos · Por entregar · Esperando aprobación · En conflicto · No aplicados, con contador. | 4 |
| V-09-E03 | Tabla | **Elemento**, **Cambio** (Añadir, Nueva versión, Renombrar, Mover, Enviar a la papelera, Restaurar), **Carpeta (equipo)**, **Hecho** (fecha), **Estado** (con motivo en palabras), **Tamaño** del contenido. | 4 |
| V-09-E04 | Motivo legible | Para «retenida»: «`<alias>` no está conectado», «`<alias>` no tiene espacio», «Superas el límite de espacio que te ha dado `<alias>`», «El archivo está en uso en `<alias>`», «La carpeta está en pausa por seguridad en `<alias>`». Para «no aplicado»: «No tienes permiso para `<acción>`», «El nombre no es válido», «El archivo cambió desde la última vez que lo viste» (borrado sobre versión superada), «Ya hay un elemento con ese nombre». | 4 |
| V-09-E05 | Acciones | **Reintentar ahora** (retenidas) · **Ver conflicto** (V-03.c) · **Guardar el contenido como…** (no aplicados y conflictos) · **Retirar** (A-32) · **Ir al elemento**. | 4 |
| V-09-E06 | Dependencias | «Espera a: `<cambio anterior>`». Si el anterior falla: «Detenido porque el cambio anterior no se aplicó.» | 4 |
| V-09-E07 | Aviso de volumen | Con más de 5 GB o cerca de 10.000 cambios por carpeta: A-35. | 4 |
| V-09-E08 | Tabla de enviados (V-09.b) | Cambios ya aplicados de los que este equipo guarda copia: elemento, carpeta, fecha de envío, «aplicado como v`N`», tamaño. Espacio ocupado y límite («320 MB de 2 GB»). | 4 |
| V-09-E09 | Filtro «Ya no están en el equipo que la guarda» | Aparece tras A-29: lista de cambios propios que el otro equipo perdió al volver a una copia antigua. | 4 |
| V-09-E10 | «Volver a enviar» | Sobre E09: crea cambios nuevos (pasan a la bandeja como «Por entregar»). | 4 |

**Acciones.**

| Acción | Resultado observable |
|---|---|
| Encender el equipo que guarda la carpeta | En menos de unos segundos tras conectar, las filas pasan a «Enviando» y desaparecen de la bandeja una a una; el contador de la barra lateral baja; en el explorador, las filas superpuestas (V-01-E17) pasan a su estado normal con la versión nueva. |
| Reintentar ahora | La fila pasa a «Enviando»; si sigue sin poder, vuelve a «Esperando…» con el motivo. |
| Retirar (tras A-32) | La fila desaparece; en el explorador la fila superpuesta desaparece y el archivo vuelve a mostrar la versión del otro equipo. Si se eligió «Guardar una copia…» en A-32, el contenido está en el destino elegido. |
| Ver conflicto | Abre V-03.c. |
| Guardar el contenido como… | Diálogo de guardar con el contenido de ese cambio. |

**Estados.**

| Estado | Qué se ve |
|---|---|
| Vacía | «No hay cambios pendientes. Lo que cambies en carpetas de otros equipos aparecerá aquí hasta que se aplique.» |
| Cargando / error | Comunes. |
| Sin conexión | Es el caso normal de uso: las filas muestran «Esperando a `<alias>`: no está conectado». |
| Deshabilitado por fase | Entrada de la barra lateral y vista (fases 1-3): «Los cambios en carpetas de otros equipos llegarán en una próxima versión.» |

---

### V-10 Aprobaciones y freno de seguridad

**Propósito.** La bandeja de lo que espera una decisión del dueño de este equipo: activaciones del freno de seguridad y cambios de otros equipos sobre elementos protegidos.

**Fase.** 1 (freno de seguridad por cambios hechos fuera de Atmosphere, en modo aviso). Fase 4: cambios de otros equipos retenidos por el freno y por protección, con aprobar y rechazar.

```
┌ Aprobaciones                   Carpeta: [Todas ▾] (E01)                                         ┐
├─────────────────────────────────────────────────────────────────────────────────────────────────┤
│ FRENO DE SEGURIDAD                                                                       (E02) │
│ ┌──────────────────────────────────────────────────────────────────────────────────────────┐ │
│ │ (!) Proyectos · hoy 10:05 · fuera de Atmosphere                                           │ │
│ │ Se han eliminado 5.210 elementos y modificado 12 en 2 minutos.                             │ │
│ │ La carpeta está en pausa para los demás equipos: siguen viendo cómo estaba antes. (E07)    │ │
│ │ [Ver los cambios (E03)]  [Restaurar lo eliminado…]  [Aceptar los cambios]   (E04)        │ │
│ └──────────────────────────────────────────────────────────────────────────────────────────┘ │
│ CAMBIOS EN ELEMENTOS PROTEGIDOS                                                         (E05) │
│ Equipo     │ Cambio              │ Elemento           │ Pedido       │                        │
│ Mac de Luis│ Enviar a la papelera│ Contratos/ (prot.) │ ayer 20:00   │ [Aprobar] [Rechazar] (E06)│
└─────────────────────────────────────────────────────────────────────────────────────────────────┘
```

**Elementos.**

| ID | Elemento | Contenido y comportamiento | Fase |
|---|---|---|---|
| V-10-E01 | Selector de carpeta compartida | Todas o una. | 1 |
| V-10-E02 | Tarjetas del freno de seguridad | Una por activación: carpeta, fecha, origen («fuera de Atmosphere» o «desde `<alias>`»), resumen en palabras (`n` eliminados, `m` modificados, en `t` minutos) y estado. Set P: también «desde Atmosphere», lo borrado en la app (`D-91`). | 1 |
| V-10-E03 | «Ver los cambios» | Lista de los elementos afectados por la ráfaga, con tipo de cambio y si es recuperable («Sí» / «No: multimedia eliminado fuera de Atmosphere»). Set P: se abre dentro de la tarjeta, en una tabla Archivo · Cambio · ¿Se puede recuperar?, solo con los cambios de esa activación. | 1 |
| V-10-E04 | Acciones del freno | **Origen fuera de Atmosphere**: **Restaurar lo eliminado…** (restaura desde la papelera todo lo recuperable de la ráfaga, con confirmación que dice cuántos y cuántos no se pueden; lo modificado se queda como está), **Aceptar los cambios** (la tarjeta pasa a «Aceptado»; desde la fase 4, la carpeta deja de estar en pausa). En la fase 1, «Aceptar» se llama **Entendido** (no hay otros equipos que despausar). **Origen otro equipo** (fase 4): **Aprobar los `n` cambios**, **Rechazarlos** (no se aplican; el otro equipo los verá como «No aplicado»), **Ver los cambios**. Ver `PA-08`. | 1 / 4 |
| V-10-E05 | Tabla de cambios en protegidos | Equipo, cambio, elemento (con indicación de si la protección viene de una carpeta superior), fecha. | 4 |
| V-10-E06 | Aprobar / Rechazar | Por fila y en lote (selección múltiple). | 4 |
| V-10-E07 | Estado de pausa | En la tarjeta y en V-01-E11 de esa carpeta: «En pausa para los demás equipos». Desaparece al aceptar o tras restaurar. | 4 (hueco: 1) |

**Acciones.**

| Acción | Resultado observable |
|---|---|
| Eliminar el 50 % de una carpeta desde el Explorador | En pocos segundos: aparece una tarjeta en E02, el contador de Aprobaciones de la barra lateral sube, la carpeta muestra EE-04 en la barra lateral y en E11, y sale la notificación A-16 (dentro de la app hasta el set R, que trae la del sistema). Criterio de salida de la fase 1. |
| Restaurar lo eliminado | Tras confirmar, aparece una tarea en V-12; al terminar, lo recuperable vuelve al explorador y la tarjeta pasa a «Restaurado (`n` recuperados, `m` no recuperables)». |
| Entendido / Aceptar los cambios | La tarjeta pasa a la sección plegada «Resueltas» con «Aceptado el `<fecha>`»; el contador baja; la carpeta vuelve a «Al día». |
| Aprobar un cambio en un protegido (fase 4) | La fila desaparece; el cambio se aplica y aparece en el explorador y la actividad; en el otro equipo, su fila de Pendientes desaparece. |
| Rechazar (fase 4) | La fila desaparece; en el otro equipo, el cambio pasa a «No aplicado: el dueño lo ha rechazado». |

**Estados.**

| Estado | Qué se ve |
|---|---|
| Vacía | «Nada espera tu decisión.» |
| Cargando / error | Comunes. |
| Sin conexión | No aplica (son cosas de este equipo). |
| Deshabilitado por fase | E05 y E06 en las fases 1-3: sección visible con «Cuando compartas carpetas, aquí aparecerán los cambios de otros equipos sobre elementos protegidos.» |

---

### V-11 Primer arranque

**Propósito.** Preparar Atmosphere la primera vez: nombre e identidad del equipo, modo de funcionamiento y comprobaciones básicas. Termina invitando a añadir la primera carpeta compartida.

**Fase.** 1. Fase 5: recuperar carpetas compartidas encontradas en el disco. Fase 6: activa el modo «Con un equipo siempre encendido».

Ventana modal de pantalla completa, por pasos. No se puede usar la app hasta terminarlo; cerrarlo cierra la app y al volver a abrirla empieza de nuevo desde el paso en que se quedó.

**Subvistas.**

- **V-11.a** Bienvenida.
- **V-11.b** Este equipo.
- **V-11.c** Modo.
- **V-11.d** Comprobaciones.
- **V-11.e** Carpetas compartidas encontradas (fase 5).
- **V-11.f** Listo.

```
V-11.c
┌ Atmosphere · Paso 3 de 4 ───────────────────────────────────────────────────────┐
│ ¿Cómo vas a usar Atmosphere?                                                     │
│                                                                                  │
│ (●) Entre mis equipos                                                    (E04)  │
│     Cada carpeta vive en el ordenador donde la creas. Los demás acceden a ella   │
│     mientras ese ordenador esté encendido.                                       │
│                                                                                  │
│ ( ) Con un equipo siempre encendido                         Próximamente         │
│     Un mini PC o NAS guarda las carpetas y siempre están disponibles.            │
│                                                                                  │
│ Podrás cambiarlo más adelante.                          [Atrás] [Siguiente]      │
└──────────────────────────────────────────────────────────────────────────────────┘
```

**Elementos.**

| ID | Elemento | Contenido y comportamiento | Fase |
|---|---|---|---|
| V-11-E01 | Bienvenida | Tres frases: «Atmosphere guarda el historial de tus carpetas y te deja compartirlas con tus otros equipos de casa. Tus archivos se quedan donde están. Nada sale de tu red.» Enlace «Qué se puede perder y qué no». **Empezar**. | 1 |
| V-11-E02 | Nombre del equipo | Campo con el nombre de Windows propuesto. «Así lo verás tú y, cuando los emparejes, tus otros equipos.» | 1 |
| V-11-E03 | Creación de la identidad | Al pulsar Siguiente en E02: «Creando la identidad de este equipo…» y el resultado: «Protegida por el chip de seguridad del equipo» o «Guardada en el almacén seguro de Windows (este equipo no tiene chip de seguridad compatible)». Muestra la huella corta. | 1 |
| V-11-E04 | Elección de modo | **Entre mis equipos** (seleccionada) y **Con un equipo siempre encendido** deshabilitada por fase con «Próximamente». | 1 (nodo: 6) |
| V-11-E05 | Comprobaciones | Lista: cifrado del disco del sistema (BitLocker), espacio libre. Cada una ✓ o (!) con su explicación (A-10 en línea). No impiden continuar. | 1 (`D-73`) |
| V-11-E06 | Carpetas compartidas encontradas | Si hay `.atmosphere` en algún disco: «Hemos encontrado carpetas compartidas de una instalación anterior: Proyectos (F:), Fotos (F:).» Casillas y **Recuperar las seleccionadas** (A-36). | 5 |
| V-11-E07 | Listo | «Listo. Añade tu primera carpeta compartida.» **Añadir carpeta compartida…** (abre V-06) · **Lo haré después**. | 1 |

**Acciones.**

| Acción | Resultado observable |
|---|---|
| Completar el asistente | Se abre la ventana principal; V-13 › Este equipo muestra el nombre, la huella y dónde se guarda la identidad; la actividad de este equipo (fase 2) registra «Creó la identidad». |
| Cerrar a mitad y reabrir | El asistente continúa en el mismo paso; la identidad no se crea dos veces (misma huella). |
| Recuperar carpetas encontradas (fase 5) | Aparecen en la barra lateral con «Revisando la carpeta…» y conservan su historial (V-03 muestra versiones anteriores a la reinstalación). |

**Estados.**

| Estado | Qué se ve |
|---|---|
| Error al crear la identidad | «No se ha podido crear la identidad de este equipo: `<motivo>`.» con **Reintentar**. Sin identidad no se puede seguir. |
| Cargando | El paso E03 muestra progreso; los demás son inmediatos. |
| Vacío / sin conexión | No aplica. |
| Deshabilitado por fase | Modo nodo (hasta la 6); E06 (hasta la 5: el paso no aparece). |

---

### V-12 Tareas y transferencias

**Propósito.** Ver y controlar todo lo que tarda: preparación del historial, copias al añadir archivos, análisis, descargas y subidas, y descargas de una copia.

**Fase.** 1 (tareas locales). Fase 3: descargas y descargas de una copia. Fase 4: subidas.

```
┌ Tareas y transferencias        [En curso 2] [En espera 1] [Terminadas] [Con error 0]   (E01) ┐
│ Total: ↓ 45 MB/s                                                                        (E06) │
├────────────────────────────────────────────────────────────────────────────────────────────────┤
│ Preparando el historial · Fotos (este equipo)                                          (E02) │
│ [██████████░░░░░░░░░░] 52 % · 26.000 de 50.000 archivos · 10 GB de 20 GB · quedan ~6 min (E03)│
│                                                              [Pausar] [Ver carpeta]   (E05) │
│ Descargando una copia · Música (PC-Salón) → D:\Copias\Música                           (E07) │
│ Tal como estaba hoy a las 10:00 (cambio nº 812)                                              │
│ [████░░░░░░░░░░░░░░░░] 20 % · 2,1 GB de 10,4 GB · 45 MB/s · quedan ~3 min                    │
│                                                              [Pausar] [Cancelar]           │
│ Subiendo vídeo.mp4 → Fotos (PC-Salón)                                                        │
│ En espera: PC-Salón no está conectado                                                  (E04) │
└────────────────────────────────────────────────────────────────────────────────────────────────┘
```

**Elementos.**

| ID | Elemento | Contenido y comportamiento | Fase |
|---|---|---|---|
| V-12-E01 | Filtros | En curso · En espera · Terminadas (últimas 24 h) · Con error, con contador. | 1 |
| V-12-E02 | Fila de tarea | Tipo en palabras («Leyendo la carpeta», «Preparando el historial», «Añadiendo archivos», «Restaurando», «Analizando con el antivirus», «Comprobando el registro», «Descargando», «Subiendo», «Descargando una copia», «Comprobando el historial»), elemento, origen → destino. | 1 |
| V-12-E03 | Progreso | Barra con porcentaje en texto, cantidades («10 GB de 20 GB», «26.000 de 50.000 archivos»), velocidad (transferencias), tiempo restante estimado («quedan ~6 min»; «calculando…» los primeros 5 s). Los cambios recogidos del disco, igual («12.000 de 50.000 cambios»); el total crece mientras se siguen copiando archivos. | 1 |
| V-12-E04 | Estado textual | «En curso», «En pausa», «En espera: `<motivo>`», «Verificando…», «Reanudando desde 1,2 GB», «Terminada», «Con error: `<motivo>`». | 1 |
| V-12-E05 | Acciones | **Pausar** / **Reanudar** · **Cancelar** (no en tareas internas obligatorias como preparar el historial, que solo se pausan) · **Reintentar** · **Mostrar** (abre el destino o la carpeta). | 1 |
| V-12-E06 | Resumen global | Velocidad total y nº de tareas activas; es lo que resume el indicador V-15-E02. | 3 |
| V-12-E07 | Detalle de descarga de una copia | Revisión de origen («Tal como estaba `<fecha>` (cambio nº `N`)»), destino, y al terminar: «Copia completa: `n` archivos, `tamaño`. `m` archivos con contenido no conservado no se han incluido (Ver lista).» | 3 |

**Acciones.**

| Acción | Resultado observable |
|---|---|
| Pausar la preparación del historial | La fila pasa a «En pausa»; la carpeta mantiene EE-02 con «(en pausa)»; al reanudar continúa desde el mismo número de archivos. |
| Cerrar la app durante la preparación y volver a abrirla | La tarea reaparece «Reanudando…» desde donde estaba (criterio de salida de la fase 1). |
| Cortar la red durante una descarga (fase 3) | La fila pasa a «En espera: PC-Salón no está conectado»; al volver, «Reanudando desde `x`» y termina con «Terminada · verificada». |
| Cancelar una descarga de una copia | La fila pasa a Terminadas con «Cancelada · `x` archivos ya copiados en `<destino>`» (no borra lo copiado). |

**Estados.**

| Estado | Qué se ve |
|---|---|
| Vacía | «No hay tareas en curso.» |
| Con error | Fila con el motivo y Reintentar; «Con error» muestra el contador destacado en la barra lateral. |
| Sin conexión | Las transferencias afectadas pasan a «En espera» con el motivo; las tareas locales siguen. |
| Deshabilitado por fase | No hay elementos deshabilitados: los tipos de tarea de fases futuras simplemente no aparecen. |

---

### V-13 Ajustes y estado

**Propósito.** El estado de salud de Atmosphere en este equipo y sus ajustes generales.

**Fase.** 1 (Estado, Este equipo, General). Fase 3: Caché. Fase 4: Enviados. Fase 5: integridad, copias de seguridad, actualizaciones. Fase 6: nodo. Fase 7: integración con el sistema.

Se abre en la zona central, con una lista de secciones a la izquierda de la propia vista.

**Subvistas.**

- **V-13.a** Estado.
- **V-13.b** Este equipo.
- **V-13.c** Caché y enviados.
- **V-13.d** Actualizaciones.
- **V-13.e** General.
- **V-13.f** Integración con el sistema (fase 7).

```
V-13.a
┌ Ajustes y estado ┬─────────────────────────────────────────────────────────────────────────┐
│ Estado           │ (!) 1 cosa necesita tu atención                                  (E01) │
│ Este equipo      │                                                                         │
│ Caché y enviados │ Cifrado del disco                                                (E02) │
│ Actualizaciones  │   C: BitLocker activado ✓                                               │
│ General          │   F: (Proyectos, Fotos) sin cifrar (!)  [Cómo activarlo]                │
│ Integración      │ Espacio libre                                                    (E03) │
│  (próximamente)  │   F: 120 GB libres · 10 GB reservados para el historial ✓              │
│                  │ Espacio que ocupa cada carpeta compartida                        (E04) │
│                  │   Proyectos  archivos 4,2 GB · historial 1,1 GB · papelera 0,2 GB      │
│                  │ Registro                                                         (E05) │
│                  │   Última comprobación: hoy 09:00, correcto  [Comprobar ahora]           │
│                  │ Integridad del historial (próximamente)                          (E06) │
│                  │ Copias de seguridad (próximamente)                               (E07) │
└──────────────────┴─────────────────────────────────────────────────────────────────────────┘
```

**Elementos.**

| ID | Elemento | Contenido y comportamiento | Fase |
|---|---|---|---|
| V-13-E01 | Resumen de estado | «Todo bien» o «`n` cosas necesitan tu atención», con la lista enlazada. Es lo que alimenta el indicador del pie de la barra lateral (V-01-E07). | 1 |
| V-13-E02 | Cifrado del disco | Por volumen: el del sistema y cada uno que aloje una carpeta compartida, con las carpetas que contiene. ✓ activado / (!) sin cifrar con **Cómo activarlo** (abre el panel de BitLocker de Windows) / «No se puede comprobar». | 1 (`D-73`) |
| V-13-E03 | Espacio libre | Por volumen con carpetas compartidas: libre, reservado, y estado (A-11 si se agota la reserva). Set I: en la tabla de discos, «(!) x libres de y» en rojo y una línea «Historial en pausa…» debajo; con espacio, una línea que explica la reserva. | 1 |
| V-13-E04 | Espacio por carpeta compartida | Por carpeta, y en total: Archivos · Gestión (Historial · Papelera · Lista y registro), con el mismo desglose que V-02-E16 (`H-22`, `D-70`). | 1 |
| V-13-E05 | Registro | Última comprobación y resultado; **Comprobar ahora** (igual que V-05-E06, para todas las carpetas). Set I: tabla «Registro de actividad» con Carpeta, Comprobado y Resultado; un registro modificado, o uno que la app no puede firmar, entra en el resumen E01. | 1 |
| V-13-E06 | Integridad del historial | Última comprobación completa (recalcular huellas del historial y del disco), resultado, **Comprobar ahora**, y frecuencia automática. Set L (`D-86`): tabla «Comprobación de las carpetas» con Carpeta (abre V-07 › General), Comprobada y Resultado, y **Comprobar todas**; sin frecuencia automática. Una carpeta con versiones dañadas o que no coincide con el disco entra en el resumen E01. | 1 (sin frecuencia) / 5 |
| V-13-E07 | Copias de seguridad | Guía: «Atmosphere no protege de que se rompa el disco. Haz copias de F:\Proyectos y F:\.atmosphere en otro disco.» y la comprobación de la fase 5. Desde la fase 1 se muestra la frase de aviso, sin comprobación. | 1 (texto) / 5 |
| V-13-E08 | Este equipo (V-13.b) | Nombre (editable), huella e identificador completo, dónde se guarda la identidad, clave de administración («Se creará al emparejar el primer equipo» hasta la fase 2, `D-71`), modo («Entre mis equipos»; el otro, próximamente), versión de la app y del esquema de datos. | 1 |
| V-13-E09 | Caché y enviados (V-13.c) | Caché: espacio usado, **Tamaño máximo**, **Liberar espacio ahora**. Enviados: activado (texto y documentos por debajo del umbral), espacio usado, **Tamaño máximo**. | 3 / 4 |
| V-13-E10 | Actualizaciones (V-13.d) | Versión instalada, **Buscar actualizaciones**, **Buscar automáticamente** (interruptor), estado («Tienes la última versión» / A-37). Texto: «Es la única conexión de Atmosphere a Internet.» | 5 |
| V-13-E11 | General (V-13.e) | **Al cerrar la ventana, seguir funcionando en segundo plano** (activado, ver `PA-02`) y **Abrir Atmosphere al iniciar Windows** (apagado hasta que haya instalador, `D-96`; si está apagado en el Administrador de tareas, lo dice y no deja cambiarlo). **Si no hay nada que hacer** (`D-97`): «No cerrar Atmosphere nunca» (de fábrica) o «Cerrarla sola: avisar a los `5` minutos y cerrar a los `20` minutos»; se guarda al cambiarlo y dice qué no vale. Con las notificaciones apagadas en Windows: «Mientras no pueda avisarte, no se cerrará». Sin hacer todavía: **Notificaciones del sistema** (por tipo), **Tamaño del texto**, **Avisos que ocultaste** con **Volver a mostrarlos**. | 1 |
| V-13-E12 | Integración con el sistema (V-13.f) | **Mostrar las carpetas de otros equipos en el Explorador**, acceso desde fuera de casa por VPN. | 7 (hueco) |
| V-13-E14 | Protección | Pestaña «Protección»: el número del freno de seguridad (archivos en 5 minutos) con **Guardar**, que vale al momento, y la regla en palabras con los límites lentos («más de 500 en un día o 2.000 en una semana»). Con 0: «(!) Desactivado: Atmosphere no avisará aunque se borren todos los archivos.» (`D-44`, `D-91`). | 1 |
| V-13-E13 | Equipo siempre encendido | Estado del nodo, última vez visto, versión, alertas. | 6 (hueco en E08) |

**Acciones.**

| Acción | Resultado observable |
|---|---|
| Comprobar el registro ahora | Tarea en V-12 si tarda; E05 muestra fecha y resultado. |
| Liberar espacio de caché (fase 3) | «Espacio usado» baja; los archivos afectados pasan a «Solo en `<alias>`»; los fijados y los que tienen cambios por entregar no cambian. |
| Desactivar «seguir en segundo plano» | Al cerrar la ventana la app se cierra; al reabrir, revisa la carpeta y registra los cambios hechos mientras tanto. |

**Estados.**

| Estado | Qué se ve |
|---|---|
| Comprobando | Cada línea de E01 a E06 muestra «Comprobando…» hasta tener resultado. |
| Error | «No se ha podido comprobar `<x>`.» en su línea. |
| Vacío / sin conexión | No aplica. |
| Deshabilitado por fase | E06, E10 hasta la 5; E09 hasta la 3; E12 hasta la 7; E13 hasta la 6. |

---

### V-14 Ver como estaba (viaje en el tiempo)

**Propósito.** Ver una carpeta compartida tal como estaba en un momento pasado, recuperar desde ahí, y comparar dos momentos.

**Fase.** 1. Fase 3: para carpetas de otros equipos y «Descargar una copia de este momento».

**Subvistas.**

- **V-14.a** La carpeta en un momento.
- **V-14.b** Comparar dos momentos.

```
V-14.a
┌ (i) Estás viendo «Proyectos» como estaba el 12/11/2026 a las 18:30 (cambio nº 812).        ┐
│     Solo lectura.                              [Comparar con… (E07)] [Volver al presente] (E01, E06) │
│ Momento: [12/11/2026] [18:30]  nº [812]  ├──●───────────────┼──────────┤ hoy           (E02) │
├────────────────────────────────────────────────────────────────────────────────────────────────┤
│ Proyectos › capítulos                                                                          │
│ Nombre          │ Entonces          │ Comparado con hoy              │ Tamaño                (E03) │
│ borrador.md     │ v4                │ Ahora se llama informe.md      │ 9 KB                  (E04) │
│ notas.txt       │ v2                │ Ya no existe (en la papelera)  │ 2 KB                        │
│ portada.png     │ —                 │ Contenido no conservado        │ 3 MB                        │
│ índice.md       │ v1                │ Igual que hoy                  │ 1 KB                        │
└────────────────────────────────────────────────────────────────────────────────────────────────┘
```

**Elementos.**

| ID | Elemento | Contenido y comportamiento | Fase |
|---|---|---|---|
| V-14-E01 | Franja de modo | Siempre visible mientras se está en esta vista, con forma distinta de la del explorador normal (borde y texto, no solo color): «Estás viendo `<carpeta>` como estaba el `<fecha>` a las `<hora>` (cambio nº `N`). Solo lectura.» | 1 |
| V-14-E02 | Selector de momento | Fecha y hora, o nº de cambio, y una línea de tiempo con marcas en los momentos con cambios (más densas donde hubo más). Arrastrar o usar `←`/`→` (cambio anterior/siguiente) y `Re Pág`/`Av Pág` (día anterior/siguiente). Al elegir una hora, se toma el último cambio hecho hasta el final de ese minuto (`D-88`). | 1 |
| V-14-E03 | Lista en ese momento | Igual que V-01-E13 pero de solo lectura: se navega por carpetas, con la ruta de entonces. Columnas: **Nombre** (de entonces), **Entonces** (versión), **Comparado con hoy**, **Tamaño**. | 1 |
| V-14-E04 | Columna «Comparado con hoy» | «Igual que hoy», «Distinto de hoy (ahora v7)», «Ahora se llama `x`», «Ahora está en `y`», «Ya no existe (en la papelera)», «Ya no existe (no recuperable)», «Ahora se ignora (reglas de la carpeta)», «Contenido no conservado» (y, si hay uno igual, dónde). Pueden ir varios juntos. En una carpeta, «Sigue aquí» en lugar de «Igual que hoy». | 1 |
| V-14-E05 | Acciones por elemento | **Abrir** (copia temporal de solo lectura) · **Guardar una copia…** · **Restaurar como estaba** (para un archivo: crea una versión nueva con ese contenido, o lo saca de la papelera con ese contenido; para una carpeta: **Restaurar como carpeta aparte…**, con la fecha en el nombre y sin tocar la de hoy, `D-88`) · **Ver historial**. Si hay un archivo idéntico: **Abrir esa copia** e **Ir a esa copia**. Deshabilitadas en «Contenido no conservado», con el motivo. | 1 |
| V-14-E06 | «Volver al presente» | Cierra la vista y vuelve al explorador en la misma carpeta (si existe hoy). También con `Esc`. | 1 |
| V-14-E07 | «Comparar con hoy» | Abre V-14.b con este momento como A y el presente como B. | 1 |
| V-14-E08 | Selectores A y B | Dos selectores como E02. | 1 |
| V-14-E09 | Resumen de diferencias | «Entre A y B: 12 añadidos, 30 modificados, 4 movidos o renombrados, 7 eliminados.» Cada número filtra la lista. | 1 |
| V-14-E10 | Lista de diferencias | Por elemento: tipo de cambio (Añadido / Modificado / Movido o renombrado «de → a» / Eliminado), ruta en A y en B, versiones. | 1 |
| V-14-E11 | Abrir la diferencia de un elemento | En modificados de texto: abre V-03.b con la versión de A a la izquierda y la de B a la derecha. | 1 |
| V-14-E12 | «Descargar una copia de este momento…» | Descarga independiente de la carpeta tal como estaba (8.5). Abre A-03 y luego crea la tarea en V-12. | 3 |

**Acciones.**

| Acción | Resultado observable |
|---|---|
| Elegir un momento anterior a un renombrado | El archivo aparece con su nombre antiguo y «Ahora se llama `x`». |
| Restaurar como estaba un archivo que hoy está en la papelera | Tras A-07, sale de la papelera con el contenido de entonces; aparece en el explorador; su historial muestra «Restaurado de la papelera» y la versión nueva. |
| Restaurar como estaba un elemento con contenido no conservado | Deshabilitado; al pasar el ratón: «Este contenido no se guardó: no se puede recuperar.» |
| Comparar dos momentos | E09 y E10 con los recuentos; los números coinciden con la actividad entre esos dos nº de cambio. |

**Estados.**

| Estado | Qué se ve |
|---|---|
| Momento anterior a la creación de la carpeta compartida | «La carpeta compartida se creó el `<fecha>`. No hay nada antes.» y el selector se ajusta a esa fecha. |
| Carpeta vacía en ese momento | «Esta carpeta estaba vacía en ese momento.» |
| Cargando | Comunes (objetivo: menos de 200 ms por carpeta, FASES). |
| Error | Comunes. |
| Sin conexión (carpeta de otro equipo) | «`<alias>` no está conectado. Para ver cómo estaba la carpeta hace falta que lo esté.» |
| Deshabilitado por fase | E12 hasta la fase 3. |

---

### V-15 Marco de la ventana

**Propósito.** Lo que está siempre presente alrededor de las vistas: menús, indicadores globales, barra de estado, avisos globales, notificaciones y el icono del área de notificación.

**Fase.** 1.

**Elementos.**

| ID | Elemento | Contenido y comportamiento | Fase |
|---|---|---|---|
| V-15-E01 | Barra de menús | Tabla 2.2. | 1 |
| V-15-E02 | Indicadores globales | En la barra superior, a la derecha, botones con texto corto e icono: **Pendientes `n`** (fase 4), **Aprobaciones `n`**, **Tareas `n`** (con un anillo de progreso si hay una en curso), **Red** (en la fase 1 no se enseña aquí, sino en la barra de estado: `D-82`, `D-95`; estado: «Desactivada» en la fase 1 con el texto al pasar el ratón «Atmosphere aún no se conecta a otros equipos»; desde la 2: «Red de casa · 2 equipos conectados», «No es una red de casa», «Sin red»). Cada uno abre su vista. | 1 |
| V-15-E03 | Barra de estado | De izquierda a derecha: la tarea en curso más importante con su progreso («Preparando "Fotos": 45 %»), recuento de la lista («4 elementos, 1 seleccionado»), **espacio de la carpeta actual** (`D-70`), espacio libre del disco de la carpeta actual, estado de red. El espacio se ve **siempre**: «Proyectos: archivos 120 GB · gestión 3,4 GB (2,8 %)», o, fuera de una carpeta, el total de todas las de este equipo; en una carpeta de otro equipo, «En PC-Salón: 120 GB · en este equipo: 1,2 GB descargados + 30 MB de gestión». Se actualiza con cada cambio, sin recorrer el disco. Clic: el desglose de V-02-E16. En V-14, añade «Viendo el `<fecha>`». | 1 |
| V-15-E04 | Franja de aviso global | Bajo la barra de menús, solo cuando hay un aviso de nivel de app: disco sin cifrar (A-10), reserva agotada (A-11), disco de una carpeta no encontrado (A-17), actualización disponible (A-37), registro no coincide (A-30). Uno a la vez, el más grave; si hay más: «y `n` avisos más» enlazando a V-13. Con **Cerrar** si el aviso lo permite (vuelve en la siguiente sesión mientras siga la causa). | 1 |
| V-15-E05 | Notificaciones emergentes | Abajo a la derecha de la ventana, 6 s, apiladas como máximo tres: confirmación de acciones con **Deshacer** («Enviado a la papelera · Deshacer»), y avisos informativos («Nueva versión de informe.md»). No se usan para nada que requiera decidir. Se repiten en la actividad. La versión nueva se dice solo de lo que se abrió desde Atmosphere, con «Ver el historial»; A-15 dura 12 s y el aviso del freno, 20 s (`D-95`). | 1 |
| V-15-E06 | Menú contextual | Tabla 2.4. | 1 |
| V-15-E07 | Icono del área de notificación y notificaciones del sistema | Con la ventana cerrada (si sigue en segundo plano): icono con estado (normal / tarea en curso / necesita atención) y menú: **Abrir Atmosphere**, **Tareas y transferencias**, **Salir** (ver `PA-02`). Notificaciones del sistema para: freno de seguridad, cambio irrecuperable, conflicto, cambio no aplicado, reserva agotada, aviso de revocación. Clic en una notificación abre la vista correspondiente. **Set R (`D-95`):** ya salen las del freno, lo irrecuperable y la falta de espacio, solo en Windows y si la ventana no está delante. **Set S (`D-96`):** el icono está siempre, con un aro si hay una tarea y un «!» si hay algo que revisar, y lo dice al pasar por encima; clic, abrir la ventana. «Salir» pregunta si hay algo a medias. **Set T (`D-97`):** tras el aviso A-41 dice «se cerrará en 12 minutos por inactividad». | 1 |

**Estados.** El marco no tiene estados propios más allá de los de sus indicadores.

---

## 4. Indicadores de estado

**Reglas comunes.**

- Cada estado tiene **icono (descrito por su forma) + texto**. El texto aparece siempre en la columna «Estado» de la lista, en la cabecera del panel derecho y en el nombre accesible de la fila. El color solo refuerza.
- **Colores semánticos** (el valor exacto lo decide el diseño visual): *neutro*, *informativo*, *correcto*, *aviso*, *peligro*, *atenuado*.
- Un estado transitorio (con «…») siempre termina en otro estado; si dura más de 30 s, el panel derecho dice qué se está esperando.
- Si un elemento tiene varios estados, la lista muestra el de mayor prioridad (columna «Prio.», 1 = más alta) y el panel derecho, todos.

### 4.1 Estados de archivo y carpeta

| ID | Estado (texto en la lista) | Icono | Color | Cuándo | Prio. | Fase |
|---|---|---|---|---|---|---|
| EA-01 | **Al día** | Marca de verificación fina | Neutro | Sin nada pendiente ni especial. | 9 | 1 |
| EA-02 | **Preparando historial** | Reloj de arena | Informativo | Indexación inicial aún no ha guardado su versión 1 (fase B). | 6 | 1 |
| EA-03 | **Detectando cambio…** | Lápiz con puntos suspensivos | Informativo | Cambio en disco dentro de la ventana de estabilidad, aún sin registrar. | 5 | 1 |
| EA-04 | **Nueva versión** (· «agrupando guardados hasta las HH:MM» si aplica) | Punto relleno con un signo «+» | Informativo | Durante 10 min tras crear una versión. Si la carpeta agrupa guardados y el cambio vino de fuera de Atmosphere, indica hasta cuándo se agrupan. | 7 | 1 |
| EA-05 | **En uso por otro programa** | Candado cerrado | Aviso | Un cambio está esperando porque Windows no deja sustituir o mover el archivo (`H-14`). | 3 | 1 |
| EA-06 | **Protegido** (o «Protegido por `<carpeta>`» en el panel) | Escudo | Neutro | Marca de protección propia o heredada. | 8 | 1 |
| EA-07 | **Nombre no válido** | Círculo con barra diagonal | Aviso | Nombre no portable creado en disco; no se comparte hasta renombrarlo (DUD-30). | 3 | 1 |
| EA-08 | **Contenido no conservado** | Círculo de contorno discontinuo | Atenuado | Solo en versiones (V-03) y momentos pasados (V-14): `storage = none`. | — | 1 |
| EA-09 | **Archivo grande** | Pesa (rectángulo con asa) | Neutro | Texto o documento por encima del umbral: solo protegido si se cambia desde Atmosphere. | 8 | 1 |
| EA-10 | **Sin historial** | Reloj tachado | Neutro | Multimedia, o regla «Sin historial». | 8 | 1 |
| EA-11 | **Ignorado** | Ojo tachado | Atenuado | Regla «Ignorar» o exclusión fija. Solo visible con «Mostrar elementos ignorados». | — | 1 |
| EA-12 | **Tipo dudoso** | Documento con interrogación | Aviso | El contenido no coincide con la extensión (6.3). | 7 | 1 |
| EA-13 | **Copia en conflicto** | Dos hojas superpuestas con una flecha cruzada | Aviso | Archivo creado por un conflicto (7.4). | 4 | 4 |
| EA-14 | **No se puede leer** | Triángulo con exclamación | Peligro | Acceso denegado o error de lectura en disco. | 1 | 1 |
| EA-15 | **Añadiendo… n %** / **Restaurando…** | Flecha entrando en una bandeja | Informativo | Operación de la app en curso sobre ese elemento. | 5 | 1 |
| EA-16 | **Solo en `<alias>`** | Nube de contorno | Neutro | Archivo de otro equipo no descargado. | 9 | 3 |
| EA-17 | **Descargado** | Nube con marca de verificación | Correcto | En caché y al día. | 9 | 3 |
| EA-18 | **Disponible sin conexión** | Chincheta | Correcto | Fijado (8.2). | 8 | 3 |
| EA-19 | **Desactualizado** | Nube con flecha circular | Aviso | En caché, pero el otro equipo tiene una versión más nueva. | 6 | 3 |
| EA-20 | **Descargando… n %** | Flecha hacia abajo sobre una línea | Informativo | Descarga en curso. | 5 | 3 |
| EA-21 | **Por entregar** (o «Renombrado, por entregar», «Eliminado, por entregar») | Flecha hacia arriba con un reloj pequeño | Aviso | Cambio en la bandeja, aún no aplicado (`H-06`). | 2 | 4 |
| EA-22 | **Enviando…** | Flecha hacia arriba sobre una línea | Informativo | Propuesta en tránsito. | 5 | 4 |
| EA-23 | **Esperando aprobación** | Reloj con escudo | Informativo | Propuesta retenida por protección o freno. | 4 | 4 |
| EA-24 | **En conflicto** | Triángulo con dos hojas | Peligro | Tu cambio produjo una copia en conflicto. | 2 | 4 |
| EA-25 | **No aplicado** | Círculo tachado | Peligro | Propuesta rechazada; el contenido se conserva en este equipo. | 2 | 4 |
| EA-26 | **No disponible ahora** | Nube tachada | Atenuado | El otro equipo no está conectado y el archivo no está descargado. | 4 | 3 |
| EA-27 | **Solo la lista** | Ojo abierto | Atenuado | Tienes «Ver la lista» pero no «Abrir y descargar». | 7 | 3 |

### 4.2 Estados de carpeta compartida

Se muestran en la barra lateral (V-01-E02, texto corto), en la franja de la carpeta (V-01-E11, texto completo con acción) y en el resumen (V-02-E14).

| ID | Estado (texto) | Icono | Color | Cuándo | Fase |
|---|---|---|---|---|---|
| EE-01 | **Al día** | Marca de verificación | Neutro | Nada pendiente. | 1 |
| EE-02 | **Leyendo la carpeta…** / **Preparando el historial n %** | Reloj de arena | Informativo | Indexación fase A / fase B. | 1 |
| EE-03 | **Revisando la carpeta…** | Lupa | Informativo | Escaneo completo (al arrancar, periódico, tras reconectar el disco). | 1 |
| EE-04 | **Freno de seguridad** | Mano abierta en alto | Aviso | Activación pendiente de revisar en V-10. | 1 |
| EE-05 | **En pausa por seguridad** | Dos barras verticales | Aviso | Freno con origen fuera de Atmosphere: los otros equipos ven el estado anterior (`D-41`). | 4 (hueco 1) |
| EE-06 | **Historial en pausa: poco espacio** | Disco con exclamación | Peligro | Reserva de espacio agotada (A-11). | 1 |
| EE-07 | **Disco sin cifrar** | Candado abierto | Aviso | El volumen de la carpeta no tiene BitLocker/FileVault (A-10). | 1 (`D-73`) |
| EE-08 | **Disco no encontrado** | Disco tachado | Peligro | El volumen no está montado (A-17, `PA-10`). Variantes del set P (`D-90`): «Disco soltado», «Ha cambiado de sitio», «No encontrada». En el sitio de la lista, V-01 dice qué pasa, con **Actualizar la ruta** (o **Usar esta carpeta**), **Buscar otra vez** y **Quitar carpeta compartida…**. | 1 |
| EE-09 | **Registro alterado** / **Historial dañado** | Triángulo con exclamación | Peligro | Comprobación del registro o del historial fallida (A-39). | 1 |
| EE-10 | **Compartida · `n` van por detrás** | Dos flechas divergentes | Informativo | En el equipo que la guarda: equipos con acceso que no tienen los últimos cambios. | 3 |
| EE-11 | **`<alias>` no está conectado** | Enchufe desconectado | Atenuado | Carpeta de otro equipo, sin conexión. | 3 |
| EE-12 | **Actualizando la lista…** | Dos flechas en círculo | Informativo | Puesta al día en curso (la lista visible no cambia hasta terminar, `D-39`). | 3 |
| EE-13 | **Recargando la lista…** | Dos flechas en círculo con un punto | Informativo | Resincronización completa por cambio de época (A-40). | 3 |
| EE-14 | **`n` por entregar** | Flecha hacia arriba con número | Aviso | Carpeta de otro equipo con cambios en Pendientes. | 4 |
| EE-15 | **En pausa en `<alias>`** | Dos barras verticales | Aviso | El equipo que la guarda la ha congelado; tus cambios esperan. | 4 |
| EE-16 | **Ya no tienes acceso** | Candado cerrado | Atenuado | El otro equipo te quitó el acceso; la entrada desaparece de la barra lateral al cerrar la vista. | 3 |
| EE-17 | **Te la ofrece `<alias>`** | Carpeta con signo «+» | Informativo | Carpeta de otro equipo aún sin aceptar (A-42, `D-65`). | 3 |
| EE-18 | **El historial ha cambiado** | Dos hojas con una diferencia marcada | Aviso | El registro de `<alias>` no continúa el que este equipo vio (`D-68`). La carpeta sigue funcionando; el estado dura hasta que se mira «Ver qué cambió» (A-30). | 3 |
| EE-19 | **`<alias>` revisa tus cambios** | Reloj con escudo | Informativo | El otro equipo tiene activada la revisión de tus cambios (`D-66`). Solo en el panel y en la franja, no en la barra lateral. | 4 |

### 4.3 Estados de equipo

| ID | Estado | Icono | Color | Cuándo | Fase |
|---|---|---|---|---|---|
| EQ-01 | **Conectado** | Círculo relleno | Correcto | Canal establecido. | 2 |
| EQ-02 | **No visible** | Círculo vacío | Atenuado | Apagado o sin respuesta; con «Visto por última vez». | 2 |
| EQ-03 | **En otra red** | Círculo con línea horizontal | Atenuado | Este equipo no está en una red de casa. | 2 |
| EQ-04 | **Conectando…** | Círculo a medio rellenar | Informativo | Reconexión en curso. | 2 |
| EQ-05 | **En suspenso** | Reloj de arena con exclamación | Aviso | Otro equipo pidió revocarlo (A-23). | 2 |
| EQ-06 | **Revocado** | Círculo tachado | Atenuado | Revocado o sustituido. | 2 |
| EQ-07 | **Versión incompatible** | Dos piezas que no encajan | Peligro | A-26. | 2 |
| EQ-08 | **No te reconoce** | Círculo con interrogación | Aviso | Este equipo conoce a `<alias>`, pero `<alias>` no le deja pasar: emparejamiento a medias o te quitó (A-44). | 2 |
| EQ-09 | **Hora desajustada** | Reloj con exclamación | Aviso | La hora de los dos equipos difiere más de 10 min y no se pueden conectar (A-45). | 2 |

---

## 5. Flujos principales

Cada flujo indica precondición, pasos (con las vistas y elementos que se recorren) y el **resultado observable** que confirma que ha funcionado. Los equipos se llaman **PC-Salón** (guarda las carpetas) y **Portátil** (accede a ellas).

### F-01 Crear la primera carpeta compartida · Fase 1

**Precondición:** Atmosphere recién instalado; `F:\Proyectos` existe, NTFS, con archivos.

1. Abrir Atmosphere → V-11.a → **Empezar**.
2. V-11-E02: aceptar el nombre propuesto → **Siguiente**. V-11-E03 muestra «Creando la identidad…» y luego dónde se guarda y la huella.
3. V-11-E04: queda elegido «Entre mis equipos»; el otro modo aparece como «Próximamente».
4. V-11-E05: comprobaciones → **Siguiente** → V-11-E07 → **Añadir carpeta compartida…**.
5. V-06.a: **Elegir carpeta…** → `F:\Proyectos`. V-06-E02 en verde → **Siguiente**.
6. V-06.b: el análisis rellena E04-E10. Revisar sensibles y plantilla → **Siguiente**.
7. V-06.c: nombre «Proyectos» → **Siguiente** → V-06.d → **Crear carpeta compartida**.

**Resultado observable:** «Proyectos» aparece en V-01-E01 con «Leyendo la carpeta…» y la lista se llena; después EE-02 «Preparando el historial n %» con una tarea en V-12; al terminar, EE-01 y cada archivo de texto o documento con «Versiones: 1». V-05 registra «Creó la carpeta compartida». V-02-E14 muestra la ubicación y V-02-E16 el espacio del historial. Las reglas aceptadas aparecen en V-07.b.

### F-02 Modificar un archivo desde otro programa y ver la versión nueva · Fase 1

**Precondición:** `informe.md` con 3 versiones; «Agrupar guardados» activado.

1. En V-01, seleccionar `informe.md` → `Intro` (se abre en el Bloc de notas).
2. Cambiar una línea y guardar.
3. Volver a Atmosphere.

**Resultado observable:** en unos segundos la fila pasa por EA-03 «Detectando cambio…» y queda en EA-04 «Nueva versión · agrupando guardados hasta las HH:MM»; «Versiones» pasa de 3 a 4; V-02-E05 «Último cambio: fuera de Atmosphere»; V-03.a muestra la v4 con origen «fuera de Atmosphere» y `+1 −1`; V-05 registra «Nueva versión (fuera de Atmosphere)».

**Variantes:**

- Con «Ahorrar espacio» encendido (V-07-E12, `D-81`): la versión no aparece hasta que pasan 10 minutos desde el primer guardado, con lo último guardado. Apagado (lo normal): pasa a 5 al guardar otra vez; si se guarda más de 5 veces en un minuto, una por minuto (`D-80`).
- Guardar sin cambiar nada: no aparece versión nueva.
- Con Atmosphere cerrado (Salir): editar, abrir Atmosphere → EE-03 «Revisando la carpeta…» → aparece la v4. En Tareas, «Cambios con la app cerrada» dice si se recogió con el diario USN o con la lectura completa (HU-1.21).
- Archivo de más de 50 MB editado así: aparece la versión nueva y A-15 «La versión anterior no se puede recuperar»; en V-03.a la anterior queda como EA-08 y entre los hechos, «Contenido de la vN no conservado: se cambió fuera de Atmosphere sin copia previa» (`D-81`).

### F-03 Ver diferencias y restaurar · Fase 1

1. Seleccionar `informe.md` → `Ctrl+H` → V-03.a.
2. Marcar v2 y v4 → **Comparar seleccionadas** → V-03.b. `F7` recorre los cambios; E09 muestra «Cambio 1 de n».
3. Volver (`Esc`), seleccionar v2 → **Restaurar esta versión** → A-07 → **Restaurar**.

**Resultado observable:** aparece v5 «restaurada de la v2», marcada Actual. En V-02-E10, el hash de la v5 es igual al de la v2. Abrir el archivo muestra el contenido de la v2. v3 y v4 siguen en la lista. V-05: «Restauró la v2 (nueva v5)». Con el archivo abierto en Word: A-13 y EA-05 hasta cerrarlo.

### F-04 Borrar y recuperar de la papelera · Fase 1

1. Seleccionar `informe.md` → `Supr`.
2. Barra lateral → **Papelera** → seleccionar `informe.md` → **Restaurar**.

**Resultado observable:** tras el paso 1, la fila desaparece y aparece la notificación «Enviado a la papelera · Deshacer»; en V-04 la fila con «¿Se puede recuperar? Sí». Tras el paso 2, el archivo vuelve a su carpeta con todas sus versiones y la fila de evento «Restaurado de la papelera».

**Variantes:**

- Carpeta con 300 archivos: A-06; en V-04 una sola fila «(300 elementos)»; al restaurarla vuelven los 300.
- Texto borrado desde el Explorador de Windows: aparece en V-04 con «Por: fuera de Atmosphere» y «Sí».
- Foto borrada desde el Explorador: A-15; en V-04 «No: está en la Papelera de Windows»; sin botón Restaurar.

### F-05 Añadir una foto que choca con otra · Fase 1 (fase 4 desde otro equipo)

1. En `Fotos › 2026`, **Añadir › Archivos…** → elegir `viaje.jpg`, distinta de la que ya hay con ese nombre.
2. A-04 muestra los dos archivos con tamaño y fecha.
   - **Sustituir:** la nueva ocupa el nombre (sin historial, EA-10); la anterior aparece en V-04 con «Sí»; V-05: «Envió a la papelera» la anterior y «Añadió» la nueva.
   - **Conservar ambas:** aparece `viaje (2).jpg`; la original no cambia.
   - **Cancelar:** nada cambia.
3. Añadir `IMG_2041.jpg`, idéntica en contenido a `2025/playa.jpg` → A-05.
   - **Omitir:** no se añade nada. **Renombrar la existente:** `playa.jpg` pasa a llamarse `IMG_2041.jpg`. **Conservar ambas:** dos archivos.
4. Añadir 20 fotos con 5 choques: A-04 con «Aplicar a los 4 siguientes de esta subida».

Si la foto es grande (o la copia tarda más de 10 s), antes aparece A-01. Desde otro equipo con PC-Salón apagado: A-04 incluye la línea sobre la entrega diferida; la fila queda «Por entregar» (EA-21) y la decisión se aplica al volver.

### F-06 Emparejar dos equipos · Fase 2

**Precondición:** los dos en la misma red, marcada como casa (V-08-E06; si no, A-25).

1. PC-Salón: **Equipos › Emparejar un equipo…** → **Mostrar un código** → A-09 → V-08-E08 muestra `4827 1953` y «Caduca en 5:00».
2. Portátil: **Equipos › Emparejar un equipo…** → **Escribir el código de otro equipo** → V-08-E09 lista «Equipo en 192.168.1.20» → elegirlo → escribir el código → **Emparejar**.
3. En los dos: V-08-E11 «¿Cómo quieres llamarlo?» → **Guardar** → A-09.

**Resultado observable:** cada uno ve al otro en V-08-E02 con EQ-01 «Conectado». La actividad de cada equipo registra «Emparejó con `<alias>`». Reiniciar los dos: se reconectan solos. Un código erróneo: A-21 y «Intentos que quedan» baja; con tres, la ventana se cierra en PC-Salón.

### F-07 Compartir una carpeta con otro equipo · Fase 3

1. PC-Salón: seleccionar «Proyectos» → **Carpeta › Compartir con…** (V-07-E18) → elegir Portátil → perfil **Leer y descargar** (fase 3) o **Editar** (fase 4) → **Guardar** → A-09. V-07-E15 muestra Portátil «Esperando a que acepte».
2. Portátil: aparece A-42 «PC-Salón quiere compartir contigo la carpeta «Proyectos»» → **Aceptar**.

**Resultado observable:** en PC-Salón, V-07-E15 y V-02-E15 muestran Portátil «Poniéndose al día…» y luego «Al día». En Portátil, V-01-E04 muestra «PC-Salón › Proyectos» con EE-12 y luego EE-01; los archivos aparecen con EA-16 «Solo en PC-Salón». Abrir uno: EA-20 → EA-17 y se abre. PC-Salón, V-05: «Portátil descargó informe.md · confirmado».

### F-08 Abrir y editar un archivo de otro equipo · Fase 4

1. Portátil: en «PC-Salón › Proyectos», seleccionar `presupuesto.xlsx` → **Abrir para editar** (`Ctrl+Intro`). Si es grande, A-01.
2. Se descarga (EA-20) y se abre en Excel. Editar y guardar.

**Resultado observable:** en Portátil la fila pasa a EA-21 «Por entregar», luego EA-22 «Enviando…», y en menos de 2 s a EA-17 con «Versiones» +1. El contador de Pendientes sube y vuelve a 0. En PC-Salón aparece la versión nueva con origen «desde Portátil» en V-03.a y V-05.

### F-09 Cambio pendiente con el equipo que guarda la carpeta apagado · Fase 4

1. Apagar PC-Salón. En Portátil: PC-Salón pasa a EQ-02; «Proyectos» a EE-11; V-01-E11: «PC-Salón no está conectado…».
2. Abrir para editar un archivo descargado (A-33) → guardar.
3. Renombrar otro archivo.
4. Intentar abrir un archivo no descargado.
5. Encender PC-Salón.

**Resultado observable:** tras 2, la fila queda en EA-21; V-09-E01: «1 cambio solo existe en este equipo hasta que PC-Salón lo reciba»; V-02-E09 lo repite. Tras 3, la fila muestra el nombre nuevo con «Renombrado, por entregar». En 4, EA-26 y Abrir deshabilitado con el motivo. Tras 5: PC-Salón EQ-01 → EE-12 → las filas de V-09 pasan a «Enviando…» y desaparecen; la bandeja muestra «No hay cambios pendientes». En PC-Salón, V-05 muestra los dos cambios «desde Portátil» en el orden en que se hicieron.

### F-10 Conflicto · Fase 4

**Precondición:** `informe.md` en v7, descargado en Portátil y en un tercer equipo (Mac de Luis).

1. Portátil sin conexión (red no de casa o PC-Salón apagado): editar `informe.md` → «Por entregar».
2. Mac de Luis, conectado: editar y guardar → PC-Salón crea la v8.
3. Portátil vuelve a conectar.

**Resultado observable:** en Portátil, A-27 y en V-09 la fila «En conflicto»; en el explorador aparecen `informe.md` (v8, de Mac de Luis) y `informe (conflicto Portátil 2026-11-14 1032).md` con EA-13. **Ver conflicto** abre V-03.c con Original (v7), Actual (v8) y Tu versión. **Usar la mía** crea la v9 con tu contenido y envía la copia en conflicto a la papelera. En PC-Salón, V-05: «Conflicto (Portátil)».

**Variante:** Portátil envía a la papelera un archivo que otro cambió entretanto → A-28 «No aplicado: el archivo cambió desde la última vez que lo viste»; el archivo sigue en PC-Salón.

### F-11 Descargar una copia de una carpeta · Fase 3

1. Portátil: clic derecho en «PC-Salón › Música» → **Descargar una copia…** → A-03.
2. Elegir destino `D:\Copias`, momento «Ahora» → **Descargar**. (Si el destino está dentro de una carpeta compartida propia: A-34.)
3. Seguir el progreso en V-12 (E07).

**Resultado observable:** se crea `D:\Copias\Música (copia 2026-11-15)` con los archivos y nada más (sin carpetas ocultas). V-12-E07 indica el nº de cambio de origen. Cambiar un archivo de la copia no crea nada en Pendientes. En PC-Salón, V-05: «Portátil descargó una copia de Música (cambio nº 812)». Con «Otro momento…», la copia corresponde a ese momento y A-14 lista lo no conservado.

### F-12 Salta el freno de seguridad · Fase 1 (y fase 4)

1. PC-Salón: en el Explorador de Windows, eliminar la mitad de los archivos de «Fotos».
2. Atmosphere: aviso A-16; «Fotos» con EE-04; contador de Aprobaciones.
3. **Revisar** → V-10, tarjeta E02 → **Ver los cambios** (lista con «¿Recuperable?»).
4. **Restaurar lo eliminado…** o **Entendido**.

**Resultado observable:** tras 4 (restaurar), vuelven los recuperables, la tarjeta dice «Restaurado (`n` recuperados, `m` no recuperables)» y la carpeta vuelve a EE-01.

**Fase 4, con Portátil conectado:** tras el paso 1, Portátil sigue viendo todos los archivos y «Fotos» con EE-15; sus cambios en «Fotos» quedan «Esperando a PC-Salón: la carpeta está en pausa». Tras **Aceptar los cambios**, Portátil ve el estado nuevo de una vez. **Origen otro equipo:** si Portátil modifica cientos de archivos en un minuto, en PC-Salón aparece una tarjeta con origen «desde Portátil» y **Aprobar / Rechazar**; en Portátil, esos cambios muestran EA-23.

### F-13 Sustituir un equipo reinstalado · Fase 2 (fase 5 si es el que guarda las carpetas)

**Caso Portátil reinstalado:**

1. Portátil: V-11 completo (identidad nueva).
2. Emparejar con PC-Salón (F-06). En PC-Salón aparece con un nombre provisional.
3. PC-Salón: **Equipos** → `⋯` sobre el nuevo → **Este equipo sustituye a…** → V-08.e → elegir «Portátil» (antiguo) → A-24 → A-09.

**Resultado observable:** el nuevo toma el nombre «Portátil» y sus permisos (V-07-E15); el antiguo pasa a EQ-06 «Revocado (sustituido)». En Portátil reaparecen las carpetas de PC-Salón. Otros equipos emparejados reciben A-23 sobre el antiguo.

**Caso PC-Salón reinstalado con `F:` intacto (fase 5):** V-11-E06 encuentra las carpetas → A-36 → aparecen con su historial. En Portátil: emparejar con el PC-Salón nuevo y confirmar que sustituye al antiguo; «Proyectos» pasa por EE-13 (A-40) y sus pendientes se reenvían. En PC-Salón nuevo, V-07.d ofrece la lista de accesos anterior como propuesta, que se confirma con A-09.

---

## 6. Avisos y diálogos

**Reglas.**

- **Tipos:** *diálogo* (modal, pide decisión), *franja* (V-01-E11 o V-15-E04, persistente mientras dure la causa), *notificación* (V-15-E05 y del sistema, informativa), *en línea* (texto junto al control).
- **Por defecto** es el botón que activa `Intro`, siempre el que no destruye ni sustituye contenido (PD-6). `Esc` equivale a Cancelar o Cerrar.
- Las notificaciones informativas siempre dejan rastro en V-05; no hay información que solo exista en una notificación.
- Los textos entre `< >` son variables. Las cifras son ejemplos.

| ID | Título · tipo | Cuándo aparece | Texto propuesto | Botones (**por defecto**) | Fase |
|---|---|---|---|---|---|
| A-01 | **Archivo grande** · diálogo | Añadir, restaurar, descargar, subir o descargar una copia cuando el total supera el umbral de archivo grande de la carpeta o el tiempo estimado pasa de 10 s. | «Vas a `<copiar / descargar / subir>` **`<nombre>` (3,2 GB)**. Tardará unos **40 s** `<en este disco / con la velocidad actual de la red>`. Puedes seguir usando Atmosphere mientras tanto; lo verás en Tareas.» Si es texto o documento y queda en una carpeta de este equipo, se añade el párrafo de A-02. Si no cabe: «No cabe: hacen falta 3,2 GB y quedan 1,1 GB libres sin contar el espacio reservado.» | **Continuar** · Cancelar · casilla «No volver a avisar en esta carpeta». Si no cabe, solo **Cancelar**. | 1 |
| A-02 | **Archivo grande sin copia previa** · párrafo de A-01, diálogo al abrir, notificación tras la preparación | Al añadir un texto o documento por encima del umbral; al aparecer uno en la carpeta (una vez por archivo, `D-81`); al abrir uno de ellos desde Atmosphere en el equipo que lo guarda, una vez por archivo y aparte del de cuando apareció, con **Abrir** · Cancelar (`D-93`, ver `PA-13`); al terminar la preparación del historial si hay alguno; al bajar el umbral. | Texto: «**`<nombre>` pasa de 50 MB.** Atmosphere guarda sus versiones cuando lo cambias desde Atmosphere o desde otro equipo, pero no guarda una copia previa: si lo cambias directamente en el Explorador o con otro programa, **la versión anterior no se podrá recuperar**.» Documento (`D-58`): «… si un programa lo guarda escribiendo encima del archivo (como hacen algunos editores y lectores de PDF), la versión anterior no se podrá recuperar. Los programas que guardan con un archivo nuevo, como Word, sí la dejan.» Varios: «`n` archivos de Proyectos pasan de 50 MB y no tienen copia previa.», con los 5 primeros. | **Entendido** · Ver los archivos grandes (abre V-07-E11) · casilla «No volver a avisar en esta carpeta» | 1 |
| A-03 | **Descargar una copia** · diálogo con formulario | «Descargar una copia…» desde V-01, V-02 o V-14. | «Se copiarán **`n` archivos (`tamaño`)** a `<destino>\<carpeta> (copia <fecha>)`. La copia es tuya: no tendrá historial y lo que cambies en ella no se enviará a `<alias>`.» Campos: Momento (Ahora / Otro momento…), Destino (Elegir…), «Libre en el destino: `x`», «Tiempo estimado: `t`». Siempre se crea una carpeta nueva: nunca sobrescribe. | **Descargar** · Cancelar | 3 |
| A-04 | **Ya hay un archivo con este nombre** · diálogo | Añadir o subir un multimedia a una ruta ocupada por otro con distinto contenido (6.9). Al añadir desde la app, también un texto o documento: Sustituir es entonces «el que ya está queda como versión anterior en su historial» (`D-87`). Con varios archivos, además, **No añadir este**. | «Ya hay un archivo llamado **viaje.jpg** en `Fotos › 2026` y es distinto.» Debajo, los dos con tamaño, fecha y miniatura si están en este equipo. Si el equipo que la guarda no está conectado: «PC-Salón no está conectado: tu respuesta se aplicará cuando vuelva. Si para entonces la carpeta ha cambiado, se conservarán las dos.» | Sustituir («el actual irá a la papelera») · **Conservar ambas** («el nuevo se llamará viaje (2).jpg») · Cancelar · casilla «Aplicar a los `n` siguientes de esta subida». Sustituir deshabilitado si faltan permisos, con el motivo. | 1 |
| A-05 | **Este archivo ya está aquí** · diálogo | El contenido del multimedia que se añade ya existe en la carpeta compartida con otro nombre (o es el de otro que se añade a la vez, y entonces no se puede renombrar). Lleva las dos miniaturas (`D-87`). | «El contenido de **IMG_2041.jpg** ya está en esta carpeta compartida como **Fotos › 2025 › playa.jpg**.» | **Omitir** («no se añade nada») · Renombrar la existente («playa.jpg pasará a llamarse IMG_2041.jpg, sin moverse») · Conservar ambas · casilla «Aplicar a todos» | 1 |
| A-06 | **Enviar a la papelera** · diálogo | Más de 20 elementos, o una carpeta con más de 100 dentro. | «Vas a enviar a la papelera **`n` elementos (`tamaño`)** de Proyectos. Podrás recuperarlos desde la Papelera.» | **Cancelar** · Enviar a la papelera | 1 |
| A-07 | **Restaurar versión** · diálogo | «Restaurar esta versión» o «Restaurar como estaba». | «Se creará una versión nueva (**v8**) con el contenido de la **v3** del 12/11 a las 18:30. La versión actual (v7) seguirá en el historial.» Si está en la papelera: «El archivo saldrá de la papelera.» Desde V-14, «Restaurar como estaba». | **Restaurar** · Cancelar | 1 |
| A-08 | **Eliminar definitivamente** · diálogo | Desde V-04, en el equipo que guarda la carpeta. | «**`n` elementos se eliminarán para siempre**, con todo su historial. No se podrán recuperar desde ningún equipo. Se liberarán `x`. A continuación Windows te pedirá que confirmes que eres tú.» | **Cancelar** · Eliminar definitivamente (→ A-09) | 5 |
| A-09 | **Confirma que eres tú** · diálogo del sistema | Mostrar un código de emparejamiento, guardar el nombre de un equipo recién emparejado, compartir o cambiar permisos, quitar acceso, revocar, confirmar una revocación recibida, sustituir un equipo, eliminar definitivamente (ver `PA-09`). | No hay diálogo previo de la app: se abre directamente Windows Hello (o Touch ID / contraseña en macOS) con el motivo: «Atmosphere: confirma que quieres `<revocar el acceso de PC-viejo>`.» Si se cancela o falla, en la vista: «No se ha confirmado que eres tú. No se ha cambiado nada.» Sin Windows Hello configurado, el sistema pide la contraseña de la cuenta. | Los del sistema | 2 |
| A-10 | **Disco sin cifrar** · franja global y en línea | Al arrancar y al crear una carpeta compartida, por cada volumen sin cifrado de disco (9.6). | «**El disco F: no está cifrado.** Si alguien se lleva el equipo o el disco, podrá leer tus carpetas compartidas y todo su historial. Activa BitLocker para protegerlo.» | Cómo activarlo · **Recordármelo más tarde** | 1 (`D-73`) |
| A-11 | **Poco espacio: historial en pausa** · franja global y notificación | Se agota la reserva de espacio libre de un volumen (DUD-32). | «**Queda poco espacio en F:** (`x` libres; Atmosphere reserva 10 GB). Seguimos registrando los cambios, pero **no podemos guardar las versiones anteriores** de lo que cambies fuera de Atmosphere hasta que liberes espacio. Aparecerán como "contenido no conservado".» | Ver qué ocupa espacio · **Entendido** | 1 |
| A-12 | **Nombre no válido** · en línea / diálogo al añadir | Renombrar, crear carpeta, nombre visible (en línea); añadir archivos con nombres no portables (diálogo); nombre no válido creado en disco (V-02-E18). | En línea: «Este nombre no vale en todos tus equipos: `<no puede contener : * ? " < > \| / \ — no puede terminar en punto o espacio — "CON" es un nombre reservado de Windows — la ruta pasaría de 200 caracteres — ya hay un elemento con ese nombre — contiene caracteres invisibles>`. Prueba con «`<propuesta>`».» Al añadir: «`n` archivos tienen nombres que no valen en otros equipos. Se añadirán con estos nombres:» + tabla original → corregido (editable). En disco: «Este nombre no vale en otros equipos, así que no se compartirá hasta que lo cambies.» | En línea: Usar «`<propuesta>`» (confirmar deshabilitado mientras no sea válido). Al añadir: **Añadir con los nombres corregidos** · Cancelar. En disco: **Renombrar a «`<propuesta>`»** · Elegir otro nombre | 1 |
| A-13 | **Archivo en uso** · diálogo | Una operación iniciada en esta ventana no puede sustituir o mover un archivo abierto (`H-14`). | «**informe.docx está abierto en otro programa** y Windows no deja cambiarlo. Atmosphere lo intentará de nuevo sola; en cuanto cierres el programa, se aplicará `<la restauración / el cambio>`.» | **Entendido** · Cancelar `<la restauración>` | 1 |
| A-14 | **Contenido no conservado** · diálogo | Restaurar o descargar una copia de un momento pasado con elementos `storage = none` (6.8). | «**`n` archivos de ese momento no se guardaron** y no se incluirán: `<lista>`. El resto se `<restaurará / copiará>` tal como estaba.» Al restaurar una carpeta (`D-88`) dice además cómo se llamará y dónde quedará; al terminar, se vuelve a listar lo que falta. | **Continuar sin ellos** · Cancelar | 1 |
| A-15 | **Cambio sin posible recuperación** · notificación del sistema y actividad | Multimedia o archivo grande sobrescrito o eliminado fuera de Atmosphere (`D-22`). Agrupada si son varios en 1 min. | «**viaje.jpg se ha sobrescrito fuera de Atmosphere.** Es un archivo multimedia, así que la versión anterior no se puede recuperar.» / «**vídeo.mp4 se ha eliminado fuera de Atmosphere.** Búscalo en la Papelera de Windows.» / «**datos.csv (más de 50 MB) se ha cambiado fuera de Atmosphere.** La versión anterior no se puede recuperar.» | Ver en la actividad · **Cerrar** | 1 |
| A-16 | **Freno de seguridad** · notificación del sistema + tarjeta V-10 | Se supera el umbral del freno (6.7). | Fuera de Atmosphere: «**Freno de seguridad en Fotos.** Se han eliminado o cambiado `n` elementos en `t` minutos fuera de Atmosphere. Revisa si es lo que querías.» Desde la fase 4 añade: «Mientras tanto, tus otros equipos siguen viendo la carpeta como estaba.» Desde otro equipo: «**Portátil ha intentado cambiar `n` elementos de Fotos en `t` minutos.** Sus cambios esperan tu aprobación.» | **Revisar** · Cerrar | 1 |
| A-17 | **Disco no encontrado** · franja global | El volumen de una carpeta compartida no está montado. | «**No se encuentra el disco F:**, donde está Proyectos. Conéctalo para seguir guardando su historial. Mientras tanto no se puede abrir.» Desaparece sola al reconectar (EE-03). Set P (`D-90`): también si la carpeta no está en su sitio: «**La carpeta de Proyectos ha cambiado de sitio.** Estaba en … y ahora está en …», «está en la Papelera de reciclaje», «En el sitio de Proyectos hay otra carpeta». No sale cuando Atmosphere suelta un disco porque Windows lo pide. | **Ver** · **Entendido** | 1 (ver `PA-10`) |
| A-18 | **Esta carpeta no se puede compartir** · diálogo | V-06-E02 falla. | Uno de: «Es la raíz del disco F:. Elige una carpeta dentro.» · «Está dentro de la carpeta compartida "Proyectos".» · «Contiene la carpeta compartida "Fotos".» · «Está en un disco `<exFAT / FAT32 / de red>`. Atmosphere solo admite discos NTFS.» · «Ya es una carpeta compartida.» · «No hay espacio libre suficiente en F: (hacen falta al menos 10 GB libres).» | **Elegir otra carpeta** · Cancelar | 1 |
| A-19 | **Quitar carpeta compartida** · diálogo | V-07-E06 o menú Carpeta. | «**Atmosphere dejará de gestionar Proyectos.** Tus archivos se quedan en F:\Proyectos tal como están.» Fase 3+: «Los equipos con acceso dejarán de verla.» «El historial (1,1 GB) se conserva en F:\.atmosphere por si vuelves a añadirla.» (ver `PA-09`). Al volver a elegirla en V-06: «Esta carpeta ya se compartió», con **Reanudar con su historial** y **Empezar de cero** (`D-89`). | **Cancelar** · Quitar (→ A-09 si tiene equipos con acceso) | 1 |
| A-20 | **Atmosphere sigue funcionando** · diálogo, solo la primera vez | Cerrar la ventana con «seguir en segundo plano» activado. | «Aunque cierres la ventana, Atmosphere sigue guardando las versiones de tus carpetas en segundo plano. La encontrarás junto al reloj. En Windows puede estar detrás de la flecha ^. Para cerrarla del todo, usa Salir. Se cambia en Ajustes y estado › General.» | **Entendido** · Cerrar del todo | 1 (ver `PA-02`) |
| A-21 | **No se ha podido emparejar** · diálogo | Fallo en V-08.b. | Uno de: «El código no es correcto. Te quedan `n` intentos.» · «El código ha caducado. Genera uno nuevo en el otro equipo.» · «Se han agotado los intentos. Por seguridad, el otro equipo ha dejado de aceptar emparejamientos. Vuelve a empezar.» · «El otro equipo no responde. Comprueba que sigue mostrando el código.» · «Los dos equipos no han llegado al mismo resultado. Puede ser un error al escribir el código o alguien intentando interponerse. No se ha emparejado.» | **Volver a intentarlo** · Cancelar | 2 |
| A-22 | **Revocar acceso** · diálogo | V-08-E03. | «**PC-viejo dejará de poder conectarse con este equipo** y perderá al momento el acceso a `<carpetas>`. Lo que ya descargó seguirá en ese equipo: Atmosphere no puede borrarlo. Tus otros equipos recibirán un aviso para revocarlo también.» | **Cancelar** · Revocar acceso (→ A-09) | 2 |
| A-23 | **Aviso de revocación recibido** · diálogo y V-08.f | Llega un aviso firmado de revocación (`D-32`, P-8) de un equipo emparejado con este. Los de equipos desconocidos se descartan sin mostrar nada. | «**PC-Salón ha revocado a PC-viejo** el 14/11. Por precaución, PC-viejo está en suspenso: no recibe nada de este equipo hasta que decidas.» Si después llega la anulación: «PC-Salón ha vuelto a emparejar a PC-viejo; ya no está en suspenso.» | Revocar también (→ A-09) · Mantener a PC-viejo (→ A-09) · **Decidir más tarde** | 2 |
| A-24 | **Sustituir equipo** · diálogo | V-08.e. | «**`<nuevo>` sustituirá a Portátil.** Tomará su nombre y sus permisos en `<carpetas>`, y el Portátil antiguo quedará revocado. Hazlo solo si se ha reinstalado o ya no existe.» | **Cancelar** · Sustituir (→ A-09) | 2 |
| A-25 | **No es una red de casa** · diálogo, una vez por red, y franja V-08-E06 | Conectado a una red no marcada, con equipos emparejados. | «Estás en la red **CafeWifi**, que no es una red de casa. Atmosphere no se anuncia ni acepta conexiones aquí. ¿Es tu casa?» | Es mi casa (→ V-08.c) · **No, seguir sin conectar** | 2 |
| A-26 | **Versión incompatible** · diálogo | La negociación de protocolo falla (`H-26`). | «**PC-Salón tiene una versión de Atmosphere que no es compatible** con la de este equipo (1.2 frente a 2.0). Actualiza el que tenga la más antigua.» | **Entendido** · Buscar actualizaciones | 2 |
| A-27 | **Tu cambio ha llegado tarde** · notificación del sistema + V-09 | Una propuesta propia acaba en conflicto (7.4). | «**Otro equipo cambió informe.md antes que tú.** No se ha perdido nada: tu versión está guardada como "informe (conflicto Portátil 2026-11-14 1032).md" junto al original.» | **Comparar** · Más tarde | 4 |
| A-28 | **Cambio no aplicado** · notificación + V-09 | Una propuesta propia se rechaza. | «**PC-Salón no ha aplicado tu cambio en plano.psd:** `<motivo de V-09-E04>`. Tu contenido sigue guardado en este equipo.» | **Ver en Pendientes** · Cerrar | 4 |
| A-29 | **Cambios tuyos que ya no están** · diálogo | Tras un retroceso del equipo que guarda la carpeta (7.2, 8.4). | «PC-Salón ha vuelto a una copia anterior de Proyectos y ha perdido **`n` cambios que hiciste desde este equipo**. Tienes copia de `m` de ellos en Enviados.» | **Revisar y reenviar** · Más tarde | 4 |
| A-30 | **El historial ha cambiado** · franja en la carpeta (V-01-E11) que no se cierra sola | El registro de `<alias>` no continúa el que este equipo vio (testigo y prueba de extensión, SEC-13, `D-68`). | «**El historial de Proyectos en PC-Salón ha cambiado:** lo que viste hasta el 14/11 a las 18:30 ya no coincide. Puede ser que PC-Salón haya vuelto a una copia de seguridad, un fallo o que alguien haya modificado ese equipo. La carpeta sigue funcionando y este equipo ha guardado la prueba.» **Ver qué cambió** abre el detalle: desde qué momento dejan de coincidir los dos registros, qué archivos cambiaron o faltan y, si fue un retroceso, qué cambios se perdieron (con enlace a Enviados, A-29). La franja solo se puede cerrar después de verlo. | **Ver qué cambió** · Dejar de confiar en PC-Salón (→ A-22, A-09) | 3 |
| A-31 | **Tiene cambios sin entregar** · diálogo | «Quitar de este equipo» o «Liberar espacio» sobre algo con cambios en Pendientes. | «**presupuesto.xlsx tiene cambios que PC-Salón aún no ha recibido.** Si lo quitas de este equipo se perderían. Espera a que se entreguen o retíralos en Pendientes.» | **Entendido** · Ver en Pendientes | 4 |
| A-32 | **Retirar un cambio** · diálogo | «Retirar» en V-09. | «**¿Retirar tu cambio en informe.md?** No se enviará a PC-Salón. Tu versión se descartará; si quieres conservarla, guárdala antes.» | Guardar una copia… · **Cancelar** · Retirar | 4 |
| A-33 | **Editar sin conexión** · diálogo | «Abrir para editar» con el equipo que guarda la carpeta desconectado y el archivo en caché. | «**PC-Salón no está conectado.** Vas a editar la copia que tienes en este equipo, del 12/11 a las 18:30. Si alguien la ha cambiado desde entonces, tu versión se guardará como copia en conflicto, sin perder nada.» | **Abrir para editar** · Cancelar | 4 |
| A-34 | **El destino está en una carpeta compartida** · diálogo | Destino de A-03 dentro de una carpeta compartida propia (8.5). | «**D:\Proyectos está dentro de tu carpeta compartida "Proyectos".** Los archivos de la copia pasarán a tener historial allí como cualquier otro y ocuparán espacio.» | **Elegir otro destino** · Descargar aquí igualmente | 3 |
| A-35 | **Mucho sin entregar** · franja en V-09 y notificación | Más de 5 GB de contenido por entregar o 10.000 cambios en una carpeta (DUD-33). | «Tienes **6,2 GB en cambios sin entregar** a PC-Salón. Todo eso solo existe en este equipo hasta que PC-Salón lo reciba.» / «Has llegado a 10.000 cambios sin entregar en Fotos. Conecta PC-Salón para que se entreguen.» | **Entendido** · Ver en Pendientes | 4 |
| A-36 | **Recuperar carpetas compartidas** · diálogo | V-11-E06 o al detectar `.atmosphere` en un disco nuevo. | «Se recuperarán **`n` carpetas compartidas** con todo su historial. Para tus otros equipos será un equipo nuevo: tendrán que confirmar que sustituye al anterior, y tendrás que volver a darles acceso.» | **Recuperar** · Ahora no | 5 |
| A-37 | **Actualización disponible** · franja global | Hay una versión nueva con firma válida (`D-38`). | «Hay una versión nueva de Atmosphere (1.3). Se ha comprobado que es auténtica.» | Instalar y reiniciar · **Más tarde** | 5 |
| A-38 | **Ha cambiado durante la descarga** · notificación | El hash final no coincide y se descarga la versión nueva (7.5). | «informe.md cambió en PC-Salón mientras se descargaba. Tienes la versión nueva (v9).» | **Cerrar** | 3 |
| A-39 | **Historial dañado** · franja global | Una versión no se puede reconstruir (fase 1) o la comprobación de integridad falla (fase 5). | «**Parte del historial de Proyectos está dañado.** Afecta a `n` versiones de `m` archivos. Los archivos actuales no están afectados. Si tienes copia de seguridad, recupera de ella F:\.atmosphere.» | **Ver la lista** · Entendido | 1 |
| A-40 | **Lista recargada** · notificación | Cambio de época en una carpeta de otro equipo (7.2). | «La lista de Proyectos se ha vuelto a cargar desde PC-Salón porque ese equipo ha cambiado o ha restaurado una copia.» Si hay pendientes: «Tus cambios pendientes se volverán a enviar sobre la lista nueva.» | **Cerrar** | 3 |
| A-41 | **Atmosphere está inactiva** · notificación del sistema | Si se ha activado en Ajustes (`D-97`): ventana cerrada y 5 minutos sin actividad (ARQ 6.13). Se queda en la pantalla hasta que se contesta. | «**Atmosphere lleva 5 minutos sin actividad.** Se cerrará en 15 minutos. Cerrada no guarda cada versión: al abrirla recoge cómo haya quedado todo.» Si este equipo guarda carpetas con acceso de otros equipos, añade: «Tus carpetas compartidas dejarán de estar disponibles para tus otros equipos hasta que vuelvas a abrirla.» | **Seguir abierta** · Cerrar ahora | Seguir abierta |
| A-42 | **Te comparten una carpeta** · diálogo, y entrada en V-01-E04 y V-13-E01 mientras no se responda | Un equipo emparejado anuncia una carpeta que este equipo no tenía (`D-65`). | «**PC-Salón quiere compartir contigo la carpeta «Proyectos»** con el perfil «Leer y descargar».» Si ya tienes una carpeta con ese nombre: «Ya tienes otra carpeta llamada «Proyectos» de `<alias>`; esta es distinta.» Si otro equipo ya usa el mismo identificador: «**Cuidado:** Mac de Luis ya te comparte una carpeta con el mismo identificador. Puede ser un error o un intento de confundirte. Acéptala solo si esperabas que PC-Salón te la compartiera.» `PC-Salón` es siempre el nombre que tú le pusiste. | **Aceptar** · Rechazar · Ahora no | 3 |
| A-43 | **Modo seguro** · diálogo al arrancar y franja global | Al arrancar, la lista de equipos emparejados o de permisos no coincide con el último cambio que este equipo confirmó (RP-25). | «**Atmosphere ha arrancado en modo seguro.** La lista de equipos o de permisos de este equipo no coincide con la última que confirmaste: puede que un programa la haya modificado. Mientras no la revises, **este equipo no se conecta con ningún otro**.» | **Revisar** (→ V-08-E18) · Más tarde | 2 |
| A-44 | **`<alias>` no reconoce a este equipo** · franja en V-08 y en las carpetas de ese equipo | Al conectar, `<alias>` no acepta a este equipo: el emparejamiento se cortó a medias o `<alias>` le quitó el acceso. | «**PC-Salón no reconoce a este equipo.** Puede que el emparejamiento no terminara bien o que PC-Salón te haya quitado. No se comparte nada entre los dos hasta que lo arregléis.» | **Emparejar de nuevo** (→ V-08.b) · Quitar a PC-Salón (→ A-09) · Cerrar | 2 |
| A-45 | **La hora está desajustada** · franja en V-08 y notificación | Más de 10 min de diferencia: no se llega a conectar. Más de 5 min: se conectan, pero se avisa (RP-37). | Más de 10 min: «**No se puede conectar con PC-Salón porque la hora de uno de los dos equipos está mal** (difieren en más de 10 minutos). Pon en hora el que esté mal: en Windows, Configuración › Hora › Sincronizar ahora.» Más de 5 min: «La hora de PC-Salón difiere de la de este equipo en 7 minutos. Si llega a 10, dejarán de conectarse.» | Abrir la configuración de hora · **Entendido** | 2 |
| A-46 | **Han cambiado tus permisos** · notificación | El equipo que guarda una carpeta cambia tu perfil o la revisión de tus cambios (`D-66`). | «PC-Salón ha cambiado tus permisos en «Proyectos»: ahora es **Editar**.» / «PC-Salón **revisará tus cambios** en «Proyectos» antes de aplicarlos.» / «PC-Salón ya no revisa tus cambios en «Proyectos»: se aplican al momento.» | **Ver mis permisos** (→ V-07-E20) · Cerrar | 3 (revisión: 4) |

---

## 7. Qué se construye en cada fase

**Leyenda:** **A** activa · **D** visible pero deshabilitada (con «Próximamente») · **—** no aparece · **+** se amplía (se indica qué) · **=** sin cambios. Las fases 0 y 6-7 que no aportan nada a una vista se marcan «=».

| Vista | F1 | F2 | F3 | F4 | F5 | F6 | F7 |
|---|---|---|---|---|---|---|---|
| V-01 Explorador | A (V-01.a, V-01.c). E04 y Pendientes en D. E16-E17 — | = (macOS) | + V-01.b, E04, E16, «Descargar una copia» | + E17, «Abrir para editar», escritura según permisos | = | + equipos siempre encendidos en E04 | + adaptación móvil (8.3) |
| V-02 Panel derecho | A. E15 en D. E08-E09 — | = | + E08, E15 | + E09 | = | + papeles del equipo | = |
| V-03 Historial | A (V-03.a, V-03.b) | = | + historial de archivos de otro equipo | + V-03.c | = | = | = |
| V-04 Papelera | A. «Eliminar definitivamente» en D | = | + ver la papelera de otros equipos | + restaurar en otros equipos | + Eliminar definitivamente | = | = |
| V-05 Actividad | A (carpetas). Ámbito «Este equipo» en D | + ámbito Este equipo | + E08 confirmaciones, descargas | + propuestas, conflictos, rechazos | + verificación completa (`PA-04`) | + estado del nodo | = |
| V-06 Crear carpeta | A (con antivirus) | + macOS sin antivirus | = | = | = | + elegir si va al nodo | — en iPhone |
| V-07 Ajustes carpeta | A (V-07.a-c). V-07.d en D | = | + V-07.d con perfiles «Solo ver» y «Leer y descargar»; V-07.e | + resto de perfiles, E22 revisión de cambios, E17 | = | + asignación al nodo | = |
| V-08 Equipos | D (solo E01 activo) | A (con E18 modo seguro, A-43 a A-45) | = | = | = | + E17 papeles, administración remota | = |
| V-09 Pendientes | D | D | D | A | = | + entrega vía buzón | + móvil |
| V-10 Aprobaciones | A (freno fuera de Atmosphere). E05-E06 en D | = | = | + E05-E07, freno de otros equipos | = | = | = |
| V-11 Primer arranque | A (modo nodo en D) | + macOS | = | = | + E06 recuperar carpetas | + modo nodo A | + versión móvil |
| V-12 Tareas | A (tareas locales) | = | + descargas, E06, E07 | + subidas | + comprobación de integridad | = | = |
| V-13 Ajustes y estado | A (E01-E05, E07 texto, E08, E11, número del freno, tiempos de inactividad). E06, E09, E10, E12, E13 en D | = | + E09 caché | + E09 enviados | + E06, E07, E10 | + E13 | + E12 |
| V-14 Ver como estaba | A (V-14.a, V-14.b) | = | + carpetas de otros equipos, E12 | = | = | = | = |
| V-15 Marco | A. Indicador Pendientes en D; Red «Desactivada» | + Red | = | + Pendientes | + avisos de actualización | = | = |

### 7.1 La fase 1, completa por sí sola

Con solo lo marcado como activo en F1, una persona puede, sin ningún hueco que estorbe:

- Instalar, ponerle nombre al equipo y crear carpetas compartidas tras analizarlas (V-11, V-06).
- Navegar, añadir, crear carpetas, renombrar, mover, enviar a la papelera y proteger (V-01, V-02).
- Ver cómo se registran solas las versiones de lo que cambia con cualquier programa, comparar versiones y restaurar (V-03).
- Recuperar de la papelera (V-04), ver la carpeta en cualquier momento pasado y comparar dos momentos (V-14).
- Saber qué ha pasado y qué no se pudo conservar (V-05, A-15), revisar el freno de seguridad (V-10), ver el espacio que ocupa todo (V-13, V-02-E16) y configurar reglas y umbrales (V-07).

Cada criterio de salida de la fase 1 de FASES-DESARROLLO.md tiene su punto observable: versiones (V-03.a), guardar sin cambios (F-02), almacén (V-02-E16 y V-13-E04), bloque dañado (V-03 estado de error, A-39), app cerrada (F-02), colisiones de fotos (A-04, A-05), archivo grande (EA-09, A-02), sobrescritura de multimedia (A-15, V-05-E04), renombrados en el Explorador (V-03-E03), papelera (F-04), análisis (V-06-E05, E07, E10), plantilla (V-06-E06), autoguardado (EA-04, V-07-E12), en uso (EA-05, A-13), indexación reanudable (V-12), diferencias UTF-8/UTF-16/finales de línea (V-03-E12), verificación del registro (V-05-E06/E07) y freno (F-12). Las pruebas de apagado, de coherencia y la propuesta simulada (DUD-38) son automáticas y no necesitan interfaz.

---

## 8. Accesibilidad y adaptación

### 8.1 Teclado

- Todo se puede hacer sin ratón. Orden de foco: barra de menús (`Alt` o `F10`) → barra superior → barra lateral → zona central → panel derecho → barra de estado; `F6` salta entre zonas.
- La barra lateral es un árbol (flechas para moverse y desplegar). La lista es una cuadrícula: flechas, `Inicio`/`Fin`, `Av Pág`/`Re Pág`, escribir las primeras letras salta al elemento.
- Arrastrar siempre tiene alternativa con teclado: «Mover a…» y «Añadir archivos…».
- Los diálogos atrapan el foco, lo ponen en el botón por defecto (PD-6) y lo devuelven al elemento de origen al cerrarse.
- Foco siempre visible, con contorno de al menos 2 px y contraste suficiente.

### 8.2 Lector de pantalla

- Estructura con roles estándar: `menubar`, `tree` (barra lateral), `grid` (lista, con cabeceras de columna), `tablist` (pestañas del panel), `dialog`/`alertdialog`, `status` (barra de estado).
- Nombre accesible de cada fila: «`<nombre>`, `<tipo>`, `<estado>`, modificado `<fecha>`, `<tamaño>`, `<n>` versiones». Los iconos tienen siempre su texto; los decorativos se ocultan.
- Los cambios de estado relevantes se anuncian en una región `aria-live` educada: «informe.md: nueva versión», «Preparando el historial: 50 %» (como mucho cada 10 %), «Enviado a la papelera». Los avisos de peligro (A-11, A-17, A-30, A-39) usan región asertiva.
- En las diferencias (V-03.b), cada línea cambiada se anuncia con su signo en palabras: «línea 13, eliminada: Plazo: marzo».
- Lo que se muestra con cuenta atrás (código de emparejamiento) anuncia el tiempo restante cada minuto y en los últimos 30 s.

### 8.3 Contraste, tamaños y movimiento

- Contraste mínimo 4,5:1 en texto y 3:1 en iconos y bordes de controles. Los estados no dependen del color (PD-3).
- Tamaño del texto ajustable de 90 % a 200 % (`Ctrl++`/`Ctrl+-`) además de respetar la escala de Windows; el diseño no puede cortar texto a 200 %.
- Objetivos de clic de al menos 24×24 px en escritorio y 44×44 pt en iPhone.
- Respeta «reducir movimiento» del sistema: sin animaciones de progreso giratorias, se sustituyen por texto.
- Tema claro y oscuro según el sistema, y modo de alto contraste de Windows.

### 8.4 Ventana estrecha

La estructura es la misma; cambian las zonas visibles según el ancho de la ventana:

| Ancho | Barra lateral | Zona central | Panel derecho |
|---|---|---|---|
| ≥ 1.200 px | Visible | Visible | Visible |
| 900-1.199 px | Visible | Visible | Oculto; se abre como capa superpuesta a la derecha con `Ctrl+I`, con el botón de información o al pulsar «Detalles» |
| 640-899 px | Plegada a iconos con texto al pasar el ratón; se despliega como capa | Visible; columnas «Versiones» y «Tamaño» pasan al panel | Capa superpuesta |
| < 640 px | Ancho mínimo de la ventana en escritorio | | |

La barra de acciones (V-01-E12) pasa a iconos con texto accesible y menú «Más» cuando no cabe. Los indicadores globales (V-15-E02) se agrupan en un único botón con el total.

### 8.5 iPhone (fase 7), en líneas generales

- El iPhone es **solo miembro** (`H-24`): no guarda carpetas, así que no existen V-06, V-07.a-d, V-10 ni «Eliminar definitivamente».
- Las tres zonas se convierten en una **pila de navegación**: barra lateral → lista → detalle (V-02 como pantalla o como hoja inferior). La barra de menús desaparece: sus acciones van al menú `⋯` de cada pantalla y al menú contextual (pulsación larga).
- **Pestañas inferiores**: Carpetas (V-01), Pendientes (V-09), Transferencias (V-12), Ajustes (V-13, con Equipos dentro).
- Mismos estados (sección 4), mismos textos y mismos identificadores de aviso; A-09 usa Face ID o Touch ID.
- Cosas propias del móvil: subir fotos desde la fototeca (con A-04/A-05), aviso de que los pendientes se entregan al abrir la app («Abre Atmosphere en casa para entregar tus cambios»), y la app Archivos de iOS como alternativa a «Abrir para editar».

---

## 9. Preguntas abiertas

Cada pregunta señala algo de la arquitectura o del plan que no se puede representar bien o es confuso para el usuario. Las recomendaciones no cambian nada hasta que los autores decidan.

**Todas las preguntas están resueltas (arquitectura v0.9, 2026-11-15; PA-14 revisada con la v0.11).** La tabla de más abajo se conserva como registro de lo que se planteó. Donde el cuerpo de este documento discrepe de estas resoluciones, valen las resoluciones.

| ID | Resolución | Dónde |
|---|---|---|
| PA-01 | «Carpeta compartida» en la interfaz; «espacio» queda como término de diseño. | `D-47` |
| PA-02 | Sigue en segundo plano y arranca con el equipo (esto, apagado hasta que haya instalador: `D-96`). No se cierra nunca sola, salvo que se active en Ajustes: entonces avisa a los 5 minutos de inactividad y se cierra a los 20, modificables. Aviso A-41. | `D-48`, `D-97`, ARQ 6.13, HU-1.48, HU-1.49 |
| PA-03 | El aviso de disco sin cifrar está en la fase 1, leyendo la propiedad del Explorador (sin administrador). | HU-1.03, `D-73` |
| PA-04 | «Verificar registro» está en la fase 1; la verificación periódica, en la fase 5. | HU-1.37, HU-5.02 |
| PA-05 | `nombre (restaurado).ext`, y `(restaurado 2)` si existe. | ARQ 6.6 |
| PA-06 | 100 archivos en 5 minutos. Es un número modificable en Ajustes de la app (0 lo desactiva). No hay regla de porcentaje. | `D-44`, ARQ 6.7 |
| PA-07 | Salen de la lista sin pasar por la papelera, conservando su historial; vuelven al quitar la regla. | `D-54`, ARQ 6.5 |
| PA-08 | Fase 1: «Entendido» y «Restaurar lo eliminado». Deshacer también modificaciones, en la fase 4. | ARQ 6.7, HU-1.39, HU-4.13 |
| PA-09 | «Dejar de compartir» conserva el historial; eliminarlo es una acción aparte de la fase 5. | ARQ 6.6, HU-1.11, HU-5.04 |
| PA-10 | Estado «no disponible»; nunca se interpreta como borrado. | ARQ 6.5, HU-1.41 |
| PA-11 | Durante el emparejamiento el equipo se anuncia sin identidad y muestra su dirección junto al código, que se teclea a mano. | `D-52`, ARQ 9.2, HU-2.05 |
| PA-12 | Devolver una carpeta entera a una fecha: fase 5. | `D-55`, HU-5.11 |
| PA-13 | «Abrir» en el propio equipo lanza el archivo real, sin copias. Fotos, vídeos y similares son no editables: solo «Abrir», nunca «Abrir para editar». Sin copias de trabajo permanentes. | `D-51`, ARQ 6.16, HU-1.53 |
| PA-14 | Resuelta primero con `D-53` (solo lectura hasta decidir). **Revisada por `D-68` (set H, 2026-11-28):** la carpeta no se bloquea; se sincroniza, se guarda la prueba y se avisa con A-30 («Ver qué cambió», «Dejar de confiar»). | `D-68`, ARQ 7.2, HU-3.17 |

**Preguntas tal como se plantearon:**

| ID | Pregunta | Recomendación |
|---|---|---|
| PA-01 | ¿Qué palabra ve el usuario para «espacio»? | **«Carpeta compartida»**, desde la fase 1. «Espacio» es jerga y choca con «espacio libre» y «espacio ocupado», que también aparecen en la interfaz. |
| PA-02 | ¿Sigue Atmosphere funcionando al cerrar la ventana? La arquitectura no lo dice, y de ello depende que los cambios hechos en el Explorador se registren al momento (con autoguardado y ventana de estabilidad) o solo al volver a abrir la app, cuando ya no hay versiones intermedias. | Sí: seguir en segundo plano con icono en el área de notificación y arrancar con Windows, ambos activados por defecto y desactivables (V-13-E11, A-20). |
| PA-03 | El plan pone la comprobación del cifrado de disco en la fase 5, pero la arquitectura (9.6) dice que se comprueba al arrancar y en cada volumen. | Adelantar a la fase 1 solo el aviso (A-10, EE-07, V-13-E02): es barato y cambia lo que el usuario sabe de su riesgo desde el primer día. |
| PA-04 | La fase 1 tiene como criterio que «la verificación del log detecta una entrada alterada a mano», pero la herramienta de verificación está en la fase 5. | Un botón básico «Comprobar el registro» en la fase 1 (V-05-E06), y en la fase 5 la verificación completa y periódica. |
| PA-05 | Al restaurar algo cuya ruta está ocupada, ¿qué nombre recibe? 9.7 menciona nombres «restaurados» generados por la app, sin formato. | `nombre (restaurado).ext`, y `(restaurado 2)` si también existe; avisar en la notificación. |
| PA-06 | Umbrales del freno de seguridad (`D-08`, abierto). La interfaz necesita valores para explicarlos (V-07-E13). | Proponer en la fase 0 una regla doble: más de 500 elementos o más del 20 % de la carpeta en 5 minutos. Mostrarla en palabras y no hacerla editable hasta tener datos de uso. |
| PA-07 | ¿Qué pasa con las entradas existentes al añadir una regla «Ignorar» o «Sin historial» (6.5)? ¿Salen del catálogo como borradas (lápida, irían a la papelera) o desaparecen sin más? ¿Se conserva su historial? | Que salgan del catálogo sin pasar por la papelera, conservando su historial, y que al quitar la regla vuelvan con él. Mostrar en la vista previa (V-07-E08) «`n` elementos dejarán de compartirse; su historial se conserva». |
| PA-08 | En la fase 1, ¿qué puede hacer el usuario cuando salta el freno con origen fuera de Atmosphere? El plan dice «modo aviso»; la arquitectura habla de «aceptar o revertir». | Fase 1: **Entendido** y **Restaurar lo eliminado…** (reutiliza la restauración de la papelera). «Revertir» completo (deshacer también modificaciones) en la fase 4, junto a la pausa hacia los miembros. |
| PA-09 | «Quitar» una carpeta compartida (fase 1) no está definido: ¿qué se hace con su historial en `.atmosphere`? ¿Requiere confirmar presencia? | Conservar el historial para poder volver a añadirla (readopción local) y no destruir nada hasta que exista la purga (fase 5). Pedir A-09 solo si tiene equipos con acceso. Y pedir A-09 también para «Eliminar definitivamente», que la arquitectura reserva al propietario. |
| PA-10 | Un disco externo desconectado (`F:`) no aparece en la arquitectura. ¿Qué ven los miembros? ¿Cuenta como borrado masivo al volver? | Estado propio «Disco no encontrado» (EE-08, A-17); hacia los miembros, igual que el equipo apagado; al volver, escaneo completo sin que la ausencia se interprete como borrado. |
| PA-11 | Para emparejar, el equipo que escribe el código tiene que encontrar al que lo muestra, pero antes de autenticar no se revela nada (9.3). La interfaz solo puede listar direcciones IP, poco comprensibles. | Que el equipo en modo emparejamiento muestre también su dirección junto al código («4827 1953 · 192.168.1.20») para que el otro elija la correcta en V-08-E09, y que la especificación del protocolo (fase 0) defina cómo se anuncia la ventana de emparejamiento. |
| PA-12 | «Restaurar como estaba» una carpeta entera (V-14) no está en el alcance de ninguna fase. Es lo que un usuario espera después de un desastre. | Fase 1: restaurar archivos sueltos y lo eliminado (vía papelera). Restaurar una carpeta completa a un momento, en la fase 4 o 5, como un lote de cambios con su resumen previo (A-14). |
| PA-13 | En el equipo que guarda la carpeta, «Abrir» un archivo desde Atmosphere abre el archivo real: lo que se guarde es un cambio «fuera de Atmosphere». Para archivos grandes (y multimedia) eso significa que la versión anterior se pierde, aunque el usuario creía estar usando Atmosphere. | Avisar al abrir (A-02) y estudiar para la fase 4 que, por encima del umbral, «Abrir» en el propio equipo use también una copia de trabajo como hacen los miembros (8.3), de modo que el cambio llegue como versión de la app. |
| PA-14 | Cuando un miembro detecta que el registro del otro equipo no coincide (testigo, SEC-13), la arquitectura no dice qué hace después: ¿sigue aceptando su lista? ¿bloquea la carpeta? | Avisar (A-30) y dejar la carpeta en solo lectura para este equipo hasta que el usuario elija **Seguir confiando** o **Revocar**, ambas con A-09. |

---

## Historial del documento

| Versión | Fecha | Cambios |
|---|---|---|
| 0.1 | 2026-11-15 | Primera versión, a partir de la arquitectura v0.7. |
| 0.2 | 2026-11-15 | Preguntas abiertas resueltas (tabla de la sección 9). Aviso A-41 de inactividad. Aviso de cifrado en la fase 1. Número del freno y tiempos de inactividad en Ajustes. |
| 0.3 | 2026-11-28 | Set I (TT-0.13), lo decidido en el set H: aceptar una carpeta compartida (`D-65`: A-42, EE-17, V-01-E04); permisos por perfiles y revisión de cambios (`D-66`: V-07-E16, V-07-E22, EE-19, A-46); historial que ha cambiado sin bloquear la carpeta (`D-68`: A-30, EE-18, PA-14); modo seguro (RP-25: A-43, V-08-E18); el otro equipo no te reconoce (A-44, EQ-08); hora desajustada (RP-37: A-45, EQ-09); anulación de un aviso de revocación (RP-24: A-23, V-08-E16). Además, espacio de los archivos y coste de gestión siempre a la vista (`D-70`: V-15-E03, V-02-E05, V-02-E16, V-13-E04). |
| 0.4 | 2026-12-10 | Set A de la fase 1: el aviso de disco sin cifrar pasa a la fase 1 (`D-73`; A-10, EE-07, V-11-E05, V-13-E02; resolución de PA-03). V-11-E03 y V-13-E08: la clave de administración se crea al emparejar (`D-71`), así que el primer arranque no la pide. |
| 0.5 | 2026-12-24 | Sets N y O de la fase 1: V-14 como queda en la app (`D-88`: la hora llega al final de su minuto, restaurar una carpeta la deja aparte, qué se dice comparado con hoy); lo protegido pide una confirmación aparte también en este equipo (`D-89`: V-01, V-02-E07), «Ver los dos» de un posible duplicado y reanudar una carpeta que se dejó de compartir (V-06, A-19). |
| 0.6 | 2026-12-25 | Set P de la fase 1: V-10 como queda en la app, con lo borrado desde Atmosphere, y el número del freno en Ajustes y estado › Protección (`D-91`: V-13-E14, V-07-E13); la carpeta que no está en su sitio (`D-90`: A-17, EE-08). |
| 0.7 | 2026-12-27 | Set Q de la fase 1: abrir archivos y «Mostrar en el Explorador» como quedan en la app, menú contextual (2.4), A-02 al abrir (`D-93`) y el avance de una avalancha (`D-92`: V-01-E11, V-12-E03). |
| 0.8 | 2026-12-30 | Set R de la fase 1: buscar por nombre, indicadores, barra de estado y notificaciones como quedan en la app (`D-95`: V-01-E10, V-01.c, V-15-E02, V-15-E05 y V-15-E07). |
| 0.9 | 2026-12-30 | Set S de la fase 1: deshacer hasta 20 acciones, seguir en segundo plano, icono junto al reloj y Ajustes y estado › General (`D-96`: 2.5, V-13-E11, V-15-E07, A-20, PA-02). |
| 0.10 | 2027-01-01 | Set T de la fase 1: el cierre por inactividad, apagado de fábrica, y la vista Ayuda (`D-97`: 2.2, V-13-E11, V-15-E07, A-41, PA-02). |
