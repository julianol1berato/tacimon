//! Peças de interface usadas em mais de um lugar.
use crate::formato::{AZUL, Cor, LARANJA, Nivel, VERMELHO};
use gtk::{Align, Orientation, prelude::*};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::Duration,
};

/// Espaço à direita do gráfico para o rótulo do limite.
pub const MARGEM: f64 = 34.0;
const TRILHO: Cor = (0.2, 0.212, 0.239);
const FUNDO: Cor = (0.11, 0.114, 0.125);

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

/// Nome com sublinhado pontilhado: a explicação aparece ao passar o mouse.
pub fn com_dica(nome: &str, dica: &str) -> gtk::Label {
    let l = texto("fraco", nome);
    l.add_css_class("dica");
    l.set_halign(Align::Start);
    por_dica(&l, dica);
    l
}

/// Explicação que abre acima do item, fora do ponteiro e sem cobrir o valor logo abaixo.
/// Chamar de novo só troca o texto; vazio não abre.
pub fn por_dica(w: &impl IsA<gtk::Widget>, t: &str) {
    let mut filho = w.as_ref().first_child();
    while let Some(f) = filho {
        if let Some(l) = f
            .downcast_ref::<gtk::Popover>()
            .and_then(|p| p.child())
            .and_downcast::<gtk::Label>()
        {
            l.set_text(t);
            return;
        }
        filho = f.next_sibling();
    }
    let l = gtk::Label::builder()
        .label(t)
        .wrap(true)
        .max_width_chars(42)
        .xalign(0.0)
        .build();
    let p = gtk::Popover::builder()
        .child(&l)
        .position(gtk::PositionType::Top)
        .autohide(false)
        .has_arrow(false)
        .can_target(false)
        .can_focus(false)
        .css_classes(["explica"])
        .build();
    // Sem sombra e com folga: a janela da dica não pode encostar no ponteiro, senão o X11 avisa
    // que o mouse saiu, ela fecha e fica piscando.
    p.set_offset(0, -6);
    p.set_parent(w);
    let m = gtk::EventControllerMotion::new();
    let espera: Rc<Cell<Option<gtk::glib::SourceId>>> = Rc::default();
    let (e, f) = (espera.clone(), p.downgrade());
    m.connect_enter(move |_, _, _| {
        let (e2, f) = (e.clone(), f.clone());
        let id = gtk::glib::timeout_add_local_once(Duration::from_millis(250), move || {
            e2.take();
            if let Some(p) = f.upgrade()
                && p.child()
                    .and_downcast::<gtk::Label>()
                    .is_some_and(|l| !l.text().is_empty())
            {
                p.popup();
            }
        });
        if let Some(antes) = e.replace(Some(id)) {
            antes.remove();
        }
    });
    let f = p.downgrade();
    m.connect_leave(move |_| {
        if let Some(id) = espera.take() {
            id.remove();
        }
        if let Some(p) = f.upgrade() {
            p.popdown();
        }
    });
    w.as_ref().add_controller(m);
    let f = p.downgrade();
    w.as_ref().connect_destroy(move |_| {
        if let Some(p) = f.upgrade() {
            p.unparent();
        }
    });
}

fn tinta(c: &gtk::cairo::Context, k: Cor) {
    c.set_source_rgb(k.0, k.1, k.2);
}

/// Desenho de 1,5 px na cor do texto, que muda com o mouse.
pub fn icone(lado: i32, f: impl Fn(&gtk::cairo::Context) + 'static) -> gtk::DrawingArea {
    let a = gtk::DrawingArea::builder()
        .content_width(lado)
        .content_height(lado)
        .css_classes(["icone"])
        .build();
    a.set_valign(Align::Center);
    a.set_halign(Align::Center);
    a.set_draw_func(move |a, c, _, _| {
        let k = a.color();
        c.set_source_rgba(
            k.red() as f64,
            k.green() as f64,
            k.blue() as f64,
            k.alpha() as f64,
        );
        c.set_line_width(1.5);
        c.set_line_cap(gtk::cairo::LineCap::Round);
        c.set_line_join(gtk::cairo::LineJoin::Round);
        f(c);
        let _ = c.stroke();
    });
    a
}

/// Linha do widget: clicar em qualquer ponto dela abre o detalhe logo abaixo.
pub struct Item {
    pub raiz: gtk::Box,
    pub botao: gtk::Button,
    /// Dentro da linha clicável, abaixo do título.
    pub resumo: gtk::Box,
    pub detalhe: gtk::Box,
    sub: gtk::Label,
    lado: gtk::Label,
    numero: gtk::Label,
    corpo: gtk::Box,
    seta: gtk::DrawingArea,
    aberto: Rc<Cell<bool>>,
}

impl Item {
    pub fn novo(nome: &str, classe: &str, conteudo: &gtk::Box) -> Self {
        let (sub, lado, numero) = (
            rotulo("fraco", 0.0),
            rotulo("fraco", 1.0),
            rotulo(classe, 1.0),
        );
        sub.set_ellipsize(gtk::pango::EllipsizeMode::End);
        sub.set_max_width_chars(1);
        let nomes = caixa(
            Orientation::Vertical,
            0,
            &[texto("titulo", nome).upcast_ref(), sub.upcast_ref()],
        );
        nomes.set_hexpand(true);
        nomes.set_valign(Align::Center);
        let aberto = Rc::new(Cell::new(false));
        let a = aberto.clone();
        let seta = icone(16, move |c| {
            let (y, d) = if a.get() { (10.0, -4.0) } else { (6.0, 4.0) };
            c.move_to(4.0, y);
            c.line_to(8.0, y + d);
            c.line_to(12.0, y);
        });
        let topo = caixa(
            Orientation::Horizontal,
            10,
            &[
                nomes.upcast_ref(),
                lado.upcast_ref(),
                numero.upcast_ref(),
                seta.upcast_ref(),
            ],
        );
        let resumo = caixa(Orientation::Vertical, 6, &[topo.upcast_ref()]);
        let botao = gtk::Button::builder()
            .child(&resumo)
            .css_classes(["linha"])
            .build();
        botao.set_cursor_from_name(Some("pointer"));
        let detalhe = conteudo.clone();
        detalhe.add_css_class("detalhe");
        detalhe.set_visible(false);
        let corpo = caixa(
            Orientation::Vertical,
            0,
            &[botao.upcast_ref(), detalhe.upcast_ref()],
        );
        corpo.add_css_class("corpo");
        let risco = gtk::Separator::new(Orientation::Horizontal);
        let raiz = caixa(
            Orientation::Vertical,
            0,
            &[risco.upcast_ref(), corpo.upcast_ref()],
        );
        Self {
            raiz,
            corpo,
            botao,
            resumo,
            detalhe,
            sub,
            lado,
            numero,
            seta,
            aberto,
        }
    }

    pub fn abrir(&self, sim: bool) {
        if self.aberto.replace(sim) != sim {
            self.detalhe.set_visible(sim);
            if sim {
                self.corpo.add_css_class("aberto")
            } else {
                self.corpo.remove_css_class("aberto")
            }
            self.seta.queue_draw();
        }
    }

    pub fn mostrar(&self, numero: &str, lado: &str, sub: &str, n: Nivel) {
        self.numero.set_text(numero);
        self.lado.set_text(lado);
        self.sub.set_text(sub);
        self.sub.set_visible(!sub.is_empty());
        pintar(&self.numero, n);
    }
}

/// Série no tempo, com o limite tracejado; a linha muda de cor ao passar dele.
#[derive(Clone, Default)]
pub struct Curva {
    pub pontos: Vec<(u64, f64)>,
    pub ini: u64,
    pub fim: u64,
    pub base: f64,
    pub topo: f64,
    pub laranja: f64,
    pub vermelho: f64,
    pub unidade: &'static str,
}

impl Curva {
    fn y(&self, v: f64, h: f64) -> f64 {
        let f = (v - self.base) / (self.topo - self.base).max(0.1);
        6.0 + (1.0 - f.clamp(0.0, 1.0)) * (h - 12.0)
    }

    pub fn x(&self, t: u64, w: f64) -> f64 {
        t.saturating_sub(self.ini) as f64 / (self.fim - self.ini).max(1) as f64 * w
    }

    pub fn desenhar(
        &self,
        c: &gtk::cairo::Context,
        w: f64,
        h: f64,
    ) -> Result<(), gtk::cairo::Error> {
        if self.fim <= self.ini {
            return Ok(());
        }
        let w = w - MARGEM;
        let (yl, yv) = (self.y(self.laranja, h), self.y(self.vermelho, h));
        tinta(c, (0.357, 0.376, 0.416));
        c.set_line_width(1.0);
        c.set_dash(&[6.0, 4.0], 0.0);
        c.move_to(0.0, yl.floor() + 0.5);
        c.line_to(w, yl.floor() + 0.5);
        c.stroke()?;
        c.set_dash(&[], 0.0);
        c.select_font_face(
            "Inter",
            gtk::cairo::FontSlant::Normal,
            gtk::cairo::FontWeight::Normal,
        );
        c.set_font_size(11.0);
        let r = format!("{:.0}{}", self.laranja, self.unidade);
        let l = c.text_extents(&r)?.x_advance();
        tinta(c, (0.604, 0.627, 0.667));
        c.move_to(w + MARGEM - l, yl + 4.0);
        c.show_text(&r)?;

        let ts = trechos(&self.pontos, w, (self.ini, self.fim));
        let linha = |t: &[(f64, f64)]| {
            c.new_path();
            for (x, v) in t {
                c.line_to(*x, self.y(*v, h));
            }
        };
        c.set_line_width(1.75);
        c.set_line_join(gtk::cairo::LineJoin::Round);
        for t in &ts {
            linha(t);
            c.line_to(t[t.len() - 1].0, h);
            c.line_to(t[0].0, h);
            c.close_path();
            c.set_source_rgba(AZUL.0, AZUL.1, AZUL.2, 0.1);
            c.fill()?;
            for (a, b, k) in [(yl, h, AZUL), (yv, yl, LARANJA), (0.0, yv, VERMELHO)] {
                c.save()?;
                c.rectangle(0.0, a, w + 1.0, (b - a).max(0.0));
                c.clip();
                linha(t);
                tinta(c, k);
                c.stroke()?;
                c.restore()?;
            }
        }
        if let Some((t, v)) = self.pontos.last() {
            let k = if *v >= self.vermelho {
                VERMELHO
            } else if *v >= self.laranja {
                LARANJA
            } else {
                AZUL
            };
            // O anel na cor do fundo separa o ponto da linha.
            for (r, k) in [(6.0, FUNDO), (4.0, k)] {
                c.arc(self.x(*t, w), self.y(*v, h), r, 0.0, std::f64::consts::TAU);
                tinta(c, k);
                c.fill()?;
            }
        }
        Ok(())
    }

    /// Continuação pontilhada até 100%, na mesma escala de tempo, cortada na borda.
    pub fn projetar(
        &self,
        c: &gtk::cairo::Context,
        w: f64,
        h: f64,
        faltam: u64,
    ) -> Result<(), gtk::cairo::Error> {
        let (w, Some((t, v))) = (w - MARGEM, self.pontos.last()) else {
            return Ok(());
        };
        c.save()?;
        c.rectangle(0.0, 0.0, w, h);
        c.clip();
        tinta(c, LARANJA);
        c.set_line_width(1.75);
        c.set_line_cap(gtk::cairo::LineCap::Round);
        c.set_dash(&[1.0, 5.0], 0.0);
        c.move_to(self.x(*t, w) + 9.0, {
            let f = (9.0 / (self.x(t + faltam, w) - self.x(*t, w)).max(9.0)).min(1.0);
            self.y(v + (100.0 - v) * f, h)
        });
        c.line_to(self.x(t + faltam, w), self.y(100.0, h));
        c.stroke()?;
        c.restore()
    }

    /// Hora e valor do ponto mais próximo do mouse.
    fn dica(&self, x: f64, w: f64) -> Option<String> {
        let w = w - MARGEM;
        let p = self.pontos.iter().min_by(|a, b| {
            (self.x(a.0, w) - x)
                .abs()
                .total_cmp(&(self.x(b.0, w) - x).abs())
        })?;
        let d = gtk::glib::DateTime::from_unix_local(p.0 as i64).ok()?;
        let f = if self.fim - self.ini > 86400 {
            "%d/%m %H:%M"
        } else {
            "%H:%M"
        };
        Some(format!("{}  {:.0}{}", d.format(f).ok()?, p.1, self.unidade))
    }
}

/// Área que desenha uma `Curva` e mostra o valor sob o mouse.
#[derive(Clone)]
pub struct Grafico {
    pub area: gtk::DrawingArea,
    curva: Rc<RefCell<Curva>>,
}

impl Grafico {
    pub fn novo(
        altura: i32,
        depois: impl Fn(&gtk::cairo::Context, f64, f64, &Curva) + 'static,
    ) -> Self {
        let area = gtk::DrawingArea::builder().content_height(altura).build();
        let curva: Rc<RefCell<Curva>> = Rc::default();
        let k = curva.clone();
        area.set_draw_func(move |_, c, w, h| {
            let k = k.borrow();
            let _ = k.desenhar(c, w as f64, h as f64);
            depois(c, w as f64, h as f64, &k);
        });
        let k = curva.clone();
        area.set_has_tooltip(true);
        area.connect_query_tooltip(move |a, x, _, _, d| {
            let t = k.borrow().dica(x as f64, a.width() as f64);
            d.set_text(t.as_deref());
            t.is_some()
        });
        Self { area, curva }
    }

    pub fn mostrar(&self, c: Curva) {
        *self.curva.borrow_mut() = c;
        self.area.queue_draw();
    }
}

/// Até aqui cabem barras legíveis; acima, mapa de calor.
pub const BARRAS: usize = 16;

/// Uso de cada CPU lógica: barras ou mapa de calor, conforme a quantidade.
pub struct Nucleos {
    pub raiz: gtk::Box,
    area: gtk::DrawingArea,
    usos: Rc<RefCell<Vec<f64>>>,
    rodape: gtk::Box,
    acima: gtk::Label,
}

/// Colunas e altura da célula. No Linux, a segunda metade costuma ser o segundo thread de cada
/// núcleo: com duas linhas, os dois ficam um sobre o outro.
fn grade(n: usize) -> (usize, f64) {
    let col = n.div_ceil(2).min(if n > 512 { 64 } else { 32 });
    let h = match n.div_ceil(col.max(1)) {
        0..=2 => 22.0,
        3..=4 => 16.0,
        5..=8 => 11.0,
        _ => 7.0,
    };
    (col, h)
}

/// Uma só cor, mais clara quanto maior o uso.
fn calor(u: f64) -> Cor {
    let (a, m, b) = (
        (0.169, 0.2, 0.251),
        (0.247, 0.498, 0.839),
        (0.663, 0.804, 1.0),
    );
    let u = (u / 100.0).clamp(0.0, 1.0);
    let (p, q, t) = if u < 0.6 {
        (a, m, u / 0.6)
    } else {
        (m, b, (u - 0.6) / 0.4)
    };
    let f = |x: f64, y: f64| x + (y - x) * t;
    (f(p.0, q.0), f(p.1, q.1), f(p.2, q.2))
}

/// Retângulo com cantos arredondados em cima e, se `r2`, também embaixo.
fn cantos(c: &gtk::cairo::Context, (x, y, w, h): (f64, f64, f64, f64), r: f64, r2: f64) {
    use std::f64::consts::PI;
    let r = r.min(w / 2.0).min(h / 2.0);
    let r2 = r2.min(r);
    c.new_path();
    c.arc(x + r, y + r, r, PI, 1.5 * PI);
    c.arc(x + w - r, y + r, r, 1.5 * PI, 2.0 * PI);
    c.arc(x + w - r2, y + h - r2, r2, 0.0, 0.5 * PI);
    c.arc(x + r2, y + h - r2, r2, 0.5 * PI, PI);
    c.close_path();
}

impl Nucleos {
    pub fn novo() -> Self {
        let usos: Rc<RefCell<Vec<f64>>> = Rc::default();
        let area = gtk::DrawingArea::builder().content_height(56).build();
        let u = usos.clone();
        area.set_draw_func(move |_, c, w, h| {
            let _ = nucleos(c, w as f64, h as f64, &u.borrow());
        });
        let u = usos.clone();
        area.set_has_tooltip(true);
        area.connect_query_tooltip(move |a, x, y, _, d| {
            let u = u.borrow();
            let Some(i) = indice(u.len(), x as f64, y as f64, a.width() as f64) else {
                return false;
            };
            d.set_text(Some(&format!("CPU {i}  {:.0}%", u[i])));
            true
        });
        let acima = rotulo("proc", 0.0);
        acima.set_hexpand(true);
        let escala = gtk::DrawingArea::builder()
            .content_width(78)
            .content_height(8)
            .build();
        escala.set_valign(Align::Center);
        escala.set_draw_func(|_, c, _, h| {
            for i in 0..5 {
                tinta(c, calor(i as f64 * 25.0));
                c.rectangle(i as f64 * 16.0, 0.0, 14.0, h as f64);
                let _ = c.fill();
            }
        });
        let rodape = caixa(
            Orientation::Horizontal,
            6,
            &[
                acima.upcast_ref(),
                texto("fraco", "0").upcast_ref(),
                escala.upcast_ref(),
                texto("fraco", "100%").upcast_ref(),
            ],
        );
        let raiz = caixa(
            Orientation::Vertical,
            8,
            &[area.upcast_ref(), rodape.upcast_ref()],
        );
        Self {
            raiz,
            area,
            usos,
            rodape,
            acima,
        }
    }

    pub fn mostrar(&self, u: &[f64]) {
        let muitos = u.len() > BARRAS;
        self.rodape.set_visible(muitos);
        self.area.set_content_height(if muitos {
            let (col, h) = grade(u.len());
            (u.len().div_ceil(col) as f64 * (h + 2.0) - 2.0) as i32
        } else {
            56
        });
        let n = u.iter().filter(|u| **u >= 90.0).count();
        self.acima
            .set_text(&format!("{n} de {} acima de 90%", u.len()));
        *self.usos.borrow_mut() = u.to_vec();
        self.area.queue_draw();
    }
}

fn indice(n: usize, x: f64, y: f64, w: f64) -> Option<usize> {
    let i = if n <= BARRAS {
        (x / w * n as f64) as usize
    } else {
        let (col, h) = grade(n);
        (y / (h + 2.0)) as usize * col + ((x / w * col as f64) as usize).min(col - 1)
    };
    (i < n).then_some(i)
}

fn nucleos(c: &gtk::cairo::Context, w: f64, h: f64, usos: &[f64]) -> Result<(), gtk::cairo::Error> {
    let n = usos.len();
    if n > BARRAS {
        let (col, a) = grade(n);
        let l = (w - 2.0 * (col - 1) as f64) / col as f64;
        for (i, u) in usos.iter().enumerate() {
            let (x, y) = ((i % col) as f64 * (l + 2.0), (i / col) as f64 * (a + 2.0));
            tinta(c, calor(*u));
            cantos(c, (x, y, l, a), 2.0, 2.0);
            c.fill()?;
        }
        return Ok(());
    }
    // Barras de no máximo 22 px, encostadas nas duas bordas.
    let l = (w / n.max(1) as f64 - 4.0).min(22.0);
    let passo = (w - l) / n.saturating_sub(1).max(1) as f64;
    for (i, u) in usos.iter().enumerate() {
        let x = i as f64 * passo;
        tinta(c, TRILHO);
        cantos(c, (x, 0.0, l, h), 4.0, 0.0);
        c.fill()?;
        tinta(c, AZUL);
        let a = (u.clamp(0.0, 100.0) / 100.0 * h).max(1.0);
        cantos(c, (x, h - a, l, a), 4.0, 0.0);
        c.fill()?;
    }
    Ok(())
}

/// Três medidas lado a lado: nome, com ou sem dica, e valor.
pub fn metricas(itens: [(&str, &str); 3]) -> (gtk::Box, [gtk::Label; 3]) {
    let grade = gtk::Box::builder().homogeneous(true).spacing(12).build();
    let valores = itens.map(|(nome, dica)| {
        let n = if dica.is_empty() {
            // Mesma altura dos nomes com dica, que têm sublinhado.
            let l = texto("fraco", nome);
            l.add_css_class("sem-dica");
            l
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
pub struct Tabela {
    pub raiz: gtk::Box,
    pub linhas: Vec<(gtk::Box, Vec<gtk::Label>)>,
}

impl Tabela {
    pub fn nova(cabecalho: &[&str], larguras: &[i32], linhas: usize) -> Self {
        let raiz = gtk::Box::new(Orientation::Vertical, 5);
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

    pub fn mostrar(&self, dados: &[Vec<(String, Nivel)>]) {
        for (i, (l, cols)) in self.linhas.iter().enumerate() {
            l.set_visible(i < dados.len());
            for (r, (t, n)) in cols.iter().zip(dados.get(i).into_iter().flatten()) {
                r.set_text(t);
                pintar(r, *n);
            }
        }
    }
}

/// Barra arredondada, com 2 px entre as partes; o que sobra fica cinza.
pub fn barra(fatias: &Rc<Cell<[(f64, Cor); 3]>>) -> gtk::DrawingArea {
    let b = gtk::DrawingArea::builder().content_height(8).build();
    let f = fatias.clone();
    b.set_draw_func(move |_, c, w, h| {
        let _ = barra_fatias(c, w as f64, h as f64, &f.get());
    });
    b
}

fn barra_fatias(
    c: &gtk::cairo::Context,
    w: f64,
    h: f64,
    fatias: &[(f64, Cor)],
) -> Result<(), gtk::cairo::Error> {
    cantos(c, (0.0, 0.0, w, h), h / 2.0, h / 2.0);
    c.clip();
    tinta(c, TRILHO);
    c.paint()?;
    let mut x = 0.0;
    for (v, k) in fatias.iter().filter(|f| f.0 > 0.0) {
        let l = v * w;
        tinta(c, FUNDO);
        c.rectangle(x, 0.0, l + 2.0, h);
        c.fill()?;
        tinta(c, *k);
        c.rectangle(x, 0.0, l.max(1.0), h);
        c.fill()?;
        x += l + 2.0;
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

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn linha_quebra_na_falta_e_guarda_o_maior() {
        let p = [(0, 1.0), (60, 9.0), (120, 3.0), (5000, 4.0)];
        let t = trechos(&p, 100.0, (0, 10_000));
        assert_eq!(t, [vec![(0.0, 9.0)], vec![(50.0, 4.0)]]);
    }
    #[test]
    fn grade_de_nucleos() {
        assert_eq!(
            [40, 48, 96, 128, 256].map(|n| grade(n).0),
            [20, 24, 32, 32, 32]
        );
        // Segunda linha, terceira coluna.
        assert_eq!(indice(40, 45.0, 30.0, 324.0), Some(22));
        assert_eq!(indice(41, 320.0, 60.0, 324.0), None);
        assert_eq!(indice(8, 323.0, 5.0, 324.0), Some(7));
    }
    #[test]
    fn calor_clareia_com_o_uso() {
        let l = |u| {
            let k = calor(u);
            k.0 + k.1 + k.2
        };
        assert!((1..=10).all(|i| l(i as f64 * 10.0) > l((i - 1) as f64 * 10.0)));
    }
}
