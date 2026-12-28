//! Placa de vídeo: NVIDIA pela NVML, AMD e Intel pelo sysfs.
use nvml_wrapper::{
    Nvml,
    bitmasks::device::ThrottleReasons,
    enum_wrappers::device::{Clock, TemperatureSensor},
    enums::device::UsedGpuMemory,
};
use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Gpu {
    pub nome: String,
    pub temp: f64,
    /// `None` quando o driver não informa (Intel).
    pub uso: Option<f64>,
    /// Usada e total, em bytes.
    pub mem: Option<(u64, u64)>,
    pub detalhe: Detalhe,
}

/// Só é lido com o painel aberto. `None` quando a placa não informa.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Detalhe {
    /// MHz
    pub clock: Option<u32>,
    pub clock_max: Option<u32>,
    pub ventoinha: Option<u32>,
    pub estado: Option<String>,
    /// Watts
    pub consumo: Option<f64>,
    pub limite: Option<f64>,
    pub limitador: Option<Limitador>,
    pub processos: Vec<(String, u64)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Limitador {
    Nenhum,
    Potencia,
    Temperatura,
    Hardware,
}

enum Fonte {
    Nvidia(Box<Nvml>),
    Sysfs(PathBuf),
}

pub struct Leitor(Option<Fonte>);

impl Leitor {
    pub fn novo() -> Self {
        let mut l = Self(None);
        l.procurar();
        l
    }

    /// Repetido de tempos em tempos: o driver pode ser carregado depois.
    pub fn procurar(&mut self) {
        if self.0.is_some() {
            return;
        }
        self.0 = Nvml::builder()
            .lib_path("libnvidia-ml.so.1".as_ref())
            .init()
            .ok()
            .filter(|n| n.device_count().is_ok_and(|q| q > 0))
            .map(|n| Fonte::Nvidia(Box::new(n)))
            .or_else(|| placa(Path::new("/sys/class/drm")).map(Fonte::Sysfs));
    }

    pub fn ler(&mut self, detalhar: bool) -> Option<Gpu> {
        let g = match self.0.as_ref()? {
            Fonte::Nvidia(n) => nvidia(n, detalhar),
            Fonte::Sysfs(d) => sysfs(d, detalhar),
        };
        if g.is_none() {
            self.0 = None;
        }
        g
    }
}

fn limitador(r: ThrottleReasons) -> Limitador {
    use ThrottleReasons as R;
    if r.intersects(R::SW_THERMAL_SLOWDOWN | R::HW_THERMAL_SLOWDOWN) {
        Limitador::Temperatura
    } else if r.intersects(R::HW_SLOWDOWN | R::HW_POWER_BRAKE_SLOWDOWN) {
        Limitador::Hardware
    } else if r.intersects(R::SW_POWER_CAP) {
        Limitador::Potencia
    } else {
        Limitador::Nenhum
    }
}

fn processos(d: &nvml_wrapper::Device) -> Vec<(String, u64)> {
    let mut por_pid: HashMap<u32, u64> = HashMap::new();
    // Um processo que desenha e calcula aparece nas duas listas, com a mesma memória.
    for p in [
        d.running_graphics_processes(),
        d.running_compute_processes(),
    ]
    .into_iter()
    .flatten()
    .flatten()
    {
        if let UsedGpuMemory::Used(b) = p.used_gpu_memory {
            let x = por_pid.entry(p.pid).or_default();
            *x = b.max(*x);
        }
    }
    let mut soma: HashMap<String, u64> = HashMap::new();
    for (pid, b) in por_pid {
        let n = texto(format!("/proc/{pid}/comm").into()).unwrap_or_else(|| pid.to_string());
        *soma.entry(n).or_default() += b;
    }
    let mut v: Vec<_> = soma.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    v.truncate(4);
    v
}

fn nvidia(n: &Nvml, detalhar: bool) -> Option<Gpu> {
    let d = n.device_by_index(0).ok()?;
    Some(Gpu {
        nome: d.name().unwrap_or_default().replace("NVIDIA GeForce ", ""),
        temp: d.temperature(TemperatureSensor::Gpu).ok()? as f64,
        uso: d.utilization_rates().ok().map(|u| u.gpu as f64),
        mem: d.memory_info().ok().map(|m| (m.used, m.total)),
        detalhe: if detalhar {
            Detalhe {
                clock: d.clock_info(Clock::Graphics).ok(),
                clock_max: d.max_clock_info(Clock::Graphics).ok(),
                ventoinha: d.fan_speed(0).ok(),
                estado: d
                    .performance_state()
                    .ok()
                    .map(|p| p.as_c())
                    .filter(|p| *p <= 15)
                    .map(|p| format!("P{p}")),
                consumo: d.power_usage().ok().map(|w| w as f64 / 1000.0),
                limite: d.enforced_power_limit().ok().map(|w| w as f64 / 1000.0),
                limitador: d.current_throttle_reasons().ok().map(limitador),
                processos: processos(&d),
            }
        } else {
            Detalhe::default()
        },
    })
}

fn texto(p: PathBuf) -> Option<String> {
    fs::read_to_string(p).ok().map(|t| t.trim().to_string())
}

fn numero(p: PathBuf) -> Option<u64> {
    texto(p)?.parse().ok()
}

fn temperatura(d: &Path) -> Option<f64> {
    let hw = fs::read_dir(d.join("hwmon")).ok()?.flatten().next()?.path();
    // Na Intel recente, temp1 pode não existir: usa o primeiro sensor disponível.
    (1..=4)
        .find_map(|i| numero(hw.join(format!("temp{i}_input"))))
        .map(|t| t as f64 / 1000.0)
}

/// Placa AMD ou Intel com sensor de temperatura; prefere a de mais memória (a dedicada).
fn placa(drm: &Path) -> Option<PathBuf> {
    fs::read_dir(drm)
        .ok()?
        .flatten()
        // "card0", mas não os conectores, como "card0-DP-1".
        .filter(|e| {
            let n = e.file_name();
            n.to_str()
                .and_then(|n| n.strip_prefix("card"))
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        })
        .map(|e| e.path().join("device"))
        .filter(|d| {
            matches!(
                texto(d.join("vendor")).as_deref(),
                Some("0x1002" | "0x8086")
            )
        })
        .filter(|d| temperatura(d).is_some())
        .max_by_key(|d| numero(d.join("mem_info_vram_total")).unwrap_or(0))
}

fn sysfs(d: &Path, detalhar: bool) -> Option<Gpu> {
    let marca = match texto(d.join("vendor"))?.as_str() {
        "0x1002" => "AMD Radeon",
        _ => "Intel",
    };
    Some(Gpu {
        nome: texto(d.join("product_name"))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| marca.into()),
        temp: temperatura(d)?,
        uso: numero(d.join("gpu_busy_percent")).map(|u| u as f64),
        detalhe: if detalhar {
            detalhe_sysfs(d)
        } else {
            Detalhe::default()
        },
        mem: numero(d.join("mem_info_vram_used")).zip(numero(d.join("mem_info_vram_total"))),
    })
}

/// hwmon da amdgpu e da i915/xe: freq1 em Hz, potência em microwatts, pwm de 0 a 255.
fn detalhe_sysfs(d: &Path) -> Detalhe {
    let Some(hw) = fs::read_dir(d.join("hwmon"))
        .ok()
        .and_then(|mut r| r.next()?.ok())
    else {
        return Detalhe::default();
    };
    let n = |a: &str| numero(hw.path().join(a));
    let watts = |a: &str| n(a).map(|w| w as f64 / 1e6);
    Detalhe {
        clock: n("freq1_input").map(|h| (h / 1_000_000) as u32),
        ventoinha: n("pwm1").map(|p| (p * 100 / 255) as u32),
        consumo: watts("power1_average").or_else(|| watts("power1_input")),
        limite: watts("power1_cap"),
        ..Default::default()
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    fn arvore(nome: &str, placas: &[(&str, &[(&str, &str)])]) -> PathBuf {
        let r = std::env::temp_dir().join(format!("tacimon-{nome}-{}", std::process::id()));
        for (c, arquivos) in placas {
            for (a, v) in *arquivos {
                let p = r.join(c).join("device").join(a);
                fs::create_dir_all(p.parent().unwrap()).unwrap();
                fs::write(p, format!("{v}\n")).unwrap();
            }
        }
        r
    }
    #[test]
    fn amd_dedicada_vence_a_integrada() {
        let r = arvore(
            "amd",
            &[
                (
                    "card0",
                    &[
                        ("vendor", "0x1002"),
                        ("hwmon/hwmon3/temp1_input", "40000"),
                        ("mem_info_vram_total", "512"),
                    ],
                ),
                (
                    "card1",
                    &[
                        ("vendor", "0x1002"),
                        ("hwmon/hwmon4/temp1_input", "61000"),
                        ("gpu_busy_percent", "37"),
                        ("hwmon/hwmon4/freq1_input", "2400000000"),
                        ("hwmon/hwmon4/pwm1", "51"),
                        ("hwmon/hwmon4/power1_average", "120000000"),
                        ("mem_info_vram_used", "1000"),
                        ("mem_info_vram_total", "8000"),
                    ],
                ),
                ("card1-DP-1", &[("vendor", "0x1002")]),
            ],
        );
        let g = sysfs(&placa(&r).unwrap(), true).unwrap();
        fs::remove_dir_all(r).unwrap();
        assert_eq!(
            g,
            Gpu {
                nome: "AMD Radeon".into(),
                temp: 61.0,
                uso: Some(37.0),
                mem: Some((1000, 8000)),
                detalhe: Detalhe {
                    clock: Some(2400),
                    ventoinha: Some(20),
                    consumo: Some(120.0),
                    ..Default::default()
                }
            }
        );
    }
    #[test]
    fn intel_sem_uso_e_sem_sensor() {
        let r = arvore(
            "intel",
            &[(
                "card0",
                &[("vendor", "0x8086"), ("hwmon/hwmon1/temp2_input", "52000")],
            )],
        );
        let g = sysfs(&placa(&r).unwrap(), true).unwrap();
        fs::remove_dir_all(r).unwrap();
        assert_eq!((g.temp, g.uso, g.mem), (52.0, None, None));
        let r = arvore("nada", &[("card0", &[("vendor", "0x8086")])]);
        assert!(placa(&r).is_none());
        fs::remove_dir_all(r).unwrap();
    }
    #[test]
    fn motivo_do_limite() {
        use ThrottleReasons as R;
        assert_eq!(limitador(R::GPU_IDLE), Limitador::Nenhum);
        assert_eq!(limitador(R::SW_POWER_CAP), Limitador::Potencia);
        assert_eq!(
            limitador(R::SW_POWER_CAP | R::HW_THERMAL_SLOWDOWN | R::HW_SLOWDOWN),
            Limitador::Temperatura
        );
    }
}
