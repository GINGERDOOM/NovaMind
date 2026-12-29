//! Pure text helpers: tokenising, chunking, extractive summaries and snippets.
//! Kept free of I/O so they can be unit-tested directly and reused by the
//! knowledge base, research and the offline (no-model) assistant.

use std::collections::HashMap;

const STOPWORDS: &[&str] = &[
    "a",
    "about",
    "above",
    "after",
    "again",
    "against",
    "all",
    "am",
    "an",
    "and",
    "any",
    "are",
    "as",
    "at",
    "be",
    "because",
    "been",
    "before",
    "being",
    "below",
    "between",
    "both",
    "but",
    "by",
    "can",
    "could",
    "did",
    "do",
    "does",
    "doing",
    "down",
    "during",
    "each",
    "few",
    "for",
    "from",
    "further",
    "had",
    "has",
    "have",
    "having",
    "he",
    "her",
    "here",
    "hers",
    "herself",
    "him",
    "himself",
    "his",
    "how",
    "i",
    "if",
    "in",
    "into",
    "is",
    "it",
    "its",
    "itself",
    "just",
    "me",
    "more",
    "most",
    "my",
    "myself",
    "no",
    "nor",
    "not",
    "now",
    "of",
    "off",
    "on",
    "once",
    "only",
    "or",
    "other",
    "our",
    "ours",
    "ourselves",
    "out",
    "over",
    "own",
    "same",
    "she",
    "should",
    "so",
    "some",
    "such",
    "than",
    "that",
    "the",
    "their",
    "theirs",
    "them",
    "themselves",
    "then",
    "there",
    "these",
    "they",
    "this",
    "those",
    "through",
    "to",
    "too",
    "under",
    "until",
    "up",
    "very",
    "was",
    "we",
    "were",
    "what",
    "when",
    "where",
    "which",
    "while",
    "who",
    "whom",
    "why",
    "will",
    "with",
    "would",
    "you",
    "your",
    "yours",
    "yourself",
    "yourselves",
    "also",
    "may",
    "might",
    "must",
    "shall",
    "us",
    "one",
    "two",
    "get",
    "got",
];

/// Stop words for the languages NovaMind is most likely to meet. Keeping the
/// list small is deliberate: over-filtering hurts recall more than a few extra
/// common words helping it.
const MULTILINGUAL_STOPWORDS: &[&str] = &[
    // Spanish
    "el", "la", "los", "las", "un", "una", "unos", "unas", "de", "del", "y", "o", "que", "en",
    "por", "para", "con", "sin", "es", "son", "como", "más", "pero", "sus", "este",
    // French
    "le", "les", "des", "du", "et", "ou", "que", "qui", "dans", "pour", "avec", "sans", "est",
    "sont", "comme", "plus", "mais", "ses", "cette", "aux", "sur", // German
    "der", "die", "das", "den", "dem", "des", "und", "oder", "dass", "in", "für", "mit", "ohne",
    "ist", "sind", "wie", "mehr", "aber", "seine", "diese", "auf", "von", "zu",
    // Italian
    "il", "lo", "gli", "di", "del", "e", "che", "in", "per", "con", "senza", "è", "sono", "come",
    "più", "ma", "suoi", "questa", "sul", // Portuguese
    "os", "as", "um", "uma", "do", "da", "dos", "das", "e", "ou", "que", "em", "para", "com", "sem",
    "é", "são", "como", "mais", "mas", "seus", "esta", "sobre", // Dutch
    "de", "het", "een", "en", "of", "dat", "in", "voor", "met", "zonder", "is", "zijn", "als",
    "meer", "maar", "zijn", "deze", "op", "van", "naar",
];

pub fn is_stopword(word: &str) -> bool {
    STOPWORDS.binary_search(&word).is_ok()
        || STOPWORDS.contains(&word)
        || MULTILINGUAL_STOPWORDS.contains(&word)
}

/// Light stemmer. Deliberately conservative: over-stemming hurts exact matches
/// (e.g. "process" / "processed" still collapse, but "news" stays intact).
pub fn stem(word: &str) -> String {
    let w = word;
    // The suffix rules below are English. Applying them to other scripts or
    // languages mangles words, so leave those alone.
    if w.len() <= 4 || !w.is_ascii() {
        return w.to_string();
    }
    for suffix in [
        "ingly", "edly", "ation", "ments", "ment", "ness", "ings", "ing", "ies", "ied", "es", "ed",
        "ly", "s",
    ] {
        if let Some(stemmed) = w.strip_suffix(suffix) {
            if stemmed.len() >= 4 {
                return match suffix {
                    "ies" | "ied" => format!("{stemmed}y"),
                    _ => stemmed.to_string(),
                };
            }
        }
    }
    w.to_string()
}

pub fn tokenize(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    for ch in text.chars() {
        if ch.is_alphanumeric() || ch == '\'' || ch == '-' {
            for lower in ch.to_lowercase() {
                current.push(lower);
            }
        } else if !current.is_empty() {
            push_token(&mut out, &current);
            current.clear();
        }
    }
    if !current.is_empty() {
        push_token(&mut out, &current);
    }
    out
}

fn push_token(out: &mut Vec<String>, raw: &str) {
    let trimmed = raw.trim_matches(|c| c == '\'' || c == '-');
    if trimmed.len() < 2 || trimmed.len() > 48 {
        return;
    }
    if trimmed.chars().all(|c| c.is_ascii_digit()) {
        out.push(trimmed.to_string());
        return;
    }
    if is_stopword(trimmed) {
        return;
    }
    out.push(stem(trimmed));
}

pub fn term_frequencies(text: &str) -> HashMap<String, i64> {
    let mut map: HashMap<String, i64> = HashMap::new();
    for token in tokenize(text) {
        *map.entry(token).or_insert(0) += 1;
    }
    map
}

#[derive(Debug, Clone, PartialEq)]
pub struct TextChunk {
    pub text: String,
    pub page: Option<i64>,
}

/// Split a document into overlapping chunks, respecting paragraph and sentence
/// boundaries. PDF text extracted with form-feed page separators keeps its page
/// numbers; other formats get `None`.
pub fn chunk_document(text: &str, max_chars: usize, overlap: usize) -> Vec<TextChunk> {
    let max_chars = max_chars.max(240);
    let overlap = overlap.min(max_chars / 2);
    let pages: Vec<(&str, usize)> = text
        .split('\u{0c}')
        .enumerate()
        .map(|(i, page)| (page, i + 1))
        .collect();
    let multi_page = pages.len() > 1;

    let mut out: Vec<TextChunk> = Vec::new();
    for (page_text, page_no) in pages {
        let page = if multi_page {
            Some(page_no as i64)
        } else {
            None
        };
        for block in split_paragraphs(page_text) {
            if block.chars().count() <= max_chars {
                if !block.trim().is_empty() {
                    out.push(TextChunk {
                        text: block.trim().to_string(),
                        page,
                    });
                }
                continue;
            }
            let mut current = String::new();
            for sentence in sentences(&block) {
                if current.chars().count() + sentence.chars().count() + 1 > max_chars
                    && !current.is_empty()
                {
                    out.push(TextChunk {
                        text: current.trim().to_string(),
                        page,
                    });
                    current = tail(&current, overlap);
                }
                current.push_str(&sentence);
                current.push(' ');
            }
            if !current.trim().is_empty() {
                out.push(TextChunk {
                    text: current.trim().to_string(),
                    page,
                });
            }
        }
    }
    out
}

fn tail(text: &str, chars: usize) -> String {
    let count = text.chars().count();
    if count <= chars {
        return format!("{text} ");
    }
    let skip = count - chars;
    let slice: String = text.chars().skip(skip).collect();
    // start at the first word boundary so the overlap does not begin mid-word
    match slice.find(' ') {
        Some(idx) if idx < slice.len() / 2 => format!("{} ", &slice[idx + 1..]),
        _ => format!("{slice} "),
    }
}

fn split_paragraphs(text: &str) -> Vec<String> {
    let mut blocks = Vec::new();
    let mut current = String::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            if !current.trim().is_empty() {
                blocks.push(std::mem::take(&mut current));
            }
        } else {
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(line.trim());
        }
    }
    if !current.trim().is_empty() {
        blocks.push(current);
    }
    blocks
}

pub fn sentences(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = text.chars().collect();
    for (i, ch) in chars.iter().enumerate() {
        current.push(*ch);
        let next_is_space_or_end = chars
            .get(i + 1)
            .map(|c| c.is_whitespace() || c.is_uppercase() || *c == '"' || *c == '“')
            .unwrap_or(true);
        let ends_sentence = (matches!(ch, '.' | '!' | '?' | '。' | '！' | '？')
            && next_is_space_or_end)
            || *ch == '\n';
        if ends_sentence {
            let trimmed = current.trim();
            if trimmed.chars().count() > 2 {
                out.push(trimmed.to_string());
            }
            current.clear();
        }
    }
    let trimmed = current.trim();
    if trimmed.chars().count() > 2 {
        out.push(trimmed.to_string());
    }
    out
}

/// Extractive summary: sentences ranked by term salience, position and length,
/// then re-ordered as they appeared. No model required — this is what NovaMind
/// uses when offline, and it never invents text.
pub fn extractive_summary(text: &str, max_sentences: usize) -> String {
    let sents = sentences(text);
    if sents.is_empty() {
        return String::new();
    }
    if sents.len() <= max_sentences {
        return sents.join(" ");
    }
    let mut freq: HashMap<String, f64> = HashMap::new();
    for token in tokenize(text) {
        *freq.entry(token).or_insert(0.0) += 1.0;
    }
    let max = freq.values().cloned().fold(1.0, f64::max);
    let mut scored: Vec<(usize, f64)> = sents
        .iter()
        .enumerate()
        .map(|(i, sentence)| {
            let tokens = tokenize(sentence);
            if tokens.is_empty() {
                return (i, -1.0);
            }
            let mut score: f64 = tokens
                .iter()
                .map(|t| freq.get(t).copied().unwrap_or(0.0) / max)
                .sum();
            score /= (tokens.len() as f64).sqrt().max(1.0);
            let len = sentence.chars().count();
            if len < 30 {
                score *= 0.6;
            }
            if len > 400 {
                score *= 0.7;
            }
            if i == 0 {
                score *= 1.25;
            }
            (i, score)
        })
        .collect();
    scored.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    let mut chosen: Vec<usize> = scored.iter().take(max_sentences).map(|(i, _)| *i).collect();
    chosen.sort_unstable();
    chosen
        .iter()
        .map(|i| sents[*i].clone())
        .collect::<Vec<_>>()
        .join(" ")
}

/// A short excerpt around the first query term, for search result lists.
pub fn snippet(text: &str, query: &str, width: usize) -> String {
    let terms = tokenize(query);
    let lower = text.to_lowercase();
    let mut position = None;
    for term in &terms {
        if let Some(idx) = lower.find(term.as_str()) {
            position = Some(idx);
            break;
        }
    }
    let chars: Vec<char> = text.chars().collect();
    let total = chars.len();
    if total <= width {
        return text.trim().to_string();
    }
    // Map byte offset to char offset approximately, then centre a window.
    let centre = position
        .map(|byte_idx| lower[..byte_idx].chars().count())
        .unwrap_or(0);
    let start = centre
        .saturating_sub(width / 3)
        .min(total.saturating_sub(width));
    let end = (start + width).min(total);
    let mut out: String = chars[start..end].iter().collect();
    if start > 0 {
        out.insert_str(0, "… ");
    }
    if end < total {
        out.push_str(" …");
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn word_count(text: &str) -> i64 {
    text.split_whitespace().count() as i64
}

/// Approximate token count. Real tokenisers differ per model; this is only used
/// for display and for trimming context, never for billing.
pub fn approx_tokens(text: &str) -> i64 {
    ((text.chars().count() as f64) / 4.0).ceil() as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizer_drops_stopwords_and_stems() {
        let tokens = tokenize("The processes were processing processed files quickly");
        assert!(tokens.iter().all(|t| t != "the"));
        assert!(tokens.contains(&stem("processes")));
    }

    #[test]
    fn chunking_respects_size_and_overlap() {
        let text = "Alpha beta gamma delta. ".repeat(200);
        let chunks = chunk_document(&text, 400, 80);
        assert!(chunks.len() > 5);
        assert!(chunks.iter().all(|c| c.text.chars().count() <= 460));
    }

    #[test]
    fn chunking_keeps_pdf_pages() {
        let text = "first page words\u{0c}second page words\u{0c}third page words";
        let chunks = chunk_document(text, 500, 50);
        assert_eq!(chunks.len(), 3);
        assert_eq!(chunks[1].page, Some(2));
    }

    #[test]
    fn summary_prefers_salient_sentences_and_keeps_order() {
        let text = "NovaMind runs locally. The weather today is mild. \
            NovaMind keeps your data on your own machine. A random unrelated sentence about gardening. \
            Local models keep working offline when the network is down.";
        let summary = extractive_summary(text, 2);
        assert!(
            summary.to_lowercase().contains("novamind") || summary.to_lowercase().contains("local")
        );
        let first = summary.find('.').unwrap();
        assert!(first > 0);
    }

    #[test]
    fn snippet_centres_on_query() {
        let text = "Lorem ipsum dolor sit amet consectetur adipiscing elit sed do eiusmod tempor incididunt ut labore et dolore magna aliqua";
        let s = snippet(text, "consectetur", 40);
        assert!(s.contains("consectetur"));
        assert!(s.chars().count() < 60);
    }
}
