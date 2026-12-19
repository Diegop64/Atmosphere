#!/usr/bin/env python3
"""Genera core/src/plegado.rs (plegado completo de mayúsculas, estados C y F) a partir de
CaseFolding-15.1.0.txt (P-14 de PROTOCOLO.md: la versión de Unicode es fija).

    python3 scripts/generar_plegado.py ruta/a/CaseFolding-15.1.0.txt > core/src/plegado.rs

El archivo de Unicode está, por ejemplo, en el repositorio de ICU 74.1:
icu4c/source/data/unidata/CaseFolding.txt (release-74-1).
"""
import sys

ruta = sys.argv[1]
lineas = open(ruta, encoding="utf-8").read().splitlines()
assert lineas[0].startswith("# CaseFolding-15.1.0.txt"), "tiene que ser la versión 15.1.0"
filas = []
for l in lineas:
    l = l.split("#", 1)[0].strip()
    if not l:
        continue
    cod, estado, dest = [x.strip() for x in l.split(";")[:3]]
    if estado not in ("C", "F"):
        continue
    filas.append((int(cod, 16), [int(x, 16) for x in dest.split()]))
filas.sort()
print("//! Plegado completo de mayúsculas de Unicode 15.1 (`CaseFolding.txt`, estados C y F),")
print("//! para `name_key` (PROTOCOLO P-14). Generado por `scripts/generar_plegado.py`: no editar.")
print()
print("/// (carácter, plegado), ordenado por carácter para buscar con `binary_search`.")
print("pub(crate) static PLEGADO: &[(char, &str)] = &[")
for c, d in filas:
    s = "".join("\\u{%X}" % x for x in d)
    print(f"    ('\\u{{{c:X}}}', \"{s}\"),")
print("];")
print(f"/// Filas de la tabla (para comprobar que está entera).")
print("#[cfg(test)]")
print(f"pub(crate) const FILAS: usize = {len(filas)};")
