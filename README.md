# pmkill

Mostra quem está usando RAM e swap no Linux, agrupado por aplicação, e encerra vários de uma vez.

Os processos são agrupados pelo cgroup do systemd: cada app (flatpak, apps abertos pelo launcher), cada aba do kitty, cada serviço e cada container Docker vira uma linha só, com a soma de RAM e swap. Subprocessos que escaparam para a sessão voltam para o app pai.

## Uso

```sh
pmkill                          # interface
pmkill --by swap                # começa ordenado por swap
pmkill list -n 10               # top 10 aplicações no terminal
pmkill list --processes --filter zen
sudo pmkill                     # para encerrar processos de outros usuários
```

| Tecla | Ação |
| --- | --- |
| `espaço` / `a` | marca o item / marca todos |
| `Enter`, `d`, `x` | encerra os marcados (ou o selecionado), com confirmação |
| `s` / `f` / `n` no modal | SIGTERM / SIGKILL / cancelar |
| `g` | alterna entre aplicações e processos |
| `o` | ordem: total, RAM, swap |
| `/` | filtro |
| `Tab` | painel de processos do item (Enter encerra só aquele processo) |
| `?` / `q` | ajuda / sair |

Depois do SIGTERM o pmkill espera alguns segundos e oferece SIGKILL para quem ignorou. Containers Docker são parados com `docker stop`. Itens do desktop ou do sistema e o próprio terminal do pmkill aparecem com aviso na confirmação. Cada encerramento fica registrado em `$XDG_STATE_HOME/pmkill/pmkill.log`.

## Instalação

```sh
cargo install --path .
```

Ou baixe `pmkill-x86_64-linux` da última release (binário estático musl).
