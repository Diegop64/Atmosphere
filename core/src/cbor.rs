//! CBOR determinista mínimo (RFC 8949, 4.2.1; PROTOCOLO 1.2): lo justo para los cuerpos que
//! firma o resume el núcleo, que son mapas con claves enteras pequeñas y valores enteros,
//! texto o bytes.
//!
//! Determinista quiere decir: longitudes definidas, enteros en su forma más corta y claves
//! del mapa en orden creciente (con claves enteras sin signo, el orden de sus bytes coincide
//! con el numérico). [`Mapa`] ordena las claves al codificar, así que da igual el orden en
//! que se añadan.

/// Un valor de un mapa CBOR.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Valor {
    /// Entero sin signo (tipo mayor 0).
    Entero(u64),
    /// Texto UTF-8 (tipo mayor 3).
    Texto(String),
    /// Bytes (tipo mayor 2).
    Bytes(Vec<u8>),
}

/// Un mapa CBOR con claves enteras sin signo.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Mapa {
    campos: Vec<(u64, Valor)>,
}

impl Mapa {
    /// Mapa vacío.
    pub fn nuevo() -> Self {
        Self::default()
    }

    /// Añade un campo. Una clave repetida sustituye a la anterior.
    pub fn con(mut self, clave: u64, valor: Valor) -> Self {
        self.campos.retain(|(k, _)| *k != clave);
        self.campos.push((clave, valor));
        self
    }

    /// Añade un campo solo si hay valor.
    pub fn con_opcional(self, clave: u64, valor: Option<Valor>) -> Self {
        match valor {
            Some(v) => self.con(clave, v),
            None => self,
        }
    }

    /// Codificación determinista.
    pub fn codificar(&self) -> Vec<u8> {
        let mut campos: Vec<&(u64, Valor)> = self.campos.iter().collect();
        campos.sort_by_key(|(k, _)| *k);
        let mut out = Vec::new();
        cabecera(&mut out, 5, campos.len() as u64);
        for (k, v) in campos {
            cabecera(&mut out, 0, *k);
            match v {
                Valor::Entero(n) => cabecera(&mut out, 0, *n),
                Valor::Texto(t) => {
                    cabecera(&mut out, 3, t.len() as u64);
                    out.extend_from_slice(t.as_bytes());
                }
                Valor::Bytes(b) => {
                    cabecera(&mut out, 2, b.len() as u64);
                    out.extend_from_slice(b);
                }
            }
        }
        out
    }
}

/// Cabecera de un elemento: tipo mayor y argumento en su forma más corta.
fn cabecera(out: &mut Vec<u8>, mayor: u8, n: u64) {
    let m = mayor << 5;
    if n < 24 {
        out.push(m | n as u8);
    } else if n <= u64::from(u8::MAX) {
        out.push(m | 24);
        out.push(n as u8);
    } else if n <= u64::from(u16::MAX) {
        out.push(m | 25);
        out.extend_from_slice(&(n as u16).to_be_bytes());
    } else if n <= u64::from(u32::MAX) {
        out.push(m | 26);
        out.extend_from_slice(&(n as u32).to_be_bytes());
    } else {
        out.push(m | 27);
        out.extend_from_slice(&n.to_be_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(b: &[u8]) -> String {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    /// Ejemplos del apéndice A de la RFC 8949.
    #[test]
    fn enteros_y_textos_como_la_rfc() {
        let uno = |v: Valor| Mapa::nuevo().con(0, v).codificar()[2..].to_vec();
        assert_eq!(hex(&uno(Valor::Entero(0))), "00");
        assert_eq!(hex(&uno(Valor::Entero(23))), "17");
        assert_eq!(hex(&uno(Valor::Entero(24))), "1818");
        assert_eq!(hex(&uno(Valor::Entero(100))), "1864");
        assert_eq!(hex(&uno(Valor::Entero(1000))), "1903e8");
        assert_eq!(hex(&uno(Valor::Entero(1_000_000))), "1a000f4240");
        assert_eq!(
            hex(&uno(Valor::Entero(1_000_000_000_000))),
            "1b000000e8d4a51000"
        );
        assert_eq!(hex(&uno(Valor::Texto("IETF".into()))), "6449455446");
        assert_eq!(hex(&uno(Valor::Texto("ü".into()))), "62c3bc");
        assert_eq!(hex(&uno(Valor::Bytes(vec![1, 2, 3, 4]))), "4401020304");
    }

    #[test]
    fn el_orden_de_las_claves_no_depende_de_como_se_anaden() {
        let a = Mapa::nuevo()
            .con(3, Valor::Entero(1))
            .con(1, Valor::Texto("a".into()))
            .con(2, Valor::Bytes(vec![9]));
        let b = Mapa::nuevo()
            .con(1, Valor::Texto("a".into()))
            .con(2, Valor::Bytes(vec![9]))
            .con(3, Valor::Entero(1));
        assert_eq!(a.codificar(), b.codificar());
        // {1: "a", 2: h'09', 3: 1}
        assert_eq!(hex(&a.codificar()), "a3016161024109".to_string() + "0301");
        // Clave repetida: gana la última.
        let c = Mapa::nuevo()
            .con(1, Valor::Entero(1))
            .con(1, Valor::Entero(2));
        assert_eq!(hex(&c.codificar()), "a10102");
        assert_eq!(Mapa::nuevo().con_opcional(1, None).codificar(), vec![0xa0]);
    }
}
