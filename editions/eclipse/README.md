# VANTA ECLIPSE · #3B82F6

Этот прототип запускает установленный актуальный Firefox x64. Оболочка Rust ждёт завершения дочернего процесса. Запуск без параметров открывает локальный HTML с эмблемой лисы и значком вкладки. Каталог профиля — %LOCALAPPDATA%\VANTA\Eclipse\Profile. Флаг --test выбирает EclipseTest. Параметры страницы — --home, --blank, --example, --gemini и --spotify. Движок и интерфейс Firefox загружаются сразу. Не запускайте несколько испытаний в одном профиле.

```powershell
cargo build --release --locked --manifest-path editions/eclipse/Cargo.toml
New-Item -ItemType Directory -Force dist
Copy-Item editions/eclipse/target/release/vanta-eclipse.exe dist/VANTA-ECLIPSE.exe
./bench/eclipse.ps1 -Report reports/local/eclipse-home.json
./bench/eclipse.ps1 -Page example -Report reports/local/eclipse-example.json
```

[Домашняя страница](../../reports/eclipse-home.json) дала 447,27 МБ Private WS и 864,34 МБ Private Bytes. [Example Domain](../../reports/eclipse-example.json) дал 446,83 и 921,04 МБ. Медианы трёх запусков Firefox 162.0 включают всё дерево запуска, включая консоль и фоновые службы. Сборщик ждёт заголовок окна и ещё пять секунд. Время ожидания и версия профиля влияют на результат. Это не оценка памяти отдельно взятого Gecko. Размер launcher EXE 687 104 байт исключает установленный Firefox.

## Дальнейшая интеграция

[GeckoView](https://mozilla.github.io/geckoview/) предназначен для Android. Поддерживаемый аналог WebView2 с Windows HWND и API отдельных контроллеров в исследованных материалах не найден. XULRunner исключён. Сохранить Rust-код можно для управления запуском и измерений. Для управления настоящими вкладками нужна интеграция в современное дерево Firefox.

Для проверки собственного варианта используйте [инструкции Mozilla для Windows](https://firefox-source-docs.mozilla.org/setup/windows_build.html) и полную сборку браузера через mach bootstrap и mach build. Выберите локальный EXE через переменную VANTA_FIREFOX, указав абсолютный путь к dist/bin/firefox.exe в каталоге сборки. Сначала проверьте обычную сборку без правок и сохраните ревизию исходников. Затем сравнивайте по одному изменению на идентичном профиле. Для диагностики доступны about:processes, about:memory и about:unloads. Не применять Minimize memory usage во время сравнения. В приоритете сервисы запуска и отложенная инициализация панелей. Аудио, загрузки, звонки и вкладки с пользовательским вводом исключаются из кандидатов на выгрузку.

[Widevine в Firefox](https://support.mozilla.org/en-US/kb/enable-drm) требует отдельного компонента. Возможность его распространения и работа в самостоятельной сборке требуют отдельной проверки. Авторизация Google, воспроизведение Spotify и Gemini в этом прототипе не подтверждены. Патч собственного форка подготовлен, полная сборка пока не выполнена.
