//! Posição da janela e arraste.
use super::*;

impl App {
    pub(super) fn posicionar(&self) {
        if self.arrastando.get() {
            return;
        }
        let (e, c) = (self.e.borrow(), self.cfg.borrow());
        let Some((x, id)) = &e.x else { return };
        let margem = c.margem * self.janela.scale_factor();
        if let Err(e) = x.posicionar(*id, &c.monitor, c.posicao, c.lado == "esquerda", margem) {
            eprintln!("tacimon: posição: {e}");
        }
    }

    pub(super) fn arrastar(self: &Rc<Self>) {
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

    pub(super) fn gravar_posicao(&self) {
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
                    eprintln!("tacimon: {e}");
                }
            }
            Err(e) => eprintln!("tacimon: posição: {e}"),
        }
        self.posicionar();
    }
}
