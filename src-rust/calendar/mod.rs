use chrono::{Datelike, Local, NaiveDate};

#[derive(Debug, Clone)]
pub struct CalendarCell {
    pub day: u32,
    pub in_current_month: bool,
    pub is_today: bool,
    pub is_weekend: bool,
}

#[derive(Debug, Clone)]
pub struct CalendarView {
    pub year: i32,
    pub month: u32,
    pub title_ru: String,
    pub full_date_ru: String,
    pub cells: Vec<CalendarCell>,
}

const MONTHS_RU: [&str; 12] = [
    "Январь",
    "Февраль",
    "Март",
    "Апрель",
    "Май",
    "Июнь",
    "Июль",
    "Август",
    "Сентябрь",
    "Октябрь",
    "Ноябрь",
    "Декабрь",
];

const MONTHS_GENITIVE_RU: [&str; 12] = [
    "января",
    "февраля",
    "марта",
    "апреля",
    "мая",
    "июня",
    "июля",
    "августа",
    "сентября",
    "октября",
    "ноября",
    "декабря",
];

const WEEKDAYS_SHORT_RU: [&str; 7] = ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"];

pub fn format_tray_clock() -> (String, String) {
    let now = Local::now();
    let time = now.format("%H:%M").to_string();
    let wd_idx = now.weekday().num_days_from_monday() as usize;
    let m_idx = (now.month0() as usize).min(11);
    let date = format!(
        "{}, {} {}",
        WEEKDAYS_SHORT_RU[wd_idx],
        now.day(),
        MONTHS_GENITIVE_RU[m_idx]
    );
    (time, date)
}

pub fn build_calendar_month(year: i32, month: u32) -> CalendarView {
    let today = Local::now().date_naive();
    let first = NaiveDate::from_ymd_opt(year, month, 1).unwrap_or(today);
    let offset = first.weekday().num_days_from_monday() as i64;
    let start_date = first - chrono::Duration::days(offset);

    let mut cells = Vec::with_capacity(42);
    for i in 0..42 {
        let d = start_date + chrono::Duration::days(i);
        let wd = d.weekday().num_days_from_monday();
        cells.push(CalendarCell {
            day: d.day(),
            in_current_month: d.month() == month && d.year() == year,
            is_today: d == today,
            is_weekend: wd >= 5,
        });
    }

    let m_idx = ((month.saturating_sub(1)) as usize).min(11);
    let today_m = (today.month0() as usize).min(11);
    CalendarView {
        year,
        month,
        title_ru: format!("{} {}", MONTHS_RU[m_idx], year),
        full_date_ru: format!(
            "Сегодня: {} {} {}",
            today.day(),
            MONTHS_GENITIVE_RU[today_m],
            today.year()
        ),
        cells,
    }
}

pub fn shift_month(year: i32, month: u32, delta: i32) -> (i32, u32) {
    let total = year * 12 + (month as i32 - 1) + delta;
    let new_year = total.div_euclid(12);
    let new_month = (total.rem_euclid(12) + 1) as u32;
    (new_year, new_month)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_always_builds_42_cells() {
        let cal = build_calendar_month(2026, 12);
        assert_eq!(cal.cells.len(), 42);
        assert_eq!(cal.title_ru, "Декабрь 2026");
    }

    #[test]
    fn month_shift_wraps_year() {
        assert_eq!(shift_month(2026, 1, -1), (2025, 12));
        assert_eq!(shift_month(2026, 12, 1), (2027, 1));
    }
}
