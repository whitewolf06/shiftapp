use super::{Incident, Stage};
use crate::popup::relief::Card;

pub(super) fn describe(row: &Incident, light: bool) -> Card {
    let ask = row.stage == Stage::Pending;
    let manual_prompt = super::is_manual_prompt(row);
    let (title, lines) = if manual_prompt {
        (
            "Компьютер подлагивает?",
            [
                "Отметка сохранит замеры в истории.".into(),
                "Сброс временно ограничит задачи под управлением ShiftApp.".into(),
            ],
        )
    } else if ask {
        (
            "Снизить нагрузку?",
            [
                "Ограничим CPU только у задач, запущенных через ShiftApp.".into(),
                "Если не ответишь за 30 секунд, лимит не включится.".into(),
            ],
        )
    } else if row.failed > 0 {
        (
            "Не все ограничения сработали",
            [
                format!(
                    "Групп с лимитом CPU — {}. Ошибок — {}.",
                    row.limited, row.failed
                ),
                "Подробности в разделе «ИИ-агенты».".into(),
            ],
        )
    } else if row.limited > 0 {
        (
            "Лимит CPU включён",
            [
                format!(
                    "Сборки и тесты продолжаются. Групп с лимитом — {}.",
                    row.limited
                ),
                "Когда нагрузка снизится, снимем лимит автоматически.".into(),
            ],
        )
    } else {
        (
            "Новые запуски отложены",
            [
                "Сейчас нет сборок и тестов под управлением ShiftApp.".into(),
                "Чтобы найти причину зависания, открой диагностику.".into(),
            ],
        )
    };
    let s = row.sample;
    let value = |x: Option<String>| x.unwrap_or_else(|| "—".to_string());
    Card {
        light,
        game: row.game,
        context: if row.cause == super::super::pressure::Cause::Manual {
            "Ручной сброс"
        } else {
            "Защита от перегрузки"
        },
        title,
        lines,
        signals: row.signals,
        metrics: [
            value(s.cpu.map(|n| format!("{n}%"))),
            value(s.free_mib.map(|n| {
                if n < 1024 {
                    format!("{n} МиБ")
                } else {
                    format!("{:.1} ГиБ", n as f64 / 1024.).replace('.', ",")
                }
            })),
            value(s.disk.map(|d| format!("{}%", d.busy))),
            value(s.lag_ms.map(|n| {
                if n < 10000 {
                    format!("{n} мс")
                } else {
                    format!("{} с", n / 1000)
                }
            })),
        ],
        primary: if manual_prompt {
            "Сбросить нагрузку"
        } else if ask {
            "Снизить нагрузку"
        } else {
            "Диагностика"
        },
        feedback: manual_prompt,
        secondary: if manual_prompt {
            "Отмена"
        } else if ask {
            "Не сейчас"
        } else if row.cause == super::Cause::Manual {
            "Отменить сброс"
        } else {
            "Снять лимит"
        },
    }
}
