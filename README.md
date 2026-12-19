# Glowbe

<p align="center">
  <a href="https://www.youtube.com/playlist?list=PLaepnv5k-lJI">
    <img src="./docs/images/glowbe-hero.png" alt="Glowbe — desktop LED spherical display" width="100%" />
  </a>
</p>

<p align="center">YouTube playlist: <a href="https://www.youtube.com/playlist?list=PLaepnv5k-lJI">Glowbe</a></p>

## 目次

- [What is Glowbe?](#what-is-glowbe)
- [制作動機](#制作動機)
- [制作手順](#制作手順)
- [機能](#機能)
  - [リアルタイム制御](#リアルタイム制御)
  - [モード](#モード)
  - [Chain profile エディタ](#chain-profile-エディタ)
- [技術仕様](#技術仕様)
  - [システム構成](#システム構成)
- [リポジトリ構成](#リポジトリ構成)
- [ドキュメント](#ドキュメント)
- [制作者](#制作者)
- [セキュリティ](#セキュリティ)
- [ライセンス](#ライセンス)
- [コントリビューション](#コントリビューション)
- [寄付](#寄付)
- [English](#what-is-glowbe-1)

---

## What is Glowbe?

**Glowbe**は、**glow する globe** — 卓上の球体 LED ディスプレイです。
近未来的インテリア、卓上に佇む相棒のようなデバイスを目指しています。

制作者の [yutar0xff (X @yutar0xff)](https://x.com/yutar0xff) はソフトウェア・ハードウェアともに素人です。各種 AI を利用しており、内容を十分に検証できていない部分があります。**自己責任でご利用ください。**

常日頃、私自身が様々なオープンソースプロジェクトの恩恵を受けているため、本プロジェクトもオープンソース化してみました。**ぜひフィードバックや改良してみたよという報告を心待ちにしております！** 使い方の質問なども気兼ねなくお尋ねください。

## 制作動機

- 卓上に相棒みたいなのがいたらいいな
- モノづくりしてます感のある DIY インテリアみたいなのがあったらいいな
- 就職先の電子部品メーカーの製品を使った何かを作ってみたい

## 制作手順

以下の記事にて写真付きで解説しています。質問等は気兼ねなくお尋ねください！

[![卓上球体ディスプレイ "Glowbe" 制作記 — Zenn](./docs/images/zenn-hero.png)](https://zenn.dev/yutar0xff/articles/5795aef5f19e7f)

https://zenn.dev/yutar0xff/articles/5795aef5f19e7f

## 機能

### リアルタイム & AI エージェント制御 (Glowbe v2)

- **MCP ネイティブ統合 (`POST /mcp` / stdio)**: Claude・Antigravity・Cursor などの AI エージェントから直接、感情表現・思考状態・シェーダー生成・キャンバス描画・スナップショット PNG による視覚自己検証が可能（[`docs/MCP.md`](docs/MCP.md)）。
- **パラメトリック SDF Agent アバター**: 15 種類の連続感情表現、10 パレット（無背景パレット含む）、2 次バネ物理、視線追従（Eye-lead / Head-follow）、自律モーション（Living Idle）、瞬き・呼吸・SignalBus 連動リップシンクに対応（[`docs/AVATAR.md`](docs/AVATAR.md)）。
- **Spherical Shader DSL (`L2 Code-as-Light`)**: Rust 内蔵の安全なバイトコード VM による 3D 球面シェーダー実行＋6 種の組み込みプリセット（[`docs/SHADER_DSL.md`](docs/SHADER_DSL.md)）。
- **非排他レイヤーコンポジタ & クイック FX / Cue**: 複数の表現（Solid / Gradient / Avatar / Shader / Canvas / Text / Clip / AudioViz / Stream / FX）を Z 順 Linear RGB で同時合成。
- **外部連携**: REST `/v2/*`, WebSocket `/v2/ws` (`JSON-RPC 2.0` + `GB2B` バイナリ), OSC (`:9000`), ローカル UDP ストリーム (`:49160`), `glowbe-ctl` CLI（[`protocol/control-v2.md`](protocol/control-v2.md)）。
- **Glowbe Studio v2（Web UI）**: 60fps ライブ 3D 球面ビューポート、Persona & AI・Layers & Cues・Shader Lab・Canvas & Media・Devices タブ、クリップ管理、Chain Profile エディタを搭載。

### Chain profile エディタ

複雑となるLEDの配線やレイアウトをエディタ上で簡単に編集できます。実機を組み立てた後、LEDの座標を手動で入力する必要はありません。

## 技術仕様

試作機の **15panels**（`icosahedron-15`、225 LED）版と本番機の **60panels**（`geodesic-2v-60`、1260 LED）の2つのバリエーションに加え、物理デバイスなしでも動作する **Virtual** 球体デバイスに対応しています。

### システム構成

```
AI Agents (MCP) / CLI (`glowbe-ctl`) / OSC / UDP ──┐
                                                  ▼
[Browser] Glowbe Studio v2 ── /v2 (HTTP/WS/GB2B) ─► glowbe-runtime (Rust)
                                                        │ Wire v2 (UDP :49152 / :49153)
                                                        ▼
                                                 Glowbe 本体 (ESP32) / Virtual Sphere
```

- **Glowbe Studio v2** は Vite + React + R3F、**Runtime** は Rust で実装しています。
- ソフトウェア（Runtime + CLI + Web UI）、ESP32 ファームウェア v2、基板・筐体データすべてをこのリポジトリで公開しています。

## リポジトリ構成

| パス | 内容 |
|------|------|
| [`runtime/`](runtime/) | 常駐サーバ（フレーム合成・UDP 送信・HTTP/WS API） |
| [`web/`](web/) | Glowbe Studio（Vite + React） |
| [`firmware/esp32/`](firmware/esp32/) | ESP32 ファーム（PlatformIO） |
| [`packages/core/`](packages/core/) | `@glowbe/core` — 幾何・LED レイアウト |
| [`config/layouts/`](config/layouts/) | レイアウト定義（`glowbe-layout` v1） |
| [`hardware/`](hardware/) | 基板（EasyEDA `.eprj`）・3D プリント |
| [`protocol/`](protocol/) | UDP・REST・レイアウト仕様 |
| [`docs/`](docs/) | 設計・セットアップ・ベンチ等 |

## ドキュメント

| ドキュメント | 内容 |
|-------------|------|
| [はじめに](docs/GETTING_STARTED.md) | ビルド・フラッシュ・起動 |
| [アーキテクチャ](docs/ARCHITECTURE.md) | Glowbe v2 システム設計 |
| [機能一覧](docs/STATUS.md) | コンポーネントと機能概要 |
| [MCP 連携](docs/MCP.md) | AI エージェント向け MCP サーバ・ツール仕様 |
| [アバター & AI 表現](docs/AVATAR.md) | Agent SDF 表情・AI 状態 |
| [Shader DSL](docs/SHADER_DSL.md) | 球面シェーダー言語・プリセット |
| [制御プロトコル v2](protocol/control-v2.md) | REST / WS (`GB2B`) / OSC / CLI |
| [Wire プロトコル v2](protocol/wire-v2.md) | ESP32 バイナリ UDP 仕様・センサ拡張 |
| [開発メモ](docs/DEV.md) | ローカル開発の注意 |
| [環境変数](docs/ENV.md) | Web / デプロイ設定 |
| [ハードウェア](hardware/README.md) | PCB・3D プリント |

## 制作者

**yutar0xff** (ユータロー)と申します。

- X: [@yutar0xff](https://x.com/yutar0xff)
- Website: [yutar0xff.com](https://yutar0xff.com)

## セキュリティ

同一 LAN 内の信頼できるネットワーク向けです。HTTP / WebSocket / UDP に認証はありません。インターネットに公開しないでください。

## ハードウェアの安全（制作する場合）

Glowbe を自作・改造する場合は、**電源・配線・発熱**のリスクを理解したうえで、**自己責任**で行ってください。

- 1260 LED 級の構成では、理論上 **20 A 近い電流**が流れ得ます。適切な電源容量・配線・電流分散が必要です。
- 本リポジトリのファームウェアは **最大消費電流の上限**（既定 3.2 A、`GLOWBE_MAX_CURRENT_MA`）を設けていますが、**安全性を保証するものではありません**。
- 配線・はんだ・基板設計は作者の素人作業です。制作前に [Zenn 制作記の「設計時に考慮したこと・しきれなかったこと」](https://zenn.dev/yutar0xff/articles/5795aef5f19e7f#設計時に考慮したこと・しきれなかったこと必読) を必ず読んでください。

詳細: [`hardware/README.md`](hardware/README.md#safety--electrical-hazards)

## ライセンス

あまり詳しくないので、一旦は以下で公開します。ライセンスについてご相談等ありましたら、お気軽にお問い合わせください。

| 対象 | ライセンス |
|------|------------|
| ソフトウェア | [MIT](LICENSE) |
| ハードウェア（`hardware/`） | [CERN-OHL-P-2.0](LICENSE.hardware) |

詳細: [LICENSES.md](LICENSES.md)

## コントリビューション

Issue や Pull Request、フィードバックを歓迎します。使ってみた感想や改良報告もお待ちしています。

## 寄付

[![GitHub Sponsors](https://img.shields.io/static/v1?label=Sponsor&message=%E2%9D%A4&logo=GitHub&color=ea4aaa)](https://github.com/sponsors/yutar0xff)
[![ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/yutar0xff)

Ko-fiやGitHub Sponsorsもはじめてみました（小声）
現在は修士論文に追われ、来年からは社会人なのもあり、今後の開発を保証はできないのですが、確実にモチベーションにはなると思います、、！

---

## Table of contents

- [What is Glowbe?](#what-is-glowbe-1)
- [Why I built it](#why-i-built-it)
- [Build guide](#build-guide)
- [Features](#features)
  - [Real-time control](#real-time-control)
  - [Modes](#modes)
  - [Chain profile editor](#chain-profile-editor)
- [Technical specs](#technical-specs)
  - [System architecture](#system-architecture)
- [Repository layout](#repository-layout)
- [Documentation](#documentation)
- [Author](#author)
- [Security](#security)
- [License](#license)
- [Contributing](#contributing)
- [Donations](#donations)

## What is Glowbe?

**Glowbe** is a **glowing globe** — a desktop LED spherical display.
I'm aiming for a futuristic interior piece and a little companion on your desk.

I'm [yutar0xff (X @yutar0xff)](https://x.com/yutar0xff), the creator. Both software and hardware are hobby work. I use various AI tools, and some content has not been fully verified. **Use at your own risk.**

I benefit from open source projects every day, so I open-sourced this one too. **I'd love your feedback or reports that you tried improving it!** Feel free to ask questions about how to use it.

## Why I built it

- I wanted a little companion on my desk
- I wanted DIY-style decor that feels handmade
- I wanted to build something using products from the electronic-components maker I will join

## Build guide

Step-by-step build notes with photos are in this article. Questions welcome!

[![Build guide: desktop LED spherical display "Glowbe" — Zenn](./docs/images/zenn-hero.png)](https://zenn.dev/yutar0xff/articles/5795aef5f19e7f)

https://zenn.dev/yutar0xff/articles/5795aef5f19e7f

## Features

### Real-time & AI-Native Control (Glowbe v2)

- **Native MCP Server (`POST /mcp` / stdio)**: AI agents (Claude, Antigravity, Cursor) can directly drive expressions, agent states, shaders, spherical vector canvases, and inspect visual output via `glowbe_get_snapshot` PNGs ([`docs/MCP.md`](docs/MCP.md)).
- **Parametric SDF Agent Avatar**: 15 continuous facial emotions, 10 palettes (including no-background modes), 2nd-order spring physics, eye-lead / head-follow gaze, Living Idle motion, autonomous blinking/breathing, and SignalBus viseme lip-sync ([`docs/AVATAR.md`](docs/AVATAR.md)).
- **Spherical Shader DSL (`L2 Code-as-Light`)**: Embedded pure-Rust safe bytecode VM for seamless 3D spherical shaders with 6 built-in presets ([`docs/SHADER_DSL.md`](docs/SHADER_DSL.md)).
- **Non-Exclusive Z-Order Compositor**: Blend `solid`, `gradient`, `avatar`, `shader`, `canvas`, `text`, `clip`, `audioViz`, `stream`, and `fx` layers concurrently in Linear RGB.
- **Open Interfaces**: REST `/v2/*`, WebSocket `/v2/ws` (`JSON-RPC 2.0` + `GB2B` binary), OSC (`:9000`), UDP Ingest (`:49160`), and `glowbe-ctl` CLI ([`protocol/control-v2.md`](protocol/control-v2.md)).
- **Glowbe Studio v2 (Web UI)**: Live 60fps `GB2B` 3D sphere viewport, tap-to-FX / tap-to-lookAt, non-exclusive Persona / Layers / Shader Lab / Canvas & Media / Devices tabs, Clip manager, and Chain Profile editor.

### Chain profile editor

Edit complex LED wiring and layout in the editor. After assembling the hardware, you don't need to enter LED coordinates by hand.

## Technical specs

Two hardware variants—prototype **15panels** (`icosahedron-15`, 225 LEDs) and production **60panels** (`geodesic-2v-60`, 1260 LEDs)—plus headless **Virtual** sphere devices for local development and AI simulation.

### System architecture

```
AI Agents (MCP) / CLI (`glowbe-ctl`) / OSC / UDP ──┐
                                                  ▼
[Browser] Glowbe Studio v2 ── /v2 (HTTP/WS/GB2B) ─► glowbe-runtime (Rust)
                                                        │ Wire v2 (UDP :49152 / :49153)
                                                        ▼
                                                 Glowbe unit (ESP32) / Virtual Sphere
```

**Glowbe Studio v2** is built with Vite + React + R3F; **Runtime** and `glowbe-ctl` are built in Rust.
All software (Runtime + CLI + Web UI), ESP32 firmware v2, and PCB / enclosure data are published in this repository.

## Repository layout

| Path | Contents |
|------|----------|
| [`runtime/`](runtime/) | Daemon (frame synthesis, UDP, HTTP/WS API) |
| [`web/`](web/) | Glowbe Studio (Vite + React) |
| [`firmware/esp32/`](firmware/esp32/) | ESP32 firmware (PlatformIO) |
| [`packages/core/`](packages/core/) | `@glowbe/core` — geometry & LED layout |
| [`config/layouts/`](config/layouts/) | Layout definitions (`glowbe-layout` v1) |
| [`hardware/`](hardware/) | PCB (EasyEDA `.eprj`) & 3D print files |
| [`protocol/`](protocol/) | UDP, REST, and layout specs |
| [`docs/`](docs/) | Design, setup, benchmarks, etc. |

## Documentation

| Document | Contents |
|----------|----------|
| [Getting started](docs/GETTING_STARTED.md) | Build, flash, and run |
| [Architecture](docs/ARCHITECTURE.md) | Glowbe v2 system design |
| [Status & Features](docs/STATUS.md) | Component & feature summary |
| [MCP Guide](docs/MCP.md) | AI agent MCP server & tools |
| [Avatar & AI State](docs/AVATAR.md) | Agent SDF expressions & states |
| [Shader DSL](docs/SHADER_DSL.md) | Spherical shader syntax & presets |
| [Control Protocol v2](protocol/control-v2.md) | REST / WS (`GB2B`) / OSC / CLI |
| [Wire Protocol v2](protocol/wire-v2.md) | ESP32 binary UDP & sensor extension |
| [Development notes](docs/DEV.md) | Local dev tips |
| [Environment variables](docs/ENV.md) | Web / deploy config |
| [Hardware](hardware/README.md) | PCB & 3D print |

## Author

I'm **yutar0xff** (Yutaro).

- X: [@yutar0xff](https://x.com/yutar0xff)
- Website: [yutar0xff.com](https://yutar0xff.com)

## Security

Intended for a trusted LAN. HTTP, WebSocket, and UDP have no authentication. Do not expose to the internet.

## Hardware safety (if you build one)

If you build or modify a Glowbe unit, understand **power, wiring, and heat** risks and proceed **at your own risk**.

- A 1260-LED rig can draw **up to ~20 A** in theory. You need an adequate supply, wiring, and current distribution.
- Firmware sets a **maximum current cap** (default 3.2 A, `GLOWBE_MAX_CURRENT_MA`), but this **does not guarantee safety**.
- Wiring, soldering, and PCB choices are hobby work by the author. Before building, read the [Zenn build guide — design trade-offs & limitations](https://zenn.dev/yutar0xff/articles/5795aef5f19e7f#設計時に考慮したこと・しきれなかったこと必読).

Details: [`hardware/README.md`](hardware/README.md#safety--electrical-hazards)

## License

I'm not very familiar with licensing, so for now I'm publishing under the following. If you have questions or want to discuss licensing, feel free to reach out.

| Scope | License |
|-------|---------|
| Software | [MIT](LICENSE) |
| Hardware (`hardware/`) | [CERN-OHL-P-2.0](LICENSE.hardware) |

See [LICENSES.md](LICENSES.md).

## Contributing

Issues, pull requests, and feedback are welcome. We'd also love to hear how you used it or what you improved.

## Donations

[![GitHub Sponsors](https://img.shields.io/static/v1?label=Sponsor&message=%E2%9D%A4&logo=GitHub&color=ea4aaa)](https://github.com/sponsors/yutar0xff)
[![ko-fi](https://ko-fi.com/img/githubbutton_sm.svg)](https://ko-fi.com/yutar0xff)

I just started Ko-fi and GitHub Sponsors (quietly). I'm swamped with my master's thesis right now, and I'll be working full-time starting next year, so I can't promise continued development—but support would definitely be motivating!
