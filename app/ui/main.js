// Atmosphere · ventana principal (HU-1.01), asistente del primer arranque (HU-1.02) y
// Ajustes y estado (HU-1.03). INTERFAZ 2, V-01, V-02, V-11, V-13 y V-15.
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

function cerrarDialogo() {
  document.getElementById("dialogo").hidden = true;
}

// ── Estado de la ventana ───────────────────────────────────────────────────

const ventana = {
  vista: "explorador",   // "explorador" o "ajustes"
  seccion: "estado",     // sección de Ajustes y estado
  panel: true,
  lateral: true,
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

async function salir() {
  try {
    await invocar("salir");
  } catch (e) {
    mostrarFallo(`No se pudo cerrar: ${e}`);
  }
}

// ── Menús (INTERFAZ 2.2) ───────────────────────────────────────────────────
// Cada entrada: [texto, atajo, acción]. Sin acción, deshabilitada. `PROX` marca las de
// fases futuras, que llevan «(próximamente)»; las de la fase 1 que aún no se han hecho se
// muestran deshabilitadas sin más.

const PROX = "prox";
const SEP = null;

function definicionMenus() {
  const marca = (activo) => (activo ? "✓ " : "");
  return [
    ["Archivo", [
      ["Añadir carpeta compartida…", "Ctrl+Mayús+O"],
      ["Añadir archivos…", "Ctrl+U"],
      ["Nueva carpeta", "Ctrl+Mayús+N"],
      SEP,
      ["Abrir", "Intro"],
      ["Abrir para editar", "Ctrl+Intro", PROX],
      ["Mostrar en el Explorador", "Ctrl+Mayús+E"],
      SEP,
      ["Descargar una copia…", "", PROX],
      ["Guardar una copia de esta versión…", ""],
      SEP,
      ["Ajustes y estado", "Ctrl+,", () => abrirAjustes()],
      ["Cerrar ventana", "Ctrl+W", salir],
      ["Salir de Atmosphere", "Ctrl+Q", salir],
    ]],
    ["Editar", [
      ["Deshacer", "Ctrl+Z"],
      SEP,
      ["Renombrar", "F2"],
      ["Mover a…", "Ctrl+Mayús+M"],
      ["Enviar a la papelera", "Supr"],
      SEP,
      ["Proteger / Quitar protección", ""],
      SEP,
      ["Seleccionar todo", "Ctrl+A"],
      ["Buscar", "Ctrl+F"],
    ]],
    ["Ver", [
      [`${marca(ventana.panel)}Mostrar panel de detalles`, "Ctrl+I", alternarPanel],
      [`${marca(ventana.lateral)}Mostrar barra lateral`, "Ctrl+B", alternarLateral],
      SEP,
      ["Columnas…", ""],
      ["Ordenar por ▸", ""],
      ["Mostrar elementos ignorados", ""],
      SEP,
      ["Ver como estaba…", "Ctrl+Mayús+H"],
      SEP,
      ["Actualizar", "F5"],
      ["Tamaño del texto ▸", ""],
    ]],
    ["Carpeta", [
      ["Ajustes de la carpeta compartida…", ""],
      ["Compartir con…", "", PROX],
      SEP,
      ["Ver como estaba…", ""],
      ["Comparar dos momentos…", ""],
      SEP,
      ["Papelera de esta carpeta", ""],
      ["Actividad de esta carpeta", ""],
      ["Aprobaciones de esta carpeta", ""],
      SEP,
      ["Analizar de nuevo", ""],
      ["Quitar carpeta compartida…", ""],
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
      ["Aprobaciones", "Ctrl+Mayús+A"],
      ["Tareas y transferencias", "Ctrl+J"],
      ["Actividad", "Ctrl+Mayús+L"],
      ["Papelera", "Ctrl+Mayús+Supr"],
      SEP,
      ["Siguiente carpeta compartida", "Ctrl+Av Pág"],
      ["Carpeta compartida anterior", "Ctrl+Re Pág"],
    ]],
    ["Ayuda", [
      ["Guía rápida", ""],
      ["Qué se puede perder y qué no", ""],
      ["Atajos de teclado", "F1"],
      SEP,
      ["Buscar actualizaciones", "", PROX],
      ["Acerca de Atmosphere", "", acercaDe],
    ]],
  ];
}

let menuAbierto = null;

function cerrarMenus() {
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

function pintarMenus() {
  const barra = document.getElementById("menus");
  const abierto = menuAbierto ? menuAbierto.dataset.nombre : null;
  barra.replaceChildren();
  for (const [nombre, entradas] of definicionMenus()) {
    const lista = el("div", { clase: "menu-lista", attrs: { role: "menu" } });
    for (const e of entradas) {
      if (e === SEP) {
        lista.append(el("hr"));
        continue;
      }
      const [texto, atajo, accion] = e;
      const prox = accion === PROX;
      const ejecutable = typeof accion === "function";
      const b = el(
        "button",
        {
          type: "button",
          disabled: !ejecutable,
          attrs: { role: "menuitem" },
          title: ejecutable ? "" : prox ? "Llega en una fase posterior" : "Llega en un set posterior de la fase 1",
          on: ejecutable ? { click: () => { cerrarMenus(); accion(); } } : {},
        },
        el("span", { texto: prox ? `${texto} (próximamente)` : texto }),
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

// ── Atajos de teclado (INTERFAZ 2.5) ───────────────────────────────────────

function atajos(ev) {
  if (!document.getElementById("asistente").hidden) return;
  if (ev.key === "Escape") {
    if (menuAbierto) {
      const cabeza = menuAbierto.firstChild;
      cerrarMenus();
      cabeza.focus();
    } else if (!document.getElementById("dialogo").hidden) {
      cerrarDialogo();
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
    w: salir,
    1: abrirExplorador,
  };
  const accion = !ev.shiftKey ? acciones[tecla] : undefined;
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
  document.getElementById("ir-ajustes").classList.toggle("activo", ventana.vista === "ajustes");
}

/** V-01 sin carpetas compartidas: el estado vacío (HU-1.01). */
function abrirExplorador() {
  ventana.vista = "explorador";
  marcarLateral();
  document.getElementById("ruta").textContent = "Ninguna carpeta abierta";
  document.getElementById("central").replaceChildren(
    el("div", { clase: "vacio-central" },
      el("h1", { texto: "Todavía no hay carpetas compartidas" }),
      el("p", {
        clase: "tenue",
        texto: "Una carpeta compartida guarda el historial de todo lo que cambia dentro. Tus archivos se quedan donde están.",
      }),
      boton("Crear la primera carpeta compartida…", null, "primario", {
        disabled: true,
        title: "Llega en el set B de la fase 1",
      }),
    ),
  );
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
  const secciones = [
    ["estado", "Estado"],
    ["este_equipo", "Este equipo"],
    ["cache", "Caché y enviados", true],
    ["actualizaciones", "Actualizaciones", true],
    ["general", "General"],
    ["integracion", "Integración", true],
  ];
  const lista = el("nav", { clase: "ajustes-secciones", attrs: { "aria-label": "Secciones" } },
    el("h1", { texto: "Ajustes y estado" }));
  for (const [id, nombre, prox] of secciones) {
    const b = el("button", {
      type: "button",
      clase: `enlace-lateral${ventana.seccion === id ? " activo" : ""}`,
      texto: prox ? `${nombre} (próximamente)` : nombre,
      disabled: Boolean(prox),
      on: { click: () => abrirAjustes(id) },
    });
    lista.append(b);
  }
  const contenido = el("section", { clase: "ajustes-contenido" });
  if (ventana.seccion === "este_equipo") pintarEsteEquipo(contenido, datos);
  else if (ventana.seccion === "general") pintarGeneral(contenido);
  else pintarEstado(contenido, datos);
  central.replaceChildren(el("div", { clase: "ajustes" }, lista, contenido));
}

/** Lo que necesita atención (V-13-E01): discos sin cifrar y errores. */
function problemas(datos) {
  const lista = [];
  if (datos.error) lista.push(datos.error);
  for (const v of datos.volumenes) {
    if (v.cifrado === "sin_cifrar") lista.push(`El disco ${v.raiz} no está cifrado.`);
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
  // E02 Cifrado del disco
  c.append(el("h2", { texto: "Cifrado del disco" }));
  for (const v of datos.volumenes) {
    let valor;
    if (v.cifrado === "activado") {
      valor = [el("span", { texto: "BitLocker activado " }), el("span", { clase: "marca-bien", texto: "✓" })];
    } else if (v.cifrado === "sin_cifrar") {
      valor = [
        el("span", { texto: "Sin cifrar " }),
        el("span", { clase: "marca-aviso", texto: "(!) " }),
        boton("Cómo activarlo", ayudaCifrado, "boton-texto"),
      ];
    } else {
      valor = [el("span", { clase: "tenue", texto: "No se puede comprobar" })];
    }
    c.append(linea(`${v.raiz} (disco del sistema)`, ...valor));
  }
  // E03 Espacio libre
  c.append(el("h2", { texto: "Espacio libre" }));
  for (const v of datos.volumenes) {
    c.append(linea(v.raiz, el("span", {
      texto: v.libre === null ? "No se puede comprobar" : `${tamano(v.libre)} libres de ${tamano(v.total)}`,
    })));
  }
  // E04 Espacio por carpeta compartida
  c.append(el("h2", { texto: "Espacio que ocupa cada carpeta compartida" }));
  c.append(el("p", { clase: "tenue", texto: "Todavía no hay carpetas compartidas." }));
  // E05 Registro
  c.append(el("h2", { texto: "Registro" }));
  c.append(el("p", { clase: "proximamente", texto: "La comprobación del registro llega con el registro de actividad." }));
  // E06 y E07
  c.append(el("h2", { clase: "proximamente", texto: "Integridad del historial (próximamente)" }));
  c.append(el("h2", { texto: "Copias de seguridad" }));
  c.append(el("p", {
    texto: "Atmosphere no protege de que se rompa el disco. Haz copias de tus carpetas compartidas y de la carpeta .atmosphere de su disco en otro disco.",
  }));
}

function pintarEsteEquipo(c, datos) {
  c.append(el("h2", { texto: "Este equipo" }));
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
      linea("", el("span", { clase: "proximamente", texto: "Con un equipo siempre encendido (próximamente)" })),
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

function pintarGeneral(c) {
  c.append(el("h2", { texto: "General" }));
  const opciones = [
    "Abrir Atmosphere al iniciar Windows",
    "Al cerrar la ventana, seguir funcionando en segundo plano",
    "Notificaciones del sistema",
  ];
  for (const o of opciones) {
    c.append(el("label", { clase: "interruptor" },
      el("input", { type: "checkbox", disabled: true }), el("span", { texto: o })));
  }
  c.append(
    linea("Tamaño del texto", el("span", { clase: "proximamente", texto: "Normal" })),
    linea("Avisos que ocultaste", el("span", { clase: "proximamente", texto: "Ninguno" })),
    el("p", { clase: "proximamente", texto: "Estos ajustes se activan en sets posteriores de la fase 1." }),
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
    partes.push(boton(`y ${avisos.length - 1} avisos más`, () => abrirAjustes("estado"), "boton-texto"));
  }
  if (a.ayuda_cifrado) partes.push(boton("Cómo activarlo", ayudaCifrado));
  if (a.posponer) {
    partes.push(boton("Recordármelo más tarde", async () => {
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
    const v = d.volumenes[0];
    document.getElementById("estado-espacio").textContent =
      v && v.libre !== null ? `${v.raiz} ${tamano(v.libre)} libres` : "";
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
  if (paso === "terminado") {
    terminarAsistente();
    return;
  }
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
    boton("Añadir carpeta compartida…", null, "secundario", { disabled: true, title: "Llega en el set B de la fase 1" }),
    boton("Lo haré después", () => irAPaso("terminado"), "primario"),
  ]);
}

function terminarAsistente() {
  document.getElementById("asistente").hidden = true;
  document.getElementById("app").hidden = false;
  abrirExplorador();
  actualizarAvisos();
  actualizarEstado();
}

// ── Arranque ───────────────────────────────────────────────────────────────

async function arrancar() {
  if (!window.__TAURI__) {
    mostrarFallo("Esta página solo funciona dentro de la app de Atmosphere.");
    return;
  }
  pintarMenus();
  prepararSeparadores();
  document.addEventListener("keydown", atajos);
  document.addEventListener("click", () => cerrarMenus());
  document.getElementById("ir-ajustes").addEventListener("click", () => abrirAjustes("estado"));
  document.getElementById("pie-estado").addEventListener("click", () => abrirAjustes("estado"));
  document.getElementById("asistente-cerrar").addEventListener("click", salir);
  document.getElementById("dialogo-cerrar").addEventListener("click", cerrarDialogo);
  try {
    const inicio = await invocar("inicio");
    asistente.nombrePropuesto = inicio.nombre_propuesto;
    if (inicio.error && inicio.paso !== "terminado") {
      // Sin datos del equipo no se puede ni empezar el asistente.
      mostrarFallo(inicio.error);
    }
    mostrarPaso(inicio.paso);
  } catch (e) {
    mostrarFallo(`El núcleo no respondió: ${e}`);
  }
}

window.addEventListener("DOMContentLoaded", arrancar);
