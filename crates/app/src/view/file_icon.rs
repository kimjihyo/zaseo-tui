//! Two columns that tell kinds of files apart, in the colors of VS Code's
//! icons. Letters, because its icons need a font of their own.

use ratatui::style::Color;
use ratatui::text::Span;

use super::text::span;
use super::theme;

const BLUE: Color = theme::hex(0x0051_9ABA);
const YELLOW: Color = theme::hex(0x00CB_CB41);
const PINK: Color = theme::hex(0x00F5_5385);
const ORANGE: Color = theme::hex(0x00E3_7933);
const GREEN: Color = theme::hex(0x008D_C149);
const PURPLE: Color = theme::hex(0x00A0_74C4);
const GREY: Color = theme::hex(0x006D_8086);

pub(super) fn file_icon(name: &str) -> Span<'static> {
    let extension = name.rsplit_once('.').map_or("", |(_, extension)| extension);
    let (text, color) = match extension.to_ascii_lowercase().as_str() {
        "ts" | "tsx" | "mts" | "cts" => ("TS", BLUE),
        "js" | "jsx" | "mjs" | "cjs" => ("JS", YELLOW),
        "json" | "jsonc" | "json5" => ("{}", YELLOW),
        "md" | "mdx" => ("M↓", BLUE),
        "css" => (" #", BLUE),
        "scss" | "sass" | "less" => (" #", PINK),
        "html" | "xml" => ("<>", ORANGE),
        "graphql" | "gql" => ("GQ", PINK),
        "yml" | "yaml" => (" !", PURPLE),
        "toml" | "ini" | "conf" | "env" => (" =", GREY),
        "rs" => ("RS", GREY),
        "go" => ("GO", BLUE),
        "py" => ("PY", BLUE),
        "lua" => ("LU", BLUE),
        "kt" | "kts" => ("KT", ORANGE),
        "swift" => ("SW", ORANGE),
        "java" => ("JA", ORANGE),
        "sh" | "zsh" | "bash" => (" $", GREEN),
        "svg" | "png" | "jpg" | "jpeg" | "gif" | "webp" | "ico" => (" ▪", PURPLE),
        _ => (" ≡", theme::MUTED),
    };
    span(text, color)
}
