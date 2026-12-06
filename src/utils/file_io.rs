// Copyright 2025 - Clipper2 Rust port
// Direct port of ClipFileLoad.h / ClipFileLoad.cpp / ClipFileSave.h / ClipFileSave.cpp
// by Angus Johnson
// License: https://www.boost.org/LICENSE_1_0.txt
//
// Purpose: Test data file loading and saving for clipper operations

use crate::core::{Path64, Paths64, Point64};
use crate::engine::ClipType;
use crate::FillRule;
use std::fs;
use std::io::{self, BufRead, BufReader, Seek, SeekFrom, Write};
use std::path::Path;

// ============================================================================
// Helper: file existence check
// ============================================================================

/// Check if a file exists.
/// Direct port from C++ `FileExists()`.
pub fn file_exists(filename: &str) -> bool {
    Path::new(filename).exists()
}

// ============================================================================
// Internal parsing helpers
// ============================================================================

/// Parse an i64 integer from a position in a line of bytes.
/// Port from C++ `GetInt()`; unlike C++, where the overflow is undefined, a
/// value outside the i64 range fails to parse.
///
/// Skips leading whitespace, parses an optional sign and digits,
/// then skips trailing whitespace and an optional comma.
fn get_int(bytes: &[u8], pos: &mut usize) -> Option<i64> {
    let len = bytes.len();

    // Skip leading whitespace
    while *pos < len && bytes[*pos] == b' ' {
        *pos += 1;
    }
    if *pos >= len {
        return None;
    }

    let sign = *pos;
    if bytes[*pos] == b'-' {
        *pos += 1;
    }

    let start = *pos;
    while *pos < len && bytes[*pos].is_ascii_digit() {
        *pos += 1;
    }

    if *pos == start {
        return None; // no digits found
    }
    // parsed with its sign, as i64::MIN has no positive counterpart
    let token = std::str::from_utf8(&bytes[sign..*pos]).ok()?;
    let value: i64 = token.parse().ok()?;

    // Trim trailing whitespace
    while *pos < len && bytes[*pos] == b' ' {
        *pos += 1;
    }
    // Skip a comma if present
    if *pos < len && bytes[*pos] == b',' {
        *pos += 1;
    }

    Some(value)
}

/// Parse a line of integer coordinate pairs into a Path64.
/// Direct port from C++ `GetPath()`.
fn get_path(line: &[u8]) -> Option<Path64> {
    let mut path = Path64::new();
    let mut pos = 0;

    while let Some(x) = get_int(line, &mut pos) {
        if let Some(y) = get_int(line, &mut pos) {
            path.push(Point64::new(x, y));
        } else {
            break;
        }
    }

    if path.is_empty() {
        None
    } else {
        Some(path)
    }
}

// ============================================================================
// Test result struct
// ============================================================================

/// Result of loading a test from a test data file.
///
/// Contains the subject, open subject, and clip paths along with
/// expected results and operation parameters.
#[derive(Debug, Clone)]
pub struct ClipTestData {
    pub subj: Paths64,
    pub subj_open: Paths64,
    pub clip: Paths64,
    pub area: i64,
    pub count: i64,
    pub clip_type: ClipType,
    pub fill_rule: FillRule,
}

impl Default for ClipTestData {
    fn default() -> Self {
        Self {
            subj: Paths64::new(),
            subj_open: Paths64::new(),
            clip: Paths64::new(),
            area: 0,
            count: 0,
            clip_type: ClipType::Intersection,
            fill_rule: FillRule::EvenOdd,
        }
    }
}

// ============================================================================
// Loading functions
// ============================================================================

/// Load a specific test number from a test data file.
///
/// Direct port from C++ `LoadTestNum()`.
///
/// # Arguments
/// * `filename` - Path to the test data file
/// * `test_num` - 1-based test number to load
///
/// # Returns
/// `Some(ClipTestData)` if the test was found, `None` otherwise.
pub fn load_test_num(filename: &str, test_num: usize) -> Option<ClipTestData> {
    let file = fs::File::open(filename).ok()?;
    let mut reader = BufReader::new(file);
    load_test_num_from_reader(&mut reader, test_num)
}

/// Load the first test from a test data file.
///
/// Direct port from C++ `LoadTest()`.
pub fn load_test(filename: &str) -> Option<ClipTestData> {
    load_test_num(filename, 1)
}

/// Whether `line` contains the keyword `word`
/// No C++ counterpart: C++ uses `std::string::find`
fn contains(line: &[u8], word: &str) -> bool {
    line.windows(word.len()).any(|w| w == word.as_bytes())
}

/// The number starting at byte `offset` of a SOL_AREA / SOL_COUNT line, or 0
/// Port from ClipFileLoad.cpp LoadTestNum; unlike C++, a line shorter than
/// `offset` also gives 0 instead of reading past its end
fn solution_value(line: &[u8], offset: usize) -> i64 {
    line.get(offset..)
        .and_then(|tail| get_int(tail, &mut 0))
        .unwrap_or(0)
}

/// Internal: Load a test from an already-opened reader. Only ever seeks to
/// the start, and reads the lines of a path section until one isn't a path.
/// A trailing '\r' is dropped, so CRLF files load like LF ones.
/// Direct port from C++ `LoadTestNum()`.
fn load_test_num_from_reader(
    reader: &mut BufReader<fs::File>,
    test_num: usize,
) -> Option<ClipTestData> {
    let mut test_num = test_num.max(1);
    reader.seek(SeekFrom::Start(0)).ok()?;

    let mut data = ClipTestData::default();
    let mut paths: Option<&mut Paths64> = None;
    // lines are bytes, as in C++: a comment need not be UTF-8
    let mut buffer = Vec::new();

    loop {
        buffer.clear();
        if reader.read_until(b'\n', &mut buffer).ok()? == 0 {
            break; // EOF
        }
        // getline drops the '\n', then C++ pops one trailing '\r'
        let line = buffer.strip_suffix(b"\n").unwrap_or(&buffer);
        let line = line.strip_suffix(b"\r").unwrap_or(line);

        if test_num > 0 {
            if contains(line, "CAPTION:") {
                test_num -= 1;
            }
            continue;
        }

        if let Some(target) = paths.as_deref_mut() {
            if let Some(path) = get_path(line) {
                target.push(path);
                continue;
            }
        }
        paths = None;

        if contains(line, "CAPTION:") {
            break; // ie don't go beyond current test
        } else if contains(line, "INTERSECTION") {
            data.clip_type = ClipType::Intersection;
        } else if contains(line, "UNION") {
            data.clip_type = ClipType::Union;
        } else if contains(line, "DIFFERENCE") {
            data.clip_type = ClipType::Difference;
        } else if contains(line, "XOR") {
            data.clip_type = ClipType::Xor;
        } else if contains(line, "EVENODD") {
            data.fill_rule = FillRule::EvenOdd;
        } else if contains(line, "NONZERO") {
            data.fill_rule = FillRule::NonZero;
        } else if contains(line, "POSITIVE") {
            data.fill_rule = FillRule::Positive;
        } else if contains(line, "NEGATIVE") {
            data.fill_rule = FillRule::Negative;
        } else if contains(line, "SOL_AREA") {
            data.area = solution_value(line, 10);
        } else if contains(line, "SOL_COUNT") {
            data.count = solution_value(line, 11);
        } else if contains(line, "SUBJECTS_OPEN") {
            paths = Some(&mut data.subj_open);
        } else if contains(line, "SUBJECTS") {
            paths = Some(&mut data.subj);
        } else if contains(line, "CLIPS") {
            paths = Some(&mut data.clip);
        }
    }

    // C++ returns !test_num (true if we found and consumed the target CAPTION)
    if test_num > 0 {
        None
    } else {
        Some(data)
    }
}

// ============================================================================
// Saving functions
// ============================================================================

/// Write paths as coordinate text to a writer.
/// Direct port from C++ `PathsToStream()`.
fn paths_to_stream(paths: &Paths64, writer: &mut dyn Write) -> io::Result<()> {
    for path in paths {
        if path.is_empty() {
            continue;
        }
        let last_idx = path.len() - 1;
        for (i, pt) in path.iter().enumerate() {
            if i < last_idx {
                write!(writer, "{},{}, ", pt.x, pt.y)?;
            } else {
                writeln!(writer, "{},{}", pt.x, pt.y)?;
            }
        }
    }
    Ok(())
}

/// Save a test to a file.
///
/// Direct port from C++ `SaveTest()`.
///
/// # Arguments
/// * `filename` - Path to the output file
/// * `append` - If true, append to existing file and auto-number tests
/// * `subj` - Optional subject paths
/// * `subj_open` - Optional open subject paths
/// * `clip` - Optional clip paths
/// * `area` - Expected solution area
/// * `count` - Expected solution count
/// * `ct` - Clip type
/// * `fr` - Fill rule
#[allow(clippy::too_many_arguments)]
pub fn save_test(
    filename: &str,
    append: bool,
    subj: Option<&Paths64>,
    subj_open: Option<&Paths64>,
    clip: Option<&Paths64>,
    area: i64,
    count: i64,
    ct: ClipType,
    fr: FillRule,
) -> bool {
    let mut last_test_no: i64 = 0;

    if append && file_exists(filename) {
        // Find the last CAPTION number
        if let Ok(content) = fs::read_to_string(filename) {
            for line in content.lines().rev() {
                if let Some(cap_pos) = line.find("CAPTION:") {
                    let after = line[cap_pos + 8..].trim();
                    // Parse the test number (strip trailing period/dot)
                    let num_str = after.trim_end_matches('.');
                    if let Ok(n) = num_str.trim().parse::<i64>() {
                        last_test_no = n;
                    }
                    break;
                }
            }
        }
    } else if file_exists(filename) {
        let _ = fs::remove_file(filename);
    }

    last_test_no += 1;

    let file = if append && file_exists(filename) {
        fs::OpenOptions::new().append(true).open(filename)
    } else {
        fs::File::create(filename)
    };

    let mut file = match file {
        Ok(f) => f,
        Err(_) => return false,
    };

    let cliptype_string = match ct {
        ClipType::NoClip => "NOCLIP",
        ClipType::Intersection => "INTERSECTION",
        ClipType::Union => "UNION",
        ClipType::Difference => "DIFFERENCE",
        ClipType::Xor => "XOR",
    };

    let fillrule_string = match fr {
        FillRule::EvenOdd => "EVENODD",
        FillRule::NonZero => "NONZERO",
        FillRule::Positive => "POSITIVE",
        FillRule::Negative => "NEGATIVE",
    };

    let header = format!(
        "CAPTION: {}.\nCLIPTYPE: {}\nFILLRULE: {}\nSOL_AREA: {}\nSOL_COUNT: {}\n",
        last_test_no, cliptype_string, fillrule_string, area, count
    );

    if write!(file, "{}", header).is_err() {
        return false;
    }

    if let Some(subj) = subj {
        if writeln!(file, "SUBJECTS").is_err() {
            return false;
        }
        if paths_to_stream(subj, &mut file).is_err() {
            return false;
        }
    }

    if let Some(subj_open) = subj_open {
        if writeln!(file, "SUBJECTS_OPEN").is_err() {
            return false;
        }
        if paths_to_stream(subj_open, &mut file).is_err() {
            return false;
        }
    }

    if let Some(clip) = clip {
        if !clip.is_empty() {
            if writeln!(file, "CLIPS").is_err() {
                return false;
            }
            if paths_to_stream(clip, &mut file).is_err() {
                return false;
            }
        }
    }

    writeln!(file).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_file_exists() {
        // A file that definitely doesn't exist
        assert!(!file_exists("__nonexistent_test_file_xyz__.txt"));
        // A file we know exists (Cargo.toml in project root)
        assert!(file_exists("Cargo.toml"));
    }

    #[test]
    fn test_get_int_basic() {
        let s = b"123, -456, 789";
        let mut pos = 0;
        assert_eq!(get_int(s, &mut pos), Some(123));
        assert_eq!(get_int(s, &mut pos), Some(-456));
        assert_eq!(get_int(s, &mut pos), Some(789));
        assert_eq!(get_int(s, &mut pos), None);
    }

    #[test]
    fn test_get_int_with_whitespace() {
        let s = b"  42  ";
        let mut pos = 0;
        assert_eq!(get_int(s, &mut pos), Some(42));
    }

    #[test]
    fn test_get_int_empty() {
        let s = b"   ";
        let mut pos = 0;
        assert_eq!(get_int(s, &mut pos), None);
    }

    #[test]
    fn test_get_path_basic() {
        let line = b"10,20, 30,40, 50,60";
        let path = get_path(line).unwrap();
        assert_eq!(path.len(), 3);
        assert_eq!(path[0], Point64::new(10, 20));
        assert_eq!(path[1], Point64::new(30, 40));
        assert_eq!(path[2], Point64::new(50, 60));
    }

    #[test]
    fn test_get_path_negative() {
        let line = b"-10,-20, 30,-40";
        let path = get_path(line).unwrap();
        assert_eq!(path.len(), 2);
        assert_eq!(path[0], Point64::new(-10, -20));
        assert_eq!(path[1], Point64::new(30, -40));
    }

    #[test]
    fn test_get_path_empty() {
        let line = b"SUBJECTS";
        assert!(get_path(line).is_none());
    }

    #[test]
    fn test_save_and_load_roundtrip() {
        let tmp_file = std::env::temp_dir().join("clipper2_test_fileio.txt");
        let filename = tmp_file.to_str().unwrap();

        let subj = vec![vec![
            Point64::new(0, 0),
            Point64::new(100, 0),
            Point64::new(100, 100),
            Point64::new(0, 100),
        ]];
        let clip = vec![vec![
            Point64::new(50, 50),
            Point64::new(150, 50),
            Point64::new(150, 150),
            Point64::new(50, 150),
        ]];

        // Save
        let result = save_test(
            filename,
            false,
            Some(&subj),
            None,
            Some(&clip),
            2500,
            1,
            ClipType::Intersection,
            FillRule::EvenOdd,
        );
        assert!(result);
        assert!(file_exists(filename));

        // Load
        let data = load_test(filename).unwrap();
        assert_eq!(data.clip_type, ClipType::Intersection);
        assert_eq!(data.fill_rule, FillRule::EvenOdd);
        assert_eq!(data.area, 2500);
        assert_eq!(data.count, 1);
        assert_eq!(data.subj.len(), 1);
        assert_eq!(data.subj[0].len(), 4);
        assert_eq!(data.clip.len(), 1);
        assert_eq!(data.clip[0].len(), 4);

        // Verify coordinates
        assert_eq!(data.subj[0][0], Point64::new(0, 0));
        assert_eq!(data.subj[0][1], Point64::new(100, 0));
        assert_eq!(data.clip[0][0], Point64::new(50, 50));

        let _ = fs::remove_file(&tmp_file);
    }

    #[test]
    fn test_save_append_increments_test_number() {
        let tmp_file = std::env::temp_dir().join("clipper2_test_append.txt");
        let filename = tmp_file.to_str().unwrap();

        // Remove if exists from previous run
        let _ = fs::remove_file(&tmp_file);

        let subj = vec![vec![
            Point64::new(0, 0),
            Point64::new(10, 0),
            Point64::new(10, 10),
        ]];

        // First save (test 1)
        assert!(save_test(
            filename,
            false,
            Some(&subj),
            None,
            None,
            100,
            1,
            ClipType::Union,
            FillRule::NonZero,
        ));

        // Second save (append, should be test 2)
        assert!(save_test(
            filename,
            true,
            Some(&subj),
            None,
            None,
            200,
            2,
            ClipType::Difference,
            FillRule::EvenOdd,
        ));

        // Verify file contains both captions
        let content = fs::read_to_string(&tmp_file).unwrap();
        assert!(content.contains("CAPTION: 1."));
        assert!(content.contains("CAPTION: 2."));

        let _ = fs::remove_file(&tmp_file);
    }

    #[test]
    fn test_save_all_clip_types() {
        let tmp_file = std::env::temp_dir().join("clipper2_test_clip_types.txt");
        let filename = tmp_file.to_str().unwrap();

        for (ct, expected) in [
            (ClipType::Intersection, "INTERSECTION"),
            (ClipType::Union, "UNION"),
            (ClipType::Difference, "DIFFERENCE"),
            (ClipType::Xor, "XOR"),
            (ClipType::NoClip, "NOCLIP"),
        ] {
            assert!(save_test(
                filename,
                false,
                None,
                None,
                None,
                0,
                0,
                ct,
                FillRule::EvenOdd,
            ));
            let content = fs::read_to_string(&tmp_file).unwrap();
            assert!(content.contains(expected), "Missing {}", expected);
        }

        let _ = fs::remove_file(&tmp_file);
    }

    #[test]
    fn test_save_all_fill_rules() {
        let tmp_file = std::env::temp_dir().join("clipper2_test_fill_rules.txt");
        let filename = tmp_file.to_str().unwrap();

        for (fr, expected) in [
            (FillRule::EvenOdd, "EVENODD"),
            (FillRule::NonZero, "NONZERO"),
            (FillRule::Positive, "POSITIVE"),
            (FillRule::Negative, "NEGATIVE"),
        ] {
            assert!(save_test(
                filename,
                false,
                None,
                None,
                None,
                0,
                0,
                ClipType::Union,
                fr,
            ));
            let content = fs::read_to_string(&tmp_file).unwrap();
            assert!(content.contains(expected), "Missing {}", expected);
        }

        let _ = fs::remove_file(&tmp_file);
    }

    #[test]
    fn test_save_with_open_subjects() {
        let tmp_file = std::env::temp_dir().join("clipper2_test_open_subj.txt");
        let filename = tmp_file.to_str().unwrap();

        let subj_open = vec![vec![Point64::new(0, 0), Point64::new(100, 100)]];

        assert!(save_test(
            filename,
            false,
            None,
            Some(&subj_open),
            None,
            0,
            0,
            ClipType::Union,
            FillRule::NonZero,
        ));

        let content = fs::read_to_string(&tmp_file).unwrap();
        assert!(content.contains("SUBJECTS_OPEN"));
        assert!(content.contains("0,0"));
        assert!(content.contains("100,100"));

        let _ = fs::remove_file(&tmp_file);
    }

    #[test]
    fn test_load_crlf_file() {
        // C++ 184071c: a CRLF file loads like an LF one, path sections included
        let tmp_file =
            std::env::temp_dir().join(format!("clipper2_test_crlf_{}.txt", std::process::id()));
        let filename = tmp_file.to_str().unwrap();
        let lines = [
            "CAPTION: 1.",
            "CLIPTYPE: DIFFERENCE",
            "FILLRULE: NONZERO",
            "SOL_AREA: 2500",
            "SOL_COUNT: 2",
            "SUBJECTS",
            "0,0, 100,0, 100,100",
            "-5,-5, 5,-5, 5,5",
            "SUBJECTS_OPEN",
            "1,2, 3,4",
            "CLIPS",
            "50,50, 150,50, 150,150",
            "",
            "CAPTION: 2.",
            "CLIPTYPE: XOR",
            "FILLRULE: NEGATIVE",
            "SOL_AREA: 7",
            "SOL_COUNT: 1",
            "SUBJECTS",
            "7,7, 8,8, 9,7",
            "",
        ];
        fs::write(&tmp_file, lines.join("\r\n")).unwrap();

        let first = load_test_num(filename, 1).unwrap();
        assert_eq!(first.clip_type, ClipType::Difference);
        assert_eq!(first.fill_rule, FillRule::NonZero);
        assert_eq!((first.area, first.count), (2500, 2));
        assert_eq!(
            first.subj,
            vec![
                vec![
                    Point64::new(0, 0),
                    Point64::new(100, 0),
                    Point64::new(100, 100)
                ],
                vec![
                    Point64::new(-5, -5),
                    Point64::new(5, -5),
                    Point64::new(5, 5)
                ],
            ]
        );
        assert_eq!(
            first.subj_open,
            vec![vec![Point64::new(1, 2), Point64::new(3, 4)]]
        );
        assert_eq!(
            first.clip,
            vec![vec![
                Point64::new(50, 50),
                Point64::new(150, 50),
                Point64::new(150, 150)
            ]]
        );

        let second = load_test_num(filename, 2).unwrap();
        assert_eq!(second.clip_type, ClipType::Xor);
        assert_eq!(second.fill_rule, FillRule::Negative);
        assert_eq!((second.area, second.count), (7, 1));
        assert_eq!(
            second.subj,
            vec![vec![
                Point64::new(7, 7),
                Point64::new(8, 8),
                Point64::new(9, 7)
            ]]
        );
        assert!(second.subj_open.is_empty() && second.clip.is_empty());
        assert!(load_test_num(filename, 3).is_none());

        let _ = fs::remove_file(&tmp_file);
    }

    #[test]
    fn test_load_skips_a_non_utf8_line() {
        // C++ reads bytes; the comment is Latin-1 and the last line unterminated
        let tmp_file =
            std::env::temp_dir().join(format!("clipper2_test_latin1_{}.txt", std::process::id()));
        fs::write(
            &tmp_file,
            b"CAPTION: 1\nSUBJECTS\n0,0 10,0 0,10\ncomment caf\xE9\nCLIPS\n10,10 20,10 20,20",
        )
        .unwrap();
        let data = load_test_num(tmp_file.to_str().unwrap(), 1);
        fs::remove_file(&tmp_file).unwrap();
        let data = data.expect("test 1");
        assert_eq!(data.subj.len(), 1);
        assert_eq!(data.clip.len(), 1);
    }

    #[test]
    fn test_load_solution_values_at_fixed_offsets() {
        // C++ parses from byte 10 (SOL_AREA) and 11 (SOL_COUNT), and a failed
        // parse leaves 0
        let tmp_file =
            std::env::temp_dir().join(format!("clipper2_test_sol_{}.txt", std::process::id()));
        let load = |text: &str| {
            fs::write(&tmp_file, text).unwrap();
            let data = load_test_num(tmp_file.to_str().unwrap(), 1).expect("test 1");
            (data.area, data.count)
        };
        let results = [
            load("CAPTION: 1\nSOL_AREA:12\nSOL_COUNT: 20\nSOL_COUNT: invalid\n"),
            load("CAPTION: 1\nSOL_AREA: 7\nSOL_COUNT: 3\nSOL_AREA\nSOL_COUNT"),
        ];
        fs::remove_file(&tmp_file).unwrap();
        assert_eq!(results, [(2, 0), (0, 0)]);
    }

    #[test]
    fn test_load_integers_at_the_i64_boundaries() {
        // both limits load; a value beyond them fails to parse (metadata is
        // then 0, and a path ends before it)
        let tmp_file =
            std::env::temp_dir().join(format!("clipper2_test_limits_{}.txt", std::process::id()));
        let load = |text: &str| {
            fs::write(&tmp_file, text).unwrap();
            load_test_num(tmp_file.to_str().unwrap(), 1).expect("test 1")
        };
        let lowest =
            load("CAPTION: 1\nSOL_AREA: -9223372036854775808\nSOL_COUNT: -9223372036854775808\n");
        let highest =
            load("CAPTION: 1\nSOL_AREA: 9223372036854775807\nSOL_COUNT: 9223372036854775807\n");
        let above =
            load("CAPTION: 1\nSOL_AREA: 9223372036854775808\nSOL_COUNT: 9223372036854775808\n");
        let below =
            load("CAPTION: 1\nSOL_AREA: -9223372036854775809\nSOL_COUNT: -9223372036854775809\n");
        let path = load("CAPTION: 1\nSUBJECTS\n-9223372036854775808,9223372036854775807, 9223372036854775808,0, 1,1\n");
        fs::remove_file(&tmp_file).unwrap();
        assert_eq!((lowest.area, lowest.count), (i64::MIN, i64::MIN));
        assert_eq!((highest.area, highest.count), (i64::MAX, i64::MAX));
        assert_eq!((above.area, above.count), (0, 0));
        assert_eq!((below.area, below.count), (0, 0));
        assert_eq!(path.subj, vec![vec![Point64::new(i64::MIN, i64::MAX)]]);
    }

    #[test]
    fn test_load_nonexistent_file() {
        assert!(load_test("__nonexistent_file_xyz__.txt").is_none());
    }

    #[test]
    fn test_load_test_num_out_of_range() {
        let tmp_file = std::env::temp_dir().join("clipper2_test_range.txt");
        let filename = tmp_file.to_str().unwrap();

        let subj = vec![vec![
            Point64::new(0, 0),
            Point64::new(10, 0),
            Point64::new(10, 10),
        ]];

        assert!(save_test(
            filename,
            false,
            Some(&subj),
            None,
            None,
            50,
            1,
            ClipType::Union,
            FillRule::NonZero,
        ));

        // Test 1 should exist
        assert!(load_test_num(filename, 1).is_some());
        // Test 2 should not exist
        assert!(load_test_num(filename, 2).is_none());

        let _ = fs::remove_file(&tmp_file);
    }
}
