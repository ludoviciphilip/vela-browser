use std::collections::HashMap;
use std::path::Path;

use tao::event_loop::EventLoopProxy;
use tao::window::Window;
use url::Url;
use vela_core::ipc::{ProfileId, TabId};
use vela_core::layout::ViewportRect;
use vela_core::url_policy::is_allowed_navigation_url;
use vela_storage::ensure_secure_dir;
use wry::dpi::{LogicalPosition, LogicalSize};
use wry::{NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder};

#[cfg(target_os = "linux")]
use gtk::prelude::*;
#[cfg(target_os = "linux")]
use tao::platform::unix::WindowExtUnix;
#[cfg(target_os = "linux")]
use wry::WebViewBuilderExtUnix;

#[derive(Debug, Clone)]
pub enum AppEvent {
    IpcRaw(String),
    PageLoad {
        profile_id: ProfileId,
        tab_id: TabId,
        is_finished: bool,
        url: String,
    },
    TitleChanged {
        profile_id: ProfileId,
        tab_id: TabId,
        title: String,
    },
    OpenUrlInNewTab {
        profile_id: ProfileId,
        url: String,
    },
    HibernationTick,
    BackgroundUpdateReady,
}

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error("erro de WebView (wry): {0}")]
    Wry(#[from] wry::Error),
    #[error("erro de armazenamento de perfil: {0}")]
    Storage(#[from] vela_storage::StorageError),
    #[error("URL bloqueada pela política de navegação: {0}")]
    UrlPolicy(#[from] vela_core::url_policy::UrlPolicyError),
    #[error("container GTK indisponível na janela Linux")]
    MissingGtkContainer,
    #[error("WebView da aba ({0}, {1}) não encontrada")]
    TabWebViewNotFound(String, u64),
}

pub trait WebEngine {
    fn create_tab_webview(
        &mut self,
        profile_id: &ProfileId,
        webview_data_dir: &Path,
        tab_id: TabId,
        initial_url: &str,
        bounds: ViewportRect,
        visible: bool,
    ) -> Result<(), EngineError>;

    fn destroy_tab_webview(&mut self, profile_id: &ProfileId, tab_id: TabId);

    fn destroy_profile_webviews(&mut self, profile_id: &ProfileId);

    fn has_tab_webview(&self, profile_id: &ProfileId, tab_id: TabId) -> bool;

    fn set_tab_bounds(
        &self,
        profile_id: &ProfileId,
        tab_id: TabId,
        bounds: ViewportRect,
    ) -> Result<(), EngineError>;

    fn set_tab_visible(
        &self,
        profile_id: &ProfileId,
        tab_id: TabId,
        visible: bool,
    ) -> Result<(), EngineError>;

    fn set_shell_bounds(&self, width: f64, height: f64) -> Result<(), EngineError>;

    fn load_url(
        &self,
        profile_id: &ProfileId,
        tab_id: TabId,
        url: &str,
    ) -> Result<(), EngineError>;

    fn load_html(
        &self,
        profile_id: &ProfileId,
        tab_id: TabId,
        html: &str,
    ) -> Result<(), EngineError>;

    fn go_back(&self, profile_id: &ProfileId, tab_id: TabId) -> Result<(), EngineError>;

    fn go_forward(&self, profile_id: &ProfileId, tab_id: TabId) -> Result<(), EngineError>;

    fn reload(&self, profile_id: &ProfileId, tab_id: TabId) -> Result<(), EngineError>;

    fn evaluate_shell_script(&self, script: &str) -> Result<(), EngineError>;

    fn focus_tab(&self, profile_id: &ProfileId, tab_id: TabId) -> Result<(), EngineError>;

    fn focus_shell(&self) -> Result<(), EngineError>;
}

pub struct WryEngine {
    window: Window,
    #[cfg(target_os = "linux")]
    gtk_fixed: gtk::Fixed,
    shell_webview: WebView,
    contexts: HashMap<ProfileId, WebContext>,
    tab_webviews: HashMap<(ProfileId, TabId), WebView>,
    proxy: EventLoopProxy<AppEvent>,
}

impl WryEngine {
    pub fn new(
        window: Window,
        shell_html: &str,
        proxy: EventLoopProxy<AppEvent>,
    ) -> Result<Self, EngineError> {
        let size = window.inner_size().to_logical::<f64>(window.scale_factor());
        let shell_rect = to_wry_rect(ViewportRect {
            x: 0.0,
            y: 0.0,
            width: size.width.max(1.0),
            height: size.height.max(1.0),
        });

        let ipc_proxy = proxy.clone();
        let shell_builder = WebViewBuilder::new()
            .with_html(shell_html)
            .with_bounds(shell_rect)
            .with_navigation_handler(|url| {
                // The Shell UI only uses `with_html(...)` and `about:blank`.
                Url::parse(&url).ok().as_ref().map(|u| u.as_str()) == Some("about:blank")
            })
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_ipc_handler(move |req| {
                let _ = ipc_proxy.send_event(AppEvent::IpcRaw(req.body().clone()));
            });

        #[cfg(target_os = "linux")]
        let (gtk_fixed, shell_webview) = {
            let vbox = window
                .default_vbox()
                .ok_or(EngineError::MissingGtkContainer)?;
            let fixed = gtk::Fixed::new();
            vbox.pack_start(&fixed, true, true, 0);
            fixed.show_all();
            let webview = shell_builder.build_gtk(&fixed)?;
            (fixed, webview)
        };

        #[cfg(not(target_os = "linux"))]
        let shell_webview = shell_builder.build_as_child(&window)?;

        Ok(Self {
            window,
            #[cfg(target_os = "linux")]
            gtk_fixed,
            shell_webview,
            contexts: HashMap::new(),
            tab_webviews: HashMap::new(),
            proxy,
        })
    }

    pub fn window(&self) -> &Window {
        &self.window
    }

    fn get_tab_webview(
        &self,
        profile_id: &ProfileId,
        tab_id: TabId,
    ) -> Result<&WebView, EngineError> {
        self.tab_webviews
            .get(&(profile_id.clone(), tab_id))
            .ok_or_else(|| EngineError::TabWebViewNotFound(profile_id.0.clone(), tab_id.0))
    }
}

impl WebEngine for WryEngine {
    fn create_tab_webview(
        &mut self,
        profile_id: &ProfileId,
        webview_data_dir: &Path,
        tab_id: TabId,
        initial_url: &str,
        bounds: ViewportRect,
        visible: bool,
    ) -> Result<(), EngineError> {
        let validated = is_allowed_navigation_url(initial_url)?;
        ensure_secure_dir(webview_data_dir)?;

        if !self.contexts.contains_key(profile_id) {
            let ctx = WebContext::new(Some(webview_data_dir.to_path_buf()));
            self.contexts.insert(profile_id.clone(), ctx);
        }
        let ctx = self
            .contexts
            .get_mut(profile_id)
            .expect("WebContext inserted immediately above");

        let nav_pid = profile_id.clone();
        let load_proxy = self.proxy.clone();
        let load_pid = profile_id.clone();
        let title_proxy = self.proxy.clone();
        let title_pid = profile_id.clone();
        let newwin_proxy = self.proxy.clone();
        let newwin_pid = profile_id.clone();

        let mut builder = WebViewBuilder::new_with_web_context(ctx)
            .with_bounds(to_wry_rect(bounds))
            .with_visible(visible)
            .with_navigation_handler(move |url| {
                let allowed = is_allowed_web_content_url(&url);
                if !allowed {
                    tracing::warn!(profile = %nav_pid.0, url = %url, "blocked disallowed WebView navigation");
                }
                allowed
            })
            .with_new_window_req_handler(move |url, _features| {
                if is_allowed_web_content_url(&url) {
                    if let Ok(validated_url) = is_allowed_navigation_url(&url) {
                        let _ = newwin_proxy.send_event(AppEvent::OpenUrlInNewTab {
                            profile_id: newwin_pid.clone(),
                            url: validated_url.to_string(),
                        });
                    }
                }
                NewWindowResponse::Deny
            })
            .with_document_title_changed_handler(move |title| {
                let _ = title_proxy.send_event(AppEvent::TitleChanged {
                    profile_id: title_pid.clone(),
                    tab_id,
                    title,
                });
            })
            .with_on_page_load_handler(move |event, url| {
                let is_finished = matches!(event, PageLoadEvent::Finished);
                let _ = load_proxy.send_event(AppEvent::PageLoad {
                    profile_id: load_pid.clone(),
                    tab_id,
                    is_finished,
                    url,
                });
            });

        if validated.scheme() == "vela" {
            let html = render_internal_vela_page(validated.host_str().unwrap_or("home"));
            builder = builder.with_html(html);
        } else {
            builder = builder.with_url(validated.as_str());
        }

        #[cfg(target_os = "linux")]
        let webview = builder.build_gtk(&self.gtk_fixed)?;

        #[cfg(not(target_os = "linux"))]
        let webview = builder.build_as_child(&self.window)?;

        self.tab_webviews
            .insert((profile_id.clone(), tab_id), webview);
        Ok(())
    }

    fn destroy_tab_webview(&mut self, profile_id: &ProfileId, tab_id: TabId) {
        self.tab_webviews.remove(&(profile_id.clone(), tab_id));
    }

    fn destroy_profile_webviews(&mut self, profile_id: &ProfileId) {
        self.tab_webviews
            .retain(|(pid, _), _| pid != profile_id);
        self.contexts.remove(profile_id);
    }

    fn has_tab_webview(&self, profile_id: &ProfileId, tab_id: TabId) -> bool {
        self.tab_webviews.contains_key(&(profile_id.clone(), tab_id))
    }

    fn set_tab_bounds(
        &self,
        profile_id: &ProfileId,
        tab_id: TabId,
        bounds: ViewportRect,
    ) -> Result<(), EngineError> {
        let wv = self.get_tab_webview(profile_id, tab_id)?;
        wv.set_bounds(to_wry_rect(bounds))?;
        Ok(())
    }

    fn set_tab_visible(
        &self,
        profile_id: &ProfileId,
        tab_id: TabId,
        visible: bool,
    ) -> Result<(), EngineError> {
        let wv = self.get_tab_webview(profile_id, tab_id)?;
        wv.set_visible(visible)?;
        Ok(())
    }

    fn set_shell_bounds(&self, width: f64, height: f64) -> Result<(), EngineError> {
        self.shell_webview.set_bounds(to_wry_rect(ViewportRect {
            x: 0.0,
            y: 0.0,
            width: width.max(1.0),
            height: height.max(1.0),
        }))?;
        Ok(())
    }

    fn load_url(
        &self,
        profile_id: &ProfileId,
        tab_id: TabId,
        url: &str,
    ) -> Result<(), EngineError> {
        let validated = is_allowed_navigation_url(url)?;
        let wv = self.get_tab_webview(profile_id, tab_id)?;
        if validated.scheme() == "vela" {
            let html = render_internal_vela_page(validated.host_str().unwrap_or("home"));
            wv.load_html(&html)?;
        } else {
            wv.load_url(validated.as_str())?;
        }
        Ok(())
    }

    fn load_html(
        &self,
        profile_id: &ProfileId,
        tab_id: TabId,
        html: &str,
    ) -> Result<(), EngineError> {
        let wv = self.get_tab_webview(profile_id, tab_id)?;
        wv.load_html(html)?;
        Ok(())
    }

    fn go_back(&self, profile_id: &ProfileId, tab_id: TabId) -> Result<(), EngineError> {
        let wv = self.get_tab_webview(profile_id, tab_id)?;
        wv.evaluate_script("window.history.back();")?;
        Ok(())
    }

    fn go_forward(&self, profile_id: &ProfileId, tab_id: TabId) -> Result<(), EngineError> {
        let wv = self.get_tab_webview(profile_id, tab_id)?;
        wv.evaluate_script("window.history.forward();")?;
        Ok(())
    }

    fn reload(&self, profile_id: &ProfileId, tab_id: TabId) -> Result<(), EngineError> {
        let wv = self.get_tab_webview(profile_id, tab_id)?;
        wv.evaluate_script("window.location.reload();")?;
        Ok(())
    }

    fn evaluate_shell_script(&self, script: &str) -> Result<(), EngineError> {
        self.shell_webview.evaluate_script(script)?;
        Ok(())
    }

    fn focus_tab(&self, profile_id: &ProfileId, tab_id: TabId) -> Result<(), EngineError> {
        let wv = self.get_tab_webview(profile_id, tab_id)?;
        wv.focus()?;
        Ok(())
    }

    fn focus_shell(&self) -> Result<(), EngineError> {
        self.shell_webview.focus()?;
        Ok(())
    }
}

fn to_wry_rect(rect: ViewportRect) -> Rect {
    Rect {
        position: LogicalPosition::new(rect.x, rect.y).into(),
        size: LogicalSize::new(rect.width.max(0.0), rect.height.max(0.0)).into(),
    }
}

/// Generates safe static HTML for `vela://home`, `vela://newtab`, and `vela://settings`.
pub fn render_internal_vela_page(host: &str) -> String {
    let (title, heading, subtitle) = match host {
        "newtab" => (
            "Nova Aba — Vela",
            "Nova Aba",
            "Digite um endereço ou pesquisa na barra superior (Ctrl+L).",
        ),
        "settings" => (
            "Configurações — Vela",
            "Configurações do Vela",
            "Use o painel de configurações na barra superior para gerenciar tema, layout, hibernação e importação.",
        ),
        _ => (
            "Vela Browser",
            "Bem-vindo ao Vela",
            "Navegador leve com abas verticais/horizontais, perfis isolados e hibernação automática.",
        ),
    };

    format!(
        r#"<!DOCTYPE html>
<html lang="pt-BR">
<head>
<meta charset="utf-8" />
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline';" />
<title>{title}</title>
<style>
  :root {{ color-scheme: dark; }}
  body {{
    margin: 0;
    min-height: 100vh;
    display: flex;
    align-items: center;
    justify-content: center;
    background: radial-gradient(circle at top, #182235, #0b0f17 65%);
    color: #e5e7eb;
    font-family: system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
  }}
  main {{
    max-width: 520px;
    padding: 32px;
    border-radius: 16px;
    background: rgba(255, 255, 255, 0.04);
    border: 1px solid rgba(255, 255, 255, 0.08);
    text-align: center;
  }}
  h1 {{ margin: 0 0 10px; font-size: 24px; font-weight: 650; }}
  p {{ margin: 0; color: #9ca3af; font-size: 14px; line-height: 1.5; }}
</style>
</head>
<body>
  <main>
    <h1>{heading}</h1>
    <p>{subtitle}</p>
  </main>
</body>
</html>"#
    )
}

fn is_allowed_web_content_url(raw: &str) -> bool {
    let Ok(parsed) = is_allowed_navigation_url(raw) else {
        return false;
    };
    matches!(parsed.scheme(), "http" | "https") || parsed.as_str() == "about:blank"
}
