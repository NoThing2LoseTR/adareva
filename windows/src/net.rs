use windows::Foundation::Uri;
use windows::Storage::Streams::{DataReader, InputStreamOptions};
use windows::Web::Http::Filters::{HttpBaseProtocolFilter, HttpCacheReadBehavior, HttpCacheWriteBehavior, HttpCookieUsageBehavior};
use windows::Web::Http::{HttpClient, HttpCompletionOption};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::{HSTRING, Result};

use crate::log;

const USER_AGENT: &str = "Adareva";
const MAX_BYTES: u32 = 40 * 1024 * 1024;
const MAX_TEXT: u32 = 8 * 1024 * 1024;

fn parse_json(body: &[u8]) -> Option<serde_json::Value> {
    serde_json::from_slice(body.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(body)).ok()
}

pub struct Net(HttpClient);

impl Net {
    pub fn new() -> Result<Net> {
        let filter = HttpBaseProtocolFilter::new()?;
        filter.SetAllowUI(false)?;
        filter.SetAutomaticDecompression(false)?;
        filter.SetCookieUsageBehavior(HttpCookieUsageBehavior::NoCookies)?;
        let cache = filter.CacheControl()?;
        cache.SetReadBehavior(HttpCacheReadBehavior::NoCache)?;
        cache.SetWriteBehavior(HttpCacheWriteBehavior::NoCache)?;
        let client = HttpClient::Create(&filter)?;
        client.DefaultRequestHeaders()?.UserAgent()?.TryParseAdd(&HSTRING::from(USER_AGENT))?;
        Ok(Net(client))
    }

    pub fn json(&self, url: &str) -> Result<Option<serde_json::Value>> {
        Ok(self.bytes_up_to(url, MAX_TEXT)?.and_then(|b| parse_json(&b)))
    }

    pub fn bytes(&self, url: &str) -> Result<Option<Vec<u8>>> {
        self.bytes_up_to(url, MAX_BYTES)
    }

    pub fn bytes_up_to(&self, url: &str, most: u32) -> Result<Option<Vec<u8>>> {
        let resp = self.0.GetWithOptionAsync(&Uri::CreateUri(&HSTRING::from(url))?, HttpCompletionOption::ResponseHeadersRead)?.join()?;
        if !resp.IsSuccessStatusCode()? {
            return Ok(None);
        }
        let said = resp.Content()?.Headers()?.ContentLength().ok().and_then(|n| n.Value().ok());
        if said.is_some_and(|n| n > u64::from(most)) {
            return Ok(None);
        }
        let reader = DataReader::CreateDataReader(&resp.Content()?.ReadAsInputStreamAsync()?.join()?)?;
        reader.SetInputStreamOptions(InputStreamOptions::Partial)?;
        read_capped(
            || {
                let n = reader.LoadAsync(PIECE)?.join()?;
                let mut piece = vec![0u8; n as usize];
                reader.ReadBytes(&mut piece)?;
                Ok(piece)
            },
            most,
        )
    }
}

impl Net {
    pub fn pieces(&self, url: &str, each: &mut dyn FnMut(&[u8]) -> bool) -> Result<bool> {
        let resp = self.0.GetWithOptionAsync(&Uri::CreateUri(&HSTRING::from(url))?, HttpCompletionOption::ResponseHeadersRead)?.join()?;
        if !resp.IsSuccessStatusCode()? {
            return Ok(false);
        }
        let reader = DataReader::CreateDataReader(&resp.Content()?.ReadAsInputStreamAsync()?.join()?)?;
        reader.SetInputStreamOptions(InputStreamOptions::Partial)?;
        let mut piece = vec![0u8; BIG_PIECE as usize];
        loop {
            let n = reader.LoadAsync(BIG_PIECE)?.join()? as usize;
            if n == 0 {
                return Ok(true);
            }
            reader.ReadBytes(&mut piece[..n])?;
            if !each(&piece[..n]) {
                return Ok(true);
            }
        }
    }
}

const BIG_PIECE: u32 = 1024 * 1024;
const PIECE: u32 = 64 * 1024;

fn read_capped(mut next: impl FnMut() -> Result<Vec<u8>>, most: u32) -> Result<Option<Vec<u8>>> {
    let mut out = Vec::new();
    loop {
        let piece = next()?;
        if piece.is_empty() {
            return Ok(Some(out));
        }
        out.extend_from_slice(&piece);
        if out.len() > most as usize {
            return Ok(None);
        }
    }
}

pub fn spawn(name: &str, job: impl FnOnce() + Send + 'static) {
    let spawned = std::thread::Builder::new().name(name.into()).spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        job();
    });
    if let Err(e) = spawned {
        log::debug(&format!("{name} thread failed: {e}"));
    }
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_is_read_with_or_without_a_byte_order_mark() {
        assert_eq!(parse_json(b"{\"a\":1}"), Some(serde_json::json!({"a": 1})));
        assert_eq!(parse_json(b"\xEF\xBB\xBF[1,2]"), Some(serde_json::json!([1, 2])));
        assert_eq!(parse_json(b"not json"), None);
    }

    #[test]
    fn an_answer_too_long_is_given_up_without_reading_the_rest() {
        let mut asked = 0;
        let got = read_capped(
            || {
                asked += 1;
                Ok(vec![7u8; 4])
            },
            10,
        );
        assert_eq!(got.unwrap(), None);
        assert_eq!(asked, 3, "stopped at the chunk that went over");
        let mut parts = vec![vec![1u8, 2], vec![3], vec![]].into_iter();
        assert_eq!(read_capped(|| Ok(parts.next().unwrap_or_default()), 3).unwrap(), Some(vec![1, 2, 3]), "exactly the most is fine");
    }

    #[test]
    fn query_values_are_percent_encoded() {
        assert_eq!(url_encode("AC/DC & Me ü"), "AC%2FDC%20%26%20Me%20%C3%BC");
        assert_eq!(url_encode("a-b_c.d~"), "a-b_c.d~");
    }
}
