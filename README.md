<div align="center">

# 🌈 SmartRGB

**Controlador RGB nativo ultraleve em Rust para Windows (Gigabyte ITE IT5701 / IT5702)**

[![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![Platform](https://img.shields.io/badge/Windows-10%20%2F%2011%20x64-0078D6?logo=windows&logoColor=white)](https://www.microsoft.com/windows)
[![Binary Size](https://img.shields.io/badge/Bin%C3%A1rio-182%20KB-2ea44f)](https://github.com/ViniciusCostaGrillo/smartRGB/releases)
[![Private RAM](https://img.shields.io/badge/RAM%20Privada-~1.75%20MB-blueviolet)](https://github.com/ViniciusCostaGrillo/smartRGB/releases)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)

*Uma alternativa minimalista ao SignalRGB e ao Gigabyte Control Center para quem quer apenas **cor sólida**, **sincronização de fans** e **quase zero uso de RAM/CPU**.*

[⬇️ Baixar última Release](https://github.com/ViniciusCostaGrillo/smartRGB/releases/latest) · [📖 Protocolo HID](#-protocolo-usb-hid-ite-it5701--it5702) · [🛠️ Compilar do Código](#-compilar-do-código-fonte)

</div>

---

## ⚡ Por que o SmartRGB?

Softwares de RGB tradicionais (SignalRGB, Gigabyte Control Center, Armoury Crate) carregam runtimes pesados em Qt/QML, Electron ou WebView2, consumindo centenas de megabytes de RAM e ciclos constantes de CPU/GPU mesmo quando você só quer manter uma cor fixa nas fans.

O **SmartRGB** foi construído em **Rust puro + Win32 nativo** (dependendo **apenas** de `windows-sys`): sem GPU, sem WebView2, sem driver de kernel e sem precisar de privilégios de Administrador.

| Métrica | SmartRGB (`v0.1.0`) | Apps tradicionais (Qt / Electron / GCC) |
|---|---|---|
| **Tamanho do executável** | **182 KB** (arquivo único) | 200 MB – 1+ GB |
| **RAM privada na bandeja** | **~1,75 MB** | 150 MB – 600+ MB |
| **CPU em repouso** | **0,0%** (sem loop/polling) | 1% – 5% contínuos |
| **Privilégios de Admin** | **Não precisa** | Geralmente obrigatório |
| **Driver de kernel** | **Nenhum** (USB HID nativo) | Drivers proprietários |

---

## ✨ Funcionalidades

- 🎨 **Seletor de cor HSV interativo** (quadrado Saturação/Valor + barra de Matiz) + entrada direta em **Hex** (`#009BDE`)
- 🔗 **Sincronização total ou controle por header:**
  - Modo **Sincronizado** (padrão): uma única cor controla todos os headers e fans juntos.
  - Modo **Por Header**: abas independentes para `ARGB 1` (5V), `ARGB 2` (5V) e `12V / Placa`.
- 💾 **8 presets rápidos:** clique esquerdo aplica a cor; **clique direito** salva a cor atual no slot.
- ☀️ **Controle de brilho (0–100%)** e botão de **Ligar / Desligar LEDs** sem perder a cor salva.
- ⚙️ **Configuração de LEDs e ordem de cor:** ajuste a quantidade de LEDs por canal (`0–240`, padrão `60`) e a ordem (`GRB`, `RGB`, `RBG`, `BGR`, `BRG`, `GBR`).
- 🌙 **Dark mode nativo do Windows** + suporte a High-DPI (`Per-Monitor Aware V2`).
- 🖥️ **Bandeja do sistema (System Tray):** ícone dinâmico que reflete a cor ativa + menu rápido de presets e liga/desliga.
- 💤 **Reaplicação automática pós-suspensão:** detecta `WM_POWERBROADCAST` ao acordar do modo de suspensão/hibernação e reaplica a cor automaticamente (com retentativas caso o USB demore a re-enumerar).
- 🚀 **Iniciar com o Windows:** opcional via `HKCU\...\Run` com `--minimized`, sem precisar de Admin.
- 🔒 **Instância única:** abrir novamente apenas traz a janela existente para frente.

---

## 💻 Hardware Compatível

Desenvolvido e validado em hardware real na placa-mãe **Gigabyte B760M AORUS ELITE** com controlador **ITE IT5701 / IT5702** (`VID 0x048D`, `PID 0x5702`, firmware `3.5.5.0`).

Também inclui suporte ao `PID 0x8297` (controladores Gigabyte RGB Fusion 2.0 ITE IT8297 com Usage `0x00CC`).

> ⚠️ **Importante:** Feche o **SignalRGB** ou o **Gigabyte Control Center** antes de usar o SmartRGB para evitar que dois aplicativos enviem comandos simultâneos ao mesmo dispositivo HID.

---

## 🚀 Como Usar

1. Baixe `smartrgb.exe` na página de [Releases](https://github.com/ViniciusCostaGrillo/smartRGB/releases/latest).
2. Execute `smartrgb.exe` (não requer instalação nem privilégios de Administrador).
3. Escolha sua cor, ajuste o brilho e, se desejar, marque **"Iniciar com o Windows (na bandeja)"**.
4. Ao clicar no `X`, o app minimiza para a bandeja do sistema mantendo o consumo em ~1,75 MB de RAM. Para encerrar completamente, clique com o botão direito no ícone da bandeja → **Sair**.

### Flags de linha de comando

| Flag | Descrição |
|---|---|
| `--minimized` | Inicia silenciosamente na bandeja do sistema e aplica a última cor salva (usado pelo autostart). |
| `--probe` | Detecta o controlador ITE IT5701/IT5702 e imprime modelo/firmware (útil em builds debug: `cargo run -- --probe`). |

### Arquivo de configuração

As preferências são salvas automaticamente em texto simples em:
```text
%APPDATA%\SmartRGB\config.ini
```

---

## 🏗️ Arquitetura

```mermaid
flowchart LR
    UI["src/ui.rs<br/>Win32 Dark Mode + GDI<br/>WM_POWERBROADCAST"] --> CFG["src/config.rs<br/>config.ini (%APPDATA%)"]
    UI --> TRAY["src/tray.rs<br/>System Tray + Ícone Dinâmico"]
    UI --> AUTO["src/autostart.rs<br/>HKCU\\...\\Run"]
    UI --> HID["src/hid.rs<br/>SetupAPI + HidD_SetFeature"]
    HID --> PROTO["src/protocol.rs<br/>Pacotes 64B IT5701/IT5702"]
    PROTO --> COLOR["src/color.rs<br/>HSV / RGB / Brilho / Ordem"]
    HID --> HW[("Gigabyte IT5701/IT5702<br/>VID 0x048D · PID 0x5702")]
```

### Estrutura do código
- `src/main.rs` — Ponto de entrada, DPI awareness, guarda de instância única (Mutex) e flags CLI.
- `src/color.rs` — Conversões RGB ↔ HSV, parsing Hex, escala de brilho e reordenação (`GRB`, `RGB`, etc.).
- `src/config.rs` — Parser/serializador leve de `config.ini` (sem `serde`/`toml`) com fallback seguro por campo.
- `src/protocol.rs` — Codificação dos HID Feature Reports de 64 bytes do controlador ITE IT5701/IT5702.
- `src/hid.rs` — Descoberta via `SetupAPI` + comunicação HID nativa (`HidD_SetFeature` / `HidD_GetFeature`).
- `src/ui.rs` — Interface nativa Win32 em dark mode, double-buffering GDI e throttle de 33 ms durante arraste.
- `src/tray.rs` — Ícone na bandeja gerado em memória com a cor ativa e menu de contexto.
- `src/autostart.rs` — Gerenciamento da chave de inicialização do usuário no Registro do Windows.

---

## 🔬 Protocolo USB HID (ITE IT5701 / IT5702)

Todos os comandos utilizam **HID Feature Reports de 64 bytes** (Report ID `0xCC` no byte `0`, preenchidos com `0x00`) na interface com `VID = 0x048D`, `PID ∈ {0x5702, 0x8297}` e `Usage = 0x00CC`:

| Operação | Bytes do Pacote (`64 bytes`) | Observação |
|---|---|---|
| **Ler tabela de config** | `CC 60 00 ...` → `GetFeature(0xCC)` | Firmware em `[4..8]`, descrição ASCII em `[12..40]` |
| **Ativar modo direto ARGB** | `CC 32 03 00 ...` | Habilita modo direto em `D_LED1` (`1`) e `D_LED2` (`2`) |
| **Definir faixa de LEDs** | `CC 34 <mask> 00 ...` | `mask = enum(ch1) \| (enum(ch2) << 4)` (`<=32:0`, `<=64:1`, `<=256:2`, `<=512:3`, `>512:4`) |
| **Zona 12V / Onboard** | `CC <zone> <bit> 00..00 01 5A 00 <c0> <c1> <c2>` | Zonas `0x20..=0x27` (`0x21`/`0x24` em `RGB`, demais em `BGR`) |
| **Commit 12V / Onboard** | `CC 28 FF 00 ...` | Enviado após cada zona `0x20..=0x27`, **sempre antes** dos pacotes ARGB |
| **Stream 5V ARGB** | `CC <ch> <off_lo> <off_hi> <len> <cores...>` | `ch = 0x58` (ARGB 1) ou `0x59` (ARGB 2); até **19 LEDs (57 bytes)** por pacote |

---

## 🛠️ Compilar do Código-Fonte

### Pré-requisitos
- Windows 10/11 (x64)
- [Rust](https://rustup.rs/) (toolchain MSVC)

### Comandos

```powershell
# Rodar todos os testes unitários
cargo test

# Testar detecção ao vivo do controlador HID
cargo run -- --probe

# Gerar executável release otimizado (~182 KB)
cargo build --release
```

O binário final será gerado em `target\release\smartrgb.exe`.

---

## 📄 Licença

Distribuído sob a licença **MIT**. Veja [LICENSE](LICENSE) para mais detalhes.
