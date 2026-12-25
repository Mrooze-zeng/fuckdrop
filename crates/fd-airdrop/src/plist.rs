use fd_core::{FdError, FdResult};

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// 生成 AirDrop `/Discover` 响应的标准 XML plist。
pub fn encode_discover_response_plist(computer_name: &str, model_name: &str) -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n\
<dict>\n\
\t<key>ReceiverComputerName</key>\n\
\t<string>{}</string>\n\
\t<key>ReceiverModelName</key>\n\
\t<string>{}</string>\n\
</dict>\n\
</plist>\n",
        xml_escape(computer_name),
        xml_escape(model_name)
    )
}

/// 生成 AirDrop `/Ask` 响应的标准 XML plist。
pub fn encode_ask_response_plist(accepted: bool) -> String {
    let val = if accepted { "<true/>" } else { "<false/>" };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n\
<dict>\n\
\t<key>Accepted</key>\n\
\t{val}\n\
</dict>\n\
</plist>\n"
    )
}

/// 从 AirDrop XML plist 中提取指定 `<key>` 对应的 `<string>` 值。
pub fn extract_plist_string(xml: &str, key: &str) -> FdResult<Option<String>> {
    let marker = format!("<key>{key}</key>");
    let Some(pos) = xml.find(&marker) else {
        return Ok(None);
    };
    let rest = &xml[pos + marker.len()..];
    let Some(s_start) = rest.find("<string>") else {
        return Ok(None);
    };
    let after_open = &rest[s_start + "<string>".len()..];
    let Some(s_end) = after_open.find("</string>") else {
        return Err(FdError::Protocol(format!("plist 字段 {key} 缺少闭合标签")));
    };
    Ok(Some(
        after_open[..s_end]
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&amp;", "&"),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plist_encode_and_extract_roundtrip() {
        let xml = encode_discover_response_plist("Win & Drop <PC>", "MacBookPro");
        assert_eq!(
            extract_plist_string(&xml, "ReceiverComputerName").unwrap(),
            Some("Win & Drop <PC>".to_string())
        );
        assert_eq!(
            extract_plist_string(&xml, "ReceiverModelName").unwrap(),
            Some("MacBookPro".to_string())
        );
        let ask = encode_ask_response_plist(true);
        assert!(ask.contains("<true/>"));
    }
}
