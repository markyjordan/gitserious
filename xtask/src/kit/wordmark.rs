//! A wordmark drawn in terminal block characters, as SVG.

/// How one SVG draws the wordmark.
pub struct Style {
    pub text: &'static str,
    /// `None` leaves the background transparent.
    pub background: Option<&'static str>,
    /// Empty pixels around the wordmark on every side.
    pub padding: usize,
}

/// A terminal cell is about twice as tall as wide, so each cell becomes a top and a bottom
/// square pixel.
fn halves(glyph: char) -> Option<(bool, bool)> {
    match glyph {
        '█' => Some((true, true)),
        '▀' => Some((true, false)),
        '▄' => Some((false, true)),
        ' ' => Some((false, false)),
        _ => None,
    }
}

/// The pixels of `rows`, two pixel rows per text row, or why `rows` is not a wordmark.
pub fn pixels(rows: &[String]) -> Result<Vec<Vec<bool>>, String> {
    let widths: Vec<usize> = rows.iter().map(|row| row.chars().count()).collect();
    if widths.windows(2).any(|pair| pair[0] != pair[1]) {
        return Err(format!("the wordmark rows are ragged: widths {widths:?}"));
    }
    let mut grid = Vec::new();
    for (y, row) in rows.iter().enumerate() {
        let mut top = Vec::new();
        let mut bottom = Vec::new();
        for (x, glyph) in row.chars().enumerate() {
            let (upper, lower) = halves(glyph).ok_or_else(|| {
                format!(
                    "wordmark row {} column {} is {glyph:?}, not a block",
                    y + 1,
                    x + 1
                )
            })?;
            top.push(upper);
            bottom.push(lower);
        }
        grid.extend([top, bottom]);
    }
    Ok(grid)
}

/// Each run of filled pixels in `row`, as its start and length.
fn runs(row: &[bool]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut start = None;
    for (x, filled) in row.iter().chain([&false]).enumerate() {
        match (filled, start) {
            (true, None) => start = Some(x),
            (false, Some(from)) => {
                found.push((from, x - from));
                start = None;
            }
            _ => {}
        }
    }
    found
}

/// The SVG of `grid` in `style`, `scale` device pixels per pixel so every edge is crisp.
pub fn svg(grid: &[Vec<bool>], style: &Style, title: &str, scale: usize) -> String {
    let pad = style.padding;
    let width = grid.first().map_or(0, Vec::len) + 2 * pad;
    let height = grid.len() + 2 * pad;
    let path: String = grid
        .iter()
        .enumerate()
        .flat_map(|(y, row)| {
            runs(row)
                .into_iter()
                .map(move |(x, run)| format!("M{} {}h{run}v1h-{run}z", pad + x, pad + y))
        })
        .collect();
    let background = style.background.map_or_else(String::new, |fill| {
        format!("<rect width=\"{width}\" height=\"{height}\" fill=\"{fill}\"/>\n")
    });
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {width} {height}\" \
         width=\"{}\" height=\"{}\" role=\"img\">\n<title>{title}</title>\n{background}\
         <path fill=\"{}\" shape-rendering=\"crispEdges\" d=\"{path}\"/>\n</svg>\n",
        width * scale,
        height * scale,
        style.text
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_blocks_become_top_and_bottom_pixels() {
        assert_eq!(
            pixels(&["▄█▀ ".to_owned()]),
            Ok(vec![
                vec![false, true, true, false],
                vec![true, true, false, false]
            ])
        );
    }

    #[test]
    fn ragged_rows_and_other_characters_are_refused() {
        assert_eq!(
            pixels(&["██".to_owned(), "█".to_owned()]),
            Err("the wordmark rows are ragged: widths [2, 1]".to_owned())
        );
        assert_eq!(
            pixels(&["█x".to_owned()]),
            Err("wordmark row 1 column 2 is 'x', not a block".to_owned())
        );
    }

    #[test]
    fn each_run_of_pixels_is_one_path_segment() {
        let style = Style {
            text: "#fff",
            background: Some("#000"),
            padding: 1,
        };

        assert_eq!(
            svg(&[vec![true, true, false, true]], &style, "mark", 8),
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 6 3\" width=\"48\" \
             height=\"24\" role=\"img\">\n<title>mark</title>\n\
             <rect width=\"6\" height=\"3\" fill=\"#000\"/>\n\
             <path fill=\"#fff\" shape-rendering=\"crispEdges\" d=\"M1 1h2v1h-2zM4 1h1v1h-1z\"/>\n\
             </svg>\n"
        );
    }
}
