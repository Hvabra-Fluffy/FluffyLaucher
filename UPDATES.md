# Автообновление Fluffy

Лаунчер сам проверяет обновления при запуске (Настройки → Обновление Fluffy).
Если вышла новая версия, Fluffy показывает уведомление и кнопку «Установить обновление»:
скачивает установщик, проверяет подпись и запускает его. Установщик сам закрывает
старую версию и открывает новую. Данные и сборки сохраняются.

## Что уже готово

- Плагин `tauri-plugin-updater` подключён.
- Подпись обновлений включена (`bundle.createUpdaterArtifacts: true`).
- Пара ключей создана. Публичный ключ уже в `src-tauri/tauri.conf.json` (`plugins.updater.pubkey`).
- Приватный ключ: `C:\Users\admin\.tauri\fluffy.key` (без пароля).

**Важно:** приватный ключ — главный секрет. Кто его получит, тот сможет подсунуть
пользователям Fluffy любое обновление. Храните его в надёжном месте (флешка, менеджер
паролей) и не кладите в проект и в git. Если потерять ключ, уже установленные Fluffy
не смогут принимать новые обновления — придётся выпускать новую версию с новым ключом.

## Где лежат обновления

Публичный репозиторий: https://github.com/artemsagaten-coder/FluffyLaucher

Адрес встроен в программу (`plugins.updater.endpoints` в `src-tauri/tauri.conf.json`):
`https://github.com/artemsagaten-coder/FluffyLaucher/releases/latest/download/latest.json`

В каждый релиз GitHub нужно прикрепить три файла: установщик, `.sig` и `latest.json`.
Тег релиза — `v<версия>`, например `v0.2.0`.

## Как выпустить новую версию

1. Поднимите версию в двух файлах:
   - `src-tauri/tauri.conf.json` → `"version": "0.2.1"`;
   - `src-tauri/Cargo.toml` → `version = "0.2.1"`.
2. Соберите подписанный установщик (PowerShell):

   ```powershell
   $env:TAURI_SIGNING_PRIVATE_KEY = "C:\Users\admin\.tauri\fluffy.key"
   $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""
   cargo tauri build
   ```

   В `src-tauri\target\release\bundle\nsis\` появятся:
   - `Fluffy_0.2.1_x64-setup.exe` — установщик;
   - `Fluffy_0.2.1_x64-setup.exe.sig` — его подпись.
3. Создайте `latest.json` такого вида:

   ```json
   {
     "version": "0.2.1",
     "notes": "Что нового в этой версии",
     "pub_date": "2026-12-15T12:00:00Z",
     "platforms": {
       "windows-x86_64": {
         "signature": "ВСТАВИТЬ_СОДЕРЖИМОЕ_ФАЙЛА_SIG",
         "url": "https://github.com/artemsagaten-coder/FluffyLaucher/releases/download/v0.2.1/Fluffy_0.2.1_x64-setup.exe"
       }
     }
   }
   ```

   `signature` — весь текст из файла `.sig` (одна строка).
4. Создайте на GitHub релиз с тегом `v0.2.1` и прикрепите к нему три файла:
   установщик, `.sig` и `latest.json`.
5. Готово. Пользователи со старой версией получат уведомление при следующем запуске.

## Проверка

- «Настройки → Обновление Fluffy → Проверить обновления Fluffy» — должно написать
  «Обновлений нет», если версия последняя, или предложить новую.
- Для настоящей проверки нужны две версии: выложите 0.2.1 и откройте старую 0.2.0.
- Сборка без подписи обновлений (без переменной `TAURI_SIGNING_PRIVATE_KEY`) не даёт
  `.sig`, и такой установщик не примут старые версии.
