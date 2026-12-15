# Вход через официальный аккаунт Minecraft (Microsoft)

Статус: реализовано. Вход идёт через Device Code Flow (lighty-auth).
Client ID задаётся в Настройки → Аккаунт → «Client ID Azure AD».
Если поле пустое, используется встроенный Client ID от Prism
(`c36a9fb6-4f2a-41ff-90bd-ae7cc92031eb`).

Решение для публичного выпуска: оставляем встроенный ID от Prism.
Свой Client ID через Azure Portal из России не получить: России нет
в списке стран регистрации, российские карты не принимаются.
Поле «Client ID Azure AD» в настройках остаётся для тех, у кого свой ID.

## Что нужно для своего Client ID (необязательно)

1. Аккаунт Microsoft (подойдёт обычный личный, платить не нужно).
2. Своё приложение в Azure Portal (public client, без секрета).
3. Одобрение Mojang для вызова Minecraft Services. Без него вход
   доходит до Xbox-токена и падает на последнем шаге с ошибкой 403
   «Invalid app registration».

## Шаги регистрации своего приложения

1. Откройте https://portal.azure.com и войдите своим аккаунтом Microsoft.
2. Перейдите в Microsoft Entra ID → App registrations → New registration.
   - Name: `Fluffy`.
   - Supported account types: **Personal Microsoft accounts only**.
   - Redirect URI: оставьте пустым. Если форма требует — выберите
     Public client/native (mobile & desktop) и укажите `http://localhost`.
3. Нажмите Register и скопируйте **Application (client) ID** (вид
   `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`).
4. Откройте Authentication → Advanced settings → **Allow public client flows** →
   Yes, затем Save.
5. Сертификаты и секреты не создавайте: приложению Fluffy они не нужны.
6. Подайте заявку Mojang: https://aka.ms/mce-reviewappid
   Укажите Client ID, название Fluffy, ссылку на проект (например, Discord
   или сайт) и короткое описание: лаунчер Minecraft для входа в игру.
   Одобрение занимает от нескольких дней; оно выдаётся на Client ID,
   а не на сборку.
7. Вставьте Client ID в Fluffy → Настройки → Аккаунт → «Client ID Azure AD».
   Или впишите его в константу `DEFAULT_CLIENT_ID` в `src-tauri/src/main.rs`
   и пересоберите exe, чтобы Client ID стал встроенным.

## Как это работает в Fluffy

- `microsoft_login` в `src-tauri/src/main.rs` создаёт `MicrosoftAuth::new(client_id)`.
- `auth.set_device_code_callback(...)` шлёт код и ссылку в окно (событие `fluffy://ms-code`).
- Код показывается в окне, ссылка сразу открывается в браузере.
- `authenticate(...)` получает Xbox- и Minecraft-токены, профиль сохраняется
  как аккаунт `kind: "microsoft"`.
- При запуске игры lighty использует этот профиль. Пароль нигде не хранится.
- Если Client ID не одобрен Mojang, Fluffy покажет подсказку со ссылкой на заявку.

## Важно

- В публичном выпуске используется встроенный ID от Prism.
  Свой ID нужен, только если Prism ID перестанет работать.
- Client ID не секретен для public client, но всё равно не публикуйте его без нужды.
- Refresh token храните в защищённом хранилище (keyring), не в `fluffy.json`.
