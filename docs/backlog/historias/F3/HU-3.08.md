---
id: HU-3.08
titulo: Ver y controlar las transferencias
fase: 3
epica: E3.2 Descargar
tamano: M
estado: pendiente
depende_de: [HU-3.07]
vistas: [V-12]
avisos: []
---

# HU-3.08 — Ver y controlar las transferencias

**Como** usuario de una carpeta compartida de otro equipo, **quiero** ver qué se está descargando, cuánto falta, y poder pausar, **para** no quedarme esperando a ciegas.

## Cómo se comprueba en la app

- [ ] Transferencias muestra cada descarga con progreso, velocidad y tiempo restante.
- [ ] Puedo pausar, reanudar y cancelar.
- [ ] Si se corta la red a mitad de un archivo de 5 GB, al volver continúa repitiendo como mucho 4 MB.
- [ ] Un archivo de 1 GB se descarga al menos al 80 % de la velocidad de la red.

## Referencias

- ARQ 6.12 · ESC-17
- Pantallas (INTERFAZ.md): V-12
- Depende de: HU-3.07

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
