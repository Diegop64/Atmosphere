---
id: HU-3.01
titulo: Compartir una carpeta compartida con otro equipo
fase: 3
epica: E3.1 Compartir y explorar
tamano: M
estado: pendiente
depende_de: [HU-2.07]
vistas: [V-07, V-01]
avisos: [A-09, A-42]
---

# HU-3.01 — Compartir una carpeta compartida con otro equipo

**Como** dueño de una carpeta compartida, **quiero** dar acceso a uno de mis carpetas compartidas a un equipo emparejado, eligiendo qué puede hacer, **para** usar esa carpeta desde mis otros equipos.

## Cómo se comprueba en la app

- [ ] En Ajustes de la carpeta añado un equipo emparejado con permisos "ver" y "leer" (pide desbloqueo local).
- [ ] La carpeta compartida aparece en la barra lateral del otro equipo en menos de 5 segundos.
- [ ] Un tercer equipo emparejado pero sin acceso no ve que la carpeta compartida existe.
- [ ] Puedo compartir la carpeta A solo con PC2 y la carpeta B con PC2 y PC3.
- [ ] El otro equipo tiene que aceptar la carpeta ("«alias» quiere compartir contigo la carpeta «nombre»"), con el alias que él puso al emparejar; hasta aceptar no se sincroniza nada (`D-65`).
- [ ] Si otro equipo anuncia el mismo identificador de carpeta, son dos carpetas distintas y el aviso lo advierte; la carpeta real no queda bloqueada (`D-65`).
- [ ] Los permisos se eligen por perfil: Solo ver o Leer y descargar (por defecto) en esta fase (`D-66`).

## Referencias

- Set I: D-65, D-66 · PROTOCOLO 4.1 · INTERFAZ V-07-E16, A-42
- ARQ 9.4 · D-01, D-04
- Pantallas (INTERFAZ.md): V-07, V-01
- Avisos (INTERFAZ.md, sección 6): A-09, A-42
- Depende de: HU-2.07

## Notas de desarrollo

- 2026-11-28, set I: D-65 y D-66 (set H).
