# Vigia

[English](README.md)

Widget de temperaturas, memória, disco e Docker para X11, com ícone ao lado do relógio. Rust e GTK4.

## Instalar (Debian 13 e Ubuntu 26.04, 64 bits)

    sudo apt install ./vigia_*_amd64.deb

Abra "Vigia" no menu de aplicativos. Para abrir com a sessão, marque a opção em "Ajustes".
Remover: `sudo apt remove vigia`. As preferências ficam em `~/.config/vigia`.

## Usar

- Mover: arraste pelo topo, onde está escrito "Vigia". A posição fica gravada.
- Ícone da bandeja: clique para trazer à frente ou mandar para o fundo; o menu tem Ocultar, Sempre na frente, Ajustes e Sair.
- "Sempre na frente" (menu ou Ajustes) mantém o widget acima das outras janelas; o clique no ícone passa a ocultar e mostrar.
- Detalhes: clique em Processador, Placa de vídeo, Memória, Disco ou Docker. Abre um por vez; clique na mesma linha para fechar. Tab e Enter também funcionam.
- Nomes com sublinhado pontilhado têm explicação ao passar o mouse; os gráficos mostram hora e valor.
- Uso por processo e contêiner em núcleos: 5,1 é o mesmo que 510%.
- Previsão de disco cheio: usa o ritmo dos últimos 15 minutos e só aparece a partir de 1 GB/h.
- Histórico: de 1 hora a 7 dias, guardado em `~/.local/state/vigia/historico.tsv`.
- SSDs: desgaste e total escrito vêm do UDisks2, sem root.
- Notificações: disco, SSD, OOM kill, memória e temperatura crítica. Dá para desligar em "Ajustes".
- Cores e limites: "Ajustes", ou `~/.config/vigia/config.toml` (reinicie depois de editar à mão).
- Ver as cores e avisos: `vigia --simular disco`, `cpu`, `cpu-critica`, `gpu`, `gpu-critica`, `memoria`, `nucleos-40` ou `nucleos-128`.

A limpeza do Docker só acontece ao clicar em "Apagar". Ela remove o cache de build sem uso e,
se marcado, imagens sem nome. Contêineres, volumes e imagens com nome não são tocados.

## Desenvolver

- Ambiente (uma vez): `docker build -t vigia-build - < Dockerfile.build`
- Testes: `./c.sh test`
- Gerar o .deb em `pacote/`: `./empacotar.sh`
