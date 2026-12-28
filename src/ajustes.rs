//! Janela de ajustes: limiares de cor, limites de aviso e posição.
use crate::{
    app::App,
    componentes::{caixa, rotulo},
    config::{self, Config},
};
use gtk::{Align, Orientation, prelude::*};
use std::{cell::Cell, rc::Rc};

fn numero(min: f64, max: f64, v: f64) -> gtk::SpinButton {
    let s = gtk::SpinButton::with_range(min, max, 1.0);
    s.set_value(v);
    s.set_numeric(true);
    s
}

fn texto(classe: &str, t: &str) -> gtk::Label {
    let l = rotulo(classe, 0.0);
    l.set_text(t);
    l
}

pub fn abrir(app: &Rc<App>) {
    if let Some(j) = &*app.ajustes.borrow() {
        j.present();
        return;
    }
    let c = app.cfg.borrow().clone();
    let campos = [
        numero(30.0, 110.0, c.cpu_laranja),
        numero(30.0, 110.0, c.cpu_vermelho),
        numero(30.0, 110.0, c.gpu_laranja),
        numero(30.0, 110.0, c.gpu_vermelho),
        numero(30.0, 110.0, c.limite_nvme),
        numero(10.0, 99.0, c.limite_disco),
        numero(10.0, 99.0, c.limite_memoria),
    ];

    let cores = gtk::Grid::builder()
        .column_spacing(16)
        .row_spacing(10)
        .build();
    cores.attach(&texto("laranja", "Laranja, °C"), 1, 0, 1, 1);
    cores.attach(&texto("vermelho", "Vermelho, °C"), 2, 0, 1, 1);
    for (i, nome) in ["Processador", "Placa de vídeo"].into_iter().enumerate() {
        let l = gtk::Label::builder()
            .label(nome)
            .xalign(0.0)
            .hexpand(true)
            .build();
        cores.attach(&l, 0, i as i32 + 1, 1, 1);
        cores.attach(&campos[i * 2], 1, i as i32 + 1, 1, 1);
        cores.attach(&campos[i * 2 + 1], 2, i as i32 + 1, 1, 1);
    }
    let avisos = gtk::Grid::builder()
        .column_spacing(16)
        .row_spacing(10)
        .build();
    for (i, nome) in ["SSD, °C", "Disco, % em uso", "Memória, % em uso"]
        .into_iter()
        .enumerate()
    {
        let l = gtk::Label::builder()
            .label(nome)
            .xalign(0.0)
            .hexpand(true)
            .build();
        avisos.attach(&l, 0, i as i32, 1, 1);
        avisos.attach(&campos[i + 4], 1, i as i32, 1, 1);
    }

    let na_frente = gtk::CheckButton::with_label("Sempre na frente das outras janelas");
    na_frente.set_active(c.sempre_na_frente);
    let notificar = gtk::CheckButton::with_label("Notificações do sistema");
    notificar.set_active(c.notificar);
    let sessao = gtk::CheckButton::with_label("Abrir ao entrar na sessão");
    sessao.set_active(config::inicio_automatico());

    let canto = gtk::Button::with_label("Voltar ao canto da tela");
    canto.set_halign(Align::Start);
    canto.set_sensitive(c.posicao.is_some());
    let erro = texto("vermelho", "");
    erro.set_wrap(true);
    erro.set_max_width_chars(40);
    let padrao = gtk::Button::with_label("Restaurar padrões");
    let cancelar = gtk::Button::with_label("Cancelar");
    let salvar = gtk::Button::with_label("Salvar");
    salvar.add_css_class("principal");
    padrao.set_hexpand(true);
    padrao.set_halign(Align::Start);
    let botoes = caixa(
        Orientation::Horizontal,
        8,
        &[
            padrao.upcast_ref(),
            cancelar.upcast_ref(),
            salvar.upcast_ref(),
        ],
    );
    botoes.set_margin_top(8);

    let tudo = caixa(
        Orientation::Vertical,
        14,
        &[
            texto("titulo", "Cor da temperatura").upcast_ref(),
            cores.upcast_ref(),
            texto("titulo", "Avisar a partir de").upcast_ref(),
            avisos.upcast_ref(),
            texto("titulo", "Posição").upcast_ref(),
            canto.upcast_ref(),
            na_frente.upcast_ref(),
            notificar.upcast_ref(),
            sessao.upcast_ref(),
            erro.upcast_ref(),
            botoes.upcast_ref(),
        ],
    );
    for m in [
        gtk::prelude::WidgetExt::set_margin_top,
        gtk::prelude::WidgetExt::set_margin_bottom,
        gtk::prelude::WidgetExt::set_margin_start,
        gtk::prelude::WidgetExt::set_margin_end,
    ] {
        m(&tudo, 24);
    }
    let janela = gtk::Window::builder()
        .title("Ajustes do Tacimon")
        .resizable(false)
        .css_classes(["ajustes"])
        .child(&tudo)
        .build();
    if let Some(a) = app.janela.application() {
        janela.set_application(Some(&a));
    }

    // O laranja precisa vir antes do vermelho.
    let validar = {
        let (c, e, s) = (campos.clone(), erro.clone(), salvar.clone());
        move || {
            let ok = c[0].value() < c[1].value() && c[2].value() < c[3].value();
            // O rótulo fica sempre no lugar para a janela não mudar de tamanho.
            e.set_text(if ok {
                ""
            } else {
                "O laranja precisa ser menor que o vermelho."
            });
            s.set_sensitive(ok);
        }
    };
    for s in &campos {
        let v = validar.clone();
        s.connect_value_changed(move |_| v());
    }

    let voltar = Rc::new(Cell::new(false));
    let v = voltar.clone();
    canto.connect_clicked(move |b| {
        v.set(true);
        b.set_sensitive(false);
        b.set_label("Volta ao canto ao salvar");
    });
    let cs = campos.clone();
    padrao.connect_clicked(move |_| {
        let d = Config::default();
        let v = [
            d.cpu_laranja,
            d.cpu_vermelho,
            d.gpu_laranja,
            d.gpu_vermelho,
            d.limite_nvme,
            d.limite_disco,
            d.limite_memoria,
        ];
        cs.iter().zip(v).for_each(|(s, v)| s.set_value(v));
    });
    let j = janela.downgrade();
    cancelar.connect_clicked(move |_| {
        if let Some(j) = j.upgrade() {
            j.close()
        }
    });
    let (j, a) = (janela.downgrade(), Rc::downgrade(app));
    salvar.connect_clicked(move |_| {
        let (Some(j), Some(a)) = (j.upgrade(), a.upgrade()) else {
            return;
        };
        campos.iter().for_each(|s| s.update());
        let mut n = a.cfg.borrow().clone();
        [
            n.cpu_laranja,
            n.cpu_vermelho,
            n.gpu_laranja,
            n.gpu_vermelho,
            n.limite_nvme,
            n.limite_disco,
            n.limite_memoria,
        ] = std::array::from_fn(|i| campos[i].value());
        // `update` acima aplica um número digitado e ainda não confirmado.
        if n.cpu_laranja >= n.cpu_vermelho || n.gpu_laranja >= n.gpu_vermelho {
            return;
        }
        n.sempre_na_frente = na_frente.is_active();
        n.notificar = notificar.is_active();
        if voltar.get() {
            (n.posicao, n.monitor) = (None, String::new());
        }
        match a
            .aplicar(n)
            .and_then(|_| config::definir_inicio(sessao.is_active()))
        {
            Ok(()) => j.close(),
            Err(e) => {
                erro.set_text(&format!("Não consegui salvar: {e}"));
            }
        }
    });
    let a = Rc::downgrade(app);
    janela.connect_close_request(move |_| {
        if let Some(a) = a.upgrade() {
            a.ajustes.borrow_mut().take();
        }
        gtk::glib::Propagation::Proceed
    });
    *app.ajustes.borrow_mut() = Some(janela.clone());
    janela.present();
}
