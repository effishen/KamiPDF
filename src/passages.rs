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

// Build the full list locally before requesting consent. A section may start mid-page.
pub struct Summary {
    pub sections: Vec<String>,
    pub pages: Vec<usize>,
    pub skipped: Vec<usize>,
    pub requests: usize,
}
impl Summary {
    pub fn prepare(bytes: &Bytes, pages: &[usize]) -> Result<Self> {
        let doc = lopdf::Document::load_mem(bytes)?;
        let mut plan = Self {
            sections: vec![],
            pages: vec![],
            skipped: vec![],
            requests: 0,
        };
        let mut section = String::new();
        for &page in pages {
            let data = doc.extract_text_with_limit(&[page as u32 + 1], 16_000_000)?;
            if data.trim().is_empty() {
                plan.skipped.push(page);
                continue;
            }
            plan.pages.push(page);
            let mut rest = data.trim();
            let heading = format!("Page {}\n", page + 1);
            while !rest.is_empty() {
                if section.len() + heading.len() + 128 > 16_000 {
                    plan.sections.push(std::mem::take(&mut section));
                    ensure!(
                        plan.sections.len() < 128,
                        "Select fewer pages for the summary."
                    );
                }
                section += &heading;
                let mut end = (16_000 - section.len() - 1).min(rest.len());
                while !rest.is_char_boundary(end) {
                    end -= 1;
                }
                if end < rest.len() {
                    if let Some(i) = rest[..end]
                        .rfind(char::is_whitespace)
                        .filter(|i| *i > end / 2)
                    {
                        end = i + 1
                    }
                }
                section += &rest[..end];
                section.push('\n');
                rest = &rest[end..];
            }
        }
        if !section.is_empty() {
            plan.sections.push(section);
        }
        ensure!(!plan.sections.is_empty(), "No text found. Use OCR first.");
        let mut n = plan.sections.len();
        loop {
            plan.requests += n;
            if n == 1 {
                break;
            }
            n = n.div_ceil(4);
        }
        Ok(plan)
    }
    pub fn run(
        self,
        mut send: impl FnMut(&str, &str) -> Result<String>,
    ) -> Result<(String, Vec<usize>)> {
        let mut current = self.sections;
        let mut first = true;
        loop {
            let mut next = vec![];
            for batch in current.chunks(if first { 1 } else { 4 }) {
                let prompt = if first {
                    "Summarize the supplied pages in under 350 words. Keep important details, dates, numbers and qualifications."
                } else {
                    "Combine these section summaries into one summary under 350 words. Remove repetition. Preserve important facts and the original page citations."
                };
                let answer = send(&question(prompt), &batch.join("\n\n"))?;
                ensure!(
                    !answer.trim().is_empty() && answer.len() <= 8000,
                    "The model returned an empty or very long summary. Try a different model."
                );
                next.push(answer);
            }
            if next.len() == 1 {
                return Ok((next.pop().unwrap(), self.pages));
            }
            first = false;
            current = next;
        }
    }
}
