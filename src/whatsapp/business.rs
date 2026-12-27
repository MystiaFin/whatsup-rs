use std::sync::Arc;

use chrono::NaiveTime;
use whatsapp_rust::wacore::iq::business::{BusinessHourMode, BusinessHoursConfig, BusinessProfile, DayOfWeek};
use whatsapp_rust::Client;

use super::people::read_id;

// what a business tells about itself, empty texts are left out
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Business {
    pub category: Option<String>,
    pub description: Option<String>,
    pub address: Option<String>,
    // "Monday" and "9:00 AM - 5:00 PM"
    pub hours: Vec<(String, String)>,
    pub email: Option<String>,
    pub websites: Vec<String>,
}

// none for everyone who is not a business
pub async fn load_business(client: Arc<Client>, id: String) -> Result<Option<Business>, String> {
    let person = read_id(&id)?;
    let profile = client
        .get_business_profile(&person)
        .await
        .map_err(|error| error.to_string())?;

    // some answers are there without anything in them
    Ok(profile.map(read_business).filter(|business| *business != Business::default()))
}

fn read_business(profile: BusinessProfile) -> Business {
    let some = |text: String| Some(String::from(text.trim())).filter(|text| !text.is_empty());
    let categories = profile.categories.into_iter().map(|category| category.name);
    let categories: Vec<String> = categories.filter_map(some).collect();
    let days = profile.business_hours.business_config.unwrap_or_default();

    Business {
        category: some(categories.join(", ")),
        description: some(profile.description),
        address: profile.address.and_then(some),
        hours: days.iter().filter_map(read_day).collect(),
        email: profile.email.and_then(some),
        websites: profile.website.into_iter().filter_map(some).collect(),
    }
}

fn read_day(day: &BusinessHoursConfig) -> Option<(String, String)> {
    let name = match day.day_of_week {
        DayOfWeek::Sunday => "Sunday",
        DayOfWeek::Monday => "Monday",
        DayOfWeek::Tuesday => "Tuesday",
        DayOfWeek::Wednesday => "Wednesday",
        DayOfWeek::Thursday => "Thursday",
        DayOfWeek::Friday => "Friday",
        DayOfWeek::Saturday => "Saturday",
        _ => return None,
    };
    let hours = match day.mode {
        BusinessHourMode::Open24H => String::from("Open 24 hours"),
        BusinessHourMode::AppointmentOnly => String::from("By appointment only"),
        BusinessHourMode::SpecificHours => {
            format!("{} - {}", clock(day.open_time?)?, clock(day.close_time?)?)
        }
        _ => return None,
    };

    Some((String::from(name), hours))
}

// from minutes since midnight, which comes at the end of the day too
fn clock(minutes: u32) -> Option<String> {
    let time = NaiveTime::from_num_seconds_from_midnight_opt(minutes % (24 * 60) * 60, 0)?;

    Some(time.format("%-I:%M %p").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_are_written_like_a_clock() {
        let open = BusinessHoursConfig::with_hours(
            DayOfWeek::Monday,
            BusinessHourMode::SpecificHours,
            9 * 60,
            17 * 60 + 30,
        );
        let unknown = BusinessHoursConfig::new(DayOfWeek::Friday, BusinessHourMode::Other("x".into()));

        assert_eq!(read_day(&open), Some(("Monday".into(), "9:00 AM - 5:30 PM".into())));
        assert_eq!(read_day(&unknown), None);
        assert_eq!(clock(24 * 60).as_deref(), Some("12:00 AM"));
    }
}
