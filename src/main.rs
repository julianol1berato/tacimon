//! Vigia: widget de temperaturas, memória, disco e Docker para o X11.
mod ajustes;
mod alerta;
mod app;
mod bandeja;
mod componentes;
mod config;
mod docker;
mod formato;
mod gpu;
mod memoria;
mod sensores;
mod servicos;
mod x11;

use app::App;
use gtk::{glib, prelude::*};
use servicos::{Msg, servico_docker, simular};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

fn ajuda() -> String {
    format!(
        "Vigia {}\nuso: vigia [--version] [--simular disco|cpu|cpu-critica|gpu|gpu-critica|memoria]",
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
            o @ ("disco" | "cpu" | "cpu-critica" | "gpu" | "gpu-critica" | "memoria"),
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
        .application_id("dev.vigia.Vigia")
        .build();
    if !simulacao.is_empty() {
        app.set_flags(gtk::gio::ApplicationFlags::NON_UNIQUE);
    }
    let aberto: RefCell<Option<Rc<App>>> = RefCell::new(None);
    app.connect_activate(move |app| {
        // Segunda execução (menu de aplicativos): traz o widget que já está aberto.
        if let Some(ui) = &*aberto.borrow() {
            let frente = ui.janela.is_visible() && ui.e.borrow().frente;
            if !frente {
                ui.agir(bandeja::Acao::Alternar);
                ui.atualizar_alerta();
            }
            return;
        }
        gtk::Window::set_default_icon_name("dev.vigia.Vigia");
        let css = gtk::CssProvider::new();
        css.load_from_string(include_str!("estilo.css"));
        gtk::style_context_add_provider_for_display(
            &gtk::gdk::Display::default().expect("sem tela X11"),
            &css,
            gtk::STYLE_PROVIDER_PRIORITY_USER,
        );
        let cfg = config::carregar();
        let (tx, rx) = async_channel::bounded(8);
        let (ptx, prx) = mpsc::channel();
        let (sim, tx2) = (simulacao.clone(), tx.clone());
        let falso = !sim.is_empty();
        thread::spawn(move || servico_docker(prx, tx2, falso));
        let (disco, intervalo) = (cfg.disco.clone(), cfg.intervalo_segundos.clamp(1, 60));
        let tx3 = tx.clone();
        let detalhar = Arc::new(AtomicBool::new(false));
        let detalhar2 = detalhar.clone();
        let (acordar, acordado) = mpsc::channel();
        thread::spawn(move || {
            let mut s = sensores::Sensores::novo(&disco);
            thread::sleep(Duration::from_millis(300));
            loop {
                let mut a = s.ler(detalhar2.load(Ordering::Relaxed));
                simular(&mut a, &sim);
                if tx3.send_blocking(Msg::Amostra(Box::new(a))).is_err() {
                    return;
                }
                // Abrir o painel de memória antecipa a próxima leitura.
                if let Err(mpsc::RecvTimeoutError::Disconnected) =
                    acordado.recv_timeout(Duration::from_secs(intervalo))
                {
                    return;
                }
            }
        });
        let ui = App::novo(app, cfg, ptx, detalhar, acordar);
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
