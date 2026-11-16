# atm-pruebas

Carpeta de trabajo de los tests de Atmosphere. Todos los tests que necesitan archivos en disco los crean aquí (`atmosphere_core::pruebas`), cada uno en su propia subcarpeta, y la borran al terminar.

- **La carpeta está en el repositorio**: quien lo descargue la tiene y sus tests la usan sin configurar nada.
- **Lo que se crea dentro no se sube**: son archivos temporales (la prueba de avalancha llega a crear 100 000). Lo indica el `.gitignore` de esta carpeta.
- Se vacía sola: cada test borra su subcarpeta al terminar, también si falla (`CarpetaDePrueba`), y `.\pruebas` la vacía al empezar y al terminar por si algo se cortó de golpe (Ctrl+C). Si aun así queda algo, se puede borrar.
- Para usar otra carpeta, por ejemplo en otro disco: variable de entorno `ATM_CARPETA_PRUEBAS`, o `.\pruebas -Carpeta <ruta>`.

Necesita espacio libre: la prueba de avalancha ocupa unos 150 MB mientras dura.
