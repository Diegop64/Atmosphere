---
id: HU-1.55
titulo: Refactorización visual de la app, con modo oscuro y guía de estilo
fase: 1
epica: E1.1 Esqueleto de la app
tamano: L
estado: hecha
depende_de: [HU-1.03, HU-1.20, HU-1.21]
vistas: [V-01, V-02, V-03, V-06, V-07, V-11, V-12, V-13]
avisos: [A-02, A-07, A-10, A-13]
---

# HU-1.55 — Refactorización visual de la app, con modo oscuro y guía de estilo

**Como** usuario de Atmosphere, **quiero** que la ventana tenga un aspecto cuidado, coherente y fácil de leer, en claro y en oscuro, **para** usarla a gusto y entender de un vistazo el estado de mis carpetas.

## Alcance (usuario, 2026-12-16, `D-82`)

- **Estilo y distribución:** colores, tipografía, espaciados, componentes (botones, campos, tablas, pestañas, diálogos, avisos, barras de progreso) y retoques de distribución dentro de cada pantalla. **No cambian** los flujos, los textos ni lo que hace cada pantalla (INTERFAZ.md); si algún retoque de distribución toca una ficha, se anota en ella.
- **Antes de tocar el código, 2 o 3 propuestas visuales** (maquetas de la ventana principal y de un diálogo) para que el usuario elija una o las mezcle.
- **Modo oscuro**, según el ajuste de Windows (`prefers-color-scheme`), con los mismos componentes.
- **Guía de estilo escrita** (`docs/GUIA-ESTILO.md`): paleta y fichas de color (claro y oscuro), tipografía, escala de espaciados, componentes y cómo se usan. Los sets siguientes (I a U) la siguen.
- **Accesibilidad revisada:** contraste AA (4,5:1 el texto, 3:1 los controles y textos grandes) comprobado automáticamente en los dos modos, foco visible en todo lo que se puede pulsar con el teclado y zonas de clic de al menos 24 × 24 px.
- Se hace con la skill de diseño de interfaces (`frontend-design`).
- La interfaz sigue sin empaquetador ni recursos externos (la política de contenido de ARQ 9.8 no cambia): sin estilos en línea, sin fuentes ni imágenes de fuera.

## Cómo se comprueba en la app

- [ ] Todas las pantallas de la fase 1 hechas hasta el set H (explorador, panel, historial y comparación, asistente de carpeta, ajustes de la carpeta y de la app, tareas, diálogos y avisos) usan el estilo elegido, sin restos del anterior.
- [ ] Con Windows en modo oscuro, la app se ve en oscuro al abrirla y cambia sola al cambiar el ajuste; con modo claro, en claro.
- [ ] Todo se puede recorrer con el teclado y siempre se ve dónde está el foco.
- [ ] Ninguna pantalla se corta ni necesita desplazamiento horizontal con la ventana a 1024 × 640.
- [ ] Ninguna funcionalidad cambia: las baterías de los sets A a H siguen en verde.

## Pruebas automáticas

- [ ] Batería `app/tests/fase1_set_h2.rs` (`D-74`): comprueba la hoja de estilo de verdad (`app/ui/estilo.css`): cada color sale de una ficha de la guía; los dos modos definen las mismas fichas; cada pareja de texto y fondo de la guía cumple el contraste AA en los dos modos (calculado aparte); hay estilo de foco visible; ni el HTML ni el JavaScript ponen estilos en línea.
- [ ] En el entorno de Claude: capturas de cada pantalla en claro y en oscuro con la interfaz y un núcleo simulado, revisadas antes de entregar.
- [ ] `.\pruebas -Completas 1` en verde en el PC.

## Referencias

- ARQ 9.8 (política de contenido de la ventana) · D-82
- Pantallas (INTERFAZ.md): V-01, V-02, V-03, V-06, V-07, V-11, V-12, V-13
- Avisos (INTERFAZ.md, sección 6): A-02, A-07, A-10, A-13
- Depende de: HU-1.03, HU-1.20, HU-1.21

## Notas de desarrollo

_Espacio para decisiones, dudas y enlaces al código durante el trabajo._
- 2026-12-16 (`D-82`): elegida la propuesta **B · Técnico** y, después, su colocación revisada. El usuario pidió que lo importante fuera dónde va cada cosa. Lo que aún no funciona se oculta.
  - Código: `app/ui/estilo.css` (fichas en `:root` y en el bloque oscuro), `app/ui/index.html` (barra superior y lateral), `app/ui/main.js` (`entradasVisibles`, `cabeceraVista`, `marcarLateral` con `vista-sin-panel`, `barraOcupacion`, `anchoVersiones`, Ajustes con pestañas y tablas).
  - Guía en `docs/GUIA-ESTILO.md` y batería `app/tests/fase1_set_h2.rs`.
  - Capturas en el entorno de Claude: explorador, menú, historial, comparación, Ajustes, Tareas, ajustes de la carpeta (las tres pestañas), A-02, restaurar y el asistente de crear. En claro y en oscuro, a 1280 px y a 1024 px.
- 2026-12-16, cierre: `.\pruebas -Completas 1` en el PC (`pruebas-2026-12-16_190949`), 288 de 288. Pasan las diez baterías de la fase 1, y la H2 con sus 8 pasos. En el PC, la batería H tardó 6842 s, frente a 982 s la vez anterior. El código de Rust no cambió, así que el H2 no es la causa; la batería no dice en qué paso se fue el tiempo. La revisión en la app, en claro y en oscuro, sin confirmar por el usuario.
