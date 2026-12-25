//! O widget: montagem, eventos e atualização dos valores.
mod alertas;
mod janela;
mod limpeza;

use crate::{
    ajustes,
    alerta::Alerta,
    bandeja,
    componentes::*,
    config::Config,
    docker,
    formato::*,
    memoria,
    sensores::{self, Amostra},
    servicos::{Msg, Pedido},
    x11,
};
use gtk::{Align, Orientation, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

const LARGURA: i32 = 372;

/// Ordem de prioridade quando há mais de um alerta.
#[derive(Clone, Copy, PartialEq)]
pub enum Tipo {
    Nvme,
    Disco,
    Memoria,
}

pub struct Estado {
    pub alertas: Vec<(Tipo, Alerta)>,
    pub visivel: Option<Tipo>,
    pub amostra: Amostra,
    pub docker: Option<docker::Uso>,
    pub limpando: bool,
    pub x: Option<(x11::X, u32)>,
    pub acima: bool,
    /// Temperatura crítica (processador, placa de vídeo): só notifica.
    pub criticas: [(Alerta, bool); 2],
    pub oom: Option<u64>,
    /// Trazido para a frente pelo usuário.
    pub frente: bool,
    pub bandeja: Option<bandeja::Alca>,
}

pub struct App {
    pub cfg: RefCell<Config>,
    pub mover: gtk::Box,
    pub abrir_ajustes: gtk::Button,
    pub ajustes: RefCell<Option<gtk::Window>>,
    pub arrastando: Cell<bool>,
    pub tamanho: Cell<(i32, i32)>,
    pub modelo: String,
    pub janela: gtk::ApplicationWindow,
    pub pedidos: mpsc::Sender<Pedido>,
    pub cpu: Medidor,
    pub gpu: Medidor,
    pub mem: Medidor,
    pub memoria: memoria::Painel,
    pub detalhar: Arc<AtomicBool>,
    pub acordar: mpsc::Sender<()>,
    pub livre: gtk::Label,
    pub barra: gtk::DrawingArea,
    pub fatias: Rc<Cell<[f64; 3]>>,
    pub legenda: [gtk::Label; 3],
    pub legenda_docker: gtk::Box,
    pub abrir: gtk::Button,
    pub rodape: [(gtk::Label, gtk::Label); 3],
    pub alerta: gtk::Box,
    pub manchete: gtk::Label,
    pub detalhe: gtk::Label,
    pub adiar: gtk::Button,
    pub revisar: gtk::Button,
    pub revisao: gtk::Box,
    pub op_cache: gtk::CheckButton,
    pub op_soltas: gtk::CheckButton,
    pub resultado: gtk::Label,
    pub cancelar: gtk::Button,
    pub apagar: gtk::Button,
    pub e: RefCell<Estado>,
}

impl App {
    pub fn novo(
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
        let (c1, c2) = (cfg.cpu_vermelho, cfg.gpu_vermelho);
        let e = RefCell::new(Estado {
            alertas,
            visivel: None,
            amostra: Amostra::default(),
            docker: None,
            limpando: false,
            x: None,
            acima: false,
            criticas: [c1, c2].map(|l| (Alerta::novo(l, 5.0), false)),
            oom: None,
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

    pub fn ligar(self: &Rc<Self>) {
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

    pub fn aplicar(&self, nova: Config) -> Result<(), String> {
        nova.salvar()?;
        for (t, a) in self.e.borrow_mut().alertas.iter_mut() {
            a.limite = match t {
                Tipo::Nvme => nova.limite_nvme,
                Tipo::Disco => nova.limite_disco,
                Tipo::Memoria => nova.limite_memoria,
            };
        }
        for (c, l) in self
            .e
            .borrow_mut()
            .criticas
            .iter_mut()
            .zip([nova.cpu_vermelho, nova.gpu_vermelho])
        {
            c.0.limite = l;
        }
        *self.cfg.borrow_mut() = nova;
        self.mostrar_disco();
        self.posicionar();
        Ok(())
    }

    pub fn receber(self: &Rc<Self>, m: Msg) {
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

    pub fn mostrar(&self, a: &Amostra) {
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
            let sub = match g.mem {
                Some((u, t)) => format!("{}, {} de {} GiB", g.nome, gib(u), gib(t)),
                None => g.nome.clone(),
            };
            self.gpu.mostrar(
                g.uso.unwrap_or(0.0),
                &graus(Some(g.temp)),
                &g.uso.map_or(String::new(), |u| format!("{u:.0}%")),
                &sub,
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

    pub fn mostrar_disco(&self) {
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

    pub fn abrir_memoria(&self, abrir: bool) {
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
}
