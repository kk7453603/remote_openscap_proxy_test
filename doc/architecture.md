# Архитектура Encrypted SOCKS5 Tunnel

## 1. Общая схема (обратный туннель)

```
                        Локальная сеть
┌─────────────────────────────┐                 ┌─────────────────────┐
│   Ноутбук (сервер)          │                 │     ПК (клиент)     │
│                             │                 │                     │
│  утилиты ──► SOCKS5         │   Noise/yamux   │   TCP connect       │
│  (oscap,    ┌───────┐      │  ═══════════►   │  ┌─────────┐       │
│   curl)     │server │──────│─────────────────│──│ client  │──► target
│             │ :1080 │      │  зашифрованный  │  │  :443   │       │
│             │       │──────│── TCP connect ──│─►│         │       │
│             └───────┘      │                 │  └─────────┘       │
│                             │                 │                     │
└─────────────────────────────┘                 └─────────────────────┘
```

TCP-соединение устанавливается **от сервера к клиенту** (обратный туннель). Сервер подключается к ПК на порт 443 — исходящие соединения с ноутбука не блокируются файрволом. SOCKS5 прокси работает на стороне **сервера** (ноутбука), а **клиент** (ПК) выполняет подключения к целевым ресурсам. Клиент остаётся Noise initiator, сервер — Noise responder.

## 2. Стек протоколов

```
┌────────────────────────────────────┐
│        Данные приложения           │  ← HTTP, HTTPS, Git и т.д.
├────────────────────────────────────┤
│     Внутренний протокол            │  ← target header + bidirectional copy
├────────────────────────────────────┤
│           yamux                    │  ← мультиплексирование потоков
├────────────────────────────────────┤
│   Noise (ChaChaPoly + BLAKE2s)    │  ← шифрование + аутентификация
├────────────────────────────────────┤
│     Фрейминг: [u16 len][data]     │  ← разбивка на кадры
├────────────────────────────────────┤
│            TCP                     │  ← транспорт
└────────────────────────────────────┘
```

## 3. Noise KK Protocol

### Зачем Noise

Noise Framework — это семейство криптографических протоколов для установки защищённого канала. В отличие от TLS:
- Не нужен CA (Certificate Authority)
- Не нужны сертификаты
- Компактный: handshake за 1 round-trip
- Взаимная аутентификация «из коробки»

### Паттерн KK

Мы используем `Noise_KK_25519_ChaChaPoly_BLAKE2s`:

- **KK** — оба участника заранее знают публичные ключи друг друга (K = Known)
- **25519** — Curve25519 для Diffie-Hellman
- **ChaChaPoly** — ChaCha20-Poly1305 для аутентифицированного шифрования (AEAD)
- **BLAKE2s** — хеш-функция для KDF

### Handshake (2 сообщения)

```
Initiator (client)                    Responder (server)
     │                                      │
     │  → e, es, ss                         │   Сообщение 1:
     │──────────────────────────────────────►│   - e: ephemeral ключ клиента
     │                                      │   - es: DH(e_client, s_server)
     │                                      │   - ss: DH(s_client, s_server)
     │                                      │
     │                    ← e, ee, se       │   Сообщение 2:
     │◄──────────────────────────────────────│   - e: ephemeral ключ сервера
     │                                      │   - ee: DH(e_client, e_server)
     │                                      │   - se: DH(s_client, e_server)
     │                                      │
     │       ═══ Transport Mode ═══         │   Общий секрет установлен
```

После handshake оба участника переходят в transport mode с симметричными ключами для шифрования.

## 4. Фрейминг

Noise оперирует дискретными сообщениями, а TCP — это поток байтов. Фрейминг решает эту проблему:

```
┌──────────┬─────────────────────────────────┐
│ u16 (BE) │           ciphertext            │
│  длина   │   (plaintext + 16 байт AEAD)    │
└──────────┴─────────────────────────────────┘
     2 B              до 65535 B
```

- Длина записывается в Big Endian (сетевой порядок байтов)
- Максимальный размер кадра: 65535 байт (ограничение Noise)
- Максимальный plaintext: 65500 байт (65535 минус 16 байт AEAD tag, с запасом)

## 5. Мультиплексирование (yamux)

yamux (Yet Another Multiplexer) позволяет создавать множество независимых потоков поверх одного соединения.

```
   SOCKS5 conn 1 ──► yamux stream #1 ──┐
   SOCKS5 conn 2 ──► yamux stream #2 ──┤
   SOCKS5 conn 3 ──► yamux stream #3 ──┼──► NoiseTunnel ──► TCP
   ...                                  │
   SOCKS5 conn N ──► yamux stream #N ──┘
```

Преимущества:
- Один TCP-коннект и один Noise handshake на все соединения
- Каждый yamux stream — независимый двунаправленный канал
- Встроенный flow control (окно приёма)
- Keepalive для обнаружения обрывов

## 6. Внутренний протокол (в yamux stream)

Каждый yamux stream соответствует одному SOCKS5 CONNECT запросу:

### Запрос от сервера к клиенту

```
┌────────────┬─────────────────────┬──────────┐
│ u16 (BE)   │      target_addr    │ u16 (BE) │
│ addr_len   │      (UTF-8)        │   port   │
└────────────┴─────────────────────┴──────────┘
    2 B          addr_len B            2 B
```

Пример: для `internal.corp.com:443`
```
[0x00, 0x11] [i, n, t, e, r, n, a, l, ., c, o, r, p, ., c, o, m] [0x01, 0xBB]
     17 B                   17 байт                                     443
```

### Ответ клиента

```
┌────────┐
│ status │   0x00 = OK, подключение установлено
│  (u8)  │   0x01 = ошибка подключения к target
└────────┘
   1 B
```

### После успешного подключения

Bidirectional copy — данные просто копируются в обе стороны без дополнительного фрейминга:

```
server  ◄──────── данные ────────►  client
(утилиты) через yamux + Noise       (target TCP)
```

## 7. Два набора AsyncRead/AsyncWrite

В проекте используются два разных набора трейтов асинхронного ввода/вывода:

### tokio::io::AsyncRead/AsyncWrite

- Используется в `TcpStream`, `TcpListener` и прочих tokio-типах
- Метод `poll_read` принимает `ReadBuf` (обёртка над `&mut [u8]`)
- Основной набор трейтов для tokio-экосистемы

### futures::io::AsyncRead/AsyncWrite

- Используется в `yamux::Connection` и `yamux::Stream`
- Метод `poll_read` принимает `&mut [u8]` напрямую
- Из экосистемы `futures-rs`

### Мост между ними

`NoiseTunnel` принимает tokio `TcpStream`, но реализует `futures::io::AsyncRead/AsyncWrite`. Это позволяет передать `NoiseTunnel` в `yamux::Connection::new()`, который требует `futures`-трейты.

Внутри `NoiseTunnel.poll_read()` (futures-трейт) вызывается `TcpStream.poll_read()` (tokio-трейт) с промежуточным `ReadBuf`.

```
yamux ──futures::AsyncRead──► NoiseTunnel ──tokio::AsyncRead──► TcpStream
                               (decrypt)
```

## 8. Архитектура: channel-based driver

Проблема: yamux `Connection` не потокобезопасен (не `Sync`). Нужно и принимать/открывать yamux streams, и поддерживать heartbeat — всё через один `Connection`.

Решение: один «водитель» (driver) task владеет `Connection`, остальные общаются через канал.

### Сервер (ноутбук) — SOCKS5 → outbound yamux streams

```
TCP connect к ПК:443
     ▼
Noise handshake (responder)
     │
     ▼
yamux server connection
     │
     ├──► connection_driver task (владеет Connection)
     │
     ▼
SOCKS5 listener (:1080)
     │ accept()
     ▼
┌─────────┐    mpsc channel     ┌─────────────────┐
│ SOCKS5  │ ──────────────────► │ connection_driver│
│handshake│   SocksClient{      │                  │
│  tasks  │   stream,host,port} │ - poll_next_inbound (keepalive)
└─────────┘                     │ - poll_new_outbound (open stream)
                                └────────┬────────┘
                                         │ spawn relay task
                                         ▼
                                ┌─────────────────┐
                                │   relay task     │
                                │ bidirectional    │
                                │ copy: SOCKS↔yamux│
                                └─────────────────┘
```

### Клиент (ПК) — inbound yamux streams → TCP connect к target

```
TCP listener (:443)
     │ accept() ← сервер подключается сюда
     ▼
Noise handshake (initiator)
     │
     ▼
yamux client connection
     │
     ├──► connection_driver task (владеет Connection)
     │       │
     │       ├── poll_next_inbound → spawn handle_inbound_stream
     │       │     (читает target header → TCP connect → relay)
     │       │
     │       └── rx.recv() → spawn relay_outbound (рудимент SOCKS5)
     │
     ▼
SOCKS5 listener (:1080) [рудимент]
```

`tokio::select!` позволяет одновременно ждать:
- Входящих yamux streams от сервера (`poll_next_inbound`)
- Рудиментных SOCKS5 запросов из канала (`rx.recv()`)

## 9. Карта файлов

```
src/
├── main.rs      Точка входа, инициализация трейсинга, dispatch
├── cli.rs       Определение CLI через clap derive
├── error.rs     Единый тип ошибки ProxyError
├── crypto.rs    Генерация/загрузка ключей, создание Noise builders
├── tunnel.rs    NoiseTunnel: handshake + шифрованный AsyncRead/Write
├── mux.rs       Тонкая обёртка над yamux (server/client connection)
├── socks5.rs    Минимальный SOCKS5 сервер (только CONNECT)
├── server.rs    Логика сервера: connect к клиенту → SOCKS5 → channel → yamux outbound → relay (+ reconnect)
└── client.rs    Логика клиента: listen → accept сервера → inbound yamux → TCP forward (+ рудимент SOCKS5)
```
