//! 開いている文書を ZClaw（実機の ZeroClaw のゲートウェイ）に送って、返事をもらう。
//!
//! ZClaw（ランチャーの AI チャット）が書く `~/.zeroclaw/zclaw_ui.tsv` から、ゲートウェイの
//! 場所・エージェント名・トークンを読み、ZClaw がペアリング前に使うのと同じ
//! `POST /webhook?agent=…`（本文 `{"message": "…"}`、返事 `{"response": "…"}`）を送る。
//! ペアリング済みならトークンを `Authorization: Bearer` で付ける（ゲートウェイが
//! ペアリングを求める設定のとき、webhook もトークンを求める）。
//!
//! トークンは送るときに読むだけで、どこにも書き出さない。送り先は同じ機械の中
//! （127.0.0.1・localhost・::1）に限る（暗号化しない HTTP でトークンを外へ出さない）。
//! 返事に何分もかかることがあるので、呼ぶ側は専用のスレッドで呼ぶ。

use std::io::{self, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::time::Duration;

/// ZClaw の既定の送り先（`zclaw_cli_config_model.cpp` と同じ）。
pub const DEFAULT_WEBHOOK: &str = "http://127.0.0.1:42617/webhook";
/// 送る文書の上限（バイト）。これより長ければ先頭だけ送る。
pub const MAX_DOC_BYTES: usize = 48 * 1024;
/// 返事を待つ時間。ゲートウェイの既定（180 秒）より少し長く。
const READ_TIMEOUT: Duration = Duration::from_secs(200);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
/// 返事の上限（バイト）。
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

/// `zclaw_ui.tsv` のうち、送るのに要るもの。
#[derive(Clone, PartialEq, Eq)]
pub struct Config {
    pub webhook_url: String,
    pub agent_alias: String,
    pub webhook_secret: String,
    pub bearer_token: String,
}

impl std::fmt::Debug for Config {
    // トークンと秘密は表示しない
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("webhook_url", &self.webhook_url)
            .field("agent_alias", &self.agent_alias)
            .field("webhook_secret", &(!self.webhook_secret.is_empty()))
            .field("bearer_token", &(!self.bearer_token.is_empty()))
            .finish()
    }
}

impl Default for Config {
    fn default() -> Self {
        Config { webhook_url: DEFAULT_WEBHOOK.into(), agent_alias: "zclaw".into(), webhook_secret: String::new(), bearer_token: String::new() }
    }
}

/// ZClaw の TSV の 1 欄をもとに戻す（`\\`・`\t`・`\n`。`zclaw_config_codec.cpp` と同じ）。
fn decode_field(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some(n) => out.push(n),
                None => out.push('\\'),
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// `zclaw_ui.tsv` の中身を読む。知らない行は飛ばす。
pub fn parse_config(text: &str) -> Config {
    let mut cfg = Config::default();
    for line in text.lines() {
        let mut f = line.split('\t');
        let (Some(k), Some(v)) = (f.next(), f.next()) else { continue };
        let v = decode_field(v);
        match decode_field(k).as_str() {
            "webhook_url" if !v.is_empty() => cfg.webhook_url = v,
            "agent_alias" if !v.is_empty() => cfg.agent_alias = v,
            "webhook_secret" => cfg.webhook_secret = v,
            "bearer_token" => cfg.bearer_token = v,
            _ => {}
        }
    }
    cfg
}

/// `$HOME/.zeroclaw/zclaw_ui.tsv` を読む。無ければ ZClaw の既定。
pub fn load_config(home: &Path) -> Config {
    match std::fs::read_to_string(home.join(".zeroclaw/zclaw_ui.tsv")) {
        Ok(t) => parse_config(&t),
        Err(_) => Config::default(),
    }
}

/// `http://host:port/path?query` を分ける。
#[derive(Debug, PartialEq, Eq)]
pub struct Url {
    pub host: String,
    pub port: u16,
    /// パスと問い合わせ（`/webhook?agent=zclaw`）。
    pub target: String,
}

pub fn parse_url(url: &str) -> Result<Url, String> {
    let rest = url.strip_prefix("http://").ok_or_else(|| format!("http:// で始まる送り先しか使えない: {url}"))?;
    let (authority, target) = match rest.find(['/', '?']) {
        Some(i) => (&rest[..i], rest[i..].to_string()),
        None => (rest, "/".to_string()),
    };
    let target = if target.starts_with('?') { format!("/{target}") } else { target };
    let (host, port) = if let Some(h) = authority.strip_prefix('[') {
        let (h, p) = h.split_once(']').ok_or("送り先の書き方が違う")?;
        (h.to_string(), p.strip_prefix(':').unwrap_or(""))
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => (h.to_string(), p),
            None => (authority.to_string(), ""),
        }
    };
    let port = if port.is_empty() { 80 } else { port.parse().map_err(|_| format!("ポート番号が読めない: {url}"))? };
    if host.is_empty() {
        return Err(format!("送り先が読めない: {url}"));
    }
    Ok(Url { host, port, target })
}

/// 同じ機械の中の送り先か。
fn is_loopback(host: &str) -> bool {
    matches!(host, "127.0.0.1" | "localhost" | "::1") || host.starts_with("127.")
}

fn url_encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// webhook の送り先（`agent=` が無ければ足す。`zclaw_protocol.cpp` と同じ）。
pub fn webhook_endpoint(cfg: &Config) -> String {
    let url = if cfg.webhook_url.is_empty() { DEFAULT_WEBHOOK } else { &cfg.webhook_url };
    if url.contains('?') {
        url.to_string()
    } else {
        format!("{url}?agent={}", url_encode(&cfg.agent_alias))
    }
}

/// JSON の文字列にする（前後の `"` つき）。
pub fn json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// JSON の値の終わり（`s[i..]` から始まる値の、次の位置）。
fn skip_value(s: &[u8], mut i: usize) -> Option<usize> {
    let mut depth = 0i32;
    loop {
        match *s.get(i)? {
            b'"' => i = skip_string(s, i)?,
            b'{' | b'[' => {
                depth += 1;
                i += 1;
            }
            b'}' | b']' => {
                if depth == 0 {
                    return Some(i);
                }
                depth -= 1;
                i += 1;
            }
            b',' if depth == 0 => return Some(i),
            _ => i += 1,
        }
        if depth == 0 && matches!(s.get(i), Some(b',' | b'}' | b']')) {
            return Some(i);
        }
    }
}

/// `"…"` の終わりの次。
fn skip_string(s: &[u8], mut i: usize) -> Option<usize> {
    i += 1;
    loop {
        match *s.get(i)? {
            b'\\' => i += 2,
            b'"' => return Some(i + 1),
            _ => i += 1,
        }
    }
}

/// `"…"` を読む（`s[i]` が `"`）。
fn read_string(s: &str, i: usize) -> Option<(String, usize)> {
    let b = s.as_bytes();
    let end = skip_string(b, i)?;
    let mut out = String::new();
    let mut it = s[i + 1..end - 1].chars();
    while let Some(c) = it.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match it.next()? {
            'n' => out.push('\n'),
            't' => out.push('\t'),
            'r' => out.push('\r'),
            'b' => out.push('\u{8}'),
            'f' => out.push('\u{c}'),
            'u' => {
                let hex: String = it.by_ref().take(4).collect();
                let mut cp = u32::from_str_radix(&hex, 16).ok()?;
                // サロゲートの組
                if (0xD800..0xDC00).contains(&cp) {
                    let rest = it.as_str();
                    if let Some(lo) = rest.strip_prefix("\\u").and_then(|r| r.get(..4)).and_then(|h| u32::from_str_radix(h, 16).ok()) {
                        if (0xDC00..0xE000).contains(&lo) {
                            cp = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                            it = rest[6..].chars();
                        }
                    }
                }
                out.push(char::from_u32(cp).unwrap_or('\u{FFFD}'));
            }
            c => out.push(c),
        }
    }
    Some((out, end))
}

/// JSON のいちばん外のオブジェクトから、文字列の欄 `key` を取り出す。
pub fn json_field(json: &str, key: &str) -> Option<String> {
    let b = json.as_bytes();
    let mut i = json.find('{')? + 1;
    loop {
        while b.get(i)?.is_ascii_whitespace() || b[i] == b',' {
            i += 1;
        }
        if b[i] == b'}' {
            return None;
        }
        let (k, after) = read_string(json, i)?;
        i = after;
        while b.get(i)?.is_ascii_whitespace() {
            i += 1;
        }
        if b[i] != b':' {
            return None;
        }
        i += 1;
        while b.get(i)?.is_ascii_whitespace() {
            i += 1;
        }
        if k == key {
            return if b[i] == b'"' { read_string(json, i).map(|(v, _)| v) } else { None };
        }
        i = skip_value(b, i)?;
    }
}

/// 送る文。指示（空なら要約を頼む）と、文書の名前と中身。長すぎる文書は先頭だけ。
pub fn compose_message(instruction: &str, name: &str, text: &str) -> String {
    let instruction = instruction.trim();
    let instruction = if instruction.is_empty() { "次の Markdown 文書を日本語で短く要約してください。" } else { instruction };
    let (body, cut) = if text.len() > MAX_DOC_BYTES {
        let mut end = MAX_DOC_BYTES;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        (&text[..end], true)
    } else {
        (text, false)
    };
    let mut m = format!("{instruction}\n\n--- {name} ---\n{body}");
    if !body.ends_with('\n') {
        m.push('\n');
    }
    m.push_str("--- ここまで ---");
    if cut {
        m.push_str(&format!("\n（長いので先頭の {} KB だけ送りました）", MAX_DOC_BYTES / 1024));
    }
    m
}

/// HTTP の返事を、状態コードと本文に分ける（`Transfer-Encoding: chunked` も読む）。
pub fn parse_http_response(raw: &[u8]) -> Result<(u16, String), String> {
    let head_end = raw.windows(4).position(|w| w == b"\r\n\r\n").ok_or("返事が途中で切れた")?;
    let head = std::str::from_utf8(&raw[..head_end]).map_err(|_| "返事の見出しが読めない")?;
    let mut lines = head.split("\r\n");
    let status: u16 = lines.next().and_then(|l| l.split(' ').nth(1)).and_then(|s| s.parse().ok()).ok_or("返事の状態が読めない")?;
    let chunked = lines.any(|l| {
        let (k, v) = l.split_once(':').unwrap_or((l, ""));
        k.trim().eq_ignore_ascii_case("transfer-encoding") && v.to_ascii_lowercase().contains("chunked")
    });
    let mut body = &raw[head_end + 4..];
    let bytes = if chunked {
        let mut out = Vec::new();
        loop {
            let nl = body.windows(2).position(|w| w == b"\r\n").ok_or("返事が途中で切れた")?;
            let size_s = std::str::from_utf8(&body[..nl]).map_err(|_| "返事が読めない")?;
            let size = usize::from_str_radix(size_s.split(';').next().unwrap_or("").trim(), 16).map_err(|_| "返事が読めない")?;
            body = &body[nl + 2..];
            if size == 0 {
                break;
            }
            out.extend_from_slice(body.get(..size).ok_or("返事が途中で切れた")?);
            body = body.get(size + 2..).unwrap_or(&[]);
        }
        out
    } else {
        body.to_vec()
    };
    Ok((status, String::from_utf8_lossy(&bytes).into_owned()))
}

/// 送って、返事の文を返す。ブロックする（数分かかることがある）。
pub fn send(cfg: &Config, message: &str) -> Result<String, String> {
    let url = parse_url(&webhook_endpoint(cfg))?;
    if !is_loopback(&url.host) {
        return Err(format!("送り先が同じ機械の中ではない（{}）。zclaw_ui.tsv の webhook_url を確かめて", url.host));
    }
    let body = format!("{{\"message\":{}}}", json_string(message));
    let mut req = format!(
        "POST {} HTTP/1.1\r\nHost: {}:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nX-Session-Id: zcode\r\nConnection: close\r\n",
        url.target,
        url.host,
        url.port,
        body.len()
    );
    if !cfg.bearer_token.is_empty() {
        req.push_str(&format!("Authorization: Bearer {}\r\n", cfg.bearer_token));
    }
    if !cfg.webhook_secret.is_empty() {
        req.push_str(&format!("X-Webhook-Secret: {}\r\n", cfg.webhook_secret));
    }
    req.push_str("\r\n");
    req.push_str(&body);

    let addr = (url.host.as_str(), url.port).to_socket_addrs().map_err(|e| format!("送り先が見つからない: {e}"))?.next().ok_or("送り先が見つからない")?;
    let mut s = TcpStream::connect_timeout(&addr, CONNECT_TIMEOUT).map_err(|e| format!("ZClaw のゲートウェイにつながらない（ZClaw のクイックスタートは済んでいる？）: {e}"))?;
    let _ = s.set_read_timeout(Some(READ_TIMEOUT));
    let _ = s.set_write_timeout(Some(CONNECT_TIMEOUT * 10));
    s.write_all(req.as_bytes()).map_err(|e| format!("送れなかった: {e}"))?;
    let mut raw = Vec::new();
    match s.take(MAX_RESPONSE_BYTES as u64).read_to_end(&mut raw) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::WouldBlock || e.kind() == io::ErrorKind::TimedOut => return Err("返事が来なかった（時間切れ）".into()),
        Err(e) => return Err(format!("返事を読めなかった: {e}")),
    }
    let (status, body) = parse_http_response(&raw)?;
    interpret(status, &body)
}

/// ゲートウェイの返事を、返事の文か、人に見せる失敗の文にする（`zclaw_gateway_response_model.cpp` と同じ読み方）。
pub fn interpret(status: u16, body: &str) -> Result<String, String> {
    if status == 401 {
        return Err("ゲートウェイに断られた（401）。ZClaw の設定でペアリングし直して".into());
    }
    if !(200..300).contains(&status) {
        let detail = json_field(body, "error").unwrap_or_else(|| body.chars().take(200).collect());
        return Err(format!("ZClaw がエラーを返した（HTTP {status}）: {detail}"));
    }
    if let Some(e) = json_field(body, "error").filter(|e| !e.is_empty()) {
        return Err(format!("ZClaw がエラーを返した: {e}"));
    }
    Ok(json_field(body, "response").filter(|r| !r.is_empty()).unwrap_or_else(|| body.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn reads_zclaw_ui_tsv() {
        let cfg = parse_config("webhook_url\thttp://127.0.0.1:42617/webhook\nagent_alias\t\nbearer_token\tzc_a\\\\b\nsetup_complete\t1\n");
        assert_eq!(cfg.webhook_url, DEFAULT_WEBHOOK);
        assert_eq!(cfg.agent_alias, "zclaw", "空なら zclaw");
        assert_eq!(cfg.bearer_token, "zc_a\\b");
        assert!(!format!("{cfg:?}").contains("zc_a"), "表示にトークンを出さない");
        assert_eq!(webhook_endpoint(&cfg), "http://127.0.0.1:42617/webhook?agent=zclaw");
    }

    #[test]
    fn urls() {
        assert_eq!(parse_url("http://127.0.0.1:42617/webhook?agent=a").unwrap(), Url { host: "127.0.0.1".into(), port: 42617, target: "/webhook?agent=a".into() });
        assert_eq!(parse_url("http://localhost?x=1").unwrap(), Url { host: "localhost".into(), port: 80, target: "/?x=1".into() });
        assert_eq!(parse_url("http://[::1]:8/w").unwrap().host, "::1");
        assert!(parse_url("https://example.com/").is_err());
        assert!(is_loopback("127.0.0.1") && is_loopback("::1") && !is_loopback("192.168.1.2"));
    }

    #[test]
    fn json_round_trip() {
        let s = "改行\n\"引用\" \\ タブ\t\u{1}";
        let j = format!("{{\"model\":{{\"a\":[1,\"}}\"]}},\"response\":{}}}", json_string(s));
        assert_eq!(json_field(&j, "response").as_deref(), Some(s));
        assert_eq!(json_field(&j, "error"), None);
        assert_eq!(json_field(r#"{"response":"😀 ok"}"#, "response").as_deref(), Some("😀 ok"));
        assert_eq!(json_field(r#"{ "n": 3, "error" : "no" }"#, "error").as_deref(), Some("no"));
    }

    #[test]
    fn message_has_instruction_and_document() {
        let m = compose_message("", "memo.md", "# メモ\n- a");
        assert!(m.starts_with("次の Markdown 文書を日本語で短く要約してください。"));
        assert!(m.contains("--- memo.md ---\n# メモ\n- a\n--- ここまで ---"));
        let long = "あ".repeat(MAX_DOC_BYTES);
        let m = compose_message("これは何？", "x.md", &long);
        assert!(m.starts_with("これは何？") && m.contains("先頭の 48 KB"));
        assert!(m.len() < MAX_DOC_BYTES + 200);
    }

    #[test]
    fn http_bodies() {
        let r = parse_http_response(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok").unwrap();
        assert_eq!(r, (200, "ok".into()));
        let r = parse_http_response(b"HTTP/1.1 200 OK\r\ntransfer-encoding: Chunked\r\n\r\n3\r\nabc\r\n2;x\r\nde\r\n0\r\n\r\n").unwrap();
        assert_eq!(r, (200, "abcde".into()));
        assert!(interpret(401, "{}").unwrap_err().contains("ペアリング"));
        assert_eq!(interpret(500, r#"{"error":"boom"}"#).unwrap_err(), "ZClaw がエラーを返した（HTTP 500）: boom");
        assert_eq!(interpret(200, r#"{"response":"要約です","model":"m"}"#).unwrap(), "要約です");
    }

    /// 本物のソケットで、ZeroClaw の代わりの小さなサーバーに送る。
    #[test]
    fn sends_to_a_fake_gateway() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let server = std::thread::spawn(move || {
            let (mut s, _) = l.accept().unwrap();
            let mut buf = Vec::new();
            let mut tmp = [0u8; 4096];
            // 見出しと本文を読み切る
            loop {
                let n = s.read(&mut tmp).unwrap();
                buf.extend_from_slice(&tmp[..n]);
                let text = String::from_utf8_lossy(&buf).into_owned();
                if let Some(h) = text.find("\r\n\r\n") {
                    let len: usize = text.lines().find_map(|l| l.strip_prefix("Content-Length: ")).unwrap().trim().parse().unwrap();
                    if buf.len() >= h + 4 + len {
                        break;
                    }
                }
            }
            let reply = "{\"response\":\"要約: a と b\"}";
            write!(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{reply}", reply.len()).unwrap();
            String::from_utf8(buf).unwrap()
        });
        let cfg = Config { webhook_url: format!("http://127.0.0.1:{port}/webhook"), agent_alias: "zclaw".into(), webhook_secret: String::new(), bearer_token: "tok".into() };
        let got = send(&cfg, "まとめて\n- a\n- b").unwrap();
        assert_eq!(got, "要約: a と b");
        let req = server.join().unwrap();
        assert!(req.starts_with("POST /webhook?agent=zclaw HTTP/1.1\r\n"));
        assert!(req.contains("Authorization: Bearer tok\r\n"));
        assert!(req.ends_with("{\"message\":\"まとめて\\n- a\\n- b\"}"));
    }

    #[test]
    fn refuses_other_machines_and_reports_no_gateway() {
        let cfg = Config { webhook_url: "http://192.0.2.1:42617/webhook".into(), ..Config::default() };
        assert!(send(&cfg, "x").unwrap_err().contains("同じ機械の中ではない"));
        // 誰も待っていないポート
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let cfg = Config { webhook_url: format!("http://127.0.0.1:{port}/webhook"), ..Config::default() };
        assert!(send(&cfg, "x").unwrap_err().contains("つながらない"));
    }
}
