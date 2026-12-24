use crate::{
    App, menu,
    popup::{Item, Popup},
    session::Action,
    window,
    worker::Command,
};
impl App {
    pub(super) fn command(&mut self, id: usize) -> Result<(), String> {
        if let Some(action) = menu::timer_action(id) {
            if self.state.agents.change_awake(&action).is_err() {
                window::error("Не удалось изменить таймер. Проверь оставшееся время в трее.");
            }
            return Ok(());
        }
        let action = match id {
            menu::RECORD | menu::STOP_RECORD => {
                if id == menu::RECORD {
                    self.diagnostics.start(&self.state, false)
                } else {
                    self.diagnostics.stop()
                }
                return Ok(());
            }
            menu::DASHBOARD
            | menu::PROJECTS
            | menu::DIAGNOSTICS
            | menu::DOCKER
            | menu::REVIEW
            | menu::APPS => {
                let page = match id {
                    menu::PROJECTS => "projects",
                    menu::APPS => "apps",
                    menu::DIAGNOSTICS => "diagnostics",
                    menu::DOCKER => "docker",
                    menu::REVIEW => "servers",
                    _ => "overview",
                };
                if let Some(p) = &self.popup {
                    p.opening();
                }
                if let Err(error) = self.panel.open(&self.config, self.hwnd, page) {
                    if let Some(p) = &self.popup {
                        p.finish_opening();
                    }
                    if !self.config.test {
                        window::error(&error);
                    }
                    self.state.error = Some(error);
                    return self.refresh();
                }
                if !self.panel.loading()
                    && let Some(p) = &self.popup
                {
                    p.finish_opening();
                }
                return Ok(());
            }
            menu::THEME => {
                if let Some(panel) = &mut self.popup
                    && let Err(e) = panel.switch_theme()
                {
                    self.state.error = Some(e);
                    return self.refresh();
                }
                return Ok(());
            }
            menu::RESUME => Action::Resume,
            menu::WORK => Action::Work,
            menu::GAME => Action::Game,
            menu::TOGGLE => Action::Toggle,
            menu::DEMO => Action::Demo,
            menu::CLEAR => Action::Clear,
            menu::EXIT => Action::Exit,
            menu::PICK => return self.send(Command::List),
            _ => return Ok(()),
        };
        self.send(Command::Apply(action))
    }

    pub(super) fn panel_action(&mut self) -> Result<(), String> {
        let Some(item) = self.popup.as_ref().and_then(Popup::take) else {
            return Ok(());
        };
        if self.exiting || self.pending > 0 {
            return Ok(());
        }
        let cmd = match item {
            Item::Work => menu::WORK,
            Item::Game if self.state.has_targets() => menu::GAME,
            Item::Projects => menu::DASHBOARD,
            Item::Review => menu::REVIEW,
            Item::Group
                if self.state.target.is_none()
                    && self.state.roots.is_empty()
                    && !self.state.policies.node.enabled
                    && (!self.state.docker.items.is_empty()
                        || self.state.policies.docker.enabled) =>
            {
                menu::DOCKER
            }
            Item::Group
                if !self.state.apps.rules.is_empty()
                    && self.state.target.is_none()
                    && self.state.roots.is_empty()
                    && !self.state.policies.node.enabled =>
            {
                menu::APPS
            }
            Item::Group => menu::PROJECTS,
            Item::More => menu::open(
                self.hwnd,
                &self.state,
                &self.tray,
                self.popup.as_ref().map(Popup::light),
                self.diagnostics.status().recording,
            )?,
            Item::Exit => menu::EXIT,
            _ => return Ok(()),
        };
        self.command(cmd)
    }
}
