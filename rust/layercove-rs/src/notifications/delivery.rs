use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use lettre::{
    AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor,
    message::{Attachment, MultiPart, SinglePart, header::ContentType},
    transport::smtp::authentication::Credentials,
};
use reqwest::{
    RequestBuilder,
    multipart::{Form, Part},
};

pub(super) struct Notification<'a> {
    pub kind: &'a str,
    pub title: &'a str,
    pub body: &'a str,
    pub printer: Option<i64>,
    pub variables: &'a Value,
    pub image: Option<&'a [u8]>,
}

fn quiet(row: &Value) -> bool {
    let start = string(row, "quiet_hours_start");
    let end = string(row, "quiet_hours_end");
    if row["quiet_hours_enabled"] != true || start.is_empty() || end.is_empty() {
        return false;
    }
    let current = local_time().format("%H:%M").to_string();
    let t = current.as_str();
    if start > end {
        t >= start || t < end
    } else {
        t >= start && t < end
    }
}

pub(super) fn base_data() -> Value {
    json!({"app_name":"Bambuddy","timestamp":local_time().format("%Y-%m-%d %H:%M").to_string()})
}

pub(super) async fn test(app: &App, row: &Value) -> ApiResult<Value> {
    let data = base_data();
    let (title, body) = templates::message(app, "test", &data).await?;
    let notification = Notification {
        kind: "test",
        title: &title,
        body: &body,
        printer: None,
        variables: &Value::Null,
        image: None,
    };
    let (success, message) = attempt(app, row, &notification).await;
    if let Some(pid) = row["id"].as_i64() {
        app.db
            .update(PROVIDERS, pid, outcome(success, &message))
            .await?;
    }
    Ok(json!({"success":success,"message":message}))
}

fn outcome(success: bool, message: &str) -> Value {
    if success {
        json!({"last_success":now()})
    } else {
        json!({"last_error":message,"last_error_at":now()})
    }
}

pub(super) async fn send(app: &App, row: &Value, n: &Notification<'_>) -> ApiResult<bool> {
    let pid = id(row)?;
    let result = if quiet(row) {
        None
    } else {
        Some(attempt(app, row, n).await)
    };
    let mut entry = json!({"provider_id":pid,"event_type":n.kind,"title":n.title.chars().take(255).collect::<String>(),
        "message":n.body,"printer_id":n.printer,"printer_name":n.variables["printer"].as_str().map(|name|name.chars().take(100).collect::<String>())});
    let mut tx = app.db.begin().await?;
    if tx.one(PROVIDERS, json!({"id":pid})).await?.is_none() {
        return Ok(false);
    }
    if n.kind != "daily_digest"
        && row["daily_digest_enabled"] == true
        && !row["daily_digest_time"].is_null()
    {
        tx.insert(DIGEST, entry.clone()).await?;
    }
    let Some((success, message)) = result else {
        tx.upsert(
            STATE,
            json!({"key":format!("quiet:{pid}")}),
            json!({"value":{"event_type":n.kind},"updated_at":now()}),
        )
        .await?;
        tx.commit().await?;
        return Ok(false);
    };
    tx.update(PROVIDERS, pid, outcome(success, &message))
        .await?;
    entry["success"] = json!(success);
    entry["error_message"] = if success { Value::Null } else { json!(message) };
    tx.insert(LOGS, entry).await?;
    tx.commit().await?;
    Ok(success)
}

async fn attempt(app: &App, row: &Value, n: &Notification<'_>) -> (bool, String) {
    // Raw transport errors and response bodies may include credentials. Never persist them.
    let result = tokio::time::timeout(Duration::from_secs(30), deliver(app, row, n)).await;
    match result {
        Ok(Ok(message)) => (true, message.to_owned()),
        Ok(Err(message)) => (false, message),
        Err(_) => (false, "Notification delivery timed out".into()),
    }
}

fn part(image: &[u8]) -> Result<Part, String> {
    Part::bytes(image.to_owned())
        .file_name("photo.jpg")
        .mime_str("image/jpeg")
        .map_err(|_| "Invalid photo".into())
}

async fn deliver(app: &App, row: &Value, n: &Notification<'_>) -> Result<&'static str, String> {
    let c = providers::decrypted(app, row).map_err(|_| "Unable to read provider configuration")?;
    let field = |k: &str| string(&c, k).trim();
    let title = n.title;
    let message = n.body;
    let http = &app.http;
    let kind = string(row, "provider_type");
    let request = match kind {
        "callmebot" => {
            if field("phone").is_empty() || field("apikey").is_empty() {
                return Err("Phone number and API key are required".into());
            }
            http.get("https://api.callmebot.com/whatsapp.php").query(&[
                ("phone", field("phone")),
                ("apikey", field("apikey")),
                ("text", &format!("{title}\n{message}")),
            ])
        }
        "ntfy" => {
            if field("topic").is_empty() {
                return Err("Topic is required".into());
            }
            let server = nonempty(&c, "server", "https://ntfy.sh").trim_end_matches('/');
            let url = format!("{server}/{}", field("topic"));
            let client = devices::client(&url)
                .await
                .map_err(|_| "Invalid ntfy server")?;
            let prepare = |req: RequestBuilder| {
                let mut req = req.header("Title", title.as_bytes());
                let priorities = &c["event_priorities"];
                let raw = priorities
                    .get(n.kind)
                    .unwrap_or(&priorities[format!("on_{}", n.kind)]);
                if let Some(p) = raw
                    .as_u64()
                    .or_else(|| raw.as_str()?.parse().ok())
                    .filter(|p| (1..=5).contains(p))
                {
                    req = req.header("Priority", p.to_string());
                }
                if !field("auth_token").is_empty() {
                    req = req.bearer_auth(field("auth_token"))
                }
                req
            };
            if let Some(image) = n.image {
                let response = prepare(
                    client
                        .request(reqwest::Method::PUT, &url)
                        .map_err(|_| "Invalid ntfy server")?,
                )
                .header("Filename", "photo.jpg")
                .header("Message", message.replace('\n', "\\n").as_bytes())
                .body(image.to_owned())
                .send()
                .await
                .map_err(|_| "Notification delivery failed")?;
                let status = response.status();
                if status != 400
                    || !devices::read_body(response)
                        .await
                        .is_ok_and(|s| s.contains("attachments not allowed"))
                {
                    return if matches!(status.as_u16(), 200 | 204) {
                        Ok("Message sent successfully")
                    } else {
                        Err(format!("HTTP {}", status.as_u16()))
                    };
                }
            }
            prepare(client.post(url).map_err(|_| "Invalid ntfy server")?).body(message.to_owned())
        }
        "pushover" => {
            if field("user_key").is_empty() || field("app_token").is_empty() {
                return Err("User key and app token are required".into());
            }
            let req = http.post("https://api.pushover.net/1/messages.json");
            let priority = c["priority"].as_i64().unwrap_or_default().to_string();
            let pairs = [
                ("token", field("app_token")),
                ("user", field("user_key")),
                ("title", title),
                ("message", message),
                ("priority", &priority),
            ];
            if let Some(image) = n.image {
                let form = pairs
                    .into_iter()
                    .fold(Form::new(), |f, (k, v)| f.text(k, v.to_owned()));
                req.multipart(form.part("attachment", part(image)?))
            } else {
                req.form(&pairs)
            }
        }
        "telegram" => {
            let token = field("bot_token");
            let chat = field("chat_id");
            if token.is_empty() || chat.is_empty() {
                return Err("Bot token and chat ID are required".into());
            }
            let text = format!("*{title}*\n{}", message.replace('_', "\\_"));
            let base = format!("https://api.telegram.org/bot{token}");
            if let Some(image) = n.image {
                http.post(format!("{base}/sendPhoto")).multipart(
                    Form::new()
                        .text("chat_id", chat.to_owned())
                        .text("caption", text)
                        .text("parse_mode", "Markdown")
                        .part("photo", part(image)?),
                )
            } else {
                http.post(format!("{base}/sendMessage"))
                    .json(&json!({"chat_id":chat,"text":text,"parse_mode":"Markdown"}))
            }
        }
        "discord" => {
            let url = field("webhook_url");
            if !url.starts_with("https://discord.com/api/webhooks/")
                && !url.starts_with("https://discordapp.com/api/webhooks/")
            {
                return Err("Invalid Discord webhook URL".into());
            }
            let mut payload =
                json!({"embeds":[{"title":title,"description":message,"color":0x00AE42}]});
            if let Some(image) = n.image {
                payload["embeds"][0]["image"] = json!({"url":"attachment://photo.jpg"});
                http.post(url).multipart(
                    Form::new()
                        .text("payload_json", payload.to_string())
                        .part("files[0]", part(image)?),
                )
            } else {
                http.post(url).json(&payload)
            }
        }
        "webhook" => {
            let url = field("webhook_url");
            if url.is_empty() {
                return Err("Webhook URL is required".into());
            }
            let payload = if field("payload_format") == "slack" {
                json!({"text":format!("*{title}*\n{message}")})
            } else {
                let mut data = n.variables.clone();
                if !data.is_object() {
                    data = json!({});
                }
                data[nonempty(&c, "field_title", "title")] = json!(title);
                data[nonempty(&c, "field_message", "message")] = json!(message);
                data["timestamp"] = json!(now());
                data["source"] = json!("Bambuddy");
                if !matches!(n.kind, "test" | "daily_digest") {
                    data["event"] = json!(n.kind);
                }
                if let Some(image) = n.image {
                    data["image"] = json!(STANDARD.encode(image));
                }
                data
            };
            let mut req = devices::client(url)
                .await
                .map_err(|_| "Invalid webhook URL")?
                .post(url)
                .map_err(|_| "Invalid webhook URL")?
                .json(&payload);
            let auth = field("auth_header");
            if !auth.is_empty() {
                req = if auth.contains(' ') {
                    req.header("Authorization", auth)
                } else {
                    req.bearer_auth(auth)
                };
            }
            req
        }
        "homeassistant" => {
            let (base,token)=devices::ha_settings(app).await.map_err(|_|"Home Assistant is not configured. Please set HA URL and token in Settings → Network → Home Assistant.")?;
            let service = nonempty(&c, "service", "persistent_notification/create")
                .trim()
                .trim_start_matches('/')
                .trim_start_matches("api/services/")
                .replacen('.', "/", 1);
            let valid = |s: &str| {
                !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
            };
            if !service
                .split_once('/')
                .is_some_and(|(a, b)| valid(a) && valid(b))
            {
                return Err("Invalid Home Assistant service name".into());
            }
            devices::client(&base)
                .await
                .map_err(|_| "Invalid Home Assistant URL")?
                .post(format!("{base}/api/services/{service}"))
                .map_err(|_| "Invalid Home Assistant URL")?
                .bearer_auth(token)
                .json(&json!({"title":title,"message":message}))
        }
        "email" => return smtp(&c, n).await,
        _ => return Err("Unknown provider type".into()),
    };
    let response = request
        .send()
        .await
        .map_err(|_| "Notification delivery failed")?;
    let code = response.status().as_u16();
    let ok = match kind {
        "discord" | "ntfy" => matches!(code, 200 | 204),
        "webhook" => matches!(code, 200..=202 | 204),
        "homeassistant" => matches!(code, 200 | 201),
        _ => code == 200,
    };
    if !ok {
        return Err(format!("HTTP {code}"));
    }
    if kind == "telegram" {
        let body = devices::read_body(response)
            .await
            .map_err(|_| "Invalid Telegram response")?;
        if !serde_json::from_str::<Value>(&body).is_ok_and(|data| data["ok"] == true) {
            return Err("Telegram delivery failed".into());
        }
    }
    Ok(match kind {
        "webhook" => "Webhook delivered successfully",
        "homeassistant" => "Notification sent via Home Assistant",
        _ => "Message sent successfully",
    })
}

pub(super) fn smtp_endpoint(c: &Value) -> Result<(&str, u16, &str), &'static str> {
    let port = if c["smtp_port"].is_null() {
        587
    } else {
        c["smtp_port"]
            .as_u64()
            .and_then(|v| u16::try_from(v).ok())
            .or_else(|| string(c, "smtp_port").parse().ok())
            .ok_or("Invalid SMTP port")?
    };
    Ok((
        string(c, "smtp_server"),
        port,
        nonempty(c, "security", "starttls"),
    ))
}

async fn smtp(c: &Value, n: &Notification<'_>) -> Result<&'static str, String> {
    let (host, port, security) = smtp_endpoint(c)?;
    let user = string(c, "username");
    let pass = string(c, "password");
    let auth =
        c["auth_enabled"] != false && !string(c, "auth_enabled").eq_ignore_ascii_case("false");
    if host.is_empty() || string(c, "from_email").is_empty() || string(c, "to_email").is_empty() {
        return Err("SMTP server, from email, and to email are required".into());
    }
    if auth && (user.is_empty() || pass.is_empty()) {
        return Err("Username and password are required when authentication is enabled".into());
    }

    let peer = crate::network::peers(host, port)
        .await
        .map_err(|_| "Invalid SMTP host")?
        .into_iter()
        .next()
        .ok_or("Invalid SMTP host")?;
    let mut builder =
        AsyncSmtpTransport::<Tokio1Executor>::builder_dangerous(peer.ip().to_string()).port(port);
    use lettre::transport::smtp::client::{Tls, TlsParameters};
    let tls = || TlsParameters::new(host.to_owned()).map_err(|_| "Invalid SMTP TLS settings");
    builder = match security {
        "ssl" => builder.tls(Tls::Wrapper(tls()?)),
        "starttls" => builder.tls(Tls::Required(tls()?)),
        "none" => builder,
        _ => return Err("Unknown SMTP security mode".into()),
    };
    if auth {
        builder = builder.credentials(Credentials::new(user.to_owned(), pass.to_owned()));
    }
    let mail = Message::builder()
        .from(
            string(c, "from_email")
                .parse()
                .map_err(|_| "Invalid sender address")?,
        )
        .to(string(c, "to_email")
            .parse()
            .map_err(|_| "Invalid recipient address")?)
        .subject(format!("[Bambuddy] {}", n.title));
    let url = string(n.variables, "finish_photo_url");
    let mail = if let Some(image) = n.image
        && !url.is_empty()
        && n.body.contains(url)
    {
        let escape = |s: &str| {
            s.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('"', "&quot;")
        };
        let html = escape(n.body).replace('\n', "<br>\n").replace(
            &escape(url),
            r#"<img src="cid:bambuddy-finish-photo" alt="Printer camera snapshot">"#,
        );
        let alternatives = MultiPart::alternative()
            .singlepart(SinglePart::plain(n.body.to_owned()))
            .singlepart(SinglePart::html(html));
        let photo = Attachment::new_inline("bambuddy-finish-photo".into()).body(
            image.to_owned(),
            ContentType::parse("image/jpeg").map_err(|_| "Invalid attachment")?,
        );
        mail.multipart(
            MultiPart::related()
                .multipart(alternatives)
                .singlepart(photo),
        )
    } else {
        mail.body(n.body.to_owned())
    }
    .map_err(|_| "Invalid email")?;
    builder
        .build()
        .send(mail)
        .await
        .map_err(|_| "SMTP delivery failed")?;
    Ok("Email sent successfully")
}
