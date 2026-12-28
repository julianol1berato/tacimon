//! Ícone ao lado do relógio (StatusNotifierItem), com a cor da temperatura.
use crate::{
    formato::{AZUL, LARANJA, Nivel, VERMELHO},
    servicos::Msg,
};
use gtk::cairo;
use ksni::{
    blocking::TrayMethods,
    menu::{CheckmarkItem, StandardItem},
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Acao {
    Alternar,
    Sempre,
    Ocultar,
    Ajustes,
    Sair,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Estado {
    pub nivel: Nivel,
    pub resumo: String,
    pub frente: bool,
    pub sempre: bool,
    pub oculto: bool,
}

pub struct Bandeja {
    tx: async_channel::Sender<Msg>,
    estado: Estado,
}

pub struct Alca {
    h: ksni::blocking::Handle<Bandeja>,
    ultimo: Estado,
}

impl Alca {
    pub fn mostrar(&mut self, e: Estado) {
        if e != self.ultimo {
            self.ultimo = e.clone();
            self.h.update(move |b| b.estado = e);
        }
    }
    pub fn fechar(&self) {
        self.h.shutdown();
    }
}

pub fn iniciar(tx: async_channel::Sender<Msg>) -> Option<Alca> {
    let estado = Estado {
        nivel: Nivel::Normal,
        resumo: String::new(),
        frente: false,
        sempre: false,
        oculto: false,
    };
    // Na abertura da sessão o painel pode ainda não existir: o ícone aparece quando ele chegar.
    match (Bandeja {
        tx,
        estado: estado.clone(),
    })
    .assume_sni_available(true)
    .spawn()
    {
        Ok(h) => Some(Alca { h, ultimo: estado }),
        Err(e) => {
            eprintln!("tacimon: sem ícone na bandeja: {e}");
            None
        }
    }
}

impl Bandeja {
    fn pedir(&self, a: Acao) {
        // `try_send`: nunca bloquear aqui, pois a interface pode estar atualizando o ícone.
        let _ = self.tx.try_send(Msg::Acao(a));
    }
}

impl ksni::Tray for Bandeja {
    fn id(&self) -> String {
        "tacimon".into()
    }
    fn title(&self) -> String {
        "Tacimon".into()
    }
    fn category(&self) -> ksni::Category {
        ksni::Category::Hardware
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let cor = match self.estado.nivel {
            Nivel::Normal => AZUL,
            Nivel::Quente => LARANJA,
            Nivel::Critico => VERMELHO,
        };
        [22, 32, 48]
            .into_iter()
            .filter_map(|t| desenhar(t, cor).ok())
            .collect()
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: "Tacimon".into(),
            description: self.estado.resumo.clone(),
            ..Default::default()
        }
    }
    fn activate(&mut self, _: i32, _: i32, _: Option<String>) {
        self.pedir(Acao::Alternar);
    }
    fn tray_unavailable(&self, _: ksni::Error) -> bool {
        true
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        let item = |t: &str, a: Acao| {
            StandardItem {
                label: t.into(),
                activate: Box::new(move |b: &mut Self, _| b.pedir(a)),
                ..Default::default()
            }
            .into()
        };
        let e = &self.estado;
        let frente = if e.sempre {
            "Mostrar"
        } else if e.frente && !e.oculto {
            "Mandar para o fundo"
        } else {
            "Trazer para a frente"
        };
        let mut m = vec![];
        if !e.sempre || e.oculto {
            m.push(item(frente, Acao::Alternar));
        }
        if !e.oculto {
            m.push(item("Ocultar", Acao::Ocultar));
        }
        m.push(
            CheckmarkItem {
                label: "Sempre na frente".into(),
                checked: e.sempre,
                activate: Box::new(|b: &mut Self, _| b.pedir(Acao::Sempre)),
                ..Default::default()
            }
            .into(),
        );
        m.extend([
            item("Ajustes", Acao::Ajustes),
            ksni::MenuItem::Separator,
            item("Sair", Acao::Sair),
        ]);
        m
    }
}

/// Versão simples do ícone do aplicativo, legível em 22 px.
fn desenhar(t: i32, cor: (f64, f64, f64)) -> Result<ksni::Icon, Box<dyn std::error::Error>> {
    let mut s = cairo::ImageSurface::create(cairo::Format::ARgb32, t, t)?;
    {
        let c = cairo::Context::new(&s)?;
        c.scale(t as f64 / 22.0, t as f64 / 22.0);
        c.set_source_rgb(cor.0, cor.1, cor.2);
        c.set_line_width(2.2);
        c.arc(11.0, 11.0, 8.9, 0.0, std::f64::consts::TAU);
        c.stroke()?;
        c.set_line_width(1.8);
        c.set_line_join(cairo::LineJoin::Round);
        c.set_line_cap(cairo::LineCap::Round);
        for (x, y) in [
            (5.5, 11.8),
            (8.0, 11.8),
            (9.8, 7.3),
            (12.3, 15.0),
            (14.2, 11.0),
            (16.5, 11.0),
        ] {
            c.line_to(x, y);
        }
        c.stroke()?;
    }
    s.flush();
    let passo = s.stride() as usize;
    let d = s.data()?;
    // Cairo: u32 nativo pré-multiplicado. Bandeja: bytes A, R, G, B sem pré-multiplicar.
    let data = d
        .chunks(passo)
        .flat_map(|l| l[..t as usize * 4].chunks(4))
        .flat_map(|p| {
            let v = u32::from_ne_bytes([p[0], p[1], p[2], p[3]]);
            let [a, r, g, b] = v.to_be_bytes();
            let cheio = |x: u8| {
                if a == 0 {
                    0
                } else {
                    (x as u32 * 255 / a as u32).min(255) as u8
                }
            };
            [a, cheio(r), cheio(g), cheio(b)]
        })
        .collect();
    Ok(ksni::Icon {
        width: t,
        height: t,
        data,
    })
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn icone_tem_a_cor_e_fundo_transparente() {
        let i = desenhar(22, LARANJA).unwrap();
        assert_eq!(i.data.len(), 22 * 22 * 4);
        assert_eq!(i.data[0], 0);
        let anel = &i.data[(11 * 22 + 2) * 4..][..4];
        assert!(anel[0] > 200 && anel[1] > 240 && anel[3] < 100, "{anel:?}");
    }
}
