---
id: HU-1.23
titulo: Renombrar, mover y crear carpetas desde la app
fase: 1
epica: E1.4 Organizar
tamano: M
estado: en_revision
depende_de: [HU-1.22]
vistas: [V-01]
avisos: []
---

# HU-1.23 — Renombrar, mover y crear carpetas desde la app

**Como** dueño de una carpeta compartida, **quiero** organizar la carpeta compartida desde la propia app, **para** no tener que salir al Explorador.

## Cómo se comprueba en la app

- [ ] Puedo crear una carpeta, renombrar un elemento y moverlo arrastrando o con cortar y pegar.
- [ ] El cambio aparece también en el Explorador de Windows.
- [ ] Un nombre ya usado en la carpeta, aunque solo difiera en mayúsculas, se rechaza con un mensaje claro.
- [ ] El historial del elemento se conserva.

## Referencias

- ARQ 6.10, 9.7 · INV-11
- Pantallas (INTERFAZ.md): V-01
- Depende de: HU-1.22

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-18, set J (`D-84`): «Nueva carpeta» (`Ctrl+Mayús+N`, se crea con un nombre libre y se abre para escribir el suyo), «Renombrar» (`F2`, en la fila), «Mover a…» (`Ctrl+Mayús+M`), arrastrar (a una carpeta de la lista, a un tramo de la ruta o a la carpeta compartida en la barra lateral) y cortar y pegar (`Ctrl+X`, `Ctrl+V`). «Deshacer» (`Ctrl+Z` y la notificación «Renombrado · Deshacer») deshace la última acción de organizar de la sesión con un cambio nuevo.
  - Primero el disco y después la lista; la vigilancia no repite nada. En el disco: `platform::organizar` (Windows: manejadores sin seguir puntos de reanálisis y `SetFileInformationByHandle` con `RootDirectory`; macOS y Linux: `openat` con `O_NOFOLLOW` y renombrado que nunca sustituye).
  - Antes se comprueba (`Lector::comprobar_destino`): nombre válido, ninguno con la misma clave de P-14 («Ya hay un elemento llamado "x" aquí»), rutas de hasta 200 contando lo de dentro, una carpeta no va dentro de sí misma. Mover varios es todo o nada.
  - Código: `app/src/nucleo/organizar.rs`, comandos `comprobar_nombre`, `nueva_carpeta`, `renombrar`, `mover` y `deshacer`; ventana en `app/ui/main.js` (sección «Organizar»).
  - Pruebas: `platform::organizar` (no sustituye, no sigue enlaces) y la batería `fase1_set_j` (pasos 8 a 10).
