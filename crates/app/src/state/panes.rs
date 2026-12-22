/// A part of the window that can hold the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Focus {
    Workspaces,
    History,
    Composer,
    Panel,
    Editor,
    Terminal,
}

/// A part of the window that opens and closes, left to right.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pane {
    Workspaces,
    Chat,
    Panel,
    Editor,
    /// Sits under the editor.
    Terminal,
}

impl Pane {
    pub const ALL: [Self; 5] = [
        Self::Workspaces,
        Self::Chat,
        Self::Panel,
        Self::Editor,
        Self::Terminal,
    ];

    /// Where the keyboard goes on entering the pane.
    fn entry(self) -> Focus {
        match self {
            Self::Workspaces => Focus::Workspaces,
            Self::Chat => Focus::Composer,
            Self::Panel => Focus::Panel,
            Self::Editor => Focus::Editor,
            Self::Terminal => Focus::Terminal,
        }
    }
}

impl Focus {
    pub fn pane(self) -> Pane {
        match self {
            Self::Workspaces => Pane::Workspaces,
            Self::History | Self::Composer => Pane::Chat,
            Self::Panel => Pane::Panel,
            Self::Editor => Pane::Editor,
            Self::Terminal => Pane::Terminal,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Left,
    Down,
    Up,
    Right,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Panes {
    open: Vec<Pane>,
    focus: Focus,
    before_maximize: Option<Vec<Pane>>,
    minimized: Vec<Pane>,
}

impl Default for Panes {
    fn default() -> Self {
        Self::new(vec![
            Pane::Workspaces,
            Pane::Chat,
            Pane::Panel,
            Pane::Editor,
        ])
    }
}

impl Panes {
    /// Something always shows, so opening nothing opens the chat.
    pub fn new(open: Vec<Pane>) -> Self {
        let open = if open.is_empty() {
            vec![Pane::Chat]
        } else {
            open
        };
        let focus = [Pane::Chat, Pane::Editor]
            .into_iter()
            .find(|pane| open.contains(pane))
            .or_else(|| open.first().copied())
            .map_or(Focus::Composer, Pane::entry);
        Self {
            open,
            focus,
            before_maximize: None,
            minimized: Vec::new(),
        }
    }

    pub fn focus(&self) -> Focus {
        self.focus
    }

    pub fn is_open(&self, pane: Pane) -> bool {
        self.open.contains(&pane)
    }

    pub fn open_panes(&self) -> impl Iterator<Item = Pane> {
        Pane::ALL.into_iter().filter(|pane| self.is_open(*pane))
    }

    /// Opens the pane if it has to.
    pub fn focus_on(&mut self, focus: Focus) {
        let pane = focus.pane();
        if !self.is_open(pane) {
            self.open.push(pane);
            self.minimized.retain(|minimized| *minimized != pane);
        }
        self.focus = focus;
    }

    pub fn toggle(&mut self, pane: Pane) {
        if self.is_open(pane) {
            self.close(pane);
        } else {
            self.focus_on(pane.entry());
        }
    }

    /// Closes the pane and moves the keyboard to the open one nearest to it.
    /// The last pane stays.
    fn close(&mut self, pane: Pane) -> bool {
        let Some(neighbor) = self.neighbor(pane) else {
            return false;
        };
        self.open.retain(|open| *open != pane);
        if self.focus.pane() == pane {
            self.focus = neighbor.entry();
        }
        true
    }

    pub fn minimize(&mut self) {
        let pane = self.focus.pane();
        if self.close(pane) {
            self.minimized.push(pane);
        }
    }

    /// Leaves the focused pane alone in the window. When it already is, brings
    /// back what showed before, along with the panes minimized since.
    pub fn maximize(&mut self) {
        let pane = self.focus.pane();
        if self.open == [pane] {
            let before = self.before_maximize.take();
            self.open = before.unwrap_or_else(|| Pane::ALL.to_vec());
            for minimized in std::mem::take(&mut self.minimized) {
                if !self.is_open(minimized) {
                    self.open.push(minimized);
                }
            }
        } else {
            self.before_maximize = Some(std::mem::replace(&mut self.open, vec![pane]));
        }
    }

    pub fn is_maximized(&self) -> bool {
        self.open.len() == 1 && self.before_maximize.is_some()
    }

    /// The open pane nearest to this one, looking right first.
    fn neighbor(&self, pane: Pane) -> Option<Pane> {
        let index = Pane::ALL.iter().position(|other| *other == pane)?;
        let right = Pane::ALL.iter().skip(index + 1);
        let left = Pane::ALL.iter().take(index).rev();
        right
            .chain(left)
            .copied()
            .find(|other| self.is_open(*other))
    }

    fn first_open(&self, candidates: &[Focus]) -> Option<Focus> {
        candidates
            .iter()
            .copied()
            .find(|focus| self.is_open(focus.pane()))
    }

    /// Moves the keyboard to the pane in this direction, skipping closed ones.
    pub fn focus_toward(&mut self, direction: Direction) {
        use Focus::{Composer, Editor, History, Panel, Terminal, Workspaces};
        let candidates: &[Focus] = match (self.focus, direction) {
            (Workspaces, Direction::Right) => &[History, Panel, Editor, Terminal],
            (History | Composer, Direction::Left) => &[Workspaces],
            (History | Composer, Direction::Right) => &[Panel, Editor, Terminal],
            (History, Direction::Down) => &[Composer],
            (Composer, Direction::Up) => &[History],
            (Panel, Direction::Left) => &[History, Workspaces],
            (Panel, Direction::Right) | (Terminal, Direction::Up) => &[Editor, Terminal],
            (Editor | Terminal, Direction::Left) => &[Panel, History, Workspaces],
            (Editor, Direction::Down) => &[Terminal],
            _ => &[],
        };
        let target = self.first_open(candidates);
        if let Some(focus) = target {
            self.focus = focus;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> Panes {
        Panes::new(Pane::ALL.to_vec())
    }

    fn walk(panes: &mut Panes, directions: &[Direction]) -> Vec<Focus> {
        directions
            .iter()
            .map(|direction| {
                panes.focus_toward(*direction);
                panes.focus()
            })
            .collect()
    }

    #[test]
    fn the_keyboard_walks_across_the_window() {
        use Direction::{Down, Left, Right, Up};
        let mut panes = all();
        panes.focus_on(Focus::Workspaces);
        assert_eq!(
            walk(&mut panes, &[Right, Down, Up, Right, Right, Down, Up, Left]),
            [
                Focus::History,
                Focus::Composer,
                Focus::History,
                Focus::Panel,
                Focus::Editor,
                Focus::Terminal,
                Focus::Editor,
                Focus::Panel,
            ]
        );
        assert_eq!(
            walk(&mut panes, &[Left, Left, Left]),
            [Focus::History, Focus::Workspaces, Focus::Workspaces]
        );
    }

    #[test]
    fn closed_panes_are_skipped() {
        let mut panes = Panes::new(vec![Pane::Workspaces, Pane::Editor]);
        panes.focus_on(Focus::Workspaces);
        assert_eq!(
            walk(&mut panes, &[Direction::Right, Direction::Left]),
            [Focus::Editor, Focus::Workspaces]
        );
    }

    #[test]
    fn maximizing_again_brings_the_others_back() {
        let mut panes = Panes::default();
        let before: Vec<Pane> = panes.open_panes().collect();
        panes.maximize();
        assert_eq!(panes.open_panes().collect::<Vec<_>>(), [Pane::Chat]);
        assert!(panes.is_maximized());
        panes.maximize();
        assert_eq!(panes.open_panes().collect::<Vec<_>>(), before);
    }

    #[test]
    fn minimized_panes_come_back_with_the_rest() {
        let mut panes = Panes::default();
        panes.minimize();
        assert_eq!(panes.focus(), Focus::Panel);
        panes.maximize();
        panes.maximize();
        assert!(panes.is_open(Pane::Chat));
    }

    #[test]
    fn the_last_pane_stays() {
        let mut panes = Panes::new(vec![Pane::Editor]);
        panes.minimize();
        panes.toggle(Pane::Editor);
        assert_eq!(panes.open_panes().collect::<Vec<_>>(), [Pane::Editor]);
    }

    #[test]
    fn toggling_a_closed_pane_opens_and_focuses_it() {
        let mut panes = Panes::default();
        panes.toggle(Pane::Terminal);
        assert_eq!(panes.focus(), Focus::Terminal);
        panes.toggle(Pane::Terminal);
        assert_eq!(panes.focus(), Focus::Editor);
    }
}
