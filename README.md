# Vigia

[Português](README.pt-BR.md)

A desktop widget for Linux on X11, built for machines that run Docker builds. It shows temperatures,
memory, disk and Docker usage, with a tray icon next to the clock. Written in Rust and GTK4.
The interface is in Brazilian Portuguese.

- CPU and GPU temperature with configurable orange and red thresholds
- Per-core CPU usage (bars up to 16 threads, a heat map above that), clock, load, PSI, throttling and top processes
- GPU VRAM per process, clock, power, and what is limiting it
- Memory breakdown: used, reclaimable cache, free, PSI, swap, OOM kills and top processes
- Disk usage split into system, Docker and build cache, with a "full in ~3 h" forecast, I/O and PSI
- SSD wear, data written and temperature through UDisks2, without root
- Containers with CPU and memory against their limit, and which one was OOM killed
- History from 1 hour to 7 days, kept in `~/.local/state/vigia/historico.tsv`
- Docker cleanup that always asks first and never touches containers, volumes or named images
- Optional always-on-top mode, from the tray menu or the settings
- Desktop notifications for full disk, a disk about to fill, OOM kills, memory and critical temperature

<p><img src="dados/capturas/widget.png" width="300" alt="Widget"> <img src="dados/capturas/disco.png" width="300" alt="Disk panel"> <img src="dados/capturas/docker.png" width="300" alt="Docker panel"> <img src="dados/capturas/nucleos.png" width="300" alt="CPU panel with 40 threads"></p>

<img src="dados/capturas/historico.png" width="900" alt="History window">

*Screenshots use simulated data (`--simular`).*

## Install (Debian 13 and Ubuntu 26.04, amd64)

    sudo apt install ./vigia_*_amd64.deb

Then open "Vigia" from the applications menu. Settings live in `~/.config/vigia/config.toml`.

## Hardware

NVIDIA is read through NVML. AMD and Intel are read from sysfs and are covered only by tests with
simulated files, so reports from real hardware are welcome. Intel does not report GPU usage.

## Develop

    docker build -t vigia-build - < Dockerfile.build   # once
    ./c.sh test
    ./empacotar.sh                                     # builds pacote/*.deb

Preview alerts without risk: `vigia --simular disco` (also `cpu`, `cpu-critica`, `gpu`,
`gpu-critica`, `memoria`, `nucleos-40`, `nucleos-128`).

## License

MIT
