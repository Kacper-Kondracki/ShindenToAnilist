use indexmap::IndexMap;
use ordered_float::OrderedFloat;
use serde::{
    Deserialize,
    Serialize,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::utils::normalize_str;

/// Metadata extracted from an anime title string.
///
/// Contains parsed season, part, and episode numbers along with the raw
/// token sequence that produced them.  Constructed via
/// [`title_processor::process`].
///
/// # Example
///
/// ```rust,ignore
/// use shinden_to_anilist_core::extractor::{TitleOrdinal, title_processor};
///
/// let meta = title_processor::process("Attack on Titan Season 3 Part 2");
/// assert_eq!(meta.season(), Some(TitleOrdinal::Number(3.0)));
/// assert_eq!(meta.part(), Some(TitleOrdinal::Number(2.0)));
/// assert_eq!(meta.episode(), None);
/// ```
#[derive(Serialize, Deserialize, Debug, PartialEq, Clone, Default)]
pub struct TitleMetadata {
    season: Option<TitleOrdinal>,
    part: Option<TitleOrdinal>,
    episode: Option<TitleOrdinal>,
    tokens: Vec<Token>,
}

impl TitleMetadata {
    /// The detected season number, if any.
    pub fn season(&self) -> Option<TitleOrdinal> { self.season }
    /// The detected part number, if any.
    pub fn part(&self) -> Option<TitleOrdinal> { self.part }
    /// The detected episode number (for OVA/Movie numbering), if any.
    pub fn episode(&self) -> Option<TitleOrdinal> { self.episode }
    /// The raw sequence of tokens parsed from the title.
    pub fn tokens(&self) -> &[Token] { &self.tokens }
    /// Returns `true` if any token is a season-type keyword (Season, S, Series).
    pub fn has_season_keyword(&self) -> bool { self.tokens.iter().any(|t| t.is_season()) }
    /// Returns `true` if any token is a part-type keyword (Part, Arc, Cour).
    pub fn has_part_keyword(&self) -> bool { self.tokens.iter().any(|t| t.is_part()) }
    /// Returns `true` if any token is an episode-type keyword (Episode, OVA, Movie, …).
    pub fn has_episode_keyword(&self) -> bool { self.tokens.iter().any(|t| t.is_episode()) }
}

/// A single token extracted from a title during parsing.
#[derive(Serialize, Deserialize, Debug, PartialEq, Clone, Copy)]
pub enum Token {
    /// A plain number (e.g. `3` from "Season 3").
    Num(f32),
    /// A numeric ordinal (e.g. `2.0` from "2nd").
    Ordinal(f32),
    /// Explicit finality, as in "Final Season".
    Final,
    /// A recognized keyword such as "Season" or "Movie".
    Keyword(Keyword),
}

/// A title's numbered or explicitly final installment.
#[derive(Serialize, Deserialize, Debug, PartialEq, Clone, Copy)]
pub enum TitleOrdinal {
    Number(f32),
    Final,
}

impl Token {
    /// Returns `true` if this token is a season keyword.
    pub fn is_season(&self) -> bool {
        match self {
            Token::Keyword(kw) => kw.is_season(),
            _ => false,
        }
    }
    /// Returns `true` if this token is a part keyword.
    pub fn is_part(&self) -> bool {
        match self {
            Token::Keyword(kw) => kw.is_part(),
            _ => false,
        }
    }
    /// Returns `true` if this token is an episode keyword.
    pub fn is_episode(&self) -> bool {
        match self {
            Token::Keyword(kw) => kw.is_episode(),
            _ => false,
        }
    }
}

/// A recognized keyword that categorizes the adjacent number.
///
/// Keywords are grouped into three families:
/// - **Season**: `Season`, `S`, `Series`
/// - **Part**: `Part`, `Arc`, `Cour`
/// - **Episode**: `Episode`, `Ova`, `Ona`, `Movie`, `Special`
#[derive(Serialize, Deserialize, Debug, PartialEq, Clone, Copy)]
pub enum Keyword {
    /// "Season"
    Season,
    /// Short form "S" (e.g. "S3").
    S,
    /// "Series"
    Series,
    /// "Part"
    Part,
    /// "Arc"
    Arc,
    /// "Cour"
    Cour,
    /// "Episode" / "Episodes"
    Episode,
    /// "OVA"
    Ova,
    /// "ONA"
    Ona,
    /// "Movie" / "Film" / "Theatre" / "Theater"
    Movie,
    /// "Special" / "Specials"
    Special,
}

impl Keyword {
    /// Returns `true` for season-family keywords (`Season`, `S`, `Series`).
    pub fn is_season(&self) -> bool { matches!(self, Keyword::Season | Keyword::S | Keyword::Series) }
    /// Returns `true` for part-family keywords (`Part`, `Arc`, `Cour`).
    pub fn is_part(&self) -> bool { matches!(self, Keyword::Part | Keyword::Arc | Keyword::Cour) }
    /// Returns `true` for episode-family keywords (`Episode`, `Ova`, `Ona`, `Movie`, `Special`).
    pub fn is_episode(&self) -> bool {
        matches!(
            self,
            Keyword::Episode | Keyword::Ova | Keyword::Ona | Keyword::Movie | Keyword::Special
        )
    }
}

/// Metadata consolidated from multiple title variants (primary + synonyms).
///
/// Produced by [`title_processor::consolidate`], this picks the most-voted
/// season/part/episode values across all synonym [`TitleMetadata`] instances
/// and tracks whether any of them was marked as "final".
#[derive(Serialize, Deserialize, Debug, PartialEq, Copy, Clone, Default)]
pub struct ConsolidatedMetadata {
    season: Option<f32>,
    part: Option<f32>,
    episode: Option<f32>,

    is_final_season: bool,
    is_final_part: bool,
    is_final_episode: bool,
}

impl ConsolidatedMetadata {
    /// Consolidated season number.
    pub fn season(&self) -> Option<f32> { self.season }
    /// Consolidated part number.
    pub fn part(&self) -> Option<f32> { self.part }
    /// Consolidated episode number.
    pub fn episode(&self) -> Option<f32> { self.episode }
    /// `true` if any synonym indicated a final season.
    pub fn is_final_season(&self) -> bool { self.is_final_season }
    /// `true` if any synonym indicated a final part.
    pub fn is_final_part(&self) -> bool { self.is_final_part }
    /// `true` if any synonym indicated a final episode.
    pub fn is_final_episode(&self) -> bool { self.is_final_episode }
}

fn word_to_num(word: &str) -> Option<Token> {
    match word {
        "i" | "one" => Some(Token::Num(1.0)),
        "ii" | "two" => Some(Token::Num(2.0)),
        "iii" | "three" => Some(Token::Num(3.0)),
        "iv" | "four" => Some(Token::Num(4.0)),
        "v" | "five" => Some(Token::Num(5.0)),
        "vi" | "six" => Some(Token::Num(6.0)),
        "vii" | "seven" => Some(Token::Num(7.0)),
        "viii" | "eight" => Some(Token::Num(8.0)),
        "ix" | "nine" => Some(Token::Num(9.0)),
        "x" | "ten" => Some(Token::Num(10.0)),
        _ => None,
    }
}

fn word_to_ordinal(word: &str) -> Option<Token> {
    match word {
        "first" => Some(Token::Ordinal(1.0)),
        "second" => Some(Token::Ordinal(2.0)),
        "third" => Some(Token::Ordinal(3.0)),
        "fourth" => Some(Token::Ordinal(4.0)),
        "fifth" => Some(Token::Ordinal(5.0)),
        "sixth" => Some(Token::Ordinal(6.0)),
        "seventh" => Some(Token::Ordinal(7.0)),
        "eighth" => Some(Token::Ordinal(8.0)),
        "ninth" => Some(Token::Ordinal(9.0)),
        "tenth" => Some(Token::Ordinal(10.0)),
        "final" | "finale" | "last" => Some(Token::Final),
        _ => None,
    }
}

fn get_keyword(word: &str) -> Option<Keyword> {
    match word {
        "season" => Some(Keyword::Season),
        "s" => Some(Keyword::S),
        "series" => Some(Keyword::Series),
        "part" => Some(Keyword::Part),
        "arc" => Some(Keyword::Arc),
        "cour" => Some(Keyword::Cour),
        "episode" | "episodes" => Some(Keyword::Episode),
        "ova" => Some(Keyword::Ova),
        "ona" => Some(Keyword::Ona),
        "movie" | "film" | "theatre" | "theater" => Some(Keyword::Movie),
        "special" | "specials" => Some(Keyword::Special),
        _ => None,
    }
}

/// Title parsing and metadata consolidation utilities.
pub mod title_processor {
    use ahash::AHashSet;
    use lazy_regex::regex;

    use super::*;

    fn resolve_value_with_finality(values: impl Iterator<Item = TitleOrdinal>) -> (Option<f32>, bool) {
        let mut is_final = false;
        let mut counts: IndexMap<OrderedFloat<f32>, usize> = IndexMap::new();
        for ordinal in values {
            let TitleOrdinal::Number(val) = ordinal else {
                is_final = true;
                continue;
            };
            *counts.entry(OrderedFloat(val)).or_default() += 1;
        }

        let best_val = counts.into_iter().max_by_key(|(_, c)| *c).map(|(k, _)| *k);

        (best_val, is_final)
    }

    /// Aggregates metadata from multiple [`TitleMetadata`] instances (e.g.
    /// one per synonym) into a single [`ConsolidatedMetadata`].
    ///
    /// For each dimension (season, part, episode), the value that appears
    /// most frequently across all metadata entries wins.  The "is_final"
    /// flags are set if *any* entry contained an explicit final ordinal.
    pub fn consolidate(metadata_list: &[&TitleMetadata]) -> ConsolidatedMetadata {
        if metadata_list.is_empty() {
            return ConsolidatedMetadata::default();
        }

        let (season, is_final_season) =
            resolve_value_with_finality(metadata_list.iter().filter_map(|m| m.season));
        let (part, is_final_part) = resolve_value_with_finality(metadata_list.iter().filter_map(|m| m.part));
        let (episode, is_final_episode) =
            resolve_value_with_finality(metadata_list.iter().filter_map(|m| m.episode));
        ConsolidatedMetadata {
            season,
            part,
            episode,
            is_final_season,
            is_final_part,
            is_final_episode,
        }
    }

    fn parse_raw_token(word: &str) -> Option<Token> {
        let year_re = regex!(r"^(?:19|20)\d{2}$");
        let end_num_re = regex!(r"(\d+\.?\d*).?$");
        let ordinal_re = regex!(r"^(\d+)(?:st|nd|rd|th)\.?$");

        if year_re.is_match(word) {
            return None;
        }

        end_num_re
            .captures(word)
            .and_then(|cap| cap[1].parse().ok().map(Token::Num))
            .or_else(|| {
                ordinal_re
                    .captures(word)
                    .and_then(|cap| cap[1].parse().ok().map(Token::Ordinal))
            })
            .or_else(|| word_to_num(word))
            .or_else(|| word_to_ordinal(word))
            .or_else(|| get_keyword(word).map(Token::Keyword))
    }

    fn contains_special_chars(gap: &str) -> bool {
        static SPECIAL_CHARS: &[char] = &['(', ')', '[', ']', '<', '>', '-', ':'];
        gap.contains(SPECIAL_CHARS)
    }

    /// Tokenizes a title into a sequence of [`Token`]s.
    ///
    /// Extracts numbers, ordinals, and keywords from the normalized title.
    /// Numbers embedded in the middle of a title are only kept when adjacent
    /// to a keyword or a special separator character (e.g. `:`, `-`).
    pub fn tokenize(title: &str) -> Vec<Token> {
        let title_normalized = normalize_str(title);

        let words: Vec<(usize, &str)> = title_normalized.unicode_word_indices().collect();
        let mut tokens = Vec::new();

        for i in (1..words.len()).rev() {
            let (start, word) = words[i];

            let Some(token) = parse_raw_token(word) else {
                continue;
            };
            match token {
                Token::Keyword(_) => tokens.push(token),
                Token::Num(n) | Token::Ordinal(n) if n > 20.0 => {},
                Token::Num(_) | Token::Ordinal(_) | Token::Final => {
                    let left = words.get(i - 1);
                    let right = words.get(i + 1);

                    let special_left = left.is_some_and(|&(l_start, l_word)| {
                        let gap = &title_normalized[l_start + l_word.len()..start];
                        contains_special_chars(gap)
                    });
                    let special_right = right.is_some_and(|&(r_start, _)| {
                        let gap = &title_normalized[start + word.len()..r_start];
                        contains_special_chars(gap)
                    });

                    let kw_left = left.and_then(|(_, w)| get_keyword(w)).is_some();
                    let kw_right = right.and_then(|(_, w)| get_keyword(w)).is_some();

                    let is_last_word = i == words.len() - 1;

                    if kw_left || kw_right || special_left || special_right || is_last_word {
                        tokens.push(token);
                    }
                },
            }
        }
        tokens.reverse();
        tokens
    }

    /// Parses a title string into full [`TitleMetadata`].
    ///
    /// This is the main entry point for title metadata extraction.
    /// It tokenizes the title and then resolves season, part, and episode
    /// values from the token stream using keyword–number associations.
    ///
    /// # Example
    ///
    /// ```rust,ignore
    /// use shinden_to_anilist_core::extractor::{TitleOrdinal, title_processor};
    ///
    /// let meta = title_processor::process("Mob Psycho 100 III");
    /// assert_eq!(meta.season(), Some(TitleOrdinal::Number(3.0)));
    /// ```
    pub fn process(title: &str) -> TitleMetadata {
        let tokens = tokenize(title);
        if tokens.is_empty() {
            return TitleMetadata::default();
        }
        let mut meta = TitleMetadata {
            tokens,
            ..Default::default()
        };

        let mut used_indices = AHashSet::new();
        let mut last_ordinal: Option<(usize, TitleOrdinal)> = None;
        let mut tokens_iter = meta.tokens.iter().enumerate().peekable();
        while let Some((i, token)) = tokens_iter.next() {
            match token {
                Token::Ordinal(v) => {
                    last_ordinal = Some((i, TitleOrdinal::Number(*v)));
                },
                Token::Final => last_ordinal = Some((i, TitleOrdinal::Final)),
                Token::Keyword(kw) => {
                    let next_val = tokens_iter.peek().and_then(|(_, next_t)| match next_t {
                        Token::Num(value) => Some(TitleOrdinal::Number(*value)),
                        Token::Final => Some(TitleOrdinal::Final),
                        _ => None,
                    });

                    let mut value = None;

                    if let Some(v) = next_val {
                        value = Some(v);
                        used_indices.insert(i + 1);
                        tokens_iter.next();
                    } else if let Some((idx, v)) = last_ordinal
                        && !used_indices.contains(&idx)
                    {
                        value = Some(v);
                        used_indices.insert(idx);
                    }

                    if let Some(v) = value {
                        match () {
                            _ if kw.is_season() && meta.season.is_none() => meta.season = Some(v),
                            _ if kw.is_part() && meta.part.is_none() => meta.part = Some(v),
                            _ if kw.is_episode() && meta.episode.is_none() => meta.episode = Some(v),
                            _ => {},
                        }
                    }
                    last_ordinal = None;
                },
                Token::Num(_) => {
                    last_ordinal = None;
                },
            }
        }

        if meta.season.is_none() {
            meta.season = meta.tokens.iter().enumerate().find_map(|(i, t)| match t {
                Token::Num(v) | Token::Ordinal(v) if !used_indices.contains(&i) => {
                    Some(TitleOrdinal::Number(*v))
                },
                Token::Final if !used_indices.contains(&i) => Some(TitleOrdinal::Final),
                _ => None,
            });
        }

        meta
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn consolidated_number_and_finality_both_participate_in_matching() {
        use crate::converter::matcher::scoring::score_season;

        let final_season = title_processor::process("Example Final Season");
        let season_three = title_processor::process("Example Season 3");
        let candidate = title_processor::consolidate(&[&final_season, &season_three]);
        assert_eq!(candidate.season(), Some(3.0));
        assert!(candidate.is_final_season());
        assert_eq!(score_season(&final_season, candidate), 1.0);
        assert_eq!(score_season(&season_three, candidate), 1.0);

        let episode_two = title_processor::process("Example Episode 2");
        let episode_three = title_processor::process("Example Episode 3");
        let candidate = title_processor::consolidate(&[&episode_two]);
        assert_eq!(score_season(&episode_two, candidate), 1.0);
        assert!(score_season(&episode_three, candidate) < 1.0);
    }

    //noinspection SpellCheckingInspection
    #[test]
    fn test_extraction_cases() {
        let number = |value| Some(TitleOrdinal::Number(value));
        let cases = [
            ("Shingeki no Kyojin 1", number(1.0), None, None),
            ("snk 1", number(1.0), None, None),
            ("AOT Season 1 Part II", number(1.0), number(2.0), None),
            ("AOT Final Part 2", Some(TitleOrdinal::Final), number(2.0), None),
            ("AOT 99", None, None, None),
            ("AOT Part Final", None, Some(TitleOrdinal::Final), None),
            ("AOT Episode Last", None, None, Some(TitleOrdinal::Final)),
            ("AOT Finale", Some(TitleOrdinal::Final), None, None),
            ("AOT Last", Some(TitleOrdinal::Final), None, None),
            ("AOT Final", Some(TitleOrdinal::Final), None, None),
            ("AOT The Final", Some(TitleOrdinal::Final), None, None),
            (
                "Shingeki no Kyojin Season 2 Movie: Kakusei no Houkou",
                number(2.0),
                None,
                None,
            ),
            ("Shingeki no Kyojin 2: Kakusei no Houkou", number(2.0), None, None),
            ("Mob Psycho 100", None, None, None),
            ("Mob Psycho 100 I", number(1.0), None, None),
            ("Mob Psycho 100 II", number(2.0), None, None),
            ("Jujutsu Kaisen Movie 0", None, None, number(0.0)),
            ("Haikyuu!! 4", number(4.0), None, None),
            ("Overlord IV", number(4.0), None, None),
            ("Bleach TYBW Part 2", None, number(2.0), None),
            ("Spy x Family Cour 2", None, number(2.0), None),
            ("Spy x Family", None, None, None),
            ("First Strike", None, None, None),
            ("Shakugan no Shana III (Final)", number(3.0), None, None),
            (
                "Attack on Titan Final Part Two",
                Some(TitleOrdinal::Final),
                number(2.0),
                None,
            ),
            ("Attack on Titan 3 Part Two", number(3.0), number(2.0), None),
            ("Attack on Titan: 3 Part Two", number(3.0), number(2.0), None),
            ("Mob Psycho 100 III", number(3.0), None, None),
            ("Golden Kamuy 4th Season", number(4.0), None, None),
            ("The Rising of the Shield Hero S3", number(3.0), None, None),
            ("Made in Abyss Movie 2", None, None, number(2.0)),
            ("Kaguya-sama: Love is War - Ultra Romantic", None, None, None),
            ("Dr. Stone: New World Part 2", None, number(2.0), None),
            ("Mushoku Tensei II Cour 2", number(2.0), number(2.0), None),
            ("Oshi no Ko Episode 0", None, None, number(0.0)),
            ("Chainsaw Man Movie: Reze-hen", None, None, None),
            ("Boku no Hero Academia 6th Season", number(6.0), None, None),
            ("Monogatari Series: Second Season", number(2.0), None, None),
            ("Re:Zero Season 2 Part 2", number(2.0), number(2.0), None),
        ];
        for (input, s, p, e) in cases {
            let res = title_processor::process(input);
            assert_eq!(res.season, s, "Failed Season, {}", input);
            assert_eq!(res.part, p, "Failed Part, {}", input);
            assert_eq!(res.episode, e, "Failed Episode, {}", input);
        }
    }
}
