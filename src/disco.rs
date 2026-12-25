//! I/O do disco monitorado e saúde dos SSDs (SMART pelo UDisks2, sem root).
use crate::formato::psi;
use gtk::{
    gio,
    glib::{self, prelude::*},
};
use std::{collections::HashMap, fs, os::unix::fs::MetadataExt, time::Instant};

#[derive(Debug, Clone, Default)]
pub struct Io {
    /// Bytes por segundo.
    pub leitura: f64,
    pub escrita: f64,
    /// Tempo médio por operação, em ms.
    pub latencia: Option<f64>,
    pub psi: Option<f64>,
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Conta {
    ops: u64,
    lidos: u64,
    escritos: u64,
    ms: u64,
}

pub struct Leitor {
    dispositivo: Option<(u64, u64)>,
    antes: Option<(Instant, Conta)>,
}

impl Leitor {
    pub fn novo(caminho: &str) -> Self {
        Self {
            dispositivo: fs::metadata(caminho)
                .ok()
                .map(|m| (libc::major(m.dev()) as u64, libc::minor(m.dev()) as u64)),
            antes: None,
        }
    }

    pub fn ler(&mut self) -> Io {
        let t = fs::read_to_string("/proc/diskstats").unwrap_or_default();
        let (agora, c) = (Instant::now(), contar(&t, self.dispositivo));
        let mut io = Io {
            psi: psi(&fs::read_to_string("/proc/pressure/io").unwrap_or_default()),
            ..Default::default()
        };
        if let Some((quando, a)) = self.antes.replace((agora, c)) {
            let s = agora.duration_since(quando).as_secs_f64().max(0.001);
            io.leitura = c.lidos.saturating_sub(a.lidos) as f64 / s;
            io.escrita = c.escritos.saturating_sub(a.escritos) as f64 / s;
            let ops = c.ops.saturating_sub(a.ops);
            io.latencia = (ops > 0).then(|| c.ms.saturating_sub(a.ms) as f64 / ops as f64);
        }
        io
    }
}

/// Btrfs e ZFS usam um número de dispositivo que não está na lista: soma os discos físicos.
fn contar(t: &str, dispositivo: Option<(u64, u64)>) -> Conta {
    let linhas: Vec<(bool, bool, Conta)> = t
        .lines()
        .filter_map(|l| {
            let c: Vec<&str> = l.split_whitespace().collect();
            let n = |i: usize| c.get(i)?.parse::<u64>().ok();
            let nome = *c.get(2)?;
            let fisico = (nome.starts_with("nvme") && !nome.contains('p'))
                || (nome.starts_with("sd") && !nome.ends_with(|x: char| x.is_ascii_digit()));
            Some((
                Some((n(0)?, n(1)?)) == dispositivo,
                fisico,
                Conta {
                    ops: n(3)? + n(7)?,
                    lidos: n(5)? * 512,
                    escritos: n(9)? * 512,
                    ms: n(6)? + n(10)?,
                },
            ))
        })
        .collect();
    if let Some((_, _, c)) = linhas.iter().find(|l| l.0) {
        return *c;
    }
    linhas
        .iter()
        .filter(|l| l.1)
        .fold(Conta::default(), |s, (_, _, c)| Conta {
            ops: s.ops + c.ops,
            lidos: s.lidos + c.lidos,
            escritos: s.escritos + c.escritos,
            ms: s.ms + c.ms,
        })
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Ssd {
    pub modelo: String,
    pub serie: String,
    pub temp: Option<f64>,
    /// % da vida útil consumida.
    pub desgaste: Option<f64>,
    pub escrito: Option<u64>,
    pub erros: Option<u64>,
    pub horas: Option<u64>,
    /// O próprio disco avisa que está falhando.
    pub falhando: bool,
}

type Props = HashMap<String, glib::Variant>;
const UDISKS: &str = "org.freedesktop.UDisks2";

/// Lista vazia sem o serviço UDisks2.
pub fn ssds() -> Vec<Ssd> {
    let Ok(bus) = gio::bus_get_sync(gio::BusType::System, gio::Cancellable::NONE) else {
        return vec![];
    };
    let chamar = |caminho: &str, i: &str, m: &str, args: Option<&glib::Variant>| {
        bus.call_sync(
            Some(UDISKS),
            caminho,
            i,
            m,
            args,
            None,
            gio::DBusCallFlags::NONE,
            20_000,
            gio::Cancellable::NONE,
        )
        .ok()
    };
    let raiz = "/org/freedesktop/UDisks2";
    let Some(r) = chamar(
        raiz,
        "org.freedesktop.DBus.ObjectManager",
        "GetManagedObjects",
        None,
    ) else {
        return vec![];
    };
    let objetos = r.child_value(0);
    let vazio = (Props::new(),).to_variant();
    let mut v = vec![];
    for o in objetos.iter() {
        let caminho = o.child_value(0).str().unwrap_or_default().to_string();
        let Some(i) = o.child_value(1).get::<HashMap<String, Props>>() else {
            continue;
        };
        let Some(d) = i.get("org.freedesktop.UDisks2.Drive") else {
            continue;
        };
        let nvme = "org.freedesktop.UDisks2.NVMe.Controller";
        let ata = "org.freedesktop.UDisks2.Drive.Ata";
        let texto = |k: &str| d.get(k).and_then(|x| x.get::<String>()).unwrap_or_default();
        let mut s = Ssd {
            modelo: texto("Model").trim().to_string(),
            serie: texto("Serial").trim().to_string(),
            ..Default::default()
        };
        if let Some(p) = i.get(nvme) {
            s.temp = p.get("SmartTemperature").and_then(kelvin);
            s.horas = p.get("SmartPowerOnHours").and_then(numero);
            s.falhando = p
                .get("SmartCriticalWarning")
                .and_then(|x| x.get::<Vec<String>>())
                .is_some_and(|x| !x.is_empty());
            if let Some(a) = chamar(&caminho, nvme, "SmartGetAttributes", Some(&vazio))
                .and_then(|r| r.child_value(0).get::<Props>())
            {
                s.desgaste = a.get("percent_used").and_then(numero).map(|x| x as f64);
                s.escrito = a.get("total_data_written").and_then(numero);
                s.erros = a.get("media_errors").and_then(numero);
            }
        } else if let Some(p) = i.get(ata) {
            // RotationRate 0 é SSD; discos de prato não têm desgaste.
            if d.get("RotationRate").and_then(|x| x.get::<i32>()) != Some(0) {
                continue;
            }
            s.temp = p.get("SmartTemperature").and_then(kelvin);
            s.horas = p
                .get("SmartPowerOnSeconds")
                .and_then(numero)
                .map(|x| x / 3600);
            s.falhando = p.get("SmartFailing").and_then(|x| x.get::<bool>()) == Some(true);
            if let Some(r) = chamar(&caminho, ata, "SmartGetAttributes", Some(&vazio)) {
                let a: Vec<(u8, i32, u64)> = r
                    .child_value(0)
                    .iter()
                    .filter_map(|x| {
                        Some((
                            x.child_value(0).get::<u8>()?,
                            x.child_value(3).get::<i32>()?,
                            numero(&x.child_value(6))?,
                        ))
                    })
                    .collect();
                (s.desgaste, s.escrito, s.erros) = ata_resumo(&a);
            }
        } else {
            continue;
        }
        v.push(s);
    }
    v.sort_by(|a, b| a.modelo.cmp(&b.modelo));
    v
}

fn numero(v: &glib::Variant) -> Option<u64> {
    match v.type_().as_str() {
        "y" => v.get::<u8>().map(u64::from),
        "q" => v.get::<u16>().map(u64::from),
        "u" => v.get::<u32>().map(u64::from),
        "t" => v.get::<u64>(),
        "x" => v.get::<i64>().and_then(|x| x.try_into().ok()),
        _ => None,
    }
}

/// Zero significa "ainda não lido".
fn kelvin(v: &glib::Variant) -> Option<f64> {
    let k = v.get::<f64>().or_else(|| numero(v).map(|x| x as f64))?;
    (k > 0.0).then_some(k - 273.15)
}

/// Desgaste, bytes escritos e erros a partir de (id, valor normalizado, valor interpretado).
fn ata_resumo(a: &[(u8, i32, u64)]) -> (Option<f64>, Option<u64>, Option<u64>) {
    let de = |ids: &[u8]| {
        ids.iter()
            .find_map(|i| a.iter().find(|x| x.0 == *i).copied())
    };
    let desgaste = de(&[177, 231, 233, 202, 173])
        .filter(|x| (0..=100).contains(&x.1))
        .map(|x| (100 - x.1) as f64);
    // A libatasmart supõe unidades de 32 MiB e devolve MB; a Samsung e outras contam setores de
    // 512 bytes. Acima de 2 PB, a suposição dela só pode estar errada.
    let escrito = de(&[241]).map(|(_, _, mb)| {
        if mb > 2_000_000_000 {
            (mb as f64 * 1e6 / 65536.0) as u64
        } else {
            mb * 1_000_000
        }
    });
    (desgaste, escrito, de(&[187]).map(|x| x.2))
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn setores_da_samsung() {
        let (d, e, r) = ata_resumo(&[(177, 98, 36), (241, 99, 441_039_292_307), (187, 100, 0)]);
        assert_eq!((d, r), (Some(2.0), Some(0)));
        assert_eq!(e.unwrap() / 1_000_000_000, 6729);
        assert_eq!(
            ata_resumo(&[(241, 99, 5_000_000)]).1,
            Some(5_000_000_000_000)
        );
        assert_eq!(ata_resumo(&[]), (None, None, None));
    }
    #[test]
    fn io_do_dispositivo_ou_dos_discos() {
        let t = "259 0 nvme0n1 1 0 2 3 4 0 5 6 0 0 0\n259 1 nvme0n1p1 9 9 9 9 9 9 9 9 0 0 0\n252 0 dm-0 10 0 20 30 40 0 50 60 0 0 0\n8 0 sda 1 0 1 1 1 0 1 1 0 0 0\n";
        let c = |ops, l: u64, e: u64, ms| Conta {
            ops,
            lidos: l * 512,
            escritos: e * 512,
            ms,
        };
        assert_eq!(contar(t, Some((252, 0))), c(50, 20, 50, 90));
        assert_eq!(contar(t, Some((0, 44))), c(7, 3, 6, 11));
    }
}
