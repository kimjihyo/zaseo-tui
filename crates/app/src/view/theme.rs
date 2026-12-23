//! VS Code Dark 2026, the theme Zaseo uses. `nvim/colors/zaseo.lua` has the
//! editor's half.

use ratatui::style::Color;
use zaseo_repo::{Change, GraphColor};

pub(super) const fn hex(value: u32) -> Color {
    let [_, red, green, blue] = value.to_be_bytes();
    Color::Rgb(red, green, blue)
}

pub(super) const BACKGROUND: Color = hex(0x0019_1A1B);
pub(super) const EDITOR_BACKGROUND: Color = hex(0x0012_1314);
/// What floats over the rest.
pub(super) const WIDGET: Color = hex(0x0020_2122);
pub(super) const PICKED: Color = hex(0x0029_7AA0);
pub(super) const PICKED_TEXT: Color = hex(0x00FF_FFFF);
pub(super) const PICKED_MUTED: Color = hex(0x00C9_DEE7);
pub(super) const RAISED: Color = hex(0x0024_2526);
/// Behind where messages are written, lighter than the messages above it.
pub(super) const COMPOSER: Color = hex(0x002E_3032);
/// Behind the heading of a group in a list. Unlike any selection, it is tinted.
pub(super) const GROUP: Color = hex(0x0022_323C);
pub(super) const BORDER: Color = hex(0x002A_2B2C);
pub(super) const BORDER_FOCUSED: Color = hex(0x0039_94BC);
pub(super) const TEXT: Color = hex(0x00BF_BFBF);
pub(super) const MUTED: Color = hex(0x008C_8C8C);
pub(super) const DISABLED: Color = hex(0x0055_5555);
pub(super) const ACCENT: Color = hex(0x0048_A0C7);
pub(super) const SELECTED: Color = hex(0x0038_393A);
pub(super) const SELECTED_UNFOCUSED: Color = hex(0x0024_2526);
pub(super) const LINE_NUMBER: Color = hex(0x0060_6364);
pub(super) const LINE_NUMBER_ACTIVE: Color = hex(0x00BB_BEBF);
pub(super) const ERROR: Color = hex(0x00F1_4C4C);
pub(super) const WARNING: Color = hex(0x00CC_A700);
pub(super) const INFO: Color = hex(0x0037_94FF);
pub(super) const SUCCESS: Color = hex(0x0073_C991);
pub(super) const MERGED: Color = hex(0x00B1_80D7);
pub(super) const MODIFIED: Color = hex(0x00E5_BA7D);
pub(super) const DELETED: Color = hex(0x00F4_8771);
pub(super) const DIFF_ADDED: Color = hex(0x001A_3A23);
pub(super) const DIFF_REMOVED: Color = hex(0x0047_2322);
pub(super) const SEARCH_MATCH: Color = hex(0x001C_4A5B);
pub(super) const CODE: Color = hex(0x00A5_D6FF);
pub(super) const HEADING: Color = hex(0x0079_C0FF);

/// `selection` in `nvim/colors/zaseo.lua`.
pub(super) const TEXT_SELECTION: Color = hex(0x0026_455A);
pub(super) const SHIMMER: Color = hex(0x00FF_FFFF);

const GRAPH: [Color; 5] = [
    hex(0x00FF_B000),
    hex(0x00DC_267F),
    hex(0x0099_4F00),
    hex(0x0040_B0A6),
    hex(0x00B6_6DFF),
];

const ANSI: [Color; 16] = [
    hex(0x0000_0000),
    hex(0x00CD_3131),
    hex(0x000D_BC79),
    hex(0x00E5_E510),
    hex(0x0024_72C8),
    hex(0x00BC_3FBC),
    hex(0x0011_A8CD),
    hex(0x00E5_E5E5),
    hex(0x0066_6666),
    hex(0x00F1_4C4C),
    hex(0x0023_D18B),
    hex(0x00F5_F543),
    hex(0x003B_8EEA),
    hex(0x00D6_70D6),
    hex(0x0029_B8DB),
    hex(0x00E5_E5E5),
];

/// A color this many percent of the way from one to another.
pub(super) fn blend(from: Color, to: Color, percent: usize) -> Color {
    let (Color::Rgb(red, green, blue), Color::Rgb(to_red, to_green, to_blue)) = (from, to) else {
        return from;
    };
    let percent = percent.min(100);
    let mix = |from: u8, to: u8| {
        let mixed = (usize::from(from) * (100 - percent) + usize::from(to) * percent) / 100;
        u8::try_from(mixed).unwrap_or(to)
    };
    Color::Rgb(mix(red, to_red), mix(green, to_green), mix(blue, to_blue))
}

pub(super) fn change(change: Change) -> Color {
    match change {
        Change::Added | Change::Untracked => SUCCESS,
        Change::Modified | Change::Renamed => MODIFIED,
        Change::Deleted | Change::Conflicted => DELETED,
    }
}

pub(super) fn graph(color: GraphColor) -> Color {
    match color {
        GraphColor::Local => INFO,
        GraphColor::Remote => hex(0x00B1_80D7),
        GraphColor::Palette(index) => GRAPH.get(index % GRAPH.len()).copied().unwrap_or(INFO),
    }
}

pub(super) fn ansi(index: u8) -> Color {
    ANSI.get(usize::from(index))
        .copied()
        .unwrap_or(Color::Indexed(index))
}
