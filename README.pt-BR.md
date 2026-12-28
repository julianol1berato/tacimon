<p align="center"><img src="dados/capturas/banner.pt-BR.png" alt="Tacimon: temperatura, memória, disco e Docker, sempre à vista na sua área de trabalho"></p>

<p align="center">
  <a href="https://github.com/julianol1berato/tacimon/actions/workflows/ci.yml"><img src="https://github.com/julianol1berato/tacimon/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <br>
  <a href="README.md">English</a> ·
  <a href="https://github.com/julianol1berato/tacimon/releases/latest">Baixar</a> ·
  <a href="CHANGELOG.md">Mudanças</a> ·
  <a href="CONTRIBUTING.md">Contribuir</a>
</p>

Build de Docker enche o disco e esquenta a máquina enquanto você olha para outra janela. O Tacimon é um widget
pequeno que mostra o que está acontecendo e avisa antes de o disco encher.

- **Sabe quando o disco vai encher.** Mede o ritmo atual e mostra "cheio em ~4 h", ao lado de quanto é cache de build.
- **Explica o número.** Clique na linha para ver o que há por trás: núcleos, processos, contêineres, VRAM, PSI, desgaste do SSD.
- **Fica quieto.** Laranja e vermelho só aparecem quando algo passa do limite que você definiu.
- **Nunca limpa sozinho.** A limpeza do Docker pergunta antes e não toca em contêineres, volumes nem imagens com nome.
- **Leve e local.** Parado, usou de 0,2% a 1% de um núcleo e cerca de 100 MB na máquina de teste. Sem telemetria e sem root.

## De perto

<table>
  <tr>
    <td width="33%" valign="top"><img src="dados/capturas/widget.png" alt="Widget com aviso de disco"><br><b>Aviso de disco</b><br>Quanto resta, o que ocupa o espaço e um botão para revisar a limpeza.</td>
    <td width="33%" valign="top"><img src="dados/capturas/nucleos.png" alt="Painel do processador com mapa de calor de 40 threads"><br><b>Processador</b><br>Barras até 16 threads, mapa de calor acima disso. Clock, PSI, throttling, load e processos.</td>
    <td width="33%" valign="top"><img src="dados/capturas/memoria.png" alt="Painel de memória"><br><b>Memória</b><br>Em uso, cache recuperável, livre, PSI, swap, OOM kills e processos.</td>
  </tr>
  <tr>
    <td valign="top"><img src="dados/capturas/gpu.png" alt="Painel da placa de vídeo"><br><b>Placa de vídeo</b><br>VRAM, clock, ventoinha, potência e o que está limitando o clock.</td>
    <td valign="top"><img src="dados/capturas/disco.png" alt="Painel de disco"><br><b>Disco</b><br>Previsão, divisão entre sistema e Docker, I/O e o desgaste de cada SSD.</td>
    <td valign="top"><img src="dados/capturas/docker.png" alt="Painel do Docker"><br><b>Docker</b><br>Contêineres e seus limites, quem sofreu OOM kill e as maiores imagens.</td>
  </tr>
</table>

<img src="dados/capturas/historico.png" alt="Janela de histórico com 24 horas de processador, placa de vídeo, memória e disco">

**Histórico**, de 1 hora a 7 dias, com os OOM kills marcados na linha do tempo.

*As imagens misturam leituras reais com dados simulados (`tacimon --simular`).*

## Instalar

Para Debian 13 e Ubuntu 26.04, PC de 64 bits (amd64), em sessão **X11**. Baixe o `.deb` da
[última versão](https://github.com/julianol1berato/tacimon/releases/latest) e rode:

```bash
sudo apt install ./tacimon_*_amd64.deb
```

Abra "Tacimon" no menu de aplicativos. Para remover: `sudo apt remove tacimon`.

Sessões Wayland ainda não são suportadas.

## Usar

| Para | Faça |
|---|---|
| Mover | Arraste pelo topo. A posição fica gravada. |
| Ver detalhes | Clique na linha, ou use Tab e Enter. |
| Trazer à frente ou ocultar | Clique no ícone ao lado do relógio. |
| Manter acima das outras janelas | Menu do ícone, "Sempre na frente". |
| Mudar limites, notificações e início com a sessão | Ícone de ajustes, no topo do widget. |
| Ver um aviso sem risco | `tacimon --simular disco` |

Outras simulações: `cpu`, `cpu-critica`, `gpu`, `gpu-critica`, `memoria`, `nucleos-40`, `nucleos-128`.

- O uso por processo e contêiner é em núcleos: 5,1 é o mesmo que 510%.
- A previsão usa o ritmo dos últimos 15 minutos e só aparece a partir de 1 GB/h.
- A limpeza remove o cache de build sem uso e, se você marcar, as imagens sem nome.
- As preferências ficam em `~/.config/tacimon/config.toml` (reinicie o widget se editar à mão) e o histórico em
  `~/.local/state/tacimon/historico.tsv`.

## Hardware

| | Fonte | Testado em |
|---|---|---|
| NVIDIA | NVML | RTX 4060 |
| GPUs AMD e Intel | sysfs | Só arquivos simulados |
| Desgaste de SSD | UDisks2, sem root | 2 NVMe e 1 SATA |
| Contêineres | Socket do Docker | Docker Engine, local |

A Intel não informa o uso da GPU. Se você tem GPU AMD ou Intel, contar
[o que funciona e o que não funciona](https://github.com/julianol1berato/tacimon/issues/new/choose) já é uma ótima primeira contribuição.

## Contribuir

Tudo compila dentro de um contêiner, então basta ter o Docker:

```bash
docker build -t tacimon-build - < Dockerfile.build   # uma vez
./c.sh test
./empacotar.sh                                     # gera pacote/*.deb
```

Os PRs são pequenos, saem da `main` e sempre dizem se usaram IA e por quê. Leia antes o
[CONTRIBUTING.md](CONTRIBUTING.md). Se você usa um agente de código, ele deve seguir o [AGENTS.md](AGENTS.md).

O próprio Tacimon é escrito com o [Claude Code](https://claude.com/claude-code), com direção e revisão de uma pessoa.

## Licença

[MIT](LICENSE)
