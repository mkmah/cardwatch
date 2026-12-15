//! Port of pdfplumber 0.11 `Page.extract_text()` (layout=False, default tolerances).
//!
//! The parsers were written against pdfplumber's text, so reproducing its word and line grouping
//! lets them run unchanged. Upright and rotated runs group differently, ligatures expand, and each
//! char's top and bottom come from its baseline and the font's descent (see `pdf::font_descents`).

#[derive(Clone, Debug)]
pub struct Ch {
    pub x0: f32,
    pub x1: f32,
    pub top: f32,
    pub bottom: f32,
    pub upright: bool,
    pub c: char,
}

const X_TOLERANCE: f32 = 3.0;
const Y_TOLERANCE: f32 = 3.0;

/// pdfplumber's `cluster_list`: sorted distinct values, a new cluster wherever the gap to the
/// previous value exceeds `tol`. Returns each input's cluster id.
fn cluster_ids(vals: &[f32], tol: f32) -> Vec<usize> {
    let mut sorted = vals.to_vec();
    sorted.sort_by(f32::total_cmp);
    sorted.dedup();
    let mut ids = vec![0usize; sorted.len()];
    for i in 1..sorted.len() {
        ids[i] = ids[i - 1] + usize::from(sorted[i] > sorted[i - 1] + tol);
    }
    vals.iter().map(|v| ids[sorted.binary_search_by(|x| x.total_cmp(v)).expect("value present")]).collect()
}

/// pdfplumber's `cluster_objects`: groups in cluster order, input order kept within a group.
fn cluster(chars: &[Ch], key: impl Fn(&Ch) -> f32, tol: f32) -> Vec<Vec<Ch>> {
    let ids = cluster_ids(&chars.iter().map(&key).collect::<Vec<_>>(), tol);
    let mut tagged: Vec<(usize, &Ch)> = ids.into_iter().zip(chars).collect();
    tagged.sort_by_key(|(id, _)| *id);
    let mut out: Vec<Vec<Ch>> = Vec::new();
    let mut last = usize::MAX;
    for (id, ch) in tagged {
        if id != last {
            out.push(Vec::new());
            last = id;
        }
        out.last_mut().expect("pushed").push(ch.clone());
    }
    out
}

struct Word {
    top: f32,
    text: String,
}

fn expand_ligature(c: char, out: &mut String) {
    let s = match c {
        'ﬀ' => "ff",
        'ﬃ' => "ffi",
        'ﬄ' => "ffl",
        'ﬁ' => "fi",
        'ﬂ' => "fl",
        'ﬆ' | 'ﬅ' => "st",
        _ => {
            out.push(c);
            return;
        }
    };
    out.push_str(s);
}

fn flush(cur: &mut Vec<Ch>, words: &mut Vec<Word>) {
    if cur.is_empty() {
        return;
    }
    let top = cur.iter().map(|c| c.top).fold(f32::INFINITY, f32::min);
    let mut text = String::new();
    for c in cur.iter() {
        expand_ligature(c.c, &mut text);
    }
    words.push(Word { top, text });
    cur.clear();
}

/// Upright runs: lines by top, chars by x0. Rotated runs: lines by x0, chars by (top, bottom).
fn words_of(run: &[Ch], words: &mut Vec<Word>) {
    let upright = run[0].upright;
    let lines = if upright { cluster(run, |c| c.top, Y_TOLERANCE) } else { cluster(run, |c| c.x0, X_TOLERANCE) };
    for mut line in lines {
        if upright {
            line.sort_by(|a, b| a.x0.total_cmp(&b.x0));
        } else {
            line.sort_by(|a, b| a.top.total_cmp(&b.top).then(a.bottom.total_cmp(&b.bottom)));
        }
        let mut cur: Vec<Ch> = Vec::new();
        for ch in line {
            if ch.c.is_whitespace() {
                flush(&mut cur, words);
                continue;
            }
            if let Some(p) = cur.last() {
                let breaks = if upright {
                    ch.x0 < p.x0 || ch.x0 > p.x1 + X_TOLERANCE || (ch.top - p.top).abs() > Y_TOLERANCE
                } else {
                    ch.top < p.top || ch.top > p.bottom + Y_TOLERANCE || (ch.x0 - p.x0).abs() > X_TOLERANCE
                };
                if breaks {
                    flush(&mut cur, words);
                }
            }
            cur.push(ch);
        }
        flush(&mut cur, words);
    }
}

/// One page's chars, in content-stream order, to pdfplumber-equivalent text.
pub fn page_text(chars: &[Ch]) -> String {
    let mut words = Vec::new();
    for run in chars.chunk_by(|a, b| a.upright == b.upright) {
        words_of(run, &mut words);
    }
    // chars_to_textmap(presorted=True): line ids by top, a newline wherever the id changes.
    let ids = cluster_ids(&words.iter().map(|w| w.top).collect::<Vec<_>>(), Y_TOLERANCE);
    let mut out = String::new();
    for (k, w) in words.iter().enumerate() {
        if k > 0 {
            out.push(if ids[k] == ids[k - 1] { ' ' } else { '\n' });
        }
        out.push_str(&w.text);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ch(c: char, x0: f32, top: f32) -> Ch {
        Ch { x0, x1: x0 + 5.0, top, bottom: top + 10.0, upright: true, c }
    }

    #[test]
    fn groups_words_and_lines_like_pdfplumber() {
        let chars = vec![
            ch('B', 15.0, 50.0),
            ch('A', 10.0, 50.0),
            ch(' ', 25.0, 50.0),
            ch('C', 40.0, 51.5),
            ch('ﬁ', 10.0, 70.0),
        ];
        assert_eq!(page_text(&chars), "AB C\nfi");
    }
}
