<div align="center">

<img src="./src/assets/logo.svg" width="120" alt="Fluffy" />

# Fluffy Launcher

**Лёгкий лаунчер Minecraft для Windows: сборки, моды, оптимизация и автообновление — в одном окне.**

[![Version](https://img.shields.io/badge/version-0.2.2-e9eff6?style=flat-square)](https://github.com/artemsagaten-coder/FluffyLaucher/releases)
[![License](https://img.shields.io/badge/license-MIT-22c55e?style=flat-square)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows-3b82f6?style=flat-square)](#установка)
[![Tauri](https://img.shields.io/badge/Tauri-2-ffc131?style=flat-square)](https://tauri.app)
[![Rust](https://img.shields.io/badge/Rust-lighty--launcher-orange?style=flat-square)](https://crates.io/crates/lighty-launcher)

[**Скачать**](https://github.com/artemsagaten-coder/FluffyLaucher/releases/latest) · [Обновления](UPDATES.md) · [Вход Microsoft](MICROSOFT_AUTH.md) · [Конфиденциальность](PRIVACY.md)

</div>

## Возможности

- 🎮 **Любые сборки Minecraft.** Vanilla, Fabric, Forge, NeoForge и Quilt. Java нужной версии скачивается сама.
- 📦 **Моды в два клика.** Поиск и установка с Modrinth и CurseForge, импорт модпаков `.mrpack`, проверка и установка обновлений, включение и отключение модов.
- ⚡ **Оптимизация (beta).** Вкладка «ПК» показывает железо и подбирает память для Java и флаги Aikar под ваш компьютер.
- ☁️ **Автообновление.** Fluffy сам проверяет новые версии в GitHub Releases и ставит их с проверкой подписи.
- 👤 **Два способа входа.** Offline-ник и вход через Microsoft по коду (пароль не нужен).
- 🛠 **Если что-то сломалось.** «Починить сборку», бэкап миров и «Что случилось?» — разбор краша простыми словами.
- 🎨 **Свой вид.** Тёмная и светлая темы, своя палитра, фоновое изображение, настройка прозрачности.
- 💬 **Discord Rich Presence.** Показывает в Discord, что вы играете во Fluffy, и в какую сборку.
- 🌐 **Сервер Fluffy Vanilla.** Вкладка «Сервер» с кнопкой перехода в Discord.

## Установка

Готовые сборки лежат в разделе [**Releases**](https://github.com/artemsagaten-coder/FluffyLaucher/releases/latest).

1. Скачайте `Fluffy_0.2.2_x64-setup.exe` и запустите.
2. Windows покажет окно SmartScreen («Неизвестный издатель») — так бывает у программ без платной подписи кода. Нажмите **«Подробнее» → «Выполнить в любом случае»**.
3. Установите и откройте Fluffy. Обновления дальше приходят сами.

Требования: Windows 10/11 (x64), WebView2 (в Windows 11 уже есть). Портативный вариант — `Fluffy.exe`, установка не нужна.

Данные хранятся в `%APPDATA%\Fluffy\`: настройки, сборки, общий кэш игры и Java. Пароли не сохраняются.

## Сборка из исходников

Нужны «Desktop development with C++» из Visual Studio Build Tools, [Rust](https://rustup.rs) (свежий stable: lighty-launcher 26.11 требует Rust 1.98+) и Tauri CLI:

```powershell
cargo install tauri-cli --version "^2" --locked
cargo tauri dev      # запуск с горячей перезагрузкой UI
cargo tauri build    # релизная сборка: exe и установщик
```

Подписанная сборка для автообновлений:

```powershell
$env:TAURI_SIGNING_PRIVATE_KEY = "C:\Users\<вы>\.tauri\fluffy.key"
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""
cargo tauri build
```

Подробнее — в [UPDATES.md](UPDATES.md).

## Документация

- [UPDATES.md](UPDATES.md) — как работает автообновление и как выпускать новые версии.
- [MICROSOFT_AUTH.md](MICROSOFT_AUTH.md) — вход через Microsoft и свой Client ID.
- [DISCORD_RPC.md](DISCORD_RPC.md) — Discord-статус.
- [PRIVACY.md](PRIVACY.md) — политика конфиденциальности.

## Структура

```
fluffy/
├─ src/                  — интерфейс: HTML, CSS, JS (без сборщика)
└─ src-tauri/src/        — бэкенд на Rust: команды, запуск игры, моды, Discord
```

## Лицензия

Fluffy распространяется по лицензии [MIT](LICENSE).

Fluffy не связан с Mojang Studios и Microsoft. Minecraft — торговая марка Mojang Studios.
