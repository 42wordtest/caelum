//! A time picker for simple UTC schedules; anything else stays editable as cron.
use rune::TextEdit;

const DAYS: [(&str, &str); 9] = [
    ("Daily", "*"),
    ("Weekdays", "1-5"),
    ("Mondays", "1"),
    ("Tuesdays", "2"),
    ("Wednesdays", "3"),
    ("Thursdays", "4"),
    ("Fridays", "5"),
    ("Saturdays", "6"),
    ("Sundays", "0"),
];
const CUSTOM: &str = "Custom cron";
pub(super) const DEFAULT: &str = "0 9 * * 1-5";

pub(super) fn options() -> Vec<&'static str> {
    std::iter::once(CUSTOM)
        .chain(DAYS.map(|(label, _)| label))
        .collect()
}

fn simple(value: &str) -> Option<(&'static str, String)> {
    let mut fields = value.split_whitespace();
    let minute = fields.next()?.parse::<u8>().ok()?;
    let hour = fields.next()?.parse::<u8>().ok()?;
    if minute >= 60 || hour >= 24 || fields.next()? != "*" || fields.next()? != "*" {
        return None;
    }
    let days = fields.next()?;
    let (label, _) = DAYS
        .into_iter()
        .find(|(_, d)| *d == days || (*d == "0" && days == "7"))?;
    fields
        .next()
        .is_none()
        .then(|| (label, format!("{hour:02}:{minute:02}")))
}

pub(super) fn description(value: &str) -> Option<String> {
    simple(value).map(|(label, time)| format!("{label} at {time} UTC"))
}

pub struct Schedule {
    pub repeat: &'static str,
    pub input: TextEdit,
    custom_draft: Option<String>,
}

impl Schedule {
    pub fn new(cron: &str) -> Self {
        if let Some((repeat, time)) = simple(cron) {
            let schedule = Self {
                repeat,
                input: TextEdit::new(&time),
                custom_draft: None,
            };
            // Do not rewrite an existing expression just by opening the editor.
            if schedule.expression().as_deref() == Some(cron) {
                return schedule;
            }
        }
        Self {
            repeat: CUSTOM,
            input: TextEdit::new(cron),
            custom_draft: None,
        }
    }

    pub fn custom(&self) -> bool {
        self.repeat == CUSTOM
    }

    pub fn select(&mut self, label: &str) {
        if self.repeat == label {
            return;
        }
        if label == CUSTOM {
            let cron = self
                .custom_draft
                .take()
                .or_else(|| self.expression())
                .unwrap_or_default();
            self.input = TextEdit::new(&cron);
            self.repeat = CUSTOM;
        } else if let Some((repeat, _)) = DAYS.into_iter().find(|(name, _)| *name == label) {
            if self.custom() {
                let time = if let Some((_, time)) = simple(&self.input.text) {
                    time
                } else {
                    // A preset cannot represent a more complex expression. Keep it
                    // available if the user switches back to Custom cron.
                    self.custom_draft = Some(self.input.text.clone());
                    "09:00".into()
                };
                self.input = TextEdit::new(&time);
            }
            self.repeat = repeat;
        }
    }

    pub fn expression(&self) -> Option<String> {
        let value = self.input.text.trim();
        if self.custom() {
            return (value.split_whitespace().count() == 5).then(|| self.input.text.clone());
        }
        let (_, days) = DAYS.into_iter().find(|(name, _)| *name == self.repeat)?;
        let (h, m) = value.split_once(':')?;
        if h.len() > 2 || m.len() != 2 || !h.bytes().chain(m.bytes()).all(|v| v.is_ascii_digit()) {
            return None;
        }
        let hour = h.parse::<u8>().ok()?;
        let minute = m.parse::<u8>().ok()?;
        (hour < 24 && minute < 60).then(|| format!("{minute} {hour} * * {days}"))
    }
}
