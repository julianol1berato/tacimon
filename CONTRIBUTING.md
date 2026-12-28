# Como contribuir

*English speakers: issues and pull requests in English are welcome. The rules below apply to everyone.*

Contribuições são bem-vindas. Estas regras existem para a revisão gastar tempo com a sua ideia, e não com
idas e vindas.

## Em resumo

1. Crie a branch a partir da `main` atual e abra o PR para a `main`. Ninguém envia direto para ela.
2. Um assunto por PR, com até **400 linhas** alteradas.
3. Declare sempre se usou IA e, se usou, por quê.
4. Os testes passam e a mudança visível está no `CHANGELOG.md`.
5. Você responde pelo código que envia, escrito por você ou por uma IA.

## Antes de escrever código

- **Bug pequeno ou texto:** abra o PR direto.
- **Função nova, mudança visual, dependência nova ou padrão alterado:** abra uma issue antes. Combinar a ideia
  evita que um PR bem feito seja recusado. Em mudança visual, um esboço basta.
- Veja nas issues, nos PRs e na `main` se alguém já fez o mesmo.

## Branch e tamanho

```bash
git switch main && git pull
git switch -c feat/ventoinhas
```

Use `feat/`, `fix/`, `docs/` ou `refactor/` no nome da branch.

O limite de 400 linhas soma as adicionadas e as removidas. Não contam `Cargo.lock`, Markdown e imagens. Se a função
for maior, divida em etapas que funcionem sozinhas, uma por PR. Refatoração vai em PR separado da função. Quando não
der para dividir, explique no PR: o mantenedor pode liberar com a etiqueta `tamanho-ok`.

## Uso de IA

IA é bem-vinda aqui, e o próprio Tacimon é escrito com ela. A declaração é obrigatória **também quando você não usou**.
Se usou, o PR informa:

| Campo | Exemplo |
|---|---|
| Ferramenta e modelo | Claude Code, Opus |
| Onde usei | Leitura do sysfs em `src/gpu.rs` e os testes |
| Por que usei | Não conhecia os arquivos do driver `amdgpu` |
| O que conferi | Li o diff inteiro e comparei com o `radeontop` numa RX 7600 |

A declaração não pesa contra o PR: ela diz ao revisor onde olhar com mais atenção. Completar uma linha no editor
não conta como uso; gerar funções, testes ou textos, sim.

Um PR é fechado se quem enviou não souber explicar o que o código faz, ou se a declaração for falsa.

## Antes de abrir o PR

```bash
docker build -t tacimon-build - < Dockerfile.build   # uma vez
./c.sh fmt --check
./c.sh clippy --all-targets -- -D warnings
./c.sh test
```

- **Bug corrigido** traz um teste que falha na `main` e passa na sua branch.
- **Mudança visível** traz uma entrada no `CHANGELOG.md`, em "Não lançado": `Adicionado`, `Alterado`, `Corrigido` ou
  `Removido`. Não edite versões já lançadas.
- **Mudança visual** traz imagens de antes e depois. `tacimon --simular` ajuda a montar a cena.
- **Sem sobras:** nada de código morto, função pela metade ou refatoração que ninguém pediu.
- **Documentação** que cita o que você mudou é corrigida no mesmo PR.
- **Autoria:** confira nome e e-mail dos commits com `git log --format='%h %an <%ae>' origin/main..HEAD`.
- **Honestidade nos testes:** diga em que máquina testou e o que não testou. "Não testei em AMD" é uma boa resposta.

## Como o PR é avaliado

A verificação automática confere formatação, clippy, testes, pacote, tamanho e declaração de IA. Depois, uma pessoa
revisa tratando a descrição como hipótese e o diff como prova:

- O código faz o que a descrição diz, e só isso?
- Piora ou quebra algo que funcionava?
- Os testes cobrem a mudança?
- A configuração e o histórico de quem já usa continuam válidos?
- Respeita as regras do projeto que estão no [AGENTS.md](AGENTS.md)?

Uma IA pode ajudar na triagem, mas a decisão de aceitar é sempre de uma pessoa. O mantenedor pode fazer pequenos
ajustes na sua branch para não travar o PR; a autoria continua sendo sua.

## Versões

O mantenedor decide quando lançar e cria a tag. PRs não mudam a versão no `Cargo.toml`. O projeto segue o
[SemVer](https://semver.org/lang/pt-BR/): correção sobe o último número, função nova sobe o do meio, e quebra de
configuração ou de histórico sobe o primeiro.

Ao contribuir, você aceita que o seu código seja distribuído sob a licença [MIT](LICENSE).

---

Processo inspirado nos projetos de Fabio Akita, como o [ai-memory](https://github.com/akitaonrails/ai-memory) e o
[ai-usagebar](https://github.com/akitaonrails/ai-usagebar). O limite de linhas e a declaração de IA são regras do Tacimon.
