# Vigia

[Português](README.pt-BR.md)

A desktop widget for Linux on X11, built for machines that run Docker builds. It shows temperatures,
memory, disk and Docker usage, with a tray icon next to the clock. Written in Rust and GTK4.
The interface is in Brazilian Portuguese.

- CPU and GPU temperature with configurable orange and red thresholds
- Memory breakdown: used, reclaimable cache, free, PSI, swap, OOM kills and top processes
- Disk usage split into system, Docker images and volumes, and build cache
- Docker cleanup that always asks first and never touches containers, volumes or named images
- Desktop notifications for full disk, OOM kills and critical temperature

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
`gpu-critica`, `memoria`).

## License

MIT
