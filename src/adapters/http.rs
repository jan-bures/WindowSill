//! No provider data in errors. All requests are one-shot, including PUT.
use serde_json::Value;
use std::time::Duration;

unsafe extern "C" {
    fn fm_http(
        method: *const u16,
        url: *const u16,
        headers: *const u16,
        body: *const u8,
        length: u32,
        retry: *mut u16,
        retry_chars: u32,
        dest: *mut u8,
        cap: u32,
        used: *mut u32,
    ) -> u32;
    fn fm_open_https(url: *const u16) -> i32;
    fn fm_http_date(text: *const u16) -> i64;
    fn fm_timestamp(time: *const [u16; 8]) -> i64;
    fn fm_time(epoch: i64, local: i32, out: *mut [u16; 8]) -> i32;
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub fn open(url: &str) -> bool {
    !url.contains('\0')
        && crate::windows::in_apartment(|| unsafe { fm_open_https(wide(url).as_ptr()) == 1 })
}
pub fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char)
        } else {
            out.push_str(&format!("%{b:02X}"))
        }
    }
    out
}
pub fn decode(s: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut it = s.bytes();
    while let Some(c) = it.next() {
        bytes.push(match c {
            b'+' => b' ',
            b'%' => {
                ((it.next()? as char).to_digit(16)? * 16 + (it.next()? as char).to_digit(16)?) as u8
            }
            _ => c,
        });
    }
    String::from_utf8(bytes)
        .ok()
        .filter(|s| !s.chars().any(char::is_control))
}
pub struct Request<'a> {
    pub method: &'static str,
    pub url: &'a str,
    pub token: Option<&'a str>,
    pub form: &'a str,
}
pub struct Response {
    pub status: u32,
    pub retry: String,
    pub body: String,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Reauth,
    Unconfigured,
    Failed,
    Throttle(Option<u64>),
}
pub type Result<T> = std::result::Result<T, Error>;
pub trait HttpClient {
    fn send(&self, r: Request<'_>) -> Result<Response>;
}
pub struct Offline;
impl HttpClient for Offline {
    fn send(&self, _: Request<'_>) -> Result<Response> {
        Err(Error::Failed)
    }
}
pub struct Native;
impl HttpClient for Native {
    fn send(&self, r: Request<'_>) -> Result<Response> {
        if !r.url.starts_with("https://")
            || r.url.chars().any(char::is_control)
            || r.form.len() > 65536
        {
            return Err(Error::Failed);
        }
        let mut headers = String::from("Accept: application/json\r\n");
        if let Some(t) = r.token {
            if t.is_empty() || !t.bytes().all(|c| c.is_ascii_graphic()) {
                return Err(Error::Failed);
            }
            headers.push_str(&format!("Authorization: Bearer {t}\r\n"));
        }
        if !r.form.is_empty() {
            headers.push_str("Content-Type: application/x-www-form-urlencoded\r\n")
        }
        let mut buf = vec![0; 2 * 1024 * 1024];
        let mut used = 0;
        let mut retry = [0; 128];
        let status = unsafe {
            fm_http(
                wide(r.method).as_ptr(),
                wide(r.url).as_ptr(),
                wide(&headers).as_ptr(),
                r.form.as_ptr(),
                r.form.len() as u32,
                retry.as_mut_ptr(),
                128,
                buf.as_mut_ptr(),
                buf.len() as u32,
                &mut used,
            )
        };
        if status == 0 {
            return Err(Error::Failed);
        }
        buf.truncate(used as usize);
        Ok(Response {
            status,
            body: String::from_utf8(buf).map_err(|_| Error::Failed)?,
            retry: String::from_utf16_lossy(retry.split(|c| *c == 0).next().unwrap()),
        })
    }
}
fn retry_after(value: &str, now: u64) -> Option<u64> {
    let value = value.trim();
    if let Ok(n) = value.parse() {
        return Some(n);
    }
    let when = unsafe { fm_http_date(wide(value).as_ptr()) };
    (when >= 0).then(|| (when as u64).saturating_sub(now))
}
pub fn check(r: Response) -> Result<String> {
    match r.status {
        200..=299 => Ok(r.body),
        401 | 403 => Err(Error::Reauth),
        429 | 503 => Err(Error::Throttle(retry_after(
            &r.retry,
            crate::catalog::now(),
        ))),
        _ => Err(Error::Failed),
    }
}
pub fn json(client: &dyn HttpClient, url: &str, token: Option<&str>) -> Result<Value> {
    let raw = check(client.send(Request {
        method: "GET",
        url,
        token,
        form: "",
    })?)?;
    serde_json::from_str(&raw).map_err(|_| Error::Failed)
}
pub fn get_raw(url: &str, extra_headers: &[(&str, &str)]) -> Result<Response> {
    if !url.starts_with("https://") || url.chars().any(char::is_control) {
        return Err(Error::Failed);
    }
    let mut headers = String::from("Accept: application/json\r\n");
    for &(name, value) in extra_headers {
        if name.is_empty()
            || value.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_graphic() && b != b':')
            || !value.bytes().all(|b| b == b' ' || b.is_ascii_graphic())
        {
            return Err(Error::Failed);
        }
        headers.push_str(name);
        headers.push_str(": ");
        headers.push_str(value);
        headers.push_str("\r\n");
    }
    let mut buf = vec![0; 2 * 1024 * 1024];
    let mut used = 0;
    let mut retry = [0; 128];
    let status = unsafe {
        fm_http(
            wide("GET").as_ptr(),
            wide(url).as_ptr(),
            wide(&headers).as_ptr(),
            std::ptr::null(),
            0,
            retry.as_mut_ptr(),
            128,
            buf.as_mut_ptr(),
            buf.len() as u32,
            &mut used,
        )
    };
    if status == 0 {
        return Err(Error::Failed);
    }
    buf.truncate(used as usize);
    Ok(Response {
        status,
        body: String::from_utf8(buf).map_err(|_| Error::Failed)?,
        retry: String::from_utf16_lossy(retry.split(|c| *c == 0).next().unwrap()),
    })
}
pub fn post_raw(url: &str, body: &str, extra_headers: &[(&str, &str)]) -> Result<Response> {
    if !url.starts_with("https://") || url.chars().any(char::is_control) || body.len() > 65536 {
        return Err(Error::Failed);
    }
    let mut headers = String::from("Accept: application/json\r\nContent-Type: application/json\r\n");
    for &(name, value) in extra_headers {
        if name.is_empty()
            || value.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_graphic() && b != b':')
            || !value.bytes().all(|b| b == b' ' || b.is_ascii_graphic())
        {
            return Err(Error::Failed);
        }
        headers.push_str(name);
        headers.push_str(": ");
        headers.push_str(value);
        headers.push_str("\r\n");
    }
    let mut buf = vec![0; 2 * 1024 * 1024];
    let mut used = 0;
    let mut retry = [0; 128];
    let status = unsafe {
        fm_http(
            wide("POST").as_ptr(),
            wide(url).as_ptr(),
            wide(&headers).as_ptr(),
            body.as_ptr(),
            body.len() as u32,
            retry.as_mut_ptr(),
            128,
            buf.as_mut_ptr(),
            buf.len() as u32,
            &mut used,
        )
    };
    if status == 0 {
        return Err(Error::Failed);
    }
    buf.truncate(used as usize);
    Ok(Response {
        status,
        body: String::from_utf8(buf).map_err(|_| Error::Failed)?,
        retry: String::from_utf16_lossy(retry.split(|c| *c == 0).next().unwrap()),
    })
}
pub fn post_json(url: &str, body: &str) -> Result<Value> {
    if !url.starts_with("https://") || url.chars().any(char::is_control) || body.len() > 65536 {
        return Err(Error::Failed);
    }
    let headers = "Accept: application/json\r\nContent-Type: application/json\r\n";
    let mut buf = vec![0; 2 * 1024 * 1024];
    let mut used = 0;
    let mut retry = [0; 128];
    let status = unsafe {
        fm_http(
            wide("POST").as_ptr(),
            wide(url).as_ptr(),
            wide(headers).as_ptr(),
            body.as_ptr(),
            body.len() as u32,
            retry.as_mut_ptr(),
            128,
            buf.as_mut_ptr(),
            buf.len() as u32,
            &mut used,
        )
    };
    if status == 0 {
        return Err(Error::Failed);
    }
    buf.truncate(used as usize);
    let raw = check(Response {
        status,
        body: String::from_utf8(buf).map_err(|_| Error::Failed)?,
        retry: String::from_utf16_lossy(retry.split(|c| *c == 0).next().unwrap()),
    })?;
    serde_json::from_str(&raw).map_err(|_| Error::Failed)
}
impl Error {
    pub fn delay(self, attempt: u32) -> Duration {
        Duration::from_secs(match self {
            Self::Throttle(Some(s)) => s.clamp(1, 315360000),
            _ => (15u64 << attempt.min(6)).min(900),
        })
    }
}
// SYSTEMTIME layout. Convert each event independently with Windows dynamic DST rules.
pub fn time(epoch: u64, local: bool) -> [u16; 8] {
    let mut t = [0; 8];
    unsafe { fm_time(epoch as i64, local.into(), &mut t) };
    t
}
pub fn system_timestamp(t: &[u16; 8]) -> Option<i64> {
    let secs = unsafe { fm_timestamp(t) };
    (secs >= 0).then_some(secs)
}
pub fn offset(epoch: u64) -> i64 {
    unsafe { fm_timestamp(&time(epoch, true)) - epoch as i64 }
}
pub fn utc(epoch: u64) -> String {
    let [y, m, _, d, h, i, s, _] = time(epoch, false);
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{i:02}:{s:02}Z")
}
pub fn timestamp(raw: &str) -> Option<u64> {
    let raw = raw.strip_suffix('Z').unwrap_or(raw);
    if !raw.is_ascii()
        || raw.len() < 16
        || &raw[4..5] != "-"
        || &raw[7..8] != "-"
        || &raw[10..11] != "T"
        || &raw[13..14] != ":"
    {
        return None;
    }
    let sec = if raw.len() == 16 {
        0
    } else {
        if raw.get(16..17)? != ":"
            || (raw.len() > 19
                && (!raw[19..].starts_with('.') || !raw[20..].bytes().all(|c| c.is_ascii_digit())))
        {
            return None;
        }
        raw.get(17..19)?.parse().ok()?
    };
    let t = [
        raw[..4].parse().ok()?,
        raw[5..7].parse().ok()?,
        0,
        raw[8..10].parse().ok()?,
        raw[11..13].parse().ok()?,
        raw[14..16].parse().ok()?,
        sec,
        0,
    ];
    u64::try_from(unsafe { fm_timestamp(&t) }).ok()
}
#[cfg(test)]
pub mod tests {
    use super::*;
    pub struct Fake(pub std::sync::Mutex<Vec<Response>>);
    impl Fake {
        pub fn new(rows: &[(u32, &str)]) -> Self {
            Self(std::sync::Mutex::new(
                rows.iter()
                    .rev()
                    .map(|(status, text)| Response {
                        status: *status,
                        retry: "47".into(),
                        body: text.to_string(),
                    })
                    .collect(),
            ))
        }
    }
    impl HttpClient for Fake {
        fn send(&self, _: Request<'_>) -> Result<Response> {
            Ok(self.0.lock().unwrap().pop().expect("unexpected request"))
        }
    }
    #[test]
    fn dates_and_urls() {
        assert_eq!(
            retry_after("Wed, 21 Oct 2015 07:28:00 GMT", 1445412470),
            Some(10)
        );
        assert_eq!(retry_after("81", 0), Some(81));
        assert_eq!(
            utc(timestamp("2026-01-30T12:53:11.0000000").unwrap()),
            "2026-01-30T12:53:11Z"
        );
        unsafe extern "C" {
            fn fm_allowed_https(url: *const u16) -> i32;
        }
        for url in [
            "https://login.microsoftonline.com/consumers/oauth2/v2.0/authorize?client_id=client&response_type=code&redirect_uri=http%3A%2F%2F127.0.0.1%3A1234%2Fcallback&scope=openid%20Mail.ReadBasic&code_challenge=abc&code_challenge_method=S256&state=x&nonce=y&prompt=select_account",
            "https://accounts.spotify.com/authorize?scope=user-read-currently-playing%20user-library-modify&show_dialog=true",
            "https://open-meteo.com/en/docs#latitude=12.3&longitude=-45&hourly=temperature_2m&daily=temperature_2m_max,temperature_2m_min&timezone=auto&temperature_unit=celsius",
            "https://outlook.live.com/mail/0/inbox",
        ] {
            assert_eq!(unsafe { fm_allowed_https(wide(url).as_ptr()) }, 1)
        }
        for url in [
            "file:///foo",
            "http://accounts.spotify.com/authorize",
            "https://outlook.live.com/mail/0/inbox?token=x",
            "https://accounts.spotify.com/authorize?access_token=x",
            "https://accounts.spotify.com/authorize?state=%0a",
            "https://accounts.spotify.com/authorize?x=\r",
        ] {
            assert_eq!(unsafe { fm_allowed_https(wide(url).as_ptr()) }, 0)
        }
        assert!(
            Native
                .send(Request {
                    method: "GET",
                    url: "http://example.invalid",
                    token: None,
                    form: ""
                })
                .is_err()
        );
    }
}
