---
id: HU-1.41
titulo: Disco desconectado o carpeta movida
fase: 1
epica: E1.8 Actividad y protecciones
tamano: M
estado: hecha
depende_de: [HU-1.21]
vistas: [V-01]
avisos: [A-17]
---

# HU-1.41 — Disco desconectado o carpeta movida

**Como** dueño de una carpeta compartida, **quiero** que al desconectar el disco de una carpeta compartida la app no crea que lo he borrado todo, **para** no perder el historial por un cable suelto.

## Cómo se comprueba en la app

- [ ] Al desconectar el disco, la carpeta compartida aparece como "no disponible" y no se registra ningún borrado.
- [ ] Al volver a conectarlo, aunque con otra letra de unidad, la carpeta compartida vuelve solo.
- [ ] Si muevo la carpeta dentro del mismo disco, la app la encuentra y ofrece actualizar la ruta.
- [ ] Los cambios hechos mientras estaba desconectado se recogen al volver.

## Referencias

- ARQ 6.5 · DUD-26
- Pantallas (INTERFAZ.md): V-01
- Avisos (INTERFAZ.md, sección 6): A-17
- Depende de: HU-1.21

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-25, set P (`D-90`): la carpeta se reconoce por volumen e identificador y se comprueba antes de anotar cada grupo de cambios; antes, cambiarla de nombre con la app abierta podía anotar borrados. Al expulsar el disco en Windows, Atmosphere lo suelta solo; en macOS, pendiente. Código: `platform/src/discos.rs`, `app/src/nucleo/discos.rs`.
- 2026-12-27: en el PC, la app se quedaba esperando si la carpeta se movía y nadie la tocaba (`Vigilante::parar`); y al quitarla y ponerla muy deprisa podía anotar un borrado falso (se vuelve a mirar antes de anotarlo, `reconciliar::aplicar`). Los dos, arreglados y con prueba.
- 2026-12-29: si la carpeta volvía a su sitio mientras se la buscaba por todo su disco (en Linux puede tardar muchos segundos), se decía «No se encuentra» con lo visto antes, hasta la pasada siguiente; no se anotaba ningún borrado. Ahora se vuelve a mirar al acabar de buscar. Salió una vez en el paso 10 de la batería P en Linux. Código: `app/src/nucleo/discos.rs` (`situar`).
