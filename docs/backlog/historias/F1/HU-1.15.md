---
id: HU-1.15
titulo: Ver las diferencias entre dos versiones de texto
fase: 1
epica: E1.3 Versiones
tamano: M
estado: hecha
depende_de: [HU-1.14]
vistas: [V-03]
avisos: []
---

# HU-1.15 — Ver las diferencias entre dos versiones de texto

**Como** dueño de una carpeta compartida, **quiero** comparar dos versiones de un archivo de texto lado a lado, **para** ver exactamente qué cambió.

## Cómo se comprueba en la app

- [ ] Al elegir dos versiones se muestran lado a lado con las líneas añadidas, quitadas y modificadas marcadas.
- [ ] Funciona con UTF-8, UTF-16 y finales de línea mezclados sin marcar todo el archivo como distinto.
- [ ] Un archivo de texto de más de 5 MB se trata como binario y así se indica.

## Referencias

- ARQ 6.3 · D-24
- Pantallas (INTERFAZ.md): V-03
- Depende de: HU-1.14

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-15, set F: código hecho; **falta comprobarlo en el PC**. Comparación con la librería `similar` (`D-79`) en `core::diferencias`: UTF-8 con y sin marca, UTF-16 LE/BE con marca, finales CRLF/LF/CR/mezclados (no cuentan como cambio; si solo cambian ellos, «Solo cambian los finales de línea (CRLF → LF).»), la parte cambiada de cada línea por caracteres y 2 s como mucho para emparejar líneas. Por encima de 5 MB (`space.text_threshold`) o con una codificación que no se reconoce: tabla de datos y «No se puede comparar línea a línea…».
  - **Ventana (V-03.b):** selectores de izquierda y derecha, «Cambio i de n» con `F7` / `Mayús+F7`, «Solo cambios» (3 líneas de contexto y bloques plegados que se despliegan) o «Todo el archivo», los dos lados en una cuadrícula (se desplazan juntos), signos `−` `+` `~`, la parte cambiada subrayada y el pie de codificación.
  - Tests: `core/src/diferencias.rs` (6). Integración: `app\tests\fase1_set_f.rs`, pasos 5 a 8 (filas exactas, UTF-16 LE con CRLF, finales mezclados, texto de más de 5 MB).
- 2026-12-15, cierre del set F. En el PC: `.\pruebas -Completas 1a,1a2,1b,1c,1d,1e,1f` (`pruebas-2026-12-15_230808`): 250 de 250, con la batería `fase1_set_f` (12 pasos). El usuario comprobó en la app el historial y la comparación de un `.txt` y de un `.docx` (este, con «Abrir las dos»).
