---
id: HU-1.18
titulo: El historial ocupa solo lo que cambia
fase: 1
epica: E1.3 Versiones
tamano: M
estado: hecha
depende_de: [HU-1.10, HU-1.12]
vistas: [V-02]
avisos: []
---

# HU-1.18 — El historial ocupa solo lo que cambia

**Como** dueño de una carpeta compartida, **quiero** que guardar muchas versiones de un archivo que cambia poco no multiplique la carpeta compartida, **para** poder conservar todo el historial.

## Cómo se comprueba en la app

- [ ] Un archivo de texto de 40 MB con 19 versiones adicionales de pocas líneas hace crecer el tamaño del historial menos de 5 MB.
- [ ] Dos copias del mismo archivo en carpetas distintas no duplican el tamaño del historial.
- [ ] El tamaño del historial del panel de detalles coincide con lo que ocupa `.atmosphere` en disco, con un margen del 5 %.

## Referencias

- ARQ 6.1.1 · D-24, D-33
- Pantallas (INTERFAZ.md): V-02
- Depende de: HU-1.10, HU-1.12

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-15, set G: comprobado con la batería (`app\tests\fase1_set_g.rs`, pasos 9 y 10): un texto de 40 MB con 19 versiones de pocas líneas, una segunda copia de un archivo y el historial del panel comparado con los paquetes y los archivos enteros de `.atmosphere` que no comparten nombre (±5 %). Corregido: un documento restaurado (una copia) cuenta en lo que ocupa el historial, y en el de un archivo cada contenido entero cuenta una vez. Los documentos siguen enteros (`D-79`): sin Word en el PC no se ha vuelto a medir.
- 2026-12-16, cierre del set G. En el PC: `.\pruebas -Completas 1a,1a2,1b,1c,1d,1e,1f,1g` (`pruebas-2026-12-16_105907`: 268 de 269; falló el paso 6 de la batería G por cómo estaba hecha la prueba, ver `D-80`) y `.\pruebas -Completas 1g` (`pruebas-2026-12-16_114341`): 261 de 261, la batería `fase1_set_g` con los 11 pasos y ninguno saltado (archivo abierto sin dejar borrarlo, restauración pendiente tras cerrar y abrir la app, «Cambia sin parar» a los 300 s, 19 versiones de 40 MB en 0,25 MB). Las casillas en la app, sin revisar a mano por el usuario.
