#!/usr/bin/env python3
"""Genera el tablero de avance de Atmosphere a partir de las historias.

Uso:    python tablero.py            (desde docs/backlog/)
Lee:    historias/**/*.md            (cabecera entre líneas '---')
Escribe TABLERO.md y tablero.html    (no los edites a mano: se regeneran)
        y el bloque de estado del README.md de la raíz, entre las marcas
        <!-- estado:inicio --> y <!-- estado:fin --> (el resto del README no se toca).
        Los sets salen de planes/FASE-n.md: título "### Set X — Nombre" y filas
        "| **Estado** | hecho |" y "| **Tareas** | TT-0.05 ... |".

No necesita instalar nada: solo Python 3.8 o posterior.
"""
import json, re, sys, html
from pathlib import Path
from datetime import date

AQUI = Path(__file__).resolve().parent
ESTADOS = ["pendiente", "en_curso", "en_revision", "hecha", "bloqueada"]
NOMBRE_ESTADO = {"pendiente": "Pendiente", "en_curso": "En curso", "en_revision": "En revisión",
                 "hecha": "Hecha", "bloqueada": "Bloqueada"}
PUNTOS = {"S": 1, "M": 2, "L": 3}
NOMBRE_FASE = {"0": "Cimientos", "1": "Motor local (Windows)", "2": "Identidad y enlace",
               "3": "Lectura remota", "4": "Escritura remota", "5": "Endurecimiento"}


def leer_historia(ruta):
    texto = ruta.read_text(encoding="utf-8")
    m = re.match(r"---\n(.*?)\n---\n", texto, re.S)
    if not m:
        raise ValueError(f"{ruta}: falta la cabecera entre '---'")
    datos = {}
    for linea in m.group(1).splitlines():
        if not linea.strip() or linea.startswith("#"):
            continue
        clave, _, valor = linea.partition(":")
        valor = valor.strip()
        if valor.startswith("[") and valor.endswith("]"):
            valor = [v.strip() for v in valor[1:-1].split(",") if v.strip()]
        datos[clave.strip()] = valor
    datos["archivo"] = ruta.relative_to(AQUI).as_posix()
    return datos


def cargar():
    historias, errores = [], []
    for ruta in sorted((AQUI / "historias").rglob("*.md")):
        try:
            h = leer_historia(ruta)
        except ValueError as e:
            errores.append(str(e)); continue
        for campo in ("id", "titulo", "fase", "epica", "tamano", "estado"):
            if campo not in h:
                errores.append(f"{h['archivo']}: falta el campo '{campo}'")
        if h.get("estado") not in ESTADOS:
            errores.append(f"{h.get('id', ruta.name)}: estado '{h.get('estado')}' no válido ({', '.join(ESTADOS)})")
            h["estado"] = "pendiente"
        if h.get("tamano") not in PUNTOS:
            errores.append(f"{h.get('id', ruta.name)}: tamaño '{h.get('tamano')}' no válido (S, M o L)")
            h["tamano"] = "M"
        h.setdefault("depende_de", [])
        if isinstance(h["depende_de"], str):
            h["depende_de"] = [h["depende_de"]] if h["depende_de"] else []
        h["puntos"] = PUNTOS[h["tamano"]]
        historias.append(h)
    ids = {h["id"] for h in historias}
    if len(ids) != len(historias):
        errores.append("hay identificadores de historia repetidos")
    for h in historias:
        for d in h["depende_de"]:
            if d not in ids:
                errores.append(f"{h['id']}: depende de {d}, que no existe")
    # ciclos de dependencias
    por_id = {h["id"]: h for h in historias}
    visto, en_pila = set(), set()
    def visita(i):
        if i in en_pila:
            errores.append(f"dependencia circular que pasa por {i}"); return
        if i in visto or i not in por_id:
            return
        en_pila.add(i)
        for d in por_id[i]["depende_de"]:
            visita(d)
        en_pila.discard(i); visto.add(i)
    for i in por_id:
        visita(i)
    hechas = {h["id"] for h in historias if h["estado"] == "hecha"}
    for h in historias:
        h["lista"] = h["estado"] == "pendiente" and all(d in hechas for d in h["depende_de"])
    return historias, sorted(set(errores))


def clave_orden(h):
    return [int(x) if x.isdigit() else x for x in re.split(r"[-.]", h["id"])]


def resumen(grupo):
    total = sum(h["puntos"] for h in grupo)
    hecho = sum(h["puntos"] for h in grupo if h["estado"] == "hecha")
    return {"historias": len(grupo), "hechas": sum(h["estado"] == "hecha" for h in grupo),
            "puntos": total, "puntos_hechos": hecho, "pct": round(100 * hecho / total) if total else 0}


def barra(pct, ancho=20):
    llenos = round(ancho * pct / 100)
    return "█" * llenos + "░" * (ancho - llenos)


def escribir_md(historias, errores):
    g = resumen(historias)
    L = ["# Atmosphere — Tablero de avance", "",
         f"Generado el {date.today().isoformat()} con `python tablero.py`. **No edites este archivo a mano.**",
         "Versión visual: [tablero.html](tablero.html). Cómo se usa: [README.md](README.md).", "",
         f"## Avance global: {g['pct']} %", "",
         f"`{barra(g['pct'], 40)}` {g['puntos_hechos']} de {g['puntos']} puntos · {g['hechas']} de {g['historias']} historias", ""]
    if errores:
        L += ["## ⚠ Problemas en el backlog", ""] + [f"- {e}" for e in errores] + [""]
    L += ["## Por fase", "", "| Fase | Historias | Hechas | Puntos | Avance |", "|---|---|---|---|---|"]
    for f in sorted({h["fase"] for h in historias}):
        r = resumen([h for h in historias if h["fase"] == f])
        L.append(f"| {f} · {NOMBRE_FASE.get(f, '')} | {r['historias']} | {r['hechas']} | {r['puntos_hechos']}/{r['puntos']} | `{barra(r['pct'])}` {r['pct']} % |")
    L += ["", "Las fases 6 (nodo 24/7) y 7 (iPhone e integración con el sistema) están pendientes de desglosar y no cuentan en el avance.", "",
          "## Por épica", "", "| Épica | Historias | Hechas | Avance |", "|---|---|---|---|"]
    for e in sorted({h["epica"] for h in historias}, key=lambda s: [int(x) if x.isdigit() else x for x in re.split(r"[E. ]", s.split(" ")[0]) if x]):
        r = resumen([h for h in historias if h["epica"] == e])
        L.append(f"| {e} | {r['historias']} | {r['hechas']} | `{barra(r['pct'], 10)}` {r['pct']} % |")
    def lista(titulo, sel, vacio):
        L.extend(["", f"## {titulo}", ""])
        fil = sorted(sel, key=clave_orden)
        if not fil:
            L.append(vacio); return
        L.extend(["| Historia | Título | Tamaño | Épica |", "|---|---|---|---|"])
        for h in fil:
            L.append(f"| [{h['id']}]({h['archivo']}) | {h['titulo']} | {h['tamano']} | {h['epica']} |")
    lista("En curso", [h for h in historias if h["estado"] == "en_curso"], "Ninguna.")
    lista("En revisión", [h for h in historias if h["estado"] == "en_revision"], "Ninguna.")
    lista("Bloqueadas", [h for h in historias if h["estado"] == "bloqueada"], "Ninguna.")
    lista("Listas para empezar", [h for h in historias if h["lista"]],
          "Ninguna: todo lo pendiente depende de historias sin terminar.")
    L.append(""); L.append("Una historia está lista cuando está pendiente y todas las historias de las que depende están hechas.")
    L += ["", "## Orden sugerido", "",
          "Dentro de cada fase, en un orden que respeta todas las dependencias. Seguirlo de arriba abajo nunca deja una historia esperando a otra.", ""]
    por_id = {h["id"]: h for h in historias}
    for f in sorted({h["fase"] for h in historias}):
        puestas, orden = set(), []
        pend = sorted([h for h in historias if h["fase"] == f], key=clave_orden)
        while pend:
            libres = [h for h in pend if all(d in puestas or d not in por_id or por_id[d]["fase"] != f for d in h["depende_de"])]
            if not libres:
                libres = pend[:1]
            h = libres[0]; orden.append(h); puestas.add(h["id"]); pend.remove(h)
        L.append(f"**Fase {f} · {NOMBRE_FASE.get(f, '')}**")
        L.append("")
        for n, h in enumerate(orden, 1):
            marca = "x" if h["estado"] == "hecha" else " "
            L.append(f"{n}. [{marca}] [{h['id']}]({h['archivo']}) {h['titulo']} ({h['tamano']})")
        L.append("")
    L += ["## Todas las historias", "", "| Historia | Título | Fase | Tamaño | Estado | Depende de |", "|---|---|---|---|---|---|"]
    for h in sorted(historias, key=clave_orden):
        L.append(f"| [{h['id']}]({h['archivo']}) | {h['titulo']} | {h['fase']} | {h['tamano']} | {NOMBRE_ESTADO[h['estado']]} | {', '.join(h['depende_de']) or '—'} |")
    (AQUI / "TABLERO.md").write_text("\n".join(L) + "\n", encoding="utf-8")


PLANTILLA = r"""<!DOCTYPE html>
<html lang="es"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Atmosphere — Tablero</title>
<style>
:root{--fondo:#f6f7f9;--panel:#fff;--texto:#1c2330;--suave:#5d6878;--borde:#dfe3ea;--acento:#2f6fed;--ok:#1f9d55;--aviso:#c27803;--mal:#c53030;--pista:#e6e9ef}
@media (prefers-color-scheme:dark){:root{--fondo:#12161c;--panel:#1b212b;--texto:#e7ebf2;--suave:#9aa6b8;--borde:#2c3442;--acento:#6c9bff;--ok:#4cc38a;--aviso:#e0a23b;--mal:#f07a7a;--pista:#2a313d}}
*{box-sizing:border-box}body{margin:0;font:15px/1.45 system-ui,-apple-system,"Segoe UI",sans-serif;background:var(--fondo);color:var(--texto)}
header{padding:20px 24px 8px}h1{font-size:20px;margin:0 0 4px}.sub{color:var(--suave);font-size:13px}
.global{display:flex;align-items:center;gap:16px;margin:16px 0 4px}.pct{font-size:34px;font-weight:700;min-width:96px}
.barra{flex:1;height:14px;background:var(--pista);border-radius:7px;overflow:hidden}.barra>i{display:block;height:100%;background:var(--ok);border-radius:7px}
.fases{display:flex;flex-wrap:wrap;gap:8px;padding:8px 24px 0}
.fase{background:var(--panel);border:1px solid var(--borde);border-radius:8px;padding:8px 12px;cursor:pointer;min-width:150px;text-align:left;color:inherit;font:inherit}
.fase[aria-pressed=true]{border-color:var(--acento);box-shadow:0 0 0 1px var(--acento)}.fase b{display:block;font-size:13px}.fase small{color:var(--suave)}
.fase .barra{height:6px;margin-top:6px}
.avisos{margin:12px 24px 0;padding:10px 14px;border:1px solid var(--mal);border-radius:8px;color:var(--mal);font-size:13px}
.tablero{display:grid;grid-template-columns:repeat(5,minmax(210px,1fr));gap:12px;padding:16px 24px 32px;overflow-x:auto}
.col{background:var(--panel);border:1px solid var(--borde);border-radius:10px;min-width:210px;display:flex;flex-direction:column;max-height:78vh}
.col h2{font-size:13px;margin:0;padding:10px 12px;border-bottom:1px solid var(--borde);display:flex;justify-content:space-between}
.col h2 span{color:var(--suave);font-weight:400}.cartas{padding:8px;overflow-y:auto;display:flex;flex-direction:column;gap:8px}
.carta{border:1px solid var(--borde);border-radius:8px;padding:8px 10px;background:var(--fondo);text-decoration:none;color:inherit;display:block}
.carta:hover{border-color:var(--acento)}.carta .id{font-size:12px;color:var(--suave);display:flex;justify-content:space-between}
.carta .t{font-size:13.5px;margin:2px 0 4px}.carta .e{font-size:11.5px;color:var(--suave)}
.tam{font-weight:600}.lista{border-left:3px solid var(--ok)}.espera{opacity:.72}
.vacio{color:var(--suave);font-size:13px;padding:6px 4px}footer{padding:0 24px 24px;color:var(--suave);font-size:12.5px}
</style></head><body>
<header><h1>Atmosphere — Tablero de avance</h1>
<div class="sub">Generado el __FECHA__ con <code>python tablero.py</code>. Para cambiar el estado de una historia, edita su archivo y vuelve a generar.</div>
<div class="global"><div class="pct" id="pct"></div><div class="barra"><i id="barra"></i></div><div class="sub" id="cuenta"></div></div></header>
<div class="fases" id="fases"></div><div id="avisos"></div><div class="tablero" id="tablero"></div>
<footer>Borde verde: lista para empezar (todas sus dependencias están hechas). Atenuada: espera a otra historia. Tamaño: S = 1 punto, M = 2, L = 3. Las fases 6 y 7 están pendientes de desglosar y no cuentan.</footer>
<script>
const H=__DATOS__, ERR=__ERRORES__, FASES=__FASES__;
const EST=[["pendiente","Pendiente"],["en_curso","En curso"],["en_revision","En revisión"],["hecha","Hecha"],["bloqueada","Bloqueada"]];
let filtro=null;
const el=(t,c,x)=>{const e=document.createElement(t);if(c)e.className=c;if(x!==undefined)e.textContent=x;return e};
const res=g=>{const p=g.reduce((a,h)=>a+h.puntos,0),d=g.filter(h=>h.estado==="hecha").reduce((a,h)=>a+h.puntos,0);return{n:g.length,h:g.filter(h=>h.estado==="hecha").length,p,d,pct:p?Math.round(100*d/p):0}};
const orden=(a,b)=>a.id.localeCompare(b.id,undefined,{numeric:true});
function pinta(){
  const vis=filtro===null?H:H.filter(h=>h.fase===filtro), r=res(vis);
  document.getElementById("pct").textContent=r.pct+" %";
  document.getElementById("barra").style.width=r.pct+"%";
  document.getElementById("cuenta").textContent=r.d+" de "+r.p+" puntos · "+r.h+" de "+r.n+" historias";
  const F=document.getElementById("fases");F.replaceChildren();
  const boton=(clave,titulo,g)=>{const x=res(g),b=el("button","fase");b.setAttribute("aria-pressed",String(filtro===clave));
    b.append(el("b",null,titulo),el("small",null,x.pct+" % · "+x.h+"/"+x.n));const ba=el("div","barra"),i=el("i");i.style.width=x.pct+"%";ba.append(i);b.append(ba);
    b.onclick=()=>{filtro=clave;pinta()};F.append(b)};
  boton(null,"Todo el proyecto",H);
  [...new Set(H.map(h=>h.fase))].sort().forEach(f=>boton(f,"Fase "+f+" · "+(FASES[f]||""),H.filter(h=>h.fase===f)));
  const A=document.getElementById("avisos");A.replaceChildren();
  if(ERR.length){const d=el("div","avisos");d.append(el("b",null,"Problemas en el backlog: "));d.append(document.createTextNode(ERR.join(" · ")));A.append(d)}
  const T=document.getElementById("tablero");T.replaceChildren();
  for(const [k,nom] of EST){const g=vis.filter(h=>h.estado===k).sort(orden),c=el("section","col"),h2=el("h2");
    h2.append(document.createTextNode(nom),el("span",null,g.length+" · "+g.reduce((a,h)=>a+h.puntos,0)+" pt"));c.append(h2);
    const cs=el("div","cartas");if(!g.length)cs.append(el("div","vacio","Ninguna"));
    for(const h of g){const a=el("a","carta"+(k==="pendiente"?(h.lista?" lista":" espera"):""));a.href=h.archivo;
      const id=el("div","id");id.append(el("span",null,h.id),el("span","tam",h.tamano));
      a.append(id,el("div","t",h.titulo),el("div","e",h.epica+(h.depende_de.length&&k==="pendiente"&&!h.lista?" · espera a "+h.depende_de.join(", "):"")));cs.append(a)}
    c.append(cs);T.append(c)}
}
pinta();
</script></body></html>
"""


def escribir_html(historias, errores):
    campos = ("id", "titulo", "fase", "epica", "tamano", "estado", "depende_de", "puntos", "lista", "archivo")
    datos = [{c: h[c] for c in campos} for h in sorted(historias, key=clave_orden)]
    seguro = lambda o: json.dumps(o, ensure_ascii=False).replace("</", "<\\/")
    pagina = (PLANTILLA.replace("__DATOS__", seguro(datos)).replace("__ERRORES__", seguro(errores))
              .replace("__FASES__", seguro(NOMBRE_FASE)).replace("__FECHA__", date.today().isoformat()))
    (AQUI / "tablero.html").write_text(pagina, encoding="utf-8")


# ------------------------------------------------------------------ README

RAIZ = AQUI.parent.parent
INICIO, FIN = "<!-- estado:inicio -->", "<!-- estado:fin -->"
ICONO = {"hecho": "✅", "en curso": "🔄", "pendiente": "⏳"}


def leer_sets():
    """Sets de cada plan de fase: [(fase, letra, nombre, estado, tareas, necesita)]."""
    sets = []
    for plan in sorted((AQUI / "planes").glob("FASE-*.md")):
        fase = plan.stem.split("-")[1]
        texto = plan.read_text(encoding="utf-8")
        for m in re.finditer(r"^### Set (\w+) — (.+?)\n(.*?)(?=^### |^## |\Z)", texto, re.S | re.M):
            cuerpo = m.group(3)
            fila = lambda campo: (re.search(r"^\| \*\*" + campo + r"\*\* \| (.+?) \|$", cuerpo, re.M) or [None, ""])[1]
            estado = fila("Estado").strip().lower() or "pendiente"
            if estado not in ICONO:
                estado = "pendiente"
            tareas = re.findall(r"TT-\d+\.\d+", fila("Tareas"))
            sets.append((fase, m.group(1), m.group(2).strip(), estado, sorted(set(tareas)), fila("Necesita de vosotros")))
    return sets


def estado_fase(r):
    if r["pct"] >= 100:
        return "hecho"
    if r["pct"] > 0:
        return "en curso"
    return "pendiente"


def bloque_readme(historias, sets):
    g = resumen(historias)
    fases = sorted({h["fase"] for h in historias})
    por_fase = {f: resumen([h for h in historias if h["fase"] == f]) for f in fases}
    actual = next((f for f in fases if por_fase[f]["pct"] < 100), fases[-1])
    L = [INICIO,
         "<!-- Este bloque lo escribe docs/backlog/tablero.py: no lo edites a mano. -->", "",
         "## Estado del proyecto", "",
         f"**Avance global: {g['pct']} %** · `{barra(g['pct'], 30)}` · {g['puntos_hechos']} de {g['puntos']} puntos · "
         f"{g['hechas']} de {g['historias']} historias · actualizado el {date.today().isoformat()}", ""]
    # Diagrama: las fases en cadena y, dentro de la actual, sus sets.
    clase = {"hecho": "hecho", "en curso": "curso", "pendiente": "pend"}
    D = ["```mermaid", "flowchart LR"]
    for f in fases:
        r = por_fase[f]
        D.append(f'    F{f}["{ICONO[estado_fase(r)]} Fase {f}<br/>{NOMBRE_FASE.get(f, "")}<br/>{r["pct"]} %"]:::{clase[estado_fase(r)]}')
    D.append('    F6["⏳ Fase 6<br/>Nodo 24/7<br/>sin desglosar"]:::pend')
    D.append('    F7["⏳ Fase 7<br/>iPhone<br/>sin desglosar"]:::pend')
    cadena = [f"F{f}" for f in fases] + ["F6", "F7"]
    D.append("    " + " --> ".join(cadena))
    sets_actual = [s for s in sets if s[0] == actual]
    if sets_actual:
        D.append(f'    subgraph S{actual}["Fase {actual} · sets"]')
        D.append("        direction TB")
        for _, letra, nombre, estado, _, _ in sets_actual:
            D.append(f'        S{actual}{letra}["{ICONO[estado]} {letra} · {nombre}"]:::{clase[estado]}')
        D.append("    end")
        D.append(f"    F{actual} -.- S{actual}")
    D += ["    classDef hecho fill:#2da44e,stroke:#1a7f37,color:#fff",
          "    classDef curso fill:#d4a72c,stroke:#9a6700,color:#000",
          "    classDef pend fill:#eaeef2,stroke:#8c959f,color:#57606a",
          "```"]
    L += D + [""]
    # Tabla de fases.
    L += ["| Fase | Estado | Avance | Historias |", "|---|---|---|---|"]
    for f in fases:
        r = por_fase[f]
        e = estado_fase(r)
        L.append(f"| **{f}** · {NOMBRE_FASE.get(f, '')} | {ICONO[e]} {e} | `{barra(r['pct'], 15)}` {r['pct']} % | {r['hechas']} / {r['historias']} |")
    L += ["| **6** · Nodo 24/7 | ⏳ sin desglosar | | |", "| **7** · iPhone | ⏳ sin desglosar | | |", ""]
    # Tabla de sets de la fase actual.
    if sets_actual:
        por_id = {h["id"]: h for h in historias}
        L += [f"**Fase {actual} · {NOMBRE_FASE.get(actual, '')}, por sets** (un set = una sesión de trabajo; "
              f"plan en [docs/backlog/planes/FASE-{actual}.md](docs/backlog/planes/FASE-{actual}.md))", "",
              "| Set | Estado | Tareas | Necesita |", "|---|---|---|---|"]
        for _, letra, nombre, estado, tareas, necesita in sets_actual:
            enlaces = ", ".join(f"[{t}](docs/backlog/{por_id[t]['archivo']})" if t in por_id else t for t in tareas)
            nec = "—" if estado == "hecho" else (necesita or "—")
            L.append(f"| **{letra}** · {nombre} | {ICONO[estado]} {estado} | {enlaces} | {nec} |")
        L.append("")
    L += ["Detalle de todas las historias: [tablero de avance](docs/backlog/TABLERO.md) "
          "(o `docs/backlog/tablero.html` en el navegador).", "", FIN]
    return "\n".join(L)


def escribir_readme(historias):
    readme = RAIZ / "README.md"
    if not readme.exists():
        return "no hay README.md en la raíz"
    texto = readme.read_text(encoding="utf-8")
    bloque = bloque_readme(historias, leer_sets())
    if INICIO in texto and FIN in texto:
        antes, resto = texto.split(INICIO, 1)
        _, despues = resto.split(FIN, 1)
        nuevo = antes + bloque + despues
    else:
        return f"el README no tiene las marcas {INICIO} y {FIN}: no se ha tocado"
    if nuevo != texto:
        readme.write_text(nuevo, encoding="utf-8", newline="\n")
    return None


def main():
    historias, errores = cargar()
    if not historias:
        print("No se han encontrado historias en", AQUI / "historias"); return 1
    escribir_md(historias, errores)
    escribir_html(historias, errores)
    aviso = escribir_readme(historias)
    if aviso:
        print("README:", aviso)
    g = resumen(historias)
    print(f"Avance: {g['pct']} % ({g['puntos_hechos']}/{g['puntos']} puntos, {g['hechas']}/{g['historias']} historias)")
    for e in errores:
        print("AVISO:", e)
    return 1 if errores else 0


if __name__ == "__main__":
    sys.exit(main())
