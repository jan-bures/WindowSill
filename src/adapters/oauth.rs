//! Public clients only. ID tokens are accepted exclusively from the TLS-protected
//! token endpoint in code flow, never from the browser, callback or layout.
use super::http::{self, Error::*, HttpClient, Request, Result, encode};
use crate::catalog::now;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpListener,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
const PERSONAL: &str = "9188040d-6c67-4c5b-b112-36a304b66dad";
unsafe extern "C" {
    fn fm_random_bytes(out: *mut u8, n: u32) -> i32;
    fn fm_sha256(bytes: *const u8, n: u32, out: *mut u8) -> i32;
}
const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
fn b64(input: &[u8]) -> String {
    let mut out = String::new();
    for chunk in input.chunks(3) {
        let mut n = 0u32;
        for &b in chunk {
            n = (n << 8) | b as u32;
        }
        n <<= (3 - chunk.len()) * 8;
        for i in 0..=chunk.len() {
            out.push(ALPHABET[((n >> (18 - 6 * i)) & 63) as usize] as char)
        }
    }
    out
}
fn unb64(input: &str) -> Option<Vec<u8>> {
    let mut buf = vec![];
    let mut bits = 0;
    let mut acc = 0u32;
    for c in input.bytes() {
        acc = (acc << 6) | ALPHABET.iter().position(|v| *v == c)? as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            buf.push((acc >> bits) as u8)
        }
    }
    (b64(&buf) == input).then_some(buf)
}
fn random() -> Result<String> {
    let mut bytes = [0; 32];
    if unsafe { fm_random_bytes(bytes.as_mut_ptr(), 32) } != 1 {
        return Err(Failed);
    }
    Ok(b64(&bytes))
}
fn challenge(verifier: &str) -> Result<String> {
    let mut hash = [0; 32];
    if unsafe { fm_sha256(verifier.as_ptr(), verifier.len() as u32, hash.as_mut_ptr()) } != 1 {
        return Err(Failed);
    }
    Ok(b64(&hash))
}
pub fn scope(provider: &str, offline: bool) -> Result<String> {
    let base = match provider {
        "Mail" => "openid Mail.ReadBasic",
        "Calendar" => "openid Calendars.Read",
        "Spotify" => {
            return Ok("user-read-currently-playing user-library-read user-library-modify".into());
        }
        _ => return Err(Failed),
    };
    Ok(format!(
        "{base}{}",
        if offline { " offline_access" } else { "" }
    ))
}
fn authority(g: &Value) -> Result<String> {
    if g["provider"] == "Spotify" {
        return Ok("https://accounts.spotify.com".into());
    }
    let route = match g["category"].as_str() {
        Some("Personal") => "consumers",
        Some("Work") => "organizations",
        _ => return Err(Reauth),
    };
    Ok(format!(
        "https://login.microsoftonline.com/{route}/oauth2/v2.0"
    ))
}
fn account(jwt: &str, g: &Value, nonce: Option<&str>) -> Option<String> {
    let parts: Vec<_> = jwt.split('.').collect();
    if parts.len() != 3 || parts[2].is_empty() {
        return None;
    }
    let head: Value = serde_json::from_slice(&unb64(parts[0])?).ok()?;
    let c: Value = serde_json::from_slice(&unb64(parts[1])?).ok()?;
    let tid = c["tid"].as_str()?.to_ascii_lowercase();
    if head["alg"] != "RS256"
        || tid.len() != 36
        || !tid.bytes().enumerate().all(|(i, b)| {
            if [8, 13, 18, 23].contains(&i) {
                b == b'-'
            } else {
                b.is_ascii_hexdigit()
            }
        })
        || c["iss"] != format!("https://login.microsoftonline.com/{tid}/v2.0")
        || g["category"] != if tid == PERSONAL { "Personal" } else { "Work" }
        || c["aud"].as_str()? != g["client"].as_str()?
        || c["exp"].as_u64()? <= now()
        || c["nbf"].as_u64().unwrap_or(0) > now() + 60
        || nonce.is_some_and(|n| c["nonce"] != n)
    {
        return None;
    }
    let id = c["oid"].as_str().or_else(|| c["sub"].as_str())?;
    if id.is_empty()
        || id.len() > 256
        || !id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
    {
        return None;
    }
    Some(format!("{tid}:{id}"))
}
fn callback(line: &str, state: &str) -> Option<String> {
    let target = line
        .strip_prefix("GET /callback?")?
        .strip_suffix(" HTTP/1.1")?;
    let mut received = None;
    let mut code = None;
    for part in target.split('&') {
        let (key, value) = part.split_once('=')?;
        let value = http::decode(value)?;
        match http::decode(key)?.as_str() {
            "state" if received.is_none() => received = Some(value),
            "code" if code.is_none() => code = Some(value),
            "state" | "code" | "error" => return None,
            _ => {}
        }
    }
    if received.as_deref() != Some(state) {
        return None;
    }
    code.filter(|s| !s.is_empty())
}
fn valid_client_id(id: &str) -> bool {
    (1..=128).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}
fn read_client_id_from_json(bytes: &[u8], spotify: bool) -> Option<String> {
    let doc: Value = serde_json::from_slice(bytes).ok()?;
    let key = if spotify {
        "spotify_client_id"
    } else {
        "microsoft_client_id"
    };
    doc[key]
        .as_str()
        .map(str::trim)
        .filter(|id| valid_client_id(id))
        .map(str::to_owned)
}
fn client_id(spotify: bool) -> Result<String> {
    let (env, legacy) = if spotify {
        (
            "WINDOWSILL_SPOTIFY_CLIENT_ID",
            "FLUENT_METRO_SPOTIFY_CLIENT_ID",
        )
    } else {
        ("WINDOWSILL_MS_CLIENT_ID", "FLUENT_METRO_MS_CLIENT_ID")
    };
    if let Some(id) = std::env::var(env)
        .or_else(|_| std::env::var(legacy))
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| valid_client_id(s))
    {
        return Ok(id);
    }
    let mut candidates = Vec::new();
    if let Some(local) = std::env::var_os("LOCALAPPDATA") {
        let base = std::path::PathBuf::from(local);
        candidates.push(base.join("WindowSill").join("oauth.json"));
        candidates.push(base.join("FluentMetro").join("oauth.json"));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        candidates.push(dir.join("oauth.json"));
    }
    for path in candidates {
        if let Ok(bytes) = std::fs::read(&path)
            && let Some(id) = read_client_id_from_json(&bytes, spotify)
        {
            return Ok(id);
        }
    }
    Err(Unconfigured)
}
fn listen(spotify: bool, allow_ephemeral: bool) -> Result<TcpListener> {
    let ports: &[u16] = match (spotify, allow_ephemeral) {
        (false, _) => &[0],
        (true, false) => &[43821, 43822],
        (true, true) => &[43821, 43822, 0],
    };
    ports
        .iter()
        .find_map(|&p| TcpListener::bind(("127.0.0.1", p)).ok())
        .ok_or(Failed)
}
fn authorize_url(
    g: &Value,
    redirect: &str,
    verifier: &str,
    nonce: &str,
    state: &str,
) -> Result<String> {
    let id = g["client"].as_str().ok_or(Failed)?;
    if !valid_client_id(id) {
        return Err(Failed);
    }
    let scope = scope(g["provider"].as_str().ok_or(Failed)?, g["offline"] == true)?;
    let extra = if g["provider"] == "Spotify" {
        "show_dialog=true".into()
    } else {
        format!("prompt=select_account&nonce={nonce}")
    };
    Ok(format!(
        "{}/authorize?client_id={id}&response_type=code&redirect_uri={redirect}&scope={}&code_challenge={}&code_challenge_method=S256&state={state}&{extra}",
        authority(g)?,
        encode(&scope),
        challenge(verifier)?
    ))
}
pub fn login(client: &dyn HttpClient, mut g: Value, cancel: &AtomicBool) -> Result<Value> {
    let spotify = g["provider"] == "Spotify";
    let id = client_id(spotify)?;
    g["client"] = json!(id);
    g["offline"] = json!(true);
    let verifier = random()?;
    let nonce = random()?;
    let state = random()?;
    let listener = listen(spotify, true)?;
    listener.set_nonblocking(true).map_err(|_| Failed)?;
    let addr = listener.local_addr().map_err(|_| Failed)?;
    let redirect = encode(&format!("http://{addr}/callback"));
    let url = authorize_url(&g, &redirect, &verifier, &nonce, &state)?;
    if cancel.load(Ordering::Acquire) || !http::open(&url) {
        return Err(Failed);
    }
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(180) && !cancel.load(Ordering::Acquire) {
        let (mut stream, _) = match listener.accept() {
            Ok(pair) => pair,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(100));
                continue;
            }
            _ => return Err(Failed),
        };
        let _ = stream.set_nonblocking(false);
        stream
            .set_read_timeout(Some(Duration::from_secs(2)))
            .map_err(|_| Failed)?;
        let mut buf = [0; 16384];
        let mut len = 0;
        let deadline = Instant::now() + Duration::from_secs(3);
        while len < buf.len()
            && Instant::now() < deadline
            && !buf[..len].windows(4).any(|s| s == b"\r\n\r\n")
        {
            match stream.read(&mut buf[len..]) {
                Ok(0) | Err(_) => break,
                Ok(n) => len += n,
            }
        }
        let raw = std::str::from_utf8(&buf[..len]).unwrap_or("");
        let mut lines = raw.lines();
        let first = lines.next().unwrap_or("");
        if !raw.contains("\r\n\r\n")
            || !lines.any(|l| l.eq_ignore_ascii_case(&format!("Host: {addr}")))
        {
            continue;
        }
        let code = callback(first, &state);
        let _=stream.write_all(b"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: text/plain\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\r\nReturn to WindowSill to check sign-in.");
        if first.starts_with("GET /callback?")
            && first.contains("error=")
            && first.contains(&format!("state={state}"))
        {
            return Err(Reauth);
        }
        let Some(code) = code else { continue };
        if cancel.load(Ordering::Acquire) {
            return Err(Failed);
        }
        let form = format!(
            "grant_type=authorization_code&code={}&redirect_uri={redirect}&code_verifier={verifier}",
            encode(&code)
        );
        exchange(client, &mut g, &form, Some(&nonce))?;
        return Ok(g);
    }
    Err(Failed)
}
fn exchange(
    client: &dyn HttpClient,
    g: &mut Value,
    fields: &str,
    nonce: Option<&str>,
) -> Result<()> {
    let spotify = g["provider"] == "Spotify";
    let url = format!(
        "{}{}",
        authority(g)?,
        if spotify { "/api/token" } else { "/token" }
    );
    let scope = scope(g["provider"].as_str().ok_or(Reauth)?, g["offline"] == true)?;
    let mut form = format!(
        "client_id={}&{fields}",
        encode(g["client"].as_str().ok_or(Reauth)?)
    );
    if !spotify {
        form.push_str(&format!("&scope={}", encode(&scope)))
    }
    let r = client.send(Request {
        method: "POST",
        url: &url,
        token: None,
        form: &form,
    })?;
    if r.status == 400 {
        return Err(Reauth);
    }
    let data: Value = serde_json::from_str(&http::check(r)?).map_err(|_| Reauth)?;
    if !data["token_type"]
        .as_str()
        .is_some_and(|s| s.eq_ignore_ascii_case("bearer"))
    {
        return Err(Reauth);
    }
    if !spotify && (nonce.is_some() || !data["id_token"].is_null()) {
        let stable = account(data["id_token"].as_str().ok_or(Reauth)?, g, nonce).ok_or(Reauth)?;
        if !g["account"].is_null() && g["account"] != stable {
            return Err(Reauth);
        }
        g["account"] = json!(stable);
    }
    let token = data["access_token"]
        .as_str()
        .filter(|s| !s.is_empty())
        .ok_or(Reauth)?;
    let ttl = data["expires_in"]
        .as_u64()
        .filter(|s| *s > 30 && *s <= 86400)
        .ok_or(Reauth)?;
    g["access"] = json!(token);
    g["expires"] = json!(now() + ttl);
    if g["offline"] == true
        && let Some(t) = data["refresh_token"].as_str()
    {
        g["refresh"] = json!(t)
    }
    if g["offline"] != true {
        g.as_object_mut().unwrap().remove("refresh");
    }
    Ok(())
}
pub fn authorize(client: &dyn HttpClient, g: &mut Value) -> Result<()> {
    if g["provider"] != "Spotify" && g["account"].as_str().is_none() {
        return Err(Reauth);
    }
    if g["expires"].as_u64().unwrap_or(0) > now() + 30 && g["access"].is_string() {
        return Ok(());
    }
    if g["offline"] != true {
        return Err(Reauth);
    }
    let refresh = encode(g["refresh"].as_str().ok_or(Reauth)?);
    exchange(
        client,
        g,
        &format!("grant_type=refresh_token&refresh_token={refresh}"),
        None,
    )
}
pub fn clear(g: &mut Value) {
    for k in ["access", "refresh", "expires"] {
        if let Some(obj) = g.as_object_mut() {
            obj.remove(k);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registered_loopback_urls() {
        let ms = listen(false, false).unwrap();
        let sp = listen(true, false).unwrap();
        let second = listen(true, false).unwrap();
        assert_eq!(sp.local_addr().unwrap().port(), 43821);
        assert_eq!(second.local_addr().unwrap().port(), 43822);
        assert!(listen(true, false).is_err());
        assert!(listen(true, true).is_ok());
        const SAMPLE_MS: &str = "00000000-1111-2222-3333-444444444444";
        const SAMPLE_SPOTIFY: &str = "0123456789abcdef0123456789abcdef";
        for (provider, client, listener) in [
            ("Mail", SAMPLE_MS, &ms),
            ("Calendar", SAMPLE_MS, &ms),
            ("Spotify", SAMPLE_SPOTIFY, &sp),
            ("Spotify", SAMPLE_SPOTIFY, &second),
        ] {
            let redirect = encode(&format!(
                "http://{}/callback",
                listener.local_addr().unwrap()
            ));
            let g =
                json!({"provider":provider,"client":client,"offline":true,"category":"Personal"});
            let url = authorize_url(&g, &redirect, "verifier", "nonce", "state").unwrap();
            assert!(
                url.contains(&format!("client_id={client}&"))
                    && url.contains(&format!("redirect_uri={redirect}&"))
                    && url.contains("code_challenge_method=S256")
            );
            assert_eq!(url.contains("user-library-read"), provider == "Spotify");
            assert_eq!(url.contains("offline_access"), provider != "Spotify");
        }
    }
    #[test]
    fn s256_and_callback() {
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk").unwrap(),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
        assert_ne!(random().unwrap(), random().unwrap());
        for bad in [
            "GET /callbackx?state=x&code=c HTTP/1.1",
            "GET /callback?state=y&code=c HTTP/1.1",
            "GET /callback?state=x&state=y&code=c HTTP/1.1",
        ] {
            assert!(callback(bad, "x").is_none())
        }
        assert_eq!(
            callback("GET /callback?state=x&code=c%2B1 HTTP/1.1", "x").unwrap(),
            "c+1"
        )
    }
    #[test]
    fn claims_and_refresh() {
        for (category, tid) in [
            ("Work", "00000000-1111-2222-3333-444444444444"),
            ("Personal", PERSONAL),
        ] {
            let mut g = json!({"category":category,"client":"client","provider":"Mail"});
            assert!(authority(&g).unwrap().contains(if category == "Work" {
                "organizations"
            } else {
                "consumers"
            }));
            let jwt = |iss: &str| {
                format!("{}.{}.sig",b64(br#"{"alg":"RS256"}"#),b64(json!({"iss":format!("https://login.microsoftonline.com/{iss}/v2.0"),"tid":tid,"exp":now()+3600,"oid":"abc","nonce":"xyz","aud":"client"}).to_string().as_bytes()))
            };
            assert!(account(&jwt(tid), &g, Some("wrong")).is_none());
            assert!(account(&jwt("invalid"), &g, Some("xyz")).is_none());
            g["account"] = json!(account(&jwt(tid), &g, Some("xyz")).unwrap());
            let fake = http::tests::Fake::new(&[(
                200,
                r#"{"access_token":"new","token_type":"Bearer","expires_in":3600}"#,
            )]);
            g["refresh"] = json!("fixture");
            assert_eq!(authorize(&fake, &mut g), Err(Reauth));
            g["offline"] = json!(true);
            authorize(&fake, &mut g).unwrap();
            assert!(g["access"] == "new");
            g["category"] = json!(if category == "Work" {
                "Personal"
            } else {
                "Work"
            });
            assert!(account(&jwt(tid), &g, Some("xyz")).is_none());
        }
    }
    #[test]
    fn oauth_json_config_reads_local_client_ids() {
        let raw = br#"{"microsoft_client_id":"00000000-1111-2222-3333-444444444444","spotify_client_id":"0123456789abcdef0123456789abcdef"}"#;
        assert_eq!(
            read_client_id_from_json(raw, false).as_deref(),
            Some("00000000-1111-2222-3333-444444444444")
        );
        assert_eq!(
            read_client_id_from_json(raw, true).as_deref(),
            Some("0123456789abcdef0123456789abcdef")
        );
        assert!(read_client_id_from_json(br#"{"microsoft_client_id":"bad id!"}"#, false).is_none());
        assert!(read_client_id_from_json(br#"{}"#, true).is_none());
    }
}
