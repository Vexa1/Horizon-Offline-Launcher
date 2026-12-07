<h1 align="center">Horizon Offline Launcher</h1>

<p align="center">
  <b>A launcher for <a href="https://github.com/horizon-rust/horizon">Horizon</a> (Minecraft: Java Edition 26.3 rewritten in Rust) that plays without a Microsoft account and lets you pick your own jar.</b>
</p>

<p align="center">
  <a href="https://github.com/Vexa1/Horizon-Offline-Launcher/releases/latest/download/horizon-launcher-macos-x64.dmg"><b>Download for macOS</b></a> ·
  <a href="#install">Install</a> ·
  <a href="#first-run">First run</a> ·
  <a href="#faq">FAQ</a> ·
  <a href="#русский"><b>Русский</b></a>
</p>

<p align="center">
  <a href="https://github.com/Vexa1/Horizon-Offline-Launcher/actions/workflows/launcher.yml"><img src="https://github.com/Vexa1/Horizon-Offline-Launcher/actions/workflows/launcher.yml/badge.svg" alt="Build"></a>
  <img src="https://img.shields.io/badge/Minecraft-Java%2026.3-5D9C3F" alt="Minecraft Java 26.3">
  <img src="https://img.shields.io/badge/platform-macOS%2010.15.7%20Intel-2A2470" alt="macOS 10.15.7 on Intel">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-3B2F7E" alt="MIT"></a>
</p>

<p align="center">
  <img src="docs/media/launcher-play.webp" alt="The launcher's Home page" width="80%">
</p>

## What it is

[Horizon](https://github.com/horizon-rust/horizon) is Minecraft: Java Edition 26.3 rewritten in Rust: its own renderer, world, mobs and redstone, compatible with vanilla worlds. This repository is a fork of it where:

- **No account is required.** Play starts the game offline under your own name, and everything works without one: mods, resource packs, shaders, instances, servers, friends. These builds have no Microsoft sign-in at all.
- **Your own skin and cape.** Pick a skin PNG (classic or slim arms) and a cape PNG in Settings → Account: you wear them in single player and on servers that send no skin of their own.
- **You can pick your own jar.** "Choose jar…" takes a `26.3.jar` from anywhere: TLauncher, your Downloads folder, a USB stick. Without a choice, the launcher finds it by itself in the folders of the official launcher, TLauncher, Prism, MultiMC, Modrinth, AstralRinth, ATLauncher, GDLauncher, Dawn and SKLauncher.
- **Updates come from this repository only.** The launcher and the game update themselves from its releases, so an upstream update can't bring the account requirement back.
- **Horizon's latest fixes.** The game is built from this tree with this fork's changes on top.
- **One .dmg for Intel Macs.** Drag Horizon into Applications, or run one command: the launcher and the game are built for macOS 10.15.7 (Catalina) and newer.

Everything else works as in Horizon: mods, resource packs, instances, servers, playing with friends by invite code.

> Unofficial. Not affiliated with Mojang, Microsoft or the Horizon authors. No Minecraft files are included: the game needs your own copy of Minecraft: Java Edition 26.3.

## Install

**[Download `horizon-launcher-macos-x64.dmg`](https://github.com/Vexa1/Horizon-Offline-Launcher/releases/latest/download/horizon-launcher-macos-x64.dmg)**, open it and drag **Horizon** onto **Applications**.

The first time, right-click (or Control-click) **Horizon** in Applications, choose **Open**, then **Open** again: the build is signed ad hoc, not notarized, so Gatekeeper asks once. After that it opens normally, and its own updates don't ask again.

This build is for **Intel Macs on macOS 10.15.7 (Catalina) or later**. Apple Silicon is not built here.

<details>
<summary>Without the .dmg: one command in Terminal</summary>

```sh
curl -fsSL https://github.com/Vexa1/Horizon-Offline-Launcher/releases/latest/download/install.sh | sh
```

It puts `Horizon.app` in `~/Applications` and `horizon-offline-launcher` in `~/.local/bin`.
</details>

Preparing the game needs Java 25, and Mojang's macOS Java 25 requires macOS 11: on Catalina install [Liberica JDK 25](https://bell-sw.com/pages/downloads/) first (BellSoft builds it for 10.12 and later), then press Prepare. How the build is made and checked is in [docs/macos-catalina.md](docs/macos-catalina.md).

## First run

1. **Have Minecraft 26.3.** If you don't yet, download and start version **26.3** once in any launcher (official, TLauncher, Prism…).
2. **Open Horizon Offline Launcher.** It downloads the latest Horizon by itself.
3. **Press "Prepare"** on the Resources row. The launcher finds your `26.3.jar` and builds the textures and sounds from it: once, in a few minutes. If it can't find the jar, press **"Choose jar…"** and pick `26.3.jar`; it is usually in `.minecraft\versions\26.3\`.
4. **Press "Play".**

Your offline name is changed with the player button at the top right; its skin in Settings → Account.

## FAQ

**Will a jar of another version (1.21, say) work?** No. Horizon reproduces 26.3 exactly: its data and network protocol are tied to that version. The launcher checks the file's checksum and says so when the jar isn't the right one.

**Preparing asks for Java.** Preparing needs Java 25. The launcher looks for it in other launchers and downloads it when it finds none. If that fails, install [Java 25](https://adoptium.net/temurin/releases/?version=25) and try again. On macOS 10.15 (Catalina) Mojang's and Temurin's Java 25 cannot run: install [Liberica JDK 25](https://bell-sw.com/pages/downloads/) instead (see the Catalina note above).

**How do I play with friends?** Pause → Friends gives an invite code; LAN works too. Any server that lets players without an account in (`online-mode=false`) works; online-mode servers (Hypixel and the like) check every player's Minecraft license with Mojang and don't.

**Do other players see my skin?** Skins between players go through Mojang's servers, which only take a licensed account's. On servers for players without an account, set yours with the server's skin command (SkinsRestorer: `/skin <name or link>`): everyone sees that one. The skin and cape you pick in the launcher are the ones you see on yourself where the server gives none.

**Do resource packs work?** Yes, as in Horizon: Options → Resource Packs in the game, or the launcher's resource packs page.

**Prepare says "Missing …\libraries\…" or "asks for an original Minecraft installation".** The jar alone isn't enough: the game also needs the libraries and sounds that come with it. Start version **26.3** once in your launcher (TLauncher, Prism, AstralRinth…) until the main menu, then press Prepare again with the jar on "Automatic". A jar you picked by hand takes those files from the launcher folder it is in, or from any launcher that has 26.3.

**The launcher doesn't open.** macOS may have refused it: right-click Horizon in Applications, choose **Open**, then **Open** again (or allow it under System Settings → Privacy & Security). If it still doesn't open, it leaves `launcher-crash.txt` in `~/Library/Application Support/horizon-launcher` and says what to do. A Mac without a Metal-capable GPU, or a macOS virtual machine (which has no 3D acceleration), can't draw the window.

**Where are my worlds?** Where the official Horizon launcher keeps them: both use the same data folder, so worlds, instances and settings are shared.

**How do I update?** The launcher does it by itself: it updates itself and offers new game versions from this repository's releases. Launchers 1.0.x never update themselves: run the installer (or the install command) once more to get one that does. Worlds and settings stay.

## Building from source

On an Intel Mac with Xcode's command line tools (the launcher's Metal shaders need `xcrun metal`):

```sh
git clone https://github.com/Vexa1/Horizon-Offline-Launcher
cd Horizon-Offline-Launcher/launcher
MACOSX_DEPLOYMENT_TARGET=10.15 cargo build --release
python3 ../tools/macos_compat.py check target/release/horizon-launcher --max 10.15.7 --arch x86_64
./target/release/horizon-launcher
```

`packaging/macos/package.sh` turns that binary into `Horizon.app`, the update zip and the `.dmg`
(it needs `dmgbuild`: `pip install dmgbuild==1.6.5`).

GitHub Actions does the whole release on `macos-15-intel` with `MACOSX_DEPLOYMENT_TARGET=10.15`
whenever `main` is pushed, or by hand (Actions → launcher → Run workflow). One job builds the
launcher and the game, checks all three binaries for macOS 10.15.7, and publishes two releases:

- `launcher@1.5.3` — the launcher: `Horizon.app` in `horizon-launcher-macos-x64.dmg` (to install from) and in `horizon-launcher-macos-x64.zip` (what it updates itself from), plus `install.sh`. It is the repository's latest release.
- `v1.5.3` — the game: `horizon-macos-x64.zip` with `horizon-client` and `horizon-prepare`, which the launcher installs by itself.

Every Play starts the game at the settings this Mac can run: render distance 2, simulation distance 5,
Fast graphics, clouds off, minimal particles, smooth lighting off, biome blend 0, mipmaps 0, entity
distance 0.5, entity shadows off, VSync on and a 60 FPS cap. The launcher writes them into `options.txt`
before each start; only values change, and the Video Settings screen still changes them (the next Play
sets these again).

The version is `launcher/Cargo.toml`'s; bump it to publish a new one. The workflow makes its tags
and releases with its own token, so nothing has to be pushed by hand. The releases carry
`SHA256SUMS`, which the launcher checks every download against; without a `RELEASE_SIGNING_KEY`
secret they are unsigned (that is this fork's default).

## How it differs from Horizon

| | Horizon | Horizon Offline Launcher |
|---|---|---|
| Microsoft account | required | not needed |
| Your own skin offline | no | yes, Settings → Account |
| macOS installer | no | yes, a `.dmg` with `Horizon.app` |
| Your own jar file | no, launcher folders only | yes, "Choose jar…" |
| Launcher updates | automatic, from Horizon | automatic, from this repository |
| The game | Horizon releases | a build of this tree, from this repository |

The launcher's changes: `launcher/src/account.rs` (signing in is no longer required), `launcher/src/sources.rs` (`from_jar`), `launcher/src/main.rs` (the UI), `launcher/src/backend.rs` (releases from this repository). In the game: `crates/horizon-protocol/src/frame.rs` (compressed packets as vanilla reads them), `crates/horizon-client/src/skins.rs` (the offline skin). The macOS app and installer: `packaging/macos/package.sh`.

## Credits and license

The game and nearly all of the code are [Horizon](https://github.com/horizon-rust/horizon), by Ludovic Marie and the Horizon contributors. MIT license, see [LICENSE](LICENSE). The game's full documentation: [playhorizon.dev/docs](https://playhorizon.dev/docs/).

---

## Русский

**Horizon Offline Launcher** — лаунчер для [Horizon](https://github.com/horizon-rust/horizon) (Minecraft: Java Edition 26.3, переписанный на Rust) без обязательного аккаунта Microsoft и с выбором своего jar.

<p>
  <a href="https://github.com/Vexa1/Horizon-Offline-Launcher/releases/latest/download/horizon-launcher-macos-x64.dmg"><b>Скачать для macOS</b></a> ·
  <a href="#установка">Установка</a> ·
  <a href="#первый-запуск">Первый запуск</a> ·
  <a href="#вопросы">Вопросы</a> ·
  <a href="#what-it-is">English</a>
</p>

### Что это

[Horizon](https://github.com/horizon-rust/horizon) — это Minecraft: Java Edition 26.3, заново написанный на Rust: свои рендер, мир, мобы и редстоун, совместимые с ванильными мирами. Этот репозиторий — его форк, в котором:

- **Аккаунт не нужен.** «Играть» запускает игру офлайн под вашим ником, и без аккаунта работает всё: моды, ресурс-паки, шейдеры, сборки, серверы, друзья. Входа через Microsoft в этих сборках нет вообще.
- **Свой скин и плащ.** PNG скина (обычные или тонкие руки) и PNG плаща выбираются в «Настройки → Аккаунт»: они видны на вас в одиночной игре и на серверах, которые не дают свой скин.
- **Можно выбрать свой jar.** Кнопка «Выбрать jar…» берёт файл `26.3.jar` откуда угодно: из TLauncher, папки «Загрузки» или с флешки. Без выбора лаунчер сам ищет его в папках официального лаунчера, TLauncher, Prism, MultiMC, Modrinth, AstralRinth, ATLauncher, GDLauncher, Dawn и SKLauncher.
- **Обновления только из этого репозитория.** Лаунчер и игра обновляются сами из его релизов, поэтому официальное обновление не вернёт обязательный вход.
- **Свежие исправления Horizon.** Игра собирается из этого дерева с изменениями форка.
- **Один .dmg для Intel Mac.** Перетащите Horizon в «Программы» или выполните одну команду: лаунчер и игра собраны для macOS 10.15.7 (Catalina) и новее.

Всё остальное — как в Horizon: моды, ресурс-паки, сборки, серверы, игра с друзьями по коду.

> Неофициальный проект, не связан с Mojang, Microsoft и авторами Horizon. Файлов Minecraft здесь нет: игре нужен ваш собственный Minecraft: Java Edition 26.3.

### Установка

**[Скачайте `horizon-launcher-macos-x64.dmg`](https://github.com/Vexa1/Horizon-Offline-Launcher/releases/latest/download/horizon-launcher-macos-x64.dmg)**, откройте его и перетащите **Horizon** в **Applications** («Программы»).

Первый раз macOS попросит подтверждение: щёлкните **Horizon** в «Программах» правой кнопкой (или с Control), выберите **«Открыть»**, затем ещё раз **«Открыть»**. Сборка подписана ad hoc, без нотаризации, поэтому Gatekeeper спрашивает один раз; дальше лаунчер открывается обычно, и его собственные обновления уже не спрашивают.

Сборка для **Intel Mac на macOS 10.15.7 (Catalina) и новее**. Для Apple Silicon здесь ничего не собирается.

<details>
<summary>Без .dmg: одна команда в Терминале</summary>

```sh
curl -fsSL https://github.com/Vexa1/Horizon-Offline-Launcher/releases/latest/download/install.sh | sh
```

Она ставит `Horizon.app` в `~/Applications`, а `horizon-offline-launcher` — в `~/.local/bin`.
</details>

Для подготовки игры нужна Java 25, а Java 25 от Mojang требует macOS 11: на Catalina сначала установите [Liberica JDK 25](https://bell-sw.com/pages/downloads/) (BellSoft собирает её для 10.12 и новее), затем нажмите «Подготовить». Как собирается и проверяется сборка — в [docs/macos-catalina.md](docs/macos-catalina.md).

### Первый запуск

1. **Нужен Minecraft 26.3.** Если его ещё нет, скачайте и один раз запустите версию **26.3** в любом лаунчере (официальном, TLauncher, Prism и т. д.).
2. **Откройте Horizon Offline Launcher.** Он сам скачает последнюю версию Horizon.
3. **Нажмите «Подготовить»** в строке «Ресурсы». Лаунчер найдёт ваш `26.3.jar` и соберёт из него текстуры и звуки. Это делается один раз и занимает несколько минут. Если jar не нашёлся, нажмите **«Выбрать jar…»** и укажите файл `26.3.jar`; обычно он лежит в `.minecraft\versions\26.3\`.
4. **Нажмите «Играть».**

Ник для офлайн-игры меняется вверху справа, кнопкой с именем игрока, а его скин — в «Настройки → Аккаунт».

**Apple Silicon?** Здесь его нет: сборка только для Intel Mac (macOS 10.15.7 и новее).

### Вопросы

**Подойдёт jar другой версии, например 1.21?** Нет. Horizon воспроизводит именно 26.3, его данные и сетевой протокол привязаны к этой версии. Лаунчер проверяет контрольную сумму файла и, если jar не тот, прямо говорит об этом.

**«Подготовка» просит Java.** Для подготовки нужна Java 25. Лаунчер ищет её у других лаунчеров и, если не находит, скачивает сам. Если не вышло, установите [Java 25](https://adoptium.net/temurin/releases/?version=25) и повторите. На macOS 10.15 (Catalina) Java 25 от Mojang и Temurin не запускается: ставьте [Liberica JDK 25](https://bell-sw.com/pages/downloads/) (см. примечание о Catalina выше).

**Как играть с друзьями?** Пауза → «Друзья» даёт код приглашения, LAN тоже работает. Подходит любой сервер, который пускает игроков без аккаунта (`online-mode=false`). Серверы с online-mode (Hypixel и подобные) проверяют лицензию каждого игрока у Mojang и не пустят.

**Видят ли другие мой скин?** Скины между игроками раздают серверы Mojang, а туда загружается только скин лицензии. На серверах для игроков без аккаунта ставьте скин командой сервера (SkinsRestorer: `/skin <ник или ссылка>`) — его увидят все. Скин и плащ из лаунчера — те, что вы видите на себе там, где сервер не дал свой.

**Ресурс-паки работают?** Да, как в Horizon: «Настройки → Пакеты ресурсов» в игре или страница ресурс-паков в лаунчере.

**Prepare пишет «Missing …\libraries\…» или «нужна оригинальная установка Minecraft».** Одного jar мало: игре нужны ещё библиотеки и звуки, которые лаунчер скачивает вместе с ним. Один раз запустите версию **26.3** в своём лаунчере (TLauncher, Prism, AstralRinth…) до главного меню, потом снова нажмите Prepare с jar на «Автоматически». Выбранный вручную jar берёт эти файлы из папки лаунчера, где он лежит, или из любого лаунчера, где есть 26.3.

**Лаунчер не открывается.** Возможно, его не пустил macOS: щёлкните Horizon в «Программах» правой кнопкой, выберите **«Открыть»**, затем ещё раз **«Открыть»** (или разрешите в «Системных настройках» → «Конфиденциальность и безопасность»). Если не помогло — он оставляет `launcher-crash.txt` в `~/Library/Application Support/horizon-launcher` и пишет, что делать. Без GPU с Metal (или в виртуальной машине macOS, где нет 3D-ускорения) окно не нарисуется.

**Где мои миры?** Там же, где у официального лаунчера Horizon: обе программы используют одну папку данных, так что миры, сборки и настройки общие.

**Как обновиться?** Лаунчер делает это сам: обновляется и предлагает новые версии игры из релизов этого репозитория. Лаунчеры 1.0.x сами не обновляются: запустите установщик (или команду установки) ещё раз, чтобы получить тот, что умеет. Миры и настройки останутся на месте.

### Сборка из исходников

На Intel Mac с командными строками Xcode (шейдеры Metal лаунчера требуют `xcrun metal`):

```sh
git clone https://github.com/Vexa1/Horizon-Offline-Launcher
cd Horizon-Offline-Launcher/launcher
MACOSX_DEPLOYMENT_TARGET=10.15 cargo build --release
python3 ../tools/macos_compat.py check target/release/horizon-launcher --max 10.15.7 --arch x86_64
./target/release/horizon-launcher
```

`packaging/macos/package.sh` превращает этот бинарник в `Horizon.app`, zip для самообновления и `.dmg`
(нужен `dmgbuild`: `pip install dmgbuild==1.6.5`).

GitHub Actions делает весь релиз на `macos-15-intel` с `MACOSX_DEPLOYMENT_TARGET=10.15` при каждом
пуше в `main` или вручную (Actions → launcher → Run workflow). Одна задача собирает лаунчер и игру,
проверяет все три бинарника на macOS 10.15.7 и публикует два релиза:

- `launcher@1.5.3` — лаунчер: `Horizon.app` в `horizon-launcher-macos-x64.dmg` (для установки) и в `horizon-launcher-macos-x64.zip` (для самообновления), плюс `install.sh`. Это последний релиз репозитория.
- `v1.5.3` — игра: `horizon-macos-x64.zip` с `horizon-client` и `horizon-prepare`, который лаунчер устанавливает сам.

Каждый запуск игры начинается с настроек, которые этот Mac тянет: дальность прорисовки 2, дальность
симуляции 5, быстрая графика, без облаков, минимум частиц, без мягкого освещения, сглаживание биомов 0,
мипмапы 0, дальность сущностей 0.5, без теней сущностей, VSync включён, ограничение 60 FPS. Лаунчер
записывает их в `options.txt` перед каждым запуском; меняются только значения, экран настроек графики
по-прежнему их меняет (следующий Play вернёт эти).

Версия берётся из `launcher/Cargo.toml`; чтобы выпустить новую, поднимите её. Теги и релизы workflow
создаёт своим токеном, вручную ничего пушить не нужно. В релизах есть `SHA256SUMS`, с которым лаунчер
сверяет каждую загрузку; без секрета `RELEASE_SIGNING_KEY` они не подписаны (это умолчание форка).

### Чем отличается от Horizon

| | Horizon | Horizon Offline Launcher |
|---|---|---|
| Аккаунт Microsoft | обязателен | не нужен |
| Свой скин без аккаунта | нет | да, «Настройки → Аккаунт» |
| Установщик для macOS | нет | да, `.dmg` с `Horizon.app` |
| Свой jar-файл | нет, только папки лаунчеров | да, кнопка «Выбрать jar…» |
| Обновление лаунчера | само, из Horizon | само, из этого репозитория |
| Игра | релизы Horizon | сборка из этого дерева, из этого репозитория |

Изменения лаунчера: `launcher/src/account.rs` (вход больше не обязателен), `launcher/src/sources.rs` (`from_jar`), `launcher/src/main.rs` (интерфейс), `launcher/src/backend.rs` (релизы из этого репозитория). В игре: `crates/horizon-protocol/src/frame.rs` (сжатые пакеты читаются как в ванилле), `crates/horizon-client/src/skins.rs` (офлайн-скин). Приложение и установщик для macOS: `packaging/macos/package.sh`.

### Благодарности и лицензия

Игра и почти весь код — [Horizon](https://github.com/horizon-rust/horizon) от Ludovic Marie и участников проекта. Лицензия MIT, см. [LICENSE](LICENSE). Подробная документация по игре: [playhorizon.dev/docs](https://playhorizon.dev/docs/).
