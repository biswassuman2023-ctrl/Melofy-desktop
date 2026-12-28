//! Word lists for the English names. Everyday things and places, so that combinations sound like
//! somebody meant them.

pub const ADJECTIVES: &[&str] = &[
    "Amber", "Borrowed", "Broken", "Careful", "Clockwork", "Cobalt", "Copper", "Crooked", "Distant",
    "Double", "Drowsy", "Dusty", "Early", "Electric", "Empty", "Faded", "Familiar", "Feather", "Folded",
    "Foreign", "Forgotten", "Frozen", "Gentle", "Gilded", "Half-Open", "Hidden", "Hollow", "Honest",
    "Idle", "Inland", "Invisible", "Ivory", "Kind", "Late", "Lazy", "Little", "Lonely", "Lost",
    "Loud", "Lucky", "Magnetic", "Marble", "Minor", "Missing", "Muddy", "Narrow", "Northern", "Odd",
    "Old", "Open", "Painted", "Pale", "Paper", "Patient", "Plain", "Polite", "Quiet", "Restless",
    "Rusty", "Second", "Secret", "Shallow", "Silver", "Simple", "Slow", "Small", "Soft", "Southern",
    "Spare", "Steady", "Stubborn", "Sudden", "Summer", "Tender", "Thin", "Tidal", "Tin", "Tired",
    "Unfinished", "Upside-Down", "Velvet", "Warm", "Weekday", "Wide", "Wild", "Winter", "Wooden",
    "Wrong", "Yellow", "Young",
];

pub const NOUNS: &[&str] = &[
    "Accordion", "Afternoon", "Almanac", "Anchor", "Antenna", "Apricot", "Arcade", "Atlas", "Attic",
    "Avenue", "Balcony", "Ballroom", "Basement", "Bicycle", "Blanket", "Blueprint", "Bonfire",
    "Boulevard", "Bridge", "Calendar", "Canal", "Candle", "Caravan", "Carousel", "Cartwheel",
    "Cathedral", "Ceiling", "Cinema", "Circuit", "Clockface", "Coastline", "Comet", "Compass",
    "Corridor", "Cottage", "Courtyard", "Crossing", "Curtain", "Daylight", "Desert", "Detour",
    "Doorbell", "Driftwood", "Echo", "Elevator", "Engine", "Envelope", "Estuary", "Evening",
    "Factory", "Fairground", "Fence", "Ferry", "Firefly", "Fountain", "Garden", "Glacier", "Gravity",
    "Greenhouse", "Harbour", "Harvest", "Hillside", "Holiday", "Horizon", "Hotel", "Hourglass",
    "Island", "Jacket", "Junction", "Kettle", "Kitchen", "Ladder", "Lagoon", "Lamp", "Landing",
    "Lantern", "Laundry", "Library", "Lighthouse", "Machine", "Magnet", "Map", "Marigold", "Market",
    "Meadow", "Metronome", "Mirror", "Monsoon", "Moon", "Motel", "Museum", "Needle", "Newspaper",
    "Notebook", "Observatory", "Ocean", "Orchard", "Paperweight", "Parachute", "Parade", "Passport",
    "Pavement", "Pendulum", "Pier", "Planet", "Platform", "Pocket", "Postcard", "Quarry", "Radiator",
    "Railway", "Receiver", "Reservoir", "River", "Rooftop", "Sailor", "Satellite", "Seashell",
    "Shadow", "Signal", "Skylight", "Snowfall", "Staircase", "Station", "Suitcase", "Sundial",
    "Swimmer", "Tangerine", "Telegram", "Telescope", "Theatre", "Thunder", "Timetable", "Tunnel",
    "Turnstile", "Typewriter", "Umbrella", "Valley", "Veranda", "Viaduct", "Village", "Vineyard",
    "Violet", "Wallpaper", "Waterfall", "Weather", "Whistle", "Willow", "Window", "Windmill",
    "Workshop", "Yard",
];

pub const PLURALS: &[&str] = &[
    "Acrobats", "Afternoons", "Antennas", "Apples", "Balconies", "Bicycles", "Birds", "Boats",
    "Bridges", "Buttons", "Candles", "Chairs", "Chimneys", "Clouds", "Coins", "Comets", "Corners",
    "Doors", "Engines", "Envelopes", "Ferries", "Fires", "Flags", "Foxes", "Gardens", "Ghosts",
    "Hammers", "Hills", "Horses", "Islands", "Keys", "Kites", "Ladders", "Lamps", "Lemons",
    "Letters", "Lighthouses", "Magpies", "Maps", "Matches", "Mirrors", "Moths", "Oceans", "Oranges",
    "Owls", "Parachutes", "Pianos", "Planets", "Postcards", "Rivers", "Rooms", "Rumours", "Sailors",
    "Shadows", "Shoes", "Signals", "Sparrows", "Stairs", "Strangers", "Streets", "Suitcases",
    "Swimmers", "Tides", "Towers", "Trains", "Umbrellas", "Whales", "Windows", "Winters",
];

pub const NUMBERS: &[&str] = &[
    "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine", "Eleven", "Twelve", "Thirteen",
    "Seventeen", "Nineteen", "Twenty-One", "Forty", "A Hundred", "Ten Thousand", "All the", "No More",
    "Several", "Half the",
];

pub const PLACES: &[&str] = &[
    "after the Rain", "along the Canal", "at Closing Time", "at Low Water", "at the End of the Pier",
    "before Breakfast", "behind the Cinema", "below the Bridge", "between Two Stations", "by the Weir",
    "for the Last Train", "from the Fourth Floor", "from the Other Side", "in a Borrowed Coat",
    "in a Parked Car", "in Slow Motion", "in the Back Row", "in the Next Room", "in the Stairwell",
    "near the Border", "next to the Radiator", "off the Coast", "on a Tuesday", "on Mute",
    "on Platform Nine", "on the Landing", "on the Night Shift", "on the Windowsill", "out of Season",
    "over the Valley", "past the Lighthouse", "under Glass", "under the Viaduct",
    "under the Floorboards", "until Morning", "with the Lights Off", "without a Map",
    "without Subtitles",
];

pub const PEOPLE: &[&str] = &[
    "Baker", "Beekeeper", "Bus Driver", "Cartographer", "Clockmaker", "Diver", "Electrician",
    "Gardener", "Ghost", "Glassblower", "Gravedigger", "Housesitter", "Lighthouse Keeper",
    "Locksmith", "Neighbour", "Night Nurse", "Pilot", "Piano Tuner", "Postman", "Sleepwalker",
    "Stranger", "Tailor", "Ticket Inspector", "Understudy", "Weatherman",
];

pub const SUBJECTS: &[&str] = &[
    "I", "We", "You", "They", "Nobody", "Somebody", "My Brother", "Your Sister", "The Neighbours",
    "The Band",
];

/// Past tense, so that they fit every subject.
pub const DEEDS: &[&str] = &[
    "Left the Kettle On", "Forgot the Second Verse", "Painted the Ceiling Blue", "Slept Through the Storm",
    "Missed the Turning", "Learned to Whistle", "Moved the Piano Again", "Kept the Receipt",
    "Counted the Windows", "Walked Home Backwards", "Never Liked That Song", "Took the Long Way Round",
    "Answered the Wrong Phone", "Borrowed Your Bicycle", "Said It Would Snow", "Turned the Radio Down",
    "Named the River Twice", "Waited for the Tide", "Lost the Address", "Danced in the Car Park",
    "Swam to the Island", "Broke the Good Umbrella", "Saw the Lights Change", "Got Off One Stop Early",
    "Buried the Compass", "Wrote It on the Wall", "Watched the Harbour Freeze", "Stayed for the Credits",
    "Fed the Neighbour’s Cat", "Stole a Little Time", "Held the Ladder", "Kept the Window Open",
];

pub const DOINGS: &[&str] = &[
    "Building", "Burning", "Carrying", "Catching", "Chasing", "Closing", "Counting", "Crossing",
    "Drawing", "Finding", "Folding", "Following", "Forgetting", "Leaving", "Lighting", "Listening to",
    "Losing", "Mending", "Naming", "Painting", "Passing", "Reading", "Repairing", "Sleeping by",
    "Tracing", "Turning", "Waiting for", "Walking to", "Watching", "Winding",
];

pub const HAPPENINGS: &[&str] = &[
    "Answers", "Bends", "Breathes", "Comes Back", "Disappears", "Falls Asleep", "Forgives", "Hums",
    "Knows", "Leans In", "Listens", "Moves", "Opens", "Remembers", "Sings Back", "Slows Down", "Turns",
    "Waits", "Wakes Up", "Was Here",
];

pub const TIMES: &[&str] = &[
    "Monday", "Tuesday", "Wednesday", "Thursday", "Sunday Night", "January", "February", "April",
    "August", "October", "November", "Noon", "Five to Midnight", "4 a.m.", "6:15", "22:40", "Last Winter",
    "Next Summer", "1974", "Yesterday",
];

pub const ENDINGS: &[&str] = &[
    " (Reprise)", " (Demo)", " (Acoustic)", " (Alternate Take)", ", Pt. 1", ", Pt. 2", ", Pt. III",
    " (Interlude)", " (Live in the Kitchen)", " (Live at the Old Ferry Terminal)", " (Slow Version)",
    " (Night Mix)", " (Instrumental)", " (Rehearsal Tape, Side B)",
];

pub const EMOJI: &[&str] = &[
    "🌙", "🌊", "☀️", "🔥", "🍋", "🌧️", "✨", "🚲", "🐦", "🪩", "💌", "🌵", "👩‍🚀", "🫖", "❤️‍🩹",
];

pub const LONG_STARTS: &[&str] = &[
    "Everything I Meant to Tell You", "A Short List of Reasons to Stay", "Notes Towards an Apology",
    "The Night the Whole Street Lost Its Power", "What the Piano Tuner Heard", "Instructions for the Next Tenant",
    "All the Songs We Never Finished", "The Unlikely Story of a Borrowed Suitcase",
    "Seventeen Ways to Fold the Same Map", "A Conversation Between Two Lighthouses",
];

pub const LONG_MIDDLES: &[&str] = &[
    " on the Last Train out of the Harbour", " Before the Weather Turned for Good",
    " While the Kettle Was Still Singing", " in the Winter When Nobody Could Sleep",
    " as Told by the Neighbour’s Patient Dog", " During the Longest Summer on Record",
    " Somewhere Between the Bakery and the Sea",
];

pub const LONG_ENDS: &[&str] = &[
    ", but Wrote on the Back of a Parking Ticket Instead", ", and Why the Radio Was Never Turned Off Again",
    " (or, How to Leave a Room Without Closing the Door)", ", with an Epilogue for Broken Accordion and Rain",
    ", and Other Things That Seemed Important at the Time", ", Until Somebody Finally Opened a Window",
];

pub const FIRST_NAMES: &[&str] = &[
    "Ada", "Aino", "Anselm", "Beatriz", "Bram", "Carys", "Casimir", "Delphine", "Edda", "Eluned",
    "Emeka", "Fenna", "Florin", "Greta", "Hanneke", "Idris", "Ilse", "Ingrid", "Iris", "Jarek", "Jonna",
    "Kaisa", "Katalin", "Lazlo", "Leocadia", "Linus", "Lorcan", "Maren", "Matteus", "Mirela", "Nils",
    "Noor", "Odile", "Oskar", "Petra", "Quentin", "Rasmus", "Renske", "Rosalind", "Saoirse", "Silvan",
    "Sunniva", "Tadeo", "Tilda", "Ulla", "Valentin", "Wendela", "Xenia", "Yara", "Zoltan",
];

/// Rare or invented family names, to stay away from real musicians.
pub const LAST_NAMES: &[&str] = &[
    "Abelvik", "Arrowen", "Askeby", "Birkholt", "Brackwater", "Brandreth", "Callowin", "Carrowmere",
    "Corvane", "Dahlquive", "Drummel", "Eastlake", "Elverdal", "Farrowby", "Fenwright", "Galbrun",
    "Glasswell", "Grauwen", "Halloran-Pike", "Harkavy", "Hollin", "Idlewood", "Jorvinen", "Kestrelle",
    "Kjellgaard", "Lindqvarn", "Lockridge", "Marchetta", "Merrowen", "Mistral", "Nethercott", "Norrland",
    "Oakhampton", "Olverson", "Ostrova", "Pellworth", "Penhallick", "Quillane", "Ravnsborg", "Rookhope",
    "Saltmarsh", "Sandoverre", "Silversund", "Skarrow", "Stellwagen", "Tarnowell", "Thistlewood",
    "Umberfield", "Vasklund", "Verhoeve", "Wetherlam", "Winterbourne", "Yarrowden", "Zandvliet",
];

pub const ENSEMBLES: &[&str] = &[
    "Trio", "Quartet", "Quintet", "Ensemble", "Orchestra", "Collective", "Sextet", "Duo", "Big Band",
];
