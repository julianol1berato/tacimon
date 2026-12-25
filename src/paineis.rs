//! Painéis de detalhe: processador, placa de vídeo, disco e Docker.
use crate::{
    componentes::*,
    disco::Ssd,
    docker::{Conteiner, Uso},
    formato::*,
    gpu::{Gpu, Limitador},
    historia::{self, Historia},
    sensores::Amostra,
};
use gtk::{Align, Orientation, prelude::*};
use std::{cell::Cell, rc::Rc};

/// Trecho do histórico mostrado no painel do disco.
const JANELA: u64 = 6 * 3600;

fn simples(t: impl Into<String>) -> (String, Nivel) {
    (t.into(), Nivel::Normal)
}

fn traco(t: Option<String>) -> String {
    t.unwrap_or("–".into())
}

fn botao_limpar() -> gtk::Button {
    let b = gtk::Button::with_label("Limpar Docker…");
    b.set_halign(Align::Start);
    b
}

fn ponto(k: Cor) -> gtk::DrawingArea {
    let d = gtk::DrawingArea::builder()
        .content_width(8)
        .content_height(8)
        .build();
    d.set_valign(Align::Center);
    d.set_draw_func(move |_, c, w, h| {
        c.set_source_rgb(k.0, k.1, k.2);
        c.rectangle(0.0, 0.0, w as f64, h as f64);
        let _ = c.fill();
    });
    d
}

/// Coluna do detalhe.
fn coluna(partes: &[&gtk::Widget]) -> gtk::Box {
    caixa(Orientation::Vertical, 16, partes)
}

/// 100% de um núcleo é 1,0: com muitos núcleos, 3140% não se lê.
fn em_nucleos(pct: f64) -> String {
    decimal(pct / 100.0)
}

pub struct Cpu {
    pub raiz: gtk::Box,
    nucleos: Nucleos,
    uso: [gtk::Label; 3],
    carga: [gtk::Label; 3],
    processos: Tabela,
}

impl Cpu {
    pub fn novo() -> Self {
        let nucleos = Nucleos::novo();
        let (g1, uso) = metricas([
            ("Clock", "Média dos núcleos"),
            ("PSI", "Espera por CPU, média de 60 s"),
            ("Throttling", "Cortes de clock por calor desde o boot"),
        ]);
        let (g2, carga) = metricas([("Load 1 min", ""), ("5 min", ""), ("15 min", "")]);
        let processos = Tabela::nova(&["Processo", "Núcleos"], &[80], 3);
        Self {
            raiz: coluna(&[
                nucleos.raiz.upcast_ref(),
                g1.upcast_ref(),
                g2.upcast_ref(),
                processos.raiz.upcast_ref(),
            ]),
            nucleos,
            uso,
            carga,
            processos,
        }
    }

    pub fn mostrar(&self, a: &Amostra) {
        let c = &a.cpu;
        self.nucleos.mostrar(&c.nucleos);
        let ghz = |k: Option<u64>| traco(k.map(|k| format!("{} GHz", decimal(k as f64 / 1e6))));
        let [clock, psi, termico] = &self.uso;
        clock.set_text(&ghz(c.clock));
        por_dica(clock, &format!("Máximo: {}", ghz(c.clock_max)));
        psi.set_text(&traco(c.psi.map(|p| format!("{}%", decimal(p)))));
        pintar(psi, nivel(c.psi, 10.0, 40.0));
        termico.set_text(&traco(c.throttling.map(|t| t.to_string())));
        pintar(
            termico,
            nivel(c.throttling.map(|t| t as f64), 1.0, f64::MAX),
        );
        for (l, v) in self.carga.iter().zip(&c.carga) {
            l.set_text(v);
        }
        self.processos.mostrar(
            &c.processos
                .iter()
                .map(|(n, p)| vec![simples(n), simples(em_nucleos(*p))])
                .collect::<Vec<_>>(),
        );
    }
}

pub struct PlacaDeVideo {
    pub raiz: gtk::Box,
    barra: gtk::DrawingArea,
    fatias: Rc<Cell<[(f64, Cor); 3]>>,
    vram: gtk::Label,
    memoria: gtk::Box,
    uso: [gtk::Label; 3],
    estado: [gtk::Label; 3],
    processos: Tabela,
}

impl PlacaDeVideo {
    pub fn novo() -> Self {
        let fatias = Rc::new(Cell::new([(0.0, AZUL); 3]));
        let barra = barra(&fatias);
        let vram = rotulo("fraco", 1.0);
        let nome = texto("fraco", "VRAM");
        nome.set_hexpand(true);
        let memoria = caixa(
            Orientation::Vertical,
            6,
            &[
                barra.upcast_ref(),
                caixa(
                    Orientation::Horizontal,
                    8,
                    &[nome.upcast_ref(), vram.upcast_ref()],
                )
                .upcast_ref(),
            ],
        );
        let (g1, uso) = metricas([("Clock", ""), ("Ventoinha", ""), ("Potência", "")]);
        let (g2, estado) = metricas([
            ("Estado", ""),
            ("Limitador", "O que reduz o clock agora"),
            ("", ""),
        ]);
        let processos = Tabela::nova(&["Processo", "VRAM"], &[80], 4);
        Self {
            raiz: coluna(&[
                memoria.upcast_ref(),
                g1.upcast_ref(),
                g2.upcast_ref(),
                processos.raiz.upcast_ref(),
            ]),
            barra,
            fatias,
            vram,
            memoria,
            uso,
            estado,
            processos,
        }
    }

    pub fn mostrar(&self, g: &Gpu) {
        let d = &g.detalhe;
        self.memoria.set_visible(g.mem.is_some());
        if let Some((u, t)) = g.mem {
            let f = u as f64 / t.max(1) as f64;
            let n = nivel(Some(f * 100.0), 90.0, 97.0);
            self.fatias.set([(f, cor(n)), (0.0, AZUL), (0.0, AZUL)]);
            self.barra.queue_draw();
            self.vram
                .set_text(&format!("{} de {} MiB", u >> 20, t >> 20));
        }
        let [clock, ventoinha, potencia] = &self.uso;
        clock.set_text(&traco(d.clock.map(|c| format!("{c} MHz"))));
        por_dica(
            clock,
            &d.clock_max
                .map_or(String::new(), |c| format!("Máximo: {c} MHz")),
        );
        ventoinha.set_text(&traco(d.ventoinha.map(|v| format!("{v}%"))));
        potencia.set_text(&match (d.consumo, d.limite) {
            (Some(c), Some(l)) => format!("{c:.0} / {l:.0} W"),
            (Some(c), None) => format!("{c:.0} W"),
            (None, Some(l)) => format!("máx. {l:.0} W"),
            _ => "–".into(),
        });
        let (t, n) = match d.limitador {
            None => ("–", Nivel::Normal),
            Some(Limitador::Nenhum) => ("nenhum", Nivel::Normal),
            Some(Limitador::Potencia) => ("potência", Nivel::Quente),
            Some(Limitador::Temperatura) => ("temperatura", Nivel::Critico),
            Some(Limitador::Hardware) => ("hardware", Nivel::Critico),
        };
        self.estado[0].set_text(&traco(d.estado.clone()));
        self.estado[1].set_text(t);
        pintar(&self.estado[1], n);
        self.processos.raiz.set_visible(!d.processos.is_empty());
        self.processos.mostrar(
            &d.processos
                .iter()
                .map(|(n, b)| vec![simples(n), simples(binario(*b))])
                .collect::<Vec<_>>(),
        );
    }
}

pub struct Disco {
    pub raiz: gtk::Box,
    pub limpar: gtk::Button,
    grafico: Grafico,
    cheio: Rc<Cell<Option<u64>>>,
    agora: gtk::Label,
    futuro: gtk::Label,
    legenda: [(gtk::Box, gtk::Label); 3],
    io: [gtk::Label; 3],
    ssds: Tabela,
}

impl Disco {
    pub fn novo() -> Self {
        let cheio: Rc<Cell<Option<u64>>> = Rc::default();
        let f = cheio.clone();
        let grafico = Grafico::novo(62, move |c, w, h, k| {
            if let Some(s) = f.get() {
                let _ = k.projetar(c, w, h, s);
            }
        });
        let (agora, futuro) = (texto("fraco", "agora"), texto("fraco", "+3 h"));
        agora.set_hexpand(true);
        let inicio = texto("fraco", "há 6 h");
        // O histórico ocupa 2/3 da largura quando há previsão.
        inicio.set_width_request((290.0 * 2.0 / 3.0) as i32 - 18);
        let tempo = caixa(
            Orientation::Vertical,
            2,
            &[
                grafico.area.upcast_ref(),
                caixa(
                    Orientation::Horizontal,
                    0,
                    &[inicio.upcast_ref(), agora.upcast_ref(), futuro.upcast_ref()],
                )
                .upcast_ref(),
            ],
        );
        futuro.set_margin_end(MARGEM as i32);
        let lista = gtk::Box::new(Orientation::Vertical, 5);
        let legenda = [
            ("Sistema e arquivos", SISTEMA),
            ("Imagens e volumes", DADOS),
            ("Cache de build", CACHE),
        ]
        .map(|(nome, k)| {
            let (n, v) = (texto("proc", nome), rotulo("proc", 1.0));
            n.set_hexpand(true);
            let l = caixa(
                Orientation::Horizontal,
                8,
                &[ponto(k).upcast_ref(), n.upcast_ref(), v.upcast_ref()],
            );
            lista.append(&l);
            (l, v)
        });
        let (g, io) = metricas([
            ("Leitura", ""),
            ("Escrita", ""),
            ("PSI I/O", "Espera por disco, média de 60 s"),
        ]);
        let ssds = Tabela::nova(&["SSD", "Temp.", "Desgaste", "Escrito"], &[36, 58, 54], 4);
        let limpar = botao_limpar();
        Self {
            raiz: coluna(&[
                tempo.upcast_ref(),
                lista.upcast_ref(),
                g.upcast_ref(),
                ssds.raiz.upcast_ref(),
                limpar.upcast_ref(),
            ]),
            limpar,
            grafico,
            cheio,
            agora,
            futuro,
            legenda,
            io,
            ssds,
        }
    }

    pub fn mostrar(
        &self,
        a: &Amostra,
        docker: Option<&Uso>,
        ssds: &[Ssd],
        h: &Historia,
        cheio: Option<u64>,
        limite_nvme: f64,
    ) {
        let agora = historia::agora();
        let ini = agora - JANELA;
        let mut p: Vec<(u64, f64)> = h.desde(ini).iter().map(|p| (p.t, p.v[3] as f64)).collect();
        p.push((agora, a.disco_pct()));
        let menor = p.iter().map(|x| x.1).fold(100.0, f64::min);
        self.cheio.set(cheio);
        self.grafico.mostrar(Curva {
            pontos: p,
            ini,
            // Com previsão, metade da janela à direita mostra o futuro na mesma escala de tempo.
            fim: agora + if cheio.is_some() { JANELA / 2 } else { 0 },
            base: (menor - 10.0).max(0.0),
            topo: 100.0,
            laranja: 100.0,
            vermelho: 101.0,
            unidade: "%",
        });
        self.agora
            .set_xalign(if cheio.is_some() { 0.0 } else { 1.0 });
        self.agora
            .set_margin_end(if cheio.is_some() { 0 } else { MARGEM as i32 });
        self.futuro.set_visible(cheio.is_some());

        for (i, ((l, r), v)) in self.legenda.iter().zip(fatiar(a, docker)).enumerate() {
            l.set_visible(docker.is_some() || i == 0);
            r.set_text(&bytes(v));
        }
        self.limpar.set_visible(docker.is_some());

        self.io[0].set_text(&format!("{}/s", bytes(a.io.leitura as u64)));
        self.io[1].set_text(&format!("{}/s", bytes(a.io.escrita as u64)));
        let lat =
            a.io.latencia
                .map(|l| format!("Latência média: {} ms", decimal(l)));
        for l in &self.io[..2] {
            por_dica(l, lat.as_deref().unwrap_or_default());
        }
        self.io[2].set_text(&traco(a.io.psi.map(|p| format!("{}%", decimal(p)))));
        pintar(&self.io[2], nivel(a.io.psi, 5.0, 20.0));

        self.ssds.raiz.set_visible(!ssds.is_empty());
        let linhas: Vec<_> = ssds
            .iter()
            .map(|s| {
                // O sensor do kernel é mais recente que o SMART, atualizado a cada 10 min.
                let t = a
                    .nvme
                    .iter()
                    .find(|n| n.0 == s.serie)
                    .map(|n| n.1)
                    .or(s.temp);
                let grave = s.falhando || s.erros.is_some_and(|e| e > 0);
                vec![
                    (
                        curto(&s.modelo),
                        if grave { Nivel::Critico } else { Nivel::Normal },
                    ),
                    (graus(t), nivel(t, limite_nvme - 10.0, limite_nvme)),
                    (
                        traco(s.desgaste.map(|d| format!("{d:.0}%"))),
                        nivel(s.desgaste, 80.0, 95.0),
                    ),
                    simples(traco(s.escrito.map(tb))),
                ]
            })
            .collect();
        self.ssds.mostrar(&linhas);
        for ((l, _), s) in self.ssds.linhas.iter().zip(ssds) {
            por_dica(
                l,
                &format!(
                    "{}\n{} h ligado, {} erros de mídia{}",
                    s.modelo,
                    traco(s.horas.map(|h| h.to_string())),
                    traco(s.erros.map(|e| e.to_string())),
                    if s.falhando { "\nSMART: FALHANDO" } else { "" }
                ),
            );
        }
    }
}

fn tb(b: u64) -> String {
    format!("{} TB", decimal(b as f64 / 1e12))
}

/// "Samsung SSD 860 EVO 250GB" vira "860 EVO"; "WDC WDS500G1B0C-00S6U0", "WDS500G1B0C".
fn curto(m: &str) -> String {
    let capacidade = |p: &str| {
        let n = p.trim_end_matches(['G', 'T', 'B']);
        n.len() < p.len() && n.bytes().all(|b| b.is_ascii_digit())
    };
    let p: Vec<_> = m
        .split_whitespace()
        .filter(|p| *p != "SSD" && !capacidade(p))
        .map(|p| p.split('-').next().unwrap_or(p))
        .collect();
    // O nome completo, com a marca, fica na dica.
    p[usize::from(p.len() > 1)..].join(" ")
}

/// Só a partir de 1 GB/h: abaixo disso é ruído.
pub fn texto_ritmo(r: Option<f64>) -> String {
    match r.map(|r| r * 3600.0) {
        Some(h) if h.abs() >= 1e9 => {
            format!(
                "{}{}/h",
                if h > 0.0 { "+" } else { "−" },
                bytes(h.abs() as u64)
            )
        }
        _ => String::new(),
    }
}

/// Bytes de sistema, dados do Docker e cache.
pub fn fatiar(a: &Amostra, d: Option<&Uso>) -> [u64; 3] {
    let (dados, cache) = d.map_or((0, 0), |d| (d.dados, d.cache));
    [a.disco_usado.saturating_sub(dados + cache), dados, cache]
}

pub struct Docker {
    pub raiz: gtk::Box,
    pub limpar: gtk::Button,
    ativos: Tabela,
    oom: Tabela,
    imagens: Tabela,
    total: [gtk::Label; 3],
}

impl Docker {
    pub fn novo() -> Self {
        let ativos = Tabela::nova(&["Contêiner", "Núcleos", "RAM / limite"], &[52, 112], 5);
        ativos
            .raiz
            .set_tooltip_text(Some("RAM sem inactive_file, como no docker stats."));
        let oom = Tabela::nova(&["OOM kill, 24 h", ""], &[72], 3);
        let imagens = Tabela::nova(&["Maiores imagens", ""], &[72], 3);
        let (g, total) = metricas([
            ("Imagens", ""),
            ("Volumes", ""),
            ("Cache", "Inclui o que está em uso"),
        ]);
        let limpar = botao_limpar();
        Self {
            raiz: coluna(&[
                ativos.raiz.upcast_ref(),
                oom.raiz.upcast_ref(),
                imagens.raiz.upcast_ref(),
                g.upcast_ref(),
                limpar.upcast_ref(),
            ]),
            limpar,
            ativos,
            oom,
            imagens,
            total,
        }
    }

    pub fn mostrar(&self, v: &[Conteiner], d: Option<&Uso>, h: &Historia, ram: u64) {
        self.ativos.raiz.set_visible(!v.is_empty());
        self.ativos.mostrar(
            &v.iter()
                .take(5)
                .map(|c| {
                    // Sem limite próprio, o Docker informa a RAM da máquina.
                    let limite = c.limite.filter(|l| *l < ram);
                    let pct = limite.map(|l| c.mem as f64 * 100.0 / l as f64);
                    vec![
                        simples(&c.nome),
                        simples(traco(c.cpu.map(em_nucleos))),
                        (memoria(c.mem, limite), nivel(pct, 85.0, 97.0)),
                    ]
                })
                .collect::<Vec<_>>(),
        );
        let agora = historia::agora();
        let vitimas: Vec<_> = h
            .eventos
            .iter()
            .rev()
            .filter(|e| e.t + 86400 >= agora)
            .filter_map(|e| {
                let n = e.texto.strip_prefix(historia::OOM)?;
                let s = agora.saturating_sub(e.t);
                Some(vec![
                    (
                        n.to_string(),
                        if s < 600 {
                            Nivel::Critico
                        } else {
                            Nivel::Normal
                        },
                    ),
                    simples(if s < 60 {
                        "agora".into()
                    } else if s < 3600 {
                        format!("há {} min", s / 60)
                    } else {
                        format!("há {} h", s / 3600)
                    }),
                ])
            })
            .take(3)
            .collect();
        self.oom.raiz.set_visible(!vitimas.is_empty());
        self.oom.mostrar(&vitimas);
        let vazio = Uso::default();
        let u = d.unwrap_or(&vazio);
        self.imagens.raiz.set_visible(!u.maiores.is_empty());
        self.imagens.mostrar(
            &u.maiores
                .iter()
                .map(|(n, b)| vec![simples(n), simples(bytes(*b))])
                .collect::<Vec<_>>(),
        );
        for (l, v) in self.total.iter().zip([u.imagens, u.volumes, u.cache]) {
            // O primeiro cálculo de espaço pode demorar minutos.
            l.set_text(&traco(d.map(|_| bytes(v))));
        }
        self.limpar.set_sensitive(d.is_some());
    }
}

pub fn contar_ativos(n: usize) -> String {
    format!("{n} ativo{}", if n == 1 { "" } else { "s" })
}

fn memoria(uso: u64, limite: Option<u64>) -> String {
    match limite {
        Some(l) if l >= 1 << 30 => format!("{} / {} GiB", gib(uso), gib(l)),
        Some(l) => format!("{} / {} MiB", uso >> 20, l >> 20),
        None => binario(uso),
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn nomes_curtos_de_ssd() {
        assert_eq!(curto("Samsung SSD 860 EVO 250GB"), "860 EVO");
        assert_eq!(curto("WDC WDS500G1B0C-00S6U0"), "WDS500G1B0C");
        assert_eq!(curto("ADATA LEGEND 850 LITE"), "LEGEND 850 LITE");
        assert_eq!(curto(""), "");
    }
    #[test]
    fn textos() {
        assert_eq!(texto_ritmo(Some(1e10 / 3600.0)), "+10 GB/h");
        assert_eq!(texto_ritmo(Some(-1e10 / 3600.0)), "−10 GB/h");
        assert_eq!(texto_ritmo(Some(1000.0)), "");
        assert_eq!(memoria(400 << 20, Some(512 << 20)), "400 / 512 MiB");
        assert_eq!(memoria(3 << 30, Some(8 << 30)), "3,0 / 8,0 GiB");
    }
}
