//! Peças de interface usadas em mais de um lugar.
use crate::formato::{AZUL, CLARO, LARANJA, Nivel, VERMELHO};
use gtk::{Align, Orientation, prelude::*};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::Rc,
};

pub const HISTORICO: usize = 90;

pub fn rotulo(classe: &str, x: f32) -> gtk::Label {
    gtk::Label::builder()
        .css_classes([classe])
        .xalign(x)
        .build()
}

pub fn caixa(o: Orientation, espaco: i32, filhos: &[&gtk::Widget]) -> gtk::Box {
    let b = gtk::Box::new(o, espaco);
    filhos.iter().for_each(|f| b.append(*f));
    b
}

pub fn quente(w: &impl IsA<gtk::Widget>, sim: bool) {
    if sim {
        w.add_css_class("quente")
    } else {
        w.remove_css_class("quente")
    }
}

/// Nome, número grande e histórico de uso.
pub struct Medidor {
    pub raiz: gtk::Box,
    pub sub: gtk::Label,
    pub lado: gtk::Label,
    pub numero: gtk::Label,
    grafico: gtk::DrawingArea,
    dados: Rc<RefCell<VecDeque<f64>>>,
    nivel: Rc<Cell<Nivel>>,
}

impl Medidor {
    pub fn novo(nome: &str) -> Self {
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

    pub fn mostrar(&self, uso: f64, numero: &str, lado: &str, sub: &str, nivel: Nivel) {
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

pub fn barra_disco(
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
