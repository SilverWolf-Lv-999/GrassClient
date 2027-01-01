use super::wbi;
use crate::utility::crypto_utility::hmac_sha256_hex;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    time::{SystemTime, UNIX_EPOCH},
};
use windows::{
    Foundation::Uri,
    Storage::Streams::UnicodeEncoding,
    Web::Http::{
        Filters::{HttpBaseProtocolFilter, HttpCookieUsageBehavior},
        HttpClient, HttpMethod, HttpRequestMessage, HttpResponseMessage, HttpStringContent,
    },
    core::HSTRING,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Session {
    pub sessdata: String,
    pub biliJct: String,
    pub userId: String,
    pub userName: String,
    pub deviceId: String,
    pub buvid3: String,
    pub buvid4: String,
    pub bNut: String,
    pub ticket: String,
    pub ckMd5: String,
    pub sid: String,
}

impl Session {
    pub fn to_json(&self) -> Value {
        json!({
            "sessdata": self.sessdata,
            "biliJct": self.biliJct,
            "userId": self.userId,
            "userName": self.userName,
            "deviceId": self.deviceId,
            "buvid3": self.buvid3,
            "buvid4": self.buvid4,
            "bNut": self.bNut,
            "ticket": self.ticket,
            "ckMd5": self.ckMd5,
            "sid": self.sid
        })
    }

    pub fn from_json(value: &Value) -> Option<Self> {
        let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::to_owned);
        let session = Self {
            sessdata: text("sessdata")?,
            biliJct: text("biliJct")?,
            userId: text("userId")?,
            userName: text("userName").unwrap_or_default(),
            deviceId: text("deviceId").unwrap_or_else(device_id),
            buvid3: text("buvid3").unwrap_or_default(),
            buvid4: text("buvid4").unwrap_or_default(),
            bNut: text("bNut").unwrap_or_else(now_text),
            ticket: text("ticket").unwrap_or_default(),
            ckMd5: text("ckMd5").unwrap_or_default(),
            sid: text("sid").unwrap_or_default(),
        };
        (!session.sessdata.is_empty() && !session.biliJct.is_empty()).then_some(session)
    }

    fn cookie(&self) -> String {
        let mut cookies = vec![
            format!("SESSDATA={}", self.sessdata.replace(',', "%2C")),
            format!("bili_jct={}", self.biliJct),
            format!("DedeUserID={}", self.userId),
        ];
        for (name, value) in [
            ("DedeUserID__ckMd5", &self.ckMd5),
            ("sid", &self.sid),
            ("buvid3", &self.buvid3),
            ("buvid4", &self.buvid4),
            ("b_nut", &self.bNut),
            ("bili_ticket", &self.ticket),
        ] {
            if !value.is_empty() {
                cookies.push(format!("{name}={value}"));
            }
        }
        cookies.join("; ")
    }
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

fn now_text() -> String {
    now().to_string()
}

fn device_id() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let mixed = nanos ^ ((std::process::id() as u128) << 64);
    format!(
        "{:08X}-{:04X}-4{:03X}-{:04X}-{:012X}",
        mixed as u32,
        (mixed >> 32) as u16,
        (mixed >> 48) as u16 & 0x0fff,
        ((mixed >> 64) as u16 & 0x3fff) | 0x8000,
        mixed as u64 & 0x0000_ffff_ffff_ffff
    )
}

fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.clone()),
        Value::Number(number) => Some(number.to_string()),
        _ => None,
    }
}

fn percent_encode(value: &str) -> String {
    let mut output = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            output.push(byte as char);
        } else {
            output.push_str(&format!("%{byte:02X}"));
        }
    }
    output
}

fn query_string(params: &[(&str, String)]) -> String {
    params
        .iter()
        .map(|(key, value)| format!("{}={}", percent_encode(key), percent_encode(value)))
        .collect::<Vec<_>>()
        .join("&")
}

fn form_body(params: &[(&str, String)]) -> String {
    query_string(params)
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut output = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = &value[index + 1..index + 3];
            if let Ok(byte) = u8::from_str_radix(hex, 16) {
                output.push(byte);
                index += 3;
                continue;
            }
        }
        output.push(if bytes[index] == b'+' {
            b' '
        } else {
            bytes[index]
        });
        index += 1;
    }
    String::from_utf8_lossy(&output).into_owned()
}

fn query_params(url: &str) -> HashMap<String, String> {
    url.split_once('?')
        .map_or("", |(_, query)| query)
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(key, value)| (percent_decode(key), value.to_owned()))
        .collect()
}

fn http_filter(cookies: bool) -> Result<HttpBaseProtocolFilter, String> {
    let filter = HttpBaseProtocolFilter::new().map_err(|error| error.to_string())?;
    filter
        .SetAllowUI(false)
        .map_err(|error| error.to_string())?;
    filter
        .SetCookieUsageBehavior(if cookies {
            HttpCookieUsageBehavior::Default
        } else {
            HttpCookieUsageBehavior::NoCookies
        })
        .map_err(|error| error.to_string())?;
    Ok(filter)
}

fn http_client(cookies: bool) -> Result<HttpClient, String> {
    HttpClient::Create(&http_filter(cookies)?).map_err(|error| error.to_string())
}

fn send_request(
    client: &HttpClient,
    method: HttpMethod,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<(&str, &str)>,
) -> Result<HttpResponseMessage, String> {
    let uri = Uri::CreateUri(&HSTRING::from(url)).map_err(|error| error.to_string())?;
    let request = HttpRequestMessage::Create(&method, &uri).map_err(|error| error.to_string())?;
    request
        .Headers()
        .and_then(|headers| {
            headers.TryAppendWithoutValidation(
                &HSTRING::from("User-Agent"),
                &HSTRING::from(
                    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/137.0.0.0 Safari/537.36",
                ),
            )
        })
        .map_err(|error| error.to_string())?;
    let request_headers = request.Headers().map_err(|error| error.to_string())?;
    for (name, value) in headers {
        request_headers
            .TryAppendWithoutValidation(&HSTRING::from(*name), &HSTRING::from(*value))
            .map_err(|error| error.to_string())?;
    }
    if let Some((body, contentType)) = body {
        let content = HttpStringContent::CreateFromStringWithEncodingAndMediaType(
            &HSTRING::from(body),
            UnicodeEncoding::Utf8,
            &HSTRING::from(contentType),
        )
        .map_err(|error| error.to_string())?;
        request
            .SetContent(&content)
            .map_err(|error| error.to_string())?;
    }
    client
        .SendRequestAsync(&request)
        .and_then(|operation| operation.join())
        .map_err(|error| format!("Bilibili request failed: {error}"))
}

fn response_json(response: &HttpResponseMessage) -> Result<Value, String> {
    let status = response.StatusCode().map_err(|error| error.to_string())?.0;
    let text = response
        .Content()
        .and_then(|content| content.ReadAsStringAsync())
        .and_then(|operation| operation.join())
        .map_err(|error| format!("Bilibili response failed: {error}"))?
        .to_string_lossy();
    let value = serde_json::from_str::<Value>(&text)
        .map_err(|_| format!("Bilibili returned invalid JSON ({status})"))?;
    if !(200..300).contains(&status) {
        return Err(format!("Bilibili HTTP {status}"));
    }
    Ok(value)
}

fn request_json(
    client: &HttpClient,
    method: HttpMethod,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<(&str, &str)>,
) -> Result<Value, String> {
    let response = send_request(client, method, url, headers, body)?;
    response_json(&response)
}

fn public_get(url: &str, referer: &str) -> Result<Value, String> {
    let client = http_client(false)?;
    request_json(
        &client,
        HttpMethod::Get().map_err(|error| error.to_string())?,
        url,
        &[("Referer", referer), ("Origin", "https://www.bilibili.com")],
        None,
    )
}

pub(super) fn generate_qr() -> Result<(String, String), String> {
    let value = public_get(
        "https://passport.bilibili.com/x/passport-login/web/qrcode/generate",
        "https://www.bilibili.com/",
    )?;
    if value["code"].as_i64() != Some(0) {
        return Err(value["message"]
            .as_str()
            .unwrap_or("Could not create login QR")
            .to_owned());
    }
    let url = value["data"]["url"]
        .as_str()
        .ok_or("Login QR URL missing")?
        .to_owned();
    let key = value["data"]["qrcode_key"]
        .as_str()
        .ok_or("Login QR key missing")?
        .to_owned();
    Ok((url, key))
}

fn fetch_nav(client: &HttpClient, cookie: &str) -> Result<(String, String), String> {
    let value = request_json(
        client,
        HttpMethod::Get().map_err(|error| error.to_string())?,
        "https://api.bilibili.com/x/web-interface/nav",
        &[("Cookie", cookie), ("Referer", "https://www.bilibili.com/")],
        None,
    )?;
    if value["code"].as_i64() != Some(0) || value["data"]["isLogin"].as_bool() != Some(true) {
        return Err(value["message"]
            .as_str()
            .unwrap_or("Bilibili login is not active")
            .to_owned());
    }
    let mid = scalar(&value["data"]["mid"]).ok_or("Bilibili user id missing")?;
    let name = value["data"]["uname"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    Ok((mid, name))
}

fn fetch_fingerprint() -> (String, String) {
    let Ok(value) = public_get(
        "https://api.bilibili.com/x/frontend/finger/spi",
        "https://www.bilibili.com/",
    ) else {
        return (String::new(), String::new());
    };
    (
        value["data"]["b_3"].as_str().unwrap_or_default().to_owned(),
        value["data"]["b_4"].as_str().unwrap_or_default().to_owned(),
    )
}

fn fetch_ticket() -> Result<String, String> {
    let timestamp = now().to_string();
    let signature = hmac_sha256_hex(b"XgwSnGZ1p", format!("ts{timestamp}").as_bytes());
    let url = format!(
        "https://api.bilibili.com/bapis/bilibili.api.ticket.v1.Ticket/GenWebTicket?{}",
        query_string(&[
            ("key_id", "ec02".into()),
            ("hexsign", signature),
            ("context[ts]", timestamp),
            ("csrf", String::new()),
        ])
    );
    let client = http_client(false)?;
    let value = request_json(
        &client,
        HttpMethod::Post().map_err(|error| error.to_string())?,
        &url,
        &[("Referer", "https://www.bilibili.com/")],
        None,
    )?;
    value["data"]["ticket"]
        .as_str()
        .map(str::to_owned)
        .ok_or_else(|| "Bilibili ticket missing".into())
}

fn session_from_login(url: &str, cookies: HashMap<String, String>) -> Result<Session, String> {
    let mut values = cookies;
    values.extend(query_params(url));
    let mut session = Session {
        sessdata: values.get("SESSDATA").cloned().unwrap_or_default(),
        biliJct: values.get("bili_jct").cloned().unwrap_or_default(),
        userId: values.get("DedeUserID").cloned().unwrap_or_default(),
        userName: String::new(),
        deviceId: device_id(),
        buvid3: String::new(),
        buvid4: String::new(),
        bNut: now_text(),
        ticket: String::new(),
        ckMd5: values.get("DedeUserID__ckMd5").cloned().unwrap_or_default(),
        sid: values.get("sid").cloned().unwrap_or_default(),
    };
    if session.sessdata.is_empty() || session.biliJct.is_empty() {
        return Err("Bilibili login did not return SESSDATA or bili_jct".into());
    }
    let client = http_client(true)?;
    let (mid, name) = fetch_nav(&client, &session.cookie())?;
    session.userId = mid;
    session.userName = name;
    let (buvid3, buvid4) = fetch_fingerprint();
    session.buvid3 = buvid3;
    session.buvid4 = buvid4;
    session.ticket = fetch_ticket().unwrap_or_default();
    Ok(session)
}

pub(super) enum QrPoll {
    Waiting,
    Scanned,
    Expired,
    Success(Session),
}

pub(super) fn poll_qr(key: &str) -> Result<QrPoll, String> {
    let filter = http_filter(true)?;
    let client = HttpClient::Create(&filter).map_err(|error| error.to_string())?;
    let url = format!(
        "https://passport.bilibili.com/x/passport-login/web/qrcode/poll?{}",
        query_string(&[("qrcode_key", key.to_owned())])
    );
    let response = send_request(
        &client,
        HttpMethod::Get().map_err(|error| error.to_string())?,
        &url,
        &[
            ("Referer", "https://www.bilibili.com/"),
            ("Origin", "https://www.bilibili.com"),
        ],
        None,
    )?;
    let value = response_json(&response)?;
    if value["code"].as_i64() != Some(0) {
        return Err(value["message"]
            .as_str()
            .unwrap_or("Bilibili login poll failed")
            .to_owned());
    }
    match value["data"]["code"].as_i64() {
        Some(0) => {
            let url = value["data"]["url"]
                .as_str()
                .ok_or("Bilibili login URL missing")?;
            let mut cookies = HashMap::new();
            if let Ok(uri) = Uri::CreateUri(&HSTRING::from("https://passport.bilibili.com/"))
                && let Ok(manager) = filter.CookieManager()
                && let Ok(collection) = manager.GetCookies(&uri)
            {
                for cookie in collection {
                    if let (Ok(name), Ok(value)) = (cookie.Name(), cookie.Value()) {
                        cookies.insert(name.to_string_lossy(), value.to_string_lossy());
                    }
                }
            }
            session_from_login(url, cookies).map(QrPoll::Success)
        }
        Some(86090) => Ok(QrPoll::Scanned),
        Some(86038) => Ok(QrPoll::Expired),
        Some(86101) | None => Ok(QrPoll::Waiting),
        Some(code) => Err(format!("Bilibili login status {code}")),
    }
}

#[derive(Debug)]
pub(super) enum Failure {
    Auth,
    RateLimit,
    Other(String),
}

impl Failure {
    pub fn message(&self) -> String {
        match self {
            Self::Auth => "Bilibili login expired".into(),
            Self::RateLimit => "Bilibili rate limit reached".into(),
            Self::Other(message) => message.clone(),
        }
    }
}

fn api_failure(value: &Value, label: &str) -> Failure {
    let code = value["code"].as_i64().unwrap_or(-1);
    let message = value["message"]
        .as_str()
        .or_else(|| value["msg"].as_str())
        .unwrap_or("Unknown error");
    match code {
        -101 => Failure::Auth,
        -799 | -509 | -412 | -352 | 21020 | 21046 => Failure::RateLimit,
        _ => Failure::Other(format!("{label} failed ({code}): {message}")),
    }
}

fn api_ok(value: Value, label: &str) -> Result<Value, Failure> {
    if value["code"].as_i64() == Some(0) {
        Ok(value)
    } else {
        Err(api_failure(&value, label))
    }
}

fn trim_message(text: &str, maxChars: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= maxChars {
        return text.to_owned();
    }
    text.chars().take(maxChars).collect()
}

#[derive(Clone, Debug)]
pub(super) struct CommentNotice {
    pub rpid: String,
    pub root: String,
    pub parent: String,
    pub oid: String,
    pub kind: i64,
    pub content: String,
    pub senderName: String,
    pub timestamp: i64,
}

#[derive(Clone, Debug)]
pub(super) struct PrivateMessage {
    pub key: String,
    pub senderId: String,
    pub content: String,
    pub timestamp: i64,
}

fn parse_private_message(value: &Value) -> Option<PrivateMessage> {
    if value["msg_status"].as_i64().unwrap_or(0) != 0 || value["msg_type"].as_i64() != Some(1) {
        return None;
    }
    let senderId = scalar(&value["sender_uid"])?;
    let content = value["content"].as_str()?;
    let content = serde_json::from_str::<Value>(content)
        .ok()
        .and_then(|value| value["content"].as_str().map(str::to_owned))
        .unwrap_or_else(|| content.to_owned());
    let content = content.trim().to_owned();
    if content.is_empty() {
        return None;
    }
    let key = scalar(&value["msg_key"])
        .or_else(|| scalar(&value["msg_seqno"]))
        .unwrap_or_default();
    Some(PrivateMessage {
        key,
        senderId,
        content,
        timestamp: value["timestamp"].as_i64().unwrap_or(0),
    })
}

pub(super) struct BiliClient {
    client: HttpClient,
    session: Session,
    wbiKeys: Option<(String, String, std::time::Instant)>,
}

impl BiliClient {
    pub fn new(session: Session) -> Self {
        Self {
            client: http_client(true).expect("Bilibili HTTP client"),
            session,
            wbiKeys: None,
        }
    }

    pub fn userId(&self) -> &str {
        &self.session.userId
    }

    fn get(&self, url: &str, referer: &str) -> Result<Value, Failure> {
        let cookie = self.session.cookie();
        request_json(
            &self.client,
            HttpMethod::Get().map_err(|error| Failure::Other(error.to_string()))?,
            url,
            &[
                ("Cookie", &cookie),
                ("Referer", referer),
                ("Origin", referer.trim_end_matches('/')),
            ],
            None,
        )
        .map_err(Failure::Other)
    }

    fn post_form(
        &self,
        url: &str,
        form: &[(&str, String)],
        referer: &str,
    ) -> Result<Value, Failure> {
        let cookie = self.session.cookie();
        let body = form_body(form);
        request_json(
            &self.client,
            HttpMethod::Post().map_err(|error| Failure::Other(error.to_string()))?,
            url,
            &[
                ("Cookie", &cookie),
                ("Referer", referer),
                ("Origin", referer.trim_end_matches('/')),
            ],
            Some((&body, "application/x-www-form-urlencoded")),
        )
        .map_err(Failure::Other)
    }

    pub fn fetch_comment_notices(&self) -> Result<Vec<CommentNotice>, Failure> {
        let value = self.get(
            "https://api.bilibili.com/x/msgfeed/reply?build=0&mobi_app=web&platform=web&web_location=333.1387",
            "https://message.bilibili.com/",
        )?;
        let value = api_ok(value, "Comment notifications")?;
        let mut notices = Vec::new();
        for raw in value["data"]["items"].as_array().into_iter().flatten() {
            let item = &raw["item"];
            if item["hide_reply_button"].as_bool() == Some(true) {
                continue;
            }
            let Some(rpid) = scalar(&item["source_id"]) else {
                continue;
            };
            let Some(oid) = scalar(&item["subject_id"]) else {
                continue;
            };
            let Some(content) = item["source_content"]
                .as_str()
                .map(str::trim)
                .filter(|content| !content.is_empty())
            else {
                continue;
            };
            let kind = match item["business_id"].as_i64().unwrap_or(0) {
                12 => 12,
                11 | 17 => 17,
                _ => 1,
            };
            let root = scalar(&item["root_id"])
                .filter(|root| root != "0")
                .unwrap_or_else(|| rpid.clone());
            let sender_id = scalar(&raw["user"]["mid"]).unwrap_or_default();
            if !self.session.userId.is_empty() && sender_id == self.session.userId {
                continue;
            }
            notices.push(CommentNotice {
                rpid: rpid.clone(),
                root,
                parent: rpid,
                oid,
                kind,
                content: content.to_owned(),
                senderName: raw["user"]["nickname"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                timestamp: raw["reply_time"].as_i64().unwrap_or(0),
            });
        }
        Ok(notices)
    }

    pub fn send_comment_reply(&self, notice: &CommentNotice, message: &str) -> Result<(), Failure> {
        let message = trim_message(message, 900);
        if message.is_empty() {
            return Err(Failure::Other("Reply message is empty".into()));
        }
        let form = [
            ("type", notice.kind.to_string()),
            ("oid", notice.oid.clone()),
            ("root", notice.root.clone()),
            ("parent", notice.parent.clone()),
            ("message", message),
            ("plat", "1".into()),
            ("csrf", self.session.biliJct.clone()),
        ];
        let value = self.post_form(
            "https://api.bilibili.com/x/v2/reply/add",
            &form,
            "https://www.bilibili.com/",
        )?;
        if value["code"].as_i64() == Some(0) || value["code"].as_i64() == Some(12051) {
            Ok(())
        } else {
            Err(api_failure(&value, "Comment reply"))
        }
    }

    pub fn fetch_sessions(&self) -> Result<Vec<(String, i64, Option<PrivateMessage>)>, Failure> {
        let value = self.get(
            "https://api.vc.bilibili.com/session_svr/v1/session_svr/get_sessions?session_type=1&group_fold=1&unfollow_fold=0&sort_rule=2&size=20&build=0&mobi_app=web",
            "https://message.bilibili.com/",
        )?;
        let value = api_ok(value, "Private message sessions")?;
        let mut sessions = Vec::new();
        for session in value["data"]["session_list"]
            .as_array()
            .into_iter()
            .flatten()
        {
            let Some(talkerId) = scalar(&session["talker_id"]) else {
                continue;
            };
            let last = parse_private_message(&session["last_msg"]);
            sessions.push((
                talkerId,
                session["unread_count"].as_i64().unwrap_or(0),
                last,
            ));
        }
        Ok(sessions)
    }

    pub fn fetch_session_messages(&self, talkerId: &str) -> Result<Vec<PrivateMessage>, Failure> {
        let url = format!(
            "https://api.vc.bilibili.com/svr_sync/v1/svr_sync/fetch_session_msgs?{}",
            query_string(&[
                ("talker_id", talkerId.to_owned()),
                ("session_type", "1".into()),
                ("size", "20".into()),
                ("sender_device_id", "1".into()),
                ("build", "0".into()),
                ("mobi_app", "web".into()),
            ])
        );
        let value = self.get(&url, "https://message.bilibili.com/")?;
        let value = api_ok(value, "Private messages")?;
        let messages = value["data"]["messages"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(parse_private_message)
            .collect();
        Ok(messages)
    }

    fn wbi_keys(&mut self) -> Result<(String, String), Failure> {
        if let Some((img, sub, time)) = &self.wbiKeys
            && time.elapsed() < std::time::Duration::from_secs(6 * 3600)
        {
            return Ok((img.clone(), sub.clone()));
        }
        let value = self.get(
            "https://api.bilibili.com/x/web-interface/nav",
            "https://www.bilibili.com/",
        )?;
        let value = api_ok(value, "Bilibili WBI keys")?;
        let file = |url: &str| {
            url.rsplit('/')
                .next()
                .and_then(|name| name.split('.').next())
                .unwrap_or_default()
                .to_owned()
        };
        let img = file(
            value["data"]["wbi_img"]["img_url"]
                .as_str()
                .unwrap_or_default(),
        );
        let sub = file(
            value["data"]["wbi_img"]["sub_url"]
                .as_str()
                .unwrap_or_default(),
        );
        if img.is_empty() || sub.is_empty() {
            return Err(Failure::Other("Bilibili WBI keys missing".into()));
        }
        self.wbiKeys = Some((img.clone(), sub.clone(), std::time::Instant::now()));
        Ok((img, sub))
    }

    pub fn send_message(&mut self, receiverId: &str, message: &str) -> Result<(), Failure> {
        let message = trim_message(message, 900);
        if message.is_empty() {
            return Err(Failure::Other("Reply message is empty".into()));
        }
        let (img, sub) = self.wbi_keys()?;
        let signed = wbi::sign(
            &[
                ("w_sender_uid", self.session.userId.clone()),
                ("w_receiver_id", receiverId.to_owned()),
                ("w_dev_id", self.session.deviceId.clone()),
            ],
            &img,
            &sub,
            now(),
        );
        let url = format!(
            "https://api.vc.bilibili.com/web_im/v1/web_im/send_msg?{}",
            query_string(
                &signed
                    .iter()
                    .map(|(k, v)| (k.as_str(), v.clone()))
                    .collect::<Vec<_>>()
            )
        );
        let form = [
            ("msg[sender_uid]", self.session.userId.clone()),
            ("msg[receiver_type]", "1".into()),
            ("msg[receiver_id]", receiverId.to_owned()),
            ("msg[msg_type]", "1".into()),
            ("msg[msg_status]", "0".into()),
            ("msg[content]", json!({"content": message}).to_string()),
            ("msg[new_face_version]", "1".into()),
            ("msg[dev_id]", self.session.deviceId.clone()),
            ("msg[timestamp]", now_text()),
            ("msg[canal_token]", String::new()),
            ("from_firework", "0".into()),
            ("build", "0".into()),
            ("mobi_app", "web".into()),
            ("csrf", self.session.biliJct.clone()),
            ("csrf_token", self.session.biliJct.clone()),
        ];
        let value = self.post_form(&url, &form, "https://message.bilibili.com/")?;
        api_ok(value, "Send private message").map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_round_trips_as_json() {
        let session = Session {
            sessdata: "sess".into(),
            biliJct: "csrf".into(),
            userId: "42".into(),
            userName: "tester".into(),
            deviceId: "device".into(),
            buvid3: "b3".into(),
            buvid4: "b4".into(),
            bNut: "1".into(),
            ticket: "ticket".into(),
            ckMd5: "md5".into(),
            sid: "sid".into(),
        };
        assert_eq!(Session::from_json(&session.to_json()), Some(session));
    }

    #[test]
    fn parses_text_private_message_content() {
        let message = parse_private_message(&json!({
            "sender_uid": 7,
            "msg_type": 1,
            "msg_status": 0,
            "content": "{\"content\":\"hello\"}",
            "msg_key": 99,
            "timestamp": 123
        }))
        .unwrap();
        assert_eq!(message.senderId, "7");
        assert_eq!(message.content, "hello");
        assert_eq!(message.key, "99");
    }

    #[test]
    fn login_url_query_decodes_tokens() {
        let values = query_params(
            "https://passport.biligame.com/crossDomain?SESSDATA=a%2Cb&bili_jct=c&gourl=https%3A%2F%2Fbilibili.com",
        );
        assert_eq!(values["SESSDATA"], "a%2Cb");
        assert_eq!(values["bili_jct"], "c");
        assert_eq!(values["gourl"], "https%3A%2F%2Fbilibili.com");
    }
}
