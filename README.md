# Shrinker V by akiooo · Rust

Windows-приложение для уменьшения текстур GTA V. На Rust реализованы кодеки BC1–BC5 и RGBA8, обработка mip-уровней, DEFLATE, блочные преобразования NG и запись секторов RPF. Интерфейс и сериализация объектов GTA работают на C# в том же процессе.

**[Скачать ZIP для Windows x64](https://github.com/akiooooo/Shrinker-V-Rust/releases/latest)** · [Версия на C#](https://github.com/akiooooo/Shrinker-V)

Распакуйте ZIP полностью и запустите `Shrinker V by akiooo.exe`. Оставьте `ShrinkerV.Formats.dll` рядом с EXE. Требуется .NET Framework 4.8.

## Обработка архивов

Выберите папку с исходными RPF и отдельную папку для результата. В интерфейсе можно настроить размер текстур, цвет и число потоков. Также доступен пакетный запуск из PowerShell.

```powershell
& '.\Shrinker V by akiooo.exe' --run 'D:\GTA-input' 'D:\GTA-output' --factor 4 --threads 4 --gray | Out-Host
```

Для цветной сборки уберите `--gray`. Защита ресурсов игрока включена по умолчанию. Архивы `common.rpf`, `update.rpf`, `update2.rpf`, а также `dlc.rpf` из `mppatchesng` и `patchday2bng` копируются целиком. Используйте исходные игровые архивы в качестве входных данных.

![Окно Shrinker V by akiooo](docs/studio.png)

## Сборка и тесты

Добавьте в PATH инструменты MSYS2 MinGW-w64 x64 (gcc, dlltool и windres). Установите Rust с целью x86_64-pc-windows-gnu через `rustup target add x86_64-pc-windows-gnu`. На Windows x64 установите .NET Framework 4.8 и NuGet CLI. В корне репозитория выполните:

```powershell
nuget install Microsoft.Net.Compilers.Toolset -Version 4.14.0 -ExcludeVersion -OutputDirectory tools -Source https://api.nuget.org/v3/index.json
.\build.ps1 -Test
```

Если Roslyn уже установлен, укажите папку с `csc.exe` через `-CompilerDir`. Для дополнительных интеграционных проверок передайте `-FixtureDir` с тестовым `x64a.rpf`. Готовые файлы появятся в `dist`.

## Исходники и лицензии

Нативная часть находится в [src](src), адаптер форматов и интерфейс — в [app/src](app/src). Версии Rust-зависимостей зафиксированы в Cargo.lock. Авторские уведомления по форматам, математической библиотеке и кодеку DEFLATE включены в [app/licenses](app/licenses). Права на игровые материалы принадлежат их правообладателям.
