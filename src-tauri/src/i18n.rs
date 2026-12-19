//! Texts the core itself shows to the owner: the tray menu and the notices. Everything else in
//! the interface is translated in `src/lib/i18n.ts`.
//!
//! What agents read (MCP, the command line, the rules in a workspace) is always English, and so
//! are error messages: the interface, agents and the command line share them.

/// Ids of the languages of the interface; the same list is in `src/lib/i18n.ts`.
pub const LANGUAGES: [&str; 5] = ["en", "ru", "de", "fr", "es"];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lang {
    En,
    Ru,
    De,
    Fr,
    Es,
}

/// The form of a noun for a count in Russian: 1 задача, 2 задачи, 5 задач.
fn ru<'a>(n: i64, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    match (n % 10, n % 100) {
        (1, r) if r != 11 => one,
        (2..=4, r) if !(12..=14).contains(&r) => few,
        _ => many,
    }
}

impl Lang {
    /// Reads a stored language id. An unknown value falls back to English.
    pub fn of(id: &str) -> Self {
        match id {
            "ru" => Self::Ru,
            "de" => Self::De,
            "fr" => Self::Fr,
            "es" => Self::Es,
            _ => Self::En,
        }
    }

    fn pick(self, en: &'static str, ru: &'static str, de: &'static str, fr: &'static str, es: &'static str) -> &'static str {
        match self {
            Self::En => en,
            Self::Ru => ru,
            Self::De => de,
            Self::Fr => fr,
            Self::Es => es,
        }
    }

    pub fn tray_open(self) -> &'static str {
        self.pick("Open GH Finishline Tracker", "Открыть GH Finishline Tracker", "GH Finishline Tracker öffnen", "Ouvrir GH Finishline Tracker", "Abrir GH Finishline Tracker")
    }

    pub fn tray_new_task(self) -> &'static str {
        self.pick("New task", "Новая задача", "Neue Aufgabe", "Nouvelle tâche", "Nueva tarea")
    }

    pub fn tray_quit(self) -> &'static str {
        self.pick("Quit", "Выйти", "Beenden", "Quitter", "Salir")
    }

    pub fn new_report(self) -> &'static str {
        self.pick("New report", "Новый отчёт", "Neuer Bericht", "Nouveau rapport", "Nuevo informe")
    }

    /// `author` is the name of the client that wrote the report, when it gave one.
    pub fn report_written(self, author: Option<&str>) -> String {
        let author = author.unwrap_or(self.pick("An agent", "Агент", "Ein Agent", "Un agent", "Un agente"));
        match self {
            Self::En => format!("{author} wrote a report. Open Reports to read it."),
            Self::Ru => format!("Автор: {author}. Откройте раздел «Отчёты»."),
            Self::De => format!("{author} hat einen Bericht geschrieben."),
            Self::Fr => format!("{author} a rédigé un rapport."),
            Self::Es => format!("{author} ha escrito un informe."),
        }
    }

    pub fn review_title(self) -> &'static str {
        self.pick("Ready for review", "Готово к проверке", "Bereit zur Prüfung", "Prêt à vérifier", "Listo para revisar")
    }

    /// Several tasks moved into Review; `names` is `None` in anonymous mode (only the count).
    pub fn review_text(self, n: usize, names: Option<&str>) -> String {
        let one = n == 1;
        let count = match self {
            Self::En => format!("{n} {} in Review", if one { "task" } else { "tasks" }),
            Self::Ru => format!("{n} {} на проверке", ru(n as i64, "задача", "задачи", "задач")),
            Self::De => format!("{n} {} in Review", if one { "Aufgabe" } else { "Aufgaben" }),
            Self::Fr => format!("{n} {} en Review", if one { "tâche" } else { "tâches" }),
            Self::Es => format!("{n} {} en Review", if one { "tarea" } else { "tareas" }),
        };
        match names {
            Some(list) => format!("{count}: {list}"),
            None => count,
        }
    }

    /// Title of the notice of the rule that raised the priority of late tasks (`rules.rs`).
    pub fn raised_title(self) -> &'static str {
        self.pick("Priority raised", "Приоритет повышен", "Priorität erhöht", "Priorité relevée", "Prioridad aumentada")
    }

    /// `names`: the titles of the tasks, or `None` in anonymous mode, where only the count is said.
    pub fn raised_text(self, n: usize, names: Option<&str>) -> String {
        let one = n == 1;
        let count = match self {
            Self::En => format!("{n} overdue {}", if one { "task" } else { "tasks" }),
            Self::Ru => format!("{n} {}", ru(n as i64, "просроченная задача", "просроченные задачи", "просроченных задач")),
            Self::De => format!("{n} überfällige {}", if one { "Aufgabe" } else { "Aufgaben" }),
            Self::Fr => format!("{n} {}", if one { "tâche en retard" } else { "tâches en retard" }),
            Self::Es => format!("{n} {}", if one { "tarea vencida" } else { "tareas vencidas" }),
        };
        match names {
            Some(list) => format!("{count}: {list}"),
            None => count,
        }
    }

    pub fn overdue_title(self) -> &'static str {
        self.pick("Overdue tasks", "Просроченные задачи", "Überfällige Aufgaben", "Tâches en retard", "Tareas vencidas")
    }

    pub fn due_today_title(self) -> &'static str {
        self.pick("Due today", "Срок сегодня", "Heute fällig", "À faire aujourd’hui", "Vencen hoy")
    }

    pub fn tasks_due_today(self, n: usize) -> String {
        let one = n == 1;
        match self {
            Self::En => format!("{n} {} due today", if one { "task" } else { "tasks" }),
            Self::Ru => format!("{n} {} на сегодня", ru(n as i64, "задача", "задачи", "задач")),
            Self::De => format!("{n} {} heute fällig", if one { "Aufgabe" } else { "Aufgaben" }),
            Self::Fr => format!("{n} {} pour aujourd’hui", if one { "tâche" } else { "tâches" }),
            Self::Es => format!("{n} {} hoy", if one { "tarea vence" } else { "tareas vencen" }),
        }
    }

    pub fn tasks_overdue(self, n: usize) -> String {
        let one = n == 1;
        match self {
            Self::En => format!("{n} {} overdue", if one { "task" } else { "tasks" }),
            Self::Ru => format!("{n} {}", ru(n as i64, "просроченная задача", "просроченные задачи", "просроченных задач")),
            Self::De => format!("{n} {} überfällig", if one { "Aufgabe" } else { "Aufgaben" }),
            Self::Fr => format!("{n} {} en retard", if one { "tâche" } else { "tâches" }),
            Self::Es => format!("{n} {}", if one { "tarea vencida" } else { "tareas vencidas" }),
        }
    }

    /// The overdue tasks after the ones that are due today: "2 tasks due today · 1 overdue".
    pub fn also_overdue(self, n: usize) -> String {
        match self {
            Self::En => format!("{n} overdue"),
            Self::Ru => format!("просрочено: {n}"),
            Self::De => format!("{n} überfällig"),
            Self::Fr => format!("{n} en retard"),
            Self::Es => format!("{n} {}", if n == 1 { "vencida" } else { "vencidas" }),
        }
    }

    pub fn payment_title(self, days: i64) -> String {
        match days {
            0 => self.pick("Payment today", "Платёж сегодня", "Zahlung heute", "Paiement aujourd’hui", "Pago hoy").into(),
            1 => self.pick("Payment tomorrow", "Платёж завтра", "Zahlung morgen", "Paiement demain", "Pago mañana").into(),
            n => match self {
                Self::En => format!("Payment in {n} days"),
                Self::Ru => format!("Платёж через {n} {}", ru(n, "день", "дня", "дней")),
                Self::De => format!("Zahlung in {n} Tagen"),
                Self::Fr => format!("Paiement dans {n} jours"),
                Self::Es => format!("Pago en {n} días"),
            },
        }
    }

    /// The text of a payment notice in anonymous mode: no name and no amount.
    pub fn payment_private(self) -> &'static str {
        self.pick(
            "A subscription payment is coming up.",
            "Скоро платёж по подписке.",
            "Eine Abo-Zahlung steht bevor.",
            "Un paiement d’abonnement approche.",
            "Se acerca el pago de una suscripción.",
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_is_known_and_others_fall_back_to_english() {
        let langs: Vec<Lang> = LANGUAGES.iter().map(|id| Lang::of(id)).collect();
        assert_eq!(langs, [Lang::En, Lang::Ru, Lang::De, Lang::Fr, Lang::Es]);
        assert_eq!(Lang::of("xx"), Lang::En);
        assert_eq!(Lang::of(""), Lang::En);
    }

    #[test]
    fn russian_counts_take_the_right_form() {
        let task = |n| Lang::Ru.tasks_due_today(n);
        assert_eq!(task(1), "1 задача на сегодня");
        assert_eq!(task(3), "3 задачи на сегодня");
        assert_eq!(task(5), "5 задач на сегодня");
        assert_eq!(task(11), "11 задач на сегодня");
        assert_eq!(task(21), "21 задача на сегодня");
        assert_eq!(task(112), "112 задач на сегодня");
        assert_eq!(Lang::Ru.payment_title(2), "Платёж через 2 дня");
    }
}
