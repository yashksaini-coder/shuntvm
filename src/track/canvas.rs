//! A grid of coloured character cells: what one animation frame looks like.

/// The palette, taken from the pipeline diagram in the README.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    /// Dark ink, for text on a coloured car.
    Ink,
    /// Main text.
    Paper,
    /// Labels and brackets.
    Muted,
    /// Text that is finished with.
    Dim,
    /// Track lines.
    Rail,
    /// Numbers and values.
    Yellow,
    /// Names.
    Teal,
    /// Operators and functions.
    Orange,
    /// Errors.
    Red,
}

/// How a cell is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    /// Text colour.
    pub fg: Color,
    /// Background colour, or the terminal's own.
    pub bg: Option<Color>,
    /// Bold text.
    pub bold: bool,
}

impl Style {
    /// Plain text in `fg`.
    pub const fn new(fg: Color) -> Self {
        Self {
            fg,
            bg: None,
            bold: false,
        }
    }

    /// The same style in bold.
    pub const fn bold(self) -> Self {
        Self { bold: true, ..self }
    }

    /// The same style on a `bg` background.
    pub const fn on(self, bg: Color) -> Self {
        Self {
            bg: Some(bg),
            ..self
        }
    }
}

/// One character cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    /// The character. Always one column wide.
    pub ch: char,
    /// How it is drawn.
    pub style: Style,
}

/// A fixed-size grid of cells.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Canvas {
    width: usize,
    cells: Vec<Cell>,
}

impl Canvas {
    const BLANK: Cell = Cell {
        ch: ' ',
        style: Style::new(Color::Paper),
    };

    /// A blank grid.
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            cells: vec![Self::BLANK; width * height],
        }
    }

    /// The rows, top to bottom.
    pub fn rows(&self) -> impl Iterator<Item = &[Cell]> {
        self.cells.chunks(self.width.max(1))
    }

    /// Writes `text` from column `x` of row `y`. Anything off the grid is ignored.
    pub fn put(&mut self, x: isize, y: isize, text: &str, style: Style) {
        let Ok(y) = usize::try_from(y) else { return };
        for (x, ch) in (x..).zip(text.chars()) {
            let Ok(x) = usize::try_from(x) else { continue };
            if x >= self.width {
                break;
            }
            if let Some(cell) = self.cells.get_mut(y * self.width + x) {
                *cell = Cell { ch, style };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_text_that_falls_off_the_grid() {
        let mut canvas = Canvas::new(4, 2);
        canvas.put(-1, 0, "abc", Style::new(Color::Paper));
        canvas.put(2, 1, "defg", Style::new(Color::Paper));
        canvas.put(0, 2, "x", Style::new(Color::Paper));
        canvas.put(0, -1, "x", Style::new(Color::Paper));

        let rows: Vec<String> = canvas
            .rows()
            .map(|row| row.iter().map(|cell| cell.ch).collect())
            .collect();
        assert_eq!(rows, ["bc  ", "  de"]);
    }
}
