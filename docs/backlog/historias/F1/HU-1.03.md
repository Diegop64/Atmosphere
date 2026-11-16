---
id: HU-1.03
titulo: Ver el estado de la app y del equipo
fase: 1
epica: E1.1 Esqueleto de la app
tamano: S
estado: pendiente
depende_de: [HU-1.02]
vistas: [V-13]
avisos: [A-10]
---

# HU-1.03 — Ver el estado de la app y del equipo

**Como** usuario de la app, **quiero** una pantalla con la versión de la app, el equipo y los avisos de seguridad, **para** saber de un vistazo si algo necesita mi atención.

## Cómo se comprueba en la app

- [ ] Ajustes muestra la versión de la app y del esquema de datos.
- [ ] Si el disco del sistema o el de una carpeta compartida no está cifrado (BitLocker), aparece una franja de aviso visible que explica cómo activarlo.
- [ ] Con los discos cifrados, el aviso no aparece.
- [ ] El aviso se puede posponer, pero vuelve a aparecer al reiniciar mientras siga sin cifrar.

## Referencias

- ARQ 9.6 · D-16
- Pantallas (INTERFAZ.md): V-13
- Avisos (INTERFAZ.md, sección 6): A-10
- Depende de: HU-1.02

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
