use crate::pdf::Bytes;
use anyhow::{Result, ensure};
use std::collections::HashSet;
pub struct Passage {
    pub page: usize,
    pub text: String,
    pub include: bool,
    score: u32,
}
fn words(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 1 || w.as_bytes().first().is_some_and(u8::is_ascii_digit))
        .map(str::to_lowercase)
}
pub fn search(doc: &Bytes, query: &str, pages: &[usize]) -> Result<Vec<Passage>> {
    let ignored = [
        "the", "and", "for", "from", "this", "that", "are", "does", "can", "with", "what", "when",
        "who", "how", "which", "why", "is", "it", "about", "was", "will", "in", "to", "of", "on",
        "me", "do", "tell", "please", "where",
    ];
    let terms = words(query)
        .filter(|w| !ignored.contains(&w.as_str()))
        .take(80)
        .collect::<HashSet<_>>();
    ensure!(!terms.is_empty(), "Enter a question with a topic.");
    let pdf = lopdf::Document::load_mem(doc)?;
    let mut best = Vec::new();
    for &page in pages {
        let text = pdf.extract_text_with_limit(&[page as u32 + 1], 16_000_000)?;
        let mut chars = text.chars().peekable();
        while chars.peek().is_some() {
            let mut part: String = chars.by_ref().take(1500).collect();
            for c in chars.by_ref().take(60) {
                part.push(c);
                if c.is_whitespace() {
                    break;
                }
            }
            let mut found = HashSet::new();
            let mut count = 0u32;
            for token in words(&part) {
                if terms.contains(&token) {
                    found.insert(token);
                    count += 1;
                }
            }
            if count == 0 {
                continue;
            }
            let score = found.len() as u32 * 30 + count.min(12);
            best.push(Passage {
                page,
                text: part,
                include: true,
                score,
            });
            best.sort_by_key(|p| std::cmp::Reverse(p.score));
            best.truncate(8);
        }
    }
    ensure!(
        !best.is_empty(),
        "No matching text. Try another term or use OCR."
    );
    Ok(best)
}
pub fn prepare(list: &[Passage]) -> Result<(String, Vec<usize>)> {
    let mut text = String::new();
    let mut ids = vec![];
    for item in list.iter().filter(|p| p.include) {
        text += &format!("Page {}\n{}\n", item.page + 1, item.text);
        if !ids.contains(&item.page) {
            ids.push(item.page)
        }
    }
    ensure!(!ids.is_empty(), "Select one or more passages.");
    Ok((text, ids))
}
pub fn citations(answer: &str, sent: &[usize]) -> Vec<usize> {
    let allowed: HashSet<_> = sent.iter().copied().collect();
    let mut links = vec![];
    for rest in answer.split("[p.").skip(1).take(1000) {
        let Some((n, _)) = rest.split_once(']') else {
            continue;
        };
        if let Some(p) = n
            .trim()
            .parse::<usize>()
            .ok()
            .and_then(|n| n.checked_sub(1))
        {
            if allowed.contains(&p) && !links.contains(&p) {
                links.push(p)
            }
        }
    }
    links
}
pub fn question(s: &str) -> String {
    format!(
        "{s}\nCite supporting PDF pages as [p. 3] using the supplied page numbers. If the text is insufficient, say so."
    )
}
