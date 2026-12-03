![Laravel Rust SendGrid](banners/laravel-rust-sendgrid.png)

# Laravel Rust SendGrid

[![Release](https://img.shields.io/github/v/release/jeffersongoncalves/laravel-rust-sendgrid?style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-sendgrid/releases)
[![Tests](https://img.shields.io/github/actions/workflow/status/jeffersongoncalves/laravel-rust-sendgrid/tests.yml?branch=main&label=tests&style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-sendgrid/actions/workflows/tests.yml)
[![License](https://img.shields.io/github/license/jeffersongoncalves/laravel-rust-sendgrid?style=flat-square)](LICENSE.md)

SendGrid v3 API client for [Laravel for Rust](https://laravel.com/rust): send mail (plain, HTML or dynamic templates), marketing contacts and campaigns, stats, bounces, spam reports and email validation. Built on the framework's HTTP client — `laravel::http::client::fake()` works in your tests.

Rust port of [jeffersongoncalves/laravel-sendgrid](https://github.com/jeffersongoncalves/laravel-sendgrid).

> Laravel for Rust is in beta (0.x). This crate follows it and may break with it until 1.0.

## Installation

```toml
[dependencies]
laravel-rust-sendgrid = { git = "https://github.com/jeffersongoncalves/laravel-rust-sendgrid" }
```

```rust
Application::configure()
    .with_providers(|providers| {
        providers.add(laravel_rust_sendgrid::SendgridServiceProvider);
    })
```

## Configuration

| Env | Default |
|---|---|
| `SENDGRID_API_KEY` | — |
| `SENDGRID_FROM_EMAIL` | — (default sender) |
| `SENDGRID_FROM_NAME` | — |
| `SENDGRID_BASE_URL` | `https://api.sendgrid.com/v3` |

## Usage

```rust
use laravel::container::Inject;
use laravel_rust_sendgrid::{Message, Sendgrid, SendgridError};
use serde_json::json;

async fn example(sg: Inject<Sendgrid>) -> Result<(), SendgridError> {
    // Plain / HTML
    sg.send(&Message::to("ada@acme.com, bob@acme.com").subject("Hi").text("Hello").html("<b>Hello</b>")).await?;

    // Dynamic template
    sg.send(&Message::to("ada@acme.com").template("d-123", json!({ "name": "Ada" }))).await?;

    // Every field
    sg.send(&Message {
        cc: vec!["boss@acme.com".into()],
        reply_to: Some("help@acme.com".into()),
        from: Some("sales@acme.com".into()),
        ..Message::to("ada@acme.com").subject("Quote").text("...")
    }).await?;

    sg.contacts().add("ada@acme.com", Some("Ada"), None, Some(&["list-1"])).await?;
    sg.contacts().search("email LIKE 'ada%'").await?;
    sg.campaigns().list(Some(10)).await?;
    sg.stats().get(Some("2026-01-01"), None).await?;
    sg.bounces().list(None, None, Some(100)).await?;
    sg.spam_reports().list(None, None, None).await?;
    sg.validate_email("ada@acme.com").await?;
    Ok(())
}
```

`SendgridError::Api { status, message, body }` carries SendGrid's first error message and the full error body.

## Testing

```bash
cargo test
```

## License

The MIT License (MIT). See [LICENSE](LICENSE.md).
