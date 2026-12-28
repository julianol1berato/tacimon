# AGENTS.md

Regras para agentes de código (Claude Code, Codex, Cursor, Copilot e outros) que trabalham neste repositório.
As regras para pessoas estão no [CONTRIBUTING.md](CONTRIBUTING.md) e valem também para você.

## O projeto

Widget de desktop para Linux/X11, em Rust e GTK4, que mostra temperaturas, memória, disco e Docker. O público é
técnico. Código, comentários, commits e interface são em português do Brasil.

## Fluxo de trabalho

1. **Parta da `main` atual**, numa branch `feat/`, `fix/`, `docs/` ou `refactor/`. Nunca envie direto para a `main`.
2. **Um assunto por PR, até 400 linhas alteradas** (fora `Cargo.lock`, Markdown e imagens). Se passar, pare e proponha à
   pessoa como dividir. Não contorne o limite compactando código.
3. **Faça só o que foi pedido.** Outro problema que encontrar vira uma nota no PR ou uma issue.
4. **Declare o uso de IA** no PR, com o modelo `.github/pull_request_template.md`: marque "Usei IA" e preencha
   ferramenta e modelo, onde, por que e o que foi conferido. O motivo é da pessoa: se não souber, pergunte.
5. **Relate o que aconteceu de fato.** Não marque item que não executou. Diga o que não foi testado.
6. **Mudança visual:** mostre um esboço à pessoa antes de escrever o código.

Só com pedido explícito da pessoa: abrir ou aceitar PR, mudar a versão, criar tag, adicionar dependência e apagar
arquivos que você não criou. A etiqueta `tamanho-ok` é decisão do mantenedor.

## Comandos

Tudo roda em contêiner; não instale o Rust nem bibliotecas no sistema.

```bash
docker build -t tacimon-build - < Dockerfile.build   # uma vez
./c.sh fmt --check
./c.sh clippy --all-targets -- -D warnings
./c.sh test
./c.sh build --release                                # target/release/tacimon
./empacotar.sh                                        # pacote/*.deb
target/release/tacimon --simular disco                # cena com dados falsos
```

Regras de PR, antes de enviar:
`CORPO="$(cat descricao.md)" .github/verificar-pr.sh origin/main`

## Mapa do código

| Onde | O quê |
|---|---|
| `src/main.rs` | Argumentos, início do GTK e das threads |
| `src/servicos.rs` | Threads que leem sensores e Docker, e as simulações |
| `src/sensores.rs`, `cpu.rs`, `memoria.rs`, `disco.rs`, `gpu.rs`, `docker.rs` | Leituras (`memoria.rs` também tem o painel) |
| `src/historia.rs`, `janela_historico.rs` | Histórico, previsão e a janela |
| `src/alerta.rs`, `src/app/alertas.rs` | Regras dos avisos e como aparecem |
| `src/app/` | Janela, estado e limpeza do Docker |
| `src/paineis.rs`, `componentes.rs`, `estilo.css` | Painéis, gráficos e visual |
| `src/config.rs`, `ajustes.rs` | Arquivo de configuração e a janela de ajustes |
| `src/bandeja.rs`, `x11.rs` | Ícone da bandeja e janela no X11 |

## Regras que não se quebram

- **A limpeza do Docker nunca é automática.** Sempre há confirmação, e contêineres, volumes e imagens com nome não são
  tocados. Não teste a limpeza no Docker real da pessoa.
- **Sem root e sem telemetria.** O app só fala com o sistema local.
- **Leituras fora da thread da interface.** O Docker e os sensores podem demorar ou não existir.
- **Dado ausente aparece como "–" ou some.** Nunca invente valor nem mostre zero no lugar.
- **Configuração antiga continua válida.** Campo novo tem padrão em `Config::default()`, comentário em `texto()` e
  teste. Grave ao lado e renomeie, nunca por cima.
- **O consumo parado continua baixo.** Leitura cara só com o painel aberto (veja `Aberto` em `sensores.rs`).
- **Testes não dependem da máquina:** não leem o `$HOME` real, o Docker nem a placa de vídeo.

## Visual

- Minimalista e para especialista: sem explicar o óbvio e sem legenda sob título.
- Laranja e vermelho só para alerta. Azul só em gráficos; números em branco.
- Processador, placa de vídeo e memória só mudam de cor. Cartão de aviso é para disco e SSD.
- Termo técnico ganha sublinhado pontilhado e uma dica curta, de uma linha.

## Código

- Siga o estilo do arquivo. Prefira a solução mais simples que resolve.
- Comentário explica o porquê, não o quê.
- Sem código morto, função pela metade ou abstração para o futuro.
- Mudança visível entra no `CHANGELOG.md`, em "Não lançado". Não edite versões já lançadas.
- Commits curtos, em português. Coloque a IA como coautora com `Co-Authored-By`.
