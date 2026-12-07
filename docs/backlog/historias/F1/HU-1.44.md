---
id: HU-1.44
titulo: Aguantar una avalancha de cambios
fase: 1
epica: E1.9 Robustez
tamano: L
estado: pendiente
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
