# Подробный разбор кодовой базы

Этот документ разбирает каждый файл проекта с объяснением всех синтаксических конструкций Rust.

---

## Содержание

1. [Cargo.toml — манифест проекта](#1-cargotoml--манифест-проекта)
2. [src/error.rs — тип ошибки](#2-srcerrorrs--тип-ошибки)
3. [src/cli.rs — интерфейс командной строки](#3-srcclirs--интерфейс-командной-строки)
4. [src/main.rs — точка входа](#4-srcmainrs--точка-входа)
5. [src/crypto.rs — криптография и ключи](#5-srccryptors--криптография-и-ключи)
6. [src/tunnel.rs — шифрованный туннель](#6-srctunnelrs--шифрованный-туннель)
7. [src/mux.rs — мультиплексирование](#7-srcmuxrs--мультиплексирование)
8. [src/socks5.rs — SOCKS5 протокол](#8-srcsocks5rs--socks5-протокол)
9. [src/server.rs — серверная логика](#9-srcserverrs--серверная-логика)
10. [src/client.rs — клиентская логика](#10-srcclientrs--клиентская-логика)

---

## 1. Cargo.toml — манифест проекта

```toml
[package]
name = "proxy"
version = "0.1.0"
edition = "2024"
```

**`[package]`** — секция метаданных пакета. Каждый Rust-проект (crate) имеет `Cargo.toml`.

- **`name`** — имя бинарника. `cargo build` создаст `target/debug/proxy`.
- **`version`** — семантическое версионирование (major.minor.patch).
- **`edition`** — редакция Rust. `"2024"` включает самый свежий набор языковых изменений (стабильные фичи Rust 2024 edition). Редакция влияет на синтаксис и поведение некоторых конструкций, не ломая обратную совместимость с зависимостями.

```toml
[dependencies]
tokio = { version = "1", features = ["full"] }
clap = { version = "4", features = ["derive"] }
snow = "0.9"
yamux = "0.13"
tokio-util = { version = "0.7", features = ["compat"] }
futures = "0.3"
thiserror = "2"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter"] }
base64 = "0.22"
dirs = "6"
```

**`[dependencies]`** — внешние крейты (библиотеки).

- **Краткая форма**: `snow = "0.9"` — зависимость с версией `>=0.9.0, <0.10.0` (semver-совместимость).
- **Расширенная форма**: `{ version = "...", features = [...] }` — указание конкретных feature-флагов.
- **`features`** — условная компиляция частей крейта:
  - `tokio` с `"full"` включает все подмодули (net, fs, io, sync, time, macros и т.д.)
  - `clap` с `"derive"` включает процедурные макросы `#[derive(Parser)]`
  - `tracing-subscriber` с `"env-filter"` позволяет фильтровать логи через `RUST_LOG`

| Крейт | Назначение |
|-------|-----------|
| `tokio` | Асинхронный runtime (event loop, TCP, spawn и др.) |
| `clap` | Парсинг аргументов командной строки |
| `snow` | Реализация Noise Protocol Framework |
| `yamux` | Мультиплексирование потоков поверх одного соединения |
| `tokio-util` | Мост между tokio и futures IO трейтами |
| `futures` | Трейты `AsyncRead`/`AsyncWrite`, `poll_fn` и другие утилиты |
| `thiserror` | Процедурный макрос для удобного определения типов ошибок |
| `tracing` | Структурированное логирование |
| `tracing-subscriber` | Форматирование и фильтрация логов |
| `base64` | Кодирование/декодирование ключей в base64 |
| `dirs` | Кроссплатформенный путь к `~/.config/` и аналогам |

---

## 2. src/error.rs — тип ошибки

```rust
use thiserror::Error;
```

**`use`** — импортирует имя в текущую область видимости. `thiserror::Error` — это процедурный макрос-derive из крейта `thiserror`.

```rust
#[derive(Debug, Error)]
pub enum ProxyError {
```

**`#[derive(...)]`** — автоматическая реализация трейтов через макросы:
- **`Debug`** — встроенный трейт для отладочного форматирования (`{:?}`)
- **`Error`** — из `thiserror`, автоматически реализует `std::error::Error` и `Display`

**`pub enum`** — публичное перечисление (enumeration). `pub` делает тип видимым за пределами модуля. `enum` в Rust — это *tagged union* (размеченное объединение): каждый вариант может хранить разные данные.

```rust
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
```

**`#[error("...")]`** — атрибут `thiserror`: задаёт текст для `Display::fmt()`. `{0}` — подстановка первого поля варианта.

**`Io(...)` — tuple variant**: вариант enum с неименованными полями. `Io(std::io::Error)` хранит одно значение типа `std::io::Error`.

**`#[from]`** — атрибут `thiserror`: автоматически генерирует `impl From<std::io::Error> for ProxyError`. Это позволяет оператору `?` автоматически конвертировать `io::Error` в `ProxyError`.

```rust
    #[error("Noise protocol error: {0}")]
    Noise(#[from] snow::Error),

    #[error("Yamux error: {0}")]
    Yamux(#[from] yamux::ConnectionError),

    #[error("Base64 decode error: {0}")]
    Base64(#[from] base64::DecodeError),
```

Аналогичные варианты для ошибок из `snow`, `yamux` и `base64`. Каждый `#[from]` создаёт свой `From` impl.

```rust
    #[error("Invalid key length: expected {expected}, got {got}")]
    InvalidKeyLength { expected: usize, got: usize },
```

**Struct variant** — вариант enum с именованными полями. В отличие от tuple variant (`Io(Error)`), здесь поля имеют имена: `expected` и `got`. В строке `#[error]` они подставляются по имени.

**`usize`** — беззнаковый целочисленный тип, размер которого равен разрядности платформы (8 байт на 64-bit). Используется для индексов и размеров.

```rust
    #[error("Connection rejected by peer: status {0}")]
    ConnectionRejected(u8),
```

**`u8`** — беззнаковое 8-битное целое (0..255).

```rust
    #[error("{0}")]
    Other(String),
```

**`String`** — владеющий (owned) строковый тип. В отличие от `&str` (заимствованная строковая ссылка), `String` хранит данные в куче и владеет ими.

```rust
pub type Result<T> = std::result::Result<T, ProxyError>;
```

**`pub type ... = ...`** — type alias (псевдоним типа). `Result<T>` становится сокращением для `std::result::Result<T, ProxyError>`. Это удобство: вместо `Result<(), ProxyError>` пишем `Result<()>`.

**`<T>`** — generic-параметр. `Result<T>` параметризован одним типом, второй (`ProxyError`) зафиксирован.

---

## 3. src/cli.rs — интерфейс командной строки

```rust
use clap::{Parser, Subcommand};
use std::path::PathBuf;
```

**`clap::{Parser, Subcommand}`** — импорт двух элементов из `clap` через фигурные скобки (grouped import).

**`PathBuf`** — владеющий путь файловой системы. Аналог `String`, но для путей (учитывает разделители ОС, кодировку и т.д.). `Path` — заимствованный аналог (как `&str` для `String`).

```rust
#[derive(Parser)]
#[command(name = "proxy", about = "Encrypted SOCKS5 tunnel over Noise protocol")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}
```

**`#[derive(Parser)]`** — процедурный макрос `clap`, который генерирует парсер CLI из структуры.

**`#[command(...)]`** — атрибут `clap` для настройки команды:
- `name` — имя программы в help-тексте
- `about` — описание программы

**`pub struct`** — публичная структура. Структуры в Rust — это основной способ группировки данных (аналог `struct` в C, `class` в Python).

**`#[command(subcommand)]`** — указывает `clap`, что это поле содержит подкоманды.

```rust
#[derive(Subcommand)]
pub enum Command {
    /// Generate Curve25519 keypair
    Keygen {
        /// Output directory for keys
        #[arg(long, default_value_os_t = default_key_dir())]
        output_dir: PathBuf,
    },
```

**`#[derive(Subcommand)]`** — делает enum набором подкоманд CLI.

**`/// ...`** — doc-комментарий. `clap` использует их как описание команд и аргументов в `--help`.

**`#[arg(long, default_value_os_t = ...)]`** — атрибут аргумента:
- `long` — принимает аргумент через `--output-dir` (clap конвертирует `_` → `-`)
- `default_value_os_t` — значение по умолчанию типа `OsString`/`PathBuf` (для путей с не-UTF8 символами)

```rust
    Server {
        #[arg(long)]
        connect: String,
        #[arg(long)]
        peer_key: String,
    },
    Client {
        #[arg(long, default_value = "0.0.0.0:443")]
        listen: String,
        #[arg(long)]
        peer_key: String,
        #[arg(long, default_value = "127.0.0.1:1080")]
        socks_bind: String,
    },
}
```

**`default_value = "..."`** — значение по умолчанию в виде строки (в отличие от `default_value_os_t` — для обычных `String`).

Каждый вариант enum (`Keygen`, `Server`, `Client`) — это отдельная подкоманда. Их поля — аргументы этой подкоманды.

**Обратный туннель**: `Server` использует `--connect` (подключается к клиенту), а `Client` — `--listen` (ждёт подключения от сервера). Это инвертирует TCP-роли, но логические роли (Noise initiator/responder, yamux Client/Server) остаются прежними.

```rust
fn default_key_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("proxy")
        .join("keys")
}
```

**`fn`** — объявление функции. Без `pub` — приватная (видна только в текущем модуле).

**`-> PathBuf`** — возвращаемый тип.

**`dirs::config_dir()`** — возвращает `Option<PathBuf>`: `Some(путь)` к `~/.config` на Linux, или `None` если определить невозможно.

**`Option<T>`** — enum с вариантами `Some(T)` и `None`. Замена `null`/`nil` из других языков — Rust не имеет null.

**`.unwrap_or_else(|| ...)`** — если `None`, вызвать замыкание и использовать его результат. `|| PathBuf::from(".")` — замыкание без аргументов.

**`||`** — синтаксис замыкания (closure) в Rust. `|| expr` — замыкание без параметров. `|x| expr` — с одним параметром. `|x, y| expr` — с двумя.

**`.join("proxy")`** — метод `PathBuf`, добавляющий компонент пути через разделитель ОС.

**Chaining (цепочка вызовов)** — `.unwrap_or_else(...)..join(...)..join(...)` — каждый метод возвращает `PathBuf`, на котором вызывается следующий метод.

---

## 4. src/main.rs — точка входа

```rust
mod cli;
mod client;
mod crypto;
mod error;
mod mux;
mod server;
mod socks5;
mod tunnel;
```

**`mod name;`** — объявление модуля. Компилятор ищет файл `src/name.rs` (или `src/name/mod.rs`). Это создаёт дерево модулей проекта. Порядок `mod` не влияет на компиляцию, но принято сортировать алфавитно.

```rust
use clap::Parser;
use cli::{Cli, Command};
use tracing_subscriber::EnvFilter;
```

**`use cli::{Cli, Command}`** — `cli` здесь ссылается на модуль `cli` из текущего крейта (объявлен выше через `mod cli`). В Rust 2024 edition `use` в корне крейта ищет по дереву модулей крейта и по внешним зависимостям.

```rust
#[tokio::main]
async fn main() -> error::Result<()> {
```

**`#[tokio::main]`** — процедурный макрос, который:
1. Создаёт tokio runtime
2. Оборачивает `async fn main()` в `runtime.block_on(main())`

Без него `async fn main` нельзя использовать, потому что `main()` в Rust должна быть обычной (не async) функцией.

**`async fn`** — асинхронная функция. Возвращает `Future`, который нужно `.await`-ить для получения результата.

**`-> error::Result<()>`** — возвращаемый тип. `error::Result<()>` раскрывается в `Result<(), ProxyError>`. `()` — unit type (аналог `void` в C).

```rust
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .init();
```

Инициализация системы логирования:
- `fmt()` — создать subscriber с текстовым форматированием
- `with_env_filter(...)` — фильтровать по переменной `RUST_LOG`
- `init()` — установить как глобальный subscriber

```rust
    let cli = Cli::parse();
```

**`let`** — объявление переменной. Тип определяется автоматически (type inference). `Cli::parse()` — парсинг аргументов командной строки (из `std::env::args()`).

```rust
    match cli.command {
        Command::Keygen { output_dir } => {
            crypto::generate_keypair(&output_dir)?;
        }
        Command::Server { connect, peer_key } => {
            server::run(&connect, &peer_key).await?;
        }
        Command::Client {
            listen,
            peer_key,
            socks_bind,
        } => {
            client::run(&listen, &peer_key, &socks_bind).await?;
        }
    }
```

**`match`** — pattern matching (сопоставление с образцом). В Rust `match` должен быть **исчерпывающим**: покрыть все возможные варианты enum.

**Деструктуризация enum**: `Command::Keygen { output_dir }` — извлекает поле `output_dir` из варианта `Keygen`. Имя переменной совпадает с именем поля (сокращённый синтаксис).

**`=>`** — разделитель между паттерном и телом ветки.

**`&output_dir`** — оператор `&` создаёт заимствование (reference). `&PathBuf` — неизменяемая ссылка на `PathBuf`. Функция получает ссылку, а не владение (ownership).

**`?`** — оператор распространения ошибки (error propagation). Если результат — `Err(e)`, функция сразу вернёт `Err(e.into())`. Если `Ok(v)` — извлечёт `v`. Работает только в функциях, возвращающих `Result` или `Option`.

**`.await`** — ожидание завершения `Future`. `server::run(...)` возвращает `Future<Output = Result<()>>`, `.await` приостанавливает текущую задачу до получения результата.

**`.await?`** — комбинация: сначала `.await` (получить `Result`), затем `?` (распространить ошибку).

```rust
    Ok(())
```

Последнее выражение в функции — возвращаемое значение (без точки с запятой). `Ok(())` — успешный результат с unit-значением.

---

## 5. src/crypto.rs — криптография и ключи

```rust
use crate::error::{ProxyError, Result};
```

**`crate::`** — абсолютный путь внутри текущего крейта. `crate::error` — модуль `error` в корне крейта.

```rust
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
```

**`as BASE64`** — переименование импорта. `STANDARD` становится доступен как `BASE64`.

**`Engine`** — трейт из `base64`. Нужен для вызова методов `.encode()` и `.decode()` на движке кодирования.

```rust
pub const NOISE_PARAMS: &str = "Noise_KK_25519_ChaChaPoly_BLAKE2s";
```

**`const`** — константа времени компиляции. Значение встраивается (inlined) везде, где используется.

**`&str`** — string slice (строковый срез). Заимствованная ссылка на последовательность UTF-8 байтов. В отличие от `String`, не владеет данными. Строковые литералы (`"..."`) имеют тип `&'static str` — живут всю программу.

```rust
pub fn noise_params() -> NoiseParams {
    NOISE_PARAMS.parse().expect("valid noise params")
}
```

**`.parse()`** — метод `&str`, реализующий `FromStr`. Возвращает `Result<T, E>` — пытается распарсить строку в нужный тип.

**`.expect("...")`** — аналог `.unwrap()`, но с сообщением при панике. Если `parse()` вернёт `Err`, программа аварийно завершится с указанным сообщением. Здесь это допустимо, потому что строка — константа и гарантированно валидна.

```rust
pub fn generate_keypair(output_dir: &Path) -> Result<()> {
    fs::create_dir_all(output_dir)?;
```

**`&Path`** — заимствование пути. `&Path` относится к `PathBuf` как `&str` к `String`.

**`fs::create_dir_all`** — создаёт директорию и все родительские (аналог `mkdir -p`). Возвращает `io::Result<()>`, а `?` конвертирует `io::Error` → `ProxyError::Io` через `#[from]`.

```rust
    let builder = Builder::new(noise_params());
    let keypair = builder.generate_keypair()?;
```

**`Builder`** — тип из `snow` для построения Noise-сессий. `.generate_keypair()` создаёт пару ключей Curve25519.

```rust
    let priv_b64 = BASE64.encode(&keypair.private);
    let pub_b64 = BASE64.encode(&keypair.public);
```

**`BASE64.encode(...)`** — вызов метода трейта `Engine` на значении `STANDARD`. Принимает `&[u8]` (срез байтов), возвращает `String`.

**`&keypair.private`** — заимствование поля `private` структуры `keypair`. Тип: `&Vec<u8>`, который автоматически приводится (coerces) к `&[u8]`.

```rust
    fs::write(&priv_path, &priv_b64)?;
```

**`fs::write`** — атомарная запись в файл. Принимает путь и содержимое.

```rust
    info!("Keys written to {}", output_dir.display());
    println!("Public key (base64): {pub_b64}");
```

**`info!(...)`** — макрос `tracing` для логирования на уровне INFO. Логи фильтруются через `RUST_LOG`.

**`println!(...)`** — вывод в stdout. `{pub_b64}` — встроенный формат (captured identifier): переменная `pub_b64` подставляется по имени. Отличие от `{}`: не нужно передавать аргумент отдельно.

**`.display()`** — метод `Path`/`PathBuf`, возвращающий `Display`-обёртку для форматирования пути.

```rust
pub fn load_key(key_str: &str) -> Result<Vec<u8>> {
    let b64 = if let Some(path) = key_str.strip_prefix('@') {
        fs::read_to_string(path)?.trim().to_string()
    } else {
        key_str.to_string()
    };
```

**`if let Some(path) = expr`** — pattern matching в `if`. Если `strip_prefix('@')` вернёт `Some(path)`, выполняется первая ветка. Иначе — `else`.

**`.strip_prefix('@')`** — метод `&str`, возвращающий `Option<&str>`. Если строка начинается с `@`, возвращает `Some` с остатком. Иначе `None`.

**`.trim()`** — удаляет пробелы и переносы строк с обоих концов. Возвращает `&str`.

**`.to_string()`** — конвертирует `&str` в `String` (копирует данные в кучу).

**`Vec<u8>`** — динамический массив байтов. Владеющий тип (данные в куче). `&[u8]` — его заимствованный аналог (срез).

```rust
    let bytes = BASE64.decode(&b64)?;
    if bytes.len() != 32 {
        return Err(ProxyError::InvalidKeyLength {
            expected: 32,
            got: bytes.len(),
        });
    }
    Ok(bytes)
}
```

**`return Err(...)`** — ранний возврат ошибки. Без `return` можно использовать `?`, но здесь ошибка конструируется вручную.

**`ProxyError::InvalidKeyLength { expected: 32, got: bytes.len() }`** — создание struct variant enum с именованными полями.

```rust
pub fn load_private_key() -> Result<Vec<u8>> {
    let key_dir = dirs::config_dir()
        .unwrap_or_else(|| Path::new(".").to_path_buf())
        .join("proxy")
        .join("keys");
    let priv_path = key_dir.join("private.key");
    load_key(&format!("@{}", priv_path.display()))
}
```

**`format!(...)`** — макрос форматирования строки. Аналог `println!`, но возвращает `String` вместо вывода в stdout.

**`Path::new(".").to_path_buf()`** — создание `&Path` из строкового литерала, затем конвертация в `PathBuf` (владеющий тип).

```rust
pub fn build_initiator(local_private: &[u8], remote_public: &[u8]) -> Result<snow::HandshakeState> {
    Ok(Builder::new(noise_params())
        .local_private_key(local_private)
        .remote_public_key(remote_public)
        .build_initiator()?)
}
```

**`&[u8]`** — slice (срез) байтов. Заимствование непрерывной последовательности байтов в памяти. Может ссылаться на часть `Vec<u8>`, массива `[u8; N]` или другого среза.

**Builder pattern** — цепочка вызовов `.method(arg)`, каждый из которых возвращает `Self` (или `&mut Self`). В конце `.build_initiator()` собирает финальный объект.

**`Ok(...?)`** — оператор `?` внутри `Ok()`. `build_initiator()` возвращает `Result<HandshakeState, snow::Error>`. `?` извлекает значение или конвертирует ошибку в `ProxyError::Noise`. Затем `Ok(...)` оборачивает в `Result::Ok`.

---

## 6. src/tunnel.rs — шифрованный туннель

Это самый сложный файл проекта. Он реализует NoiseTunnel — обёртку над TCP-соединением, которая шифрует все данные через Noise protocol и предоставляет интерфейс `futures::io::AsyncRead/AsyncWrite` для yamux.

```rust
use crate::error::Result;
use futures::io::{AsyncRead, AsyncWrite};
use snow::TransportState;
use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio::io::{AsyncRead as TokioAsyncRead, AsyncReadExt, AsyncWrite as TokioAsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
```

**`AsyncRead as TokioAsyncRead`** — переименование при импорте. Нужно потому что в `futures::io` и `tokio::io` есть трейты с одинаковыми именами.

**`Pin`** — обёртка, гарантирующая что значение не будет перемещено в памяти. Нужна для self-referential структур (каковыми являются Future). Подробнее ниже.

**`Context`** — контекст задачи, содержит `Waker` для пробуждения задачи при готовности данных.

**`Poll`** — enum с вариантами `Ready(T)` и `Pending`. Результат `poll_*` методов.

```rust
const MAX_PLAINTEXT: usize = 65500;
```

Максимальный размер plaintext в одном Noise-сообщении. Noise ограничивает ciphertext до 65535 байт, AEAD-тег занимает 16 байт.

### Handshake-функции

```rust
pub async fn handshake_initiator(
    mut stream: TcpStream,
    mut state: snow::HandshakeState,
) -> Result<NoiseTunnel> {
```

**`mut stream: TcpStream`** — передача владения (move) с мутабельной привязкой. `mut` позволяет изменять `stream` внутри функции. Вызывающий код теряет доступ к `stream` после вызова.

```rust
    let mut buf = vec![0u8; 65535];
```

**`vec![value; count]`** — макрос создания `Vec<u8>` из 65535 нулевых байтов. `0u8` — литерал типа `u8` со значением 0. Суффикс `u8` явно задаёт тип.

```rust
    // -> e, es, ss
    let len = state.write_message(&[], &mut buf)?;
    send_frame(&mut stream, &buf[..len]).await?;
```

**`&[]`** — пустой срез (empty slice). Handshake-сообщения не содержат payload.

**`&mut buf`** — мутабельная ссылка. `write_message` записывает шифрованное сообщение в `buf`.

**`&buf[..len]`** — slice syntax (синтаксис срезов): берёт первые `len` байтов. `[start..end]` — диапазон от `start` до `end` (не включая). `[..end]` = `[0..end]`.

```rust
    let frame = recv_frame(&mut stream).await?;
    state.read_message(&frame, &mut buf)?;

    let transport = state.into_transport_mode()?;
    Ok(NoiseTunnel::new(stream, transport))
}
```

**`.into_transport_mode()`** — consuming метод (берёт `self` по значению, не `&self`). Потребляет `HandshakeState` и возвращает `TransportState`. После вызова `state` больше нельзя использовать.

### Вспомогательные функции фрейминга

```rust
async fn send_frame(stream: &mut TcpStream, data: &[u8]) -> io::Result<()> {
    let len = data.len() as u16;
    stream.write_all(&len.to_be_bytes()).await?;
    stream.write_all(data).await?;
    stream.flush().await?;
    Ok(())
}
```

**`as u16`** — приведение типа (cast). `data.len()` возвращает `usize`, мы приводим к `u16`. Если значение больше 65535, оно будет усечено (без паники).

**`.to_be_bytes()`** — конвертация числа в массив байтов в Big Endian порядке. `u16` → `[u8; 2]`.

**`stream.write_all(...).await?`** — записать все байты в поток. В отличие от `.write()`, гарантирует запись полностью (повторяет при частичной записи).

```rust
async fn recv_frame(stream: &mut TcpStream) -> io::Result<Vec<u8>> {
    let mut len_buf = [0u8; 2];
    stream.read_exact(&mut len_buf).await?;
    let len = u16::from_be_bytes(len_buf) as usize;
    let mut buf = vec![0u8; len];
    stream.read_exact(&mut buf).await?;
    Ok(buf)
}
```

**`[0u8; 2]`** — массив фиксированного размера: 2 элемента типа `u8`, инициализированные нулями. `[T; N]` — массив на стеке (в отличие от `Vec<T>` на куче).

**`u16::from_be_bytes(len_buf)`** — обратная операция: `[u8; 2]` → `u16` в Big Endian.

### Структура NoiseTunnel

```rust
pub struct NoiseTunnel {
    transport: TransportState,
    raw: TcpStream,
    write_buf: Vec<u8>,
    write_pos: usize,
    read_state: ReadState,
    decrypt_buf: Vec<u8>,
    decrypt_pos: usize,
    decrypt_len: usize,
}
```

Поля разделены на две группы:
- **Write state**: `write_buf` (зашифрованный кадр для отправки), `write_pos` (сколько уже отправлено)
- **Read state**: `read_state` (конечный автомат чтения), `decrypt_buf` (расшифрованные данные), `decrypt_pos/decrypt_len` (позиция и размер буфера)

```rust
enum ReadState {
    ReadingLen { buf: [u8; 2], filled: usize },
    ReadingBody { buf: Vec<u8>, filled: usize },
}
```

**Конечный автомат (state machine)** для чтения зашифрованных кадров:
1. `ReadingLen` — читаем 2 байта длины
2. `ReadingBody` — читаем тело кадра (`filled` отслеживает прогресс)

Без `pub` — enum виден только в текущем модуле (приватный).

### Реализация AsyncRead

```rust
impl AsyncRead for NoiseTunnel {
```

**`impl Trait for Type`** — реализация трейта для типа. Это аналог интерфейсов в Java/Go, но с ключевым отличием: трейты можно реализовать для *чужих* типов (orphan rules ограничивают это).

```rust
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut [u8],
    ) -> Poll<io::Result<usize>> {
```

**`self: Pin<&mut Self>`** — receiver с pinning. `Pin` гарантирует, что `self` не будет перемещён в памяти. Это необходимо для `AsyncRead`, потому что Future могут хранить ссылки на собственные поля.

**`Context<'_>`** — контекст с anonymous lifetime `'_`. `'_` значит «компилятор, выведи lifetime сам». `Context` содержит `Waker` — механизм, через который runtime уведомляет задачу о готовности.

**`Poll<io::Result<usize>>`** — возвращаемый тип poll-метода:
- `Poll::Ready(Ok(n))` — прочитано `n` байт
- `Poll::Ready(Err(e))` — ошибка
- `Poll::Pending` — данные ещё не готовы, задача будет разбужена через `Waker`

```rust
        let this = self.get_mut();
```

**`Pin::get_mut()`** — получить `&mut Self` из `Pin<&mut Self>`. Безопасно потому что `NoiseTunnel: Unpin` (объявлено ниже).

```rust
        if this.decrypt_pos < this.decrypt_len {
            let n = std::cmp::min(buf.len(), this.decrypt_len - this.decrypt_pos);
            buf[..n].copy_from_slice(&this.decrypt_buf[this.decrypt_pos..this.decrypt_pos + n]);
            this.decrypt_pos += n;
            return Poll::Ready(Ok(n));
        }
```

**Буферизация расшифрованных данных**: если в `decrypt_buf` остались нечитанные байты, копируем их в буфер вызывающего. `copy_from_slice` — копирование среза байтов.

**`std::cmp::min`** — минимум двух значений. Берём меньшее из размера буфера вызывающего и доступных данных.

```rust
        loop {
            match &mut this.read_state {
                ReadState::ReadingLen { buf: len_buf, filled } => {
```

**`match &mut this.read_state`** — pattern matching по мутабельной ссылке. `&mut` позволяет модифицировать поля внутри match-веток.

**Деструктуризация с переименованием**: `buf: len_buf` — поле `buf` структуры `ReadingLen` привязывается к имени `len_buf` (чтобы не конфликтовать с параметром `buf` функции).

```rust
                    let mut tokio_buf = tokio::io::ReadBuf::new(&mut len_buf[*filled..]);
                    match Pin::new(&mut this.raw).poll_read(cx, &mut tokio_buf) {
```

**`ReadBuf`** — обёртка tokio над `&mut [u8]` с отслеживанием заполненности. tokio `AsyncRead::poll_read` принимает `ReadBuf`, а не просто `&mut [u8]`.

**`*filled`** — разыменование (dereference) мутабельной ссылки `&mut usize`. Нужно для использования значения в `..` (range).

**`Pin::new(&mut this.raw)`** — оборачиваем мутабельную ссылку на `TcpStream` в `Pin`. `TcpStream: Unpin`, поэтому это безопасно.

```rust
                        Poll::Pending => return Poll::Pending,
                        Poll::Ready(Err(e)) => return Poll::Ready(Err(e)),
                        Poll::Ready(Ok(())) => {
                            let n = tokio_buf.filled().len();
                            if n == 0 {
                                return Poll::Ready(Ok(0)); // EOF
                            }
```

**`Ok(0)` для чтения** — конвенция: 0 прочитанных байт означает EOF (конец потока).

```rust
                            *filled += n;
                            if *filled == 2 {
                                let frame_len = u16::from_be_bytes(*len_buf) as usize;
                                this.read_state = ReadState::ReadingBody {
                                    buf: vec![0u8; frame_len],
                                    filled: 0,
                                };
                            }
```

**Смена состояния автомата**: когда 2 байта длины прочитаны, переходим в `ReadingBody`. `*len_buf` — разыменование `&mut [u8; 2]` до `[u8; 2]`.

```rust
                        let plaintext_len = this
                            .transport
                            .read_message(body_buf, &mut this.decrypt_buf)
                            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
```

**`.map_err(|e| ...)`** — трансформирует `Err(snow::Error)` в `Err(io::Error)`. Нужно потому что `poll_read` возвращает `io::Result`, а не наш `Result`. Замыкание `|e| io::Error::new(...)` конвертирует тип ошибки.

**`?` в poll-функции** — `poll_read` возвращает `Poll<io::Result<usize>>`. Оператор `?` на `io::Result` работает так: `Err(e)` → `return Poll::Ready(Err(e))`.

### Реализация AsyncWrite

```rust
impl AsyncWrite for NoiseTunnel {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = self.get_mut();

        while this.write_pos < this.write_buf.len() {
            match Pin::new(&mut this.raw).poll_write(cx, &this.write_buf[this.write_pos..]) {
```

**Дозапись предыдущего кадра**: если предыдущий зашифрованный кадр ещё не полностью отправлен, продолжаем отправку. `this.write_buf[this.write_pos..]` — срез от позиции `write_pos` до конца.

```rust
        let to_send = std::cmp::min(buf.len(), MAX_PLAINTEXT);
        let mut encrypt_buf = vec![0u8; to_send + 16];
        let cipher_len = this
            .transport
            .write_message(&buf[..to_send], &mut encrypt_buf)
            .map_err(|e| io::Error::new(io::ErrorKind::Other, e))?;
```

**`+ 16`** — дополнительное место для AEAD тега (Poly1305: 16 байт).

**`write_message`** — шифрование plaintext в ciphertext через Noise Transport.

```rust
        this.write_buf.clear();
        this.write_buf.reserve(2 + cipher_len);
        this.write_buf.extend_from_slice(&frame_len.to_be_bytes());
        this.write_buf.extend_from_slice(&encrypt_buf[..cipher_len]);
        this.write_pos = 0;
```

**`Vec` методы**:
- `.clear()` — очищает содержимое без деаллокации
- `.reserve(n)` — гарантирует место для `n` дополнительных элементов
- `.extend_from_slice(...)` — добавляет байты в конец

```rust
        match Pin::new(&mut this.raw).poll_write(cx, &this.write_buf) {
            Poll::Pending => Poll::Pending,
            Poll::Ready(Err(e)) => Poll::Ready(Err(e)),
            Poll::Ready(Ok(n)) => {
                this.write_pos = n;
                Poll::Ready(Ok(to_send))
            }
        }
```

**Возвращаем количество plaintext байтов** (`to_send`), хотя реально записали зашифрованный кадр. Вызывающий код (yamux) думает, что записал `to_send` байтов plaintext.

```rust
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
```

`poll_flush` — дозаписывает оставшиеся байты из `write_buf` и вызывает `flush` на TCP-сокете.

```rust
    fn poll_close(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = self.get_mut();
        Pin::new(&mut this.raw).poll_shutdown(cx)
    }
```

**`poll_close` vs `poll_shutdown`**: `futures::AsyncWrite` называет метод `poll_close`, а `tokio::AsyncWrite` — `poll_shutdown`. Здесь мы реализуем futures-вариант, делегируя в tokio-вариант.

```rust
impl Unpin for NoiseTunnel {}
```

**`Unpin`** — маркерный трейт, указывающий что тип можно безопасно перемещать после закрепления (pinning). Все обычные типы — `Unpin`. Мы объявляем это явно, чтобы `Pin::get_mut()` и `Pin::new()` работали без unsafe.

---

## 7. src/mux.rs — мультиплексирование

```rust
use crate::tunnel::NoiseTunnel;
use yamux::{Config, Connection, Mode, Stream};
```

```rust
pub fn server_connection(tunnel: NoiseTunnel) -> Connection<NoiseTunnel> {
    Connection::new(tunnel, Config::default(), Mode::Server)
}
```

**`Connection<NoiseTunnel>`** — generic-тип. `Connection` параметризован типом транспорта. `yamux` требует `futures::AsyncRead + AsyncWrite` — наш `NoiseTunnel` их реализует.

**`Config::default()`** — создание конфигурации со значениями по умолчанию. `Default` — стандартный трейт Rust.

**`Mode::Server`** / **`Mode::Client`** — yamux определяет роль соединения для выделения stream ID (чётные/нечётные).

```rust
pub async fn next_inbound(
    connection: &mut Connection<NoiseTunnel>,
) -> Option<Result<Stream, yamux::ConnectionError>> {
    futures::future::poll_fn(|cx| connection.poll_next_inbound(cx)).await
}
```

**`poll_fn`** — утилита из `futures`, создающая `Future` из poll-функции. Принимает замыкание `|cx| -> Poll<T>`, вызывает его при каждом poll.

**`|cx|`** — замыкание с одним параметром `cx` (тип выводится автоматически).

**`Option<Result<Stream, ...>>`** — `None` означает конец соединения, `Some(Ok(stream))` — новый входящий поток, `Some(Err(e))` — ошибка.

```rust
pub async fn open_stream(
    connection: &mut Connection<NoiseTunnel>,
) -> Result<Stream, yamux::ConnectionError> {
    futures::future::poll_fn(|cx| connection.poll_new_outbound(cx)).await
}
```

Аналогично для открытия нового исходящего потока.

---

## 8. src/socks5.rs — SOCKS5 протокол

```rust
const SOCKS5_VERSION: u8 = 0x05;
const CMD_CONNECT: u8 = 0x01;
const ATYP_IPV4: u8 = 0x01;
const ATYP_DOMAIN: u8 = 0x03;
const ATYP_IPV6: u8 = 0x04;
const REP_SUCCESS: u8 = 0x00;
const REP_GENERAL_FAILURE: u8 = 0x01;
const REP_COMMAND_NOT_SUPPORTED: u8 = 0x07;
```

**Константы протокола** — значения из RFC 1928 (SOCKS5). `0x05` — шестнадцатеричный литерал.

```rust
pub struct ConnectRequest {
    pub host: String,
    pub port: u16,
}
```

Простая структура данных (DTO) для передачи результата парсинга.

```rust
pub async fn handshake(stream: &mut TcpStream) -> io::Result<ConnectRequest> {
```

**`&mut TcpStream`** — мутабельная ссылка. Нужна для чтения и записи в поток.

**`io::Result<ConnectRequest>`** — `Result<ConnectRequest, io::Error>`.

```rust
    let version = stream.read_u8().await?;
    if version != SOCKS5_VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("unsupported SOCKS version: {version}"),
        ));
    }
```

**`stream.read_u8()`** — метод из `tokio::io::AsyncReadExt`, читает один байт. Возвращает `u8`.

**`io::Error::new(kind, message)`** — создание ошибки ввода/вывода с категорией и описанием.

**`io::ErrorKind::InvalidData`** — одна из стандартных категорий IO-ошибок.

```rust
    let nmethods = stream.read_u8().await? as usize;
    let mut methods = vec![0u8; nmethods];
    stream.read_exact(&mut methods).await?;
```

**`as usize`** — приведение `u8` (0..255) к `usize`. Нужно потому что `vec!` ожидает `usize` для размера.

```rust
    if !methods.contains(&0x00) {
        stream.write_all(&[SOCKS5_VERSION, 0xFF]).await?;
```

**`.contains(&0x00)`** — метод среза, проверяет наличие элемента. Принимает `&u8`, поэтому `&0x00`.

**`&[SOCKS5_VERSION, 0xFF]`** — ссылка на массив-литерал из двух байтов. Компилятор размещает его на стеке.

```rust
    let host = match atyp {
        ATYP_IPV4 => {
            let mut buf = [0u8; 4];
            stream.read_exact(&mut buf).await?;
            format!("{}.{}.{}.{}", buf[0], buf[1], buf[2], buf[3])
        }
```

**`match` с возвратом значения**: каждая ветка возвращает `String`, результат присваивается `host`.

```rust
        ATYP_DOMAIN => {
            let len = stream.read_u8().await? as usize;
            let mut buf = vec![0u8; len];
            stream.read_exact(&mut buf).await?;
            String::from_utf8(buf).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?
        }
```

**`String::from_utf8(buf)`** — конвертация `Vec<u8>` в `String`. Потребляет `buf` (move). Возвращает `Result<String, FromUtf8Error>`.

```rust
        ATYP_IPV6 => {
            let mut buf = [0u8; 16];
            stream.read_exact(&mut buf).await?;
            let addr: std::net::Ipv6Addr = buf.into();
            format!("[{addr}]")
        }
```

**`buf.into()`** — конвертация `[u8; 16]` в `Ipv6Addr` через трейт `From`/`Into`. `.into()` — вызов `Into::into()`, компилятор определяет целевой тип из аннотации `let addr: Ipv6Addr`.

```rust
        _ => {
            send_reply(stream, REP_GENERAL_FAILURE).await?;
            return Err(io::Error::new(...));
        }
    };
```

**`_`** — wildcard pattern, ловит все остальные значения. Обеспечивает исчерпывающий `match`.

```rust
    let port = stream.read_u16().await?;
```

**`read_u16()`** — метод `AsyncReadExt`, читает 2 байта Big Endian и возвращает `u16`.

```rust
pub async fn send_reply(stream: &mut TcpStream, rep: u8) -> io::Result<()> {
    let reply = [SOCKS5_VERSION, rep, 0x00, ATYP_IPV4, 0, 0, 0, 0, 0, 0];
    stream.write_all(&reply).await?;
    stream.flush().await?;
    Ok(())
}
```

**`[SOCKS5_VERSION, rep, ...]`** — массив `[u8; 10]` на стеке. Все элементы — `u8`.

---

## 9. src/server.rs — серверная логика

```rust
use crate::crypto;
use crate::error::Result;
use crate::mux;
use crate::tunnel;
use futures::io::{AsyncReadExt, AsyncWriteExt};
use tokio::io::{AsyncReadExt as TokioReadExt, AsyncWriteExt as TokioWriteExt};
use tokio::net::TcpStream;
use tracing::{error, info, warn};
use yamux::Stream as YamuxStream;
```

**`AsyncReadExt as TokioReadExt`** — переименование: `futures` и `tokio` имеют одноимённые extension-трейты. Мы используем оба, поэтому переименовываем.

**`Stream as YamuxStream`** — переименование для ясности: `Stream` слишком общее имя.

Обратите внимание: `TcpListener` больше не импортируется — сервер не слушает, а подключается к клиенту.

```rust
pub async fn run(client_addr: &str, peer_key_str: &str) -> Result<()> {
    let local_private = crypto::load_private_key()?;
    let remote_public = crypto::load_key(peer_key_str)?;

    loop {
        info!("Connecting to client at {client_addr}");
        match TcpStream::connect(client_addr).await {
            Ok(stream) => {
                info!("TCP connected to {client_addr}, starting Noise handshake");
                if let Err(e) = handle_tunnel(stream, &local_private, &remote_public).await {
                    error!("Tunnel failed: {e}");
                }
            }
            Err(e) => {
                error!("Failed to connect to {client_addr}: {e}");
            }
        }
        info!("Reconnecting in 3 seconds...");
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
}
```

**Обратный туннель**: вместо `TcpListener::bind` + accept loop сервер использует `TcpStream::connect` — сам подключается к клиенту. Это обходит файрволы, блокирующие входящие соединения на ноутбуке.

**Reconnect loop**: внешний `loop` обеспечивает автоматическое переподключение. Если туннель разрывается или соединение не удаётся, сервер ждёт 3 секунды и пробует снова.

**`tokio::time::sleep`** — асинхронная пауза. Не блокирует thread, а возвращает `Future`, который завершается через указанное время.

**`if let Err(e) = expr`** — pattern matching в `if`: если результат — `Err`, привязать ошибку к `e` и выполнить тело. Если `Ok` — ничего не делать.

### handle_tunnel

```rust
async fn handle_tunnel(stream: TcpStream, local_private: &[u8], remote_public: &[u8]) -> Result<()> {
    let handshake = crypto::build_responder(local_private, remote_public)?;
    let noise_tunnel = tunnel::handshake_responder(stream, handshake).await?;

    let mut connection = mux::server_connection(noise_tunnel);

    while let Some(result) = mux::next_inbound(&mut connection).await {
```

**`while let Some(result) = expr`** — цикл с pattern matching. Выполняется пока `next_inbound` возвращает `Some(...)`. Когда `None` — цикл прерывается.

```rust
        match result {
            Ok(stream) => {
                tokio::spawn(async move {
                    if let Err(e) = handle_stream(stream).await {
                        warn!("Stream error: {e}");
                    }
                });
            }
            Err(e) => {
                error!("Yamux connection error: {e}");
                break;
            }
        }
```

**`break`** — выход из цикла `while let`.

### handle_stream

```rust
async fn handle_stream(mut stream: YamuxStream) -> Result<()> {
    let mut addr_len_buf = [0u8; 2];
    stream.read_exact(&mut addr_len_buf).await?;
    let addr_len = u16::from_be_bytes(addr_len_buf) as usize;
```

Чтение target header — внутреннего протокола.

```rust
    let target_addr =
        String::from_utf8(addr_buf).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
```

**`.map_err(|e| ...)?`** — трансформация ошибки перед `?`. `FromUtf8Error` → `io::Error` → `ProxyError::Io`.

```rust
    let tcp_stream = match TcpStream::connect(&target).await {
        Ok(s) => {
            stream.write_all(&[0u8]).await?;
            stream.flush().await?;
            s
        }
        Err(e) => {
            warn!("Failed to connect to {target}: {e}");
            stream.write_all(&[1u8]).await?;
            stream.flush().await?;
            stream.close().await?;
            return Ok(());
        }
    };
```

**`match` как выражение с ранним возвратом**: ветка `Ok` возвращает `s` (значение `tcp_stream`). Ветка `Err` делает `return Ok(())` — это не ошибка вызывающего, мы уже уведомили клиента.

### Bidirectional copy

```rust
    let (mut yamux_read, mut yamux_write) = AsyncReadExt::split(&mut stream);
    let (mut tcp_read, mut tcp_write) = tokio::io::split(tcp_stream);
```

**`split`** — разделение потока на read-half и write-half. Позволяет одновременно читать и писать:
- `futures::AsyncReadExt::split` — для futures-типов (yamux Stream)
- `tokio::io::split` — для tokio-типов (TcpStream). Использует `Arc<Mutex<>>` внутри.

```rust
    let client_to_target = async {
        let mut buf = vec![0u8; 8192];
        loop {
            let n = futures::io::AsyncReadExt::read(&mut yamux_read, &mut buf).await?;
            if n == 0 {
                break;
            }
            tcp_write.write_all(&buf[..n]).await?;
            tcp_write.flush().await?;
        }
        tcp_write.shutdown().await?;
        Ok::<_, std::io::Error>(())
    };
```

**`async { ... }`** — анонимный async блок (без `move`). Создаёт `Future`, который можно `.await`-ить.

**`futures::io::AsyncReadExt::read(...)`** — полный квалифицированный вызов (UFCS — Universal Function Call Syntax). Нужен потому что `yamux_read` реализует и `futures::AsyncReadExt`, и мы хотим вызвать именно `futures`-версию.

**`Ok::<_, std::io::Error>(())`** — turbofish syntax на `Ok`. Анонимный async блок не имеет именованного типа возврата, поэтому компилятору нужна подсказка о типе `Result`. `_` — «выведи первый параметр сам» (это `()`), `std::io::Error` — тип ошибки.

```rust
    let _ = tokio::join!(client_to_target, target_to_client);
```

**`tokio::join!`** — макрос для параллельного выполнения нескольких Future. В отличие от последовательного `.await`, обе копии данных работают одновременно.

**`let _ = ...`** — привязка к `_` игнорирует значение (отбрасывает). Мы уже обрабатываем ошибки ниже.

---

## 10. src/client.rs — клиентская логика

```rust
use crate::tunnel::{self, NoiseTunnel};
```

**`self`** в use — импортирует сам модуль как имя. `tunnel::handshake_initiator(...)` и тип `NoiseTunnel` доступны одновременно.

```rust
use tokio::sync::mpsc;
```

**`mpsc`** — Multi-Producer, Single-Consumer канал. Асинхронная очередь сообщений.

```rust
use yamux::{Connection, Stream as YamuxStream};
```

### Структура SocksClient

```rust
struct SocksClient {
    stream: TcpStream,
    host: String,
    port: u16,
}
```

Без `pub` — приватная структура, используется только внутри модуля. Содержит данные SOCKS5-клиента после handshake.

### Функция run

```rust
pub async fn run(listen_addr: &str, peer_key_str: &str, socks_bind: &str) -> Result<()> {
    let local_private = crypto::load_private_key()?;
    let remote_public = crypto::load_key(peer_key_str)?;

    let listener = TcpListener::bind(listen_addr).await?;
    info!("Waiting for server connection on {listen_addr}");
    let (stream, addr) = listener.accept().await?;
    info!("Server connected from {addr}, starting Noise handshake");

    let handshake = crypto::build_initiator(&local_private, &remote_public)?;
    let noise_tunnel = tunnel::handshake_initiator(stream, handshake).await?;

    let connection = mux::client_connection(noise_tunnel);
```

**Обратный туннель**: вместо `TcpStream::connect` к серверу, клиент теперь слушает TCP-порт (`TcpListener::bind`) и ждёт входящее подключение от сервера. После `accept()` клиент по-прежнему выступает Noise initiator — TCP-роли не влияют на криптографические роли.

```rust
    let (tx, rx) = mpsc::channel::<SocksClient>(64);
```

**`mpsc::channel::<SocksClient>(64)`** — создание канала с буфером на 64 элемента. Возвращает `(Sender<T>, Receiver<T>)`. `::<SocksClient>` — turbofish, явно указывает тип элементов.

```rust
    tokio::spawn(connection_driver(connection, rx));
```

Запускаем task, владеющий yamux Connection.

```rust
    loop {
        let (mut socks_stream, addr) = listener.accept().await?;
        let tx = tx.clone();
```

**`tx.clone()`** — клонирование `Sender`. `mpsc::Sender` можно клонировать (Multi-Producer). Каждый spawned task получает свою копию.

```rust
        tokio::spawn(async move {
            match socks5::handshake(&mut socks_stream).await {
                Ok(request) => {
                    let client = SocksClient {
                        stream: socks_stream,
                        host: request.host,
                        port: request.port,
                    };
                    if tx.send(client).await.is_err() {
                        error!("Connection driver shut down");
                    }
                }
```

**`tx.send(client).await`** — отправка сообщения в канал. Возвращает `Result<(), SendError<T>>`. `await` — может заблокировать если буфер полон.

**`.is_err()`** — проверяет, является ли `Result` вариантом `Err`. Если `true` — receiver закрыт.

### connection_driver

```rust
async fn connection_driver(
    mut connection: Connection<NoiseTunnel>,
    mut rx: mpsc::Receiver<SocksClient>,
) {
    loop {
        tokio::select! {
```

**`tokio::select!`** — макрос для ожидания первого готового Future из нескольких. Аналог `select` в Go. Когда один из Future готов, остальные отменяются (drop).

```rust
            inbound = futures::future::poll_fn(|cx| connection.poll_next_inbound(cx)) => {
                match inbound {
                    Some(Ok(_)) => warn!("Unexpected inbound stream from server"),
                    Some(Err(e)) => { ... break; }
                    None => { ... break; }
                }
            }
```

**Первая ветка select**: поддерживает yamux connection живым. `poll_next_inbound` обрабатывает keepalive и входящие потоки.

```rust
            client = rx.recv() => {
                let Some(client) = client else {
                    info!("All SOCKS5 listeners dropped, shutting down");
                    break;
                };
```

**`let Some(client) = client else { ... }`** — let-else statement (Rust 1.65+). Если pattern не совпадает (т.е. `client` = `None`), выполняется `else`-блок, который обязан diverge (`break`, `return`, `panic!`).

**`rx.recv()`** — получение следующего сообщения из канала. `None` — все sender'ы закрыты.

```rust
                match futures::future::poll_fn(|cx| connection.poll_new_outbound(cx)).await {
                    Ok(yamux_stream) => {
                        tokio::spawn(relay(client, yamux_stream));
                    }
```

Открытие нового yamux stream и запуск relay task.

### relay

```rust
async fn relay(client: SocksClient, mut yamux_stream: YamuxStream) {
    let SocksClient {
        mut stream,
        host,
        port,
    } = client;
```

**`let SocksClient { mut stream, host, port } = client`** — деструктуризация структуры. Извлекаем поля в отдельные переменные. `mut stream` — stream будет изменяемым.

```rust
    if let Err(e) = async {
        yamux_stream.write_all(&addr_len.to_be_bytes()).await?;
        yamux_stream.write_all(addr_bytes).await?;
        yamux_stream.write_all(&port.to_be_bytes()).await?;
        yamux_stream.flush().await?;
        Ok::<_, std::io::Error>(())
    }
    .await
    {
```

**`if let Err(e) = async { ... }.await`** — inline async блок используется как «try-block» (которого пока нет в стабильном Rust). Блок возвращает `Result`, и если он `Err`, выполняется обработка ошибки.

**`.await` после `}`** — ожидание async блока. Синтаксис может выглядеть необычно из-за переноса строки.

```rust
    let (mut yamux_read, mut yamux_write) = AsyncReadExt::split(&mut yamux_stream);
    let (mut tcp_read, mut tcp_write) = tokio::io::split(stream);
```

Разделение потоков для одновременного чтения/записи в обе стороны.

```rust
    let socks_to_tunnel = async {
        let mut buf = vec![0u8; 8192];
        loop {
            let n = TokioReadExt::read(&mut tcp_read, &mut buf).await?;
            if n == 0 { break; }
            yamux_write.write_all(&buf[..n]).await?;
            yamux_write.flush().await?;
        }
        yamux_write.close().await?;
        Ok::<_, std::io::Error>(())
    };
```

Копирование данных SOCKS5 клиент → yamux stream (→ сервер → target).

```rust
    let (r1, r2) = tokio::join!(socks_to_tunnel, tunnel_to_socks);
    if let Err(e) = r1 {
        warn!("socks→tunnel copy error for {target}: {e}");
    }
    if let Err(e) = r2 {
        warn!("tunnel→socks copy error for {target}: {e}");
    }
```

**`let (r1, r2) = tokio::join!(...)`** — деструктуризация кортежа результатов. Каждый `r1`, `r2` — `Result<(), io::Error>`.

---

## Справочник синтаксических конструкций

| Конструкция | Пример | Объяснение |
|------------|--------|------------|
| `mod name;` | `mod crypto;` | Объявление модуля (файл `name.rs`) |
| `use path::item;` | `use clap::Parser;` | Импорт в область видимости |
| `crate::` | `crate::error::Result` | Корень текущего крейта |
| `pub` | `pub fn run(...)` | Публичная видимость |
| `struct` | `struct Cli { ... }` | Определение структуры |
| `enum` | `enum Command { ... }` | Определение перечисления |
| Tuple variant | `Io(Error)` | Вариант enum с позиционными полями |
| Struct variant | `InvalidKeyLength { expected, got }` | Вариант enum с именованными полями |
| `#[derive(...)]` | `#[derive(Debug, Error)]` | Автоматическая реализация трейтов |
| `#[command(...)]` | `#[command(subcommand)]` | Атрибут clap |
| `#[arg(...)]` | `#[arg(long)]` | Атрибут аргумента clap |
| `#[from]` | `Io(#[from] io::Error)` | Auto-impl `From` (thiserror) |
| `#[error("...")]` | `#[error("IO: {0}")]` | Шаблон Display (thiserror) |
| `type Alias<T> = ...` | `type Result<T> = ...` | Псевдоним типа |
| `fn` / `async fn` | `async fn run(...)` | Функция / асинхронная функция |
| `-> Type` | `-> Result<()>` | Возвращаемый тип |
| `.await` | `stream.read_u8().await` | Ожидание Future |
| `?` | `fs::write(...)?` | Распространение ошибки |
| `let` | `let x = 5;` | Привязка переменной |
| `let mut` | `let mut buf = vec![]` | Мутабельная привязка |
| `match` | `match cmd { ... }` | Сопоставление с образцом |
| `if let` | `if let Some(x) = opt` | Условное сопоставление |
| `let ... else` | `let Some(x) = v else { break }` | Let с diverge-блоком |
| `while let` | `while let Some(r) = ...` | Цикл с pattern matching |
| `loop` | `loop { ... }` | Бесконечный цикл |
| `break` | `break;` | Выход из цикла |
| `return` | `return Err(...)` | Ранний возврат |
| `&` / `&mut` | `&buf` / `&mut stream` | Заимствование / мутабельное |
| `&[u8]` | `fn f(data: &[u8])` | Срез байтов (заимствованный) |
| `Vec<u8>` | `let v = vec![0u8; 10]` | Владеющий динамический массив |
| `[T; N]` | `[0u8; 2]` | Массив фиксированного размера |
| `&str` vs `String` | `"literal"` vs `String::from(...)` | Заимствованная vs владеющая строка |
| `PathBuf` / `&Path` | Владеющий / заимствованный путь | Аналог `String`/`&str` для путей |
| Closures | `\|x\| x + 1` | Замыкания |
| `async move { }` | `async move { ... }` | Async блок с захватом по move |
| `Pin<&mut T>` | `self: Pin<&mut Self>` | Закреплённая ссылка |
| `Unpin` | `impl Unpin for T {}` | Маркер: тип можно перемещать |
| `Poll` | `Poll::Ready(Ok(n))` | Результат poll-метода |
| `impl Trait for T` | `impl AsyncRead for NoiseTunnel` | Реализация трейта |
| `as` | `len as u16` | Приведение типа |
| `.into()` | `buf.into()` | Конвертация через `Into` |
| `.clone()` | `key.clone()` | Глубокое копирование |
| `Ok::<_, E>(())` | Turbofish на `Ok` | Подсказка типа для async блока |
| `tokio::spawn` | Запуск задачи | Конкурентное выполнение |
| `tokio::select!` | Ожидание первого готового | Мультиплексирование Future |
| `tokio::join!` | Параллельное выполнение | Ожидание всех Future |
| `mpsc::channel` | Канал сообщений | Multi-producer, single-consumer |
| `#[tokio::main]` | Макрос на `main` | Инициализация runtime |
