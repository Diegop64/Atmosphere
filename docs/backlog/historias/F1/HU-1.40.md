---
id: HU-1.40
titulo: Aviso de poco espacio libre
fase: 1
epica: E1.8 Actividad y protecciones
tamano: S
estado: hecha
depende_de: [HU-1.12]
vistas: [V-13, V-01]
avisos: [A-11]
---

# HU-1.40 — Aviso de poco espacio libre

**Como** dueño de una carpeta compartida, **quiero** que la app me avise cuando el disco se queda sin espacio para guardar versiones, **para** saber que mis cambios ya no están protegidos.

## Cómo se comprueba en la app

- [ ] Con menos espacio libre que la reserva, aparece un aviso permanente.
- [ ] Los cambios hechos mientras tanto se registran como "contenido no conservado".
- [ ] Al liberar espacio, el aviso desaparece y las versiones vuelven a guardarse.

## Referencias

- ARQ 6.1 · DUD-32
- Pantallas (INTERFAZ.md): V-13, V-01
- Avisos (INTERFAZ.md, sección 6): A-11
- Depende de: HU-1.12

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._

- 2026-12-17, set I (`D-83`): la vigilancia mira el espacio libre al empezar, cada 30 s y antes de cada grupo (`platform::volumen::espacio_libre`), y se lo dice a la cola (`Cola::poner_sin_espacio`).
  - **Por debajo de la reserva:**
    - los textos cambian sin copia, con «ruta (sin copia: falta espacio)» en el registro;
    - los documentos siguen con su enlace;
    - la primera copia de lo nuevo espera;
    - aviso **A-11** en la franja («Ver qué ocupa espacio», «Entendido»);
    - «(!) Poco espacio» en la carpeta, franja en el explorador, Ajustes › Discos y una tarea «En espera».
  - **Al liberar espacio**, la versión actual que siga igual recupera su copia (decisión del usuario).
  - Código: `core/src/cola/sin_espacio.rs` y `reconciliar::aplicar`.
  - Pruebas: `core/tests/reconciliar.rs` (`hu140_…`) y `fase1_set_i_admin_poco_espacio`, con un disco virtual NTFS de 11 GB y administrador.
- 2026-12-17, cierre: `.\pruebas -Completas 1i,1h` en el PC (`pruebas-2026-12-17_123125`), 296 de 296. Batería I, 12 pasos: punto a los 0,1 s del alta, con 1 000 entradas en 4,8 s y a los 60,2 s con una sola; las tres manipulaciones detectadas; 106 591 entradas y 103 puntos comprobados en 192 ms. La de administrador, 5 pasos: disco virtual NTFS de 11 GB; A-11 en 29,9 s; sin espacio, sin copia; al liberarlo, copia recuperada en 17,9 s. La revisión en la app, sin confirmar por el usuario.
