---
id: HU-1.16
titulo: Historial de documentos y otros binarios
fase: 1
epica: E1.3 Versiones
tamano: S
estado: hecha
depende_de: [HU-1.14]
vistas: [V-03]
avisos: []
---

# HU-1.16 — Historial de documentos y otros binarios

**Como** dueño de una carpeta compartida, **quiero** ver el historial de un Word, un Excel o un PDF aunque no se puedan comparar línea a línea, **para** poder recuperar versiones de cualquier documento.

## Cómo se comprueba en la app

- [ ] Un `.docx` modificado tres veces muestra tres versiones más.
- [ ] Al comparar dos versiones se muestran tamaño, fecha y huella de cada una, y el aviso de que no hay comparación de contenido.
- [ ] Cualquier versión se puede abrir con su programa en modo solo lectura.

## Referencias

- ARQ 6.3
- Pantallas (INTERFAZ.md): V-03
- Depende de: HU-1.14

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-15, set F: código hecho; **falta comprobarlo en el PC**. Medido con LibreOffice (`core/examples/documentos.rs`): un `.docx` guardado 6 veces no pierde ninguna versión y por bloques apenas ahorra (216 KB frente a 257 KB); el usuario eligió **seguir guardándolos enteros** (`D-79`). Migración 4 de `space.sqlite`: `binary_versions_kept` (10). Al pasar de 10, la más antigua queda «Contenido no conservado» con su huella y una entrada `purgar` (`D-59`); una versión que un programa sobrescribió en el mismo archivo sale como «sobrescrita».
  - **Ventana:** al comparar dos versiones de un documento, la tabla de Tamaño, Fecha, Origen, Equipo y Huella, el aviso «Este tipo de archivo no se puede comparar por dentro…» y «Abrir las dos».
  - Tests: `core/tests/historial.rs` (`d59_documento_con_mas_de_10_versiones`), `core/tests/esquema_space_v4.rs` (3). Integración: `app\tests\fase1_set_f.rs`, pasos 9 a 11.
- 2026-12-15, cierre del set F. En el PC: `.\pruebas -Completas 1a,1a2,1b,1c,1d,1e,1f` (`pruebas-2026-12-15_230808`): 250 de 250, con la batería `fase1_set_f` (12 pasos). El usuario comprobó en la app el historial y la comparación de un `.txt` y de un `.docx` (este, con «Abrir las dos»).
