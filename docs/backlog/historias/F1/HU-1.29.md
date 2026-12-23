---
id: HU-1.29
titulo: Añadir archivos a la carpeta compartida desde la app
fase: 1
epica: E1.6 Fotos y archivos pesados
tamano: S
estado: hecha
depende_de: [HU-1.06]
vistas: [V-01]
avisos: [A-01, A-12]
---

# HU-1.29 — Añadir archivos a la carpeta compartida desde la app

**Como** dueño de una carpeta compartida, **quiero** añadir archivos con un botón o arrastrándolos a la ventana, **para** no tener que copiarlos a mano.

## Cómo se comprueba en la app

- [ ] Puedo añadir uno o varios archivos con el botón Añadir y arrastrándolos desde el Explorador.
- [ ] Aparecen en la carpeta que estoy viendo, y también en el disco.
- [ ] Al añadir más de 1 GB se muestra el aviso con el tamaño y el espacio libre.

## Referencias

- ARQ 6.12 · D-43
- Pantallas (INTERFAZ.md): V-01
- Avisos (INTERFAZ.md, sección 6): A-01, A-12
- Depende de: HU-1.06

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-23, set M (`D-87`): «Añadir ▾» (archivos o carpetas, `Ctrl+U`) y soltar desde el Explorador, sobre la carpeta abierta o sobre una de la lista. Se copia a un temporal comprobando la huella y se coloca sin sustituir; una carpeta nueva se monta entera y aparece de una vez. A-01 con más de 1 GB o más de 10 s; A-12 con los nombres que cambian, que se pueden escribir. «Cancelar» a mitad deja lo ya terminado y nada a medias.
  - Código: `core::anadir` (`recoger`, `analizar`, `resolver`, `copiar`), `app::nucleo::anadir` (hilo `atm-anadir`), comandos `anadir_…` y `al_arrastrar` en `app/src/lib.rs`, y «Añadir archivos y carpetas» en `app/ui/main.js`.
  - Pruebas: `core/tests/anadir.rs` (`hu129_…`) y la batería `fase1_set_m` (pasos 3 a 6, 11 y 13).
