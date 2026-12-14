//! The calendar of the parameter domains: the days between two civil dates.
//!
//! The domains of section 8.3 draw a day offset and add it to the first day of the range. The
//! arithmetic is plain, so that every platform agrees on the date a parameter carries.

/// The error of a date of a domain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DateError {
    /// The text is not a date of the form `YYYY-MM-DD`.
    Malformed(String),
    /// The date is outside the range the calendar of the crate holds.
    OutOfRange(String),
}

/// The day number of a civil date, counted from 1970-01-01.
#[must_use]
pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month_of_year = (i64::from(month) + 9) % 12;
    let day_of_year = (153 * month_of_year + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The civil date of a day number, counted from 1970-01-01.
#[must_use]
pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let days = days + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = u32::try_from(day_of_year - (153 * month_prime + 2) / 5 + 1).unwrap_or(1);
    let month = if month_prime < 10 {
        month_prime + 3
    } else {
        month_prime - 9
    };
    let month = u32::try_from(month).unwrap_or(1);
    let year = if month <= 2 { year + 1 } else { year };
    (year, month, day)
}

/// The day number of a date of the form `YYYY-MM-DD`.
///
/// # Errors
///
/// Returns [`DateError::Malformed`] when the text is not a date of that form, and
/// [`DateError::OutOfRange`] when the year is outside the range of the calendar.
pub fn parse_date(text: &str) -> Result<i64, DateError> {
    let malformed = || DateError::Malformed(text.to_string());
    let mut parts = text.split('-');
    let year = parts.next().ok_or_else(malformed)?;
    let month = parts.next().ok_or_else(malformed)?;
    let day = parts.next().ok_or_else(malformed)?;
    if parts.next().is_some() {
        return Err(malformed());
    }
    let year: i64 = year.parse().map_err(|_| malformed())?;
    let month: u32 = month.parse().map_err(|_| malformed())?;
    let day: u32 = day.parse().map_err(|_| malformed())?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return Err(malformed());
    }
    if !(1..=9999).contains(&year) {
        return Err(DateError::OutOfRange(text.to_string()));
    }
    let days = days_from_civil(year, month, day);
    if civil_from_days(days) != (year, month, day) {
        return Err(malformed());
    }
    Ok(days)
}

/// The date of a day number, as `YYYY-MM-DD`.
///
/// # Errors
///
/// Returns [`DateError::OutOfRange`] when the day number is outside the range of the calendar.
pub fn format_date(days: i64) -> Result<String, DateError> {
    const FIRST_YEAR: i64 = 1;
    const LAST_YEAR: i64 = 9999;
    let (year, month, day) = civil_from_days(days);
    if !(FIRST_YEAR..=LAST_YEAR).contains(&year) {
        return Err(DateError::OutOfRange(days.to_string()));
    }
    Ok(format!("{year:04}-{month:02}-{day:02}"))
}
