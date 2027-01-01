//! The pages of the program.

mod agents;
mod dashboard;
mod docs;
mod ledger;
mod projects;
mod reports;
mod repositories;
mod settings;
mod subscriptions;
mod support;
mod tasks;
mod welcome;

use super::store::{Store, View};
use super::task_panel::{NewTaskWindow, TaskPanel};
use egui::{Rect, Ui};

/// The state of every page. It stays while another page is open.
#[derive(Default)]
pub struct Views {
    /// The sidebar, while it is shown: the task board draws its drop areas there.
    pub sidebar: Option<Rect>,
    dashboard: dashboard::Dashboard,
    tasks: tasks::Tasks,
    projects: projects::Projects,
    repositories: repositories::Repositories,
    subscriptions: subscriptions::Subscriptions,
    income: ledger::Ledger,
    expenses: ledger::Ledger,
    docs: docs::Docs,
    reports: reports::Reports,
    agents: agents::Agents,
    settings: settings::Settings,
    support: support::Support,
    welcome: welcome::Welcome,
    panel: TaskPanel,
    new_task: NewTaskWindow,
}

impl Views {
    pub fn page(&mut self, ui: &mut Ui, s: &mut Store) {
        if !s.open() {
            return self.welcome.show(ui, s);
        }
        match s.route.view {
            View::Dashboard => self.dashboard.show(ui, s),
            View::Tasks => {
                self.tasks.sidebar = self.sidebar;
                self.tasks.show(ui, s, None)
            }
            View::Projects => self.projects.show(ui, s),
            View::Project => self.projects.show_project(ui, s, self.sidebar),
            View::Repositories => self.repositories.show(ui, s),
            View::Subscriptions => self.subscriptions.show(ui, s),
            View::Income => self.income.show(ui, s, "income"),
            View::Expenses => self.expenses.show(ui, s, "expense"),
            View::Docs => self.docs.show(ui, s),
            View::Reports => self.reports.show(ui, s),
            View::Agents => self.agents.show(ui, s),
            View::Settings => self.settings.show(ui, s),
            View::Support => self.support.show(ui, s),
        }
    }

    /// What lies over the page: the side panel of a task, the "New task" window.
    pub fn over(&mut self, ctx: &egui::Context, s: &mut Store) {
        self.panel.show(ctx, s);
        self.new_task.show(ctx, s);
    }
}
