---
id: HU-1.07
titulo: Análisis al compartir: inventario y avisos
fase: 1
epica: E1.2 Crear y explorar una carpeta compartida
tamano: M
estado: hecha
depende_de: [HU-1.04]
vistas: [V-06]
avisos: []
---

# HU-1.07 — Análisis al compartir: inventario y avisos

**Como** usuario de la app, **quiero** que antes de crear la carpeta compartida la app me enseñe qué hay en la carpeta y qué convendría no compartir, **para** no compartir por accidente algo privado.

## Cómo se comprueba en la app

- [x] El análisis muestra número de archivos, tamaño total y tipos más frecuentes. — Batería, paso 3: 3.360 archivos, 326 carpetas y 74.767 bytes, iguales a lo escrito; las tres extensiones más frecuentes.
- [x] Una carpeta con `.ssh`, un `.env` y un `.pem` muestra los tres como archivos sensibles y ofrece excluirlos. — Batería, paso 4, cada uno con su regla «Ignorar»; paso 7, creada con ellas.
- [x] Un enlace que apunta fuera de la carpeta y un nombre no válido en otros sistemas aparecen en su apartado. — Batería, paso 4: una unión de Windows hacia fuera y un nombre de 264 bytes.
- [x] Una carpeta dentro de OneDrive muestra el aviso de ubicación. — Batería, paso 6 («OneDrive - Pruebas\Notas»).
- [x] Se puede continuar sin aceptar ninguna sugerencia. — Las casillas desmarcadas no crean reglas; revisado en la ventana con un núcleo simulado.

## Referencias

- ARQ 6.11 · D-26
- Pantallas (INTERFAZ.md): V-06
- Depende de: HU-1.04

## Notas de desarrollo

- 2026-12-13, set D: código hecho; **falta comprobarlo en el PC** (`.\pruebas -Completas 1a,1a2,1b,1c,1d` y las casillas en la ventana).
  - **Análisis** (V-06.b, paso 2 del asistente): al elegir la carpeta, la app la recorre entera en segundo plano sin guardar nada (`app::nucleo::analisis`, `core::reglas::Analizador`) y enseña cada línea según avanza: inventario (archivos, carpetas, tamaño, las tres extensiones más frecuentes y los de más de 50 MB), archivos sensibles con su casilla «Ignorar» marcada, proyecto de código con la plantilla (HU-1.09), enlaces con adónde apuntan y si salen de la carpeta, archivos solo en la nube, temporales, nombres que darán problemas, ubicación (OneDrive, Dropbox, iCloud) y antivirus (HU-1.08). «Siguiente» se habilita al terminar el recorrido.
  - Lo que se desmarca no crea regla: se puede seguir sin aceptar nada. Los nombres problemáticos **solo se muestran**, con el motivo y un nombre propuesto; corregirlos llega con HU-1.24 (set J). Decisiones en `D-77`.
  - El recorrido ya no toma por enlaces los archivos descargados de OneDrive y otros servicios (etiqueta de reanclaje de la nube): se leen como archivos normales (`D-77`).
  - Tests: `core/src/reglas.rs` (patrones, sensibles, nombres, analizador). Integración (`D-74`): `app\tests\fase1_set_d.rs`, pasos 2 a 4 y 6 (inventario contra lo escrito, `.ssh`, `.env`, `.pem`, unión que apunta fuera, nombre de más de 255 bytes, carpeta dentro de «OneDrive - Pruebas», cancelar).
- 2026-12-14, cierre del set D. En el PC: `.\pruebas -Completas 1a,1a2,1b,1c,1d` (informe `pruebas-2026-12-14_094908`): 226 de 226, la batería `fase1_set_d` con los 16 pasos y ninguno saltado (inventario, sensibles, unión hacia fuera, nombre de 264 bytes y OneDrive). El usuario no pudo revisar la ventana a fondo y pasó al set E. Después del informe se cambió la lista del explorador para desplegar carpetas con la flecha (solo interfaz).
