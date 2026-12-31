<p align="center">
  <img src="docs/icon.png" width="128" height="128" alt="Иконка Tofu">
</p>

<h1 align="center">Tofu</h1>

<p align="center">
  Парсер видео YouTube для внешних плееров на Android и iOS.<br>
  Находит ролик, достаёт из него потоки и отдаёт их в плеер, который вам по душе.
</p>

<p align="center">
  <a href="https://github.com/vilefex/tofu/actions/workflows/ci.yml"><img src="https://github.com/vilefex/tofu/actions/workflows/ci.yml/badge.svg" alt="CI"></a>
  <img src="https://img.shields.io/badge/Android-8.0%2B-3DDC84?logo=android&logoColor=white" alt="Android 8.0+">
  <img src="https://img.shields.io/badge/iOS-15%2B-black?logo=apple" alt="iOS 15+">
  <img src="https://img.shields.io/badge/core-Rust-000000?logo=rust" alt="Ядро на Rust">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="Лицензия MIT"></a>
</p>

<p align="center">
  <a href="README.md">English</a> · <b>Русский</b>
</p>

<p align="center">
  <a href="#-возможности">Возможности</a> ·
  <a href="#-как-это-работает">Как это работает</a> ·
  <a href="#-плееры">Плееры</a> ·
  <a href="#-установка">Установка</a> ·
  <a href="#-сборка-из-исходников">Сборка</a> ·
  <a href="#-документация">Документация</a>
</p>

---

Своего плеера в Tofu нет. Приложение разбирает страницы YouTube, превращает их в обычные ссылки на
потоки и плейлисты и передаёт дальше. Без WebView, ключей Google API и аккаунта.

## ✨ Возможности

| | |
|---|---|
| 🔎 **Поиск** | Видео, каналы и плейлисты с подсказками и подгрузкой при прокрутке |
| 🔗 **Ссылки** | Видео, Shorts, трансляции, каналы, `@handle` и плейлисты: вставить или «поделиться» |
| 🎞 **Потоки** | Все качества и аудиодорожки одной локальной HLS-ссылкой, отдельный поток или манифест YouTube |
| 🎬 **Плееры** | В одно касание в mpv-android, VLC, Outplayer, Infuse и другие |
| ⬇️ **Загрузки** | Видео, аудиодорожки, субтитры (SRT/VTT), обложка и описание; параллельно и с докачкой |
| 🧵 **Склейка** | Видео и звук в один MP4 встроенным муксером на Rust, без ffmpeg |
| 🌍 **Язык** | Интерфейс на русском или английском; язык и страна контента настраиваются |

## 🔗 Как это работает

```text
 ссылка или поиск  ──▶  ядро на Rust (парсер)  ──▶  плейлист на 127.0.0.1  ──▶  ваш плеер
                          │                          или прямая ссылка
                          └──▶  менеджер загрузок  ──▶  файлы на устройстве
```

Высокие качества YouTube отдаёт раздельно: видео одним файлом, звук другим. Tofu читает индекс каждого
и собирает HLS-плейлист из диапазонов байтов, поэтому плеер видит всё сразу.

## 🎬 Плееры

| Платформа | Плееры |
|---|---|
| 🤖 **Android** | mpv-android · VLC · MX Player · Just Player · любые приложения, принимающие `video/*` |
| 🍏 **iOS** | Outplayer · VLC · nPlayer · Infuse · SenPlayer · VidHub · Fileball · iPlay · SVPlayer · Tracy |

На iOS ссылку можно также скопировать или отправить через «Поделиться».

## 📲 Установка

Файлы лежат в [релизах](https://github.com/vilefex/tofu/releases) (выходят по каждому тегу `v*`):

| Файл | Как установить |
|---|---|
| `tofu-universal.apk` | Откройте на телефоне и разрешите установку из этого источника |
| `tofu.ipa` | Через AltStore, SideStore, Sideloadly или TrollStore |
| `SHA256SUMS` | Контрольные суммы обоих файлов |

Если релиза ещё нет, [соберите из исходников](#-сборка-из-исходников) или возьмите артефакты из
[запуска CI](https://github.com/vilefex/tofu/actions).

> Без секретов подписи Apple IPA **не подписан**.

## 🛠 Сборка из исходников

Нужен [rustup](https://rustup.rs). Для Android: JDK 17, Android SDK с NDK 27 и Gradle 8.10.
Для iOS: macOS, Xcode и XcodeGen.

```bash
cargo test --workspace                            # ядро, на любой ОС
scripts/build-android.sh                          # dist/tofu-universal.apk
scripts/build-ios.sh && scripts/package-ipa.sh    # dist/tofu.ipa
```

## 📚 Документация (на английском)

[Возможности](docs/FEATURES.md) · [Плееры](docs/PLAYERS.md) · [Архитектура](docs/ARCHITECTURE.md) ·
[Сборка и релизы](docs/BUILDING.md) · [Решение проблем](docs/TROUBLESHOOTING.md)

## ⚖️ Лицензия

[MIT](LICENSE) © 2026 vilefex. Tofu — независимый проект, не связанный с YouTube и Google. Скачивайте
только то, на что у вас есть права, и соблюдайте правила YouTube.
