//! Avisos, camada da janela e ícone da bandeja.
use super::*;
use crate::servicos::investigar_oom;

impl App {
    pub(super) fn avaliar(&self) {
        let mut e = self.e.borrow_mut();
        let a = e.amostra.clone();
        let agora = Instant::now();
        let mut primeiro = None;
        for (t, al) in e.alertas.iter_mut() {
            let v = match t {
                Tipo::Nvme => a.nvme_max(),
                Tipo::Disco => Some(a.disco_pct()),
            };
            if al.avaliar(v, agora) && primeiro.is_none() {
                primeiro = Some(*t);
            }
        }
        if primeiro == Some(Tipo::Disco) && e.visivel != primeiro {
            let _ = self.canais.pedidos.send(Pedido::Atualizar);
        }
        let novo = primeiro.is_some() && e.visivel != primeiro;
        e.visivel = primeiro;
        drop(e);
        if novo {
            // Um aviso novo aparece mesmo com o widget oculto.
            self.janela.set_visible(true);
            let (m, d) = texto(&self.e.borrow(), primeiro.expect("há um aviso"));
            self.anotar(&m);
            self.notificar("aviso", &m, &d);
        }
        self.notificar_eventos();
    }

    /// OOM kill, temperatura crítica e memória não abrem aviso no widget, só notificam.
    fn notificar_eventos(&self) {
        let mut avisos = vec![];
        {
            let mut e = self.e.borrow_mut();
            let agora = Instant::now();
            let mem = &e.amostra.mem;
            let em_uso = format!("{} de {} GiB em uso", gib(mem.usada()), gib(mem.total));
            let valores = [
                e.amostra.cpu_temp,
                e.amostra.gpu.as_ref().map(|g| g.temp),
                Some(mem.pct()),
            ];
            for (((al, antes), v), nome) in
                e.criticas
                    .iter_mut()
                    .zip(valores)
                    .zip(["Processador", "Placa de vídeo", "Memória"])
            {
                let ativo = al.avaliar(v, agora);
                if ativo && !*antes {
                    let (u, corpo) = if nome == "Memória" {
                        ("%", em_uso.clone())
                    } else {
                        (" °C", format!("Limite: {:.0} °C", al.limite))
                    };
                    avisos.push((nome, format!("{nome} a {}{u}", inteiro(v)), corpo));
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
                let desde = e.oom_visto;
                e.oom_visto = historia::agora() + 2;
                investigar_oom(self.canais.tx.clone(), n, desde, e.oom_visto);
            }
            let (_, cheio) = e.previsao();
            match cheio {
                Some(s) if s < 3600 && !e.enchendo => {
                    e.enchendo = true;
                    avisos.push((
                        "enchendo",
                        format!("Disco cheio em {}", historia::prazo(s)),
                        format!("Restam {}", bytes(e.amostra.disco_livre)),
                    ));
                }
                Some(..7200) => {}
                _ => e.enchendo = false,
            }
        }
        for (id, titulo, corpo) in avisos {
            self.anotar(&titulo);
            self.notificar(id, &titulo, &corpo);
        }
    }

    fn anotar(&self, texto: &str) {
        self.e
            .borrow_mut()
            .historia
            .evento(historia::agora(), texto);
    }

    /// Sem contêiner no evento, foi um processo do sistema ou uma etapa de build.
    pub(super) fn registrar_oom(&self, n: u64, v: Vec<(String, Option<u64>)>) {
        let nomes: Vec<String> = v
            .into_iter()
            .map(|(nome, l)| match l {
                Some(l) => format!("{nome}, limite {}", binario(l)),
                None => nome,
            })
            .collect();
        let s = if n == 1 { "" } else { "s" };
        if nomes.is_empty() {
            let t = format!("OOM kill: {n} processo{s} fora de contêiner");
            self.anotar(&t);
        }
        for x in &nomes {
            self.anotar(&format!("{}{x}", historia::OOM));
        }
        let corpo = if nomes.is_empty() {
            format!("{n} processo{s} do sistema ou de um build")
        } else {
            nomes.join("\n")
        };
        self.notificar("oom", "OOM kill", &corpo);
        self.mostrar_docker();
    }

    fn notificar(&self, id: &str, titulo: &str, corpo: &str) {
        if !self.cfg.borrow().notificar {
            return;
        }
        let n = gtk::gio::Notification::new(titulo);
        n.set_body(Some(corpo));
        n.set_icon(&gtk::gio::ThemedIcon::new("dev.tacimon.Tacimon"));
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
        // Com Disco ou Docker abertos, o detalhe já mostra o mesmo e tem o botão de limpar.
        let repetido = e.visivel == Some(Tipo::Disco)
            && matches!(self.canais.aberto.ver(), Painel::Disco | Painel::Docker);
        self.alerta.set_visible(e.visivel.is_some() && !repetido);
        // Com alerta, passa à frente das outras janelas; sem alerta, volta para o fundo.
        let acima = e.visivel.is_some() || e.frente || self.cfg.borrow().sempre_na_frente;
        if acima != e.acima
            && let Some((x, id)) = &e.x
        {
            if let Err(err) = x.camada(*id, acima) {
                eprintln!("tacimon: X11: {err}");
            }
            e.acima = acima;
        }
    }

    pub fn agir(self: &Rc<Self>, a: bandeja::Acao) {
        match a {
            bandeja::Acao::Alternar => {
                let visivel = self.janela.is_visible();
                if self.cfg.borrow().sempre_na_frente {
                    // Já está na frente: o clique só pode ocultar ou mostrar.
                    self.janela.set_visible(!visivel);
                    return;
                }
                let frente = !(visivel && self.e.borrow().frente);
                self.e.borrow_mut().frente = frente;
                self.janela.set_visible(true);
            }
            bandeja::Acao::Sempre => {
                let mut c = self.cfg.borrow().clone();
                c.sempre_na_frente = !c.sempre_na_frente;
                self.e.borrow_mut().frente = false;
                if let Err(e) = self.aplicar(c) {
                    eprintln!("tacimon: não consegui salvar: {e}");
                }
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
            sempre: c.sempre_na_frente,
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
            format!("{} °C, limite {limite:.0} °C", inteiro(a.nvme_max())),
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
