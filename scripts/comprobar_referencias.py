#!/usr/bin/env python3
"""Comprueba que la documentación de Atmosphere no cita nada que no exista (TT-0.13).

Uso (desde la raíz del repositorio):  python scripts/comprobar_referencias.py

Qué mira:
1. Identificadores: cada D-, INV-, H-, S-, SEC-, ESC-, DUD-, RP-, P-, V- (y V-xx-Eyy), A-, EA-,
   EE-, EQ-, F-, PA-, HU- y TT- citado en docs/**/*.md debe estar definido en algún sitio:
   una cabecera (### D-64 …), la primera celda de una fila de tabla (| A-42 | …) o, para HU y
   TT, el campo `id:` de una historia.
2. Secciones: cada "ARQ x.y" debe ser una sección de docs/arquitectura/.
3. Versiones: los documentos que dependen de la arquitectura declaran la misma versión que
   ARQUITECTURA.md.

Termina con 0 si todo está bien y con 1 si encuentra algo (y lo lista con archivo y línea).
"""

import re
import sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parent.parent
DOCS = RAIZ / "docs"

PREFIJOS = r"(?:INV|SEC|ESC|DUD|RP|PA|EA|EE|EQ|D|H|S|P(?!-(?:256|384|521)\b)|A|F|V)"
CITA = re.compile(rf"(?<![\w/.-])({PREFIJOS}-\d+(?:-E\d+)?|HU-\d+\.\d+|TT-\d+\.\d+)(?![\w])")
DEF_CABECERA = re.compile(rf"^#{{2,4}}\s+\**({PREFIJOS}-\d+(?:-E\d+)?)\b")
DEF_TABLA = re.compile(rf"^\|\s*\**({PREFIJOS}-\d+(?:-E\d+)?)\**\s*\|")
DEF_ID = re.compile(r"^id:\s*((?:HU|TT)-\d+\.\d+)\s*$", re.M)
ARQ = re.compile(r"\bARQ (\d+(?:\.\d+)*)")
SECCION = re.compile(r"^#{2,4}\s+(\d+(?:\.\d+)*)\.?\s")
VERSION_ARQ = re.compile(r"\*\*Estado\*\* \| v(\d+\.\d+)")


def documentos():
    return sorted(p for p in DOCS.rglob("*.md") if "PLANTILLA" not in p.name)


def definidos():
    ids = set()
    for p in documentos():
        texto = p.read_text(encoding="utf-8")
        ids.update(DEF_ID.findall(texto))
        for linea in texto.splitlines():
            for patron in (DEF_CABECERA, DEF_TABLA):
                m = patron.match(linea)
                if m:
                    ids.add(m.group(1))
    return ids


def secciones_arq():
    sec = set()
    for p in sorted((DOCS / "arquitectura").glob("*.md")):
        for linea in p.read_text(encoding="utf-8").splitlines():
            m = SECCION.match(linea)
            if m:
                sec.add(m.group(1))
    return sec


def main():
    ids = definidos()
    secs = secciones_arq()
    fallos = []
    for p in documentos():
        rel = p.relative_to(RAIZ)
        en_codigo = False
        for n, linea in enumerate(p.read_text(encoding="utf-8").splitlines(), 1):
            if linea.startswith("```"):
                en_codigo = not en_codigo
                continue
            if en_codigo:
                continue
            for cita in CITA.findall(linea):
                if cita not in ids:
                    fallos.append(f"{rel}:{n}: {cita} no está definido")
            for s in ARQ.findall(linea):
                if s not in secs:
                    fallos.append(f"{rel}:{n}: ARQ {s} no es una sección de la arquitectura")

    m = VERSION_ARQ.search((DOCS / "ARQUITECTURA.md").read_text(encoding="utf-8"))
    version = m.group(1) if m else "?"
    deben = [
        "DECISIONES.md", "FASES-DESARROLLO.md", "GUIA-CONCEPTOS.md", "INTERFAZ.md",
        "MODELO-DATOS.md", "PROTOCOLO.md", "revisiones/SEGUIMIENTO.md", "backlog/README.md",
        *[f"arquitectura/{p.name}" for p in sorted((DOCS / "arquitectura").glob("*.md"))],
    ]
    for nombre in deben:
        cabecera = "\n".join((DOCS / nombre).read_text(encoding="utf-8").splitlines()[:12])
        if f"v{version}" not in cabecera:
            fallos.append(f"docs/{nombre}: la cabecera no dice la versión de la arquitectura (v{version})")

    for f in fallos:
        print(f)
    print(f"\n{len(ids)} identificadores definidos, {len(secs)} secciones de la arquitectura, "
          f"arquitectura v{version}. {'Sin fallos.' if not fallos else f'{len(fallos)} fallos.'}")
    return 1 if fallos else 0


if __name__ == "__main__":
    sys.exit(main())
