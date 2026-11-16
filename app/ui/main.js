// Pide los datos al núcleo con el comando `cmd_info_nucleo` y los pinta en la tabla.
"use strict";

function fila(etiqueta, valor) {
  const tr = document.createElement("tr");
  const a = document.createElement("td");
  const b = document.createElement("td");
  a.textContent = etiqueta;
  b.textContent = valor;
  tr.append(a, b);
  return tr;
}

async function cargar() {
  const cuerpo = document.getElementById("datos");
  try {
    const info = await window.__TAURI__.core.invoke("cmd_info_nucleo");
    const filas = [fila("Versión de la app", info.version_app), fila("SQLite incluido", info.version_sqlite)];
    for (const e of info.esquemas) {
      filas.push(fila(`Esquema de ${e.base}.sqlite`, `versión ${e.version}`));
    }
    filas.push(fila("Desde el arranque hasta esta respuesta", `${info.ms_desde_arranque} ms`));
    cuerpo.replaceChildren(...filas);
  } catch (e) {
    cuerpo.replaceChildren();
    const p = document.getElementById("error");
    p.textContent = `El núcleo no respondió: ${e}`;
    p.hidden = false;
  }
}

window.addEventListener("DOMContentLoaded", cargar);
