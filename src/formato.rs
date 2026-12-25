//! Cores, níveis e números em texto.

pub type Cor = (f64, f64, f64);
pub const AZUL: Cor = (0.416, 0.663, 1.0);
/// Partes do disco e da memória. Laranja e vermelho são só para alerta.
pub const SISTEMA: Cor = (0.451, 0.482, 0.533);
pub const DADOS: Cor = (0.247, 0.498, 0.839);
pub const CACHE: Cor = (0.663, 0.804, 1.0);
pub const LARANJA: Cor = (1.0, 0.616, 0.302);
pub const VERMELHO: Cor = (1.0, 0.361, 0.361);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Nivel {
    Normal,
    Quente,
    Critico,
}

pub fn nivel(t: Option<f64>, laranja: f64, vermelho: f64) -> Nivel {
    match t {
        Some(t) if t >= vermelho => Nivel::Critico,
        Some(t) if t >= laranja => Nivel::Quente,
        _ => Nivel::Normal,
    }
}

pub fn bytes(b: u64) -> String {
    let (v, u) = match b {
        0..1_000_000 => (b as f64 / 1e3, "kB"),
        1_000_000..1_000_000_000 => (b as f64 / 1e6, "MB"),
        1_000_000_000..1_000_000_000_000 => (b as f64 / 1e9, "GB"),
        _ => (b as f64 / 1e12, "TB"),
    };
    let casas = if u == "TB" {
        2
    } else if v < 10.0 && u != "kB" {
        1
    } else {
        0
    };
    format!("{v:.casas$} {u}").replace('.', ",")
}

pub fn gib(b: u64) -> String {
    let v = b as f64 / 1_073_741_824.0;
    format!("{v:.*}", usize::from(v < 100.0)).replace('.', ",")
}

pub fn graus(t: Option<f64>) -> String {
    t.map_or("–".into(), |t| format!("{t:.0}°"))
}

pub fn inteiro(t: Option<f64>) -> String {
    format!("{:.0}", t.unwrap_or(0.0))
}

pub fn binario(b: u64) -> String {
    if b >= 1 << 30 {
        format!("{} GiB", gib(b))
    } else {
        format!("{} MiB", b >> 20)
    }
}

pub fn cor(n: Nivel) -> Cor {
    match n {
        Nivel::Normal => AZUL,
        Nivel::Quente => LARANJA,
        Nivel::Critico => VERMELHO,
    }
}

pub fn decimal(v: f64) -> String {
    format!("{v:.1}").replace('.', ",")
}

/// `some avg60` de /proc/pressure, em %.
pub fn psi(t: &str) -> Option<f64> {
    let l = t.lines().find(|l| l.starts_with("some"))?;
    l.split_whitespace()
        .find_map(|c| c.strip_prefix("avg60=")?.parse().ok())
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn cores_da_temperatura() {
        let n = |t| nivel(Some(t), 75.0, 98.0);
        assert_eq!(
            [n(74.0), n(75.0), n(97.0), n(98.0)],
            [Nivel::Normal, Nivel::Quente, Nivel::Quente, Nivel::Critico]
        );
        assert_eq!(nivel(None, 75.0, 98.0), Nivel::Normal);
    }
    #[test]
    fn formatos() {
        assert_eq!(bytes(610_000_000_000), "610 GB");
        assert_eq!(bytes(1_730_000_000_000), "1,73 TB");
        assert_eq!(bytes(2_340_000), "2,3 MB");
        assert_eq!(bytes(0), "0 kB");
        assert_eq!(gib(33_285_996_544), "31,0");
    }
}
