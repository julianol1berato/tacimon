//! Leituras do sistema: /proc, /sys, statvfs e NVML.
use nvml_wrapper::{Nvml, enum_wrappers::device::TemperatureSensor};
use std::{ffi::CString, fs, path::PathBuf, time::Instant};

#[derive(Debug, Clone, Default)]
pub struct Gpu {
    pub nome: String,
    pub uso: f64,
    pub temp: f64,
    pub mem_usada: u64,
    pub mem_total: u64,
}

#[derive(Debug, Clone, Default)]
pub struct Amostra {
    pub cpu_uso: f64,
    pub cpu_temp: Option<f64>,
    pub gpu: Option<Gpu>,
    pub mem_usada: u64,
    pub mem_total: u64,
    pub swap_usada: u64,
    pub disco_usado: u64,
    pub disco_livre: u64,
    pub nvme: Vec<f64>,
    pub rede: f64,
}

impl Amostra {
    pub fn mem_pct(&self) -> f64 {
        pct(self.mem_usada, self.mem_total)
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
    cpu_antes: (u64, u64),
    rede_antes: Option<(String, u64, Instant)>,
    cpu_temp: Option<PathBuf>,
    nvme: Vec<PathBuf>,
    nvml: Option<Nvml>,
    leituras: u64,
}

impl Sensores {
    pub fn novo(disco: &str) -> Self {
        let mut s = Self {
            disco: CString::new(disco).unwrap_or_else(|_| c"/".into()),
            cpu_antes: ler_cpu(),
            rede_antes: None,
            cpu_temp: None,
            nvme: vec![],
            nvml: None,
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
                "nvme" => self.nvme.push(t),
                _ => {}
            }
        }
        if self.nvml.is_none() {
            self.nvml = Nvml::builder()
                .lib_path("libnvidia-ml.so.1".as_ref())
                .init()
                .ok();
        }
    }

    pub fn ler(&mut self) -> Amostra {
        self.leituras += 1;
        if self.leituras.is_multiple_of(150) {
            self.procurar();
        }
        let agora = ler_cpu();
        let (dt, di) = (
            agora.0.saturating_sub(self.cpu_antes.0),
            agora.1.saturating_sub(self.cpu_antes.1),
        );
        self.cpu_antes = agora;
        let (mem_total, mem_usada, swap_usada) =
            memoria(&fs::read_to_string("/proc/meminfo").unwrap_or_default());
        let (disco_usado, disco_livre) = self.ler_disco();
        Amostra {
            cpu_uso: pct(dt.saturating_sub(di), dt),
            cpu_temp: self.cpu_temp.as_ref().and_then(temperatura),
            gpu: self.ler_gpu(),
            mem_usada,
            mem_total,
            swap_usada,
            disco_usado,
            disco_livre,
            nvme: self.nvme.iter().filter_map(temperatura).collect(),
            rede: self.ler_rede(),
        }
    }

    fn ler_gpu(&mut self) -> Option<Gpu> {
        let lida = (|| {
            let d = self.nvml.as_ref()?.device_by_index(0).ok()?;
            let m = d.memory_info().ok()?;
            Some(Gpu {
                nome: d.name().unwrap_or_default().replace("NVIDIA GeForce ", ""),
                uso: d.utilization_rates().map(|u| u.gpu as f64).unwrap_or(0.0),
                temp: d.temperature(TemperatureSensor::Gpu).ok()? as f64,
                mem_usada: m.used,
                mem_total: m.total,
            })
        })();
        if lida.is_none() {
            // Driver recarregado ou ausente: `procurar` tenta de novo depois.
            self.nvml = None;
        }
        lida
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

fn ler_cpu() -> (u64, u64) {
    tempos_cpu(&fs::read_to_string("/proc/stat").unwrap_or_default())
}

/// (total, ocioso). `guest` já está contado em `user`, por isso só os 8 primeiros campos.
fn tempos_cpu(stat: &str) -> (u64, u64) {
    let v: Vec<u64> = stat
        .lines()
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .skip(1)
        .take(8)
        .filter_map(|x| x.parse().ok())
        .collect();
    (
        v.iter().sum(),
        v.get(3).unwrap_or(&0) + v.get(4).unwrap_or(&0),
    )
}

/// (total, usada, swap usada) em bytes.
fn memoria(t: &str) -> (u64, u64, u64) {
    let campo = |n: &str| {
        t.lines()
            .find_map(|l| {
                l.strip_prefix(n)?
                    .strip_prefix(':')?
                    .split_whitespace()
                    .next()?
                    .parse::<u64>()
                    .ok()
            })
            .unwrap_or(0)
            * 1024
    };
    let total = campo("MemTotal");
    (
        total,
        total.saturating_sub(campo("MemAvailable")),
        campo("SwapTotal").saturating_sub(campo("SwapFree")),
    )
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn cpu_ignora_guest() {
        assert_eq!(tempos_cpu("cpu  10 0 5 80 5 0 0 0 7 0\ncpu0 1"), (100, 85));
    }
    #[test]
    fn memoria_usa_available() {
        let t = "MemTotal: 100 kB\nMemFree: 5 kB\nMemAvailable: 60 kB\nSwapTotal: 10 kB\nSwapFree: 7 kB\n";
        assert_eq!(memoria(t), (102400, 40960, 3072));
    }
}
