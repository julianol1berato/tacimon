//! Trabalho fora da interface: Docker e simulações.
use crate::{docker, sensores::Amostra};
use std::{sync::mpsc, thread, time::Duration};

pub enum Msg {
    Amostra(Box<Amostra>),
    Docker(Option<docker::Uso>),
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
        "cpu" => (a.cpu_temp, a.cpu_uso) = (Some(91.0), 97.0),
        "cpu-critica" => (a.cpu_temp, a.cpu_uso) = (Some(99.0), 100.0),
        "gpu" | "gpu-critica" => {
            if let Some(g) = &mut a.gpu {
                (g.temp, g.uso) = (if o == "gpu" { 85.0 } else { 92.0 }, Some(99.0));
            }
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
