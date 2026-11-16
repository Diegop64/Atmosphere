---
id: HU-4.15
titulo: El anfitrión resiste a un equipo malicioso
fase: 4
epica: E4.3 Protecciones
tamano: L
estado: pendiente
depende_de: [HU-4.06]
vistas: [V-05]
avisos: []
---

# HU-4.15 — El anfitrión resiste a un equipo malicioso

**Como** dueño de una carpeta compartida, **quiero** que un equipo emparejado que se comporta mal no pueda dañar mi carpeta compartida, **para** que la seguridad no dependa de la app del otro.

## Cómo se comprueba en la app

- [ ] Un cliente de prueba que envía rutas con `..`, absolutas, nombres reservados o enlaces no consigue escribir fuera de la carpeta compartida.
- [ ] Una propuesta firmada para otra carpeta compartida u otro equipo, o repetida, se rechaza.
- [ ] Una propuesta aplicada sobre un archivo recién editado en el disco del anfitrión no destruye esa edición.
- [ ] Miles de secuencias aleatorias con varios equipos, cortes y reinicios terminan sin contenido perdido.
- [ ] Cada rechazo queda en la actividad.

## Referencias

- ARQ 6.4, 7.3, 9.7 · D-29 · INV-04, INV-05, INV-07 · SEC-06, SEC-07, DUD-38
- Pantallas (INTERFAZ.md): V-05
- Depende de: HU-4.06

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
