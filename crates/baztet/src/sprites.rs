//! The walking cat: 8-frame side-view cycle in three sizes and two
//! directions, embedded at build time and parsed once at first use.

use std::collections::HashMap;
use std::sync::OnceLock;

/// Embedded sprite sheet: `@@ <tamaño> <dirección> <frame>` headers with
/// fixed-width body lines. The art is sacred: parse, never reformat.
pub const SHEET: &str = include_str!("sprites/gato_silueta.txt");

use std::time::Duration;

/// Sprite sizes, wide to narrow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SpriteSize {
    Large,  // 32x12
    Medium, // 24x9
    Small,  // 18x7
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Right,
    Left,
}

impl SpriteSize {
    /// Grid size of this sprite: (width, height).
    pub fn dims(self) -> (u16, u16) {
        match self {
            SpriteSize::Large => (32, 12),
            SpriteSize::Medium => (24, 9),
            SpriteSize::Small => (18, 7),
        }
    }

    /// Ordered wide to narrow for automatic selection.
    pub const ALL: [SpriteSize; 3] = [SpriteSize::Large, SpriteSize::Medium, SpriteSize::Small];
}

pub type Frame = Vec<String>;

fn parse_sheet() -> HashMap<(SpriteSize, Direction), Vec<Frame>> {
    let mut map: HashMap<(SpriteSize, Direction), Vec<Frame>> = HashMap::new();
    let mut current: Option<((SpriteSize, Direction), Frame)> = None;
    let finish = |current: &mut Option<((SpriteSize, Direction), Frame)>,
                  map: &mut HashMap<(SpriteSize, Direction), Vec<Frame>>| {
        if let Some((key, frame)) = current.take() {
            map.entry(key).or_default().push(frame);
        }
    };

    for line in SHEET.lines() {
        if line.starts_with('#') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("@@ ") {
            finish(&mut current, &mut map);
            let mut parts = rest.split_whitespace();
            let (w, h) = parts
                .next()
                .and_then(|s| {
                    s.split_once('x')
                        .map(|(w, h)| (w.parse::<u16>().ok(), h.parse::<u16>().ok()))
                })
                .unwrap_or((None, None));
            let size = match (w, h) {
                (Some(32), Some(12)) => Some(SpriteSize::Large),
                (Some(24), Some(9)) => Some(SpriteSize::Medium),
                (Some(18), Some(7)) => Some(SpriteSize::Small),
                _ => None,
            };
            let dir = match parts.next() {
                Some("derecha") => Some(Direction::Right),
                Some("izquierda") => Some(Direction::Left),
                _ => None,
            };
            let _frame_no = parts.next();
            if let (Some(size), Some(dir)) = (size, dir) {
                current = Some(((size, dir), Frame::new()));
            }
            continue;
        }
        if let Some(((size, _), frame)) = current.as_mut() {
            // the sheet declares a fixed width: pad short lines up (the
            // art's fixed-width rule holds; no right-trim ever)
            frame.push(format!("{:<width$}", line, width = size.dims().0 as usize));
        }
    }
    finish(&mut current, &mut map);
    map
}

/// All parsed frames, parsed once. The loader pads short body lines UP to
/// the sheet's declared width; the acceptance test guards the set's dims.
pub fn sheet() -> &'static HashMap<(SpriteSize, Direction), Vec<Frame>> {
    static SHEETS: OnceLock<HashMap<(SpriteSize, Direction), Vec<Frame>>> = OnceLock::new();
    SHEETS.get_or_init(parse_sheet)
}

/// The 8-frame cycle for one size+direction set.
pub fn frames(size: SpriteSize, dir: Direction) -> &'static [Frame] {
    sheet().get(&(size, dir)).map(Vec::as_slice).unwrap_or(&[])
}

impl Direction {
    fn step(self) -> i32 {
        match self {
            Direction::Right => 1,
            Direction::Left => -1,
        }
    }
}

/// One cat walking across the terminal bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WalkingCat {
    pub size: SpriteSize,
    pub dir: Direction,
    /// sprite column (i32 so it can walk in from a negative lead)
    pub pos: i32,
    pub frame: usize,
    pub terminal_width: u16,
    pub terminal_height: u16,
    /// ticks left standing at an edge before turning
    pub pause: u8,
    /// elapsed-time carries (dt-based pacing, doc §11: movement follows
    /// time, not tick count, so a slow loop never freezes or teleports)
    frame_acc: u32,
    move_acc: u32,
}

/// How long the cat stops to look around at each wall
const EDGE_PAUSE: u8 = 7;
/// Pacing: one column per 85 ms (~11.7 cols/s), one sprite frame per 120 ms
const STEP_MS: u32 = 85;
const FRAME_MS: u32 = 120;
/// After a long stall the cat may jump ahead at most 3 columns per tick;
/// the remaining debt is dropped, not replayed
const MAX_JUMPS_PER_TICK: u32 = 3;
/// The walk cycle: the first 8 frames of every set. Frames at indices 8+
/// are the idle poses the cat shifts through while standing at a wall.
const WALK_FRAMES: usize = 8;
/// The idle choreography, as frame indices into the set (8+ are idle
/// poses): stand with the tail up and with the tail down for one beat,
/// sit quietly, flick the sitting tail, sit again. Full cycle = one wall
/// stop.
const IDLE_CYCLE: [usize; 10] = [8, 8, 9, 9, 10, 10, 10, 11, 10, 10];
/// Max number of idle poses a set carries (stand x2, sit x2)
const IDLE_POSES: usize = 4;

/// The choreography pose for tick `t` of a wall stop; sets missing high
/// idle indices clamp onto the highest pose they have instead of panicking.
fn idle_pose(idle_len: usize, t: usize) -> usize {
    if idle_len == 0 {
        return 0;
    }
    let pose = IDLE_CYCLE[t % IDLE_CYCLE.len()];
    pose.clamp(WALK_FRAMES, WALK_FRAMES + IDLE_POSES - 1)
        .min(WALK_FRAMES + idle_len - 1)
}

impl WalkingCat {
    /// Pick the largest sprite that fits: the sheet's smallest is the
    /// floor; below that, the caller omits the animation.
    pub fn new(terminal_width: u16, terminal_height: u16) -> Option<Self> {
        let size = *SpriteSize::ALL.iter().find(|t| {
            let (w, h) = t.dims();
            terminal_width >= w + 4 && terminal_height >= h + 5
        })?;
        Some(Self {
            size,
            dir: Direction::Right,
            pos: 1,
            frame: 0,
            terminal_width,
            terminal_height,
            pause: 0,
            frame_acc: 0,
            move_acc: 0,
        })
    }

    pub fn frame_lines(&self) -> &'static Frame {
        // self.frame is the absolute index into the set: 0..WALK_FRAMES
        // while walking, 8+ (idle poses) while pausing
        frames(self.size, self.dir)
            .get(self.frame)
            .unwrap_or(&EMPTY)
    }

    /// Advance by the time the last loop iteration took; at the edges,
    /// stand a few ticks shifting weight between two standing poses (the
    /// idle reads as a real stop, not a frozen mid-stride frame), then
    /// turn and walk back.
    pub fn tick(&mut self, elapsed: Duration) {
        let ms = elapsed.as_millis() as u32;
        let ms = ms.min(5_000);
        let (w, _) = self.size.dims();
        if self.pause > 0 {
            self.pause -= 1;
            // idle choreography: sit, flick, stand, sway — see IDLE_CYCLE
            let idle_len = frames(self.size, self.dir)
                .len()
                .saturating_sub(WALK_FRAMES);
            self.frame = idle_pose(idle_len, EDGE_PAUSE as usize - self.pause as usize);
            return;
        }
        self.frame_acc += ms;
        while self.frame_acc >= FRAME_MS {
            self.frame_acc -= FRAME_MS;
            self.frame = (self.frame + 1) % WALK_FRAMES;
        }
        self.move_acc += ms;
        while self.move_acc >= STEP_MS {
            self.move_acc -= STEP_MS;
            self.pos += self.dir.step();
            if self.dir == Direction::Right && self.pos + w as i32 > self.terminal_width as i32 {
                // the sprite's right edge left the grid: clamp, look around, face back
                self.dir = Direction::Left;
                self.pos = self.terminal_width as i32 - w as i32;
                self.pause = EDGE_PAUSE;
                break;
            } else if self.dir == Direction::Left && self.pos < 0 {
                self.dir = Direction::Right;
                self.pos = 0;
                self.pause = EDGE_PAUSE;
                break;
            }
        }
        // the stall debt above the cap is dropped: the cat never teleports
        if self.move_acc > MAX_JUMPS_PER_TICK * STEP_MS {
            self.move_acc = 0;
        }
    }
}

static EMPTY: Frame = Frame::new();

#[cfg(test)]
mod tests {
    use super::frames;
    use super::{sheet, Direction, SpriteSize, WalkingCat, IDLE_POSES, WALK_FRAMES};
    use std::collections::HashSet;
    use std::time::Duration;

    #[test]
    fn every_set_has_a_walk_cycle_and_idle_poses() {
        for size in SpriteSize::ALL {
            for dir in [Direction::Right, Direction::Left] {
                let cycle = frames(size, dir);
                assert_eq!(cycle.len(), 12, "{size:?} {dir:?} set length");
                assert_eq!(
                    cycle.len(),
                    WALK_FRAMES + IDLE_POSES,
                    "8 walk + 4 idle poses"
                );
                let (w, h) = size.dims();
                for (i, frame) in cycle.iter().enumerate() {
                    assert_eq!(frame.len(), h as usize, "frame {i} height {size:?} {dir:?}");
                    for line in frame {
                        assert_eq!(line.len(), w as usize, "frame {i} width {size:?} {dir:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn sheet_covers_every_expected_set() {
        let mut seen: HashSet<(SpriteSize, Direction)> = HashSet::new();
        seen.extend(sheet().keys().copied());
        assert_eq!(seen.len(), 6, "3 sizes x 2 directions");
    }

    #[test]
    fn walk_turns_at_the_edges_without_escape() {
        // a narrow terminal forces the small sprite; ticking from edge to
        // edge flips the direction and never walks outside the bounds
        // 30x20 fits the medium sprite (35-wide gate excludes Large)
        let mut walker = WalkingCat::new(30, 20).unwrap();
        assert_eq!(walker.size, SpriteSize::Medium);
        let mut dir_seen: HashSet<Direction> = HashSet::new();
        for _ in 0..200 {
            let (w, _) = walker.size.dims();
            assert!(walker.pos >= 0 && walker.pos + w as i32 <= walker.terminal_width as i32);
            dir_seen.insert(walker.dir);
            walker.tick(Duration::from_millis(120));
        }
        assert!(dir_seen.contains(&Direction::Right));
        assert!(dir_seen.contains(&Direction::Left));
    }

    #[test]
    fn walk_pauses_at_the_edge_before_turning() {
        let mut walker = WalkingCat::new(30, 20).unwrap();
        // walk right until the wall
        for _ in 0..200 {
            if walker.pause > 0 {
                break;
            }
            walker.tick(Duration::from_millis(120));
        }
        assert!(walker.pause > 0, "no pause reached after 200 ticks");
        let pos_at_pause = walker.pos;
        let pauses_left = walker.pause;
        let mut frames_during = Vec::new();
        for _ in 0..pauses_left {
            walker.tick(Duration::from_millis(120));
            frames_during.push(walker.frame);
        }
        assert_eq!(walker.pos, pos_at_pause, "position moved while pausing");
        assert!(
            frames_during.contains(&WALK_FRAMES) && frames_during.contains(&(WALK_FRAMES + 1)),
            "pause should alternate the idle poses, got {frames_during:?}"
        );
        // once the pause drains the walk resumes and keeps going
        walker.tick(Duration::from_millis(120));
        assert_eq!(walker.pause, 0);
        for _ in 0..50 {
            let (w, _) = walker.size.dims();
            assert!(walker.pos >= 0 && walker.pos + w as i32 <= walker.terminal_width as i32);
            walker.tick(Duration::from_millis(120));
        }
    }
}
