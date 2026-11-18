# atm-pruebas

Carpeta de trabajo de los tests de Atmosphere. Tiene dos partes:

| Carpeta | Qué hay | ¿Se borra? |
|---|---|---|
| `temporales\` | Lo que crean los tests mientras corren, cada uno en su subcarpeta (`atmosphere_core::pruebas::raiz`) | Sí: cada test borra la suya al terminar, también si falla (`CarpetaDePrueba`), y `.\pruebas` la vacía al empezar y al terminar |
| `permanentes\` | Archivos de muestra de varios tipos que los tests **solo leen** (`atmosphere_core::pruebas::permanentes`); ver su LEEME | No. Se generan una vez con `python scripts\datos\generar_permanentes.py` |

- **La carpeta está en el repositorio**, pero lo que hay dentro no se sube (`.gitignore`): los temporales llegan a 100 000 archivos y los permanentes pesan unos 300 MB. Solo se suben los dos LEEME.
- Para que los temporales vayan a otra carpeta, por ejemplo en otro disco: variable de entorno `ATM_CARPETA_PRUEBAS`, o `.\pruebas -Carpeta <ruta>`. Esa carpeta no se vacía sola.
- Para pruebas a mano (por ejemplo, la del enlace duro del set D), usar `temporales\`.

Necesita espacio libre: la prueba de un millón de bloques del set D ocupa unos 4 GB mientras dura.
