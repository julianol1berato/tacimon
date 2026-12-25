//! Vigia: widget de temperaturas, memória, disco e Docker para o X11.
mod ajustes;
mod alerta;
mod bandeja;
mod config;
mod docker;
mod memoria;
mod sensores;
mod x11;

use alerta::Alerta;
use config::Config;
use gtk::{Align, Orientation, glib, prelude::*};
use sensores::Amostra;
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

const LARGURA: i32 = 372;
const HISTORICO: usize = 90;
const AZUL: (f64, f64, f64) = (0.416, 0.663, 1.0);
const CLARO: (f64, f64, f64) = (0.761, 0.863, 1.0);
const LARANJA: (f64, f64, f64) = (1.0, 0.616, 0.302);
const VERMELHO: (f64, f64, f64) = (1.0, 0.361, 0.361);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Nivel {
    Normal,
    Quente,
    Critico,
}

fn nivel(t: Option<f64>, laranja: f64, vermelho: f64) -> Nivel {
    match t {
        Some(t) if t >= vermelho => Nivel::Critico,
        Some(t) if t >= laranja => Nivel::Quente,
        _ => Nivel::Normal,
    }
}

enum Msg {
    Amostra(Box<Amostra>),
    Docker(Option<docker::Uso>),
    Limpeza(Result<u64, String>),
    Acao(bandeja::Acao),
}
enum Pedido {
    Atualizar,
    Limpar { cache: bool, soltas: bool },
}

/// Ordem de prioridade quando há mais de um alerta.
#[derive(Clone, Copy, PartialEq)]
enum Tipo {
    Nvme,
    Disco,
    Memoria,
}

fn bytes(b: u64) -> String {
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

fn gib(b: u64) -> String {
    let v = b as f64 / 1_073_741_824.0;
    format!("{v:.*}", usize::from(v < 100.0)).replace('.', ",")
}

fn graus(t: Option<f64>) -> String {
    t.map_or("–".into(), |t| format!("{t:.0}°"))
}

fn inteiro(t: Option<f64>) -> String {
    format!("{:.0}", t.unwrap_or(0.0))
}

fn rotulo(classe: &str, x: f32) -> gtk::Label {
    gtk::Label::builder()
        .css_classes([classe])
        .xalign(x)
        .build()
}

fn caixa(o: Orientation, espaco: i32, filhos: &[&gtk::Widget]) -> gtk::Box {
    let b = gtk::Box::new(o, espaco);
    filhos.iter().for_each(|f| b.append(*f));
    b
}

fn quente(w: &impl IsA<gtk::Widget>, sim: bool) {
    if sim {
        w.add_css_class("quente")
    } else {
        w.remove_css_class("quente")
    }
}

/// Nome, número grande e histórico de uso.
struct Medidor {
    raiz: gtk::Box,
    sub: gtk::Label,
    lado: gtk::Label,
    numero: gtk::Label,
    grafico: gtk::DrawingArea,
    dados: Rc<RefCell<VecDeque<f64>>>,
    nivel: Rc<Cell<Nivel>>,
}

impl Medidor {
    fn novo(nome: &str) -> Self {
        let titulo = rotulo("titulo", 0.0);
        titulo.set_text(nome);
        let (sub, lado, numero) = (
            rotulo("fraco", 0.0),
            rotulo("fraco", 1.0),
            rotulo("grande", 1.0),
        );
        let nomes = caixa(
            Orientation::Vertical,
            0,
            &[titulo.upcast_ref(), sub.upcast_ref()],
        );
        nomes.set_hexpand(true);
        nomes.set_valign(Align::Center);
        let topo = caixa(
            Orientation::Horizontal,
            12,
            &[nomes.upcast_ref(), lado.upcast_ref(), numero.upcast_ref()],
        );
        let grafico = gtk::DrawingArea::builder().content_height(48).build();
        let dados = Rc::new(RefCell::new(VecDeque::with_capacity(HISTORICO + 1)));
        let nivel = Rc::new(Cell::new(Nivel::Normal));
        let (d, n) = (dados.clone(), nivel.clone());
        grafico.set_draw_func(move |_, c, w, h| {
            let cor = match n.get() {
                Nivel::Normal => AZUL,
                Nivel::Quente => LARANJA,
                Nivel::Critico => VERMELHO,
            };
            let _ = historico(c, w as f64, h as f64, &d.borrow(), cor);
        });
        let raiz = caixa(
            Orientation::Vertical,
            4,
            &[topo.upcast_ref(), grafico.upcast_ref()],
        );
        Self {
            raiz,
            sub,
            lado,
            numero,
            grafico,
            dados,
            nivel,
        }
    }

    fn mostrar(&self, uso: f64, numero: &str, lado: &str, sub: &str, nivel: Nivel) {
        self.numero.set_text(numero);
        self.lado.set_text(lado);
        self.sub.set_text(sub);
        quente(&self.numero, nivel == Nivel::Quente);
        if nivel == Nivel::Critico {
            self.numero.add_css_class("critico");
        } else {
            self.numero.remove_css_class("critico");
        }
        self.nivel.set(nivel);
        let mut d = self.dados.borrow_mut();
        d.push_back(uso);
        if d.len() > HISTORICO {
            d.pop_front();
        }
        drop(d);
        self.grafico.queue_draw();
    }
}

fn historico(
    c: &gtk::cairo::Context,
    w: f64,
    h: f64,
    dados: &VecDeque<f64>,
    cor: (f64, f64, f64),
) -> Result<(), gtk::cairo::Error> {
    c.set_source_rgb(0.227, 0.239, 0.267);
    c.set_line_width(1.0);
    c.move_to(0.0, h - 0.5);
    c.line_to(w, h - 0.5);
    c.stroke()?;
    if dados.len() < 2 {
        return Ok(());
    }
    let passo = w / (HISTORICO - 1) as f64;
    let inicio = w - passo * (dados.len() - 1) as f64;
    for (i, v) in dados.iter().enumerate() {
        c.line_to(
            inicio + i as f64 * passo,
            h - 1.0 - v.clamp(0.0, 100.0) / 100.0 * (h - 3.0),
        );
    }
    c.set_source_rgb(cor.0, cor.1, cor.2);
    c.set_line_width(1.5);
    c.stroke_preserve()?;
    c.line_to(w, h);
    c.line_to(inicio, h);
    c.close_path();
    c.set_source_rgba(cor.0, cor.1, cor.2, 0.2);
    c.fill()
}

struct Estado {
    alertas: Vec<(Tipo, Alerta)>,
    visivel: Option<Tipo>,
    amostra: Amostra,
    docker: Option<docker::Uso>,
    limpando: bool,
    x: Option<(x11::X, u32)>,
    acima: bool,
    /// Trazido para a frente pelo usuário.
    frente: bool,
    bandeja: Option<bandeja::Alca>,
}

struct App {
    cfg: RefCell<Config>,
    mover: gtk::Box,
    abrir_ajustes: gtk::Button,
    ajustes: RefCell<Option<gtk::Window>>,
    arrastando: Cell<bool>,
    tamanho: Cell<(i32, i32)>,
    modelo: String,
    janela: gtk::ApplicationWindow,
    pedidos: mpsc::Sender<Pedido>,
    cpu: Medidor,
    gpu: Medidor,
    mem: Medidor,
    memoria: memoria::Painel,
    detalhar: Arc<AtomicBool>,
    acordar: mpsc::Sender<()>,
    livre: gtk::Label,
    barra: gtk::DrawingArea,
    fatias: Rc<Cell<[f64; 3]>>,
    legenda: [gtk::Label; 3],
    legenda_docker: gtk::Box,
    abrir: gtk::Button,
    rodape: [(gtk::Label, gtk::Label); 3],
    alerta: gtk::Box,
    manchete: gtk::Label,
    detalhe: gtk::Label,
    adiar: gtk::Button,
    revisar: gtk::Button,
    revisao: gtk::Box,
    op_cache: gtk::CheckButton,
    op_soltas: gtk::CheckButton,
    resultado: gtk::Label,
    cancelar: gtk::Button,
    apagar: gtk::Button,
    e: RefCell<Estado>,
}

impl App {
    fn novo(
        app: &gtk::Application,
        cfg: Config,
        pedidos: mpsc::Sender<Pedido>,
        detalhar: Arc<AtomicBool>,
        acordar: mpsc::Sender<()>,
    ) -> Rc<Self> {
        let janela = gtk::ApplicationWindow::builder()
            .application(app)
            .title("Vigia")
            .decorated(false)
            .resizable(false)
            .focus_on_click(false)
            .css_classes(["widget"])
            .build();

        // Alça para arrastar e botão de ajustes
        let pega = gtk::DrawingArea::builder()
            .content_width(16)
            .content_height(12)
            .build();
        pega.set_valign(Align::Center);
        pega.set_draw_func(|_, c, _, _| {
            c.set_source_rgb(0.663, 0.678, 0.71);
            for i in 0..6 {
                let (x, y) = ((i % 3) as f64 * 6.0 + 2.0, (i / 3) as f64 * 6.0 + 3.0);
                c.arc(x, y, 1.5, 0.0, std::f64::consts::TAU);
                let _ = c.fill();
            }
        });
        let nome = rotulo("nome", 0.0);
        nome.set_text("Vigia");
        let mover = caixa(
            Orientation::Horizontal,
            8,
            &[pega.upcast_ref(), nome.upcast_ref()],
        );
        mover.set_hexpand(true);
        mover.set_cursor_from_name(Some("grab"));
        mover.set_tooltip_text(Some("Arraste para mover"));
        let abrir_ajustes = gtk::Button::with_label("Ajustes");
        abrir_ajustes.add_css_class("discreto");
        let cabeca = caixa(
            Orientation::Horizontal,
            8,
            &[mover.upcast_ref(), abrir_ajustes.upcast_ref()],
        );
        abrir_ajustes.set_valign(Align::Center);
        let (cpu, gpu, mem) = (
            Medidor::novo("Processador"),
            Medidor::novo("Placa de vídeo"),
            Medidor::novo("Memória ▾"),
        );

        mem.raiz.set_cursor_from_name(Some("pointer"));
        let memoria = memoria::Painel::novo();

        // Alerta
        let (manchete, detalhe) = (rotulo("manchete", 0.0), rotulo("fraco", 0.0));
        for l in [&manchete, &detalhe] {
            l.set_wrap(true);
            l.set_max_width_chars(30);
        }
        let adiar = gtk::Button::with_label("Adiar");
        let revisar = gtk::Button::with_label("Revisar limpeza");
        revisar.add_css_class("principal");
        let botoes = caixa(
            Orientation::Horizontal,
            8,
            &[adiar.upcast_ref(), revisar.upcast_ref()],
        );
        botoes.set_halign(Align::End);
        botoes.set_margin_top(8);
        let alerta = caixa(
            Orientation::Vertical,
            4,
            &[
                manchete.upcast_ref(),
                detalhe.upcast_ref(),
                botoes.upcast_ref(),
            ],
        );
        alerta.add_css_class("alerta");
        alerta.set_visible(false);

        // Disco
        let titulo = rotulo("titulo", 0.0);
        titulo.set_text("Disco");
        titulo.set_hexpand(true);
        let livre = rotulo("medio", 1.0);
        let topo = caixa(
            Orientation::Horizontal,
            8,
            &[titulo.upcast_ref(), livre.upcast_ref()],
        );
        let fatias = Rc::new(Cell::new([0.0; 3]));
        let barra = gtk::DrawingArea::builder().content_height(12).build();
        let f = fatias.clone();
        barra.set_draw_func(move |_, c, w, h| {
            let _ = barra_disco(c, w as f64, h as f64, f.get());
        });
        let disco = caixa(
            Orientation::Vertical,
            8,
            &[topo.upcast_ref(), barra.upcast_ref()],
        );
        disco.add_css_class("secao");
        let legenda_docker = gtk::Box::new(Orientation::Vertical, 8);
        let legenda = [
            "Sistema e arquivos",
            "Imagens e volumes Docker",
            "Cache de build",
        ]
        .into_iter()
        .zip([AZUL, CLARO, LARANJA])
        .enumerate()
        .map(|(i, (nome, cor))| {
            let ponto = gtk::DrawingArea::builder()
                .content_width(10)
                .content_height(10)
                .build();
            ponto.set_valign(Align::Center);
            ponto.set_draw_func(move |_, c, w, h| {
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
            let (n, v) = (rotulo("fraco", 0.0), gtk::Label::new(None));
            n.set_text(nome);
            n.set_hexpand(true);
            let l = caixa(
                Orientation::Horizontal,
                8,
                &[ponto.upcast_ref(), n.upcast_ref(), v.upcast_ref()],
            );
            if i == 0 {
                disco.append(&l)
            } else {
                legenda_docker.append(&l)
            }
            v
        })
        .collect::<Vec<_>>()
        .try_into()
        .expect("três itens");
        let abrir = gtk::Button::with_label("Limpar Docker…");
        abrir.add_css_class("discreto");
        abrir.set_halign(Align::End);
        legenda_docker.append(&abrir);
        legenda_docker.set_visible(false);
        disco.append(&legenda_docker);

        // Revisão da limpeza
        let t = rotulo("titulo", 0.0);
        t.set_text("O que apagar?");
        let (op_cache, op_soltas) = (gtk::CheckButton::new(), gtk::CheckButton::new());
        let nota = rotulo("fraco", 0.0);
        nota.set_text("Não mexe em contêineres, volumes nem imagens com nome. Sem o cache, o próximo build será mais lento.");
        nota.set_wrap(true);
        nota.set_max_width_chars(36);
        let resultado = rotulo("fraco", 0.0);
        resultado.set_wrap(true);
        resultado.set_max_width_chars(36);
        resultado.set_visible(false);
        let cancelar = gtk::Button::with_label("Cancelar");
        let apagar = gtk::Button::with_label("Apagar");
        apagar.add_css_class("principal");
        let botoes = caixa(
            Orientation::Horizontal,
            8,
            &[cancelar.upcast_ref(), apagar.upcast_ref()],
        );
        botoes.set_halign(Align::End);
        let revisao = caixa(
            Orientation::Vertical,
            8,
            &[
                t.upcast_ref(),
                op_cache.upcast_ref(),
                op_soltas.upcast_ref(),
                nota.upcast_ref(),
                resultado.upcast_ref(),
                botoes.upcast_ref(),
            ],
        );
        revisao.add_css_class("secao");
        revisao.set_visible(false);

        // Rodapé
        let pe = gtk::Box::builder()
            .homogeneous(true)
            .css_classes(["secao"])
            .build();
        let rodape = ["NVMe 1", "NVMe 2", "Rede"].map(|n| {
            let (a, b) = (rotulo("fraco", 0.0), rotulo("valor", 0.0));
            a.set_text(n);
            b.set_text("–");
            pe.append(&caixa(
                Orientation::Vertical,
                0,
                &[a.upcast_ref(), b.upcast_ref()],
            ));
            (a, b)
        });

        let cartao = caixa(
            Orientation::Vertical,
            18,
            &[
                cabeca.upcast_ref(),
                alerta.upcast_ref(),
                cpu.raiz.upcast_ref(),
                gpu.raiz.upcast_ref(),
                mem.raiz.upcast_ref(),
                memoria.raiz.upcast_ref(),
                disco.upcast_ref(),
                revisao.upcast_ref(),
                pe.upcast_ref(),
            ],
        );
        cartao.add_css_class("cartao");
        cartao.set_width_request(LARGURA);
        janela.set_child(Some(&cartao));

        let alertas = vec![
            (Tipo::Nvme, Alerta::novo(cfg.limite_nvme, 5.0)),
            (Tipo::Disco, Alerta::novo(cfg.limite_disco, 1.0)),
            (Tipo::Memoria, Alerta::novo(cfg.limite_memoria, 3.0)),
        ];
        let e = RefCell::new(Estado {
            alertas,
            visivel: None,
            amostra: Amostra::default(),
            docker: None,
            limpando: false,
            x: None,
            acima: false,
            frente: false,
            bandeja: None,
        });
        let s = Rc::new(Self {
            modelo: sensores::modelo_cpu(),
            cfg: RefCell::new(cfg),
            mover,
            abrir_ajustes,
            ajustes: RefCell::new(None),
            arrastando: Cell::new(false),
            tamanho: Cell::new((0, 0)),
            janela,
            pedidos,
            cpu,
            gpu,
            mem,
            memoria,
            detalhar,
            acordar,
            livre,
            barra,
            fatias,
            legenda,
            legenda_docker,
            abrir,
            rodape,
            alerta,
            manchete,
            detalhe,
            adiar,
            revisar,
            revisao,
            op_cache,
            op_soltas,
            resultado,
            cancelar,
            apagar,
            e,
        });
        s.ligar();
        s
    }

    fn ligar(self: &Rc<Self>) {
        let clique = |b: &gtk::Button, f: fn(&App)| {
            let s = Rc::downgrade(self);
            b.connect_clicked(move |_| {
                if let Some(s) = s.upgrade() {
                    f(&s)
                }
            });
        };
        clique(&self.revisar, App::abrir_revisao);
        clique(&self.abrir, App::abrir_revisao);
        let s = Rc::downgrade(self);
        self.abrir_ajustes.connect_clicked(move |_| {
            if let Some(s) = s.upgrade() {
                ajustes::abrir(&s)
            }
        });
        let g = gtk::GestureClick::new();
        let s = Rc::downgrade(self);
        g.connect_pressed(move |_, _, _, _| {
            if let Some(s) = s.upgrade() {
                s.arrastar()
            }
        });
        self.mover.add_controller(g);
        for w in [&self.mem.raiz, &self.memoria.topo] {
            let g = gtk::GestureClick::new();
            let s = Rc::downgrade(self);
            g.connect_released(move |_, _, _, _| {
                if let Some(s) = s.upgrade() {
                    s.abrir_memoria(!s.memoria.raiz.is_visible())
                }
            });
            w.add_controller(g);
        }
        clique(&self.cancelar, |s| {
            s.revisao.set_visible(false);
            s.atualizar_alerta();
        });
        clique(&self.adiar, |s| {
            let por = Duration::from_secs(s.cfg.borrow().adiar_minutos * 60);
            {
                let mut e = s.e.borrow_mut();
                let atual = e.visivel.take();
                if let Some((_, a)) = e.alertas.iter_mut().find(|(t, _)| Some(*t) == atual) {
                    a.adiar(Instant::now(), por);
                }
            }
            s.alerta.set_visible(false);
            s.atualizar_alerta();
        });
        clique(&self.apagar, |s| {
            let (cache, soltas) = (s.op_cache.is_active(), s.op_soltas.is_active());
            s.e.borrow_mut().limpando = true;
            s.resultado.set_text("Limpando…");
            s.resultado.set_visible(true);
            s.preparar_revisao();
            let _ = s.pedidos.send(Pedido::Limpar { cache, soltas });
        });
        for c in [&self.op_cache, &self.op_soltas] {
            let s = Rc::downgrade(self);
            c.connect_toggled(move |_| {
                if let Some(s) = s.upgrade() {
                    s.rotular_apagar()
                }
            });
        }
        // O gerenciador de janelas só aceita os pedidos depois que a janela aparece.
        let s = Rc::downgrade(self);
        self.janela.connect_map(move |j| {
            let (Some(s), Some(sup)) = (s.upgrade(), j.surface()) else {
                return;
            };
            // Reexibir a janela passa por aqui de novo, na mesma superfície.
            let primeira = s.tamanho.get() == (0, 0);
            // Ao crescer (aviso, revisão), a janela pode passar da borda: reposiciona.
            let fraco = Rc::downgrade(&s);
            if primeira {
                sup.connect_layout(move |_, l, a| {
                    let Some(s) = fraco.upgrade() else { return };
                    if s.tamanho.replace((l, a)) != (l, a) {
                        glib::timeout_add_local_once(Duration::from_millis(100), move || {
                            s.posicionar()
                        });
                    }
                });
            }
            glib::timeout_add_local_once(Duration::from_millis(300), move || {
                let Some(xs) = sup.downcast_ref::<gdk4_x11::X11Surface>() else {
                    return;
                };
                match x11::X::novo() {
                    Ok(x) => {
                        let id = xs.xid() as u32;
                        if let Err(e) = x.fixar(id).and_then(|_| x.camada(id, false)) {
                            eprintln!("vigia: X11: {e}");
                        }
                        {
                            let mut e = s.e.borrow_mut();
                            e.x = Some((x, id));
                            e.acima = false;
                        }
                        s.posicionar();
                        s.atualizar_alerta();
                    }
                    Err(e) => eprintln!("vigia: X11: {e}"),
                }
            });
        });
        let s = Rc::downgrade(self);
        gtk::prelude::WidgetExt::display(&self.janela)
            .monitors()
            .connect_items_changed(move |_, _, _, _| {
                let s = s.clone();
                glib::timeout_add_local_once(Duration::from_secs(1), move || {
                    if let Some(s) = s.upgrade() {
                        s.posicionar()
                    }
                });
            });
    }

    fn posicionar(&self) {
        if self.arrastando.get() {
            return;
        }
        let (e, c) = (self.e.borrow(), self.cfg.borrow());
        let Some((x, id)) = &e.x else { return };
        let margem = c.margem * self.janela.scale_factor();
        if let Err(e) = x.posicionar(*id, &c.monitor, c.posicao, c.lado == "esquerda", margem) {
            eprintln!("vigia: posição: {e}");
        }
    }

    /// Move a janela junto com o ponteiro e grava a posição quando o botão é solto.
    fn arrastar(self: &Rc<Self>) {
        let ler = |s: &App| {
            let e = s.e.borrow();
            let (x, id) = e.x.as_ref()?;
            Some((x.geometria(*id).ok()?, x.ponteiro().ok()?))
        };
        let Some(([jx, jy, ..], (px, py, _))) = ler(self) else {
            return;
        };
        if self.arrastando.replace(true) {
            return;
        }
        let s = self.clone();
        let mut antes = (jx, jy);
        glib::timeout_add_local(Duration::from_millis(16), move || {
            let lido = s.e.borrow().x.as_ref().and_then(|(x, id)| {
                let (x2, y2, preso) = x.ponteiro().ok()?;
                let agora = (jx + x2 - px, jy + y2 - py);
                if agora != antes {
                    x.mover(*id, agora.0, agora.1).ok()?;
                    antes = agora;
                }
                Some(preso)
            });
            if lido == Some(true) {
                return glib::ControlFlow::Continue;
            }
            s.arrastando.set(false);
            if antes != (jx, jy) {
                // Espera o gerenciador de janelas aplicar o último movimento.
                let s = s.clone();
                glib::timeout_add_local_once(Duration::from_millis(100), move || {
                    s.gravar_posicao()
                });
            }
            glib::ControlFlow::Break
        });
    }

    fn gravar_posicao(&self) {
        let r = {
            let e = self.e.borrow();
            let Some((x, id)) = &e.x else { return };
            x.relativa(*id)
        };
        match r {
            Ok((monitor, pos)) => {
                let mut c = self.cfg.borrow_mut();
                (c.monitor, c.posicao) = (monitor, Some(pos));
                if let Err(e) = c.salvar() {
                    eprintln!("vigia: {e}");
                }
            }
            Err(e) => eprintln!("vigia: posição: {e}"),
        }
        self.posicionar();
    }

    /// Aplica os ajustes na hora e grava no arquivo.
    fn aplicar(&self, nova: Config) -> Result<(), String> {
        nova.salvar()?;
        for (t, a) in self.e.borrow_mut().alertas.iter_mut() {
            a.limite = match t {
                Tipo::Nvme => nova.limite_nvme,
                Tipo::Disco => nova.limite_disco,
                Tipo::Memoria => nova.limite_memoria,
            };
        }
        *self.cfg.borrow_mut() = nova;
        self.mostrar_disco();
        self.posicionar();
        Ok(())
    }

    fn receber(self: &Rc<Self>, m: Msg) {
        match m {
            Msg::Amostra(a) => {
                self.mostrar(&a);
                self.e.borrow_mut().amostra = *a;
                self.avaliar();
            }
            Msg::Docker(d) => {
                self.e.borrow_mut().docker = d;
                self.mostrar_disco();
                self.preparar_revisao();
            }
            Msg::Acao(a) => self.agir(a),
            Msg::Limpeza(r) => {
                self.e.borrow_mut().limpando = false;
                self.resultado.set_text(&match r {
                    Ok(b) => format!("Pronto: {} liberados.", bytes(b)),
                    Err(e) => format!("A limpeza falhou: {e}"),
                });
                self.preparar_revisao();
            }
        }
        self.atualizar_alerta();
        self.atualizar_bandeja();
    }

    fn mostrar(&self, a: &Amostra) {
        let c = self.cfg.borrow();
        let se = |sim: bool| if sim { Nivel::Quente } else { Nivel::Normal };
        let perto = |t: Option<f64>, l: f64| t.is_some_and(|t| t >= l - 10.0);
        self.cpu.mostrar(
            a.cpu_uso,
            &graus(a.cpu_temp),
            &format!("{:.0}%", a.cpu_uso),
            &self.modelo,
            nivel(a.cpu_temp, c.cpu_laranja, c.cpu_vermelho),
        );
        self.gpu.raiz.set_visible(a.gpu.is_some());
        if let Some(g) = &a.gpu {
            self.gpu.mostrar(
                g.uso,
                &graus(Some(g.temp)),
                &format!("{:.0}%", g.uso),
                &format!(
                    "{}, {} de {} GiB",
                    g.nome,
                    gib(g.mem_usada),
                    gib(g.mem_total)
                ),
                nivel(Some(g.temp), c.gpu_laranja, c.gpu_vermelho),
            );
        }
        let m = &a.mem;
        let swap = if m.swap_usada > 100 << 20 {
            format!("swap {}", memoria::binario(m.swap_usada))
        } else {
            String::new()
        };
        self.mem.mostrar(
            m.pct(),
            &format!("{:.0}%", m.pct()),
            &swap,
            &format!("{} de {} GiB", gib(m.usada()), gib(m.total)),
            m.saude().max(se(m.pct() >= c.limite_memoria)),
        );
        self.memoria.mostrar(m);
        for (i, (_, v)) in self.rodape.iter().take(2).enumerate() {
            let t = a.nvme.get(i).copied();
            v.set_text(&graus(t));
            quente(v, perto(t, c.limite_nvme));
        }
        self.rodape[2]
            .1
            .set_text(&format!("{}/s", bytes(a.rede as u64)));
        // O disco muda pouco: só redesenha quando o texto ou a fatia mudar.
        let antes = self.e.borrow().amostra.disco_usado;
        if antes.abs_diff(a.disco_usado) > 10_000_000 {
            self.e.borrow_mut().amostra = a.clone();
            self.mostrar_disco();
        }
    }

    fn mostrar_disco(&self) {
        let e = self.e.borrow();
        let (a, d) = (&e.amostra, e.docker.clone().unwrap_or_default());
        self.livre
            .set_text(&format!("{} livres", bytes(a.disco_livre)));
        quente(&self.livre, a.disco_pct() >= self.cfg.borrow().limite_disco);
        let resto = a.disco_usado.saturating_sub(d.dados + d.cache);
        for (l, v) in self.legenda.iter().zip([resto, d.dados, d.cache]) {
            l.set_text(&bytes(v));
        }
        self.legenda_docker.set_visible(e.docker.is_some());
        let total = (a.disco_usado + a.disco_livre).max(1) as f64;
        self.fatias
            .set([resto, d.dados, d.cache].map(|v| v as f64 / total));
        self.barra.queue_draw();
    }

    fn avaliar(&self) {
        let mut e = self.e.borrow_mut();
        let a = e.amostra.clone();
        let agora = Instant::now();
        let mut primeiro = None;
        for (t, al) in e.alertas.iter_mut() {
            let v = match t {
                Tipo::Nvme => a.nvme.iter().copied().reduce(f64::max),
                Tipo::Disco => Some(a.disco_pct()),
                Tipo::Memoria => Some(a.mem.pct()),
            };
            if al.avaliar(v, agora) && primeiro.is_none() {
                primeiro = Some(*t);
            }
        }
        if primeiro == Some(Tipo::Disco) && e.visivel != primeiro {
            let _ = self.pedidos.send(Pedido::Atualizar);
        }
        let novo = primeiro.is_some() && e.visivel != primeiro;
        e.visivel = primeiro;
        drop(e);
        if novo {
            // Um aviso novo aparece mesmo com o widget oculto.
            self.janela.set_visible(true);
        }
    }

    fn agir(self: &Rc<Self>, a: bandeja::Acao) {
        match a {
            bandeja::Acao::Alternar => {
                let frente = !(self.janela.is_visible() && self.e.borrow().frente);
                self.e.borrow_mut().frente = frente;
                self.janela.set_visible(true);
            }
            bandeja::Acao::Ocultar => {
                self.e.borrow_mut().frente = false;
                self.janela.set_visible(false);
            }
            bandeja::Acao::Ajustes => ajustes::abrir(self),
            bandeja::Acao::Sair => {
                if let Some(b) = &self.e.borrow().bandeja {
                    b.fechar();
                }
                if let Some(a) = self.janela.application() {
                    a.quit();
                }
            }
        }
    }

    fn atualizar_bandeja(&self) {
        let oculto = !self.janela.is_visible();
        let mut e = self.e.borrow_mut();
        let (a, c) = (&e.amostra, self.cfg.borrow());
        let gpu = a.gpu.as_ref().map(|g| g.temp);
        let niveis = [
            nivel(a.cpu_temp, c.cpu_laranja, c.cpu_vermelho),
            nivel(gpu, c.gpu_laranja, c.gpu_vermelho),
            a.mem.saude(),
        ];
        let n = if niveis.contains(&Nivel::Critico) {
            Nivel::Critico
        } else if niveis.contains(&Nivel::Quente) || e.visivel.is_some() {
            Nivel::Quente
        } else {
            Nivel::Normal
        };
        let gpu = gpu.map_or(String::new(), |t| format!("GPU {}, ", graus(Some(t))));
        let resumo = format!(
            "CPU {}, {gpu}{} livres",
            graus(a.cpu_temp),
            bytes(a.disco_livre)
        );
        let novo = bandeja::Estado {
            nivel: n,
            resumo,
            frente: e.frente,
            oculto,
        };
        if let Some(b) = &mut e.bandeja {
            b.mostrar(novo);
        }
    }

    fn atualizar_alerta(&self) {
        let revisando = self.revisao.is_visible();
        let mut e = self.e.borrow_mut();
        if let Some(t) = e.visivel {
            let a = &e.amostra;
            let limite = e
                .alertas
                .iter()
                .find(|(x, _)| *x == t)
                .map_or(0.0, |(_, a)| a.limite);
            let (m, d) = match t {
                Tipo::Nvme => (
                    "SSD muito quente".into(),
                    format!(
                        "{} °C, limite {limite:.0} °C",
                        inteiro(a.nvme.iter().copied().reduce(f64::max))
                    ),
                ),
                Tipo::Memoria => (
                    "Memória quase cheia".into(),
                    format!("{} de {} GiB em uso", gib(a.mem.usada()), gib(a.mem.total)),
                ),
                Tipo::Disco => (
                    format!("Restam {} no disco", bytes(a.disco_livre)),
                    match &e.docker {
                        Some(d) if d.cache_livre > 1_000_000_000 => {
                            format!("O cache de build do Docker ocupa {}", bytes(d.cache_livre))
                        }
                        _ => format!("{:.0}% em uso", a.disco_pct()),
                    },
                ),
            };
            self.manchete.set_text(&m);
            self.detalhe.set_text(&d);
            self.revisar
                .set_visible(t == Tipo::Disco && e.docker.is_some() && !revisando);
        }
        self.alerta.set_visible(e.visivel.is_some());
        // Com alerta, passa à frente das outras janelas; sem alerta, volta para o fundo.
        let acima = e.visivel.is_some() || e.frente;
        if acima != e.acima
            && let Some((x, id)) = &e.x
        {
            if let Err(err) = x.camada(*id, acima) {
                eprintln!("vigia: X11: {err}");
            }
            e.acima = acima;
        }
    }

    fn abrir_memoria(&self, abrir: bool) {
        if abrir && self.revisao.is_visible() {
            // Os dois abertos não cabem na altura da tela.
            if self.e.borrow().limpando {
                return;
            }
            self.revisao.set_visible(false);
            self.atualizar_alerta();
        }
        self.detalhar.store(abrir, Ordering::Relaxed);
        self.mem.raiz.set_visible(!abrir);
        self.memoria.raiz.set_visible(abrir);
        if abrir {
            self.memoria.mostrar(&self.e.borrow().amostra.mem);
            let _ = self.acordar.send(());
        }
    }

    fn abrir_revisao(&self) {
        self.abrir_memoria(false);
        self.op_cache.set_active(true);
        self.op_soltas.set_active(false);
        self.resultado.set_visible(false);
        self.revisao.set_visible(true);
        self.preparar_revisao();
        self.atualizar_alerta();
        let _ = self.pedidos.send(Pedido::Atualizar);
    }

    fn preparar_revisao(&self) {
        let (d, limpando) = {
            let e = self.e.borrow();
            (e.docker.clone().unwrap_or_default(), e.limpando)
        };
        for (c, nome, v) in [
            (&self.op_cache, "Cache de build sem uso", d.cache_livre),
            (&self.op_soltas, "Imagens sem nome", d.soltas),
        ] {
            c.set_label(Some(&format!("{nome}: {}", bytes(v))));
            c.set_sensitive(v > 0 && !limpando);
            if v == 0 {
                c.set_active(false);
            }
        }
        self.cancelar.set_sensitive(!limpando);
        self.cancelar
            .set_label(if self.resultado.is_visible() && !limpando {
                "Fechar"
            } else {
                "Cancelar"
            });
        self.rotular_apagar();
    }

    fn rotular_apagar(&self) {
        let e = self.e.borrow();
        let d = e.docker.clone().unwrap_or_default();
        let total = if self.op_cache.is_active() {
            d.cache_livre
        } else {
            0
        } + if self.op_soltas.is_active() {
            d.soltas
        } else {
            0
        };
        self.apagar.set_label(&if total > 0 {
            format!("Apagar {}", bytes(total))
        } else {
            "Apagar".into()
        });
        self.apagar.set_sensitive(total > 0 && !e.limpando);
    }
}

fn barra_disco(
    c: &gtk::cairo::Context,
    w: f64,
    h: f64,
    f: [f64; 3],
) -> Result<(), gtk::cairo::Error> {
    use std::f64::consts::PI;
    let r = h / 2.0;
    c.arc(r, r, r, PI / 2.0, 3.0 * PI / 2.0);
    c.arc(w - r, r, r, -PI / 2.0, PI / 2.0);
    c.close_path();
    c.clip();
    c.set_source_rgb(0.227, 0.239, 0.267);
    c.paint()?;
    let mut x = 0.0;
    for (v, cor) in f.into_iter().zip([AZUL, CLARO, LARANJA]) {
        c.set_source_rgb(cor.0, cor.1, cor.2);
        c.rectangle(x, 0.0, v * w, h);
        c.fill()?;
        x += v * w;
    }
    Ok(())
}

fn ajuda() -> String {
    format!(
        "Vigia {}\nuso: vigia [--version] [--simular disco|cpu|cpu-critica|gpu|gpu-critica|memoria]",
        env!("CARGO_PKG_VERSION")
    )
}

/// `--simular disco|cpu|cpu-critica|gpu|gpu-critica|memoria`: altera as leituras para ver o alerta. Nunca toca no Docker de verdade.
fn simular(a: &mut Amostra, o: &str) {
    match o {
        "disco" => {
            let t = a.disco_usado + a.disco_livre;
            a.disco_livre = t * 9 / 100;
            a.disco_usado = t - a.disco_livre;
        }
        "cpu" => (a.cpu_temp, a.cpu_uso) = (Some(91.0), 97.0),
        "cpu-critica" => (a.cpu_temp, a.cpu_uso) = (Some(99.0), 100.0),
        "gpu" | "gpu-critica" => {
            if let Some(g) = &mut a.gpu {
                (g.temp, g.uso) = (if o == "gpu" { 85.0 } else { 92.0 }, 99.0);
            }
        }
        "memoria" => {
            let m = &mut a.mem;
            m.disponivel = m.total * 7 / 100;
            m.livre = m.total * 2 / 100;
            m.swap_usada = m.swap_total * 2 / 3;
            m.psi = Some(18.4);
        }
        _ => {}
    }
}

fn servico_docker(pedidos: mpsc::Receiver<Pedido>, tx: async_channel::Sender<Msg>, simulado: bool) {
    let mut falso = docker::Uso {
        dados: 243_000_000_000,
        cache: 612_000_000_000,
        cache_livre: 612_000_000_000,
        soltas: 9_000_000_000,
    };
    loop {
        let uso = if simulado {
            Some(falso.clone())
        } else {
            docker::uso().ok()
        };
        if tx.send_blocking(Msg::Docker(uso)).is_err() {
            return;
        }
        match pedidos.recv_timeout(Duration::from_secs(300)) {
            Ok(Pedido::Limpar { cache, soltas }) => {
                let r = if simulado {
                    thread::sleep(Duration::from_secs(2));
                    let livres = if cache { falso.cache_livre } else { 0 }
                        + if soltas { falso.soltas } else { 0 };
                    if cache {
                        (falso.cache, falso.cache_livre) = (0, 0);
                    }
                    if soltas {
                        falso.soltas = 0;
                    }
                    Ok(livres)
                } else {
                    docker::limpar(cache, soltas)
                };
                let _ = tx.send_blocking(Msg::Limpeza(r));
            }
            Ok(Pedido::Atualizar) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let simulacao = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => String::new(),
        ["--version" | "--help"] => {
            println!("{}", ajuda());
            return glib::ExitCode::SUCCESS;
        }
        [
            "--simular",
            o @ ("disco" | "cpu" | "cpu-critica" | "gpu" | "gpu-critica" | "memoria"),
        ] => o.to_string(),
        _ => {
            eprintln!("{}", ajuda());
            return glib::ExitCode::FAILURE;
        }
    };
    if std::env::var_os("GSK_RENDERER").is_none() {
        // SAFETY: ainda não há outras threads. O desenho por software evita ocupar a GPU.
        unsafe { std::env::set_var("GSK_RENDERER", "cairo") };
    }
    if std::env::var_os("GSK_DEBUG").is_none() {
        // SAFETY: idem. A repintura parcial do GTK deixa restos de texto nesse modo de desenho.
        unsafe { std::env::set_var("GSK_DEBUG", "full-redraw") };
    }
    gtk::gdk::set_allowed_backends("x11");
    let app = gtk::Application::builder()
        .application_id("dev.vigia.Vigia")
        .build();
    if !simulacao.is_empty() {
        app.set_flags(gtk::gio::ApplicationFlags::NON_UNIQUE);
    }
    let aberto: RefCell<Option<Rc<App>>> = RefCell::new(None);
    app.connect_activate(move |app| {
        // Segunda execução (menu de aplicativos): traz o widget que já está aberto.
        if let Some(ui) = &*aberto.borrow() {
            let frente = ui.janela.is_visible() && ui.e.borrow().frente;
            if !frente {
                ui.agir(bandeja::Acao::Alternar);
                ui.atualizar_alerta();
            }
            return;
        }
        gtk::Window::set_default_icon_name("dev.vigia.Vigia");
        let css = gtk::CssProvider::new();
        css.load_from_string(include_str!("estilo.css"));
        gtk::style_context_add_provider_for_display(
            &gtk::gdk::Display::default().expect("sem tela X11"),
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_USER,
        );
        let cfg = config::carregar();
        let (tx, rx) = async_channel::bounded(8);
        let (ptx, prx) = mpsc::channel();
        let (sim, tx2) = (simulacao.clone(), tx.clone());
        let falso = !sim.is_empty();
        thread::spawn(move || servico_docker(prx, tx2, falso));
        let (disco, intervalo) = (cfg.disco.clone(), cfg.intervalo_segundos.clamp(1, 60));
        let tx3 = tx.clone();
        let detalhar = Arc::new(AtomicBool::new(false));
        let detalhar2 = detalhar.clone();
        let (acordar, acordado) = mpsc::channel();
        thread::spawn(move || {
            let mut s = sensores::Sensores::novo(&disco);
            thread::sleep(Duration::from_millis(300));
            loop {
                let mut a = s.ler(detalhar2.load(Ordering::Relaxed));
                simular(&mut a, &sim);
                if tx3.send_blocking(Msg::Amostra(Box::new(a))).is_err() {
                    return;
                }
                // Abrir o painel de memória antecipa a próxima leitura.
                if let Err(mpsc::RecvTimeoutError::Disconnected) =
                    acordado.recv_timeout(Duration::from_secs(intervalo))
                {
                    return;
                }
            }
        });
        let ui = App::novo(app, cfg, ptx, detalhar, acordar);
        ui.e.borrow_mut().bandeja = bandeja::iniciar(tx);
        ui.janela.present();
        *aberto.borrow_mut() = Some(ui.clone());
        glib::spawn_future_local(async move {
            while let Ok(m) = rx.recv().await {
                ui.receber(m);
            }
        });
    });
    app.run_with_args::<&str>(&[])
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
