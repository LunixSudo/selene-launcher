# SeleneCompletions

[По-русски](#по-русски)

This optional plugin asks the running Paper server and its plugins for console
suggestions. It has been tested with Paper 1.21.4 build 232 and LuckPerms.
The launcher’s regular Tab suggestions work without it.

1. [Build the plugin](../../CONTRIBUTING.md#paper-console) or use the JAR that
   came with your copy of Selene.
2. Open the local Paper server folder from Selene. Stop the server before adding
   `plugins/SeleneCompletions.jar`. Keep this exact filename.
3. Start the server from Selene. In its console, enter `gamemode s`. Click
   **Paper** or press Ctrl+Shift+Space to request suggestions. The first request
   asks for permission. Tab inserts the selected option.
4. If you have LuckPerms, try `lp user Test permission ` with a space at the end.
   Move the cursor or edit the line to dismiss stale results.

Each request shares the text up to the cursor with the local server. Installed
plugins can see it and may make their own network requests. Use only plugins
you trust and keep private information out of requests. SeleneCompletions asks
the command map for matches without executing the command. The available results
depend on what each plugin supports for the console.

To remove it, stop the server and take the JAR out of `plugins`. If the **Paper**
button is missing after installation, check the filename, that the plugin is
enabled, and that you started the server from the matching version of Selene.

## По-русски

Этот плагин запрашивает подсказки у запущенного сервера Paper и его плагинов.
Проверено на Paper 1.21.4, сборка 232, с LuckPerms. Обычный Tab в лаунчере
работает и без SeleneCompletions.

1. [Соберите плагин](../../CONTRIBUTING.md#paper-console) или возьмите JAR из
   комплекта вашей версии Selene.
2. Откройте в Selene папку своего локального сервера Paper. Остановите сервер
   и положите `SeleneCompletions.jar` в папку `plugins`. Сохраните имя файла.
3. Запустите сервер из Selene. В консоли наберите `gamemode s` и нажмите
   **Paper** или Ctrl+Shift+Пробел. При первом запросе лаунчер спросит разрешение.
   Tab вставит выбранный вариант.
4. Если установлен LuckPerms, попробуйте `lp user Test permission ` с пробелом
   в конце. При перемещении курсора или изменении строки старые варианты исчезнут.

При каждом запросе локальный сервер получает текст до курсора. Установленные
плагины могут видеть его и самостоятельно обращаться к сети. Пользуйтесь
функцией только с доверенными плагинами. Не включайте в запрос личные данные.
SeleneCompletions запрашивает варианты без выполнения команды. Набор подсказок
зависит от того, что каждый плагин умеет предлагать в консоли.

Для удаления остановите сервер и уберите JAR из папки `plugins`. Если кнопка
**Paper** не появилась, проверьте имя файла, включён ли плагин и запущен ли
сервер из подходящей версии Selene.
