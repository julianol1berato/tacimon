//! Trabalho fora da interface: Docker e simulações.
use crate::{
    disco::{self, Ssd},
    docker::{self, Conteiner},
    sensores::{Aberto, Amostra, Painel},
};
use std::{
    sync::{Arc, mpsc},
    thread,
    time::Duration,
};

pub enum Msg {
    Amostra(Box<Amostra>),
    Docker(Option<docker::Uso>),
    Conteineres(Option<Vec<Conteiner>>),
    Ssds(Vec<Ssd>),
    /// Quantos processos e quais contêineres (nome, limite).
    Oom(u64, Vec<(String, Option<u64>)>),
    Limpeza(Result<u64, String>),
    Acao(crate::bandeja::Acao),
}

pub enum Pedido {
    Atualizar,
    Limpar { cache: bool, soltas: bool },
}

/// `--simular disco|cpu|cpu-critica|gpu|gpu-critica|memoria`: altera as leituras para ver o alerta. Nunca toca no Docker de verdade.
pub fn simular(a: &mut Amostra, o: &str) {
    match o {
        "disco" => {
            let t = a.disco_usado + a.disco_livre;
            a.disco_livre = t * 9 / 100;
            a.disco_usado = t - a.disco_livre;
        }
        "cpu" => (a.cpu_temp, a.cpu.uso) = (Some(91.0), 97.0),
        "cpu-critica" => (a.cpu_temp, a.cpu.uso) = (Some(99.0), 100.0),
        "gpu" | "gpu-critica" => {
            if let Some(g) = &mut a.gpu {
                (g.temp, g.uso) = (if o == "gpu" { 85.0 } else { 92.0 }, Some(99.0));
            }
        }
        "nucleos-40" | "nucleos-128" => {
            let n = if o.ends_with("40") { 40 } else { 128 };
            a.cpu.nucleos = (0..n)
                .map(|i| match i % 20 {
                    17..20 => (i * 37 % 60) as f64,
                    _ => 100.0 - (i * 29 % 23) as f64,
                })
                .collect();
            a.cpu.uso = a.cpu.nucleos.iter().sum::<f64>() / n as f64;
            a.cpu.processos = vec![("rustc".into(), n as f64 * 71.0), ("dockerd".into(), 90.0)];
        }
        "memoria" => {
            let m = &mut a.mem;
            m.disponivel = m.total * 7 / 100;
            m.livre = m.total * 2 / 100;
            m.swap_usada = m.swap_total * 2 / 3;
            m.psi = Some(18.4);
        }
        _ => {}
    }
}

pub fn servico_docker(
    pedidos: mpsc::Receiver<Pedido>,
    tx: async_channel::Sender<Msg>,
    simulado: bool,
) {
    let mut falso = docker::Uso {
        dados: 243_000_000_000,
        cache: 612_000_000_000,
        cache_livre: 612_000_000_000,
        soltas: 9_000_000_000,
        imagens: 212_000_000_000,
        volumes: 31_000_000_000,
        maiores: [
            ("build-api:latest", 41_200_000_000),
            ("app-web:latest", 12_400_000_000),
            ("postgres:18", 455_000_000),
        ]
        .map(|(n, b)| (n.into(), b))
        .into(),
    };
    loop {
        let uso = if simulado {
            Some(falso.clone())
        } else {
            docker::uso().ok()
        };
        if tx.send_blocking(Msg::Docker(uso)).is_err() {
            return;
        }
        match pedidos.recv_timeout(Duration::from_secs(300)) {
            Ok(Pedido::Limpar { cache, soltas }) => {
                let r = if simulado {
                    thread::sleep(Duration::from_secs(2));
                    let livres = if cache { falso.cache_livre } else { 0 }
                        + if soltas { falso.soltas } else { 0 };
                    if cache {
                        (falso.cache, falso.cache_livre) = (0, 0);
                    }
                    if soltas {
                        falso.soltas = 0;
                    }
                    Ok(livres)
                } else {
                    docker::limpar(cache, soltas)
                };
                let _ = tx.send_blocking(Msg::Limpeza(r));
            }
            Ok(Pedido::Atualizar) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Com o painel do Docker aberto, mede a cada 2 s; fechado, só conta os ativos.
pub fn servico_conteineres(
    acordado: mpsc::Receiver<()>,
    aberto: Arc<Aberto>,
    tx: async_channel::Sender<Msg>,
    simulado: bool,
) {
    let mut l = docker::Leitor::default();
    let mut antes = false;
    loop {
        let detalhar = aberto.ver() == Painel::Docker;
        let v = if simulado {
            Some(conteineres_falsos())
        } else {
            l.ler(detalhar).ok()
        };
        if tx.send_blocking(Msg::Conteineres(v)).is_err() {
            return;
        }
        // O uso de CPU precisa de duas leituras: a segunda vem logo.
        let ms = match (detalhar, antes) {
            (true, false) => 700,
            (true, true) => 2000,
            _ => 15_000,
        };
        antes = detalhar;
        if let Err(mpsc::RecvTimeoutError::Disconnected) =
            acordado.recv_timeout(Duration::from_millis(ms))
        {
            return;
        }
    }
}

fn conteineres_falsos() -> Vec<Conteiner> {
    [
        ("build-api", 312.0, 3900, Some(8192)),
        ("postgres", 4.0, 1900, Some(2048)),
        ("redis", 0.0, 42, None),
    ]
    .map(
        |(n, cpu, mem, l): (&str, f64, u64, Option<u64>)| Conteiner {
            nome: n.into(),
            cpu: Some(cpu),
            mem: mem << 20,
            limite: l.map(|l| l << 20),
        },
    )
    .into()
}

pub fn servico_ssds(tx: async_channel::Sender<Msg>) {
    while tx.send_blocking(Msg::Ssds(disco::ssds())).is_ok() {
        thread::sleep(Duration::from_secs(600));
    }
}

/// O evento do Docker pode chegar depois do contador do kernel: espera `ate` passar.
pub fn investigar_oom(tx: async_channel::Sender<Msg>, n: u64, desde: u64, ate: u64) {
    thread::spawn(move || {
        while crate::historia::agora() <= ate {
            thread::sleep(Duration::from_millis(500));
        }
        let _ = tx.send_blocking(Msg::Oom(n, docker::oom(desde, ate)));
    });
}
