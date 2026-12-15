use std::time::{SystemTime, UNIX_EPOCH};

use crate::SepaError;

/// A Gregorian calendar date corresponding to PHP payment and mandate dates.
///
/// ```
/// use laravel_rust_sepa_xml_core::SepaDate;
/// assert_eq!(SepaDate::parse_flexible("15.01.2026")?.format_iso(), "2026-01-15");
/// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SepaDate {
    year: u16,
    month: u8,
    day: u8,
}

impl SepaDate {
    /// Checks the Gregorian year, month and day.
    ///
    /// ```
    /// assert!(laravel_rust_sepa_xml_core::SepaDate::from_ymd(2026, 2, 31).is_err());
    /// ```
    pub fn from_ymd(year: u16, month: u8, day: u8) -> Result<Self, SepaError> {
        let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
        let max_day = match month {
            2 => {
                if leap {
                    29
                } else {
                    28
                }
            }
            4 | 6 | 9 | 11 => 30,
            1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
            _ => 0,
        };
        if !(1..=9999).contains(&year) || !(1..=max_day).contains(&day) {
            return Err(SepaError::InvalidDate);
        }
        Ok(Self { year, month, day })
    }

    /// Parses an ISO payment or mandate date.
    ///
    /// ```
    /// assert!(laravel_rust_sepa_xml_core::SepaDate::parse_iso("2024-02-29").is_ok());
    /// ```
    pub fn parse_iso(value: &str) -> Result<Self, SepaError> {
        match value.as_bytes() {
            [y1, y2, y3, y4, b'-', m1, m2, b'-', d1, d2] => {
                Self::parse_parts(&[*y1, *y2, *y3, *y4], &[*m1, *m2], &[*d1, *d2])
            }
            _ => Err(SepaError::InvalidDate),
        }
    }

    /// Parses ISO or dotted day-first dates accepted by the PHP convenience API.
    ///
    /// ```
    /// assert!(laravel_rust_sepa_xml_core::SepaDate::parse_flexible("15.01.2026").is_ok());
    /// ```
    pub fn parse_flexible(value: &str) -> Result<Self, SepaError> {
        match value.as_bytes() {
            [d1, d2, b'.', m1, m2, b'.', y1, y2, y3, y4] => {
                Self::parse_parts(&[*y1, *y2, *y3, *y4], &[*m1, *m2], &[*d1, *d2])
            }
            _ => Self::parse_iso(value),
        }
    }

    fn parse_parts(y: &[u8], m: &[u8], d: &[u8]) -> Result<Self, SepaError> {
        Self::from_ymd(
            digits(y).ok_or(SepaError::InvalidDate)?,
            digits(m).ok_or(SepaError::InvalidDate)? as u8,
            digits(d).ok_or(SepaError::InvalidDate)? as u8,
        )
    }

    /// Returns the current UTC calendar date.
    ///
    /// ```
    /// assert_eq!(laravel_rust_sepa_xml_core::SepaDate::today_utc().format_iso().len(), 10);
    /// ```
    pub fn today_utc() -> Self {
        Self::from_epoch_days(unix_seconds().div_euclid(86_400)).unwrap_or(Self {
            year: 1970,
            month: 1,
            day: 1,
        })
    }

    /// Adds calendar days, checking for a result outside years 1–9999.
    ///
    /// ```
    /// use laravel_rust_sepa_xml_core::SepaDate;
    /// assert_eq!(SepaDate::parse_iso("2026-12-30")?.add_days(5)?.format_iso(), "2027-01-04");
    /// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
    /// ```
    pub fn add_days(self, days: i32) -> Result<Self, SepaError> {
        Self::from_epoch_days(self.epoch_days() + i64::from(days))
    }

    /// Formats the date as used by PHP's ISO payment output.
    ///
    /// ```
    /// use laravel_rust_sepa_xml_core::SepaDate;
    /// assert_eq!(SepaDate::from_ymd(2026, 1, 15)?.format_iso(), "2026-01-15");
    /// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
    /// ```
    pub fn format_iso(self) -> String {
        self.format("Y-m-d")
    }

    /// Formats `Y`, `m`, `d` and backslash escapes using PHP date format tokens.
    ///
    /// ```
    /// use laravel_rust_sepa_xml_core::SepaDate;
    /// assert_eq!(SepaDate::from_ymd(2026, 1, 15)?.format("d.m.Y"), "15.01.2026");
    /// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
    /// ```
    pub fn format(self, pattern: &str) -> String {
        format_pattern(pattern, |token| self.date_token(token))
    }

    fn date_token(self, token: char) -> Option<String> {
        Some(match token {
            'Y' => format!("{:04}", self.year),
            'm' => format!("{:02}", self.month),
            'd' => format!("{:02}", self.day),
            _ => return None,
        })
    }

    // March-based Gregorian eras keep the leap-day correction at the end of each year.
    fn epoch_days(self) -> i64 {
        let month = i64::from(self.month);
        let year = i64::from(self.year) - i64::from(month <= 2);
        let era = year.div_euclid(400);
        let year_of_era = year.rem_euclid(400);
        let march_month = (month + 9) % 12;
        let day_of_year = (153 * march_month + 2) / 5 + i64::from(self.day) - 1;
        era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year - 719_468
    }

    fn from_epoch_days(days: i64) -> Result<Self, SepaError> {
        let shifted = days + 719_468;
        let era = shifted.div_euclid(146_097);
        let day_of_era = shifted.rem_euclid(146_097);
        let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
        let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
        let march_month = (5 * day_of_year + 2) / 153;
        let day = day_of_year - (153 * march_month + 2) / 5 + 1;
        let month = (march_month + 2) % 12 + 1;
        let year = year_of_era + era * 400 + i64::from(month <= 2);
        Self::from_ymd(
            u16::try_from(year).map_err(|_| SepaError::InvalidDate)?,
            month as u8,
            day as u8,
        )
    }
}

/// A creation timestamp with a UTC offset, corresponding to PHP group header date/time.
///
/// ```
/// use laravel_rust_sepa_xml_core::SepaDateTime;
/// assert_eq!(SepaDateTime::parse_rfc3339("2026-06-15T10:30:00Z")?.format_rfc3339(), "2026-06-15T10:30:00+00:00");
/// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SepaDateTime {
    date: SepaDate,
    hour: u8,
    minute: u8,
    second: u8,
    offset_minutes: i16,
    fraction: String,
}

impl SepaDateTime {
    /// Gets the current UTC creation timestamp with second precision.
    ///
    /// ```
    /// assert!(laravel_rust_sepa_xml_core::SepaDateTime::now_utc().format_rfc3339().ends_with("+00:00"));
    /// ```
    pub fn now_utc() -> Self {
        let now = unix_seconds();
        let seconds = now.rem_euclid(86_400);
        Self {
            date: SepaDate::from_epoch_days(now.div_euclid(86_400)).unwrap_or(SepaDate {
                year: 1970,
                month: 1,
                day: 1,
            }),
            hour: (seconds / 3600) as u8,
            minute: (seconds / 60 % 60) as u8,
            second: (seconds % 60) as u8,
            offset_minutes: 0,
            fraction: String::new(),
        }
    }

    /// Constructs a UTC creation timestamp from calendar and clock components.
    ///
    /// ```
    /// assert!(laravel_rust_sepa_xml_core::SepaDateTime::from_utc(2026, 6, 15, 10, 30, 0).is_ok());
    /// ```
    pub fn from_utc(
        year: u16,
        month: u8,
        day: u8,
        hour: u8,
        minute: u8,
        second: u8,
    ) -> Result<Self, SepaError> {
        let date = SepaDate::from_ymd(year, month, day).map_err(|_| SepaError::InvalidDateTime)?;
        Self::from_offset(date, hour, minute, second, 0)
    }

    /// Constructs a creation timestamp with a signed offset in minutes east of UTC.
    ///
    /// ```
    /// use laravel_rust_sepa_xml_core::{SepaDate, SepaDateTime};
    /// let date = SepaDate::from_ymd(2026, 6, 15)?;
    /// assert_eq!(SepaDateTime::from_offset(date, 10, 30, 0, 60)?.format("O"), "+0100");
    /// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
    /// ```
    pub fn from_offset(
        date: SepaDate,
        hour: u8,
        minute: u8,
        second: u8,
        offset_minutes: i16,
    ) -> Result<Self, SepaError> {
        if hour > 23 || minute > 59 || second > 59 || offset_minutes.unsigned_abs() > 1439 {
            return Err(SepaError::InvalidDateTime);
        }
        Ok(Self {
            date,
            hour,
            minute,
            second,
            offset_minutes,
            fraction: String::new(),
        })
    }

    /// Parses a creation timestamp with `Z` or a signed RFC 3339 offset.
    ///
    /// ```
    /// assert!(laravel_rust_sepa_xml_core::SepaDateTime::parse_rfc3339("2026-06-15T10:30:00+02:00").is_ok());
    /// ```
    pub fn parse_rfc3339(value: &str) -> Result<Self, SepaError> {
        let invalid = SepaError::InvalidDateTime;
        let date =
            SepaDate::parse_iso(value.get(..10).ok_or(invalid.clone())?).map_err(|_| invalid.clone())?;
        let Some([b'T' | b't', h1, h2, b':', m1, m2, b':', s1, s2, tail @ ..]) = value.as_bytes().get(10..)
        else {
            return Err(invalid);
        };
        let (fraction, offset) = if let Some(after_dot) = tail.strip_prefix(b".") {
            let count = after_dot.iter().take_while(|byte| byte.is_ascii_digit()).count();
            if count == 0 {
                return Err(invalid);
            }
            after_dot.split_at(count)
        } else {
            (&[][..], tail)
        };
        let offset_minutes = match offset {
            [b'Z' | b'z'] => 0,
            [sign @ (b'+' | b'-'), h1, h2, b':', m1, m2] => {
                let hours = digits(&[*h1, *h2]).filter(|x| *x < 24).ok_or(invalid.clone())?;
                let minutes = digits(&[*m1, *m2]).filter(|x| *x < 60).ok_or(invalid.clone())?;
                (hours * 60 + minutes) as i16 * if *sign == b'-' { -1 } else { 1 }
            }
            _ => return Err(invalid),
        };
        let mut stamp = Self::from_offset(
            date,
            digits(&[*h1, *h2]).ok_or(invalid.clone())? as u8,
            digits(&[*m1, *m2]).ok_or(invalid.clone())? as u8,
            digits(&[*s1, *s2]).ok_or(invalid.clone())? as u8,
            offset_minutes,
        )?;
        stamp.fraction = std::str::from_utf8(fraction).map_err(|_| invalid)?.to_owned();
        Ok(stamp)
    }

    /// Formats the creation timestamp with a colon-separated UTC offset.
    ///
    /// ```
    /// use laravel_rust_sepa_xml_core::SepaDateTime;
    /// assert_eq!(SepaDateTime::from_utc(2026, 6, 15, 10, 30, 0)?.format_rfc3339(), "2026-06-15T10:30:00+00:00");
    /// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
    /// ```
    pub fn format_rfc3339(&self) -> String {
        let mut result = self.format("Y-m-d\\TH:i:s");
        if !self.fraction.is_empty() {
            result.push('.');
            result.push_str(&self.fraction);
        }
        result.push_str(&self.offset(true));
        result
    }

    /// Formats PHP date tokens `YmdHisPOc` and backslash escapes.
    ///
    /// ```
    /// use laravel_rust_sepa_xml_core::SepaDateTime;
    /// assert_eq!(SepaDateTime::from_utc(2026, 6, 15, 10, 30, 0)?.format(r"Y-m-d\TH:i:s"), "2026-06-15T10:30:00");
    /// # Ok::<(), laravel_rust_sepa_xml_core::SepaError>(())
    /// ```
    pub fn format(&self, pattern: &str) -> String {
        format_pattern(pattern, |token| {
            Some(match token {
                'H' => format!("{:02}", self.hour),
                'i' => format!("{:02}", self.minute),
                's' => format!("{:02}", self.second),
                'P' => self.offset(true),
                'O' => self.offset(false),
                'c' => self.format("Y-m-d\\TH:i:sP"),
                _ => return self.date.date_token(token),
            })
        })
    }

    pub(crate) fn fraction_len(&self) -> usize {
        self.fraction.len()
    }

    fn offset(&self, colon: bool) -> String {
        let sign = if self.offset_minutes < 0 { '-' } else { '+' };
        let minutes = self.offset_minutes.unsigned_abs();
        let separator = if colon { ":" } else { "" };
        format!("{sign}{:02}{separator}{:02}", minutes / 60, minutes % 60)
    }
}

fn digits(bytes: &[u8]) -> Option<u16> {
    bytes.iter().try_fold(0u16, |n, &b| {
        b.is_ascii_digit().then(|| n * 10 + u16::from(b - b'0'))
    })
}

fn format_pattern(pattern: &str, token: impl Fn(char) -> Option<String>) -> String {
    let mut result = String::new();
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            result.push(chars.next().unwrap_or('\\'));
        } else if let Some(formatted) = token(c) {
            result.push_str(&formatted);
        } else {
            result.push(c);
        }
    }
    result
}

fn unix_seconds() -> i64 {
    match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => i64::try_from(duration.as_secs()).unwrap_or(i64::MAX),
        Err(error) => {
            let duration = error.duration();
            -i64::try_from(duration.as_secs()).unwrap_or(i64::MAX) - i64::from(duration.subsec_nanos() != 0)
        }
    }
}
