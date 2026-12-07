# Atmosphere — Seguimiento de las revisiones

| | |
|---|---|
| **Corresponde a** | [ARQUITECTURA.md](../ARQUITECTURA.md) v0.11 · la revisión del protocolo (RP-01 a RP-37) tiene su seguimiento al final de [REVISION-PROTOCOLO.md](REVISION-PROTOCOLO.md) |
| **Revisiones** | [REVISION-SEGURIDAD.md](REVISION-SEGURIDAD.md) (SEC-01 a SEC-38) · [REVISION-ESCALABILIDAD-Y-DUDAS.md](REVISION-ESCALABILIDAD-Y-DUDAS.md) (ESC-01 a ESC-24, DUD-01 a DUD-41) |
| **Fecha** | 2026-11-28 |

**Estados:**

- **Integrado**: el cambio ya está escrito en la arquitectura (sección indicada) o en las fases.
- **Descartado**: no se aplica; se explica por qué.

## Resumen

| Revisión | Total | Integrado en la arquitectura | Descartado |
|---|---|---|---|
| Seguridad (SEC) | 38 | 37 | 1 |
| Escalabilidad (ESC) | 24 | 24 | 0 |
| Dudas (DUD) | 41 | 41 | 0 |
| **Total** | **103** | **102** | **1** |

Desde la v0.8 no queda ningún hallazgo solo "aceptado": todos están escritos en la arquitectura, en la sección indicada. Los de las fases 6 y 7 están integrados como requisitos (5.3 y 5.4) que se validarán antes de empezar esas fases.

## Seguridad

| ID | Sev. | Estado | Dónde | Nota |
|---|---|---|---|---|
| SEC-01 | Crítica | Integrado | INV-05, 7.2, 9.7 · `D-27` | El miembro valida todo lo que recibe. |
| SEC-02 | Crítica | Descartado | 9.1 · `D-28` | Decisión de los autores: casi no hay ejecutables y solo pueden llegar desde un equipo emparejado con permiso de escritura. Posible mejora (sección 15). |
| SEC-03 | Alta | Integrado | 9.2 · `D-30` | Protocolo de emparejamiento cerrado; se detalla en la especificación de la fase 0. |
| SEC-04 | Alta | Integrado | 9.2 · `D-32` | Aviso de revocación firmado que suspende hasta confirmar. Desde la v0.11, firmado con la identidad y con anulación (P-8, RP-24). |
| SEC-05 | Alta | Integrado | 9.2 · `D-31` | Se elimina la copia de recuperación; sustitución y readopción. |
| SEC-06 | Alta | Integrado | 7.3 · `D-29` | Destino, contador del autor y serialización canónica firmados. |
| SEC-07 | Alta | Integrado | 9.7 | Operaciones por manejadores. Detalle de la ficha, fase 1. |
| SEC-08 | Alta | Integrado | 9.8 | |
| SEC-09 | Alta | Integrado | 7.2 | Detección de retroceso y cambio de época para todos. Desde la v0.11, un miembro solo lo provoca con un punto de control firmado (P-7). |
| SEC-10 | Alta | Integrado | 9.3 · `D-64` | Desde la v0.11, la identidad no viaja en el saludo TLS: `AUTH` e `IDENTIDAD` dentro del canal. |
| SEC-11 | Alta | Integrado | 9.2, 10 | Clave de administración con presencia; registros de pares firmados. |
| SEC-12 | Alta | Integrado (v0.8) | 9.4 | Regla de efecto integrada; matriz completa de la ficha, fase 4. |
| SEC-13 | Media | Integrado | 7.2, 9.5 · `D-29`, `D-68` | Puntos de control, testigo desde la fase 3 y registro bilateral. Desde la v0.11, si no cuadra no se bloquea: se guarda la prueba y se avisa (`D-68`). |
| SEC-14 | Media | Integrado (v0.8) | 6.7 | Tres contadores, señal de contenido y reversión masiva. Umbrales: ver DUD-36. |
| SEC-15 | Media | Integrado (v0.8) | 6.7, 7.3 | Autorización antes de subir integrada; límites no desactivables, fase 4. |
| SEC-16 | Media | Integrado (v0.8) | 6.7 | Bandeja de aprobaciones con alias local, diff y aprobación ligada a la versión vista. |
| SEC-17 | Media | Integrado | 7.3, 10 | `file_id` lo asigna el anfitrión; idempotencia por autor y hash. |
| SEC-18 | Media | Integrado | 9.2, 9.7 | Alias local; nombres generados validados. |
| SEC-19 | Media | Integrado | 9.7 | Detalle de categorías Unicode de la ficha, fase 1. |
| SEC-20 | Media | Integrado | 9.3 · `D-37` | |
| SEC-21 | Media | Integrado | 9.2 | P-256; afirmación sobre el hardware corregida. |
| SEC-22 | Media | Integrado | 6.1, 9.6 · `D-33` | |
| SEC-23 | Media | Integrado | 6.1 | Ubicación de copias en los miembros; resto de la ficha (carpetas de trabajo por archivo, avisos de nube), fase 3. |
| SEC-24 | Media | Integrado | 7.3, INV-10 | Propuestas rehechas tras cambio de época; contenido rechazado conservado. |
| SEC-25 | Media | Integrado | 9.4 | Sin hashes con solo `ver`. Lápidas fuera de la resincronización completa, fase 3. |
| SEC-26 | Media | Integrado (v0.8) | 5.3 | Traspaso de anfitrión. |
| SEC-27 | Media | Integrado (v0.8) | 5.3 | Espejo y buzón. |
| SEC-28 | Media | Integrado (v0.8) | 5.3 | Nodo 24/7. |
| SEC-29 | Media | Integrado | 9.9 · `D-38` | |
| SEC-30 | Media | Integrado | 9.2, 9.3 | Un conjunto de algoritmos por versión; ID = SHA-256 completo. |
| SEC-31 | Baja | Integrado | 6.1.1 | |
| SEC-32 | Baja | Integrado (v0.8) | 6.3 | La categoría se fija al crear la entrada. |
| SEC-33 | Baja | Integrado | 6.5 | |
| SEC-34 | Baja | Integrado | Fases 1 y 5 | Formato del log preparado en fase 1; purga en fase 5. |
| SEC-35 | Baja | Integrado | 9.4 | Permiso `auditar`. |
| SEC-36 | Baja | Integrado (v0.8) | 5.4 | Prueba de concepto iOS. |
| SEC-37 | Baja | Integrado | Fase 0 | Criterio de coherencia entre documentos. |
| SEC-38 | Baja | Integrado | Fase 0 | Especificación y revisión del protocolo antes de programar. |

## Escalabilidad

| ID | Impacto | Estado | Dónde | Nota |
|---|---|---|---|---|
| ESC-01 | Alto | Integrado | 6.4.1 | Lotes, sin diario para origen disco. |
| ESC-02 | Alto | Integrado | 6.4.1, 9.2, 9.5 | Firma por puntos de control y clave de operación. |
| ESC-03 | Alto | Integrado | 6.4.1 | Fase corta, orden por archivo, prioridades. |
| ESC-04 | Alto | Integrado | 6.1.1 · `D-33` | Paquetes. |
| ESC-05 | Alto | Integrado | 6.5 · `D-34` | Reglas y plantilla. Lápidas de entradas sin contenido: fase 1 según ficha. |
| ESC-06 | Alto | Integrado | 6.8, 10 · `D-40` | |
| ESC-07 | Medio | Integrado | 6.1.1 | Sin `refcount`. |
| ESC-08 | Medio | Integrado | 10 | Tabla `contents`. |
| ESC-09 | Alto | Integrado | 6.5 | Indexación en dos pasos. |
| ESC-10 | Medio | Integrado (v0.8) | 6.5 | Escaneo, arranque y desbordamiento del vigilante. |
| ESC-11 | Medio | Integrado (v0.8) | 6.5 | Archivos que no dejan de cambiar. |
| ESC-12 | Medio | Integrado (v0.8) | 7.2 | Tamaño del catálogo y de la réplica. |
| ESC-13 | Medio | Integrado (v0.8) | 7.2 | Resincronización y WAL. |
| ESC-14 | Medio | Integrado (v0.8) | 7.2 | Empuje con varios miembros. |
| ESC-15 | Medio | Integrado (v0.8) | 6.1, 6.5 | Autoguardado y reglas integrados; resto depende de la política de retención (`D-12`). |
| ESC-16 | Medio | Integrado (v0.8) | 6.12 | Archivos de decenas de GB. |
| ESC-17 | Medio | Integrado (v0.8) | 6.12 | Transferencias. |
| ESC-18 | Bajo | Integrado (v0.8) | 8.2 | Caché. |
| ESC-19 | Bajo | Integrado (v0.8) | 6.6, 9.5 | Crecimiento del log y de `applied_ops`. |
| ESC-20 | Medio | Integrado (v0.8) | 10 | Sistemas de archivos integrados; resto de SQLite, fase 1. |
| ESC-21 | Medio | Integrado (v0.8) | 5.4 | Catálogo perezoso en iPhone. |
| ESC-22 | Medio | Integrado (v0.8) | 5.3 | Nodo de poca potencia. |
| ESC-23 | Bajo | Integrado (v0.8) | 6.3 | Estadísticas de líneas fuera del escritor. |
| ESC-24 | Medio | Integrado | 14, fases | S-04 sustituido por la tabla de límites; S-07 añadido. |

## Dudas

| ID | Tipo | Estado | Dónde | Nota |
|---|---|---|---|---|
| DUD-01 | Contradicción | Integrado | 6.1 · `D-33` | |
| DUD-02 | Contradicción | Integrado | 6.1 | Zona `whole` y campo `storage`. |
| DUD-03 | Contradicción | Integrado | Fase 1 | Criterio con archivo de 40 MB. |
| DUD-04 | Sin definir | Integrado (v0.8) | 6.3 | Cambio de categoría y cruce de umbrales. |
| DUD-05 | Contradicción | Integrado | Fase 1 | |
| DUD-06 | Contradicción | Integrado | 9.2 · `D-31` | |
| DUD-07 | Contradicción | Integrado | 13 (`D-21`) | |
| DUD-08 | Contradicción | Integrado | 7.3 | Estado "retenida". |
| DUD-09 | Sin definir | Integrado (v0.8) | 7.4 | |
| DUD-10 | Sin definir | Integrado | 6.10 | |
| DUD-11 | Sin definir | Integrado (v0.8) | 7.6 | Mensajes que faltan. |
| DUD-12 | Sin definir | Integrado | 6.10 | |
| DUD-13 | Sin definir | Integrado | 7.3 | |
| DUD-14 | Sin definir | Integrado | 7.3 | `base_version_id`. |
| DUD-15 | Sin definir | Integrado | 7.3 | |
| DUD-16 | Sin definir | Integrado | 7.3 | |
| DUD-17 | Sin definir | Integrado (v0.8) | 8.2 | Ubicación integrada; reglas comunes de las cuatro copias, fase 3. |
| DUD-18 | Sin definir | Integrado | 6.1 | `storage = none`. |
| DUD-19 | Contradicción | Integrado | 6.8 | |
| DUD-20 | Sin definir | Integrado | 9.4 | |
| DUD-21 | Contradicción | Integrado | 6.5 | |
| DUD-22 | Invariante | Integrado | 6.5 · `D-41` | |
| DUD-23 | Fase | Integrado (v0.8) | 6.6, backlog | Purga en fase 5; pasada completa en la revisión de coherencia de la fase 0. |
| DUD-24 | Sin definir | Integrado (v0.8) | 6.6 | Purga de `applied_ops` y lápidas. |
| DUD-25 | Sin definir | Integrado (v0.8) | 6.6 | Quitar un espacio lo archiva; borrar el historial es una acción aparte. |
| DUD-26 | Sin definir | Integrado (v0.8) | 6.5 | Raíz movida o disco desconectado. |
| DUD-27 | Sin definir | Integrado | 9.7 | |
| DUD-28 | Sin definir | Integrado (v0.8) | 6.5 | Renombrados sin copia anticipada. |
| DUD-29 | Sin definir | Integrado | 10 | Tabla `disk_state`. |
| DUD-30 | Invariante | Integrado | 6.5 | Nombres no compartibles. |
| DUD-31 | Invariante | Integrado | 4 | INV-04, INV-05, INV-08 e INV-10 reescritos. |
| DUD-32 | Invariante | Integrado | 6.1 | Reserva de espacio libre. |
| DUD-33 | Sin definir | Integrado | 7.3 | |
| DUD-34 | Sin definir | Integrado (v0.8) | 7.2 | Papelera e historial en el miembro, bajo demanda. |
| DUD-35 | Sin definir | Integrado (v0.8) | 6.7 | Junto con SEC-14. |
| DUD-36 | Fase | Integrado (v0.8) | 6.7 · `D-44` | Umbral del freno decidido (D-44: 100, modificable); transporte decidido (D-42). |
| DUD-37 | Invariante | Integrado | 7.2 · `D-39` | |
| DUD-38 | Invariante | Integrado | 6.4 | |
| DUD-39 | Fase | Integrado (v0.8) | backlog | Criterios corregidos; repaso completo en la fase 0. |
| DUD-40 | Contradicción | Integrado | Fase 0 | |
| DUD-41 | Sin definir | Integrado | 9.7 | |

## Lo que queda abierto

| Qué | Cuándo se cierra | Historia |
|---|---|---|
| Valores definitivos: archivo grande, autoguardado, tamaños de bloque, tabla de límites | **Hecho** (set I) | TT-0.05, TT-0.11 |
| Especificación del protocolo | **Hecho** (set H) | TT-0.10 |
| Soporte real del chip de seguridad, CPace y Tauri en iPhone | **Hecho** en Windows y macOS; iPhone en la fase 7 (`D-62`) | TT-0.02, TT-0.06, TT-0.07 |
| Requisitos del nodo 24/7 (5.3) | Antes de la fase 6 | — |
