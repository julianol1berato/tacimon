//! Memória em detalhe: composição, PSI, swap, OOM e processos.
use crate::{
    componentes::{caixa, rotulo},
    formato::{AZUL, CLARO, LARANJA, Nivel, VERMELHO, gib},
};
use gtk::{Align, Orientation, prelude::*};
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

fn psi(t: &str) -> Option<f64> {
    let l = t.lines().find(|l| l.starts_with("some"))?;
    l.split_whitespace()
        .find_map(|c| c.strip_prefix("avg60=")?.parse().ok())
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

pub fn binario(b: u64) -> String {
    if b >= 1 << 30 {
        format!("{} GiB", gib(b))
    } else {
        format!("{} MiB", b >> 20)
    }
}

fn cor(n: Nivel) -> (f64, f64, f64) {
    match n {
        Nivel::Normal => AZUL,
        Nivel::Quente => LARANJA,
        Nivel::Critico => VERMELHO,
    }
}

/// Aplica a classe da cor do nível; `Normal` fica com a cor de origem.
pub fn pintar(w: &impl IsA<gtk::Widget>, n: Nivel) {
    for (classe, x) in [("quente", Nivel::Quente), ("critico", Nivel::Critico)] {
        if n == x {
            w.add_css_class(classe)
        } else {
            w.remove_css_class(classe)
        }
    }
}

fn texto(classe: &str, t: &str) -> gtk::Label {
    let l = rotulo(classe, 0.0);
    l.set_text(t);
    l
}

/// Nome com um "i" que explica ao passar o mouse.
fn com_dica(nome: &str, dica: &str) -> gtk::Box {
    let i = texto("dica", "i");
    i.set_xalign(0.5);
    i.set_valign(Align::Center);
    let b = caixa(
        Orientation::Horizontal,
        6,
        &[texto("fraco", nome).upcast_ref(), i.upcast_ref()],
    );
    b.set_tooltip_text(Some(dica));
    b
}

pub struct Painel {
    pub raiz: gtk::Box,
    pub topo: gtk::Box,
    titulo: gtk::Label,
    pct: gtk::Label,
    barra: gtk::DrawingArea,
    partes: Rc<Cell<([f64; 2], Nivel)>>,
    disponivel: gtk::Label,
    valores: [gtk::Label; 3],
    psi: gtk::Label,
    swap: gtk::Label,
    oom: gtk::Label,
    oom_antes: Cell<Option<u64>>,
    oom_quando: Cell<Option<Instant>>,
    processos: [(gtk::Label, gtk::Label); 3],
}

impl Painel {
    pub fn novo() -> Self {
        let (titulo, pct) = (rotulo("manchete", 0.0), rotulo("grande", 1.0));
        titulo.set_hexpand(true);
        let topo = caixa(
            Orientation::Horizontal,
            12,
            &[titulo.upcast_ref(), pct.upcast_ref()],
        );
        topo.set_cursor_from_name(Some("pointer"));

        let partes = Rc::new(Cell::new(([0.0; 2], Nivel::Normal)));
        let barra = gtk::DrawingArea::builder().content_height(22).build();
        let p = partes.clone();
        barra.set_draw_func(move |_, c, w, _| {
            let _ = desenhar(c, w as f64, p.get());
        });
        let disponivel = rotulo("titulo", 1.0);
        let l = texto("fraco", "Disponível");
        l.set_hexpand(true);
        l.set_xalign(1.0);
        let disp = caixa(
            Orientation::Horizontal,
            8,
            &[l.upcast_ref(), disponivel.upcast_ref()],
        );
        let composicao = caixa(
            Orientation::Vertical,
            2,
            &[barra.upcast_ref(), disp.upcast_ref()],
        );

        let lista = gtk::Box::new(Orientation::Vertical, 4);
        let linha = |nome: &gtk::Box, ponto: Option<usize>| {
            let v = gtk::Label::new(None);
            nome.set_hexpand(true);
            let l = gtk::Box::new(Orientation::Horizontal, 8);
            if let Some(i) = ponto {
                let d = gtk::DrawingArea::builder()
                    .content_width(10)
                    .content_height(10)
                    .build();
                d.set_valign(Align::Center);
                let p = partes.clone();
                d.set_draw_func(move |_, c, w, h| {
                    let k = [cor(p.get().1), CLARO, (0.357, 0.376, 0.416)][i];
                    c.set_source_rgb(k.0, k.1, k.2);
                    c.arc(
                        w as f64 / 2.0,
                        h as f64 / 2.0,
                        4.5,
                        0.0,
                        std::f64::consts::TAU,
                    );
                    let _ = c.fill();
                });
                l.append(&d);
            }
            l.append(nome);
            l.append(&v);
            lista.append(&l);
            v
        };
        let simples = |t: &str| {
            caixa(
                Orientation::Horizontal,
                0,
                &[texto("fraco", t).upcast_ref()],
            )
        };
        let valores = [
            linha(&simples("Em uso"), Some(0)),
            linha(
                &com_dica(
                    "Cache",
                    "MemAvailable − MemFree: page cache e slab recuperáveis sob demanda.",
                ),
                Some(1),
            ),
            linha(&simples("Livre"), Some(2)),
        ];

        let grade = gtk::Box::builder()
            .homogeneous(true)
            .css_classes(["secao", "justa"])
            .build();
        let [psi, swap, oom] = [
            com_dica(
                "PSI",
                "some avg60: % do último minuto com ao menos uma tarefa parada à espera de memória.\nLaranja acima de 5%, vermelho acima de 15%.",
            ),
            simples("Swap"),
            com_dica(
                "OOM kills",
                "Processos mortos pelo kernel por falta de memória desde o boot (oom_kill).\nInclui contêiner que estourou o próprio limite; não inclui systemd-oomd.",
            ),
        ]
        .map(|n| {
            let v = rotulo("titulo", 0.0);
            grade.append(&caixa(Orientation::Vertical, 0, &[n.upcast_ref(), v.upcast_ref()]));
            v
        });

        let procs = gtk::Box::new(Orientation::Vertical, 2);
        procs.set_css_classes(&["secao", "justa"]);
        let cab = com_dica(
            "Processos",
            "RssAnon somado por nome. Não conta cache nem memória compartilhada.",
        );
        procs.append(&cab);
        let processos = std::array::from_fn(|_| {
            let (n, v) = (rotulo("proc", 0.0), rotulo("proc", 1.0));
            n.set_hexpand(true);
            n.set_ellipsize(gtk::pango::EllipsizeMode::End);
            procs.append(&caixa(
                Orientation::Horizontal,
                8,
                &[n.upcast_ref(), v.upcast_ref()],
            ));
            (n, v)
        });

        let raiz = caixa(
            Orientation::Vertical,
            10,
            &[
                topo.upcast_ref(),
                composicao.upcast_ref(),
                lista.upcast_ref(),
                grade.upcast_ref(),
                procs.upcast_ref(),
            ],
        );
        raiz.add_css_class("detalhe");
        raiz.set_visible(false);
        Self {
            raiz,
            topo,
            titulo,
            pct,
            barra,
            partes,
            disponivel,
            valores,
            psi,
            swap,
            oom,
            oom_antes: Cell::new(None),
            oom_quando: Cell::new(None),
            processos,
        }
    }

    pub fn mostrar(&self, m: &Memoria) {
        // O contador é acompanhado mesmo fechado, para destacar o que aconteceu nesse meio-tempo.
        if self
            .oom_antes
            .replace(Some(m.oom))
            .is_some_and(|a| m.oom > a)
        {
            self.oom_quando.set(Some(Instant::now()));
        }
        if !self.raiz.is_visible() {
            return;
        }
        let n = m.saude();
        self.titulo.set_text(match n {
            Nivel::Normal => "Memória saudável",
            Nivel::Quente => "Memória em atenção",
            Nivel::Critico => "Memória no limite",
        });
        self.pct.set_text(&format!("{:.0}%", m.pct()));
        pintar(&self.pct, n);
        pintar(&self.raiz, n);
        let t = m.total.max(1) as f64;
        self.partes
            .set(([m.usada() as f64 / t, m.cache() as f64 / t], n));
        self.raiz.queue_draw();
        self.barra.queue_draw();
        self.disponivel.set_text(&binario(m.disponivel));
        for (l, v) in self.valores.iter().zip([m.usada(), m.cache(), m.livre]) {
            l.set_text(&binario(v));
        }
        self.psi.set_text(
            &m.psi
                .map_or("–".into(), |p| format!("{p:.1}%").replace('.', ",")),
        );
        pintar(
            &self.psi,
            match m.psi.unwrap_or(0.0) {
                p if p > 15.0 => Nivel::Critico,
                p if p > 5.0 => Nivel::Quente,
                _ => Nivel::Normal,
            },
        );
        self.swap.set_text(&if m.swap_total == 0 {
            "–".into()
        } else {
            binario(m.swap_usada)
        });
        self.swap
            .set_tooltip_text(Some(&format!("Total: {}", binario(m.swap_total))));
        self.oom.set_text(&m.oom.to_string());
        let recente = self
            .oom_quando
            .get()
            .is_some_and(|q| q.elapsed() < OOM_RECENTE);
        pintar(
            &self.oom,
            if recente {
                Nivel::Critico
            } else {
                Nivel::Normal
            },
        );
        for (i, (n, v)) in self.processos.iter().enumerate() {
            let (a, b) = m
                .processos
                .get(i)
                .map_or((String::new(), String::new()), |(n, b)| {
                    (n.clone(), binario(*b))
                });
            n.set_text(&a);
            v.set_text(&b);
        }
    }
}

/// Barra em uso + cache + livre, com um colchete marcando o disponível.
fn desenhar(
    c: &gtk::cairo::Context,
    w: f64,
    ([u, k], n): ([f64; 2], Nivel),
) -> Result<(), gtk::cairo::Error> {
    use std::f64::consts::PI;
    let (h, r) = (12.0, 6.0);
    c.save()?;
    c.arc(r, r, r, PI / 2.0, 3.0 * PI / 2.0);
    c.arc(w - r, r, r, -PI / 2.0, PI / 2.0);
    c.close_path();
    c.clip();
    for (x, l, q) in [
        (0.0, 1.0, (0.357, 0.376, 0.416)),
        (0.0, u, cor(n)),
        (u, k, CLARO),
    ] {
        c.set_source_rgb(q.0, q.1, q.2);
        c.rectangle(x * w, 0.0, l * w, h);
        c.fill()?;
    }
    c.restore()?;
    c.set_source_rgb(0.663, 0.678, 0.71);
    c.set_line_width(1.0);
    let x = (u * w).floor() + 0.5;
    c.move_to(x, h + 3.0);
    c.line_to(x, h + 7.5);
    c.line_to(w - 0.5, h + 7.5);
    c.line_to(w - 0.5, h + 3.0);
    c.stroke()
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
