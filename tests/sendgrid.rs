use laravel::Application;
use laravel::config::Env;
use laravel::http::client;
use laravel_rust_sendgrid::{
    Message, Sendgrid, SendgridConfig, SendgridError, SendgridServiceProvider,
};
use serde_json::{Value, json};

fn sendgrid() -> Sendgrid {
    Sendgrid::new(SendgridConfig {
        api_key: "SG.key".into(),
        from_email: "noreply@acme.test".into(),
        from_name: "Acme".into(),
        ..SendgridConfig::default()
    })
}

fn app() -> Application {
    Application::configure()
        .replace_env(Env::default())
        .create()
}

#[test]
fn builds_a_plain_message_payload_with_the_default_sender() {
    let message = Message {
        cc: vec!["c@acme.test".into()],
        reply_to: Some("help@acme.test".into()),
        ..Message::to("a@acme.test, b@acme.test")
            .subject("Hi")
            .text("plain")
            .html("<b>html</b>")
    };
    assert_eq!(
        sendgrid().payload(&message),
        json!({
            "personalizations": [{
                "to": [{ "email": "a@acme.test" }, { "email": "b@acme.test" }],
                "cc": [{ "email": "c@acme.test" }],
            }],
            "from": { "email": "noreply@acme.test", "name": "Acme" },
            "subject": "Hi",
            "content": [
                { "type": "text/plain", "value": "plain" },
                { "type": "text/html", "value": "<b>html</b>" },
            ],
            "reply_to": { "email": "help@acme.test" },
        })
    );
}

#[test]
fn template_messages_skip_content() {
    let message = Message::to("a@acme.test")
        .html("ignored")
        .template("d-123", json!({ "name": "Ada" }));
    let payload = Sendgrid::default().payload(&message);
    assert_eq!(payload["template_id"], "d-123");
    assert_eq!(
        payload["personalizations"][0]["dynamic_template_data"]["name"],
        "Ada"
    );
    assert!(payload.get("content").is_none());
    assert_eq!(payload["from"], json!({}), "no configured sender");
}

#[tokio::test]
async fn sends_with_the_bearer_token_and_drops_null_query_values() {
    app()
        .scope(async || {
            let http = client::fake().with("*", client::response().status(202));
            let sendgrid = sendgrid();

            sendgrid
                .send(&Message::to("a@acme.test").text("x"))
                .await
                .unwrap();
            sendgrid
                .bounces()
                .list(Some(1), None, Some(10))
                .await
                .unwrap();

            http.assert_sent(|r| {
                r.url() == "https://api.sendgrid.com/v3/mail/send"
                    && r.header("authorization") == Some("Bearer SG.key")
            });
            http.assert_sent(|r| {
                r.url() == "https://api.sendgrid.com/v3/suppression/bounces?start_time=1&limit=10"
            });
        })
        .await;
}

#[tokio::test]
async fn errors_carry_the_first_message_and_body() {
    app()
        .scope(async || {
            let _http = client::fake().with(
                "*",
                client::response()
                    .status(400)
                    .json(json!({ "errors": [{ "message": "Bad from", "field": "from" }] })),
            );
            let Err(SendgridError::Api {
                status,
                message,
                body,
            }) = sendgrid().validate_email("x").await
            else {
                panic!("expected an API error");
            };
            assert_eq!((status, message.as_str()), (400, "Bad from"));
            assert_eq!(body["errors"][0]["field"], "from");
        })
        .await;
}

#[tokio::test]
async fn provider_reads_the_environment() {
    let env = Env::from_iter::<Vec<(String, String)>>(vec![(
        "SENDGRID_FROM_EMAIL".into(),
        "env@acme.test".into(),
    )]);
    let app = Application::configure()
        .replace_env(env)
        .with_providers(|providers| {
            providers.add(SendgridServiceProvider);
        })
        .create();
    let sendgrid = app.resolve::<Sendgrid>().await;
    let payload: Value = sendgrid.payload(&Message::to("a@acme.test"));
    assert_eq!(payload["from"]["email"], "env@acme.test");
}
