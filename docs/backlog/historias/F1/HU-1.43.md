---
id: HU-1.43
titulo: Recuperarse de un cierre inesperado
fase: 1
epica: E1.9 Robustez
tamano: L
estado: pendiente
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

## Referencias

- ARQ 6.4 · H-15
- Pantallas (INTERFAZ.md): V-13
- Depende de: HU-1.42

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
