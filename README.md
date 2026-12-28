<p align="center"><img src="dados/capturas/banner.png" alt="Tacimon: temperatures, memory, disk and Docker, always in sight on your desktop"></p>

<p align="center">
  <a href="https://github.com/julianol1berato/tacimon/actions/workflows/ci.yml"><img src="https://github.com/julianol1berato/tacimon/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
  <br>
  <a href="README.pt-BR.md">Português</a> ·
  <a href="https://github.com/julianol1berato/tacimon/releases/latest">Download</a> ·
  <a href="CHANGELOG.md">Changelog</a> ·
  <a href="CONTRIBUTING.md">Contributing</a>
</p>

Docker builds fill disks and heat machines while you look at another window. Tacimon is a small desktop
widget that shows what is going on, and warns you before the disk is full.

- **Knows when the disk will fill up.** It measures the current pace and shows "full in ~4 h", next to how much is build cache.
- **Explains the number.** Click a row to see what is behind it: cores, processes, containers, VRAM, PSI, SSD wear.
- **Stays quiet.** Orange and red appear only when something passes a limit that you set.
- **Never cleans up on its own.** Docker cleanup asks first, and does not touch containers, volumes or named images.
- **Light and local.** Idle, it used 0.2% to 1% of one core and about 100 MB on our test machine. No telemetry, no root.

## A closer look

<table>
  <tr>
    <td width="33%" valign="top"><img src="dados/capturas/widget.png" alt="Widget with a disk warning"><br><b>Disk warning</b><br>What is left, what takes the space, and a button to review the cleanup.</td>
    <td width="33%" valign="top"><img src="dados/capturas/nucleos.png" alt="CPU panel with a heat map of 40 threads"><br><b>CPU</b><br>Bars up to 16 threads, a heat map above that. Clock, PSI, throttling, load and top processes.</td>
    <td width="33%" valign="top"><img src="dados/capturas/memoria.png" alt="Memory panel"><br><b>Memory</b><br>Used, reclaimable cache, free, PSI, swap, OOM kills and top processes.</td>
  </tr>
  <tr>
    <td valign="top"><img src="dados/capturas/gpu.png" alt="GPU panel"><br><b>GPU</b><br>VRAM, clock, fan, power, and what is limiting the clock.</td>
    <td valign="top"><img src="dados/capturas/disco.png" alt="Disk panel"><br><b>Disk</b><br>Forecast, system and Docker split, I/O, and the wear of each SSD.</td>
    <td valign="top"><img src="dados/capturas/docker.png" alt="Docker panel"><br><b>Docker</b><br>Containers against their limits, who was OOM killed, and the largest images.</td>
  </tr>
</table>

<img src="dados/capturas/historico.png" alt="History window with 24 hours of CPU, GPU, memory and disk">

**History**, from 1 hour to 7 days, with OOM kills marked on the timeline.

*The screenshots mix real readings with simulated data (`tacimon --simular`).*

## Install

For Debian 13 and Ubuntu 26.04, 64-bit PC (amd64), on an **X11** session. Download the `.deb` from the
[latest release](https://github.com/julianol1berato/tacimon/releases/latest) and run:

```bash
sudo apt install ./tacimon_*_amd64.deb
```

Open "Tacimon" from the applications menu. To remove it: `sudo apt remove tacimon`.

The interface is in Brazilian Portuguese. Wayland sessions are not supported yet.

## Use

| To | Do |
|---|---|
| Move it | Drag it by the top bar. The position is saved. |
| See details | Click a row, or use Tab and Enter. |
| Bring it forward or hide it | Click the tray icon, next to the clock. |
| Keep it above other windows | Tray menu, "Sempre na frente". |
| Change limits, notifications and startup | The settings icon at the top of the widget. |
| Preview a warning without risk | `tacimon --simular disco` |

Other simulations: `cpu`, `cpu-critica`, `gpu`, `gpu-critica`, `memoria`, `nucleos-40`, `nucleos-128`.

Settings live in `~/.config/tacimon/config.toml`, and history in `~/.local/state/tacimon/historico.tsv`.

## Hardware

| | Source | Tested on |
|---|---|---|
| NVIDIA | NVML | RTX 4060 |
| AMD and Intel GPUs | sysfs | Simulated files only |
| SSD wear | UDisks2, without root | 2 NVMe and 1 SATA |
| Containers | Docker socket | Docker Engine, local |

Intel does not report GPU usage. If you have an AMD or Intel GPU, telling us
[what works and what does not](https://github.com/julianol1berato/tacimon/issues/new/choose) is a great first contribution.

## Contribute

Everything builds inside a container, so you only need Docker:

```bash
docker build -t tacimon-build - < Dockerfile.build   # once
./c.sh test
./empacotar.sh                                     # builds pacote/*.deb
```

Pull requests are small, start from `main`, and always say whether AI was used and why. Read
[CONTRIBUTING.md](CONTRIBUTING.md) first. If you use a coding agent, it should follow [AGENTS.md](AGENTS.md).

Tacimon itself is written with [Claude Code](https://claude.com/claude-code), directed and reviewed by a person.

## License

[MIT](LICENSE)
