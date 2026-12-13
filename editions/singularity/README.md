# VANTA SINGULARITY · #14B8A6

Исследовательский стенд для Windows x64 на [Servo 0.9.0](https://docs.rs/servo/0.9.0/servo/). Cargo.lock фиксирует отдельное дерево зависимостей. Используются ServoBuilder, WebViewBuilder и SoftwareRenderingContext размером 960 × 540. Процесс запускает движок для локальных проб --local-probe, --codec-probe, --decode-probe и --opus-probe. Статический документ и бирюзовая эмблема V вшиты в EXE. Контекст рисует кадр без экранного окна, после загрузки процесс остаётся активным десять секунд для измерений. Уведомления будят поток через unpark.

```powershell
cargo build --locked -j 3 --manifest-path editions/singularity/Cargo.toml
./editions/singularity/target/debug/vanta-singularity.exe --local-probe
./bench/singularity.ps1 -Report reports/local/singularity.json
```

Готовность определяется по Complete и событию нового кадра с последующим paint и present. Таймер отсчитывается внутри процесса. Это не измерение времени запуска браузера с окном. В расчёт входят дочерние процессы. Размер отладочной сборки с движком нельзя сравнивать с размером оболочки BLACKOUT, использующей внешний Runtime.

[Три прогона dev-сборки](../../reports/singularity-local.json) дали медиану 925 мс до локального кадра, 87,73 МБ Private WS и 262,43 МБ Private Bytes. Максимум три процесса. Во всех прогонах возникло предупреждение Servo «Resuming an already resumed timer». Завершение штатное, причина предупреждения не установлена.

## Границы эксперимента

Включена многопроцессная обработка. В [параметрах Servo](https://github.com/servo/servo/blob/d3c09dcb1e33f1106af961a2bb2e9db953b1edf8/components/config/opts.rs) sandbox по умолчанию false. В [реализации для Windows](https://github.com/servo/servo/blob/d3c09dcb1e33f1106af961a2bb2e9db953b1edf8/components/servo/servo.rs#L1505-L1534) активация песочницы вызывает panic. Прототип не меняет настройку sandbox, не принимает адреса сайтов и отображает только встроенный документ с CSP default-src 'none'. Для служебного дочернего процесса нужен параметр --content-process с IPC-токеном.

В этой конфигурации Servo использует DummyBackend для мультимедиа. Перед испытанием сторонних сайтов необходима поддерживаемая изоляция процессов. Для проверки аудио нужен мультимедийный backend. Работа DRM, Spotify, Gemini, входа Google, одновременной загрузки нескольких страниц и аппаратного рендеринга не подтверждена. Следующий эксперимент с локальными данными — сравнение нескольких WebView при общем Servo и отдельных поверхностях с контролем расхода после их освобождения. Профилирование исходного кода имеет смысл после замера сборки release на тех же страницах.

## Проба мультимедиа

### Эксперимент с окончанием потока

Команда `./editions/singularity/media.ps1 -Eos` собирает отдельную копию servo-script 0.9.0 из локального архива Cargo с проверкой SHA-256. Сначала требуется обычная сборка с зависимостями. Скрипт [eos.ps1](eos.ps1) меняет обработку конца прямого воспроизведения в целевой копии, не затрагивая реестр Cargo. При бесконечной длительности и положительной конечной позиции вызывается штатный playback_duration_changed. Это следует [правилу HTML о длительности](https://html.spec.whatwg.org/multipage/media.html#dom-media-duration). Если последняя позиция отстаёт от конца, возможна погрешность. Длинные файлы, перемотку и живые потоки ещё нужно проверить.

В контрольной сборке с новым decode.js без патча тест Opus завершается ошибкой, duration остаётся Infinity даже после ended на 0,25 с. Локальный Blob также не помог. В сборке F6F4C79D три серии из трёх прошли canPlayType, WAV и Ogg Opus. Оба файла сообщили длительность 0,25 с, позиция в ended равна 0,249895833 с для WAV и 0,25 с для Opus. Файлы содержат тишину, плеер заглушен. Для проверки готового EXE используйте `./editions/singularity/media.ps1 -Eos -UsePackaged`. Предупреждения SetTrackFailed и gst_bus_set_flushing остаются. Внешние сайты по-прежнему недоступны.

### Исходный эксперимент без патча

Установлен GStreamer MSVC x64 1.28.9 с компонентами разработки. Для проверки запускайте `./editions/singularity/media.ps1`. Параметр `-UsePackaged` проверяет уже собранный dist/VANTA-SINGULARITY-MEDIA.exe с подключением локального SDK только на время работы скрипта. Перенос одного EXE на другую машину без GStreamer недостаточен.

В сборке media проверка Ogg Opus вернула true. Для WAV тест генерирует 250 мс тишины и проверяет loadeddata, длительность и readyState. Тест прошёл. Для Ogg Opus сгенерированы 250 мс тишины, проверка --opus-probe требует события loadeddata и readyState не ниже 2. Движок сообщает длительность Infinity, проверка длительности для Opus не пройдена. Вывод на динамики, потоковое воспроизведение и DRM не проверялись. Сохранились SetTrackFailed и ошибка gst_bus_set_flushing при освобождении плеера. В [GStreamer 1.28.9](https://github.com/GStreamer/gstreamer/blob/1.28.9/subprojects/gst-plugins-bad/gst-libs/gst/play/gstplay.c#L434-L459) отсутствует проверка api_bus, имеющаяся в [основной ветке](https://github.com/GStreamer/gstreamer/blob/main/subprojects/gst-plugins-bad/gst-libs/gst/play/gstplay.c#L437-L472). Требуется повторить тест с исправленной версией. Сборка media остаётся отдельной из-за незавершённой проверки и высокой нагрузки CPU в [трёх прогонах](../../reports/servo-media.json).

Параметр --codec-probe после загрузки встроенной страницы выполняет canPlayType для audio/ogg с кодеком opus. Проверенная обычная сборка вернула false. Даже положительный результат означает только заявленную поддержку. Для локального WAV добавлена отдельная проверка загруженных данных.
