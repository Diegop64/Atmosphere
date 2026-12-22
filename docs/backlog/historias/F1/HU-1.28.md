---
id: HU-1.28
titulo: Borrar y restaurar una carpeta entera
fase: 1
epica: E1.5 Borrar y recuperar
tamano: M
estado: hecha
depende_de: [HU-1.26]
vistas: [V-04]
avisos: []
---

# HU-1.28 — Borrar y restaurar una carpeta entera

**Como** dueño de una carpeta compartida, **quiero** borrar una carpeta con todo su contenido y poder recuperarla completa, **para** tratar una carpeta como una unidad.

## Cómo se comprueba en la app

- [ ] Borro una carpeta con 500 archivos: en la Papelera aparece una sola entrada, la carpeta.
- [ ] La restauro: vuelven la carpeta y sus 500 archivos, cada uno con su historial.
- [ ] Restauro un solo archivo de una carpeta borrada: se recrean solo las carpetas necesarias para llegar a él.

## Referencias

- ARQ 6.10 · DUD-12
- Pantallas (INTERFAZ.md): V-04
- Depende de: HU-1.26

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-19, set K (`D-85`): borrar una carpeta marca solo la carpeta; en la papelera es una fila «(n elementos)» que se despliega. Restaurarla devuelve lo de dentro, cada archivo con su historial; lo que no tiene contenido (fotos borradas fuera) se queda en la papelera y se avisa. Un archivo suelto vuelve con solo las carpetas necesarias (nuevas, o las que ya haya con ese nombre). Todo se escribe en un temporal oculto junto a su sitio y se coloca con un solo renombrado; si la app se cierra, al abrir se termina.
  - Código: `core::papelera::{preparar, colocar, contenido}`, `core::cola::papelera::restaurar_de_papelera` y `recuperar_papelera`.
  - Pruebas: `core/tests/papelera.rs` (`hu128_…`, `una_restauracion_cortada_…`) y la batería `fase1_set_k` (pasos 10 a 12 y 15). En el contenedor, 500 archivos a la papelera en 0,01 s y 499 restaurados en 0,1 s.
