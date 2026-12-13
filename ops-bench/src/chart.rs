//! Separate published R51 kernel (µs) and R52 terminal (ms) tables. Store hundredths.
use std::io;

const HEADER: &str = "| Rejected prefix | Baseline | Paired | Short | Shared | Rust | Rest |";
const RULE: &str = "|---|---:|---:|---:|---:|---:|---:|";

#[derive(Clone, Copy, Default)]
pub struct Row<'a> {
    pub label: &'a str,
    baseline: [u32; 2],
    paired: [u32; 2],
    shared: u32,
    rust: u32,
}

#[derive(Clone, Copy)]
pub enum View {
    Probe,
    Portable,
    Elapsed,
    Cpu,
}

impl View {
    pub const fn pair(self, row: Row<'_>) -> [u32; 2] {
        match self {
            Self::Probe => [row.paired[0], row.shared],
            Self::Portable => [row.rust, row.shared],
            Self::Elapsed => [row.baseline[0], row.paired[0]],
            Self::Cpu => [row.baseline[1], row.paired[1]],
        }
    }
}

fn number(s: &str) -> Option<u32> {
    let (whole, fraction) = s.split_once('.')?;
    if fraction.len() != 2
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    whole
        .parse::<u32>()
        .ok()?
        .checked_mul(100)?
        .checked_add(fraction.parse().ok()?)
}

pub struct Kernel {
    pub rust_us: u32,
    pub arm_us: u32,
}

pub fn kernel(text: &str) -> io::Result<Kernel> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "expected R51 warm traversal of 128 hits",
        )
    };
    let mut lines = text.lines();
    if lines.next() != Some("| Input | Interpreter | Packed | Flat Rust | Static ARM64 | JIT |")
        || lines.next() != Some("|---|---:|---:|---:|---:|---:|")
    {
        return Err(invalid());
    }
    let row = lines
        .next()
        .and_then(|s| s.strip_prefix("| 128 hits | "))
        .and_then(|s| s.strip_suffix(" |"))
        .ok_or_else(invalid)?;
    let mut cells = row.split(" | ");
    let mut next = || cells.next().and_then(number).ok_or_else(invalid);
    next()?;
    next()?;
    let hit = Kernel {
        rust_us: next()?,
        arm_us: next()?,
    };
    next()?;
    if cells.next().is_some() || lines.next().is_some() {
        return Err(invalid());
    }
    Ok(hit)
}

fn times(s: &str) -> Option<[u32; 2]> {
    let (wall, cpu) = s.strip_suffix(')')?.split_once(" (")?;
    Some([number(wall)?, number(cpu)?])
}

fn row(line: &str) -> Option<Row<'_>> {
    let mut cells = line
        .strip_prefix('|')?
        .strip_suffix('|')?
        .split('|')
        .map(str::trim);
    let label = cells.next()?;
    let baseline = times(cells.next()?)?;
    let paired = times(cells.next()?)?;
    number(cells.next()?)?;
    let shared = number(cells.next()?)?;
    let rust = number(cells.next()?)?;
    number(cells.next()?)?;
    (cells.next().is_none() && !label.is_empty()).then_some(Row {
        label,
        baseline,
        paired,
        shared,
        rust,
    })
}

pub fn parse(text: &str) -> io::Result<[Row<'_>; 8]> {
    let invalid = || {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "expected the R52 header and eight distinct complete workloads",
        )
    };
    let mut lines = text.lines();
    let mut rows = [Row::default(); 8];
    if lines.next() != Some(HEADER) || lines.next() != Some(RULE) {
        return Err(invalid());
    }
    for i in 0..rows.len() {
        let next = lines.next().and_then(row).ok_or_else(invalid)?;
        if rows[..i].iter().any(|prev| prev.label == next.label) {
            return Err(invalid());
        }
        rows[i] = next;
    }
    if lines.next().is_some() {
        return Err(invalid());
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fmt::Write as _;

    #[test]
    fn kernel_rates_keep_their_own_columns() {
        let input = "| Input | Interpreter | Packed | Flat Rust | Static ARM64 | JIT |\n|---|---:|---:|---:|---:|---:|\n| 128 hits | 20.62 | 14.37 | 6.73 | 5.71 | 5.67 |";
        let hit = kernel(input).expect("kernel row");
        assert_eq!((hit.rust_us, hit.arm_us), (673, 571));
        assert!(kernel(&input.replace("Static ARM64", "JIT")).is_err());
        assert!(kernel(&input.replace("128 hits", "128 rejects")).is_err());
        assert!(kernel(&input.replace("5.71", "")).is_err());
    }

    #[test]
    fn preserve_roles_and_units() {
        let line = "| 128 flat objects per line | 113.39 (29.49) | 26.86 (13.54) | 23.96 | 24.33 | 24.35 | 23.87 |";
        let observed = row(line).expect("published row");
        assert_eq!(View::Elapsed.pair(observed), [11339, 2686]);
        assert_eq!(View::Cpu.pair(observed), [2949, 1354]);
        assert_eq!(View::Probe.pair(observed), [2686, 2433]);
        assert_eq!(View::Portable.pair(observed), [2435, 2433]);
        for bad in ["", "NaN", "-1.20", "0.5", "42949672.96", "1.00 | 2.00"] {
            assert!(row(&line.replace("24.33", bad)).is_none());
        }
    }

    #[test]
    fn refuse_shifted_missing_and_repeated_evidence() {
        let mut table = format!("{HEADER}\n{RULE}\n");
        for i in 0..8 {
            assert!(parse(&table).is_err());
            writeln!(
                table,
                "| w{i} | 1.00 (2.00) | 3.00 (4.00) | 5.00 | 6.00 | 7.00 | 8.00 |"
            )
            .expect("fixture");
        }
        assert!(parse(&table).is_ok());
        assert!(parse(&table.replace("w1", "w0")).is_err());
        assert!(parse(&table.replace("Baseline | Paired", "Paired | Baseline")).is_err());
        assert!(parse(&format!("{table}extra")).is_err());
    }
}
