use std::collections::HashSet;

use zaseo_paseo::{Page, Workspace};

use super::list::ListCursor;

#[derive(Debug, Clone, PartialEq)]
pub enum WorkspaceRow<'a> {
    Project {
        id: &'a str,
        name: &'a str,
        is_folded: bool,
    },
    Workspace(&'a Workspace),
}

#[derive(Debug, Clone, Default)]
pub struct Workspaces {
    entries: Vec<Workspace>,
    /// Pages of a listing that is still arriving.
    incoming: Vec<Workspace>,
    folded: HashSet<String>,
    active: Option<String>,
    pub cursor: ListCursor,
}

impl Workspaces {
    pub fn active(&self) -> Option<&Workspace> {
        let id = self.active.as_deref()?;
        self.entries.iter().find(|workspace| workspace.id == id)
    }

    pub fn is_active_gone(&self) -> bool {
        self.active.is_some() && self.active().is_none()
    }

    /// The workspace to go to when one goes away: the next in its project, or
    /// else the nearest in the list.
    pub fn neighbor(&self, id: &str) -> Option<&Workspace> {
        let gone = self.find(id)?;
        let listed: Vec<&Workspace> = self
            .projects()
            .iter()
            .flat_map(|project| self.in_project(&project.project_id))
            .collect();
        let index = listed.iter().position(|workspace| workspace.id == id)?;
        let (before, after) = listed.split_at_checked(index)?;
        let nearest: Vec<&&Workspace> = after.iter().skip(1).chain(before.iter().rev()).collect();
        let sibling = nearest
            .iter()
            .find(|workspace| workspace.project_id == gone.project_id);
        sibling.or(nearest.first()).map(|workspace| **workspace)
    }

    fn in_project(&self, id: &str) -> impl Iterator<Item = &Workspace> {
        self.entries
            .iter()
            .filter(move |workspace| workspace.project_id == id)
    }

    pub fn find(&self, id: &str) -> Option<&Workspace> {
        self.entries.iter().find(|workspace| workspace.id == id)
    }

    pub fn first(&self) -> Option<&Workspace> {
        self.entries.first()
    }

    pub fn for_directory(&self, directory: &str) -> Option<&Workspace> {
        self.entries
            .iter()
            .find(|workspace| workspace.workspace_directory == directory)
    }

    pub fn all(&self) -> impl Iterator<Item = &Workspace> {
        self.entries.iter()
    }

    /// One workspace of each project, in the order the daemon lists them.
    pub fn projects(&self) -> Vec<&Workspace> {
        let mut projects: Vec<&Workspace> = Vec::new();
        for workspace in &self.entries {
            if !projects
                .iter()
                .any(|known| known.project_id == workspace.project_id)
            {
                projects.push(workspace);
            }
        }
        projects
    }

    /// One workspace of the project, which says all about the project too.
    pub fn project(&self, id: &str) -> Option<&Workspace> {
        self.entries
            .iter()
            .find(|workspace| workspace.project_id == id)
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn activate(&mut self, id: &str) {
        self.active = Some(id.to_string());
        let project = self.find(id).map(|workspace| workspace.project_id.clone());
        if let Some(project) = project {
            self.folded.remove(&project);
        }
        self.select_active();
    }

    fn select_active(&mut self) {
        let active = self.active.clone();
        self.select_where(|row| {
            matches!(row, WorkspaceRow::Workspace(workspace) if Some(&workspace.id) == active.as_ref())
        });
    }

    fn select_where(&mut self, is_wanted: impl Fn(&WorkspaceRow) -> bool) {
        let index = self.rows().iter().position(is_wanted);
        if let Some(index) = index {
            self.cursor.select(index);
        }
    }

    /// Takes a page and says whether the listing is complete.
    pub fn apply_page(&mut self, page: Page<Workspace>) -> bool {
        if page.is_first {
            self.incoming.clear();
        }
        self.incoming.extend(page.entries);
        if page.next_cursor.is_some() {
            return false;
        }
        let entries = std::mem::take(&mut self.incoming);
        self.keep_selection(|workspaces| workspaces.entries = entries);
        true
    }

    pub fn upsert(&mut self, workspace: Workspace) {
        self.keep_selection(|workspaces| {
            let existing = workspaces
                .entries
                .iter_mut()
                .find(|existing| existing.id == workspace.id);
            match existing {
                Some(existing) => *existing = workspace,
                None => workspaces.entries.push(workspace),
            }
        });
    }

    pub fn remove(&mut self, id: &str) {
        self.keep_selection(|workspaces| workspaces.entries.retain(|entry| entry.id != id));
    }

    /// Rows come and go around the selection without moving it off its
    /// workspace.
    fn keep_selection(&mut self, change: impl FnOnce(&mut Self)) {
        let selected = match self.selected() {
            Some(WorkspaceRow::Workspace(workspace)) => Some(workspace.id.clone()),
            _ => None,
        };
        change(self);
        if let Some(selected) = selected {
            self.select_where(
                |row| matches!(row, WorkspaceRow::Workspace(workspace) if workspace.id == selected),
            );
        }
    }

    pub fn toggle_project(&mut self, id: &str) {
        if !self.folded.remove(id) {
            self.folded.insert(id.to_string());
        }
    }

    pub fn selected(&self) -> Option<WorkspaceRow<'_>> {
        self.rows().into_iter().nth(self.cursor.selected())
    }

    /// Projects in the order the daemon lists them, each with its workspaces.
    pub fn rows(&self) -> Vec<WorkspaceRow<'_>> {
        let projects = self.projects();
        let mut rows = Vec::with_capacity(projects.len() + self.entries.len());
        for project in projects {
            let id = project.project_id.as_str();
            let is_folded = self.folded.contains(id);
            rows.push(WorkspaceRow::Project {
                id,
                name: project.project_label(),
                is_folded,
            });
            if !is_folded {
                rows.extend(self.in_project(id).map(WorkspaceRow::Workspace));
            }
        }
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn workspace(id: &str, project: &str) -> Workspace {
        serde_json::from_value(json!({
            "id": id, "projectId": project, "projectDisplayName": project,
            "workspaceDirectory": format!("/{id}"), "name": id,
        }))
        .unwrap()
    }

    fn page(entries: Vec<Workspace>, is_first: bool, next: Option<&str>) -> Page<Workspace> {
        Page {
            entries,
            is_first,
            next_cursor: next.map(Into::into),
        }
    }

    fn shown(workspaces: &Workspaces) -> Vec<String> {
        workspaces
            .rows()
            .iter()
            .map(|row| match row {
                WorkspaceRow::Project { name, .. } => format!("[{name}]"),
                WorkspaceRow::Workspace(workspace) => workspace.id.clone(),
            })
            .collect()
    }

    #[test]
    fn a_listing_replaces_the_rows_once_it_is_complete() {
        let mut workspaces = Workspaces::default();
        assert!(!workspaces.apply_page(page(vec![workspace("a", "p")], true, Some("next"))));
        assert!(workspaces.is_empty());
        let rest = vec![workspace("b", "q"), workspace("c", "p")];
        assert!(workspaces.apply_page(page(rest, false, None)));
        assert_eq!(shown(&workspaces), ["[p]", "a", "c", "[q]", "b"]);
    }

    #[test]
    fn the_selection_follows_its_workspace() {
        let mut workspaces = Workspaces::default();
        workspaces.apply_page(page(
            vec![workspace("a", "p"), workspace("b", "q")],
            true,
            None,
        ));
        workspaces.activate("b");
        assert_eq!(workspaces.cursor.selected(), 3);
        workspaces.upsert(workspace("c", "p"));
        assert_eq!(workspaces.cursor.selected(), 4);
        workspaces.remove("c");
        assert_eq!(workspaces.cursor.selected(), 3);
    }

    #[test]
    fn the_neighbor_is_in_the_same_project_if_it_can_be() {
        let mut workspaces = Workspaces::default();
        let entries = [("a", "p"), ("b", "q"), ("c", "p"), ("d", "q"), ("e", "r")];
        let entries = entries.map(|(id, project)| workspace(id, project));
        workspaces.apply_page(page(entries.to_vec(), true, None));
        let neighbor = |id: &str| workspaces.neighbor(id).map(|found| found.id.as_str());
        assert_eq!(neighbor("a"), Some("c"));
        assert_eq!(neighbor("c"), Some("a"));
        assert_eq!(neighbor("e"), Some("d"));
        assert_eq!(neighbor("unknown"), None);
    }

    #[test]
    fn a_folded_project_hides_its_workspaces_until_one_is_opened() {
        let mut workspaces = Workspaces::default();
        workspaces.apply_page(page(vec![workspace("a", "p")], true, None));
        workspaces.toggle_project("p");
        assert_eq!(shown(&workspaces), ["[p]"]);
        workspaces.activate("a");
        assert_eq!(shown(&workspaces), ["[p]", "a"]);
    }
}
