# SeleneCompletions

[По-русски](#по-русски)

Type `lp group ` in the console of a running Paper or Purpur server with LuckPerms.
Choose **Server suggestions** or press Ctrl+Shift+Space. LuckPerms can suggest
a group such as `default`. Tab inserts the selection. Asking for suggestions
does not run the command.

**Auto-suggest** is off by default. Turn it on in one server's console to get
suggestions after a short pause in typing. Selene remembers this choice for
that server on this device. Both modes send the text before the cursor to the
server and its plugins. Only use trusted plugins. Switch off automatic requests
before typing private information. Local suggestions keep working without the plugin.

### Installation

- Launcher builds with the plugin include it by default when creating a **new**
  server on a [tested build of Paper or Purpur](../../crates/selene-core/src/server/completions/bundle.rs).
  Clear the checkbox when creating a server or turn off **Install the suggestions
  plugin** in Settings → General. Imports and existing servers are left alone.
- In an existing compatible server's console, turn on **Auto-suggest** to install
  a missing plugin or enable a disabled copy matching the bundled file. Confirm
  the action in the dialog. For a running server, you can defer this to the next
  start from Selene or cancel by turning the switch off. Selene never restarts it
  for you. Tested experimental builds require an explicit choice.
- For a manual installation, stop the server. Place the [built JAR](../../CONTRIBUTING.md#paper-console)
  at `plugins/SeleneCompletions.jar` and start the server from Selene. Remove
  or disable the JAR while stopped to disconnect it. Selene won't reinstall it on restart.
- The plugin has been tested on 50 stable Paper builds from 1.7.10 to 26.3 and
  43 Purpur builds from 1.14.1 to 26.4.1. Purpur 26.4 build 2667 and 26.4.1 build
  2668 are experimental, so install the plugin from the console. On Paper 1.7.10
  it only completes plugin command arguments. On other tested builds it also
  looks up command names. Results depend on what each plugin offers to the console.
  When a server offers no matches, as with `gamemode s` on 1.14.1, Selene keeps
  the local suggestions.

Launch the server from Selene. The plugin stays idle without a connection to
the launcher. It does not change in-game chat.

## По-русски

В консоли запущенного Paper или Purpur с LuckPerms набери `lp group ` с пробелом на конце.
Нажми **Подсказки сервера** или Ctrl+Shift+Пробел. LuckPerms предложит названия
групп, например `default`. Tab вставит выбранный вариант. Запрос подсказок
не выполняет команду.

**Автоподсказки** по умолчанию выключены. Включи их в консоли нужного сервера,
чтобы получать варианты после короткой паузы при наборе. Selene запомнит выбор
для этого сервера на этом устройстве. В обоих режимах сервер и его плагины получают
текст до курсора. Используй только плагины, которым доверяешь. Отключай
автоподсказки перед вводом личных данных. Локальные подсказки работают и без плагина.

### Установка

- Если плагин входит в сборку лаунчера, Selene по умолчанию добавляет его на
  **новые** серверы с [проверенной сборкой Paper или Purpur](../../crates/selene-core/src/server/completions/bundle.rs).
  Сними галочку при создании сервера или отключи **Устанавливать плагин подсказок**
  в разделе «Настройки → Основные». Существующие и импортируемые серверы не меняются.
- В консоли совместимого сервера включи **Автоподсказки**. Если плагина нет,
  появится предложение установить его. Отключённую копию можно включить здесь же,
  если она совпадает с файлом в лаунчере. На работающем сервере действие можно
  отложить до следующего запуска через Selene. Для отмены сними галочку.
  Лаунчер сам не перезапускает сервер. На проверенных экспериментальных сборках
  установка доступна только по запросу.
- Для ручной установки останови сервер. Помести [собранный JAR](../../CONTRIBUTING.md#paper-console)
  в `plugins/SeleneCompletions.jar` и запусти сервер через Selene. Отключить или
  удалить плагин можно при остановленном сервере. При перезапуске он не вернётся.
- Проверены 50 стабильных сборок Paper от 1.7.10 до 26.3 и 43 сборки Purpur
  от 1.14.1 до 26.4.1. Для экспериментальных Purpur 26.4 (2667) и 26.4.1 (2668)
  установка доступна из консоли сервера. На Paper 1.7.10 плагин подсказывает
  аргументы команд других плагинов. На остальных проверенных версиях он также
  подсказывает названия команд. Набор вариантов зависит от поддержки консоли
  в каждом плагине. Если сервер не предложил вариантов, как для `gamemode s`
  на 1.14.1, Selene оставит локальные подсказки.

Запускай сервер из Selene. Без подключения к лаунчеру плагин бездействует.
Игровой чат он не меняет.
