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
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

const CINZA: Cor = (0.357, 0.376, 0.416);
/// Trecho do histórico mostrado no painel do disco.
const JANELA: u64 = 6 * 3600;

/// Moldura comum: título e número grande; clicar no topo fecha.
pub struct Moldura {
    pub raiz: gtk::Box,
    pub topo: gtk::Box,
    titulo: gtk::Label,
    numero: gtk::Label,
}

impl Moldura {
    fn nova(titulo: &str, partes: &[&gtk::Widget]) -> Self {
        let (t, numero) = (texto("manchete", titulo), rotulo("grande", 1.0));
        t.set_hexpand(true);
        t.set_ellipsize(gtk::pango::EllipsizeMode::End);
        t.set_max_width_chars(1);
        let topo = caixa(
            Orientation::Horizontal,
            12,
            &[t.upcast_ref(), numero.upcast_ref()],
        );
        topo.set_cursor_from_name(Some("pointer"));
        let raiz = caixa(Orientation::Vertical, 10, &[topo.upcast_ref()]);
        partes.iter().for_each(|p| raiz.append(*p));
        raiz.add_css_class("detalhe");
        raiz.set_visible(false);
        Self {
            raiz,
            topo,
            titulo: t,
            numero,
        }
    }

    fn mostrar(&self, numero: &str, n: Nivel) {
        self.numero.set_text(numero);
        pintar(&self.numero, n);
        pintar(&self.raiz, n);
    }
}

/// Três medidas lado a lado: nome, com ou sem dica, e valor.
fn metricas(itens: [(&str, &str); 3]) -> (gtk::Box, [gtk::Label; 3]) {
    let grade = gtk::Box::builder()
        .homogeneous(true)
        .css_classes(["secao", "justa"])
        .build();
    let valores = itens.map(|(nome, dica)| {
        let n = if dica.is_empty() {
            caixa(
                Orientation::Horizontal,
                0,
                &[texto("fraco", nome).upcast_ref()],
            )
        } else {
            com_dica(nome, dica)
        };
        let v = rotulo("titulo", 0.0);
        grade.append(&caixa(
            Orientation::Vertical,
            0,
            &[n.upcast_ref(), v.upcast_ref()],
        ));
        v
    });
    (grade, valores)
}

/// A primeira coluna ocupa a sobra e é cortada com reticências; as outras têm largura fixa.
struct Tabela {
    raiz: gtk::Box,
    linhas: Vec<(gtk::Box, Vec<gtk::Label>)>,
}

impl Tabela {
    fn nova(cabecalho: &[&str], larguras: &[i32], linhas: usize) -> Self {
        let raiz = gtk::Box::new(Orientation::Vertical, 2);
        raiz.set_css_classes(&["secao", "justa"]);
        let linha = |classe: &str| {
            let l = gtk::Box::new(Orientation::Horizontal, 8);
            let c: Vec<_> = (0..=larguras.len())
                .map(|i| {
                    let r = rotulo(classe, if i == 0 { 0.0 } else { 1.0 });
                    if i == 0 {
                        r.set_hexpand(true);
                        r.set_max_width_chars(1);
                        r.set_ellipsize(gtk::pango::EllipsizeMode::End);
                    } else {
                        r.set_width_request(larguras[i - 1]);
                    }
                    l.append(&r);
                    r
                })
                .collect();
            raiz.append(&l);
            (l, c)
        };
        let (_, c) = linha("fraco");
        c.iter().zip(cabecalho).for_each(|(l, t)| l.set_text(t));
        let linhas = (0..linhas).map(|_| linha("proc")).collect();
        Self { raiz, linhas }
    }

    fn mostrar(&self, dados: &[Vec<(String, Nivel)>]) {
        for (i, (l, cols)) in self.linhas.iter().enumerate() {
            l.set_visible(i < dados.len());
            for (r, (t, n)) in cols.iter().zip(dados.get(i).into_iter().flatten()) {
                r.set_text(t);
                pintar(r, *n);
            }
        }
    }
}

fn simples(t: impl Into<String>) -> (String, Nivel) {
    (t.into(), Nivel::Normal)
}

fn traco(t: Option<String>) -> String {
    t.unwrap_or("–".into())
}

fn faixa(v: Option<f64>, laranja: f64, vermelho: f64) -> Nivel {
    nivel(v, laranja, vermelho)
}

fn botao_limpar() -> gtk::Button {
    let b = gtk::Button::with_label("Limpar Docker…");
    b.add_css_class("discreto");
    b.set_halign(Align::End);
    b
}

fn ponto(cor: Cor) -> gtk::DrawingArea {
    let d = gtk::DrawingArea::builder()
        .content_width(10)
        .content_height(10)
        .build();
    d.set_valign(Align::Center);
    d.set_draw_func(move |_, c, w, h| {
        c.set_source_rgb(cor.0, cor.1, cor.2);
        c.arc(
            w as f64 / 2.0,
            h as f64 / 2.0,
            4.5,
            0.0,
            std::f64::consts::TAU,
        );
        let _ = c.fill();
    });
    d
}

pub struct Cpu {
    pub m: Moldura,
    barras: gtk::DrawingArea,
    usos: Rc<RefCell<(Vec<f64>, Nivel)>>,
    uso: [gtk::Label; 3],
    carga: [gtk::Label; 3],
    processos: Tabela,
}

impl Cpu {
    pub fn novo() -> Self {
        let usos = Rc::new(RefCell::new((vec![], Nivel::Normal)));
        let barras = gtk::DrawingArea::builder().content_height(64).build();
        barras.set_tooltip_text(Some("Uso por CPU lógica"));
        let u = usos.clone();
        barras.set_draw_func(move |_, c, w, h| {
            let u = u.borrow();
            let _ = nucleos(c, w as f64, h as f64, &u.0, cor(u.1));
        });
        let (g1, uso) = metricas([
            ("Uso", ""),
            ("Clock", "Média de scaling_cur_freq."),
            ("Máximo", ""),
        ]);
        g1.set_css_classes(&[]);
        let (g2, carga) = metricas([
            ("Load 1/5/15", ""),
            (
                "PSI",
                "some avg60: % do último minuto com ao menos uma tarefa à espera de CPU.\nLaranja acima de 10%, vermelho acima de 40%.",
            ),
            (
                "Throttling",
                "package_throttle_count: vezes que o pacote reduziu o clock por temperatura desde o boot.",
            ),
        ]);
        // Três números não cabem num terço da largura.
        g2.set_homogeneous(false);
        for (i, l) in carga.iter().enumerate() {
            if let Some(c) = l.parent() {
                c.set_hexpand(i == 0);
                c.set_width_request(if i == 0 { -1 } else { 86 });
            }
        }
        let processos = Tabela::nova(&["Processos", "CPU"], &[80], 3);
        Self {
            m: Moldura::nova(
                "Processador",
                &[
                    barras.upcast_ref(),
                    g1.upcast_ref(),
                    g2.upcast_ref(),
                    processos.raiz.upcast_ref(),
                ],
            ),
            barras,
            usos,
            uso,
            carga,
            processos,
        }
    }

    pub fn mostrar(&self, a: &Amostra, n: Nivel) {
        let c = &a.cpu;
        self.m.mostrar(&graus(a.cpu_temp), n);
        *self.usos.borrow_mut() = (c.nucleos.clone(), n);
        self.barras.queue_draw();
        let ghz = |k: Option<u64>| traco(k.map(|k| format!("{} GHz", decimal(k as f64 / 1e6))));
        self.uso[0].set_text(&format!("{:.0}%", c.uso));
        self.uso[1].set_text(&ghz(c.clock));
        self.uso[2].set_text(&ghz(c.clock_max));
        self.carga[0].set_text(&c.carga);
        self.carga[1].set_text(&traco(c.psi.map(|p| format!("{}%", decimal(p)))));
        pintar(&self.carga[1], faixa(c.psi, 10.0, 40.0));
        self.carga[2].set_text(&traco(c.throttling.map(|t| t.to_string())));
        pintar(
            &self.carga[2],
            faixa(c.throttling.map(|t| t as f64), 1.0, f64::MAX),
        );
        self.processos.mostrar(
            &c.processos
                .iter()
                .map(|(n, p)| vec![simples(n), simples(format!("{p:.0}%"))])
                .collect::<Vec<_>>(),
        );
    }
}

fn nucleos(
    c: &gtk::cairo::Context,
    w: f64,
    h: f64,
    usos: &[f64],
    k: Cor,
) -> Result<(), gtk::cairo::Error> {
    if usos.is_empty() {
        return Ok(());
    }
    let n = usos.len() as f64;
    let vao = if n > 16.0 { 2.0 } else { 6.0 };
    let l = (w - vao * (n - 1.0)) / n;
    for (i, u) in usos.iter().enumerate() {
        let x = i as f64 * (l + vao);
        c.set_source_rgb(0.227, 0.239, 0.267);
        c.rectangle(x, 0.0, l, h);
        c.fill()?;
        c.set_source_rgb(k.0, k.1, k.2);
        let a = (u.clamp(0.0, 100.0) / 100.0 * h).max(1.0);
        c.rectangle(x, h - a, l, a);
        c.fill()?;
    }
    Ok(())
}

pub struct PlacaDeVideo {
    pub m: Moldura,
    barra: gtk::DrawingArea,
    fatia: Rc<Cell<(f64, Nivel)>>,
    vram: gtk::Label,
    memoria: gtk::Box,
    uso: [gtk::Label; 3],
    estado: [gtk::Label; 3],
    processos: Tabela,
}

impl PlacaDeVideo {
    pub fn novo() -> Self {
        let fatia = Rc::new(Cell::new((0.0, Nivel::Normal)));
        let barra = gtk::DrawingArea::builder().content_height(12).build();
        let f = fatia.clone();
        barra.set_draw_func(move |_, c, w, h| {
            let (v, n) = f.get();
            let _ = barra_fatias(c, w as f64, h as f64, &[(v, cor(n))]);
        });
        let vram = rotulo("fraco", 1.0);
        let nome = texto("fraco", "VRAM");
        nome.set_hexpand(true);
        let memoria = caixa(
            Orientation::Vertical,
            4,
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
        let (g1, uso) = metricas([("Uso", ""), ("Clock", ""), ("Ventoinha", "")]);
        g1.set_css_classes(&[]);
        let (g2, estado) = metricas([
            ("Estado", ""),
            ("Potência", ""),
            (
                "Limitador",
                "Motivo atual da redução de clock (clocks_event_reasons).\nOciosidade não conta.",
            ),
        ]);
        let processos = Tabela::nova(&["Processos", "VRAM"], &[80], 4);
        Self {
            m: Moldura::nova(
                "Placa de vídeo",
                &[
                    memoria.upcast_ref(),
                    g1.upcast_ref(),
                    g2.upcast_ref(),
                    processos.raiz.upcast_ref(),
                ],
            ),
            barra,
            fatia,
            vram,
            memoria,
            uso,
            estado,
            processos,
        }
    }

    pub fn mostrar(&self, g: &Gpu, n: Nivel) {
        let d = &g.detalhe;
        self.m.titulo.set_text(&g.nome);
        self.m.mostrar(&graus(Some(g.temp)), n);
        self.memoria.set_visible(g.mem.is_some());
        if let Some((u, t)) = g.mem {
            let f = u as f64 / t.max(1) as f64;
            self.fatia.set((f, faixa(Some(f * 100.0), 90.0, 97.0)));
            self.barra.queue_draw();
            self.vram
                .set_text(&format!("{} de {} MiB", u >> 20, t >> 20));
        }
        self.uso[0].set_text(&traco(g.uso.map(|u| format!("{u:.0}%"))));
        self.uso[1].set_text(&traco(d.clock.map(|c| format!("{c} MHz"))));
        self.uso[1].set_tooltip_text(d.clock_max.map(|c| format!("Máximo: {c} MHz")).as_deref());
        self.uso[2].set_text(&traco(d.ventoinha.map(|v| format!("{v}%"))));
        self.estado[0].set_text(&traco(d.estado.clone()));
        self.estado[1].set_text(&match (d.consumo, d.limite) {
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
        self.estado[2].set_text(t);
        pintar(&self.estado[2], n);
        self.processos.raiz.set_visible(!d.processos.is_empty());
        self.processos.mostrar(
            &d.processos
                .iter()
                .map(|(n, b)| vec![simples(n), simples(binario(*b))])
                .collect::<Vec<_>>(),
        );
    }
}

/// Valores do gráfico: (histórico, início, agora, fim do eixo, base, segundos até encher).
type Grafico = (Vec<(u64, f64)>, u64, u64, u64, f64, Option<u64>);

pub struct Disco {
    pub m: Moldura,
    pub limpar: gtk::Button,
    grafico: gtk::DrawingArea,
    dados: Rc<RefCell<Grafico>>,
    ritmo: gtk::Label,
    barra: gtk::DrawingArea,
    fatias: Rc<Cell<[f64; 3]>>,
    legenda: [(gtk::Box, gtk::Label); 4],
    io: [gtk::Label; 3],
    ssds: Tabela,
}

impl Disco {
    pub fn novo() -> Self {
        let dados: Rc<RefCell<Grafico>> = Rc::default();
        let grafico = gtk::DrawingArea::builder().content_height(56).build();
        let d = dados.clone();
        grafico.set_draw_func(move |_, c, w, h| {
            let _ = projecao(c, w as f64, h as f64, &d.borrow());
        });
        let (n, ritmo) = (texto("fraco", "últimas 6 h"), rotulo("fraco", 1.0));
        n.set_hexpand(true);
        let tempo = caixa(
            Orientation::Vertical,
            4,
            &[
                grafico.upcast_ref(),
                caixa(
                    Orientation::Horizontal,
                    8,
                    &[n.upcast_ref(), ritmo.upcast_ref()],
                )
                .upcast_ref(),
            ],
        );
        let fatias = Rc::new(Cell::new([0.0; 3]));
        let barra = barra_disco(&fatias);
        let lista = gtk::Box::new(Orientation::Vertical, 4);
        let legenda = [
            ("Sistema e arquivos", AZUL),
            ("Imagens e volumes Docker", CLARO),
            ("Cache de build", LARANJA),
            ("Livre", CINZA),
        ]
        .map(|(nome, k)| {
            let (n, v) = (texto("fraco", nome), gtk::Label::new(None));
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
            (
                "PSI I/O",
                "some avg60: % do último minuto com ao menos uma tarefa parada à espera de disco.\nLaranja acima de 5%, vermelho acima de 20%.",
            ),
        ]);
        let ssds = Tabela::nova(&["SSD", "Temp.", "Desgaste", "Escrito"], &[36, 58, 54], 4);
        let limpar = botao_limpar();
        Self {
            m: Moldura::nova(
                "Disco",
                &[
                    tempo.upcast_ref(),
                    barra.upcast_ref(),
                    lista.upcast_ref(),
                    g.upcast_ref(),
                    ssds.raiz.upcast_ref(),
                    limpar.upcast_ref(),
                ],
            ),
            limpar,
            grafico,
            dados,
            ritmo,
            barra,
            fatias,
            legenda,
            io,
            ssds,
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn mostrar(
        &self,
        a: &Amostra,
        docker: Option<&Uso>,
        ssds: &[Ssd],
        h: &Historia,
        ritmo: Option<f64>,
        cheio: Option<u64>,
        n: Nivel,
        limite_nvme: f64,
    ) {
        self.m.titulo.set_text(&cheio.map_or("Disco".into(), |s| {
            format!("Cheio em {}", historia::prazo(s))
        }));
        self.m.mostrar(&format!("{:.0}%", a.disco_pct()), n);
        self.ritmo.set_text(&texto_ritmo(ritmo));

        let agora = historia::agora();
        let ini = agora - JANELA;
        let mut p: Vec<(u64, f64)> = h.desde(ini).iter().map(|p| (p.t, p.v[3] as f64)).collect();
        p.push((agora, a.disco_pct()));
        let menor = p.iter().map(|x| x.1).fold(100.0, f64::min);
        // Com previsão, metade da janela à direita mostra o futuro na mesma escala de tempo.
        let fim = agora + if cheio.is_some() { JANELA / 2 } else { 0 };
        *self.dados.borrow_mut() = (p, ini, agora, fim, (menor - 10.0).max(0.0), cheio);
        self.grafico.queue_draw();

        let (f, v) = fatiar(a, docker);
        self.fatias.set(f);
        self.barra.queue_draw();
        for (i, ((l, r), v)) in self
            .legenda
            .iter()
            .zip([v[0], v[1], v[2], a.disco_livre])
            .enumerate()
        {
            l.set_visible(docker.is_some() || i == 0 || i == 3);
            r.set_text(&bytes(v));
        }
        self.limpar.set_visible(docker.is_some());

        self.io[0].set_text(&format!("{}/s", bytes(a.io.leitura as u64)));
        self.io[1].set_text(&format!("{}/s", bytes(a.io.escrita as u64)));
        let lat =
            a.io.latencia
                .map(|l| format!("Latência média: {} ms", decimal(l)));
        for l in &self.io[..2] {
            l.set_tooltip_text(lat.as_deref());
        }
        self.io[2].set_text(&traco(a.io.psi.map(|p| format!("{}%", decimal(p)))));
        pintar(&self.io[2], faixa(a.io.psi, 5.0, 20.0));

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
                    (graus(t), faixa(t, limite_nvme - 10.0, limite_nvme)),
                    (
                        traco(s.desgaste.map(|d| format!("{d:.0}%"))),
                        faixa(s.desgaste, 80.0, 95.0),
                    ),
                    simples(traco(s.escrito.map(tb))),
                ]
            })
            .collect();
        self.ssds.mostrar(&linhas);
        for ((l, _), s) in self.ssds.linhas.iter().zip(ssds) {
            l.set_tooltip_text(Some(&format!(
                "{}\n{} h ligado, {} erros de mídia{}",
                s.modelo,
                traco(s.horas.map(|h| h.to_string())),
                traco(s.erros.map(|e| e.to_string())),
                if s.falhando { "\nSMART: FALHANDO" } else { "" }
            )));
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

/// Frações da barra e bytes de sistema, dados do Docker e cache.
pub fn fatiar(a: &Amostra, d: Option<&Uso>) -> ([f64; 3], [u64; 3]) {
    let (dados, cache) = d.map_or((0, 0), |d| (d.dados, d.cache));
    let v = [a.disco_usado.saturating_sub(dados + cache), dados, cache];
    let total = (a.disco_usado + a.disco_livre).max(1) as f64;
    (v.map(|x| x as f64 / total), v)
}

pub fn barra_disco(fatias: &Rc<Cell<[f64; 3]>>) -> gtk::DrawingArea {
    let b = gtk::DrawingArea::builder().content_height(12).build();
    let f = fatias.clone();
    b.set_draw_func(move |_, c, w, h| {
        let [x, y, z] = f.get();
        let _ = barra_fatias(
            c,
            w as f64,
            h as f64,
            &[(x, AZUL), (y, CLARO), (z, LARANJA)],
        );
    });
    b
}

fn projecao(
    c: &gtk::cairo::Context,
    w: f64,
    h: f64,
    (p, ini, agora, fim, base, cheio): &Grafico,
) -> Result<(), gtk::cairo::Error> {
    if fim <= ini {
        return Ok(());
    }
    c.set_source_rgb(0.42, 0.439, 0.475);
    c.set_line_width(1.0);
    c.move_to(0.0, 0.5);
    c.line_to(w, 0.5);
    c.stroke()?;
    linha_do_tempo(c, w, h, p, (*ini, *fim), (*base, 100.0), AZUL)?;
    if let (Some(s), Some((_, v))) = (cheio, p.last()) {
        let x = |t: u64| (t - ini) as f64 / (fim - ini) as f64 * w;
        let y0 = h - (v - base) / (100.0 - base) * h;
        // Fora do eixo, a linha segue a mesma inclinação e é cortada na borda.
        c.save()?;
        c.rectangle(0.0, 0.0, w, h);
        c.clip();
        c.set_source_rgb(LARANJA.0, LARANJA.1, LARANJA.2);
        c.set_line_width(1.5);
        c.set_dash(&[4.0, 4.0], 0.0);
        c.move_to(x(*agora), y0);
        c.line_to(x(agora + s), 1.0);
        c.stroke()?;
        c.restore()?;
    }
    Ok(())
}

pub struct Docker {
    pub m: Moldura,
    pub limpar: gtk::Button,
    ativos: Tabela,
    oom: Tabela,
    imagens: Tabela,
    total: [gtk::Label; 3],
}

impl Docker {
    pub fn novo() -> Self {
        let ativos = Tabela::nova(&["Contêiner", "CPU", "RAM / limite"], &[48, 112], 5);
        ativos.raiz.set_css_classes(&[]);
        ativos.raiz.set_tooltip_text(Some(
            "CPU: 100% é um núcleo inteiro. RAM sem inactive_file, como no docker stats.",
        ));
        let oom = Tabela::nova(&["OOM kills, 24 h", ""], &[72], 3);
        let imagens = Tabela::nova(&["Maiores imagens", ""], &[72], 3);
        let (g, total) = metricas([
            ("Imagens", ""),
            ("Volumes", ""),
            ("Cache", "Cache de build, inclusive o que está em uso."),
        ]);
        let limpar = botao_limpar();
        Self {
            m: Moldura::nova(
                "Docker",
                &[
                    ativos.raiz.upcast_ref(),
                    oom.raiz.upcast_ref(),
                    imagens.raiz.upcast_ref(),
                    g.upcast_ref(),
                    limpar.upcast_ref(),
                ],
            ),
            limpar,
            ativos,
            oom,
            imagens,
            total,
        }
    }

    pub fn mostrar(&self, v: &[Conteiner], d: Option<&Uso>, h: &Historia, ram: u64) {
        self.m.mostrar(&contar_ativos(v.len()), Nivel::Normal);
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
                        simples(traco(c.cpu.map(|p| format!("{p:.0}%")))),
                        (memoria(c.mem, limite), faixa(pct, 85.0, 97.0)),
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
