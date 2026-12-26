# TI-SCREEN-TURBO

Your PC screen on a TI-84 Plus CE or TI-83 Premium CE, over USB: 320×240, 16-bit color, up to 60 fps. The calculator can also become a second screen.

| System | File |
|---|---|
| Windows 10 / 11 | `TI-SCREEN-TURBO-Setup.exe` or `-Portable.exe` |
| Arch | `.pkg.tar.zst` |
| Debian 13, Ubuntu 24.04 and later | `.deb` |
| Other Linux | `.AppImage` |

The app puts everything on the calculator for you. To do it by hand, send `TITURBO.8xp` and `clibs.8xg` with TI Connect CE; from OS 5.5 on, also [arTIfiCE](https://github.com/YvanTT/arTIfiCE).

Linux needs KDE Plasma on Wayland. Tested on a TI-83 Premium CE only.

How it works, in French: [PROTOCOLE.md](PROTOCOLE.md).

## License

[GPL-3.0](LICENSE). Everything the project uses, with its license: [licences.txt](app/fichiers/licences.txt), or **About** in the app.

The TI and Parsec drivers and arTIfiCE are not included: the app downloads them from their publisher when you ask for them.

**Independent project, not affiliated with or endorsed by Texas Instruments, Parsec, Unity or any other company named here.** Trademarks belong to their owners.
