//! Leituras do sistema: /proc, /sys, statvfs e GPU.
use crate::{
    cpu::{self, Cpu},
    disco::{self, Io},
    gpu::{Gpu, Leitor},
    memoria::Memoria,
};
use std::{
    ffi::CString,
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU8, Ordering},
    time::Instant,
};

/// Qual painel de detalhe está aberto: os outros não gastam leitura.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Painel {
    Nenhum,
    Cpu,
    Gpu,
    Memoria,
    Disco,
    Docker,
}

/// O painel aberto, visto pelas threads de leitura.
#[derive(Default)]
pub struct Aberto(AtomicU8);

impl Aberto {
    pub fn por(&self, p: Painel) {
        self.0.store(p as u8, Ordering::Relaxed);
    }
    pub fn ver(&self) -> Painel {
        use Painel::*;
        [Nenhum, Cpu, Gpu, Memoria, Disco, Docker][self.0.load(Ordering::Relaxed) as usize]
    }
}

#[derive(Debug, Clone, Default)]
pub struct Amostra {
    pub cpu: Cpu,
    pub io: Io,
    pub cpu_temp: Option<f64>,
    pub gpu: Option<Gpu>,
    pub mem: Memoria,
    pub disco_usado: u64,
    pub disco_livre: u64,
    /// (número de série, °C)
    pub nvme: Vec<(String, f64)>,
    pub rede: f64,
}

impl Amostra {
    pub fn nvme_max(&self) -> Option<f64> {
        self.nvme.iter().map(|n| n.1).reduce(f64::max)
    }

    /// Mesma conta do `df`: ignora os blocos reservados ao root.
    pub fn disco_pct(&self) -> f64 {
        pct(self.disco_usado, self.disco_usado + self.disco_livre)
    }
}

fn pct(a: u64, b: u64) -> f64 {
    if b == 0 {
        0.0
    } else {
        a as f64 * 100.0 / b as f64
    }
}

pub struct Sensores {
    disco: CString,
    cpu: cpu::Leitor,
    io: disco::Leitor,
    rede_antes: Option<(String, u64, Instant)>,
    cpu_temp: Option<PathBuf>,
    nvme: Vec<(String, PathBuf)>,
    gpu: Leitor,
    leituras: u64,
}

impl Sensores {
    pub fn novo(disco: &str) -> Self {
        let mut s = Self {
            disco: CString::new(disco).unwrap_or_else(|_| c"/".into()),
            cpu: cpu::Leitor::novo(),
            io: disco::Leitor::novo(disco),
            rede_antes: None,
            cpu_temp: None,
            nvme: vec![],
            gpu: Leitor::novo(),
            leituras: 0,
        };
        s.procurar();
        s
    }

    /// Localiza os sensores. A numeração do hwmon muda entre boots.
    fn procurar(&mut self) {
        self.cpu_temp = None;
        self.nvme.clear();
        let mut dirs: Vec<_> = fs::read_dir("/sys/class/hwmon")
            .map(|d| d.flatten().map(|e| e.path()).collect())
            .unwrap_or_default();
        dirs.sort();
        for d in dirs {
            // temp1 é "Package id 0" (coretemp), "Tctl" (k10temp) ou "Composite" (nvme).
            let t = d.join("temp1_input");
            match fs::read_to_string(d.join("name"))
                .unwrap_or_default()
                .trim()
            {
                "coretemp" | "k10temp" => self.cpu_temp = Some(t),
                "nvme" => {
                    let s = fs::read_to_string(d.join("device/serial")).unwrap_or_default();
                    self.nvme.push((s.trim().to_string(), t));
                }
                _ => {}
            }
        }
        self.gpu.procurar();
    }

    pub fn ler(&mut self, aberto: Painel) -> Amostra {
        self.leituras += 1;
        if self.leituras.is_multiple_of(150) {
            self.procurar();
        }
        let (disco_usado, disco_livre) = self.ler_disco();
        Amostra {
            cpu: self.cpu.ler(aberto == Painel::Cpu),
            io: self.io.ler(),
            cpu_temp: self.cpu_temp.as_ref().and_then(temperatura),
            gpu: self.gpu.ler(aberto == Painel::Gpu),
            mem: Memoria::ler(aberto == Painel::Memoria),
            disco_usado,
            disco_livre,
            nvme: self
                .nvme
                .iter()
                .filter_map(|(s, p)| Some((s.clone(), temperatura(p)?)))
                .collect(),
            rede: self.ler_rede(),
        }
    }

    fn ler_disco(&self) -> (u64, u64) {
        let mut v = std::mem::MaybeUninit::<libc::statvfs>::uninit();
        // SAFETY: caminho terminado em NUL; `v` só é lido se a chamada der certo.
        let v = unsafe {
            if libc::statvfs(self.disco.as_ptr(), v.as_mut_ptr()) != 0 {
                return (0, 0);
            }
            v.assume_init()
        };
        let b = v.f_frsize;
        ((v.f_blocks - v.f_bfree) * b, v.f_bavail * b)
    }

    /// Bytes por segundo (recebidos + enviados) na interface da rota padrão.
    fn ler_rede(&mut self) -> f64 {
        let rotas = fs::read_to_string("/proc/net/route").unwrap_or_default();
        let Some(i) = rotas.lines().skip(1).find_map(|l| {
            let mut c = l.split_whitespace();
            let nome = c.next()?;
            (c.next()? == "00000000").then(|| nome.to_string())
        }) else {
            self.rede_antes = None;
            return 0.0;
        };
        let conta = |x: &str| {
            fs::read_to_string(format!("/sys/class/net/{i}/statistics/{x}_bytes"))
                .ok()
                .and_then(|t| t.trim().parse::<u64>().ok())
                .unwrap_or(0)
        };
        let (total, agora) = (conta("rx") + conta("tx"), Instant::now());
        let taxa = match &self.rede_antes {
            Some((n, antes, quando)) if *n == i => {
                total.saturating_sub(*antes) as f64
                    / agora.duration_since(*quando).as_secs_f64().max(0.001)
            }
            _ => 0.0,
        };
        self.rede_antes = Some((i, total, agora));
        taxa
    }
}

fn temperatura(p: &PathBuf) -> Option<f64> {
    fs::read_to_string(p)
        .ok()?
        .trim()
        .parse::<f64>()
        .ok()
        .map(|m| m / 1000.0)
}

/// "Intel(R) Core(TM) i3-10100 CPU @ 3.60GHz" vira "Core i3-10100".
pub fn modelo_cpu() -> String {
    let t = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let nome = t
        .lines()
        .find_map(|l| l.strip_prefix("model name")?.split_once(": "))
        .map_or("", |x| x.1);
    let nome = nome
        .replace("(R)", "")
        .replace("(TM)", "")
        .replace("Intel ", "")
        .replace("AMD ", "");
    nome.split(" CPU")
        .next()
        .unwrap_or_default()
        .split(" @")
        .next()
        .unwrap_or_default()
        .trim()
        .to_string()
}
