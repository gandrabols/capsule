<p align="center">
  <img src="docs/img/banner.png" alt="Capsule — динамический остров для Windows" width="100%">
</p>

<p align="center">
  <a href="README.md">English</a> · <b>Русский</b>
</p>

<p align="center">
  <a href="https://github.com/gandrabols/capsule/releases/latest"><img src="https://img.shields.io/github/v/release/gandrabols/capsule?style=for-the-badge&color=1c1c1e&label=версия" alt="Последняя версия"></a>
  <a href="https://github.com/gandrabols/capsule/releases"><img src="https://img.shields.io/github/downloads/gandrabols/capsule/total?style=for-the-badge&color=1c1c1e&label=скачиваний" alt="Скачиваний"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-1c1c1e?style=for-the-badge&logo=windows" alt="Windows 10 и 11">
  <a href="LICENSE"><img src="https://img.shields.io/badge/лицензия-MIT-1c1c1e?style=for-the-badge" alt="Лицензия MIT"></a>
</p>

<p align="center">
  <a href="https://github.com/gandrabols/capsule/releases/latest/download/Capsule-Setup.exe">
    <img src="https://img.shields.io/badge/Скачать%20для%20Windows-Capsule--Setup.exe-ffffff?style=for-the-badge&logo=windows&logoColor=000000&labelColor=ffffff" alt="Скачать для Windows" height="44">
  </a>
</p>

<p align="center">
  Стеклянная капсула у верхнего края экрана.<br>
  Показывает, что играет, отсчитывает таймер, подсказывает громкость и раскладку —<br>
  а по нажатию раскрывается в целую панель: рабочий стол, поиск, погода, календарь и инструменты.
</p>

<p align="center">
  <img src="docs/img/opening.webp" alt="Капсула раскрывается в панель" width="800">
</p>

---

## ✨ Что умеет

### Живой остров
Капсула меняется вместе с тем, что происходит: трек, который играет, таймер рядом, громкость, раскладка, зарядка, напоминания, «время вышло» и новость о свежей версии. Наведи мышь — появятся кнопки плеера.

<p align="center"><img src="docs/img/states.png" alt="Состояния острова" width="100%"></p>

### Всё в одной панели — <kbd>Alt</kbd> + <kbd>Q</kbd>
Плеер с обложкой, погода на три дня, календарь с заметками, закреплённые программы и живые процессор, память, диск и сеть.

<p align="center"><img src="docs/img/home.png" alt="Главная" width="100%"></p>

### Рабочий стол по полочкам
Все значки с рабочего стола, разложенные на программы, игры, папки, документы, картинки, видео и остальное. Сами файлы остаются на месте, а значки на рабочем столе можно спрятать, чтобы экран был чистым.

<p align="center"><img src="docs/img/desktop.png" alt="Рабочий стол по группам" width="100%"></p>

### Быстрый перевод — <kbd>Alt</kbd> + <kbd>T</kbd>
Выдели французский или английский текст где угодно и нажми <kbd>Alt</kbd> + <kbd>T</kbd> (или <kbd>Ctrl</kbd> + <kbd>C</kbd> дважды). Капсула раскроется с переводом на русский — его можно сразу скопировать.

<p align="center"><img src="docs/img/translate.png" alt="Быстрый перевод" width="80%"></p>

### Скачивание видео — <kbd>Alt</kbd> + <kbd>D</kbd>
Выдели ссылку на видео где угодно — YouTube, TikTok, Instagram, VK, X, Twitch, Reddit, Vimeo, SoundCloud и [другие сайты, которые знает yt-dlp](https://github.com/yt-dlp/yt-dlp/blob/master/supportedsites.md) — или просто будь на странице видео в браузере — и нажми <kbd>Alt</kbd> + <kbd>D</kbd>. Выбери **Видео** (1080p или 2K, если у ролика оно есть; если 1080p нет — самое высокое, что есть) или **Аудио** (MP3 320 kbps или WAV без потерь). Если на сайте только звук (как на SoundCloud), капсула сразу предложит форматы аудио. Если сайт хочет, чтобы ты вошёл (Instagram — часто), войди один раз в Firefox: Capsule возьмёт вход оттуда. Капсула покажет, сколько осталось, а когда файл готов — по клику откроет его в «Загрузках».

<p align="center"><img src="docs/img/download.png" alt="Скачивание видео" width="90%"></p>

В первый раз Capsule скачает [yt-dlp](https://github.com/yt-dlp/yt-dlp) и [FFmpeg](https://ffmpeg.org) с маленьким движком [QuickJS](https://github.com/quickjs-ng/quickjs), без которого YouTube теперь не отдаёт видео (около 100 МБ, один раз) и сам будет обновлять yt-dlp. Скачивай только то, на что у тебя есть права.

### Сочетания клавиш любой программы — держи <kbd>Ctrl</kbd> + <kbd>Alt</kbd>
Зажми <kbd>Ctrl</kbd> + <kbd>Alt</kbd> на секунду — капсула покажет сочетания клавиш программы, которая сейчас открыта: готовые списки для Photoshop, Illustrator, браузеров, Проводника, Telegram, Discord, Word, Excel, VS Code, Sublime Text и CapCut; для остальных — то, что написано в их меню, и сочетания самой Windows. Отпустишь — закроется.

### Голосовой ввод — держи правый <kbd>Ctrl</kbd>
Зажми правый <kbd>Ctrl</kbd>, говори, отпусти — слова напечатаются там, где стоит курсор: в чате, в браузере, в Word. Русский, французский, английский и другие языки распознаются прямо на компьютере с помощью [whisper.cpp](https://github.com/ggml-org/whisper.cpp); язык берётся по раскладке клавиатуры в программе, куда печатаешь (русская раскладка — русский); модель large-v3-turbo (около 550 МБ) скачается один раз, при первом использовании.

### Друзья — Capsule к Capsule
Во вкладке **«Друзья»** создай код приглашения и отправь его другу (он живёт 10 минут); друг вставит его, ты примешь — и вы друзья, без аккаунтов и регистрации. Дальше можно махнуть рукой, послать сердечко, огонь или класс, или перетащить файлы на друга (или на **«Другу»**, когда тащишь файлы над капсулой): друг примет — и файл окажется у него в коробке. Сделано на [iroh](https://github.com/n0-computer/iroh): компьютеры соединяются напрямую, всё зашифровано ключами самих компьютеров; если роутеры не пускают напрямую, данные идут через сервер-посредник, который видит только зашифрованное. Достучаться до тебя могут только друзья.

### Свои горячие клавиши
Любое сочетание Capsule можно поменять в настройках: нажми на него и зажми новые клавиши (<kbd>Esc</kbd> — оставить как было, <kbd>Backspace</kbd> — выключить).

### Убрать фон — перетащи картинку на капсулу
Перетащи одну или несколько картинок (PNG, JPG, WebP, HEIC…) на капсулу и отпусти на **«Убрать фон»**. Рядом с оригиналом появится PNG с прозрачным фоном («… без фона.png»). Всё происходит на твоём компьютере: в первый раз Capsule скачает модель [ISNet](https://github.com/xuebinqin/DIS) и [ONNX Runtime](https://github.com/microsoft/onnxruntime) (около 185 МБ, один раз) и проверит их по известным отпечаткам.

### Контейнер для файлов
Зажми файлы и быстро потряси мышью — прямо под курсором появится стеклянная коробка. Брось туда файлы и забери потом, куда нужно. Как «вырезать и вставить», только видно, что лежит.

<p align="center"><img src="docs/img/container.png" alt="Контейнер" width="45%"></p>

### Полка, таймер, буфер обмена
Перетащи папку на остров — она останется на полке. Таймер с двумя кольцами, список дел, история буфера обмена и быстрые действия: снимок экрана, микрофон, тема, диспетчер задач, корзина, блокировка.

<p align="center"><img src="docs/img/tools.png" alt="Инструменты" width="100%"></p>

### Настройки и обновления
Плотность стекла, прятать под край, подсказка раскладки, видимость на записи экрана — и обновления: Capsule сам проверяет GitHub и обновляется в один клик.

<p align="center"><img src="docs/img/settings.png" alt="Настройки" width="100%"></p>

---

## ⬇️ Установка

1. Скачай **[Capsule-Setup.exe](https://github.com/gandrabols/capsule/releases/latest/download/Capsule-Setup.exe)**.
2. Запусти и нажми **Установить**. Права администратора не нужны, всё занимает пару секунд.
3. Капсула прячется за верхним краем экрана. Подведи мышь к верху по центру или нажми <kbd>Alt</kbd> + <kbd>Q</kbd>. В первый раз она покажет несколько коротких подсказок.

<p align="center"><img src="docs/img/setup.png" alt="Установщик" width="48%"> <img src="docs/img/setup_done.png" alt="Готово" width="48%"></p>

> [!IMPORTANT]
> **«Система Windows защитила ваш компьютер»?** У Capsule пока нет цифровой подписи (подпись через SignPath Foundation сейчас оформляется), поэтому SmartScreen не знает издателя. Нажми **Подробнее → Выполнить в любом случае**. Файл можно сверить с `Capsule-Setup.exe.sha256`, который лежит рядом в каждом релизе.

**Нужно:** Windows 10 (версия 2004 или новее) или Windows 11, 64 бита.

## ⌨️ Сочетания клавиш

| Клавиши | Что происходит |
|---|---|
| <kbd>Alt</kbd> + <kbd>Q</kbd> | открыть или закрыть остров |
| <kbd>Alt</kbd> + <kbd>T</kbd> | перевести выделенный текст |
| <kbd>Ctrl</kbd> + <kbd>C</kbd> дважды | перевести то, что только что скопировал |
| <kbd>Alt</kbd> + <kbd>D</kbd> | скачать видео по выделенной ссылке (или открытое видео) |
| держать <kbd>Ctrl</kbd> + <kbd>Alt</kbd> | сочетания клавиш открытой программы |
| держать правый <kbd>Ctrl</kbd> | голосовой ввод |
| потрясти файлы при перетаскивании | открыть контейнер |
| <kbd>Tab</kbd> | следующая вкладка · <kbd>Enter</kbd> открыть найденное · <kbd>Пробел</kbd> пауза |
| правый клик по капсуле | настройки |

## 🔄 Обновления

Capsule ищет новую версию на GitHub вскоре после запуска и потом дважды в день. Когда она выходит, капсула об этом скажет. Один клик в **Настройках** — и установщик скачается, его SHA-256 сверится с тем, что указан у релиза на GitHub, обновление встанет тихо, и новая версия запустится сама.

## 🔒 Приватность

Никаких аккаунтов, рекламы и аналитики. В интернет Capsule ходит только за этим:

| Что | Куда | Когда |
|---|---|---|
| Погода | `open-meteo.com` | если указан город |
| Перевод | `translate.googleapis.com`, `api.mymemory.translated.net` | только текст, который ты переводишь |
| Обновления | `api.github.com`, `github.com` | при запуске и дважды в день |
| Скачивание видео | сайт из ссылки, `i.ytimg.com` за обложками YouTube; `github.com` за yt-dlp и FFmpeg | только когда скачиваешь |
| Голосовой ввод | `huggingface.co`, один раз — за моделью речи; сказанное никуда не уходит | только в первый раз |
| Друзья | компьютер друга напрямую; сервер-посредник и поиск адреса n0.computer, чтобы найтись (всё зашифровано) | только если пользуешься друзьями |
| Удаление фона | `github.com`, один раз — за моделью и ONNX Runtime; картинки никуда не уходят | только в первый раз |

Настройки, заметки и дела лежат у тебя на компьютере, в `%APPDATA%\Capsule`.

## 🗑 Удаление

**Параметры → Приложения → Capsule → Удалить**. Удаление вернёт значки на рабочий стол, если Capsule их прятал, и спросит, оставить ли настройки.

<p align="center"><img src="docs/img/uninstall.png" alt="Удаление" width="48%"></p>

## 🛠 Сборка из исходников

Capsule написан на Rust поверх Direct3D 11, Direct2D, DirectWrite и DirectComposition, без фреймворков. Релизы собираются на Linux через [GitHub Actions](.github/workflows/release.yml):

```bash
sudo apt install gcc-mingw-w64-x86-64 binutils-mingw-w64-x86-64 python3-pil python3-numpy
rustup component add rust-src
bash tools/build_setup.sh dist/Capsule-Setup.exe
```

`src/main.rs` — сама программа, `src/setup.rs` — установщик и удаление (программа упакована внутрь), `assets/glass.hlsl` — само стекло.

## 📝 Цифровая подпись

Подробно — в [CODE_SIGNING.md](CODE_SIGNING.md). Релизы собирает только GitHub Actions из этого репозитория.

## 📄 Лицензия

[MIT](LICENSE) © gandrabols. Шрифт [Inter](https://github.com/rsms/inter) (SIL OFL 1.1), иконки [Lucide](https://lucide.dev) (ISC). Полный список — в [installer/Licenses.txt](installer/Licenses.txt).
