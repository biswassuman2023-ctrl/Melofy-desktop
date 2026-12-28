//! Words and numbers as the window writes them.

use std::time::Duration;

use melofy_api::{Notice, Problem, Repeat, Sort};

pub fn clock(time: Duration) -> String {
    let seconds = time.as_secs();
    if seconds >= 3600 {
        format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
    } else {
        format!("{}:{:02}", seconds / 60, seconds % 60)
    }
}

/// The same for a list, where zero means "unknown".
pub fn length(time: Duration) -> slint::SharedString {
    if time.is_zero() { "".into() } else { clock(time).into() }
}

/// "1 h 31 min"
pub fn duration(time: Duration) -> String {
    let minutes = (time.as_secs() + 30) / 60;
    if minutes >= 60 { format!("{} h {} min", minutes / 60, minutes % 60) } else { format!("{} min", minutes.max(1)) }
}

pub fn greeting(hour: u16) -> &'static str {
    match hour {
        5..12 => "Good morning",
        12..18 => "Good afternoon",
        _ => "Good evening",
    }
}

/// "50,000 songs", "1 album"
pub fn count(number: usize, one: &str, many: &str) -> String {
    let digits = number.to_string();
    let mut grouped = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    format!("{grouped} {}", if number == 1 { one } else { many })
}

pub fn sort(sort: Sort) -> &'static str {
    match sort {
        Sort::RecentlyAdded => "Recently added",
        Sort::Title => "By title",
        Sort::Artist => "By artist",
        Sort::Year => "By year",
    }
}

pub fn repeat(repeat: Repeat) -> &'static str {
    match repeat {
        Repeat::Off => "Repeat off",
        Repeat::All => "Repeat the queue",
        Repeat::One => "Repeat this song",
    }
}

/// Nothing for zero, which means "unknown".
pub fn number(number: u16) -> slint::SharedString {
    if number == 0 { "".into() } else { slint::format!("{}", number) }
}

/// At most `most` characters, with a sign that something is missing.
pub fn shortened(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.into();
    }
    text.chars().take(most.saturating_sub(1)).chain(['…']).collect()
}

pub fn notice(notice: &Notice) -> String {
    let song = notice.song.as_deref().unwrap_or("This song");
    match notice.problem {
        Problem::NotFound => format!("{song} has moved or was deleted."),
        Problem::NoAccess => format!("Windows does not allow Melofy to read {song}."),
        Problem::NeedsSignIn => format!("YouTube plays {song} only with an account."),
        Problem::NotPermitted => format!("{song} may not be played here."),
        Problem::Busy => "YouTube Music asks for a pause. Try again in ten minutes.".into(),
        Problem::Withheld => "YouTube is cutting songs off after about a minute. Your queue is kept.".into(),
        Problem::Offline => format!("{song} is on a server that cannot be reached now."),
        Problem::Unsupported => format!("Melofy cannot play the format of {song}."),
        Problem::Damaged => format!("The file of {song} is damaged."),
        Problem::CutOff => format!("{song} ended early. The file is not complete."),
        Problem::DemoOnly => "This is a silent entry of the demo library.".into(),
        Problem::OutputLost => "The sound device is gone. Playback waits.".into(),
    }
}

/// Why an online list stays empty.
pub fn list_problem(problem: Problem, service: &str) -> String {
    match problem {
        Problem::Offline => format!("{service} cannot be reached. Is this computer online?"),
        Problem::Busy => format!("{service} asks for a pause. Try again in a few minutes."),
        Problem::NeedsSignIn | Problem::NotPermitted => format!("{service} shows this only with an account."),
        Problem::NotFound => format!("{service} no longer has this."),
        _ => format!("{service} answered something that Melofy does not understand."),
    }
}

/// Whether the text starts from the right: decided by its first letter with a direction.
pub fn right_to_left(text: &str) -> bool {
    text.chars()
        .find(|c| c.is_alphabetic())
        .is_some_and(|c| matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert_eq!(clock(Duration::from_millis(80_900)), "1:20");
        assert_eq!(clock(Duration::from_secs(3_661)), "1:01:01");
        assert_eq!(length(Duration::ZERO), "");
        assert_eq!(duration(Duration::from_secs(5_460)), "1 h 31 min");
        assert_eq!(duration(Duration::from_secs(20)), "1 min");
    }

    #[test]
    fn counts() {
        assert_eq!(count(1, "song", "songs"), "1 song");
        assert_eq!(count(50_000, "song", "songs"), "50,000 songs");
        assert_eq!(count(1_234_567, "song", "songs"), "1,234,567 songs");
    }

    #[test]
    fn direction() {
        assert!(right_to_left("«مرحبا» hello"));
        assert!(!right_to_left("hello مرحبا"));
        assert!(!right_to_left("1984"));
    }
}
