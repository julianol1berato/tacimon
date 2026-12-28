# Mudanças

Toda mudança visível para quem usa entra em "Não lançado", no mesmo PR. Seções já lançadas não são editadas.
As versões seguem o [SemVer](https://semver.org/lang/pt-BR/).

## [Não lançado]

## [1.5.0] - 2026-12-27

### Alterado
- O Vigia agora se chama Tacimon: mudam o comando, o pacote e as pastas. Na primeira execução, a configuração, o
  histórico e o início automático do Vigia passam para o novo nome. O pacote novo substitui o antigo.
- O PSI do processador só fica vermelho com o uso total em 80% ou mais. Abaixo disso, vai no máximo a laranja.

## [1.4.0] - 2026-12-25

### Adicionado
- Opção "Sempre na frente", no menu da bandeja e nos Ajustes. Com ela ligada, o clique no ícone oculta e mostra o widget.

## [1.3.0] - 2026-12-25

### Adicionado
- Mapa de calor por CPU lógica acima de 16 threads.
- Limite tracejado nos gráficos, e hora e valor ao passar o mouse.
- Navegação por teclado (Tab e Enter).

### Alterado
- Os gráficos mostram a última hora de temperatura e memória.
- A linha inteira é clicável, e o card aberto fica destacado por inteiro.
- As dicas são curtas e abrem fora do ponteiro.
- Laranja e vermelho só indicam alerta.
- O uso de processos e contêineres aparece em núcleos.

## [1.2.0] - 2026-12-25

### Adicionado
- Painéis de processador, placa de vídeo, disco e Docker.
- Previsão de disco cheio e janela de histórico, de 1 hora a 7 dias.
- Desgaste e total escrito dos SSDs.

### Removido
- Aviso com "Adiar" para memória cheia: agora só muda a cor e envia uma notificação.

## 1.1.0 - 2026-12-25

### Adicionado
- Painel de memória, notificações do sistema e leitura de GPUs AMD e Intel.

## 1.0.0 - 2026-12-24

- Primeira versão.

[Não lançado]: https://github.com/julianol1berato/tacimon/compare/v1.5.0...main
[1.5.0]: https://github.com/julianol1berato/tacimon/compare/v1.4.0...v1.5.0
[1.4.0]: https://github.com/julianol1berato/vigia/compare/v1.3.0...v1.4.0
[1.3.0]: https://github.com/julianol1berato/vigia/compare/v1.2.0...v1.3.0
[1.2.0]: https://github.com/julianol1berato/vigia/releases/tag/v1.2.0
