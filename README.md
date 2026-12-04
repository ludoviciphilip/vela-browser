# Vela Browser

Navegador web nativo, rápido e de baixo consumo de RAM/CPU escrito em **Rust** (`tao` + `wry` + SQLite), projetado para Linux (Wayland & X11), Windows e macOS.

## Destaques

- **Baixo consumo de RAM (Hibernação inteligente):** ciclo de vida `Active` → `Warm` → `Hibernated` com política dupla (timeout de inatividade + teto LRU), restaurando apenas a aba ativa na inicialização (*lazy session restore*) e preservando abas fixadas (*pinned*) e domínios na *whitelist*.
- **Interface moderna & personalizável:** alternância instantânea entre **abas verticais** (sidebar estilo Arc/Zen) e **horizontais**, 4 temas integrados (`Vela Dark`, `Vela Light`, `Midnight`, `Nord`) e cor de destaque por perfil.
- **Perfis isolados + Importação de outros navegadores:** diretórios/bancos SQLite e `WebContext` separados por perfil, com detecção automática de perfis do **Chrome, Chromium, Brave, Edge e Firefox** (importando favoritos e histórico com segurança via cópia temporária read-only).
- **Command Palette (`Ctrl+K`):** busca instantânea em abas abertas, favoritos e histórico (SQLite FTS5).
- **Atualizações automáticas:** verificação e instalação segura direto via **GitHub Releases** com validação de checksum SHA-256.

## Atalhos Principais

| Atalho | Ação |
| :--- | :--- |
| `Ctrl+T` | Nova aba |
| `Ctrl+W` | Fechar aba (protege abas fixadas) |
| `Ctrl+L` | Focar barra de endereço |
| `Ctrl+R` | Recarregar aba |
| `Ctrl+B` | Alternar layout Vertical ↔ Horizontal |
| `Ctrl+K` | Command Palette |
| `Ctrl+Shift+M` | Gerenciador de Perfis e Importação |
| `Ctrl+Shift+H` | Hibernar abas inativas |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Próxima aba / Aba anterior |
| `Escape` | Fechar overlay aberto |

## Build Local

### Dependências de sistema
- **Linux (Ubuntu/Debian):** `sudo apt-get install libgtk-3-dev libwebkit2gtk-4.1-dev`
- **Linux (Arch):** `gtk3` e `webkit2gtk-4.1`
- **macOS / Windows:** usa WebView nativa do sistema (`WKWebView` / `WebView2`).

### Executar & Testar

```bash
cargo test --workspace
cargo run --release
```

## Licença

Distribuído sob a licença **MIT**. Veja [LICENSE](LICENSE) para detalhes.
