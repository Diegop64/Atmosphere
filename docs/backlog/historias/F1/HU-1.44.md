---
id: HU-1.44
titulo: Aguantar una avalancha de cambios
fase: 1
epica: E1.9 Robustez
tamano: L
estado: hecha
depende_de: [HU-1.42, TT-0.11]
vistas: [V-01, V-12]
avisos: []
---

# HU-1.44 — Aguantar una avalancha de cambios

**Como** dueño de una carpeta compartida, **quiero** que descomprimir miles de archivos en una carpeta compartida no bloquee la app, **para** poder trabajar con normalidad con carpetas grandes.

## Cómo se comprueba en la app

- [ ] Descomprimo 50 000 archivos (1 GB) en una carpeta compartida: el explorador los muestra todos en menos de 3 minutos tras terminar.
- [ ] Mientras tanto, navegar y abrir el historial de otro archivo responde en menos de 1 segundo.
- [ ] Al terminar, "Comprobar carpeta" da correcto y no falta ningún archivo.
- [ ] La tormenta de TT-0.11 (`platform/tests/fase0_set_i.rs`) se repite con el reconciliador real: 50 000 archivos (1 GB) dejan el catálogo al día en menos de 3 minutos y la interfaz responde en menos de 1 s (p95) y sin pausas de varios segundos.

## Referencias

- Set I: TT-0.11
- ARQ 6.4.1 · S-07 · ESC-01, ESC-03
- Pantallas (INTERFAZ.md): V-01, V-12
- Depende de: HU-1.42, TT-0.11

## Notas de desarrollo

- 2026-11-28, set I: Datos de partida de TT-0.11 en el PC: catálogo al día 29 s (105 s con copia anticipada), interfaz p95 3,8-5,2 ms con pausas aisladas de hasta 4,6 s.
- 2026-12-27, set Q (`D-92`): un grupo de cambios, una transacción; índices por nombre y de lo que falta por preparar (migración 9); la ventana no repite las cuentas si no ha cambiado nada; avance en Tareas y en la carpeta. Código: `core/src/cola.rs` (`lote_en`, `Cola::marca`), `app/src/nucleo/espacios.rs` (`cifras`), `app/src/nucleo/vigilancia.rs` (tanda).
- 2026-12-28, set Q (`D-94`): en el PC, la batería Q falló dos veces durante la copia (renombrar, p95 de 3,6 y 3,0 s; pausas de hasta 5 s): todo esperaba a que el disco confirmara. Ahora lo de la ventana va delante, el escritor no fuerza los paquetes ni vuelca el diario, y lo nuevo y lo renombrado no esperan al disco. La batería, además, ahora falla con una pausa de 2 s o más (antes solo la enseñaba). Código: `core/src/cola/preparados.rs`, `core/src/cola/volcado.rs`, `core/tests/corte_de_luz.rs`. En el PC, después, renombrar 0,11 s (p95) y una pausa de 2,04 s en «carpetas compartidas»: ya no se espera a contar toda la lista. Falta repetirla allí.
- 2026-12-28, tarde: al repetirla en el PC, con 102 000 cambios seguidos la ventana se quedó parada de 25 a 37 s. La causa era el volcado del diario hecho de una vez, puesto por la mañana (39,5 s, con la base cerrada a todos). Ahora la base se fuerza por partes. Para verlo, `core::esperas` (solo en las pruebas) dice a qué se espera, y la batería mide a la vez el disco sin la app. El paso 6 fallaba por la prueba: con el diario USN, los 6 000 archivos entran de una vez y las muertes siguientes no tenían nada que recoger; ahora se copian más. Falta repetirla en el PC.
- 2026-12-29, set Q (`D-94`): en el PC (`pruebas-2026-12-29_093931`) la copia de 50 000 archivos ya cumple (renombrar, 0,07 s de p95 y 0,53 s de máximo); con 102 000 cambios seguidos quedaban pausas de unos 3 s, porque cada grupo de hasta 500 versiones se confirmaba de una vez. Ahora van de 100 en 100. Al buscarlo salió otro fallo: si anotar un renombrado tardaba más de 2 s, la vigilancia podía dar por borrado el archivo (en el disco seguía bien). Código: `core/src/reconciliar.rs` (`partir`), `core/src/cola.rs` (`Cola::organizando`), `core/tests/freno.rs`. Ninguna prueba ni límite se ha aflojado.
- 2026-12-29, noche, set Q (`D-94`): los grupos de 100 no bastaron con 102 000 cambios seguidos (`pruebas-2026-12-29_122113`: renombrar, 1,89 s de p95 y 2,91 s de máximo) y otras seis formas de guardar el diario tampoco: es el disco. El usuario acepta esas pausas de unos 3-4 s. En la batería, el paso 4 sigue exigiendo que lista y disco coincidan y enseña los tiempos, pero solo falla con una pausa de 10 s o más (antes 2 s, y 1 s de p95; no lo pedía esta historia). Los límites de la copia de 50 000 archivos no cambian.
