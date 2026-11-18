"""Genera los archivos de muestra permanentes de atm-pruebas\\permanentes\\.

Son archivos de varios tipos, con formatos reales, que los tests leen pero no modifican
(por ejemplo, la medición del almacén del set D, TT-0.05). Se generan una vez; ocupan unos
300 MB y no se suben al repositorio.

    python scripts\\datos\\generar_permanentes.py [--destino <carpeta>] [--forzar]

Necesita: python-docx, openpyxl, python-pptx, reportlab, Pillow y numpy
    pip install python-docx openpyxl python-pptx reportlab pillow numpy

De dónde sale cada cosa:

- codigo\\: código real. Fuentes de librerías Rust ya descargadas por cargo
  (~\\.cargo\\registry, licencias MIT/Apache), de la biblioteca estándar de Python (PSF) y
  del propio proyecto. Solo para pruebas locales; no se distribuye.
- textos\\: la documentación del proyecto (Markdown en español), un registro largo y
  textos planos.
- datos\\: CSV de gastos familiares, JSON y XML generados.
- documentos\\: .docx, .xlsx y .pptx creados con las librerías de Python (zip con XML, como
  Office), con texto de la documentación del proyecto y algunos con imágenes.
- pdf\\: PDF con texto comprimido y algunos con imágenes.
- diseno\\: PSD sin comprimir (válidos) y una base SQLite: binarios que sí deduplican.
- fotos\\: JPG, PNG y un .zip: assets, que no se versionan.
- grandes\\: un archivo por encima del umbral de archivo grande (50 MB).

Es determinista: la misma semilla da los mismos archivos (salvo lo que dependa del código
que haya en el equipo).
"""

import argparse
import io
import json
import os
import random
import shutil
import sqlite3
import sys
import sysconfig
import zipfile
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[2]
SEMILLA = 2026


def comprobar_librerias():
    falta = []
    for m in ["docx", "openpyxl", "pptx", "reportlab", "PIL", "numpy"]:
        try:
            __import__(m)
        except ImportError:
            falta.append(m)
    if falta:
        sys.exit(
            "Faltan librerías: " + ", ".join(falta) + "\n"
            "pip install python-docx openpyxl python-pptx reportlab pillow numpy"
        )


def mb(p: Path) -> float:
    return sum(f.stat().st_size for f in p.rglob("*") if f.is_file()) / 1e6


# ---------------------------------------------------------------- texto de base

def parrafos_del_proyecto():
    """Párrafos reales de la documentación del proyecto."""
    ps = []
    for f in sorted((RAIZ / "docs").rglob("*.md")):
        for bloque in f.read_text(encoding="utf-8").split("\n\n"):
            b = bloque.strip()
            if len(b) > 80 and not b.startswith(("|", "```", "#", ">")):
                ps.append(" ".join(b.split()))
    return ps


# ---------------------------------------------------------------- código

def copiar_codigo(destino: Path, az: random.Random):
    d = destino / "codigo"
    n = 0
    # Rust: librerías ya descargadas por cargo.
    registro = Path.home() / ".cargo" / "registry" / "src"
    cajas = ["rusqlite-", "zstd-safe-", "blake3-", "fastcdc-", "thiserror-", "windows-sys-0.61"]
    if registro.is_dir():
        for indice in registro.iterdir():
            for caja in sorted(indice.iterdir()):
                if any(caja.name.startswith(c) for c in cajas) and (caja / "src").is_dir():
                    for f in sorted((caja / "src").rglob("*.rs")):
                        if f.stat().st_size < 400_000:
                            rel = f.relative_to(caja)
                            o = d / "rust" / caja.name / rel
                            o.parent.mkdir(parents=True, exist_ok=True)
                            shutil.copyfile(f, o)
                            n += 1
                    cajas = [c for c in cajas if not caja.name.startswith(c)]
    # Python: biblioteca estándar.
    stdlib = Path(sysconfig.get_paths()["stdlib"])
    for mod in ["json", "email", "http", "asyncio", "sqlite3", "xml"]:
        src = stdlib / mod
        if src.is_dir():
            for f in sorted(src.rglob("*.py")):
                o = d / "python" / mod / f.relative_to(src)
                o.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(f, o)
                n += 1
    # El propio proyecto.
    for f in sorted(RAIZ.glob("*/src/**/*.rs")) + sorted(RAIZ.glob("scripts/**/*.ps1")):
        if "target" in f.parts or "atm-pruebas" in f.parts:
            continue
        o = d / "atmosphere" / f.relative_to(RAIZ)
        o.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(f, o)
        n += 1
    return n


# ---------------------------------------------------------------- textos y datos

def textos(destino: Path, az: random.Random, parrafos):
    d = destino / "textos"
    d.mkdir(parents=True, exist_ok=True)
    for f in sorted((RAIZ / "docs").rglob("*.md")):
        if "pruebas" in f.parts:
            continue
        o = d / "documentacion" / f.relative_to(RAIZ / "docs")
        o.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(f, o)
    # Un registro de actividad largo (~15 MB).
    equipos = ["salon-pc", "portatil-ana", "portatil-luis", "mac-estudio", "nas"]
    acciones = ["guardado", "descargado", "renombrado", "movido", "borrado", "restaurado"]
    with open(d / "actividad.log", "w", encoding="utf-8") as f:
        for i in range(180_000):
            f.write(
                f"2026-{az.randint(1, 11):02d}-{az.randint(1, 28):02d} "
                f"{az.randint(0, 23):02d}:{az.randint(0, 59):02d}:{az.randint(0, 59):02d} "
                f"[{az.choice(equipos)}] {az.choice(acciones)} "
                f"Documentos/{az.choice(['Casa', 'Trabajo', 'Colegio', 'Viajes'])}/"
                f"archivo_{az.randint(1, 5000)}.{az.choice(['docx', 'pdf', 'xlsx', 'jpg'])} "
                f"({az.randint(1, 50_000)} KB)\n"
            )
    # Notas en texto plano.
    for i in range(30):
        with open(d / f"nota_{i:02d}.txt", "w", encoding="utf-8") as f:
            for _ in range(az.randint(5, 80)):
                f.write(az.choice(parrafos) + "\n\n")


def datos(destino: Path, az: random.Random):
    d = destino / "datos"
    d.mkdir(parents=True, exist_ok=True)
    categorias = ["Supermercado", "Luz", "Agua", "Gas", "Internet", "Colegio", "Gasolina",
                  "Farmacia", "Ropa", "Restaurantes", "Seguro hogar", "Comunidad", "Ocio"]
    with open(d / "gastos_familia.csv", "w", encoding="utf-8") as f:
        f.write("fecha;categoria;concepto;importe;pagado_por;cuenta\n")
        for i in range(400_000):
            c = az.choice(categorias)
            f.write(
                f"20{az.randint(18, 26)}-{az.randint(1, 12):02d}-{az.randint(1, 28):02d};{c};"
                f"{c} {az.randint(1, 999)};{az.uniform(1, 400):.2f};"
                f"{az.choice(['Ana', 'Luis'])};{az.choice(['común', 'personal'])}\n"
            )
    contactos = [
        {
            "id": i,
            "nombre": f"Persona {i}",
            "telefono": f"6{az.randint(10_000_000, 99_999_999)}",
            "grupos": az.sample(["familia", "colegio", "trabajo", "vecinos", "deporte"], 2),
            "notas": "x" * az.randint(0, 200),
        }
        for i in range(20_000)
    ]
    (d / "contactos.json").write_text(json.dumps(contactos, ensure_ascii=False, indent=2),
                                      encoding="utf-8")
    with open(d / "inventario.xml", "w", encoding="utf-8") as f:
        f.write('<?xml version="1.0" encoding="utf-8"?>\n<inventario>\n')
        for i in range(30_000):
            f.write(f'  <objeto id="{i}" sala="{az.choice(["salon", "cocina", "garaje"])}">'
                    f"<nombre>Objeto {i}</nombre><valor>{az.randint(1, 2000)}</valor></objeto>\n")
        f.write("</inventario>\n")


# ---------------------------------------------------------------- imágenes

def foto(az: random.Random, ancho: int, alto: int):
    """Imagen tipo foto: degradados, formas y ruido (no comprime bien, como una foto)."""
    import numpy as np
    from PIL import Image, ImageDraw, ImageFilter

    rng = np.random.default_rng(az.randint(0, 2**32 - 1))
    y, x = np.mgrid[0:alto, 0:ancho]
    base = np.stack([
        (x * az.uniform(0.05, 0.3) + y * az.uniform(0.0, 0.2)) % 256,
        (y * az.uniform(0.05, 0.3)) % 256,
        ((x + y) * az.uniform(0.02, 0.15)) % 256,
    ], axis=-1)
    img = Image.fromarray(base.astype("uint8"))
    dib = ImageDraw.Draw(img)
    for _ in range(40):
        x0, y0 = az.randint(0, ancho), az.randint(0, alto)
        r = az.randint(20, max(21, ancho // 5))
        dib.ellipse([x0 - r, y0 - r, x0 + r, y0 + r],
                    fill=tuple(az.randint(0, 255) for _ in range(3)))
    img = img.filter(ImageFilter.GaussianBlur(3))
    arr = np.asarray(img).astype("int16") + rng.integers(-18, 18, (alto, ancho, 3))
    return Image.fromarray(arr.clip(0, 255).astype("uint8"))


def fotos(destino: Path, az: random.Random):
    d = destino / "fotos"
    d.mkdir(parents=True, exist_ok=True)
    for i in range(10):
        foto(az, 4000, 3000).save(d / f"IMG_{2026_0100 + i}.jpg", quality=92)
    for i in range(3):
        foto(az, 1920, 1080).save(d / f"captura_{i}.png")
    with zipfile.ZipFile(d / "documentacion.zip", "w", zipfile.ZIP_DEFLATED) as z:
        for f in sorted((RAIZ / "docs").rglob("*.md")):
            z.write(f, f.relative_to(RAIZ))


# ---------------------------------------------------------------- Office

def documentos(destino: Path, az: random.Random, parrafos):
    from docx import Document
    from docx.shared import Inches
    from openpyxl import Workbook
    from pptx import Presentation
    from pptx.util import Inches as PInches

    d = destino / "documentos"
    d.mkdir(parents=True, exist_ok=True)

    def imagen_jpg(ancho, alto):
        b = io.BytesIO()
        foto(az, ancho, alto).save(b, format="JPEG", quality=85)
        b.seek(0)
        return b

    # Word: de 2 páginas a ~150, algunos con imágenes.
    for i, (paginas, imagenes) in enumerate([(2, 0), (5, 0), (10, 1), (20, 0), (40, 3),
                                             (80, 0), (150, 0), (12, 6), (3, 1), (60, 10)]):
        doc = Document()
        doc.add_heading(f"Documento de prueba {i}: {az.choice(parrafos)[:60]}", 0)
        for p in range(paginas * 5):
            if p % 15 == 0:
                doc.add_heading(f"Apartado {p // 15 + 1}", 1)
            doc.add_paragraph(az.choice(parrafos))
            if imagenes and p % max(1, (paginas * 5) // imagenes) == 0:
                doc.add_picture(imagen_jpg(1600, 1000), width=Inches(5.5))
        if i % 3 == 0:
            t = doc.add_table(rows=30, cols=5)
            for fila in t.rows:
                for celda in fila.cells:
                    celda.text = str(az.randint(1, 10_000))
        doc.save(d / f"documento_{i:02d}.docx")

    # Excel: de 500 a 200 000 filas.
    for i, filas in enumerate([500, 5_000, 20_000, 60_000, 200_000]):
        wb = Workbook()
        ws = wb.active
        ws.title = "Movimientos"
        ws.append(["Fecha", "Concepto", "Categoría", "Importe", "Saldo"])
        saldo = 3000.0
        for r in range(filas):
            imp = round(az.uniform(-300, 150), 2)
            saldo += imp
            ws.append([f"2026-{az.randint(1, 12):02d}-{az.randint(1, 28):02d}",
                       f"Movimiento {r}", az.choice(["Casa", "Coche", "Comida", "Ocio"]),
                       imp, round(saldo, 2)])
        ws2 = wb.create_sheet("Resumen")
        for r in range(2, 50):
            ws2.append([f"Mes {r}", f"=SUM(Movimientos!D{r * 10}:D{r * 10 + 9})"])
        wb.save(d / f"cuentas_{i}.xlsx")

    # PowerPoint, con imágenes.
    for i, diapos in enumerate([8, 25, 50]):
        pres = Presentation()
        for s in range(diapos):
            sl = pres.slides.add_slide(pres.slide_layouts[1])
            sl.shapes.title.text = f"Diapositiva {s + 1}"
            sl.placeholders[1].text = az.choice(parrafos)[:400]
            if s % 4 == 0:
                sl.shapes.add_picture(imagen_jpg(1200, 800), PInches(5), PInches(4),
                                      width=PInches(4.5))
        pres.save(d / f"presentacion_{i}.pptx")


# ---------------------------------------------------------------- PDF

def pdfs(destino: Path, az: random.Random, parrafos):
    from reportlab.lib.pagesizes import A4
    from reportlab.lib.styles import getSampleStyleSheet
    from reportlab.platypus import Image as RLImage, PageBreak, Paragraph, SimpleDocTemplate

    d = destino / "pdf"
    d.mkdir(parents=True, exist_ok=True)
    estilos = getSampleStyleSheet()
    temporales = []
    for i, (paginas, imagenes) in enumerate([(1, 0), (4, 0), (12, 0), (30, 0), (90, 0),
                                             (6, 3), (20, 8), (3, 2)]):
        historia = [Paragraph(f"Informe de prueba {i}", estilos["Title"])]
        for p in range(paginas * 6):
            historia.append(Paragraph(az.choice(parrafos).replace("&", "y")
                                      .replace("<", "").replace(">", ""), estilos["BodyText"]))
            if imagenes and p % max(1, (paginas * 6) // imagenes) == 3:
                # Un archivo por imagen: reportlab las lee al construir el PDF.
                tmp = d / f"_img{len(temporales)}.jpg"
                foto(az, 1400, 900).save(tmp, quality=85)
                temporales.append(tmp)
                historia.append(RLImage(str(tmp), width=400, height=257))
            if p and p % 30 == 0:
                historia.append(PageBreak())
        SimpleDocTemplate(str(d / f"informe_{i:02d}.pdf"), pagesize=A4,
                          pageCompression=1).build(historia)
    for t in temporales:
        t.unlink(missing_ok=True)


# ---------------------------------------------------------------- binarios sin comprimir

def psd(ruta: Path, az: random.Random, ancho: int, alto: int):
    """PSD válido, RGB de 8 bits, una capa compuesta, sin comprimir (compresión 0)."""
    import numpy as np
    import struct

    img = np.asarray(foto(az, ancho, alto))
    with open(ruta, "wb") as f:
        f.write(b"8BPS" + struct.pack(">H6xHIIHH", 1, 3, alto, ancho, 8, 3))
        f.write(struct.pack(">I", 0))  # modo de color
        f.write(struct.pack(">I", 0))  # recursos
        f.write(struct.pack(">I", 0))  # capas y máscaras
        f.write(struct.pack(">H", 0))  # sin comprimir
        for canal in range(3):  # planos: todo el rojo, luego verde, luego azul
            f.write(np.ascontiguousarray(img[:, :, canal]).tobytes())


def diseno(destino: Path, az: random.Random):
    d = destino / "diseno"
    d.mkdir(parents=True, exist_ok=True)
    psd(d / "cartel_fiesta.psd", az, 2480, 3508)  # A4 a 300 ppp, ~26 MB
    psd(d / "portada_album.psd", az, 3000, 3000)  # ~27 MB
    psd(d / "logo.psd", az, 1000, 1000)  # ~3 MB
    db = sqlite3.connect(d / "biblioteca.sqlite")
    db.execute("CREATE TABLE libros (id INTEGER PRIMARY KEY, titulo TEXT, autor TEXT, "
               "anio INTEGER, resumen TEXT)")
    db.executemany("INSERT INTO libros VALUES (?, ?, ?, ?, ?)", [
        (i, f"Libro {i}", f"Autor {az.randint(1, 3000)}", az.randint(1900, 2026),
         " ".join(az.choice(["casa", "viaje", "mar", "noche", "historia", "familia"])
                  for _ in range(az.randint(10, 60))))
        for i in range(80_000)
    ])
    db.commit()
    db.close()


# ---------------------------------------------------------------- grandes

def grandes(destino: Path, az: random.Random):
    d = destino / "grandes"
    d.mkdir(parents=True, exist_ok=True)
    with open(d / "copia_correo.mbox", "w", encoding="utf-8") as f:
        while f.tell() < 70_000_000:
            f.write(f"From remitente{az.randint(1, 500)}@ejemplo.es  Mon Nov 17 2026\n"
                    f"Subject: Mensaje {az.randint(1, 10**6)}\n\n"
                    + " ".join(az.choice(["hola", "reunión", "factura", "fotos", "mañana",
                                          "colegio", "adjunto", "gracias"])
                               for _ in range(az.randint(20, 300))) + "\n\n")


# ---------------------------------------------------------------- principal

LEEME = """# Archivos de muestra permanentes

Archivos de varios tipos y formatos reales que los tests **solo leen** (por ejemplo, la
medición del almacén del set D, `tt005_medir_carpeta_real`). No se borran entre
ejecuciones ni se suben al repositorio (salvo este LEEME).

Se generan con `python scripts\\datos\\generar_permanentes.py` (unos 300 MB). Se pueden
añadir archivos propios (documentos de Office de verdad, PDF, PSD…): mejoran las medidas.
**No guardar aquí nada que no se pueda perder.**

| Carpeta | Contenido | Categoría en Atmosphere |
|---|---|---|
| `codigo\\` | Código real: librerías Rust de cargo, biblioteca estándar de Python, el propio proyecto | Texto |
| `textos\\` | Documentación del proyecto, un registro de actividad, notas | Texto |
| `datos\\` | CSV, JSON y XML | Texto |
| `documentos\\` | .docx, .xlsx, .pptx (algunos con imágenes) | Documento |
| `pdf\\` | PDF con texto comprimido y con imágenes | Documento |
| `diseno\\` | PSD sin comprimir y una base SQLite | Documento (binarios que sí deduplican) |
| `fotos\\` | JPG, PNG y un .zip | Asset (no se versiona) |
| `grandes\\` | Un archivo de 70 MB | Por encima del umbral de archivo grande |
"""


def main():
    a = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    a.add_argument("--destino", default=str(RAIZ / "atm-pruebas" / "permanentes"))
    a.add_argument("--forzar", action="store_true", help="regenerar aunque ya existan")
    args = a.parse_args()
    comprobar_librerias()
    destino = Path(args.destino)
    hay = [p for p in destino.iterdir() if p.name != "LEEME.md"] if destino.is_dir() else []
    if hay and not args.forzar:
        sys.exit(f"{destino} ya tiene archivos. Usa --forzar para regenerarlos.")
    for p in hay:
        shutil.rmtree(p) if p.is_dir() else p.unlink()
    destino.mkdir(parents=True, exist_ok=True)
    (destino / "LEEME.md").write_text(LEEME, encoding="utf-8")

    az = random.Random(SEMILLA)
    parrafos = parrafos_del_proyecto()
    print(f"{len(parrafos)} párrafos de la documentación como texto de base")
    pasos = [
        ("código", lambda: copiar_codigo(destino, az)),
        ("textos", lambda: textos(destino, az, parrafos)),
        ("datos", lambda: datos(destino, az)),
        ("documentos de Office", lambda: documentos(destino, az, parrafos)),
        ("PDF", lambda: pdfs(destino, az, parrafos)),
        ("diseño (PSD y SQLite)", lambda: diseno(destino, az)),
        ("fotos", lambda: fotos(destino, az)),
        ("grandes", lambda: grandes(destino, az)),
    ]
    for nombre, paso in pasos:
        print(f"  {nombre}…", end="", flush=True)
        paso()
        print(" hecho")
    print(f"\nListo: {destino}")
    for sub in sorted(p for p in destino.iterdir() if p.is_dir()):
        n = sum(1 for f in sub.rglob("*") if f.is_file())
        print(f"  {sub.name:12} {n:6} archivos {mb(sub):8.1f} MB")
    print(f"  {'total':12} {'':6}          {mb(destino):8.1f} MB")


if __name__ == "__main__":
    main()
