# Connection and session types in MobaXterm-style remote-session managers

## Question

What kinds of connections (session types) do multi-protocol terminal and remote-session managers such as MobaXterm offer, so that each kind can be compared with what log_nsh supports as a Device?

Conventions:

- Sources were read on 2026-12-19. Only vendor docs, manuals, product pages, changelogs and source repositories are used. Each claim carries a source tag like `[M1]`; the tag resolves to a URL in "Sources" at the end.
- Cell values in the matrix: **Y** = named by the source as supported. **P** = partial or indirect (explained in the cell note or the per-app section). **–** = *not named in the pages I read*; this is absence of evidence, not proof that the app lacks it. **?** = unverified, see "Unverified".
- **[Inference]** marks what I conclude, not what a source says.
- Apps covered: MobaXterm, PuTTY, SecureCRT, Xshell, Termius, Royal TS/TSX, mRemoteNG, Tabby, WindTerm, Windows Terminal, iTerm2, Remote Desktop Manager (RDM), Remmina. WinSCP and SecureFX appear only as file-transfer references.
- No code was read or changed for this note. Not compared against log_nsh here; see `docs/research/devices-sources-commands-concept-model.md` for the Device model.

## Summary: common vs. distinctive

- **Common to almost every SSH-centred tool:** SSH, Telnet, Serial, plus SSH port forwarding (local, remote, dynamic) and some form of jump host or proxy. Terminal-only tools (Tabby, WindTerm, Termius) stop roughly there.
- **Legacy line protocols:** Rlogin is offered by MobaXterm, PuTTY, SecureCRT (Windows only), Xshell and mRemoteNG. Raw TCP by PuTTY, WindTerm, mRemoteNG and RDM ("Raw terminal"). SUPDUP only by PuTTY. TAPI (modem) only by SecureCRT.
- **Remote-desktop managers add graphics protocols:** RDP and VNC in MobaXterm, Royal TS, mRemoteNG, RDM, Remmina (RDP also in SecureCRT and Xshell). SPICE in RDM and Remmina. XDMCP only in MobaXterm. X2Go in Remmina.
- **Distinctive to MobaXterm:** it bundles an X server, XDMCP, Mosh, and S3, Browser, Shell and WSL sessions in one executable ([M1], [M2], [M3]).
- **Distinctive elsewhere:** tmux control-mode integration (iTerm2 [I3], WindTerm [W1]); Azure Cloud Shell as a terminal profile (Windows Terminal [WT1]); a very wide integration list incl. Docker console, Serial port, Proxmox, VMware (RDM [D1]); cloud inventory import, not a session type (Termius [T3]).
- **Windows Terminal and iTerm2 are not protocol clients.** A profile runs a command (`ssh`, `wsl`, a shell); iTerm2 adds an SSH-integration command mode ([WT2], [I1]).
- **Not found in any source read:** an ADB session type, a Kubernetes exec type. Docker exists only as a Tabby plugin (third party, listed in its README [B1]) and as an RDM "Docker management console" ([D1]).
- **By purpose:** interactive terminals (SSH, Telnet, Rlogin, Raw, Serial, Mosh, local shells, WSL); file transfer (SFTP, SCP, FTP/FTPS, S3, WebDAV, Zmodem); remote desktop (RDP, VNC, XDMCP, SPICE, X2Go, TeamViewer, hypervisor consoles); tunnels and routing (port forwarding, jump host, SOCKS/HTTP proxy, X11 forwarding). Several apps treat file transfer and tunnels as a feature of an SSH session rather than a separate session type (MobaXterm SSH-browser, SecureCRT SFTP tab).

## 1. Matrix

Columns: **MX** MobaXterm, **PT** PuTTY, **CRT** SecureCRT, **XS** Xshell, **TM** Termius, **RT** Royal TS/TSX, **mR** mRemoteNG, **TB** Tabby, **WD** WindTerm, **WT** Windows Terminal, **iT** iTerm2, **RDM** Remote Desktop Manager, **RM** Remmina.

### 1.1 Interactive terminals

| Type | MX | PT | CRT | XS | TM | RT | mR | TB | WD | WT | iT | RDM | RM |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| SSH | Y M1 | Y P1 | Y C1 | Y X1 | Y T1 | Y R1 | Y G1 | Y B1 | Y W1 | P WT2 | Y I1 | Y D1 | Y RM1 |
| Telnet | Y M1 | Y P1 | Y C1 | Y X1 | Y T1 | Y R1 | Y G1 | Y B1 | Y W1 | – | ? | Y D1 | – |
| Rlogin | Y M1 | Y P1 | Y C3 (Windows only) | Y X1 | – | – | Y G1 | – | – | – | – | – | – |
| Raw TCP | – | Y P1 | P C2 (troubleshooting mode only) | – | – | – | Y G1 | – | Y W1 | – | – | Y D1 ("Raw terminal") | – |
| Serial / COM | Y M1 | Y P1 | Y C1 | Y X1 | Y T1 | Y R3 | – | Y B1 | Y W1 | – | – | Y D1 (level 2) | – |
| Mosh | Y M2 | – | – | – | Y T1 | – | – | – | – | – | – | – | – |
| SUPDUP | – | Y P1 | – | – | – | – | – | – | – | – | – | – | – |
| TAPI (modem) | – | – | Y C2, C3 (Windows only) | – | – | – | – | – | – | – | – | – | – |
| Local shell | Y M3 | – | Y C2 | Y X1 | Y T1 | – | P G2 (External Tool) | Y B1 | Y W1 | Y WT1 | Y I1 | – | P RM1 (EXEC) |
| WSL | Y M3 | – | – | Y X1 | – | – | – | Y B1 | – | Y WT1, WT3 | – | – | – |
| PowerShell remoting | – | – | – | – | – | P R1 | Y G1 | – | – | – | – | Y D1 | – |
| Cloud shell (Azure) | – | – | – | – | – | – | – | – | – | Y WT1 | – | – | – |
| Docker | – | – | – | – | – | – | – | P B1 (plugin) | – | – | – | P D1 (level 2, "console") | – |
| tmux control-mode | – | – | – | – | – | – | – | – | Y W1 | – | Y I3 | – | – |

### 1.2 File transfer

| Type | MX | PT | CRT | XS | TM | RT | mR | TB | WD | WT | iT | RDM | RM |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| SFTP | Y M1, M2 | P P3 (PSFTP, companion tool) | Y C2 | Y X1 | Y T1 | Y R1 | – | P B1 (web app) | Y W1 | – | – | Y D1 | Y RM2 (source has an sftp plugin) |
| SCP | Y M2 (SSH-browser option) | P P3 (PSCP) | P C1 (via SecureFX) | P X1 (local `scp` command) | – | Y R1 | – | – | Y W1 | – | – | Y D1 | – |
| FTP | Y M1 | – | P C1 (via SecureFX; also FTPS) | Y X2 | – | Y R1 | – | – | – | – | – | Y D1 | – |
| S3 | Y M3 | – | P C1 (via SecureFX) | – | – | Y R1 | – | – | – | – | – | – | – |
| WebDAV | – | – | P C1 (via SecureFX) | – | – | – | – | – | – | – | – | – | – |
| Zmodem / Xmodem / Ymodem | – | – | Y C2 | Y X2 (ZMODEM) | – | – | – | Y B1 (Zmodem) | Y W1 | – | – | – | – |

WinSCP, for reference, names SFTP, SCP, S3, FTP and WebDAV [WS1].

### 1.3 Remote desktop and graphical

| Type | MX | PT | CRT | XS | TM | RT | mR | TB | WD | WT | iT | RDM | RM |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| RDP | Y M1 | – | Y C2 (Windows only) | Y X1 | – | Y R1 | Y G1 | – | – | – | – | Y D1 | Y RM1 |
| VNC | Y M1 | – | – | – | – | Y R1 | Y G1 | – | – | – | – | Y D1 | Y RM1 |
| XDMCP | Y M1 | – | – | – | – | – | – | – | – | – | – | – | – |
| SPICE | – | – | – | – | – | – | – | – | – | – | – | Y D1 | Y RM1 |
| X2Go | – | – | – | – | – | – | – | – | – | – | – | P D1 (level 3, client launch) | Y RM1 |
| Web page / HTTP(S) | Y M3 ("browser sessions") | – | – | – | – | Y R1 | Y G1 | – | – | – | – | Y D1 | Y RM1 |
| TeamViewer | – | – | – | – | – | Y R1 | – | – | – | – | – | P D1 (level 3) | – |
| Hypervisor consoles (Hyper-V, VMware, Proxmox) | – | – | – | – | – | Y R1 | P G3 (Hyper-V how-to) | – | – | – | – | Y D1 (dashboards, VMRC) | – |

### 1.4 Tunnels, routing, X11

| Type | MX | PT | CRT | XS | TM | RT | mR | TB | WD | WT | iT | RDM | RM |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| SSH port forwarding (local / remote / dynamic) | Y M2 | Y P1 | Y C2 (static, dynamic) | Y X1 | Y T2 | Y R1 (Secure Gateway tunnels) | P G3 (SSH Tunneling how-to; content not read) | Y B1 | Y W1 | – | – | Y D1 | ? |
| Jump host | Y M2 | Y P2 (SSH proxy type) | Y C2 (Dependent session) | Y X1 (chained) | Y T1 (host chain) | P R1 (Secure Gateway) | – | Y B1 | Y W1 (ProxyJump) | – | – | – | – |
| SOCKS / HTTP proxy | – | Y P2 | Y C2 | Y X1 | Y T1 | – | – | – | Y W1 | – | – | – | – |
| Proxy command | – | Y P1 (Local proxy) | Y C2 | – | – | – | – | – | Y W1 | – | – | – | – |
| X11 forwarding | Y M2 | Y P2 | Y C2 | Y X1 | – | – | – | Y B1 | Y W1 | – | – | – | – |
| Built-in X server | Y M2 | – | – | P X1 (via Xmanager) | – | – | – | – | – | – | – | P D1 (level 3 "XWindow") | – |

Notes on cells:

- Termius "Local shell" is its "Local Terminal"; it is absent from Mac App Store and Snap builds [T1].
- Moba "Local shell" and "WSL" come from changelog wording ("Shell", "WSL" sessions, "local WSL terminal"), not from the manual [M3].
- SecureCRT "SCP/FTP/S3/WebDAV via SecureFX" means the SecureCRT product page names them for the companion SecureFX client [C1]; SecureCRT's own feature page does not list SCP or FTP [C2].

## 2. Per-app session types, as each app's own docs name them

### MobaXterm

- "SSH, Telnet, Rlogin, RDP, VNC, XDMCP, FTP, SFTP, Mosh or Serial session" (manual §1.2) [M2]. Features page: "SSH, Telnet, Rlogin, RDP, VNC, XDMCP, FTP, SFTP or Serial sessions" [M1].
- Manual §4 has settings pages for SSH, Telnet, Xdmcp, Rdp, Vnc, Ftp, Sftp, Mosh only; Rlogin and Serial have none [M2]. Rsh is a command-line client, not a session type [M2].
- Changelog also names "SSH, Serial, Browser, Shell, and WSL sessions", "MOSH sessions", "FTP, SFTP or S3 sessions", "browser sessions" [M3].
- Network: "Connect through SSH gateway (jump host)" (§4.10), "SSH tunnels (port forwarding)" (§2.1, §6.5) [M2]. Jump host covers SSH, Telnet, RDP, VNC sessions [M1].
- X11: embedded X server (§1.4), "X11-Forwarding" setting in SSH sessions [M2]. SSH-browser type: SFTP, SCP (enhanced), SCP (normal), or None [M2].

### PuTTY

- Connection type radio buttons: SSH, Telnet, Rlogin, SUPDUP, Raw, Serial [P1]. A bare `-ssh-connection` mode also exists (§4.28) [P1].
- Proxy types in §4.16: HTTP CONNECT, SOCKS 4, SOCKS 5, Telnet, Local command, and SSH (including multi-hop via saved sessions, described as "jump host") [P2].
- Port forwarding: Local, Remote, Dynamic (SOCKS), SSH only [P1], [P2]. X11 forwarding in SSH [P2].
- Companion utilities: PSCP, PSFTP, Plink, Pageant, PuTTYgen [P3].

### SecureCRT

- Product page: "SSH (SSH2, SSH1), Telnet, Telnet/TLS, serial, RDP (Windows only), and other protocols" [C1]. FAQ: Rlogin, TAPI and Telnet/SSL are Windows only [C3].
- Feature page: Local shell on all platforms; TAPI and RDP Windows only; "Raw protocol mode" is for troubleshooting, not a session type; Dependent session = jump host; static and dynamic (SOCKS) port forwarding; SOCKS4/5, HTTP, TIS, Wingate, Proxy command firewalls; X11 forwarding; SFTP tab; Zmodem, Xmodem, Ymodem, Kermit; built-in TFTP server [C2].
- SecureFX (companion): "SFTP, FTPS (FTP/TLS), HTTPS (WebDAV and Amazon S3), SCP, FTP, and HTTP file transfer sessions" [C1].

### Xshell

- "SSH (SSH2; legacy SSH1 optional), SFTP, FTP, TELNET, RLOGIN, SERIAL and RDP protocols" [X1]. An older FAQ lists "Telnet, Rlogin, RDP, SSH1, SSH2, FTP, SFTP, ZMODEM, and SERIAL" [X2]. Xshell product page names SSH, SFTP, Telnet, RDP; Xshell Plus adds Xftp "SFTP/FTP transfer" [X3].
- Also: SOCKS4/4A/5 and HTTP proxy, jump hosts "including chained jump hosts"; tunneling = "TCP/IP and X11 forwarding" and SOCKS dynamic forwarding; local shell; "PowerShell, cmd and WSL run in Xshell tabs through Windows ConPTY"; local commands `open, ssh, telnet, rlogin, sftp, ftp, scp, rdp and serial`; interoperates with Xmanager (X11), Xagent, Xftp [X1].

### Termius

- "built-in Local terminal and supports SSH, Mosh, Telnet, Serial, and SFTP" [T1].
- Jump hosts as a "host chain"; proxy types SOCKS5 or HTTP [T1]. Port forwarding: local, remote, dynamic, stored as rules [T2], [T4].
- AWS (EC2, Lightsail), DigitalOcean (Droplets), Azure (VMs) integrations import hosts into groups; they are inventory sync, not session types [T3].
- One Host can carry several protocols (e.g. SSH, Telnet) [T4]. No Kubernetes or Docker page exists in the docs index [T1] (index: https://docs.termius.com/llms.txt).

### Royal TS / Royal TSX

- Windows features page: Remote Desktop (Microsoft RDP and FreeRDP); Terminal ("SSH and Telnet with Royal Terminal, Rebex and PuTTY"); VNC (RoyalVNC with Apple Remote Desktop, TightVNC); file transfer "FTP, SFTP, SCP and S3"; TeamViewer; Proxmox; VMware; Hyper-V; Terminal Services; PowerShell; Web; external applications; SSH-based tunnels "Secure Gateway" [R1].
- macOS (TSX): "SSH and Telnet based on iTerm2", RDP via FreeRDP, VNC, same file transfer, TeamViewer, Proxmox, VMware, Hyper-V, Terminal Services, PowerShell [R2].
- Terminal connection type enum: SSH, Telnet, SerialPort, CustomTerminal [R3]. Docs say connection types are provided by plugins [R4].

### mRemoteNG

- README: RDP, VNC, SSH, Telnet, HTTP/HTTPS, rlogin, Raw Socket Connections, Powershell remoting (at tag v1.77.3-dev) [G1].
- Source enum `ProtocolType`: RDP, VNC, SSH1, SSH2, Telnet, Rlogin, RAW, HTTP, HTTPS, PowerShell, IntApp (External Tool) [G2].
- Docs have an "SSH Tunneling" how-to and a Hyper-V how-to [G3].

### Tabby

- "Integrated SSH and Telnet client", "Integrated serial terminal", "PowerShell (and PS Core), WSL, Git-Bash, Cygwin, MSYS2, Cmder and CMD support", "SSH, SFTP and Telnet client available as a web app" [B1].
- SSH: "X11 and port forwarding", "Automatic jump host management", agent forwarding; Zmodem file transfer [B1].
- Plugins listed in the README: docker ("connect to Docker containers"), sftp-tab [B1]. These are third-party plugins.

### WindTerm

- "SSH v2, Telnet, Raw Tcp, Serial, Shell protocols"; ProxyCommand or ProxyJump; X11 forwarding; local, remote and dynamic port forwarding; XModem, YModem, ZModem; "integrated sftp, scp client"; HTTP and SOCKS5 proxy, Jump Server proxy; tmux integration; Windows Cmd and PowerShell, Linux/macOS shells [W1].

### Windows Terminal

- "host application for the command-line shells ... Command Prompt, PowerShell, and bash (via WSL)"; profiles run "any application with a command line interface", including "Azure Cloud Shell and any WSL distribution" [WT1].
- SSH is a profile whose `commandline` is `ssh user@machine`, using the built-in OpenSSH client; the tutorial says the feature "is in preview" [WT2].
- Dynamic profile sources: WSL, Azure, PowerShell Core, SSH [WT3].

### iTerm2

- Profile Command: login shell, custom shell, a command, or SSH (SSH Integration; "beta quality") [I1]. Profiles can handle URL schemes such as `ssh` [I1].
- tmux integration (`tmux -CC`) [I2], [I3].

### Remote Desktop Manager (Devolutions)

- Level 1 session types: "RDP, SSH (SSH Tunnel, SCP, SFTP, SSH port forward), Telnet, Web browser, VNC (FreeVNC, IronVNC), FTP, ... Apple Remote Desktop, ... Powershell, Devolutions Gateway, SPICE protocol, Raw terminal, Host list" [D1].
- Level 2 includes: Citrix, Docker management console, Serial port, Proxy Tunnel, RD Gateway console, VMware remote console, Proxmox, Hyper-V and AWS dashboards, TN3270, Windows Admin Center, Dell iDRAC, HP iLO and others [D1].
- Level 3 includes: MobaXterm, TeamViewer, AnyDesk, UltraVNC, XWindow; add-ons include PuTTY, SecureCRT, Xshell, Royal TS, X2Go Client [D1]. These are launched as external programs, so they are wrappers, not native protocols [D1].

### Remmina

- "RDP, VNC, SPICE, X2Go, SSH, WWW (HTTP protocol) and EXEC network protocols are supported" [RM1]. Website lists RDP, SSH, SPICE, VNC, X2Go, HTTP/HTTPS [RM3]. Source tree has an sftp plugin (`remmina_sftp_plugin.c`) and plugin folders `rdp`, `vnc`, `spice`, `x2go`, `www`, `exec`, `telepathy` [RM2].

## 3. Reading the results for a log viewer

[Inference] For a log-viewing app the types that carry a *stream of text* are the interesting ones: SSH exec, Telnet, Raw TCP, Serial, Mosh, local shell/WSL, and (on the file side) SFTP/SCP tail. Remote-desktop types (RDP, VNC, SPICE, XDMCP, X2Go), web pages and hypervisor consoles carry pixels, not log lines. Tunnels, jump hosts and proxies are modifiers on SSH, not Devices of their own in any app reviewed.

## Unverified

- MobaXterm: the manual does not name Shell, Browser, WSL or AWS S3 as session types; they come from changelog wording only [M3]. Mosh in the matrix is from the manual [M2].
- SecureCRT: "Raw" and SCP as session types are not named by vendor pages I read. RLogin and TAPI are named only in an FAQ sentence [C3]. RDP: listed "Windows only" [C1].
- Xshell: the Key Functions page does not state its version [X1]; the Xshell 7 manual PDF could not be text-extracted, so only its table of contents was read.
- Termius: no Docker or Kubernetes session found in the docs index; absence is not proof.
- Royal TS: the connection reference page [R4] does not list all types; PowerShell remoting detail ("PSRemoting") comes from a support article I did not open, so PowerShell is marked P.
- mRemoteNG: SSH Tunneling how-to content not read; community forks add Serial, WSL, etc. (not covered, not primary upstream).
- Tabby: native SFTP browser not verified; SFTP is claimed for the web app and a plugin [B1].
- iTerm2: Telnet not verified. Remmina: SSH tunnelling not verified; NX and XDMCP absent from README.
- ADB: no ADB session type was found on any page read; I did not search each product's full docs for it.

## Sources

**MobaXterm**
- [M1] Features: https://mobaxterm.mobatek.net/features.html
- [M2] Manual: https://mobaxterm.mobatek.net/documentation.html
- [M3] Changelog (on the download page): https://mobaxterm.mobatek.net/download-home-edition.html

**PuTTY**
- [P1] Chapter 3: https://the.earth.li/~sgtatham/putty/latest/htmldoc/Chapter3.html
- [P2] Chapter 4: https://the.earth.li/~sgtatham/putty/latest/htmldoc/Chapter4.html
- [P3] Manual index: https://the.earth.li/~sgtatham/putty/latest/htmldoc/

**VanDyke (SecureCRT, SecureFX)**
- [C1] https://www.vandyke.com/products/securecrt/
- [C2] https://vandyke.com/products/securecrt/features.html
- [C3] https://www.vandyke.com/products/securecrt/faq/index.html

**Netsarang (Xshell)**
- [X1] Key Functions: https://netsarang.atlassian.net/wiki/spaces/ENSUP/pages/2237303973/Key+Functions
- [X2] "What protocols do Xshell support?": https://netsarang.atlassian.net/wiki/spaces/ENSUP/pages/31588629
- [X3] https://www.netsarang.com/en/xshell/

**Termius**
- [T1] https://docs.termius.com/organize-and-connect-to-hosts/connecting-to-a-server
- [T2] https://docs.termius.com/organize-and-connect-to-hosts/port-forwarding-and-tunneling
- [T3] https://docs.termius.com/integrations/aws (also `/integrations/microsoft-azure`, `/integrations/digitalocean`)
- [T4] https://docs.termius.com/getting-started/glossary

**Royal Apps**
- [R1] https://www.royalapps.com/ts/win/features
- [R2] https://www.royalapps.com/ts/mac/features
- [R3] https://docs.royalapps.com/r2021/scripting/rjson/available-properties/royaljsonobject.html
- [R4] https://docs.royalapps.com/r2023/royalts/reference/connections/index.html

**mRemoteNG**
- [G1] https://github.com/mRemoteNG/mRemoteNG/blob/v1.77.3-dev/README.md
- [G2] https://github.com/mRemoteNG/mRemoteNG/blob/v1.77.3-dev/mRemoteNG/Connection/Protocol/ProtocolType.cs
- [G3] https://mremoteng.readthedocs.io/en/latest/

**Tabby, WindTerm**
- [B1] https://github.com/Eugeny/tabby/blob/master/README.md
- [W1] https://github.com/kingToolbox/WindTerm/blob/master/README.md

**Windows Terminal, iTerm2**
- [WT1] https://github.com/MicrosoftDocs/terminal/blob/main/TerminalDocs/index.md
- [WT2] https://github.com/MicrosoftDocs/terminal/blob/main/TerminalDocs/tutorials/ssh.md
- [WT3] https://github.com/MicrosoftDocs/terminal/blob/main/TerminalDocs/dynamic-profiles.md
- [I1] https://iterm2.com/documentation-preferences-profiles-general.html
- [I2] https://iterm2.com/features.html
- [I3] https://iterm2.com/documentation-tmux-integration.html

**Devolutions, Remmina, WinSCP**
- [D1] https://docs.devolutions.net/resources/integration-levels
- [RM1] https://gitlab.com/Remmina/Remmina/-/raw/master/README.md
- [RM2] https://gitlab.com/Remmina/Remmina/-/tree/master/src
- [RM3] https://remmina.org/
- [WS1] https://winscp.net/eng/docs/introduction
