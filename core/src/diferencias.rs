//! Diferencias entre dos versiones de un texto (V-03.b; set F de la fase 1, HU-1.15, `D-79`).
//!
//! - Se entiende UTF-8 (con marca o sin ella) y UTF-16 LE y BE con marca. Los finales de línea
//!   (`CRLF`, `LF`, `CR`) se quitan antes de comparar: un archivo que solo cambia de finales
//!   de línea no sale entero como distinto, sino como «solo cambian los finales de línea».
//! - Las líneas se comparan con `similar` (Myers, con un límite de tiempo). Un bloque
//!   reemplazado se empareja línea a línea como «modificada», con la parte cambiada de cada
//!   línea marcada; lo que sobra a un lado es «quitada» o «añadida».
//! - Lo que no es texto (o pasa del umbral de 5 MB, `space.text_threshold`) no se compara:
//!   lo decide quien llama, con la categoría de la versión.

use std::time::{Duration, Instant};

use similar::{Algorithm, ChangeTag, DiffOp, TextDiff};

/// Un texto ya decodificado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texto {
    /// Las líneas, sin su final.
    pub lineas: Vec<String>,
    /// «UTF-8», «UTF-8 con marca», «UTF-16 LE» o «UTF-16 BE».
    pub codificacion: &'static str,
    /// «CRLF», «LF», «CR», «mixtos» o «—» (una sola línea sin final).
    pub finales: &'static str,
}

/// Decodifica un contenido de texto. `None` si no es UTF-8 válido ni UTF-16 con marca.
pub fn decodificar(bytes: &[u8]) -> Option<Texto> {
    let (texto, codificacion) = if let Some(r) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        (String::from_utf8(r.to_vec()).ok()?, "UTF-8 con marca")
    } else if let Some(r) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        (utf16(r, u16::from_le_bytes)?, "UTF-16 LE")
    } else if let Some(r) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        (utf16(r, u16::from_be_bytes)?, "UTF-16 BE")
    } else {
        (String::from_utf8(bytes.to_vec()).ok()?, "UTF-8")
    };
    let (lineas, finales) = partir(&texto);
    Some(Texto {
        lineas,
        codificacion,
        finales,
    })
}

fn utf16(b: &[u8], f: fn([u8; 2]) -> u16) -> Option<String> {
    if !b.len().is_multiple_of(2) {
        return None;
    }
    let u: Vec<u16> = b.chunks_exact(2).map(|c| f([c[0], c[1]])).collect();
    String::from_utf16(&u).ok()
}

/// Parte en líneas y dice qué finales tenía.
fn partir(t: &str) -> (Vec<String>, &'static str) {
    let (mut crlf, mut lf, mut cr) = (0u64, 0u64, 0u64);
    let mut lineas = Vec::new();
    let mut actual = String::new();
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '\r' if it.peek() == Some(&'\n') => {
                it.next();
                crlf += 1;
                lineas.push(std::mem::take(&mut actual));
            }
            '\r' => {
                cr += 1;
                lineas.push(std::mem::take(&mut actual));
            }
            '\n' => {
                lf += 1;
                lineas.push(std::mem::take(&mut actual));
            }
            c => actual.push(c),
        }
    }
    if !actual.is_empty() {
        lineas.push(actual);
    }
    let finales = match (crlf > 0, lf > 0, cr > 0) {
        (false, false, false) => "—",
        (true, false, false) => "CRLF",
        (false, true, false) => "LF",
        (false, false, true) => "CR",
        _ => "mixtos",
    };
    (lineas, finales)
}

/// Qué le pasó a una fila de la comparación.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tipo {
    /// Igual a los dos lados.
    Igual,
    /// Solo a la izquierda.
    Quitada,
    /// Solo a la derecha.
    Anadida,
    /// En los dos lados, cambiada.
    Modificada,
}

/// Un trozo de una línea: si cambió y su texto.
pub type Trozo = (bool, String);

/// Un lado de una fila.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lado {
    /// Número de línea (desde 1).
    pub numero: usize,
    /// La línea en trozos (en una línea modificada, los cambiados van marcados).
    pub trozos: Vec<Trozo>,
}

/// Una fila de la vista lado a lado.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fila {
    /// Qué le pasó.
    pub tipo: Tipo,
    /// La línea de la izquierda, si la hay.
    pub izquierda: Option<Lado>,
    /// La de la derecha, si la hay.
    pub derecha: Option<Lado>,
}

/// La comparación de dos textos.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparacion {
    /// Todas las filas, en orden.
    pub filas: Vec<Fila>,
    /// Índice de la primera fila de cada bloque de cambios (para «Cambio i de n»).
    pub cambios: Vec<usize>,
    /// Líneas añadidas (las de la derecha que no están a la izquierda, también las
    /// modificadas).
    pub anadidas: u64,
    /// Líneas quitadas.
    pub quitadas: u64,
    /// Codificación y finales de cada lado.
    pub izquierda: (&'static str, &'static str),
    /// Codificación y finales de la derecha.
    pub derecha: (&'static str, &'static str),
    /// Las líneas son iguales y solo cambian los finales de línea (o la marca del principio).
    pub solo_finales: bool,
    /// Iguales del todo.
    pub identicas: bool,
    /// Se acabó el tiempo: la comparación es correcta pero puede no ser la mínima.
    pub aproximada: bool,
}

/// Por qué no se compara.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoComparable {
    /// Alguno de los dos no se puede leer como texto.
    NoEsTexto,
}

fn trozos_iguales(l: &str) -> Vec<Trozo> {
    vec![(false, l.to_string())]
}

/// Marca, en un par de líneas modificadas, la parte que cambió de cada una.
fn marcar(a: &str, b: &str, fin: Instant) -> (Vec<Trozo>, Vec<Trozo>) {
    let d = TextDiff::configure()
        .algorithm(Algorithm::Myers)
        .deadline(fin)
        .diff_chars(a, b);
    let (mut izq, mut der): (Vec<Trozo>, Vec<Trozo>) = (Vec::new(), Vec::new());
    let poner = |v: &mut Vec<Trozo>, cambiado: bool, t: &str| match v.last_mut() {
        Some((c, s)) if *c == cambiado => s.push_str(t),
        _ => v.push((cambiado, t.to_string())),
    };
    for c in d.iter_all_changes() {
        let t = c.value();
        match c.tag() {
            ChangeTag::Equal => {
                poner(&mut izq, false, t);
                poner(&mut der, false, t);
            }
            ChangeTag::Delete => poner(&mut izq, true, t),
            ChangeTag::Insert => poner(&mut der, true, t),
        }
    }
    (izq, der)
}

/// Compara dos textos ya decodificados. `limite`: tiempo máximo para el cálculo de líneas
/// (si se pasa, la comparación sigue siendo correcta pero puede no ser la mínima).
pub fn comparar_textos(a: &Texto, b: &Texto, limite: Duration) -> Comparacion {
    let inicio = Instant::now();
    let fin = inicio + limite;
    let va: Vec<&str> = a.lineas.iter().map(String::as_str).collect();
    let vb: Vec<&str> = b.lineas.iter().map(String::as_str).collect();
    let d = TextDiff::configure()
        .algorithm(Algorithm::Myers)
        .deadline(fin)
        .diff_slices(&va, &vb);
    let aproximada = Instant::now() >= fin;
    let mut c = Comparacion {
        filas: Vec::new(),
        cambios: Vec::new(),
        anadidas: 0,
        quitadas: 0,
        izquierda: (a.codificacion, a.finales),
        derecha: (b.codificacion, b.finales),
        solo_finales: false,
        identicas: false,
        aproximada,
    };
    // Las líneas de un bloque de cambios: se marcan por dentro con un tope de tiempo propio
    // para que un archivo enorme no deje la ventana esperando.
    let fin_marcas = Instant::now() + limite;
    let mut en_cambio = false;
    for op in d.ops() {
        match *op {
            DiffOp::Equal {
                old_index,
                new_index,
                len,
            } => {
                en_cambio = false;
                for k in 0..len {
                    c.filas.push(Fila {
                        tipo: Tipo::Igual,
                        izquierda: Some(Lado {
                            numero: old_index + k + 1,
                            trozos: trozos_iguales(va[old_index + k]),
                        }),
                        derecha: Some(Lado {
                            numero: new_index + k + 1,
                            trozos: trozos_iguales(vb[new_index + k]),
                        }),
                    });
                }
            }
            DiffOp::Delete {
                old_index, old_len, ..
            } => {
                if !en_cambio {
                    c.cambios.push(c.filas.len());
                    en_cambio = true;
                }
                c.quitadas += old_len as u64;
                for k in 0..old_len {
                    c.filas.push(Fila {
                        tipo: Tipo::Quitada,
                        izquierda: Some(Lado {
                            numero: old_index + k + 1,
                            trozos: trozos_iguales(va[old_index + k]),
                        }),
                        derecha: None,
                    });
                }
            }
            DiffOp::Insert {
                new_index, new_len, ..
            } => {
                if !en_cambio {
                    c.cambios.push(c.filas.len());
                    en_cambio = true;
                }
                c.anadidas += new_len as u64;
                for k in 0..new_len {
                    c.filas.push(Fila {
                        tipo: Tipo::Anadida,
                        izquierda: None,
                        derecha: Some(Lado {
                            numero: new_index + k + 1,
                            trozos: trozos_iguales(vb[new_index + k]),
                        }),
                    });
                }
            }
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => {
                if !en_cambio {
                    c.cambios.push(c.filas.len());
                    en_cambio = true;
                }
                c.quitadas += old_len as u64;
                c.anadidas += new_len as u64;
                for k in 0..old_len.max(new_len) {
                    let l = (k < old_len).then(|| va[old_index + k]);
                    let r = (k < new_len).then(|| vb[new_index + k]);
                    let fila = match (l, r) {
                        (Some(l), Some(r)) => {
                            let (ti, td) = if Instant::now() < fin_marcas {
                                marcar(l, r, fin_marcas)
                            } else {
                                (vec![(true, l.to_string())], vec![(true, r.to_string())])
                            };
                            Fila {
                                tipo: Tipo::Modificada,
                                izquierda: Some(Lado {
                                    numero: old_index + k + 1,
                                    trozos: ti,
                                }),
                                derecha: Some(Lado {
                                    numero: new_index + k + 1,
                                    trozos: td,
                                }),
                            }
                        }
                        (Some(l), None) => Fila {
                            tipo: Tipo::Quitada,
                            izquierda: Some(Lado {
                                numero: old_index + k + 1,
                                trozos: trozos_iguales(l),
                            }),
                            derecha: None,
                        },
                        (None, Some(r)) => Fila {
                            tipo: Tipo::Anadida,
                            izquierda: None,
                            derecha: Some(Lado {
                                numero: new_index + k + 1,
                                trozos: trozos_iguales(r),
                            }),
                        },
                        (None, None) => unreachable!(),
                    };
                    c.filas.push(fila);
                }
            }
        }
    }
    let lineas_iguales = c.cambios.is_empty();
    c.solo_finales = lineas_iguales && (a.finales != b.finales || a.codificacion != b.codificacion);
    c.identicas = lineas_iguales && !c.solo_finales;
    c
}

/// Compara dos contenidos (bytes) de texto.
///
/// # Errors
///
/// [`NoComparable::NoEsTexto`] si alguno no se puede decodificar.
pub fn comparar(a: &[u8], b: &[u8], limite: Duration) -> Result<Comparacion, NoComparable> {
    let ta = decodificar(a).ok_or(NoComparable::NoEsTexto)?;
    let tb = decodificar(b).ok_or(NoComparable::NoEsTexto)?;
    let mut c = comparar_textos(&ta, &tb, limite);
    if c.identicas && a != b {
        // Mismas líneas, mismos finales declarados, distintos bytes (por ejemplo, la última
        // línea con o sin final): se cuenta como cambio de finales.
        c.identicas = false;
        c.solo_finales = true;
    }
    Ok(c)
}

/// Solo las cifras (líneas añadidas y quitadas), con un tope de tiempo (ARQ 6.3: 200 ms).
/// `None` si se pasa del tiempo o no son texto: se calcularán otra vez al abrir el historial.
pub fn cifras(a: &[u8], b: &[u8], limite: Duration) -> Option<(u64, u64)> {
    let ta = decodificar(a)?;
    let tb = decodificar(b)?;
    let fin = Instant::now() + limite;
    let va: Vec<&str> = ta.lineas.iter().map(String::as_str).collect();
    let vb: Vec<&str> = tb.lineas.iter().map(String::as_str).collect();
    let d = TextDiff::configure()
        .algorithm(Algorithm::Myers)
        .deadline(fin)
        .diff_slices(&va, &vb);
    if Instant::now() >= fin {
        return None;
    }
    let (mut mas, mut menos) = (0u64, 0u64);
    for op in d.ops() {
        match *op {
            DiffOp::Equal { .. } => {}
            DiffOp::Delete { old_len, .. } => menos += old_len as u64,
            DiffOp::Insert { new_len, .. } => mas += new_len as u64,
            DiffOp::Replace {
                old_len, new_len, ..
            } => {
                menos += old_len as u64;
                mas += new_len as u64;
            }
        }
    }
    Some((mas, menos))
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: Duration = Duration::from_secs(2);

    fn utf16le(s: &str) -> Vec<u8> {
        let mut v = vec![0xFF, 0xFE];
        for u in s.encode_utf16() {
            v.extend(u.to_le_bytes());
        }
        v
    }

    fn utf16be(s: &str) -> Vec<u8> {
        let mut v = vec![0xFE, 0xFF];
        for u in s.encode_utf16() {
            v.extend(u.to_be_bytes());
        }
        v
    }

    fn tipos(c: &Comparacion) -> Vec<Tipo> {
        c.filas.iter().map(|f| f.tipo).collect()
    }

    #[test]
    fn utf8_quitar_anadir_y_modificar() {
        let a = "uno\ndos\ntres\ncuatro\n";
        let b = "uno\ndós\ntres\ncinco\ncuatro\n";
        let c = comparar(a.as_bytes(), b.as_bytes(), T).unwrap();
        assert_eq!(
            tipos(&c),
            [
                Tipo::Igual,
                Tipo::Modificada,
                Tipo::Igual,
                Tipo::Anadida,
                Tipo::Igual
            ]
        );
        assert_eq!((c.anadidas, c.quitadas), (2, 1));
        assert_eq!(c.cambios, [1, 3]);
        let m = &c.filas[1];
        assert_eq!(
            m.derecha.as_ref().unwrap().trozos,
            [(false, "d".into()), (true, "ó".into()), (false, "s".into())]
        );
        assert_eq!(m.izquierda.as_ref().unwrap().trozos[1], (true, "o".into()));
        assert_eq!(cifras(a.as_bytes(), b.as_bytes(), T), Some((2, 1)));
    }

    #[test]
    fn utf16_le_y_be_se_entienden() {
        let a = utf16le("hola\r\nmundo\r\n");
        let b = utf16be("hola\r\nmundo cruel\r\n");
        let c = comparar(&a, &b, T).unwrap();
        assert_eq!(c.izquierda, ("UTF-16 LE", "CRLF"));
        assert_eq!(c.derecha, ("UTF-16 BE", "CRLF"));
        assert_eq!(tipos(&c), [Tipo::Igual, Tipo::Modificada]);
        assert_eq!((c.anadidas, c.quitadas), (1, 1));
    }

    #[test]
    fn finales_mezclados_no_marcan_todo() {
        let a = "a\r\nb\r\nc\r\nd\r\n";
        let b = "a\nb\r\nC\nd\r\n";
        let c = comparar(a.as_bytes(), b.as_bytes(), T).unwrap();
        assert_eq!(c.derecha.1, "mixtos");
        assert_eq!(
            tipos(&c),
            [Tipo::Igual, Tipo::Igual, Tipo::Modificada, Tipo::Igual]
        );
        assert!(!c.solo_finales);
    }

    #[test]
    fn solo_cambian_los_finales() {
        let a = "a\r\nb\r\n";
        let b = "a\nb\n";
        let c = comparar(a.as_bytes(), b.as_bytes(), T).unwrap();
        assert!(c.solo_finales && !c.identicas);
        assert!(c.cambios.is_empty());
        assert_eq!((c.izquierda.1, c.derecha.1), ("CRLF", "LF"));
        let i = comparar(a.as_bytes(), a.as_bytes(), T).unwrap();
        assert!(i.identicas && !i.solo_finales);
        // Con y sin marca de UTF-8: solo cambia la marca.
        let mut con = vec![0xEF, 0xBB, 0xBF];
        con.extend(b.as_bytes());
        assert!(comparar(b.as_bytes(), &con, T).unwrap().solo_finales);
    }

    #[test]
    fn binario_no_se_compara() {
        assert_eq!(
            comparar(&[0xFF, 0x00, 0x81], b"x", T),
            Err(NoComparable::NoEsTexto)
        );
        assert_eq!(cifras(b"a", &[0xC3], T), None);
    }

    #[test]
    fn vacios() {
        let c = comparar(b"", b"nuevo\n", T).unwrap();
        assert_eq!(tipos(&c), [Tipo::Anadida]);
        assert_eq!(c.izquierda.1, "—");
    }
}
