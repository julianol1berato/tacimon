//! Janela do histórico: de 1 hora a 7 dias, com os eventos marcados.
use crate::{app::App, componentes::*, formato::*, historia};
use gtk::{Align, Orientation, glib, prelude::*};
use std::{
    cell::Cell,
    rc::{Rc, Weak},
    time::Duration,
};

const PERIODOS: [(&str, u64); 4] = [
    ("1 h", 3600),
    ("6 h", 6 * 3600),
    ("24 h", 86400),
    ("7 dias", 7 * 86400),
];
const NOMES: [&str; 4] = ["Processador", "Placa de vídeo", "Memória", "Disco"];
const LINHAS: usize = 4;

struct Tela {
    app: Weak<App>,
    periodo: Cell<usize>,
    graficos: Vec<gtk::DrawingArea>,
    maximos: Vec<(gtk::Label, gtk::Label)>,
    horas: Vec<gtk::Label>,
    eventos: Vec<gtk::Label>,
    secao: gtk::Box,
}

/// Limites (laranja, vermelho) de cada linha.
fn limites(a: &App, i: usize) -> (f64, f64) {
    let c = a.cfg.borrow();
    match i {
        0 => (c.cpu_laranja, c.cpu_vermelho),
        1 => (c.gpu_laranja, c.gpu_vermelho),
        2 => (c.limite_memoria, 95.0),
        _ => (c.limite_disco, 95.0),
    }
}

impl Tela {
    fn intervalo(&self) -> (u64, u64) {
        let fim = historia::agora();
        (fim - PERIODOS[self.periodo.get()].1, fim)
    }

    fn maximo(&self, a: &App, i: usize) -> f64 {
        let e = a.e.borrow();
        e.historia
            .desde(self.intervalo().0)
            .iter()
            .map(|p| p.v[i] as f64)
            .fold(0.0, f64::max)
    }

    fn cor(&self, a: &App, i: usize) -> (Nivel, Cor) {
        let (l, v) = limites(a, i);
        let n = nivel(Some(self.maximo(a, i)), l, v);
        (
            n,
            if i == 3 && n == Nivel::Normal {
                CLARO
            } else {
                cor(n)
            },
        )
    }

    fn desenhar(&self, i: usize, c: &gtk::cairo::Context, w: f64, h: f64) {
        let Some(a) = self.app.upgrade() else { return };
        let (ini, fim) = self.intervalo();
        let (_, k) = self.cor(&a, i);
        let e = a.e.borrow();
        let p: Vec<_> = e
            .historia
            .desde(ini)
            .iter()
            .filter(|p| p.v[i] > 0.0)
            .map(|p| (p.t, p.v[i] as f64))
            .collect();
        let _ = linha_do_tempo(c, w, h, &p, (ini, fim), (0.0, 100.0), k);
        c.set_source_rgb(VERMELHO.0, VERMELHO.1, VERMELHO.2);
        c.set_line_width(1.5);
        for v in e.historia.eventos.iter().filter(|v| v.t >= ini) {
            let x = v.t.saturating_sub(ini) as f64 / (fim - ini) as f64 * w;
            c.move_to(x, 0.0);
            c.line_to(x, h);
            let _ = c.stroke();
        }
    }

    fn atualizar(&self) {
        let Some(a) = self.app.upgrade() else { return };
        let (ini, fim) = self.intervalo();
        let (nome, _) = PERIODOS[self.periodo.get()];
        for (i, (v, s)) in self.maximos.iter().enumerate() {
            let m = self.maximo(&a, i);
            v.set_text(&if m <= 0.0 {
                "–".into()
            } else if i < 2 {
                graus(Some(m))
            } else {
                format!("{m:.0}%")
            });
            pintar(v, self.cor(&a, i).0);
            s.set_text(&format!("máx. {nome}"));
        }
        let data = |t: u64, f: &str| {
            glib::DateTime::from_unix_local(t as i64)
                .and_then(|d| d.format(f))
                .map_or(String::new(), |s| s.to_string())
        };
        let f = if fim - ini > 86400 {
            "%d/%m %Hh"
        } else {
            "%H:%M"
        };
        let n = self.horas.len() as u64 - 1;
        for (i, l) in self.horas.iter().enumerate() {
            l.set_text(&data(ini + (fim - ini) * i as u64 / n, f));
        }
        let e = a.e.borrow();
        let v: Vec<_> = e
            .historia
            .eventos
            .iter()
            .rev()
            .filter(|v| v.t >= ini)
            .take(LINHAS)
            .collect();
        self.secao.set_visible(!v.is_empty());
        for (i, l) in self.eventos.iter().enumerate() {
            l.set_visible(i < v.len());
            if let Some(v) = v.get(i) {
                l.set_text(&format!("{}   {}", data(v.t, "%d/%m %H:%M"), v.texto));
            }
        }
        self.graficos.iter().for_each(|g| g.queue_draw());
    }
}

pub fn abrir(app: &Rc<App>) {
    if let Some(j) = &*app.historico.borrow() {
        j.present();
        return;
    }
    let titulo = texto("medio", "Histórico");
    titulo.set_hexpand(true);
    let botoes = gtk::Box::new(Orientation::Horizontal, 8);
    let mut periodos: Vec<gtk::ToggleButton> = vec![];
    for (i, (n, _)) in PERIODOS.into_iter().enumerate() {
        let b = gtk::ToggleButton::with_label(n);
        b.set_group(periodos.first());
        b.set_active(i == 2);
        botoes.append(&b);
        periodos.push(b);
    }
    let topo = caixa(
        Orientation::Horizontal,
        8,
        &[titulo.upcast_ref(), botoes.upcast_ref()],
    );

    let grade = gtk::Grid::builder()
        .column_spacing(16)
        .row_spacing(14)
        .build();
    let (mut graficos, mut maximos) = (vec![], vec![]);
    for (i, n) in NOMES.into_iter().enumerate() {
        let l = texto("titulo", n);
        l.set_valign(Align::Center);
        l.set_width_request(112);
        let g = gtk::DrawingArea::builder()
            .content_height(70)
            .content_width(640)
            .hexpand(true)
            .build();
        let (v, s) = (rotulo("valor", 1.0), rotulo("fraco", 1.0));
        let m = caixa(Orientation::Vertical, 0, &[v.upcast_ref(), s.upcast_ref()]);
        m.set_valign(Align::Center);
        m.set_width_request(84);
        let i = i as i32;
        grade.attach(&l, 0, i, 1, 1);
        grade.attach(&g, 1, i, 1, 1);
        grade.attach(&m, 2, i, 1, 1);
        graficos.push(g);
        maximos.push((v, s));
    }
    let eixo = gtk::CenterBox::new();
    let linha = gtk::Box::builder().homogeneous(true).hexpand(true).build();
    let horas: Vec<_> = (0..5)
        .map(|i| {
            let l = rotulo("fraco", i as f32 / 4.0);
            linha.append(&l);
            l
        })
        .collect();
    eixo.set_center_widget(Some(&linha));
    grade.attach(&eixo, 1, 4, 1, 1);

    let secao = gtk::Box::new(Orientation::Vertical, 4);
    secao.add_css_class("secao");
    let eventos: Vec<_> = (0..LINHAS)
        .map(|_| {
            let l = rotulo("evento", 0.0);
            l.set_ellipsize(gtk::pango::EllipsizeMode::End);
            secao.append(&l);
            l
        })
        .collect();

    let tudo = caixa(
        Orientation::Vertical,
        18,
        &[topo.upcast_ref(), grade.upcast_ref(), secao.upcast_ref()],
    );
    tudo.add_css_class("folga");
    let janela = gtk::Window::builder()
        .title("Histórico do Vigia")
        .resizable(false)
        .css_classes(["ajustes"])
        .child(&tudo)
        .build();
    if let Some(a) = app.janela.application() {
        janela.set_application(Some(&a));
    }
    let tela = Rc::new(Tela {
        app: Rc::downgrade(app),
        periodo: Cell::new(2),
        graficos,
        maximos,
        horas,
        eventos,
        secao,
    });
    for (i, g) in tela.graficos.iter().enumerate() {
        let t = Rc::downgrade(&tela);
        g.set_draw_func(move |_, c, w, h| {
            if let Some(t) = t.upgrade() {
                t.desenhar(i, c, w as f64, h as f64)
            }
        });
    }
    for (i, b) in periodos.iter().enumerate() {
        let t = Rc::downgrade(&tela);
        b.connect_toggled(move |b| {
            if let (true, Some(t)) = (b.is_active(), t.upgrade()) {
                t.periodo.set(i);
                t.atualizar();
            }
        });
    }
    tela.atualizar();
    let t = Rc::downgrade(&tela);
    glib::timeout_add_local(Duration::from_secs(30), move || match t.upgrade() {
        Some(t) => {
            t.atualizar();
            glib::ControlFlow::Continue
        }
        None => glib::ControlFlow::Break,
    });
    // A tela vive enquanto a janela estiver aberta.
    let (a, guarda) = (Rc::downgrade(app), Cell::new(Some(tela)));
    janela.connect_close_request(move |_| {
        guarda.take();
        if let Some(a) = a.upgrade() {
            a.historico.borrow_mut().take();
        }
        glib::Propagation::Proceed
    });
    janela.present();
    *app.historico.borrow_mut() = Some(janela);
}
