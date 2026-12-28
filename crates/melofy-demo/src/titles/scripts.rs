//! Names in other scripts. Each language uses one safe grammatical pattern ("song of the rain"),
//! with the possessive form already written into the first list, so that every combination is
//! correct. Artists are groups ("River ensemble") and never persons.

use crate::rng::Rng;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Tongue {
    English,
    Hindi,
    Bengali,
    Tamil,
    Arabic,
    Japanese,
    Korean,
}

pub const OTHERS: [Tongue; 6] =
    [Tongue::Hindi, Tongue::Bengali, Tongue::Tamil, Tongue::Arabic, Tongue::Japanese, Tongue::Korean];

struct Language {
    /// First part of a title. For Arabic the owner stands last.
    owners: &'static [&'static str],
    owned: &'static [&'static str],
    owner_first: bool,
    /// Between the two parts.
    joint: &'static str,
    /// "x and y"
    and: &'static str,
    /// Plain nouns for single words, pairs and group names.
    nouns: &'static [&'static str],
    groups: &'static [&'static str],
    /// Between noun and group word.
    gap: &'static str,
}

/// In Hindi the possessive agrees with the thing owned, so it is part of `owned`.
const HINDI: Language = Language {
    owners: &["बारिश", "रात", "नदी", "शहर", "समुद्र", "चाँद", "धूप", "पहाड़", "खिड़की", "बादल", "आसमान"],
    owned: &[
        "का गीत",
        "की आवाज़",
        "की खुशबू",
        "की चिट्ठी",
        "का सफ़र",
        "का किनारा",
        "की रोशनी",
        "की कहानी",
        "का रास्ता",
        "का सपना",
        "की परछाईं",
    ],
    owner_first: true,
    joint: " ",
    and: " और ",
    nouns: &["बारिश", "रात", "नदी", "शहर", "समुद्र", "चाँद", "धूप", "पहाड़", "खिड़की", "बादल", "आसमान"],
    groups: &["मंडली", "टोली", "चौकड़ी"],
    gap: " ",
};

const BENGALI: Language = Language {
    owners: &["বৃষ্টির", "রাতের", "নদীর", "শহরের", "সমুদ্রের", "চাঁদের", "রোদের", "পাহাড়ের", "জানালার", "মেঘের", "আকাশের"],
    owned: &["গান", "শব্দ", "গন্ধ", "চিঠি", "পথ", "আলো", "গল্প", "ছায়া", "স্বপ্ন", "সুর"],
    owner_first: true,
    joint: " ",
    and: " ও ",
    nouns: &["বৃষ্টি", "রাত", "নদী", "শহর", "সমুদ্র", "চাঁদ", "রোদ", "পাহাড়", "জানালা", "মেঘ", "আকাশ"],
    groups: &["দল", "গোষ্ঠী", "আসর"],
    gap: " ",
};

const TAMIL: Language = Language {
    owners: &["மழையின்", "இரவின்", "நதியின்", "நகரத்தின்", "கடலின்", "நிலவின்", "மலையின்", "மேகத்தின்", "வானத்தின்", "காற்றின்"],
    owned: &["பாடல்", "ஒலி", "வாசம்", "கடிதம்", "பாதை", "ஒளி", "கதை", "நிழல்", "கனவு", "குரல்"],
    owner_first: true,
    joint: " ",
    and: ", ",
    nouns: &["மழை", "இரவு", "நதி", "நகரம்", "கடல்", "நிலவு", "மலை", "மேகம்", "வானம்", "காற்று"],
    groups: &["குழு", "இசைக்குழு", "கூட்டம்"],
    gap: " ",
};

const ARABIC: Language = Language {
    owners: &["المطر", "الليل", "النهر", "المدينة", "البحر", "القمر", "الجبل", "الغيم", "السماء", "الريح"],
    owned: &["أغنية", "صوت", "رائحة", "رسالة", "طريق", "ضوء", "حكاية", "ظل", "حلم", "نافذة"],
    owner_first: false,
    joint: " ",
    and: " و",
    nouns: &["مطر", "ليل", "نهر", "مدينة", "بحر", "قمر", "جبل", "غيم", "سماء", "ريح"],
    groups: &["فرقة", "رباعي", "ثلاثي"],
    gap: " ",
};

const JAPANESE: Language = Language {
    owners: &["雨", "夜", "川", "街", "海", "月", "山", "窓", "雲", "空", "風", "灯台", "駅"],
    owned: &["歌", "音", "匂い", "手紙", "道", "灯り", "物語", "影", "夢", "地図"],
    owner_first: true,
    joint: "の",
    and: "と",
    nouns: &["雨", "夜", "川", "街", "海", "月", "山", "窓", "雲", "空", "風", "灯台", "駅"],
    groups: &["楽団", "合奏団", "三重奏団"],
    gap: "の",
};

const KOREAN: Language = Language {
    owners: &["비의", "밤의", "강의", "도시의", "바다의", "달의", "산의", "창문의", "구름의", "하늘의", "바람의"],
    owned: &["노래", "소리", "향기", "편지", "길", "빛", "이야기", "그림자", "꿈", "지도"],
    owner_first: true,
    joint: " ",
    and: ", ",
    nouns: &["비", "밤", "강", "도시", "바다", "달", "산", "창문", "구름", "하늘", "바람"],
    groups: &["악단", "밴드", "합주단"],
    gap: " ",
};

fn language(tongue: Tongue) -> Option<&'static Language> {
    Some(match tongue {
        Tongue::English => return None,
        Tongue::Hindi => &HINDI,
        Tongue::Bengali => &BENGALI,
        Tongue::Tamil => &TAMIL,
        Tongue::Arabic => &ARABIC,
        Tongue::Japanese => &JAPANESE,
        Tongue::Korean => &KOREAN,
    })
}

/// Writes a title; nothing for English, which has its own patterns.
pub fn title(tongue: Tongue, rng: &mut Rng, out: &mut String) {
    let Some(l) = language(tongue) else { return };
    match rng.below(10) {
        0 => out.push_str(rng.pick(l.nouns)),
        1 | 2 => {
            super::two(rng, l.nouns, l.and, out);
        }
        _ => {
            let (owner, owned) = (rng.pick(l.owners), rng.pick(l.owned));
            let (first, second) = if l.owner_first { (owner, owned) } else { (owned, owner) };
            out.push_str(first);
            out.push_str(l.joint);
            out.push_str(second);
        }
    }
}

pub fn group(tongue: Tongue, rng: &mut Rng, out: &mut String) {
    let Some(l) = language(tongue) else { return };
    let kind = rng.pick(l.groups);
    if l.owner_first {
        out.push_str(rng.pick(l.nouns));
        out.push_str(l.gap);
        out.push_str(kind);
    } else {
        out.push_str(kind);
        out.push_str(l.gap);
        out.push_str(rng.pick(l.owners));
    }
}
