# Vigia

[English](README.md)

Widget de temperaturas, memória, disco e Docker para X11, com ícone ao lado do relógio. Rust e GTK4.

## Instalar (Debian 13 e Ubuntu 26.04, 64 bits)

    sudo apt install ./vigia_1.1.0_amd64.deb

Abra "Vigia" no menu de aplicativos. Para abrir com a sessão, marque a opção em "Ajustes".
Remover: `sudo apt remove vigia`. As preferências ficam em `~/.config/vigia`.

## Usar

- Mover: arraste pelo topo, onde está escrito "Vigia". A posição fica gravada.
- Ícone da bandeja: clique para trazer à frente ou mandar para o fundo; o menu tem Ocultar, Ajustes e Sair.
- Memória: clique para abrir composição, PSI, swap, OOM kills e processos.
- Cores e limites: "Ajustes", ou `~/.config/vigia/config.toml` (reinicie depois de editar à mão).
- Ver as cores e avisos: `vigia --simular disco`, `cpu`, `cpu-critica`, `gpu`, `gpu-critica` ou `memoria`.

A limpeza do Docker só acontece ao clicar em "Apagar". Ela remove o cache de build sem uso e,
se marcado, imagens sem nome. Contêineres, volumes e imagens com nome não são tocados.

## Desenvolver

- Ambiente (uma vez): `docker build -t vigia-build - < Dockerfile.build`
- Testes: `./c.sh test`
- Gerar o .deb em `pacote/`: `./empacotar.sh`
