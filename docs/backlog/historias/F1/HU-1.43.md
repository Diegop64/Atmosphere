---
id: HU-1.43
titulo: Recuperarse de un cierre inesperado
fase: 1
epica: E1.9 Robustez
tamano: L
estado: hecha
depende_de: [HU-1.42]
vistas: [V-13]
avisos: []
---

# HU-1.43 — Recuperarse de un cierre inesperado

**Como** dueño de una carpeta compartida, **quiero** que la app se recupere sola si se cierra o se apaga el equipo a mitad de una operación, **para** no quedarme con una carpeta compartida rota.

## Cómo se comprueba en la app

- [ ] Mato el proceso mientras restaura, borra y añade archivos: al reabrir, "Comprobar carpeta" da correcto.
- [ ] Una prueba automática que mata el proceso en cada paso de cada operación nunca deja la carpeta compartida incoherente.
- [ ] Ningún archivo queda a medias ni desaparece.
- [ ] Matar el proceso entre los dos renombrados de una sustitución (`D-69`) nunca deja la ruta vacía al arrancar: el diario de intenciones termina o deshace la sustitución antes del escaneo inicial.
- [ ] Al arrancar se borran los temporales `*.atm-sust-*.tmp` que hayan quedado en la carpeta compartida, y los paquetes sin sellar salvo el último se sellan (TT-0.03, TT-0.05).

## Referencias

- Set I: D-69 · TT-0.03, TT-0.05 · ARQ 6.1.1, 6.4
- ARQ 6.4 · H-15
- Pantallas (INTERFAZ.md): V-13
- Depende de: HU-1.42

## Notas de desarrollo

- 2026-11-28, set I: D-69 y los hallazgos de arranque de TT-0.03 y TT-0.05.
- 2026-12-22, set L (`D-86`): puntos de muerte (`core::fallos`) en cada paso de cada operación: lotes del almacén, paquete nuevo, alta, reglas, restaurar (los dos renombrados de `D-69`, antes y después), carpeta nueva y deshacerla, mover, enviar a la papelera y devolver de ella. Al arrancar, tras el diario de intenciones, la primera lectura completa borra los temporales de la app que sobran (`core::temporales`: de otro proceso y sin intención abierta) y lo dice en Tareas; el apartado de una restauración ya no lo mira la vigilancia.
  - Encontrado con la batería: lo que vuelve al quitar una regla, cortado entre lotes, dejaba entradas con una revisión por delante de la del espacio. Ahora lleva la intención `incorporar` y se cierra al abrir (`D-86`).
  - Código: `core::temporales`, `Escritor::recuperar_incorporar`, `platform::carpetas::Recorrido::temporales_app`, `app::nucleo::vigilancia` (`lectura_completa` con limpieza, `InfoArranque::temporales_borrados`).
  - Pruebas: `core/tests/coherencia.rs` (`hu143_…`), `core::temporales` (nombres) y la batería `fase1_set_l` (pasos 6, 8 y 9: un hijo que muere en cada punto y 25 muertes a ciegas).
