# SmartRGB — Design Specification

**Date:** 2026-12-02  
**Workspace:** `d:\smartRGB`  
**Target Platform:** Windows 10 / 11 (x64)  
**Language:** Rust (native Win32)

---

## 1. Intent & Why

The user currently uses SignalRGB to control their PC fan LEDs, but SignalRGB's Qt6/QML runtime consumes excessive RAM for a simple use case. The user wants a dedicated, ultra-lightweight Windows application written in Rust that replaces SignalRGB solely for **solid-color selection, synchronization, and fan LED control**, consuming almost zero RAM and 0% CPU at idle.

Hardware analysis of this PC confirmed that all fan LEDs are controlled through a single USB HID controller integrated into the motherboard:
- **Motherboard:** Gigabyte B760M AORUS ELITE
- **RGB Controller:** ITE IT5701 / IT5702 (`VID: 0x048D`, `PID: 0x5702`, HID Usage `0x00CC`, Firmware `IT5701-GIGABYTE V3.5.5.0`)
- **No other RGB hardware** (RAM, GPU, or external USB fan hubs) is present.

---

## 2. Goals, Non-Goals, and Anti-Goals

### Goals
- Control solid-color LEDs on the Gigabyte B760M AORUS ELITE IT5701/IT5702 controller via native Windows USB HID (no kernel driver, no Administrator privileges required).
- **Synced mode by default:** one color + brightness controls all active channels together.
- **Optional per-header mode:** toggle to independently set colors for `5V ARGB Header 1`, `5V ARGB Header 2`, and `12V / Onboard` zones.
- **Quick controls:** visual color picker + Hex input, color presets, brightness slider (0–100%), and one-click LEDs Off / On toggle.
- **Lifecycle & persistence:** save configuration locally, auto-apply on startup (optional "Start with Windows"), and automatically re-apply the saved color when Windows wakes from sleep/hibernate (`WM_POWERBROADCAST`).
- **Ultra-low footprint:** ~2–4 MB RAM (even with the window open), 0% CPU when idle, single standalone `.exe` (~1–2 MB).

### Non-Goals
- Animated lighting effects (rainbow, wave, breathing) or continuous 30–60 FPS HID streaming.
- Screen/audio capture or game integrations.
- Fan speed (PWM) control or hardware temperature monitoring.
- Multi-vendor universal RGB framework (e.g., Corsair, ASUS, MSI, SMBus RAM/GPU).

### Anti-Goals (What Would Make This a Failure)
- High RAM usage (e.g., >15 MB resident) caused by WebView2, Electron, Chromium, Qt, or retaining GPU driver contexts in the background.
- Requiring Administrator elevation or installing unsigned/third-party kernel drivers.
- Leaving LEDs stuck in default rainbow/off state after reboot or sleep/wake.
- Hanging or crashing when SignalRGB or another HID consumer is absent/present or if the HID device is temporarily unavailable.

---

## 3. Constraints

- **OS:** Windows 10/11 x64.
- **Toolchain:** Rust (`cargo` already installed at `%USERPROFILE%\.cargo\bin\cargo.exe`).
- **Memory & CPU:** Target 2–4 MB working set at idle in the system tray and <8 MB with the window open; 0% CPU when idle (event-driven Win32 message loop only — no polling timer).
- **Zero external runtime dependencies:** Single native `.exe` linking only standard Windows system DLLs (`user32`, `gdi32`, `shell32`, `hid`, `setupapi`, `dwmapi`, `advapi32`, `comctl32`).
- **Hardware coexistence:** Note to user in UI/docs that SignalRGB (and Gigabyte Control Center) should not run simultaneously with SmartRGB because both write to the same HID endpoint.

---

## 4. Approaches Considered

| Approach | Summary | Trade-offs | RAM Footprint |
|---|---|---|---|
| **1. Pure Native Win32 in Rust (`windows-rs` + Win32 HID)** *(Selected)* | Single `.exe` with Win32 dark-mode window, GDI custom HSV color picker, native tray icon, and direct `HidD_SetFeature` calls. | Slightly more UI boilerplate for custom controls, utilitarian native Windows aesthetic. Zero GPU/WebView overhead, instant startup, simplest single-process architecture. | **~2–4 MB always** |
| **2. Hybrid Single Binary (Win32 Tray + `egui` UI Child Process)** | Tray daemon stays in Win32 (~2 MB); clicking tray spawns `smartrgb.exe --ui` (`egui`), which exits on close to release GPU memory. | Sleeker UI with less UI code, but adds two-process IPC/coordination and larger binary (~5–8 MB). | ~2 MB idle / ~30 MB while open |
| **3. Single-Process `egui` + Tray** | Standard `eframe`/`egui` app minimized to tray. | Simplest to write, but Windows GPU drivers retain ~25–45 MB after first window creation even when hidden. Conflicts with the core RAM goal. | ~25–45 MB |

**Decision:** Approach 1 was selected (recommended by assistant, approved by user) because it guarantees ~2–4 MB RAM at all times with zero GPU driver overhead and single-process simplicity.

---

## 5. Hardware & USB HID Protocol Specification

Verified from SignalRGB's `Gigabyte_Motherboard_Controller.js` plugin and live device logs on this PC.

### 5.1 Device Discovery
- Enumerate HID devices via Windows `SetupDiGetClassDevs` + `HidD_GetAttributes` + `HidP_GetCaps` (or `hidapi` / direct Win32 `hid.dll`):
  - `VendorID == 0x048D`
  - `ProductID == 0x5702` (also support `0x8297` for compatibility)
  - `Usage == 0x00CC`
- Open handle with `CreateFileW` (`GENERIC_READ | GENERIC_WRITE`, `FILE_SHARE_READ | FILE_SHARE_WRITE`) — **no Admin required**.
- All commands use **64-byte HID Feature Reports** (`HidD_SetFeature` / `HidD_GetFeature`), zero-padded to 64 bytes, with Report ID `0xCC` at byte `0`.

### 5.2 Initialization Sequence
1. **Optional Config Read (diagnostics/firmware check):**
   - `SetFeature([0xCC, 0x60, 0...])`
   - `GetFeature([0xCC, 0...])` → reads 64-byte config table (firmware version at bytes `4..8`, ASCII description at bytes `12..40`, e.g. `IT5701-GIGABYTE V3.5.5.0`).
2. **Enable Direct Software Mode on ARGB Headers:**
   - `SetFeature([0xCC, 0x32, 0x03, 0...])` (`0x03 = 1 | 2` enables D_LED1 and D_LED2 direct mode).
3. **Set ARGB LED Count Ranges:**
   - Map LED count `n` to enum: `<=32 -> 0`, `<=64 -> 1`, `<=256 -> 2`, `<=512 -> 3`, `<=1024 -> 4`.
   - `mask = enum(ch1_leds) | (enum(ch2_leds) << 4)` (e.g. 60 & 60 → `0x11`).
   - `SetFeature([0xCC, 0x34, mask, 0...])`.

### 5.3 Setting Solid Color on 5V ARGB Headers (`0x58` and `0x59`)
- Channels: `0x58` = `5V ARGB Header 1` (`D_LED1`), `0x59` = `5V ARGB Header 2` (`D_LED2`).
- Apply brightness scaling (`0..=100%`) to `(R, G, B)`, then reorder bytes according to channel color order (default **`GRB`**).
- Stream in chunks of up to **19 LEDs (57 bytes)** per 64-byte Feature Report:
  - `packet[0] = 0xCC`
  - `packet[1] = channel` (`0x58` or `0x59`)
  - `packet[2] = (byte_offset & 0xFF) as u8` where `byte_offset = leds_sent * 3`
  - `packet[3] = (byte_offset >> 8) as u8`
  - `packet[4] = (leds_in_chunk * 3) as u8`
  - `packet[5..5 + byte_count]` = repeated `[c0, c1, c2]` for `leds_in_chunk` LEDs.
- No commit packet is required for ARGB direct mode.

### 5.4 Setting Solid Color on 12V RGB / Onboard Zones (`0x20`–`0x27`)
- Zones on B760M AORUS ELITE (matches SignalRGB's live `'Auto'` layout on this board; `0x28`/`0x29` are hardware-mode ARGB IDs and are intentionally never written):
  - 12V Headers: `0x21` (`12V Header 1`), `0x24` (`12V Header 2`) — default color order `RGB`.
  - Onboard LEDs: `0x20, 0x22, 0x23, 0x25, 0x26, 0x27` — default color order `BGR`.
- All 8 zones (`0x20`–`0x27`) are written together under the `12V / Placa` group (no per-zone enable mask needed in UI/config).
- For each of the 8 zones:
  - `packet[0x00] = 0xCC`
  - `packet[0x01] = zone_id`
  - `packet[0x02] = 1u8 << (zone_id - 0x20)`
  - `packet[0x0B] = 0x01` (Static mode)
  - `packet[0x0C] = 0x5A` (Hardware brightness 90; effective brightness is scaled in RGB bytes)
  - `packet[0x0D] = 0x00`
  - `packet[0x0E..0x11] = [c0, c1, c2]`
  - Send via `SetFeature`, then commit: `SetFeature([0xCC, 0x28, 0xFF, 0...])`.

### 5.5 Protocol Sequencing & Direct-Mode Hold Behavior (Assistant Call)
- **Apply order:** Always write the `0x20`–`0x27` static zones + `0x28 0xFF` commit **before** streaming ARGB Direct Mode packets (`0x58`, `0x59`), matching SignalRGB's proven `Render()` order on this board so `0x28 0xFF` cannot interfere with ARGB direct output.
- **No-polling hold:** The IT5701 latches the last Direct Mode frame buffer in MCU RAM indefinitely without requiring periodic packets (so idle CPU stays 0% with no timer). This will be verified on the live `IT5701-GIGABYTE V3.5.5.0` hardware in the first implementation step; if any firmware timeout were ever observed, a low-frequency (e.g., 5 s) `SetTimer` keep-alive would be added as a fallback.

---

## 6. User Experience & Interface

### 6.1 Window Layout (Compact Dark-Mode Win32 Window, ~360×470 px)
```text
+------------------------------------------+
| SmartRGB — Gigabyte B760M AORUS     [_ X]|
+------------------------------------------+
|  Status: Conectado (IT5701 v3.5.5.0)     |
|                                          |
|  [x] Sincronizar todos os headers        |
|  (quando desmarcado, exibe abas/seletor: |
|   [ARGB 1] [ARGB 2] [12V / Placa])       |
|                                          |
|  +----------------------------+  +----+  |
|  |                            |  | H  |  |
|  |     Quadrado S/V (HSV)     |  | u  |  |
|  |       (clique/arraste)     |  | e  |  |
|  |                            |  |    |  |
|  +----------------------------+  +----+  |
|                                          |
|  Cor: [■]  Hex: [#009BDE]   [Desligar]   |
|  Presets: [■][■][■][■][■][■][■][■]       |
|                                          |
|  Brilho:  [=============o-----]  75%     |
|                                          |
|  LEDs: ARGB1 [60 ]  ARGB2 [60 ]  [GRB v] |
|  [x] Iniciar com o Windows               |
+------------------------------------------+
```

### 6.2 Interaction & System Tray Behavior
- **Close button (`X`)** minimizes to the system tray instead of exiting (so wake-from-sleep re-application stays active).
- **Tray icon:**
  - Left-click / double-click: show/focus window.
  - Right-click menu: **Abrir**, **Ligar / Desligar LEDs**, presets rápidos (ex.: última cor / Branco / Azul / Vermelho / Verde / Roxo), **Sair**.
- **Single instance:** named Windows mutex (`Global\SmartRGB_SingleInstance_Mutex`); launching a second instance brings the existing window to the foreground.
- **Launch arguments (assistant call):**
  - `--minimized`: start silently in the system tray and immediately apply the saved color (used by Windows autostart).
- **Real-time feedback (assistant call):** dragging the color picker or brightness slider updates the hardware immediately, throttled to ~30 Hz (every ~33 ms) only while dragging, then drops back to 0% CPU when released.

### 6.3 Persistence & Autostart
- **Config file (assistant call):** `%APPDATA%\SmartRGB\config.ini` (simple `key=value` format with a tiny hand-rolled parser — keeps the binary minimal and avoids pulling `serde`/`toml` bloat).
  - Stores: `synced`, global color, per-header colors (`argb1`, `argb2`, `zones_12v`), `brightness`, `leds_on`, `argb1_led_count` (default `60`), `argb2_led_count` (default `60`), `argb_color_order` (default `GRB`), and 8 customizable color presets.
- **Autostart:** `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` entry `SmartRGB` pointing to `"<exe_path>" --minimized` (no Admin required).
- **Power resume:** Handle `WM_POWERBROADCAST` (`PBT_APMRESUMEAUTOMATIC` / `PBT_APMRESUMESUSPEND`) in the Win32 window procedure; wait ~1.5 s for USB HID re-enumeration, then re-initialize and re-apply the active color state.

---

## 7. Decisions Summary

### Decided by User
- Solid color only (no animations, no screen/audio sync).
- Synced by default + optional per-header control.
- Pure native Win32 in Rust (Approach 1) for minimal RAM.

### Calls Made by Assistant (for User Review)
- **Config format & location:** lightweight `config.ini` in `%APPDATA%\SmartRGB\config.ini` (avoids pulling `serde`/`toml` bloat if desired, or minimal parsing).
- **Default LED counts & color order:** `60` LEDs on ARGB Header 1, `60` LEDs on ARGB Header 2, `GRB` color order (matching current SignalRGB configuration detected in logs), all editable in the UI.
- **Startup behavior:** autostart launches with `--minimized` directly into the tray and applies the saved color silently.
- **Drag throttling:** ~33 ms throttle while dragging the color picker/slider so HID isn't flooded, 0% CPU when idle.
- **USB reconnect / resume delay:** 1.5 s retry/delay on `WM_POWERBROADCAST` resume + a manual "Reconectar" retry if the controller wasn't ready.
- **Shutdown color:** keep the current color when exiting SmartRGB unless the user explicitly clicks "Desligar LEDs" (does not force-black on app exit).

---

## 8. Left to the Builder
- Exact crate selection for Win32 bindings (`windows` vs `windows-sys`) and whether to call `hid.dll` directly via `windows-sys` (recommended for minimal binary/RAM) or via `hidapi`.
- Exact GDI double-buffering, dark-mode title bar (`DwmSetWindowAttribute` `DWMWA_USE_IMMERSIVE_DARK_MODE`), DPI awareness (`SetProcessDpiAwarenessContext`), and custom control painting details.
- Exact Rust module layout (e.g., `hid.rs`, `protocol.rs`, `config.rs`, `ui.rs`, `tray.rs`, `autostart.rs`, `main.rs`) and unit tests for packet encoding / color order / brightness math / config serialization.
