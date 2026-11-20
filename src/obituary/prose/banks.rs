//! The bricks: every sentence the obituary writer can say, grouped by what it is for.
//!
//! A bank is a list of interchangeable variants for one slot. Variants contain
//! `{placeholders}` that the composer fills from the facts; the full list of placeholders is
//! `compose::KNOWN_KEYS`, and a test renders every variant of every bank against a rich fact
//! set. The humour is aimed at code, never at people: authors appear only as the ones who
//! wrote and deleted things, with affection.
//!
//! To add variants, append to a bank. Adding variants changes which variant the *same*
//! death gets, so snapshot tests will ask to be reviewed; adding a *bank* does not disturb
//! the choices of any other bank (see `picker`).

/// Declares banks and a registry of all of them, so tests can check every variant.
macro_rules! banks {
    ($( $(#[$doc:meta])* $name:ident = [ $($line:expr),+ $(,)? ]; )+) => {
        $( $(#[$doc])* pub(super) const $name: &[&str] = &[ $($line),+ ]; )+

        /// Every bank, by name (for the tests that check them all).
        #[cfg(test)]
        pub(super) const ALL: &[(&str, &[&str])] = &[ $( (stringify!($name), $name) ),+ ];
    };
}

banks! {
    // --- the masthead ----------------------------------------------------------------

    /// The line above the name. "IN LOVING MEMORY OF" is favoured by the composer.
    BANNERS = [
        "IN LOVING MEMORY OF",
        "REQUIESCAT IN PACE",
        "GONE BUT NOT FORGOTTEN",
        "IN FOND REMEMBRANCE OF",
        "WITH HEAVY HEARTS WE ANNOUNCE THE PASSING OF",
        "THE REPOSITORY MOURNS",
        "HERE LIES",
        "DEPARTED THIS CODEBASE",
        "A FINAL COMMIT FOR",
        "FAREWELL, DEAR",
    ];

    // --- the passing -----------------------------------------------------------------

    /// How it died, in general. Always eligible.
    DIED_ANY = [
        "passed away peacefully",
        "passed away",
        "departed this codebase",
        "slipped away quietly",
        "breathed its last",
        "went to its rest",
        "left us",
        "entered the great beyond",
        "fell out of scope",
        "went out of scope for good",
        "exited with status 0",
        "shuffled off this mortal stack",
        "returned to the void",
    ];

    /// How it died when it was under a week old.
    DIED_YOUNG = [
        "was taken from us far too soon",
        "was cut down in its prime",
        "barely had time to be called",
        "left us before it could find its feet",
        "was taken in the bloom of its youth",
        "was gone before anyone had learned its name",
    ];

    /// How it died after three years or more.
    DIED_OLD = [
        "passed away peacefully full of years",
        "died at a ripe old age",
        "retired from this life after a long and distinguished career",
        "departed without a word of complaint",
        "passed away in the fullness of time",
        "slipped away having outlived most of the team",
    ];

    /// How it died after many modifications.
    DIED_TROUBLED = [
        "passed away after a long and turbulent illness",
        "finally found peace after endless edits",
        "was laid low at last by the sum of its commits",
        "succumbed to an accumulation of changes",
        "gave up at last after more edits than anyone could count",
    ];

    DIED_WIP = [
        "was lost in a tragic workplace accident",
        "met an untimely end in a work-in-progress commit",
        "fell victim to an unfinished thought",
        "died suddenly mid-sentence",
    ];

    DIED_REVERT = [
        "was un-born by a revert",
        "was undone in every sense",
        "was rolled back out of existence",
        "was reverted out of its own timeline",
    ];

    DIED_DEADCODE = [
        "died quietly while nobody was calling",
        "faded away unnoticed and uncalled",
        "died of loneliness",
        "passed away alone with no caller at its side",
    ];

    DIED_FIX = [
        "fell in the line of duty",
        "gave its life so that a bug might be fixed",
        "was lost in a heroic effort to fix something",
        "died on the job",
    ];

    DIED_PERF = [
        "was outrun by a faster successor",
        "was optimized into oblivion",
        "lost a race it did not know it was running",
        "was retired in favour of a quicker model",
    ];

    DIED_REFACTORING = [
        "died of a perfectly natural refactoring",
        "was refactored out of existence",
        "was dissolved with love into something cleaner",
        "passed away in the course of a routine refactoring",
    ];

    DIED_DEMOLITION = [
        "was lost when its home was demolished",
        "went down with the house",
        "died when the walls came down around it",
        "was buried in the rubble of its own file",
    ];

    DIED_EXTINCTION = [
        "was one of many to fall that day",
        "perished in the great clearing",
        "was swept away in an extinction event",
        "vanished along with its entire neighbourhood",
    ];

    /// The full passing sentence. Placeholders: `name`, `died`, `when`, `when_cap`, `age`, `survived`.
    PASSING_FRAMES = [
        "{name} {died} {when}, at the age of {age}{survived}.",
        "{when_cap}, {name} {died}, at the age of {age}{survived}.",
        "{name} {died} {when}. It was {age} old{survived}.",
        "After {age} in this codebase{survived}, {name} {died} {when}.",
        "We are sorry to report that {name} {died} {when}, aged {age}{survived}.",
        "{name}, beloved by its callers and tolerated by its linters, {died} {when}, aged {age}{survived}.",
        "{name}, {age} old{survived}, {died} {when}.",
        "Following {age} of service{survived}, {name} {died} {when}.",
        "{when_cap}, the codebase lost {name}, which {died}, aged {age}{survived}.",
        "{name} has left us. It {died} {when}, aged {age}{survived}.",
    ];

    /// When, by time of day. Placeholder: weekday.
    WHEN_SMALL_HOURS = [
        "in the small hours of a {weekday}",
        "at an hour when only compilers and the guilty are awake, on a {weekday}",
        "in the dead of night, on a {weekday}",
        "long after midnight on a {weekday}",
    ];

    WHEN_EARLY_MORNING = [
        "early on a {weekday} morning",
        "at dawn on a {weekday}",
        "before the coffee had kicked in, on a {weekday}",
        "on a {weekday} morning, before stand-up",
    ];

    WHEN_MORNING = [
        "on a {weekday} morning",
        "on a {weekday} morning, shortly after the first coffee",
        "mid-morning on a {weekday}",
        "on a {weekday} morning, between meetings",
    ];

    WHEN_LUNCHTIME = [
        "around lunchtime on a {weekday}",
        "just before lunch on a {weekday}",
        "at midday on a {weekday}",
        "over a {weekday} lunch break",
    ];

    WHEN_AFTERNOON = [
        "on a {weekday} afternoon",
        "on a quiet {weekday} afternoon",
        "shortly after lunch on a {weekday}",
        "during the post-lunch dip on a {weekday}",
    ];

    WHEN_LATE_AFTERNOON = [
        "late on a {weekday} afternoon",
        "as the {weekday} afternoon wound down",
        "shortly before the end of the working day on a {weekday}",
        "on a {weekday}, right before going-home time",
    ];

    WHEN_EVENING = [
        "on a {weekday} evening",
        "on a {weekday} evening, long after the office had emptied",
        "as a {weekday} evening drew on",
        "on a {weekday} evening, with dinner going cold",
    ];

    WHEN_LATE_NIGHT = [
        "late on a {weekday} night",
        "late on a {weekday} evening, when all sensible people were asleep",
        "just before midnight on a {weekday}",
        "at a very late hour on a {weekday}",
    ];

    /// Extra "when" variants that apply on a Friday.
    WHEN_FRIDAY = [
        "on a Friday, which is famously no day to deploy",
        "on a Friday, in defiance of every best practice",
        "on a Friday, because of course it was a Friday",
        "on a Friday, the day when every deploy is a dare",
        "on a Friday, with the weekend one merge conflict away",
    ];

    /// Extra "when" variants that apply on a weekend. Placeholder: weekday.
    WHEN_WEEKEND = [
        "on a {weekday}, when nobody should have been working",
        "on a {weekday}, proving that somebody was working",
        "on a {weekday}, a day of rest for everybody but its maintainer",
        "on a {weekday}, when the office was empty and the editor was not",
        "on a {weekday}, while everyone else was out living",
    ];

    SPECIAL_NEW_YEARS_DAY = [
        "on New Year's Day",
        "on New Year's Day with a hangover and a text editor",
    ];
    SPECIAL_VALENTINES_DAY = [
        "on Valentine's Day of all days",
        "on Valentine's Day without so much as a card",
    ];
    SPECIAL_PI_DAY = [
        "on Pi Day (3/14)",
        "on Pi Day at an irrational hour",
    ];
    SPECIAL_APRIL_FOOLS = [
        "on April Fools' Day (we are told this is not a joke)",
        "on the first of April (a second source is advised)",
    ];
    SPECIAL_STAR_WARS_DAY = [
        "on May the Fourth (may the force be with its successors)",
        "on May the Fourth (a fine day for the dark side of the diff)",
    ];
    SPECIAL_TOWEL_DAY = [
        "on Towel Day (do not panic)",
        "on Towel Day with its towel at the ready",
    ];
    SPECIAL_PROGRAMMERS_DAY = [
        "on Programmers' Day (the 256th day of the year)",
        "on Programmers' Day of all days",
    ];
    SPECIAL_HALLOWEEN = [
        "on Halloween (the one night a ghost would not have looked out of place)",
        "on Halloween appropriately",
    ];
    SPECIAL_CHRISTMAS_EVE = [
        "on Christmas Eve instead of wrapping presents",
        "on Christmas Eve while everyone else was already on holiday",
    ];
    SPECIAL_CHRISTMAS_DAY = [
        "on Christmas Day when it should have been resting",
        "on Christmas Day with the dedication of the very bored",
    ];
    SPECIAL_NEW_YEARS_EVE = [
        "on New Year's Eve just in time to miss the new year",
        "on New Year's Eve taking the old year with it",
    ];
    SPECIAL_LEAP_DAY = [
        "on a leap day (a date that exists only once in four years)",
        "on the 29th of February (a day that barely exists)",
    ];
    SPECIAL_FRIDAY_THE_13TH = [
        "on Friday the 13th as one might have expected",
        "on Friday the 13th (which hardly needs further comment)",
    ];

    /// The survived clause. Placeholder: commits.
    SURVIVED_BASE = [
        ", having survived {commits}",
        ", having lived through {commits}",
        ", having weathered {commits}",
        ", having outlasted {commits}",
        ", through {commits}",
        ", after {commits} on the main line",
    ];

    /// The survived clause when refactorings are known. Placeholders: commits, refactors.
    SURVIVED_WITH_REFACTORS = [
        ", having survived {commits} and {refactors}",
        ", having weathered {commits} and {refactors}",
        ", having outlasted {commits} and {refactors}",
        ", through {commits} and {refactors}",
        ", having lived through {commits} and {refactors}",
    ];

    SURVIVED_NONE = [
        ", without surviving a single commit",
        ", before a single commit could land on top of it",
        ", having outlived no commits at all",
        ", too soon for the next commit to notice",
    ];

    // --- birth and youth ---------------------------------------------------------------

    /// Placeholders: `parent`, `parent_cap`, `birth_id`, `youth`.
    BIRTH_BORN = [
        "Born to {parent} in commit {birth_id}, it {youth}.",
        "{parent_cap} brought it into the world in commit {birth_id}; it {youth}.",
        "It was delivered by {parent} in commit {birth_id} and {youth}.",
        "Authored into existence by {parent} (commit {birth_id}), it {youth}.",
        "Conceived by {parent} in commit {birth_id}, it {youth}.",
        "{parent_cap} gave it life in commit {birth_id}. It {youth}.",
        "Commit {birth_id} brought it into the world, courtesy of {parent}. It {youth}.",
        "Its proud parent was {parent}, its birthplace commit {birth_id}; it {youth}.",
    ];

    BIRTH_MERGE = [
        "Born in merge commit {birth_id}, delivered by {parent} after a long labour on a feature branch, it {youth}.",
        "It arrived through a merge, as the best things do: commit {birth_id}, merged by {parent}. It {youth}.",
        "{parent_cap} merged it into the world in commit {birth_id}, and it {youth}.",
        "Born in a merge commit ({birth_id}) by {parent}, it never knew the feature branch that bore it, and {youth}.",
        "It entered the main line in merge commit {birth_id}, escorted by {parent}; it {youth}.",
    ];

    BIRTH_NIGHT = [
        "Conceived in the small hours by {parent} (commit {birth_id}), it {youth}.",
        "{parent_cap} brought it into the world at an ungodly hour, in commit {birth_id}; it {youth}.",
        "Born after midnight to {parent} in commit {birth_id}, as many functions are, it {youth}.",
        "It was a late-night birth, commit {birth_id}, with {parent} in attendance; it {youth}.",
        "Written when sensible people were asleep, by {parent} in commit {birth_id}, it {youth}.",
    ];

    BIRTH_INHERITED = [
        "Of its birth nothing is known: it was already here when the records begin, in commit {birth_id}, and it {youth}.",
        "Its origins are lost to history; it was already in residence when the records open (commit {birth_id}), and it {youth}.",
        "It predates the records. When commit {birth_id} opens the archive it is already alive, and it {youth}.",
        "A founding resident, it was here before the records began (commit {birth_id}), and it {youth}.",
        "Nobody remembers who wrote it. By commit {birth_id}, where the records start, it was already at work, and it {youth}.",
    ];

    /// Placeholders: `doing`, `plain_name`.
    YOUTH_DOING = [
        "spent its youth {doing}",
        "made its living {doing}",
        "devoted itself to {doing}",
        "grew up {doing}",
        "dedicated its days to {doing}",
        "knew nothing but {doing}",
        "found its calling in {doing}",
        "built a modest career {doing}",
    ];

    YOUTH_PLAIN = [
        "spent its days quietly doing whatever {plain_name} does",
        "grew up to do exactly what its name promised, which is more than most names manage",
        "went about its business, whatever that was, with admirable discretion",
        "kept itself busy being {plain_name}",
        "led a modest life, unburdened by documentation",
        "did its job without anybody ever asking what that job was",
        "lived up to its name, as far as anyone could tell",
    ];

    YOUTH_CONSTRUCTOR = [
        "spent its life bringing new values into the world",
        "was a creator at heart, forever giving birth to others",
        "made a career of creating things and then handing them over",
        "devoted itself to birth, having been born itself",
        "never tired of making new things from nothing",
    ];

    /// Placeholder: `question`.
    YOUTH_PREDICATE = [
        "spent its life answering a single question: \"{question}\"",
        "existed to settle one question only: \"{question}\"",
        "devoted its career to the question \"{question}\"",
        "was a professional sceptic, forever asking \"{question}\"",
        "never wanted more than a yes or no to \"{question}\"",
    ];

    YOUTH_TEST = [
        "spent its life checking that other functions behaved",
        "was a test: its entire purpose was to doubt its neighbours",
        "worked in quality assurance, and was never asked to assure itself",
        "spent its days making other functions nervous",
        "was paid to expect the worst of everyone",
    ];

    YOUTH_ENTRY_POINT = [
        "was the beginning of everything",
        "was where every run began",
        "opened every door the program ever walked through",
        "was the first to arrive and, in its way, the last to leave",
    ];

    YOUTH_PRESENTER = [
        "spent its life making other values presentable",
        "dressed up data for a living",
        "turned machine state into something fit for human eyes",
        "worked in public relations for the data structures",
    ];

    YOUTH_DESTRUCTOR = [
        "spent its life cleaning up after others",
        "was the last to leave, always",
        "tidied away what others left behind",
        "worked the night shift of every object's life",
    ];

    YOUTH_CLONER = [
        "spent its life making copies of others",
        "reproduced for a living",
        "made copies, and was never copied itself",
        "believed in the importance of a second one",
    ];

    // --- a life of edits ---------------------------------------------------------------

    /// Placeholders: `mods`, `mods_cap`, `times`, `age`.
    LIFE_NEVER_EDITED = [
        "It lived a quiet life and was never once edited after the day it was born.",
        "Untouched since birth, it watched {age} go by without a single modification.",
        "Nobody ever dared to change it. It died as it was born: unmodified.",
        "In all its days it was never edited, a rare privilege in any codebase.",
        "It was written once and left alone, which is the nearest thing to love a function gets.",
        "No commit ever modified it. It was perfect, or perfectly ignored.",
    ];

    /// For functions that died within a week without ever being edited.
    LIFE_NEVER_EDITED_YOUNG = [
        "It was never edited, though it hardly had the time.",
        "It lived too briefly to be changed even once.",
        "No commit touched it: it was gone before anyone could.",
        "It never got the chance to be edited; there was barely time to read it.",
        "Nobody changed it, and nobody had the chance.",
    ];

    LIFE_EDITED_ONCE = [
        "It was modified exactly once, an experience it never quite got over.",
        "Only once in its life did anyone change it, and it never forgot.",
        "It underwent a single modification, and was understandably reluctant to discuss it.",
        "A single edit marked its otherwise uneventful life.",
        "One edit, in all its days: some say it was enough.",
    ];

    LIFE_EDITED_FEW = [
        "It underwent {mods}, none of which it complained about.",
        "Its life was marked by {mods}, each carried out with care.",
        "It was modified {times}, always gently.",
        "It saw {mods} in its time, which is about average and therefore dignified.",
        "Having undergone {mods}, it could fairly be called experienced.",
        "Over the years it received {mods}, and never made a fuss.",
    ];

    LIFE_EDITED_SOME = [
        "It led a busy life, undergoing {mods}.",
        "It was edited {times}, a record of devotion on the part of its maintainers.",
        "It underwent {mods} and bore them all with grace.",
        "In its lifetime it received {mods}; it was either well cared for or well worried about.",
        "{mods_cap} left their marks upon it, like rings on a tree.",
        "It was a function in demand: {mods}, with more waiting in the wings until the very end.",
    ];

    LIFE_EDITED_MANY = [
        "It lived a turbulent life, undergoing {mods}.",
        "It was modified {times}, which is a lot, even for a function with many friends.",
        "Its history reads like a soap opera: {mods}, each more dramatic than the last.",
        "{mods_cap} shaped it, and not always for the better.",
        "It was in and out of the editor more often than the coffee machine.",
        "It endured {mods}: a survivor, if not exactly a winner.",
    ];

    LIFE_EDITED_ENDLESSLY = [
        "It was modified {times}, so many times that nobody could remember what it originally did.",
        "After {mods} it was less a function than a palimpsest.",
        "With {mods} behind it, it was the Ship of Theseus of this codebase.",
        "It was edited {times}, and by the end not a single original token remained, probably.",
        "Edited {times}, it was the most patched thing this side of a bicycle tyre.",
        "It was a monument to {mods}, none of which agreed with each other.",
    ];

    /// Placeholder: `refactors`, `refactors_cap`.
    LIFE_REFACTORED = [
        "Among these edits: {refactors}, each promised to be the last.",
        "It survived {refactors}, each billed as \"just a small cleanup\".",
        "{refactors_cap} came its way, each described as \"while I was here\".",
        "Its maintainers subjected it to {refactors}, for its own good.",
        "It sat through {refactors}, and was never once thanked for holding still.",
    ];

    /// Placeholder: `fixes`, `fixes_cap`.
    LIFE_FIXED = [
        "It required {fixes} to keep going.",
        "Maintainers applied {fixes}, and the function thanked them by being fine.",
        "It was rescued by {fixes} before the end.",
        "{fixes_cap} kept it alive longer than it strictly deserved.",
        "It owed {fixes} to the kindness of its maintainers.",
    ];

    /// Placeholders: `optimizations`, `optimizations_cap`.
    LIFE_OPTIMIZED = [
        "{optimizations_cap} tried to make it faster; it remained, in spirit, unhurried.",
        "It was the subject of {optimizations}, and in the eyes of its successor it was still slow.",
        "It sat through {optimizations}, a performance of which it was quietly proud.",
        "Benchmarks took an interest in it, and {optimizations} followed, with no lasting damage.",
        "{optimizations_cap} later it was as fast as it would go, and never fast enough.",
    ];

    /// Placeholder: `former`.
    LIFE_RENAMED = [
        "It was once known as {former}, but changed its name along the way, as one does.",
        "Formerly known as {former}, it adopted its final name after a rebranding nobody asked for.",
        "Rumour has it that it was {former} before it was famous.",
        "Friends from the early days still called it {former}.",
        "It had a previous life as {former}, a name it eventually outgrew.",
    ];

    /// Placeholders: `former_path`, `first_path`, `path`, `moves_times`.
    LIFE_MOVED = [
        "It moved house {moves_times}, most recently from {former_path}, never quite unpacking.",
        "A restless soul, it emigrated {moves_times}; its last move was from {former_path} to {path}.",
        "It spent time in {former_path} before settling down in {path}.",
        "Originally of {first_path}, it ended its days in {path}.",
        "It changed addresses {moves_times}, a lifestyle common among functions in refactoring-heavy families.",
    ];

    /// Placeholders: `first_death_year`, `gap`.
    LIFE_RESURRECTED = [
        "It had died once before, in {first_death_year}, and returned from the dead after {gap}, like Lazarus. This time, we are told, it is for good.",
        "Lazarus-like, it came back from the dead after {gap} away, only to die again.",
        "It died in {first_death_year} but would not stay buried: after {gap} it rose again, a feat this death, we trust, will not repeat.",
        "It was famously resurrected after {gap}, and lived on to fight another day. That day has now ended.",
        "Nobody was surprised when it came back after {gap}; nobody is surprised that it died again.",
    ];

    /// Placeholders: `resurrections_times`, `first_death_year`.
    LIFE_RESURRECTED_OFTEN = [
        "It died and returned {resurrections_times}, a record that earns it the title of Lazarus and a certain suspicion about every future funeral.",
        "It first died in {first_death_year} and has come back {resurrections_times} since; nobody is holding their breath this time.",
        "A habitual returner, it rose from the dead {resurrections_times}. We have stopped ordering the flowers in advance.",
        "Death has been, for it, a recurring inconvenience: {resurrections_times} back from the grave.",
    ];

    /// Placeholders: `fame_ref`, `fame_year`, `fame_id`.
    LIFE_FAMOUS = [
        "It was briefly famous in {fame_year} for its role in {fame_ref} (commit {fame_id}).",
        "In {fame_year} it made the news, when {fame_ref} dragged it into the spotlight.",
        "Its fifteen minutes of fame came in {fame_year} with {fame_ref}.",
        "It will be remembered for {fame_ref}, in which it played a leading, if involuntary, part.",
        "{fame_ref} (commit {fame_id}) was its brush with greatness, back in {fame_year}.",
        "It briefly graced a commit message in {fame_year}: {fame_ref}. It never recovered from the attention.",
    ];

    /// Placeholder: `peak_lines`.
    LIFE_BIG = [
        "At its peak it spanned {peak_lines} lines, less a function than a small municipality.",
        "It once stretched to {peak_lines} lines and was never accused of being concise.",
        "With {peak_lines} lines at its largest, it was less a function than a way of life.",
        "A heavyweight, it peaked at {peak_lines} lines and was proud of every one.",
        "It grew to {peak_lines} lines, which is more than anyone wanted to review.",
    ];

    LIFE_TINY = [
        "A miniature of {peak_lines} lines at most, it proved that brevity is the soul of wit.",
        "It never exceeded {peak_lines} lines. Small, but not without ambition.",
        "At most {peak_lines} lines long, it was proof that you do not need much to be indispensable.",
        "Compact to the last, it never took up more than {peak_lines} lines of anyone's time.",
        "It weighed {peak_lines} lines at its heaviest and carried them lightly.",
    ];

    // --- name quirks -------------------------------------------------------------------

    /// A "legacy" name on a young function. Placeholder: age.
    QUIP_LEGACY_YOUNG = [
        "It was christened with the word \"legacy\" at {age} old, which is the codebase equivalent of being born in a retirement home.",
        "It carried \"legacy\" in its name from the start, so everyone treated it as history before it had a chance to become any.",
        "Named \"legacy\" within {age} of its birth, it was old before its time.",
        "It was called legacy from day one, a vote of no confidence it never lived down.",
        "Its name announced its obsolescence {age} after its birth. It was nothing if not honest.",
    ];

    QUIP_LEGACY_OLD = [
        "Legacy by name and legacy by nature, it is now, at last, history.",
        "It carried the word \"legacy\" in its name and eventually became one.",
        "True to its name, it was already old when it was born, and lived to prove it.",
        "The word \"legacy\" in its name proved prophetic.",
        "It was called legacy for so long that its funeral felt like a formality.",
    ];

    /// A temporary name on a function that stayed. Placeholder: age.
    QUIP_TEMPORARY_STAYED = [
        "It was only ever meant to be temporary. It stayed for {age}.",
        "Intended as a stopgap, it stopped nothing and gapped even less, for {age}.",
        "\"Temporary\" was its name and {age} was its tenure: the usual ratio.",
        "It was supposed to be removed next week. That was {age} ago.",
        "Nothing in a codebase lasts like a temporary solution, and it lasted {age}.",
    ];

    QUIP_TEMPORARY_BRIEF = [
        "It was temporary, and for once the name was honest.",
        "It never claimed to be permanent, and it kept its word.",
        "Called temporary and gone within {age}: a rare case of truth in naming.",
        "Meant as a stopgap, it stopped the gap and then stopped itself.",
        "It lived up to its name, which is more than most temporary things dare.",
    ];

    QUIP_VERSIONED_LONG = [
        "It was called \"new\" for {age}, long enough for the word to stop meaning anything.",
        "Its name promised newness, which it kept up for {age} before the promise went stale.",
        "For {age} it was the new one. Nothing is new that long.",
        "It was born new and died old, with the same name on both occasions.",
        "Named for being the latest, it was eventually, inevitably, the previous one.",
    ];

    QUIP_PLACEHOLDER = [
        "It was always a placeholder, though nobody wrote that on the ticket.",
        "Its name suggested a function that was not meant to be real. It was real anyway, which says something about placeholders.",
        "It started as an example and ended as production code, the oldest story in software.",
        "A placeholder to the last, it never claimed to be anything else, and it was missed regardless.",
        "Named like a stand-in, it stood in for years.",
    ];

    QUIP_HELPER = [
        "A helper to the end, it never once asked for credit.",
        "It was a helper, a job title that comes with all the work and none of the glory.",
        "It helped whoever asked, and nobody ever asked how it was doing.",
        "Its name promised help, and it delivered, anonymously, for years.",
        "As helpers go, it was helpful, and as functions go, it was a helper.",
    ];

    // --- character, by role and visibility ---------------------------------------------

    QUIP_PRIVATE = [
        "A private function, it kept to itself and would have wanted the funeral kept small.",
        "It was private by nature and quiet by habit; nobody outside its file knew it well.",
        "It lived entirely behind closed doors, and its death went largely unnoticed outside them.",
        "It was never part of the public interface, which is why this is the first anyone has heard of it.",
        "Visibility: none. It did its work in the shadows, and asked for nothing.",
    ];

    QUIP_PUBLIC = [
        "A public figure to the end, it was widely called and rarely thanked.",
        "It was part of the public interface, which makes its passing, strictly speaking, a breaking change.",
        "Being public, it had admirers, dependents and, inevitably, critics.",
        "A fixture of the public API, its departure will be noted by people who never knew its name.",
        "It lived in public, which is no way to live, and died there too.",
    ];

    QUIP_TEST = [
        "As a test, it spent its life checking on others, and nobody ever wrote a test for it.",
        "It was a test, which means it spent its life being asked whether everything was fine, and was never asked itself.",
        "It tested others until the end. Its own results are inconclusive.",
        "The tests it ran passed. The test that was it did not.",
        "It was forever the one asking \"is this right?\", and nobody asked it.",
    ];

    QUIP_MAIN = [
        "As the entry point, it was the beginning of everything. Its passing marks, fittingly, an ending.",
        "Every program it ever started began with it. It will be remembered as the first function, and the last one to leave.",
        "It was the door through which everything entered. Someone has now bricked it up.",
        "Process finished with exit code 0. It would have wanted it that way.",
        "All roads in this program began with it; none lead there now.",
    ];

    QUIP_DROP = [
        "It died as it lived: being dropped.",
        "It spent its life cleaning up after others, and nobody cleaned up after it.",
        "Its destructor was called, and then so was it.",
        "Everything it ever owned has been released.",
        "Having freed everyone else's memory, it is at last free itself.",
    ];

    QUIP_UNSAFE = [
        "It lived dangerously, and died of entirely safe causes.",
        "It carried the word \"unsafe\" proudly and was, in the end, felled by something perfectly safe.",
        "Unsafe by declaration, it outlived many a safe function.",
        "It trusted nobody and was trusted by nobody; in this it was entirely consistent.",
        "A risk-taker to the end, it died in bed, so to speak.",
    ];

    // --- age curiosities -----------------------------------------------------------------

    /// Placeholder: `ordinal_birthday`.
    EGG_BIRTHDAY = [
        "It died on its {ordinal_birthday} birthday, which seems a cruel joke on the part of the calendar.",
        "It lived exactly to its {ordinal_birthday} birthday, and not a day beyond. The cake, we hear, was never baked.",
        "Its {ordinal_birthday} birthday was also its last: a symmetry nobody asked for.",
        "It made it to its {ordinal_birthday} birthday and not to its {ordinal_birthday_after}, a milestone it will never reach.",
    ];

    EGG_FORTY_TWO = [
        "At 42 days old it knew the answer to everything and, tragically, nothing else.",
        "It lived for 42 days, which is, as everyone knows, the answer. The question was lost with it.",
        "Aged exactly 42 days: it knew everything, and it did not help.",
        "It was exactly 42 days old, so it will have known the answer. Nobody asked it the question.",
    ];

    EGG_FOUR_OH_FOUR = [
        "At 404 days it could no longer be found.",
        "It lived 404 days and was then not found.",
        "Its lifespan: 404 days. Its whereabouts: 404.",
        "After 404 days it could not be found, though several people searched the repository.",
    ];

    EGG_FIRST_DAY = [
        "It lived for less than a day, which is, in the world of functions, a full career in a very fast company.",
        "It lived fast, committed young, and left a beautiful diff.",
        "A mayfly among functions: it saw one sunrise, if that, and several code reviews, if it was lucky.",
        "It spent its entire life in one pull request, and was never seen again.",
        "Its whole life fit inside a single working day, which is all anyone could ask of a stopgap.",
    ];

    EGG_VETERAN = [
        "It outlived three build systems and a surprising number of team laptops.",
        "It was older than the CI pipeline, the style guide and, probably, some of the interns.",
        "It was there before the current logo, the current framework and the current coffee machine.",
        "It had seen maintainers come and go, and would have outlasted the rest, if asked.",
        "It was around when this codebase was still young, and had the stories to prove it.",
    ];

    EGG_FRIDAY = [
        "Deploys on a Friday are the stuff of legend; so, now, is it.",
        "Its death on a Friday will be remembered, mainly by whoever was on call.",
        "It died on a Friday, which is just how it goes.",
        "Of all the days in the week, it was a Friday, and nobody is surprised.",
    ];

    EGG_NIGHT_OWL = [
        "It died at an hour when only compilers and the guilty are awake.",
        "The hour of its passing suggests a deadline, a regret, or both.",
        "It was deleted by lamplight, as the best and worst things are.",
        "Its funeral was held while the rest of the world slept.",
    ];

    EGG_UNLUCKY_COMMIT = [
        "Its funeral took place in commit {death_id}, which could hardly have been more fitting.",
        "The commit that buried it, {death_id}, could not have been named better by the Fates.",
        "It was laid to rest in commit {death_id}, a number that seems almost to have been chosen.",
        "Even the commit id, {death_id}, seems to have been chosen for the occasion.",
    ];

    EGG_CLEARING = [
        "This was less a death than a clearing of the forest.",
        "Historians will refer to that commit simply as \"the incident\".",
        "The repository is, to this day, quieter for it.",
        "It was not a murder; it was a landscaping decision.",
    ];

    /// Rare, parenthetical, and appended to the very end of the obituary's text.
    EPIGRAMS = [
        "(No functions were harmed in the writing of this obituary. Several were deleted.)",
        "(This obituary was composed by hand-written templates and a seeded random number generator, with feeling.)",
        "(The deceased's tests, if any, were unavailable for comment.)",
        "(It was, by all accounts, a good function.)",
        "(The coroner reports that it compiled right up to the end.)",
        "(A moment of silence, followed by `git gc`.)",
        "(Thoughts and prayers have been rebased onto main.)",
        "(Its documentation, which never knew what it did, is inconsolable.)",
    ];

    // --- the family ----------------------------------------------------------------------

    /// Placeholders: `others`, `others_cap`.
    FAMILY_COMPANIONS_FEW = [
        "It did not go alone: {others} fell in the same commit.",
        "{others_cap} died alongside it, in the same commit.",
        "Its passing was shared with {others}, who fell in the same commit.",
        "It was accompanied on its final journey by {others}.",
        "It left in good company: {others} went with it.",
    ];

    /// Placeholders: `casualties`, `casualties_cap`.
    FAMILY_COMPANIONS_MANY = [
        "It was one of {casualties} to fall in a single commit, and the repository will never be quite the same.",
        "{casualties_cap} perished in that one commit; this was less a death than a clearing of the forest.",
        "The commit claimed {casualties} in all, for which the author has so far offered no apology.",
        "A mass casualty event: {casualties} went down together.",
        "It was one of {casualties} lost in a single commit, the sort of day nobody wants to be on call for.",
    ];

    /// The whole file went. Placeholder: file.
    FAMILY_DEMOLITION = [
        "Its entire household, {file}, was demolished with it.",
        "{file} came down with it, and nobody checked for survivors.",
        "The file it lived in was deleted in the same commit: a demolition, not a death.",
        "Its home, {file}, went with it.",
        "It leaves no survivors; the whole of {file} departed together.",
    ];

    /// Placeholders: `survivors`, `file`, `relation`, `relative`.
    FAMILY_SURVIVED_BY = [
        "It is survived by {survivors} in {file}, including its {relation} {relative}.",
        "Left behind in {file} are {survivors}, among them its {relation} {relative}.",
        "It leaves {survivors} in {file}, including its {relation} {relative}.",
        "It is mourned by {survivors} in {file}, chief among them its {relation} {relative}.",
        "{file} still houses {survivors}, including its {relation} {relative}, who has taken the news badly.",
        "Its {relation} {relative} survives it, along with the rest of the family in {file}: {survivors} in all.",
    ];

    /// Exactly one survivor. Placeholders: file, relation, relative.
    FAMILY_SURVIVED_BY_ONE = [
        "It is survived by its only sibling in {file}, its {relation} {relative}.",
        "Left alone in {file} is its {relation} {relative}, now the last of the family.",
        "Its {relation} {relative} survives it, and must now run the house alone.",
        "Its {relation} {relative} is the sole remaining member of the household in {file}.",
    ];

    /// The file lives on but nobody else does. Placeholder: file.
    FAMILY_LAST_OF_LINE = [
        "It was the last of its line in {file}.",
        "With it, the last function of {file} was gone; the file lives on, empty and a little embarrassed.",
        "{file} is now a house without residents.",
        "It was the final resident of {file}, and turned off the lights.",
    ];

    /// Placeholders: `predeceased`, `file`, `pre_relative`.
    FAMILY_PREDECEASED = [
        "It was predeceased by {predeceased} in {file}, including {pre_relative}.",
        "Waiting for it on the other side: {predeceased}, among them {pre_relative}.",
        "It was preceded in death by {predeceased}, including {pre_relative}.",
        "It joins {predeceased} who died in {file} before it, among them {pre_relative}.",
        "{file} had already lost {predeceased} before it, among them {pre_relative}.",
    ];

    /// Exactly one earlier death. Placeholders: `file`, `pre_relative`.
    FAMILY_PREDECEASED_BY_ONE = [
        "It was predeceased by {pre_relative}, also of {file}.",
        "{pre_relative} had gone before it, from the same file.",
        "It follows {pre_relative} to the grave, the two having shared {file}.",
        "{pre_relative}, its neighbour in {file}, had gone first.",
    ];

    // --- the last word ---------------------------------------------------------------------

    VALEDICTIONS = [
        "In lieu of flowers, please write tests.",
        "In lieu of flowers, please update the documentation.",
        "Donations may be made to the nearest linter.",
        "In lieu of flowers, the family asks that all pull requests be kept small.",
        "The family requests privacy, and a rebase.",
        "Condolences may be sent to the CI pipeline, which will take fourteen minutes to read them.",
        "May it rest in peace, and may its tests rest in green.",
        "Gone from HEAD, but never from history.",
        "The wake will be held in the issue tracker.",
        "Please, no cherry-picking at the funeral.",
        "It will be remembered fondly by git blame.",
        "In lieu of flowers, please resolve a merge conflict in its memory.",
        "In lieu of flowers, please delete one more TODO.",
        "Press F to pay respects; press F10 to run the tests.",
    ];

    VALEDICTION_DEAD_CODE = [
        "In lieu of flowers, please call someone you have not called in a while.",
        "In lieu of flowers, please call somebody. Anybody.",
        "The family asks that you call. It was never called enough.",
        "In lieu of flowers, please call a function that nobody has called in years.",
    ];

    VALEDICTION_REVERT = [
        "It will return when someone reverts the revert.",
        "It may yet be back: such things have happened in this repository.",
        "In lieu of flowers, please do not revert the revert, however tempting.",
        "Gone for now. Check the reflog before you grieve.",
    ];

    VALEDICTION_WIP = [
        "In lieu of flowers, please finish your commits.",
        "The family asks that all work in progress be committed with a proper message.",
        "In lieu of flowers, please squash before you merge.",
        "Please remember: \"wip\" is not a commit message, it is a cry for help.",
    ];

    VALEDICTION_PERF = [
        "Its successor is already 12% faster and 100% less sentimental.",
        "In lieu of flowers, please profile before you optimize.",
        "The family notes that its replacement is faster, and has not yet written back.",
        "May its successor run quickly, and also correctly.",
    ];

    VALEDICTION_FIX = [
        "In lieu of flowers, please write a regression test.",
        "In lieu of flowers, please reproduce the bug first.",
        "The family asks that the fix be well tested, in its memory.",
        "May the bug it died for stay fixed.",
    ];

    VALEDICTION_REFACTORING = [
        "It lives on in spirit, and in the new function that does the same thing slightly differently.",
        "In lieu of flowers, please keep the public interface stable.",
        "It lives on in what replaced it, which has the same behaviour, a better name and fewer feelings.",
        "The family takes comfort in the fact that the tests still pass.",
    ];

    VALEDICTION_TEST = [
        "In lieu of flowers, please test the tests.",
        "In lieu of flowers, please keep the build green.",
        "The family asks that its assertions be remembered fondly, and its flakiness forgiven.",
        "May its last assertion hold.",
    ];

    VALEDICTION_ENTRY_POINT = [
        "Process finished with exit code 0.",
        "Goodbye, world.",
        "It never returned a value, but it returned many times.",
        "Function main() has left the building.",
    ];

    // --- the coroner's verdict, by cause of death --------------------------------------------

    VERDICT_REFACTORING = [
        "The coroner ruled it a refactoring: natural causes, in the view of everyone who was not the function.",
        "The cause of death was listed as \"refactoring\", which in this codebase counts as old age.",
        "It was refactored out of existence, gently and with the best of intentions.",
        "Everyone agreed it was a clean death. The diff was very tidy.",
        "It was dissolved into something cleaner; whether it consented was not recorded.",
    ];

    VERDICT_DEAD_CODE = [
        "Nobody called it, nobody missed it, and in the end somebody noticed.",
        "It died of loneliness: no caller had written in years.",
        "The coroner noted that it had not been called since before anyone could remember, and that this was, in effect, the cause.",
        "It was removed as unused, a verdict that stings more than most.",
        "Unreferenced and unloved, it was escorted out through the back door of the codebase.",
    ];

    VERDICT_FIX = [
        "It fell in the line of duty, defending the codebase against a bug.",
        "It gave its life so that a defect might not be repeated.",
        "The commit message cited a fix; the function, as usual, was not consulted.",
        "It died fixing, or being fixed; the records are unclear on which.",
        "A bug fix claimed it, as bug fixes do.",
    ];

    VERDICT_REVERT = [
        "It was not so much killed as un-born: a revert rewound the clock to a time before it existed.",
        "A revert took it, undoing the very thing that had brought it into the world.",
        "The revert came quickly and without discussion. It never stood a chance.",
        "Someone pressed undo, and that was that; or rather, it was not that at all.",
        "It was reverted out of existence, which is how time travel works in git.",
    ];

    VERDICT_PERF = [
        "It was replaced by a faster model, which it took with dignity and a certain amount of branching.",
        "A benchmark sealed its fate: it was simply too slow for the times.",
        "It was optimized out of the codebase, a fate that awaits all slow things.",
        "Its successor was fast, which is why it never saw the successor coming.",
        "It lost a race it did not know it was running.",
    ];

    VERDICT_WIP = [
        "It died in a work-in-progress commit, a place nobody should have to die.",
        "A tragic workplace accident: someone saved their work mid-thought.",
        "It perished in an unfinished commit and, to nobody's surprise, the commit was never finished either.",
        "The coroner ruled it an accident of the \"tmp\" variety: no foul play, only haste.",
        "It was lost in the confusion of a half-finished idea.",
    ];

    VERDICT_SECURITY = [
        "It was removed for security reasons, which is the polite way of saying it was dangerous.",
        "A security fix ended it. It had it coming, though it never knew.",
        "It was found to be a risk and escorted out, with no flowers.",
        "Security required its removal; it left quietly, as the trusting do.",
        "It was too exploitable to live, and too useful to forget.",
    ];

    VERDICT_REWRITE = [
        "It was overwritten by a successor who promised to do everything it did, only better.",
        "A rewrite claimed it, as rewrites will.",
        "It was replaced, thoroughly, by something its maintainers considered an improvement.",
        "Its successor was already waiting in the wings.",
        "It was rewritten out of existence, in the spirit of progress and with total disregard for continuity.",
    ];

    VERDICT_MIGRATION = [
        "A migration left it behind, as migrations do with anything that does not fit in the new boxes.",
        "It did not survive the move to the new world.",
        "The old framework went, and with it everything that depended on it.",
        "It was last seen waving at the migration as it went by.",
        "It was left on the old shore while everyone else boarded the new version.",
    ];

    VERDICT_DEPRECATION = [
        "It was forced into retirement with a deprecation notice and a modest pension of zero.",
        "Deprecated for years, it was finally removed: the codebase equivalent of a gold watch.",
        "Its time had been officially up for a long while; this was merely the paperwork.",
        "It outlived its deprecation warning by a distinguished margin.",
        "It was retired with honours, which in a codebase means with a changelog entry.",
    ];

    VERDICT_CLEANUP = [
        "It was swept away in a cleanup: tidy, well meant and lacking a sense of occasion.",
        "Spring cleaning claimed it, which is the nicest thing anyone can say about a funeral.",
        "Someone said \"cleanup\" and the broom did the rest.",
        "It was a casualty of tidiness.",
        "The cleanup was thorough; so, regrettably, was the sweeping.",
    ];

    VERDICT_RENAME = [
        "The commit message spoke of a rename; the records show only a departure. Perhaps it lives on under another name, in a witness protection programme.",
        "It was lost in a rename, an event in which the old name is gone and the new one is sometimes just a stranger.",
        "A rename was involved; whether it survives under another name, the evidence does not say.",
        "Moved, renamed or merely gone: the commit message says one thing and the diff says another.",
        "It may have been renamed. If so, it did not leave a forwarding address.",
    ];

    VERDICT_FORMATTING = [
        "It was a casualty of a formatting run: not killed, exactly, just reshaped into something that no longer matches.",
        "A linter had words with it, and it did not return.",
        "It was lost to the formatter, which has no sentiment.",
        "It died in a whitespace commit, the quietest war of all.",
        "The style guide won, as it always does.",
    ];

    VERDICT_REMOVAL = [
        "It was removed. The commit message did not elaborate, and neither will we.",
        "Deliberately deleted, with no malice and no explanation.",
        "Someone pressed delete. That was all it took, as it always is.",
        "It was removed from the working tree by a steady hand, and from our hearts only slowly.",
        "It was taken out, cleanly and on purpose; there is something dignified in that.",
    ];

    VERDICT_MERGE = [
        "It was lost in a merge, where the only certainty is conflict.",
        "A merge claimed it, in the sort of accident that neither side will admit to.",
        "It fell victim to a merge, a place where code goes in and sometimes does not come out.",
        "The merge resolved cleanly, which is how nobody noticed it was gone.",
        "It disappeared in a merge, and the conflict markers had nothing to say about it.",
    ];

    VERDICT_FEATURE = [
        "A new feature pushed it out, as new features do with anything that stands in their way.",
        "It made way for a feature, a noble end for a function.",
        "It was crowded out by progress.",
        "A feature needed the room, and it was not consulted.",
        "It was displaced by something shiny.",
    ];

    VERDICT_DOCS = [
        "It died in a documentation commit, which is the most surprising place for anything to die.",
        "A documentation change carried it off, in a rare case of the pen being mightier than the compiler.",
        "The death certificate was filed under \"docs\", which nobody can explain.",
        "Documentation was meant to describe it, not to bury it.",
        "It was written out of the story, in the most literal sense.",
    ];

    VERDICT_TESTS = [
        "It was sacrificed to the test suite, a ritual in which code must die so that coverage may live.",
        "The tests declared it surplus.",
        "It died in a commit about tests, which is ironic and, in a way, appropriate.",
        "It was found wanting by the suite, and the suite was right.",
        "It was taken out in the course of testing, which is where most things get taken out.",
    ];

    VERDICT_CHORE = [
        "It was a casualty of chores, the quiet occupational hazard of every codebase.",
        "A chore commit took it: unglamorous, as most deaths are.",
        "It died, as many do, on the way to a version bump.",
        "Housekeeping, it turns out, is a dangerous profession.",
        "It was lost to build-system business, which nobody really understands and everybody blames.",
    ];

    VERDICT_DEMOLITION = [
        "It went down with the house: when the file was deleted, nobody asked who was home.",
        "The whole file was demolished. Nobody thought to check for survivors.",
        "Its home was torn down around it; it was in the middle of something.",
        "The commit message was silent, but the file was gone, and that said enough.",
        "It did not die so much as lose its address.",
    ];

    VERDICT_EXTINCTION = [
        "It was one of {others} to fall in a single commit, in an extinction event geologists will study for years.",
        "A great clearing took it, along with {others} of its neighbours.",
        "It was not alone: {others} died in the same commit, in what the historians will call \"the incident\".",
        "The commit message said nothing; the body count said plenty.",
        "It was swept away with {others} in a commit that looked, from the outside, like weather.",
    ];

    VERDICT_UNKNOWN = [
        "The cause of death was not disclosed, and the family has asked for privacy.",
        "The commit message said very little, and so shall we.",
        "No official cause was given. We suspect the usual.",
        "The coroner returned an open verdict: the commit message offered only \"whatever\".",
        "Circumstances remain undisclosed; the commit message was, as always, brief.",
    ];

    // --- the living -------------------------------------------------------------------------

    PORTRAIT_BANNERS = [
        "STILL WITH US",
        "ALIVE AND WELL",
        "NOT DEAD YET",
        "REPORTS OF ITS DEATH ARE GREATLY EXAGGERATED",
        "IN EXCELLENT HEALTH",
    ];

    /// Placeholders: `name`, `age`, `survived`.
    PORTRAIT_LEAD = [
        "{name} is alive and well at the age of {age}{survived}.",
        "{name} is, at the time of writing, still among us, aged {age}{survived}.",
        "Reports of the death of {name} are premature: it is {age} old{survived} and going strong.",
        "{name} has been with us for {age}{survived}, and shows no sign of leaving.",
        "{name} is {age} old{survived}, and the picture of health.",
    ];

    PORTRAIT_VALEDICTIONS = [
        "No obituary will be written until further notice.",
        "Please do not send flowers. It is not dead.",
        "The undertaker has been informed that no work is expected.",
        "Obituary withheld, pending a deletion.",
        "It will be notified when the paperwork is ready.",
        "The obituary is on file, but the date is still blank.",
    ];
}
