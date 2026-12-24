//! Native project picker. Checkmarks are provisional until the user confirms.
use super::{Popup, State};
use crate::projects::{Project, Selection, process_line, usage};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

type Key = (u32, u64);
type Checked = BTreeSet<Key>;

enum Edit {
    Apply,
    Project(PathBuf, Vec<Key>, bool),
    Clear,
    Only(Vec<Key>),
    Toggle(Vec<Key>),
}

#[derive(Default)]
struct Picker {
    selected: Checked,
    roots: BTreeSet<PathBuf>,
    edits: Vec<Edit>,
}

fn flags(enabled: bool, on: bool) -> MENU_ITEM_FLAGS {
    let checked = if on { MF_CHECKED } else { MF_STRING };
    if enabled {
        checked
    } else {
        checked | MF_GRAYED
    }
}

impl Picker {
    fn add(
        &mut self,
        menu: &Popup,
        label: &str,
        flags: MENU_ITEM_FLAGS,
        edit: Edit,
    ) -> Result<(), String> {
        self.edits.push(edit);
        menu.add(self.edits.len(), label, flags)
    }

    fn group(
        &mut self,
        root: &Popup,
        project: &Project,
        duplicate: bool,
        locked: bool,
    ) -> Result<(), String> {
        let menu = Popup::new()?;
        let ids: Vec<_> = project.eligible().collect();
        let all = !ids.is_empty() && ids.iter().all(|id| self.selected.contains(id));
        let marked = project
            .members
            .iter()
            .filter(|m| self.selected.contains(&(m.pid, m.creation)))
            .count();
        let mut name = project.name.clone();
        if let Some(path) = &project.root {
            if duplicate && let Some(parent) = path.parent().and_then(Path::file_name) {
                name = format!("{} / {name}", parent.to_string_lossy());
            }
            menu.add(0, &path.to_string_lossy(), MF_GRAYED)?;
            if !locked && !ids.is_empty() {
                self.add(
                    &menu,
                    &format!("Выбрать только этот проект · {}", ids.len()),
                    MF_STRING,
                    Edit::Project(path.clone(), ids.clone(), true),
                )?;
                self.add(
                    &menu,
                    if all {
                        "Снять отметки со всего проекта"
                    } else {
                        "Отметить весь проект"
                    },
                    flags(true, all),
                    Edit::Project(path.clone(), ids, false),
                )?;
            }
        } else {
            menu.add(
                0,
                "Не удалось определить папку проекта. Доступен выбор по PID.",
                MF_GRAYED,
            )?;
        }
        menu.blank()?;
        for item in &project.members {
            let key = (item.pid, item.creation);
            self.add(
                &menu,
                &process_line(item),
                flags(item.eligible && !locked, self.selected.contains(&key)),
                Edit::Toggle(vec![key]),
            )?;
        }
        let count = project.members.len();
        let n = if marked > 0 {
            format!("{marked}/{count}")
        } else {
            count.to_string()
        };
        let stats = usage(
            project.cpu_percent,
            project.working_set,
            project.private_bytes,
        );
        let label = format!("{name}  ·  {n}\t{stats}");
        root.submenu(menu, &label, flags(true, marked > 0))
    }

    fn build(&mut self, projects: &[Project], locked: bool) -> Result<Popup, String> {
        self.edits.clear();
        let root = Popup::new()?;
        let caption = if projects.is_empty() {
            "Подходящих процессов нет"
        } else if locked {
            "Игра · чтобы изменить выбор, вернись в режим «Работа»"
        } else {
            "Отметь проекты или отдельные процессы"
        };
        root.add(0, caption, MF_GRAYED)?;
        if !projects.is_empty() {
            root.blank()?;
            for project in projects {
                let duplicate = projects
                    .iter()
                    .filter(|p| p.name.eq_ignore_ascii_case(&project.name))
                    .take(2)
                    .count()
                    > 1;
                self.group(&root, project, duplicate, locked)?;
            }
            root.blank()?;
            if !locked {
                let n = self.selected.len();
                self.add(
                    &root,
                    &format!("Применить выбор · {n}"),
                    flags(n > 0, false),
                    Edit::Apply,
                )?;
                self.add(&root, "Снять все отметки", flags(n > 0, false), Edit::Clear)?;
            }
        }
        root.add(
            0,
            if locked {
                "Закрыть"
            } else {
                "Отмена"
            },
            MF_STRING,
        )?;
        Ok(root)
    }

    // Only the two explicit confirmation actions commit a selection.
    fn edit(&mut self, change: Edit) -> bool {
        match change {
            Edit::Project(path, ids, only) => {
                if only {
                    self.roots.clear();
                    self.roots.insert(path);
                    return self.edit(Edit::Only(ids));
                }
                if ids.iter().all(|id| self.selected.contains(id)) {
                    self.roots.remove(&path);
                } else {
                    self.roots.insert(path);
                }
                return self.edit(Edit::Toggle(ids));
            }
            Edit::Apply => return true,
            Edit::Only(ids) => {
                self.selected = ids.into_iter().collect();
                return true;
            }
            Edit::Clear => {
                self.selected.clear();
                self.roots.clear();
            }
            Edit::Toggle(ids) => {
                if ids.iter().all(|id| self.selected.contains(id)) {
                    for id in ids {
                        self.selected.remove(&id);
                    }
                } else {
                    self.selected.extend(ids);
                }
            }
        }
        false
    }
}

pub fn choose(
    hwnd: HWND,
    projects: &[Project],
    state: &State,
) -> Result<Option<Selection>, String> {
    let mut picker = Picker {
        roots: state.roots.clone(),
        ..Default::default()
    };
    for item in projects.iter().flat_map(|p| &p.members) {
        let key = (item.pid, item.creation);
        if (item.eligible || state.active) && state.members.contains(&key) {
            picker.selected.insert(key);
        }
    }
    let point = Popup::cursor()?;
    loop {
        let id = picker.build(projects, state.active)?.show_at(hwnd, point)?;
        if id == 0 || id > picker.edits.len() || state.active {
            return Ok(None);
        }
        let change = picker.edits.swap_remove(id - 1);
        if picker.edit(change) {
            let roots = projects
                .iter()
                .filter_map(|p| {
                    let path = p.root.as_ref()?;
                    (picker.roots.contains(path)
                        && p.eligible().next().is_some()
                        && p.eligible().all(|id| picker.selected.contains(&id)))
                    .then(|| path.clone())
                })
                .collect::<Vec<_>>();
            return Ok(Selection::checked(projects, &picker.selected)
                .and_then(|s| s.watch(projects, &roots)));
        }
    }
}

#[cfg(test)]
#[path = "picker_tests.rs"]
mod tests;
