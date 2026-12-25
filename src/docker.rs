//! Conversa com o Docker pelo socket local.
use serde_json::Value;
use std::{
    collections::HashMap,
    io::{Read, Write},
    os::unix::net::UnixStream,
    time::Duration,
};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Uso {
    /// Camadas de imagens, volumes e a camada gravável dos contêineres.
    pub dados: u64,
    pub cache: u64,
    /// Parte do cache que nenhum build em andamento usa.
    pub cache_livre: u64,
    /// Imagens sem nome e sem contêiner.
    pub soltas: u64,
    pub imagens: u64,
    pub volumes: u64,
    /// As três maiores imagens com nome.
    pub maiores: Vec<(String, u64)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Conteiner {
    pub nome: String,
    /// % de um núcleo. `None` até a segunda leitura.
    pub cpu: Option<f64>,
    pub mem: u64,
    pub limite: Option<u64>,
}

/// Leituras anteriores de cada contêiner: (tempo de CPU dele, tempo de CPU do sistema).
#[derive(Default)]
pub struct Leitor(HashMap<String, (u64, u64)>);

impl Leitor {
    /// Sem `detalhar`, só os nomes.
    pub fn ler(&mut self, detalhar: bool) -> Result<Vec<Conteiner>, String> {
        let espera = Duration::from_secs(10);
        let lista = pedir("GET", "/containers/json", espera)?;
        let (antes, mut v) = (std::mem::take(&mut self.0), vec![]);
        for c in lista.as_array().into_iter().flatten() {
            let id = c["Id"].as_str().unwrap_or_default();
            let mut x = Conteiner {
                nome: nome(c["Names"][0].as_str().unwrap_or(id)),
                ..Default::default()
            };
            if detalhar {
                // O contêiner pode terminar entre a lista e esta leitura.
                let caminho = format!("/containers/{id}/stats?stream=false&one-shot=true");
                let Ok(s) = pedir("GET", &caminho, espera) else {
                    continue;
                };
                let tempos = medir(&s, &mut x, antes.get(id).copied());
                self.0.insert(id.into(), tempos);
            }
            v.push(x);
        }
        v.sort_by(|a, b| {
            b.cpu
                .unwrap_or(0.0)
                .total_cmp(&a.cpu.unwrap_or(0.0))
                .then_with(|| b.mem.cmp(&a.mem))
        });
        Ok(v)
    }
}

fn nome(n: &str) -> String {
    n.trim_start_matches('/').to_string()
}

fn medir(s: &Value, x: &mut Conteiner, antes: Option<(u64, u64)>) -> (u64, u64) {
    let (c, m) = (&s["cpu_stats"], &s["memory_stats"]);
    let n = |v: &Value| v.as_u64().unwrap_or(0);
    let agora = (n(&c["cpu_usage"]["total_usage"]), n(&c["system_cpu_usage"]));
    x.cpu = antes.filter(|a| agora.1 > a.1).map(|a| {
        agora.0.saturating_sub(a.0) as f64 / (agora.1 - a.1) as f64
            * n(&c["online_cpus"]).max(1) as f64
            * 100.0
    });
    // Mesma conta do `docker stats`.
    x.mem = n(&m["usage"]).saturating_sub(n(&m["stats"]["inactive_file"]));
    x.limite = m["limit"].as_u64().filter(|l| *l > 0);
    agora
}

/// Contêineres com OOM kill desde `t`: (nome, limite de memória, se ele ainda existir).
pub fn oom(desde: u64, ate: u64) -> Vec<(String, Option<u64>)> {
    let espera = Duration::from_secs(10);
    // filters={"event":["oom"]}
    let c =
        format!("/events?since={desde}&until={ate}&filters=%7B%22event%22%3A%5B%22oom%22%5D%7D");
    let Ok(corpo) = pedir_bruto("GET", &c, espera) else {
        return vec![];
    };
    vitimas(&corpo)
        .into_iter()
        .map(|(id, n)| {
            let l = pedir("GET", &format!("/containers/{id}/json"), espera)
                .ok()
                .and_then(|v| v["HostConfig"]["Memory"].as_u64())
                .filter(|l| *l > 0);
            (n, l)
        })
        .collect()
}

/// Um evento por linha; o mesmo contêiner pode repetir.
fn vitimas(corpo: &[u8]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = vec![];
    for e in serde_json::Deserializer::from_slice(corpo)
        .into_iter::<Value>()
        .flatten()
    {
        let a = &e["Actor"];
        let id = a["ID"].as_str().unwrap_or_default().to_string();
        let n = nome(a["Attributes"]["name"].as_str().unwrap_or(&id));
        if !v.iter().any(|x| x.0 == id) {
            v.push((id, n));
        }
    }
    v
}

fn pedir(metodo: &str, caminho: &str, espera: Duration) -> Result<Value, String> {
    let c = pedir_bruto(metodo, caminho, espera)?;
    serde_json::from_slice(&c).map_err(|e| e.to_string())
}

fn pedir_bruto(metodo: &str, caminho: &str, espera: Duration) -> Result<Vec<u8>, String> {
    let mut s = UnixStream::connect("/var/run/docker.sock").map_err(|e| e.to_string())?;
    s.set_read_timeout(Some(espera))
        .map_err(|e| e.to_string())?;
    // HTTP/1.0: a resposta termina quando a conexão fecha, sem "chunked".
    write!(
        s,
        "{metodo} /v1.47{caminho} HTTP/1.0\r\nHost: docker\r\nContent-Length: 0\r\n\r\n"
    )
    .map_err(|e| e.to_string())?;
    let mut r = Vec::new();
    s.read_to_end(&mut r).map_err(|e| e.to_string())?;
    resposta(&r)
}

fn resposta(r: &[u8]) -> Result<Vec<u8>, String> {
    let fim = r
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("resposta inválida do Docker")?;
    let ok = String::from_utf8_lossy(&r[..fim])
        .split_whitespace()
        .nth(1)
        .is_some_and(|c| c.starts_with('2'));
    let corpo = &r[fim + 4..];
    if ok {
        Ok(corpo.to_vec())
    } else {
        let v: Value = serde_json::from_slice(corpo).unwrap_or_default();
        Err(v["message"]
            .as_str()
            .unwrap_or("erro do Docker")
            .to_string())
    }
}

pub fn uso() -> Result<Uso, String> {
    pedir("GET", "/system/df", Duration::from_secs(180)).map(|v| somar(&v))
}

fn somar(v: &Value) -> Uso {
    let lista = |k: &str| v[k].as_array().cloned().unwrap_or_default();
    // O Docker usa -1 para "não calculado".
    let n = |x: &Value| x.as_i64().unwrap_or(0).max(0) as u64;
    let cache = lista("BuildCache");
    let proprio = |c: &&Value| c["Shared"] != true;
    let volumes = lista("Volumes")
        .iter()
        .map(|x| n(&x["UsageData"]["Size"]))
        .sum::<u64>();
    let mut maiores: Vec<(String, u64)> = lista("Images")
        .iter()
        .filter_map(|i| {
            let nome = i["RepoTags"][0]
                .as_str()
                .filter(|t| *t != "<none>:<none>")?;
            Some((nome.to_string(), n(&i["Size"])))
        })
        .collect();
    maiores.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    maiores.truncate(3);
    Uso {
        imagens: n(&v["LayersSize"]),
        volumes,
        maiores,
        dados: n(&v["LayersSize"])
            + volumes
            + lista("Containers")
                .iter()
                .map(|x| n(&x["SizeRw"]))
                .sum::<u64>(),
        cache: cache.iter().filter(proprio).map(|c| n(&c["Size"])).sum(),
        cache_livre: cache
            .iter()
            .filter(proprio)
            .filter(|c| c["InUse"] != true)
            .map(|c| n(&c["Size"]))
            .sum(),
        soltas: lista("Images")
            .iter()
            .filter(|i| i["Containers"].as_i64().unwrap_or(0) <= 0)
            .filter(|i| {
                i["RepoTags"]
                    .as_array()
                    .is_none_or(|t| t.iter().all(|x| x == "<none>:<none>"))
            })
            .map(|i| n(&i["Size"]).saturating_sub(n(&i["SharedSize"])))
            .sum(),
    }
}

/// Apaga só o que foi pedido. Contêineres, volumes e imagens com nome nunca entram.
pub fn limpar(cache: bool, soltas: bool) -> Result<u64, String> {
    let espera = Duration::from_secs(3600);
    let mut livres = 0;
    if cache {
        livres += pedir("POST", "/build/prune?all=true", espera)?["SpaceReclaimed"]
            .as_u64()
            .unwrap_or(0);
    }
    if soltas {
        // filters={"dangling":["true"]}
        let c = "/images/prune?filters=%7B%22dangling%22%3A%5B%22true%22%5D%7D";
        livres += pedir("POST", c, espera)?["SpaceReclaimed"]
            .as_u64()
            .unwrap_or(0);
    }
    Ok(livres)
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn soma_por_categoria() {
        let v = serde_json::json!({
            "LayersSize": 1000,
            "Images": [
                {"RepoTags": ["a:1"], "Size": 500, "SharedSize": 0, "Containers": 0},
                {"RepoTags": [], "Size": 90, "SharedSize": 20, "Containers": 0},
                {"RepoTags": null, "Size": 40, "SharedSize": -1, "Containers": 1}],
            "Volumes": [{"UsageData": {"Size": 30}}, {"UsageData": {"Size": -1}}],
            "Containers": [{"SizeRw": 5}, {}],
            "BuildCache": [
                {"Size": 200, "InUse": false, "Shared": false},
                {"Size": 50, "InUse": true, "Shared": false},
                {"Size": 70, "InUse": false, "Shared": true}]});
        assert_eq!(
            somar(&v),
            Uso {
                dados: 1035,
                cache: 250,
                cache_livre: 200,
                soltas: 70,
                imagens: 1000,
                volumes: 30,
                maiores: vec![("a:1".into(), 500)],
            }
        );
    }
    #[test]
    fn cpu_e_memoria_do_conteiner() {
        let s = serde_json::json!({
            "cpu_stats": {"cpu_usage": {"total_usage": 300}, "system_cpu_usage": 2000, "online_cpus": 8},
            "memory_stats": {"usage": 100, "limit": 500, "stats": {"inactive_file": 40}}});
        let mut c = Conteiner::default();
        assert_eq!(medir(&s, &mut c, None), (300, 2000));
        assert_eq!((c.cpu, c.mem, c.limite), (None, 60, Some(500)));
        medir(&s, &mut c, Some((100, 1200)));
        assert_eq!(c.cpu, Some(200.0));
    }
    #[test]
    fn vitimas_sem_repetir() {
        let e = r#"{"Actor":{"ID":"a1","Attributes":{"name":"worker"}}}"#;
        let v = vitimas(format!("{e}\n{e}\n").as_bytes());
        assert_eq!(v, [("a1".to_string(), "worker".to_string())]);
        assert!(vitimas(b"").is_empty());
    }
    #[test]
    fn erro_traz_a_mensagem() {
        let r = b"HTTP/1.0 500 X\r\nA: b\r\n\r\n{\"message\":\"falhou\"}";
        assert_eq!(resposta(r), Err("falhou".into()));
    }
}
