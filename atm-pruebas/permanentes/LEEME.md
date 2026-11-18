# Archivos de muestra permanentes

Archivos de varios tipos y formatos reales que los tests **solo leen** (por ejemplo, la
medición del almacén del set D, `tt005_medir_carpeta_real`). No se borran entre
ejecuciones ni se suben al repositorio (salvo este LEEME).

Se generan con `python scripts\datos\generar_permanentes.py` (unos 300 MB). Se pueden
añadir archivos propios (documentos de Office de verdad, PDF, PSD…): mejoran las medidas.
**No guardar aquí nada que no se pueda perder.**

| Carpeta | Contenido | Categoría en Atmosphere |
|---|---|---|
| `codigo\` | Código real: librerías Rust de cargo, biblioteca estándar de Python, el propio proyecto | Texto |
| `textos\` | Documentación del proyecto, un registro de actividad, notas | Texto |
| `datos\` | CSV, JSON y XML | Texto |
| `documentos\` | .docx, .xlsx, .pptx (algunos con imágenes) | Documento |
| `pdf\` | PDF con texto comprimido y con imágenes | Documento |
| `diseno\` | PSD sin comprimir y una base SQLite | Documento (binarios que sí deduplican) |
| `fotos\` | JPG, PNG y un .zip | Asset (no se versiona) |
| `grandes\` | Un archivo de 70 MB | Por encima del umbral de archivo grande |
