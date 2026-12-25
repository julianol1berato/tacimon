//! O GTK4 não posiciona janelas nem as mantém atrás das outras; aqui isso é pedido direto ao X11.
use x11rb::{
    connection::Connection,
    protocol::{randr::ConnectionExt as _, xproto::*},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

type R<T> = Result<T, Box<dyn std::error::Error>>;

pub struct X {
    c: RustConnection,
    raiz: Window,
}

impl X {
    pub fn novo() -> R<Self> {
        let (c, tela) = x11rb::connect(None)?;
        let raiz = c.setup().roots[tela].root;
        Ok(Self { c, raiz })
    }

    fn atom(&self, n: &str) -> R<Atom> {
        Ok(self.c.intern_atom(false, n.as_bytes())?.reply()?.atom)
    }

    /// (x, y, largura, altura) na tela inteira, em pixels reais.
    pub fn geometria(&self, j: Window) -> R<[i32; 4]> {
        let g = self.c.get_geometry(j)?.reply()?;
        let t = self.c.translate_coordinates(j, self.raiz, 0, 0)?.reply()?;
        Ok([
            t.dst_x.into(),
            t.dst_y.into(),
            g.width.into(),
            g.height.into(),
        ])
    }

    /// (x, y, botão esquerdo pressionado)
    pub fn ponteiro(&self) -> R<(i32, i32, bool)> {
        let p = self.c.query_pointer(self.raiz)?.reply()?;
        Ok((
            p.root_x.into(),
            p.root_y.into(),
            p.mask.contains(KeyButMask::BUTTON1),
        ))
    }

    pub fn mover(&self, j: Window, x: i32, y: i32) -> R<()> {
        self.c
            .configure_window(j, &ConfigureWindowAux::new().x(x).y(y))?;
        self.c.flush()?;
        Ok(())
    }

    /// Monitor mais próximo do centro da janela e a posição dentro dele, sem passar da borda.
    pub fn relativa(&self, j: Window) -> R<(String, [i32; 2])> {
        let [x, y, l, a] = self.geometria(j)?;
        let (cx, cy) = (x + l / 2, y + a / 2);
        let ms = self
            .c
            .randr_get_monitors(self.raiz, true)?
            .reply()?
            .monitors;
        let m = ms
            .iter()
            .min_by_key(|m| {
                let (mx, my) = (m.x as i32, m.y as i32);
                let dx = cx - cx.clamp(mx, mx + m.width as i32 - 1);
                let dy = cy - cy.clamp(my, my + m.height as i32 - 1);
                dx.pow(2) + dy.pow(2)
            })
            .ok_or("nenhum monitor")?;
        let x = (x - m.x as i32).min(m.width as i32 - l).max(0);
        let y = (y - m.y as i32).min(m.height as i32 - a).max(0);
        let nome = self.c.get_atom_name(m.name)?.reply()?.name;
        Ok((String::from_utf8(nome)?, [x, y]))
    }

    /// Usa a posição gravada ou o canto escolhido, sempre mantendo a janela dentro do monitor.
    pub fn posicionar(
        &self,
        j: Window,
        nome: &str,
        posicao: Option<[i32; 2]>,
        esquerda: bool,
        margem: i32,
    ) -> R<()> {
        let [ax, ay, l, a] = self.geometria(j)?;
        let ms = self
            .c
            .randr_get_monitors(self.raiz, true)?
            .reply()?
            .monitors;
        let alvo = self.atom(nome)?;
        let m = ms
            .iter()
            .find(|m| !nome.is_empty() && m.name == alvo)
            .or_else(|| ms.iter().find(|m| !m.primary))
            .or(ms.first())
            .ok_or("nenhum monitor")?;
        let (ml, ma) = (m.width as i32, m.height as i32);
        let [x, y] = posicao.unwrap_or([if esquerda { margem } else { ml - l - margem }, margem]);
        let x = m.x as i32 + x.min(ml - l).max(0);
        let y = m.y as i32 + y.min(ma - a).max(0);
        if (x, y) != (ax, ay) {
            self.mover(j, x, y)?;
        }
        Ok(())
    }

    fn estado(&self, j: Window, ligar: bool, a: &str, b: &str) -> R<()> {
        let b = if b.is_empty() { 0 } else { self.atom(b)? };
        let e = ClientMessageEvent::new(
            32,
            j,
            self.atom("_NET_WM_STATE")?,
            [ligar as u32, self.atom(a)?, b, 1, 0],
        );
        let m = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        self.c.send_event(false, self.raiz, m, e)?;
        Ok(())
    }

    /// Fora da barra de tarefas e do Alt+Tab, em todos os espaços de trabalho.
    pub fn fixar(&self, j: Window) -> R<()> {
        self.estado(
            j,
            true,
            "_NET_WM_STATE_SKIP_TASKBAR",
            "_NET_WM_STATE_SKIP_PAGER",
        )?;
        self.estado(j, true, "_NET_WM_STATE_STICKY", "")?;
        self.c.sync()?;
        Ok(())
    }

    pub fn camada(&self, j: Window, acima: bool) -> R<()> {
        let (sai, entra) = if acima {
            ("_NET_WM_STATE_BELOW", "_NET_WM_STATE_ABOVE")
        } else {
            ("_NET_WM_STATE_ABOVE", "_NET_WM_STATE_BELOW")
        };
        self.estado(j, false, sai, "")?;
        self.estado(j, true, entra, "")?;
        self.c.sync()?;
        Ok(())
    }
}
