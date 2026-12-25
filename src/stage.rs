//! Stage definition and parser.
//!
//! Stage files are plain text:
//! ```text
//! # roster: BBBBBBBBBBBBBBBBBBBB
//! ..........................
//! ... 26 rows of 26 chars ...
//! ```
//! Map characters: `.` empty, `B` brick, `S` steel, `W` water, `T` trees, `I` ice,
//! `G` brush (hides tanks; cut away by 3+ star shells).
//! The base eagle and its brick ring are inserted automatically at the bottom
//! centre, overwriting whatever the map has in that reserved area.

use crate::grid::{Cell, Grid, BASE_CELLS, BASE_RING, PLAYER_START, SPAWN_POINTS};
use crate::tank::TankKind;
use crate::{ENEMIES_PER_STAGE, GRID_N};

/// Enemy indices (0-based spawn order) that carry a power-up when destroyed:
/// the 4th, 11th and 18th enemies of every stage.
pub const BONUS_INDICES: [usize; 3] = [3, 10, 17];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stage {
    pub roster: [TankKind; ENEMIES_PER_STAGE],
    pub grid: Grid,
}

pub fn parse_stage(text: &str) -> Result<Stage, String> {
    let mut roster: Option<[TankKind; ENEMIES_PER_STAGE]> = None;
    let mut rows: Vec<&str> = Vec::new();

    for (ln, raw) in text.lines().enumerate() {
        let line = raw.trim_end_matches(['\r', ' ', '\t']);
        if line.is_empty() {
            continue;
        }
        if let Some(comment) = line.strip_prefix('#') {
            if let Some(list) = comment.trim().strip_prefix("roster:") {
                let compact: String = list.chars().filter(|c| !c.is_whitespace()).collect();
                let chars: Vec<char> = compact.chars().collect();
                if chars.len() != ENEMIES_PER_STAGE {
                    return Err(format!(
                        "line {}: roster needs {ENEMIES_PER_STAGE} entries, got {}",
                        ln + 1,
                        chars.len()
                    ));
                }
                let mut arr = [TankKind::Basic; ENEMIES_PER_STAGE];
                for (i, ch) in chars.into_iter().enumerate() {
                    arr[i] = match ch.to_ascii_uppercase() {
                        'B' => TankKind::Basic,
                        'F' => TankKind::Fast,
                        'P' => TankKind::Power,
                        'A' => TankKind::Armor,
                        other => {
                            return Err(format!("line {}: unknown roster entry '{other}'", ln + 1))
                        }
                    };
                }
                roster = Some(arr);
            }
            continue;
        }
        rows.push(line);
    }

    let roster = roster.ok_or_else(|| "missing `# roster:` header".to_string())?;
    if rows.len() != GRID_N {
        return Err(format!("map needs {GRID_N} rows, got {}", rows.len()));
    }

    let mut cells = [[Cell::Empty; GRID_N]; GRID_N];
    for (y, row) in rows.iter().enumerate() {
        let chars: Vec<char> = row.chars().collect();
        if chars.len() != GRID_N {
            return Err(format!(
                "row {}: expected {GRID_N} columns, got {}",
                y + 1,
                chars.len()
            ));
        }
        for (x, ch) in chars.into_iter().enumerate() {
            cells[y][x] = match ch {
                '.' | ' ' => Cell::Empty,
                'B' => Cell::Brick,
                'S' => Cell::Steel,
                'W' => Cell::Water,
                'T' => Cell::Trees,
                'I' => Cell::Ice,
                'G' => Cell::Brush,
                other => return Err(format!("row {}: unknown tile '{other}'", y + 1)),
            };
        }
    }

    let mut grid = Grid::from_cells(cells);
    // Base and its protective brick ring are inserted by the loader.
    for &(x, y) in BASE_CELLS.iter().chain(BASE_RING.iter()) {
        grid.set(x, y, Cell::Empty);
    }
    grid.place_base();

    // Gameplay critical areas must be free for tanks.
    for &(sx, sy) in &SPAWN_POINTS {
        for cy in (sy as usize / 8)..(sy as usize / 8 + 2) {
            for cx in (sx as usize / 8)..(sx as usize / 8 + 2) {
                if grid.get(cx, cy).blocks_tank() {
                    return Err(format!("spawn point at ({sx}, {sy}) is blocked by terrain"));
                }
            }
        }
    }
    let px = PLAYER_START.0 as usize / 8;
    let py = PLAYER_START.1 as usize / 8;
    for cy in py..py + 2 {
        for cx in px..px + 2 {
            if grid.get(cx, cy).blocks_tank() {
                return Err("player start position is blocked by terrain".to_string());
            }
        }
    }
    Ok(Stage { roster, grid })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> String {
        let mut s = String::from("# roster: BFPABFPABFPABFPABFPA\n");
        for y in 0..GRID_N {
            for x in 0..GRID_N {
                // a couple of walls away from special zones
                let c = if y == 10 && (2..8).contains(&x) {
                    'B'
                } else {
                    '.'
                };
                s.push(c);
            }
            s.push('\n');
        }
        s
    }

    #[test]
    fn parses_valid_stage() {
        let st = parse_stage(&sample()).unwrap();
        assert_eq!(st.roster[0], TankKind::Basic);
        assert_eq!(st.roster[1], TankKind::Fast);
        assert_eq!(st.roster[2], TankKind::Power);
        assert_eq!(st.roster[3], TankKind::Armor);
        assert_eq!(st.grid.get(2, 10), Cell::Brick);
        assert_eq!(st.grid.get(12, 24), Cell::Base);
        assert_eq!(st.grid.get(11, 23), Cell::Brick);
    }

    #[test]
    fn rejects_bad_roster_and_rows() {
        let bad = sample().replace("BFPABFPABFPABFPABFPA", "BFP");
        assert!(parse_stage(&bad).is_err());

        let missing = sample().replace("# roster:", "# roster");
        assert!(parse_stage(&missing).is_err());

        let short = sample()
            .lines()
            .skip(1)
            .take(25)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(parse_stage(&short).is_err());
    }

    #[test]
    fn parses_brush_tiles() {
        let mut lines: Vec<String> = sample().lines().map(|s| s.to_string()).collect();
        let mut row: Vec<char> = lines[1 + 5].chars().collect();
        row[3] = 'G';
        row[22] = 'G';
        lines[1 + 5] = row.into_iter().collect();
        let st = parse_stage(&lines.join("\n")).unwrap();
        assert_eq!(st.grid.get(3, 5), Cell::Brush);
        assert_eq!(st.grid.get(22, 5), Cell::Brush);
    }

    #[test]
    fn rejects_blocked_spawn_or_start() {
        let mut lines: Vec<String> = sample().lines().map(|s| s.to_string()).collect();
        lines[1] = format!("BB{}", &lines[1][2..]);
        assert!(parse_stage(&lines.join("\n")).is_err());

        let mut lines: Vec<String> = sample().lines().map(|s| s.to_string()).collect();
        // player start at x=64..80 => cells 8,9 in rows 24,25; put water there
        let row = &lines[1 + 24];
        lines[1 + 24] = format!("{}W{}", &row[..8], &row[9..]);
        assert!(parse_stage(&lines.join("\n")).is_err());
    }

    #[test]
    fn base_area_is_overwritten() {
        // Walls drawn inside the reserved base area are replaced by base + ring,
        // while terrain outside the reserved columns is kept.
        let mut lines: Vec<String> = sample().lines().map(|s| s.to_string()).collect();
        // Steel on columns 10..25 of row 24 (player start at cols 8-9 stays free).
        lines[1 + 24] = format!("{}{}", &lines[1 + 24][..10], "S".repeat(16));
        let st = parse_stage(&lines.join("\n")).unwrap();
        assert_eq!(st.grid.get(12, 24), Cell::Base);
        assert_eq!(st.grid.get(13, 24), Cell::Base);
        assert_eq!(st.grid.get(11, 24), Cell::Brick);
        assert_eq!(st.grid.get(14, 24), Cell::Brick);
        assert_eq!(
            st.grid.get(15, 24),
            Cell::Steel,
            "col 15 is outside the reserved base area"
        );
        assert_eq!(
            st.grid.get(10, 24),
            Cell::Steel,
            "col 10 is outside the reserved base area"
        );
    }
}
