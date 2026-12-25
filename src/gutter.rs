//! Line numbers beside the editor (FEATURES.md §7). The numbering is worked out here from the
//! laid-out rows, so it can be tested without a window; `App::editor` draws it.

/// The number each laid-out row shows. A row starts a line when the row before it ended one, so
/// with word wrap only a line's first row gets a number and the rows after it get `None`.
/// Takes each row's `ends_with_newline`.
pub fn numbers(ends_with_newline: impl IntoIterator<Item = bool>) -> Vec<Option<usize>> {
    let mut line = 0;
    let mut starts = true;
    ends_with_newline
        .into_iter()
        .map(|ends| {
            let n = starts.then(|| {
                line += 1;
                line
            });
            starts = ends;
            n
        })
        .collect()
}

/// The line the given row is part of. A row past the end belongs to the last line.
pub fn line_of_row(numbers: &[Option<usize>], row: usize) -> usize {
    let upto = numbers.len().min(row + 1);
    numbers[..upto].iter().rev().find_map(|n| *n).unwrap_or(1)
}

/// How many digits the gutter makes room for: enough for the last line, and at least two, so
/// the text doesn't shift when the tenth line is added.
pub fn digits(lines: usize) -> usize {
    lines.max(1).to_string().len().max(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_line_is_numbered_without_wrapping() {
        // "a\nb\nc": three rows, each but the last ending a line
        assert_eq!(numbers([true, true, false]), [Some(1), Some(2), Some(3)]);
    }

    #[test]
    fn wrapped_rows_after_the_first_are_blank() {
        // a line wrapped over three rows, then a short line, then one wrapped over two
        let n = numbers([false, false, true, true, false, false]);
        assert_eq!(n, [Some(1), None, None, Some(2), Some(3), None]);
        assert_eq!(line_of_row(&n, 0), 1);
        assert_eq!(line_of_row(&n, 2), 1);
        assert_eq!(line_of_row(&n, 3), 2);
        assert_eq!(line_of_row(&n, 5), 3);
    }

    #[test]
    fn an_empty_document_has_line_one() {
        // egui lays out empty text as one empty row
        assert_eq!(numbers([false]), [Some(1)]);
        assert_eq!(numbers([]), Vec::<Option<usize>>::new());
        assert_eq!(line_of_row(&[], 0), 1);
    }

    #[test]
    fn a_trailing_newline_starts_a_numbered_last_line() {
        // "a\n" is two rows: the cursor can sit on the empty line after the newline
        assert_eq!(numbers([true, false]), [Some(1), Some(2)]);
    }

    #[test]
    fn a_row_past_the_end_belongs_to_the_last_line() {
        assert_eq!(line_of_row(&[Some(1), Some(2), None], 9), 2);
    }

    #[test]
    fn room_for_at_least_two_digits() {
        assert_eq!(digits(0), 2);
        assert_eq!(digits(9), 2);
        assert_eq!(digits(99), 2);
        assert_eq!(digits(100), 3);
        assert_eq!(digits(12_345), 5);
    }
}
