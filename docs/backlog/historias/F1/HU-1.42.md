---
id: HU-1.42
titulo: Comprobar la coherencia de una carpeta compartida
fase: 1
epica: E1.9 Robustez
tamano: M
estado: hecha
depende_de: [HU-1.17, HU-1.26]
vistas: [V-13]
avisos: [A-39]
---

# HU-1.42 — Comprobar la coherencia de una carpeta compartida

**Como** dueño de una carpeta compartida, **quiero** un botón que compare lo que la app cree con lo que hay de verdad en el disco, **para** confirmar que todo está en orden, y usarlo como prueba en las demás historias.

## Cómo se comprueba en la app

- [ ] "Comprobar carpeta" termina con "correcto" cuando la lista, el disco y el historial coinciden.
- [ ] Tras dañar a mano un paquete del historial, señala qué versiones están afectadas y solo esas.
- [ ] Tras 10 000 operaciones aleatorias automatizadas, la comprobación da correcto.

## Referencias

- ARQ 6.1.1 · INV-09
- Pantallas (INTERFAZ.md): V-13
- Avisos (INTERFAZ.md, sección 6): A-39
- Depende de: HU-1.17, HU-1.26

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-22, set L (`D-86`): «Comprobar carpeta» en Ajustes de la carpeta › General y «Comprobar todas» en Ajustes y estado › Estado. Compara la lista con el disco leyendo cada archivo entero (huella), reconstruye cada contenido del historial y mira la lista por dentro; antes espera a la vigilancia y lo que no coincide lo vuelve a mirar (hasta 3 veces). Un bloque dañado señala solo las versiones que lo usan: «Dañada» en su historial (no se abre ni se restaura) y A-39. «Arreglar»: lo que hay en el disco manda. Solo con el botón (sin comprobación periódica).
  - Código: `core::coherencia` (`comprobar`, `volver_a_mirar`), `Cola::olvidar_disco`, `app::nucleo::coherencia` (hilo `atm-coherencia`, resultado en `device.sqlite`), A-39 en `Nucleo::avisos` y la sección «Comprobar la carpeta» de `app/ui/main.js`.
  - Pruebas: `core/tests/coherencia.rs` (correcta, diferencias y «Arreglar», bloque dañado, cancelar) y la batería `fase1_set_l` (pasos 3, 4, 5 y 7: 10 000 operaciones aleatorias).
