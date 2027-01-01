// Atmosphere · ventana principal (HU-1.01), asistente del primer arranque (HU-1.02),
// Ajustes y estado (HU-1.03), crear una carpeta compartida (HU-1.04) y explorarla (HU-1.05),
// el análisis al compartir (HU-1.07, HU-1.08), las reglas de la carpeta (HU-1.09) y el
// historial y las diferencias (HU-1.14, HU-1.15, HU-1.16), y ver la carpeta como estaba
// (HU-1.33 a HU-1.35), el freno de seguridad (HU-1.39), los discos que faltan (HU-1.41), la
// búsqueda (HU-1.45) y las notificaciones y la barra de estado (HU-1.46).
// INTERFAZ 2, V-01, V-02, V-03, V-06, V-07, V-10, V-11, V-12, V-13, V-14 y V-15.
//
// ARQ 9.8: todo el texto se pone con textContent (nunca innerHTML) y la ventana solo llama a
// comandos del núcleo, sin rutas ni acceso al disco.
"use strict";

// ── Utilidades ─────────────────────────────────────────────────────────────

function invocar(comando, argumentos) {
  return window.__TAURI__.core.invoke(comando, argumentos);
}

/** Crea un elemento. `props`: clase, texto, title, disabled, atributos (attrs) y eventos (on). */
function el(etiqueta, props = {}, ...hijos) {
  const e = document.createElement(etiqueta);
  if (props.clase) e.className = props.clase;
  if (props.texto !== undefined) e.textContent = props.texto;
  if (props.title) e.title = props.title;
  if (props.disabled) e.disabled = true;
  if (props.type) e.type = props.type;
  for (const [k, v] of Object.entries(props.attrs || {})) e.setAttribute(k, v);
  for (const [k, f] of Object.entries(props.on || {})) e.addEventListener(k, f);
  for (const h of hijos) if (h !== null && h !== undefined) e.append(h);
  return e;
}

function boton(texto, accion, clase = "secundario", props = {}) {
  return el("button", { clase, texto, type: "button", on: accion ? { click: accion } : {}, ...props });
}

function linea(clave, ...valor) {
  return el("div", { clase: "linea" }, el("span", { clase: "clave", texto: clave }), el("span", { clase: "valor" }, ...valor));
}

/** Bytes como los muestra el Explorador de Windows (base 1024). */
function tamano(bytes) {
  if (bytes === null || bytes === undefined) return "—";
  const unidades = ["bytes", "KB", "MB", "GB", "TB"];
  let v = bytes;
  let i = 0;
  while (v >= 1024 && i < unidades.length - 1) {
    v /= 1024;
    i++;
  }
  const n = i === 0 ? String(v) : v.toLocaleString("es-ES", { maximumFractionDigits: v < 10 ? 1 : 0 });
  return `${n} ${unidades[i]}`;
}

function mostrarFallo(texto) {
  const p = document.getElementById("fallo");
  p.textContent = texto;
  p.hidden = false;
}

function dialogo(titulo, ...contenido) {
  document.getElementById("dialogo-titulo").textContent = titulo;
  document.getElementById("dialogo-contenido").replaceChildren(...contenido);
  document.getElementById("dialogo").hidden = false;
  document.getElementById("dialogo-cerrar").focus();
}

let alCerrarDialogo = null;

function cerrarDialogo() {
  document.getElementById("dialogo").hidden = true;
  document.getElementById("dialogo-cerrar").hidden = false;
  const f = alCerrarDialogo;
  alCerrarDialogo = null;
  if (f) f();
}

/** Diálogo con dos botones (A-07, A-13). Devuelve `true` si se pulsa el principal. */
function confirmar(titulo, texto, principal, otro = "Cancelar") {
  return new Promise((resolver) => {
    let hecho = false;
    const fin = (v) => {
      if (hecho) return;
      hecho = true;
      alCerrarDialogo = null;
      cerrarDialogo();
      resolver(v);
    };
    const b = boton(principal, () => fin(true), "primario");
    dialogo(titulo, el("p", { texto }), el("div", { clase: "asistente-botones" }, boton(otro, () => fin(false), "secundario"), b));
    document.getElementById("dialogo-cerrar").hidden = true;
    alCerrarDialogo = () => fin(false);
    b.focus();
  });
}

// ── Estado de la ventana ───────────────────────────────────────────────────

const ventana = {
  vista: "explorador",   // "explorador" o "ajustes"
  seccion: "estado",     // sección de Ajustes y estado
  panel: true,
  lateral: true,
  reabierta: false,      // la ventana se cerró y se ha vuelto a abrir; la app, no
};

function aplicarZonas() {
  const cuerpo = document.getElementById("cuerpo");
  cuerpo.classList.toggle("sin-panel", !ventana.panel);
  cuerpo.classList.toggle("sin-lateral", !ventana.lateral);
  pintarMenus();
}

function alternarPanel() {
  ventana.panel = !ventana.panel;
  aplicarZonas();
}

function alternarLateral() {
  ventana.lateral = !ventana.lateral;
  aplicarZonas();
}

/** Salir del todo (Ctrl+Q). Si hay algo a medias, pregunta antes (HU-1.48). */
async function salir() {
  try {
    const aMedias = await invocar("a_medias");
    if (aMedias) {
      cerrarDialogo();
      const si = await elegirEn("Salir de Atmosphere",
        aMedias.split("\n").filter((t) => t).map((t) => el("p", { texto: t })),
        [[true, "Salir"], [null, "Seguir abierta", "primario"]]);
      if (!si) {
        await invocar("no_cerrar");
        return;
      }
    }
    await invocar("salir");
  } catch (e) {
    mostrarFallo(`No se pudo cerrar: ${e}`);
  }
}

/** Ctrl+W: como la X de la ventana. La app sigue junto al reloj, si no se ha apagado. */
async function cerrarVentana() {
  try {
    const s = await invocar("segundo_plano");
    if (!s.seguir || !document.getElementById("asistente").hidden) await salir();
    else if (!s.explicado) await explicarSegundoPlano();
    else await invocar("cerrar_ventana");
  } catch (e) {
    mostrarFallo(`No se pudo cerrar: ${e}`);
  }
}

/** A-20, solo la primera vez que se cierra la ventana (también la llama el núcleo). */
async function explicarSegundoPlano() {
  cerrarDialogo();
  const r = await elegirEn("Atmosphere sigue funcionando", [
    el("p", { texto: "Aunque cierres la ventana, Atmosphere sigue guardando las versiones de tus carpetas en segundo plano." }),
    el("p", { texto: "La encontrarás junto al reloj. En Windows puede estar detrás de la flecha ^." }),
    el("p", { clase: "tenue", texto: "Para cerrarla del todo, usa Salir. Se cambia en Ajustes y estado › General." }),
  ], [["todo", "Cerrar del todo"], ["si", "Entendido", "primario"]]);
  try {
    if (r === "si") await invocar("cerrar_ventana");
    else if (r === "todo") await salir();
    else await invocar("no_cerrar");
  } catch (e) {
    mostrarFallo(`No se pudo cerrar: ${e}`);
  }
}

// ── Menús (INTERFAZ 2.2) ───────────────────────────────────────────────────
// Cada entrada: [texto, atajo, acción]. Set H2 (D-82): los menús solo muestran lo que ya
// funciona. Una entrada sin tercer elemento (aún sin hacer) o con `PROX` (de una fase futura)
// no se muestra; una con acción `undefined` (funciona, pero no ahora: nada seleccionado) sale
// deshabilitada. Un menú que se queda sin entradas no se muestra.

const PROX = "prox";
const SEP = null;

function definicionMenus() {
  const marca = (activo) => (activo ? "✓ " : "");
  return [
    ["Archivo", [
      ["Añadir carpeta compartida…", "Ctrl+Mayús+O", () => abrirCrear()],
      ["Añadir archivos…", "Ctrl+U", puedeOrganizar() ? () => anadirElegir(false) : undefined],
      ["Añadir carpetas…", "", puedeOrganizar() ? () => anadirElegir(true) : undefined],
      ["Nueva carpeta", "Ctrl+Mayús+N", puedeOrganizar() ? nuevaCarpeta : undefined],
      SEP,
      ["Abrir", "Intro", filaAccesible() && !filaAccesible().ignorado ? () => abrirFila(filaAccesible()) : undefined],
      ["Abrir para editar", "Ctrl+Intro", PROX],
      [textoMostrar(), "Ctrl+Mayús+E", ventana.vista === "explorador" && exp.espacio ? () => mostrarEnExplorador() : undefined],
      ["Historial", "Ctrl+H", archivoSeleccionado() ? () => abrirHistorial(exp.espacio, exp.seleccion) : undefined],
      SEP,
      ["Descargar una copia…", "", PROX],
      ["Guardar una copia de esta versión…", "", enHistorial() && versionSel()?.conservada ? () => guardarVersion(his.sel) : undefined],
      SEP,
      ["Ajustes y estado", "Ctrl+,", () => abrirAjustes()],
      ["Cerrar ventana", "Ctrl+W", cerrarVentana],
      ["Salir de Atmosphere", "Ctrl+Q", salir],
    ]],
    ["Editar", [
      [org.deshacer ? `Deshacer: ${corto(org.deshacer.que, 50)}` : "Deshacer", "Ctrl+Z", org.deshacer ? () => deshacer() : undefined],
      SEP,
      ["Cortar", "Ctrl+X", seleccionOrganizable() ? cortar : undefined],
      ["Pegar", "Ctrl+V", org.cortados && org.cortados.espacio === exp.espacio && puedeOrganizar() ? pegar : undefined],
      SEP,
      ["Renombrar", "F2", seleccionOrganizable() ? () => empezarRenombrar() : undefined],
      ["Mover a…", "Ctrl+Mayús+M", seleccionOrganizable() ? moverADialogo : undefined],
      ["Enviar a la papelera", "Supr", seleccionOrganizable() ? enviarAPapelera : undefined],
      SEP,
      [seleccionOrganizable()?.protegido ? "Quitar protección" : "Proteger", "", seleccionOrganizable() ? alternarProteccion : undefined],
      SEP,
      ["Seleccionar todo", "Ctrl+A"],
      ["Buscar", "Ctrl+F", ventana.vista === "papelera" || puedeBuscar() ? irABuscar : undefined],
    ]],
    ["Ver", [
      [`${marca(ventana.panel)}Mostrar panel de detalles`, "Ctrl+I", alternarPanel],
      [`${marca(ventana.lateral)}Mostrar barra lateral`, "Ctrl+B", alternarLateral],
      SEP,
      ["Columnas…", ""],
      ["Ordenar por ▸", ""],
      [`${marca(exp.ignorados)}Mostrar elementos ignorados`, "", alternarIgnorados],
      SEP,
      ["Ver como estaba…", "Ctrl+Mayús+H", ventana.vista === "explorador" && exp.espacio ? () => abrirPasado() : undefined],
      SEP,
      ["Actualizar", "F5", () => recargarLista()],
      ["Tamaño del texto ▸", ""],
    ]],
    ["Carpeta", [
      ["Ajustes de la carpeta compartida…", "", () => (exp.espacio
        ? abrirAjustesCarpeta(exp.espacio, "reglas")
        : mostrarFallo("Abre primero una carpeta compartida."))],
      ["Compartir con…", "", PROX],
      SEP,
      ["Ver como estaba…", "", exp.espacio ? () => abrirPasado(exp.espacio, exp.carpeta) : undefined],
      ["Comparar dos momentos…", "", exp.espacio ? () => abrirMomentos(exp.espacio) : undefined],
      SEP,
      ["Papelera de esta carpeta", "", exp.espacio ? () => abrirPapelera(exp.espacio) : undefined],
      ["Actividad de esta carpeta", "", exp.espacio ? () => abrirActividad(exp.espacio, carpetaAbierta()) : undefined],
      ["Aprobaciones de esta carpeta", "", exp.espacio ? () => abrirAprobaciones(exp.espacio) : undefined],
      SEP,
      ["Analizar de nuevo", ""],
      ["Quitar carpeta compartida…", "", exp.espacio ? () => quitarCarpetaCompartida() : undefined],
    ]],
    ["Equipos", [
      ["Equipos emparejados", "", PROX],
      ["Emparejar un equipo…", "", PROX],
      ["Conectar por dirección…", "", PROX],
      SEP,
      ["Redes de casa…", "", PROX],
      ["Diagnóstico de red…", "", PROX],
    ]],
    ["Ir", [
      ["Explorador", "Ctrl+1", () => abrirExplorador()],
      ["Pendientes", "Ctrl+Mayús+P", PROX],
      ["Aprobaciones", "Ctrl+Mayús+A", () => abrirAprobaciones()],
      ["Tareas y transferencias", "Ctrl+J", () => abrirTareas()],
      ["Actividad", "Ctrl+Mayús+L", () => abrirActividad()],
      ["Papelera", "Ctrl+Mayús+Supr", () => abrirPapelera()],
      SEP,
      ["Siguiente carpeta compartida", "Ctrl+Av Pág"],
      ["Carpeta compartida anterior", "Ctrl+Re Pág"],
    ]],
    ["Ayuda", [
      ["Guía rápida", "", () => abrirAyuda("guia")],
      ["Qué se puede perder y qué no", "", () => abrirAyuda("perder")],
      ["Atajos de teclado", "F1"],
      SEP,
      ["Buscar actualizaciones", "", PROX],
      ["Acerca de Atmosphere", "", acercaDe],
    ]],
  ];
}

let menuAbierto = null;

function cerrarMenus() {
  cerrarContextual(false);
  for (const m of document.querySelectorAll(".menu.abierto")) {
    m.classList.remove("abierto");
    m.firstChild.setAttribute("aria-expanded", "false");
  }
  menuAbierto = null;
}

function abrirMenu(menu, enfocar) {
  cerrarMenus();
  menu.classList.add("abierto");
  menu.firstChild.setAttribute("aria-expanded", "true");
  menuAbierto = menu;
  if (enfocar) {
    const primero = menu.querySelector(".menu-lista button:not(:disabled)");
    if (primero) primero.focus();
  }
}

/** Las entradas que se muestran (D-82): las que funcionan, sin separadores sobrantes. */
function entradasVisibles(entradas) {
  const v = [];
  for (const e of entradas) {
    if (e === SEP) {
      if (v.length && v[v.length - 1] !== SEP) v.push(SEP);
    } else if (e.length >= 3 && e[2] !== PROX) {
      v.push(e);
    }
  }
  if (v[v.length - 1] === SEP) v.pop();
  return v;
}

function pintarMenus() {
  const barra = document.getElementById("menus");
  const abierto = menuAbierto ? menuAbierto.dataset.nombre : null;
  barra.replaceChildren();
  for (const [nombre, todas] of definicionMenus()) {
    const entradas = entradasVisibles(todas);
    if (!entradas.length) continue;
    const lista = el("div", { clase: "menu-lista", attrs: { role: "menu" } });
    for (const e of entradas) {
      if (e === SEP) {
        lista.append(el("hr"));
        continue;
      }
      const [texto, atajo, accion] = e;
      const ejecutable = typeof accion === "function";
      const b = el(
        "button",
        {
          type: "button",
          disabled: !ejecutable,
          attrs: { role: "menuitem" },
          on: ejecutable ? { click: () => { cerrarMenus(); accion(); } } : {},
        },
        el("span", { texto }),
        el("span", { clase: "atajo", texto: atajo || "" }),
      );
      lista.append(b);
    }
    const cabeza = el("button", {
      type: "button",
      texto: nombre,
      attrs: { "aria-haspopup": "true", "aria-expanded": "false", role: "menuitem" },
    });
    const menu = el("div", { clase: "menu" }, cabeza, lista);
    menu.dataset.nombre = nombre;
    cabeza.addEventListener("click", (ev) => {
      ev.stopPropagation();
      if (menu.classList.contains("abierto")) cerrarMenus();
      else abrirMenu(menu, ev.detail === 0);
    });
    cabeza.addEventListener("mouseenter", () => {
      if (menuAbierto && menuAbierto !== menu) abrirMenu(menu, false);
    });
    barra.append(menu);
    if (nombre === abierto) {
      menu.classList.add("abierto");
      menuAbierto = menu;
    }
  }
}

// ── Menú contextual (INTERFAZ 2.4; set Q, D-93) ───────────────────────────

const ctx = { menu: null, antes: null };

function cerrarContextual(devolverFoco) {
  if (!ctx.menu) return;
  const { menu, antes } = ctx;
  ctx.menu = null;
  ctx.antes = null;
  menu.remove();
  if (!devolverFoco) return;
  // La lista puede haberse repintado mientras tanto.
  if (antes?.isConnected) antes.focus({ preventScroll: true });
  else document.querySelector(".lista")?.focus({ preventScroll: true });
}

/** Abre el menú donde se ha hecho clic o, con el teclado, junto a `ancla`. `entradas`, como en
 *  los menús de arriba: [texto, atajo, acción]; sin acción no sale. */
function menuContextual(ev, ancla, titulo, entradas) {
  ev.preventDefault();
  ev.stopPropagation();
  cerrarMenus();
  const visibles = entradasVisibles(entradas.filter((e) => e === SEP || typeof e[2] === "function"));
  if (!visibles.length) return;
  const menu = el("div", { clase: "menu-lista contextual", attrs: { role: "menu", "aria-label": titulo } },
    ...visibles.map((e) => (e === SEP ? el("hr") : el("button", {
      type: "button",
      attrs: { role: "menuitem", tabindex: "-1" },
      on: { click: (c) => { c.stopPropagation(); cerrarContextual(true); e[2](); } },
    }, el("span", { texto: e[0] }), el("span", { clase: "atajo", texto: e[1] || "" })))));
  menu.addEventListener("keydown", (k) => {
    const b = [...menu.querySelectorAll("button")];
    const i = b.indexOf(document.activeElement);
    const a = { ArrowDown: (i + 1) % b.length, ArrowUp: (i <= 0 ? b.length : i) - 1, Home: 0, End: b.length - 1 }[k.key];
    if (a !== undefined) b[a].focus();
    else if (k.key === "Escape" || k.key === "Tab") cerrarContextual(true);
    else return;
    k.preventDefault();
    k.stopPropagation();
  });
  menu.addEventListener("contextmenu", (c) => c.preventDefault());
  ctx.antes = document.activeElement;
  ctx.menu = menu;
  document.body.append(menu);
  // Con Mayús+F10 o la tecla de menú no hay sitio del ratón: bajo la fila.
  const conTeclado = ev.button !== 2;
  const r = ancla?.getBoundingClientRect();
  const x = conTeclado && r ? r.left + 40 : ev.clientX;
  const y = conTeclado && r ? r.bottom : ev.clientY;
  document.documentElement.style.setProperty("--menu-x", `${Math.max(4, Math.min(x, innerWidth - menu.offsetWidth - 4))}px`);
  document.documentElement.style.setProperty("--menu-y", `${Math.max(4, Math.min(y, innerHeight - menu.offsetHeight - 4))}px`);
  menu.querySelector("button")?.focus({ preventScroll: true });
}

/** Clic derecho sobre una fila del explorador (o, sin fila, en la zona vacía). */
function contextualExplorador(ev, f, ancla) {
  if (!f || f.aviso) {
    menuContextual(ev, ancla, "Carpeta abierta", [
      ["Nueva carpeta", "Ctrl+Mayús+N", puedeOrganizar() ? nuevaCarpeta : null],
      ["Añadir archivos…", "Ctrl+U", puedeOrganizar() ? () => anadirElegir(false) : null],
      ["Añadir carpetas…", "", puedeOrganizar() ? () => anadirElegir(true) : null],
      SEP,
      ["Pegar", "Ctrl+V", org.cortados && org.cortados.espacio === exp.espacio && puedeOrganizar() ? pegar : null],
      SEP,
      [textoMostrar(), "", () => mostrarEnExplorador(exp.espacio, exp.carpeta)],
      ["Ver como estaba…", "Ctrl+Mayús+H", () => abrirPasado()],
      SEP,
      ["Actualizar", "F5", () => recargarLista()],
    ]);
    return;
  }
  if (f.id !== exp.seleccion) seleccionar(f.id);
  const puede = !f.ignorado && puedeOrganizar();
  const { espacio } = exp;
  menuContextual(ev, ancla, f.nombre, [
    ["Abrir", "Intro", f.ignorado ? null : () => abrirFila(f)],
    ["Abrir con…", "", !f.carpeta && !f.ignorado && !esMac() ? () => abrirArchivo(espacio, f.id, true) : null],
    ["Ir a su carpeta", "", exp.busca ? () => irASuCarpeta(f) : null],
    [textoMostrar(), "Ctrl+Mayús+E", () => mostrarEnExplorador(espacio, f.id)],
    SEP,
    ["Historial", "Ctrl+H", !f.carpeta && !f.ignorado ? () => abrirHistorial(espacio, f.id) : null],
    ["Ver como estaba…", "", f.carpeta && !f.ignorado ? () => abrirPasado(espacio, f.id) : null],
    SEP,
    ["Renombrar", "F2", puede ? () => empezarRenombrar() : null],
    ["Mover a…", "Ctrl+Mayús+M", puede ? moverADialogo : null],
    ["Cortar", "Ctrl+X", puede ? cortar : null],
    SEP,
    [f.protegido ? "Quitar protección" : "Proteger", "", puede ? alternarProteccion : null],
    SEP,
    ["Enviar a la papelera", "Supr", puede ? enviarAPapelera : null],
  ]);
}

/** Clic derecho sobre una carpeta compartida de la barra lateral. */
function contextualEspacio(ev, e) {
  const esta = !e.falta;
  menuContextual(ev, ev.currentTarget, e.nombre, [
    ["Abrir", "", () => abrirEspacio(e.id)],
    [textoMostrar(), "", esta ? () => mostrarEnExplorador(e.id, "") : null],
    SEP,
    ["Ajustes…", "", esta ? () => abrirAjustesCarpeta(e.id, "general") : null],
    SEP,
    ["Papelera", "", esta ? () => abrirPapelera(e.id) : null],
    ["Actividad", "", esta ? () => abrirActividad(e.id) : null],
    ["Ver como estaba…", "", esta ? () => abrirPasado(e.id, "") : null],
    SEP,
    ["Quitar carpeta compartida…", "", () => quitarCarpetaCompartida(e.id)],
  ]);
}

// ── Atajos de teclado (INTERFAZ 2.5) ───────────────────────────────────────

function atajos(ev) {
  if (!document.getElementById("asistente").hidden) return;
  if (!document.getElementById("crear").hidden) {
    if (ev.key === "Escape") cancelarCrear();
    return;
  }
  if (ev.altKey && !ev.ctrlKey && ["ArrowLeft", "ArrowRight", "ArrowUp"].includes(ev.key)) {
    ev.preventDefault();
    if (["pasado", "momentos"].includes(ventana.vista)) {
      if (ev.key === "ArrowUp" && ventana.vista === "pasado") subirEnPasado();
    } else ({ ArrowLeft: atras, ArrowRight: adelante, ArrowUp: subir })[ev.key]();
    return;
  }
  if (ev.key === "F5") {
    ev.preventDefault();
    if (ventana.vista === "historial") recargarHistorial();
    else if (ventana.vista === "comparar") abrirComparacion(his.izq, his.der);
    else if (ventana.vista === "actividad") cargarActividad(false);
    else if (ventana.vista === "papelera") cargarPapelera();
    else if (ventana.vista === "aprobaciones") cargarAprobaciones();
    else if (ventana.vista === "pasado") cargarPasado(0);
    else if (ventana.vista === "momentos") cargarMomentos(0);
    else recargarLista();
    return;
  }
  if (ev.ctrlKey && !ev.altKey && !ev.shiftKey && ev.key.toLowerCase() === "f") {
    ev.preventDefault();
    if (document.getElementById("dialogo").hidden) irABuscar();
    return;
  }
  if (ventana.vista === "pasado" && teclaPasado(ev)) return;
  // Escribiendo en un campo, los atajos de edición son los del campo.
  const enCampo = ev.target instanceof HTMLInputElement || ev.target instanceof HTMLTextAreaElement;
  if (ev.key === "F2" && ventana.vista === "explorador" && !enCampo) {
    ev.preventDefault();
    empezarRenombrar();
    return;
  }
  // Supr: enviar a la papelera (V-01); Ctrl+Mayús+Supr: abrir la Papelera (INTERFAZ 2.5).
  if (ev.key === "Delete" && ev.ctrlKey && ev.shiftKey && !ev.altKey) {
    ev.preventDefault();
    cerrarMenus();
    abrirPapelera();
    return;
  }
  if (ev.key === "Delete" && !ev.ctrlKey && !ev.altKey && !ev.shiftKey && !enCampo
    && ventana.vista === "explorador" && document.getElementById("dialogo").hidden) {
    ev.preventDefault();
    enviarAPapelera();
    return;
  }
  // Deshacer vale en cualquier vista: el menú dice qué.
  if (ev.ctrlKey && !ev.altKey && !ev.shiftKey && !enCampo && ev.key.toLowerCase() === "z"
    && document.getElementById("dialogo").hidden) {
    ev.preventDefault();
    cerrarMenus();
    deshacer();
    return;
  }
  if (ev.ctrlKey && !ev.altKey && !enCampo && ventana.vista === "explorador"
    && document.getElementById("dialogo").hidden) {
    const t = ev.key.toLowerCase();
    const organizar = ev.shiftKey
      ? { n: nuevaCarpeta, m: moverADialogo }
      : { x: cortar, v: pegar, u: () => anadirElegir(false) };
    if (organizar[t]) {
      ev.preventDefault();
      cerrarMenus();
      organizar[t]();
      return;
    }
  }
  if (ev.key === "F7" && ventana.vista === "comparar") {
    ev.preventDefault();
    irACambio(his.cambio + (ev.shiftKey ? -1 : 1));
    return;
  }
  if (ev.key === "Escape") {
    if (arr.desde) {
      acabarArrastre();
    } else if (menuAbierto) {
      const cabeza = menuAbierto.firstChild;
      cerrarMenus();
      cabeza.focus();
    } else if (!document.getElementById("dialogo").hidden) {
      cerrarDialogo();
    } else if (ventana.vista === "comparar") {
      volverAlHistorial();
    } else if (ventana.vista === "historial") {
      volverAlExplorador();
    } else if (ventana.vista === "pasado") {
      volverAlPresente();
    } else if (ventana.vista === "momentos") {
      cerrarMomentos();
    } else if (ventana.vista === "explorador" && exp.busca) {
      dejarDeBuscar();
    }
    return;
  }
  if (!ev.ctrlKey || ev.altKey) return;
  const tecla = ev.key.toLowerCase();
  const acciones = {
    i: alternarPanel,
    b: alternarLateral,
    ",": abrirAjustes,
    q: salir,
    w: cerrarVentana,
    1: abrirExplorador,
    j: () => abrirTareas(),
    h: () => { if (archivoSeleccionado()) abrirHistorial(exp.espacio, exp.seleccion); },
  };
  const conMayus = { e: () => { if (ventana.vista === "explorador") mostrarEnExplorador(); }, o: abrirCrear, a: () => abrirAprobaciones(), l: () => abrirActividad(), h: () => { if (ventana.vista === "explorador") abrirPasado(); } };
  const accion = ev.shiftKey ? conMayus[tecla] : acciones[tecla];
  if (accion) {
    ev.preventDefault();
    cerrarMenus();
    accion();
  }
}

// ── Separadores redimensionables (barra lateral 220-280 px, panel 300-380 px) ─

const LIMITES = { lateral: [220, 280], panel: [300, 380] };

function ponerAncho(lado, px) {
  const [min, max] = LIMITES[lado];
  const v = Math.round(Math.min(max, Math.max(min, px)));
  document.documentElement.style.setProperty(`--ancho-${lado}`, `${v}px`);
}

function anchoActual(lado) {
  return parseInt(getComputedStyle(document.documentElement).getPropertyValue(`--ancho-${lado}`), 10);
}

function prepararSeparadores() {
  for (const sep of document.querySelectorAll(".separador")) {
    const lado = sep.dataset.lado;
    sep.addEventListener("pointerdown", (ev) => {
      sep.setPointerCapture(ev.pointerId);
      sep.classList.add("arrastrando");
    });
    sep.addEventListener("pointermove", (ev) => {
      if (!sep.hasPointerCapture(ev.pointerId)) return;
      const caja = document.getElementById("cuerpo").getBoundingClientRect();
      ponerAncho(lado, lado === "lateral" ? ev.clientX - caja.left : caja.right - ev.clientX);
    });
    const soltar = (ev) => {
      if (sep.hasPointerCapture(ev.pointerId)) sep.releasePointerCapture(ev.pointerId);
      sep.classList.remove("arrastrando");
    };
    sep.addEventListener("pointerup", soltar);
    sep.addEventListener("pointercancel", soltar);
    sep.addEventListener("keydown", (ev) => {
      const paso = ev.key === "ArrowLeft" ? -10 : ev.key === "ArrowRight" ? 10 : 0;
      if (!paso) return;
      ev.preventDefault();
      ponerAncho(lado, anchoActual(lado) + (lado === "lateral" ? paso : -paso));
    });
  }
}

// ── Vistas de la zona central ──────────────────────────────────────────────

function marcarLateral() {
  // D-82: el panel de detalles, solo donde hay algo que seleccionar.
  document.getElementById("cuerpo").classList.toggle("vista-sin-panel",
    !["explorador", "historial", "comparar", "actividad", "papelera", "pasado", "momentos"].includes(ventana.vista));
  document.getElementById("ir-ajustes").classList.toggle("activo", ventana.vista === "ajustes");
  document.getElementById("ir-actividad").classList.toggle("activo", ventana.vista === "actividad");
  document.getElementById("ir-papelera").classList.toggle("activo", ventana.vista === "papelera");
  document.getElementById("ir-aprobaciones").classList.toggle("activo", ventana.vista === "aprobaciones");
  document.getElementById("ir-tareas").classList.toggle("activo", ventana.vista === "tareas");
  pintarRecuento();
  pintarBuscador();
  for (const b of document.querySelectorAll("#lista-espacios .espacio")) {
    b.classList.toggle("activo", ventana.vista === "explorador" && b.title === infoEspacio(exp.espacio)?.ruta);
  }
}

// ── Explorador (V-01, HU-1.05) ─────────────────────────────────────────────
// La ventana solo conoce identificadores y textos; el núcleo lista por páginas.

const POR_PAGINA = 200;
const COLUMNAS = [
  ["nombre", "Nombre", "col-nombre"],
  ["estado", "Estado", "col-estado"],
  ["fecha", "Modificado", "col-fecha"],
  ["tamano", "Tamaño", "col-tamano"],
  [null, "Versiones", "col-versiones"],
];

const exp = {
  espacios: [],        // InfoEspacio[] (barra lateral)
  espacio: null,       // id de la carpeta compartida abierta
  carpeta: "",         // id de la carpeta que se ve ("" = raíz)
  orden: "nombre",
  desc: false,
  vista: null,         // última respuesta de `listar`
  filas: [],           // filas cargadas (páginas acumuladas)
  seleccion: null,     // id de la fila seleccionada
  atras: [],           // [{espacio, carpeta}]
  adelante: [],
  cargando: false,
  sondeo: null,
  ignorados: false,    // Ver > Mostrar elementos ignorados (V-01-E19)
  abiertas: new Map(), // carpetas desplegadas en la lista: id → { filas, total }
  marco: null,         // la tarea en curso, los números de arriba y el disco (HU-1.46)
  busca: null,         // V-01.c: { texto, todo, filas, total, donde, vez }
};

function infoEspacio(id) {
  return exp.espacios.find((e) => e.id === id) || null;
}

/** Texto corto del estado de una carpeta compartida (V-01-E02). */
function estadoCorto(e) {
  // EE-06 (HU-1.40): sin espacio por encima de la reserva, el historial está en pausa.
  if (e.vigilancia?.sin_espacio && e.estado === "listo") return "(!) Poco espacio";
  // EE-04 (HU-1.39): algo por revisar en Aprobaciones.
  if (e.freno?.pendientes && e.estado === "listo") return "(!) Freno";
  switch (e.estado) {
    case "leyendo": return `Leyendo… ${e.leidos.toLocaleString("es-ES")}`;
    case "preparando": return `Preparando ${porcentaje(e.preparar)} %`;
    case "en_pausa": return "En pausa";
    case "listo": return "✓";
    case "no_disponible": return faltaCorta(e);
    default: return "(!) Error";
  }
}

async function actualizarEspacios() {
  try {
    const abierta = ["explorador", "historial", "comparar"].includes(ventana.vista) ? exp.espacio : null;
    const d = await invocar("al_dia", { abierta });
    exp.espacios = d.espacios;
    exp.marco = d.marco;
    ponerPorDeshacer(d.deshacer);
    if (ventana.reabierta) {
      // La ventana es nueva pero la app no: lo que ya pasó no se vuelve a contar.
      ventana.reabierta = false;
      for (const e of d.espacios) {
        ana.tandas.set(e.id, e.anadir?.tandas ?? 0);
        frenosVistos.set(e.id, e.freno?.ultimo ?? 0);
        avisosA15.set(e.id, Math.max(0, ...(e.vigilancia?.sin_recuperar || []).map((a) => a.n)));
      }
    }
    d.versiones.forEach(avisarVersion);
  } catch (e) {
    mostrarFallo(String(e));
    return;
  }
  const lista = document.getElementById("lista-espacios");
  lista.replaceChildren(...exp.espacios.map((e) => {
    const b = el("button", {
      clase: `enlace-lateral espacio ${e.id === exp.espacio && ventana.vista === "explorador" ? "activo" : ""}`,
      attrs: e.vigilancia?.sin_espacio ? { "aria-description": "Historial en pausa: poco espacio en el disco" } : {},
      type: "button",
      title: e.ruta,
      on: { click: () => abrirEspacio(e.id), contextmenu: (ev) => contextualEspacio(ev, e) },
    }, el("span", { clase: "nombre-espacio", texto: e.nombre }), el("span", { clase: `marca-espacio ${e.vigilancia?.sin_espacio || e.freno?.pendientes ? "error" : e.estado}`, texto: estadoCorto(e) }));
    // Soltar algo de esta carpeta compartida sobre ella: a su raíz.
    destinoDeArrastre(b, () => "", () => true, e.id);
    return b;
  }));
  document.getElementById("vacio-espacios").hidden = exp.espacios.length > 0;
  avisarGrandes();
  const leyendo = exp.espacios.filter((e) => ["leyendo", "preparando", "en_pausa"].includes(e.estado));
  const antivirus = exp.espacios.some((e) => e.antivirus?.estado === "analizando");
  const anadiendo = exp.espacios.find((e) => e.anadir?.en_curso);
  pintarMarco();
  pintarOcupacion();
  revisarAvisosA15();
  revisarFreno();
  revisarFaltan();
  await revisarAnadidos();
  if (ventana.vista === "tareas") pintarTareas();
  // En Reglas, al terminar de leer la carpeta se desbloquean.
  if (ventana.vista === "carpeta" && ajc.datos?.bloqueadas && !ajc.edicion
    && infoEspacio(ajc.espacio)?.estado !== "leyendo") abrirAjustesCarpeta(ajc.espacio);
  // Mientras se lee alguna carpeta, se vuelve a preguntar cada segundo y la lista abierta
  // se va llenando (V-01, estado «Leyendo la carpeta»).
  clearTimeout(exp.sondeo);
  // Cambios en el disco (set E): si la carpeta abierta ha guardado algo desde la última vez,
  // la lista y el panel se actualizan.
  const abierta = infoEspacio(exp.espacio);
  const marca = abierta?.vigilancia
    ? `${abierta.vigilancia.grupos}/${abierta.restauradas}/${(abierta.restauraciones || []).length}`
    : "";
  const cambio = exp.marcaVigilancia !== undefined && marca !== exp.marcaVigilancia;
  exp.marcaVigilancia = marca;
  // En una avalancha cambia en cada vuelta: si repintar cuesta, se espacia (HU-1.44).
  if (cambio) exp.porRecargar = true;
  if (exp.porRecargar && ventana.vista === "explorador" && !leyendo.length && performance.now() >= (exp.recargarDesde || 0)) {
    exp.porRecargar = false;
    const antes = performance.now();
    await recargarLista(true);
    pintarPanel();
    exp.recargarDesde = performance.now() + 5 * (performance.now() - antes);
  }
  // Con la papelera abierta, lo borrado fuera aparece (HU-1.27).
  if (cambio && ventana.vista === "papelera" && !pap.ocupado) cargarPapelera();
  // Con el historial abierto, una versión nueva aparece arriba (V-03).
  if (cambio && ventana.vista === "historial" && his.espacio === exp.espacio) recargarHistorial();
  const vigilando = exp.espacios.some((e) => e.vigilancia?.activa || (e.restauraciones || []).length);
  // «Comprobar carpeta» (HU-1.42): el avance cada segundo; al terminar, el resultado y A-39.
  const comprobando = exp.espacios.some((e) => e.coherencia?.en_curso);
  const hechas = exp.espacios.map((e) => e.coherencia?.hechas ?? 0).join("/");
  const terminada = exp.marcaCoherencia !== undefined && hechas !== exp.marcaCoherencia;
  exp.marcaCoherencia = hechas;
  if (comprobando || terminada) {
    if (ventana.vista === "carpeta" && ajc.pestana === "general") pintarAjustesCarpeta();
    if (terminada) {
      actualizarAvisos();
      actualizarEstado();
      if (ventana.vista === "ajustes" && ventana.seccion === "estado") abrirAjustes("estado");
    }
  }
  if (anadiendo) {
    if (ventana.vista === "explorador" && exp.vista) pintarFranjaCarpeta();
    exp.sondeo = setTimeout(actualizarEspacios, 400);
  } else if (comprobando) {
    exp.sondeo = setTimeout(actualizarEspacios, 1000);
  } else if (leyendo.length || antivirus) {
    exp.sondeo = setTimeout(async () => {
      await actualizarEspacios();
      if (ventana.vista === "explorador" && exp.espacio) {
        await recargarLista(true);
        if (!exp.seleccion) pintarPanel();
      }
    }, 1000);
  } else {
    if (ventana.vista === "explorador" && exp.espacio && exp.vista && infoEspacio(exp.espacio)) {
      pintarFranjaCarpeta();
    }
    if (vigilando || exp.espacios.some((e) => e.falta)) exp.sondeo = setTimeout(actualizarEspacios, 2000);
  }
}

/** V-01: la zona central. Sin carpetas compartidas, el estado vacío (HU-1.01). */
async function abrirExplorador() {
  ventana.vista = "explorador";
  marcarLateral();
  await actualizarEspacios();
  if (exp.espacio && infoEspacio(exp.espacio)) {
    await ir(exp.espacio, exp.carpeta, false);
    return;
  }
  if (exp.espacios.length > 0) {
    ir(exp.espacios[0].id, "", false);
    return;
  }
  pintarRuta([]);
  pintarNavegacion();
  pintarRecuento();
  pintarBuscador();
  pintarPanel();
  document.getElementById("central").replaceChildren(
    el("div", { clase: "vacio-central" },
      el("h1", { texto: "Todavía no hay carpetas compartidas" }),
      el("p", {
        clase: "tenue",
        texto: "Todavía no hay ninguna carpeta compartida. Elige una carpeta de este equipo y Atmosphere empezará a guardar sus versiones.",
      }),
      boton("Añadir carpeta compartida…", () => abrirCrear(), "primario"),
    ),
  );
}

function abrirEspacio(id) {
  ir(id, "", true);
}

/** Abre una carpeta (`carpeta` vacía = raíz). `historial`: si cuenta para Atrás. */
async function ir(espacio, carpeta, historial = true) {
  if (historial && exp.espacio && (exp.busca || exp.espacio !== espacio || exp.carpeta !== carpeta)) {
    exp.atras.push(dondeEstoy());
    exp.adelante = [];
  }
  olvidarBusqueda();
  ventana.vista = "explorador";
  marcarLateral();
  exp.espacio = espacio;
  exp.carpeta = carpeta;
  exp.seleccion = null;
  exp.filas = [];
  exp.vista = null;
  exp.abiertas = new Map();
  // Para volver aquí si se cierra la ventana y se abre otra vez (HU-1.48).
  invocar("recordar_sitio", { espacio, carpeta }).catch(() => {});
  await cargarPagina(0);
  actualizarEspacios();
}

/** Lo que guardan Atrás y Adelante: la carpeta y, si se estaba buscando, qué. */
function dondeEstoy() {
  const b = exp.busca;
  return { espacio: exp.espacio, carpeta: exp.carpeta, busca: b ? { texto: b.texto, todo: b.todo } : null };
}

async function volverA(d) {
  await ir(d.espacio, d.carpeta, false);
  if (!d.busca || exp.espacio !== d.espacio || exp.carpeta !== d.carpeta) return;
  document.getElementById("buscar").value = d.busca.texto;
  buscarAhora(d.busca.todo);
}

function atras() {
  const d = exp.atras.pop();
  if (!d) return;
  exp.adelante.push(dondeEstoy());
  volverA(d);
}

function adelante() {
  const d = exp.adelante.pop();
  if (!d) return;
  exp.atras.push(dondeEstoy());
  volverA(d);
}

function subir() {
  if (ventana.vista === "pasado") {
    subirEnPasado();
    return;
  }
  if (!exp.vista || exp.vista.camino.length < 2) return;
  const padre = exp.vista.camino[exp.vista.camino.length - 2];
  ir(exp.espacio, padre.id);
}

/** Pide una página. `desde` 0 sustituye; si no, añade al final. */
async function cargarPagina(desde, cuantos = POR_PAGINA) {
  if (!exp.espacio || exp.cargando) return;
  if (infoEspacio(exp.espacio)?.falta) {
    exp.vista = null;
    exp.filas = [];
    pintarFalta(infoEspacio(exp.espacio));
    pintarBuscador();
    return;
  }
  exp.cargando = true;
  try {
    const v = await invocar("listar", {
      espacio: exp.espacio,
      carpeta: exp.carpeta,
      orden: exp.orden,
      descendente: exp.desc,
      desde,
      cuantos,
      ignorados: exp.ignorados,
    });
    exp.vista = v;
    exp.filas = desde === 0 ? v.filas : exp.filas.concat(v.filas);
    pintarLista();
  } catch (e) {
    exp.vista = null;
    exp.filas = [];
    pintarError(String(e));
  } finally {
    exp.cargando = false;
  }
}

/** Vuelve a pedir lo que se ve (mientras se lee la carpeta, o con F5). `quieto`: sin
 *  perder la posición ni la selección. */
async function recargarLista(quieto = false) {
  if (ventana.vista !== "explorador" || !exp.espacio || exp.cargando) return;
  if (infoEspacio(exp.espacio)?.falta) {
    pintarFalta(infoEspacio(exp.espacio));
    return;
  }
  // Con un nombre a medio escribir, la lista no se repinta sola.
  if (quieto && org.renombrando) return;
  if (exp.busca) {
    await repetirBusqueda();
    return;
  }
  const scroll = document.querySelector(".lista")?.scrollTop || 0;
  const cuantos = Math.max(POR_PAGINA, exp.filas.length);
  exp.cargando = true;
  try {
    const pedir = (desde, n) => invocar("listar", {
      espacio: exp.espacio, carpeta: exp.carpeta, orden: exp.orden, descendente: exp.desc, desde, cuantos: n,
      ignorados: exp.ignorados,
    });
    const v = await pedir(0, Math.min(cuantos, 1000));
    // Con más de 1.000 filas ya cargadas, todas: que la lista no se encoja al refrescarse.
    while (v.filas.length < Math.min(cuantos, v.total)) {
      const mas = await pedir(v.filas.length, Math.min(cuantos - v.filas.length, 1000));
      if (!mas.filas.length) break;
      v.filas.push(...mas.filas);
    }
    exp.vista = v;
    exp.filas = v.filas;
    await recargarAbiertas();
    pintarLista();
    if (quieto) {
      const l = document.querySelector(".lista");
      if (l) l.scrollTop = scroll;
    }
  } catch (e) {
    pintarError(String(e));
  } finally {
    exp.cargando = false;
  }
}

function alternarIgnorados() {
  exp.ignorados = !exp.ignorados;
  pintarMenus();
  if (ventana.vista === "explorador" && exp.espacio) recargarLista(true);
}

function ordenarPor(col) {
  if (exp.orden === col) exp.desc = !exp.desc;
  else {
    exp.orden = col;
    exp.desc = col === "fecha" || col === "tamano";
  }
  exp.filas = [];
  recargarLista();
}

/** Fecha como en el Explorador: «hoy 10:30», «ayer 18:02» o «12/11/2026 9:15». */
function fecha(ms) {
  if (ms === null || ms === undefined) return "—";
  const d = new Date(ms);
  const hora = d.toLocaleTimeString("es-ES", { hour: "numeric", minute: "2-digit" });
  const hoy = new Date();
  const ayer = new Date(hoy.getFullYear(), hoy.getMonth(), hoy.getDate() - 1);
  if (d.toDateString() === hoy.toDateString()) return `hoy ${hora}`;
  if (d.toDateString() === ayer.toDateString()) return `ayer ${hora}`;
  return `${d.toLocaleDateString("es-ES")} ${hora}`;
}

function pintarRuta(camino) {
  const ruta = document.getElementById("ruta");
  if (!camino.length) {
    ruta.textContent = "Ninguna carpeta abierta";
    return;
  }
  const partes = [];
  camino.forEach((t, i) => {
    if (i > 0) partes.push(el("span", { clase: "sep-ruta", texto: "›" }));
    const ultimo = i === camino.length - 1;
    const tramo = ultimo
      ? el("span", { clase: "tramo actual", texto: t.nombre, attrs: { "aria-current": "page" } })
      : boton(t.nombre, () => ir(exp.espacio, t.id), "tramo");
    if (!ultimo && ventana.vista === "explorador") destinoDeArrastre(tramo, () => t.id);
    partes.push(tramo);
  });
  ruta.replaceChildren(...partes);
}

function pintarNavegacion() {
  document.getElementById("nav-atras").disabled = exp.atras.length === 0;
  document.getElementById("nav-adelante").disabled = exp.adelante.length === 0;
  document.getElementById("nav-subir").disabled = !exp.vista || exp.vista.camino.length < 2;
}

/** V-01-E11: franja de la carpeta compartida abierta. */
function pintarFranjaCarpeta() {
  const f = document.getElementById("franja-carpeta");
  if (!f) return;
  const e = infoEspacio(exp.espacio);
  if (e?.anadir?.en_curso) {
    // HU-1.29: lo que se está copiando, con «Cancelar».
    f.hidden = false;
    f.className = "franja-carpeta";
    f.replaceChildren(`Añadiendo «${e.anadir.nombre}»: ${avanceAnadir(e.anadir)} `,
      boton("Cancelar", () => cancelarAnadir(e.id), "boton-texto"));
    return;
  }
  if (e?.freno?.pendientes && e.estado === "listo") {
    // EE-04 (HU-1.39).
    f.hidden = false;
    f.className = "franja-carpeta aviso";
    f.replaceChildren("(!) Freno de seguridad: se han detectado muchos cambios seguidos. ",
      boton("Revisar", () => abrirAprobaciones(e.id), "boton-texto"));
    return;
  }
  if (e?.vigilancia?.sin_espacio && e.estado === "listo") {
    // EE-06 (HU-1.40): no se cierra mientras dure.
    f.hidden = false;
    f.className = "franja-carpeta aviso";
    f.replaceChildren(`(!) Historial en pausa: queda poco espacio en el disco (${tamano(e.vigilancia.libre ?? 0)} libres). Los cambios se registran sin copia. `,
      boton("Ver qué ocupa espacio", () => abrirAjustes("estado"), "boton-texto"));
    return;
  }
  if (e?.estado !== "leyendo" && tandaDe(e)) {
    // HU-1.44: muchos cambios seguidos (descomprimir, copiar una carpeta grande).
    f.hidden = false;
    f.className = "franja-carpeta";
    f.replaceChildren(`${textoTanda(e)} `, boton("Ver detalle", () => abrirTareas(), "boton-texto"));
    return;
  }
  if (!e || e.estado === "listo" || e.estado === "no_disponible" && !e.error) {
    f.hidden = true;
    return;
  }
  f.hidden = false;
  const informativo = ["leyendo", "preparando", "en_pausa"].includes(e.estado);
  f.className = `franja-carpeta ${informativo ? "" : "aviso"}`;
  if (e.estado === "leyendo") {
    f.replaceChildren(`Leyendo la carpeta… ${e.leidos.toLocaleString("es-ES")} elementos`);
  } else if (informativo) {
    f.replaceChildren(
      e.estado === "en_pausa" ? "Preparando el historial (en pausa) " : `Preparando el historial… ${porcentaje(e.preparar)} % `,
      boton("Ver detalle", () => abrirTareas(), "boton-texto"));
  } else {
    f.replaceChildren(`No se puede leer esta carpeta: ${e.error || "motivo desconocido"}`);
  }
}

/** La tanda de cambios en marcha si es grande ([mirados, total]), o `null`. */
function tandaDe(e) {
  const t = e?.vigilancia?.tanda;
  return t && t[1] >= 500 ? t : null;
}

function textoTanda(e) {
  if (!e) return "";
  const [hechos, total] = tandaDe(e);
  return `Recogiendo los cambios de «${e.nombre}»: ${hechos.toLocaleString("es-ES")} de ${total.toLocaleString("es-ES")}`;
}

/** Cabecera común de cada vista (D-82): título, una línea de dónde estás y las acciones a la
 *  derecha. */
function cabeceraVista(titulo, sub, ...acciones) {
  return el("div", { clase: "cabecera-vista" },
    el("div", { clase: "cv-textos" },
      el("h1", { texto: titulo }),
      sub ? el("p", { clase: "cv-sub", texto: sub }) : null),
    acciones.length ? el("div", { clase: "cv-acciones" }, ...acciones) : null);
}

/** Lo que se ve de la carpeta compartida abierta bajo el título del explorador. */
function subtituloExplorador(e, camino) {
  const dentro = camino.slice(1).map((t) => t.nombre);
  const ruta = [e.ruta, ...dentro].join("\\");
  const vg = e.vigilancia;
  return `Guardada en este equipo · ${ruta}${vg?.activa ? " · vigilando los cambios" : ""}`;
}

function pintarLista() {
  const v = exp.vista;
  pintarRuta(v.camino);
  pintarNavegacion();
  pintarBuscador();
  pintarRecuento();
  if (exp.busca?.filas) {
    pintarResultados();
    return;
  }
  const cabecera = el("div", { clase: "fila cabecera", attrs: { role: "row" } },
    ...COLUMNAS.map(([col, titulo, clase]) => {
      if (!col) return el("span", { clase: `celda ${clase}`, texto: titulo, attrs: { role: "columnheader" } });
      const marca = exp.orden === col ? (exp.desc ? " ▼" : " ▲") : "";
      return el("button", {
        clase: `celda ${clase}`,
        type: "button",
        texto: titulo + marca,
        title: `Ordenar por ${titulo.toLowerCase()}`,
        attrs: { role: "columnheader", "aria-sort": exp.orden === col ? (exp.desc ? "descending" : "ascending") : "none" },
        on: { click: () => ordenarPor(col) },
      });
    }));
  const cuerpo = el("div", { clase: "lista", attrs: { role: "rowgroup", tabindex: "0" } });
  if (exp.filas.length === 0) {
    cuerpo.append(el("p", {
      clase: "lista-vacia tenue",
      texto: infoEspacio(exp.espacio)?.estado === "leyendo" && !exp.carpeta
        ? "Leyendo la carpeta…"
        : "Esta carpeta está vacía. Arrastra archivos aquí o usa Añadir.",
    }));
  }
  exp.maxVersiones = exp.filas.reduce((m, f) => Math.max(m, f.versiones || 0), 0);
  for (const { f, nivel } of filasVisibles()) cuerpo.append(filaDeLista(f, nivel));
  if (exp.filas.length < v.total) {
    cuerpo.append(el("p", { clase: "mas tenue", texto: `Cargando… (${exp.filas.length.toLocaleString("es-ES")} de ${v.total.toLocaleString("es-ES")})` }));
  }
  // Páginas al desplazarse (carpetas con miles de elementos).
  cuerpo.addEventListener("scroll", () => {
    if (exp.filas.length < exp.vista.total && cuerpo.scrollTop + cuerpo.clientHeight > cuerpo.scrollHeight - 400) {
      cargarPagina(exp.filas.length);
    }
  });
  teclasYMenu(cuerpo);
  const e = infoEspacio(exp.espacio);
  const titulo = v.camino.length ? v.camino[v.camino.length - 1].nombre : (e?.nombre || "");
  document.getElementById("central").replaceChildren(
    el("div", { clase: "explorador" },
      e ? cabeceraVista(titulo, subtituloExplorador(e, v.camino),
        boton("Ver como estaba", () => abrirPasado(), "secundario", { title: "Ver la carpeta en un momento anterior (Ctrl+Mayús+H)" }),
        boton("Actividad", () => abrirActividad(e.id, carpetaAbierta()), "secundario"),
        boton("Ajustes de la carpeta", () => abrirAjustesCarpeta(e.id, "general"), "secundario")) : null,
      // V-01-E12: la barra de acciones sobre la lista.
      e ? el("div", { clase: "barra-acciones", attrs: { role: "toolbar", "aria-label": "Acciones de la carpeta" } },
        botonAnadir(),
        boton("Nueva carpeta", nuevaCarpeta, "secundario", { title: "Nueva carpeta (Ctrl+Mayús+N)", disabled: !puedeOrganizar() }),
        boton("Renombrar", () => empezarRenombrar(), "secundario", { title: "Renombrar (F2)", disabled: !seleccionOrganizable(), attrs: { "data-necesita": "seleccion" } }),
        boton("Mover a…", moverADialogo, "secundario", { title: "Mover a otra carpeta (Ctrl+Mayús+M)", disabled: !seleccionOrganizable(), attrs: { "data-necesita": "seleccion" } }),
        boton("Enviar a la papelera", enviarAPapelera, "secundario", { title: "Enviar a la papelera (Supr)", disabled: !seleccionOrganizable(), attrs: { "data-necesita": "seleccion" } })) : null,
      el("div", { clase: "franja-carpeta", attrs: { id: "franja-carpeta" } }),
      el("div", { clase: "tabla", attrs: { role: "table", "aria-label": "Contenido de la carpeta" } }, cabecera, cuerpo)));
  pintarFranjaCarpeta();
  pintarPanel();
}

function teclasYMenu(cuerpo) {
  cuerpo.addEventListener("keydown", teclaLista);
  // Con el teclado (Mayús+F10) el aviso llega a la lista: es para lo seleccionado.
  cuerpo.addEventListener("contextmenu", (ev) => {
    const f = ev.button === 2 ? null : filaAccesible();
    contextualExplorador(ev, f, f ? cuerpo.querySelector(`[data-id="${f.id}"]`) : cuerpo);
  });
}

// ── Buscar por nombre (V-01-E10, V-01.c; HU-1.45, D-95) ─────────────────────

/** Lo que se espera tras la última letra antes de buscar. */
const ESPERA_BUSCAR = 120;
let esperaBuscar = null;

function puedeBuscar() {
  const e = infoEspacio(exp.espacio);
  return !!e && !e.falta;
}

/** El nombre de la carpeta abierta. */
function nombreAbierta() {
  const c = exp.vista?.camino;
  return c?.length ? c[c.length - 1].nombre : infoEspacio(exp.espacio)?.nombre || "";
}

function pintarBuscador() {
  const campo = document.getElementById("buscar");
  const puede = puedeBuscar();
  campo.disabled = !puede;
  campo.placeholder = puede ? `Buscar en «${nombreAbierta()}»` : "Buscar";
}

/** Ctrl+F: el buscador de la vista. */
function irABuscar() {
  cerrarMenus();
  const campo = ventana.vista === "papelera" ? document.querySelector(".pap-buscar") : document.getElementById("buscar");
  if (!campo || campo.disabled) return;
  campo.focus();
  campo.select();
}

/** Borra lo que se buscaba sin tocar la lista. */
function olvidarBusqueda() {
  clearTimeout(esperaBuscar);
  exp.busca = null;
  document.getElementById("buscar").value = "";
}

/** Esc: limpia y vuelve a la lista. */
async function dejarDeBuscar() {
  const habia = !!exp.busca;
  olvidarBusqueda();
  if (!habia || ventana.vista !== "explorador") return;
  exp.seleccion = null;
  await recargarLista();
  document.querySelector(".lista")?.focus({ preventScroll: true });
}

function alEscribirBusqueda() {
  clearTimeout(esperaBuscar);
  if (!document.getElementById("buscar").value.trim()) {
    // Se queda en el campo: puede que se vaya a escribir otra cosa.
    if (exp.busca) {
      exp.busca = null;
      exp.seleccion = null;
      if (ventana.vista === "explorador") recargarLista();
    }
    return;
  }
  esperaBuscar = setTimeout(() => buscarAhora(), ESPERA_BUSCAR);
}

/** Busca lo que hay escrito. `todo`: en toda la carpeta compartida, no solo en la abierta. */
async function buscarAhora(todo = exp.busca?.todo ?? false) {
  clearTimeout(esperaBuscar);
  const texto = document.getElementById("buscar").value.trim();
  if (!texto || !puedeBuscar()) return;
  if (ventana.vista !== "explorador") {
    // Desde otra vista, los resultados salen en el explorador.
    ventana.vista = "explorador";
    marcarLateral();
  }
  exp.busca = { ...(exp.busca || {}), texto, todo: todo && !!exp.carpeta, vez: (exp.busca?.vez ?? 0) + 1 };
  exp.seleccion = null;
  await pedirBusqueda(0, POR_PAGINA);
}

/** Pide resultados. `desde` 0 sustituye; si no, añade. Una búsqueda más nueva gana. */
async function pedirBusqueda(desde, cuantos) {
  const b = exp.busca;
  if (!b) return;
  const { vez } = b;
  const vale = () => exp.busca === b && b.vez === vez;
  try {
    let filas = desde ? b.filas : [];
    let r;
    do {
      r = await invocar("buscar", {
        espacio: exp.espacio, carpeta: b.todo ? "" : exp.carpeta, texto: b.texto,
        desde: filas.length, cuantos: Math.min(500, desde + cuantos - filas.length),
      });
      if (!vale()) return;
      filas = filas.concat(r.filas);
    } while (r.filas.length && filas.length < Math.min(desde + cuantos, r.total));
    Object.assign(b, { filas, total: r.total, donde: r.donde });
    if (!exp.vista) {
      // Sin lista debajo (se venía de otra vista): su ruta hace falta para la cabecera.
      exp.vista = await invocar("listar", { espacio: exp.espacio, carpeta: exp.carpeta, orden: exp.orden, descendente: exp.desc, desde: 0, cuantos: 1, ignorados: false });
      if (!vale()) return;
    }
    if (ventana.vista === "explorador") pintarLista();
  } catch (e) {
    if (vale()) pintarError(String(e));
  }
}

/** Lo mismo otra vez, porque algo ha cambiado: sin perder el sitio. */
async function repetirBusqueda() {
  const b = exp.busca;
  const scroll = document.querySelector(".lista")?.scrollTop || 0;
  const enLista = document.activeElement?.classList.contains("lista");
  await pedirBusqueda(0, Math.max(POR_PAGINA, b.filas?.length || 0));
  if (exp.busca !== b) return;
  const l = document.querySelector(".lista");
  if (!l) return;
  l.scrollTop = scroll;
  if (enLista) l.focus({ preventScroll: true });
}

/** Una letra como se compara: sin mayúsculas ni tildes. */
function letraPlana(c, conEne) {
  const s = c.toLowerCase();
  if (s === "ñ") return conEne ? "ñ" : "n";
  return s.normalize("NFD").replace(/\p{M}/gu, "");
}

/** El nombre con lo buscado marcado. Solo es una ayuda para la vista: lo que sale lo decide
 *  el núcleo. */
function conMarcas(nombre, texto) {
  const letras = [...nombre.normalize("NFC")];
  const marcada = letras.map(() => false);
  for (const palabra of texto.normalize("NFC").split(/\s+/).filter((p) => p)) {
    const ene = /ñ/i.test(palabra);
    const p = [...palabra].map((c) => letraPlana(c, ene)).join("");
    if (!p) continue;
    let plano = "";
    const de = [];
    letras.forEach((c, i) => {
      const x = letraPlana(c, ene);
      for (let k = 0; k < x.length; k++) de.push(i);
      plano += x;
    });
    for (let i = plano.indexOf(p); i >= 0; i = plano.indexOf(p, i + 1)) {
      for (let k = i; k < i + p.length; k++) marcada[de[k]] = true;
    }
  }
  const trozos = [];
  letras.forEach((c, i) => {
    const u = trozos[trozos.length - 1];
    if (u && u.si === marcada[i]) u.t += c;
    else trozos.push({ t: c, si: marcada[i] });
  });
  return trozos.map((x) => (x.si ? el("mark", { texto: x.t }) : x.t));
}

/** Abre la carpeta donde está un resultado, con él seleccionado. */
function irASuCarpeta(f) {
  irAlElemento({ espacio: exp.espacio, id: f.id, elemento: f.nombre, seq: 0, tipo: "" });
}

function filaDeResultado(f) {
  const fila = filaDeLista(f, 0);
  const nombre = fila.querySelector(".nombre-fila");
  nombre.replaceChildren(...conMarcas(f.nombre, exp.busca.texto));
  nombre.title = f.nombre;
  const corte = f.ubicacion.lastIndexOf("›") + 1;
  fila.querySelector(".col-estado").replaceWith(el("span", { clase: "celda col-ubicacion" },
    el("button", {
      type: "button",
      clase: "boton-texto",
      title: `Ir a ${f.ubicacion}`,
      attrs: { tabindex: "-1", "aria-label": `Está en ${f.ubicacion}. Ir a esa carpeta` },
      on: { click: (ev) => { ev.stopPropagation(); irASuCarpeta(f); }, dblclick: (ev) => ev.stopPropagation() },
    },
    corte ? el("span", { clase: "ubicacion-delante", texto: f.ubicacion.slice(0, corte) }) : null,
    el("span", { clase: "ubicacion-final", texto: f.ubicacion.slice(corte) }))));
  fila.removeAttribute("aria-level");
  return fila;
}

/** V-01.c. */
function pintarResultados() {
  const b = exp.busca;
  const ampliar = exp.carpeta
    ? b.todo
      ? boton(`Buscar solo en «${nombreAbierta()}»`, () => buscarAhora(false))
      : boton(`Buscar en todo «${infoEspacio(exp.espacio)?.nombre || ""}»`, () => buscarAhora(true))
    : null;
  const cabecera = el("div", { clase: "fila cabecera", attrs: { role: "row" } },
    ...[["Nombre", "col-nombre"], ["Ubicación", "col-ubicacion"], ["Modificado", "col-fecha"], ["Tamaño", "col-tamano"], ["Versiones", "col-versiones"]]
      .map(([titulo, clase]) => el("span", { clase: `celda ${clase}`, texto: titulo, attrs: { role: "columnheader" } })));
  const cuerpo = el("div", { clase: "lista", attrs: { role: "rowgroup", tabindex: "0" } });
  if (!b.filas.length) {
    cuerpo.append(el("p", { clase: "lista-vacia tenue", texto: `No hay nada llamado «${b.texto}» en «${b.donde}».` }));
  }
  exp.maxVersiones = b.filas.reduce((m, f) => Math.max(m, f.versiones || 0), 0);
  for (const f of b.filas) cuerpo.append(filaDeResultado(f));
  if (b.filas.length < b.total) {
    const mas = boton(`Mostrar más (${b.filas.length.toLocaleString("es-ES")} de ${b.total.toLocaleString("es-ES")})`, async () => {
      mas.disabled = true;
      const scroll = cuerpo.scrollTop;
      await pedirBusqueda(b.filas.length, POR_PAGINA);
      const l = document.querySelector(".lista");
      if (l) l.scrollTop = scroll;
    }, "boton-texto");
    cuerpo.append(el("p", { clase: "mas" }, mas));
  }
  teclasYMenu(cuerpo);
  document.getElementById("central").replaceChildren(
    el("div", { clase: "explorador resultados" },
      cabeceraVista(`${cuantos(b.total, "resultado", "resultados")} para «${b.texto}»`,
        `En «${b.donde}» y sus subcarpetas · solo se busca en los nombres`,
        ...[ampliar, boton("Volver a la lista", dejarDeBuscar, "secundario", { title: "Volver a la lista (Esc)" })].filter((x) => x)),
      el("div", { clase: "franja-carpeta", attrs: { id: "franja-carpeta" } }),
      el("div", { clase: "tabla", attrs: { role: "table", "aria-label": "Resultados de la búsqueda" } }, cabecera, cuerpo)));
  pintarFranjaCarpeta();
  pintarPanel();
}

/** V-15-E03: «4 elementos, 1 seleccionado». Fuera de la lista no hay nada que contar. */
function pintarRecuento() {
  const s = document.getElementById("estado-elementos");
  if (ventana.vista !== "explorador" || !exp.vista) {
    s.textContent = "";
    return;
  }
  const n = exp.busca?.filas ? cuantos(exp.busca.total, "resultado", "resultados") : cuantos(exp.vista.total, "elemento", "elementos");
  s.textContent = filaAccesible() ? `${n}, 1 seleccionado` : n;
}

/** Las filas en el orden en que se ven: cada carpeta desplegada, seguida de lo que tiene
 *  dentro (con su nivel), como en el árbol del Explorador. */
function filasVisibles() {
  if (exp.busca?.filas) return exp.busca.filas.map((f) => ({ f, nivel: 0 }));
  const v = [];
  const anadir = (filas, nivel) => {
    for (const f of filas) {
      v.push({ f, nivel });
      const a = exp.abiertas.get(f.id);
      if (a) {
        anadir(a.filas, nivel + 1);
        if (a.cargando) v.push({ f: { id: `cargando-${f.id}`, aviso: "Cargando…" }, nivel: nivel + 1 });
        else if (a.filas.length === 0) v.push({ f: { id: `vacia-${f.id}`, aviso: "Vacía" }, nivel: nivel + 1 });
        else if (a.filas.length < a.total) {
          v.push({ f: { id: `mas-${f.id}`, aviso: `Mostrar más (${a.filas.length.toLocaleString("es-ES")} de ${a.total.toLocaleString("es-ES")})`, mas: f.id }, nivel: nivel + 1 });
        }
      }
    }
  };
  anadir(exp.filas, 0);
  return v;
}

/** Se puede desplegar: carpetas, salvo las ignoradas (su contenido no se ha leído). En los
 *  resultados de una búsqueda, ninguna. */
function desplegable(f) {
  return f.carpeta && !f.ignorado && !exp.busca?.filas;
}

function filaDeLista(f, nivel) {
  const sangria = `nivel-${Math.min(nivel, 12)}`;
  if (f.aviso) {
    return el("div", { clase: `fila fila-aviso ${sangria}`, attrs: { role: "row" } },
      el("span", { clase: "celda col-nombre" },
        el("span", { clase: "flecha" }),
        f.mas
          ? el("button", { type: "button", clase: "boton-texto", texto: f.aviso, on: { click: (ev) => { ev.stopPropagation(); masDentro(f.mas); } } })
          : el("span", { clase: "tenue", texto: f.aviso })));
  }
  const estado = f.ignorado ? (f.regla ? `Ignorado (regla ${f.regla})` : "Ignorado") : f.estado;
  const abierta = exp.abiertas.has(f.id);
  const flecha = desplegable(f)
    ? el("button", {
      type: "button",
      clase: "flecha",
      texto: abierta ? "▾" : "▸",
      title: abierta ? "Plegar" : "Desplegar",
      attrs: { "aria-label": `${abierta ? "Plegar" : "Desplegar"} ${f.nombre}`, tabindex: "-1" },
      on: {
        click: (ev) => { ev.stopPropagation(); seleccionar(f.id); alternarCarpeta(f); },
        dblclick: (ev) => ev.stopPropagation(),
      },
    })
    : el("span", { clase: "flecha", texto: f.carpeta ? "" : "·" });
  const fila = el("div", {
    clase: `fila ${sangria} ${f.carpeta ? "es-carpeta" : ""} ${f.ignorado ? "ignorada" : ""} ${f.id === exp.seleccion ? "seleccionada" : ""} ${org.cortados?.ids.includes(f.id) ? "cortada" : ""}`,
    attrs: {
      role: "row",
      "data-id": f.id,
      "aria-selected": String(f.id === exp.seleccion),
      "aria-level": String(nivel + 1),
      ...(desplegable(f) ? { "aria-expanded": String(abierta) } : {}),
    },
    on: {
      click: () => { if (!arr.soltado) seleccionar(f.id); },
      dblclick: () => abrirFila(f),
      contextmenu: (ev) => contextualExplorador(ev, f, fila),
    },
  },
    el("span", { clase: "celda col-nombre" }, flecha, el("span", { clase: "nombre-fila", texto: f.nombre }),
      f.protegido ? el("span", { clase: "etiqueta protegido", texto: "Protegido" }) : null),
    el("span", { clase: `celda col-estado${f.nombre_no_valido ? " estado-aviso" : ""}`, texto: f.nombre_no_valido ? `(!) ${estado}` : estado, title: estado }),
    el("span", { clase: "celda col-fecha", texto: fecha(f.fecha_ms) }),
    el("span", { clase: "celda col-tamano", texto: f.carpeta ? "—" : tamano(f.tamano) }),
    el("span", { clase: "celda col-versiones" },
      f.versiones ? el("span", { clase: `barra-v ancho-${anchoVersiones(f.versiones)}`, attrs: { "aria-hidden": "true" } }) : null,
      el("span", { texto: f.versiones ? String(f.versiones) : "—" })));
  prepararArrastre(fila, f);
  return fila;
}

/** La barrita de versiones de la lista (propuesta B, D-82): proporcional a la fila con más
 *  versiones de lo que se ve, en pasos de 5 % (la CSP no deja anchos en línea). */
function anchoVersiones(n) {
  const max = Math.max(exp.maxVersiones || 0, n, 1);
  return Math.max(10, Math.round((100 * n / max) / 5) * 5);
}

/** Pinta la lista conservando dónde estaba el desplazamiento. */
function repintarLista() {
  const scroll = document.querySelector(".lista")?.scrollTop || 0;
  pintarLista();
  const l = document.querySelector(".lista");
  if (l) {
    l.scrollTop = scroll;
    l.focus({ preventScroll: true });
  }
}

async function listarDentro(id, desde, cuantos) {
  return invocar("listar", {
    espacio: exp.espacio, carpeta: id, orden: exp.orden, descendente: exp.desc, desde, cuantos,
    ignorados: exp.ignorados,
  });
}

/** Desplegar o plegar una carpeta en la lista (la flecha, o → y ← con el teclado). */
async function alternarCarpeta(f, abrir) {
  if (!desplegable(f)) return;
  const abierta = exp.abiertas.has(f.id);
  if (abrir === undefined) abrir = !abierta;
  if (!abrir) {
    if (!abierta) return;
    // Al plegar se pliega también lo de dentro.
    const plegar = (id) => {
      const a = exp.abiertas.get(id);
      if (!a) return;
      exp.abiertas.delete(id);
      for (const h of a.filas) plegar(h.id);
    };
    plegar(f.id);
    repintarLista();
    return;
  }
  if (abierta) return;
  const espacio = exp.espacio;
  exp.abiertas.set(f.id, { filas: [], total: 0, cargando: true });
  repintarLista();
  try {
    const v = await listarDentro(f.id, 0, POR_PAGINA);
    if (exp.espacio !== espacio || !exp.abiertas.has(f.id)) return;
    exp.abiertas.set(f.id, { filas: v.filas, total: v.total, cargando: false });
  } catch (e) {
    exp.abiertas.delete(f.id);
    mostrarFallo(String(e));
  }
  repintarLista();
}

async function masDentro(id) {
  const a = exp.abiertas.get(id);
  if (!a || a.cargando) return;
  try {
    const v = await listarDentro(id, a.filas.length, POR_PAGINA);
    a.filas = a.filas.concat(v.filas);
    a.total = v.total;
  } catch (e) {
    mostrarFallo(String(e));
  }
  repintarLista();
}

/** Vuelve a pedir lo de dentro de cada carpeta desplegada (al actualizar u ordenar). Las
 *  que ya no existen se pliegan. */
async function recargarAbiertas() {
  for (const [id, a] of [...exp.abiertas]) {
    if (a.cargando) continue;
    try {
      const v = await listarDentro(id, 0, Math.max(POR_PAGINA, a.filas.length));
      a.filas = v.filas;
      a.total = v.total;
    } catch {
      exp.abiertas.delete(id);
    }
  }
}

function pintarError(texto) {
  pintarNavegacion();
  document.getElementById("central").replaceChildren(
    el("div", { clase: "vacio-central" },
      el("h1", { texto: "No se puede abrir esta carpeta" }),
      el("p", { clase: "tenue", texto }),
      boton("Reintentar", () => recargarLista(), "secundario")));
}

function seleccionar(id) {
  exp.seleccion = id;
  const se = !!seleccionOrganizable();
  for (const b of document.querySelectorAll('.barra-acciones [data-necesita="seleccion"]')) b.disabled = !se;
  for (const f of document.querySelectorAll(".lista .fila")) {
    const si = f.dataset.id === id;
    f.classList.toggle("seleccionada", si);
    f.setAttribute("aria-selected", String(si));
    if (si) f.scrollIntoView({ block: "nearest" });
  }
  pintarRecuento();
  pintarPanel();
}

function abrirFila(f) {
  if (f.ignorado) return;
  if (f.carpeta) ir(exp.espacio, f.id);
  else abrirArchivo(exp.espacio, f.id);
}

// ── Abrir archivos (set Q; HU-1.53, ARQ 6.16, D-93) ─────────────────────────

function esMac() {
  return /Mac/i.test(navigator.platform || navigator.userAgent || "");
}

function textoMostrar() {
  return esMac() ? "Mostrar en el Finder" : "Mostrar en el Explorador";
}

/** Lo seleccionado en el explorador, también lo ignorado (se puede mostrar, no abrir). */
function filaAccesible() {
  const f = ventana.vista === "explorador" && exp.seleccion ? filaPorId(exp.seleccion) : null;
  return f && !f.aviso ? f : null;
}

/** Abre el archivo real con su programa (`con`: eligiendo programa). Si es grande y no tiene
 *  copia previa, la primera vez se avisa antes (A-02). */
async function abrirArchivo(espacio, id, con = false) {
  document.getElementById("fallo").hidden = true;
  try {
    let r = await invocar("abrir_archivo", { espacio, id, con, visto: false, noVolver: false });
    if (r.grande) {
      const no = el("input", { attrs: { type: "checkbox", id: "a02-abrir-no-volver" } });
      const g = r.grande;
      const si = await elegirEn("Archivo grande sin copia previa", [
        el("p", {}, el("strong", { texto: `${r.nombre} (${tamano(g.tamano)}) pasa de ${infoUmbral(infoEspacio(espacio))}.` })),
        el("p", { texto: explicacionGrande(new Set([g.tipo]), false) }),
        el("label", { clase: "casilla" }, no, " No volver a avisar en esta carpeta"),
      ], [[null, "Cancelar"], [true, "Abrir", "primario"]]);
      if (!si) return;
      r = await invocar("abrir_archivo", { espacio, id, con, visto: true, noVolver: no.checked });
    }
    decirEnLaBarra(`Abierto «${r.nombre}» con su programa.`);
  } catch (e) {
    mostrarFallo(String(e));
  }
}

/** Su carpeta en el explorador de archivos del sistema, con el elemento seleccionado. Sin
 *  decir cuál: lo seleccionado o, si no hay nada, la carpeta abierta. */
async function mostrarEnExplorador(espacio = exp.espacio, id = filaAccesible()?.id ?? exp.carpeta) {
  if (!espacio) return;
  try {
    await invocar("mostrar_en_el_explorador", { espacio, id: id || "" });
  } catch (e) {
    mostrarFallo(String(e));
  }
}

function teclaLista(ev) {
  const visibles = filasVisibles().filter((x) => !x.f.aviso);
  const i = visibles.findIndex((x) => x.f.id === exp.seleccion);
  const actual = visibles[i];
  if (ev.key === "ArrowDown" || ev.key === "ArrowUp") {
    ev.preventDefault();
    const j = Math.max(0, Math.min(visibles.length - 1, i + (ev.key === "ArrowDown" ? 1 : -1)));
    if (visibles[j]) seleccionar(visibles[j].f.id);
  } else if (ev.key === "ArrowRight" && actual) {
    // Como en el Explorador: → despliega; si ya está desplegada, baja a lo primero de dentro.
    ev.preventDefault();
    if (!desplegable(actual.f)) return;
    if (!exp.abiertas.has(actual.f.id)) alternarCarpeta(actual.f, true);
    else if (visibles[i + 1] && visibles[i + 1].nivel > actual.nivel) seleccionar(visibles[i + 1].f.id);
  } else if (ev.key === "ArrowLeft" && actual) {
    // ← pliega; si ya está plegada (o es un archivo), sube a la carpeta que la contiene.
    ev.preventDefault();
    if (exp.abiertas.has(actual.f.id)) alternarCarpeta(actual.f, false);
    else {
      for (let k = i - 1; k >= 0; k--) {
        if (visibles[k].nivel < actual.nivel) { seleccionar(visibles[k].f.id); break; }
      }
    }
  } else if (ev.key === "Enter" && actual) {
    ev.preventDefault();
    if (!ev.repeat) abrirFila(actual.f);
  } else if (ev.key === "Backspace") {
    ev.preventDefault();
    if (!exp.busca) subir();
  }
}

// ── Organizar: nueva carpeta, renombrar, mover y deshacer (set J; HU-1.23, HU-1.24) ─

const org = {
  cortados: null,     // { espacio, ids, nombres } tras Ctrl+X
  renombrando: null,  // id de la fila con el campo de nombre abierto
  deshacer: null,     // lo que desharía Ctrl+Z: { numero, que }
  turno: Promise.resolve(), // los Ctrl+Z seguidos, de uno en uno
  comprobando: 0,
};

function filaPorId(id) {
  return filasVisibles().map((x) => x.f).find((f) => f.id === id) || null;
}

function puedeOrganizar() {
  const e = infoEspacio(exp.espacio);
  return ventana.vista === "explorador" && !!e && e.estado !== "leyendo" && e.estado !== "no_disponible";
}

/** Lo seleccionado, si se puede renombrar o mover (no lo ignorado ni las filas de aviso). */
function seleccionOrganizable() {
  const f = exp.seleccion ? filaPorId(exp.seleccion) : null;
  return f && !f.aviso && !f.ignorado && puedeOrganizar() ? f : null;
}

/** La carpeta donde está una fila: la desplegada que la contiene, o la abierta. */
function carpetaDe(id) {
  const hallada = exp.busca?.filas?.find((f) => f.id === id);
  if (hallada) return hallada.en;
  for (const [cid, a] of exp.abiertas) if (a.filas.some((f) => f.id === id)) return cid;
  return exp.carpeta;
}

// ── Notificaciones (V-15-E05; HU-1.46, D-95) ────────────────────────────────

const MAX_AVISOS = 3;
const AVISO_MS = 6000;

/** Una notificación abajo a la derecha. `acciones`: [[texto, función]]. `clave`: otra con la
 *  misma la sustituye. `ms` 0: hasta que se cierre con lo que devuelve. No se va mientras se
 *  tiene el ratón o el foco encima, y como mucho hay tres. */
function avisar(texto, { acciones = [], ms = AVISO_MS, clave = "", importante = false } = {}) {
  const zona = document.getElementById("notificaciones");
  let reloj = null;
  const cerrar = () => {
    clearTimeout(reloj);
    n.remove();
  };
  const contar = () => {
    clearTimeout(reloj);
    if (ms) reloj = setTimeout(cerrar, ms);
  };
  const n = el("div", { clase: `notificacion${importante ? " importante" : ""}`, attrs: { "data-clave": clave } },
    el("span", { clase: "notificacion-texto", texto }),
    ...acciones.map(([t, f, titulo]) => boton(t, () => { cerrar(); f(); }, "boton-texto", titulo ? { title: titulo } : {})),
    el("button", { type: "button", clase: "cerrar", texto: "✕", attrs: { "aria-label": "Cerrar el aviso" }, on: { click: cerrar } }));
  for (const ev of ["mouseenter", "focusin"]) n.addEventListener(ev, () => clearTimeout(reloj));
  for (const ev of ["mouseleave", "focusout"]) n.addEventListener(ev, contar);
  if (clave) cerrarAviso(clave);
  // Si no cabe, se va la más antigua que no sea importante.
  while (zona.children.length >= MAX_AVISOS) {
    ([...zona.children].find((x) => !x.classList.contains("importante")) || zona.firstElementChild).remove();
  }
  zona.append(n);
  contar();
  return cerrar;
}

function cerrarAviso(clave) {
  for (const n of [...document.getElementById("notificaciones").children]) {
    if (n.dataset.clave === clave) n.remove();
  }
}

/** Lo que se acaba de hacer, con «Deshacer» si se puede (`numero`, el de esa acción). El
 *  botón deshace esa y no otra, así que solo lo lleva la última. */
function notificar(texto, numero = null) {
  avisar(texto, {
    clave: numero ? "deshacer" : "",
    acciones: numero ? [["Deshacer", () => deshacer(numero), "Deshacer (Ctrl+Z)"]] : [],
  });
}

function corto(texto, n) {
  return texto.length > n ? `${texto.slice(0, n - 1)}…` : texto;
}

function ponerPorDeshacer(d) {
  if (org.deshacer?.numero === d?.numero) return;
  org.deshacer = d;
  pintarMenus();
}

/** «Guardada la versión 8 de informe.md»: de lo que se abrió desde Atmosphere. */
function avisarVersion(v) {
  avisar(v.conservada
    ? `Guardada la versión ${v.version} de «${v.nombre}».`
    : `«${v.nombre}» ha cambiado: es la versión ${v.version}, sin copia de su contenido.`, {
    clave: `version-${v.id}`,
    acciones: [["Ver el historial", () => abrirHistorial(v.espacio, v.id)]],
  });
}

/** Se ha pulsado una notificación de Windows (la llama el núcleo). */
function irDesdeAviso(tipo, espacio) {
  if (!document.getElementById("asistente").hidden) return;
  if (tipo === "freno") abrirAprobaciones(espacio);
  else if (tipo === "irrecuperable") abrirActividad(espacio);
  else if (tipo === "poco_espacio") abrirAjustes("estado");
  else if (tipo === "tareas") abrirTareas();
}

// ── La barra de estado y los indicadores (V-15-E02, E03; HU-1.46) ───────────

const barra = { dicho: null, reloj: null, poco: undefined };

/** Algo breve en el sitio de la tarea en curso. */
function decirEnLaBarra(texto) {
  barra.dicho = texto;
  clearTimeout(barra.reloj);
  barra.reloj = setTimeout(() => {
    barra.dicho = null;
    pintarMarco();
  }, 4000);
  pintarMarco();
}

function pintarMarco() {
  const m = exp.marco;
  if (!m) return;
  const t = m.tarea;
  const texto = (x) => el("span", { clase: "tarea-texto", texto: x });
  document.getElementById("estado-tarea").replaceChildren(...(barra.dicho ? [texto(barra.dicho)]
    : !t ? []
    : [texto(t.texto),
      ...(t.porcentaje === null ? [] : [el("span", { clase: "barra-mini", attrs: { "aria-hidden": "true" } },
        el("span", { clase: `ancho-${Math.round(t.porcentaje / 5) * 5}` }))]),
      ...(m.en_curso > 1 ? [el("span", { texto: `y ${m.en_curso - 1} más` })] : [])]));
  for (const id of ["indicador-cuenta", "tareas-cuenta"]) {
    const c = document.getElementById(id);
    c.textContent = String(m.en_curso);
    c.hidden = m.en_curso === 0;
  }
  document.getElementById("indicador-tareas").setAttribute("aria-label", `Tareas y transferencias: ${m.en_curso} en curso`);
  // El anillo: el avance de la tarea que se cuenta o, si no se sabe, que algo se mueve.
  const anillo = document.getElementById("indicador-anillo");
  anillo.toggleAttribute("hidden", !t);
  anillo.classList.toggle("girando", !!t && t.porcentaje === null);
  document.getElementById("anillo-avance").setAttribute("stroke-dasharray", `${t?.porcentaje ?? 25} 100`);
  for (const id of ["indicador-aprobaciones-cuenta", "aprobaciones-cuenta"]) {
    const c = document.getElementById(id);
    c.textContent = String(m.aprobaciones);
    c.hidden = m.aprobaciones === 0;
  }
  const enPalabras = m.aprobaciones ? `Aprobaciones: ${cuantos(m.aprobaciones, "pendiente", "pendientes")}` : "Aprobaciones";
  for (const id of ["ir-aprobaciones", "indicador-aprobaciones"]) document.getElementById(id).setAttribute("aria-label", enPalabras);
  const d = m.disco;
  if (d) pintarLibre(d.nombre, d.libre, d.poco);
  else document.getElementById("estado-espacio").textContent = "";
  // La franja de aviso sale y se va cuando cambia lo que la causa (A-11).
  const poco = exp.espacios.map((e) => (e.vigilancia?.sin_espacio ? 1 : 0)).join("");
  if (barra.poco !== undefined && barra.poco !== poco) {
    actualizarAvisos();
    actualizarEstado();
  }
  barra.poco = poco;
}

function pintarLibre(disco, libre, poco) {
  const s = document.getElementById("estado-espacio");
  s.textContent = `${poco ? "(!) " : ""}${disco ? `${disco} ` : ""}${tamano(libre)} libres`;
  s.classList.toggle("estado-poco", !!poco);
}

async function trasOrganizar(r, elegir = true) {
  if (r.aviso) notificar(r.aviso, r.numero);
  await recargarLista(true);
  if (elegir && r.ids.length && filaPorId(r.ids[0])) seleccionar(r.ids[0]);
  pintarMenus();
  actualizarEspacios();
}

/** «Nueva carpeta» (Ctrl+Mayús+N): se crea con un nombre libre y se abre para escribir el
 *  suyo, como en el Explorador. */
async function nuevaCarpeta() {
  // En los resultados no se vería dónde queda.
  if (exp.busca) await dejarDeBuscar();
  if (!puedeOrganizar()) return;
  const usados = new Set(exp.filas.map((f) => f.nombre.toLocaleLowerCase("es")));
  let nombre = "Nueva carpeta";
  for (let n = 2; usados.has(nombre.toLocaleLowerCase("es")); n++) nombre = `Nueva carpeta (${n})`;
  try {
    const r = await invocar("nueva_carpeta", { espacio: exp.espacio, carpeta: exp.carpeta, nombre });
    await trasOrganizar(r);
    if (r.ids[0]) empezarRenombrar(r.ids[0]);
  } catch (e) {
    mostrarFallo(String(e));
  }
}

/** Renombrar (F2): el nombre se edita en la fila. Si no vale, el error sale debajo y no se
 *  puede confirmar (A-12); Intro confirma y Esc cancela. */
function empezarRenombrar(id = exp.seleccion) {
  const f = id ? filaPorId(id) : null;
  if (!f || f.aviso || f.ignorado || !puedeOrganizar() || org.renombrando) return;
  const fila = [...document.querySelectorAll(".lista .fila")].find((x) => x.dataset.id === id);
  const nombreEl = fila?.querySelector(".nombre-fila");
  if (!nombreEl) return;
  org.renombrando = id;
  fila.classList.add("renombrando");
  const error = el("div", { clase: "error-nombre", attrs: { id: "error-nombre", role: "alert" } });
  error.hidden = true;
  const campo = el("input", {
    type: "text",
    clase: "campo-nombre",
    attrs: { "aria-label": `Nombre nuevo de «${f.nombre}»`, "aria-describedby": "error-nombre", spellcheck: "false", autocomplete: "off" },
  });
  campo.value = f.nombre;
  let valido = true;
  let terminado = false;
  const comprobar = async () => {
    const n = ++org.comprobando;
    const nombre = campo.value;
    if (nombre === f.nombre) {
      valido = true;
      error.hidden = true;
      campo.removeAttribute("aria-invalid");
      return;
    }
    let r = null;
    try {
      r = await invocar("comprobar_nombre", { espacio: exp.espacio, carpeta: carpetaDe(id), elemento: id, nombre });
    } catch (e) {
      r = { error: String(e), propuesta: null };
    }
    if (n !== org.comprobando || terminado) return;
    valido = !r;
    campo.setAttribute("aria-invalid", String(!valido));
    if (!r) {
      error.hidden = true;
      return;
    }
    error.replaceChildren(...[el("span", { texto: r.error }),
      r.propuesta ? boton(`Usar «${r.propuesta}»`, () => { campo.value = r.propuesta; campo.focus(); comprobar(); }, "boton-texto") : null,
    ].filter((x) => x));
    error.hidden = false;
  };
  const acabar = async (guardar) => {
    if (terminado) return;
    if (guardar) {
      await comprobar();
      if (!valido) {
        campo.focus();
        return;
      }
    }
    terminado = true;
    org.renombrando = null;
    const nombre = campo.value;
    if (!guardar || nombre === f.nombre) {
      repintarLista();
      return;
    }
    try {
      const r = await invocar("renombrar", { espacio: exp.espacio, id, nombre });
      await trasOrganizar(r);
    } catch (e) {
      mostrarFallo(String(e));
      repintarLista();
    }
  };
  campo.addEventListener("input", comprobar);
  campo.addEventListener("keydown", (ev) => {
    ev.stopPropagation();
    if (ev.key === "Enter") { ev.preventDefault(); acabar(true); }
    else if (ev.key === "Escape") { ev.preventDefault(); acabar(false); }
  });
  campo.addEventListener("click", (ev) => ev.stopPropagation());
  campo.addEventListener("dblclick", (ev) => ev.stopPropagation());
  // Al salir del campo se guarda si vale; si no, sigue abierto con su error (A-12).
  campo.addEventListener("blur", () => { if (!terminado && valido) acabar(true); });
  nombreEl.replaceWith(campo);
  fila.append(error);
  campo.focus();
  // Como en el Explorador: se selecciona el nombre sin la extensión.
  const punto = f.carpeta ? -1 : f.nombre.lastIndexOf(".");
  campo.setSelectionRange(0, punto > 0 ? punto : f.nombre.length);
}

/** Mueve `ids` a la carpeta `destino` ("" = raíz). */
async function moverA(ids, destino) {
  if (!ids.length || !puedeOrganizar()) return;
  try {
    const espacio = exp.espacio;
    const hay = await invocar("para_mover", { espacio, ids, destino });
    if (hay.length && !await confirmarProtegido(hay, "moverlo", "Mover")) return;
    const r = await invocar("mover", { espacio, ids, destino, protegidos: hay.length > 0 });
    await trasOrganizar(r);
  } catch (e) {
    mostrarFallo(String(e));
  }
}

/** Ctrl+X: se marca para mover; Ctrl+V lo trae a la carpeta abierta (o a la carpeta
 *  seleccionada, si lo es). */
function cortar() {
  const f = seleccionOrganizable();
  if (!f) return;
  org.cortados = { espacio: exp.espacio, ids: [f.id], nombres: [f.nombre] };
  for (const x of document.querySelectorAll(".lista .fila")) x.classList.toggle("cortada", x.dataset.id === f.id);
  notificar(`«${f.nombre}» preparado para mover: abre la carpeta de destino y pega (Ctrl+V).`);
  pintarMenus();
}

async function pegar() {
  const c = org.cortados;
  if (!c || c.espacio !== exp.espacio || !puedeOrganizar()) return;
  const sel = exp.seleccion ? filaPorId(exp.seleccion) : null;
  const destino = sel && sel.carpeta && !sel.ignorado && !c.ids.includes(sel.id) ? sel.id : exp.carpeta;
  org.cortados = null;
  await moverA(c.ids, destino);
}

/** Ctrl+Z (V-15-E05, HU-1.47): deshace la última acción de esta sesión, o la `numero` si es
 *  la última. Se puede pulsar varias veces seguidas: va de una en una. */
function deshacer(numero = null) {
  org.turno = org.turno.then(() => deshacerUna(numero));
  return org.turno;
}

async function deshacerUna(numero) {
  const que = org.deshacer?.que;
  try {
    const r = await invocar("deshacer", { numero });
    if (!r) {
      decirEnLaBarra("No hay nada que deshacer.");
      return;
    }
    cerrarAviso("deshacer");
    await actualizarEspacios();
    if (ventana.vista === "explorador") await trasOrganizar(r);
    else {
      notificar(r.aviso);
      if (ventana.vista === "papelera") await cargarPapelera();
      else if (ventana.vista === "historial") await recargarHistorial();
    }
  } catch (e) {
    cerrarAviso("deshacer");
    await actualizarEspacios();
    dialogo("No se ha deshecho", ...(que && !numero ? [el("p", {}, el("strong", { texto: `${que[0].toUpperCase()}${que.slice(1)}` }))] : []),
      el("p", { texto: String(e) }));
  }
}

/** «Mover a…» (Ctrl+Mayús+M): elegir la carpeta de destino recorriendo las carpetas. */
async function moverADialogo() {
  const f = seleccionOrganizable();
  if (!f) return;
  const espacio = exp.espacio;
  const e = infoEspacio(espacio);
  // Se empieza en la carpeta donde está.
  let camino = exp.vista ? exp.vista.camino.map((t) => ({ id: t.id, nombre: t.nombre })) : [{ id: "", nombre: e.nombre }];
  const lista = el("div", { clase: "mover-lista", attrs: { role: "listbox", "aria-label": "Carpetas" } });
  const donde = el("p", { clase: "tenue" });
  const aqui = boton("Mover aquí", () => {}, "primario");
  const pintar = async () => {
    const actual = camino[camino.length - 1];
    donde.textContent = `Destino: ${camino.map((t) => t.nombre).join(" › ")}`;
    aqui.disabled = actual.id === carpetaDe(f.id) || camino.some((t) => t.id === f.id);
    let v;
    try {
      v = await invocar("listar", { espacio, carpeta: actual.id, orden: "nombre", descendente: false, desde: 0, cuantos: 500, ignorados: false });
    } catch (err) {
      lista.replaceChildren(el("p", { clase: "mensaje-error", texto: String(err) }));
      return;
    }
    const carpetas = v.filas.filter((x) => x.carpeta && x.id !== f.id);
    lista.replaceChildren(...[
      camino.length > 1 ? boton("↑ Subir", () => { camino.pop(); pintar(); }, "mover-carpeta") : null,
      ...carpetas.map((x) => boton(`▸ ${x.nombre}`, () => { camino.push({ id: x.id, nombre: x.nombre }); pintar(); }, "mover-carpeta", { title: `Entrar en «${x.nombre}»` })),
      carpetas.length ? null : el("p", { clase: "tenue", texto: "No hay carpetas dentro." }),
    ].filter((x) => x));
  };
  aqui.addEventListener("click", () => {
    const destino = camino[camino.length - 1].id;
    cerrarDialogo();
    moverA([f.id], destino);
  });
  dialogo(`Mover «${f.nombre}» a…`, donde, lista,
    el("div", { clase: "asistente-botones" }, boton("Cancelar", cerrarDialogo, "secundario"), aqui));
  document.getElementById("dialogo-cerrar").hidden = true;
  await pintar();
  lista.querySelector("button")?.focus();
}

// Arrastrar y soltar dentro de la carpeta compartida: sobre una carpeta de la lista, un tramo
// de la ruta o la carpeta compartida en la barra lateral. Va con eventos del puntero, no con
// el arrastre de HTML5: en Windows, recibir archivos del Explorador (V-01-E18) ocupa el
// arrastre del sistema y el de HTML5 deja de funcionar dentro de la ventana (`D-87`).
const arr = {
  desde: null,    // { ids, nombre, x, y } con el botón pulsado
  activo: false,  // ya se ha movido lo suficiente
  sobre: null,    // el elemento marcado como destino
  soltado: false, // acaba de terminar uno: el clic que viene después no cuenta
};
/** elemento → { destino(), admite(ids), espacio } */
const destinos = new WeakMap();

function prepararArrastre(fila, f) {
  if (f.aviso || f.ignorado) return;
  fila.addEventListener("pointerdown", (ev) => {
    if (ev.button !== 0 || !puedeOrganizar() || org.renombrando || ev.target.closest("button, input")) return;
    arr.desde = { ids: [f.id], nombre: f.nombre, x: ev.clientX, y: ev.clientY };
  });
  if (desplegable(f)) destinoDeArrastre(fila, () => f.id, (ids) => !ids.includes(f.id));
}

function destinoDeArrastre(elemento, destino, admite = () => true, espacio = exp.espacio) {
  destinos.set(elemento, { destino, admite, espacio });
}

/** El destino que hay en ese punto de la ventana, y su elemento. */
function destinoEn(x, y) {
  for (let e = document.elementFromPoint(x, y); e; e = e.parentElement) {
    if (destinos.has(e)) return { elemento: e, ...destinos.get(e) };
  }
  return null;
}

function marcarDestino(elemento) {
  if (arr.sobre === elemento) return;
  arr.sobre?.classList.remove("destino");
  arr.sobre = elemento;
  elemento?.classList.add("destino");
}

/** Lo que se arrastra o dónde caería, abajo en el centro (sin estilos en línea: ARQ 9.8). */
function etiquetaArrastre(texto) {
  const g = document.getElementById("arrastre");
  g.hidden = !texto;
  if (!texto) return;
  g.textContent = texto;
}

function acabarArrastre() {
  arr.desde = null;
  arr.activo = false;
  marcarDestino(null);
  etiquetaArrastre("");
  document.body.classList.remove("arrastrando-fila");
}

function moverArrastre(ev) {
  if (!arr.desde) return;
  if (!arr.activo) {
    if (Math.hypot(ev.clientX - arr.desde.x, ev.clientY - arr.desde.y) < 6) return;
    arr.activo = true;
    document.body.classList.add("arrastrando-fila");
    seleccionar(arr.desde.ids[0]);
  }
  const d = destinoEn(ev.clientX, ev.clientY);
  const vale = d && d.espacio === exp.espacio && d.admite(arr.desde.ids);
  marcarDestino(vale ? d.elemento : null);
  etiquetaArrastre(vale ? `Mover «${arr.desde.nombre}» aquí` : `«${arr.desde.nombre}»: llévalo a una carpeta`);
}

function soltarArrastre(ev) {
  const { desde, activo } = arr;
  const d = activo ? destinoEn(ev.clientX, ev.clientY) : null;
  acabarArrastre();
  if (!activo) return;
  arr.soltado = true;
  setTimeout(() => { arr.soltado = false; }, 0);
  if (d && d.espacio === exp.espacio && d.admite(desde.ids)) moverA(desde.ids, d.destino());
}

// ── Añadir archivos y carpetas (set M; HU-1.29, HU-1.30, HU-1.31) ──────────

const ana = {
  tandas: new Map(), // espacio → tandas terminadas ya vistas
  preparando: false,
};

/** Algo tapa el explorador: no se puede soltar nada. */
function ventanaTapada() {
  return ["asistente", "crear", "dialogo"].some((id) => !document.getElementById(id).hidden);
}

/** Lo que se arrastra desde el Explorador de Windows (V-01-E18). La llama el núcleo, que se
 *  queda con las rutas: aquí solo llegan el sitio y cuántos elementos son. */
function arrastreDeFuera(que, x, y, cuantosSon) {
  if (que === "entra") ana.cuantos = cuantosSon;
  const marca = document.querySelector(".explorador");
  let destino = null;
  if (que !== "sale" && !ventanaTapada() && !ana.preparando) {
    const d = destinoEn(x, y);
    if (d) {
      const nombre = d.elemento.querySelector(".nombre-fila, .nombre-espacio")?.textContent || d.elemento.textContent;
      destino = { elemento: d.elemento, espacio: d.espacio, carpeta: d.destino(), nombre };
    } else if (puedeOrganizar() && exp.vista && marca?.contains(document.elementFromPoint(x, y))) {
      destino = { elemento: null, espacio: exp.espacio, carpeta: exp.carpeta, nombre: exp.vista.camino.at(-1)?.nombre };
    }
  }
  const sigue = destino && que !== "suelta";
  marcarDestino(sigue ? destino.elemento : null);
  marca?.classList.toggle("soltar-aqui", !!sigue && !destino.elemento);
  etiquetaArrastre(sigue ? `Suelta para añadir a «${destino.nombre}»` : "");
  if (que === "suelta" && destino) {
    prepararAnadir(() => invocar("anadir_soltado", { espacio: destino.espacio, carpeta: destino.carpeta }));
  }
}

/** «Añadir ▾» (Ctrl+U): en la carpeta abierta. */
function anadirElegir(carpetas) {
  if (!puedeOrganizar()) return;
  prepararAnadir(() => invocar("anadir_elegir", { espacio: exp.espacio, carpeta: exp.carpeta, carpetas }), false);
}

/** Pide el plan con `pedir` y sigue con las preguntas. */
async function prepararAnadir(pedir, decirlo = true) {
  if (ana.preparando) return;
  ana.preparando = true;
  // Mirar muchos archivos puede tardar: se dice, y se puede dejar.
  const espera = decirlo ? setTimeout(() => {
    avisar("Mirando lo que vas a añadir…", { ms: 0, clave: "mirando", acciones: [["Cancelar", () => invocar("anadir_olvidar")]] });
  }, 700) : null;
  try {
    const plan = await pedir();
    clearTimeout(espera);
    cerrarAviso("mirando");
    if (plan) await preguntarAnadir(plan);
  } catch (e) {
    cerrarAviso("mirando");
    if (String(e) !== "Cancelado.") mostrarFallo(String(e));
  } finally {
    clearTimeout(espera);
    ana.preparando = false;
  }
}

/** Un diálogo con varias respuestas: [[valor, texto, clase]]. Cerrar o Esc devuelve null. */
function elegirEn(titulo, contenido, respuestas) {
  return new Promise((resolver) => {
    let hecho = false;
    const fin = (v) => {
      if (hecho) return;
      hecho = true;
      alCerrarDialogo = null;
      cerrarDialogo();
      resolver(v);
    };
    const botones = respuestas.map(([v, texto, clase]) => boton(texto, () => fin(v), clase || "secundario"));
    dialogo(titulo, ...contenido, el("div", { clase: "asistente-botones" }, ...botones));
    document.getElementById("dialogo-cerrar").hidden = true;
    alCerrarDialogo = () => fin(null);
    (botones.find((b) => b.classList.contains("primario")) || botones[0]).focus();
  });
}

/** Todo lo que hay que preguntar antes de copiar. Nada cambia hasta el final. */
async function preguntarAnadir(plan) {
  const dejar = () => invocar("anadir_olvidar");
  if (plan.total_corregidos || plan.total_omitidos) {
    plan = await preguntarNombres(plan);
    if (!plan) return dejar();
  }
  if (plan.nada) {
    if (plan.iguales) notificar(`${plan.iguales === 1 ? "Ya estaba aquí" : "Ya estaban aquí"}: no se ha añadido nada.`);
    return dejar();
  }
  if (!plan.cabe) {
    const queda = Math.max(0, plan.libre - plan.reserva);
    await elegirEn("No cabe", [el("p", { texto: `Hacen falta ${tamano(plan.bytes)} y quedan ${tamano(queda)} libres sin contar el espacio reservado (${tamano(plan.reserva)}).` })],
      [[null, "Cancelar", "primario"]]);
    return dejar();
  }
  const respuestas = await preguntarChoques(plan);
  if (!respuestas) return dejar();
  let noAvisar = false;
  if (plan.avisar) {
    const no = el("input", { attrs: { type: "checkbox" } });
    const que = plan.nombre ? `«${plan.nombre}»` : cuantos(plan.archivos, "archivo", "archivos");
    const si = await elegirEn("Archivo grande", [
      el("p", {}, "Vas a copiar ", el("strong", { texto: `${que} (${tamano(plan.bytes)})` }), `. Tardará unos ${duracion(Math.max(1, plan.segundos))} en este disco${plan.libre === null ? "" : `, donde hay ${tamano(plan.libre)} libres`}.`),
      el("p", { texto: "Puedes seguir usando Atmosphere mientras tanto; lo verás en Tareas." }),
      el("label", { clase: "casilla" }, no, " No volver a avisar en esta carpeta"),
    ], [[null, "Cancelar"], [true, "Continuar", "primario"]]);
    if (!si) return dejar();
    noAvisar = no.checked;
  }
  const hay = plan.choques.filter((c, i) => respuestas[i] === "sustituir" && c.protegido !== null && c.protegido !== undefined).map((c) => `${c.actual.carpeta} › ${c.actual.nombre}`);
  if (hay.length && !await confirmarProtegido(hay, "sustituirlo", "Sustituir")) return dejar();
  await invocar("anadir_confirmar", { plan: plan.n, respuestas, noAvisar, protegidos: hay.length > 0 });
  actualizarEspacios();
}

/** A-12 al añadir: los nombres que cambian (se pueden escribir otros) y lo que no se añade.
 *  Devuelve el plan con el que seguir, o null. */
async function preguntarNombres(plan) {
  let error = "";
  for (;;) {
    const contenido = [];
    const campos = [];
    if (plan.total_corregidos) {
      contenido.push(el("p", { texto: `${cuantos(plan.total_corregidos, "elemento tiene un nombre que no vale en otros equipos o que ya está en uso. Se añadirá con este:", "elementos tienen nombres que no valen en otros equipos o que ya están en uso. Se añadirán con estos:")}` }));
      contenido.push(el("div", { clase: "nombres-nuevos" }, ...plan.corregidos.map((c) => {
        const campo = el("input", { type: "text", clase: "campo-nombre", attrs: { "aria-label": `Nombre nuevo de «${c.original}»`, spellcheck: "false" } });
        campo.value = c.nombre;
        campos.push([c, campo]);
        return el("div", { clase: "nombre-nuevo" }, el("span", { clase: "nombre-original", texto: c.original, title: c.original }), el("span", { texto: "→" }), campo);
      })));
      if (plan.total_corregidos > plan.corregidos.length) contenido.push(el("p", { clase: "tenue", texto: `y ${(plan.total_corregidos - plan.corregidos.length).toLocaleString("es-ES")} más` }));
    }
    if (plan.total_omitidos) {
      contenido.push(el("p", { texto: `No se ${plan.total_omitidos === 1 ? "añadirá" : "añadirán"} ${cuantos(plan.total_omitidos, "elemento", "elementos")}:` }),
        el("ul", { clase: "lista-grandes" }, ...plan.omitidos.slice(0, 5).map((o) => el("li", { texto: `${o.ruta}: ${o.motivo}` })),
          ...(plan.total_omitidos > 5 ? [el("li", { clase: "tenue", texto: `y ${(plan.total_omitidos - 5).toLocaleString("es-ES")} más` })] : [])));
    }
    if (error) contenido.push(el("p", { clase: "mensaje-error", texto: error, attrs: { role: "alert" } }));
    const queda = plan.archivos > 0 || !plan.nada;
    const si = await elegirEn(plan.total_corregidos ? "Nombres que cambian" : "No todo se puede añadir", contenido,
      queda ? [[null, "Cancelar"], [true, plan.total_corregidos ? "Añadir con estos nombres" : "Añadir lo demás", "primario"]] : [[null, "Cerrar", "primario"]]);
    if (!si) return null;
    const cambiados = campos.filter(([c, campo]) => campo.value !== c.nombre);
    if (!cambiados.length) return plan;
    try {
      const nombres = Object.fromEntries(campos.map(([c, campo]) => [c.original, campo.value]));
      const nuevo = await invocar("anadir_nombres", { plan: plan.n, nombres });
      const pedido = nuevo.corregidos.every((c) => nombres[c.original] === undefined || nombres[c.original] === c.nombre);
      plan = nuevo;
      if (pedido) return plan;
      error = "Alguno de esos nombres ya está en uso: se propone otro.";
    } catch (e) {
      error = String(e);
    }
  }
}

/** A-04 y A-05, una por una, con «aplicar a los siguientes». Devuelve las respuestas en
 *  orden, o null si se cancela todo. */
async function preguntarChoques(plan) {
  const respuestas = new Array(plan.choques.length).fill(null);
  for (let i = 0; i < plan.choques.length; i++) {
    if (respuestas[i]) continue;
    const c = plan.choques[i];
    const siguientes = plan.choques.map((x, k) => k).filter((k) => k > i && !respuestas[k] && plan.choques[k].tipo === c.tipo);
    const todas = el("input", { attrs: { type: "checkbox" } });
    const r = await elegirEn(...textoChoque(plan, i, siguientes.length, todas));
    if (!r) return null;
    respuestas[i] = r;
    if (todas.checked) {
      // Solo donde esa respuesta se puede dar; lo demás se sigue preguntando.
      for (const k of siguientes) if (plan.choques[k].opciones.includes(r)) respuestas[k] = r;
    }
  }
  return respuestas;
}

/** [título, contenido, botones] de un choque. */
function textoChoque(plan, i, siguientes, todas) {
  const c = plan.choques[i];
  const varios = plan.archivos > 1;
  const lado = (titulo, x, nuevo) => {
    const marco = el("div", { clase: "miniatura", attrs: { "aria-hidden": "true" } });
    invocar("anadir_miniatura", { plan: plan.n, choque: i, nuevo }).then((datos) => {
      if (!datos) return;
      const img = el("img", { attrs: { alt: "" } });
      img.addEventListener("load", () => marco.replaceChildren(img));
      img.src = datos;
    }).catch(() => {});
    marco.append(el("span", { texto: (x.nombre.split(".").length > 1 ? x.nombre.split(".").pop() : "archivo").slice(0, 6) }));
    return el("div", { clase: "lado-choque" }, el("p", { clase: "lado-titulo", texto: titulo }), marco,
      el("p", { clase: "lado-nombre", texto: x.nombre, title: x.nombre }),
      el("p", { clase: "tenue", texto: `${tamano(x.tamano)} · ${fecha(x.fecha_ms)}` }));
  };
  const contenido = [];
  const botones = [[null, varios ? "Cancelar todo" : "Cancelar"]];
  if (c.tipo === "nombre") {
    contenido.push(el("p", {}, "Ya hay un archivo llamado ", el("strong", { texto: c.actual.nombre }), ` en ${c.actual.carpeta} y es distinto.`),
      el("div", { clase: "choque" }, lado("El que ya está", c.actual, false), lado("El que añades", c.nuevo, true)));
    const notas = [];
    if (c.opciones.includes("sustituir")) notas.push(c.como_version ? "Sustituir: el que ya está queda como versión anterior en su historial." : "Sustituir: el que ya está irá a la papelera.");
    notas.push(`Conservar ambos: el que añades se llamará «${c.propuesta}».`);
    contenido.push(...notas.map((texto) => el("p", { clase: "tenue", texto })));
    if (varios) botones.push(["omitir", "No añadir este"]);
    if (c.opciones.includes("sustituir")) botones.push(["sustituir", "Sustituir"]);
    botones.push(["conservar", "Conservar ambos", "primario"]);
  } else {
    contenido.push(el("p", {}, "El contenido de ", el("strong", { texto: c.nuevo.nombre }),
      c.de_esta_tanda ? " es el mismo que el de otro que estás añadiendo: " : " ya está en esta carpeta compartida como ",
      el("strong", { texto: `${c.actual.carpeta} › ${c.actual.nombre}` }), "."),
      el("div", { clase: "choque" }, lado(c.de_esta_tanda ? "El otro" : "El que ya está", c.actual, false), lado("El que añades", c.nuevo, true)));
    if (c.opciones.includes("renombrar")) contenido.push(el("p", { clase: "tenue", texto: `Renombrar el que está: «${c.actual.nombre}» pasará a llamarse «${c.nuevo.nombre}», sin moverse. No se copia nada.` }));
    botones.push(["conservar", "Conservar ambos"]);
    if (c.opciones.includes("renombrar")) botones.push(["renombrar", "Renombrar el que está"]);
    botones.push(["omitir", "No añadirlo", "primario"]);
  }
  if (siguientes) contenido.push(el("label", { clase: "casilla" }, todas, siguientes === 1 ? " Aplicar también al siguiente" : ` Aplicar a los ${siguientes} siguientes`));
  return [c.tipo === "nombre" ? "Ya hay un archivo con este nombre" : "Este archivo ya está aquí", contenido, botones];
}

function porcentajeAnadir(a) {
  return a.total ? Math.min(100, Math.floor((100 * a.hechos) / a.total)) : 0;
}

/** El avance en una línea («3 de 20 archivos · 40 %»). */
function avanceAnadir(a) {
  return `${a.hechos_archivos.toLocaleString("es-ES")} de ${cuantos(a.total_archivos, "archivo", "archivos")} · ${tamano(a.hechos)} de ${tamano(a.total)} · ${porcentajeAnadir(a)} %`;
}

async function cancelarAnadir(espacio) {
  try {
    await invocar("anadir_cancelar", { espacio });
  } catch (e) {
    mostrarFallo(String(e));
  }
  actualizarEspacios();
}

/** Al terminar una tanda: la notificación y, si algo no se pudo, la lista. */
async function revisarAnadidos() {
  for (const e of exp.espacios) {
    const a = e.anadir;
    if (!a) continue;
    const vistas = ana.tandas.get(e.id) ?? 0;
    ana.tandas.set(e.id, a.tandas);
    if (a.tandas <= vistas || !a.ultima) continue;
    const u = a.ultima;
    notificar(u.aviso, u.numero);
    if (e.id === exp.espacio && ventana.vista === "explorador") {
      await recargarLista(true);
      if (u.id && filaPorId(u.id)) seleccionar(u.id);
    }
    if (ventana.vista === "pasado" && e.id === pas.espacio) cargarPasado(0);
    if (u.del_pasado) {
      // HU-1.35: lo que no se incluyó, al terminar.
      if (u.total_no_conservados + u.fallidos.length && !u.cancelado && document.getElementById("dialogo").hidden) {
        dialogo("Carpeta restaurada sin algunos archivos",
          ...(u.total_no_conservados ? [el("p", { texto: `${cuantos(u.total_no_conservados, "archivo no se ha incluido", "archivos no se han incluido")} porque su contenido no se guardó:` }), listaCorta(u.no_conservados, u.total_no_conservados)] : []),
          ...(u.fallidos.length ? [el("p", { texto: "No se han podido escribir:" }), listaCorta(u.fallidos.map((f) => `${f.ruta}: ${f.motivo}`), u.fallidos.length)] : []));
      }
      continue;
    }
    if (u.fallidos.length > 1 && document.getElementById("dialogo").hidden) {
      dialogo("No todo se ha podido añadir",
        el("p", { texto: `${cuantos(u.fallidos.length, "elemento no se ha añadido", "elementos no se han añadido")}. Los originales siguen donde estaban.` }),
        el("ul", { clase: "lista-grandes" }, ...u.fallidos.slice(0, 20).map((f) => el("li", { texto: `${f.ruta}: ${f.motivo}` })),
          ...(u.fallidos.length > 20 ? [el("li", { clase: "tenue", texto: `y ${u.fallidos.length - 20} más` })] : [])));
    }
  }
}

/** El botón «Añadir ▾» de la barra de acciones (V-01-E12). */
function botonAnadir() {
  const opcion = (texto, atajo, accion) => el("button", { type: "button", attrs: { role: "menuitem" }, on: { click: () => { cerrarMenus(); accion(); } } },
    el("span", { texto }), el("span", { clase: "atajo", texto: atajo }));
  const lista = el("div", { clase: "menu-lista", attrs: { role: "menu" } },
    opcion("Archivos…", "Ctrl+U", () => anadirElegir(false)), opcion("Carpetas…", "", () => anadirElegir(true)));
  const cabeza = el("button", { type: "button", clase: "secundario", texto: "Añadir ▾", title: "Añadir archivos o carpetas (Ctrl+U)", disabled: !puedeOrganizar(), attrs: { "aria-haspopup": "true", "aria-expanded": "false" } });
  const menu = el("div", { clase: "menu menu-accion" }, cabeza, lista);
  cabeza.addEventListener("click", (ev) => {
    ev.stopPropagation();
    if (menu.classList.contains("abierto")) cerrarMenus();
    else abrirMenu(menu, ev.detail === 0);
  });
  return menu;
}

/** V-02: detalles de lo seleccionado o, sin selección, resumen de la carpeta compartida. */
let pidiendoDetalle = 0;
async function pintarPanel() {
  if (enHistorial()) {
    pintarPanelVersion();
    return;
  }
  if (ventana.vista === "actividad") {
    pintarPanelActividad();
    return;
  }
  if (ventana.vista === "papelera") {
    pintarPanelPapelera();
    return;
  }
  if (ventana.vista === "pasado") {
    pintarPanelPasado();
    return;
  }
  if (ventana.vista === "momentos") {
    pintarPanelMomentos();
    return;
  }
  const p = document.getElementById("panel-contenido");
  const e = infoEspacio(exp.espacio);
  if (!e || ventana.vista !== "explorador") {
    p.replaceChildren(
      el("p", { texto: "No hay nada seleccionado." }),
      el("p", { clase: "tenue", texto: "Aquí verás los detalles, las versiones y la actividad de lo que selecciones." }));
    return;
  }
  const n = ++pidiendoDetalle;
  if (e.falta) {
    p.replaceChildren(el("h2", { clase: "titulo-panel", texto: e.nombre }),
      el("p", { clase: "tenue", texto: "Carpeta compartida · No disponible" }), linea("Última ubicación", e.ruta));
    return;
  }
  const id = exp.seleccion || "";
  let d;
  try {
    d = await invocar("detalle", { espacio: e.id, id });
  } catch (err) {
    if (n === pidiendoDetalle) p.replaceChildren(el("p", { clase: "mensaje-error", texto: String(err) }));
    return;
  }
  if (n !== pidiendoDetalle) return; // ya se ha seleccionado otra cosa
  const partes = [el("h2", { clase: "titulo-panel", texto: d.nombre })];
  if (d.nombre_no_valido) {
    // V-02-E18 (HU-1.24): solo está en este equipo hasta que se corrija.
    const propuesta = d.nombre_no_valido.propuesta;
    partes.push(el("div", { clase: "panel-aviso", attrs: { role: "note" } },
      el("p", { clase: "aviso-titulo", texto: "(!) Nombre no válido en otros equipos" }),
      el("p", { texto: `No se puede llevar a otros equipos: ${d.nombre_no_valido.motivo}. Mientras tanto solo está en este.` }),
      boton(`Renombrar a «${propuesta}»`, async () => {
        try {
          const r = await invocar("renombrar", { espacio: e.id, id: d.id, nombre: propuesta });
          await trasOrganizar(r);
        } catch (err) {
          mostrarFallo(String(err));
        }
      }, "secundario")));
  }
  // V-02-E07: el interruptor «Protegido», bloqueado si lo protege una carpeta de encima.
  const interruptor = () => {
    const c = el("input", { type: "checkbox", disabled: !!d.protegido_por && !d.protegido, on: { change: () => ponerProteccion(e.id, d.id, c.checked) } });
    c.checked = d.protegido || !!d.protegido_por;
    return [el("label", { clase: "casilla" }, c, d.protegido_por && !d.protegido ? ` Protegido por la carpeta «${d.protegido_por}»` : " Protegido"),
      el("p", { clase: "tenue", texto: "Atmosphere pedirá una confirmación aparte antes de borrarlo, sustituirlo o moverlo." })];
  };
  if (!d.carpeta) {
    partes.push(el("p", { clase: "tenue", texto: `${d.tipo}${d.version_actual ? ` · Versión ${d.version_actual}` : ""} · ${d.estado}` }));
    partes.push(el("div", { clase: "acciones-panel" },
      boton("Abrir", () => abrirArchivo(e.id, d.id), "primario", { title: "Abrir con su programa (Intro)" }),
      boton("Historial", () => abrirHistorial(e.id, d.id), "secundario", { title: "Ver el historial de versiones (Ctrl+H)" }),
      boton(textoMostrar(), () => mostrarEnExplorador(e.id, d.id), "secundario", { title: "Ver dónde está (Ctrl+Mayús+E)" })));
    if (d.sospechoso) partes.push(el("p", { clase: "marca-aviso", texto: "El contenido no coincide con la extensión: se trata como documento." }));
    partes.push(
      linea("Tamaño", tamano(d.tamano)),
      linea("Modificado", fecha(d.fecha_ms)),
      linea("Versiones", d.versiones ? `v${d.version_actual} de ${d.versiones}` : "—"),
      linea("Su historial", d.tipo === "Multimedia o comprimido" ? "Sin historial: no ocupa nada más"
        : d.guardado === "archivo entero" && d.historial === 0 ? `No ocupa nada más (enlace al archivo) en ${d.versiones} ${d.versiones === 1 ? "versión" : "versiones"}`
        : `${tamano(d.historial)} en ${d.versiones} ${d.versiones === 1 ? "versión" : "versiones"}`));
    if (d.proteccion) partes.push(el("h3", { texto: "Cómo se protege" }), el("p", { clase: "tenue", texto: d.proteccion }));
    partes.push(...interruptor());
    const tecnica = el("details", {},
      el("summary", { texto: "Información técnica" }),
      linea("Guardada como", d.guardado || "—"),
      linea("Huella", d.huella || "—"),
      linea("Identificador", d.id));
    partes.push(tecnica);
  } else if (id) {
    partes.push(
      el("p", { clase: "tenue", texto: "Carpeta" }),
      el("div", { clase: "acciones-panel" },
        boton("Abrir", () => ir(e.id, d.id), "primario", { title: "Entrar en la carpeta (Intro)" }),
        boton(textoMostrar(), () => mostrarEnExplorador(e.id, d.id), "secundario", { title: "Ver dónde está (Ctrl+Mayús+E)" })),
      linea("Dentro", `${(d.archivos || 0).toLocaleString("es-ES")} archivos y ${(d.carpetas || 0).toLocaleString("es-ES")} carpetas`),
      linea("Tamaño", tamano(d.tamano)),
      linea("Modificada", fecha(d.fecha_ms)),
      ...interruptor());
  } else {
    const o = e.ocupacion;
    const pct = o.archivos ? ` (${(100 * o.gestion / o.archivos).toLocaleString("es-ES", { maximumFractionDigits: 1 })} %)` : "";
    partes.push(
      el("p", { clase: "tenue", texto: `Carpeta compartida · ${({ leyendo: "Leyendo la carpeta", preparando: "Preparando el historial", en_pausa: "En pausa", listo: "Al día", error: "Con problemas", no_disponible: "No encontrada" })[e.estado] || e.estado}` }),
      linea("Guardada en", "Este equipo"),
      linea("Ubicación", e.ruta),
      el("div", { clase: "acciones-panel" }, boton(textoMostrar(), () => mostrarEnExplorador(e.id, ""), "secundario")),
      linea("Dentro", `${e.archivos.toLocaleString("es-ES")} archivos y ${e.carpetas.toLocaleString("es-ES")} carpetas`),
      el("h3", { texto: "Espacio ocupado" }),
      barraOcupacion(o),
      linea("Archivos", tamano(o.archivos)),
      linea("Gestión", `${tamano(o.gestion)}${pct}`),
      linea("· Historial", tamano(o.historial)),
      linea("· Papelera", tamano(o.papelera)),
      linea("· Lista y registro", tamano(o.lista_y_registro)),
      linea("· Temporales", tamano(o.temporales)));
    if (e.por_preparar) partes.push(el("p", { clase: "tenue", texto: `${e.por_preparar.toLocaleString("es-ES")} archivos sin historial preparado todavía.` }));
    if (e.antivirus) partes.push(el("h3", { texto: "Antivirus de Windows" }), ...lineaAntivirus(e.antivirus));
    if (e.vigilancia) {
      const vg = e.vigilancia;
      partes.push(el("h3", { texto: "Cambios en el disco" }),
        el("p", { clase: vg.activa ? "" : "tenue", texto: !vg.activa ? "Sin vigilar."
          : e.ahorrar_espacio ? `Vigilando, con «Ahorrar espacio»: lo que guarda otro programa deja como mucho una versión cada ${e.ventana_ahorro_min} minutos.`
          : "Vigilando: cada cambio guardado desde otro programa crea una versión (si guarda muchas veces seguidas, una por minuto)." }),
        el("p", { clase: "tenue", texto: `Desde que se abrió la app: ${cuantos(vg.versiones, "versión", "versiones")}, ${cuantos(vg.nuevos, "elemento nuevo", "elementos nuevos")}.` }));
      if (vg.sin_espacio) partes.push(el("p", { clase: "marca-aviso", texto: "Historial en pausa: queda poco espacio en el disco. Los cambios se registran sin copia hasta que liberes espacio." }));
      if (vg.recuperadas) partes.push(el("p", { clase: "tenue", texto: `Al volver el espacio se ${vg.recuperadas === 1 ? "recuperó la copia de 1 archivo" : `recuperaron las copias de ${vg.recuperadas.toLocaleString("es-ES")} archivos`}.` }));
      if (vg.error) partes.push(el("p", { clase: "mensaje-error", texto: vg.error }));
    }
    if (e.omitidos.length) partes.push(el("h3", { texto: "No se ha leído" }), ...e.omitidos.map((x) => el("p", { clase: "tenue", texto: x })));
  }
  p.replaceChildren(...partes);
}

/** D-70 dibujado: lo que ocupan los archivos frente a lo que cuesta gestionarlos (D-82). */
function barraOcupacion(o) {
  const total = o.archivos + o.gestion;
  const g = total ? Math.round((100 * o.gestion / total) / 5) * 5 : 0;
  const gestion = o.gestion > 0 ? Math.max(5, g) : 0;
  return el("div", { clase: "barra-ocupacion", attrs: { role: "img", "aria-label": `Archivos ${tamano(o.archivos)}; gestión ${tamano(o.gestion)}` } },
    el("span", { clase: `seg-archivos ancho-${100 - gestion}` }),
    el("span", { clase: `seg-gestion ancho-${gestion}` }));
}

/** D-70 en la barra de estado: la carpeta actual o, fuera de una, el total. */
function pintarOcupacion() {
  const b = document.getElementById("estado-ocupacion");
  const e = ventana.vista === "explorador" || enHistorial() ? infoEspacio(exp.espacio) : null;
  const lista = e ? [e] : exp.espacios;
  if (!lista.length) {
    b.textContent = "";
    return;
  }
  const a = lista.reduce((s, x) => s + x.ocupacion.archivos, 0);
  const g = lista.reduce((s, x) => s + x.ocupacion.gestion, 0);
  const pct = a ? ` (${(100 * g / a).toLocaleString("es-ES", { maximumFractionDigits: 1 })} %)` : "";
  b.textContent = `${e ? `${e.nombre}: ` : "Total: "}archivos ${tamano(a)} · gestión ${tamano(g)}${pct}`;
}

function porcentaje(pr) {
  if (!pr || !pr.total_bytes) return pr && pr.terminada ? 100 : 0;
  return Math.min(100, Math.floor(100 * pr.hechos_bytes / pr.total_bytes));
}

function duracion(s) {
  if (s < 60) return `${s} s`;
  const m = Math.round(s / 60);
  return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${m % 60} min`;
}

// ── Historial y diferencias (V-03; set F: HU-1.14, HU-1.15, HU-1.16) ───────
// Se abre en la zona central; el panel derecho muestra la versión seleccionada. `Esc`
// vuelve: de la comparación al historial y del historial al explorador.

const his = {
  espacio: null,
  id: null,
  datos: null,          // HistorialVista
  marcadas: [],         // números marcados para comparar, como mucho dos (V-03-E05)
  sel: null,            // versión seleccionada (panel derecho)
  cmp: null,            // ComparacionVista (V-03.b)
  izq: null,
  der: null,
  modo: "cambios",      // "cambios" o "todo" (V-03-E10)
  cambio: 0,            // cambio actual (V-03-E09)
  volver: null,         // a dónde vuelve la comparación, si no es al historial
  desplegados: new Set(), // bloques iguales desplegados en «Solo cambios»
};

/** Contexto alrededor de cada cambio en «Solo cambios» (V-03-E10). */
const CONTEXTO = 3;

/** El archivo seleccionado en el explorador (no carpetas), si lo hay. */
function archivoSeleccionado() {
  if (ventana.vista !== "explorador" || !exp.seleccion) return null;
  const x = filasVisibles().find((v) => v.f.id === exp.seleccion);
  return x && !x.f.carpeta && !x.f.aviso ? x.f : null;
}

function versionSel() {
  return his.datos?.versiones.find((v) => v.numero === his.sel) || null;
}

function versionActual() {
  return his.datos?.versiones.find((v) => v.actual) || null;
}

function enHistorial() {
  return ventana.vista === "historial" || ventana.vista === "comparar";
}

/** V-03.a: abre el historial de un archivo (Ctrl+H, el panel o el menú Archivo). */
async function abrirHistorial(espacio, id) {
  if (!espacio || !id) return;
  ventana.vista = "historial";
  his.espacio = espacio;
  his.id = id;
  his.marcadas = [];
  his.volver = null;
  his.cmp = null;
  his.sel = null;
  marcarLateral();
  pintarMenus();
  document.getElementById("central").replaceChildren(el("p", { clase: "tenue cargando relleno", texto: "Cargando el historial" }));
  await recargarHistorial();
}

/** Vuelve a pedir el historial (al abrirlo o si cambia el archivo en el disco). */
async function recargarHistorial() {
  let d;
  try {
    d = await invocar("historial", { espacio: his.espacio, id: his.id });
  } catch (e) {
    if (ventana.vista === "historial") errorHistorial(String(e));
    return;
  }
  if (!enHistorial()) return;
  // Una versión dañada (HU-1.42, A-39) no se abre, compara ni restaura: como no conservada.
  for (const v of d.versiones) if (v.danada) v.conservada = false;
  his.datos = d;
  const numeros = d.versiones.map((v) => v.numero);
  his.marcadas = his.marcadas.filter((n) => numeros.includes(n));
  if (!numeros.includes(his.sel)) his.sel = versionActual()?.numero ?? numeros[0] ?? null;
  document.getElementById("estado-elementos").textContent = cuantos(d.versiones.length, "versión", "versiones");
  if (ventana.vista === "historial") pintarHistorial();
  pintarPanelVersion();
  pintarMenus();
}

function errorHistorial(texto) {
  document.getElementById("central").replaceChildren(
    el("div", { clase: "vacio-central" },
      el("h1", { texto: "No se puede mostrar el historial" }),
      el("p", { clase: "tenue", texto }),
      boton("Volver al explorador", volverAlExplorador, "secundario")));
}

/** Cierra el historial y vuelve a la carpeta, con el archivo seleccionado. */
async function volverAlExplorador() {
  const sel = his.id;
  his.datos = null;
  his.cmp = null;
  await abrirExplorador();
  if (sel && filasVisibles().some((x) => x.f.id === sel)) seleccionar(sel);
}

function cabeceraHistorial(titulo, sub, ...botones) {
  return cabeceraVista(titulo, sub, ...botones,
    el("button", { type: "button", clase: "cerrar", texto: "✕", title: "Cerrar (Esc)", attrs: { "aria-label": "Cerrar" }, on: { click: volverAlExplorador } }));
}

/** Los botones de V-03-E06, en una fila (D-82): comparar a la izquierda y restaurar a la
 *  derecha. Abrir y guardar una copia están en el panel. Se deshabilitan en versiones sin
 *  contenido. */
function accionesHistorial() {
  const v = versionSel();
  const actual = versionActual();
  const conservada = !!v?.conservada;
  const dos = his.marcadas.length === 2;
  return el("div", { clase: "his-acciones" },
    boton("Comparar con la actual", () => abrirComparacion(v.numero, actual.numero), "secundario",
      { disabled: !conservada || !actual || v.actual || !actual.conservada }),
    boton("Comparar seleccionadas", () => compararMarcadas(), "secundario", { disabled: !dos, title: dos ? "" : "Marca dos versiones" }),
    el("span", { clase: "separa" }),
    boton("Restaurar esta versión", () => pedirRestaurar(v), "secundario",
      { disabled: !conservada || v.actual || !!pendienteDe(his.id), title: v?.actual ? "Es la versión actual" : "" }));
}

/** Las versiones y los hechos del registro, intercalados por fecha (V-03-E02, E03). */
function filasHistorial(d) {
  const filas = [
    ...d.versiones.map((v) => ({ fecha: v.fecha_ms, v })),
    ...d.eventos.map((e) => ({ fecha: e.fecha_ms, e })),
  ];
  // La más reciente arriba; a igual fecha, la versión antes que el hecho.
  return filas.sort((a, b) => b.fecha - a.fecha || (a.v ? -1 : 1));
}

function pintarHistorial() {
  const d = his.datos;
  const partes = [
    cabeceraHistorial(`Historial de ${d.nombre}`, `${d.tipo} · ${d.ruta} · ${d.proteccion}`),
    accionesHistorial(),
  ];
  const pend = pendienteDe(d.id);
  if (pend) {
    partes.push(el("div", { clase: "his-nota aviso" },
      el("p", { texto: `Restauración de la v${pend.desde} esperando: el archivo está abierto en otro programa. Se completará sola en cuanto lo cierres.` }),
      boton("Cancelar la restauración", () => cancelarRestauracion(d.id, d.nombre), "secundario")));
  }
  if (d.sin_historial) partes.push(el("p", { clase: "his-nota", texto: d.sin_historial }));
  else if (d.versiones.length === 1) {
    partes.push(el("p", { clase: "his-nota tenue", texto: "Este archivo solo tiene una versión. Las siguientes aparecerán aquí cuando cambie." }));
  }
  const cabecera = el("div", { clase: "his-fila cabecera", attrs: { role: "row" } },
    el("span", { clase: "celda" }), el("span", { clase: "celda", texto: "Nº" }), el("span", { clase: "celda", texto: "Fecha" }),
    el("span", { clase: "celda", texto: "Origen" }), el("span", { clase: "celda derecha", texto: "Cambios" }),
    el("span", { clase: "celda derecha", texto: "Tamaño" }));
  const lista = el("div", {
    clase: "lista his-lista",
    attrs: { role: "grid", tabindex: "0", "aria-label": "Versiones" },
    on: { keydown: teclaHistorial },
  });
  for (const x of filasHistorial(d)) lista.append(x.v ? filaVersion(x.v) : filaEvento(x.e));
  partes.push(el("div", { clase: "tabla his-tabla" }, cabecera, lista));
  document.getElementById("central").replaceChildren(el("div", { clase: "historial" }, ...partes));
  lista.focus();
  lista.querySelector(".seleccionada")?.scrollIntoView({ block: "nearest" });
}

function filaVersion(v) {
  const marcada = his.marcadas.includes(v.numero);
  const casilla = v.conservada
    ? el("input", {
      type: "checkbox",
      attrs: { "aria-label": `Marcar la v${v.numero} para comparar`, tabindex: "-1" },
      on: { click: (ev) => { ev.stopPropagation(); marcar(v.numero); } },
    })
    : el("span");
  if (v.conservada) {
    casilla.checked = marcada;
    casilla.disabled = !marcada && his.marcadas.length >= 2;
  }
  const cambios = v.danada ? "Dañada" : !v.conservada ? "No conservado"
    : v.texto && v.mas !== null && v.mas !== undefined ? `+${v.mas} −${v.menos}` : "";
  const fila = el("div", {
    clase: `his-fila${v.numero === his.sel ? " seleccionada" : ""}${v.conservada ? "" : " no-conservada"}`,
    attrs: { role: "row", "aria-selected": String(v.numero === his.sel) },
    on: {
      click: () => seleccionarVersion(v.numero),
      dblclick: () => abrirPredeterminada(v),
    },
  },
  el("span", { clase: "celda" }, casilla),
  el("span", { clase: "celda numero", texto: `v${v.numero}` }),
  el("span", { clase: "celda", texto: fecha(v.fecha_ms) }),
  el("span", { clase: "celda", texto: v.origen }),
  el("span", { clase: `celda derecha${v.conservada ? " cifras" : ""}${v.danada ? " marca-aviso" : ""}`, texto: cambios, title: v.danada ? `Historial dañado: ${v.danada}` : v.conservada ? "" : "Contenido no conservado" }),
  el("span", { clase: "celda derecha" }, tamano(v.tamano), v.actual ? el("span", { clase: "etiqueta actual", texto: "Actual" }) : null));
  fila.dataset.numero = String(v.numero);
  return fila;
}

function filaEvento(e) {
  return el("div", { clase: "his-fila evento", attrs: { role: "row" } },
    el("span", { clase: "celda" }), el("span", { clase: "celda tenue", texto: "──" }),
    el("span", { clase: "celda", texto: fecha(e.fecha_ms) }),
    el("span", { clase: "celda evento-texto", texto: e.texto, title: e.texto }));
}

function seleccionarVersion(n) {
  his.sel = n;
  for (const f of document.querySelectorAll(".his-lista .his-fila[data-numero]")) {
    const si = f.dataset.numero === String(n);
    f.classList.toggle("seleccionada", si);
    f.setAttribute("aria-selected", String(si));
    if (si) f.scrollIntoView({ block: "nearest" });
  }
  const viejas = document.querySelector(".his-acciones");
  if (viejas) viejas.replaceWith(accionesHistorial());
  pintarPanelVersion();
  pintarMenus();
}

function marcar(n) {
  const i = his.marcadas.indexOf(n);
  if (i >= 0) his.marcadas.splice(i, 1);
  else if (his.marcadas.length < 2) his.marcadas.push(n);
  his.sel = n;
  pintarHistorial();
  pintarPanelVersion();
}

/** Doble clic o Intro: compara con la actual (texto) o abre la versión (documentos). */
function abrirPredeterminada(v) {
  if (!v.conservada) return;
  const actual = versionActual();
  if (v.texto && actual && !v.actual && actual.conservada) abrirComparacion(v.numero, actual.numero);
  else abrirVersion(v.numero);
}

function teclaHistorial(ev) {
  const vs = his.datos.versiones.slice().sort((a, b) => b.numero - a.numero);
  const i = vs.findIndex((v) => v.numero === his.sel);
  if (ev.key === "ArrowDown" || ev.key === "ArrowUp") {
    ev.preventDefault();
    const j = Math.max(0, Math.min(vs.length - 1, i + (ev.key === "ArrowDown" ? 1 : -1)));
    if (vs[j]) seleccionarVersion(vs[j].numero);
  } else if (ev.key === " " && vs[i]?.conservada) {
    ev.preventDefault();
    marcar(vs[i].numero);
  } else if (ev.key === "Enter" && vs[i]) {
    abrirPredeterminada(vs[i]);
  }
}

function compararMarcadas() {
  if (his.marcadas.length !== 2) return;
  const [a, b] = his.marcadas.slice().sort((x, y) => x - y);
  abrirComparacion(a, b);
}

/** Panel derecho: la versión seleccionada (V-03; V-03-E07 si no se conserva). */
function pintarPanelVersion() {
  const p = document.getElementById("panel-contenido");
  const v = versionSel();
  if (!enHistorial() || !his.datos) return;
  if (!v) {
    p.replaceChildren(el("p", { texto: "Ninguna versión seleccionada." }));
    return;
  }
  const partes = [
    el("h2", { clase: "titulo-panel" }, `${his.datos.nombre} · v${v.numero}`, v.actual ? el("span", { clase: "etiqueta actual", texto: "Actual" }) : null),
    linea("Fecha", fecha(v.fecha_ms)),
    linea("Origen", v.origen),
    linea("Tamaño", tamano(v.tamano)),
  ];
  if (v.texto && v.mas !== null && v.mas !== undefined) partes.push(linea("Cambios", `+${v.mas} −${v.menos} líneas`));
  partes.push(linea("Huella", v.huella || "—"));
  if (v.danada) {
    partes.push(el("p", { clase: "marca-aviso", texto: `No se ha podido recuperar la v${v.numero}: el historial está dañado en esa parte. Las demás versiones no se ven afectadas.` }),
      el("p", { clase: "tenue", texto: `Lo encontró «Comprobar carpeta»: ${v.danada}.` }));
  } else if (!v.conservada) {
    partes.push(el("p", { clase: "marca-aviso", texto: "Contenido no conservado" }),
      el("p", { clase: "tenue", texto: v.perdida === "purgada"
        ? `De cada documento se conservan las ${his.datos.conserva} últimas versiones. Queda constancia de su tamaño, su fecha y su huella.`
        : "Este contenido se sobrescribió fuera de Atmosphere y no se guardó. Queda constancia de su tamaño, su fecha y su huella." }));
  } else {
    partes.push(el("div", { clase: "acciones-panel" },
      boton("Abrir esta versión", () => abrirVersion(v.numero), "secundario"),
      boton("Guardar una copia…", () => guardarVersion(v.numero), "secundario")));
  }
  p.replaceChildren(...partes);
}

async function abrirVersion(n) {
  try {
    await invocar("abrir_version", { espacio: his.espacio, id: his.id, version: n });
    document.getElementById("estado-tarea").textContent = `Abierta una copia de solo lectura de la v${n}.`;
  } catch (e) {
    mostrarFallo(String(e));
  }
}

async function guardarVersion(n) {
  try {
    if (await invocar("guardar_version", { espacio: his.espacio, id: his.id, version: n })) {
      document.getElementById("estado-tarea").textContent = `Copia de la v${n} guardada.`;
    }
  } catch (e) {
    mostrarFallo(String(e));
  }
}

// ── Restaurar (set G: HU-1.17, HU-1.25; A-07, A-13) ─────────────────────────

/** La restauración pendiente de un archivo (está en uso), si la hay. */
function pendienteDe(id) {
  return infoEspacio(his.espacio || exp.espacio)?.restauraciones?.find((p) => p.id === id) || null;
}

/** A-07: confirma y restaura; si el archivo está en uso, A-13. */
async function pedirRestaurar(v) {
  if (!v || !v.conservada || v.actual) return;
  const actual = versionActual();
  const nueva = Math.max(...his.datos.versiones.map((x) => x.numero)) + 1;
  const ok = await confirmar("Restaurar versión",
    `Se creará una versión nueva (v${nueva}) con el contenido de la v${v.numero} (${fecha(v.fecha_ms)}). La versión actual${actual ? ` (v${actual.numero})` : ""} seguirá en el historial.`,
    "Restaurar");
  if (!ok) return;
  let r;
  try {
    r = await invocar("restaurar", { espacio: his.espacio, id: his.id, version: v.numero });
  } catch (e) {
    mostrarFallo(String(e));
    return;
  }
  await actualizarEspacios();
  if (r.estado === "hecha") {
    notificar(`Restaurada la v${v.numero} de «${r.nombre}»: es la v${r.version}.`, r.numero);
    if (ventana.vista === "comparar") volverAlHistorial();
    await recargarHistorial();
    his.sel = r.version;
    if (ventana.vista === "historial") pintarHistorial();
    pintarPanelVersion();
    return;
  }
  // En uso (A-13).
  if (enHistorial()) {
    if (ventana.vista === "comparar") volverAlHistorial();
    else pintarHistorial();
  }
  const seguir = await confirmar(`${r.nombre} está abierto en otro programa`,
    `Windows no deja cambiarlo mientras está abierto. Atmosphere lo intentará de nuevo sola; en cuanto cierres el programa, se aplicará la restauración.`,
    "Entendido", "Cancelar la restauración");
  if (!seguir) await cancelarRestauracion(his.id, r.nombre);
}

async function cancelarRestauracion(id, nombre) {
  let texto = "";
  try {
    const cancelada = await invocar("cancelar_restauracion", { espacio: his.espacio || exp.espacio, id });
    texto = cancelada ? `Restauración de ${nombre} cancelada.` : `La restauración de ${nombre} ya se había completado.`;
  } catch (e) {
    mostrarFallo(String(e));
  }
  await actualizarEspacios();
  document.getElementById("estado-tarea").textContent = texto;
  if (ventana.vista === "historial") await recargarHistorial();
  if (ventana.vista === "tareas") pintarTareas();
}

// ── V-03.b: diferencias ─────────────────────────────────────────────────────

async function abrirComparacion(izq, der) {
  ventana.vista = "comparar";
  marcarLateral();
  his.izq = izq;
  his.der = der;
  his.cambio = 0;
  his.desplegados = new Set();
  his.cmp = null;
  pintarMenus();
  const n = ++pidiendoComparacion;
  document.getElementById("central").replaceChildren(
    el("div", { clase: "historial" },
      cabeceraHistorial(`${his.datos.nombre}: v${izq} ⇄ v${der}`),
      el("p", { clase: "tenue cargando", texto: "Comparando" })));
  let c;
  try {
    c = await invocar("comparar", { espacio: his.espacio, id: his.id, izquierda: izq, derecha: der });
  } catch (e) {
    if (n === pidiendoComparacion && ventana.vista === "comparar") {
      document.getElementById("central").replaceChildren(
        el("div", { clase: "historial" },
          cabeceraHistorial(`${his.datos.nombre}: v${izq} ⇄ v${der}`, boton(his.volver ? "Volver a los momentos" : "Volver al historial", volverAlHistorial, "secundario")),
          el("p", { clase: "mensaje-error", texto: String(e) })));
    }
    return;
  }
  if (n !== pidiendoComparacion || ventana.vista !== "comparar") return;
  his.cmp = c;
  pintarComparacion();
}
let pidiendoComparacion = 0;

function volverAlHistorial() {
  if (his.volver) {
    // Se abrió desde «Comparar dos momentos».
    const f = his.volver;
    his.volver = null;
    his.cmp = null;
    his.datos = null;
    f();
    return;
  }
  ventana.vista = "historial";
  marcarLateral();
  his.cmp = null;
  pintarHistorial();
  pintarPanelVersion();
  pintarMenus();
}

/** V-03-E08: un selector con todas las versiones que se conservan. */
function selectorVersion(etiqueta, valor, cambiar) {
  const s = el("select", { attrs: { "aria-label": etiqueta }, on: { change: () => cambiar(Number(s.value)) } });
  for (const v of his.datos.versiones.filter((x) => x.conservada)) {
    const o = el("option", { texto: `v${v.numero} ${fecha(v.fecha_ms)}${v.actual ? " (actual)" : ""}` });
    o.value = String(v.numero);
    o.selected = v.numero === valor;
    s.append(o);
  }
  return el("label", { clase: "selector-version" }, el("span", { texto: etiqueta }), s);
}

function pintarComparacion() {
  const c = his.cmp;
  const partes = [
    cabeceraHistorial(`${c.nombre}: v${c.izquierda.numero} ⇄ v${c.derecha.numero}`, null,
      boton(his.volver ? "Volver a los momentos" : "Volver al historial", volverAlHistorial, "secundario")),
    el("div", { clase: "his-selectores" },
      selectorVersion("Izquierda", c.izquierda.numero, (n) => abrirComparacion(n, his.der)),
      selectorVersion("Derecha", c.derecha.numero, (n) => abrirComparacion(his.izq, n))),
  ];
  if (c.modo === "datos") partes.push(...comparacionDeDatos(c));
  else partes.push(...comparacionDeTexto(c));
  const pie = el("div", { clase: "his-pie" });
  if (c.modo === "texto") {
    pie.append(el("span", { texto: `Izquierda: ${c.izquierda.codificacion}, ${c.izquierda.finales} · Derecha: ${c.derecha.codificacion}, ${c.derecha.finales}` }));
  }
  if (!c.izquierda.actual) {
    const izq = his.datos.versiones.find((v) => v.numero === c.izquierda.numero);
    pie.append(boton("Restaurar la versión de la izquierda", () => pedirRestaurar(izq), "secundario",
      { disabled: !izq?.conservada || !!pendienteDe(his.id) }));
  }
  partes.push(pie);
  document.getElementById("central").replaceChildren(el("div", { clase: "historial comparacion" }, ...partes));
  if (c.modo === "texto" && c.cambios.length) irACambio(his.cambio);
}

/** V-03-E13: tabla de datos de las dos versiones. */
function comparacionDeDatos(c) {
  const filas = [
    ["Tamaño", tamano(c.izquierda.tamano), tamano(c.derecha.tamano)],
    ["Fecha", fecha(c.izquierda.fecha_ms), fecha(c.derecha.fecha_ms)],
    ["Origen", c.izquierda.origen, c.derecha.origen],
    ["Equipo", "Este equipo", "Este equipo"],
    ["Huella", c.izquierda.huella || "—", c.derecha.huella || "—"],
  ];
  const tabla = el("div", { clase: "tabla-datos", attrs: { role: "table" } },
    el("div", { clase: "fila-datos cabecera", attrs: { role: "row" } },
      el("span", {}), el("span", { texto: `v${c.izquierda.numero}` }), el("span", { texto: `v${c.derecha.numero}` })),
    ...filas.map(([k, a, b]) => el("div", { clase: `fila-datos${a !== b ? " distinta" : ""}`, attrs: { role: "row" } },
      el("span", { clase: "tenue", texto: k }), el("span", { texto: a }), el("span", { texto: b }))));
  return [
    el("div", { clase: "his-nota" },
      el("p", { texto: c.motivo }),
      boton("Abrir las dos", () => { abrirVersion(c.izquierda.numero); abrirVersion(c.derecha.numero); }, "secundario")),
    c.identicas ? el("p", { clase: "tenue", texto: "Las dos versiones tienen el mismo contenido." }) : null,
    tabla,
  ].filter(Boolean);
}

function comparacionDeTexto(c) {
  const n = c.cambios.length;
  const nav = el("div", { clase: "his-navegacion" },
    boton("◂ Anterior", () => irACambio(his.cambio - 1), "secundario", { disabled: n === 0, title: "Mayús+F7" }),
    el("span", { clase: "cambio-de", texto: n === 0 ? "Sin cambios" : `Cambio ${his.cambio + 1} de ${n}` }),
    boton("Siguiente ▸", () => irACambio(his.cambio + 1), "secundario", { disabled: n === 0, title: "F7" }),
    el("span", { clase: "separa" }),
    opcionModo("cambios", "Solo cambios"),
    opcionModo("todo", "Todo el archivo"));
  const avisos = [];
  if (c.identicas) avisos.push(el("p", { clase: "his-nota", texto: "Las dos versiones son idénticas." }));
  else if (c.solo_finales) avisos.push(el("p", { clase: "his-nota", texto: c.solo_finales }));
  else avisos.push(el("p", { clase: "tenue his-resumen", texto: `+${c.anadidas} −${c.quitadas} líneas` }));
  if (c.aproximada) avisos.push(el("p", { clase: "tenue", texto: "Hay tantos cambios que la comparación puede no ser la más corta posible." }));
  return [nav, ...avisos, cuadroDiferencias(c)];
}

function opcionModo(valor, texto) {
  const r = el("input", { type: "radio", attrs: { name: "modo-diferencias" }, on: { change: () => { his.modo = valor; pintarComparacion(); } } });
  r.checked = his.modo === valor;
  return el("label", { clase: "opcion-modo" }, r, el("span", { texto }));
}

/** Qué filas se ven: todas, o los cambios con 3 de contexto y el resto plegado. */
function tramosVisibles(c) {
  const total = c.filas.length;
  if (his.modo === "todo") return [{ desde: 0, hasta: total }];
  const ver = new Uint8Array(total);
  c.filas.forEach((f, i) => {
    if (f.t !== "=") for (let k = Math.max(0, i - CONTEXTO); k <= Math.min(total - 1, i + CONTEXTO); k++) ver[k] = 1;
  });
  const tramos = [];
  let i = 0;
  while (i < total) {
    let j = i;
    while (j < total && ver[j] === ver[i]) j++;
    if (ver[i] || his.desplegados.has(i)) tramos.push({ desde: i, hasta: j });
    else tramos.push({ desde: i, hasta: j, plegado: true });
    i = j;
  }
  return tramos;
}

/** V-03-E11: los dos lados en una sola cuadrícula (el desplazamiento va sincronizado). */
function cuadroDiferencias(c) {
  const cuadro = el("div", { clase: "diferencias", attrs: { role: "table", "aria-label": "Diferencias", tabindex: "0" } });
  for (const t of tramosVisibles(c)) {
    if (t.plegado) {
      const n = t.hasta - t.desde;
      cuadro.append(el("button", {
        type: "button",
        clase: "plegado",
        texto: `… ${n.toLocaleString("es-ES")} ${n === 1 ? "línea igual" : "líneas iguales"} …`,
        on: { click: () => { his.desplegados.add(t.desde); pintarComparacion(); } },
      }));
      continue;
    }
    for (let i = t.desde; i < t.hasta; i++) cuadro.append(filaDiferencia(c.filas[i], i));
  }
  return cuadro;
}

const SIGNO = { "=": ["", ""], "-": ["−", ""], "+": ["", "+"], "~": ["~", "~"] };

function filaDiferencia(f, i) {
  const [si, sd] = SIGNO[f.t];
  const lado = (l, signo, clase) => l
    ? [el("span", { clase: "num", texto: String(l[0]) }), el("span", { clase: `signo ${clase}`, texto: signo }), textoLinea(l[1], clase)]
    : [el("span", { clase: "num hueco" }), el("span", { clase: "signo hueco" }), el("span", { clase: "linea-dif hueco" })];
  const fila = el("div", { clase: `fila-dif t-${({ "=": "igual", "-": "quitada", "+": "anadida", "~": "cambiada" })[f.t]}`, attrs: { role: "row" } },
    ...lado(f.i, si, "izq"), ...lado(f.d, sd, "der"));
  fila.dataset.fila = String(i);
  return fila;
}

function textoLinea(trozos, clase) {
  const s = el("span", { clase: `linea-dif ${clase}` });
  for (const [cambiado, texto] of trozos) s.append(cambiado ? el("mark", { texto }) : texto);
  return s;
}

/** V-03-E09: ir al cambio `i` (F7 / Mayús+F7). */
function irACambio(i) {
  const c = his.cmp;
  if (!c || !c.cambios.length) return;
  his.cambio = (i + c.cambios.length) % c.cambios.length;
  const indice = c.cambios[his.cambio];
  for (const f of document.querySelectorAll(".fila-dif.actual")) f.classList.remove("actual");
  const fila = document.querySelector(`.fila-dif[data-fila="${indice}"]`);
  if (fila) {
    fila.classList.add("actual");
    fila.scrollIntoView({ block: "center" });
  }
  const texto = document.querySelector(".cambio-de");
  if (texto) texto.textContent = `Cambio ${his.cambio + 1} de ${c.cambios.length}`;
}

// ── Ver como estaba (V-14; sets N y O: HU-1.33, HU-1.34, HU-1.35) ───────────
// La carpeta compartida en un momento pasado, de solo lectura, y la comparación de dos
// momentos. Un momento es el nº de un cambio o una hora: el último cambio hasta ella.

const pas = {
  espacio: null,
  carpeta: "",        // id de la carpeta que se ve ("" = raíz)
  cuando: {},         // { seq } o { ms }; {} = hoy
  vista: null,        // PasadoVista
  filas: [],
  sel: null,
  linea: null,        // LineaDelTiempoVista
  volver: "",         // la carpeta del explorador desde la que se abrió
  pidiendo: 0,
  error: null,
  espera: null,
};

const mom = {
  espacio: null,
  a: {},
  b: {},
  datos: null,        // DiferenciasVista
  filas: [],
  tipo: "",
  sel: null,
  pidiendo: 0,
  error: null,
};

/** Un día y una hora del campo, a ms: el final de ese minuto (lo hecho en él cuenta). */
function horaAMs(texto) {
  const t = new Date(texto).getTime();
  return Number.isNaN(t) ? null : t + 59999;
}

function dosCifras(n) {
  return String(n).padStart(2, "0");
}

/** ms → «2026-12-24T18:30», lo que espera el campo de fecha y hora. */
function msAHora(ms) {
  const d = new Date(ms);
  return `${msADia(ms, false)}T${dosCifras(d.getHours())}:${dosCifras(d.getMinutes())}`;
}

/** «el 24/12/2026 a las 18:30». */
function diaYHora(ms) {
  const d = new Date(ms);
  return `el ${d.toLocaleDateString("es-ES")} a las ${d.toLocaleTimeString("es-ES", { hour: "numeric", minute: "2-digit" })}`;
}

/** «Ver como estaba…» (Ctrl+Mayús+H): la carpeta abierta, o la que se diga. */
async function abrirPasado(espacio = exp.espacio, carpeta = exp.carpeta, cuando = {}) {
  if (!espacio) return;
  const e = infoEspacio(espacio);
  if (e && ["leyendo", "no_disponible"].includes(e.estado)) {
    mostrarFallo(e.estado === "leyendo" ? "Espera a que termine de leer la carpeta." : "La carpeta compartida no está disponible.");
    return;
  }
  pas.volver = espacio === exp.espacio ? exp.carpeta : "";
  pas.espacio = espacio;
  pas.carpeta = carpeta || "";
  pas.cuando = cuando;
  pas.sel = null;
  pas.vista = null;
  pas.filas = [];
  pas.linea = null;
  ventana.vista = "pasado";
  marcarLateral();
  pintarMenus();
  try {
    pas.linea = await invocar("linea_del_tiempo", { espacio });
  } catch (err) {
    pas.error = String(err);
  }
  await cargarPasado(0);
  document.querySelector(".pas-lista")?.focus();
}

async function cargarPasado(desde) {
  const n = ++pas.pidiendo;
  try {
    const v = await invocar("ver_como_estaba", { espacio: pas.espacio, carpeta: pas.carpeta, cuando: pas.cuando, desde, cuantos: POR_PAGINA });
    if (n !== pas.pidiendo || ventana.vista !== "pasado") return;
    pas.vista = v;
    pas.error = null;
    pas.filas = desde === 0 ? v.filas : pas.filas.concat(v.filas);
    if (!pas.filas.some((f) => f.id === pas.sel)) pas.sel = null;
  } catch (e) {
    if (n !== pas.pidiendo || ventana.vista !== "pasado") return;
    pas.error = String(e);
  }
  pintarPasado(desde === 0);
  pintarPanel();
}

/** Va a otro momento, en la misma carpeta. */
function irAlMomento(cuando) {
  pas.cuando = cuando;
  return cargarPasado(0);
}

function entrarEnPasado(id) {
  pas.carpeta = id;
  pas.sel = null;
  // Fijo en el mismo cambio: navegar no mueve el momento.
  if (pas.vista?.momento) pas.cuando = { seq: pas.vista.momento.seq };
  return cargarPasado(0);
}

function subirEnPasado() {
  const c = pas.vista?.camino || [];
  if (c.length > 1) entrarEnPasado(c[c.length - 2].id);
}

/** «Volver al presente» (Esc): el explorador, en la carpeta que se estaba viendo si existe. */
async function volverAlPresente() {
  const { espacio, carpeta, volver, sel } = pas;
  pas.vista = null;
  let donde = volver;
  if (carpeta && carpeta !== volver) {
    try {
      if ((await invocar("ubicar", { espacio, id: carpeta })).ruta !== null) donde = carpeta;
    } catch { /* se vuelve a donde se estaba */ }
  } else if (!carpeta) donde = "";
  await ir(espacio, donde, espacio !== exp.espacio || donde !== exp.carpeta);
  if (sel && filaPorId(sel)) seleccionar(sel);
}

/** V-14-E02: los campos de un momento. `cambiar({seq}|{ms})`. */
function selectorMomento(etiqueta, m, ultimo, cambiar) {
  const hora = el("input", { type: "datetime-local", attrs: { "aria-label": `${etiqueta}: fecha y hora` } });
  if (m) hora.value = msAHora(m.ms);
  hora.addEventListener("change", () => {
    const ms = horaAMs(hora.value);
    if (ms !== null) cambiar({ ms });
  });
  const num = el("input", { type: "number", clase: "numero", attrs: { min: "1", max: String(ultimo), step: "1", "aria-label": `${etiqueta}: nº de cambio` } });
  if (m) num.value = String(m.seq);
  num.addEventListener("change", () => {
    const n = Number(num.value);
    if (Number.isInteger(n) && n >= 1) cambiar({ seq: Math.min(n, ultimo) });
  });
  return el("div", { clase: "pas-momento", attrs: { role: "group", "aria-label": etiqueta } },
    el("span", { clase: "tenue", texto: `${etiqueta}:` }), hora,
    el("label", {}, el("span", { clase: "tenue", texto: "Cambio nº " }), num, el("span", { clase: "tenue", texto: ` de ${ultimo.toLocaleString("es-ES")}` })));
}

/** La línea de tiempo: marcas más altas donde hubo más cambios, y un mando para moverse. */
function lineaDelTiempo(m) {
  const l = pas.linea;
  if (!l) return null;
  const max = Math.max(1, ...l.tramos);
  const largo = Math.max(1, l.ahora_ms - l.creada_ms);
  const mando = el("input", { type: "range", attrs: { min: "0", max: "1000", step: "1", "aria-label": "Línea de tiempo" } });
  mando.value = String(m ? Math.round((1000 * Math.max(0, m.ms - l.creada_ms)) / largo) : 0);
  mando.setAttribute("aria-valuetext", m ? diaYHora(m.ms) : "Antes del primer cambio");
  mando.addEventListener("input", () => {
    clearTimeout(pas.espera);
    const ms = Math.round(l.creada_ms + (largo * Number(mando.value)) / 1000);
    pas.espera = setTimeout(() => irAlMomento({ ms }), 120);
  });
  return el("div", { clase: "pas-linea" },
    el("span", { clase: "tenue", texto: new Date(l.creada_ms).toLocaleDateString("es-ES") }),
    el("div", { clase: "pas-tramos" },
      el("div", { clase: "pas-marcas", attrs: { "aria-hidden": "true" } },
        ...l.tramos.map((n) => el("span", { clase: `marca-${n ? Math.max(1, Math.ceil((4 * Math.log1p(n)) / Math.log1p(max))) : 0}` }))),
      mando),
    el("span", { clase: "tenue", texto: "hoy" }));
}

function pintarPasado(entera) {
  if (ventana.vista !== "pasado") return;
  const e = infoEspacio(pas.espacio);
  const v = pas.vista;
  const m = v?.momento || null;
  const camino = v?.camino || [];
  const nombre = camino.at(-1)?.nombre || e?.nombre || "";
  pintarRutaPasado(camino);
  document.getElementById("nav-atras").disabled = true;
  document.getElementById("nav-adelante").disabled = true;
  document.getElementById("nav-subir").disabled = camino.length < 2;
  document.getElementById("estado-elementos").textContent = m ? cuantos(v.total, "elemento entonces", "elementos entonces") : "";
  const partes = [
    cabeceraVista(nombre, `Ver como estaba${camino.length > 1 ? ` · ${camino.map((t) => t.nombre).join(" › ")}` : ""}`,
      boton("Comparar con hoy", () => abrirMomentos(pas.espacio, m ? { seq: m.seq } : {}, {}), "secundario", { disabled: !m }),
      boton("Volver al presente", volverAlPresente, "primario", { title: "Esc" })),
    // V-14-E01: siempre a la vista, con borde y texto (no solo color).
    el("div", { clase: "pas-franja", attrs: { role: "status", "aria-live": "polite" } },
      el("strong", { texto: "(i) " }),
      m ? `Estás viendo «${nombre}» como estaba ${diaYHora(m.ms)} (cambio nº ${m.seq.toLocaleString("es-ES")}${m.seq === v.ultimo ? ", el último" : ""}). Solo lectura.`
        : v ? `La carpeta compartida se creó ${diaYHora(v.creada_ms)}. No hay nada antes.` : "Buscando cómo estaba…"),
  ];
  if (v?.no_existia) partes.push(el("p", { clase: "his-nota", texto: `«${v.no_existia}» no existía todavía: se ve la carpeta donde está.` }));
  if (v) {
    partes.push(el("div", { clase: "pas-selector" },
      selectorMomento("Momento", m || { seq: 1, ms: v.creada_ms }, v.ultimo, irAlMomento),
      boton("◂", () => pasoDeCambio(-1), "secundario", { title: "Cambio anterior (←)", disabled: !m || m.seq <= 1, attrs: { "aria-label": "Cambio anterior" } }),
      boton("▸", () => pasoDeCambio(1), "secundario", { title: "Cambio siguiente (→)", disabled: !!m && m.seq >= v.ultimo, attrs: { "aria-label": "Cambio siguiente" } }),
      lineaDelTiempo(m)));
  }
  if (pas.error) {
    partes.push(el("p", { clase: "mensaje-error relleno", texto: pas.error }));
  } else if (v && !m) {
    partes.push(el("div", { clase: "relleno" }, boton("Ir al primer momento", () => irAlMomento({ seq: 1 }), "secundario")));
  } else if (v) {
    const cabecera = el("div", { clase: "pas-fila cabecera", attrs: { role: "row" } },
      ...[["Nombre", ""], ["Entonces", ""], ["Comparado con hoy", ""], ["Tamaño", " derecha"]].map(([t, c]) =>
        el("span", { clase: `celda${c}`, texto: t, attrs: { role: "columnheader" } })));
    const lista = el("div", { clase: "lista pas-lista", attrs: { role: "grid", tabindex: "0", "aria-label": "La carpeta en ese momento" } });
    if (!pas.filas.length) lista.append(el("p", { clase: "lista-vacia tenue", texto: "Esta carpeta estaba vacía en ese momento." }));
    for (const f of pas.filas) lista.append(filaDelPasado(f));
    if (pas.filas.length < v.total) {
      lista.append(el("p", { clase: "mas" }, boton(`Mostrar más (${pas.filas.length.toLocaleString("es-ES")} de ${v.total.toLocaleString("es-ES")})`, () => cargarPasado(pas.filas.length), "boton-texto")));
    }
    partes.push(el("div", { clase: "tabla pas-tabla" }, cabecera, lista));
  }
  // El mando de la línea de tiempo conserva el foco mientras se mueve.
  const foco = document.activeElement;
  const era = foco?.type === "range" ? 'input[type="range"]' : foco?.classList.contains("pas-lista") || entera && foco === document.body ? ".pas-lista" : null;
  const scroll = entera ? 0 : document.querySelector(".pas-lista")?.scrollTop || 0;
  document.getElementById("central").replaceChildren(el("div", { clase: "pasado" }, ...partes.filter((x) => x)));
  if (era) document.querySelector(`.pasado ${era}`)?.focus({ preventScroll: true });
  const l = document.querySelector(".pas-lista");
  if (l) l.scrollTop = scroll;
}

function pintarRutaPasado(camino) {
  const partes = [];
  camino.forEach((t, i) => {
    if (i > 0) partes.push(el("span", { clase: "sep-ruta", texto: "›" }));
    partes.push(i === camino.length - 1
      ? el("span", { clase: "tramo actual", texto: t.nombre, attrs: { "aria-current": "page" } })
      : boton(t.nombre, () => entrarEnPasado(t.id), "tramo"));
  });
  document.getElementById("ruta").replaceChildren(...partes);
}

function filaDelPasado(f) {
  const x = el("div", {
    clase: `pas-fila estado-${f.estado}${f.carpeta ? " es-carpeta" : ""}${f.id === pas.sel ? " seleccionada" : ""}`,
    attrs: { role: "row", "aria-selected": String(f.id === pas.sel), "data-id": f.id },
    on: { click: () => seleccionarPasado(f.id), dblclick: () => (f.carpeta ? entrarEnPasado(f.id) : abrirDelPasado(f)) },
  },
  el("span", { clase: "celda col-nombre" }, el("span", { clase: "flecha", texto: f.carpeta ? "▸" : "·" }), el("span", { clase: "nombre-fila", texto: f.nombre, title: f.nombre })),
  el("span", { clase: "celda", texto: f.carpeta ? "Carpeta" : f.version ? `v${f.version}` : "—" }),
  el("span", { clase: "celda pas-comparado", texto: f.estado === "no_conservado" ? `(!) ${f.comparado}` : f.comparado, title: f.comparado }),
  el("span", { clase: "celda derecha", texto: f.carpeta ? "—" : tamano(f.tamano) }));
  return x;
}

function filaPasadoSel() {
  return pas.filas.find((f) => f.id === pas.sel) || null;
}

function seleccionarPasado(id) {
  pas.sel = id;
  for (const x of document.querySelectorAll(".pas-lista .pas-fila")) {
    const si = x.dataset.id === id;
    x.classList.toggle("seleccionada", si);
    x.setAttribute("aria-selected", String(si));
    if (si) x.scrollIntoView({ block: "nearest" });
  }
  pintarPanel();
  pintarMenus();
}

/** ← y →: el cambio anterior o el siguiente. */
function pasoDeCambio(n) {
  const v = pas.vista;
  if (!v) return;
  const seq = v.momento ? v.momento.seq + n : n > 0 ? 1 : 0;
  if (seq >= 1 && seq <= v.ultimo) irAlMomento({ seq });
}

/** Re Pág y Av Pág: el mismo momento, un día antes o después. */
function pasoDeDia(n) {
  const v = pas.vista;
  if (!v) return;
  const d = new Date(v.momento?.ms ?? v.creada_ms);
  d.setDate(d.getDate() + n);
  irAlMomento({ ms: Math.min(Math.max(d.getTime(), v.creada_ms), Date.now()) });
}

/** Las teclas de V-14.a. `true` si la tecla era suya. */
function teclaPasado(ev) {
  const campo = ev.target instanceof HTMLInputElement && ev.target.type !== "range";
  if (campo || ev.ctrlKey || ev.altKey || !document.getElementById("dialogo").hidden) return false;
  const f = filaPasadoSel();
  const accion = {
    ArrowLeft: () => pasoDeCambio(-1),
    ArrowRight: () => pasoDeCambio(1),
    PageUp: () => pasoDeDia(-1),
    PageDown: () => pasoDeDia(1),
    ArrowDown: () => moverSeleccionPasado(1),
    ArrowUp: () => moverSeleccionPasado(-1),
    Backspace: subirEnPasado,
    Enter: f && !(ev.target instanceof HTMLButtonElement) ? () => (f.carpeta ? entrarEnPasado(f.id) : abrirDelPasado(f)) : null,
  }[ev.key];
  if (!accion) return false;
  ev.preventDefault();
  accion();
  return true;
}

function moverSeleccionPasado(n) {
  if (!pas.filas.length) return;
  const i = pas.filas.findIndex((f) => f.id === pas.sel);
  seleccionarPasado(pas.filas[Math.max(0, Math.min(pas.filas.length - 1, i + n))].id);
}

/** V-14-E05: el panel, con las acciones sobre lo seleccionado. */
function pintarPanelPasado() {
  const p = document.getElementById("panel-contenido");
  const f = filaPasadoSel();
  const m = pas.vista?.momento;
  if (!f || !m) {
    p.replaceChildren(el("p", { texto: "No hay nada seleccionado." }),
      el("p", { clase: "tenue", texto: "Selecciona un archivo o una carpeta para abrirlo, guardar una copia o restaurarlo como estaba." }));
    return;
  }
  const partes = [
    el("h2", { clase: "titulo-panel", texto: f.nombre }),
    el("p", { clase: "tenue", texto: `${f.carpeta ? "Carpeta" : `Versión ${f.version ?? "—"}`} · como estaba ${diaYHora(m.ms)}` }),
  ];
  if (f.carpeta) {
    partes.push(el("div", { clase: "acciones-panel" },
      boton("Abrir", () => entrarEnPasado(f.id), "secundario"),
      boton("Restaurar como carpeta aparte…", () => restaurarCarpetaPasada(f), "primario")));
  } else {
    partes.push(el("div", { clase: "acciones-panel" },
      boton("Abrir", () => abrirDelPasado(f), "secundario", { disabled: !f.conservado, title: f.conservado ? "Una copia de solo lectura" : f.motivo }),
      boton("Guardar una copia…", () => guardarDelPasado(f), "secundario", { disabled: !f.conservado, title: f.conservado ? "" : f.motivo }),
      boton("Restaurar como estaba…", () => restaurarDelPasado(f), "primario", { disabled: !f.restaurable, title: f.motivo || "" }),
      boton("Ver historial", () => { exp.espacio = pas.espacio; abrirHistorial(pas.espacio, f.id); }, "secundario")));
  }
  if (!f.conservado) {
    partes.push(el("div", { clase: "panel-aviso", attrs: { role: "note" } },
      el("p", { clase: "aviso-titulo", texto: "(!) Contenido no conservado" }),
      el("p", { texto: "Este contenido se sobrescribió fuera de Atmosphere y no se guardó: no se puede recuperar." }),
      f.copia ? el("p", { texto: `Pero hay un archivo idéntico: ${f.copia.ruta}` }) : null,
      f.copia ? el("div", { clase: "acciones-panel" },
        boton("Abrir esa copia", () => abrirDelPasado(f), "secundario"),
        boton("Ir a esa copia", () => irAlElemento({ id: f.copia.id, espacio: pas.espacio, elemento: f.copia.ruta }), "secundario")) : null));
  }
  partes.push(linea("Comparado con hoy", f.comparado));
  if (!f.carpeta) partes.push(linea("Tamaño", tamano(f.tamano)));
  if (f.conservado && f.motivo) partes.push(el("p", { clase: "tenue", texto: f.motivo }));
  if (f.carpeta) partes.push(el("p", { clase: "tenue", texto: "Restaurarla crea una carpeta nueva al lado, con lo que tenía entonces. No cambia nada de lo que hay ahora." }));
  p.replaceChildren(...partes);
}

async function abrirDelPasado(f) {
  if (!f.conservado && !f.copia) return;
  try {
    await invocar("abrir_como_estaba", { espacio: pas.espacio, id: f.id, seq: pas.vista.momento.seq });
    document.getElementById("estado-tarea").textContent = `Abierta una copia de solo lectura de «${f.nombre}».`;
  } catch (e) {
    mostrarFallo(String(e));
  }
}

async function guardarDelPasado(f) {
  try {
    if (await invocar("guardar_como_estaba", { espacio: pas.espacio, id: f.id, seq: pas.vista.momento.seq })) {
      document.getElementById("estado-tarea").textContent = `Copia de «${f.nombre}» guardada.`;
    }
  } catch (e) {
    mostrarFallo(String(e));
  }
}

/** A-07 desde un momento pasado. */
async function restaurarDelPasado(f) {
  if (!f?.restaurable) return;
  const { espacio, vista } = pas;
  const texto = f.en_papelera
    ? `«${f.nombre}» saldrá de la papelera con el contenido que tenía ${diaYHora(vista.momento.ms)} (v${f.version}). Lo que tenía al borrarlo seguirá en su historial.`
    : `Se creará una versión nueva de «${f.nombre}» con el contenido de la v${f.version}, la que tenía ${diaYHora(vista.momento.ms)}. La versión actual (v${f.version_hoy}) seguirá en el historial. No cambia su nombre ni su carpeta de hoy.`;
  if (!await confirmar("Restaurar como estaba", texto, "Restaurar")) return;
  try {
    const r = await invocar("restaurar_como_estaba", { espacio, id: f.id, seq: vista.momento.seq });
    if (r.estado === "hecha") notificar(r.aviso, r.numero);
    else {
      dialogo(`${f.nombre} está abierto en otro programa`,
        el("p", { texto: "Windows no deja cambiarlo mientras está abierto. Atmosphere lo intentará de nuevo sola; en cuanto cierres el programa, se aplicará la restauración. Puedes cancelarla en Tareas." }));
    }
  } catch (e) {
    mostrarFallo(String(e));
  }
  await actualizarEspacios();
  if (ventana.vista === "pasado") await cargarPasado(0);
}

/** Una carpeta del pasado, aparte y con la fecha en el nombre (HU-1.35, A-14, D-88). */
async function restaurarCarpetaPasada(f) {
  const { espacio } = pas;
  const m = pas.vista.momento;
  let c;
  try {
    c = await invocar("carpeta_como_estaba", { espacio, id: f.id, seq: m.seq });
  } catch (e) {
    mostrarFallo(String(e));
    return;
  }
  const d = new Date(m.ms);
  const nombre = `${c.nombre} (como estaba el ${msADia(m.ms, false)} ${dosCifras(d.getHours())}.${dosCifras(d.getMinutes())})`;
  if (!c.cabe) {
    await elegirEn("No cabe", [el("p", { texto: `Hacen falta ${tamano(c.bytes)} y no quedan libres sin contar el espacio reservado.` })], [[null, "Cancelar", "primario"]]);
    return;
  }
  const falta = c.total_no_conservados;
  const contenido = [
    el("p", {}, "Se creará ", el("strong", { texto: nombre }), ` en ${c.destino}, con ${cuantos(c.archivos, "archivo", "archivos")} (${tamano(c.bytes)}) como estaban ${diaYHora(m.ms)}. No cambia nada de lo que hay ahora.`),
  ];
  if (falta) {
    contenido.push(el("p", {}, el("strong", { texto: `${cuantos(falta, "archivo de ese momento no se guardó", "archivos de ese momento no se guardaron")}` }), ` y no se ${falta === 1 ? "incluirá" : "incluirán"}:`),
      listaCorta(c.no_conservados, falta));
  }
  const si = await elegirEn(falta ? "Contenido no conservado" : "Restaurar como carpeta aparte", contenido,
    [[null, "Cancelar"], [true, falta ? "Continuar sin ellos" : "Restaurar", "primario"]]);
  if (!si) return;
  try {
    await invocar("restaurar_carpeta_como_estaba", { espacio, id: f.id, seq: m.seq, nombre });
    notificar("Restaurando la carpeta: el avance está en Tareas.");
  } catch (e) {
    mostrarFallo(String(e));
  }
  actualizarEspacios();
}

function listaCorta(rutas, total, max = 20) {
  return el("ul", { clase: "lista-grandes" }, ...rutas.slice(0, max).map((r) => el("li", { texto: r })),
    ...(total > max ? [el("li", { clase: "tenue", texto: `y ${(total - max).toLocaleString("es-ES")} más` })] : []));
}

// ── Comparar dos momentos (V-14.b) ──────────────────────────────────────────

const TIPOS_CAMBIO = [
  ["anadido", "Añadido", "añadido", "añadidos"],
  ["modificado", "Modificado", "modificado", "modificados"],
  ["movido", "Movido o renombrado", "movido o renombrado", "movidos o renombrados"],
  ["eliminado", "Eliminado", "eliminado", "eliminados"],
];

/** Compara `a` con `b` ({} = hoy). Sin `a`, hace una semana (o el principio). */
async function abrirMomentos(espacio = exp.espacio, a = null, b = {}) {
  if (!espacio) return;
  if (espacio !== mom.espacio || a) {
    mom.espacio = espacio;
    mom.a = a || { ms: Date.now() - 7 * 24 * 3600 * 1000 };
    mom.b = b;
    mom.tipo = "";
    mom.sel = null;
    if (!a) {
      try {
        const l = await invocar("linea_del_tiempo", { espacio });
        if (mom.a.ms < l.creada_ms) mom.a = { seq: 1 };
      } catch (e) {
        mostrarFallo(String(e));
        return;
      }
    }
  }
  ventana.vista = "momentos";
  marcarLateral();
  pintarMenus();
  document.getElementById("ruta").textContent = `${infoEspacio(espacio)?.nombre || ""}: comparar dos momentos`;
  await cargarMomentos(0);
}

async function cargarMomentos(desde) {
  const n = ++mom.pidiendo;
  if (!mom.datos) pintarMomentos();
  try {
    const d = await invocar("comparar_momentos", { espacio: mom.espacio, a: mom.a, b: mom.b, tipo: mom.tipo, desde, cuantos: POR_PAGINA });
    if (n !== mom.pidiendo || ventana.vista !== "momentos") return;
    mom.datos = d;
    mom.error = null;
    mom.filas = desde === 0 ? d.filas : mom.filas.concat(d.filas);
    if (!mom.filas.some((f) => f.id === mom.sel)) mom.sel = null;
  } catch (e) {
    if (n !== mom.pidiendo || ventana.vista !== "momentos") return;
    mom.error = String(e);
  }
  pintarMomentos();
  pintarPanel();
}

function pintarMomentos() {
  if (ventana.vista !== "momentos") return;
  const d = mom.datos;
  const e = infoEspacio(mom.espacio);
  const ultimo = Math.max(d?.b.seq || 1, pas.espacio === mom.espacio ? pas.linea?.ultimo || 1 : 1, mom.ultimo || 1);
  if (d && !mom.b.seq && !mom.b.ms) mom.ultimo = d.b.seq;
  const cambiar = (que) => (c) => { mom[que] = c; mom.sel = null; cargarMomentos(0); };
  const partes = [cabeceraVista("Comparar dos momentos", e?.nombre || "",
    boton("Ver como estaba en A", () => abrirPasado(mom.espacio, "", d ? { seq: d.a.seq } : {}), "secundario", { disabled: !d }),
    el("button", { type: "button", clase: "cerrar", texto: "✕", title: "Cerrar (Esc)", attrs: { "aria-label": "Cerrar" }, on: { click: cerrarMomentos } }))];
  partes.push(el("div", { clase: "pas-selector" },
    selectorMomento("A", d?.a, ultimo, cambiar("a")), selectorMomento("B", d?.b, ultimo, cambiar("b")),
    boton("B = hoy", () => cambiar("b")({}), "secundario")));
  if (mom.error) partes.push(el("p", { clase: "mensaje-error relleno", texto: mom.error }));
  else if (!d) partes.push(el("p", { clase: "tenue cargando relleno", texto: "Comparando" }));
  else {
    // V-14-E09: cada número filtra la lista.
    const filtro = (tipo, texto) => el("button", {
      type: "button", clase: `filtro${mom.tipo === tipo ? " activo" : ""}`, texto,
      attrs: { "aria-pressed": String(mom.tipo === tipo) },
      on: { click: () => { mom.tipo = mom.tipo === tipo ? "" : tipo; mom.sel = null; cargarMomentos(0); } },
    });
    const n = { anadido: d.anadidos, modificado: d.modificados, movido: d.movidos, eliminado: d.eliminados };
    partes.push(el("div", { clase: "mom-resumen", attrs: { role: "group", "aria-label": "Resumen de diferencias" } },
      el("span", { texto: `Entre ${diaYHora(d.a.ms)} y ${d.b.seq === mom.ultimo && !mom.b.seq && !mom.b.ms ? "hoy" : diaYHora(d.b.ms)}:` }),
      ...TIPOS_CAMBIO.map(([t, , uno, varios]) => filtro(t, cuantos(n[t], uno, varios))),
      mom.tipo ? boton("Ver todo", () => { mom.tipo = ""; cargarMomentos(0); }, "boton-texto") : null));
    if (!mom.filas.length) {
      partes.push(el("p", { clase: "relleno tenue", texto: mom.tipo ? "Nada de este tipo entre los dos momentos." : "No hay diferencias entre los dos momentos." }));
    } else {
      const lista = el("div", { clase: "lista mom-lista", attrs: { role: "grid", tabindex: "0", "aria-label": "Diferencias" }, on: { keydown: teclaMomentos } });
      for (const f of mom.filas) lista.append(filaDeMomento(f));
      if (mom.filas.length < d.total) {
        lista.append(el("p", { clase: "mas" }, boton(`Mostrar más (${mom.filas.length.toLocaleString("es-ES")} de ${d.total.toLocaleString("es-ES")})`, () => cargarMomentos(mom.filas.length), "boton-texto")));
      }
      partes.push(el("div", { clase: "tabla mom-tabla" },
        el("div", { clase: "mom-fila cabecera", attrs: { role: "row" } },
          ...["Cambio", "En A", "En B", "Versiones"].map((t) => el("span", { clase: "celda", texto: t, attrs: { role: "columnheader" } }))),
        lista));
    }
  }
  const foco = document.activeElement?.classList.contains("mom-lista");
  document.getElementById("central").replaceChildren(el("div", { clase: "pasado" }, ...partes.filter((x) => x)));
  if (foco) document.querySelector(".mom-lista")?.focus();
}

function tipoDeMomento(f) {
  if (f.por_regla) return f.tipos[0] === "anadido" ? "Dejó de ignorarse" : "Pasó a ignorarse";
  return f.tipos.map((t) => TIPOS_CAMBIO.find((x) => x[0] === t)[1]).join(" y ").replace(" y Movido", " y movido");
}

function versionesDeMomento(f) {
  if (f.carpeta) return f.dentro ? `+${f.dentro.toLocaleString("es-ES")} dentro` : "";
  if (f.version_a && f.version_b) return f.version_a === f.version_b ? `v${f.version_a}` : `v${f.version_a} → v${f.version_b}`;
  return `v${f.version_a ?? f.version_b ?? "—"}`;
}

function filaDeMomento(f) {
  const celda = (t) => el("span", { clase: "celda ruta-larga", texto: t || "—", title: t || "" });
  return el("div", {
    clase: `mom-fila${f.id === mom.sel ? " seleccionada" : ""}`,
    attrs: { role: "row", "aria-selected": String(f.id === mom.sel), "data-id": f.id },
    on: { click: () => seleccionarMomento(f.id), dblclick: () => compararElemento(f) },
  }, el("span", { clase: "celda", texto: tipoDeMomento(f), title: tipoDeMomento(f) }), celda(f.ruta_a), celda(f.ruta_b), el("span", { clase: "celda", texto: versionesDeMomento(f) }));
}

function seleccionarMomento(id) {
  mom.sel = id;
  for (const x of document.querySelectorAll(".mom-lista .mom-fila")) {
    const si = x.dataset.id === id;
    x.classList.toggle("seleccionada", si);
    x.setAttribute("aria-selected", String(si));
    if (si) x.scrollIntoView({ block: "nearest" });
  }
  pintarPanel();
}

function teclaMomentos(ev) {
  const i = mom.filas.findIndex((f) => f.id === mom.sel);
  if (ev.key === "ArrowDown" || ev.key === "ArrowUp") {
    ev.preventDefault();
    seleccionarMomento(mom.filas[Math.max(0, Math.min(mom.filas.length - 1, i + (ev.key === "ArrowDown" ? 1 : -1)))].id);
  } else if (ev.key === "Enter" && mom.filas[i]) compararElemento(mom.filas[i]);
}

/** V-14-E11: un modificado, con la versión de A a la izquierda y la de B a la derecha. */
async function compararElemento(f) {
  if (f.carpeta || !f.tipos.includes("modificado")) return;
  try {
    his.datos = await invocar("historial", { espacio: mom.espacio, id: f.id });
  } catch (e) {
    mostrarFallo(String(e));
    return;
  }
  exp.espacio = mom.espacio;
  his.espacio = mom.espacio;
  his.id = f.id;
  his.sel = f.version_b;
  his.marcadas = [];
  his.volver = () => abrirMomentos(mom.espacio);
  await abrirComparacion(f.version_a, f.version_b);
}

function pintarPanelMomentos() {
  const p = document.getElementById("panel-contenido");
  const f = mom.filas.find((x) => x.id === mom.sel);
  if (!f) {
    p.replaceChildren(el("p", { texto: "No hay nada seleccionado." }), el("p", { clase: "tenue", texto: "Selecciona una diferencia para ver qué pasó." }));
    return;
  }
  const ruta = f.ruta_b || f.ruta_a;
  const partes = [el("h2", { clase: "titulo-panel", texto: ruta.split("/").pop() }), el("p", { clase: "tenue", texto: tipoDeMomento(f) })];
  const botones = [];
  if (f.tipos.includes("modificado")) botones.push(boton(f.texto ? "Comparar las dos versiones" : "Ver las dos versiones", () => compararElemento(f), "primario"));
  if (!f.carpeta) botones.push(boton("Ver historial", () => { exp.espacio = mom.espacio; abrirHistorial(mom.espacio, f.id); }, "secundario"));
  if (f.ruta_a) botones.push(boton("Ver como estaba en A", () => verElementoEn(f, mom.datos.a.seq), "secundario"));
  if (f.ruta_b) botones.push(boton("Ir al elemento", () => irAlElemento({ id: f.id, espacio: mom.espacio, elemento: ruta }), "secundario"));
  partes.push(el("div", { clase: "acciones-panel" }, ...botones), linea("En A", f.ruta_a || "No estaba"), linea("En B", f.ruta_b || "Ya no estaba"));
  if (!f.carpeta) partes.push(linea("Versiones", versionesDeMomento(f)));
  else if (f.dentro) partes.push(linea("Dentro", cuantos(f.dentro, "elemento", "elementos")));
  p.replaceChildren(...partes);
}

/** Abre «Ver como estaba» en la carpeta donde estaba algo, con ello seleccionado. */
async function verElementoEn(x, seq) {
  const espacio = x.espacio || mom.espacio;
  let carpeta = "";
  const tramos = (x.ruta_a || "").split("/").slice(0, -1);
  try {
    // Se baja por la ruta de entonces.
    for (const t of tramos) {
      let id = null;
      for (let desde = 0; id === null;) {
        const v = await invocar("ver_como_estaba", { espacio, carpeta, cuando: { seq }, desde, cuantos: 1000 });
        id = v.filas.find((f) => f.carpeta && f.nombre === t)?.id ?? null;
        desde += v.filas.length;
        if (!v.filas.length || desde >= v.total) break;
      }
      if (id === null) break;
      carpeta = id;
    }
  } catch (e) {
    mostrarFallo(String(e));
    return;
  }
  await abrirPasado(espacio, carpeta, { seq });
  if (pas.filas.some((f) => f.id === x.id)) seleccionarPasado(x.id);
}

function cerrarMomentos() {
  mom.datos = null;
  if (pas.vista && pas.espacio === mom.espacio) {
    abrirPasado(pas.espacio, pas.carpeta, pas.cuando);
    return;
  }
  ir(mom.espacio, mom.espacio === exp.espacio ? exp.carpeta : "", false);
}

// ── Protegidos (HU-1.38; V-02-E07, V-07-E14, EA-06) ─────────────────────────

async function alternarProteccion() {
  const f = seleccionOrganizable();
  if (!f) return;
  try {
    const d = await invocar("detalle", { espacio: exp.espacio, id: f.id });
    if (d.protegido_por && !d.protegido) {
      notificar(`«${f.nombre}» está protegido por la carpeta «${d.protegido_por}»: quítale la protección a ella.`);
      return;
    }
    await ponerProteccion(exp.espacio, f.id, !d.protegido);
  } catch (e) {
    mostrarFallo(String(e));
  }
}

async function ponerProteccion(espacio, id, si) {
  try {
    const r = await invocar("proteger", { espacio, ids: [id], si });
    notificar(r.aviso, r.numero);
  } catch (e) {
    mostrarFallo(String(e));
  }
  if (ventana.vista === "explorador") await recargarLista(true);
  pintarPanel();
}

/** La confirmación aparte de lo protegido. `que`: «enviarlo a la papelera», «moverlo»… */
function confirmarProtegido(protegidos, que, principal) {
  const uno = protegidos.length === 1;
  return elegirEn("Está protegido", [
    el("p", {}, uno ? "Está protegido: " : `Hay ${cuantos(protegidos.length, "elemento protegido", "elementos protegidos")}: `, uno ? el("strong", { texto: protegidos[0] }) : null),
    uno ? null : listaCorta(protegidos, protegidos.length, 10),
    el("p", { texto: `Lo marcaste para que no se borrara ni se sustituyera sin querer. ¿Seguro que quieres ${que}?` }),
  ].filter((x) => x), [[null, "Cancelar", "primario"], [true, principal]]);
}

/** V-07-E14. */
function pintarProtegidos(c) {
  c.append(el("h3", { texto: "Elementos protegidos" }),
    el("p", { clase: "tenue", texto: "Atmosphere pide una confirmación aparte antes de enviarlos a la papelera, sustituirlos o moverlos. Lo que hagas en el Explorador no se puede impedir, pero queda en la actividad y en el historial. Proteger una carpeta protege lo que tiene dentro." }));
  const v = ajc.protegidos;
  if (!v) return;
  if (!v.length) {
    c.append(el("p", { texto: "No hay elementos protegidos. Puedes proteger un archivo o carpeta desde su panel o el menú Editar." }));
    return;
  }
  c.append(el("div", { clase: "tabla-simple protegidos", attrs: { role: "table", "aria-label": "Elementos protegidos" } },
    el("div", { clase: "ts-fila cabecera", attrs: { role: "row" } }, ...["Ruta", "Desde", ""].map((t) => el("span", { texto: t, attrs: { role: "columnheader" } }))),
    ...v.map((p) => el("div", { clase: "ts-fila", attrs: { role: "row" } },
      el("span", { clase: "ruta-larga", texto: `${p.ruta}${p.carpeta ? " (carpeta)" : ""}`, title: p.ruta, attrs: { role: "cell" } }),
      el("span", { texto: fecha(p.desde_ms), attrs: { role: "cell" } }),
      el("span", { clase: "ts-acciones", attrs: { role: "cell" } },
        boton("Ir", () => irAlElemento({ id: p.id, espacio: ajc.espacio, elemento: p.ruta }), "boton-texto"),
        boton("Quitar protección", async () => { await ponerProteccion(ajc.espacio, p.id, false); abrirAjustesCarpeta(ajc.espacio, "versiones"); }, "boton-texto"))))));
}

// ── Dejar de compartir (HU-1.11; A-19, V-07-E06) ────────────────────────────

async function quitarCarpetaCompartida(espacio = exp.espacio) {
  const e = infoEspacio(espacio);
  if (!e) return;
  const interna = /^[A-Za-z]:/.test(e.ruta) ? `${e.ruta.slice(0, 2)}\\.atmosphere` : ".atmosphere";
  const si = await elegirEn("Quitar carpeta compartida", [
    el("p", {}, el("strong", { texto: `Atmosphere dejará de gestionar ${e.nombre}.` }), ` Tus archivos se quedan en ${e.ruta} tal como están.`),
    el("p", { texto: `El historial (${tamano(e.ocupacion.gestion)}) se conserva en ${interna} por si vuelves a añadirla. Mientras tanto no se guardan versiones de lo que cambies.` }),
    e.anadir?.en_curso ? el("p", { clase: "marca-aviso", texto: "Se cancelará lo que se está añadiendo ahora." }) : null,
    el("p", { clase: "tenue", texto: "«Eliminar el historial» para recuperar ese espacio llegará más adelante." }),
  ].filter((x) => x), [[null, "Cancelar", "primario"], [true, "Quitar"]]);
  if (!si) return;
  document.getElementById("estado-tarea").textContent = `Dejando de compartir «${e.nombre}»…`;
  try {
    const aviso = await invocar("quitar_carpeta_compartida", { espacio });
    notificar(aviso);
    if (exp.espacio === espacio) Object.assign(exp, { espacio: null, carpeta: "", seleccion: null, vista: null, filas: [] });
    exp.atras = exp.atras.filter((x) => x.espacio !== espacio);
    exp.adelante = exp.adelante.filter((x) => x.espacio !== espacio);
    ana.tandas.delete(espacio);
    if (org.cortados?.espacio === espacio) org.cortados = null;
    mom.espacio = null;
    pas.vista = null;
  } catch (err) {
    mostrarFallo(String(err));
  }
  await abrirExplorador();
  pintarMenus();
  actualizarAvisos();
}

// ── Tareas y transferencias (V-12, fase 1: tareas locales) ─────────────────

const tareas = { filtro: "en_curso" };

async function abrirTareas() {
  ventana.vista = "tareas";
  marcarLateral();
  document.getElementById("ruta").textContent = "Tareas y transferencias";
  pintarNavegacion();
  pintarPanel();
  await actualizarEspacios();
  pintarTareas();
}

function listaDeTareas() {
  const v = [];
  for (const e of exp.espacios) {
    if (e.estado === "leyendo") {
      v.push({ e, tipo: "Leyendo la carpeta", grupo: "en_curso" });
    } else if (e.preparar) {
      const grupo = e.preparar.terminada ? "terminadas" : "en_curso";
      v.push({ e, tipo: "Preparando el historial", grupo });
    }
    if (e.error && !e.falta) v.push({ e, tipo: "Leyendo la carpeta", grupo: "con_error" });
    if (e.falta) v.push({ e, tipo: faltaCorta(e), grupo: "en_espera" });
    if (e.freno?.restaurando) v.push({ e, tipo: "Restaurando lo eliminado", grupo: "en_curso" });
    const vg = e.vigilancia;
    if (vg && (vg.pendientes > 0 || vg.error)) {
      v.push({ e, tipo: "Cambios en el disco", grupo: vg.error && !vg.pendientes ? "con_error" : "en_curso" });
    }
    if (vg?.arranque) {
      v.push({ e, tipo: "Cambios con la app cerrada", grupo: vg.arranque.ms_lectura === null ? "en_curso" : "terminadas" });
    }
    for (const p of e.restauraciones || []) {
      v.push({ e, tipo: "Restaurar", grupo: "en_espera", restauracion: p });
    }
    if (e.anadir?.en_curso) v.push({ e, tipo: "Añadiendo archivos", grupo: "en_curso" });
    else if (e.anadir?.ultima) v.push({ e, tipo: "Añadiendo archivos", grupo: e.anadir.ultima.fallidos.length ? "con_error" : "terminadas" });
    if (e.registro?.comprobando) v.push({ e, tipo: "Comprobando el registro", grupo: "en_curso" });
    if (e.coherencia?.en_curso) v.push({ e, tipo: "Comprobando la carpeta", grupo: "en_curso" });
    if (vg?.sin_espacio) v.push({ e, tipo: "Historial en pausa: poco espacio", grupo: "en_espera" });
    const av = e.antivirus;
    if (av && av.estado !== "no_aplica") {
      v.push({
        e,
        tipo: "Análisis del antivirus",
        grupo: av.estado === "analizando" ? "en_curso" : av.estado === "no_analizado" ? "con_error" : "terminadas",
      });
    }
  }
  return v;
}

function pintarTareas() {
  if (ventana.vista !== "tareas") return;
  const todas = listaDeTareas();
  const grupos = [["en_curso", "En curso"], ["en_espera", "En espera"], ["terminadas", "Terminadas"], ["con_error", "Con error"]];
  const filtros = el("div", { clase: "filtros", attrs: { role: "tablist" } },
    ...grupos.map(([g, t]) => el("button", {
      type: "button",
      clase: `filtro ${tareas.filtro === g ? "activo" : ""}`,
      texto: `${t} ${todas.filter((x) => x.grupo === g).length}`,
      attrs: { role: "tab", "aria-selected": String(tareas.filtro === g) },
      on: { click: () => { tareas.filtro = g; pintarTareas(); } },
    })));
  const filas = todas.filter((x) => x.grupo === tareas.filtro).map(({ e, tipo, restauracion }) => {
    const partes = [el("div", { clase: "tarea-titulo", texto: restauracion
      ? `Restaurar la v${restauracion.desde} de ${restauracion.ruta} · ${e.nombre}`
      : `${tipo} · ${e.nombre} (este equipo)` })];
    if (restauracion) {
      partes.push(el("p", { texto: "Esperando: el archivo está abierto en otro programa. Se completará sola en cuanto lo cierres." }),
        el("p", { clase: "tenue", texto: `Pedida ${fecha(restauracion.pedida_ms)}.` }),
        boton("Cancelar la restauración", () => {
          his.espacio = e.id;
          cancelarRestauracion(restauracion.id, restauracion.ruta);
        }, "secundario"));
    } else if (e.falta) {
      partes.push(el("p", { texto: `${e.falta.titulo} ${e.falta.texto}` }),
        el("div", { clase: "tarea-acciones" }, boton("Ver", () => ir(e.id, "", true))));
    } else if (tipo === "Restaurando lo eliminado") {
      const [hechos, total] = e.freno.restaurando;
      const pc = total ? Math.floor((100 * hechos) / total) : 0;
      partes.push(el("div", { clase: "barra", attrs: { role: "progressbar", "aria-valuenow": String(pc), "aria-valuemin": "0", "aria-valuemax": "100" } },
        el("div", { clase: `barra-relleno p${Math.round(pc / 5) * 5}` })),
        el("p", { texto: `${hechos.toLocaleString("es-ES")} de ${cuantos(total, "elemento", "elementos")}` }));
    } else if (tipo === "Añadiendo archivos") {
      const a = e.anadir;
      if (a.en_curso) {
        const pc = porcentajeAnadir(a);
        partes.push(el("div", { clase: "barra", attrs: { role: "progressbar", "aria-valuenow": String(pc), "aria-valuemin": "0", "aria-valuemax": "100" } },
          el("div", { clase: `barra-relleno p${Math.round(pc / 5) * 5}` })),
          el("p", { texto: `«${a.nombre}» · ${avanceAnadir(a)}` }),
          el("div", { clase: "tarea-acciones" }, boton("Cancelar", () => cancelarAnadir(e.id), "secundario")));
      } else {
        partes.push(el("p", { texto: `${a.ultima.aviso} (${tamano(a.ultima.bytes)} en ${duracion(Math.max(1, Math.round(a.ultima.ms / 1000)))}).` }));
        if (a.ultima.fallidos.length) partes.push(el("ul", { clase: "lista-grandes" }, ...a.ultima.fallidos.slice(0, 20).map((f) => el("li", { texto: `${f.ruta}: ${f.motivo}` }))));
      }
    } else if (tipo === "Comprobando el registro") {
      partes.push(el("p", { texto: "Recorriendo toda la cadena del registro y sus puntos de control firmados." }));
    } else if (tipo === "Comprobando la carpeta") {
      const co = e.coherencia;
      const pc = co.total ? Math.min(100, Math.floor((100 * co.leidos) / co.total)) : 0;
      partes.push(el("p", { texto: FASES_COHERENCIA[co.fase] || "Comprobando…" }),
        el("div", { clase: "barra", attrs: { role: "progressbar", "aria-valuenow": String(pc), "aria-valuemin": "0", "aria-valuemax": "100" } },
          el("div", { clase: `barra-relleno p${Math.round(pc / 5) * 5}` })),
        el("div", { clase: "tarea-acciones" },
          boton("Ver", () => abrirAjustesCarpeta(e.id, "general")),
          boton("Cancelar", async () => { await invocar("cancelar_coherencia", { espacio: e.id }); actualizarEspacios(); }, "secundario")));
    } else if (tipo === "Historial en pausa: poco espacio") {
      const vg = e.vigilancia;
      partes.push(el("p", { texto: `Quedan ${tamano(vg.libre ?? 0)} libres y Atmosphere reserva ${tamano(vg.reserva)}. Los cambios se registran sin copia de la versión anterior hasta que liberes espacio.` }));
      if (vg.sin_copia_por_espacio) partes.push(el("p", { clase: "tenue", texto: `${cuantos(vg.sin_copia_por_espacio, "versión guardada", "versiones guardadas")} sin copia desde que se abrió la app.` }));
      partes.push(el("div", { clase: "tarea-acciones" }, boton("Ver qué ocupa espacio", () => abrirAjustes("estado"))));
    } else if (tipo === "Cambios con la app cerrada") {
      partes.push(el("p", { texto: textoArranque(e.vigilancia.arranque) }));
    } else if (tipo === "Análisis del antivirus") {
      partes.push(...lineaAntivirus(e.antivirus));
    } else if (tipo === "Cambios en el disco") {
      const vg = e.vigilancia;
      const tanda = tandaDe(e);
      if (tanda) {
        const pc = Math.floor((100 * tanda[0]) / tanda[1]);
        partes.push(el("div", { clase: "barra", attrs: { role: "progressbar", "aria-valuenow": String(pc), "aria-valuemin": "0", "aria-valuemax": "100" } },
          el("div", { clase: `barra-relleno p${Math.round(pc / 5) * 5}` })),
          el("p", { texto: `${tanda[0].toLocaleString("es-ES")} de ${tanda[1].toLocaleString("es-ES")} cambios. Si se siguen copiando archivos, el total crece.` }));
      } else if (vg.pendientes) partes.push(el("p", { texto: `${cuantos(vg.pendientes, "cambio", "cambios")} por guardar (se espera a que cada archivo lleve 2 s sin cambiar).` }));
      partes.push(el("p", { clase: "tenue", texto: `Desde que se abrió: ${cuantos(vg.versiones, "versión guardada", "versiones guardadas")}, ${cuantos(vg.sin_cambios, "guardado sin cambios", "guardados sin cambios")}, ${cuantos(vg.nuevos, "elemento nuevo", "elementos nuevos")}.` }));
      if (vg.error) partes.push(el("p", { clase: "mensaje-error", texto: vg.error }));
    } else if (tipo === "Leyendo la carpeta" && e.estado === "leyendo") {
      partes.push(el("div", { clase: "tenue", texto: `${e.leidos.toLocaleString("es-ES")} elementos leídos` }));
    } else if (tareas.filtro === "con_error") {
      partes.push(el("div", { clase: "mensaje-error", texto: `Con error: ${e.error}` }));
    } else if (e.preparar) {
      const pr = e.preparar;
      const pc = porcentaje(pr);
      const barra = el("div", { clase: "barra", attrs: { role: "progressbar", "aria-valuenow": String(pc), "aria-valuemin": "0", "aria-valuemax": "100" } },
        el("div", { clase: `barra-relleno p${Math.round(pc / 5) * 5}` }));
      const cuanto = `${pc} % · ${pr.hechos_archivos.toLocaleString("es-ES")} de ${pr.total_archivos.toLocaleString("es-ES")} archivos · ${tamano(pr.hechos_bytes)} de ${tamano(pr.total_bytes)}`;
      const estado = pr.terminada ? `Terminada en ${duracion(Math.round((pr.duracion_ms || 0) / 1000))}`
        : e.estado === "en_pausa" ? "En pausa"
        : pr.quedan_s === null ? "En curso · calculando…" : `En curso · quedan ~${duracion(pr.quedan_s)}`;
      partes.push(barra, el("div", { clase: "tenue", texto: cuanto }), el("div", { texto: estado }));
      if (pr.con_problemas) partes.push(el("div", { clase: "marca-aviso", texto: `${pr.con_problemas.toLocaleString("es-ES")} archivos no se han podido leer (en uso o desaparecidos)` }));
      const acciones = el("div", { clase: "tarea-acciones" });
      if (!pr.terminada) {
        acciones.append(e.estado === "en_pausa"
          ? boton("Reanudar", async () => { await invocar("reanudar", { espacio: e.id }); actualizarEspacios(); })
          : boton("Pausar", async () => { await invocar("pausar", { espacio: e.id }); actualizarEspacios(); }));
      }
      acciones.append(boton("Ver carpeta", () => ir(e.id, "", true)));
      partes.push(acciones);
    }
    return el("div", { clase: "tarea" }, ...partes);
  });
  document.getElementById("central").replaceChildren(
    el("div", { clase: "tareas" },
      cabeceraVista("Tareas y transferencias", null),
      filtros,
      ...(filas.length ? filas : [el("p", { clase: "tenue", texto: "Nada por aquí." })])));
}

// ── Actividad (V-05; HU-1.36) y comprobar el registro (HU-1.37) ────────────

const act = {
  espacio: "",        // "" = todas las carpetas compartidas
  filtro: { tipos: [], desde: null, hasta: null, carpeta: "", solo_avisos: false },
  entradas: [],
  total: 0,
  siguiente: null,    // por dónde seguir (lo devuelve el núcleo)
  sel: null,          // índice de la entrada seleccionada
  pidiendo: 0,
  error: null,
  comprobacion: null, // la última «Comprobar el registro» de esta vista: ComprobacionVista[]
  comprobando: false,
};

/** Cada tipo, en palabras: el filtro y la columna Acción (V-05-E03). */
const TIPOS_ACTIVIDAD = [
  ["compartir", "Compartir la carpeta"],
  ["anadir", "Añadidos"],
  ["version", "Versiones nuevas"],
  ["version_app", "Sustituidos al añadir"],
  ["version_sin_copia", "Versiones sin copia (falta espacio)"],
  ["sobrescrita", "Sustituidos sin poder recuperar"],
  ["purgada", "Versiones antiguas que dejan de conservarse"],
  ["restauracion", "Restauraciones"],
  ["incluida", "Dejan de ignorarse"],
  ["ignorada", "Pasan a ignorarse"],
  ["renombrado", "Renombrados"],
  ["movido", "Movidos"],
  ["papelera", "Enviados a la papelera"],
  ["eliminado_fuera", "Eliminados fuera de Atmosphere"],
  ["eliminado_sin_copia", "Eliminados sin poder recuperarlos"],
  ["restaurada", "Restaurados de la papelera"],
  ["duplicado", "Posibles duplicados"],
  ["protegido", "Protegidos"],
  ["desprotegido", "Dejan de estar protegidos"],
  ["dejada", "Dejar de compartir"],
  ["reanudada", "Volver a compartir"],
  ["freno", "Freno de seguridad"],
  ["freno_decidido", "Decisiones del freno"],
];

/** La ruta de la carpeta abierta en el explorador («» en la raíz). */
function carpetaAbierta() {
  const c = exp.vista?.camino || [];
  return c.slice(1).map((t) => t.nombre).join("/");
}

/** La acción de una entrada en palabras. */
function accionEnPalabras(e) {
  const v = (e.marca || "").split(",")[0];
  switch (e.tipo) {
    case "compartir": return "Compartió la carpeta";
    case "anadir": return "Añadió";
    case "version": return "Nueva versión (fuera de Atmosphere)";
    case "version_app": return "Sustituyó por una versión nueva (al añadir)";
    case "version_sin_copia": return "Nueva versión sin copia: falta espacio";
    case "sobrescrita": return `Sustituido fuera de Atmosphere: la ${v} no se conserva`;
    case "duplicado": return `Añadió un posible duplicado de «${(e.duplicado_de?.ruta || "").split("/").pop()}»`;
    case "protegido": return "Protegió";
    case "desprotegido": return "Quitó la protección";
    case "dejada": return "Dejó de compartir la carpeta";
    case "reanudada": return "Volvió a compartir la carpeta";
    case "freno": return "Freno de seguridad activado";
    case "freno_decidido": return "Revisó el freno de seguridad";
    case "purgada": return `Dejó de conservar la ${v} (límite de versiones)`;
    case "restauracion": {
      const [de, a] = (e.marca || "").split(" → ");
      return `Restauró la ${de} (ahora es la ${a})`;
    }
    case "incluida": return "Dejó de ignorarse";
    case "ignorada": return "Pasó a ignorarse (reglas)";
    case "renombrado": return `Renombró «${(e.marca || "").split("/").pop()}»`;
    case "movido": return `Movió desde «${e.marca || "(raíz)"}»`;
    case "papelera": return "Envió a la papelera";
    case "eliminado_fuera": return "Eliminado fuera de Atmosphere (en la papelera)";
    case "eliminado_sin_copia": return "Eliminado fuera de Atmosphere sin poder recuperarlo";
    case "restaurada": return "Restauró de la papelera";
    case "deshecha": return "Deshizo una carpeta nueva";
    default: return e.accion;
  }
}

/** Qué pasó y qué se puede hacer, para las entradas de aviso (V-05-E04). */
function explicacionAviso(e) {
  if (e.tipo === "eliminado_sin_copia") {
    return `Se eliminó fuera de Atmosphere y no había copia previa (un archivo multimedia o de más de 50 MB). Aparece en la Papelera de Atmosphere, pero no se puede recuperar desde aquí: búscalo en ${papeleraDelSistema()}.`;
  }
  if (e.tipo === "sobrescrita") {
    return "Otro programa cambió este archivo y no había copia de la versión anterior: era un archivo multimedia, uno grande o un documento que se escribió encima de sí mismo. Esa versión sigue en el historial, pero ya no se puede abrir ni restaurar.";
  }
  if (e.tipo === "duplicado") {
    return `Alguien copió fuera de Atmosphere un archivo que ya estaba: tiene el mismo contenido que ${e.duplicado_de?.ruta}. Si sobra uno, puedes enviarlo a la papelera.`;
  }
  if (e.tipo === "freno") {
    return "Se borraron o cambiaron muchos archivos seguidos. En Aprobaciones puedes ver cuáles y restaurar lo eliminado.";
  }
  if (e.tipo === "version_sin_copia") {
    return "Cuando cambió, en el disco quedaba menos espacio libre que la reserva. Atmosphere registró el cambio, pero no pudo guardar su copia. Si el archivo sigue igual cuando vuelva a haber espacio, la copia se guarda sola; si cambia antes, esta versión no se podrá recuperar.";
  }
  return null;
}

/** V-05: abre la actividad de una carpeta compartida (o de todas) y, si se da, de una
 *  carpeta dentro de ella. */
async function abrirActividad(espacio = "", carpeta = "") {
  if (ventana.vista !== "actividad" || espacio !== act.espacio || carpeta !== act.filtro.carpeta) {
    act.espacio = espacio || "";
    act.filtro = { tipos: [], desde: null, hasta: null, carpeta: espacio ? carpeta : "", solo_avisos: false };
    act.comprobacion = null;
  }
  ventana.vista = "actividad";
  marcarLateral();
  document.getElementById("ruta").textContent = "Actividad";
  pintarNavegacion();
  if (!exp.espacios.length) await actualizarEspacios();
  await cargarActividad(false);
}

/** Pide la primera página (o la siguiente, con `mas`). */
async function cargarActividad(mas) {
  const n = ++act.pidiendo;
  try {
    const r = await invocar("actividad", {
      espacio: act.espacio,
      filtro: act.filtro,
      desde: mas ? act.siguiente : null,
    });
    if (n !== act.pidiendo) return;
    act.entradas = mas ? act.entradas.concat(r.entradas) : r.entradas;
    act.total = r.total;
    act.siguiente = r.siguiente;
    act.error = null;
    if (!mas) act.sel = act.entradas.length ? 0 : null;
  } catch (e) {
    if (n !== act.pidiendo) return;
    act.entradas = [];
    act.total = 0;
    act.siguiente = null;
    act.sel = null;
    act.error = String(e);
  }
  pintarActividad();
  pintarPanel();
}

function cambiarFiltro(cambio) {
  Object.assign(act.filtro, cambio);
  cargarActividad(false);
}

/** Un día del selector de fechas («2026-12-16») a milisegundos, a las 0:00 de aquí. */
function diaAMs(texto, siguiente) {
  if (!texto) return null;
  const [a, m, d] = texto.split("-").map(Number);
  return new Date(a, m - 1, d + (siguiente ? 1 : 0)).getTime();
}

function msADia(ms, anterior) {
  if (ms === null || ms === undefined) return "";
  const d = new Date(ms - (anterior ? 1 : 0));
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

/** V-05-E02: los filtros, y los activos como etiquetas con ✕. */
function filtrosActividad() {
  const carpeta = el("select", { attrs: { "aria-label": "Carpeta compartida" } },
    el("option", { texto: "Todas las carpetas compartidas", attrs: { value: "" } }),
    ...exp.espacios.map((e) => el("option", { texto: e.nombre, attrs: { value: e.id } })));
  carpeta.value = act.espacio;
  carpeta.addEventListener("change", () => {
    act.espacio = carpeta.value;
    act.filtro.carpeta = "";
    cargarActividad(false);
  });
  const tipo = el("select", { attrs: { "aria-label": "Acción" } },
    el("option", { texto: "Todas las acciones", attrs: { value: "" } }),
    ...TIPOS_ACTIVIDAD.map(([id, t]) => el("option", { texto: t, attrs: { value: id } })));
  tipo.value = act.filtro.tipos[0] || "";
  tipo.addEventListener("change", () => cambiarFiltro({ tipos: tipo.value ? [tipo.value] : [] }));
  const desde = el("input", { type: "date", attrs: { "aria-label": "Desde" } });
  desde.value = msADia(act.filtro.desde, false);
  desde.addEventListener("change", () => cambiarFiltro({ desde: diaAMs(desde.value, false) }));
  const hasta = el("input", { type: "date", attrs: { "aria-label": "Hasta (incluido)" } });
  hasta.value = msADia(act.filtro.hasta, true);
  hasta.addEventListener("change", () => cambiarFiltro({ hasta: diaAMs(hasta.value, true) }));
  const avisos = el("input", { type: "checkbox", attrs: { id: "solo-avisos" } });
  avisos.checked = act.filtro.solo_avisos;
  avisos.addEventListener("change", () => cambiarFiltro({ solo_avisos: avisos.checked }));
  const fila = el("div", { clase: "act-filtros" },
    carpeta, tipo,
    el("label", { clase: "act-fecha" }, el("span", { texto: "Desde" }), desde),
    el("label", { clase: "act-fecha" }, el("span", { texto: "Hasta" }), hasta),
    el("label", { clase: "act-casilla" }, avisos, el("span", { texto: "Solo avisos" })));
  const etiquetas = [];
  const quitar = (texto, cambio) => etiquetas.push(el("span", { clase: "act-etiqueta" },
    el("span", { texto }),
    el("button", { type: "button", clase: "cerrar", texto: "✕", attrs: { "aria-label": `Quitar el filtro «${texto}»` }, on: { click: () => cambiarFiltro(cambio) } })));
  if (act.filtro.carpeta) quitar(`Dentro de ${act.filtro.carpeta}`, { carpeta: "" });
  if (act.filtro.tipos.length) {
    quitar(TIPOS_ACTIVIDAD.find(([id]) => id === act.filtro.tipos[0])?.[1] || act.filtro.tipos[0], { tipos: [] });
  }
  if (act.filtro.desde !== null) quitar(`Desde ${new Date(act.filtro.desde).toLocaleDateString("es-ES")}`, { desde: null });
  if (act.filtro.hasta !== null) quitar(`Hasta ${new Date(act.filtro.hasta - 1).toLocaleDateString("es-ES")}`, { hasta: null });
  if (act.filtro.solo_avisos) quitar("Solo avisos", { solo_avisos: false });
  return [fila, etiquetas.length ? el("div", { clase: "act-etiquetas" }, ...etiquetas) : null];
}

function hayFiltros() {
  const f = act.filtro;
  return f.carpeta || f.tipos.length || f.desde !== null || f.hasta !== null || f.solo_avisos;
}

/** V-05-E07: resultado de «Comprobar el registro». */
function franjaComprobacion() {
  if (act.comprobando) {
    return el("div", { clase: "act-resultado", attrs: { role: "status" }, texto: "Comprobando el registro…" });
  }
  const r = act.comprobacion;
  if (!r) return null;
  if (!r.length) {
    return el("div", { clase: "act-resultado", attrs: { role: "status" }, texto: "No hay carpetas compartidas que comprobar." });
  }
  const malas = r.filter((x) => !x.resultado.correcta);
  if (!malas.length) {
    const entradas = r.reduce((s, x) => s + x.resultado.entradas, 0);
    const ultima = Math.max(...r.map((x) => x.resultado.ultima_ms || 0));
    return el("div", { clase: "act-resultado bien", attrs: { role: "status" },
      texto: `Registro correcto: ${cuantos(entradas, "entrada comprobada", "entradas comprobadas")}${ultima ? `, la última ${fecha(ultima)}` : ""}.` });
  }
  const m = malas[0];
  const desde = m.resultado.fecha_ms ? ` a partir de la entrada del ${fecha(m.resultado.fecha_ms)}` : "";
  const partes = [
    el("strong", { texto: `El registro de ${m.nombre} se ha modificado fuera de Atmosphere${desde}.` }),
    el("span", { texto: ` ${m.resultado.motivo.charAt(0).toUpperCase()}${m.resultado.motivo.slice(1)}. ${m.resultado.desde > 1 ? "Las entradas anteriores son correctas." : ""}` }),
  ];
  return el("div", { clase: "act-resultado peligro", attrs: { role: "alert" } },
    el("span", {}, ...partes),
    boton("Ver la entrada", () => verEntradaAlterada(m), "secundario"));
}

/** Lleva a la primera entrada que puede estar cambiada. */
async function verEntradaAlterada(m) {
  act.espacio = m.id;
  act.filtro = { tipos: [], desde: null, hasta: null, carpeta: "", solo_avisos: false };
  await cargarActividad(false);
  while (!act.entradas.some((e) => e.log_id <= m.resultado.hasta) && act.siguiente) {
    await cargarActividad(true);
  }
  const i = act.entradas.findIndex((e) => e.log_id <= m.resultado.hasta && e.log_id >= m.resultado.desde);
  if (i >= 0) seleccionarEntrada(i);
}

async function comprobarRegistro() {
  act.comprobando = true;
  pintarActividad();
  try {
    act.comprobacion = await invocar("comprobar_registro", { espacio: act.espacio });
  } catch (e) {
    mostrarFallo(String(e));
  }
  act.comprobando = false;
  pintarActividad();
  actualizarEspacios();
}

function pintarActividad() {
  if (ventana.vista !== "actividad") return;
  const todas = !act.espacio;
  const e = infoEspacio(act.espacio);
  const sub = todas ? "Todas las carpetas compartidas de este equipo"
    : `${e ? e.nombre : ""}${act.filtro.carpeta ? ` › ${act.filtro.carpeta.replaceAll("/", " › ")}` : ""}`;
  const partes = [
    cabeceraVista("Actividad", sub,
      boton(act.comprobando ? "Comprobando…" : "Comprobar el registro", comprobarRegistro, "secundario", { disabled: act.comprobando })),
    franjaComprobacion(),
    ...filtrosActividad(),
  ];
  if (act.error) {
    partes.push(el("p", { clase: "mensaje-error relleno", texto: act.error }));
  } else if (!act.entradas.length) {
    partes.push(hayFiltros()
      ? el("div", { clase: "relleno" }, el("p", { texto: "Ninguna entrada coincide con estos filtros." }),
        boton("Quitar filtros", () => cambiarFiltro({ tipos: [], desde: null, hasta: null, carpeta: "", solo_avisos: false }), "secundario"))
      : el("p", { clase: "relleno tenue", texto: todas ? "Todavía no hay actividad." : `Todavía no hay actividad en ${e ? e.nombre : "esta carpeta"}.` }));
  } else {
    partes.push(el("p", { clase: "act-cuenta tenue", texto: hayFiltros()
      ? `${cuantos(act.total, "entrada", "entradas")} con estos filtros`
      : cuantos(act.total, "entrada", "entradas") }));
    const cabecera = el("div", { clase: `act-fila cabecera${todas ? " con-carpeta" : ""}`, attrs: { role: "row" } },
      el("span", { clase: "celda", texto: "Fecha", attrs: { role: "columnheader" } }),
      el("span", { clase: "celda", texto: "Acción", attrs: { role: "columnheader" } }),
      el("span", { clase: "celda", texto: "Elemento", attrs: { role: "columnheader" } }),
      todas ? el("span", { clase: "celda", texto: "Carpeta", title: "Carpeta compartida", attrs: { role: "columnheader" } }) : null,
      el("span", { clase: "celda derecha", texto: "Nº cambio", title: "Nº de cambio", attrs: { role: "columnheader" } }));
    const lista = el("div", {
      clase: "lista act-lista",
      attrs: { role: "grid", tabindex: "0", "aria-label": "Actividad" },
      on: { keydown: teclaActividad },
    });
    act.entradas.forEach((x, i) => lista.append(filaActividad(x, i, todas)));
    const tabla = el("div", { clase: "tabla act-tabla" }, cabecera, lista);
    partes.push(tabla);
    if (act.siguiente) {
      partes.push(el("div", { clase: "relleno" }, boton(`Cargar más (${(act.total - act.entradas.length).toLocaleString("es-ES")} más)`, () => cargarActividad(true), "secundario")));
    }
  }
  const foco = document.activeElement?.classList.contains("act-lista");
  document.getElementById("central").replaceChildren(el("div", { clase: "actividad" }, ...partes));
  if (foco) document.querySelector(".act-lista")?.focus();
}

function filaActividad(x, i, todas) {
  const f = el("div", {
    clase: `act-fila${i === act.sel ? " seleccionada" : ""}${x.aviso ? " aviso" : ""}${todas ? " con-carpeta" : ""}`,
    attrs: { role: "row", "aria-selected": String(i === act.sel) },
    on: { click: () => seleccionarEntrada(i), dblclick: () => irAlElemento(x) },
  },
  el("span", { clase: "celda", texto: fecha(x.fecha) }),
  el("span", { clase: "celda", title: accionEnPalabras(x) },
    x.aviso ? el("span", { clase: "marca-aviso", texto: "(!) ", attrs: { "aria-label": "Aviso" } }) : null,
    el("span", { texto: accionEnPalabras(x) })),
  el("span", { clase: "celda", texto: x.elemento, title: x.elemento }),
  todas ? el("span", { clase: "celda tenue", texto: x.carpeta_compartida }) : null,
  el("span", { clase: "celda derecha", texto: x.seq === null ? "—" : x.seq.toLocaleString("es-ES") }));
  f.dataset.i = String(i);
  return f;
}

function seleccionarEntrada(i) {
  act.sel = i;
  for (const f of document.querySelectorAll(".act-lista .act-fila")) {
    const si = f.dataset.i === String(i);
    f.classList.toggle("seleccionada", si);
    f.setAttribute("aria-selected", String(si));
    if (si) f.scrollIntoView({ block: "nearest" });
  }
  pintarPanel();
}

function teclaActividad(ev) {
  if (!act.entradas.length) return;
  const i = act.sel ?? 0;
  if (ev.key === "ArrowDown" || ev.key === "ArrowUp") {
    ev.preventDefault();
    seleccionarEntrada(Math.max(0, Math.min(act.entradas.length - 1, i + (ev.key === "ArrowDown" ? 1 : -1))));
  } else if (ev.key === "Enter") {
    irAlElemento(act.entradas[i]);
  }
}

/** V-05-E05: el detalle de la entrada seleccionada. */
function pintarPanelActividad() {
  const p = document.getElementById("panel-contenido");
  const x = act.sel === null ? null : act.entradas[act.sel];
  if (!x) {
    p.replaceChildren(el("p", { texto: "No hay nada seleccionado." }),
      el("p", { clase: "tenue", texto: "Selecciona una entrada para ver qué pasó." }));
    return;
  }
  const partes = [
    el("h2", { clase: "titulo-panel", texto: accionEnPalabras(x) }),
    el("p", { clase: "tenue", texto: `${fecha(x.fecha)} · ${x.equipo}` }),
    linea("Elemento", el("span", { texto: x.elemento })),
    linea("Carpeta compartida", el("span", { texto: x.carpeta_compartida })),
  ];
  if (x.resultado !== "aplicada" && x.resultado !== "hecho") partes.push(linea("Resultado", el("span", { texto: x.resultado })));
  const exp2 = explicacionAviso(x);
  if (exp2) partes.push(el("p", { clase: "panel-aviso", texto: exp2 }));
  if (x.id) {
    partes.push(el("div", { clase: "acciones-panel" },
      x.duplicado_de ? boton("Ver los dos", () => verLosDos(x), "primario") : null,
      boton("Ir al elemento", () => irAlElemento(x), x.duplicado_de ? "secundario" : "primario"),
      x.tipo !== "compartir" ? boton("Ver el historial", () => historialDeEntrada(x), "secundario") : null));
  }
  const tecnica = el("details", {},
    el("summary", { texto: "Información técnica" }),
    linea("Entrada del registro", el("span", { texto: `nº ${x.log_id.toLocaleString("es-ES")}` })),
    linea("Nº de cambio", el("span", { texto: x.seq === null ? "—" : String(x.seq) })),
    linea("Acción y resultado", el("span", { clase: "huella", texto: `${x.accion} · ${x.resultado}` })),
    x.marca ? linea("Marca", el("span", { texto: x.marca })) : null,
    linea("Firmada por", el("span", { texto: x.equipo })));
  partes.push(tecnica);
  p.replaceChildren(...partes);
}

/** «Posible duplicado › Ver los dos»: dónde está hoy cada uno, para ir a él. */
async function verLosDos(x) {
  const lado = async (id, ruta) => {
    let u = null;
    let d = null;
    try {
      u = await invocar("ubicar", { espacio: x.espacio, id });
      if (u.ruta !== null) d = await invocar("detalle", { espacio: x.espacio, id });
    } catch { /* ya no está */ }
    return el("div", { clase: "lado-choque" },
      el("p", { clase: "lado-nombre", texto: (u?.ruta || ruta).split("/").pop() }),
      el("p", { clase: "tenue", texto: u?.ruta ? `En ${[x.carpeta_compartida, ...u.ruta.split("/").slice(0, -1)].join(" › ")}` : "Ya no está en la carpeta compartida" }),
      d ? el("p", { clase: "tenue", texto: `${tamano(d.tamano)} · ${fecha(d.fecha_ms)}` }) : null,
      u?.ruta ? boton("Ir a este", () => { cerrarDialogo(); irAlElemento({ id, espacio: x.espacio, elemento: u.ruta }); }, "secundario") : null);
  };
  dialogo("Dos archivos con el mismo contenido", el("div", { clase: "choque" },
    await lado(x.duplicado_de.id, x.duplicado_de.ruta), await lado(x.id, x.elemento)));
}

/** «Ir al elemento»: abre su carpeta en el explorador y lo selecciona. */
/** Lo más que se carga de una carpeta para llegar a un elemento. */
const MAX_HASTA_ELEMENTO = 10000;

async function irAlElemento(x) {
  if (!x?.id) return;
  let u;
  try {
    u = await invocar("ubicar", { espacio: x.espacio, id: x.id });
  } catch (e) {
    mostrarFallo(String(e));
    return;
  }
  if (u.ruta === null || u.padre === null) {
    const cuando = x.seq > 1 ? x.seq - (["papelera", "eliminado_fuera", "eliminado_sin_copia", "ignorada"].includes(x.tipo) ? 1 : 0) : null;
    const ver = cuando && await elegirEn("Este elemento ya no existe",
      [el("p", { texto: `${x.elemento} ya no está en la carpeta compartida.` })],
      [[null, "Cerrar"], [true, "Ver como estaba", "primario"]]);
    if (ver) await verElementoEn({ id: x.id, espacio: x.espacio, ruta_a: x.elemento }, cuando);
    else if (!cuando) mostrarFallo(`${x.elemento} ya no está en la carpeta compartida.`);
    return;
  }
  if (u.ruta === "") {
    await ir(x.espacio, "", true);
    return;
  }
  await ir(x.espacio, u.padre, true);
  // En una carpeta con miles, puede no estar en lo primero que se carga.
  const porNombre = exp.orden === "nombre" && !exp.desc;
  for (let intentos = 0; intentos < 40 && exp.vista && u.puesto !== null; intentos++) {
    if (exp.filas.some((f) => f.id === x.id)) break;
    if (exp.filas.length >= Math.min(exp.vista.total, MAX_HASTA_ELEMENTO) || (porNombre && exp.filas.length > u.puesto)) break;
    if (exp.cargando) await new Promise((r) => setTimeout(r, 50));
    else await cargarPagina(exp.filas.length, 1000);
  }
  if (exp.filas.some((f) => f.id === x.id)) seleccionar(x.id);
}

async function historialDeEntrada(x) {
  let u;
  try {
    u = await invocar("ubicar", { espacio: x.espacio, id: x.id });
  } catch (e) {
    mostrarFallo(String(e));
    return;
  }
  if (u.ruta === null || u.carpeta) {
    irAlElemento(x);
    return;
  }
  exp.espacio = x.espacio;
  abrirHistorial(x.espacio, x.id);
}

// ── Ajustes de la carpeta compartida (V-07; reglas, HU-1.09) ─────────────────

const ajc = {
  espacio: null,
  pestana: "reglas",
  datos: null,        // ReglasVista
  edicion: null,      // { tipo: "anadir" | "editar" | "quitar" | "plantilla", i, patron, politica }
  previa: null,       // PreviaVista o { error }
  pidiendo: 0,
  espera: null,
  mensaje: null,      // { bien, texto }
};

async function abrirAjustesCarpeta(espacio, pestana) {
  ventana.vista = "carpeta";
  marcarLateral();
  pintarPanel();
  if (ajc.espacio !== espacio) {
    ajc.edicion = null;
    ajc.mensaje = null;
  }
  ajc.espacio = espacio;
  if (pestana) ajc.pestana = pestana;
  const e = infoEspacio(espacio);
  document.getElementById("ruta").textContent = `Ajustes de «${e ? e.nombre : ""}»`;
  pintarNavegacion();
  if (ajc.pestana === "reglas") {
    try {
      ajc.datos = await invocar("reglas", { espacio });
    } catch (err) {
      ajc.datos = null;
      ajc.mensaje = { bien: false, texto: String(err) };
    }
  } else if (ajc.pestana === "versiones") {
    await cargarVersionesCarpeta(espacio);
  }
  pintarAjustesCarpeta();
}

function pintarAjustesCarpeta() {
  if (ventana.vista !== "carpeta") return;
  const e = infoEspacio(ajc.espacio);
  // «Equipos con acceso» llega en la fase 3: no se muestra hasta entonces (D-82).
  const pestanas = [["general", "General"], ["reglas", "Reglas"], ["versiones", "Versiones y protección"]];
  const barra = el("div", { clase: "pestanas pestanas-ajustes", attrs: { role: "tablist" } },
    ...pestanas.map(([id, t]) => el("button", {
      type: "button",
      texto: t,
      attrs: { role: "tab", "aria-selected": String(ajc.pestana === id) },
      on: { click: () => abrirAjustesCarpeta(ajc.espacio, id) },
    })));
  const c = el("section", { clase: "ajustes-contenido" });
  if (!e) {
    c.append(el("p", { clase: "mensaje-error", texto: "Esa carpeta compartida ya no está." }));
  } else if (ajc.pestana === "general") {
    const o = e.ocupacion;
    // D-82: la pestaña ya dice dónde estás; el contenido empieza por sus datos.
    c.append(
      linea("Nombre", e.nombre),
      linea("Ubicación", e.ruta),
      linea("Dentro", `${cuantos(e.archivos, "archivo", "archivos")} y ${cuantos(e.carpetas, "carpeta", "carpetas")}`),
      el("h2", { texto: "Espacio ocupado" }),
      linea("Archivos", tamano(o.archivos)),
      linea("Gestión", tamano(o.gestion)));
    if (e.antivirus && e.antivirus.estado !== "no_aplica") {
      c.append(el("h2", { texto: "Antivirus de Windows (al crearla)" }), ...lineaAntivirus(e.antivirus));
    }
    pintarCoherencia(c, e);
    // V-07-E06 (HU-1.11, A-19).
    c.append(el("h2", { texto: "Dejar de compartir" }),
      el("p", { clase: "tenue", texto: "Atmosphere deja de gestionar esta carpeta. Tus archivos no se tocan y el historial se conserva: si vuelves a añadirla, podrás seguir donde lo dejaste." }),
      el("div", { clase: "acciones-panel" },
        boton("Quitar carpeta compartida…", () => quitarCarpetaCompartida(e.id), "secundario"),
        boton("Eliminar el historial", null, "secundario", { disabled: true, title: "Llegará en una fase posterior (fase 5)" })),
      el("p", { clase: "tenue", texto: "Eliminar el historial para recuperar espacio todavía no está disponible: llegará en la fase 5." }));
  } else if (ajc.pestana === "versiones") {
    pintarVersionesCarpeta(c);
  } else {
    pintarReglas(c);
  }
  document.getElementById("central").replaceChildren(el("div", { clase: "ajustes-carpeta" },
    cabeceraVista(`Ajustes de «${e ? e.nombre : ""}»`, e ? e.ruta : null), barra, c));
}

// ── Comprobar carpeta (V-07 › General; set L, HU-1.42) ───────────────────────

const FASES_COHERENCIA = {
  esperando: "Esperando a que estén guardados los últimos cambios del disco…",
  disco: "Comparando la lista con lo que hay en el disco (leyendo cada archivo)…",
  historial: "Reconstruyendo cada versión del historial…",
  lista: "Revisando la lista por dentro…",
  repasando: "Volviendo a mirar lo que no coincidía…",
};

/** Una línea con el resultado de la última comprobación (también en V-13). */
function resultadoCoherencia(u) {
  if (!u) return el("span", { clase: "tenue", texto: "Sin comprobar todavía" });
  if (u.cancelada) return el("span", { clase: "tenue", texto: "Cancelada antes de terminar" });
  if (u.correcta) {
    return el("span", {}, el("span", { clase: "marca-bien", texto: "✓ " }),
      el("span", { texto: `Correcto: ${cuantos(u.archivos, "archivo", "archivos")} y ${cuantos(u.versiones, "versión", "versiones")} del historial` }));
  }
  const partes = [];
  if (u.total_diferencias) partes.push(cuantos(u.total_diferencias, "diferencia con el disco", "diferencias con el disco"));
  if (u.versiones_afectadas) partes.push(`${cuantos(u.versiones_afectadas, "versión dañada", "versiones dañadas")}`);
  if (u.lista.length) partes.push(cuantos(u.lista.length, "problema en la lista", "problemas en la lista"));
  return el("span", {}, el("span", { clase: "marca-aviso", texto: "(!) " }), el("span", { texto: partes.join(" · ") }));
}

function pintarCoherencia(c, e) {
  const co = e.coherencia || {};
  const u = co.ultima;
  c.append(el("h2", { texto: "Comprobar la carpeta" }),
    el("p", { clase: "tenue", texto: "Compara la lista de Atmosphere con lo que hay de verdad en el disco (leyendo cada archivo) y reconstruye cada versión del historial. Con carpetas grandes tarda unos minutos; puedes seguir usando la app." }));
  if (co.en_curso) {
    const pc = co.total ? Math.min(100, Math.floor((100 * co.leidos) / co.total)) : 0;
    c.append(el("p", { texto: FASES_COHERENCIA[co.fase] || "Comprobando…", attrs: { "aria-live": "polite" } }),
      el("div", { clase: "barra", attrs: { role: "progressbar", "aria-label": "Avance de la comprobación", "aria-valuenow": String(pc), "aria-valuemin": "0", "aria-valuemax": "100" } },
        el("div", { clase: `barra-relleno p${Math.round(pc / 5) * 5}` })),
      el("p", { clase: "tenue", texto: co.total ? `${pc} % · ${tamano(co.leidos)} de ${tamano(co.total)}` : "" }),
      el("div", { clase: "acciones-panel" }, boton("Cancelar", async () => {
        try { await invocar("cancelar_coherencia", { espacio: e.id }); } catch (err) { mostrarFallo(String(err)); }
        actualizarEspacios();
      }, "secundario")));
    return;
  }
  c.append(linea("Última comprobación", u ? `${fecha(u.comprobada_ms)} · ${duracion(Math.max(1, Math.round(u.ms / 1000)))}` : "Nunca"),
    linea("Resultado", resultadoCoherencia(u)));
  if (co.error) c.append(el("p", { clase: "mensaje-error", texto: co.error }));
  const mensaje = el("p", { attrs: { "aria-live": "polite" } });
  const comprobar = boton("Comprobar carpeta", async () => {
    comprobar.disabled = true;
    try {
      await invocar("comprobar_coherencia", { espacio: e.id });
      await actualizarEspacios();
    } catch (err) {
      mensaje.className = "mensaje-error";
      mensaje.textContent = String(err);
      comprobar.disabled = false;
    }
  }, u && !u.correcta ? "secundario" : "");
  const acciones = el("div", { clase: "acciones-panel" }, comprobar);
  if (u && u.diferencias.length) {
    acciones.prepend(boton("Arreglar", async () => {
      try {
        const n = await invocar("arreglar_coherencia", { espacio: e.id });
        mensaje.className = "tenue";
        mensaje.textContent = `Mirando de nuevo ${cuantos(n, "ruta", "rutas")}: lo que hay en el disco manda. Después se vuelve a comprobar.`;
        await actualizarEspacios();
      } catch (err) {
        mensaje.className = "mensaje-error";
        mensaje.textContent = String(err);
      }
    }));
  }
  c.append(acciones, mensaje);
  if (!u || u.correcta) {
    if (u && u.sin_leer.length) c.append(el("p", { clase: "tenue", texto: `${cuantos(u.sin_leer.length, "archivo no se ha podido leer", "archivos no se han podido leer")} porque otro programa lo estaba usando: ${u.sin_leer.slice(0, 3).map((x) => x[0]).join(", ")}${u.sin_leer.length > 3 ? "…" : ""}` }));
    return;
  }
  const MAX = 50;
  if (u.diferencias.length) {
    c.append(el("h3", { texto: "La lista y el disco no coinciden" }),
      el("p", { clase: "tenue", texto: "«Arreglar» lo trata como cambios hechos fuera de Atmosphere: lo que hay en el disco manda (lo que falta va a la papelera, lo nuevo entra, lo cambiado guarda una versión)." }));
    const t = el("div", { clase: "tabla-simple coherencia", attrs: { role: "table", "aria-label": "Diferencias entre la lista y el disco" } },
      el("div", { clase: "ts-fila cabecera", attrs: { role: "row" } },
        el("span", { texto: "Ruta", attrs: { role: "columnheader" } }),
        el("span", { texto: "Qué no coincide", attrs: { role: "columnheader" } })));
    for (const d of u.diferencias.slice(0, MAX)) {
      t.append(el("div", { clase: "ts-fila", attrs: { role: "row" } },
        el("span", { clase: "ruta-larga", texto: d.ruta, title: d.ruta, attrs: { role: "cell" } }),
        el("span", { texto: d.texto, attrs: { role: "cell" } })));
    }
    c.append(t);
    if (u.total_diferencias > MAX) c.append(el("p", { clase: "tenue", texto: `Y ${cuantos(u.total_diferencias - MAX, "más", "más")}.` }));
  }
  if (u.danadas.length) {
    c.append(el("h3", { texto: "Versiones dañadas" }),
      el("p", { texto: `Afecta a ${cuantos(u.versiones_afectadas, "versión", "versiones")} de ${cuantos(u.archivos_afectados, "archivo", "archivos")}. Los archivos actuales no están afectados; esas versiones no se pueden abrir ni restaurar. Si tienes copia de seguridad de la carpeta .atmosphere de su disco, recupera de ella.` }));
    const t = el("div", { clase: "tabla-simple coherencia", attrs: { role: "table", "aria-label": "Versiones dañadas" } },
      el("div", { clase: "ts-fila cabecera", attrs: { role: "row" } },
        el("span", { texto: "Archivo", attrs: { role: "columnheader" } }),
        el("span", { texto: "Versión y motivo", attrs: { role: "columnheader" } })));
    for (const d of u.danadas.slice(0, MAX)) {
      t.append(el("div", { clase: "ts-fila", attrs: { role: "row" } },
        el("span", { attrs: { role: "cell" } }, boton(d.ruta, () => abrirHistorial(e.id, d.id), "boton-texto ruta-larga")),
        el("span", { texto: `v${d.numero} · ${d.motivo}`, attrs: { role: "cell" } })));
    }
    c.append(t);
    if (u.versiones_afectadas > MAX) c.append(el("p", { clase: "tenue", texto: `Y ${cuantos(u.versiones_afectadas - MAX, "más", "más")}.` }));
  }
  if (u.lista.length) {
    c.append(el("h3", { texto: "Problemas en la lista" }));
    const ul = el("ul");
    for (const x of u.lista) ul.append(el("li", { texto: x }));
    c.append(ul);
  }
}

// ── Versiones y protección (V-07-E11, E12; set H: HU-1.19, HU-1.20) ──────────

async function cargarVersionesCarpeta(espacio) {
  try {
    const [a, g, p] = await Promise.all([
      invocar("ajustes_carpeta", { espacio }),
      invocar("grandes", { espacio }),
      invocar("protegidos", { espacio }),
    ]);
    ajc.protegidos = p;
    ajc.versiones = a;
    ajc.grandes = g;
    if (ajc.umbralEditado === undefined || ajc.umbralEditado === null) ajc.umbralEditado = String(a.umbral_mb);
  } catch (err) {
    ajc.versiones = null;
    ajc.mensaje = { bien: false, texto: String(err) };
  }
}

async function cambiarAjustesCarpeta(cambios, bien) {
  try {
    const antes = ajc.versiones;
    ajc.versiones = await invocar("cambiar_ajustes_carpeta", {
      espacio: ajc.espacio, ahorrarEspacio: null, umbralMb: null, avisarGrandes: null, ...cambios,
    });
    ajc.grandes = await invocar("grandes", { espacio: ajc.espacio });
    ajc.umbralEditado = String(ajc.versiones.umbral_mb);
    let texto = bien;
    if (antes && ajc.versiones.umbral_mb < antes.umbral_mb && ajc.versiones.por_encima > antes.por_encima) {
      texto += ` Ahora ${cuantos(ajc.versiones.por_encima, "archivo pasa", "archivos pasan")} del umbral y no ${ajc.versiones.por_encima === 1 ? "tendrá" : "tendrán"} copia previa en sus próximas versiones.`;
    }
    ajc.mensaje = { bien: true, texto };
  } catch (err) {
    ajc.mensaje = { bien: false, texto: String(err) };
  }
  pintarAjustesCarpeta();
  actualizarEspacios();
}

function pintarVersionesCarpeta(c) {
  const a = ajc.versiones;
  if (ajc.mensaje) c.append(el("p", { clase: ajc.mensaje.bien ? "mensaje-bien" : "mensaje-error", texto: ajc.mensaje.texto }));
  if (!a) return;
  // E12: «Ahorrar espacio» (D-80).
  const ahorro = el("input", {
    attrs: { type: "checkbox", id: "ahorrar-espacio" },
    on: { change: (ev) => cambiarAjustesCarpeta({ ahorrarEspacio: ev.target.checked },
      ev.target.checked ? "«Ahorrar espacio» encendido." : "«Ahorrar espacio» apagado.") },
  });
  ahorro.checked = a.ahorrar_espacio;
  c.append(
    el("h3", { texto: "Guardados de otros programas" }),
    el("label", { clase: "casilla" }, ahorro, ` Ahorrar espacio: una versión cada ${a.ventana_min} minutos como máximo`),
    el("p", { clase: "tenue", texto: a.ahorrar_espacio
      ? `Si un programa cambia un archivo fuera de Atmosphere, se espera ${a.ventana_min} minutos desde el primer cambio y se guarda lo último: como mucho una versión cada ${a.ventana_min} minutos. Lo que cambias desde Atmosphere siempre crea versión. No se aplica a lo que tiene la regla «Nunca agrupar».`
      : `Apagado: cada guardado crea versión, salvo que un programa guarde el mismo archivo más de ${a.rafaga} veces en un minuto; entonces se guarda una por minuto, la última. En «Reglas» se cambia por archivo o carpeta.` }));
  // E11: umbral de archivo grande.
  const umbral = el("input", {
    clase: "numero",
    attrs: { type: "number", min: "1", max: "102400", step: "1", id: "umbral-grande", "aria-label": "Umbral de archivo grande en MB" },
    on: { input: (ev) => { ajc.umbralEditado = ev.target.value; } },
  });
  umbral.value = ajc.umbralEditado ?? String(a.umbral_mb);
  const guardar = boton("Guardar", () => {
    const mb = Number(ajc.umbralEditado);
    if (!Number.isInteger(mb) || mb < 1 || mb > 102400) {
      ajc.mensaje = { bien: false, texto: "Escribe un número entero de MB entre 1 y 102 400." };
      pintarAjustesCarpeta();
      return;
    }
    cambiarAjustesCarpeta({ umbralMb: mb }, `Umbral de archivo grande: ${mb} MB.`);
  }, "secundario");
  const avisar = el("input", {
    attrs: { type: "checkbox", id: "avisar-grandes" },
    on: { change: (ev) => cambiarAjustesCarpeta({ avisarGrandes: ev.target.checked },
      ev.target.checked ? "Se avisará de los archivos grandes." : "No se avisará de los archivos grandes.") },
  });
  avisar.checked = a.avisar_grandes;
  c.append(
    el("h3", { texto: "Archivos grandes" }),
    el("div", { clase: "fila-umbral" }, el("label", { attrs: { for: "umbral-grande" }, texto: "Umbral de archivo grande:" }), umbral, " MB ", guardar),
    el("p", { clase: "tenue", texto: `Por encima de este tamaño, Atmosphere no guarda copia previa: los cambios hechos fuera de Atmosphere no se pueden deshacer. Vale para las versiones que se guarden a partir de ahora. Ahora hay ${cuantos(a.por_encima, "archivo", "archivos")} por encima.` }),
    el("label", { clase: "casilla" }, avisar, " Avisar cuando aparezca uno"));
  if (ajc.grandes?.length) {
    c.append(el("ul", { clase: "lista-grandes" }, ...ajc.grandes.slice(0, 200).map((g) =>
      el("li", { texto: `${g.ruta} · ${g.tipo} · ${tamano(g.tamano)}` }))));
  }
  pintarProtegidos(c);
}

// ── A-02: archivo grande sin copia previa (set H, HU-1.20) ───────────────────

const a02 = { mostrando: false, vistos: new Set() };

/** Texto de A-02 según los tipos (D-58: un documento conserva la versión anterior si el
 *  programa guarda con un archivo nuevo, como Word; un texto grande, nunca). */
function explicacionGrande(tipos, varios) {
  const lo = varios ? "los" : "lo";
  const base = `Atmosphere guarda sus versiones cuando ${lo} cambias desde Atmosphere o desde otro equipo, pero no guarda una copia previa: `;
  const texto = tipos.has("Texto");
  const doc = tipos.has("Documento");
  if (texto && !doc) return `${base}si ${lo} cambias directamente en el Explorador o con otro programa, la versión anterior no se podrá recuperar.`;
  if (doc && !texto) return `${base}si un programa ${lo} guarda escribiendo encima del archivo (como hacen algunos editores y lectores de PDF), la versión anterior no se podrá recuperar. Los programas que guardan con un archivo nuevo, como Word, sí la dejan.`;
  return `${base}si los cambias fuera de Atmosphere, la versión anterior no se podrá recuperar. De los documentos, sí, si el programa guarda con un archivo nuevo, como Word.`;
}

/** Muestra A-02 una vez por archivo, cuando la carpeta tiene archivos grandes sin avisar. */
function avisarGrandes() {
  if (a02.mostrando || !document.getElementById("dialogo").hidden) return;
  const e = exp.espacios.find((x) => (x.grandes || []).some((g) => !a02.vistos.has(`${x.id}/${g.id}`)));
  if (!e) return;
  const grandes = e.grandes;
  for (const g of grandes) a02.vistos.add(`${e.id}/${g.id}`);
  a02.mostrando = true;
  const umbral = infoUmbral(e);
  const no = el("input", { attrs: { type: "checkbox", id: "a02-no-volver" } });
  const contenido = [];
  if (grandes.length === 1) {
    const g = grandes[0];
    contenido.push(el("p", {}, el("strong", { texto: `${g.ruta} (${tamano(g.tamano)}) pasa de ${umbral}.` })),
      el("p", { texto: explicacionGrande(new Set([g.tipo]), false) }));
  } else {
    contenido.push(el("p", {}, el("strong", { texto: `${grandes.length} archivos de «${e.nombre}» pasan de ${umbral} y no tienen copia previa.` })),
      el("ul", { clase: "lista-grandes" }, ...grandes.slice(0, 5).map((g) => el("li", { texto: `${g.ruta} · ${tamano(g.tamano)}` })),
        ...(grandes.length > 5 ? [el("li", { clase: "tenue", texto: `y ${grandes.length - 5} más` })] : [])),
      el("p", { texto: explicacionGrande(new Set(grandes.map((g) => g.tipo)), true) }));
  }
  let hecho = false;
  const fin = async (ver) => {
    if (hecho) return;
    hecho = true;
    alCerrarDialogo = null;
    cerrarDialogo();
    try {
      await invocar("grandes_vistos", { espacio: e.id, ids: grandes.map((g) => g.id), noVolver: no.checked });
    } catch (err) {
      mostrarFallo(String(err));
    }
    a02.mostrando = false;
    if (ver) abrirAjustesCarpeta(e.id, "versiones");
  };
  const entendido = boton("Entendido", () => fin(false), "primario");
  dialogo("Archivo grande sin copia previa",
    ...contenido,
    el("label", { clase: "casilla" }, no, " No volver a avisar en esta carpeta"),
    el("div", { clase: "asistente-botones" }, boton("Ver los archivos grandes", () => fin(true), "secundario"), entendido));
  document.getElementById("dialogo-cerrar").hidden = true;
  alCerrarDialogo = () => fin(false);
  entendido.focus();
}

/** El umbral en palabras («50 MB»); la vista de ajustes lo tiene si se abrió. */
function infoUmbral(e) {
  if (ajc.espacio === e.id && ajc.versiones) return `${ajc.versiones.umbral_mb} MB`;
  return e.umbral_grande_mb ? `${e.umbral_grande_mb} MB` : "el umbral";
}

/** Cómo se recogió lo cambiado con la app cerrada (HU-1.21). */
function textoArranque(a) {
  const lectura = a.ms_lectura === null || a.ms_lectura === undefined ? "la lectura completa sigue en curso"
    : `la lectura completa tardó ${(a.ms_lectura / 1000).toLocaleString("es-ES", { maximumFractionDigits: 1 })} s`
      + (a.solo_lectura && a.solo_lectura.length ? ` y encontró ${cuantos(a.solo_lectura.length, "cambio más", "cambios más")}` : a.via === "diario" ? " y no encontró nada más" : "");
  // HU-1.43: los temporales que dejó la app al cerrarse de golpe.
  const limpieza = a.temporales_borrados && a.temporales_borrados.length
    ? ` Se ${a.temporales_borrados.length === 1 ? "ha borrado 1 temporal" : `han borrado ${a.temporales_borrados.length} temporales`} que la app dejó al cerrarse de golpe.` : "";
  if (a.via === "diario") {
    return `Al abrir: ${cuantos(a.por_diario.length, "cambio hecho", "cambios hechos")} con la app cerrada, recogidos con el diario USN en ${a.ms_diario} ms; ${lectura}.${limpieza}`;
  }
  return `Al abrir: ${a.texto}; ${lectura}.${limpieza}`;
}

/** Las reglas que quedarían con la edición en curso, como `[patrón, política]`. */
/** Las reglas como quedarían: `[patrón, política, ráfagas]` (ráfagas: null = lo de la
 *  carpeta, 0 = nunca agrupar, n = más de n guardados por minuto; D-80). */
function reglasPropuestas() {
  const actuales = ajc.datos.reglas.map((r) => [r.patron, r.politica, r.rafaga ?? null]);
  const ed = ajc.edicion;
  if (!ed) return actuales;
  const editada = () => [ed.patron.trim(), ed.politica, ed.rafaga ?? null];
  if (ed.tipo === "anadir") return [...actuales, editada()];
  if (ed.tipo === "editar") return actuales.map((r, i) => (i === ed.i ? editada() : r));
  if (ed.tipo === "quitar") return actuales.filter((_, i) => i !== ed.i);
  // Plantilla: las que falten, al final.
  const tiene = (p) => actuales.some(([x]) => x.toLowerCase() === p.toLowerCase());
  return [...actuales, ...ajc.datos.plantilla.filter(([p]) => !tiene(p)).map(([p, pol]) => [p, pol, null])];
}

/** Las ráfagas de una regla en palabras (D-80). */
function textoRafaga(n) {
  if (n === null || n === undefined) return "Lo de la carpeta";
  if (n === 0) return "Nunca agrupar";
  return `Más de ${n} por minuto`;
}

const OPCIONES_RAFAGA = [
  ["", "Lo de la carpeta (más de 5 guardados por minuto)"],
  ["0", "Nunca agrupar: cada guardado, una versión"],
  ...[2, 3, 10, 20, 30, 60].map((n) => [String(n), `Más de ${n} guardados por minuto`]),
];

function editarRegla(ed) {
  ajc.edicion = ed;
  ajc.previa = null;
  ajc.mensaje = null;
  pintarAjustesCarpeta();
  pedirPrevia();
}

/** V-07-E08: la vista previa, un poco después de dejar de escribir. */
function pedirPrevia() {
  clearTimeout(ajc.espera);
  ajc.espera = setTimeout(async () => {
    if (!ajc.edicion) return;
    const n = ++ajc.pidiendo;
    let r;
    try {
      r = await invocar("vista_previa_reglas", { espacio: ajc.espacio, reglas: reglasPropuestas() });
    } catch (err) {
      r = { error: String(err) };
    }
    if (n !== ajc.pidiendo || !ajc.edicion) return;
    ajc.previa = r;
    pintarPrevia();
  }, 250);
}

function textoPrevia(p) {
  const partes = [];
  if (p.salen) partes.push(`dejarían de compartirse ${cuantos(p.salen, "elemento", "elementos")}`);
  if (p.vuelven) partes.push(`volverían ${cuantos(p.vuelven, "elemento", "elementos")}`);
  if (p.cambian_historial) partes.push(`${cuantos(p.cambian_historial, "archivo cambia", "archivos cambian")} de historial`);
  return partes.length ? `Afectaría a ${(p.salen + p.vuelven + p.cambian_historial).toLocaleString("es-ES")}: ${partes.join(", ")}.` : "No afectaría a nada de lo que hay ahora.";
}

function pintarPrevia() {
  const caja = document.getElementById("previa-regla");
  const guardar = document.getElementById("guardar-regla");
  if (!caja) return;
  const p = ajc.previa;
  if (!p) {
    caja.replaceChildren(el("p", { clase: "tenue", texto: "Calculando…" }));
    if (guardar) guardar.disabled = true;
    return;
  }
  if (p.error) {
    caja.replaceChildren(el("p", { clase: "mensaje-error", texto: p.error }));
    if (guardar) guardar.disabled = true;
    return;
  }
  caja.replaceChildren(el("p", { texto: textoPrevia(p) }), ...p.ejemplos.map((x) => el("div", { clase: "tenue ejemplo-regla", texto: x })));
  if (guardar) guardar.disabled = Boolean(ajc.datos.bloqueadas);
}

async function guardarReglas(b) {
  b.disabled = true;
  b.classList.add("cargando");
  try {
    const r = await invocar("cambiar_reglas", { espacio: ajc.espacio, reglas: reglasPropuestas() });
    const partes = [];
    if (r.afectados) partes.push(`${cuantos(r.afectados, "elemento afectado", "elementos afectados")}`);
    if (r.salen) partes.push(`${cuantos(r.salen, "deja", "dejan")} de compartirse con lo que contenga${r.salen === 1 ? "" : "n"} (el historial se conserva)`);
    if (r.vuelven) partes.push(`${cuantos(r.vuelven, "vuelve", "vuelven")} a la lista`);
    if (r.por_leer) partes.push(`se ${r.por_leer === 1 ? "lee 1 carpeta" : `leen ${r.por_leer} carpetas`} que no estaba${r.por_leer === 1 ? "" : "n"} en la lista`);
    ajc.mensaje = { bien: true, texto: `Reglas guardadas${partes.length ? `: ${partes.join("; ")}` : ""}.` };
    ajc.edicion = null;
    await actualizarEspacios();
    await abrirAjustesCarpeta(ajc.espacio, "reglas");
  } catch (err) {
    ajc.mensaje = { bien: false, texto: String(err) };
    b.disabled = false;
    b.classList.remove("cargando");
    pintarAjustesCarpeta();
  }
}

function pintarReglas(c) {
  const d = ajc.datos;
  c.append(
    el("p", { clase: "tenue", texto: "Qué hacer con cada archivo. Por defecto, se guardan sus versiones. Manda la primera regla que encaja con el elemento o con una carpeta que lo contiene." }));
  if (ajc.mensaje) c.append(el("p", { clase: ajc.mensaje.bien ? "mensaje-bien" : "mensaje-error", texto: ajc.mensaje.texto, attrs: { "aria-live": "polite" } }));
  if (!d) return;
  if (d.bloqueadas) c.append(el("p", { clase: "marca-aviso", texto: d.bloqueadas }));
  const ed = ajc.edicion;
  const ocupado = Boolean(ed) || Boolean(d.bloqueadas);
  if (!d.reglas.length) {
    c.append(el("p", { clase: "tenue", texto: "No hay reglas: se guardan las versiones de todo." }));
  } else {
    const tabla = el("div", { clase: "tabla-reglas", attrs: { role: "table", "aria-label": "Reglas" } },
      el("div", { clase: "fila-regla cabecera", attrs: { role: "row" } },
        el("span", { texto: "Patrón" }), el("span", { texto: "Qué hacer" }),
        el("span", { texto: "Ráfagas", title: "Si se guarda muchas veces seguidas, una versión por minuto" }),
        el("span", { texto: "Afecta a" }), el("span")));
    d.reglas.forEach((r, i) => {
      tabla.append(el("div", { clase: `fila-regla ${ed && ed.i === i ? "editando" : ""}`, attrs: { role: "row" } },
        el("span", { clase: "patron", texto: r.patron, title: r.origen === "plantilla" ? "De la plantilla de código" : "" }),
        el("span", { texto: r.texto }),
        el("span", { clase: r.rafaga === null || r.rafaga === undefined ? "tenue" : "", texto: r.politica === "versionar" ? textoRafaga(r.rafaga) : "—" }),
        el("span", { clase: "tenue", texto: cuantos(r.afecta, "elemento", "elementos") }),
        el("span", { clase: "acciones-regla" },
          boton("Editar", () => editarRegla({ tipo: "editar", i, patron: r.patron, politica: r.politica, rafaga: r.rafaga ?? null }), "boton-texto", { disabled: ocupado }),
          boton("Quitar", () => editarRegla({ tipo: "quitar", i }), "boton-texto", { disabled: ocupado }))));
    });
    c.append(tabla);
  }
  if (ed) {
    const caja = el("div", { clase: "edicion-regla" });
    if (ed.tipo === "anadir" || ed.tipo === "editar") {
      const entrada = el("input", { type: "text", attrs: { id: "patron-regla", autocomplete: "off", placeholder: "carpeta/, *.log, docs/borradores/" } });
      entrada.value = ed.patron;
      entrada.addEventListener("input", () => { ed.patron = entrada.value; ajc.previa = null; pintarPrevia(); pedirPrevia(); });
      const sel = el("select", { attrs: { id: "politica-regla" } },
        ...Object.entries(TEXTO_POLITICA).map(([v, t]) => {
          const o = el("option", { texto: t, attrs: { value: v } });
          if (v === ed.politica) o.selected = true;
          return o;
        }));
      const raf = el("select", { attrs: { id: "rafaga-regla" } },
        ...OPCIONES_RAFAGA.map(([v, t]) => {
          const o = el("option", { texto: t, attrs: { value: v } });
          if (v === (ed.rafaga === null || ed.rafaga === undefined ? "" : String(ed.rafaga))) o.selected = true;
          return o;
        }));
      raf.disabled = ed.politica !== "versionar";
      raf.addEventListener("change", () => { ed.rafaga = raf.value === "" ? null : Number(raf.value); ajc.previa = null; pintarPrevia(); pedirPrevia(); });
      sel.addEventListener("change", () => {
        ed.politica = sel.value;
        raf.disabled = ed.politica !== "versionar";
        ajc.previa = null; pintarPrevia(); pedirPrevia();
      });
      caja.append(
        el("h3", { texto: ed.tipo === "anadir" ? "Añadir regla" : "Editar regla" }),
        el("div", { clase: "campos-regla" },
          el("label", { attrs: { for: "patron-regla" }, texto: "Patrón" }), entrada,
          el("label", { attrs: { for: "politica-regla" }, texto: "Qué hacer" }), sel,
          el("label", { attrs: { for: "rafaga-regla" }, texto: "Ráfagas" }), raf),
        el("p", { clase: "tenue", texto: "Ráfagas: si un archivo se guarda muchas veces en un minuto desde otro programa, mientras dure se guarda una versión por minuto, la última. El archivo del disco tiene siempre lo último." }),
        el("p", { clase: "tenue", texto: "Ejemplos: «node_modules/» (una carpeta con ese nombre, esté donde esté), «*.log», «/borradores/» (solo en la raíz). Sin distinguir mayúsculas." }));
    } else if (ed.tipo === "quitar") {
      caja.append(el("h3", { texto: `Quitar la regla «${d.reglas[ed.i].patron}»` }));
    } else {
      const tiene = (p) => d.reglas.some((r) => r.patron.toLowerCase() === p.toLowerCase());
      const faltan = d.plantilla.filter(([p]) => !tiene(p));
      caja.append(el("h3", { texto: "Aplicar plantilla de código" }),
        faltan.length
          ? el("p", { texto: `Se añadirán: ${faltan.map(([p, pol]) => `${p} (${TEXTO_POLITICA[pol]})`).join(", ")}.` })
          : el("p", { clase: "tenue", texto: "La carpeta ya tiene todas las reglas de la plantilla." }));
    }
    const guardar = boton("Guardar", (ev) => guardarReglas(ev.currentTarget), "primario", { disabled: true });
    guardar.id = "guardar-regla";
    caja.append(el("div", { attrs: { id: "previa-regla", "aria-live": "polite" } }),
      el("div", { clase: "botones-regla" },
        boton("Cancelar", () => { ajc.edicion = null; pintarAjustesCarpeta(); }),
        guardar));
    c.append(caja);
  } else {
    c.append(el("div", { clase: "botones-regla izquierda" },
      boton("+ Añadir regla", () => editarRegla({ tipo: "anadir", patron: "", politica: "excluir", rafaga: null }), "secundario", { disabled: ocupado }),
      boton("Aplicar plantilla de código", () => editarRegla({ tipo: "plantilla" }), "secundario", { disabled: ocupado })));
  }
  c.append(el("details", { clase: "siempre-ignorados" },
    el("summary", { texto: "Siempre ignorados (temporales y archivos del sistema)" }),
    el("p", { clase: "tenue", texto: d.siempre.join(", ") })));
  if (ed) setTimeout(() => { pintarPrevia(); document.getElementById("patron-regla")?.focus(); }, 0);
}

/** V-13 Ajustes y estado (HU-1.03). */
async function abrirAjustes(seccion) {
  if (seccion) ventana.seccion = seccion;
  ventana.vista = "ajustes";
  marcarLateral();
  document.getElementById("ruta").textContent = "Ajustes y estado";
  const central = document.getElementById("central");
  let datos;
  try {
    datos = await invocar("ajustes");
  } catch (e) {
    central.replaceChildren(el("p", { clase: "mensaje-error", texto: `No se pudieron leer los ajustes: ${e}` }));
    return;
  }
  // D-82: pestañas, como en los ajustes de la carpeta. Caché y enviados, Actualizaciones e
  // Integración no se muestran hasta que funcionen.
  const secciones = [["estado", "Estado"], ["proteccion", "Protección"], ["general", "General"], ["este_equipo", "Este equipo"]];
  if (!secciones.some(([id]) => id === ventana.seccion)) ventana.seccion = "estado";
  const barra = el("div", { clase: "pestanas pestanas-ajustes", attrs: { role: "tablist" } },
    ...secciones.map(([id, nombre]) => el("button", {
      type: "button",
      texto: nombre,
      attrs: { role: "tab", "aria-selected": String(ventana.seccion === id) },
      on: { click: () => abrirAjustes(id) },
    })));
  const contenido = el("section", { clase: "ajustes-contenido" });
  if (ventana.seccion === "este_equipo") pintarEsteEquipo(contenido, datos);
  else if (ventana.seccion === "proteccion") pintarProteccion(contenido, datos);
  else if (ventana.seccion === "general") pintarGeneral(contenido);
  else pintarEstado(contenido, datos);
  central.replaceChildren(el("div", { clase: "ajustes-carpeta" },
    cabeceraVista("Ajustes y estado", null), barra, contenido));
}

/** Lo que necesita atención (V-13-E01): discos sin cifrar y errores. */
function problemas(datos) {
  const lista = [];
  if (datos.error) lista.push(datos.error);
  for (const v of datos.volumenes) {
    if (v.cifrado === "sin_cifrar") lista.push(`El disco ${v.raiz} no está cifrado.`);
    if (v.poco_espacio) lista.push(`Queda poco espacio en el disco ${v.raiz} y el historial está en pausa.`);
  }
  for (const e of exp.espacios) {
    if (e.falta && e.falta.tipo !== "soltado") lista.push(e.falta.titulo);
    if (e.freno?.pendientes) lista.push(`${e.nombre}: el freno de seguridad ha detectado muchos cambios seguidos. Revísalo en Aprobaciones.`);
    const u = e.registro?.ultima;
    if (u && !u.correcta) lista.push(`El registro de ${e.nombre} se ha modificado fuera de Atmosphere.`);
    else if (e.registro?.error) lista.push(`${e.nombre}: ${e.registro.error}`);
    const co = e.coherencia?.ultima;
    if (co && !co.correcta && !co.cancelada) {
      if (co.versiones_afectadas) lista.push(`Parte del historial de ${e.nombre} está dañado (${cuantos(co.versiones_afectadas, "versión", "versiones")}).`);
      if (co.total_diferencias || co.lista.length) lista.push(`La lista de ${e.nombre} no coincide con el disco.`);
    }
  }
  return lista;
}

function pintarEstado(c, datos) {
  const p = problemas(datos);
  // E01 Resumen
  if (p.length === 0) {
    c.append(el("div", { clase: "resumen bien", texto: "Todo bien" }));
  } else {
    const r = el("div", { clase: "resumen atencion" },
      el("strong", { texto: p.length === 1 ? "(!) 1 cosa necesita tu atención" : `(!) ${p.length} cosas necesitan tu atención` }));
    const ul = el("ul");
    for (const x of p) ul.append(el("li", { texto: x }));
    r.append(ul);
    c.append(r);
  }
  // E02 Cifrado del disco y E03 Espacio libre, en una tabla de discos (D-82)
  c.append(el("h2", { texto: "Cifrado del disco y espacio libre" }));
  const discos = el("div", { clase: "tabla-simple discos", attrs: { role: "table", "aria-label": "Discos" } },
    el("div", { clase: "ts-fila cabecera", attrs: { role: "row" } },
      el("span", { texto: "Disco", attrs: { role: "columnheader" } }),
      el("span", { texto: "Cifrado", attrs: { role: "columnheader" } }),
      el("span", { clase: "derecha", texto: "Espacio libre", attrs: { role: "columnheader" } })));
  for (const v of datos.volumenes) {
    let cifrado;
    if (v.cifrado === "activado") {
      cifrado = [el("span", { clase: "marca-bien", texto: "✓ " }), el("span", { texto: "BitLocker activado" })];
    } else if (v.cifrado === "sin_cifrar") {
      cifrado = [el("span", { clase: "marca-aviso", texto: "(!) " }), el("span", { texto: "Sin cifrar · " }),
        boton("Cómo activarlo", ayudaCifrado, "boton-texto")];
    } else {
      cifrado = [el("span", { clase: "tenue", texto: "No se puede comprobar" })];
    }
    discos.append(el("div", { clase: "ts-fila", attrs: { role: "row" } },
      el("span", { texto: v.raiz, attrs: { role: "cell" } }),
      el("span", { attrs: { role: "cell" } }, ...cifrado),
      el("span", { clase: `derecha${v.poco_espacio ? " poco" : ""}`, attrs: { role: "cell" },
        texto: v.libre === null ? "No se puede comprobar" : `${v.poco_espacio ? "(!) " : ""}${tamano(v.libre)} libres de ${tamano(v.total)}` })));
  }
  c.append(discos);
  const pocos = datos.volumenes.filter((v) => v.poco_espacio);
  if (pocos.length) {
    c.append(el("p", { clase: "marca-aviso", texto: `Historial en pausa: en ${pocos.map((v) => v.raiz).join(" y ")} queda menos espacio libre que la reserva (${tamano(pocos[0].reserva)}). Los cambios se registran, pero sin copia de la versión anterior, hasta que liberes espacio.` }));
  } else if (datos.volumenes.some((v) => v.con_carpetas && v.reserva)) {
    c.append(el("p", { clase: "tenue", texto: "En los discos con carpetas compartidas, Atmosphere deja siempre libre una reserva (el 5 % del disco, y al menos 10 GB): por debajo, sigue registrando los cambios pero deja de guardar sus copias." }));
  }
  // E04 Espacio por carpeta compartida
  c.append(el("h2", { texto: "Espacio que ocupa cada carpeta compartida" }));
  if (!exp.espacios.length) {
    c.append(el("p", { clase: "tenue", texto: "Todavía no hay carpetas compartidas." }));
  } else {
    const t = el("div", { clase: "tabla-simple espacios", attrs: { role: "table", "aria-label": "Espacio por carpeta compartida" } },
      el("div", { clase: "ts-fila cabecera", attrs: { role: "row" } },
        el("span", { texto: "Carpeta", attrs: { role: "columnheader" } }),
        el("span", { clase: "derecha", texto: "Archivos", attrs: { role: "columnheader" } }),
        el("span", { clase: "derecha", texto: "Gestión", attrs: { role: "columnheader" } })));
    for (const e of exp.espacios) {
      const o = e.ocupacion;
      const pct = o.archivos ? ` (${(100 * o.gestion / o.archivos).toLocaleString("es-ES", { maximumFractionDigits: 1 })} %)` : "";
      t.append(el("div", { clase: "ts-fila", attrs: { role: "row" } },
        el("span", { texto: e.nombre, title: e.ruta, attrs: { role: "cell" } }),
        el("span", { clase: "derecha", texto: tamano(o.archivos), attrs: { role: "cell" } }),
        el("span", { clase: "derecha tenue", texto: `${tamano(o.gestion)}${pct}`, attrs: { role: "cell" } })));
    }
    c.append(t);
  }
  // E05 Registro (set I, HU-1.37). E06 Integridad llega en la fase 5 (D-82: no se muestra).
  c.append(el("h2", { texto: "Registro de actividad" }));
  if (!exp.espacios.length) {
    c.append(el("p", { clase: "tenue", texto: "Todavía no hay carpetas compartidas." }));
  } else {
    const t = el("div", { clase: "tabla-simple registro", attrs: { role: "table", "aria-label": "Registro de cada carpeta compartida" } },
      el("div", { clase: "ts-fila cabecera", attrs: { role: "row" } },
        el("span", { texto: "Carpeta", attrs: { role: "columnheader" } }),
        el("span", { texto: "Comprobado", attrs: { role: "columnheader" } }),
        el("span", { texto: "Resultado", attrs: { role: "columnheader" } })));
    for (const e of exp.espacios) {
      const u = e.registro?.ultima;
      const resultado = !u ? el("span", { clase: "tenue", texto: "Sin comprobar todavía" })
        : u.correcta ? el("span", {}, el("span", { clase: "marca-bien", texto: "✓ " }), el("span", { texto: `Correcto: ${cuantos(u.entradas, "entrada", "entradas")}` }))
        : el("span", {}, el("span", { clase: "marca-aviso", texto: "(!) " }), el("span", { texto: `Modificado fuera de Atmosphere${u.fecha_ms ? ` desde el ${fecha(u.fecha_ms)}` : ""}` }));
      t.append(el("div", { clase: "ts-fila", attrs: { role: "row" } },
        el("span", { texto: e.nombre, title: e.ruta, attrs: { role: "cell" } }),
        el("span", { texto: u ? fecha(u.comprobada_ms) : "—", attrs: { role: "cell" } }),
        el("span", { attrs: { role: "cell" } }, resultado)));
    }
    c.append(t);
    const mensaje = el("p", { attrs: { "aria-live": "polite" } });
    const b = boton("Comprobar ahora", async () => {
      b.disabled = true;
      mensaje.className = "tenue";
      mensaje.textContent = "Comprobando el registro de todas las carpetas…";
      try {
        await invocar("comprobar_registro", { espacio: "" });
        await actualizarEspacios();
        abrirAjustes("estado");
      } catch (err) {
        mensaje.className = "mensaje-error";
        mensaje.textContent = String(err);
        b.disabled = false;
      }
    }, "secundario");
    c.append(el("div", { clase: "acciones-panel" }, b), mensaje);
  }
  // E06 (set L, HU-1.42): la comprobación de cada carpeta (lista, disco e historial).
  c.append(el("h2", { texto: "Comprobación de las carpetas" }));
  if (!exp.espacios.length) {
    c.append(el("p", { clase: "tenue", texto: "Todavía no hay carpetas compartidas." }));
  } else {
    const t = el("div", { clase: "tabla-simple registro", attrs: { role: "table", "aria-label": "Comprobación de cada carpeta compartida" } },
      el("div", { clase: "ts-fila cabecera", attrs: { role: "row" } },
        el("span", { texto: "Carpeta", attrs: { role: "columnheader" } }),
        el("span", { texto: "Comprobada", attrs: { role: "columnheader" } }),
        el("span", { texto: "Resultado", attrs: { role: "columnheader" } })));
    for (const e of exp.espacios) {
      const co = e.coherencia || {};
      const u = co.ultima;
      t.append(el("div", { clase: "ts-fila", attrs: { role: "row" } },
        el("span", { attrs: { role: "cell" } }, boton(e.nombre, () => abrirAjustesCarpeta(e.id, "general"), "boton-texto")),
        el("span", { texto: co.en_curso ? "Comprobando…" : u ? fecha(u.comprobada_ms) : "—", attrs: { role: "cell" } }),
        el("span", { attrs: { role: "cell" } }, co.en_curso ? el("span", { clase: "tenue", texto: FASES_COHERENCIA[co.fase] || "" }) : resultadoCoherencia(u))));
    }
    c.append(t);
    const mensaje = el("p", { attrs: { "aria-live": "polite" } });
    const b = boton("Comprobar todas", async () => {
      b.disabled = true;
      try {
        await invocar("comprobar_coherencia", { espacio: "" });
        await actualizarEspacios();
        abrirAjustes("estado");
      } catch (err) {
        mensaje.className = "mensaje-error";
        mensaje.textContent = String(err);
        b.disabled = false;
      }
    }, "secundario");
    b.disabled = exp.espacios.some((e) => e.coherencia?.en_curso);
    c.append(el("div", { clase: "acciones-panel" }, b), mensaje);
  }
  c.append(el("h2", { texto: "Copias de seguridad" }));
  c.append(el("p", {
    texto: "Atmosphere no protege de que se rompa el disco. Haz copias de tus carpetas compartidas y de la carpeta .atmosphere de su disco en otro disco.",
  }));
}

/** V-13: el número del freno de seguridad (HU-1.39, D-44). */
function pintarProteccion(c, datos) {
  c.append(el("h2", { texto: "Freno de seguridad" }),
    el("p", { texto: "Avisa cuando se borran o modifican muchos archivos seguidos, por si es un virus o un descuido, y te deja recuperar lo eliminado. No impide los cambios." }));
  const n = el("input", { type: "number", clase: "numero", attrs: { id: "numero-freno", min: "0", max: "100000", step: "1" } });
  n.value = String(datos.freno);
  const estado = el("p", { attrs: { "aria-live": "polite", id: "estado-freno" } });
  const explicar = (v) => {
    estado.className = v ? "tenue" : "marca-aviso";
    estado.textContent = v
      ? `Activado: avisa con más de ${v.toLocaleString("es-ES")} archivos en 5 minutos. Si van más despacio, con más de ${(5 * v).toLocaleString("es-ES")} en un día o ${(20 * v).toLocaleString("es-ES")} en una semana.`
      : "(!) Desactivado: Atmosphere no avisará aunque se borren todos los archivos.";
  };
  explicar(datos.freno);
  const mensaje = el("p", { attrs: { role: "status" } });
  const guardar = async () => {
    const v = n.value.trim() === "" ? NaN : Number(n.value);
    if (!Number.isInteger(v) || v < 0 || v > 100000) {
      mensaje.className = "mensaje-error";
      mensaje.textContent = "Pon un número entre 0 y 100.000.";
      return;
    }
    try {
      explicar(await invocar("cambiar_numero_freno", { numero: v }));
      mensaje.className = "mensaje-bien";
      mensaje.textContent = "Guardado. Vale desde ahora en todas las carpetas.";
    } catch (e) {
      mensaje.className = "mensaje-error";
      mensaje.textContent = String(e);
    }
  };
  n.addEventListener("keydown", (ev) => { if (ev.key === "Enter") guardar(); });
  c.append(el("div", { clase: "fila-umbral" },
    el("label", { texto: "Archivos en 5 minutos:", attrs: { for: "numero-freno" } }), n, boton("Guardar", guardar)),
  estado, el("p", { clase: "tenue", texto: "Con 0 se desactiva. Los archivos nuevos no cuentan." }), mensaje);
}

/** V-13-E11: seguir en segundo plano y abrir con el equipo (HU-1.48, D-48, D-96). */
async function pintarGeneral(c) {
  c.append(el("h2", { texto: "Segundo plano" }));
  let s;
  try {
    s = await invocar("segundo_plano");
  } catch (e) {
    c.append(el("p", { clase: "mensaje-error", texto: String(e) }));
    return;
  }
  const mensaje = el("p", { attrs: { role: "status" } });
  const opcion = (id, texto, puesta, explicacion, comando, arg, apagada = false) => {
    const x = el("input", { type: "checkbox", disabled: apagada, attrs: { id, "aria-describedby": `${id}-que` } });
    x.checked = puesta;
    x.addEventListener("change", async () => {
      x.disabled = true;
      try {
        await invocar(comando, { [arg]: x.checked });
        mensaje.className = "mensaje-bien";
        mensaje.textContent = "Guardado.";
      } catch (e) {
        x.checked = !x.checked;
        mensaje.className = "mensaje-error";
        mensaje.textContent = String(e);
      }
      x.disabled = false;
      x.focus();
    });
    return el("div", { clase: "opcion-ajuste" },
      el("label", { attrs: { for: id } }, x, ` ${texto}`),
      el("p", { clase: "tenue", texto: explicacion, attrs: { id: `${id}-que` } }));
  };
  c.append(opcion("seguir-segundo-plano", "Al cerrar la ventana, seguir funcionando en segundo plano", s.seguir,
    "Así se guarda cada versión de lo que cambies. Si lo apagas, al cerrar la ventana se cierra la app, y de varios guardados seguidos solo quedará el último al volver a abrirla.",
    "poner_segundo_plano", "seguir"));
  if (s.arranque !== "no_hay") {
    const enWindows = s.arranque === "apagado_en_windows";
    c.append(opcion("abrir-con-windows", "Abrir Atmosphere al iniciar Windows", s.arranque === "activado",
      enWindows
        ? "Está apagado en Windows: Administrador de tareas › Aplicaciones de arranque. Actívalo allí."
        : "Se abre sin ventana, con su icono junto al reloj.",
      "poner_arranque", "si", enWindows));
  }
  c.append(mensaje);
  await pintarInactividad(c, s.seguir);
}

/** El cierre por inactividad (HU-1.49, D-97). De fábrica, nunca. */
async function pintarInactividad(c, seguir) {
  c.append(el("h2", { texto: "Si no hay nada que hacer" }));
  let d;
  try {
    d = await invocar("inactividad");
  } catch (e) {
    c.append(el("p", { clase: "mensaje-error", texto: String(e) }));
    return;
  }
  const mensaje = el("p", { attrs: { role: "status" } });
  const radio = (valor, puesto) => {
    const x = el("input", { type: "radio", attrs: { name: "inactividad", value: valor } });
    x.checked = puesto;
    x.disabled = d.avisos === "no_hay" && valor === "si";
    return x;
  };
  const nunca = radio("no", !d.activo);
  const cerrar = radio("si", d.activo);
  const campo = (valor, que) => {
    const x = el("input", { type: "number", clase: "minutos", attrs: { min: "1", max: String(d.maximo), "aria-label": que } });
    x.value = valor;
    x.disabled = !d.activo;
    return x;
  };
  const avisar = campo(d.avisar, "Minutos hasta avisar");
  const fin = campo(d.cerrar, "Minutos hasta cerrarse");
  const guardar = async () => {
    avisar.disabled = fin.disabled = !cerrar.checked;
    try {
      const v = await invocar("poner_inactividad", {
        activo: cerrar.checked,
        avisar: Math.trunc(Number(avisar.value)) || 0,
        cerrar: Math.trunc(Number(fin.value)) || 0,
      });
      Object.assign(d, v);
      mensaje.className = "mensaje-bien";
      mensaje.textContent = "Guardado.";
    } catch (e) {
      mensaje.className = "mensaje-error";
      mensaje.textContent = `No se ha guardado. ${e}`;
    }
  };
  // «Nunca» tiene que poder elegirse aunque los minutos escritos no valgan.
  nunca.addEventListener("change", () => {
    avisar.value = d.avisar;
    fin.value = d.cerrar;
    guardar();
  });
  for (const x of [cerrar, avisar, fin]) x.addEventListener("change", guardar);
  let nota = "Cerrada no guarda cada versión: al abrirla recoge cómo haya quedado cada archivo. Cuenta el tiempo con la ventana cerrada, sin tareas y sin cambios en tus carpetas.";
  if (!seguir) nota = "Ahora no hace falta: la app ya se cierra al cerrar la ventana.";
  c.append(el("div", { clase: "opcion-ajuste", attrs: { role: "radiogroup", "aria-label": "Si no hay nada que hacer" } },
    el("label", {}, nunca, " No cerrar Atmosphere nunca"),
    el("div", { clase: "opcion-minutos" },
      el("label", {}, cerrar, " Cerrarla sola: avisar a los"),
      avisar, el("span", { texto: "minutos y cerrar a los" }), fin, el("span", { texto: "minutos" })),
    el("p", { clase: "tenue", texto: nota })));
  if (d.avisos === "no_hay") {
    c.append(el("p", { clase: "tenue", texto: "En este sistema Atmosphere todavía no puede avisar, así que no se cierra sola." }));
  } else if (d.avisos === "apagados") {
    c.append(el("p", { clase: "aviso-linea", texto: "(!) Las notificaciones de Atmosphere están apagadas en Windows. Mientras no pueda avisarte, no se cerrará. Se cambia en Configuración › Sistema › Notificaciones." }));
  }
  c.append(mensaje);
}

/** «Atmosphere se cerró sola a las 14:05», una vez, al volver a abrir la ventana. */
async function decirCierrePorInactividad() {
  let ms;
  try {
    ms = await invocar("cierre_por_inactividad");
  } catch {
    return; // Solo es un aviso.
  }
  if (!ms) return;
  const f = new Date(ms);
  const hora = f.toLocaleTimeString("es-ES", { hour: "2-digit", minute: "2-digit" });
  const hoy = f.toDateString() === new Date().toDateString();
  const dia = hoy ? "" : ` del ${f.toLocaleDateString("es-ES", { day: "numeric", month: "long" })}`;
  avisar(`Atmosphere se cerró sola a las ${hora}${dia} por inactividad. De lo que cambiaste mientras tanto se recoge solo cómo ha quedado.`, {
    clave: "cierre-inactividad",
    ms: 15000,
    acciones: [["Cambiarlo", () => abrirAjustes("general")]],
  });
}

// ── Ayuda (HU-1.52, D-97) ───────────────────────────────────────────────────
// Solo lo que ya hace la app (D-82). La tabla de «Qué se puede perder» es la de
// GUIA-CONCEPTOS.md, apartado 7: una prueba comprueba que dicen lo mismo.

const SE_PUEDE_PERDER = [
  ["Cambias un texto o un documento de menos de 50 MB, desde cualquier programa", "No", "Lo anterior queda en el historial (de los documentos, las 10 últimas versiones)."],
  ["Lo cambias varias veces con Atmosphere cerrada", "Sí", "Las versiones intermedias. Al abrirla se guarda cómo ha quedado."],
  ["Cambias o eliminas desde otro programa un archivo de más de 50 MB", "Sí", "Lo que había antes. Queda anotado en la actividad."],
  ["Cambias una foto o un vídeo desde otro programa", "Sí", "Lo que había antes. Queda anotado en la actividad."],
  ["Sustituyes una foto o un vídeo desde Atmosphere", "No", "Lo anterior va a la papelera."],
  ["Eliminas algo desde Atmosphere", "No", "Va a la papelera."],
  ["Eliminas un texto o un documento en el Explorador", "No", "Va también a la papelera de Atmosphere."],
  ["Eliminas una foto o un vídeo en el Explorador", "Sí", "Atmosphere no puede recuperarlo. Búscalo en la papelera de Windows."],
  ["Se estropea el disco donde está la carpeta", "Sí", "Los archivos y todo su historial. Solo lo evita una copia de seguridad en otro disco."],
  ["Un virus cifra los archivos de este equipo", "Sí", "También el historial. Solo lo evita una copia de seguridad en otro disco."],
];

const AYUDAS = [["guia", "Guía rápida"], ["perder", "Qué se puede perder y qué no"]];

function abrirAyuda(cual) {
  ventana.ayuda = cual;
  ventana.vista = "ayuda";
  marcarLateral();
  document.getElementById("ruta").textContent = "Ayuda";
  pintarNavegacion();
  const barra = el("div", { clase: "pestanas pestanas-ajustes", attrs: { role: "tablist" } },
    ...AYUDAS.map(([id, nombre]) => el("button", {
      type: "button",
      texto: nombre,
      attrs: { role: "tab", "aria-selected": String(cual === id) },
      on: { click: () => abrirAyuda(id) },
    })));
  const contenido = el("section", { clase: "ajustes-contenido ayuda" });
  if (cual === "perder") pintarQueSePierde(contenido);
  else pintarGuiaRapida(contenido);
  const central = document.getElementById("central");
  central.replaceChildren(el("div", { clase: "ajustes-carpeta" }, cabeceraVista("Ayuda", null), barra, contenido));
  central.scrollTop = 0;
}

function pintarGuiaRapida(c) {
  const parrafo = (titulo, ...textos) => c.append(
    el("h2", { texto: titulo }), ...textos.map((t) => el("p", { texto: t })));
  parrafo("1. Elige una carpeta",
    "Archivo › Añadir carpeta compartida. La carpeta se queda donde está y la sigues usando como siempre, desde cualquier programa.",
    "Atmosphere guarda su historial dentro de ella, en una carpeta oculta. Las fotos y los vídeos no se copian.");
  parrafo("2. Trabaja como siempre",
    "Cada vez que guardas un texto o un documento, Atmosphere guarda una versión. No tienes que hacer nada.",
    "También con la ventana cerrada: sigue funcionando, con su icono junto al reloj.");
  parrafo("3. Vuelve atrás cuando lo necesites",
    "Selecciona un archivo y pulsa Ctrl+H para ver su historial. Ahí puedes comparar dos versiones y restaurar la que quieras. Restaurar no borra nada: crea una versión nueva.",
    "Ctrl+Z deshace lo último que has hecho en Atmosphere, hasta 20 acciones.");
  parrafo("4. Recupera lo eliminado",
    "Lo que eliminas está en la papelera, en la barra de la izquierda. Desde ahí vuelve a su sitio.",
    "Para ver una carpeta entera como estaba otro día, ábrela y pulsa Ctrl+Mayús+H.");
  parrafo("5. Haz una copia de seguridad",
    "Atmosphere protege de errores y de cambios que no querías. No protege de un disco que se estropea: el historial está en el mismo disco que los archivos.");
  c.append(el("p", {}, boton("Qué se puede perder y qué no", () => abrirAyuda("perder"), "secundario")));
}

function pintarQueSePierde(c) {
  c.append(
    el("p", { texto: "Atmosphere protege de errores y de cambios que no querías, no de la rotura de un disco. Haz una copia de seguridad en otro disco." }),
    el("div", { clase: "tabla-simple perder", attrs: { role: "table", "aria-label": "Qué se puede perder y qué no" } },
      el("div", { clase: "ts-fila cabecera", attrs: { role: "row" } },
        ...["Qué pasa", "¿Se pierde algo?"].map((t) => el("span", { texto: t, attrs: { role: "columnheader" } }))),
      ...SE_PUEDE_PERDER.map(([que, si, detalle]) => el("div", { clase: "ts-fila", attrs: { role: "row" } },
        el("span", { texto: que, attrs: { role: "cell" } }),
        el("span", { attrs: { role: "cell" } },
          el("strong", { clase: si === "Sí" ? "se-pierde" : "no-se-pierde", texto: `${si}.` }), ` ${detalle}`)))),
    el("h2", { texto: "Las fotos, los vídeos y los archivos grandes" }),
    el("p", { texto: "De las fotos, los vídeos y los archivos de más de 50 MB no se guardan versiones, para que no llenen el disco. Si los cambias o los eliminas desde otro programa, lo anterior no se puede recuperar en Atmosphere." }),
    el("p", { texto: "Hazlo desde Atmosphere y lo anterior se podrá recuperar. Los 50 MB se cambian en los ajustes de cada carpeta, en Versiones y protección." }),
    el("p", { texto: "Tampoco se guarda historial de lo que tus reglas ignoran o marcan como «Sin historial»." }),
    el("h2", { texto: "El freno de seguridad" }),
    el("p", { texto: "Si en 5 minutos se cambian o se eliminan más de 100 archivos de una carpeta, Atmosphere te avisa. Puede ser un virus que los está cifrando, o que has eliminado la carpeta que no era." }),
    el("p", { texto: "Solo avisa: no para nada. En Aprobaciones ves qué ha cambiado y puedes restaurar de una vez lo eliminado. Añadir archivos no cuenta." }),
    el("p", {}, boton("Cambiar el número", () => abrirAjustes("proteccion"), "secundario")));
}

function pintarEsteEquipo(c, datos) {
  const i = datos.identidad;
  if (!i) {
    c.append(el("p", { clase: "mensaje-error", texto: datos.error || "Este equipo todavía no tiene identidad." }));
  } else {
    const entrada = el("input", { type: "text", attrs: { maxlength: "64", "aria-label": "Nombre del equipo" } });
    entrada.value = i.nombre;
    const mensaje = el("p", { attrs: { "aria-live": "polite" } });
    const guardar = async () => {
      try {
        const nuevo = await invocar("cambiar_nombre", { nombre: entrada.value });
        entrada.value = nuevo;
        mensaje.className = "mensaje-bien";
        mensaje.textContent = "Nombre guardado.";
      } catch (e) {
        mensaje.className = "mensaje-error";
        mensaje.textContent = String(e);
      }
    };
    entrada.addEventListener("keydown", (ev) => { if (ev.key === "Enter") guardar(); });
    c.append(
      linea("Nombre", el("span", { clase: "nombre-equipo" }, entrada, boton("Guardar", guardar))),
      mensaje,
      linea("Huella", el("span", { clase: "huella", texto: i.huella })),
      linea("Identificador completo", el("span", { clase: "huella", texto: i.id_completo })),
      linea("Dónde se guarda la identidad", el("span", { texto: i.almacen })),
      linea("Clave de administración", el("span", { texto: i.clave_admin })),
      linea("Modo", el("span", { texto: i.modo })),
    );
  }
  c.append(el("h2", { texto: "Versión" }));
  const e = datos.esquemas;
  c.append(
    linea("Versión de la app", el("span", { texto: datos.version_app })),
    linea("Esquema de datos", el("span", { texto: `device ${e.device} · space ${e.space} · replica ${e.replica}` })),
    linea("SQLite incluido", el("span", { texto: e.sqlite })),
  );
}

function acercaDe() {
  invocar("ajustes")
    .then((d) => dialogo("Acerca de Atmosphere",
      el("p", { texto: `Versión ${d.version_app}` }),
      el("p", { clase: "tenue", texto: "Historial de tus carpetas y compartición entre tus equipos de casa. Nada sale de tu red." })))
    .catch((e) => mostrarFallo(String(e)));
}

async function ayudaCifrado() {
  try {
    await invocar("ayuda_cifrado");
  } catch (e) {
    mostrarFallo(String(e));
  }
}

// ── Franja de aviso global, pie de la barra lateral y barra de estado ──────

async function actualizarAvisos() {
  const franja = document.getElementById("franja");
  let avisos = [];
  try {
    avisos = await invocar("avisos");
  } catch (e) {
    avisos = [{ id: "error", nivel: "peligro", titulo: "No se pudieron comprobar los avisos.", texto: String(e) }];
  }
  if (avisos.length === 0) {
    franja.hidden = true;
    franja.replaceChildren();
    return;
  }
  const a = avisos[0];
  const partes = [
    el("span", { clase: "icono", texto: "(!)" }),
    el("span", { clase: "mensaje" }, el("strong", { texto: a.titulo }), el("span", { texto: a.texto })),
  ];
  if (avisos.length > 1) {
    partes.push(boton(avisos.length === 2 ? "y 1 aviso más" : `y ${avisos.length - 1} avisos más`, () => abrirAjustes("estado"), "boton-texto"));
  }
  if (a.ayuda_cifrado) partes.push(boton("Cómo activarlo", ayudaCifrado));
  if (a.ver_espacio) partes.push(boton("Ver qué ocupa espacio", () => abrirAjustes("estado")));
  if (a.ver_carpeta) partes.push(boton("Ver", () => ir(a.ver_carpeta, "", true)));
  if (a.ver_lista) partes.push(boton("Ver la lista", () => abrirAjustesCarpeta(a.ver_lista, "general")));
  if (a.posponer) {
    partes.push(boton(a.texto_posponer || "Recordármelo más tarde", async () => {
      await invocar("posponer_aviso", { id: a.id });
      actualizarAvisos();
    }));
  }
  franja.className = `franja ${a.nivel === "peligro" ? "peligro" : ""}`;
  franja.replaceChildren(...partes);
  franja.hidden = false;
}

async function actualizarEstado() {
  const pie = document.getElementById("pie-estado");
  try {
    const d = await invocar("ajustes");
    const p = problemas(d);
    pie.textContent = p.length === 0 ? "✓ Todo bien" : `(!) ${p.length === 1 ? "1 cosa necesita" : `${p.length} cosas necesitan`} tu atención`;
    pie.className = `pie-estado ${p.length === 0 ? "bien" : "atencion"}`;
    const v = d.volumenes.find((x) => x.poco_espacio) || d.volumenes[0];
    // Con una carpeta compartida se ve su disco, al día (pintarMarco).
    if (!exp.marco?.disco) {
      if (v && v.libre !== null) pintarLibre(v.raiz, v.libre, v.poco_espacio);
      else document.getElementById("estado-espacio").textContent = "";
    }
  } catch (e) {
    pie.textContent = "(!) No se pudo comprobar el estado";
    pie.className = "pie-estado atencion";
  }
}

// ── Asistente del primer arranque (V-11, HU-1.02) ──────────────────────────

const PASOS = ["bienvenida", "este_equipo", "modo", "comprobaciones", "listo"];
const asistente = { nombrePropuesto: "", identidad: null };

function pantallaAsistente(paso, titulo, contenido, botones) {
  const n = PASOS.indexOf(paso);
  document.getElementById("asistente-paso").textContent =
    paso === "listo" ? "Atmosphere" : `Atmosphere · Paso ${n + 1} de 4`;
  document.getElementById("asistente-titulo").textContent = titulo;
  document.getElementById("asistente-contenido").replaceChildren(...contenido);
  document.getElementById("asistente-botones").replaceChildren(...botones);
  const primero = document.querySelector("#asistente-contenido input:not(:disabled), #asistente-botones .primario:not(:disabled)");
  if (primero) primero.focus();
}

async function irAPaso(paso) {
  let real = paso;
  try {
    real = await invocar("poner_paso", { paso });
  } catch (e) {
    mostrarFallo(String(e));
  }
  mostrarPaso(real);
}

function mostrarPaso(paso) {
  if (paso === "terminado") return terminarAsistente();
  document.getElementById("app").hidden = true;
  document.getElementById("asistente").hidden = false;
  ({
    bienvenida: pasoBienvenida,
    este_equipo: pasoEsteEquipo,
    modo: pasoModo,
    comprobaciones: pasoComprobaciones,
    listo: pasoListo,
  }[paso] || pasoBienvenida)();
}

function pasoBienvenida() {
  pantallaAsistente("bienvenida", "Te damos la bienvenida a Atmosphere", [
    el("p", { texto: "Atmosphere guarda el historial de tus carpetas y te deja compartirlas con tus otros equipos de casa." }),
    el("p", { texto: "Tus archivos se quedan donde están." }),
    el("p", { texto: "Nada sale de tu red." }),
    el("p", { clase: "proximamente", texto: "Qué se puede perder y qué no (próximamente)" }),
  ], [boton("Empezar", () => irAPaso("este_equipo"), "primario")]);
}

async function pasoEsteEquipo() {
  // Si la identidad ya existe (se volvió atrás), se muestra sin crear otra.
  if (!asistente.identidad) {
    try {
      const d = await invocar("ajustes");
      asistente.identidad = d.identidad;
    } catch (e) {
      asistente.identidad = null;
    }
  }
  const entrada = el("input", { type: "text", attrs: { id: "nombre-equipo", maxlength: "64" } });
  entrada.value = asistente.identidad ? asistente.identidad.nombre : asistente.nombrePropuesto;
  const resultado = el("div", { attrs: { "aria-live": "polite" } });
  const siguiente = boton("Siguiente", null, "primario");

  const mostrarIdentidad = (i) => {
    resultado.replaceChildren(
      el("p", { texto: i.almacen }),
      el("p", {}, el("span", { clase: "tenue", texto: "Huella de este equipo: " }), el("span", { clase: "huella", texto: i.huella })),
    );
  };
  if (asistente.identidad) mostrarIdentidad(asistente.identidad);

  siguiente.addEventListener("click", async () => {
    siguiente.disabled = true;
    try {
      if (asistente.identidad) {
        if (entrada.value.trim() !== asistente.identidad.nombre) {
          asistente.identidad.nombre = await invocar("cambiar_nombre", { nombre: entrada.value });
        }
        await irAPaso("modo");
        return;
      }
      resultado.replaceChildren(el("p", { clase: "cargando", texto: "Creando la identidad de este equipo" }));
      entrada.disabled = true;
      asistente.identidad = await invocar("crear_identidad", { nombre: entrada.value });
      mostrarIdentidad(asistente.identidad);
      // El núcleo ya dejó el asistente en «Modo»: el botón pasa a seguir.
      siguiente.disabled = false;
      siguiente.focus();
    } catch (e) {
      entrada.disabled = false;
      siguiente.disabled = false;
      const texto = String(e);
      resultado.replaceChildren(
        el("p", { clase: "mensaje-error", texto }),
        texto.includes("identidad") ? boton("Reintentar", () => siguiente.click()) : null,
      );
    }
  });

  pantallaAsistente("este_equipo", "Este equipo", [
    el("label", { texto: "Nombre del equipo", attrs: { for: "nombre-equipo" } }),
    entrada,
    el("p", { clase: "tenue", texto: "Así lo verás tú y, cuando los emparejes, tus otros equipos." }),
    resultado,
  ], [boton("Atrás", () => irAPaso("bienvenida")), siguiente]);
}

function pasoModo() {
  const p2p = el("input", { type: "radio", attrs: { name: "modo", id: "modo-p2p", checked: "" } });
  const nodo = el("input", { type: "radio", disabled: true, attrs: { name: "modo", id: "modo-nodo" } });
  pantallaAsistente("modo", "¿Cómo vas a usar Atmosphere?", [
    el("label", { clase: "opcion", attrs: { for: "modo-p2p" } }, p2p,
      el("span", {},
        el("span", { clase: "titulo-opcion", texto: "Entre mis equipos" }),
        el("span", { clase: "tenue", texto: "Cada carpeta vive en el ordenador donde la creas. Los demás acceden a ella mientras ese ordenador esté encendido." }))),
    el("label", { clase: "opcion deshabilitada", attrs: { for: "modo-nodo" } }, nodo,
      el("span", {},
        el("span", { clase: "titulo-opcion" }, el("span", { texto: "Con un equipo siempre encendido" }), el("span", { clase: "etiqueta", texto: "Próximamente" })),
        el("span", { texto: "Un mini PC o NAS guarda las carpetas y siempre están disponibles." }))),
    el("p", { clase: "tenue", texto: "Podrás cambiarlo más adelante." }),
  ], [
    boton("Atrás", () => irAPaso("este_equipo")),
    boton("Siguiente", async () => {
      try {
        await invocar("elegir_modo", { modo: "p2p" });
        await irAPaso("comprobaciones");
      } catch (e) {
        mostrarFallo(String(e));
      }
    }, "primario"),
  ]);
}

async function pasoComprobaciones() {
  const lista = el("div", {}, el("p", { clase: "cargando", texto: "Comprobando" }));
  pantallaAsistente("comprobaciones", "Comprobaciones", [
    lista,
    el("p", { clase: "tenue", texto: "Ninguna impide continuar." }),
  ], [boton("Atrás", () => irAPaso("modo")), boton("Siguiente", () => irAPaso("listo"), "primario")]);
  let volumenes = [];
  try {
    volumenes = await invocar("volumenes");
  } catch (e) {
    lista.replaceChildren(el("p", { clase: "mensaje-error", texto: `No se pudo comprobar: ${e}` }));
    return;
  }
  const filas = [];
  for (const v of volumenes) {
    // Cifrado del disco del sistema (A-10 en línea).
    if (v.cifrado === "activado") {
      filas.push(fila("✓", "marca-bien", `El disco ${v.raiz} está cifrado con BitLocker.`));
    } else if (v.cifrado === "sin_cifrar") {
      filas.push(fila("(!)", "marca-aviso", `El disco ${v.raiz} no está cifrado.`,
        "Si alguien se lleva el equipo o el disco, podrá leer tus carpetas compartidas y todo su historial. Activa BitLocker para protegerlo.",
        boton("Cómo activarlo", ayudaCifrado, "boton-texto")));
    } else {
      filas.push(fila("?", "tenue", `No se puede comprobar si el disco ${v.raiz} está cifrado.`));
    }
    // Espacio libre.
    if (v.libre !== null) {
      filas.push(fila("✓", "marca-bien", `Hay ${tamano(v.libre)} libres en ${v.raiz}`));
    } else {
      filas.push(fila("?", "tenue", `No se puede comprobar el espacio libre de ${v.raiz}.`));
    }
  }
  lista.replaceChildren(...filas);
}

function fila(marca, clase, titulo, explicacion, accion) {
  return el("div", { clase: "comprobacion" },
    el("span", { clase, texto: marca }),
    el("div", {},
      el("div", { texto: titulo }),
      explicacion ? el("div", { clase: "tenue", texto: explicacion }) : null,
      accion || null));
}

function pasoListo() {
  pantallaAsistente("listo", "Listo", [
    el("p", { texto: "Añade tu primera carpeta compartida." }),
  ], [
    boton("Añadir carpeta compartida…", async () => {
      await irAPaso("terminado");
      abrirCrear();
    }, "secundario"),
    boton("Lo haré después", () => irAPaso("terminado"), "primario"),
  ]);
}

async function terminarAsistente() {
  document.getElementById("asistente").hidden = true;
  document.getElementById("app").hidden = false;
  actualizarAvisos();
  actualizarEstado();
  await abrirExplorador();
}

// ── Crear carpeta compartida (V-06, HU-1.04) ───────────────────────────────
// La carpeta la elige el selector de Windows desde el núcleo; aquí solo se ve su texto.

const crear = {
  paso: 0,
  candidatura: null,
  nombre: "",
  analisis: null,      // AnalisisVista (V-06.b)
  sondeo: null,
  noIgnorar: new Set(), // sensibles que el usuario ha desmarcado (por patrón)
  generadas: true,     // V-06-E06: ignorar carpetas generadas
  git: true,           // V-06-E06: .git/ sin historial
};
const PASOS_CREAR = ["Elegir carpeta", "Análisis", "Nombre", "Resumen"];

function pantallaCrear(n, contenido, botones) {
  const nuevo = crear.paso !== n || document.getElementById("crear-contenido").childElementCount === 0;
  crear.paso = n;
  document.getElementById("crear-paso").textContent = `Añadir carpeta compartida · Paso ${n + 1} de 4`;
  document.getElementById("crear-titulo").textContent = PASOS_CREAR[n];
  document.getElementById("crear-contenido").replaceChildren(...contenido.filter(Boolean));
  document.getElementById("crear-botones").replaceChildren(...[
    boton("Cancelar", cancelarCrear),
    n > 0 ? boton("Atrás", () => [crearElegir, crearAnalisis, crearNombre][n - 1]()) : null,
    ...botones].filter(Boolean));
  // El foco, solo al llegar al paso (el análisis se repinta mientras avanza).
  const primero = document.querySelector("#crear-contenido input:not(:disabled), #crear-botones .primario:not(:disabled)");
  if (primero && nuevo) primero.focus();
}

function abrirCrear() {
  crear.paso = -1;
  crear.candidatura = null;
  crear.nombre = "";
  crear.analisis = null;
  crear.noIgnorar = new Set();
  crear.generadas = true;
  crear.git = true;
  document.getElementById("crear").hidden = false;
  crearElegir();
}

async function cancelarCrear() {
  document.getElementById("crear").hidden = true;
  clearTimeout(crear.sondeo);
  try {
    await invocar("cancelar_carpeta");
  } catch (e) {
    mostrarFallo(String(e));
  }
}

/** V-06.a: elegir y comprobar (V-06-E01, E02; A-18). */
function crearElegir() {
  const c = crear.candidatura;
  const contenido = [
    el("p", { texto: "Elige una carpeta de este equipo. Los archivos se quedan donde están: Atmosphere guarda su historial aparte." }),
    boton(c ? "Elegir otra carpeta…" : "Elegir carpeta…", elegirCarpeta, c ? "secundario" : "primario"),
  ];
  if (c) {
    contenido.push(el("p", { clase: "ruta-elegida", texto: c.ruta }));
    const lista = el("div", { clase: "comprobaciones" });
    if (c.se_puede) {
      lista.append(
        fila("✓", "marca-bien", "La carpeta existe y se puede leer."),
        fila("✓", "marca-bien", `Disco ${c.disco} (${c.sistema_archivos})${c.libre !== null ? `, ${tamano(c.libre)} libres` : ""}.`),
        fila("✓", "marca-bien", "No está dentro de otra carpeta compartida ni contiene ninguna."));
    } else {
      lista.append(el("p", { clase: "mensaje-error" }, el("strong", { texto: "Esta carpeta no se puede compartir." })));
      for (const m of c.motivos) lista.append(fila("✕", "marca-aviso", m));
    }
    contenido.push(lista);
  }
  const re = c?.se_puede ? c.reanudar : null;
  if (re) {
    // HU-1.11: ya se compartió antes; lo normal es seguir con su historial.
    contenido.push(el("div", { clase: "panel-aviso", attrs: { role: "note" } },
      el("p", { clase: "aviso-titulo", texto: "Esta carpeta ya se compartió" }),
      el("p", { texto: `Como «${re.nombre}», desde ${new Date(re.creada_ms).toLocaleDateString("es-ES")} hasta ${new Date(re.dejada_ms).toLocaleDateString("es-ES")}. Su historial sigue guardado: ${cuantos(re.archivos, "archivo", "archivos")} y ${cuantos(re.versiones, "versión", "versiones")} (${tamano(re.historial)}).` }),
      el("p", { texto: "Si la reanudas, sigue con su historial, sus reglas y sus ajustes. Lo que haya cambiado mientras tanto se recoge ahora." })));
  }
  const reanudar = re ? boton("Reanudar con su historial", async () => {
    reanudar.disabled = true;
    try {
      const e = await invocar("reanudar_carpeta_compartida", { nombre: re.nombre });
      document.getElementById("crear").hidden = true;
      await actualizarEspacios();
      ir(e.id, "", false);
      notificar(`«${e.nombre}» vuelve a estar compartida, con su historial.`);
    } catch (err) {
      reanudar.disabled = false;
      mostrarFallo(String(err));
    }
  }, "primario") : null;
  pantallaCrear(0, contenido, [
    boton(re ? "Empezar de cero" : "Siguiente", () => crearAnalisis(), re ? "secundario" : "primario", { disabled: !c || !c.se_puede }),
    reanudar,
  ]);
}

async function elegirCarpeta() {
  try {
    const c = await invocar("elegir_carpeta");
    if (c) {
      crear.candidatura = c;
      crear.nombre = c.nombre_propuesto;
      crear.analisis = null;
      crear.noIgnorar = new Set();
    }
    crearElegir();
  } catch (e) {
    mostrarFallo(String(e));
  }
}

/** V-06-E10 y el panel: el antivirus en una o dos líneas. */
function lineaAntivirus(av) {
  const v = [];
  if (av.estado === "analizando") v.push(el("p", { clase: "tenue", texto: "Analizando con Microsoft Defender…" }));
  else if (av.estado === "sin_detecciones") v.push(el("p", { clase: "marca-bien", texto: `Sin amenazas${av.segundos ? ` (${duracion(Math.round(av.segundos))})` : ""}.` }));
  else if (av.estado === "detecciones") {
    v.push(el("p", { clase: "marca-aviso", texto: av.texto }));
    for (const d of av.detecciones) {
      v.push(el("p", { clase: "tenue", texto: `${d.amenaza}${d.archivos.length ? `: ${d.archivos.join(", ")}` : ""}` }));
    }
    v.push(boton("Abrir Seguridad de Windows", async () => {
      try { await invocar("abrir_seguridad_windows"); } catch (e) { mostrarFallo(String(e)); }
    }));
  } else if (av.estado === "no_analizado") v.push(el("p", { clase: "marca-aviso", texto: av.texto }));
  return v;
}

/** Las reglas que se crearán con lo marcado en V-06.b, como `[patrón, política]`. */
function reglasAceptadas() {
  const a = crear.analisis;
  if (!a || !a.terminado) return [];
  const v = [];
  const hay = (p) => v.some(([x]) => x.toLowerCase() === p.toLowerCase());
  const proyecto = a.codigo.length > 0 || a.plantilla.length > 0;
  if (proyecto) {
    for (const [p, pol] of a.reglas_plantilla) {
      if ((pol === "excluir" && crear.generadas) || (pol === "sin_historial" && crear.git)) v.push([p, pol]);
    }
  }
  for (const x of a.sensibles) {
    if (!crear.noIgnorar.has(x.patron) && !hay(x.patron)) v.push([x.patron, "excluir"]);
  }
  return v;
}

/** Una línea del análisis: marca, título y lo que haya debajo (V-06-E03). */
function lineaAnalisis(estado, titulo, ...debajo) {
  const marca = { bien: ["✓", "marca-bien"], aviso: ["(!)", "marca-aviso"], curso: ["⧗", "tenue"], nada: ["·", "tenue"] }[estado];
  return el("div", { clase: "comprobacion" },
    el("span", { clase: marca[1], texto: marca[0] }),
    el("div", { clase: "analisis-linea" }, el("div", { texto: titulo }), ...debajo.filter(Boolean)));
}

function casilla(texto, marcada, cambio) {
  const c = el("input", { type: "checkbox", on: { change: (ev) => cambio(ev.target.checked) } });
  c.checked = marcada;
  return el("label", { clase: "casilla" }, c, el("span", { texto }));
}

function cuantos(n, uno, varios) {
  return `${n.toLocaleString("es-ES")} ${n === 1 ? uno : varios}`;
}

/** V-06.b: el análisis (HU-1.07, HU-1.08). Recorre en segundo plano y se pinta cada medio
 *  segundo; Siguiente se habilita al terminar el recorrido aunque Defender siga. */
async function crearAnalisis() {
  clearTimeout(crear.sondeo);
  try {
    await invocar("analizar_carpeta");
    crear.analisis = await invocar("analisis");
  } catch (e) {
    mostrarFallo(String(e));
    return;
  }
  pintarAnalisis();
}

function sondearAnalisis() {
  clearTimeout(crear.sondeo);
  crear.sondeo = setTimeout(async () => {
    if (crear.paso !== 1 || document.getElementById("crear").hidden) return;
    let a;
    try {
      a = await invocar("analisis");
    } catch (e) {
      mostrarFallo(String(e));
      return;
    }
    const igual = JSON.stringify(a) === JSON.stringify(crear.analisis);
    crear.analisis = a;
    if (igual) sondearAnalisis();
    else pintarAnalisis();
  }, 500);
}

function pintarAnalisis() {
  const a = crear.analisis;
  if (!a) return;
  const desplazado = document.getElementById("crear-contenido").scrollTop;
  const c = [el("p", { clase: "ruta-elegida", texto: a.ruta })];
  if (!a.terminado) {
    c.push(lineaAnalisis("curso", `Analizando el contenido… ${cuantos(a.leidos, "elemento", "elementos")}`));
  } else if (a.error) {
    c.push(lineaAnalisis("aviso", a.error));
  } else {
    // E04 Inventario
    if (a.archivos === 0 && a.carpetas === 0) {
      c.push(lineaAnalisis("bien", "La carpeta está vacía."));
    } else {
      const ext = a.extensiones.map(([e, n]) => `${e} (${n.toLocaleString("es-ES")})`).join(", ");
      c.push(lineaAnalisis("bien", `Contenido: ${cuantos(a.archivos, "archivo", "archivos")} · ${cuantos(a.carpetas, "carpeta", "carpetas")} · ${tamano(a.bytes)}`,
        ext ? el("div", { clase: "tenue", texto: `Más frecuentes: ${ext}` }) : null,
        a.grandes ? el("div", { clase: "tenue", texto: `${cuantos(a.grandes, "archivo", "archivos")} de más de 50 MB: los cambios hechos fuera de Atmosphere no se pueden deshacer.` }) : null));
    }
    // E06 Plantilla de código
    if (a.codigo.length || a.plantilla.length) {
      const generadas = a.plantilla.filter((p) => p.politica === "excluir");
      const git = a.plantilla.find((p) => p.politica === "sin_historial");
      const total = generadas.reduce((s, p) => s + p.elementos, 0);
      c.push(lineaAnalisis("aviso", "Parece un proyecto de código",
        a.codigo.length ? el("div", { clase: "tenue", texto: `Por ${a.codigo.join(", ")}.` }) : null,
        casilla(generadas.length
          ? `Ignorar carpetas generadas: ${generadas.map((p) => p.patron).join(", ")} (${cuantos(total, "elemento", "elementos")})`
          : "Ignorar carpetas generadas (node_modules/, target/, build/, dist/…) cuando aparezcan",
        crear.generadas, (v) => { crear.generadas = v; }),
        casilla(`Guardar .git/ sin historial${git ? ` (${cuantos(git.elementos, "elemento", "elementos")})` : ""}`, crear.git, (v) => { crear.git = v; })));
    }
    // E05 Sensibles
    if (a.sensibles.length) {
      c.push(lineaAnalisis("aviso", `Archivos que no se suelen compartir (${a.sensibles.length})`,
        ...a.sensibles.map((x) => casilla(`Ignorar  ${x.ruta}  (${x.tipo})`, !crear.noIgnorar.has(x.patron), (v) => {
          if (v) crear.noIgnorar.delete(x.patron); else crear.noIgnorar.add(x.patron);
        }))));
    } else {
      c.push(lineaAnalisis("bien", "Archivos que no se suelen compartir: ninguno"));
    }
    // E07 Enlaces y especiales
    const especiales = [];
    if (a.total_enlaces) especiales.push(cuantos(a.total_enlaces, "enlace o acceso", "enlaces o accesos"));
    if (a.solo_en_la_nube) especiales.push(cuantos(a.solo_en_la_nube, "archivo de la nube no descargado", "archivos de la nube no descargados"));
    if (especiales.length) {
      c.push(lineaAnalisis("aviso", `Se ignorarán: ${especiales.join(", ")}`,
        ...a.enlaces.slice(0, 20).map((x) => el("div", { clase: "tenue",
          texto: `${x.ruta}${x.destino ? ` → ${x.destino}` : ""}${x.fuera ? " (apunta fuera de la carpeta)" : ""}` })),
        a.enlaces.length > 20 ? el("div", { clase: "tenue", texto: `y ${(a.total_enlaces - 20).toLocaleString("es-ES")} más` }) : null));
    } else {
      c.push(lineaAnalisis("bien", "Enlaces y accesos directos: ninguno"));
    }
    if (a.temporales) c.push(lineaAnalisis("nada", `${cuantos(a.temporales, "temporal o archivo del sistema", "temporales o archivos del sistema")} que nunca se comparten`));
    // E08 Nombres problemáticos (corregirlos llega en el set J)
    if (a.total_nombres) {
      c.push(lineaAnalisis("aviso", `Nombres que darán problemas en otros equipos (${a.total_nombres.toLocaleString("es-ES")})`,
        ...a.nombres.slice(0, 20).map((x) => el("div", { clase: "tenue", texto: `«${x.ruta}»: ${x.motivo} → «${x.propuesta}»` })),
        a.total_nombres > 20 ? el("div", { clase: "tenue", texto: `y ${(a.total_nombres - 20).toLocaleString("es-ES")} más` }) : null,
        el("div", { clase: "tenue", texto: "Se comparten con su nombre; corregirlos desde Atmosphere llegará más adelante." })));
    } else {
      c.push(lineaAnalisis("bien", "Nombres: todos valen en otros equipos"));
    }
    if (a.sin_leer.length) {
      c.push(lineaAnalisis("aviso", `No se ha podido leer (${a.sin_leer.length})`,
        ...a.sin_leer.slice(0, 10).map(([r, m]) => el("div", { clase: "tenue", texto: `${r}: ${m}` }))));
    }
  }
  // E09 Ubicación
  c.push(a.nube
    ? lineaAnalisis("aviso", `Esta carpeta también la sincroniza ${a.nube}. Puede funcionar, pero los dos programas verán los cambios del otro.`)
    : lineaAnalisis("bien", "Ubicación: no está dentro de OneDrive, iCloud ni Dropbox"));
  // E10 Antivirus (no en macOS)
  if (a.antivirus.estado !== "no_aplica") {
    const av = a.antivirus;
    const est = av.estado === "analizando" ? "curso" : av.estado === "sin_detecciones" ? "bien" : "aviso";
    c.push(lineaAnalisis(est, "Antivirus de Windows", ...lineaAntivirus(av),
      av.estado === "analizando" && a.terminado ? el("div", { clase: "tenue", texto: "Puedes seguir: el análisis continúa y verás el resultado en Tareas." }) : null));
  }
  pantallaCrear(1, c, [boton("Siguiente", () => { clearTimeout(crear.sondeo); crearNombre(); }, "primario", { disabled: !a.terminado || Boolean(a.error) })]);
  document.getElementById("crear-contenido").scrollTop = desplazado;
  if (!a.terminado || a.antivirus.estado === "analizando") sondearAnalisis();
}

const TEXTO_POLITICA = { versionar: "Guardar versiones", sin_historial: "Sin historial", excluir: "Ignorar" };

/** V-06.c: nombre visible (V-06-E11). */
function crearNombre() {
  const entrada = el("input", { type: "text", attrs: { id: "crear-nombre", maxlength: "100", autocomplete: "off" } });
  entrada.value = crear.nombre;
  const error = el("p", { clase: "mensaje-error", attrs: { "aria-live": "polite" } });
  const siguiente = boton("Siguiente", () => {
    crear.nombre = entrada.value.trim();
    crearResumen();
  }, "primario");
  const validar = () => {
    const v = entrada.value.trim();
    const mal = v === "" ? "Escribe un nombre para la carpeta compartida."
      : [...v].length > 100 ? "El nombre puede tener como mucho 100 caracteres." : "";
    error.textContent = mal;
    siguiente.disabled = mal !== "";
  };
  entrada.addEventListener("input", validar);
  entrada.addEventListener("keydown", (ev) => { if (ev.key === "Enter" && !siguiente.disabled) siguiente.click(); });
  pantallaCrear(2, [
    el("label", { texto: "Nombre de la carpeta compartida", attrs: { for: "crear-nombre" } }),
    entrada,
    el("p", { clase: "tenue", texto: "Es el que aparece en la barra lateral y el que verán tus otros equipos." }),
    error,
  ], [siguiente]);
  validar();
}

/** V-06.d: resumen y crear (V-06-E13, E14). */
function crearResumen() {
  const c = crear.candidatura;
  const sep = c.disco.endsWith(":") ? "\\" : "/";
  const interna = `${c.disco}${c.disco.endsWith(sep) ? "" : sep}.atmosphere`;
  const error = el("p", { clase: "mensaje-error", attrs: { "aria-live": "polite" } });
  const reglas = reglasAceptadas();
  const crearBoton = boton("Crear carpeta compartida", async () => {
    crearBoton.disabled = true;
    crearBoton.classList.add("cargando");
    try {
      const e = await invocar("crear_carpeta_compartida", { nombre: crear.nombre, reglas });
      document.getElementById("crear").hidden = true;
      exp.atras = [];
      exp.adelante = [];
      await actualizarEspacios();
      ir(e.id, "", false);
    } catch (e) {
      error.textContent = String(e);
      crearBoton.disabled = false;
      crearBoton.classList.remove("cargando");
    }
  }, "primario");
  pantallaCrear(3, [
    linea("Carpeta", c.ruta),
    linea("Nombre", crear.nombre),
    crear.analisis && crear.analisis.terminado
      ? linea("Contenido", `${cuantos(crear.analisis.archivos, "archivo", "archivos")}, ${tamano(crear.analisis.bytes)} (antes de las reglas)`)
      : null,
    linea("Reglas", reglas.length ? "" : "Ninguna: se guardan las versiones de todo."),
    ...reglas.map(([p, pol]) => el("div", { clase: "regla-resumen tenue", texto: `${p} · ${TEXTO_POLITICA[pol]}` })),
    el("p", { texto: `Los archivos se quedan donde están. Atmosphere guardará su historial en ${interna}.` }),
    el("p", { clase: "tenue", texto: "Primero leerá la carpeta entera; podrás explorarla mientras tanto." }),
    error,
  ], [crearBoton]);
}

// ── Papelera (V-04; set K: HU-1.26, HU-1.27, HU-1.28; A-06, A-15) ───────────

const pap = {
  espacio: "",       // «» = todas las carpetas compartidas
  filas: [],         // FilaPapelera[] (lo más reciente primero)
  ocupa: 0,
  buscar: "",
  sel: null,         // id de la fila seleccionada
  abiertas: new Map(), // id de carpeta → FilaPapelera[] de dentro (V-04-E04)
  error: null,
  cargando: false,
  ocupado: false,    // restaurando
};

/** Lo que el sistema llama a su papelera (A-15, V-04-E05). */
function papeleraDelSistema() {
  return esMac() ? "la Papelera" : "la Papelera de Windows";
}

async function abrirPapelera(espacio = "") {
  if (ventana.vista !== "papelera" || espacio !== pap.espacio) {
    pap.espacio = espacio || "";
    pap.sel = null;
    pap.abiertas = new Map();
    pap.buscar = "";
  }
  ventana.vista = "papelera";
  marcarLateral();
  document.getElementById("ruta").textContent = "Papelera";
  pintarNavegacion();
  if (!exp.espacios.length) await actualizarEspacios();
  await cargarPapelera();
}

async function cargarPapelera() {
  pap.cargando = true;
  try {
    const r = await invocar("papelera", { espacio: pap.espacio });
    pap.filas = r.filas;
    pap.ocupa = r.ocupa;
    pap.error = null;
    // Lo desplegado se vuelve a pedir (puede haber cambiado).
    for (const id of [...pap.abiertas.keys()]) {
      const f = filaPapeleraPorId(id);
      if (!f) { pap.abiertas.delete(id); continue; }
      try {
        pap.abiertas.set(id, await invocar("contenido_papelera", { espacio: f.espacio, id }));
      } catch {
        pap.abiertas.delete(id);
      }
    }
    if (pap.sel && !filaPapeleraPorId(pap.sel)) pap.sel = null;
    if (!pap.sel && pap.filas.length) pap.sel = pap.filas[0].id;
  } catch (e) {
    pap.filas = [];
    pap.error = String(e);
  }
  pap.cargando = false;
  pintarPapelera();
  pintarPanel();
}

/** Las filas en el orden en que se ven: cada carpeta desplegada seguida de lo de dentro. */
function filasPapeleraVisibles() {
  const v = [];
  const q = pap.buscar.trim().toLocaleLowerCase("es-ES");
  const anadir = (filas, nivel) => {
    for (const f of filas) {
      if (nivel === 0 && q && !f.nombre.toLocaleLowerCase("es-ES").includes(q)) continue;
      v.push({ f, nivel });
      const dentro = pap.abiertas.get(f.id);
      if (dentro) anadir(dentro, nivel + 1);
    }
  };
  anadir(pap.filas, 0);
  return v;
}

function filaPapeleraPorId(id) {
  for (const f of pap.filas) if (f.id === id) return f;
  for (const d of pap.abiertas.values()) for (const f of d) if (f.id === id) return f;
  return null;
}

async function desplegarPapelera(f) {
  if (pap.abiertas.has(f.id)) {
    pap.abiertas.delete(f.id);
  } else {
    try {
      pap.abiertas.set(f.id, await invocar("contenido_papelera", { espacio: f.espacio, id: f.id }));
    } catch (e) {
      mostrarFallo(String(e));
      return;
    }
  }
  pintarPapelera();
}

function pintarPapelera() {
  if (ventana.vista !== "papelera") return;
  const todas = !pap.espacio;
  const e = infoEspacio(pap.espacio);
  const carpeta = el("select", { attrs: { "aria-label": "Carpeta compartida" } },
    el("option", { texto: "Todas las carpetas compartidas", attrs: { value: "" } }),
    ...exp.espacios.map((x) => el("option", { texto: x.nombre, attrs: { value: x.id } })));
  carpeta.value = pap.espacio;
  carpeta.addEventListener("change", () => abrirPapelera(carpeta.value));
  const buscar = el("input", { type: "search", clase: "pap-buscar", attrs: { "aria-label": "Buscar por nombre", placeholder: "Buscar por nombre…" } });
  buscar.value = pap.buscar;
  buscar.addEventListener("input", () => {
    pap.buscar = buscar.value;
    pintarPapelera();
    document.querySelector(".pap-buscar")?.focus();
  });
  const sel = pap.sel ? filaPapeleraPorId(pap.sel) : null;
  const partes = [
    cabeceraVista("Papelera", todas ? "Todas las carpetas compartidas de este equipo" : (e ? e.nombre : "")),
    el("div", { clase: "act-filtros" }, carpeta, buscar),
    el("div", { clase: "pap-acciones", attrs: { role: "toolbar", "aria-label": "Acciones de la papelera" } },
      boton(pap.ocupado ? "Restaurando…" : "Restaurar", () => restaurarDePapelera(sel), "primario", {
        disabled: !sel || !sel.restaurable || pap.ocupado,
        title: sel && !sel.restaurable ? "No se puede recuperar desde Atmosphere" : "Restaurar (Intro)",
      }),
      boton("Ver historial", () => historialDePapelera(sel), "secundario", { disabled: !sel || sel.carpeta }),
      boton("Eliminar definitivamente", null, "secundario", { disabled: true, title: "Próximamente" })),
  ];
  if (pap.error) {
    partes.push(el("p", { clase: "mensaje-error relleno", texto: pap.error }));
  } else if (!pap.filas.length) {
    partes.push(el("p", { clase: "relleno tenue", texto: pap.cargando ? "Cargando…" : "La papelera está vacía. Lo que elimines desde Atmosphere aparecerá aquí y se podrá recuperar." }));
  } else {
    const total = pap.filas.reduce((a, f) => a + f.tamano, 0);
    partes.push(el("p", { clase: "pap-resumen tenue", texto: `${cuantos(pap.filas.length, "elemento", "elementos")} · ocupan ${tamano(total)} en el historial` }));
    const visibles = filasPapeleraVisibles();
    const cabecera = el("div", { clase: "pap-fila cabecera", attrs: { role: "row" } },
      ...["Nombre", "Ubicación original", "Enviado", "Por", "Tamaño", "¿Se puede recuperar?"].map((t, i) => el("span", { clase: `celda${i === 4 ? " derecha" : ""}`, texto: t, attrs: { role: "columnheader" } })));
    const lista = el("div", {
      clase: "lista pap-lista",
      attrs: { role: "treegrid", tabindex: "0", "aria-label": "Papelera" },
      on: { keydown: teclaPapelera },
    });
    if (!visibles.length) lista.append(el("p", { clase: "relleno tenue", texto: "Nada coincide con la búsqueda." }));
    for (const { f, nivel } of visibles) lista.append(filaPapelera(f, nivel, todas));
    partes.push(el("div", { clase: "tabla pap-tabla" }, cabecera, lista));
  }
  const foco = document.activeElement?.classList.contains("pap-lista");
  document.getElementById("central").replaceChildren(el("div", { clase: "papelera" }, ...partes));
  if (foco) document.querySelector(".pap-lista")?.focus();
}

function filaPapelera(f, nivel, todas) {
  const abierta = pap.abiertas.has(f.id);
  // Lo de dentro de una carpeta desplegada ya se ve dónde está; con varias carpetas
  // compartidas, «Todas» dice de cuál.
  const conEspacio = todas && exp.espacios.length > 1;
  const ubicacion = nivel > 0 ? ""
    : (conEspacio ? [f.espacio_nombre, f.ubicacion].filter((x) => x).join(" › ") : f.ubicacion) || "(carpeta compartida)";
  const fila = el("div", {
    clase: `pap-fila nivel-${Math.min(nivel, 6)}${f.id === pap.sel ? " seleccionada" : ""}${f.restaurable && !f.no_recuperables ? "" : " no-recuperable"}`,
    attrs: {
      role: "row",
      "aria-selected": String(f.id === pap.sel),
      "aria-level": String(nivel + 1),
      ...(f.carpeta ? { "aria-expanded": String(abierta) } : {}),
    },
    on: { click: () => seleccionarPapelera(f.id), dblclick: () => (f.carpeta ? desplegarPapelera(f) : restaurarDePapelera(f)) },
  },
  el("span", { clase: "celda pap-nombre", title: f.nombre },
    f.carpeta
      ? el("button", { type: "button", clase: "pap-desplegar", texto: abierta ? "▾" : "▸", attrs: { "aria-label": abierta ? `Plegar «${f.nombre}»` : `Desplegar «${f.nombre}»` }, on: { click: (ev) => { ev.stopPropagation(); desplegarPapelera(f); } } })
      : el("span", { clase: "pap-hueco" }),
    el("span", { texto: f.carpeta && nivel === 0 ? `${f.nombre} (${cuantos(f.elementos, "elemento", "elementos")})` : f.nombre })),
  el("span", { clase: "celda tenue", texto: ubicacion, title: ubicacion }),
  el("span", { clase: "celda", texto: nivel === 0 ? fecha(f.enviado_ms) : "" }),
  el("span", { clase: "celda tenue", texto: nivel === 0 ? f.por : "", title: nivel === 0 ? `${f.por} · Este equipo` : "" }),
  el("span", { clase: "celda derecha", texto: tamano(f.tamano) }),
  el("span", { clase: "celda pap-recuperable", texto: f.recuperable, title: f.recuperable }));
  fila.dataset.id = f.id;
  return fila;
}

function seleccionarPapelera(id) {
  pap.sel = id;
  for (const x of document.querySelectorAll(".pap-lista .pap-fila")) {
    const si = x.dataset.id === id;
    x.classList.toggle("seleccionada", si);
    x.setAttribute("aria-selected", String(si));
    if (si) x.scrollIntoView({ block: "nearest" });
  }
  const f = filaPapeleraPorId(id);
  const acciones = document.querySelectorAll(".pap-acciones button");
  if (acciones.length >= 2) {
    acciones[0].disabled = !f || !f.restaurable || pap.ocupado;
    acciones[0].title = f && !f.restaurable ? "No se puede recuperar desde Atmosphere" : "Restaurar (Intro)";
    acciones[1].disabled = !f || f.carpeta;
  }
  pintarPanel();
}

function teclaPapelera(ev) {
  const v = filasPapeleraVisibles();
  if (!v.length) return;
  const i = Math.max(0, v.findIndex((x) => x.f.id === pap.sel));
  const f = v[i]?.f;
  if (ev.key === "ArrowDown" || ev.key === "ArrowUp") {
    ev.preventDefault();
    const j = Math.max(0, Math.min(v.length - 1, i + (ev.key === "ArrowDown" ? 1 : -1)));
    seleccionarPapelera(v[j].f.id);
  } else if (ev.key === "ArrowRight" && f?.carpeta && !pap.abiertas.has(f.id)) {
    ev.preventDefault();
    desplegarPapelera(f);
  } else if (ev.key === "ArrowLeft" && f?.carpeta && pap.abiertas.has(f.id)) {
    ev.preventDefault();
    desplegarPapelera(f);
  } else if (ev.key === "Enter" && f) {
    ev.preventDefault();
    restaurarDePapelera(f);
  }
}

async function restaurarDePapelera(f) {
  if (!f || !f.restaurable || pap.ocupado) return;
  pap.ocupado = true;
  pintarPapelera();
  try {
    const r = await invocar("restaurar_de_papelera", { espacio: f.espacio, id: f.id });
    notificar(r.aviso, r.numero);
    pap.sel = null;
    await cargarPapelera();
    actualizarEspacios();
  } catch (e) {
    mostrarFallo(String(e));
  }
  pap.ocupado = false;
  pintarPapelera();
}

async function historialDePapelera(f) {
  if (!f || f.carpeta) return;
  exp.espacio = f.espacio;
  await abrirHistorial(f.espacio, f.id);
}

/** V-04: el panel de la fila seleccionada. */
function pintarPanelPapelera() {
  const p = document.getElementById("panel-contenido");
  const f = pap.sel ? filaPapeleraPorId(pap.sel) : null;
  if (!f) {
    p.replaceChildren(el("p", { texto: "No hay nada seleccionado." }),
      el("p", { clase: "tenue", texto: "Selecciona un elemento de la papelera para ver de dónde es y si se puede recuperar." }));
    return;
  }
  const partes = [
    el("h2", { clase: "titulo-panel", texto: f.nombre }),
    el("p", { clase: "tenue", texto: f.carpeta ? "Carpeta" : "Archivo" }),
    linea("Ubicación original", el("span", { texto: [f.espacio_nombre, f.ubicacion].filter((x) => x).join(" › ") })),
    linea("Enviado", el("span", { texto: `${fecha(f.enviado_ms)} · ${f.por}` })),
    linea("Tamaño", el("span", { texto: tamano(f.tamano) })),
    f.carpeta ? linea("Dentro", el("span", { texto: cuantos(f.elementos, "elemento", "elementos") })) : null,
    linea("¿Se puede recuperar?", el("span", { texto: f.recuperable })),
  ];
  if (!f.restaurable) {
    partes.push(el("p", { clase: "panel-aviso", texto: `Se borró fuera de Atmosphere y su contenido no se conservó (los archivos multimedia y los de más de 50 MB no tienen copia previa). Búscalo en ${papeleraDelSistema()}.` }));
  } else if (f.no_recuperables) {
    partes.push(el("p", { clase: "panel-aviso", texto: `${cuantos(f.no_recuperables, "archivo de dentro no se puede recuperar", "archivos de dentro no se pueden recuperar")}: se borraron fuera de Atmosphere sin copia. Al restaurar, lo demás vuelve y ${f.no_recuperables === 1 ? "ese sigue" : "esos siguen"} en la papelera.` }));
  }
  partes.push(el("div", { clase: "acciones-panel" },
    f.restaurable ? boton("Restaurar", () => restaurarDePapelera(f), "primario") : null,
    f.carpeta ? null : boton("Ver historial", () => historialDePapelera(f), "secundario")));
  p.replaceChildren(...partes.filter((x) => x));
}

// Enviar a la papelera desde el explorador (Supr; A-06).

/** Lo seleccionado que se puede enviar a la papelera. */
function seleccionParaPapelera() {
  const f = seleccionOrganizable();
  return f ? [f.id] : [];
}

async function enviarAPapelera() {
  const ids = seleccionParaPapelera();
  if (!ids.length) return;
  const espacio = exp.espacio;
  try {
    const pe = await invocar("para_enviar", { espacio, ids });
    if (pe.confirmar) {
      const e = infoEspacio(espacio);
      const de = pe.desde || e?.nombre || "la carpeta compartida";
      const si = await confirmar("Enviar a la papelera",
        `Vas a enviar a la papelera ${cuantos(pe.elementos, "elemento", "elementos")} (${tamano(pe.bytes)}) de ${de}. Podrás recuperarlos desde la Papelera.`,
        "Enviar a la papelera");
      if (!si) return;
    }
    const hay = pe.protegidos;
    if (hay.length && !await confirmarProtegido(hay, "enviarlo a la papelera", "Enviar a la papelera")) return;
    const r = await invocar("enviar_a_papelera", { espacio, ids, protegidos: hay.length > 0 });
    exp.seleccion = null;
    await trasOrganizar(r, false);
  } catch (e) {
    mostrarFallo(String(e));
  }
}

// A-15: lo borrado fuera de Atmosphere que no se puede recuperar (agrupado).

const avisosA15 = new Map(); // espacio → último número visto

function revisarAvisosA15() {
  const nuevos = [];
  for (const e of exp.espacios) {
    const lista = e.vigilancia?.sin_recuperar || [];
    const visto = avisosA15.get(e.id) ?? 0;
    for (const a of lista) if (a.n > visto) nuevos.push(a);
    if (lista.length) avisosA15.set(e.id, Math.max(visto, ...lista.map((a) => a.n)));
  }
  if (!nuevos.length) return;
  const donde = papeleraDelSistema();
  let texto;
  if (nuevos.length === 1 && !nuevos[0].carpeta) {
    const nombre = nuevos[0].ruta.split("/").pop();
    texto = `${nombre} se ha eliminado fuera de Atmosphere. Búscalo en ${donde}.`;
  } else {
    const archivos = nuevos.reduce((s, a) => s + a.archivos, 0);
    texto = `Se han eliminado fuera de Atmosphere ${cuantos(archivos, "archivo que no se puede recuperar", "archivos que no se pueden recuperar")} desde aquí. Búscalos en ${donde}.`;
  }
  avisar(texto, { ms: 12000, importante: true, clave: "a15", acciones: [["Ver en la actividad", () => abrirActividad()]] });
}

// ── Disco desconectado o carpeta movida (HU-1.41; EE-08, A-17) ──────────────

function faltaCorta(e) {
  switch (e.falta?.tipo) {
    case "disco": return "Disco no encontrado";
    case "soltado": return "Disco soltado";
    case "movida": return "Ha cambiado de sitio";
    default: return "No encontrada";
  }
}

/** La zona central cuando la carpeta compartida no está: qué pasa y qué se puede hacer. */
function pintarFalta(e) {
  const f = e.falta;
  pintarRuta([]);
  document.getElementById("ruta").textContent = e.nombre;
  pintarNavegacion();
  document.getElementById("estado-elementos").textContent = "";
  const clave = `${e.id}/${f.tipo}/${f.ruta_nueva || ""}`;
  // No se repinta lo mismo en cada sondeo: el foco se quedaría sin sitio.
  if (document.querySelector(".falta")?.dataset.clave === clave) return;
  const mensaje = el("p", { attrs: { role: "status" } });
  const hacer = (b, que) => async () => {
    b().disabled = true;
    mensaje.className = "tenue";
    mensaje.textContent = "Buscando…";
    try {
      await que();
      mensaje.textContent = "Sigue sin aparecer.";
      await actualizarEspacios();
      actualizarAvisos();
      if (!infoEspacio(e.id)?.falta) ir(e.id, "", false);
    } catch (err) {
      mensaje.className = "mensaje-error";
      mensaje.textContent = String(err);
    }
    b().disabled = false;
  };
  const buscar = boton("Buscar otra vez", null, "secundario");
  buscar.addEventListener("click", hacer(() => buscar, () => invocar("buscar_carpetas")));
  const actualizar = f.ruta_nueva ? boton(f.tipo === "movida" ? "Actualizar la ruta" : "Usar esta carpeta", null, "primario") : null;
  actualizar?.addEventListener("click", hacer(() => actualizar, () => invocar("actualizar_ruta", { espacio: e.id })));
  const caja = el("div", { clase: "vacio-central falta", attrs: { "data-clave": clave } },
    el("h1", { texto: f.titulo }),
    el("p", { clase: "tenue", texto: f.texto }),
    el("div", { clase: "acciones-panel" }, actualizar, f.tipo === "soltado" ? null : buscar,
      boton("Quitar carpeta compartida…", () => quitarCarpetaCompartida(e.id), "secundario")),
    mensaje);
  document.getElementById("central").replaceChildren(caja);
  pintarPanel();
}

/** Si una carpeta deja de estar o vuelve, se ve al momento. */
function revisarFaltan() {
  const ahora = exp.espacios.map((e) => `${e.id}/${e.falta?.tipo || ""}/${e.falta?.ruta_nueva || ""}`).join("|");
  const antes = exp.marcaFaltan;
  exp.marcaFaltan = ahora;
  if (antes === undefined || antes === ahora) return;
  actualizarAvisos();
  actualizarEstado();
  const e = infoEspacio(exp.espacio);
  if (!e) return;
  const suya = ["explorador", "historial", "comparar", "pasado", "momentos", "carpeta"].includes(ventana.vista);
  const estaba = antes.split("|").some((x) => x.startsWith(`${e.id}//`));
  if (e.falta && suya) ir(e.id, "", false);
  else if (!e.falta && !estaba && ventana.vista === "explorador") ir(e.id, "", false);
}

// ── Aprobaciones y freno de seguridad (V-10; HU-1.39; A-16) ─────────────────

const apr = { espacio: "", datos: null, abiertas: new Map(), ocupada: null, error: null };
const frenosVistos = new Map(); // espacio → último evento del que ya se avisó

async function abrirAprobaciones(espacio = "") {
  apr.espacio = espacio || "";
  // El aviso que lleva aquí ya no hace falta.
  cerrarAviso("freno");
  ventana.vista = "aprobaciones";
  marcarLateral();
  document.getElementById("ruta").textContent = "Aprobaciones";
  pintarNavegacion();
  await cargarAprobaciones();
}

async function cargarAprobaciones() {
  try {
    apr.datos = await invocar("aprobaciones");
    apr.error = null;
    for (const k of [...apr.abiertas.keys()]) {
      const [espacio, evento] = k.split("/");
      apr.abiertas.set(k, await invocar("cambios_del_freno", { espacio, evento: Number(evento) }));
    }
  } catch (e) {
    apr.error = String(e);
  }
  pintarAprobaciones();
}

/** «Se han eliminado 150 archivos y modificado 12 en 2 minutos.» */
function resumenFreno(t) {
  const partes = [];
  if (t.eliminados) partes.push(`eliminado ${cuantos(t.eliminados, "archivo", "archivos")}`);
  if (t.modificados) partes.push(`modificado ${t.eliminados ? t.modificados.toLocaleString("es-ES") : cuantos(t.modificados, "archivo", "archivos")}`);
  const s = Math.max(1, Math.round((t.hasta_ms - t.desde_ms) / 1000));
  const tiempo = s >= 172800 ? cuantos(Math.round(s / 86400), "día", "días")
    : s >= 7200 ? cuantos(Math.round(s / 3600), "hora", "horas")
    : s >= 60 ? cuantos(Math.round(s / 60), "minuto", "minutos") : cuantos(s, "segundo", "segundos");
  return `Se han ${partes.join(" y ")} en ${tiempo}.`;
}

function tarjetaFreno(t) {
  const k = `${t.espacio}/${t.evento}`;
  const abierta = apr.abiertas.get(k);
  const activa = t.estado === "activo";
  const donde = t.origen === "disco" ? "fuera de Atmosphere" : "desde Atmosphere";
  const partes = [
    el("h3", { texto: `${activa ? "(!) " : ""}${t.carpeta} · ${fecha(t.desde_ms)} · ${donde}` }),
    el("p", { texto: resumenFreno(t) }),
  ];
  if (!activa) {
    partes.push(el("p", { clase: "tenue", texto: t.estado === "aceptado" ? `Aceptado · ${fecha(t.decidido_ms)}`
      : `Restaurado · ${fecha(t.decidido_ms)} (${cuantos(t.recuperados ?? 0, "recuperado", "recuperados")}, ${cuantos(t.no_recuperables ?? 0, "no recuperable", "no recuperables")})` }));
  }
  const ocupada = apr.ocupada === k;
  const acciones = [boton(abierta ? "Ocultar los cambios" : "Ver los cambios", () => verCambiosFreno(t), "secundario", { attrs: { "aria-expanded": String(!!abierta) } })];
  if (activa) {
    if (t.eliminados) acciones.push(boton(ocupada ? "Restaurando…" : "Restaurar lo eliminado…", () => restaurarFreno(t), "primario", { disabled: !!apr.ocupada }));
    acciones.push(boton("Entendido", () => aceptarFreno(t), "secundario", { disabled: !!apr.ocupada }));
  }
  partes.push(el("div", { clase: "acciones-panel" }, ...acciones));
  if (abierta) partes.push(tablaFreno(abierta));
  return el("section", { clase: `apr-tarjeta${activa ? " activa" : ""}`, attrs: { "data-evento": k, "aria-label": `Freno de seguridad en ${t.carpeta}` } }, ...partes);
}

function tablaFreno(c) {
  const palabra = (f) => {
    if (f.tipo === "eliminado") return f.vivo ? "Ya está en la carpeta" : f.recuperable ? "Sí" : `No: no había copia. Búscalo en ${papeleraDelSistema()}`;
    return f.recuperable ? "Sí, en su historial" : "No: la versión anterior no se guardó";
  };
  return el("div", { clase: "tabla-simple apr-cambios", attrs: { role: "table", "aria-label": "Cambios" } },
    el("div", { clase: "ts-fila cabecera", attrs: { role: "row" } }, ...["Archivo", "Cambio", "¿Se puede recuperar?"].map((t) => el("span", { texto: t, attrs: { role: "columnheader" } }))),
    ...c.filas.map((f) => el("div", { clase: "ts-fila", attrs: { role: "row" } },
      el("span", { clase: "ruta-larga", texto: f.ruta, title: f.ruta, attrs: { role: "cell" } }),
      el("span", { texto: f.tipo === "eliminado" ? "Eliminado" : "Modificado", attrs: { role: "cell" } }),
      el("span", { clase: f.recuperable || (f.tipo === "eliminado" && f.vivo) ? "" : "marca-aviso", texto: palabra(f), attrs: { role: "cell" } }))),
    c.total > c.filas.length ? el("p", { clase: "tenue", texto: `y ${(c.total - c.filas.length).toLocaleString("es-ES")} más` }) : null);
}

function pintarAprobaciones() {
  if (ventana.vista !== "aprobaciones") return;
  const carpeta = el("select", { attrs: { "aria-label": "Carpeta compartida" } },
    el("option", { texto: "Todas las carpetas compartidas", attrs: { value: "" } }),
    ...exp.espacios.map((x) => el("option", { texto: x.nombre, attrs: { value: x.id } })));
  carpeta.value = apr.espacio;
  carpeta.addEventListener("change", () => abrirAprobaciones(carpeta.value));
  const partes = [cabeceraVista("Aprobaciones", "Freno de seguridad: muchos archivos borrados o modificados seguidos"),
    el("div", { clase: "act-filtros" }, carpeta)];
  const d = apr.datos;
  if (apr.error) partes.push(el("p", { clase: "mensaje-error relleno", texto: apr.error }));
  else if (d) {
    const mias = (v) => v.filter((t) => !apr.espacio || t.espacio === apr.espacio);
    const [pendientes, resueltas] = [mias(d.pendientes), mias(d.resueltas)];
    if (!d.numero) {
      partes.push(el("p", { clase: "relleno" }, el("span", { clase: "marca-aviso", texto: "(!) El freno está desactivado. " }),
        boton("Cambiarlo en Ajustes", () => abrirAjustes("proteccion"), "boton-texto")));
    }
    if (!pendientes.length) partes.push(el("p", { clase: "relleno tenue", texto: "Nada espera tu decisión." }));
    partes.push(...pendientes.map(tarjetaFreno));
    if (resueltas.length) {
      const des = el("details", { clase: "apr-resueltas" }, el("summary", { texto: `Resueltas (${resueltas.length})` }), ...resueltas.map(tarjetaFreno));
      des.open = !!apr.verResueltas;
      des.addEventListener("toggle", () => { apr.verResueltas = des.open; });
      partes.push(des);
    }
  }
  document.getElementById("central").replaceChildren(el("div", { clase: "aprobaciones" }, ...partes));
}

async function verCambiosFreno(t) {
  const k = `${t.espacio}/${t.evento}`;
  if (apr.abiertas.has(k)) apr.abiertas.delete(k);
  else {
    try {
      apr.abiertas.set(k, await invocar("cambios_del_freno", { espacio: t.espacio, evento: t.evento }));
    } catch (e) {
      mostrarFallo(String(e));
      return;
    }
  }
  pintarAprobaciones();
}

async function aceptarFreno(t) {
  try {
    await invocar("aceptar_freno", { espacio: t.espacio, evento: t.evento });
    apr.abiertas.delete(`${t.espacio}/${t.evento}`);
  } catch (e) {
    mostrarFallo(String(e));
  }
  await actualizarEspacios();
  actualizarEstado();
  await cargarAprobaciones();
}

async function restaurarFreno(t) {
  let c;
  try {
    c = await invocar("cambios_del_freno", { espacio: t.espacio, evento: t.evento });
  } catch (e) {
    mostrarFallo(String(e));
    return;
  }
  const si = await elegirEn("Restaurar lo eliminado", [
    el("p", { texto: c.por_recuperar ? `Volverán a su sitio ${cuantos(c.por_recuperar, "archivo", "archivos")}.` : "No hay nada que se pueda recuperar desde Atmosphere." }),
    c.no_recuperables ? el("p", { clase: "marca-aviso", texto: `${cuantos(c.no_recuperables, "archivo no se puede recuperar", "archivos no se pueden recuperar")}: no había copia. Búscalos en ${papeleraDelSistema()}.` }) : null,
    t.modificados ? el("p", { clase: "tenue", texto: "Lo modificado se queda como está. Para volver atrás, usa el historial de cada archivo." }) : null,
  ].filter((x) => x), c.por_recuperar ? [[null, "Cancelar"], [true, "Restaurar", "primario"]] : [[null, "Cerrar", "primario"]]);
  if (!si) return;
  apr.ocupada = `${t.espacio}/${t.evento}`;
  pintarAprobaciones();
  setTimeout(actualizarEspacios, 300);
  try {
    const r = await invocar("restaurar_freno", { espacio: t.espacio, evento: t.evento });
    apr.ocupada = null;
    if (r.lista.length || r.error) {
      dialogo("Restaurar lo eliminado", ...[el("p", { texto: `${r.aviso}.` }),
        r.error ? el("p", { clase: "mensaje-error", texto: `Algo no se ha podido restaurar: ${r.error} Puedes volver a intentarlo.` }) : null,
        ...(r.lista.length ? [el("p", { texto: `No se han recuperado (búscalos en ${papeleraDelSistema()}):` }), listaCorta(r.lista, r.no_recuperables, 100)] : [])].filter((x) => x));
    } else notificar(r.aviso);
  } catch (e) {
    apr.ocupada = null;
    mostrarFallo(String(e));
  }
  await actualizarEspacios();
  actualizarEstado();
  await cargarAprobaciones();
}

/** A-16 cuando salta uno nuevo. */
function revisarFreno() {
  const n = exp.espacios.reduce((s, e) => s + (e.freno?.pendientes || 0), 0);
  const nuevos = exp.espacios.filter((e) => e.freno?.pendientes && e.freno.ultimo > (frenosVistos.get(e.id) ?? 0));
  for (const e of nuevos) frenosVistos.set(e.id, e.freno.ultimo);
  if (ventana.vista === "aprobaciones" && !apr.ocupada && (nuevos.length || exp.marcaFreno !== n || n)) cargarAprobaciones();
  if (exp.marcaFreno !== n) actualizarEstado();
  exp.marcaFreno = n;
  if (!nuevos.length || ventana.vista === "aprobaciones") return;
  avisar(`Freno de seguridad en ${nuevos.map((e) => e.nombre).join(" y ")}: se han eliminado o cambiado muchos archivos seguidos. Revisa si es lo que querías.`,
    { ms: 20000, importante: true, clave: "freno", acciones: [["Revisar", () => abrirAprobaciones(nuevos.length === 1 ? nuevos[0].id : "")]] });
}

// ── Arranque ───────────────────────────────────────────────────────────────

/** La carpeta donde se estaba, o la compartida entera si mientras tanto se ha borrado. */
async function sigueAhi(espacio, carpeta) {
  if (!carpeta) return "";
  try {
    return (await invocar("ubicar", { espacio, id: carpeta })).ruta !== null ? carpeta : "";
  } catch {
    return "";
  }
}

async function arrancar() {
  if (!window.__TAURI__) {
    mostrarFallo("Esta página solo funciona dentro de la app de Atmosphere.");
    return;
  }
  pintarMenus();
  prepararSeparadores();
  document.addEventListener("keydown", atajos);
  document.addEventListener("click", () => cerrarMenus());
  // El menú de la vista web (Atrás, Recargar…) no pinta nada aquí; en los campos, sí el suyo.
  document.addEventListener("contextmenu", (ev) => {
    cerrarMenus();
    if (!(ev.target instanceof HTMLInputElement || ev.target instanceof HTMLTextAreaElement)) ev.preventDefault();
  });
  window.addEventListener("blur", () => cerrarContextual(false));
  window.addEventListener("resize", () => cerrarContextual(false));
  document.addEventListener("pointermove", moverArrastre);
  document.addEventListener("pointerup", soltarArrastre);
  document.addEventListener("pointercancel", acabarArrastre);
  document.getElementById("ir-ajustes").addEventListener("click", () => abrirAjustes("estado"));
  document.getElementById("pie-estado").addEventListener("click", () => abrirAjustes("estado"));
  document.getElementById("asistente-cerrar").addEventListener("click", salir);
  document.getElementById("dialogo-cerrar").addEventListener("click", cerrarDialogo);
  document.getElementById("anadir-carpeta").addEventListener("click", () => abrirCrear());
  document.getElementById("crear-cerrar").addEventListener("click", cancelarCrear);
  document.getElementById("nav-atras").addEventListener("click", atras);
  document.getElementById("nav-adelante").addEventListener("click", adelante);
  document.getElementById("nav-subir").addEventListener("click", subir);
  document.getElementById("ir-tareas").addEventListener("click", () => abrirTareas());
  document.getElementById("ir-actividad").addEventListener("click", () => abrirActividad());
  document.getElementById("ir-aprobaciones").addEventListener("click", () => abrirAprobaciones());
  document.getElementById("ir-papelera").addEventListener("click", () => abrirPapelera());
  document.getElementById("indicador-tareas").addEventListener("click", () => abrirTareas());
  document.getElementById("estado-tarea").addEventListener("click", () => abrirTareas());
  document.getElementById("indicador-aprobaciones").addEventListener("click", () => abrirAprobaciones());
  const buscador = document.getElementById("buscar");
  buscador.addEventListener("input", alEscribirBusqueda);
  buscador.addEventListener("keydown", (ev) => {
    if (ev.key === "Escape") {
      ev.preventDefault();
      ev.stopPropagation();
      dejarDeBuscar();
    } else if (ev.key === "Enter") {
      ev.preventDefault();
      buscarAhora();
    } else if (ev.key === "ArrowDown" && exp.busca?.filas?.length) {
      ev.preventDefault();
      document.querySelector(".lista")?.focus({ preventScroll: true });
      seleccionar(exp.busca.filas[0].id);
    }
  });
  document.getElementById("estado-ocupacion").addEventListener("click", () => {
    if (exp.espacio) { exp.seleccion = null; ir(exp.espacio, "", true); }
  });
  try {
    const inicio = await invocar("inicio");
    asistente.nombrePropuesto = inicio.nombre_propuesto;
    if (inicio.error && inicio.paso !== "terminado") {
      // Sin datos del equipo no se puede ni empezar el asistente.
      mostrarFallo(inicio.error);
    }
    const v = await invocar("volver");
    ventana.reabierta = v.reabierta;
    if (v.espacio) Object.assign(exp, { espacio: v.espacio, carpeta: await sigueAhi(v.espacio, v.carpeta) });
    await mostrarPaso(inicio.paso);
    if (v.ir) irDesdeAviso(v.ir, v.ir_espacio);
    if (inicio.paso === "terminado") decirCierrePorInactividad();
  } catch (e) {
    mostrarFallo(`El núcleo no respondió: ${e}`);
  }
}

window.addEventListener("DOMContentLoaded", arrancar);
