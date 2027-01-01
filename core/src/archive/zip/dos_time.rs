use crate::archive::entry::Timestamp;

const SECONDS_PER_DAY: i64 = 86_400;

pub(crate) fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year - era * 400;
    let month = i64::from(month);
    let day_of_year = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = (day_of_year - (153 * shifted_month + 2) / 5 + 1) as u32;
    let month = if shifted_month < 10 {
        shifted_month + 3
    } else {
        shifted_month - 9
    } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

pub(crate) const DOS_EPOCH: i64 = 315_532_800;

pub(crate) fn dos_range() -> (i64, i64) {
    (
        DOS_EPOCH,
        days_from_civil(2107, 12, 31) * SECONDS_PER_DAY + SECONDS_PER_DAY - 2,
    )
}

pub(crate) fn from_dos(date: u16, time: u16) -> Option<Timestamp> {
    let month = u32::from((date >> 5) & 0x0f);
    let day = u32::from(date & 0x1f);
    let hour = i64::from(time >> 11);
    let minute = i64::from((time >> 5) & 0x3f);
    let second = i64::from(time & 0x1f) * 2;
    if !(1..=12).contains(&month) || day == 0 || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let days = days_from_civil(1980 + i64::from(date >> 9), month, day);
    Some(Timestamp {
        seconds: days * SECONDS_PER_DAY + hour * 3600 + minute * 60 + second,
        nanos: 0,
    })
}

pub(crate) fn to_dos(time: Option<Timestamp>) -> (u16, u16) {
    let Some(time) = time else {
        return (0x21, 0);
    };
    let (low, high) = dos_range();
    let seconds = time.seconds.clamp(low, high);
    let (year, month, day) = civil_from_days(seconds.div_euclid(SECONDS_PER_DAY));
    let of_day = seconds.rem_euclid(SECONDS_PER_DAY);
    let date = ((year - 1980) as u16) << 9 | (month as u16) << 5 | day as u16;
    let time = ((of_day / 3600) as u16) << 11
        | (((of_day / 60) % 60) as u16) << 5
        | ((of_day % 60) / 2) as u16;
    (date, time)
}
