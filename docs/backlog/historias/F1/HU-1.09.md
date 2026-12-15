---
id: HU-1.09
titulo: Reglas de la carpeta compartida y plantilla para carpetas de código
fase: 1
epica: E1.2 Crear y explorar una carpeta compartida
tamano: M
estado: hecha
depende_de: [HU-1.06]
vistas: [V-06, V-07]
avisos: []
---

# HU-1.09 — Reglas de la carpeta compartida y plantilla para carpetas de código

**Como** dueño de una carpeta compartida, **quiero** decidir qué carpetas se versionan, cuáles no guardan historial y cuáles se excluyen, **para** que la carpeta compartida no se llene de archivos que no interesan.

## Cómo se comprueba en la app

- [x] Al crear una carpeta compartida con `package.json` y `node_modules`, se ofrece la plantilla de código. — Batería, paso 4.
- [x] Aceptada la plantilla, `node_modules` no aparece en la carpeta compartida y `.git` aparece como "sin historial". — Batería, pasos 8 y 9.
- [x] En Ajustes de la carpeta se añade, edita y borra una regla, y el cambio se ve en el explorador. — Batería, pasos 10 a 14, por la misma capa que la ventana.
- [x] Un archivo en una carpeta "sin historial" no acumula versiones al modificarlo. — Comprobado en el set E (batería `fase1_set_e`, paso 7): cada cambio guarda su huella, pero ningún contenido.
- [x] Al añadir una regla "excluir" sobre una carpeta que ya estaba en la lista, una vista previa indica cuántos elementos dejarán de compartirse; al aceptar, salen de la lista sin pasar por la papelera. — Batería, pasos 10 y 14.
- [x] Al quitar esa regla, los elementos vuelven con el historial que tenían. — Batería, pasos 11 y 12.
- [x] "Mostrar elementos ignorados" los enseña atenuados. — Batería, paso 8; revisado en la ventana con un núcleo simulado.

## Referencias

- ARQ 6.5 · D-34, D-54 · ESC-05
- Pantallas (INTERFAZ.md): V-06, V-07
- Depende de: HU-1.06

## Notas de desarrollo

- 2026-12-13, set D: código hecho; **falta comprobarlo en el PC**.
  - **Reglas** (`core::reglas`; tabla `rules`): patrones como los de `.gitignore`, sin distinguir mayúsculas; manda la primera que casa con el elemento o con una carpeta que lo contiene. Lo ignorado lleva `entries.excluded = 1` (migración 3 de `space.sqlite`, MODELO-DATOS 3.6 y regla 12 de 3.3).
  - **Al crear:** la plantilla de código (ARQ 6.5) y los sensibles aceptados se guardan como reglas; lo ignorado entra solo como su carpeta o archivo más alto, sin leer su contenido. «Sin historial» guarda la huella sin el contenido (`storage = none`).
  - **Ajustes de la carpeta** (V-07.b, menú Carpeta): tabla de reglas con «Afecta a», Añadir, Editar, Quitar y Aplicar plantilla de código, con vista previa de lo que saldría, volvería o cambiaría de historial y los cinco primeros. Guardar (`Cola::cambiar_reglas`, `D-54`): lo que pasa a ignorarse sale de la lista con su historial, sin papelera, en una revisión con una entrada «retirar» por cada elemento más alto; al quitar la regla vuelve («restaurar»), y lo ignorado al crear se lee entonces y se prepara su historial (`Cola::incorporar`). Mientras se lee la carpeta no se pueden cambiar.
  - **Ver › Mostrar elementos ignorados:** filas atenuadas con «Ignorado (regla …)». Los archivos sin historial dicen «Sin historial» y no muestran versiones.
  - Pendiente: «no acumula versiones al modificarlo» se comprueba cuando la app detecte los cambios en disco (set E). «Analizar de nuevo» (V-07-E05) no está en este set.
  - Tests: `core/tests/reglas.rs`, `core/tests/esquema_space_v3.rs` y los de `core::reglas`. Integración (`D-74`): `app\tests\fase1_set_d.rs`, pasos 7 a 16 (crear con la plantilla, explorador con y sin ignorados, `.git` sin historial, añadir y quitar `*.log` sobre lo que ya estaba, quitar `node_modules/` y leerlo, editar `dist/`, volver a ignorar, patrones no válidos y reinicio).
- 2026-12-14, cierre del set D. En el PC: `.\pruebas -Completas 1a,1a2,1b,1c,1d` (informe `pruebas-2026-12-14_094908`): 226 de 226, la batería `fase1_set_d` con los 16 pasos y ninguno saltado (plantilla, reglas sobre lo existente y reinicio). El usuario no pudo revisar la ventana a fondo y pasó al set E. Después del informe se cambió la lista del explorador para desplegar carpetas con la flecha (solo interfaz). La casilla de «sin historial» al modificar queda para el set E.
- 2026-12-15: la casilla de «sin historial» al modificar, comprobada con el set E (`pruebas-2026-12-14_213956`).
