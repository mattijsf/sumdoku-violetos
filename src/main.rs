//! Sumdoku — Daily 5×5 Japanese sums puzzle for VioletOS.
//!
//! Matches the exact daily puzzle generator (FNV-1a + mulberry32 + line-by-line
//! constraint-propagation solver, `FIRST_DAY = 2026-11-11`, `n = 5`, `k = 4`)
//! and game rules of somdoku.nl (by mattix.io).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use violet::device::{FOCUS_LOST, LIFECYCLE, TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP};
use violet::faceplate::{self as fp, studio as st, Style, Typography};
use violet::time::{civil, days_from_civil, local, now_utc, zone};
use violet::{haptic, mix, Canvas, Color, Rect, Screen};

const N: usize = 5;
const K: u8 = 4;
const CELLS: usize = N * N;
const BLACK: u8 = 0;
const EMPTY: u8 = 255;

const FIRST_DAY_Y: i64 = 2026;
const FIRST_DAY_M: u32 = 11;
const FIRST_DAY_D: u32 = 11;
const LEVELS: [usize; 3] = [3, 4, 5];

// ----------------------------------------------------------------- Theme & Palette

#[derive(Clone, Copy, PartialEq, Eq)]
enum Theme {
    Studio,
    Somdoku,
}

impl Theme {
    fn toggle(self) -> Self {
        match self {
            Theme::Studio => Theme::Somdoku,
            Theme::Somdoku => Theme::Studio,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Theme::Studio => "studio",
            Theme::Somdoku => "somdoku",
        }
    }

    fn parse(s: &str) -> Self {
        match s {
            "somdoku" => Theme::Somdoku,
            _ => Theme::Studio,
        }
    }

    fn palette(self) -> Palette {
        match self {
            Theme::Studio => {
                let g = fp::g();
                let b = fp::b();
                Palette {
                    somdoku: false,
                    bg: g.chassis,
                    surface: b.key,
                    surface_pressed: b.key_pressed,
                    cell: b.key,
                    // Clearly darker than the chassis so highlighted row/col never blends into the background
                    cell_near: mix(g.chassis, g.ink_1, 0.10),
                    cell_edge: None,
                    digit_bg: g.on_strong,
                    digit_near: mix(g.on_strong, g.chassis, 0.22),
                    digit_edge: None,
                    digit_ink: g.ink_1,
                    black_bg: g.strong,
                    black_rim: None,
                    sel_ring: g.strong,
                    clue_sel_bg: Some(b.key),
                    ink: g.ink_1,
                    soft: g.ink_2,
                    faint: g.ink_3,
                    line: g.line,
                    primary_bg: g.strong,
                    primary_pressed: g.strong_pressed,
                    primary_edge: None,
                    primary_ink: g.on_strong,
                    pause_bg: b.key,
                    pause_pressed: b.key_pressed,
                    pause_ink: g.ink_1,
                    timeline_first: st::GOAL,
                    timeline_later: 0xFFC9_9A2E,
                    solved_green: st::GOAL,
                    home_bar: g.line_strong,
                }
            }
            Theme::Somdoku => Palette {
                somdoku: true,
                bg: 0xFF15_112A,
                surface: 0xFF21_1A3F,
                surface_pressed: 0xFF2B_2452,
                cell: 0xFF2B_2452,
                cell_near: 0xFF3D_3475,
                cell_edge: Some(0xFF0E_0A20),
                digit_bg: 0xFFFF_D257,
                digit_near: 0xFFFF_D257,
                digit_edge: Some(0xFFD2_9E15),
                digit_ink: 0xFF3B_2900,
                black_bg: 0xFF06_040E,
                black_rim: Some(0xFF3A_3170),
                sel_ring: 0xFF9A_82FF,
                clue_sel_bg: Some(0xFF3D_3475),
                ink: 0xFFF5_F2FF,
                soft: 0xFFA7_9FCC,
                faint: 0xFF7C_73A8,
                line: 0xFF35_2C63,
                primary_bg: 0xFF9A_82FF,
                primary_pressed: 0xFF83_6BF0,
                primary_edge: Some(0xFF6B_52DB),
                primary_ink: 0xFF15_0B3F,
                pause_bg: 0xFF9A_82FF,
                pause_pressed: 0xFF83_6BF0,
                pause_ink: 0xFF15_0B3F,
                timeline_first: 0xFF3D_DC84,
                timeline_later: 0xFFFF_C93D,
                solved_green: 0xFF3D_DC84,
                home_bar: 0xFF5A_5087,
            },
        }
    }
}

#[derive(Clone, Copy)]
struct Palette {
    somdoku: bool,
    bg: Color,
    surface: Color,
    surface_pressed: Color,
    cell: Color,
    cell_near: Color,
    cell_edge: Option<Color>,
    digit_bg: Color,
    digit_near: Color,
    digit_edge: Option<Color>,
    digit_ink: Color,
    black_bg: Color,
    black_rim: Option<Color>,
    sel_ring: Color,
    clue_sel_bg: Option<Color>,
    ink: Color,
    soft: Color,
    faint: Color,
    line: Color,
    primary_bg: Color,
    primary_pressed: Color,
    primary_edge: Option<Color>,
    primary_ink: Color,
    pause_bg: Color,
    pause_pressed: Color,
    pause_ink: Color,
    timeline_first: Color,
    timeline_later: Color,
    solved_green: Color,
    home_bar: Color,
}

/// Per-digit celebration colours from somdoku.nl (--c1..--c4, --e1..--e4, --t1..--t4).
fn somdoku_digit_colors(d: u8) -> (Color, Color, Color) {
    match d {
        1 => (0xFF59_B0FF, 0xFF2C_7FD0, 0xFF04_213D), // sky blue
        2 => (0xFF45_DD8B, 0xFF23_A45E, 0xFF04_301A), // mint green
        3 => (0xFFFF_CC45, 0xFFD3_9C12, 0xFF3B_2900), // warm yellow
        4 => (0xFFFF_7BAC, 0xFFD0_487E, 0xFF40_061F), // pink
        _ => (0xFFFF_D257, 0xFFD2_9E15, 0xFF3B_2900),
    }
}

// ----------------------------------------------------------------- Puzzle engine

struct Mulberry32(u32);

impl Mulberry32 {
    fn new(seed: u32) -> Self {
        Self(seed)
    }

    fn next_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut t = self.0;
        t = (t ^ (t >> 15)).wrapping_mul(t | 1);
        t ^= t.wrapping_add((t ^ (t >> 7)).wrapping_mul(t | 61));
        ((t ^ (t >> 14)) as f64) / 4_294_967_296.0
    }
}

fn fnv1a(text: &str) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    for b in text.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

type Clue = Vec<u8>;

fn clue_of(line: &[u8]) -> Clue {
    let mut sums = Vec::new();
    let mut run: u8 = 0;
    let mut open = false;
    for &v in line {
        if v > 0 {
            run += v;
            open = true;
        } else if open {
            sums.push(run);
            run = 0;
            open = false;
        }
    }
    if open {
        sums.push(run);
    }
    sums
}

fn clues_of(grid: &[u8; CELLS]) -> ([Clue; N], [Clue; N]) {
    let rows = std::array::from_fn(|r| clue_of(&grid[r * N..(r + 1) * N]));
    let cols = std::array::from_fn(|c| {
        let col: [u8; N] = std::array::from_fn(|r| grid[r * N + c]);
        clue_of(&col)
    });
    (rows, cols)
}

fn lines_by_clue() -> HashMap<Clue, Vec<[u8; N]>> {
    let mut by_clue: HashMap<Clue, Vec<[u8; N]>> = HashMap::new();
    let mut line = [BLACK; N];
    let every: u32 = ((1 << (K + 1)) - 1) & !1;

    fn walk(
        i: usize,
        used: u32,
        every: u32,
        line: &mut [u8; N],
        by_clue: &mut HashMap<Clue, Vec<[u8; N]>>,
    ) {
        if i == N {
            if used != every {
                return;
            }
            let clue = clue_of(line);
            by_clue.entry(clue).or_default().push(*line);
            return;
        }
        line[i] = BLACK;
        walk(i + 1, used, every, line, by_clue);
        for d in 1..=K {
            if (used & (1 << d)) != 0 {
                continue;
            }
            line[i] = d;
            walk(i + 1, used | (1 << d), every, line, by_clue);
        }
        line[i] = BLACK;
    }

    walk(0, 0, every, &mut line, &mut by_clue);
    by_clue
}

fn solve(
    all: &HashMap<Clue, Vec<[u8; N]>>,
    rows: &[Clue; N],
    cols: &[Clue; N],
) -> Option<([u8; CELLS], usize)> {
    struct LineFits {
        cells: [usize; N],
        fits: Vec<[u8; N]>,
    }

    let mut lines: Vec<LineFits> = Vec::with_capacity(N * 2);
    for r in 0..N {
        lines.push(LineFits {
            cells: std::array::from_fn(|c| r * N + c),
            fits: all.get(&rows[r]).cloned().unwrap_or_default(),
        });
    }
    for c in 0..N {
        lines.push(LineFits {
            cells: std::array::from_fn(|r| r * N + c),
            fits: all.get(&cols[c]).cloned().unwrap_or_default(),
        });
    }

    let mut domain = [(1u32 << (K + 1)) - 1; CELLS];
    let mut passes = 0usize;
    let mut changed = true;
    while changed {
        changed = false;
        passes += 1;
        for line in &mut lines {
            line.fits.retain(|fit| {
                fit.iter()
                    .enumerate()
                    .all(|(i, &val)| (domain[line.cells[i]] & (1 << val)) != 0)
            });
            if line.fits.is_empty() {
                return None;
            }
            for (i, &cell) in line.cells.iter().enumerate() {
                let mut seen = 0u32;
                for fit in &line.fits {
                    seen |= 1 << fit[i];
                }
                if seen != domain[cell] {
                    domain[cell] = seen;
                    changed = true;
                }
            }
        }
    }

    if domain.iter().any(|&bits| bits == 0 || (bits & (bits - 1)) != 0) {
        return None;
    }
    let mut grid = [0u8; CELLS];
    for i in 0..CELLS {
        grid[i] = domain[i].trailing_zeros() as u8;
    }
    Some((grid, passes - 1))
}

fn random_grid(rng: &mut Mulberry32) -> [u8; CELLS] {
    let mut grid = [0u8; CELLS];
    let mut in_row = [0u32; N];
    let mut in_col = [0u32; N];

    fn fill(
        i: usize,
        rng: &mut Mulberry32,
        grid: &mut [u8; CELLS],
        in_row: &mut [u32; N],
        in_col: &mut [u32; N],
    ) -> bool {
        if i == CELLS {
            return true;
        }
        let r = i / N;
        let c = i % N;
        let mut symbols: [u8; N] = std::array::from_fn(|s| (s + 1) as u8);
        for a in (1..N).rev() {
            let b = (rng.next_f64() * (a + 1) as f64).floor() as usize;
            symbols.swap(a, b);
        }
        for sym in symbols {
            let bit = 1u32 << sym;
            if ((in_row[r] | in_col[c]) & bit) != 0 {
                continue;
            }
            grid[i] = sym;
            in_row[r] |= bit;
            in_col[c] |= bit;
            if fill(i + 1, rng, grid, in_row, in_col) {
                return true;
            }
            in_row[r] &= !bit;
            in_col[c] &= !bit;
        }
        false
    }

    fill(0, rng, &mut grid, &mut in_row, &mut in_col);
    for cell in &mut grid {
        if *cell > K {
            *cell = BLACK;
        }
    }
    grid
}

struct Puzzle {
    solution: [u8; CELLS],
    rows: [Clue; N],
    cols: [Clue; N],
}

fn level_of(day: &str) -> usize {
    let mut rng = Mulberry32::new(fnv1a(&format!("niveau {day}")));
    let idx = (rng.next_f64() * LEVELS.len() as f64).floor() as usize;
    LEVELS[idx.min(LEVELS.len() - 1)]
}

fn daily_puzzle(day: &str) -> Puzzle {
    let level = level_of(day);
    let max_passes = if level == *LEVELS.last().unwrap() { 99 } else { level };
    let all = lines_by_clue();
    let mut rng = Mulberry32::new(fnv1a(&format!("sommetje {day}")));
    for _ in 0..20_000 {
        let solution = random_grid(&mut rng);
        let (rows, cols) = clues_of(&solution);
        if let Some((_, passes)) = solve(&all, &rows, &cols) {
            if passes >= level && passes <= max_passes {
                return Puzzle { solution, rows, cols };
            }
        }
    }
    // Fallback (should never happen for n=5, k=4)
    let solution = random_grid(&mut rng);
    let (rows, cols) = clues_of(&solution);
    Puzzle { solution, rows, cols }
}

// ----------------------------------------------------------------- Date & clock

fn current_local_ymd() -> (i64, u32, u32, usize) {
    let utc = now_utc();
    let city = violet::sys("get time.city")
        .trim()
        .parse::<usize>()
        .unwrap_or(0);
    if let Some(loc) = local(zone(city), utc) {
        return (loc.year, loc.month, loc.day, loc.weekday);
    }
    let days = utc.div_euclid(86_400);
    let (y, m, d) = civil(days);
    let weekday = (days + 3).rem_euclid(7) as usize;
    (y, m, d, weekday)
}

fn format_day(y: i64, m: u32, d: u32) -> String {
    format!("{y:04}-{m:02}-{d:02}")
}

fn format_human_date(m: u32, d: u32, weekday: usize) -> String {
    const WEEKDAYS: [&str; 7] = [
        "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday",
    ];
    const MONTHS: [&str; 12] = [
        "January", "February", "March", "April", "May", "June",
        "July", "August", "September", "October", "November", "December",
    ];
    let wd = WEEKDAYS[weekday % 7];
    let mo = MONTHS[((m as usize).saturating_sub(1)).min(11)];
    format!("{wd}, {d} {mo}")
}

fn puzzle_number(y: i64, m: u32, d: u32) -> i64 {
    days_from_civil(y, m, d) - days_from_civil(FIRST_DAY_Y, FIRST_DAY_M, FIRST_DAY_D) + 1
}

fn day_before(day: &str) -> Option<String> {
    let mut parts = day.split('-');
    let y: i64 = parts.next()?.parse().ok()?;
    let m: u32 = parts.next()?.parse().ok()?;
    let d: u32 = parts.next()?.parse().ok()?;
    let (py, pm, pd) = civil(days_from_civil(y, m, d) - 1);
    Some(format_day(py, pm, pd))
}

fn format_clock(ms: u64) -> String {
    let s = ms / 1000;
    let h = s / 3600;
    let m = (s % 3600) / 60;
    let sec = s % 60;
    if h > 0 {
        format!("{h}:{m:02}:{sec:02}")
    } else {
        format!("{m}:{sec:02}")
    }
}

// ----------------------------------------------------------------- Game state & persistence

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Ready,
    Play,
    Done,
    Rules,
}

struct Trail {
    order: Vec<usize>,
    changed: [bool; CELLS],
    edits: u32,
}

impl Trail {
    fn new() -> Self {
        Self {
            order: Vec::with_capacity(CELLS),
            changed: [false; CELLS],
            edits: 0,
        }
    }

    fn note_move(&mut self, cell: usize, from: u8, to: u8, slip: bool) {
        if to == from {
            return;
        }
        if from == EMPTY {
            if !self.order.contains(&cell) {
                self.order.push(cell);
            }
        } else if !slip {
            self.edits += 1;
            self.changed[cell] = true;
        }
    }

    fn marks(&self) -> Vec<bool> {
        // true = right away (first go), false = changed later
        self.order.iter().map(|&c| !self.changed[c]).collect()
    }
}

struct GameState {
    day: String,
    human_date: String,
    number: i64,
    puzzle: Puzzle,
    cells: [u8; CELLS],
    trail: Trail,
    started: bool,
    paused: bool,
    finished: bool,
    active_ms: u64,
    last_tick: Option<Instant>,
    selected: Option<usize>,
    just_filled: Option<usize>,
    solved_days: Vec<String>,
    viewing_board: bool,
    view: View,
    rules_return: View,
    theme: Theme,
}

impl GameState {
    fn is_live(&self) -> bool {
        self.started && !self.paused && !self.finished && self.view == View::Play
    }

    fn tick(&mut self) {
        let now = Instant::now();
        if let Some(prev) = self.last_tick {
            let dt = now.saturating_duration_since(prev);
            if dt < Duration::from_secs(5) {
                self.active_ms += dt.as_millis() as u64;
            }
        }
        self.last_tick = if self.is_live() { Some(now) } else { None };
    }

    fn start(&mut self) {
        if self.finished {
            self.view = View::Done;
            return;
        }
        self.started = true;
        self.paused = false;
        self.view = View::Play;
        self.last_tick = Some(Instant::now());
        self.save();
    }

    fn pause(&mut self) {
        self.tick();
        if !self.started || self.finished {
            return;
        }
        self.paused = true;
        self.selected = None;
        self.last_tick = None;
        self.view = View::Ready;
        self.save();
    }

    fn select(&mut self, idx: Option<usize>) {
        if !self.is_live() {
            return;
        }
        let next = if self.selected == idx { None } else { idx };
        if let Some(c) = next {
            if Some(c) != self.just_filled {
                self.just_filled = None;
            }
        }
        self.selected = next;
    }

    fn put(&mut self, value: u8) {
        let Some(sel) = self.selected else { return };
        if !self.is_live() {
            return;
        }
        let from = self.cells[sel];
        let to = if from == value { EMPTY } else { value };
        let slip = self.just_filled == Some(sel);
        self.trail.note_move(sel, from, to, slip);
        self.cells[sel] = to;
        self.just_filled = Some(sel);
        self.tick();

        if self.cells == self.puzzle.solution {
            self.finished = true;
            self.selected = None;
            self.last_tick = None;
            if !self.solved_days.contains(&self.day) {
                self.solved_days.push(self.day.clone());
                if self.solved_days.len() > 60 {
                    let drop = self.solved_days.len() - 60;
                    self.solved_days.drain(0..drop);
                }
            }
            self.viewing_board = false;
            self.view = View::Done;
            haptic("success");
        } else if to == EMPTY {
            haptic("tick");
        } else if to == BLACK {
            haptic("commit");
        } else {
            haptic("press");
        }
        self.save();
    }

    fn streak(&self) -> usize {
        let solved_on = |d: &str| self.solved_days.iter().any(|s| s == d);
        let mut count = 0usize;
        let mut cursor = if solved_on(&self.day) {
            Some(self.day.clone())
        } else {
            day_before(&self.day)
        };
        while let Some(d) = cursor {
            if !solved_on(&d) {
                break;
            }
            count += 1;
            cursor = day_before(&d);
        }
        count
    }

    fn open_count(&self) -> usize {
        self.cells.iter().filter(|&&v| v == EMPTY).count()
    }

    fn app_id() -> String {
        let prog = std::env::args().next().unwrap_or_default();
        prog.rsplit('/')
            .next()
            .filter(|n| !n.is_empty())
            .unwrap_or("sumdoku")
            .to_string()
    }

    fn save(&self) {
        let cells_s: String = self
            .cells
            .iter()
            .map(|&v| match v {
                EMPTY => '.',
                0 => '0',
                1..=9 => (b'0' + v) as char,
                _ => '.',
            })
            .collect();
        let order_s: Vec<String> = self.trail.order.iter().map(|i| i.to_string()).collect();
        let changed_s: String = self
            .trail
            .changed
            .iter()
            .map(|&b| if b { '1' } else { '0' })
            .collect();
        let solved_s = self.solved_days.join(",");
        let out = format!(
            "v=1\nday={}\ntheme={}\nstarted={}\npaused={}\nfinished={}\nactive={}\ncells={}\norder={}\nchanged={}\nedits={}\nsolved={}\n",
            self.day,
            self.theme.as_str(),
            self.started as u8,
            self.paused as u8,
            self.finished as u8,
            self.active_ms,
            cells_s,
            order_s.join(","),
            changed_s,
            self.trail.edits,
            solved_s
        );
        if let Err(e) = std::fs::write(format!("/data/{}", Self::app_id()), out) {
            println!("sumdoku: save error: {e}");
        }
    }

    fn load() -> Self {
        let (y, m, d, wd) = current_local_ymd();
        let day = format_day(y, m, d);
        let human_date = format_human_date(m, d, wd);
        let number = puzzle_number(y, m, d);
        let puzzle = daily_puzzle(&day);

        let mut state = Self {
            day: day.clone(),
            human_date,
            number,
            puzzle,
            cells: [EMPTY; CELLS],
            trail: Trail::new(),
            started: false,
            paused: false,
            finished: false,
            active_ms: 0,
            last_tick: None,
            selected: None,
            just_filled: None,
            solved_days: Vec::new(),
            viewing_board: false,
            view: View::Ready,
            rules_return: View::Ready,
            theme: Theme::Studio,
        };

        let Ok(raw) = std::fs::read_to_string(format!("/data/{}", Self::app_id())) else {
            return state;
        };
        let mut map = HashMap::new();
        for line in raw.lines() {
            if let Some((k, v)) = line.split_once('=') {
                map.insert(k.trim(), v.trim());
            }
        }
        if let Some(&t) = map.get("theme") {
            state.theme = Theme::parse(t);
        }
        if let Some(&solved_s) = map.get("solved") {
            state.solved_days = solved_s
                .split(',')
                .filter(|s| !s.is_empty())
                .map(|s| s.to_string())
                .collect();
        }
        if map.get("day").copied() != Some(day.as_str()) {
            return state;
        }
        if let Some(&cells_s) = map.get("cells") {
            if cells_s.len() == CELLS {
                for (i, ch) in cells_s.chars().enumerate() {
                    state.cells[i] = match ch {
                        '.' => EMPTY,
                        '0' => BLACK,
                        '1'..='4' => (ch as u8) - b'0',
                        _ => EMPTY,
                    };
                }
            }
        }
        if let Some(&order_s) = map.get("order") {
            state.trail.order = order_s
                .split(',')
                .filter_map(|s| s.parse::<usize>().ok())
                .filter(|&i| i < CELLS)
                .collect();
        }
        if let Some(&changed_s) = map.get("changed") {
            if changed_s.len() == CELLS {
                for (i, ch) in changed_s.chars().enumerate() {
                    state.trail.changed[i] = ch == '1';
                }
            }
        }
        if let Some(&e) = map.get("edits") {
            state.trail.edits = e.parse().unwrap_or(0);
        }
        if let Some(&a) = map.get("active") {
            state.active_ms = a.parse().unwrap_or(0);
        }
        state.started = map.get("started").copied() == Some("1");
        state.finished = map.get("finished").copied() == Some("1");
        // Coming back to an in-progress game always lands on the pause screen.
        state.paused = map.get("paused").copied() == Some("1") || (state.started && !state.finished);
        state.view = if state.finished {
            View::Done
        } else {
            View::Ready
        };
        state
    }
}

// ----------------------------------------------------------------- Layout (points, 360 × 800)

const HEADER_TOP: f32 = 48.0; // 12 pt breathing room below the 36 pt status bar
const TITLE_TOP: f32 = 59.0; // vertically centred with the 44 pt header buttons
const BTN_LEFT_PT: (f32, f32, f32, f32) = (16.0, HEADER_TOP, 44.0, 44.0);
const BTN_RIGHT_PT: (f32, f32, f32, f32) = (300.0, HEADER_TOP, 44.0, 44.0);

// Board layout in logical points (52 pt cells, visually centred with row clues)
const BOARD_LEFT: f32 = 58.0; // grid 58..338 (22 pt right margin; row clues ~22..48 pt)
const BOARD_TOP: f32 = 178.0; // Play screen board top (grid 178..458)
const SOLVED_BOARD_TOP: f32 = 216.0; // Vertically centred on "View solved board" screen
const CELL_SIZE: f32 = 52.0;
const CELL_GAP: f32 = 5.0;
const CELL_STRIDE: f32 = CELL_SIZE + CELL_GAP;

// Keypad layout in logical points
const PAD_X: f32 = 16.0;
const PAD_W: f32 = 328.0;
const PAD_GAP: f32 = 8.0;
const DIGIT_Y: f32 = 532.0;
const DIGIT_H: f32 = 64.0;
const TOOL_Y: f32 = 606.0;
const TOOL_H: f32 = 63.0;

// Picker (hold-and-slide) layout in logical points
const HOLD_MS: u64 = 350;
const PICKER_REACH_PT: f32 = 56.0;
const PICKER_ITEM_PT: f32 = 46.0;
const PICKER_GAP_PT: f32 = 6.0;
const PICKER_PAD_PT: f32 = 6.0;
const PICKER_COUNT: usize = 6;
const PICKER_W_PT: f32 =
    PICKER_COUNT as f32 * PICKER_ITEM_PT + (PICKER_COUNT - 1) as f32 * PICKER_GAP_PT + 2.0 * PICKER_PAD_PT;
const PICKER_H_PT: f32 = PICKER_ITEM_PT + 2.0 * PICKER_PAD_PT;
const PICKER_VALUES: [u8; PICKER_COUNT] = [1, 2, 3, 4, BLACK, EMPTY];

#[derive(Clone, Copy)]
struct PendingHold {
    cell: usize,
    x_px: i32,
    y_px: i32,
    since: Instant,
}

#[derive(Clone, Copy)]
struct PickerState {
    cell: usize,
    left: f32,
    top: f32,
    zone: (f32, f32, f32, f32), // left, top, right, bottom in logical pt
    lit: Option<usize>,
}

impl PickerState {
    fn open_for(cell: usize) -> Self {
        let (cx, cy, cw, ch) = cell_rect_pt(cell / N, cell % N);
        let left = (cx + cw / 2.0 - PICKER_W_PT / 2.0)
            .clamp(8.0, 360.0 - PICKER_W_PT - 8.0);
        let above = cy - PICKER_H_PT - 10.0;
        let top = if above >= HEADER_TOP + 52.0 { above } else { cy + ch + 10.0 };
        let zone = (
            cx.min(left) - PICKER_REACH_PT,
            cy.min(top) - PICKER_REACH_PT,
            (cx + cw).max(left + PICKER_W_PT) + PICKER_REACH_PT,
            (cy + ch).max(top + PICKER_H_PT) + PICKER_REACH_PT,
        );
        Self {
            cell,
            left,
            top,
            zone,
            lit: None,
        }
    }

    fn in_zone(&self, x_pt: f32, y_pt: f32) -> bool {
        let (zl, zt, zr, zb) = self.zone;
        x_pt >= zl && x_pt <= zr && y_pt >= zt && y_pt <= zb
    }

    fn option_at(&self, x_pt: f32, y_pt: f32) -> Option<usize> {
        if y_pt < self.top - 12.0
            || y_pt > self.top + PICKER_H_PT + 4.0
            || x_pt < self.left - 12.0
            || x_pt > self.left + PICKER_W_PT + 12.0
        {
            return None;
        }
        let mut best = 0usize;
        let mut best_dist = f32::MAX;
        for j in 0..PICKER_COUNT {
            let cx = self.left
                + PICKER_PAD_PT
                + j as f32 * (PICKER_ITEM_PT + PICKER_GAP_PT)
                + PICKER_ITEM_PT / 2.0;
            let dist = (x_pt - cx).abs();
            if dist < best_dist {
                best_dist = dist;
                best = j;
            }
        }
        Some(best)
    }
}

// Primary bottom CTA (Ready / Rules / Done)
const CTA_X: f32 = 16.0;
const CTA_Y: f32 = 620.0;
const CTA_W: f32 = 328.0;
const CTA_H: f32 = st::KEY_H;

fn pt_rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    st::rect(x, y, w, h)
}

fn cell_rect_pt_at(r: usize, c: usize, board_top: f32) -> (f32, f32, f32, f32) {
    (
        BOARD_LEFT + c as f32 * CELL_STRIDE,
        board_top + r as f32 * CELL_STRIDE,
        CELL_SIZE,
        CELL_SIZE,
    )
}

fn cell_rect_pt(r: usize, c: usize) -> (f32, f32, f32, f32) {
    cell_rect_pt_at(r, c, BOARD_TOP)
}

fn digit_key_pt(d: u8) -> (f32, f32, f32, f32) {
    let w = (PAD_W - PAD_GAP * 3.0) / 4.0;
    let idx = (d - 1) as f32;
    (PAD_X + idx * (w + PAD_GAP), DIGIT_Y, w, DIGIT_H)
}

fn tool_key_pt(idx: usize) -> (f32, f32, f32, f32) {
    let w = (PAD_W - PAD_GAP) / 2.0;
    (PAD_X + idx as f32 * (w + PAD_GAP), TOOL_Y, w, TOOL_H)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hit {
    StartOrResume,
    Pause,
    Help,
    Back,
    ThemeToggle,
    Cell(usize),
    Digit(u8),
    Black,
    Clear,
    ToggleBoard,
}

fn hit_test(state: &GameState, px: i32, py: i32) -> Option<Hit> {
    let back_box = pt_rect(6.0, HEADER_TOP - 8.0, 64.0, 64.0);
    let help_box = pt_rect(290.0, HEADER_TOP - 8.0, 64.0, 64.0);

    match state.view {
        View::Ready => {
            if back_box.contains(px, py) {
                return Some(Hit::ThemeToggle);
            }
            if help_box.contains(px, py) {
                return Some(Hit::Help);
            }
            if pt_rect(CTA_X, CTA_Y, CTA_W, CTA_H).contains(px, py) {
                return Some(Hit::StartOrResume);
            }
            None
        }
        View::Rules => {
            if back_box.contains(px, py) {
                return Some(Hit::Back);
            }
            if help_box.contains(px, py) {
                return Some(Hit::ThemeToggle);
            }
            if pt_rect(CTA_X, 650.0, CTA_W, CTA_H).contains(px, py) {
                return Some(Hit::Back);
            }
            None
        }
        View::Done => {
            if state.viewing_board {
                if back_box.contains(px, py) {
                    return Some(Hit::ToggleBoard);
                }
                if help_box.contains(px, py) {
                    return Some(Hit::ThemeToggle);
                }
                if pt_rect(CTA_X, 640.0, CTA_W, CTA_H).contains(px, py) {
                    return Some(Hit::ToggleBoard);
                }
                return None;
            }
            if back_box.contains(px, py) {
                return Some(Hit::ThemeToggle);
            }
            if help_box.contains(px, py) {
                return Some(Hit::Help);
            }
            if pt_rect(CTA_X, 616.0, CTA_W, CTA_H).contains(px, py) {
                return Some(Hit::ToggleBoard);
            }
            None
        }
        View::Play => {
            if back_box.contains(px, py) {
                return Some(Hit::Pause);
            }
            if help_box.contains(px, py) {
                return Some(Hit::Help);
            }
            for r in 0..N {
                for c in 0..N {
                    let (x, y, w, h) = cell_rect_pt(r, c);
                    if pt_rect(x - 2.0, y - 2.0, w + 4.0, h + 4.0).contains(px, py) {
                        return Some(Hit::Cell(r * N + c));
                    }
                }
            }
            for d in 1..=K {
                let (x, y, w, h) = digit_key_pt(d);
                if pt_rect(x, y, w, h).contains(px, py) {
                    return Some(Hit::Digit(d));
                }
            }
            let (bx, by, bw, bh) = tool_key_pt(0);
            if pt_rect(bx, by, bw, bh).contains(px, py) {
                return Some(Hit::Black);
            }
            let (cx, cy, cw, ch) = tool_key_pt(1);
            if pt_rect(cx, cy, cw, ch).contains(px, py) {
                return Some(Hit::Clear);
            }
            None
        }
    }
}

// ----------------------------------------------------------------- Drawing helpers

fn style_sized(size: f32, line: f32, weight: u16) -> Style {
    Style {
        size,
        line,
        weight,
        ..st::text_style()
    }
}

fn draw_page(c: &mut Canvas, p: &Palette) {
    let r = c.bounds();
    c.fill(r, p.bg);
}

fn draw_name(c: &mut Canvas, fonts: &Typography, text: &str, top: f32, p: &Palette) {
    let style = fp::t().title;
    let w = fonts.width(style, text);
    fonts.label(c, style, text, ((360.0 - w) / 2.0).round(), top, p.ink);
}

fn draw_figure(c: &mut Canvas, fonts: &Typography, value: &str, top: f32, p: &Palette) {
    let style = Style {
        tracking_em: -0.01,
        ..fp::t().readout_xl
    };
    let wv = fonts.width(style, value);
    let x = ((360.0 - wv) / 2.0).round();
    fonts.label(c, style, value, x, top, p.ink);
}

fn draw_home_bar(c: &mut Canvas, p: &Palette) {
    if !p.somdoku {
        fp::home_indicator(c);
        return;
    }
    let bounds = fp::bounds((360.0 - 48.0) / 2.0, 800.0 - 4.0 - 2.0, 48.0, 2.0);
    c.round_rect(bounds, fp::SCALE, p.home_bar);
}

fn draw_raised_rect(
    c: &mut Canvas,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius_pt: f32,
    fill: Color,
    edge: Option<Color>,
    lip: f32,
) {
    let r = radius_pt * fp::SCALE;
    if let Some(ec) = edge {
        c.round_rect(pt_rect(x, y + lip, w, h), r, ec);
    }
    c.round_rect(pt_rect(x, y, w, h), r, fill);
}

fn draw_cta(
    c: &mut Canvas,
    fonts: &Typography,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    word: &str,
    primary: bool,
    pressed: bool,
    p: &Palette,
) {
    let (fill, edge, ink) = if primary {
        (
            if pressed { p.primary_pressed } else { p.primary_bg },
            p.primary_edge,
            p.primary_ink,
        )
    } else {
        (
            if pressed { p.surface_pressed } else { p.surface },
            p.cell_edge,
            p.ink,
        )
    };
    let shift = if pressed && edge.is_some() { 2.0 } else { 0.0 };
    let lip = if pressed { 1.0 } else { 3.0 };
    draw_raised_rect(c, x, y + shift, w, h, st::KEY_RADIUS, fill, edge, lip);
    let style = Style {
        size: 15.0,
        line: 20.0,
        weight: if p.somdoku && primary { 500 } else { 400 },
        ..st::text_style()
    };
    let tw = fonts.width(style, word);
    let left = (x + (w - tw) / 2.0).round();
    fonts.label(c, style, word, left, y + shift + ((h - 20.0) / 2.0).round(), ink);
}

fn draw_round_btn(
    c: &mut Canvas,
    fonts: &Typography,
    pt: (f32, f32, f32, f32),
    kind: &str,
    pressed: bool,
    p: &Palette,
) {
    let (x, y, w, h) = pt;
    let (bg, ink, edge) = if kind == "pause" {
        (
            if pressed { p.pause_pressed } else { p.pause_bg },
            p.pause_ink,
            if p.somdoku { p.primary_edge } else { None },
        )
    } else {
        (
            if pressed { p.surface_pressed } else { p.surface },
            p.ink,
            p.cell_edge,
        )
    };
    let shift = if pressed && edge.is_some() { 1.0 } else { 0.0 };
    let lip = if pressed { 1.0 } else { 2.0 };
    draw_raised_rect(c, x, y + shift, w, h, st::KEY_RADIUS, bg, edge, lip);
    let y = y + shift;
    match kind {
        "help" => {
            let s = style_sized(18.0, 22.0, 500);
            fonts.label_mid(c, s, "?", x, x + w, y + (h - 22.0) / 2.0, ink);
        }
        "pause" => {
            let bar_w = 3.2;
            let bar_h = 14.0;
            let gap = 4.6;
            let bx = x + (w - (bar_w * 2.0 + gap)) / 2.0;
            let by = y + (h - bar_h) / 2.0;
            c.round_rect(pt_rect(bx, by, bar_w, bar_h), 1.6 * fp::SCALE, ink);
            c.round_rect(pt_rect(bx + bar_w + gap, by, bar_w, bar_h), 1.6 * fp::SCALE, ink);
        }
        "theme" => {
            // 2×2 swatch previewing the OTHER theme you'll switch to
            let sq = 7.5;
            let gap = 2.5;
            let sx0 = x + (w - (sq * 2.0 + gap)) / 2.0;
            let sy0 = y + (h - (sq * 2.0 + gap)) / 2.0;
            let r = 2.2 * fp::SCALE;
            let (c00, c01, c10, c11) = if p.somdoku {
                // Switching to Studio (white/grey/black monochrome)
                (0xFFFF_FFFF, 0xFF00_0000, 0xFF00_0000, 0xFFD4_D4D4)
            } else {
                // Switching to Somdoku (pink/purple/yellow/blue)
                (0xFFFF_7BAC, 0xFF15_112A, 0xFFFF_D257, 0xFF59_B0FF)
            };
            c.round_rect(pt_rect(sx0, sy0, sq, sq), r, c00);
            c.round_rect(pt_rect(sx0 + sq + gap, sy0, sq, sq), r, c01);
            c.round_rect(pt_rect(sx0, sy0 + sq + gap, sq, sq), r, c10);
            c.round_rect(pt_rect(sx0 + sq + gap, sy0 + sq + gap, sq, sq), r, c11);
        }
        _ => {
            fp::icon(c, kind, x + (w - 16.0) / 2.0, y + (h - 16.0) / 2.0, 16.0, ink);
        }
    }
}

fn draw_hero_mark(c: &mut Canvas, fonts: &Typography, cx: f32, top: f32, p: &Palette) {
    let s = 42.0;
    let g = 6.0;
    let x0 = cx - (s * 2.0 + g) / 2.0;
    let r = 11.0;
    let digit_style = style_sized(21.0, 25.0, 500);

    let (bg4, edge4, ink4) = if p.somdoku {
        let (bg, e, ink) = somdoku_digit_colors(4);
        (bg, Some(e), ink)
    } else {
        (p.surface, None, p.ink)
    };
    let (bg1, edge1, ink1) = if p.somdoku {
        let (bg, e, ink) = somdoku_digit_colors(1);
        (bg, Some(e), ink)
    } else {
        (p.surface, None, p.ink)
    };

    // Top-left: 4
    draw_raised_rect(c, x0, top, s, s, r, bg4, edge4, 3.0);
    fonts.label_mid(c, digit_style, "4", x0, x0 + s, top + (s - 25.0) / 2.0, ink4);

    // Top-right: black
    let bx = x0 + s + g;
    if let Some(rim) = p.black_rim {
        draw_raised_rect(c, bx, top, s, s, r, rim, Some(0xFF00_0000), 3.0);
        c.round_rect(pt_rect(bx + 1.0, top + 1.0, s - 2.0, s - 2.0), (r - 1.0) * fp::SCALE, p.black_bg);
    } else {
        c.round_rect(pt_rect(bx, top, s, s), r * fp::SCALE, p.black_bg);
    }

    // Bottom-left: black
    let by = top + s + g;
    if let Some(rim) = p.black_rim {
        draw_raised_rect(c, x0, by, s, s, r, rim, Some(0xFF00_0000), 3.0);
        c.round_rect(pt_rect(x0 + 1.0, by + 1.0, s - 2.0, s - 2.0), (r - 1.0) * fp::SCALE, p.black_bg);
    } else {
        c.round_rect(pt_rect(x0, by, s, s), r * fp::SCALE, p.black_bg);
    }

    // Bottom-right: 1
    draw_raised_rect(c, bx, by, s, s, r, bg1, edge1, 3.0);
    fonts.label_mid(c, digit_style, "1", bx, bx + s, by + (s - 25.0) / 2.0, ink1);
}

fn draw_board(
    c: &mut Canvas,
    fonts: &Typography,
    state: &GameState,
    interactive: bool,
    board_top: f32,
    p: &Palette,
) {
    let sel = if interactive { state.selected } else { None };
    let sel_r = sel.map(|i| i / N);
    let sel_c = sel.map(|i| i % N);
    let show_solved_colors = state.finished && !interactive && p.somdoku;

    let clue_style = style_sized(14.0, 18.0, 500);
    let cell_digit_style = style_sized(23.0, 27.0, 500);

    // Column clues above each column (stacked with symmetric pill padding)
    let clue_line_h = 18.0;
    let col_pad_y = 5.0;
    let col_pill_bottom = board_top - 6.0;
    for col in 0..N {
        let clue = &state.puzzle.cols[col];
        let x0 = BOARD_LEFT + col as f32 * CELL_STRIDE;
        let is_sel_col = sel_c == Some(col);
        let count = clue.len();
        let pill_h = count as f32 * clue_line_h + 2.0 * col_pad_y;
        let pill_top = col_pill_bottom - pill_h;
        if is_sel_col {
            if let Some(pill) = p.clue_sel_bg {
                c.round_rect(
                    pt_rect(x0 + 6.0, pill_top, CELL_SIZE - 12.0, pill_h),
                    8.0 * fp::SCALE,
                    pill,
                );
            }
        }
        let ink = if show_solved_colors {
            p.solved_green
        } else if is_sel_col || p.somdoku {
            p.ink
        } else {
            p.soft
        };
        for (j, &sum) in clue.iter().enumerate() {
            let y = pill_top + col_pad_y + j as f32 * clue_line_h;
            fonts.label_mid(c, clue_style, &sum.to_string(), x0, x0 + CELL_SIZE, y, ink);
        }
    }

    // Row clues to the left of each row (symmetric pill padding)
    let row_pill_h = 28.0;
    let row_pad_x = 6.0;
    let row_pill_right = BOARD_LEFT - 6.0;
    for row in 0..N {
        let clue = &state.puzzle.rows[row];
        let row_y = board_top + row as f32 * CELL_STRIDE;
        let y_mid = row_y + (CELL_SIZE - clue_line_h) / 2.0;
        let is_sel_row = sel_r == Some(row);
        let text: Vec<String> = clue.iter().map(|s| s.to_string()).collect();
        let line = text.join("  ");
        if is_sel_row {
            if let Some(pill) = p.clue_sel_bg {
                let tw = fonts.width(clue_style, &line);
                let pw = (tw + 2.0 * row_pad_x).max(26.0);
                c.round_rect(
                    pt_rect(row_pill_right - pw, row_y + (CELL_SIZE - row_pill_h) / 2.0, pw, row_pill_h),
                    8.0 * fp::SCALE,
                    pill,
                );
            }
        }
        let ink = if show_solved_colors {
            p.solved_green
        } else if is_sel_row || p.somdoku {
            p.ink
        } else {
            p.soft
        };
        fonts.label_end(c, clue_style, &line, row_pill_right - row_pad_x, y_mid, ink);
    }

    // 5×5 cells
    let corner_pt = 12.0;
    let corner = corner_pt * fp::SCALE;
    for r in 0..N {
        for col in 0..N {
            let idx = r * N + col;
            let val = state.cells[idx];
            let is_sel = sel == Some(idx);
            let is_near = !is_sel && (sel_r == Some(r) || sel_c == Some(col));
            let (x, y, w, h) = cell_rect_pt_at(r, col, board_top);

            let (bg, edge, digit_ink) = match val {
                BLACK => (p.black_bg, if p.somdoku { Some(0xFF00_0000) } else { None }, p.ink),
                EMPTY => (
                    if is_near { p.cell_near } else { p.cell },
                    p.cell_edge,
                    p.ink,
                ),
                d if show_solved_colors => {
                    let (c_bg, c_e, c_ink) = somdoku_digit_colors(d);
                    (c_bg, Some(c_e), c_ink)
                }
                _ => (
                    if is_near { p.digit_near } else { p.digit_bg },
                    p.digit_edge,
                    p.digit_ink,
                ),
            };

            if is_sel {
                // Crisp selection ring
                c.round_rect(pt_rect(x - 1.5, y - 1.5, w + 3.0, h + 3.0), (corner_pt + 1.5) * fp::SCALE, p.sel_ring);
                if val == BLACK && !p.somdoku {
                    c.round_rect(pt_rect(x + 2.5, y + 2.5, w - 5.0, h - 5.0), (corner_pt - 2.0) * fp::SCALE, p.bg);
                    c.round_rect(pt_rect(x + 4.5, y + 4.5, w - 9.0, h - 9.0), (corner_pt - 4.0) * fp::SCALE, bg);
                } else {
                    c.round_rect(pt_rect(x + 2.0, y + 2.0, w - 4.0, h - 4.0), (corner_pt - 2.0) * fp::SCALE, bg);
                }
            } else if val == BLACK && show_solved_colors {
                c.round_rect(pt_rect(x, y, w, h), corner, p.solved_green);
                c.round_rect(pt_rect(x + 2.5, y + 2.5, w - 5.0, h - 5.0), (corner_pt - 2.0) * fp::SCALE, bg);
            } else if val == BLACK && p.black_rim.is_some() {
                draw_raised_rect(c, x, y, w, h, corner_pt, p.black_rim.unwrap(), edge, 2.5);
                c.round_rect(pt_rect(x + 1.0, y + 1.0, w - 2.0, h - 2.0), (corner_pt - 1.0) * fp::SCALE, bg);
            } else {
                draw_raised_rect(c, x, y, w, h, corner_pt, bg, edge, 2.5);
            }

            if val != EMPTY && val != BLACK {
                let s = val.to_string();
                fonts.label_mid(
                    c,
                    cell_digit_style,
                    &s,
                    x,
                    x + w,
                    y + (h - 26.0) / 2.0,
                    digit_ink,
                );
            }
        }
    }
}

fn draw_ready(c: &mut Canvas, fonts: &Typography, state: &GameState, held: Option<Hit>, p: &Palette) {
    draw_page(c, p);
    draw_name(c, fonts, "Sumdoku", TITLE_TOP, p);
    draw_round_btn(c, fonts, BTN_LEFT_PT, "theme", held == Some(Hit::ThemeToggle), p);
    draw_round_btn(c, fonts, BTN_RIGHT_PT, "help", held == Some(Hit::Help), p);

    draw_hero_mark(c, fonts, 180.0, 224.0, p);

    let title = format!("#{}", state.number);
    draw_figure(c, fonts, &title, 342.0, p);
    st::words_centred(c, fonts, &state.human_date, 180.0, 432.0, p.soft);

    let streak = state.streak();
    if streak > 0 {
        let label = if streak == 1 {
            "Streak: 1 day".to_string()
        } else {
            format!("Streak: {streak} days")
        };
        let pill_w = fonts.width(st::text_style(), &label) + 32.0;
        let pill_x = (360.0 - pill_w) / 2.0;
        draw_raised_rect(c, pill_x, 472.0, pill_w, 34.0, 17.0, p.surface, p.cell_edge, 2.0);
        st::words_centred(c, fonts, &label, 180.0, 479.0, p.ink);
    }

    let cta_label = if state.started { "Continue" } else { "Start" };
    draw_cta(c, fonts, CTA_X, CTA_Y, CTA_W, CTA_H, cta_label, true, held == Some(Hit::StartOrResume), p);

    let hint = if state.started {
        "Paused. The clock has stopped."
    } else {
        "The clock only runs while you play."
    };
    st::words_centred(c, fonts, hint, 180.0, CTA_Y + CTA_H + 18.0, p.faint);
    st::words_centred(c, fonts, "somdoku.nl  ·  mattix.io", 180.0, 730.0, p.faint);
    draw_home_bar(c, p);
}

fn draw_play(c: &mut Canvas, fonts: &Typography, state: &GameState, held: Option<Hit>, p: &Palette) {
    draw_page(c, p);
    let heading = format!("Sumdoku #{}", state.number);
    draw_name(c, fonts, &fonts.fit(fp::t().title, &heading, 210.0), TITLE_TOP, p);
    draw_round_btn(c, fonts, BTN_LEFT_PT, "pause", held == Some(Hit::Pause), p);
    draw_round_btn(c, fonts, BTN_RIGHT_PT, "help", held == Some(Hit::Help), p);

    draw_board(c, fonts, state, true, BOARD_TOP, p);

    // Status note below the board
    let open = state.open_count();
    let note = if state.selected.is_none() && open == CELLS {
        "Tap a cell, or hold it.".to_string()
    } else if open == 1 {
        "1 cell still empty.".to_string()
    } else if open > 0 {
        format!("{open} cells still empty.")
    } else {
        "All filled in, but it isn't right yet.".to_string()
    };
    st::words_centred(c, fonts, &note, 180.0, 482.0, p.soft);

    // Keypad: digits 1..4
    let current = state.selected.map(|i| state.cells[i]);
    let digit_style = style_sized(22.0, 26.0, 500);
    for d in 1..=K {
        let (x, y, w, h) = digit_key_pt(d);
        let active = current == Some(d);
        let is_held = held == Some(Hit::Digit(d));
        if p.somdoku {
            let shift = if is_held { 2.0 } else { 0.0 };
            let lip = if is_held { 1.0 } else { 3.0 };
            if active {
                c.round_rect(pt_rect(x - 1.5, y - 1.5, w + 3.0, h + 3.0), (st::KEY_RADIUS + 1.5) * fp::SCALE, p.sel_ring);
                c.round_rect(pt_rect(x + 1.5, y + 1.5, w - 3.0, h - 3.0), (st::KEY_RADIUS - 1.5) * fp::SCALE, p.digit_bg);
            } else {
                draw_raised_rect(c, x, y + shift, w, h, st::KEY_RADIUS, p.digit_bg, p.digit_edge, lip);
            }
            fonts.label_mid(c, digit_style, &d.to_string(), x, x + w, y + shift + (h - 26.0) / 2.0, p.digit_ink);
        } else {
            let fill = if active {
                if is_held { p.primary_pressed } else { p.primary_bg }
            } else if is_held {
                p.surface_pressed
            } else {
                p.surface
            };
            let ink = if active { p.primary_ink } else { p.ink };
            c.round_rect(pt_rect(x, y, w, h), st::KEY_RADIUS * fp::SCALE, fill);
            fonts.label_mid(c, digit_style, &d.to_string(), x, x + w, y + (h - 26.0) / 2.0, ink);
        }
    }

    // Tool row: Black and Clear
    let (bx, by, bw, bh) = tool_key_pt(0);
    let black_active = current == Some(BLACK);
    let black_held = held == Some(Hit::Black);
    let label_style = Style { size: 15.0, line: 20.0, weight: if p.somdoku { 500 } else { 400 }, ..st::text_style() };
    if p.somdoku {
        let shift = if black_held { 2.0 } else { 0.0 };
        let lip = if black_held { 1.0 } else { 3.0 };
        if black_active {
            c.round_rect(pt_rect(bx - 1.5, by - 1.5, bw + 3.0, bh + 3.0), (st::KEY_RADIUS + 1.5) * fp::SCALE, p.sel_ring);
            c.round_rect(pt_rect(bx + 1.5, by + 1.5, bw - 3.0, bh - 3.0), (st::KEY_RADIUS - 1.5) * fp::SCALE, p.black_bg);
        } else {
            draw_raised_rect(c, bx, by + shift, bw, bh, st::KEY_RADIUS, p.black_rim.unwrap_or(p.line), Some(0xFF00_0000), lip);
            c.round_rect(pt_rect(bx + 1.5, by + shift + 1.5, bw - 3.0, bh - 3.0), (st::KEY_RADIUS - 1.5) * fp::SCALE, p.black_bg);
        }
        fonts.label_mid(c, label_style, "Black", bx, bx + bw, by + shift + (bh - 20.0) / 2.0, p.ink);
    } else {
        let (fill, ink) = if black_active {
            (if black_held { p.primary_pressed } else { p.primary_bg }, p.primary_ink)
        } else {
            (if black_held { p.surface_pressed } else { p.surface }, p.ink)
        };
        c.round_rect(pt_rect(bx, by, bw, bh), st::KEY_RADIUS * fp::SCALE, fill);
        let tw = fonts.width(label_style, "Black");
        let left = (bx + (bw - tw - 24.0) / 2.0).round();
        c.round_rect(pt_rect(left, by + (bh - 14.0) / 2.0, 14.0, 14.0), 3.0 * fp::SCALE, ink);
        fonts.label(c, label_style, "Black", left + 24.0, by + (bh - 20.0) / 2.0, ink);
    }

    let (cx, cy, cw, ch) = tool_key_pt(1);
    let clear_held = held == Some(Hit::Clear);
    if p.somdoku {
        // Outlined clear key matching style.css (.key.erase)
        let bg = if clear_held { p.surface } else { p.bg };
        c.round_rect(pt_rect(cx, cy, cw, ch), st::KEY_RADIUS * fp::SCALE, p.line);
        c.round_rect(pt_rect(cx + 2.0, cy + 2.0, cw - 4.0, ch - 4.0), (st::KEY_RADIUS - 2.0) * fp::SCALE, bg);
        let tw = fonts.width(label_style, "Clear");
        let left = (cx + (cw - tw - 22.0) / 2.0).round();
        let s = fp::SCALE;
        let lw = 1.8 * s;
        let my = cy + (ch - 12.0) / 2.0;
        c.line(left * s, my * s, (left + 10.0) * s, (my + 10.0) * s, lw, p.soft);
        c.line((left + 10.0) * s, my * s, left * s, (my + 10.0) * s, lw, p.soft);
        fonts.label(c, label_style, "Clear", left + 20.0, cy + (ch - 20.0) / 2.0, p.soft);
    } else {
        let fill = if clear_held { p.surface_pressed } else { p.surface };
        c.round_rect(pt_rect(cx, cy, cw, ch), st::KEY_RADIUS * fp::SCALE, fill);
        let tw = fonts.width(label_style, "Clear");
        let left = (cx + (cw - tw - 24.0) / 2.0).round();
        let s = fp::SCALE;
        let lw = 1.8 * s;
        let my = cy + (ch - 10.0) / 2.0;
        c.line(left * s, my * s, (left + 10.0) * s, (my + 10.0) * s, lw, p.ink);
        c.line((left + 10.0) * s, my * s, left * s, (my + 10.0) * s, lw, p.ink);
        fonts.label(c, label_style, "Clear", left + 22.0, cy + (ch - 20.0) / 2.0, p.ink);
    }

    draw_home_bar(c, p);
}

fn draw_done(c: &mut Canvas, fonts: &Typography, state: &GameState, held: Option<Hit>, p: &Palette) {
    draw_page(c, p);
    let heading = format!("Sumdoku #{}", state.number);

    if state.viewing_board {
        draw_name(c, fonts, &fonts.fit(fp::t().title, &heading, 210.0), TITLE_TOP, p);
        draw_round_btn(c, fonts, BTN_LEFT_PT, "chevron-left", held == Some(Hit::ToggleBoard), p);
        draw_round_btn(c, fonts, BTN_RIGHT_PT, "theme", held == Some(Hit::ThemeToggle), p);
        draw_board(c, fonts, state, false, SOLVED_BOARD_TOP, p);
        let solved_line = format!("Solved in {}", format_clock(state.active_ms));
        st::words_centred(c, fonts, &solved_line, 180.0, SOLVED_BOARD_TOP + 306.0, p.soft);
        draw_cta(c, fonts, CTA_X, 640.0, CTA_W, CTA_H, "Back to result", true, held == Some(Hit::ToggleBoard), p);
        draw_home_bar(c, p);
        return;
    }

    draw_name(c, fonts, &fonts.fit(fp::t().title, &heading, 210.0), TITLE_TOP, p);
    draw_round_btn(c, fonts, BTN_LEFT_PT, "theme", held == Some(Hit::ThemeToggle), p);
    draw_round_btn(c, fonts, BTN_RIGHT_PT, "help", held == Some(Hit::Help), p);

    st::words_centred(c, fonts, "Solved in", 180.0, 126.0, p.soft);
    draw_figure(c, fonts, &format_clock(state.active_ms), 148.0, p);

    // 5×5 timeline card
    let card_x = 44.0;
    let card_y = 250.0;
    let card_w = 272.0;
    let card_h = 266.0;
    draw_raised_rect(c, card_x, card_y, card_w, card_h, st::ROW_RADIUS, p.surface, p.cell_edge, 3.0);

    let marks = state.trail.marks();
    let first_go = marks.iter().filter(|&&g| g).count();
    let changed_later = marks.len().saturating_sub(first_go);

    let sq = 32.0;
    let gap = 6.0;
    let grid_w = N as f32 * sq + (N - 1) as f32 * gap;
    let gx0 = 180.0 - grid_w / 2.0;
    let gy0 = card_y + 24.0;
    for (idx, &is_first) in marks.iter().take(CELLS).enumerate() {
        let r = idx / N;
        let col = idx % N;
        let sx = gx0 + col as f32 * (sq + gap);
        let sy = gy0 + r as f32 * (sq + gap);
        let color = if is_first { p.timeline_first } else { p.timeline_later };
        c.round_rect(pt_rect(sx, sy, sq, sq), 7.0 * fp::SCALE, color);
    }

    // Legend inside the card
    let legend = format!("{first_go} in one go  ·  {changed_later} changed later");
    st::words_centred(c, fonts, &legend, 180.0, card_y + card_h - 38.0, p.soft);

    let streak = state.streak();
    let streak_text = if streak == 1 {
        "Streak: 1 day".to_string()
    } else {
        format!("Streak: {streak} days")
    };
    st::words_centred(c, fonts, &streak_text, 180.0, 540.0, p.ink);
    st::words_centred(c, fonts, "There's a new one tomorrow.", 180.0, 566.0, p.faint);

    draw_cta(c, fonts, CTA_X, 616.0, CTA_W, CTA_H, "View solved board", false, held == Some(Hit::ToggleBoard), p);
    st::words_centred(c, fonts, "somdoku.nl  ·  mattix.io", 180.0, 704.0, p.faint);
    draw_home_bar(c, p);
}

fn draw_rules(c: &mut Canvas, fonts: &Typography, held: Option<Hit>, p: &Palette) {
    draw_page(c, p);
    draw_name(c, fonts, "How it works", TITLE_TOP, p);
    draw_round_btn(c, fonts, BTN_LEFT_PT, "chevron-left", held == Some(Hit::Back), p);
    draw_round_btn(c, fonts, BTN_RIGHT_PT, "theme", held == Some(Hit::ThemeToggle), p);

    let body = st::text_style();
    let mut y = 116.0;
    let card_w = 360.0 - 2.0 * st::EDGE;

    // Rule 1
    st::tile(c, st::EDGE, y, card_w, 72.0, p.surface);
    fonts.label(c, body, "1. Every row and column holds", 32.0, y + 16.0, p.ink);
    fonts.label(c, body, "each digit from 1 to 4 once.", 32.0, y + 36.0, p.ink);
    y += 80.0;

    // Rule 2
    st::tile(c, st::EDGE, y, card_w, 72.0, p.surface);
    fonts.label(c, body, "2. Every row and column has", 32.0, y + 16.0, p.ink);
    fonts.label(c, body, "exactly one black cell.", 32.0, y + 36.0, p.ink);
    y += 80.0;

    // Rule 3
    st::tile(c, st::EDGE, y, card_w, 92.0, p.surface);
    fonts.label(c, body, "3. Numbers along the edge are", 32.0, y + 16.0, p.ink);
    fonts.label(c, body, "the sums of the groups of digits", 32.0, y + 36.0, p.ink);
    fonts.label(c, body, "between black cells, in order.", 32.0, y + 56.0, p.ink);
    y += 102.0;

    // Visual example: [4 6]  [4] [■] [1] [2] [3]
    st::tile(c, st::EDGE, y, card_w, 118.0, p.surface);
    c.round_rect(pt_rect(st::EDGE + 12.0, y + 12.0, card_w - 24.0, 58.0), 14.0 * fp::SCALE, p.bg);
    let clue_style = style_sized(14.0, 18.0, 500);
    let tile_digit = style_sized(18.0, 22.0, 500);
    fonts.label(c, clue_style, "4   6", 34.0, y + 32.0, p.ink);

    let ex_vals: [u8; 5] = [4, 0, 1, 2, 3];
    let ex_x0 = 96.0;
    let ex_y = y + 20.0;
    let ex_s = 42.0;
    let ex_g = 5.0;
    for (j, &v) in ex_vals.iter().enumerate() {
        let tx = ex_x0 + j as f32 * (ex_s + ex_g);
        if v == 0 {
            if let Some(rim) = p.black_rim {
                draw_raised_rect(c, tx, ex_y, ex_s, ex_s, 9.0, rim, Some(0xFF00_0000), 2.0);
                c.round_rect(pt_rect(tx + 1.0, ex_y + 1.0, ex_s - 2.0, ex_s - 2.0), 8.0 * fp::SCALE, p.black_bg);
            } else {
                c.round_rect(pt_rect(tx, ex_y, ex_s, ex_s), 9.0 * fp::SCALE, p.black_bg);
            }
        } else {
            let (bg, edge, ink) = if p.somdoku {
                let (c_bg, c_e, c_ink) = somdoku_digit_colors(v);
                (c_bg, Some(c_e), c_ink)
            } else {
                (p.digit_bg, None, p.digit_ink)
            };
            draw_raised_rect(c, tx, ex_y, ex_s, ex_s, 9.0, bg, edge, 2.0);
            fonts.label_mid(
                c,
                tile_digit,
                &v.to_string(),
                tx,
                tx + ex_s,
                ex_y + (ex_s - 22.0) / 2.0,
                ink,
            );
        }
    }
    st::words_centred(c, fonts, "4 stands alone, and 1 + 2 + 3 = 6.", 180.0, y + 82.0, p.soft);
    y += 126.0;

    // Score note
    st::tile(c, st::EDGE, y, card_w, 74.0, p.surface);
    fp::icon(c, "timer", 30.0, y + 27.0, 20.0, p.ink);
    fonts.label(c, body, "Your score is your time. The clock", 62.0, y + 17.0, p.ink);
    fonts.label(c, body, "stops when you pause or leave.", 62.0, y + 37.0, p.ink);

    draw_cta(c, fonts, CTA_X, 650.0, CTA_W, CTA_H, "Got it", true, held == Some(Hit::Back), p);
    st::words_centred(c, fonts, "somdoku.nl  ·  mattix.io", 180.0, 730.0, p.faint);
    draw_home_bar(c, p);
}

fn draw_picker(c: &mut Canvas, fonts: &Typography, state: &GameState, picker: &PickerState, p: &Palette) {
    let (x, y, w, h) = (picker.left, picker.top, PICKER_W_PT, PICKER_H_PT);
    let r_outer = 16.0;
    // Subtle drop shadow + 1 pt border + surface container
    c.round_rect(
        pt_rect(x, y + 4.0, w, h),
        r_outer * fp::SCALE,
        if p.somdoku { 0xFF0A_0717 } else { mix(p.bg, p.ink, 0.14) },
    );
    c.round_rect(pt_rect(x - 1.0, y - 1.0, w + 2.0, h + 2.0), (r_outer + 1.0) * fp::SCALE, p.line);
    c.round_rect(pt_rect(x, y, w, h), r_outer * fp::SCALE, p.surface);

    let current = state.cells[picker.cell];
    let digit_style = style_sized(19.0, 23.0, 500);
    let r_item = 12.0;

    for (j, &val) in PICKER_VALUES.iter().enumerate() {
        let hot = picker.lit == Some(j);
        let on = val != EMPTY && current == val;
        let ix = x + PICKER_PAD_PT + j as f32 * (PICKER_ITEM_PT + PICKER_GAP_PT);
        let iy = y + PICKER_PAD_PT - if hot { 4.0 } else { 0.0 };
        let s = PICKER_ITEM_PT;

        let (bg, edge, ink) = if hot {
            (p.primary_bg, p.primary_edge, p.primary_ink)
        } else if val == BLACK {
            (p.black_bg, if p.somdoku { Some(0xFF00_0000) } else { None }, p.ink)
        } else if val == EMPTY {
            (
                if p.somdoku { p.cell } else { p.bg },
                p.cell_edge,
                if p.somdoku { p.soft } else { p.ink },
            )
        } else {
            (
                if p.somdoku { p.digit_bg } else { p.bg },
                p.digit_edge,
                p.digit_ink,
            )
        };

        if on && !hot {
            c.round_rect(
                pt_rect(ix - 1.5, iy - 1.5, s + 3.0, s + 3.0),
                (r_item + 1.5) * fp::SCALE,
                p.sel_ring,
            );
            c.round_rect(
                pt_rect(ix + 1.5, iy + 1.5, s - 3.0, s - 3.0),
                (r_item - 1.5) * fp::SCALE,
                bg,
            );
        } else if val == BLACK && !hot && p.black_rim.is_some() {
            draw_raised_rect(c, ix, iy, s, s, r_item, p.black_rim.unwrap(), edge, 2.0);
            c.round_rect(
                pt_rect(ix + 1.0, iy + 1.0, s - 2.0, s - 2.0),
                (r_item - 1.0) * fp::SCALE,
                bg,
            );
        } else {
            draw_raised_rect(c, ix, iy, s, s, r_item, bg, edge, 2.0);
        }

        if val == BLACK {
            // Small centered dark/contrasting square mark when hot or in Studio
            if hot || !p.somdoku {
                let sw = 16.0;
                let sw_color = if hot { ink } else { p.bg };
                c.round_rect(
                    pt_rect(ix + (s - sw) / 2.0, iy + (s - sw) / 2.0, sw, sw),
                    4.0 * fp::SCALE,
                    sw_color,
                );
            }
        } else if val == EMPTY {
            let sc = fp::SCALE;
            let lw = 2.0 * sc;
            let half = 6.0;
            let cx = ix + s / 2.0;
            let cy = iy + s / 2.0;
            c.line((cx - half) * sc, (cy - half) * sc, (cx + half) * sc, (cy + half) * sc, lw, ink);
            c.line((cx + half) * sc, (cy - half) * sc, (cx - half) * sc, (cy + half) * sc, lw, ink);
        } else {
            fonts.label_mid(c, digit_style, &val.to_string(), ix, ix + s, iy + (s - 23.0) / 2.0, ink);
        }
    }
}

fn draw(
    c: &mut Canvas,
    fonts: &Typography,
    state: &GameState,
    held: Option<Hit>,
    picker: Option<&PickerState>,
) {
    let p = state.theme.palette();
    match state.view {
        View::Ready => draw_ready(c, fonts, state, held, &p),
        View::Play => {
            draw_play(c, fonts, state, held, &p);
            if let Some(pk) = picker {
                draw_picker(c, fonts, state, pk, &p);
            }
        }
        View::Done => draw_done(c, fonts, state, held, &p),
        View::Rules => draw_rules(c, fonts, held, &p),
    }
}

/// Custom 16×16 dot-matrix Home icon: symmetric 2×2 Sumdoku grid
/// (two hollow tiles + two solid black tiles) so VioletOS's radial `own_frame`
/// animation blooms symmetrically and stays legible at every frame and at 9×9.
const ICON_ROWS: [&str; 16] = [
    "................",
    "..####....####..",
    ".#....#..######.",
    ".#....#..######.",
    ".#....#..######.",
    ".#....#..######.",
    "..####....####..",
    "................",
    "................",
    "..####....####..",
    ".######..#....#.",
    ".######..#....#.",
    ".######..#....#.",
    ".######..#....#.",
    "..####....####..",
    "................",
];

fn sumdoku_icon() -> [u16; 16] {
    let mut rows = [0u16; 16];
    for (y, line) in ICON_ROWS.iter().enumerate() {
        let mut mask = 0u16;
        for (x, ch) in line.bytes().enumerate() {
            if ch == b'#' {
                mask |= 1 << x;
            }
        }
        rows[y] = mask;
    }
    rows
}

fn register_app_icon() {
    let id = GameState::app_id();
    let icon = sumdoku_icon();
    if fp::look().own_icon(&id) != Some(&icon) {
        let ok = fp::look::set_own_icon(&id, Some(icon));
        println!("sumdoku: set_own_icon({id}) -> {ok}");
    }
}

// ----------------------------------------------------------------- Main loop

fn main() {
    let mut screen = Screen::open().expect("no screen");
    let events = violet::events().expect("no events");
    let fonts = Typography::load();
    register_app_icon();
    let mut c = screen.canvas();
    let mut state = GameState::load();
    let mut held: Option<Hit> = None;
    let mut pending_hold: Option<PendingHold> = None;
    let mut picker: Option<PickerState> = None;

    println!(
        "sumdoku: day={} #{} level={} started={} finished={}",
        state.day,
        state.number,
        level_of(&state.day),
        state.started,
        state.finished
    );

    draw(&mut c, &fonts, &state, held, picker.as_ref());
    screen.show_all(&c);

    loop {
        let hold_due = pending_hold.map(|h| {
            let elapsed = h.since.elapsed();
            Duration::from_millis(HOLD_MS).saturating_sub(elapsed)
        });
        let base_timeout = if state.is_live() {
            Duration::from_millis(500)
        } else {
            Duration::from_secs(3600)
        };
        let timeout = hold_due.map_or(base_timeout, |d| d.min(base_timeout));

        match events.recv_timeout(timeout) {
            Ok(e) if e.focus_gained() => {
                fp::refresh();
                held = None;
                pending_hold = None;
                picker = None;
                draw(&mut c, &fonts, &state, held, picker.as_ref());
                screen.show_all(&c);
            }
            Ok(e) if e.kind == LIFECYCLE && e.value == FOCUS_LOST => {
                held = None;
                pending_hold = None;
                picker = None;
                if state.is_live() {
                    state.pause();
                } else {
                    state.last_tick = None;
                }
            }
            Ok(e) if e.kind == TOUCH_DOWN => {
                pending_hold = None;
                picker = None;
                held = hit_test(&state, e.x, e.y);
                if let Some(Hit::Cell(idx)) = held {
                    if state.is_live() {
                        pending_hold = Some(PendingHold {
                            cell: idx,
                            x_px: e.x,
                            y_px: e.y,
                            since: Instant::now(),
                        });
                    }
                }
                if held.is_some() {
                    draw(&mut c, &fonts, &state, held, picker.as_ref());
                    screen.show_all(&c);
                }
            }
            Ok(e) if e.kind == TOUCH_MOVE => {
                if let Some(h) = pending_hold {
                    let dx = (e.x - h.x_px) as f32 / fp::SCALE;
                    let dy = (e.y - h.y_px) as f32 / fp::SCALE;
                    if dx.hypot(dy) > 10.0 {
                        pending_hold = None;
                    }
                }
                if let Some(mut pk) = picker {
                    let x_pt = e.x as f32 / fp::SCALE;
                    let y_pt = e.y as f32 / fp::SCALE;
                    if !pk.in_zone(x_pt, y_pt) {
                        picker = None;
                        draw(&mut c, &fonts, &state, held, picker.as_ref());
                        screen.show_all(&c);
                    } else {
                        let next_lit = pk.option_at(x_pt, y_pt);
                        if next_lit != pk.lit {
                            pk.lit = next_lit;
                            if next_lit.is_some() {
                                haptic("tick");
                            }
                            picker = Some(pk);
                            draw(&mut c, &fonts, &state, held, picker.as_ref());
                            screen.show_all(&c);
                        }
                    }
                }
            }
            Ok(e) if e.kind == TOUCH_UP => {
                pending_hold = None;
                if let Some(pk) = picker.take() {
                    held = None;
                    let x_pt = e.x as f32 / fp::SCALE;
                    let y_pt = e.y as f32 / fp::SCALE;
                    if let Some(j) = pk.option_at(x_pt, y_pt) {
                        let val = PICKER_VALUES[j];
                        if state.cells[pk.cell] != val {
                            state.selected = Some(pk.cell);
                            state.put(val);
                        }
                    }
                    draw(&mut c, &fonts, &state, held, picker.as_ref());
                    screen.show_all(&c);
                    continue;
                }
                let target = hit_test(&state, e.x, e.y);
                let action = if target == held { held } else { None };
                held = None;
                if let Some(act) = action {
                    match act {
                        Hit::StartOrResume => {
                            haptic("press");
                            state.start();
                        }
                        Hit::Pause => {
                            haptic("tick");
                            state.pause();
                        }
                        Hit::Help => {
                            haptic("tick");
                            state.tick();
                            state.last_tick = None;
                            state.rules_return = state.view;
                            state.view = View::Rules;
                        }
                        Hit::Back => {
                            haptic("tick");
                            state.view = state.rules_return;
                            if state.is_live() {
                                state.last_tick = Some(Instant::now());
                            }
                        }
                        Hit::ThemeToggle => {
                            haptic("commit");
                            state.theme = state.theme.toggle();
                            state.save();
                        }
                        Hit::Cell(idx) => {
                            haptic("tick");
                            state.select(Some(idx));
                        }
                        Hit::Digit(d) => state.put(d),
                        Hit::Black => state.put(BLACK),
                        Hit::Clear => state.put(EMPTY),
                        Hit::ToggleBoard => {
                            haptic("tick");
                            state.viewing_board = !state.viewing_board;
                        }
                    }
                }
                draw(&mut c, &fonts, &state, held, picker.as_ref());
                screen.show_all(&c);
            }
            Ok(_) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                if let Some(h) = pending_hold {
                    if h.since.elapsed() >= Duration::from_millis(HOLD_MS) && state.is_live() {
                        pending_hold = None;
                        held = None;
                        if Some(h.cell) != state.just_filled {
                            state.just_filled = None;
                        }
                        state.selected = Some(h.cell);
                        picker = Some(PickerState::open_for(h.cell));
                        haptic("commit");
                        draw(&mut c, &fonts, &state, held, picker.as_ref());
                        screen.show_all(&c);
                        continue;
                    }
                }
                if state.is_live() {
                    state.tick();
                }
            }
            Err(_) => return,
        }
    }
}
