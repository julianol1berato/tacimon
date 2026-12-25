//! Avisos, camada da janela e ícone da bandeja.
use super::*;

impl App {
    pub(super) fn avaliar(&self) {
        let mut e = self.e.borrow_mut();
        let a = e.amostra.clone();
        let agora = Instant::now();
        let mut primeiro = None;
        for (t, al) in e.alertas.iter_mut() {
            let v = match t {
                Tipo::Nvme => a.nvme.iter().copied().reduce(f64::max),
                Tipo::Disco => Some(a.disco_pct()),
                Tipo::Memoria => Some(a.mem.pct()),
            };
            if al.avaliar(v, agora) && primeiro.is_none() {
                primeiro = Some(*t);
            }
        }
        if primeiro == Some(Tipo::Disco) && e.visivel != primeiro {
            let _ = self.pedidos.send(Pedido::Atualizar);
        }
        let novo = primeiro.is_some() && e.visivel != primeiro;
        e.visivel = primeiro;
        drop(e);
        if novo {
            // Um aviso novo aparece mesmo com o widget oculto.
            self.janela.set_visible(true);
            let (m, d) = texto(&self.e.borrow(), primeiro.expect("há um aviso"));
            self.notificar("aviso", &m, &d);
        }
        self.notificar_eventos();
    }

    /// OOM kill e temperatura crítica não abrem aviso no widget, só notificam.
    fn notificar_eventos(&self) {
        let mut avisos = vec![];
        {
            let mut e = self.e.borrow_mut();
            let agora = Instant::now();
            let temps = [e.amostra.cpu_temp, e.amostra.gpu.as_ref().map(|g| g.temp)];
            for (((al, antes), t), nome) in e
                .criticas
                .iter_mut()
                .zip(temps)
                .zip(["Processador", "Placa de vídeo"])
            {
                let ativo = al.avaliar(t, agora);
                if ativo && !*antes {
                    avisos.push((
                        nome,
                        format!("{nome} a {} °C", inteiro(t)),
                        format!("Limite: {:.0} °C", al.limite),
                    ));
                }
                *antes = ativo;
            }
            let oom = e.amostra.mem.oom;
            if let Some(n) = e
                .oom
                .replace(oom)
                .map(|a| oom.saturating_sub(a))
                .filter(|n| *n > 0)
            {
                avisos.push((
                    "oom",
                    "OOM kill".into(),
                    format!("{n} processo(s) morto(s) pelo kernel, {oom} desde o boot"),
                ));
            }
        }
        for (id, titulo, corpo) in avisos {
            self.notificar(id, &titulo, &corpo);
        }
    }

    fn notificar(&self, id: &str, titulo: &str, corpo: &str) {
        if !self.cfg.borrow().notificar {
            return;
        }
        let n = gtk::gio::Notification::new(titulo);
        n.set_body(Some(corpo));
        n.set_icon(&gtk::gio::ThemedIcon::new("dev.vigia.Vigia"));
        n.set_priority(gtk::gio::NotificationPriority::High);
        if let Some(a) = self.janela.application() {
            a.send_notification(Some(id), &n);
        }
    }

    pub fn atualizar_alerta(&self) {
        let revisando = self.revisao.is_visible();
        let mut e = self.e.borrow_mut();
        if let Some(t) = e.visivel {
            let (m, d) = texto(&e, t);
            self.manchete.set_text(&m);
            self.detalhe.set_text(&d);
            self.revisar
                .set_visible(t == Tipo::Disco && e.docker.is_some() && !revisando);
        }
        self.alerta.set_visible(e.visivel.is_some());
        // Com alerta, passa à frente das outras janelas; sem alerta, volta para o fundo.
        let acima = e.visivel.is_some() || e.frente;
        if acima != e.acima
            && let Some((x, id)) = &e.x
        {
            if let Err(err) = x.camada(*id, acima) {
                eprintln!("vigia: X11: {err}");
            }
            e.acima = acima;
        }
    }

    pub fn agir(self: &Rc<Self>, a: bandeja::Acao) {
        match a {
            bandeja::Acao::Alternar => {
                let frente = !(self.janela.is_visible() && self.e.borrow().frente);
                self.e.borrow_mut().frente = frente;
                self.janela.set_visible(true);
            }
            bandeja::Acao::Ocultar => {
                self.e.borrow_mut().frente = false;
                self.janela.set_visible(false);
            }
            bandeja::Acao::Ajustes => ajustes::abrir(self),
            bandeja::Acao::Sair => {
                if let Some(b) = &self.e.borrow().bandeja {
                    b.fechar();
                }
                if let Some(a) = self.janela.application() {
                    a.quit();
                }
            }
        }
    }

    pub(super) fn atualizar_bandeja(&self) {
        let oculto = !self.janela.is_visible();
        let mut e = self.e.borrow_mut();
        let (a, c) = (&e.amostra, self.cfg.borrow());
        let gpu = a.gpu.as_ref().map(|g| g.temp);
        let niveis = [
            nivel(a.cpu_temp, c.cpu_laranja, c.cpu_vermelho),
            nivel(gpu, c.gpu_laranja, c.gpu_vermelho),
            a.mem.saude(),
        ];
        let n = if niveis.contains(&Nivel::Critico) {
            Nivel::Critico
        } else if niveis.contains(&Nivel::Quente) || e.visivel.is_some() {
            Nivel::Quente
        } else {
            Nivel::Normal
        };
        let gpu = gpu.map_or(String::new(), |t| format!("GPU {}, ", graus(Some(t))));
        let resumo = format!(
            "CPU {}, {gpu}{} livres",
            graus(a.cpu_temp),
            bytes(a.disco_livre)
        );
        let novo = bandeja::Estado {
            nivel: n,
            resumo,
            frente: e.frente,
            oculto,
        };
        if let Some(b) = &mut e.bandeja {
            b.mostrar(novo);
        }
    }
}

/// Título e detalhe do aviso.
fn texto(e: &Estado, t: Tipo) -> (String, String) {
    let a = &e.amostra;
    let limite = e
        .alertas
        .iter()
        .find(|(x, _)| *x == t)
        .map_or(0.0, |(_, a)| a.limite);
    match t {
        Tipo::Nvme => (
            "SSD muito quente".into(),
            format!(
                "{} °C, limite {limite:.0} °C",
                inteiro(a.nvme.iter().copied().reduce(f64::max))
            ),
        ),
        Tipo::Memoria => (
            "Memória quase cheia".into(),
            format!("{} de {} GiB em uso", gib(a.mem.usada()), gib(a.mem.total)),
        ),
        Tipo::Disco => (
            format!("Restam {} no disco", bytes(a.disco_livre)),
            match &e.docker {
                Some(d) if d.cache_livre > 1_000_000_000 => {
                    format!("O cache de build do Docker ocupa {}", bytes(d.cache_livre))
                }
                _ => format!("{:.0}% em uso", a.disco_pct()),
            },
        ),
    }
}
