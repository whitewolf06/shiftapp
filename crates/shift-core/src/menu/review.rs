use super::Popup;
use crate::{
    approval::{self, Approval},
    forgotten::Finding,
};
use windows::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

enum Access {
    Review,
    Game,
    Test,
}

fn build(items: &[Finding], access: &Access) -> Result<Popup, String> {
    let root = Popup::new()?;
    let caption = match access {
        _ if items.is_empty() => "Забытых серверов по текущим признакам не найдено",
        Access::Game => "Для завершения вернись в «Работу»",
        Access::Test => "Тестовый режим · только просмотр",
        Access::Review => "Возможно, эти серверы больше не нужны",
    };
    root.add(0, caption, MF_GRAYED)?;
    if !items.is_empty() {
        root.add(0, "В двух снимках TCP нет активных соединений", MF_GRAYED)?;
        root.blank()?;
    }
    for (index, item) in items.iter().enumerate() {
        let detail = Popup::new()?;
        let name = format!(
            "{} · PID {} · {} ч",
            item.project,
            item.pid,
            item.age_seconds / 3600
        );
        let label = format!("{name}\t{}", item.memory_text());
        if let Some(path) = &item.root {
            detail.add(0, &path.to_string_lossy(), MF_GRAYED)?;
        }
        detail.add(
            0,
            &format!(
                "node.exe · TCP {} · CPU {:.1}%",
                item.port_text(),
                item.cpu_percent
            ),
            MF_GRAYED,
        )?;
        detail.blank()?;
        if item.orphan {
            detail.add(
                0,
                &format!("Родительский процесс {} завершился", item.parent_pid),
                MF_GRAYED,
            )?;
        }
        if item.agent_worktree {
            detail.add(0, "Папка проекта в рабочей копии Codex", MF_GRAYED)?;
        }
        if item.large_private {
            detail.add(0, "Выделено не меньше 1 ГБ", MF_GRAYED)?;
        }
        detail.blank()?;
        if item.root.is_none() {
            detail.add(0, "Папка проекта неизвестна · только просмотр", MF_GRAYED)?;
        } else if matches!(access, Access::Review) {
            detail.add(
                index + 1,
                &format!("Завершить PID {}…", item.pid),
                MF_STRING,
            )?;
        }
        detail.add(0, "Оставить работать", MF_STRING)?;
        root.submenu(detail, &label, MF_STRING)?;
    }
    if !items.is_empty() {
        root.blank()?;
    }
    root.add(0, "Закрыть список", MF_STRING)?;
    Ok(root)
}

pub fn review(
    hwnd: HWND,
    mut findings: Vec<Finding>,
    in_game: bool,
    test: bool,
) -> Result<Option<Approval>, String> {
    let access = if test {
        Access::Test
    } else if in_game {
        Access::Game
    } else {
        Access::Review
    };
    let id = build(&findings, &access)?.show(hwnd)?;
    if !matches!(access, Access::Review) || id == 0 || id > findings.len() {
        return Ok(None);
    }
    Ok(approval::ask(hwnd, findings.swap_remove(id - 1)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_identified_servers_in_work_mode_offer_the_confirmation_dialog() {
        let mut items = [Finding {
            pid: 42,
            project: "local".into(),
            root: Some(r"C:\work\local".into()),
            ports: vec![5192],
            parent_pid: 41,
            creation: 333,
            age_seconds: 24000,
            orphan: true,
            agent_worktree: true,
            large_private: false,
            working_set: None,
            private_bytes: None,
            cpu_percent: 0.0,
        }];
        let has_action = |items: &[Finding], access| {
            let root = build(items, &access).unwrap();
            // SAFETY: the calling thread owns the menu and its descendants.
            unsafe {
                let sub = GetSubMenu(root.0, 3);
                assert!(!sub.is_invalid());
                GetMenuState(sub, 1, MF_BYCOMMAND) != u32::MAX
            }
        };
        assert!(has_action(&items, Access::Review));
        assert!(!has_action(&items, Access::Game));
        assert!(!has_action(&items, Access::Test));
        items[0].root = None;
        assert!(!has_action(&items, Access::Review));
    }
}
