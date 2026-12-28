//! Tacimon: widget de temperaturas, memória, disco e Docker para o X11.
mod ajustes;
mod alerta;
mod app;
mod bandeja;
mod componentes;
mod config;
mod cpu;
mod disco;
mod docker;
mod formato;
mod gpu;
mod historia;
mod janela_historico;
mod memoria;
mod paineis;
mod sensores;
mod servicos;
mod x11;

use app::{App, Canais};
use gtk::{glib, prelude::*};
use historia::Historia;
use sensores::{Aberto, Painel};
use servicos::{Msg, servico_conteineres, servico_docker, servico_ssds, simular};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};

fn ajuda() -> String {
    format!(
        "Tacimon {}\nuso: tacimon [--version] [--simular disco|cpu|cpu-critica|gpu|gpu-critica|memoria|nucleos-40|nucleos-128]",
        env!("CARGO_PKG_VERSION")
    )
}

fn main() -> glib::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let simulacao = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => String::new(),
        ["--version" | "--help"] => {
            println!("{}", ajuda());
            return glib::ExitCode::SUCCESS;
        }
        [
            "--simular",
            o @ ("disco" | "cpu" | "cpu-critica" | "gpu" | "gpu-critica" | "memoria" | "nucleos-40"
            | "nucleos-128"),
        ] => o.to_string(),
        _ => {
            eprintln!("{}", ajuda());
            return glib::ExitCode::FAILURE;
        }
    };
    if std::env::var_os("GSK_RENDERER").is_none() {
        // SAFETY: ainda não há outras threads. O desenho por software evita ocupar a GPU.
        unsafe { std::env::set_var("GSK_RENDERER", "cairo") };
    }
    if std::env::var_os("GSK_DEBUG").is_none() {
        // SAFETY: idem. A repintura parcial do GTK deixa restos de texto nesse modo de desenho.
        unsafe { std::env::set_var("GSK_DEBUG", "full-redraw") };
    }
    gtk::gdk::set_allowed_backends("x11");
    let app = gtk::Application::builder()
        .application_id("dev.tacimon.Tacimon")
        .build();
    if !simulacao.is_empty() {
        app.set_flags(gtk::gio::ApplicationFlags::NON_UNIQUE);
    }
    let aberto: RefCell<Option<Rc<App>>> = RefCell::new(None);
    app.connect_activate(move |app| {
        // Segunda execução (menu de aplicativos): traz o widget que já está aberto.
        if let Some(ui) = &*aberto.borrow() {
            let frente = ui.janela.is_visible()
                && (ui.e.borrow().frente || ui.cfg.borrow().sempre_na_frente);
            if !frente {
                ui.agir(bandeja::Acao::Alternar);
                ui.atualizar_alerta();
            }
            return;
        }
        gtk::Window::set_default_icon_name("dev.tacimon.Tacimon");
        let css = gtk::CssProvider::new();
        css.load_from_string(include_str!("estilo.css"));
        gtk::style_context_add_provider_for_display(
            &gtk::gdk::Display::default().expect("sem tela X11"),
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_USER,
        );
        config::migrar(simulacao.is_empty());
        let cfg = config::carregar();
        let (tx, rx) = async_channel::bounded(8);
        let (ptx, prx) = mpsc::channel();
        let (sim, tx2) = (simulacao.clone(), tx.clone());
        let falso = !sim.is_empty();
        thread::spawn(move || servico_docker(prx, tx2, falso));
        let (disco, intervalo) = (cfg.disco.clone(), cfg.intervalo_segundos.clamp(1, 60));
        let tx3 = tx.clone();
        let visto = Arc::new(Aberto::default());
        let (acordar, acordado) = mpsc::channel();
        let (acordar_docker, acordado_docker) = mpsc::channel();
        let (ab, t) = (visto.clone(), tx.clone());
        thread::spawn(move || servico_conteineres(acordado_docker, ab, t, falso));
        let t = tx.clone();
        thread::spawn(move || servico_ssds(t));
        let ab = visto.clone();
        thread::spawn(move || {
            let mut s = sensores::Sensores::novo(&disco);
            thread::sleep(Duration::from_millis(300));
            let mut antes = Painel::Nenhum;
            loop {
                let painel = ab.ver();
                let mut a = s.ler(painel);
                simular(&mut a, &sim);
                if tx3.send_blocking(Msg::Amostra(Box::new(a))).is_err() {
                    return;
                }
                // Abrir um painel antecipa a próxima leitura; a lista de processos precisa de duas.
                let ms = if painel == Painel::Cpu && antes != painel {
                    700
                } else {
                    intervalo * 1000
                };
                antes = painel;
                if let Err(mpsc::RecvTimeoutError::Disconnected) =
                    acordado.recv_timeout(Duration::from_millis(ms))
                {
                    return;
                }
            }
        });
        let historia = if falso {
            Historia::default()
        } else {
            Historia::carregar()
        };
        let ui = App::novo(
            app,
            cfg,
            Canais {
                pedidos: ptx,
                tx: tx.clone(),
                aberto: visto,
                acordar: [acordar, acordar_docker],
                falso,
            },
            historia,
        );
        ui.e.borrow_mut().bandeja = bandeja::iniciar(tx);
        ui.janela.present();
        *aberto.borrow_mut() = Some(ui.clone());
        glib::spawn_future_local(async move {
            while let Ok(m) = rx.recv().await {
                ui.receber(m);
            }
        });
    });
    app.run_with_args::<&str>(&[])
}
