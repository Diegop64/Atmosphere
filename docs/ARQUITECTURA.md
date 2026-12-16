# Atmosphere — Arquitectura

| | |
|---|---|
| **Estado** | v0.11 — fase 0 en su último set (I) |
| **Fecha** | 2026-11-28 |
| **Documentos hermanos** | [FASES-DESARROLLO.md](FASES-DESARROLLO.md) · [GUIA-CONCEPTOS.md](GUIA-CONCEPTOS.md) (explicación con ejemplos) · [DECISIONES.md](DECISIONES.md) (el porqué de cada decisión) · [MODELO-DATOS.md](MODELO-DATOS.md) (esquema completo) · [INTERFAZ.md](INTERFAZ.md) (pantallas) · [backlog/](backlog/TABLERO.md) (historias y tablero) · [revisiones/SEGUIMIENTO.md](revisiones/SEGUIMIENTO.md) |

**Cómo revisar este documento.** Cada elemento tiene un identificador estable para poder discutirlo sin ambigüedad:

- `D-xx` — decisiones (sección 13). Estado: **Decidido**, **Propuesto** (recomendación a confirmar), **Abierto** o **Descartado**.
- `INV-xx` — invariantes: reglas que el sistema debe cumplir siempre (sección 4). Son la base de los tests.
- `H-xx` — hallazgos del análisis de lo hablado: fallos, vacíos y ambigüedades (sección 12).
- `S-xx` — supuestos tomados donde no había respuesta (sección 14). Si alguno es falso, hay que revisar el diseño.
- `SEC-xx`, `ESC-xx`, `DUD-xx` — hallazgos de las revisiones externas (carpeta `revisiones/`). Desde la v0.8 todo lo aceptado está escrito aquí; las fichas quedan como justificación y análisis numérico.

---

---

## Índice

La arquitectura está repartida en módulos cortos para poder leer solo lo que hace falta. La numeración de secciones es única en todo el conjunto: "ARQ 6.5" es la sección 6.5, esté en el archivo que esté.

| Secciones | Contenido | Archivo | Líneas |
|---|---|---|---|
| 1 a 4 | Visión, conceptos, principios e invariantes | [arquitectura/01-vision-y-principios.md](arquitectura/01-vision-y-principios.md) | 92 |
| 5 | Topologías: P2P, nodo 24/7 e iPhone | [arquitectura/02-topologias.md](arquitectura/02-topologias.md) | 103 |
| 6.1 a 6.4 | El anfitrión: disco, almacén de versiones y cola de operaciones | [arquitectura/03-almacen-y-operaciones.md](arquitectura/03-almacen-y-operaciones.md) | 161 |
| 6.5 a 6.7 | El anfitrión: vigilancia de la carpeta, papelera y protecciones | [arquitectura/04-cambios-en-disco-y-protecciones.md](arquitectura/04-cambios-en-disco-y-protecciones.md) | 116 |
| 6.8 a 6.16 | Viaje en el tiempo, assets, carpetas, análisis, archivos grandes, segundo plano, búsqueda, deshacer y abrir | [arquitectura/05-funciones-del-espacio.md](arquitectura/05-funciones-del-espacio.md) | 119 |
| 7 | Sincronización de estado, propuestas, conflictos y protocolo | [arquitectura/06-sincronizacion-y-protocolo.md](arquitectura/06-sincronizacion-y-protocolo.md) | 170 |
| 8 | El miembro: caché, edición remota, enviados y descarga independiente | [arquitectura/07-miembro.md](arquitectura/07-miembro.md) | 99 |
| 9 | Seguridad: amenazas, identidad, transporte, permisos, registro y validación | [arquitectura/08-seguridad.md](arquitectura/08-seguridad.md) | 190 |
| 10 y 11 | Modelo de datos (resumen) y tecnología | [arquitectura/09-datos-y-tecnologia.md](arquitectura/09-datos-y-tecnologia.md) | 53 |
| 12 | Análisis de lo hablado: fallos, vacíos y ambigüedades | [arquitectura/10-analisis.md](arquitectura/10-analisis.md) | 62 |
| 13 a 15 | Registro de decisiones, supuestos y posibles mejoras | [arquitectura/11-decisiones-supuestos-mejoras.md](arquitectura/11-decisiones-supuestos-mejoras.md) | 95 |

**Por dónde empezar:** [GUIA-CONCEPTOS.md](GUIA-CONCEPTOS.md) para entender las ideas, el módulo 01 para los principios, y después solo las secciones que cite la historia en la que se trabaje ([backlog](backlog/README.md)).

---

## 16. Historial del documento

| Versión | Fecha | Cambios |
|---|---|---|
| 0.1 | 2026-11-14 | Primera versión, a partir de la conversación de diseño. |
| 0.2 | 2026-11-14 | Decididos D-10 (Rust con Tauri 2), D-13 (assets: preguntar al subir) y D-18 (confianza doméstica). Corregido H-27: el almacén guarda la versión actual de texto y binarios. Nuevos: sección 6.9, D-21, D-22, H-28. |
| 0.3 | 2026-11-14 | D-15 descartado (posible mejora). D-16 decidido: cifrado de disco del sistema, sin cifrado propio. D-17 decidido: el nodo ve en claro, con el análisis de riesgos de la nueva sección 5.2. Nueva sección 15, posibles mejoras. |
| 0.4 | 2026-11-14 | Decididos D-04, D-06, D-11, D-13, D-14, D-19, D-20, D-21 y D-22. Emparejamiento rediseñado: código tecleado y PAKE, claves ligadas al hardware, desbloqueo local (9.2). Umbral de archivo grande (6.1). Sección 8.3 reescrita. Nuevos: 8.4 y D-23 (propuesto), H-29, H-30, H-31. |
| 0.5 | 2026-11-14 | Las versiones dejan de guardarse como archivos completos: almacén por bloques deduplicados y comprimidos (6.1.1, D-24, H-32). |
| 0.6 | 2026-11-14 | Nueva función: descarga independiente de una carpeta, sin control de versiones (8.5, D-25). |
| 0.7 | 2026-11-14 | Incorpora las revisiones de seguridad y escalabilidad: autenticación concreta (9.2), registro bilateral (9.5), validación en ambos sentidos, análisis al compartir (6.11), carpetas (6.10), almacén en paquetes en el volumen (6.1), rendimiento de la cola (6.4.1), puesta al día coherente (7.2), propuestas completas (7.3), interfaz y actualizaciones (9.8, 9.9). Decisiones D-26 a D-41. |
| 0.8 | 2026-11-15 | Integrados en el texto los hallazgos que estaban solo aceptados: nodo e iPhone (5.3, 5.4), categorías (6.3), mecánica de la vigilancia (6.5), quitar espacios (6.6), freno y aprobaciones (6.7), archivos grandes (6.12), réplica (7.2), protocolo (7.6), copias locales (8.2), matriz de permisos (9.4). El modelo de datos pasa a MODELO-DATOS.md. Decisiones D-42 a D-46. |
| 0.9 | 2026-11-15 | Vocabulario de interfaz (D-47), segundo plano e inactividad (6.13), búsqueda (6.14), deshacer (6.15), abrir archivos sin copias (6.16), freno con número configurable (D-44), descubrimiento al emparejar (D-52), registro que no cuadra (D-53), reglas sobre lo existente (D-54). Decisiones D-47 a D-55. |
| 0.10 | 2026-11-16 | Corrección tras medir el almacén (TT-0.05): la copia anticipada duplicaba los documentos (H-33). Pasa a ser solo para texto; los documentos usan un enlace duro, a prueba (D-58), y conservan las 10 últimas versiones (D-59). Cambian 6.1, 6.3, 6.5 e INV-04. |
| 0.11 | 2026-11-28 | Set I (TT-0.11 y TT-0.13). Lo aprendido en las pruebas de la fase 0: bloques de 4/16/64 KB, paquetes de 128 MB y zstd 3 (6.1.1, TT-0.05); sustitución atómica en Windows, limpieza de temporales y dos renombrados con el diario de intenciones (6.4, TT-0.03, D-69); vigilancia armada antes del escaneo y diario USN como atajo opcional (6.5, TT-0.04); S-07 corregido. Lo decidido en el set H: identidad fuera del saludo TLS (D-64), carpetas remotas por quién las comparte y aceptadas por el usuario (D-65), permisos por perfiles y revisión de cambios (D-66), justificantes con la clave de operación (D-67), registro que no cuadra sin bloquear la carpeta (D-68), cambio de época solo con punto firmado (P-7), revocación firmada con la identidad (P-8), implicaciones de los permisos (P-19), modo seguro (RP-25). Cambian 7.2, 7.6 y 9.1 a 9.5. Tabla de decisiones completa hasta D-69. Aclarado en el set A de la fase 1 (2026-12-10), sin cambiar la versión: en 9.2, la clave de administración se crea al emparejar (`D-71`) y un Mac sin Secure Enclave no es compatible (`D-72`). En el set A2 (2026-12-11), en 9.8: navegación bloqueada en el núcleo, `withGlobalTauri` y programas del sistema por su ruta completa (HU-1.54). En el set G (2026-12-15), en 6.5: ráfagas de guardados y autoguardado como opción «Ahorrar espacio» apagada (`D-80`, revisa `D-36`). En el set H (2026-12-16), en 6.5: con «Ahorrar espacio», la versión al cerrarse la ventana; al abrir, el diario USN y después la lectura completa; lectura completa cada 6 horas; lo perdido sin copia previa queda en el registro (`D-81`). |
