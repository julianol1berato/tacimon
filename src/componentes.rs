//! Peças de interface usadas em mais de um lugar.
use crate::formato::{Cor, Nivel, cor};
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

pub fn texto(classe: &str, t: &str) -> gtk::Label {
    let l = rotulo(classe, 0.0);
    l.set_text(t);
    l
}

/// Nome com um "i" que explica ao passar o mouse.
pub fn com_dica(nome: &str, dica: &str) -> gtk::Box {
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

/// Nome, número grande e histórico de uso.
pub struct Medidor {
    pub raiz: gtk::Box,
    pub sub: gtk::Label,
    pub lado: gtk::Label,
    pub numero: gtk::Label,
    pub grafico: gtk::DrawingArea,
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
            let cor = cor(n.get());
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
        pintar(&self.numero, nivel);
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
    cor: Cor,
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

/// Barra arredondada; o que sobra fica cinza.
pub fn barra_fatias(
    c: &gtk::cairo::Context,
    w: f64,
    h: f64,
    fatias: &[(f64, Cor)],
) -> Result<(), gtk::cairo::Error> {
    use std::f64::consts::PI;
    let r = h / 2.0;
    c.arc(r, r, r, PI / 2.0, 3.0 * PI / 2.0);
    c.arc(w - r, r, r, -PI / 2.0, PI / 2.0);
    c.close_path();
    c.clip();
    c.set_source_rgb(0.357, 0.376, 0.416);
    c.paint()?;
    let mut x = 0.0;
    for (v, cor) in fatias {
        c.set_source_rgb(cor.0, cor.1, cor.2);
        c.rectangle(x, 0.0, v * w, h);
        c.fill()?;
        x += v * w;
    }
    Ok(())
}

/// Agrupa por coluna de 2 px (fica o maior) e separa onde faltam leituras, como o PC desligado.
fn trechos(p: &[(u64, f64)], w: f64, (ini, fim): (u64, u64)) -> Vec<Vec<(f64, f64)>> {
    let mut v: Vec<Vec<(f64, f64)>> = vec![];
    let mut antes = None;
    for (t, y) in p {
        let x = t.saturating_sub(ini) as f64 / (fim - ini).max(1) as f64 * w;
        if antes.is_none_or(|a| t - a > 200) {
            v.push(vec![]);
        }
        antes = Some(*t);
        let l = v.last_mut().expect("acabou de entrar");
        match l.last_mut() {
            Some(u) if ((u.0 / 2.0) as u32) == ((x / 2.0) as u32) => u.1 = u.1.max(*y),
            _ => l.push((x, *y)),
        }
    }
    v
}

pub fn linha_do_tempo(
    c: &gtk::cairo::Context,
    w: f64,
    h: f64,
    pontos: &[(u64, f64)],
    tempo: (u64, u64),
    (base, topo): (f64, f64),
    cor: Cor,
) -> Result<(), gtk::cairo::Error> {
    c.set_source_rgb(0.227, 0.239, 0.267);
    c.set_line_width(1.0);
    c.move_to(0.0, h - 0.5);
    c.line_to(w, h - 0.5);
    c.stroke()?;
    for t in trechos(pontos, w, tempo) {
        for (x, v) in &t {
            c.line_to(
                *x,
                h - 1.0 - ((v - base) / (topo - base)).clamp(0.0, 1.0) * (h - 2.0),
            );
        }
        if let [(x, _)] = t[..] {
            // Um ponto isolado também aparece.
            c.rel_line_to(1.0, 0.0);
            c.line_to(x + 1.0, h);
        }
        let (a, b) = (t[0].0, t[t.len() - 1].0);
        c.set_source_rgb(cor.0, cor.1, cor.2);
        c.set_line_width(1.5);
        c.stroke_preserve()?;
        c.line_to(b, h);
        c.line_to(a, h);
        c.close_path();
        c.set_source_rgba(cor.0, cor.1, cor.2, 0.2);
        c.fill()?;
    }
    Ok(())
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn linha_quebra_na_falta_e_guarda_o_maior() {
        let p = [(0, 1.0), (60, 9.0), (120, 3.0), (5000, 4.0)];
        let t = trechos(&p, 100.0, (0, 10_000));
        assert_eq!(t, [vec![(0.0, 9.0)], vec![(50.0, 4.0)]]);
    }
}
