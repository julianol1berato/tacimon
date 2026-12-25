//! Processador em detalhe: núcleos, clock, carga, PSI, throttling e processos.
use crate::formato::{Nivel, nivel, psi};
use std::{collections::HashMap, fs, time::Instant};

#[derive(Debug, Clone, Default)]
pub struct Cpu {
    pub uso: f64,
    pub nucleos: Vec<f64>,
    /// Média dos núcleos e máximo, em kHz.
    pub clock: Option<u64>,
    pub clock_max: Option<u64>,
    pub carga: Vec<String>,
    pub psi: Option<f64>,
    /// Desde o boot. `None` fora da Intel.
    pub throttling: Option<u64>,
    /// (nome, % de um núcleo). Só com o painel aberto.
    pub processos: Vec<(String, f64)>,
}

impl Cpu {
    /// Com CPU sobrando, a fila é de quem está preso a poucos núcleos, como um
    /// build em contêiner: não passa de laranja.
    pub fn nivel_psi(&self) -> Nivel {
        let n = nivel(self.psi, 10.0, 40.0);
        if self.uso < 80.0 {
            n.min(Nivel::Quente)
        } else {
            n
        }
    }
}

#[derive(Default)]
pub struct Leitor {
    antes: Vec<(u64, u64)>,
    processos: Option<(Instant, HashMap<u32, u64>)>,
}

impl Leitor {
    pub fn novo() -> Self {
        Self {
            antes: tempos(&arq("/proc/stat")),
            processos: None,
        }
    }

    pub fn ler(&mut self, detalhar: bool) -> Cpu {
        let agora = tempos(&arq("/proc/stat"));
        let mut usos: Vec<f64> = agora
            .iter()
            .zip(&self.antes)
            .map(|(a, b)| {
                let (t, o) = (a.0.saturating_sub(b.0), a.1.saturating_sub(b.1));
                t.saturating_sub(o) as f64 * 100.0 / t.max(1) as f64
            })
            .collect();
        self.antes = agora;
        let uso = if usos.is_empty() { 0.0 } else { usos.remove(0) };
        if !detalhar {
            self.processos = None;
            return Cpu {
                uso,
                nucleos: usos,
                ..Default::default()
            };
        }
        let base = "/sys/devices/system/cpu";
        let n = |p: String| arq(&p).trim().parse::<u64>().ok();
        // Ler o clock pode acordar o núcleo: 16 espalhados bastam para a média.
        let clocks: Vec<u64> = (0..usos.len())
            .step_by(usos.len().div_ceil(16).max(1))
            .filter_map(|i| n(format!("{base}/cpu{i}/cpufreq/scaling_cur_freq")))
            .collect();
        Cpu {
            uso,
            clock: (!clocks.is_empty()).then(|| clocks.iter().sum::<u64>() / clocks.len() as u64),
            clock_max: (0..usos.len())
                .filter_map(|i| n(format!("{base}/cpu{i}/cpufreq/cpuinfo_max_freq")))
                .max(),
            nucleos: usos,
            carga: arq("/proc/loadavg")
                .split_whitespace()
                .take(3)
                .filter_map(|x| x.parse().ok())
                .map(crate::formato::decimal)
                .collect(),
            psi: psi(&arq("/proc/pressure/cpu")),
            throttling: n(format!(
                "{base}/cpu0/thermal_throttle/package_throttle_count"
            )),
            processos: self.ler_processos(),
        }
    }

    /// A primeira leitura só guarda a base: o uso é a diferença entre duas.
    fn ler_processos(&mut self) -> Vec<(String, f64)> {
        let agora = Instant::now();
        let (mut tiques, mut nomes) = (HashMap::new(), HashMap::new());
        for e in fs::read_dir("/proc").into_iter().flatten().flatten() {
            let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else {
                continue;
            };
            if let Some((nome, t)) = processo(&arq(&format!("/proc/{pid}/stat"))) {
                tiques.insert(pid, t);
                nomes.insert(pid, nome);
            }
        }
        let antes = self.processos.replace((agora, tiques));
        let (Some((quando, antes)), Some((_, tiques))) = (antes, &self.processos) else {
            return vec![];
        };
        // SAFETY: consulta sem efeitos.
        let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) }.max(1) as f64;
        let s = agora.duration_since(quando).as_secs_f64().max(0.001);
        let mut soma: HashMap<&str, u64> = HashMap::new();
        for (pid, t) in tiques {
            // Processo novo: tudo que ele gastou foi neste intervalo.
            let d = t.saturating_sub(*antes.get(pid).unwrap_or(&0));
            *soma.entry(&nomes[pid]).or_default() += d;
        }
        let mut v: Vec<_> = soma
            .into_iter()
            .filter(|(_, t)| *t > 0)
            .map(|(n, t)| (n.to_string(), t as f64 / hz / s * 100.0))
            .collect();
        v.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        v.truncate(3);
        v
    }
}

fn arq(p: &str) -> String {
    fs::read_to_string(p).unwrap_or_default()
}

/// (nome, utime + stime). O nome pode ter espaços e parênteses.
fn processo(stat: &str) -> Option<(String, u64)> {
    let (a, b) = (stat.find('(')?, stat.rfind(')')?);
    let c: Vec<&str> = stat[b + 1..].split_whitespace().collect();
    Some((
        stat[a + 1..b].to_string(),
        c.get(11)?.parse::<u64>().ok()? + c.get(12)?.parse::<u64>().ok()?,
    ))
}

/// (total, ocioso) da linha geral e de cada núcleo.
/// `guest` já está contado em `user`, por isso só os 8 primeiros campos.
fn tempos(stat: &str) -> Vec<(u64, u64)> {
    stat.lines()
        .take_while(|l| l.starts_with("cpu"))
        .map(|l| {
            let v: Vec<u64> = l
                .split_whitespace()
                .skip(1)
                .take(8)
                .filter_map(|x| x.parse().ok())
                .collect();
            (
                v.iter().sum(),
                v.get(3).unwrap_or(&0) + v.get(4).unwrap_or(&0),
            )
        })
        .collect()
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn tempos_ignoram_guest_e_param_nos_nucleos() {
        assert_eq!(
            tempos("cpu  10 0 5 80 5 0 0 0 7 0\ncpu0 1 0 0 9 0 0 0 0 0 0\nintr 5\n"),
            [(100, 85), (10, 9)]
        );
    }
    #[test]
    fn psi_so_fica_vermelho_com_a_cpu_cheia() {
        let n = |uso, psi| {
            Cpu {
                uso,
                psi,
                ..Default::default()
            }
            .nivel_psi()
        };
        assert_eq!(n(28.0, Some(71.0)), Nivel::Quente);
        assert_eq!(n(79.9, Some(71.0)), Nivel::Quente);
        assert_eq!(n(80.0, Some(71.0)), Nivel::Critico);
        assert_eq!(n(100.0, Some(39.9)), Nivel::Quente);
        assert_eq!(n(100.0, Some(9.9)), Nivel::Normal);
        assert_eq!(n(100.0, None), Nivel::Normal);
    }
    #[test]
    fn processo_com_parenteses_no_nome() {
        let s = "42 (a (b) c) S 1 1 1 0 -1 4 0 0 0 0 70 30 0 0 20 0 1 0 5 0 0";
        assert_eq!(processo(s), Some(("a (b) c".into(), 100)));
        assert_eq!(processo(""), None);
    }
}
