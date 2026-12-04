use base64::{engine::general_purpose::STANDARD, Engine as _};
use sha2::{Digest, Sha256};

pub const SHELL_TOOLBAR_HEIGHT: u32 = 44;
pub const SHELL_TABBAR_HEIGHT: u32 = 38;
pub const SHELL_SIDEBAR_WIDTH: u32 = 240;

const SHELL_HTML: &str = include_str!("../assets/index.html");
const SHELL_CSS: &str = include_str!("../assets/styles.css");
const SHELL_JS: &str = include_str!("../assets/app.js");

fn normalize_lf(content: &str) -> String {
    content.replace("\r\n", "\n").replace('\r', "\n")
}

/// Calcula o token CSP `'sha256-...'` em Base64 para o conteúdo exato informado.
fn sha256_csp_token(content: &str) -> String {
    let digest = Sha256::digest(content.as_bytes());
    format!("'sha256-{}'", STANDARD.encode(digest))
}

/// Constrói o HTML completo da Shell UI do Vela Browser com CSS e JS inline
/// protegidos por Content-Security-Policy estrita via hashes SHA-256.
pub fn build_shell_html() -> String {
    let shell_html = normalize_lf(SHELL_HTML);
    let shell_css = normalize_lf(SHELL_CSS);
    let shell_js = normalize_lf(SHELL_JS);

    let style_hash = sha256_csp_token(&shell_css);
    let script_hash = sha256_csp_token(&shell_js);

    let mut out = String::with_capacity(
        shell_html.len() + shell_css.len() + shell_js.len() + style_hash.len() + script_hash.len(),
    );

    let mut rest = shell_html.as_str();
    while let Some(start) = rest.find("{{") {
        out.push_str(&rest[..start]);
        let after_open = &rest[start + 2..];
        if let Some(end) = after_open.find("}}") {
            let key = &after_open[..end];
            match key {
                "STYLE_HASH" => out.push_str(&style_hash),
                "SCRIPT_HASH" => out.push_str(&script_hash),
                "STYLES" => out.push_str(&shell_css),
                "SCRIPT" => out.push_str(&shell_js),
                other => {
                    out.push_str("{{");
                    out.push_str(other);
                    out.push_str("}}");
                }
            }
            rest = &after_open[end + 2..];
        } else {
            out.push_str("{{");
            rest = after_open;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has_inline_event_handler(markup: &str) -> bool {
        let lower = markup.to_ascii_lowercase();
        let bytes = lower.as_bytes();
        let mut i = 0;
        while i + 3 < bytes.len() {
            if (bytes[i] == b' ' || bytes[i] == b'\t' || bytes[i] == b'\n')
                && bytes[i + 1] == b'o'
                && bytes[i + 2] == b'n'
            {
                let mut j = i + 3;
                while j < bytes.len() && bytes[j].is_ascii_alphabetic() {
                    j += 1;
                }
                if j > i + 3 && j < bytes.len() && bytes[j] == b'=' {
                    return true;
                }
            }
            i += 1;
        }
        false
    }

    #[test]
    fn build_shell_html_contains_exact_sha256_hashes_and_strict_csp() {
        let html = build_shell_html();
        let norm_css = normalize_lf(SHELL_CSS);
        let norm_js = normalize_lf(SHELL_JS);

        let expected_style_hash = sha256_csp_token(&norm_css);
        let expected_script_hash = sha256_csp_token(&norm_js);

        assert!(
            html.contains(&format!("style-src {expected_style_hash};")),
            "CSP deve conter o hash SHA-256 exato de styles.css"
        );
        assert!(
            html.contains(&format!("script-src {expected_script_hash};")),
            "CSP deve conter o hash SHA-256 exato de app.js"
        );
        assert!(html.contains("default-src 'none';"));
        assert!(html.contains("img-src 'none';"));
        assert!(html.contains("connect-src 'none';"));
        assert!(html.contains("object-src 'none';"));
        assert!(html.contains("frame-src 'none';"));
        assert!(html.contains("base-uri 'none';"));
        assert!(html.contains("form-action 'none';"));

        assert!(html.contains(&format!("<style>{norm_css}</style>")));
        assert!(html.contains(&format!("<script>{norm_js}</script>")));
        assert!(!html.contains('\r'), "HTML gerado não deve conter CR (\\r)");
    }

    #[test]
    fn normalize_lf_produces_identical_csp_hashes_for_crlf_and_lf() {
        let lf = "body {\n  color: red;\n}\n";
        let crlf = "body {\r\n  color: red;\r\n}\r\n";
        assert_eq!(
            sha256_csp_token(&normalize_lf(lf)),
            sha256_csp_token(&normalize_lf(crlf))
        );
    }

    #[test]
    fn build_shell_html_forbids_unsafe_directives_and_xss_sinks() {
        let html = build_shell_html();
        let lower = html.to_ascii_lowercase();

        assert!(!lower.contains("unsafe-inline"));
        assert!(!lower.contains("unsafe-eval"));
        assert!(!html.contains("innerHTML"));
        assert!(!html.contains("outerHTML"));
        assert!(!html.contains("insertAdjacentHTML"));
        assert!(!html.contains("document.write"));
        assert!(!html.contains("eval("));
        assert!(!html.contains("new Function"));
        assert!(!has_inline_event_handler(SHELL_HTML));
        assert!(!SHELL_CSS.contains("</style>"));
        assert!(!SHELL_JS.contains("</script>"));
    }

    #[test]
    fn shell_css_keeps_backend_synced_dimensions() {
        assert!(SHELL_CSS.contains("--toolbar-h: 44px;"));
        assert!(SHELL_CSS.contains("--tabbar-h: 38px;"));
        assert!(SHELL_CSS.contains("--sidebar-w: 240px;"));
    }
}
