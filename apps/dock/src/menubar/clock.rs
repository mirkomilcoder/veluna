//! Locale-aware date and time formatting for the top menu bar clock.
//!
//! Uses Windows' WinRT `DateTimeFormatter` skeleton so each regional format
//! orders weekday, month, and day naturally (for example, `12月8日, 周二` in
//! `zh-CN` and `Tue, Dec 8` in `en-US`) instead of forcing a fixed token order,
//! while keeping `GetTimeFormatEx` for the user's Windows short-time setting.

use std::cell::RefCell;

use veluna_config::ClockFormat;
use veluna_shell::system;
use windows::{
    Foundation::DateTime,
    Globalization::DateTimeFormatting::DateTimeFormatter,
    Win32::System::SystemInformation::GetLocalTime,
    core::{HSTRING, h},
};
use windows_collections::IIterable;

const DATE_TEMPLATE: &str = "dayofweek.abbreviated month.abbreviated day";
const DAY_TEMPLATE: &str = "dayofweek.abbreviated day";
const LONG_TEMPLATE: &str = "dayofweek.full month.full day";
/// Seconds between the Windows FILETIME epoch (1601-01-01) and Unix epoch (1970-01-01).
const WINDOWS_EPOCH_OFFSET_SECS: i64 = 11_644_473_600;
const TICKS_PER_SECOND: i64 = 10_000_000;
const SECONDS_PER_DAY: i64 = 86_400;
const NOON_SECS: i64 = 43_200;

struct CachedFormatter {
    locale: Option<String>,
    template: &'static str,
    formatter: DateTimeFormatter,
}

thread_local! {
    static DATE_FORMATTER: RefCell<Option<CachedFormatter>> = const { RefCell::new(None) };
}

/// Current date and time formatted for the user's Windows regional format,
/// with seconds when `seconds`.
pub(super) fn text(format: ClockFormat, seconds: bool) -> String {
    let time = system::clock_time(seconds);
    let template = match format {
        ClockFormat::Full => DATE_TEMPLATE,
        ClockFormat::Day => DAY_TEMPLATE,
        ClockFormat::Time if !time.is_empty() => return time,
        ClockFormat::Time => return system::clock_text(),
    };
    let date = local_date_text(written_in().as_deref(), template);
    match (date, time.is_empty()) {
        (Some(date), false) if !date.is_empty() => format!("{date}  {time}"),
        _ => system::clock_text(),
    }
}

/// Uzbek, which Windows writes in its own way or not at all.
const UZBEK: &str = "uz-Latn-UZ";

/// Whose words dates are written in: Veluna's language where one was chosen,
/// so that the bar never speaks two; otherwise the user's regional format.
fn written_in() -> Option<String> {
    use veluna_config::Language;
    let tag = match crate::strings::chosen() {
        Language::Auto => return system::user_locale(),
        Language::Es => "es-ES",
        Language::En => "en-US",
        Language::Fr => "fr-FR",
        Language::De => "de-DE",
        Language::Zh => "zh-CN",
        Language::ZhTw => "zh-TW",
        Language::Hi => "hi-IN",
        Language::Ar => "ar",
        Language::Bn => "bn-BD",
        Language::Pt => "pt-BR",
        Language::Ru => "ru-RU",
        Language::Ko => "ko-KR",
        Language::Fa => "fa-IR",
        Language::Tr => "tr-TR",
        Language::Uz => UZBEK,
    };
    // The region of the same language keeps its own order of day and month.
    let own = system::user_locale();
    let same = |locale: &String| locale.split('-').next() == tag.split('-').next();
    own.filter(same).or_else(|| Some(tag.to_owned()))
}

/// "payshanba, 31-dekabr", "Pay, 31-dek".
fn in_uzbek(template: &str, weekday: usize, month: u32, day: u32) -> String {
    const DAYS: [&str; 7] = [
        "dushanba", "seshanba", "chorshanba", "payshanba", "juma", "shanba", "yakshanba",
    ];
    const SHORT: [&str; 7] = ["Du", "Se", "Chor", "Pay", "Ju", "Shan", "Yak"];
    const MONTHS: [&str; 12] = [
        "yanvar", "fevral", "mart", "aprel", "may", "iyun", "iyul", "avgust", "sentabr", "oktabr",
        "noyabr", "dekabr",
    ];
    let month = MONTHS[(month as usize).clamp(1, 12) - 1];
    match template {
        LONG_TEMPLATE => format!("{}, {day}-{month}", DAYS[weekday]),
        DAY_TEMPLATE => format!("{}, {day}", SHORT[weekday]),
        // Every month is known by its first three letters.
        _ => format!("{}, {day}-{}", SHORT[weekday], &month[..3]),
    }
}

/// Weekday, day and month in words, for under a clock that shows only the time.
pub(crate) fn long_date() -> String {
    local_date_text(written_in().as_deref(), LONG_TEMPLATE).unwrap_or_default()
}

fn local_date_text(locale: Option<&str>, template: &'static str) -> Option<String> {
    let (year, month, day) = today();
    if locale.is_some_and(|locale| locale.starts_with("uz")) {
        // 1 January 1970 was a Thursday.
        let weekday = (days_from_civil(year.into(), month, day) + 3).rem_euclid(7);
        return Some(in_uzbek(template, weekday as usize, month, day));
    }
    date_text(locale, template, year, month, day)
}

/// The year, the month and the day here.
pub(crate) fn today() -> (i32, u32, u32) {
    // SAFETY: `GetLocalTime` returns the current local system time by value.
    let now = unsafe { GetLocalTime() };
    (now.wYear.into(), now.wMonth.into(), now.wDay.into())
}

/// A date as `template` asks for it, in the language of `locale` or, without
/// one, in the user's regional format.
pub(crate) fn date_in_words(
    locale: Option<&str>,
    year: i32,
    month: u32,
    day: u32,
    template: &'static str,
) -> Option<String> {
    match locale {
        Some(_) => date_text(locale, template, year, month, day),
        None => date_text(system::user_locale().as_deref(), template, year, month, day),
    }
}

fn date_text(
    locale: Option<&str>,
    template: &'static str,
    year: i32,
    month: u32,
    day: u32,
) -> Option<String> {
    let stamp = civil_date_to_winrt(year, month, day)?;
    DATE_FORMATTER.with(|slot| {
        let mut guard = slot.borrow_mut();
        let needs_rebuild = match guard.as_ref() {
            Some(cached) => cached.locale.as_deref() != locale || cached.template != template,
            None => true,
        };
        if needs_rebuild {
            let formatter = build_formatter(locale, template)?;
            *guard = Some(CachedFormatter {
                locale: locale.map(str::to_owned),
                template,
                formatter,
            });
        }
        guard
            .as_ref()?
            .formatter
            .FormatUsingTimeZone(stamp, h!("Etc/UTC"))
            .ok()
            .map(|text| text.to_string())
    })
}

fn build_formatter(locale: Option<&str>, template: &str) -> Option<DateTimeFormatter> {
    let template = HSTRING::from(template);
    if let Some(locale) = locale {
        let languages: IIterable<HSTRING> = vec![HSTRING::from(locale)].into();
        if let Ok(formatter) =
            DateTimeFormatter::CreateDateTimeFormatterLanguages(&template, &languages)
        {
            return Some(formatter);
        }
    }
    DateTimeFormatter::CreateDateTimeFormatter(&template).ok()
}

/// Converts a local Gregorian civil date to noon UTC in WinRT `DateTime` ticks.
///
/// Formatting noon UTC with `Etc/UTC` avoids caching the process time zone
/// inside the reused `DateTimeFormatter` when the user changes time zones.
fn civil_date_to_winrt(year: i32, month: u32, day: u32) -> Option<DateTime> {
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let days = days_from_civil(i64::from(year), month, day);
    let unix_secs = days.checked_mul(SECONDS_PER_DAY)?.checked_add(NOON_SECS)?;
    let universal_time = unix_secs
        .checked_add(WINDOWS_EPOCH_OFFSET_SECS)?
        .checked_mul(TICKS_PER_SECOND)?;
    Some(DateTime {
        UniversalTime: universal_time,
    })
}

/// Days since 1970-01-01 (Howard Hinnant's proleptic Gregorian algorithm).
pub(crate) fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[cfg(test)]
mod tests {
    use anyhow::{Context, Result};
    use windows::core::h;

    use veluna_config::ClockFormat;

    use super::{
        DATE_TEMPLATE, build_formatter, civil_date_to_winrt, days_from_civil, local_date_text, text,
    };

    fn format_for(locale: &str, year: i32, month: u32, day: u32) -> Result<String> {
        let formatter = build_formatter(Some(locale), DATE_TEMPLATE).context("formatter")?;
        let stamp = civil_date_to_winrt(year, month, day).context("valid date")?;
        Ok(formatter
            .FormatUsingTimeZone(stamp, h!("Etc/UTC"))?
            .to_string()
            .replace(['\u{200E}', '\u{200F}'], ""))
    }

    #[test]
    fn uzbek_dates_are_written_as_people_write_them() {
        assert_eq!(super::in_uzbek(super::LONG_TEMPLATE, 3, 12, 31), "payshanba, 31-dekabr");
        assert_eq!(super::in_uzbek(DATE_TEMPLATE, 3, 12, 31), "Pay, 31-dek");
        assert_eq!(super::in_uzbek(super::DAY_TEMPLATE, 5, 2, 7), "Shan, 7");
    }

    #[test]
    fn civil_date_epoch_and_leap_day() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(
            days_from_civil(2024, 3, 1) - days_from_civil(2024, 2, 28),
            2
        );
        assert_eq!(
            days_from_civil(2025, 3, 1) - days_from_civil(2025, 2, 28),
            1
        );
    }

    #[test]
    fn chinese_and_cjk_locales_use_native_month_day_order() -> Result<()> {
        // Tuesday, December 8, 2026 (the exact date from issue #165).
        let zh_cn = format_for("zh-CN", 2026, 12, 8)?;
        assert!(
            zh_cn.contains("12月8日") && zh_cn.contains("周二"),
            "unexpected zh-CN format: {zh_cn}"
        );
        assert!(
            !zh_cn.contains("8 12月"),
            "zh-CN must not use Latin day-before-month order: {zh_cn}"
        );

        let zh_tw = format_for("zh-TW", 2026, 12, 8)?;
        assert!(
            zh_tw.contains("12月8日") && zh_tw.contains("週二"),
            "unexpected zh-TW format: {zh_tw}"
        );

        let ja_jp = format_for("ja-JP", 2026, 12, 8)?;
        assert!(
            ja_jp.contains("12月8日") && ja_jp.contains("火"),
            "unexpected ja-JP format: {ja_jp}"
        );

        let ko_kr = format_for("ko-KR", 2026, 12, 8)?;
        assert!(
            ko_kr.contains("12월") && ko_kr.contains("8일") && ko_kr.contains("화"),
            "unexpected ko-KR format: {ko_kr}"
        );
        Ok(())
    }

    #[test]
    fn western_locales_follow_their_own_month_day_order() -> Result<()> {
        let en_us = format_for("en-US", 2026, 12, 8)?;
        let dec_pos = en_us.find("Dec").context("en-US month")?;
        let day_pos = en_us.find('8').context("en-US day")?;
        assert!(
            dec_pos < day_pos,
            "expected month before day in en-US: {en_us}"
        );

        let en_gb = format_for("en-GB", 2026, 12, 8)?;
        let dec_pos = en_gb.find("Dec").context("en-GB month")?;
        let day_pos = en_gb.find('8').context("en-GB day")?;
        assert!(
            day_pos < dec_pos,
            "expected day before month in en-GB: {en_gb}"
        );

        let es_es = format_for("es-ES", 2026, 12, 8)?;
        let dic_pos = es_es.find("dic").context("es-ES month")?;
        let day_pos = es_es.find('8').context("es-ES day")?;
        assert!(
            day_pos < dic_pos,
            "expected day before month in es-ES: {es_es}"
        );
        Ok(())
    }

    #[test]
    fn cached_formatter_switches_when_regional_locale_changes() -> Result<()> {
        let zh = local_date_text(Some("zh-CN"), DATE_TEMPLATE)
            .context("zh-CN live date")?
            .replace(['\u{200E}', '\u{200F}'], "");
        assert!(
            zh.contains('月') && zh.contains('日'),
            "expected Chinese month/day markers: {zh}"
        );

        let en = local_date_text(Some("en-US"), DATE_TEMPLATE)
            .context("en-US live date")?
            .replace(['\u{200E}', '\u{200F}'], "");
        assert!(
            !en.contains('月') && en.chars().any(|c| c.is_ascii_alphabetic()),
            "expected English date after locale switch: {en}"
        );
        Ok(())
    }

    #[test]
    fn live_menu_bar_clock_text_includes_date_and_time() {
        let now = text(ClockFormat::Full, false);
        assert!(
            now.contains("  ") && now.len() >= 8,
            "expected date and time separated by two spaces, got: {now:?}"
        );
        let day = text(ClockFormat::Day, false);
        let time = text(ClockFormat::Time, false);
        assert!(
            day.ends_with(&time) && day.len() < now.len(),
            "{day:?} {time:?}"
        );
        assert!(!time.contains("  "), "{time:?}");
    }
}
