//! The morning briefing: the day, weather, meetings, unread mail and news. It
//! is put together here without a model, so mail and meetings never leave the
//! PC. For the weather only the name and place of the user's city are sent.

use std::{fs, path::PathBuf, sync::{LazyLock, Mutex}};

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{App, web};

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct City {
    pub name: String,
    pub latitude: f64,
    pub longitude: f64,
}

pub struct Home {
    path: PathBuf,
    city: Mutex<Option<City>>,
}

impl Home {
    pub fn open(path: PathBuf) -> Self {
        let city = fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok());
        Self { path, city: Mutex::new(city) }
    }

    pub fn city(&self) -> Option<City> {
        self.city.lock().unwrap().clone()
    }

    /// Looks up a city and keeps it.
    pub async fn set(&self, name: &str) -> Result<City, String> {
        let url = reqwest::Url::parse_with_params("https://geocoding-api.open-meteo.com/v1/search", [("name", name.trim()), ("count", "1"), ("language", "en")])
            .map_err(|e| e.to_string())?;
        let found: Value = serde_json::from_str(&web::raw(url.as_str()).await?).map_err(|_| "the weather service gave no answer".to_string())?;
        let place = &found["results"][0];
        let (Some(latitude), Some(longitude)) = (place["latitude"].as_f64(), place["longitude"].as_f64()) else {
            return Err(format!("I found no city called {name}."));
        };
        let city = City { name: place["name"].as_str().unwrap_or(name).into(), latitude, longitude };
        fs::write(&self.path, serde_json::to_vec(&city).unwrap_or_default()).map_err(|e| e.to_string())?;
        *self.city.lock().unwrap() = Some(city.clone());
        Ok(city)
    }
}

fn sky(code: i64) -> &'static str {
    match code {
        0 => "clear sky",
        1 | 2 => "some clouds",
        3 => "cloudy",
        45 | 48 => "fog",
        51..=57 => "light rain",
        61..=67 | 80..=82 => "rain",
        71..=77 | 85 | 86 => "snow",
        95..=99 => "thunderstorms",
        _ => "changing weather",
    }
}

fn weather_in_words(city: &str, data: &Value) -> Option<String> {
    let now = data["current"]["temperature_2m"].as_f64()?;
    let code = data["current"]["weather_code"].as_i64()?;
    let high = data["daily"]["temperature_2m_max"][0].as_f64()?;
    let rain = data["daily"]["precipitation_probability_max"][0].as_i64().unwrap_or(0);
    let rain = if rain >= 40 { format!(", with a {rain} percent chance of rain") } else { String::new() };
    Some(format!("In {city} it is {now:.0} degrees with {}, going up to {high:.0}{rain}.", sky(code)))
}

pub async fn weather(app: &App) -> Result<String, String> {
    let city = app.home.city().ok_or("Tell me your city once, such as \"my city is Hyderabad\", and I can tell you the weather.")?;
    let url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={:.2}&longitude={:.2}&current=temperature_2m,weather_code&daily=temperature_2m_max,precipitation_probability_max&timezone=auto&forecast_days=1",
        city.latitude, city.longitude
    );
    let data: Value = serde_json::from_str(&web::raw(&url).await?).map_err(|_| "The weather service gave no answer.".to_string())?;
    weather_in_words(&city.name, &data).ok_or_else(|| "The weather service gave no answer.".into())
}

/// The headlines in a news feed, without the newspaper's name.
fn headlines(feed: &str, most: usize) -> Vec<String> {
    static TITLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<item>.*?<title>(?:<!\[CDATA\[)?(.*?)(?:\]\]>)?</title>").unwrap());
    TITLE.captures_iter(feed)
        .map(|m| {
            let title = m[1].replace("&amp;", "&").replace("&#39;", "'").replace("&apos;", "'").replace("&quot;", "\"").replace("&lt;", "<").replace("&gt;", ">");
            title.rsplit_once(" - ").map_or(title.as_str(), |(t, _)| t).trim().trim_end_matches('.').to_string()
        })
        .filter(|t| !t.is_empty())
        .take(most)
        .collect()
}

pub async fn news() -> Result<String, String> {
    let feed = web::raw("https://news.google.com/rss?hl=en-IN&gl=IN&ceid=IN:en").await?;
    let all = headlines(&feed, 4);
    if all.is_empty() { Err("The news could not be read.".into()) } else { Ok(format!("In the news: {}.", all.join(". "))) }
}

/// Reads the calendar of today and the number of unread messages. Outlook has
/// to be open: starting it could ask the user things. Nothing is changed.
const OUTLOOK: &str = r#"
[Console]::OutputEncoding = [Text.Encoding]::UTF8
try { $o = [Runtime.InteropServices.Marshal]::GetActiveObject('Outlook.Application') } catch { 'CLOSED'; exit }
$s = $o.Session
try { 'UNREAD ' + $s.GetDefaultFolder(6).UnReadItemCount } catch {}
try {
  $all = $s.GetDefaultFolder(9).Items; $all.Sort('[Start]'); $all.IncludeRecurrences = $true
  $now = Get-Date; $end = $now.Date.AddDays(1)
  $f = "[End] > '" + $now.ToString('g') + "' AND [Start] < '" + $end.ToString('g') + "'"
  $n = 0; $i = $all.Find($f)
  while ($i -ne $null -and $n -lt 12) { if (-not $i.AllDayEvent) { 'MEETING ' + $i.Start.ToString('HH:mm') + ' ' + $i.Subject }; $n++; $i = $all.FindNext() }
} catch {}
"#;

fn outlook_in_words(said: &str) -> String {
    if said.trim().is_empty() || said.trim_start().starts_with("CLOSED") {
        return "Outlook is not open, so I left out meetings and mail.".into();
    }
    let unread = said.lines().find_map(|l| l.strip_prefix("UNREAD ")).and_then(|n| n.trim().parse::<u32>().ok());
    let meetings: Vec<String> = said.lines().filter_map(|l| l.strip_prefix("MEETING ")).filter_map(|l| {
        let (time, subject) = l.split_once(' ')?;
        let time = chrono::NaiveTime::parse_from_str(time, "%H:%M").ok()?;
        Some(format!("{} at {}", subject.trim(), crate::planner::clock_time(time)))
    }).collect();
    let mut words = match meetings.len() {
        0 => "You have no more meetings today.".to_string(),
        1 => format!("You have one meeting: {}.", meetings[0]),
        n => format!("You have {n} meetings: {}.", meetings.join(", ")),
    };
    match unread {
        Some(0) => words.push_str(" There is no unread mail."),
        Some(1) => words.push_str(" There is one unread mail."),
        Some(n) => words.push_str(&format!(" There are {n} unread mails.")),
        None => {}
    }
    words
}

pub async fn meetings() -> String {
    outlook_in_words(&crate::care::powershell(OUTLOOK).await.unwrap_or_default())
}

pub async fn compose(app: &App) -> String {
    let now = chrono::Local::now();
    use chrono::Timelike;
    let greeting = match now.hour() { 4..12 => "Good morning", 12..17 => "Good afternoon", _ => "Good evening" };
    let (weather, meetings, news) = tokio::join!(weather(app), meetings(), news());
    let today: Vec<String> = crate::planner::waiting(app).into_iter()
        .filter(|(at, job)| at.date_naive() == now.date_naive() && job["meta"]["kind"] == "reminder")
        .take(5)
        .map(|(at, job)| format!("{} at {}", job["text"].as_str().unwrap_or_default(), crate::planner::clock_time(at.time())))
        .collect();
    let mut parts = vec![format!("{greeting}. It is {}.", now.format("%A, %-d %B, %-I:%M %p")), weather.unwrap_or_else(|e| e), meetings];
    if !today.is_empty() {
        parts.push(format!("Reminders today: {}.", today.join(", ")));
    }
    parts.extend(app.offers.today());
    parts.push(news.unwrap_or_else(|_| "The news could not be read.".into()));
    parts.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn puts_it_into_words() {
        let data = json!({"current": {"temperature_2m": 24.3, "weather_code": 0}, "daily": {"temperature_2m_max": [29.6], "precipitation_probability_max": [60]}});
        assert_eq!(weather_in_words("Hyderabad", &data).unwrap(), "In Hyderabad it is 24 degrees with clear sky, going up to 30, with a 60 percent chance of rain.");
        assert_eq!(outlook_in_words("CLOSED"), "Outlook is not open, so I left out meetings and mail.");
        assert_eq!(outlook_in_words("UNREAD 3\r\nMEETING 11:00 Stand up\r\nMEETING 15:30 Review"), "You have 2 meetings: Stand up at 11 AM, Review at 3:30 PM. There are 3 unread mails.");
        let feed = "<title>Top</title><item><title>Fog in Delhi &amp; Agra - The Hindu</title></item><item><title>Two - B</title></item>";
        assert_eq!(headlines(feed, 1), ["Fog in Delhi & Agra"]);
    }
}
