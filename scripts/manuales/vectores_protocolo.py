#!/usr/bin/env python3
"""Vectores de prueba de docs/PROTOCOLO.md (set H, TT-0.10).

Genera los ejemplos en hexadecimal del apartado 5.10 con un codificador CBOR
determinista propio (RFC 8949, 4.2.1) y lo contrasta con `cbor2` en modo canónico.
Sirve de referencia para los tests de la fase 2: el código en Rust debe dar los
mismos bytes.

    pip install cbor2 blake3
    python3 scripts/manuales/vectores_protocolo.py
"""
import hashlib
import struct

import blake3
import cbor2


# --- CBOR determinista (solo lo que usa el protocolo) -------------------------

def _cabecera(mayor: int, n: int) -> bytes:
    if n < 24:
        return bytes([(mayor << 5) | n])
    if n < 1 << 8:
        return bytes([(mayor << 5) | 24, n])
    if n < 1 << 16:
        return bytes([(mayor << 5) | 25]) + struct.pack(">H", n)
    if n < 1 << 32:
        return bytes([(mayor << 5) | 26]) + struct.pack(">I", n)
    return bytes([(mayor << 5) | 27]) + struct.pack(">Q", n)


def cbor(v) -> bytes:
    if v is True:
        return b"\xf5"
    if v is False:
        return b"\xf4"
    if isinstance(v, int):
        if v < 0:
            raise ValueError("el protocolo no usa enteros negativos")
        return _cabecera(0, v)
    if isinstance(v, (bytes, bytearray)):
        return _cabecera(2, len(v)) + bytes(v)
    if isinstance(v, str):
        b = v.encode("utf-8")
        return _cabecera(3, len(b)) + b
    if isinstance(v, list):
        return _cabecera(4, len(v)) + b"".join(cbor(x) for x in v)
    if isinstance(v, dict):
        pares = sorted(((cbor(k), cbor(x)) for k, x in v.items()), key=lambda p: p[0])
        return _cabecera(5, len(pares)) + b"".join(k + x for k, x in pares)
    raise TypeError(type(v))


def comprobar(v) -> bytes:
    b = cbor(v)
    assert b == cbor2.dumps(v, canonical=True), "difiere de cbor2 canónico"
    return b


def hexa(b: bytes) -> str:
    return b.hex()


def sha256(*partes: bytes) -> bytes:
    return hashlib.sha256(b"".join(partes)).digest()


# --- Valores fijos de los ejemplos --------------------------------------------

ANFITRION = bytes.fromhex("11" * 32)
SPACE_ID = bytes.fromhex("0190f3a2b4c47d8e9a0b1c2d3e4f5061")
EPOCH = bytes.fromhex("0190f3a2b4c47d8e9a0b1c2d3e4f5062")
RAIZ = bytes.fromhex("0190f3a2b4c47d8e9a0b1c2d3e4f5063")
ARCHIVO = bytes.fromhex("0190f3a2b4c47d8e9a0b1c2d3e4f5064")


def main() -> None:
    # 1. Cadena del registro del espacio (5.3.1)
    genesis = sha256(b"atmosphere-log-genesis-v1", SPACE_ID)
    cuerpo = {1: 1, 2: 1764324000000, 3: ANFITRION, 4: "crear", 5: ARCHIVO,
              6: "informe.md", 7: "aplicada", 8: 1}
    cuerpo_b = comprobar(cuerpo)
    resumen = sha256(cuerpo_b)
    cabeza = sha256(b"atmosphere-log-v1", genesis, resumen)
    print("## Registro")
    print("genesis      ", hexa(genesis))
    print("cuerpo CBOR  ", hexa(cuerpo_b))
    print("resumen      ", hexa(resumen))
    print("entry_hash   ", hexa(cabeza))

    # 2. Huella del catálogo (5.3.2): LtHash16 con 1024 carriles
    def proyeccion_lthash(p: dict) -> list:
        x = blake3.blake3(comprobar(p), derive_key_context="atmosphere-catalog-v1 lthash16").digest(length=2048)
        return list(struct.unpack("<1024H", x))

    raiz = {1: RAIZ, 3: "", 4: 2, 11: False, 12: True, 13: 1}
    arch = {1: ARCHIVO, 2: RAIZ, 3: "informe.md", 4: 1, 5: 1, 6: 1, 7: 1, 9: 1234,
            10: 1764324000000, 11: False, 12: True, 13: 1}
    estado = [0] * 1024
    for p in (raiz, arch):
        estado = [(a + b) & 0xFFFF for a, b in zip(estado, proyeccion_lthash(p))]
    estado_b = struct.pack("<1024H", *estado)
    huella = blake3.blake3(estado_b, derive_key_context="atmosphere-catalog-v1 cierre").digest()
    print("\n## Catálogo")
    print("proyeccion raiz    ", hexa(comprobar(raiz)))
    print("proyeccion archivo ", hexa(comprobar(arch)))
    print("catalog_hash       ", hexa(huella))
    # Quitar una entrada deshace su suma
    sin = [(a - b) & 0xFFFF for a, b in zip(estado, proyeccion_lthash(arch))]
    solo_raiz = proyeccion_lthash(raiz)
    assert sin == solo_raiz, "restar no deshace sumar"

    # 3. Punto de control (5.3)
    punto = {0: "atmosphere-checkpoint-v1", 1: ANFITRION, 2: SPACE_ID, 3: EPOCH, 4: 0,
             5: 1, 6: 1, 7: cabeza, 8: huella, 9: 1764324060000}
    punto_b = comprobar(punto)
    print("\n## Punto de control")
    print("signed_bytes ", hexa(punto_b))
    print("longitud     ", len(punto_b))
    print("SHA-256      ", hexa(sha256(punto_b)))


if __name__ == "__main__":
    main()
