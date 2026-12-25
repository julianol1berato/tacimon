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
    disco::Ssd,
    docker::{self, Conteiner},
    formato::*,
    historia::{self, Historia},
    janela_historico, memoria, paineis,
    sensores::{self, Aberto, Amostra, Painel},
    servicos::{Msg, Pedido},
    x11,
};
use gtk::{Align, Orientation, glib, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

const LARGURA: i32 = 372;

/// Ordem de prioridade quando há mais de um alerta.
#[derive(Clone, Copy, PartialEq)]
pub enum Tipo {
    Nvme,
    Disco,
}

pub struct Estado {
    pub alertas: Vec<(Tipo, Alerta)>,
    pub visivel: Option<Tipo>,
    pub amostra: Amostra,
    pub docker: Option<docker::Uso>,
    pub limpando: bool,
    pub x: Option<(x11::X, u32)>,
    pub acima: bool,
    /// Temperatura do processador e da placa de vídeo e uso de memória: só notificam.
    pub criticas: [(Alerta, bool); 3],
    pub oom: Option<u64>,
    /// Até quando os eventos de OOM do Docker já foram lidos.
    pub oom_visto: u64,
    pub conteineres: Option<Vec<Conteiner>>,
    pub ssds: Vec<Ssd>,
    pub historia: Historia,
    /// Já avisou que o disco vai encher em menos de uma hora.
    pub enchendo: bool,
    /// Trazido para a frente pelo usuário.
    pub frente: bool,
    pub bandeja: Option<bandeja::Alca>,
}

/// Ligações com as threads de leitura.
pub struct Canais {
    pub pedidos: mpsc::Sender<Pedido>,
    pub tx: async_channel::Sender<Msg>,
    pub aberto: Arc<Aberto>,
    /// Sensores e contêineres.
    pub acordar: [mpsc::Sender<()>; 2],
    pub falso: bool,
}

pub struct App {
    pub cfg: RefCell<Config>,
    pub mover: gtk::Box,
    pub abrir_ajustes: gtk::Button,
    pub ajustes: RefCell<Option<gtk::Window>>,
    pub abrir_historico: gtk::Button,
    pub historico: RefCell<Option<gtk::Window>>,
    pub arrastando: Cell<bool>,
    pub tamanho: Cell<(i32, i32)>,
    pub modelo: String,
    pub janela: gtk::ApplicationWindow,
    pub canais: Canais,
    pub p_cpu: paineis::Cpu,
    pub p_gpu: paineis::PlacaDeVideo,
    pub p_disco: paineis::Disco,
    pub p_docker: paineis::Docker,
    pub cpu: Medidor,
    pub gpu: Medidor,
    pub mem: Medidor,
    pub memoria: memoria::Painel,
    pub disco: gtk::Box,
    pub livre: gtk::Label,
    pub barra: gtk::DrawingArea,
    pub fatias: Rc<Cell<[f64; 3]>>,
    pub previsao: gtk::Box,
    pub ritmo: gtk::Label,
    pub cheio: gtk::Label,
    pub docker: gtk::Box,
    pub resumo_docker: gtk::Label,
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
        canais: Canais,
        historia: Historia,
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
        let abrir_historico = gtk::Button::with_label("Histórico");
        abrir_historico.add_css_class("discreto");
        abrir_historico.set_valign(Align::Center);
        let cabeca = caixa(
            Orientation::Horizontal,
            8,
            &[
                mover.upcast_ref(),
                abrir_historico.upcast_ref(),
                abrir_ajustes.upcast_ref(),
            ],
        );
        abrir_ajustes.set_valign(Align::Center);
        let (cpu, gpu, mem) = (
            Medidor::novo("Processador ▾"),
            Medidor::novo("Placa de vídeo ▾"),
            Medidor::novo("Memória ▾"),
        );

        let p_cpu = paineis::Cpu::novo();
        let p_gpu = paineis::PlacaDeVideo::novo();
        let p_disco = paineis::Disco::novo();
        let p_docker = paineis::Docker::novo();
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
        titulo.set_text("Disco ▾");
        titulo.set_hexpand(true);
        let livre = rotulo("medio", 1.0);
        let topo = caixa(
            Orientation::Horizontal,
            8,
            &[titulo.upcast_ref(), livre.upcast_ref()],
        );
        let fatias = Rc::new(Cell::new([0.0; 3]));
        let barra = paineis::barra_disco(&fatias);
        let (ritmo, cheio) = (rotulo("fraco", 0.0), rotulo("titulo", 1.0));
        ritmo.set_hexpand(true);
        let previsao = caixa(
            Orientation::Horizontal,
            8,
            &[ritmo.upcast_ref(), cheio.upcast_ref()],
        );
        previsao.set_visible(false);
        let disco = caixa(
            Orientation::Vertical,
            8,
            &[topo.upcast_ref(), barra.upcast_ref(), previsao.upcast_ref()],
        );
        disco.add_css_class("secao");

        // Docker
        let titulo = texto("titulo", "Docker ▾");
        titulo.set_hexpand(true);
        let resumo_docker = rotulo("fraco", 1.0);
        let docker = caixa(
            Orientation::Horizontal,
            8,
            &[titulo.upcast_ref(), resumo_docker.upcast_ref()],
        );
        docker.add_css_class("secao");
        docker.set_visible(false);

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
                p_cpu.m.raiz.upcast_ref(),
                gpu.raiz.upcast_ref(),
                p_gpu.m.raiz.upcast_ref(),
                mem.raiz.upcast_ref(),
                memoria.raiz.upcast_ref(),
                disco.upcast_ref(),
                p_disco.m.raiz.upcast_ref(),
                docker.upcast_ref(),
                p_docker.m.raiz.upcast_ref(),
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
        ];
        let limites = [cfg.cpu_vermelho, cfg.gpu_vermelho, cfg.limite_memoria];
        let e = RefCell::new(Estado {
            alertas,
            visivel: None,
            amostra: Amostra::default(),
            docker: None,
            limpando: false,
            x: None,
            acima: false,
            criticas: limites.map(|l| (Alerta::novo(l, 5.0), false)),
            oom: None,
            oom_visto: historia::agora(),
            conteineres: None,
            ssds: vec![],
            historia,
            enchendo: false,
            frente: false,
            bandeja: None,
        });
        let s = Rc::new(Self {
            modelo: sensores::modelo_cpu(),
            cfg: RefCell::new(cfg),
            mover,
            abrir_ajustes,
            ajustes: RefCell::new(None),
            abrir_historico,
            historico: RefCell::new(None),
            arrastando: Cell::new(false),
            tamanho: Cell::new((0, 0)),
            janela,
            canais,
            p_cpu,
            p_gpu,
            p_disco,
            p_docker,
            cpu,
            gpu,
            mem,
            memoria,
            disco,
            livre,
            barra,
            fatias,
            previsao,
            ritmo,
            cheio,
            docker,
            resumo_docker,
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
        clique(&self.p_disco.limpar, App::abrir_revisao);
        clique(&self.p_docker.limpar, App::abrir_revisao);
        let s = Rc::downgrade(self);
        self.abrir_historico.connect_clicked(move |_| {
            if let Some(s) = s.upgrade() {
                janela_historico::abrir(&s)
            }
        });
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
        for (p, resumo, _, topo) in self.paineis() {
            for (w, alvo) in [(resumo, p), (topo, Painel::Nenhum)] {
                w.set_cursor_from_name(Some("pointer"));
                let g = gtk::GestureClick::new();
                let s = Rc::downgrade(self);
                g.connect_released(move |_, _, _, _| {
                    if let Some(s) = s.upgrade() {
                        s.abrir(alvo)
                    }
                });
                w.add_controller(g);
            }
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
            let _ = s.canais.pedidos.send(Pedido::Limpar { cache, soltas });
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
            };
        }
        for (c, l) in self.e.borrow_mut().criticas.iter_mut().zip([
            nova.cpu_vermelho,
            nova.gpu_vermelho,
            nova.limite_memoria,
        ]) {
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
                {
                    let mut e = self.e.borrow_mut();
                    let agora = historia::agora();
                    if self.canais.falso && e.historia.pontos.is_empty() {
                        e.historia = Historia::falsa(&a, agora);
                    }
                    e.historia.registrar(&a, agora);
                    e.amostra = *a;
                }
                self.mostrar();
                self.avaliar();
            }
            Msg::Conteineres(v) => {
                self.e.borrow_mut().conteineres = v;
                self.mostrar_docker();
            }
            Msg::Ssds(v) => self.e.borrow_mut().ssds = v,
            Msg::Oom(n, v) => self.registrar_oom(n, v),
            Msg::Docker(d) => {
                self.e.borrow_mut().docker = d;
                self.mostrar_disco();
                self.mostrar_docker();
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

    /// (painel, resumo clicável, detalhe, topo do detalhe)
    pub fn paineis(&self) -> [(Painel, &gtk::Box, &gtk::Box, &gtk::Box); 5] {
        let (c, g, d, k) = (
            &self.p_cpu.m,
            &self.p_gpu.m,
            &self.p_disco.m,
            &self.p_docker.m,
        );
        [
            (Painel::Cpu, &self.cpu.raiz, &c.raiz, &c.topo),
            (Painel::Gpu, &self.gpu.raiz, &g.raiz, &g.topo),
            (
                Painel::Memoria,
                &self.mem.raiz,
                &self.memoria.raiz,
                &self.memoria.topo,
            ),
            (Painel::Disco, &self.disco, &d.raiz, &d.topo),
            (Painel::Docker, &self.docker, &k.raiz, &k.topo),
        ]
    }

    /// Um painel por vez: dois não cabem na altura da tela.
    pub fn abrir(&self, p: Painel) {
        if p != Painel::Nenhum && self.revisao.is_visible() {
            if self.e.borrow().limpando {
                return;
            }
            self.revisao.set_visible(false);
        }
        self.canais.aberto.por(p);
        self.arrumar();
        if p == Painel::Nenhum {
            return;
        }
        self.mostrar();
        self.mostrar_docker();
        self.atualizar_alerta();
        for a in &self.canais.acordar {
            let _ = a.send(());
        }
        if matches!(p, Painel::Disco | Painel::Docker) {
            let _ = self.canais.pedidos.send(Pedido::Atualizar);
        }
    }

    /// Mostra o detalhe do painel aberto e o resumo dos outros.
    fn arrumar(&self) {
        let (gpu, docker) = {
            let e = self.e.borrow();
            (e.amostra.gpu.is_some(), e.conteineres.is_some())
        };
        let existe = |p| match p {
            Painel::Gpu => gpu,
            Painel::Docker => docker,
            _ => true,
        };
        if !existe(self.canais.aberto.ver()) {
            self.canais.aberto.por(Painel::Nenhum);
        }
        let aberto = self.canais.aberto.ver();
        for (p, resumo, detalhe, _) in self.paineis() {
            resumo.set_visible(p != aberto && existe(p));
            detalhe.set_visible(p == aberto);
        }
        // Os detalhes mais altos, ou um aviso junto, não cabem em 1080 px com os gráficos.
        let apertado = matches!(aberto, Painel::Disco | Painel::Docker)
            || (aberto != Painel::Nenhum && self.alerta.is_visible());
        for m in [&self.cpu, &self.gpu, &self.mem] {
            m.grafico.set_visible(!apertado);
        }
    }

    pub fn mostrar(&self) {
        self.arrumar();
        let (e, c) = (self.e.borrow(), self.cfg.borrow());
        let (a, aberto) = (&e.amostra, self.canais.aberto.ver());
        let se = |sim: bool| if sim { Nivel::Quente } else { Nivel::Normal };
        let perto = |t: Option<f64>, l: f64| t.is_some_and(|t| t >= l - 10.0);
        let n_cpu = nivel(a.cpu_temp, c.cpu_laranja, c.cpu_vermelho);
        self.cpu.mostrar(
            a.cpu.uso,
            &graus(a.cpu_temp),
            &format!("{:.0}%", a.cpu.uso),
            &self.modelo,
            n_cpu,
        );
        if aberto == Painel::Cpu {
            self.p_cpu.mostrar(a, n_cpu);
        }
        if let Some(g) = &a.gpu {
            let sub = match g.mem {
                Some((u, t)) => format!("{}, {} de {} GiB", g.nome, gib(u), gib(t)),
                None => g.nome.clone(),
            };
            let n = nivel(Some(g.temp), c.gpu_laranja, c.gpu_vermelho);
            self.gpu.mostrar(
                g.uso.unwrap_or(0.0),
                &graus(Some(g.temp)),
                &g.uso.map_or(String::new(), |u| format!("{u:.0}%")),
                &sub,
                n,
            );
            if aberto == Painel::Gpu {
                self.p_gpu.mostrar(g, n);
            }
        }
        let m = &a.mem;
        let swap = if m.swap_usada > 100 << 20 {
            format!("swap {}", binario(m.swap_usada))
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
            let t = a.nvme.get(i).map(|n| n.1);
            v.set_text(&graus(t));
            quente(v, perto(t, c.limite_nvme));
        }
        self.rodape[2]
            .1
            .set_text(&format!("{}/s", bytes(a.rede as u64)));
        drop((e, c));
        self.mostrar_disco();
    }

    pub fn mostrar_disco(&self) {
        let e = self.e.borrow();
        let (a, d) = (&e.amostra, e.docker.as_ref());
        self.livre
            .set_text(&format!("{} livres", bytes(a.disco_livre)));
        let (ritmo, cheio) = e.previsao();
        let limite = self.cfg.borrow().limite_disco;
        let urgente = nivel_prazo(cheio);
        let n = urgente.max(if a.disco_pct() >= limite {
            Nivel::Quente
        } else {
            Nivel::Normal
        });
        pintar(&self.livre, n);
        let t = paineis::texto_ritmo(ritmo);
        self.previsao.set_visible(!t.is_empty());
        self.ritmo.set_text(&t);
        self.cheio.set_text(&cheio.map_or(String::new(), |s| {
            format!("cheio em {}", historia::prazo(s))
        }));
        pintar(&self.cheio, urgente);
        let (f, _) = paineis::fatiar(a, d);
        if self.fatias.replace(f) != f {
            self.barra.queue_draw();
        }
        if self.canais.aberto.ver() == Painel::Disco {
            let nvme = self.cfg.borrow().limite_nvme;
            self.p_disco
                .mostrar(a, d, &e.ssds, &e.historia, ritmo, cheio, n, nvme);
        }
    }

    pub fn mostrar_docker(&self) {
        self.arrumar();
        let e = self.e.borrow();
        let Some(v) = &e.conteineres else { return };
        let mut t = paineis::contar_ativos(v.len());
        if let Some(d) = &e.docker {
            t += &format!(", cache {}", bytes(d.cache));
        }
        self.resumo_docker.set_text(&t);
        if self.canais.aberto.ver() == Painel::Docker {
            self.p_docker
                .mostrar(v, e.docker.as_ref(), &e.historia, e.amostra.mem.total);
        }
    }
}

impl Estado {
    /// Ritmo do disco em bytes por segundo e segundos até encher.
    pub fn previsao(&self) -> (Option<f64>, Option<u64>) {
        let r = self
            .historia
            .ritmo(self.amostra.disco_usado, historia::agora());
        (r, historia::previsao(r, self.amostra.disco_livre))
    }
}

pub fn nivel_prazo(s: Option<u64>) -> Nivel {
    match s {
        Some(..3600) => Nivel::Critico,
        Some(..21600) => Nivel::Quente,
        _ => Nivel::Normal,
    }
}
