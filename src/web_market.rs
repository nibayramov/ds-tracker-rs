use std::ffi::c_void;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
    WINHTTP_FLAG_SECURE,
};

#[derive(Clone, Debug, Default)]
pub struct WebListing {
    pub shop_name: String,
    pub town: String,
    pub loc_code: String,
    pub item_name: String,
    pub item_details: String,
    pub item_code: String,
    pub sell_price: u64,
    pub buy_price: u64,
    pub qty: u64,
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub(crate) fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*b as char);
            }
            b' ' => out.push('+'),
            _ => {
                out.push_str(&format!("%{:02X}", b));
            }
        }
    }
    out
}

fn decode_html(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#039;", "'")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&nbsp;", " ")
        .trim()
        .to_string()
}

fn extract_attr(fragment: &str, attr: &str) -> Option<String> {
    let needle = format!("{attr}=\"");
    let start = fragment.find(&needle)? + needle.len();
    let rest = &fragment[start..];
    let end = rest.find('"')?;
    Some(decode_html(&rest[..end]))
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    decode_html(&out)
}

fn http_get_https_bytes(host: &str, path: &str) -> Result<Vec<u8>, String> {
    unsafe {
        let ua = to_wide("DarkSwordsTracker/1.0");
        let h_session = WinHttpOpen(
            ua.as_ptr(),
            WINHTTP_ACCESS_TYPE_DEFAULT_PROXY,
            null(),
            null(),
            0,
        );
        if h_session.is_null() {
            return Err("WinHttpOpen failed".into());
        }

        let host_w = to_wide(host);
        let h_connect = WinHttpConnect(h_session, host_w.as_ptr(), 443, 0);
        if h_connect.is_null() {
            WinHttpCloseHandle(h_session);
            return Err("WinHttpConnect failed".into());
        }

        let verb_w = to_wide("GET");
        let path_w = to_wide(path);
        let h_req = WinHttpOpenRequest(
            h_connect,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        );
        if h_req.is_null() {
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err("WinHttpOpenRequest failed".into());
        }

        let sent = WinHttpSendRequest(h_req, null(), 0, null_mut(), 0, 0, 0);
        if sent == 0 {
            WinHttpCloseHandle(h_req);
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err("Network request failed (check internet connection)".into());
        }

        if WinHttpReceiveResponse(h_req, null_mut()) == 0 {
            WinHttpCloseHandle(h_req);
            WinHttpCloseHandle(h_connect);
            WinHttpCloseHandle(h_session);
            return Err("Failed to receive HTTP response".into());
        }

        let mut body = Vec::new();
        loop {
            let mut avail: u32 = 0;
            if WinHttpQueryDataAvailable(h_req, &mut avail) == 0 || avail == 0 {
                break;
            }
            let mut chunk = vec![0u8; avail as usize];
            let mut downloaded: u32 = 0;
            if WinHttpReadData(
                h_req,
                chunk.as_mut_ptr() as *mut c_void,
                avail,
                &mut downloaded,
            ) == 0
                || downloaded == 0
            {
                break;
            }
            chunk.truncate(downloaded as usize);
            body.extend_from_slice(&chunk);
            if body.len() > 4 * 1024 * 1024 {
                break;
            }
        }

        WinHttpCloseHandle(h_req);
        WinHttpCloseHandle(h_connect);
        WinHttpCloseHandle(h_session);

        Ok(body)
    }
}

pub(crate) fn http_get_https(host: &str, path: &str) -> Result<String, String> {
    let body = http_get_https_bytes(host, path)?;
    Ok(String::from_utf8_lossy(&body).into_owned())
}

fn is_supported_image(bytes: &[u8]) -> bool {
    bytes.starts_with(b"GIF8")
        || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        || bytes.starts_with(&[0x89, b'P', b'N', b'G'])
        || (bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
}

/// Download an in-game item sprite from flow.darkswords.net.
/// Note: despite the `.gif` URL, the server serves JPEG, GIF, PNG, or WebP depending on the item.
pub fn fetch_item_gif(item_id: i32) -> Result<Vec<u8>, String> {
    if item_id <= 0 {
        return Err("invalid item_id".into());
    }
    let path = format!("/darkswords/items/{item_id}.gif");
    let bytes = http_get_https_bytes("flow.darkswords.net", &path)?;
    if !is_supported_image(&bytes) {
        return Err("not a supported image".into());
    }
    Ok(bytes)
}

/// Download an in-game 75×100 monster portrait from flow.darkswords.net.
pub fn fetch_avatar_image(avatar_id: i32) -> Result<Vec<u8>, String> {
    if avatar_id <= 0 {
        return Err("invalid avatar_id".into());
    }
    let path = format!("/darkswords/avatars/{avatar_id}.jpg");
    let bytes = http_get_https_bytes("flow.darkswords.net", &path)?;
    if !is_supported_image(&bytes) {
        return Err("not a supported image".into());
    }
    Ok(bytes)
}

pub fn search_goods(query: &str) -> Result<Vec<WebListing>, String> {
    let q = query.trim();
    if q.is_empty() {
        return Ok(Vec::new());
    }
    let path = format!("/library/shop-search?search={}", url_encode(q));
    let html = http_get_https("darkswords.net", &path)?;

    let Some(table_pos) = html.find("id=\"shop-search-table\"") else {
        return Ok(Vec::new());
    };
    let after_table = &html[table_pos..];
    let Some(tbody_start) = after_table.find("<tbody>") else {
        return Ok(Vec::new());
    };
    let after_tbody = &after_table[tbody_start + 7..];
    let tbody_end = after_tbody.find("</tbody>").unwrap_or(after_tbody.len());
    let tbody = &after_tbody[..tbody_end];

    let mut out = Vec::new();
    for row in tbody.split("<tr").skip(1) {
        let cells: Vec<&str> = row.split("<td").skip(1).collect();
        if cells.len() < 5 {
            continue;
        }

        let shop_cell = cells[0];
        let item_cell = cells[1];
        let sell_cell = cells[2];
        let buy_cell = cells[3];
        let qty_cell = cells[4];

        let shop_name = extract_attr(shop_cell, "data-sort-value").unwrap_or_default();
        let loc_code = extract_attr(shop_cell, "data-copy").unwrap_or_default();
        let town = if let Some(br_pos) = shop_cell.find("<br>") {
            let after_br = &shop_cell[br_pos + 4..];
            let before_btn = after_br
                .find("<button")
                .map(|i| &after_br[..i])
                .unwrap_or(after_br);
            strip_tags(before_btn)
                .trim_end_matches(['—', '-', ' '])
                .trim()
                .to_string()
        } else {
            String::new()
        };

        let item_code = extract_attr(item_cell, "data-copy").unwrap_or_default();
        let fallback_name = extract_attr(item_cell, "data-sort-value").unwrap_or_default();
        let (item_name, item_details) = if let Some(desc_pos) = item_cell.find("shop-search-item-desc") {
            let after_desc = &item_cell[desc_pos..];
            let bold_name = after_desc
                .find("<b>")
                .and_then(|s| {
                    let rest = &after_desc[s + 3..];
                    rest.find("</b>").map(|e| strip_tags(&rest[..e]))
                })
                .filter(|s| !s.is_empty());
            let full_desc = after_desc
                .find('>')
                .map(|gt| {
                    let inner = &after_desc[gt + 1..];
                    let end = inner.find("</div>").unwrap_or(inner.len());
                    strip_tags(&inner[..end])
                })
                .unwrap_or_default();
            (bold_name.unwrap_or_else(|| fallback_name.clone()), full_desc)
        } else {
            (fallback_name.clone(), String::new())
        };

        let sell_price = extract_attr(sell_cell, "data-sort-value")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0);
        let buy_price = extract_attr(buy_cell, "data-sort-value")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0);
        let qty = extract_attr(qty_cell, "data-sort-value")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0);

        if !item_name.is_empty() || !shop_name.is_empty() {
            out.push(WebListing {
                shop_name,
                town,
                loc_code,
                item_name,
                item_details,
                item_code,
                sell_price,
                buy_price,
                qty,
            });
        }
    }

    Ok(out)
}

/// Fetch all player shops and their (town, location_id) pairs from darkswords.net/library/shop-map.
pub fn fetch_shop_locations() -> Result<std::collections::HashMap<String, Vec<(String, i32)>>, String> {
    let html = http_get_https("darkswords.net", "/library/shop-map")?;
    let Some(table_pos) = html.find("shops-table") else {
        return Ok(std::collections::HashMap::new());
    };
    let after = &html[table_pos..];
    let table_end = after.find("</table>").unwrap_or(after.len());
    let table = &after[..table_end];

    let mut map: std::collections::HashMap<String, Vec<(String, i32)>> =
        std::collections::HashMap::new();

    for row in table.split("<tr").skip(2) {
        let cells: Vec<&str> = row.split("<td").skip(1).collect();
        if cells.len() < 2 {
            continue;
        }
        // Cell 0: first <a href=".../shop-map/1130">Shop Name</a>
        let shop_cell = cells[0];
        let shop_name = shop_cell
            .find("/shop-map/")
            .and_then(|p| {
                let r = &shop_cell[p..];
                let gt = r.find('>')?;
                let rest = &r[gt + 1..];
                let end = rest.find("</a>")?;
                Some(strip_tags(&rest[..end]))
            })
            .unwrap_or_default();
        if shop_name.is_empty() {
            continue;
        }

        // Cell 1: "New Arkijah Town (21952)<br>..."
        let loc_cell = cells[1];
        let mut locs = Vec::new();
        for part in loc_cell.split("<br>") {
            let txt = strip_tags(part);
            if let (Some(lp), Some(rp)) = (txt.rfind('('), txt.rfind(')')) {
                if rp > lp + 1 {
                    if let Ok(lid) = txt[lp + 1..rp].trim().parse::<i32>() {
                        if lid > 0 {
                            let town = txt[..lp].trim().to_string();
                            locs.push((town, lid));
                        }
                    }
                }
            }
        }
        if !locs.is_empty() {
            map.insert(shop_name.to_lowercase(), locs);
        }
    }

    Ok(map)
}
