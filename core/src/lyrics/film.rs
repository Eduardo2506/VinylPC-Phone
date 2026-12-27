use std::collections::HashMap;

const STEP: f64 = 0.4;
const FARTHEST: f64 = 180.0;
const FEWEST: usize = 4;

fn plain(text: &str) -> Vec<String> {
    let folded: String = text.to_lowercase().chars().filter(|c| *c != '\'' && *c != '’').map(|c| if c.is_alphanumeric() { bare(c) } else { ' ' }).collect();
    folded.split_whitespace().map(str::to_string).collect()
}

fn bare(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
        'ú' | 'ù' | 'û' | 'ü' => 'u',
        'ñ' => 'n',
        'ç' => 'c',
        other => other,
    }
}

pub fn shift(song: &[(f64, String)], film: &[(f64, String)]) -> Option<f64> {
    let heard: Vec<(f64, String)> = film
        .iter()
        .enumerate()
        .flat_map(|(i, (at, text))| {
            let words = plain(text);
            let until = film.get(i + 1).map_or(at + 3.0, |n| n.0).clamp(at + 0.3, at + 6.0);
            let each = (until - at) / words.len().max(1) as f64;
            words.into_iter().enumerate().map(move |(k, w)| (at + each * k as f64, w)).collect::<Vec<_>>()
        })
        .collect();
    let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, (_, word)) in heard.iter().enumerate() {
        places.entry(word).or_default().push(i);
    }
    let mut gaps: Vec<(f64, usize)> = Vec::new();
    for (line, (at, text)) in song.iter().enumerate() {
        let words = plain(text);
        if words.len() < 3 {
            continue;
        }
        for &i in places.get(words[0].as_str()).into_iter().flatten() {
            let alike = words.iter().take(5).enumerate().skip(1).filter(|(k, w)| heard.get(i + k).is_some_and(|(_, h)| h == *w)).count();
            if alike >= 2 && (heard[i].0 - at).abs() <= FARTHEST {
                gaps.push((heard[i].0 - at, line));
            }
        }
    }
    let votes = |middle: f64| {
        let mut lines: Vec<usize> = gaps.iter().filter(|(g, _)| (g - middle).abs() <= STEP * 2.0).map(|(_, l)| *l).collect();
        lines.sort_unstable();
        lines.dedup();
        lines.len()
    };
    let best = gaps.iter().map(|(g, _)| *g).max_by(|a, b| votes(*a).cmp(&votes(*b)).then(b.abs().total_cmp(&a.abs())))?;
    let count = votes(best);
    let rival = gaps.iter().filter(|(g, _)| (g - best).abs() > STEP * 5.0).map(|(g, _)| votes(*g)).max().unwrap_or(0);
    if count < FEWEST || count * 3 < rival * 4 {
        return None;
    }
    let mut near: Vec<f64> = gaps.iter().map(|(g, _)| *g).filter(|g| (g - best).abs() <= STEP * 2.0).collect();
    near.sort_by(f64::total_cmp);
    Some(near[near.len() / 2])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(all: &[(f64, &str)]) -> Vec<(f64, String)> {
        all.iter().map(|(t, w)| (*t, w.to_string())).collect()
    }

    const SONG: [(f64, &str); 6] = [
        (10.0, "Y no puedo sacarte de mi mente"),
        (14.0, "Y no quiero hablar con otra gente"),
        (18.0, "Sabiendo que siempre he sido un tímido"),
        (22.0, "Rozo lo cínico pa' reconocer"),
        (40.0, "Y no puedo sacarte de mi mente"),
        (44.0, "Y no quiero hablar con otra gente"),
    ];

    #[test]
    fn a_film_with_an_opening_scene_is_lined_up() {
        let film: Vec<(f64, String)> = SONG.iter().map(|(t, w)| (t + 32.5, w.to_uppercase())).collect();
        let found = shift(&lines(&SONG), &film).unwrap();
        assert!((found - 32.5).abs() < 0.3, "{found}");
    }

    #[test]
    fn the_same_timing_needs_no_shift_and_other_words_give_none() {
        assert!(shift(&lines(&SONG), &lines(&SONG)).unwrap().abs() < 0.1);
        let other = lines(&[(3.0, "nothing here is the same"), (9.0, "at all in any way")]);
        assert_eq!(shift(&lines(&SONG), &other), None);
        assert_eq!(shift(&[], &other), None);
    }
}
