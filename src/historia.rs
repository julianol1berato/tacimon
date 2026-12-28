//! Histórico de 7 dias (um ponto por minuto), eventos e previsão de disco cheio.
use crate::sensores::Amostra;
use std::{
    fs,
    io::Write,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

const GUARDAR: u64 = 7 * 86400;
/// Janela usada para medir o ritmo do disco.
const RITMO: u64 = 15 * 60;

/// Início do texto dos eventos de OOM em contêiner.
pub const OOM: &str = "OOM kill em ";

/// Máximos do minuto. `t` em segundos desde 1970.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Ponto {
    pub t: u64,
    /// Processador (°C), placa de vídeo (°C), memória (%) e disco (%).
    pub v: [f32; 4],
    pub usado: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Evento {
    pub t: u64,
    pub texto: String,
}

#[derive(Default)]
pub struct Historia {
    pub pontos: Vec<Ponto>,
    pub eventos: Vec<Evento>,
    arquivo: Option<PathBuf>,
    atual: Ponto,
}

pub fn agora() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Pasta de estado do usuário.
pub fn base() -> Option<PathBuf> {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/state")))
}

fn caminho() -> Option<PathBuf> {
    base().map(|p| p.join("tacimon/historico.tsv"))
}

impl Historia {
    pub fn carregar() -> Self {
        let arquivo = caminho();
        let t = arquivo
            .as_ref()
            .and_then(|p| fs::read_to_string(p).ok())
            .unwrap_or_default();
        let mut h = Self {
            arquivo,
            ..Self::ler(&t)
        };
        h.podar(agora());
        h
    }

    /// Dados inventados para `--simular`. Não grava nada.
    pub fn falsa(a: &Amostra, fim: u64) -> Self {
        let total = (a.disco_usado + a.disco_livre) as f64;
        let mut h = Self::default();
        for i in (1..1440u64).rev() {
            let onda = (i as f64 * 0.7).sin() * 3.0 + (i as f64 * 0.13).sin() * 2.0;
            let build = (300..480).contains(&i) || i < 200;
            let usado = a.disco_usado as f64 - (i.min(200) as f64) / 60.0 * 40e9;
            // Nos últimos 15 minutos, chega aos valores lidos agora.
            let perto = 1.0 - (i as f64 / 15.0).min(1.0);
            let ate = |v: f64, alvo: f64| (v + (alvo - v) * perto) as f32;
            let gpu = a.gpu.as_ref().map_or(46.0, |g| g.temp);
            h.pontos.push(Ponto {
                t: fim - i * 60,
                v: [
                    ate(
                        if build { 82.0 } else { 40.0 } + onda,
                        a.cpu_temp.unwrap_or(40.0),
                    ),
                    ate(46.0 + onda / 2.0, gpu),
                    ate(if build { 78.0 } else { 30.0 } + onda, a.mem.pct()),
                    (usado / total * 100.0) as f32,
                ],
                usado: usado as u64,
            });
        }
        h.eventos.push(Evento {
            t: fim - 380 * 60,
            texto: "OOM kill em worker, limite 512 MiB".into(),
        });
        h
    }

    fn ler(texto: &str) -> Self {
        let mut h = Self::default();
        // Uma linha cortada por queda de energia é ignorada.
        for l in texto.lines() {
            let c: Vec<&str> = l.split('\t').collect();
            match c[..] {
                ["p", t, a, b, m, d, u] => {
                    if let (Ok(t), Ok(a), Ok(b), Ok(m), Ok(d), Ok(usado)) = (
                        t.parse(),
                        a.parse(),
                        b.parse(),
                        m.parse(),
                        d.parse(),
                        u.parse(),
                    ) {
                        h.pontos.push(Ponto {
                            t,
                            v: [a, b, m, d],
                            usado,
                        });
                    }
                }
                ["e", t, texto] => {
                    if let Ok(t) = t.parse() {
                        h.eventos.push(Evento {
                            t,
                            texto: texto.into(),
                        });
                    }
                }
                _ => {}
            }
        }
        h.pontos.sort_by_key(|p| p.t);
        h.eventos.sort_by_key(|e| e.t);
        h
    }

    /// Tira o que passou do prazo ou está no futuro (relógio corrigido) e regrava o arquivo.
    fn podar(&mut self, agora: u64) {
        let vale = |t: u64| t + GUARDAR >= agora && t <= agora;
        let antes = self.pontos.len() + self.eventos.len();
        self.pontos.retain(|p| vale(p.t));
        self.eventos.retain(|e| vale(e.t));
        if antes == self.pontos.len() + self.eventos.len() {
            return;
        }
        let Some(p) = &self.arquivo else { return };
        let t: String = self
            .pontos
            .iter()
            .map(linha_ponto)
            .chain(self.eventos.iter().map(linha_evento))
            .collect();
        let novo = p.with_extension("novo");
        if let Err(e) = fs::write(&novo, t).and_then(|_| fs::rename(&novo, p)) {
            eprintln!("tacimon: histórico: {e}");
        }
    }

    fn gravar(&self, linha: &str) {
        let Some(p) = &self.arquivo else { return };
        let r = p
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|_| fs::OpenOptions::new().create(true).append(true).open(p))
            .and_then(|mut f| f.write_all(linha.as_bytes()));
        if let Err(e) = r {
            eprintln!("tacimon: histórico: {e}");
        }
    }

    pub fn registrar(&mut self, a: &Amostra, agora: u64) {
        let v = [
            a.cpu_temp.unwrap_or(0.0),
            a.gpu.as_ref().map_or(0.0, |g| g.temp),
            a.mem.pct(),
            a.disco_pct(),
        ];
        if self.atual.t == 0 {
            self.atual.t = agora;
        }
        for (x, n) in self.atual.v.iter_mut().zip(v) {
            *x = x.max(n as f32);
        }
        self.atual.v[3] = v[3] as f32;
        self.atual.usado = a.disco_usado;
        if agora.abs_diff(self.atual.t) < 60 {
            return;
        }
        let p = Ponto {
            t: agora,
            ..std::mem::take(&mut self.atual)
        };
        if self.pontos.last().is_some_and(|u| u.t >= p.t)
            || self
                .pontos
                .first()
                .is_some_and(|x| x.t + GUARDAR + 86400 < p.t)
        {
            self.podar(p.t.saturating_sub(1));
        }
        self.gravar(&linha_ponto(&p));
        self.pontos.push(p);
    }

    pub fn evento(&mut self, t: u64, texto: &str) {
        let e = Evento {
            t,
            texto: texto.replace(['\t', '\n'], " "),
        };
        self.gravar(&linha_evento(&e));
        self.eventos.push(e);
    }

    pub fn desde(&self, t: u64) -> &[Ponto] {
        &self.pontos[self.pontos.partition_point(|p| p.t < t)..]
    }

    /// Bytes por segundo nos últimos 15 minutos; exige ao menos 5 para não extrapolar um pico.
    pub fn ritmo(&self, usado: u64, agora: u64) -> Option<f64> {
        let p = self.desde(agora.saturating_sub(RITMO)).first()?;
        let dt = agora.checked_sub(p.t).filter(|d| *d >= 300)?;
        Some((usado as f64 - p.usado as f64) / dt as f64)
    }
}

/// Segundos até encher. Só quando o ritmo passa de 1 GB/h e o prazo é menor que 2 dias.
pub fn previsao(ritmo: Option<f64>, livre: u64) -> Option<u64> {
    let r = ritmo.filter(|r| *r * 3600.0 >= 1e9)?;
    let s = livre as f64 / r;
    (s < 2.0 * 86400.0).then_some(s as u64)
}

/// "~3 h 10 min", arredondado para não passar uma precisão que não existe.
pub fn prazo(s: u64) -> String {
    let m = s / 60;
    match m {
        0..5 => "menos de 5 min".into(),
        5..60 => format!("~{} min", m / 5 * 5),
        60..600 if m % 60 >= 10 => format!("~{} h {} min", m / 60, m % 60 / 10 * 10),
        _ => format!("~{} h", m / 60),
    }
}

fn linha_ponto(p: &Ponto) -> String {
    let [a, b, m, d] = p.v;
    format!("p\t{}\t{a:.0}\t{b:.0}\t{m:.1}\t{d:.2}\t{}\n", p.t, p.usado)
}

fn linha_evento(e: &Evento) -> String {
    format!("e\t{}\t{}\n", e.t, e.texto)
}

#[cfg(test)]
mod testes {
    use super::*;
    fn p(t: u64, usado: u64) -> Ponto {
        Ponto {
            t,
            v: [50.0, 40.0, 30.5, 78.25],
            usado,
        }
    }
    #[test]
    fn ida_e_volta_ignora_linha_cortada() {
        let e = Evento {
            t: 70,
            texto: "OOM kill em a".into(),
        };
        let t = linha_ponto(&p(60, 9)) + &linha_evento(&e) + "p\t120\t50\t4";
        let h = Historia::ler(&t);
        assert_eq!((h.pontos, h.eventos), (vec![p(60, 9)], vec![e]));
    }
    #[test]
    fn previsao_pelo_ritmo_recente() {
        let gb = 1_000_000_000;
        // Um salto antigo não entra na conta.
        let h = Historia {
            pontos: vec![p(0, 0), p(10_000, 500 * gb), p(10_600, 520 * gb)],
            ..Default::default()
        };
        let r = h.ritmo(530 * gb, 10_900);
        assert_eq!(r.unwrap().round() as u64, 30 * gb / 900);
        assert_eq!(previsao(r, 60 * gb), Some(1800));
        assert_eq!(h.ritmo(530 * gb, 10_000 + 100), None);
        assert_eq!(previsao(Some(1000.0), gb), None);
        assert_eq!(previsao(Some(-5e7), gb), None);
    }
    #[test]
    fn um_ponto_por_minuto_com_o_maximo() {
        let mut h = Historia::default();
        let a = |c| Amostra {
            cpu_temp: Some(c),
            ..Default::default()
        };
        for (t, c) in [(1000, 50.0), (1030, 90.0), (1060, 60.0), (1062, 55.0)] {
            h.registrar(&a(c), t);
        }
        assert_eq!(h.pontos.len(), 1);
        assert_eq!((h.pontos[0].t, h.pontos[0].v[0]), (1060, 90.0));
    }
    #[test]
    fn poda_passado_e_futuro() {
        let mut h = Historia {
            pontos: vec![p(1, 0), p(GUARDAR + 50, 0), p(GUARDAR + 900, 0)],
            ..Default::default()
        };
        h.podar(GUARDAR + 100);
        assert_eq!(h.pontos, [p(GUARDAR + 50, 0)]);
    }
    #[test]
    fn prazos() {
        assert_eq!(
            [100, 2500, 11_500, 7300, 90_000].map(prazo),
            ["menos de 5 min", "~40 min", "~3 h 10 min", "~2 h", "~25 h"]
        );
    }
}
