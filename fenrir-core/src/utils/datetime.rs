use jiff::{Timestamp, ZonedDateTime, tz::TimeZone};

pub fn get_current_datetime() -> String {
  let now = ZonedDateTime::now();
  let datetime = now.strftime("%Y-%m-%d %H:%M:%S");
  let day = now.strftime("%A");
  return format!("Current date: {datetime} ({day})\n");
}

pub fn format_timestamp(timestamp: i64) -> String {
  let Ok(timestamp) = Timestamp::from_second(timestamp) else {
    return String::new();
  };
  let datetime = timestamp.to_zoned_datetime(TimeZone::system());
  return datetime.strftime("%Y-%m-%d %H:%M").to_string();
}

pub fn format_compact_timestamp(timestamp: i64) -> String {
  let now = Timestamp::now().as_second();
  return format_compact_timestamp_at(timestamp, now);
}

pub fn format_compact_timestamp_at(timestamp: i64, now: i64) -> String {
  let Ok(timestamp) = Timestamp::from_second(timestamp) else {
    return String::new();
  };
  let Ok(now) = Timestamp::from_second(now) else {
    return format_timestamp(timestamp.as_second());
  };
  return format_compact_timestamp_in(timestamp, now, TimeZone::system());
}

fn format_compact_timestamp_in(
  timestamp: Timestamp,
  now: Timestamp,
  timezone: TimeZone,
) -> String {
  let datetime = timestamp.to_zoned_datetime(timezone.clone());
  let now = now.to_zoned_datetime(timezone);
  if datetime.date() == now.date() {
    return datetime.strftime("%H:%M").to_string();
  }
  if let Ok(yesterday) = now.date().yesterday()
    && datetime.date() == yesterday
  {
    return "Yesterday".to_string();
  }
  if datetime.year() == now.year() {
    return datetime.strftime("%b %-d").to_string();
  }
  return datetime.strftime("%Y-%m-%d").to_string();
}
