//! Memória em detalhe: composição, PSI, swap, OOM e processos.
use crate::{
    componentes::{Tabela, barra, caixa, metricas, pintar, por_dica},
    formato::{CACHE, Cor, Nivel, binario, cor, decimal, nivel, psi},
};
use gtk::{Orientation, prelude::*};
use std::{
    cell::Cell,
    collections::HashMap,
    fs,
    rc::Rc,
    time::{Duration, Instant},
};

/// Tempo em que um OOM kill novo fica destacado.
const OOM_RECENTE: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Memoria {
    pub total: u64,
    pub disponivel: u64,
    pub livre: u64,
    pub swap_total: u64,
    pub swap_usada: u64,
    /// PSI `some avg60`, em %. `None` se o kernel não expõe.
    pub psi: Option<f64>,
    /// Desde o boot. Inclui estouro de limite de contêiner.
    pub oom: u64,
    /// (nome, RssAnon somado). Só é lido com o painel aberto.
    pub processos: Vec<(String, u64)>,
}

impl Memoria {
    pub fn ler(detalhar: bool) -> Self {
        let arq = |p: &str| fs::read_to_string(p).unwrap_or_default();
        Self {
            psi: psi(&arq("/proc/pressure/memory")),
            oom: oom(&arq("/proc/vmstat")),
            processos: if detalhar { processos() } else { vec![] },
            ..meminfo(&arq("/proc/meminfo"))
        }
    }

    pub fn usada(&self) -> u64 {
        self.total.saturating_sub(self.disponivel)
    }

    /// O que o kernel pode recuperar. Com `livre`, soma exatamente o disponível.
    pub fn cache(&self) -> u64 {
        self.disponivel.saturating_sub(self.livre)
    }

    pub fn pct(&self) -> f64 {
        self.usada() as f64 * 100.0 / self.total.max(1) as f64
    }

    pub fn saude(&self) -> Nivel {
        if self.total == 0 {
            return Nivel::Normal;
        }
        let (disp, psi) = (100.0 - self.pct(), self.psi.unwrap_or(0.0));
        if disp < 5.0 || psi > 15.0 {
            Nivel::Critico
        } else if disp < 15.0 || psi > 5.0 {
            Nivel::Quente
        } else {
            Nivel::Normal
        }
    }
}

fn meminfo(t: &str) -> Memoria {
    let campo = |n: &str| {
        t.lines()
            .find_map(|l| {
                l.strip_prefix(n)?
                    .strip_prefix(':')?
                    .split_whitespace()
                    .next()?
                    .parse::<u64>()
                    .ok()
            })
            .unwrap_or(0)
            * 1024
    };
    let disponivel = campo("MemAvailable");
    let swap_total = campo("SwapTotal");
    Memoria {
        total: campo("MemTotal"),
        disponivel,
        // Perto do limite, MemAvailable pode ficar abaixo de MemFree.
        livre: campo("MemFree").min(disponivel),
        swap_total,
        swap_usada: swap_total.saturating_sub(campo("SwapFree")),
        ..Default::default()
    }
}

fn oom(t: &str) -> u64 {
    t.lines()
        .find_map(|l| l.strip_prefix("oom_kill ")?.trim().parse().ok())
        .unwrap_or(0)
}

fn processos() -> Vec<(String, u64)> {
    let Ok(d) = fs::read_dir("/proc") else {
        return vec![];
    };
    maiores(
        d.flatten()
            .filter(|e| e.file_name().as_encoded_bytes()[0].is_ascii_digit())
            // O processo pode terminar durante a leitura.
            .filter_map(|e| status(&fs::read_to_string(e.path().join("status")).ok()?)),
    )
}

/// RssAnon não conta páginas de arquivo compartilhadas, que somariam em dobro.
fn status(t: &str) -> Option<(String, u64)> {
    let campo = |n: &str| t.lines().find_map(|l| l.strip_prefix(n)).map(str::trim);
    let kb: u64 = campo("RssAnon:")?.split_whitespace().next()?.parse().ok()?;
    Some((campo("Name:")?.to_string(), kb * 1024))
}

fn maiores(p: impl Iterator<Item = (String, u64)>) -> Vec<(String, u64)> {
    let mut soma: HashMap<String, u64> = HashMap::new();
    for (n, b) in p {
        *soma.entry(n).or_default() += b;
    }
    let mut v: Vec<_> = soma.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v.truncate(3);
    v
}

pub struct Painel {
    pub raiz: gtk::Box,
    barra: gtk::DrawingArea,
    fatias: Rc<Cell<[(f64, Cor); 3]>>,
    valores: [gtk::Label; 3],
    saude: [gtk::Label; 3],
    oom_antes: Cell<Option<u64>>,
    oom_quando: Cell<Option<Instant>>,
    processos: Tabela,
}

impl Painel {
    pub fn novo() -> Self {
        let fatias = Rc::new(Cell::new([(0.0, CACHE); 3]));
        let barra = barra(&fatias);
        let (g1, valores) = metricas([
            ("Em uso", ""),
            ("Cache", "Recuperável sob demanda"),
            ("Livre", ""),
        ]);
        let (g2, saude) = metricas([
            ("PSI", "Espera por memória, média de 60 s"),
            ("Swap", ""),
            ("OOM kills", "Desde o boot, inclui contêineres"),
        ]);
        let processos = Tabela::nova(&["Processo", "RssAnon"], &[80], 3);
        processos.raiz.set_tooltip_text(Some(
            "Somado por nome. Não conta cache nem memória compartilhada.",
        ));
        let raiz = caixa(
            Orientation::Vertical,
            16,
            &[
                barra.upcast_ref(),
                g1.upcast_ref(),
                g2.upcast_ref(),
                processos.raiz.upcast_ref(),
            ],
        );
        Self {
            raiz,
            barra,
            fatias,
            valores,
            saude,
            oom_antes: Cell::new(None),
            oom_quando: Cell::new(None),
            processos,
        }
    }

    pub fn mostrar(&self, m: &Memoria, aberto: bool) {
        // O contador é acompanhado mesmo fechado, para destacar o que aconteceu nesse meio-tempo.
        if self
            .oom_antes
            .replace(Some(m.oom))
            .is_some_and(|a| m.oom > a)
        {
            self.oom_quando.set(Some(Instant::now()));
        }
        if !aberto {
            return;
        }
        let t = m.total.max(1) as f64;
        self.fatias.set([
            (m.usada() as f64 / t, cor(m.saude())),
            (m.cache() as f64 / t, CACHE),
            (0.0, CACHE),
        ]);
        self.barra.queue_draw();
        por_dica(
            &self.barra,
            &format!("Disponível: {}", binario(m.disponivel)),
        );
        for (l, v) in self.valores.iter().zip([m.usada(), m.cache(), m.livre]) {
            l.set_text(&binario(v));
        }
        let [psi, swap, oom] = &self.saude;
        psi.set_text(&m.psi.map_or("–".into(), |p| format!("{}%", decimal(p))));
        pintar(psi, nivel(m.psi, 5.0, 15.0));
        swap.set_text(&if m.swap_total == 0 {
            "–".into()
        } else {
            binario(m.swap_usada)
        });
        por_dica(swap, &format!("Total: {}", binario(m.swap_total)));
        oom.set_text(&m.oom.to_string());
        let recente = self
            .oom_quando
            .get()
            .is_some_and(|q| q.elapsed() < OOM_RECENTE);
        pintar(
            oom,
            if recente {
                Nivel::Critico
            } else {
                Nivel::Normal
            },
        );
        self.processos.mostrar(
            &m.processos
                .iter()
                .map(|(n, b)| vec![(n.clone(), Nivel::Normal), (binario(*b), Nivel::Normal)])
                .collect::<Vec<_>>(),
        );
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    fn m(disp: u64, psi: f64) -> Nivel {
        Memoria {
            total: 100,
            disponivel: disp,
            psi: Some(psi),
            ..Default::default()
        }
        .saude()
    }
    #[test]
    fn partes_somam_o_total() {
        let x = meminfo(
            "MemTotal: 100 kB\nMemFree: 5 kB\nMemAvailable: 60 kB\nSwapTotal: 10 kB\nSwapFree: 7 kB\n",
        );
        assert_eq!(
            (x.usada(), x.cache(), x.livre, x.swap_usada),
            (40960, 56320, 5120, 3072)
        );
        // MemAvailable menor que MemFree
        let y = meminfo("MemTotal: 100 kB\nMemFree: 8 kB\nMemAvailable: 3 kB\n");
        assert_eq!(y.usada() + y.cache() + y.livre, y.total);
    }
    #[test]
    fn saude_por_disponivel_e_psi() {
        assert_eq!(
            [m(50, 0.0), m(14, 0.0), m(4, 0.0)],
            [Nivel::Normal, Nivel::Quente, Nivel::Critico]
        );
        assert_eq!(
            [m(50, 5.0), m(50, 6.0), m(50, 16.0)],
            [Nivel::Normal, Nivel::Quente, Nivel::Critico]
        );
    }
    #[test]
    fn le_psi_e_oom() {
        let t = "some avg10=1.00 avg60=2.50 avg300=0.00 total=9\nfull avg10=0.00 avg60=9.00 avg300=0.00 total=1\n";
        assert_eq!(psi(t), Some(2.5));
        assert_eq!(psi(""), None);
        assert_eq!(oom("pgfault 1\noom_kill 3\noom_kill_x 9\n"), 3);
    }
    #[test]
    fn soma_processos_por_nome() {
        let s = |n: &str, k: u64| {
            status(&format!("Name:\t{n}\nVmRSS:\t9 kB\nRssAnon:\t {k} kB\n")).unwrap()
        };
        let v = maiores([s("a", 1), s("b", 5), s("a", 6), s("c", 2), s("d", 1)].into_iter());
        assert_eq!(
            v,
            [("a".into(), 7168), ("b".into(), 5120), ("c".into(), 2048)]
        );
        assert!(status("Name:\tkworker\n").is_none());
    }
}
