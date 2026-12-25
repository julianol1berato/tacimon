//! Configuração em ~/.config/vigia/config.toml. Criada com os padrões na primeira execução.
use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub monitor: String,
    pub posicao: Option<[i32; 2]>,
    pub lado: String,
    pub margem: i32,
    pub intervalo_segundos: u64,
    pub adiar_minutos: u64,
    pub disco: String,
    pub sempre_na_frente: bool,
    pub notificar: bool,
    pub cpu_laranja: f64,
    pub cpu_vermelho: f64,
    pub gpu_laranja: f64,
    pub gpu_vermelho: f64,
    pub limite_nvme: f64,
    pub limite_disco: f64,
    pub limite_memoria: f64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            monitor: String::new(),
            posicao: None,
            lado: "direita".into(),
            margem: 24,
            intervalo_segundos: 2,
            adiar_minutos: 60,
            disco: "/".into(),
            sempre_na_frente: false,
            notificar: true,
            cpu_laranja: 75.0,
            cpu_vermelho: 98.0,
            gpu_laranja: 75.0,
            gpu_vermelho: 90.0,
            limite_nvme: 70.0,
            limite_disco: 85.0,
            limite_memoria: 92.0,
        }
    }
}

impl Config {
    /// Conteúdo do arquivo, com os comentários. É regravado inteiro a cada mudança.
    fn texto(&self) -> String {
        let aspas = |t: &str| toml::Value::String(t.into()).to_string();
        let posicao = match self.posicao {
            Some([x, y]) => format!("posicao = [{x}, {y}]"),
            None => "# posicao = [100, 50]".into(),
        };
        format!(
            r#"# Vigia: reinicie o widget depois de alterar este arquivo à mão.

# Saída do xrandr (ex.: "DP-2"). Vazio = primeiro monitor que não é o principal.
monitor = {}
# Distância do canto superior esquerdo do monitor. Gravada ao arrastar o widget.
{posicao}
# Sem posição definida, encosta neste lado: "direita" ou "esquerda".
lado = {}
margem = {}
# Acima das outras janelas o tempo todo. false = só durante um aviso.
sempre_na_frente = {}

intervalo_segundos = {}
adiar_minutos = {}
disco = {}
# Notificações do sistema: avisos, OOM kill e temperatura crítica.
notificar = {}

# Processador e placa de vídeo, em °C: só muda a cor da temperatura, sem aviso.
cpu_laranja = {:?}
cpu_vermelho = {:?}
gpu_laranja = {:?}
gpu_vermelho = {:?}

# Limites de aviso: temperatura do SSD em °C, disco e memória em % de uso.
# A memória só muda de cor e notifica.
limite_nvme = {:?}
limite_disco = {:?}
limite_memoria = {:?}
"#,
            aspas(&self.monitor),
            aspas(&self.lado),
            self.margem,
            self.sempre_na_frente,
            self.intervalo_segundos,
            self.adiar_minutos,
            aspas(&self.disco),
            self.notificar,
            self.cpu_laranja,
            self.cpu_vermelho,
            self.gpu_laranja,
            self.gpu_vermelho,
            self.limite_nvme,
            self.limite_disco,
            self.limite_memoria,
        )
    }

    /// Grava ao lado e renomeia, para nunca deixar um arquivo pela metade.
    pub fn salvar(&self) -> Result<(), String> {
        let p = caminho().ok_or("HOME não definido")?;
        let novo = p.with_extension("toml.novo");
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
        }
        std::fs::write(&novo, self.texto())
            .and_then(|_| std::fs::rename(&novo, &p))
            .map_err(|e| format!("{}: {e}", p.display()))
    }
}

/// Pasta de configuração do usuário.
fn base() -> Option<PathBuf> {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
}

fn caminho() -> Option<PathBuf> {
    base().map(|b| b.join("vigia/config.toml"))
}

fn arquivo_inicio() -> Option<PathBuf> {
    base().map(|b| b.join("autostart/vigia.desktop"))
}

pub fn inicio_automatico() -> bool {
    arquivo_inicio().is_some_and(|p| p.exists())
}

pub fn definir_inicio(ligar: bool) -> Result<(), String> {
    if ligar == inicio_automatico() {
        return Ok(());
    }
    let p = arquivo_inicio().ok_or("HOME não definido")?;
    let r = if ligar {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        std::fs::create_dir_all(p.parent().expect("tem pasta")).and_then(|_| {
            std::fs::write(
                &p,
                format!(
                    "[Desktop Entry]\nType=Application\nName=Vigia\nIcon=dev.vigia.Vigia\nExec=\"{}\"\nTerminal=false\n",
                    exe.display()
                ),
            )
        })
    } else {
        std::fs::remove_file(&p)
    };
    r.map_err(|e| format!("{}: {e}", p.display()))
}

pub fn carregar() -> Config {
    let Some(p) = caminho() else {
        return Config::default();
    };
    match std::fs::read_to_string(&p) {
        Ok(t) => toml::from_str(&t).unwrap_or_else(|e| {
            eprintln!("vigia: {} inválido, usando os padrões: {e}", p.display());
            Config::default()
        }),
        Err(_) => {
            let c = Config::default();
            if let Err(e) = c.salvar() {
                eprintln!("vigia: não consegui criar a configuração: {e}");
            }
            c
        }
    }
}

#[cfg(test)]
mod testes {
    use super::*;
    #[test]
    fn grava_e_le_igual() {
        let mut c = Config::default();
        assert_eq!(toml::from_str::<Config>(&c.texto()).unwrap(), c);
        c.posicao = Some([-3, 40]);
        c.monitor = "a\"b".into();
        c.gpu_laranja = 71.0;
        c.sempre_na_frente = true;
        assert_eq!(toml::from_str::<Config>(&c.texto()).unwrap(), c);
    }
    #[test]
    fn campos_ausentes_usam_o_padrao() {
        let c: Config = toml::from_str("limite_nvme = 60.0").unwrap();
        assert_eq!(c.limite_nvme, 60.0);
        assert_eq!(c.limite_disco, 85.0);
        assert!(toml::from_str::<Config>("limite_nmve = 1.0").is_err());
    }
}
