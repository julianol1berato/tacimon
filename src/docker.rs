//! Conversa com o Docker pelo socket local.
use serde_json::Value;
use std::{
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
}

fn pedir(metodo: &str, caminho: &str, espera: Duration) -> Result<Value, String> {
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

fn resposta(r: &[u8]) -> Result<Value, String> {
    let fim = r
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or("resposta inválida do Docker")?;
    let ok = String::from_utf8_lossy(&r[..fim])
        .split_whitespace()
        .nth(1)
        .is_some_and(|c| c.starts_with('2'));
    let v: Value = serde_json::from_slice(&r[fim + 4..]).map_err(|e| e.to_string())?;
    if ok {
        Ok(v)
    } else {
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
    Uso {
        dados: n(&v["LayersSize"])
            + lista("Volumes")
                .iter()
                .map(|x| n(&x["UsageData"]["Size"]))
                .sum::<u64>()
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
                soltas: 70
            }
        );
    }
    #[test]
    fn erro_traz_a_mensagem() {
        let r = b"HTTP/1.0 500 X\r\nA: b\r\n\r\n{\"message\":\"falhou\"}";
        assert_eq!(resposta(r), Err("falhou".into()));
    }
}
