//! Watch Music's screens, built from the watch's own LVGL widgets in the stock look (the way ui-gallery does):
//! a dynamic start screen (Control media / Music / Podcasts / Custom), a stock focus list of the songs or shows (the fisheye, the crown, the round
//! scroll bar), and a media-control player: the cover's colours as a soft blurred background, the clock, the artist
//! and the song, prev / play / next, one smooth ring that touches the play button and shows how much of the song
//! is done, and a volume button (press it, then the crown changes the volume). Leaving a screen deletes its page
//! and everything on it. The stock widgets cannot draw pictures, so the cover is shown by its colours.

use crate::model::MODE_PLAYLIST;
use crate::model::*;
use crate::thumb::{self, Pic};
use cmf_wp2_app::lv::FOCUS_CARDS;
use cmf_wp2_app::lv::*;
use cmf_wp2_app::stock::{self, CIRCLE, GREY, LETTER_BG, ROW_PRESSED, ROW_W, SCREEN, WHITE};

/// The tabs' red, and the colour their icons are drawn in right now (white on red, red on the open tab's white).
const TAB_RED: i32 = 0x4142;
static mut INK: i32 = WHITE;
static mut NOTED: [(Obj, u8); 9] = [(ROOT, 0); 9];
static mut NOTED_N: usize = 0;
static mut NOTING: bool = false;
fn ink() -> i32 {
    unsafe { INK }
}
/// While a tab's icon is drawn, its pieces are remembered (`kind` 0 fill, 1 border, 2 arc) to be recoloured later.
fn note(o: Obj, kind: u8) {
    unsafe {
        if NOTING && NOTED_N < 9 {
            NOTED[NOTED_N] = (o, kind);
            NOTED_N += 1;
        }
    }
}
/// (disc, icon) colours of a tab.
fn tab_colours(open: bool) -> (i32, i32) {
    if open { (WHITE, TAB_RED) } else { (TAB_RED, WHITE) }
}
fn tint_tab(b: &mut Batch, flush: Flush, t: Obj, parts: &[(Obj, u8); 9], open: bool) -> Result<(), LvError> {
    let (bg, ink) = tab_colours(open);
    room(b, flush)?;
    b.style(t, Prop::BgColor, 0, bg)?;
    for &(o, kind) in parts.iter().filter(|p| p.0 != ROOT) {
        b.style(o, [Prop::BgColor, Prop::BorderColor, Prop::ArcColor][kind as usize], 0, ink)?;
    }
    Ok(())
}

/// Font slots besides the system font (slot 0).
pub const F24: u8 = 1;
pub const F18: u8 = 2;
// bytes one widget group can take: flush first when fewer are left
const GROUP: usize = 560;

/// Light grey of the artist on the player (readable on every tint).
const SOFT: i32 = 0xC618;

// player geometry, as offsets from the screen centre
/// The progress ring runs around the whole screen.
const RING: i32 = 452;
const RING_W: i32 = 9;
/// Degrees left open on each side of 12 o'clock for the loader's clock: its edge is 36 px from the middle, the
/// ring's centre line is 221 px out, so 13 degrees leaves the round end 9 px clear.
const RING_GAP: i32 = 13;
/// The play button fills the ring exactly, so the ring touches it.
const PLAY: i32 = 116;
const SIDE: i32 = 80;
/// The player's layout: the cover on top, the song under it, the controls lower, the speaker at the bottom.
const ART_PX: i32 = 112;
const ART_Y: i16 = 56;
const P_TITLE_Y: i16 = 182;
const P_ARTIST_Y: i16 = 221;
const P_CY: i16 = 83;
const P_VOL_Y: i16 = 177;
const SIDE_X: i16 = 124;

/// The volume button under the ring, and how long it stays lit after the last touch is decided in main.rs.
const VOL: i32 = 72;
const VOL_Y: i16 = 176;
/// On a page, volume and back share the lower control row symmetrically.
/// Red used only for the Back arrow in the music/podcast item list.
const BACK_RED: i32 = 0xF800;
/// The heart: saved (a warm red) and not saved (soft grey, like the secondary text).
const HEART_ON: i32 = 0xF9CB;
const HEART_OFF: i32 = SOFT;
/// The player's bottom row: volume on the left, the heart on the right (where page mode's back arrow was).
/// The song name sits where the clock was: the clock is gone so the name has room near the top.
/// The artist sits right under the song name: smaller (the small font), white.

/// The cover picture of the song the list has stopped on: THUMB_PX square (a 16:9 one is wider and lower), THUMB_X
/// from the left edge of its row; the song's two texts move aside for it.
const THUMB_PX: i32 = 88;
/// A 16:9 picture.
const WIDE_PX: i32 = 128;
const WIDE_PY: i32 = 72;
const THUMB_X: i16 = 35;
/// The gap between a picture and the row's texts.
const THUMB_GAP: i16 = 12;
/// The picture's rounded corners: their radius, and the width of the ring in the row's colour that hides what lies
/// outside it (it has to be more than 0.42 x the radius to reach the very corner).
const THUMB_R: i32 = 14;
const THUMB_RING: i32 = 7;
/// Only the rows this close to the centred one have their two texts: every object counts against the watch's limit,
/// and the squares of the cover picture need the room. (10 each way, so a fast scroll does not outrun them.)
const LABEL_REACH: usize = 10;
/// `Screen::thumb_slot` when no picture is on show
const NO_SLOT: u8 = 0xFF;

/// the glow's strongest channel, of 255 (not so bright that the white text suffers)
const GLOW_MAX: u32 = 235;
/// room for the player's background dots
const BLOBS: usize = 130;

/// Bars that make the play triangle.
pub const PLAY_BARS: usize = 32;


#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Wait,
    /// the dynamic category chooser: Music, Podcasts, Custom and active controls
    Home,
    Menu,
    Player,
    /// the play-next list, over the player
    Queue,
}

/// What the app reacts to on the current screen; unused handles are `ROOT` (never an event target).
#[derive(Clone, Copy)]
pub struct Screen {
    pub kind: Kind,
    pub page: Obj,
    pub rows: [Obj; MAX_TRACKS],
    /// For each visible menu row, the underlying track index (rows are rotated around the current focus).
    pub row_indices: [u8; MAX_TRACKS],
    pub row_count: u8,
    /// The pill colour each song row was last given, so a colour message restyles only the rows that changed.
    pub row_c1: [u16; MAX_TRACKS],
    /// The two texts of each song row, so the row the list stopped on can move them aside for its cover picture.
    pub row_title: [Obj; MAX_TRACKS],
    pub row_artist: [Obj; MAX_TRACKS],
    /// The cover picture on show (its box; `ROOT` = none) and the row slot it sits in.
    pub thumb: Obj,
    pub thumb_slot: u8,
    /// the image object of a real picture (`ROOT` for a block picture)
    pub thumb_image: Obj,
    /// The four arcs that round the picture's corners (valid while `thumb` is not `ROOT`).
    pub thumb_corners: [Obj; 4],
    /// The pulsing rounded square shown where the cover will appear while it loads (`ROOT` = none), and its row slot.
    pub pulse: Obj,
    pub pulse_slot: u8,
    /// the pulse's inner square (its brightness changes) and its four smooth corner covers
    pub pulse_inner: Obj,
    pub pulse_corners: [Obj; 4],
    /// The home row's selected watch mode: Music, Podcasts, External, or Custom.
    pub home_modes: [u8; 4],
    pub home_count: u8,
    /// Rotation used when this page was built; FOCUSED row indices map through this stable origin.
    pub list_anchor: usize,
    pub prev: Obj,
    pub play: Obj,
    pub next: Obj,
    pub pause_bars: [Obj; 2],
    pub play_bars: [Obj; PLAY_BARS],
    pub title: Obj,
    pub artist: Obj,
    pub clock: Obj,
    pub arc: Obj,
    /// Visible back target on page mode (unused in the regular app).
    pub back: Obj,
    pub blobs: [Obj; BLOBS],
    /// the smooth background picture (`ROOT` = the discs are used)
    pub tab_label: Obj,
    /// the soft light behind the cover picture on show (two layers)
    /// the pieces of each tab's icon, for recolouring when the open tab changes
    pub tab_parts: [[(Obj, u8); 9]; 5],
    /// repeat this song
    pub repeat: Obj,
    pub queue: Obj,
    /// the two extra buttons' shapes and which colour each takes: 0 fill, 1 border, 2 arc
    pub extra: [(Obj, u8); 17],
    /// the bottom play / pause button's two pictures and which state it shows
    pub media_pause: Obj,
    pub media_play: Obj,
    pub media_playing: bool,
    /// the prev / next / speaker shapes that take the accent colour, `true` = an arc
    pub icons: [(Obj, bool); 6],
    /// the volume button, its "Vol 65%" text (shown instead of the clock while it is on) and its sound wave
    pub vol: Obj,
    pub vol_label: Obj,
    pub wave: [Obj; 2],
    /// the heart button and its three shapes (two lobes and the point), and the double-tap halves
    pub heart: Obj,
    pub heart_parts: [Obj; 3],
    pub seek_left: Obj,
    pub seek_right: Obj,
    /// the cover's place (double tap = save), the cover on show, and the heart that flashes in the play button
    pub art_zone: Obj,
    /// the song list's first row: a tap plays a random song
    pub dice: Obj,
    /// the tab icons of the song list (a tap switches the list), and the mode each one opens
    pub tabs: [Obj; 5],
    pub tab_modes: [u8; 5],
    pub tab_count: u8,
    pub art_img: Obj,
    pub art_corners: [Obj; 4],
    /// the colour the cover's corners were last painted (the glow rises behind them, so they follow it)
    pub art_corner_col: i32,
    /// the card layers lighting up after a cover appeared: the step (0: not running) and the row
    pub flash: [Obj; 3],
}

const EMPTY: Screen = Screen {
    kind: Kind::Wait,
    page: ROOT,
    rows: [ROOT; MAX_TRACKS],
    row_indices: [0; MAX_TRACKS],
    row_count: 0,
    row_c1: [0; MAX_TRACKS],
    row_title: [ROOT; MAX_TRACKS],
    row_artist: [ROOT; MAX_TRACKS],
    thumb: ROOT,
    thumb_slot: NO_SLOT,
    thumb_image: ROOT,
    thumb_corners: [ROOT; 4],
    pulse: ROOT,
    pulse_slot: NO_SLOT,
    pulse_inner: ROOT,
    pulse_corners: [ROOT; 4],
    home_modes: [MODE_NONE; 4],
    home_count: 0,
    list_anchor: 0,
    prev: ROOT,
    play: ROOT,
    next: ROOT,
    pause_bars: [ROOT; 2],
    play_bars: [ROOT; PLAY_BARS],
    title: ROOT,
    artist: ROOT,
    clock: ROOT,
    arc: ROOT,
    back: ROOT,
    blobs: [ROOT; BLOBS],
    tab_label: ROOT,
    tab_parts: [[(ROOT, 0); 9]; 5],
    repeat: ROOT,
    queue: ROOT,
    extra: [(ROOT, 0); 17],
    media_pause: ROOT,
    media_play: ROOT,
    media_playing: false,
    icons: [(ROOT, false); 6],
    vol: ROOT,
    vol_label: ROOT,
    wave: [ROOT; 2],
    heart: ROOT,
    heart_parts: [ROOT; 3],
    seek_left: ROOT,
    seek_right: ROOT,
    art_zone: ROOT,
    dice: ROOT,
    tabs: [ROOT; 5],
    tab_modes: [0; 5],
    tab_count: 0,
    art_img: ROOT,
    art_corners: [ROOT; 4],
    art_corner_col: -1,
    flash: [ROOT; 3],
};

impl Screen {
    pub const fn empty() -> Screen {
        EMPTY
    }
}

type Flush<'a> = &'a mut dyn FnMut(&mut Batch) -> Result<(), LvError>;

fn room(b: &mut Batch, flush: Flush) -> Result<(), LvError> {
    if b.bytes().len() + GROUP > BUF { flush(b) } else { Ok(()) }
}

/// The fonts, in a batch of their own.
pub fn fonts(b: &mut Batch) -> Result<(), LvError> {
    stock::font(b)?;
    b.font(F24, StockFont::F24M)?;
    b.font(F18, StockFont::F18M)
}

/// Once, first: the system font and white text for everything.
pub fn theme(b: &mut Batch) -> Result<(), LvError> {
    stock::theme(b)
}

/// Deletes the current screen (its page, with every object and its scroll bar).
pub fn leave(b: &mut Batch, s: &Screen) -> Result<(), LvError> {
    // the song list's back button floats on the screen itself, not on the page
    if s.kind == Kind::Menu && s.back != ROOT {
        b.del(s.back)?;
    }
    for &t in s.tabs.iter().take(s.tab_count as usize).filter(|t| **t != ROOT) {
        b.del(t)?;
    }
    if s.tab_label != ROOT {
        b.del(s.tab_label)?;
    }
    if s.page != ROOT { b.del(s.page) } else { Ok(()) }
}

/// One solid native LVGL shape. The transparent icon slot below contains these pieces,
/// so the symbol has no badge/circle behind it and never intercepts row selection.
fn glyph_piece(
    b: &mut Batch,
    flush: Flush,
    parent: Obj,
    w: i32,
    h: i32,
    x: i16,
    y: i16,
    radius: i32,
) -> Result<Obj, LvError> {
    room(b, flush)?;
    let piece = b.create(Class::Obj, parent)?;
    b.size(piece, w, h)?;
    b.align(piece, Align::Center, x, y)?;
    b.style(piece, Prop::Radius, 0, radius)?;
    b.style(piece, Prop::BgColor, 0, ink())?;
    b.style(piece, Prop::BgOpa, 0, 255)?;
    b.style(piece, Prop::BorderWidth, 0, 0)?;
    b.flags(piece, &[], &[Flag::Clickable, Flag::Scrollable])?;
    note(piece, 0);
    Ok(piece)
}

/// The lower half of a circle as a thick arc with round ends (a "U"), `size` px across, centred at (x, y).
fn glyph_arc(b: &mut Batch, flush: Flush, parent: Obj, size: i32, width: i32, x: i16, y: i16) -> Result<Obj, LvError> {
    room(b, flush)?;
    let a = b.create(Class::Arc, parent)?;
    b.size(a, size, size)?;
    b.align(a, Align::Center, x, y)?;
    b.angles(a, 0, 180, 0)?;
    b.value(a, 0, false)?;
    b.style(a, Prop::ArcWidth, 0, width)?;
    b.style(a, Prop::ArcRounded, 0, 1)?;
    b.style(a, Prop::ArcColor, 0, ink())?;
    b.style(a, Prop::ArcOpa, 0, 255)?;
    b.style(a, Prop::ArcOpa, stock::INDICATOR, 0)?;
    b.style(a, Prop::BgOpa, stock::KNOB, 0)?;
    b.flags(a, &[], &[Flag::Clickable, Flag::Scrollable])?;
    note(a, 2);
    Ok(a)
}

/// A filled pie slice: an arc as thick as its radius, so LVGL draws it antialiased (no stair steps). Its point is
/// at (x, y) of `parent`'s centre; it spans `from`..`from + span` degrees (0 = right, 90 = down, clockwise).
/// Straight edges and a slightly round far side: this is how every triangle (play, prev, next, arrows, speaker
/// cone, heart point) is drawn now instead of stacks of 1-4 px bars.
#[allow(clippy::too_many_arguments)]
fn sector(
    b: &mut Batch, flush: Flush, parent: Obj, r: i32, x: i16, y: i16, from: u16, span: u16, color: i32,
) -> Result<Obj, LvError> {
    arc_piece(b, flush, parent, 2 * r, x, y, from, span, r, false, color)
}

/// An arc object `size` px across centred at (x, y) of `parent`, `width` thick, `span` degrees from `from`, with
/// no knob and no indicator. A pie slice (width = radius, point at the middle) or a stroke (round ends).
#[allow(clippy::too_many_arguments)]
#[inline(never)]
fn arc_piece(
    b: &mut Batch, flush: Flush, parent: Obj, size: i32, x: i16, y: i16, from: u16, span: u16, width: i32, rounded: bool,
    color: i32,
) -> Result<Obj, LvError> {
    room(b, flush)?;
    let a = b.create(Class::Arc, parent)?;
    b.size(a, size, size)?;
    b.align(a, Align::Center, x, y)?;
    if !rounded {
        for p in [Prop::PadTop, Prop::PadBottom, Prop::PadLeft, Prop::PadRight] {
            b.style(a, p, 0, 0)?;
        }
    }
    b.angles(a, 0, span, from % 360)?;
    b.value(a, 0, false)?;
    b.style(a, Prop::ArcWidth, 0, width)?;
    b.style(a, Prop::ArcRounded, 0, rounded as i32)?;
    b.style(a, Prop::ArcColor, 0, color)?;
    b.style(a, Prop::ArcOpa, 0, 255)?;
    b.style(a, Prop::ArcOpa, stock::INDICATOR, 0)?;
    b.style(a, Prop::BgOpa, stock::KNOB, 0)?;
    if !rounded {
        b.style(a, Prop::BgOpa, 0, 0)?;
    }
    b.flags(a, &[], &[Flag::Clickable, Flag::Scrollable])?;
    note(a, 2);
    Ok(a)
}

/// A triangle pointing right (`dir` 1) or left (-1), `h` px tall, its middle at x0 (its visual centre).
fn triangle(b: &mut Batch, flush: Flush, parent: Obj, h: i32, x0: i16, dir: i16, color: i32) -> Result<Obj, LvError> {
    // a 60-degree slice: the point sits 0.58 h from the visual centre (centroid of the triangle)
    let r = h; // edge length = height / sin60 ~ 1.15 h; r = h keeps the far side close to straight
    let tip = x0 + dir * (h * 58 / 100) as i16;
    sector(b, flush, parent, r, tip, 0, if dir > 0 { 150 } else { 330 }, 60, color)
}

/// A smooth rounded play triangle made only of antialiased circles and one pill, so every corner has the same
/// curvature and no piece can stick out. It is a thin triangle (the "core") grown by `w / 2` px on every side:
/// a pill along the vertical edge (its round ends are two corners), a row of overlapping circles along each
/// slanted edge (spaced about 3 px apart, so the outline is straight to a fraction of a pixel; the last one is the
/// tip), and one bigger circle in the middle that fills what the edges leave. All places are whole pixels, picked
/// to sit on the true edge.
struct RoundPlay {
    /// width of the pill and size of every edge circle (twice the corner radius)
    w: i32,
    pill_x: i16,
    pill_h: i32,
    /// the middle circle: its size and x
    centre: i32,
    centre_x: i16,
    /// the edge circles (x, y) from the middle of the button
    dots: &'static [(i8, i8)],
}

/// The player's play button: about 56 x 64 px, corners 8 px.
const BIG_PLAY: RoundPlay = RoundPlay {
    w: 16,
    pill_x: -17,
    pill_h: 64,
    centre: 26,
    centre_x: -3,
    dots: &[(-14, -22), (-12, -21), (-9, -19), (-5, -17), (-2, -15), (0, -14), (3, -12), (6, -10), (8, -9), (11, -7), (15, -5), (18, -3), (20, -2), (23, 0), (-14, 22), (-12, 21), (-9, 19), (-5, 17), (-2, 15), (0, 14), (3, 12), (6, 10), (8, 9), (11, 7), (15, 5), (18, 3), (20, 2)],
};
/// The same, small, for the Control media tab: about 28 x 32 px, corners 4 px.
const TAB_PLAY: RoundPlay = RoundPlay {
    w: 8,
    pill_x: -8,
    pill_h: 32,
    centre: 14,
    centre_x: -1,
    dots: &[(-6, -11), (-5, -10), (-3, -9), (-1, -8), (0, -7), (2, -6), (4, -5), (5, -4), (7, -3), (9, -2), (10, -1), (12, 0), (-6, 11), (-5, 10), (-3, 9), (-1, 8), (0, 7), (2, 6), (4, 5), (5, 4), (7, 3), (9, 2), (10, 1)],
};

/// A straight-looking stroke with round ends: a thin piece of a big circle drawn as an arc with round caps. The
/// circle's middle is at (cx, cy) of `parent`'s centre, the object is `size` px across and the stroke `width` thick,
/// so the stroke's centre line has the radius `size / 2 - width / 2`. It runs `span` degrees from `from` (0 = right,
/// 90 = down, clockwise). One object makes a whole slanted edge with rounded corners, where a row of discs took ten.
#[allow(clippy::too_many_arguments)]
fn stroke(
    b: &mut Batch, flush: Flush, parent: Obj, size: i32, cx: i16, cy: i16, from: u16, span: u16, width: i32, color: i32,
) -> Result<Obj, LvError> {
    arc_piece(b, flush, parent, size, cx, cy, from, span, width, true, color)
}

/// The playlist icon, 44 x 26 px: a rounded play mark with two short lines beside it and one long line below, every
/// line 6 px thick like the other icons and every gap 4 px. It is the tab's icon and the Control media button's. The
/// play mark is a 6 x 16 pill for its base and two strokes for its slanted sides (corners and tip 3 px round, 14 px
/// wide and 16 tall, as tall as the two short lines with their gap); it needs no filling, the strokes cover the
/// middle. The pieces go back in a list with their recolour kind (0: fill, 2: arc).
#[inline(never)]
fn playlist_icon(b: &mut Batch, flush: Flush, parent: Obj, color: i32) -> Result<[(Obj, u8); 6], LvError> {
    let mut out = [(ROOT, 0); 6];
    for (i, (w, x, y)) in [(24, 10, -10), (24, 10, 0), (42, 1, 10)].into_iter().enumerate() {
        let line = bar_color(b, flush, parent, w, 6, 0, 3, color)?;
        b.align(line, Align::Center, x, y)?;
        out[i] = (line, 0);
    }
    let base = bar_color(b, flush, parent, 6, 16, 0, 3, color)?;
    b.align(base, Align::Center, -17, -5)?;
    out[3] = (base, 0);
    out[4] = (stroke(b, flush, parent, 74, -31, 21, 294, 16, 6, color)?, 2);
    out[5] = (stroke(b, flush, parent, 74, -31, -31, 50, 16, 6, color)?, 2);
    Ok(out)
}

/// A white circle `size` px across, centred at (x, y) of its parent.
fn disc(b: &mut Batch, flush: Flush, parent: Obj, size: i32, x: i16, y: i16, color: i32) -> Result<Obj, LvError> {
    room(b, flush)?;
    let o = b.create(Class::Obj, parent)?;
    b.size(o, size, size)?;
    b.align(o, Align::Center, x, y)?;
    b.style(o, Prop::Radius, 0, CIRCLE)?;
    b.style(o, Prop::BgColor, 0, color)?;
    b.style(o, Prop::BgOpa, 0, 255)?;
    b.style(o, Prop::BorderWidth, 0, 0)?;
    b.flags(o, &[], &[Flag::Clickable, Flag::Scrollable])?;
    Ok(o)
}

/// Draws `g` in the middle of `parent`, shifted by (dx, dy). The pieces go to `out`.
fn round_play(
    b: &mut Batch, flush: Flush, parent: Obj, g: &RoundPlay, dx: i16, dy: i16, color: i32, out: &mut [Obj],
) -> Result<(), LvError> {
    room(b, flush)?;
    let pill = b.create(Class::Obj, parent)?;
    b.size(pill, g.w, g.pill_h)?;
    b.align(pill, Align::Center, g.pill_x + dx, dy)?;
    b.style(pill, Prop::Radius, 0, g.w / 2)?;
    b.style(pill, Prop::BgColor, 0, color)?;
    b.style(pill, Prop::BgOpa, 0, 255)?;
    b.style(pill, Prop::BorderWidth, 0, 0)?;
    b.flags(pill, &[], &[Flag::Clickable, Flag::Scrollable])?;
    out[0] = pill;
    out[1] = disc(b, flush, parent, g.centre, g.centre_x + dx, dy, color)?;
    for (i, &(x, y)) in g.dots.iter().enumerate() {
        out[2 + i] = disc(b, flush, parent, g.w, x as i16 + dx, y as i16 + dy, color)?;
    }
    Ok(())
}

/// The start screen: the stock fisheye focus rows with an unbadged icon and one category name.
/// Control media is first and categories remain dynamic; only categories with content are shown.
/// `flags`: bit 0 Music, bit 1 Podcasts, bit 2 Custom, bit 3 active media. `anchor` is the focused row.
/// `say`: the phone has been quiet long enough to tell the person; before that the page stays blank (no flash of
/// a message at launch). `nothing`: the phone answered and has nothing to offer.
pub fn home(b: &mut Batch, flush: Flush, flags: u8, anchor: usize, say: bool, nothing: bool) -> Result<Screen, LvError> {
    let _ = anchor;
    room(b, flush)?;
    // No start screen any more: this is only the moment before the phone's list arrives. The tabs are on top.
    let (page, _bar) = stock::page(b)?;
    let mut s = Screen { kind: Kind::Home, page, ..EMPTY };
    let l = b.create(Class::Label, page)?;
    b.size(l, ROW_W - 40, 120)?;
    b.style(l, Prop::TextColor, 0, GREY)?;
    b.style(l, Prop::TextAlign, 0, 2)?;
    b.text(l, match (say, nothing) {
        (false, false) => "",
        (_, true) => "Add Music or Podcasts in the phone app",
        _ => "Waiting for your phone",
    })?;
    b.align(l, Align::Center, 0, 0)?;
    s.title = l;
    float_tabs(b, flush, flags, MODE_NONE, false, None, &mut s)?;
    Ok(s)
}

/// Translate a FOCUSED event's row index into the logical index of a rotated focus list.
/// The SDK reports the focused row index in `delta`; it is not a +/- scroll direction.
pub fn focused_anchor(anchor: usize, focused_row: i16, total: usize) -> Option<usize> {
    if total == 0 || focused_row < 0 || focused_row as usize >= total {
        None
    } else {
        Some((anchor + focused_row as usize) % total)
    }
}

/// Shown until the phone has sent the list (or said that there is none).
pub fn wait(b: &mut Batch, flush: Flush, mode: u8, empty: bool, page_mode: bool, flags: u8, say: bool) -> Result<Screen, LvError> {
    let (page, _bar) = stock::page(b)?;
    let mut s = Screen { kind: Kind::Wait, page, ..EMPTY };
    // no title: the tabs on top say which list this is, and a title would sit under them
    let l = b.create(Class::Label, page)?;
    b.size(l, ROW_W - 40, 120)?;
    b.style(l, Prop::TextColor, 0, GREY)?;
    b.style(l, Prop::TextAlign, 0, 2)?;
    b.text(l, match (mode == MODE_PODCAST, empty, say) {
        (true, true, _) => "No podcasts yet. Add one in the phone app",
        (false, true, _) if mode == MODE_CUSTOM => "No Custom items yet. Add one in the phone app",
        (false, true, _) if mode == MODE_HISTORY => "Nothing played yet",
        (false, true, _) => "Add a Music item in the phone app",
        (_, _, true) => "Waiting for your phone",
        _ => "",
    })?;
    b.align(l, Align::Center, 0, 0)?;
    s.title = l;
    let _ = page_mode; // no on-screen back button: long press or the watch's back goes back
    float_tabs(b, flush, flags, mode, false, None, &mut s)?;
    Ok(s)
}

/// The stock focus list. In page mode Back participates in the same circular list as the songs.
/// Rotating the row order puts the chosen entry at the focus-page's centre without changing its stock styling.
/// Every row is the same dark grey card; the centred one gets a white border.
const CARD: u16 = 0x2124;

/// The colours a cover gives its row, from its average colour: (card, card, title, artist, card). The card is one flat
/// colour, halfway between the cover's hue (dark) and grey, so it can be told apart without standing out. The hue is
/// brought to full strength first, so a dark cover is not lost.
fn tones(c: u16) -> (i32, i32, i32, i32, i32) {
    let known = c != CARD;
    let c = c as i32;
    let ch = [((c >> 11) & 31) * 255 / 31, ((c >> 5) & 63) * 255 / 63, (c & 31) * 255 / 31];
    let top = ch[0].max(ch[1]).max(ch[2]);
    let full = if top < 24 { [200, 200, 200] } else { ch.map(|v| v * 255 / top) };
    let rgb = |f: [i32; 3]| (((f[0] >> 3) << 11) | ((f[1] >> 2) << 5) | (f[2] >> 3)) as i32;
    let tone = |k: i32, w: i32| -> [i32; 3] { full.map(|v| (v * k / 100 + (255 - v * k / 100) * w / 100).min(255)) };
    const GREY_TONE: i32 = 50;
    let card = if known { tone(30, 0).map(|v| (v + GREY_TONE) / 2) } else { [48, 48, 48] };
    (rgb(card), rgb(card), rgb(tone(100, 60)), rgb(tone(100, 28)), rgb(card))
}

fn card_row(b: &mut Batch, page: Obj) -> Result<Obj, LvError> {
    let c = stock::focus_card(b, page, THUMB_PX + 2 * THUMB_RING + 14)?;
    b.style(c, Prop::BgColor, 0, CARD as i32)?;
    // a radius under half the height: fully round ends drew with a gap in the middle of each side
    b.style(c, Prop::Radius, 0, 30)?;
    b.style(c, Prop::BorderWidth, 0, 0)?;
    b.style(c, Prop::BgColor, CHECKED, 0x3186)?; // until the cover's colour is known
    Ok(c)
}

/// The two extra buttons of Control media.
fn extras(b: &mut Batch, flush: Flush, page: Obj, s: &mut Screen, c: i32) -> Result<(), LvError> {
    let mut button = |b: &mut Batch, flush: Flush, x: i16| -> Result<Obj, LvError> {
        let o = layer(b, flush, page)?;
        b.align(o, Align::Center, x, -22)?;
        b.style(o, Prop::Radius, 0, TAB / 2)?;
        b.style(o, Prop::BgColor, 0, c)?;
        b.flags(o, &[Flag::Clickable], &[])?;
        b.events(o, &[Ev::Clicked])?;
        Ok(o)
    };
    s.repeat = button(b, flush, 170)?;
    s.queue = button(b, flush, -170)?;
    // repeat: two bent arrows, the top one to the right and the bottom one back to the left. The top one is a 29 x 6
    // bar and a 6 x 16 stub that turns down at the left end (the bottom one is the same turned half a round), then a
    // rounded head; the whole mark is about 41 x 32 px, stroke 6.
    let mut n = 0;
    for side in [1i16, -1] {
        for (w, h, x, y) in [(29, 6, -5, -13), (6, 16, -17, -8)] {
            let piece = bar_color(b, flush, s.repeat, w, h, 0, 3, c)?;
            b.align(piece, Align::Center, x * side, y * side)?;
            s.extra[n] = (piece, 0);
            n += 1;
        }
        // rounded head: a 6 x 16 pill for the base and two strokes for the slanted sides (the strokes are as thick
        // as the bar, 6 px, so the corners and the tip are round and the middle is covered). 16 px wide and tall,
        // its tip 22 px from the centre.
        let base = bar_color(b, flush, s.repeat, 6, 16, 0, 3, c)?;
        b.align(base, Align::Center, 10 * side, -13 * side)?;
        s.extra[n] = (base, 0);
        n += 1;
        for (cy, from) in [(12, 290), (-38, 51)] {
            let edge = stroke(b, flush, s.repeat, 70, -side, cy * side, (from + if side < 0 { 180 } else { 0 }) as u16, 19, 6, c)?;
            s.extra[n] = (edge, 2);
            n += 1;
        }
    }
    // up next: the playlist icon
    for piece in playlist_icon(b, flush, s.queue, c)? {
        s.extra[n] = piece;
        n += 1;
    }
    Ok(())
}

pub fn menu(b: &mut Batch, flush: Flush, m: &Model, page_mode: bool, anchor: usize) -> Result<Screen, LvError> {
    menu_over(b, flush, m, page_mode, anchor, None)
}

/// Whether the next list can be built into the one on screen, leaving its tabs where they are.
/// The name under the tabs changed (the pinned playlist's, or "Most played").
pub fn rename_tab(b: &mut Batch, flush: Flush, s: &mut Screen, mode: u8) -> Result<(), LvError> {
    if s.tab_label != ROOT {
        b.del(s.tab_label)?;
    }
    s.tab_label = tab_name(b, flush, mode)?;
    Ok(())
}

pub fn keeps_tabs(s: &Screen, m: &Model) -> bool {
    s.kind == Kind::Menu && s.page != ROOT && s.tab_count > 0 && m.count > 0
}

/// Like [`menu`]; with `old` (see [`keeps_tabs`]) the page and the tabs stay and only the rows are replaced. The page
/// has to stay: a new one would be drawn over the tabs, and LVGL gives no way to raise them again.
pub fn menu_over(
    b: &mut Batch, flush: Flush, m: &Model, page_mode: bool, anchor: usize, old: Option<&Screen>,
) -> Result<Screen, LvError> {
    room(b, flush)?;
    let page = match old {
        Some(o) => {
            for &row in o.rows.iter().chain([&o.dice]).filter(|r| **r != ROOT) {
                room(b, flush)?;
                b.del(row)?;
            }
            o.page
        }
        None => {
            let (page, _bar) = stock::focus_page(b, FOCUS_CARDS)?;
            b.style(page, Prop::PadRow, 0, stock::ROW_GAP)?;
            page
        }
    };
    let mut s = Screen { kind: Kind::Menu, page, ..EMPTY };
    // in the page the list starts with one row: the dice
    let head = if page_mode { 1 } else { 0 };
    let total = m.count as usize + head;
    if total == 0 { return Ok(s); }
    let start = anchor % total;
    s.list_anchor = start;
    let mut track_slot = 0usize;
    for offset in 0..total {
        let logical = (start + offset) % total;
        if page_mode && logical == 0 {
            room(b, flush)?;
            let row = card_row(b, page)?;
            // a dice in the middle: a tap plays a random song
            dice_shape(b, flush, row)?;
            s.dice = row;
            continue;
        }
        let track_idx = if page_mode { logical - head } else { logical };
        if track_idx >= m.count as usize || track_slot >= MAX_TRACKS { continue; }
        room(b, flush)?;
        let t = &m.tracks[track_idx];
        let row = card_row(b, page)?;
        b.events(row, &[Ev::Clicked, Ev::LongPressed])?;
        s.rows[track_slot] = row;
        s.row_indices[track_slot] = track_idx as u8;
        let _ = t;
        s.row_c1[track_slot] = CARD;
        track_slot += 1;
        s.row_count = track_slot as u8;
    }
    labels_around(b, flush, &mut s, m, 0)?;
    let _ = page_mode; // no on-screen back button: long press or the watch's back goes back
    match old {
        Some(o) => {
            b.focus(page, FOCUS_CARDS)?; // the fisheye takes the new rows
            float_tabs(b, flush, m.tab_flags(), m.mode, m.playing, Some(o), &mut s)?;
        }
        None => float_tabs(b, flush, m.tab_flags(), m.mode, m.playing, None, &mut s)?,
    }
    Ok(s)
}

/// The song of the list that a queued name belongs to (the phone sends only names with its queue).
pub fn queued_song(m: &Model, name: &str) -> Option<usize> {
    let songs = &m.tracks[..m.count as usize];
    songs.iter().position(|t| t.title() == name).or_else(|| {
        songs.iter().position(|t| !t.title().is_empty() && (name.starts_with(t.title()) || name.ends_with(t.title())))
    })
}

/// How many queued songs the list shows.
pub const QUEUE_ROWS: usize = 5;

/// The play-next list in the look of the other lists. `rows` gets the row of each place in the queue. Rows whose song
/// is known get its artist, colour and (on the centred row) cover; `s.rows` holds those only.
pub fn queue(b: &mut Batch, flush: Flush, m: &Model, names: &[&str], rows: &mut [Obj; 8]) -> Result<Screen, LvError> {
    room(b, flush)?;
    let (page, _bar) = stock::focus_page(b, FOCUS_CARDS)?;
    b.style(page, Prop::PadRow, 0, stock::ROW_GAP)?;
    let mut s = Screen { kind: Kind::Queue, page, ..EMPTY };
    *rows = [ROOT; 8];
    let plain = |b: &mut Batch, row: Obj, text: &str| -> Result<(), LvError> {
        let l = b.create(Class::Label, row)?;
        b.size(l, ROW_W - 90, 40)?;
        b.long_mode(l, LongMode::Dot)?;
        b.text(l, text)?;
        b.align(l, Align::LeftMid, 28, 0)
    };
    for (k, &name) in names.iter().take(QUEUE_ROWS).enumerate() {
        room(b, flush)?;
        let row = card_row(b, page)?;
        b.events(row, &[Ev::Clicked, Ev::LongPressed])?;
        rows[k] = row;
        match queued_song(m, name) {
            Some(i) => {
                let n = s.row_count as usize;
                (s.rows[n], s.row_indices[n], s.row_c1[n]) = (row, i as u8, CARD);
                (s.row_title[n], s.row_artist[n]) = make_labels(b, flush, row, &m.tracks[i], false)?;
                s.row_count += 1;
            }
            None => plain(b, row, name)?,
        }
    }
    room(b, flush)?;
    let last = card_row(b, page)?;
    b.events(last, &[Ev::Clicked])?;
    plain(b, last, if names.is_empty() { "Nothing queued" } else { "Close" })?;
    b.focus(page, FOCUS_CARDS)?;
    recolour(b, flush, &mut s, m)?;
    Ok(s)
}

/// The tabs stuck to the top of the screen, like the Back button at the bottom: one round icon for each thing the phone
/// offers (Control media, Music, Podcasts). The open one sits on a warm pill; a tap on another switches the list.
/// The tabs on top: big enough to hit, and below the clock the system draws along the top edge.
const TAB: i32 = 60;
const TAB_PITCH: i32 = 68;
const TAB_Y: i16 = 40;

const MEDIA_Y: i16 = 22;

/// A see-through holder that lets presses through to the button under it.
fn layer(b: &mut Batch, flush: Flush, parent: Obj) -> Result<Obj, LvError> {
    room(b, flush)?;
    let o = b.create(Class::Obj, parent)?;
    b.size(o, TAB, TAB)?;
    b.align(o, Align::Center, 0, 0)?;
    for p in [Prop::PadTop, Prop::PadBottom, Prop::PadLeft, Prop::PadRight, Prop::BorderWidth] {
        b.style(o, p, 0, 0)?;
    }
    b.style(o, Prop::BgOpa, 0, 0)?;
    b.flags(o, &[], &[Flag::Clickable, Flag::Scrollable])?;
    Ok(o)
}

/// Pause bars while it plays, the play triangle while it is paused. `true` if something was sent.
pub fn show_media(b: &mut Batch, s: &mut Screen, playing: bool) -> Result<bool, LvError> {
    if s.media_play == ROOT || s.media_playing == playing {
        return Ok(false);
    }
    let (show, hide) = if playing { (s.media_pause, s.media_play) } else { (s.media_play, s.media_pause) };
    b.flags(show, &[], &[Flag::Hidden])?;
    b.flags(hide, &[Flag::Hidden], &[])?;
    s.media_playing = playing;
    Ok(true)
}

/// What Home is called: the pinned playlist's name (sent by the phone), else "Most played".
pub static mut HOME_NAME: ([u8; 48], usize) = ([0; 48], 0);

fn tab_name(b: &mut Batch, flush: Flush, mode: u8) -> Result<Obj, LvError> {
    // SAFETY: the app has one thread
    let home = unsafe { &*&raw const HOME_NAME };
    let text = match mode {
        MODE_MUSIC => core::str::from_utf8(&home.0[..home.1]).ok().filter(|t| !t.is_empty()).unwrap_or("Most played"),
        MODE_PODCAST => "Podcasts",
        MODE_PLAYLIST => "Playlists",
        MODE_HISTORY => "History",
        _ => return Ok(ROOT),
    };
    room(b, flush)?;
    let l = b.create(Class::Label, ROOT)?;
    b.style(l, Prop::TextColor, 0, 0xF800)?;
    b.style(l, Prop::BgColor, 0, CARD as i32)?;
    b.style(l, Prop::BgOpa, 0, 255)?;
    b.style(l, Prop::Radius, 0, 16)?;
    b.style(l, Prop::TextFont, 0, F18 as i32)?;
    for (side, px) in [(Prop::PadLeft, 14), (Prop::PadRight, 14), (Prop::PadTop, 4), (Prop::PadBottom, 4)] {
        b.style(l, side, 0, px)?;
    }
    b.text(l, text)?;
    b.align(l, Align::TopMid, 0, TAB_Y + TAB as i16 + 10)?;
    Ok(l)
}

fn float_tabs(
    b: &mut Batch, flush: Flush, flags: u8, open: u8, playing: bool, old: Option<&Screen>, s: &mut Screen,
) -> Result<(), LvError> {
    let mut modes = [0u8; 5];
    let mut n = 0usize;
    for (mode, bit) in [(MODE_EXTERNAL, 0x08u8), (MODE_MUSIC, 0x01), (MODE_PODCAST, 0x02), (MODE_PLAYLIST, 0x01), (MODE_HISTORY, 0x20)] {
        // the open list always has its tab, even if the phone's flags have not arrived
        if flags & bit != 0 || open == mode {
            modes[n] = mode;
            n += 1;
        }
    }
    // four tabs sit a little closer, so the outer ones stay inside the round screen
    // Control media is not on top: it is the play / pause button at the bottom
    let media = (n > 0 && modes[0] == MODE_EXTERNAL) as usize;
    let top = (n - media) as i32;
    let pitch = if top == 4 { TAB_PITCH - 6 } else { TAB_PITCH };
    if let Some(o) = old {
        if o.tab_label != ROOT {
            b.del(o.tab_label)?;
        }
        if o.tab_count as usize == n && o.tab_modes[..n] == modes[..n] {
            // the same icons: only the highlight and the name under them change
            (s.tabs, s.tab_modes, s.tab_count, s.tab_parts) = (o.tabs, o.tab_modes, o.tab_count, o.tab_parts);
            (s.media_pause, s.media_play, s.media_playing) = (o.media_pause, o.media_play, o.media_playing);
            for k in media..n {
                room(b, flush)?;
                if k >= media {
                    tint_tab(b, flush, s.tabs[k], &s.tab_parts[k], modes[k] == open)?;
                }
            }
            show_media(b, s, playing)?;
            room(b, flush)?;
            s.tab_label = tab_name(b, flush, open)?;
            return Ok(());
        }
        for &t in o.tabs.iter().take(o.tab_count as usize).filter(|t| **t != ROOT) {
            b.del(t)?;
        }
    }
    for k in 0..n {
        room(b, flush)?;
        let t = b.create(Class::Btn, ROOT)?;
        b.size(t, TAB, TAB)?;
        if k < media {
            b.align(t, Align::BottomMid, 0, -MEDIA_Y)?;
        } else {
            b.align(t, Align::TopMid, ((2 * (k - media) as i32 - (top - 1)) * pitch / 2) as i16, TAB_Y)?;
        }
        b.style(t, Prop::Radius, 0, CIRCLE)?;
        b.style(t, Prop::BgColor, 0, if k < media { TAB_RED } else { tab_colours(modes[k] == open).0 })?;
        // the bottom button always has its disc, so the list passing under it does not hide it
        b.style(t, Prop::BgOpa, 0, 255)?;
        b.style(t, Prop::BgColor, stock::PRESSED, ROW_PRESSED)?;
        b.style(t, Prop::BgOpa, stock::PRESSED, 255)?;
        b.style(t, Prop::BorderColor, 0, WHITE)?;
        b.style(t, Prop::BorderWidth, 0, 0)?;
        // hidden until the whole row is drawn: the icons then appear together and never half-made
        b.flags(t, &[Flag::Hidden], &[Flag::Scrollable])?;
        b.events(t, if k < media { &[Ev::Clicked, Ev::LongPressed] } else { &[Ev::Clicked] })?;
        if k < media {
            s.media_pause = layer(b, flush, t)?;
            for x in [-9i16, 9] {
                bar(b, flush, s.media_pause, 8, 30, x, 3)?;
            }
            s.media_play = layer(b, flush, t)?;
            tab_icon(b, flush, s.media_play, MODE_EXTERNAL)?;
            s.media_playing = playing;
            b.flags(if playing { s.media_play } else { s.media_pause }, &[Flag::Hidden], &[])?;
        } else {
            unsafe {
                (INK, NOTING, NOTED_N) = (tab_colours(modes[k] == open).1, true, 0);
                NOTED = [(ROOT, 0); 9]; // nothing left over from the last icon
            }
            tab_icon(b, flush, t, modes[k])?;
            unsafe {
                s.tab_parts[k] = NOTED;
                (INK, NOTING) = (WHITE, false);
            }
        }
        s.tabs[k] = t;
        s.tab_modes[k] = modes[k];
    }
    s.tab_count = n as u8;
    room(b, flush)?;
    for k in 0..n {
        b.flags(s.tabs[k], &[], &[Flag::Hidden])?;
    }
    if n > 0 {
        s.tab_label = tab_name(b, flush, open)?;
    }
    Ok(())
}

/// The small symbol of a tab, drawn from rounded shapes. Sizes and places are even numbers, so nothing sits on half a
/// pixel and the edges stay smooth.
fn tab_icon(b: &mut Batch, flush: Flush, parent: Obj, mode: u8) -> Result<(), LvError> {
    match mode {
        MODE_PLAYLIST => {
            playlist_icon(b, flush, parent, ink())?;
        }
        MODE_MUSIC => {
            // home: a roof of two round-ended strokes' worth of slice over a rounded house
            // the roof in thin rounded steps (an arc wedge drew as a circle on the watch), then the house
            for k in 0..7 {
                glyph_piece(b, flush, parent, 8 + 6 * k, 4, 0, -17 + 3 * k as i16, 2)?;
            }
            glyph_piece(b, flush, parent, 30, 20, 0, 9, 6)?;
        }
        MODE_PODCAST => {
            glyph_piece(b, flush, parent, 16, 26, 0, -9, 8)?;
            glyph_arc(b, flush, parent, 36, 4, 0, -5)?;
            glyph_piece(b, flush, parent, 4, 6, 0, 16, 2)?;
            glyph_piece(b, flush, parent, 18, 4, 0, 21, 2)?;
        }
        MODE_HISTORY => {
            // a clock face: a ring and two hands that meet in its middle
            room(b, flush)?;
            let ring = b.create(Class::Obj, parent)?;
            b.size(ring, 38, 38)?;
            b.align(ring, Align::Center, 0, 0)?;
            b.style(ring, Prop::Radius, 0, CIRCLE)?;
            b.style(ring, Prop::BgOpa, 0, 0)?;
            b.style(ring, Prop::BorderWidth, 0, 6)?;
            b.style(ring, Prop::BorderColor, 0, ink())?;
            b.flags(ring, &[], &[Flag::Clickable, Flag::Scrollable])?;
            note(ring, 1);
            glyph_piece(b, flush, parent, 6, 14, 0, -5, 3)?;
            glyph_piece(b, flush, parent, 12, 6, 3, 0, 3)?;
        }
        _ => {
            // Control media: the smooth rounded play triangle
            let mut parts = [ROOT; 32];
            round_play(b, flush, parent, &TAB_PLAY, 0, 0, WHITE, &mut parts)?;
        }
    }
    Ok(())
}

/// A dice, centred in its row: a red rounded square with five pips.
fn dice_shape(b: &mut Batch, flush: Flush, row: Obj) -> Result<(), LvError> {
    room(b, flush)?;
    let d = b.create(Class::Obj, row)?;
    b.size(d, 40, 40)?;
    b.align(d, Align::Center, 0, 0)?;
    b.style(d, Prop::Radius, 0, 11)?;
    b.style(d, Prop::BgOpa, 0, 0)?;
    b.style(d, Prop::BorderWidth, 0, 4)?;
    b.style(d, Prop::BorderColor, 0, BACK_RED)?;
    b.flags(d, &[], &[Flag::Clickable, Flag::Scrollable])?;
    for (x, y) in [(-9, -9), (9, -9), (0, 0), (-9, 9), (9, 9)] {
        room(b, flush)?;
        let p = b.create(Class::Obj, d)?;
        b.size(p, 6, 6)?;
        b.align(p, Align::Center, x, y)?;
        b.style(p, Prop::Radius, 0, CIRCLE)?;
        b.style(p, Prop::BgColor, 0, BACK_RED)?;
        b.style(p, Prop::BgOpa, 0, 255)?;
        b.style(p, Prop::BorderWidth, 0, 0)?;
        b.flags(p, &[], &[Flag::Clickable, Flag::Scrollable])?;
    }
    Ok(())
}

/// Gives the rows near row slot `centre` their song name and artist, and takes them from the rows that are far away.
/// Returns whether anything changed.
fn make_labels(b: &mut Batch, flush: Flush, row: Obj, t: &Track, plain: bool) -> Result<(Obj, Obj), LvError> {
    room(b, flush)?;
    let n = b.create(Class::Label, row)?;
    b.size(n, ROW_W - 90, 40)?;
    b.long_mode(n, LongMode::ScrollCircular)?;
    b.text(n, t.title())?;
    b.align(n, Align::LeftMid, 28, -16)?;
    let a = b.create(Class::Label, row)?;
    b.size(a, ROW_W - 90, 30)?;
    b.long_mode(a, LongMode::ScrollCircular)?;
    b.style(a, Prop::TextFont, 0, F24 as i32)?;
    b.style(a, Prop::TextColor, 0, GREY)?;
    b.text(a, t.artist())?;
    b.align(a, Align::LeftMid, 28, 20)?;
    if !plain && t.c1 != 0 {
        let (_, _, title, artist, _) = tones(t.c1);
        b.style(n, Prop::TextColor, 0, title)?;
        b.style(a, Prop::TextColor, 0, artist)?;
    }
    Ok((n, a))
}

/// Before a cover goes into row `slot`: the row's texts have to be there.
pub fn prepare_row(b: &mut Batch, flush: Flush, s: &mut Screen, m: &Model, slot: usize) -> Result<(), LvError> {
    labels_around(b, flush, s, m, slot)?;
    Ok(())
}

pub fn labels_around(b: &mut Batch, flush: Flush, s: &mut Screen, m: &Model, centre: usize) -> Result<bool, LvError> {
    let mut changed = false;
    let count = s.row_count as usize;
    if (centre.saturating_sub(4)..count.min(centre + 5)).all(|i| s.row_title[i] != ROOT) {
        return Ok(false);
    }
    // first free the far ones, so their objects can be used again
    for i in 0..count {
        if i.abs_diff(centre) > LABEL_REACH && s.row_title[i] != ROOT {
            room(b, flush)?;
            b.del(s.row_title[i])?;
            b.del(s.row_artist[i])?;
            s.row_title[i] = ROOT;
            s.row_artist[i] = ROOT;
            changed = true;
        }
    }
    for i in 0..count {
        if i.abs_diff(centre) > LABEL_REACH || s.row_title[i] != ROOT {
            continue;
        }
        let (n, a) = make_labels(b, flush, s.rows[i], &m.tracks[s.row_indices[i] as usize], m.playlist_list())?;
        s.row_title[i] = n;
        s.row_artist[i] = a;
        changed = true;
    }
    Ok(changed)
}

/// A song's colours arrived: its pill takes the colour of its cover. Only rows whose colour really changed are
/// restyled (the phone sends colours in many small messages and again after every hello; restyling all 50 rows
/// each time stalled the list while it was being scrolled). Returns whether anything was restyled.
pub fn recolour(b: &mut Batch, flush: Flush, s: &mut Screen, m: &Model) -> Result<bool, LvError> {
    let mut changed = false;
    for i in 0..s.row_count as usize {
        let c1 = m.tracks[s.row_indices[i] as usize].c1;
        if m.playlist_list() || c1 == 0 || s.row_c1[i] == c1 || s.rows[i] == ROOT {
            continue;
        }
        let (card, _, title, artist, corner) = tones(c1);
        room(b, flush)?;
        b.style(s.rows[i], Prop::BgColor, CHECKED, card)?;
        if s.row_title[i] != ROOT {
            b.style(s.row_title[i], Prop::TextColor, 0, title)?;
            b.style(s.row_artist[i], Prop::TextColor, 0, artist)?;
        }
        if s.thumb != ROOT && s.thumb_slot as usize == i {
            for c in s.pulse_corners.iter().filter(|c| **c != ROOT) {
                b.style(*c, Prop::ArcColor, 0, card)?;
            }
        }
        if s.thumb != ROOT && s.thumb_slot as usize == i {
            for c in s.thumb_corners.iter().filter(|c| **c != ROOT) {
                b.style(*c, Prop::ArcColor, 0, corner)?;
            }
        }
        s.row_c1[i] = c1;
        changed = true;
    }
    Ok(changed)
}

/// Moves the two texts of row `slot` aside for a cover picture `aside` pixels wide, or back to where they always are.
fn shift_labels(b: &mut Batch, s: &Screen, slot: usize, aside: Option<i32>) -> Result<(), LvError> {
    let (t, a) = (s.row_title[slot], s.row_artist[slot]);
    if t == ROOT || a == ROOT {
        return Ok(());
    }
    let (x, w) = match aside {
        Some(picture) => {
            let x = THUMB_X + picture as i16 + THUMB_GAP;
            (x, ROW_W - 90 - (x as i32 - 28))
        }
        None => (28, ROW_W - 90),
    };
    b.size(t, w, 40)?;
    b.align(t, Align::LeftMid, x, -16)?;
    b.size(a, w, 30)?;
    b.align(a, Align::LeftMid, x, 20)?;
    Ok(())
}

/// Puts the cover picture of the song in row `slot` at the left of its row and moves the row's texts aside: `px`
/// holds `w` x `h` RGB565 pixels that live as long as the app. The picture is a child of the row, so it is removed by
/// `hide_thumb` (or with the page). Does nothing when a picture is already on show.
pub fn show_photo(b: &mut Batch, flush: Flush, s: &mut Screen, slot: usize, px: &'static [u16], w: usize, h: usize) -> Result<(), LvError> {
    if slot >= s.row_count as usize || s.rows[slot] == ROOT || s.thumb != ROOT {
        return Ok(());
    }
    let holder = open_picture(b, flush, s, slot, w as i32, h as i32)?;
    room(b, flush)?;
    let img = b.image(holder)?;
    b.set_image(img, px, w as u16, h as u16)?;
    b.align(img, Align::Center, 0, 0)?;
    b.flags(img, &[], &[Flag::Clickable, Flag::Scrollable])?;
    s.thumb_image = img;
    close_picture(b, flush, s, slot, holder, w as i32, h as i32)
}

/// Puts the cover picture of the song in row `slot` at the left of its row, as a mosaic of squares (neighbours of
/// one colour are one square), and moves the row's texts aside. The picture is a child of the row, so it is removed
/// by `hide_thumb` (or with the page). Does nothing when a picture is already on show.
pub fn show_thumb(b: &mut Batch, flush: Flush, s: &mut Screen, slot: usize, pic: &Pic) -> Result<(), LvError> {
    if slot >= s.row_count as usize || s.rows[slot] == ROOT || s.thumb != ROOT {
        return Ok(());
    }
    let n = pic.edge as i32;
    if n < 2 {
        return Ok(());
    }
    let rows = pic.rows as usize;
    let (pw, ph) = if pic.wide() { (WIDE_PX, WIDE_PY) } else { (THUMB_PX, THUMB_PX) };
    let at_x = |i: usize| thumb::line(i, n as usize, pw as usize) as i32;
    let at_y = |i: usize| thumb::line(i, rows, ph as usize) as i32;
    let holder = open_picture(b, flush, s, slot, pw, ph)?;
    thumb::rects::<LvError>(pic, &mut |x, y, w, h, colour| {
        room(b, flush)?;
        let cw = at_x(x + w) - at_x(x);
        let ch = at_y(y + h) - at_y(y);
        let cx = at_x(x) + cw / 2 - pw / 2;
        let cy = at_y(y) + ch / 2 - ph / 2;
        let o = b.create(Class::Obj, holder)?;
        b.size(o, cw, ch)?;
        b.align(o, Align::Center, cx as i16, cy as i16)?;
        b.style(o, Prop::Radius, 0, 0)?;
        b.style(o, Prop::BgColor, 0, colour as i32)?;
        b.style(o, Prop::BgOpa, 0, 255)?;
        b.style(o, Prop::BorderWidth, 0, 0)?;
        b.flags(o, &[], &[Flag::Clickable, Flag::Scrollable])?;
        Ok(())
    })?;
    close_picture(b, flush, s, slot, holder, pw, ph)
}

/// The empty, still hidden holder of a `pw` x `ph` picture at the left of row `slot`.
fn open_picture(b: &mut Batch, flush: Flush, s: &mut Screen, slot: usize, pw: i32, ph: i32) -> Result<Obj, LvError> {
    room(b, flush)?;
    let holder = b.create(Class::Obj, s.rows[slot])?;
    // wider than the picture by the corner rings, which would otherwise be clipped
    b.size(holder, pw + 2 * THUMB_RING, ph + 2 * THUMB_RING)?;
    b.align(holder, Align::LeftMid, THUMB_X - THUMB_RING as i16, 0)?;
    for p in [Prop::PadTop, Prop::PadBottom, Prop::PadLeft, Prop::PadRight] {
        b.style(holder, p, 0, 0)?;
    }
    b.style(holder, Prop::BgOpa, 0, 0)?;
    b.style(holder, Prop::BorderWidth, 0, 0)?;
    // hidden while it is built: the squares and corners are sent in batches, and the picture appears only when whole
    b.flags(holder, &[Flag::Hidden], &[Flag::Clickable, Flag::Scrollable])?;
    s.thumb = holder;
    s.thumb_slot = slot as u8;
    Ok(holder)
}

/// Rounds the corners, shows the finished picture and moves the row's texts aside.
fn close_picture(b: &mut Batch, flush: Flush, s: &mut Screen, slot: usize, holder: Obj, pw: i32, ph: i32) -> Result<(), LvError> {
    // rounded corners, drawn over the squares: a quarter ring in the row's colour on each corner (antialiased)
    let (cx, cy) = ((pw / 2 - THUMB_R) as i16, (ph / 2 - THUMB_R) as i16);
    let colour = tones(s.row_c1[slot]).4;
    for (k, &(x, y, from)) in [(-cx, -cy, 180), (cx, -cy, 270), (cx, cy, 0), (-cx, cy, 90)].iter().enumerate() {
        let a = sector(b, flush, holder, THUMB_R + THUMB_RING, x, y, from, 90, colour)?;
        room(b, flush)?;
        b.style(a, Prop::ArcWidth, 0, THUMB_RING)?;
        s.thumb_corners[k] = a;
    }
    room(b, flush)?;
    b.flags(holder, &[], &[Flag::Hidden])?; // everything is in place: show the whole picture at once
    shift_labels(b, s, slot, Some(pw))
}

/// Takes the cover picture off its row and puts the row's texts back. Does nothing when none is on show.
pub fn hide_thumb(b: &mut Batch, s: &mut Screen) -> Result<(), LvError> {
    if s.thumb == ROOT {
        return Ok(());
    }
    let slot = s.thumb_slot as usize;
    b.del(s.thumb)?;
    s.thumb = ROOT;
    s.thumb_slot = NO_SLOT;
    s.thumb_image = ROOT;
    if slot < s.row_count as usize {
        shift_labels(b, s, slot, None)?;
    }
    Ok(())
}

/// The loading pulse's brightness range (white over the row's colour, of 255).
pub const PULSE_OPA_MIN: i32 = 28;
pub const PULSE_OPA_MAX: i32 = 105;

/// Puts a rounded square, the size and shape of the cover picture, where the cover of row `slot` will appear, and
/// moves the row's texts aside for it. `pulse_level` makes it brighten and fade while the cover loads. One object.
pub fn show_pulse(b: &mut Batch, flush: Flush, s: &mut Screen, slot: usize) -> Result<(), LvError> {
    if slot >= s.row_count as usize || s.rows[slot] == ROOT || s.pulse != ROOT || s.thumb != ROOT {
        return Ok(());
    }
    room(b, flush)?;
    // the same holder and corners as the cover picture, so the two line up exactly and the corners are smooth
    // (a plain LVGL radius is drawn with stair steps on the watch; the arc corner covers are antialiased)
    let holder = b.create(Class::Obj, s.rows[slot])?;
    b.size(holder, THUMB_PX + 2 * THUMB_RING, THUMB_PX + 2 * THUMB_RING)?;
    b.align(holder, Align::LeftMid, THUMB_X - THUMB_RING as i16, 0)?;
    for p in [Prop::PadTop, Prop::PadBottom, Prop::PadLeft, Prop::PadRight] {
        b.style(holder, p, 0, 0)?;
    }
    b.style(holder, Prop::BgOpa, 0, 0)?;
    b.style(holder, Prop::BorderWidth, 0, 0)?;
    b.flags(holder, &[Flag::Hidden], &[Flag::Clickable, Flag::Scrollable])?;
    s.pulse = holder;
    s.pulse_slot = slot as u8;
    room(b, flush)?;
    let o = b.create(Class::Obj, holder)?;
    b.size(o, THUMB_PX, THUMB_PX)?;
    b.align(o, Align::Center, 0, 0)?;
    b.style(o, Prop::Radius, 0, 0)?;
    b.style(o, Prop::BgColor, 0, WHITE)?;
    b.style(o, Prop::BgOpa, 0, PULSE_OPA_MIN)?;
    b.style(o, Prop::BorderWidth, 0, 0)?;
    b.flags(o, &[], &[Flag::Clickable, Flag::Scrollable])?;
    s.pulse_inner = o;
    let c = (THUMB_PX / 2 - THUMB_R) as i16;
    let colour = tones(s.row_c1[slot]).0;
    for (k, &(x, y, from)) in [(-c, -c, 180), (c, -c, 270), (c, c, 0), (-c, c, 90)].iter().enumerate() {
        let a = sector(b, flush, holder, THUMB_R + THUMB_RING, x, y, from, 90, colour)?;
        room(b, flush)?;
        b.style(a, Prop::ArcWidth, 0, THUMB_RING)?;
        s.pulse_corners[k] = a;
    }
    room(b, flush)?;
    b.flags(holder, &[], &[Flag::Hidden])?;
    shift_labels(b, s, slot, Some(THUMB_PX))
}

/// The pulse's brightness now (`opa` of 255).
pub fn pulse_level(b: &mut Batch, s: &Screen, opa: i32) -> Result<(), LvError> {
    if s.pulse == ROOT || s.pulse_inner == ROOT {
        return Ok(());
    }
    b.style(s.pulse_inner, Prop::BgOpa, 0, opa.clamp(0, 255))
}

/// Takes the pulse off; the row's texts go back unless the cover picture is now on show in that row.
pub fn hide_pulse(b: &mut Batch, s: &mut Screen) -> Result<(), LvError> {
    if s.pulse == ROOT {
        return Ok(());
    }
    let slot = s.pulse_slot as usize;
    b.del(s.pulse)?;
    s.pulse = ROOT;
    s.pulse_slot = NO_SLOT;
    s.pulse_inner = ROOT;
    if slot < s.row_count as usize && !(s.thumb != ROOT && s.thumb_slot as usize == slot) {
        shift_labels(b, s, slot, None)?;
    }
    Ok(())
}

// ---- colours of the player -------------------------------------------------------------------------------------

fn channels(c: u16) -> (u32, u32, u32) {
    (((c >> 11) & 31) as u32, ((c >> 5) & 63) as u32, (c & 31) as u32)
}

fn pack(r: u32, g: u32, b: u32) -> i32 {
    ((r.min(31) << 11) | (g.min(63) << 5) | b.min(31)) as i32
}

/// `c` at `k / 256` of its brightness.
pub fn shade(c: u16, k: u32) -> i32 {
    let (r, g, b) = channels(c);
    pack(r * k / 256, g * k / 256, b * k / 256)
}

/// `c` moved `k / 256` of the way to white.
pub fn lighten(c: u16, k: u32) -> i32 {
    let (r, g, b) = channels(c);
    pack(r + (31 - r) * k / 256, g + (63 - g) * k / 256, b + (31 - b) * k / 256)
}

/// The slight dark tint over the cover.
#[allow(dead_code)]
pub fn background(c: u16) -> i32 {
    shade(c, 104)
}

/// `c` with its colour pushed away from grey, so a pale cover still gives a clear colour.
pub fn vivid(c: u16) -> u16 {
    let (r, g, b) = channels(c);
    // all three on the 0..=31 scale (green has one more bit)
    let (r, g, b) = (r as i32, (g / 2) as i32, b as i32);
    let m = (r + g + b) / 3;
    let up = |v: i32| (m + (v - m) * 3 / 2).clamp(0, 31) as u32;
    let (r, g, b) = (up(r), up(g), up(b));
    ((r << 11) | ((g * 2 + g / 16) << 5) | b) as u16
}

/// What is under the glows: the cover's average colour, dark.
#[allow(dead_code)]
pub fn base(q: [u16; 4]) -> i32 {
    let (mut r, mut g, mut b) = (0, 0, 0);
    for c in q {
        let (cr, cg, cb) = channels(c);
        (r, g, b) = (r + cr, g + cg, b + cb);
    }
    shade(pack(r / 4, g / 4, b / 4) as u16, 90)
}

/// The average of two cover quarters as 8-bit r, g, b.
fn avg2(a: u16, b: u16) -> (u32, u32, u32) {
    let ((ar, ag, ab), (br, bg, bb)) = (channels(a), channels(b));
    ((ar * 255 / 31 + br * 255 / 31) / 2, (ag * 255 / 63 + bg * 255 / 63) / 2, (ab * 255 / 31 + bb * 255 / 31) / 2)
}

/// `(r, g, b)` scaled so its strongest channel is `GLOW_MAX` (a grey or dark cover still gets a soft glow; a bright one
/// is toned down).
fn scaled((r, g, b): (u32, u32, u32)) -> (u32, u32, u32) {
    let top = r.max(g).max(b).max(1);
    // never boost more than 3 times: a nearly black cover stays dark
    let k = (GLOW_MAX * 256 / top).clamp(1, 768);
    ((r * k / 256).min(255), (g * k / 256).min(255), (b * k / 256).min(255))
}

/// The colour of the glow's middle: the cover's top half (the glow comes from the top, from behind the cover).
pub fn glow_centre(q: [u16; 4]) -> (u32, u32, u32) {
    let rgb = |c: u16| {
        let (r, g, b) = channels(c);
        (r * 255 / 31, g * 255 / 63, b * 255 / 31)
    };
    let chroma = |(r, g, b): (u32, u32, u32)| r.max(g).max(b) - r.min(g).min(b);
    let (a, b, avg) = (rgb(q[0]), rgb(q[1]), avg2(q[0], q[1]));
    // two quite different colours on top average into a muddy one: then the more vivid of the two makes the cleaner
    // glow (a grey cover, or two alike, still use the average)
    let pick = if apart(a, b) > 90 && chroma(a).max(chroma(b)) > chroma(avg) + 30 {
        if chroma(a) >= chroma(b) { a } else { b }
    } else {
        avg
    };
    scaled(pick)
}

/// The colour the glow fades through on its way out: the middle's own hue, darker. It never has more of any channel
/// than the middle, so the light only gets darker going out (no stripes, no drift towards grey).
pub fn glow_outer(q: [u16; 4]) -> (u32, u32, u32) {
    let c = glow_centre(q);
    (c.0 * 168 / 256, c.1 * 168 / 256, c.2 * 168 / 256)
}

/// The outer colour of the glow on show (set together with its middle colour).
static mut OUTER: (u32, u32, u32) = (0, 0, 0);

fn set_outer(m: &Model) {
    unsafe { *(&raw mut OUTER) = glow_outer(m.quarters(m.now)) };
}

fn rgb8(r: u32, g: u32, b: u32) -> i32 {
    (((r >> 3) << 11) | ((g >> 2) << 5) | (b >> 3)) as i32
}

/// The background of the player: rings of dots round the cover's middle that run off the screen. The dots stay where
/// they are. They shrink and fade away ring by ring from the outside in, then grow back from the middle out.
/// (radius, dots round a full ring, full diameter, brightness of 256) from the middle outwards
const LAYERS: [(i32, usize, i32, u32); 6] = [
    (46, 9, 16, 156),
    (78, 15, 16, 134),
    (110, 21, 15, 110),
    (142, 27, 13, 86),
    (174, 33, 12, 62),
    (206, 39, 10, 40),
];
/// the cover's middle, which everything here is centred on
const MID_Y: i32 = ART_Y as i32 + ART_PX / 2;

fn smooth(t: u32) -> u32 {
    t * t * (768 - 2 * t) / (256 * 256)
}

/// How much of ring `layer` is out at light `level` (0..=256): 0 nothing, 128 half size, 256 whole. The rings come
/// one after another from the middle outwards, so going down they leave from the outside in.
fn shown(layer: usize, level: u32) -> u32 {
    let part = (level * LAYERS.len() as u32).saturating_sub(layer as u32 * 256).min(256);
    part.div_ceil(128) * 128
}

/// The centre of the dot at angle `a` (a turn is 1024) on a circle of `r256` / 256 px.
fn on_ring(a: i32, r256: i32) -> (i32, i32) {
    // Bhaskara's sine, 4096 = 1: `sin` is off by up to half a percent, a whole pixel on the outer rings
    let fine = |p: i32| {
        let p = p.rem_euclid(1024);
        let h = p % 512;
        let n = h * (512 - h);
        let v = (16 * n as i64 * 4096 / (5 * 512 * 512 - 4 * n) as i64) as i32;
        if p < 512 { v } else { -v }
    };
    let q = |v: i32| (v * (r256 / 256) + 2048) >> 12;
    (SCREEN / 2 + q(fine(a + 256)), MID_Y + q(fine(a)))
}

/// All dots that show on the screen, in a fixed order: (ring, x, y, full diameter). The ones that would sit under
/// the play button or the arrows next to it are left out; the outer ones may run off the edge.
fn dots() -> impl Iterator<Item = (usize, i32, i32, i32)> {
    LAYERS.iter().enumerate().flat_map(|(layer, &(r, n, size, _))| {
        (0..n).filter_map(move |i| {
            // every other ring is turned by half a step
            let a = ((2 * i + layer % 2) * 512 / n) as i32 + 768;
            let (x, y) = on_ring(a, r * 256);
            let far = |cx: i32, cy: i32| (x - cx) * (x - cx) + (y - cy) * (y - cy);
            let c = SCREEN / 2;
            let seen = c + size / 2 - 2;
            // whole circles, under everything else; only what is off the screen is left out
            (far(c, c) <= seen * seen).then_some((layer, x, y, size))
        })
    })
}

/// What each dot was last coloured, and how big it was last made.
static mut DOT_COL: [u16; BLOBS] = [0; BLOBS];
static mut DOT_SIZE: [u8; BLOBS] = [0; BLOBS];

/// A position on the screen as an offset from its middle.
fn from_middle((x, y): (i32, i32)) -> (i16, i16) {
    ((x - SCREEN / 2) as i16, (y - SCREEN / 2) as i16)
}

/// `centre` at `weight` and `level` (both of 256), as RGB565.
fn glow_tint(centre: (u32, u32, u32), weight: u32, level: u32) -> u16 {
    // a little further from grey than the cover's average, so colours stay lively; white and grey stay as they are
    let top = centre.0.max(centre.1).max(centre.2);
    let f = |v: u32| top.saturating_sub((top - v) * 5 / 4) * weight / 256 * level / 256;
    to565(f(centre.0), f(centre.1), f(centre.2)) as u16
}

/// how long the player waits in the dark for the song's colours before it lights up with what it has
const GLOW_WAIT_MS: u32 = 700;
/// the light coming up, and going down before another song's colour comes up
const RISE_MS: u32 = 1_200;
const FALL_MS: u32 = 700;
/// colours closer than this (strongest channel, of 255) change in place, without dimming
const SAME_GLOW: u32 = 28;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Light {
    /// dark, until the colour is known (or the wait is over, at this time)
    Waiting(u32),
    /// coming up since this time
    Rising(u32),
    On,
    /// going down since this time, from this level
    Falling(u32, u32),
}

/// The player's background light: it rises out of the dark in the song's colour, then the tide starts.
pub struct Glow {
    pub light: Light,
    /// the colour on the screen
    centre: (u32, u32, u32),
    /// how much of the full light is on, 0..=256
    level: u32,
    /// since when the song on the player has had no colours (0: it has them)
    unknown_since: u32,
    /// when this light began waiting (the cover gets a few seconds to come first)
    pub born: u32,
    /// which song the rings on the screen came up for
    song: u32,
}

fn apart(a: (u32, u32, u32), b: (u32, u32, u32)) -> u32 {
    a.0.abs_diff(b.0).max(a.1.abs_diff(b.1)).max(a.2.abs_diff(b.2))
}

impl Glow {
    pub const fn new() -> Glow {
        Glow { light: Light::Waiting(0), centre: (0, 0, 0), level: 0, unknown_since: 0, born: 0, song: 0 }
    }

    /// The colour behind the cover's corners: black.
    pub fn corner_colour(&self) -> i32 {
        0
    }

    /// A new player page: dark.
    pub fn start(&mut self, now: u32) {
        *self = Glow::new();
        self.light = Light::Waiting(now.wrapping_add(GLOW_WAIT_MS));
        self.born = now;
    }

    /// One frame: the light follows the colours of the song on the player, and a new song takes the rings away and brings them back.
    pub fn frame(&mut self, b: &mut Batch, s: &Screen, m: &Model, now: u32, hold: bool) -> Result<(), LvError> {
        let wanted = glow_centre(m.quarters(m.now));
        let song = m.title(m.now).bytes().fold(1u32, |h, c| h.wrapping_mul(31).wrapping_add(c as u32));
        let next_song = song != self.song;
        // colours count once they are here, or once they have stayed away long enough
        let known = m.has_quarters(m.now) || {
            if self.unknown_since == 0 {
                self.unknown_since = now | 1;
            }
            now.wrapping_sub(self.unknown_since) >= GLOW_WAIT_MS
        };
        if m.has_quarters(m.now) {
            self.unknown_since = 0;
        }
        match self.light {
            Light::Waiting(until) => {
                if !hold && (m.has_quarters(m.now) || now.wrapping_sub(until) as i32 >= 0) {
                    self.centre = wanted;
                    self.song = song;
                    self.light = Light::Rising(now);
                    ring(b, s, m)?;
                }
                Ok(())
            }
            Light::Rising(since) => {
                // the right colour arrived while it was barely lit: switch to it unseen
                if known && self.centre != wanted && (self.level < 40 || apart(self.centre, wanted) < SAME_GLOW) {
                    self.centre = wanted;
                    ring(b, s, m)?;
                }
                if next_song || (known && apart(self.centre, wanted) >= SAME_GLOW) {
                    self.light = Light::Falling(now, self.level);
                    return Ok(());
                }
                self.level = (now.wrapping_sub(since).min(RISE_MS) * 256 / RISE_MS).max(self.level.min(256));
                paint_glow(b, s, self.centre, self.level)?;
                if self.level >= 256 {
                    self.light = Light::On;
                }
                Ok(())
            }
            Light::Falling(since, from) => {
                let gone = now.wrapping_sub(since).min(FALL_MS);
                self.level = from * (FALL_MS - gone) / FALL_MS;
                paint_glow(b, s, self.centre, self.level)?;
                if self.level == 0 {
                    self.born = now;
                    self.light = Light::Waiting(now.wrapping_add(GLOW_WAIT_MS));
                }
                Ok(())
            }
            Light::On => {
                if next_song || (known && apart(self.centre, wanted) >= SAME_GLOW) {
                    self.light = Light::Falling(now, 256);
                } else if known && self.centre != wanted {
                    self.centre = wanted;
                    paint_glow(b, s, wanted, 256)?;
                    ring(b, s, m)?;
                }
                Ok(())
            }
        }
    }
}

/// Sizes and colours the dots for the light at `level` (0..=256) of `centre`. Only what changed is sent, which is a
/// ring or two at a time.
fn paint_glow(b: &mut Batch, s: &Screen, centre: (u32, u32, u32), level: u32) -> Result<(), LvError> {
    let col = unsafe { &mut *(&raw mut DOT_COL) };
    let sizes = unsafe { &mut *(&raw mut DOT_SIZE) };
    for (k, (layer, _, _, size)) in dots().enumerate() {
        let part = shown(layer, level);
        if part > 0 {
            let new = if part < 256 { size - 2 * (size / 4) } else { size } as u8;
            if new != sizes[k] {
                b.size(s.blobs[k], new as i32, new as i32)?;
                sizes[k] = new;
            }
        }
        let c = glow_tint(centre, if part > 0 { LAYERS[layer].3 } else { 0 }, 256);
        if c != col[k] {
            b.style(s.blobs[k], Prop::BgColor, 0, c as i32)?;
            col[k] = c;
        }
    }
    Ok(())
}

/// 8-bit channels to RGB565, to the nearest step (cutting the low bits off pulled dim blues towards teal and grey).
fn to565(r: u32, g: u32, b: u32) -> i32 {
    let q = |v: u32, top: u32| (v.min(255) * top + 127) / 255;
    ((q(r, 31) << 11) | (q(g, 63) << 5) | q(b, 31)) as i32
}

/// The glow's centre colour as RGB565.
pub fn glow_565(q: [u16; 4]) -> u16 {
    let (r, g, b) = glow_centre(q);
    rgb8(r, g, b) as u16
}

/// One glow: its quarter of the cover, pushed to a clear colour and bright.
#[allow(dead_code)]
pub fn glow(c: u16) -> i32 {
    shade(vivid(c), 215)
}

/// The finished part of the ring.
pub fn ring_colour(c: u16) -> i32 {
    lighten(c, 190)
}

/// The rest of the ring: a little lighter than the background.
pub fn track_colour(c: u16) -> i32 {
    lighten(shade(c, 150) as u16, 40)
}

// ---- the player ------------------------------------------------------------------------------------------------

/// A rounded solid bar that cannot be pressed (icons are made of these; a press goes to the button under them).
fn bar_color(
    b: &mut Batch, flush: Flush, parent: Obj, w: i32, h: i32, x: i16, radius: i32, color: i32,
) -> Result<Obj, LvError> {
    room(b, flush)?;
    let o = b.create(Class::Obj, parent)?;
    b.size(o, w, h)?;
    b.align(o, Align::Center, x, 0)?;
    b.style(o, Prop::Radius, 0, radius)?;
    b.style(o, Prop::BgColor, 0, color)?;
    b.style(o, Prop::BgOpa, 0, 255)?;
    b.style(o, Prop::BorderWidth, 0, 0)?;
    b.flags(o, &[], &[Flag::Clickable, Flag::Scrollable])?;
    note(o, 0);
    Ok(o)
}

fn bar(b: &mut Batch, flush: Flush, parent: Obj, w: i32, h: i32, x: i16, radius: i32) -> Result<Obj, LvError> {
    bar_color(b, flush, parent, w, h, x, radius, WHITE)
}

/// A triangle made of `n` bars `step` px apart: `tall_first` = the tallest bar is the first (it points right).
#[allow(clippy::too_many_arguments)]
fn wedge_color(
    b: &mut Batch, flush: Flush, parent: Obj, n: usize, step: i32, w: i32, full: i32, x0: i32, dir: i32,
    tall_first: bool, color: i32, out: &mut [Obj],
) -> Result<(), LvError> {
    for i in 0..n {
        let k = if tall_first { n - i } else { i + 1 } as i32;
        let h = (full * k / n as i32).max(4);
        out[i] = bar_color(b, flush, parent, w, h, (x0 + dir * step * i as i32) as i16, 2, color)?;
    }
    Ok(())
}

#[allow(dead_code)]
fn wedge(
    b: &mut Batch, flush: Flush, parent: Obj, n: usize, step: i32, w: i32, full: i32, x0: i32, dir: i32,
    tall_first: bool, out: &mut [Obj],
) -> Result<(), LvError> {
    wedge_color(b, flush, parent, n, step, w, full, x0, dir, tall_first, WHITE, out)
}

/// An arrow: a rounded shaft and a smooth head. `dir` -1 points left (Back), 1 right. `scale` 1 = the large home
/// icon, 0 = the regular back arrow.
fn arrow_shape(b: &mut Batch, flush: Flush, parent: Obj, x: i16, dir: i16, color: i32, scale: i32) -> Result<(), LvError> {
    let (len, thick, head) = if scale > 0 { (44, 10, 34) } else { (30, 7, 26) };
    // the whole arrow is `len` wide and centred on x: head at one end, shaft running into it
    let tip = x + dir * (len / 2) as i16;
    let shaft_w = len - head / 2;
    let shaft_x = x - dir * (head / 4) as i16;
    bar_color(b, flush, parent, shaft_w, thick, shaft_x, thick / 2, color)?;
    // a 76-degree slice pointing along dir
    sector(b, flush, parent, head, tip, 0, if dir < 0 { 322 } else { 142 }, 76, color)?;
    Ok(())
}

fn arrow_color(b: &mut Batch, flush: Flush, parent: Obj, x: i16, color: i32) -> Result<(), LvError> {
    arrow_shape(b, flush, parent, x, -1, color, 0)
}

#[allow(dead_code)]
fn arrow(b: &mut Batch, flush: Flush, parent: Obj, x: i16) -> Result<(), LvError> {
    arrow_color(b, flush, parent, x, WHITE)
}

/// The heart: a square turned 45 degrees with a round lobe on each of its two upper edges. With the square's side
/// `H` the lobes are `H` wide circles centred on the midpoints of those edges (x = +-H / (2 sqrt 2), 1.06 H above the
/// point), so every edge meets its lobe smoothly and the dip between them is a clean notch. The point is a 90-degree
/// slice of radius `H` (all antialiased). Returns the three shapes so their colour can change with the saved state.
fn heart_shape(b: &mut Batch, flush: Flush, parent: Obj, color: i32) -> Result<[Obj; 3], LvError> {
    const H: i32 = 26;
    const LOBE_X: i16 = 9; // H / (2 sqrt 2) = 9.2
    const LOBE_Y: i16 = -8; // tip (20) - 1.06 H = -7.6
    const TIP_Y: i16 = 20;
    room(b, flush)?;
    let mut parts = [ROOT; 3];
    for (i, x) in [-LOBE_X, LOBE_X].into_iter().enumerate() {
        let o = b.create(Class::Obj, parent)?;
        b.size(o, H, H)?;
        b.align(o, Align::Center, x, LOBE_Y)?;
        b.style(o, Prop::Radius, 0, CIRCLE)?;
        b.style(o, Prop::BgColor, 0, color)?;
        b.style(o, Prop::BgOpa, 0, 255)?;
        b.style(o, Prop::BorderWidth, 0, 0)?;
        b.flags(o, &[], &[Flag::Clickable, Flag::Scrollable])?;
        parts[i] = o;
    }
    // the point: a 90-degree slice from (0, TIP_Y) opening upwards, its edges running into both lobes
    parts[2] = sector(b, flush, parent, H, 0, TIP_Y, 225, 90, color)?;
    Ok(parts)
}

/// A visible circular back button (no longer on the player: long press goes back there).
#[allow(dead_code)]
fn back_circle(b: &mut Batch, flush: Flush, parent: Obj, x: i16, y: i16) -> Result<Obj, LvError> {
    let k = b.create(Class::Btn, parent)?;
    b.size(k, VOL, VOL)?;
    b.align(k, Align::Center, x, y)?;
    b.style(k, Prop::Radius, 0, CIRCLE)?;
    // Keep a full-size invisible hit target; only the white arrow itself is visible.
    b.style(k, Prop::BgColor, 0, LETTER_BG)?;
    b.style(k, Prop::BgOpa, 0, 0)?;
    b.style(k, Prop::BgColor, stock::PRESSED, ROW_PRESSED)?;
    b.style(k, Prop::BgOpa, stock::PRESSED, 0)?;
    b.style(k, Prop::BorderWidth, 0, 0)?;
    b.events(k, &[Ev::Clicked])?;
    arrow(b, flush, k, 0)?;
    Ok(k)
}

/// A round, see-through white button (the play / prev / next hit area); pressing lights it.
fn button(b: &mut Batch, parent: Obj, size: i32, opa: i32, x: i16, y: i16) -> Result<Obj, LvError> {
    let btn = b.create(Class::Btn, parent)?;
    b.size(btn, size, size)?;
    b.align(btn, Align::Center, x, y)?;
    b.style(btn, Prop::Radius, 0, CIRCLE)?;
    b.style(btn, Prop::BgColor, 0, WHITE)?;
    b.style(btn, Prop::BgOpa, 0, opa)?;
    b.style(btn, Prop::BgColor, stock::PRESSED, WHITE)?;
    b.style(btn, Prop::BgOpa, stock::PRESSED, 90)?;
    b.style(btn, Prop::BorderWidth, 0, 0)?;
    // a long press anywhere on the player goes back, the buttons included
    b.events(btn, &[Ev::Clicked, Ev::LongPressed])?;
    Ok(btn)
}

/// "HH:MM".
pub fn clock_text(hour: u8, minute: u8, buf: &mut [u8; 5]) -> &str {
    *buf = [b'0' + hour / 10 % 10, b'0' + hour % 10, b':', b'0' + minute / 10 % 10, b'0' + minute % 10];
    core::str::from_utf8(buf).unwrap_or("")
}

/// The player: the cover's tint, the clock, the song, the artist, prev / play / next and the ring.
pub fn player(b: &mut Batch, flush: Flush, m: &Model, clock: &str, page_mode: bool, with_art: bool) -> Result<Screen, LvError> {
    let ring_c = glow_565(m.quarters(m.now));
    let acc = accent(glow_centre(m.quarters(m.now)));
    room(b, flush)?;
    let page = b.create(Class::Obj, ROOT)?;
    b.size(page, SCREEN, SCREEN)?;
    for p in [Prop::PadTop, Prop::PadBottom, Prop::PadLeft, Prop::PadRight, Prop::BorderWidth, Prop::Radius] {
        b.style(page, p, 0, 0)?;
    }
    b.style(page, Prop::BgColor, 0, 0)?;
    b.style(page, Prop::BgOpa, 0, 255)?;
    // Built hidden and shown by one last command: the watch draws between batches, so a visible page would appear
    // piece by piece (glow, then buttons, then ring).
    b.flags(page, &[Flag::Hidden], &[Flag::Scrollable])?;
    // the crown comes to the app as CROWN events (the volume); the page does not scroll
    b.knob(page)?;
    let mut s = Screen { kind: Kind::Player, page, ..EMPTY };
    unsafe { *(&raw mut DOT_COL) = [0; BLOBS] };
    // all dark: `Glow` brings the light up
    for (k, (_, x, y, size)) in dots().enumerate() {
        room(b, flush)?;
        let o = b.create(Class::Obj, page)?;
        b.size(o, size, size)?;
        let p = from_middle((x, y));
        b.align(o, Align::Center, p.0, p.1)?;
        b.style(o, Prop::Radius, 0, CIRCLE)?;
        b.style(o, Prop::BgColor, 0, 0)?;
        b.style(o, Prop::BgOpa, 0, 255)?;
        b.style(o, Prop::BorderWidth, 0, 0)?;
        b.flags(o, &[], &[Flag::Clickable, Flag::Scrollable])?;
        s.blobs[k] = o;
        unsafe { (*(&raw mut DOT_SIZE))[k] = size as u8 };
    }

    // double-tap halves: invisible, behind every control, so the buttons keep working exactly as before
    let _ = clock; // the clock is no longer shown on the player (it pushed the song down)
    room(b, flush)?;
    for (i, x) in [-(SCREEN / 4) as i16, (SCREEN / 4) as i16].into_iter().enumerate() {
        let z = b.create(Class::Obj, page)?;
        b.size(z, SCREEN / 2, SCREEN)?;
        b.align(z, Align::Center, x, 0)?;
        b.style(z, Prop::BgOpa, 0, 0)?;
        b.style(z, Prop::BorderWidth, 0, 0)?;
        b.style(z, Prop::Radius, 0, 0)?;
        b.flags(z, &[], &[Flag::Scrollable])?;
        b.events(z, &[Ev::Clicked, Ev::LongPressed])?;
        if i == 0 { s.seek_left = z } else { s.seek_right = z }
    }

    // the cover's place: a faint rounded square while it loads; a double tap on it saves the song
    room(b, flush)?;
    let z = b.create(Class::Obj, page)?;
    b.size(z, ART_PX, ART_PX)?;
    b.align(z, Align::TopMid, 0, ART_Y)?;
    b.style(z, Prop::Radius, 0, 14)?;
    b.style(z, Prop::BgColor, 0, WHITE)?;
    b.style(z, Prop::BgOpa, 0, if with_art { 28 } else { 0 })?;
    for p in [Prop::PadTop, Prop::PadBottom, Prop::PadLeft, Prop::PadRight, Prop::BorderWidth] {
        b.style(z, p, 0, 0)?;
    }
    b.flags(z, &[], &[Flag::Scrollable])?;
    b.events(z, &[Ev::Clicked, Ev::LongPressed])?;
    s.art_zone = z;

    // the song (and, while the volume is on, "Vol 65%" in its place)
    room(b, flush)?;
    let v = b.create(Class::Label, page)?;
    b.size(v, 160, 30)?;
    b.style(v, Prop::TextFont, 0, F24 as i32)?;
    b.style(v, Prop::TextAlign, 0, 2)?;
    let mut vbuf = [0u8; 8];
    b.text(v, volume_text(m.level, &mut vbuf))?;
    b.align(v, Align::TopMid, 0, P_TITLE_Y + 4)?;
    b.flags(v, &[Flag::Hidden], &[])?;
    s.vol_label = v;
    let title_y = P_TITLE_Y;
    let t = b.create(Class::Label, page)?;
    // 250 wide: the playlist and repeat buttons sit 140 px from the middle, and the name rolls inside this box
    b.size(t, 250, 40)?;
    b.long_mode(t, LongMode::ScrollCircular)?;
    b.style(t, Prop::TextAlign, 0, 2)?;
    b.text(t, m.title(m.now))?;
    b.align(t, Align::TopMid, 0, title_y)?;
    s.title = t;
    room(b, flush)?;
    let ar = b.create(Class::Label, page)?;
    b.size(ar, 260, 30)?;
    b.long_mode(ar, LongMode::ScrollCircular)?;
    b.style(ar, Prop::TextFont, 0, F24 as i32)?;
    b.style(ar, Prop::TextColor, 0, WHITE)?;
    b.style(ar, Prop::TextAlign, 0, 2)?;
    b.text(ar, m.artist(m.now))?;
    b.align(ar, Align::TopMid, 0, P_ARTIST_Y)?;
    s.artist = ar;

    // the ring first, so the button lies on top of it and touches it
    room(b, flush)?;
    let arc = b.create(Class::Arc, page)?;
    b.size(arc, RING, RING)?;
    b.align(arc, Align::Center, 0, 0)?;
    // the loader draws the clock over the top middle (centred, 72 px wide): the ring starts just right of it and
    // its end stops just left of it, so the two never share space; 0..100 is spread over what is left
    b.angles(arc, 0, (360 - 2 * RING_GAP) as u16, (270 + RING_GAP) as u16)?;
    b.value(arc, 0, false)?;
    for (part, rounded) in [(0, 0), (stock::INDICATOR, 1)] {
        b.style(arc, Prop::ArcWidth, part, RING_W)?;
        b.style(arc, Prop::ArcRounded, part, rounded)?;
        // no grey track (part 0): only how far you are shows
        b.style(arc, Prop::ArcOpa, part, if part == 0 { 0 } else { 255 })?;
    }
    b.style(arc, Prop::ArcColor, 0, track_colour(ring_c))?;
    b.style(arc, Prop::ArcColor, stock::INDICATOR, acc)?;
    b.flags(arc, &[], &[Flag::Clickable, Flag::Scrollable])?;
    s.arc = arc;
    unsafe {
        *(&raw mut VOL_ON) = false;
        *(&raw mut SONG_PERMILLE) = 0;
        *(&raw mut SONG_ACCENT) = acc;
    }

    // play / pause
    room(b, flush)?;
    let play = button(b, page, PLAY, 38, 0, P_CY)?;
    s.play = play;
    for (i, x) in [-16i16, 16].into_iter().enumerate() {
        s.pause_bars[i] = bar_color(b, flush, play, 14, 52, x, 5, acc)?;
    }
    // the play triangle with smooth rounded corners (its shape is already a little right of the middle, where the eye puts it)
    round_play(b, flush, play, &BIG_PLAY, 0, 0, acc, &mut s.play_bars)?;

    // previous / next: a bar and a triangle each
    room(b, flush)?;
    s.prev = button(b, page, SIDE, 0, -SIDE_X, P_CY)?;
    s.icons[0] = (bar_color(b, flush, s.prev, 6, 30, -14, 3, acc)?, false);
    s.icons[1] = (triangle(b, flush, s.prev, 30, 3, -1, acc)?, true);
    room(b, flush)?;
    s.next = button(b, page, SIDE, 0, SIDE_X, P_CY)?;
    s.icons[2] = (bar_color(b, flush, s.next, 6, 30, 14, 3, acc)?, false);
    s.icons[3] = (triangle(b, flush, s.next, 30, -3, 1, acc)?, true);

    // volume: a speaker (a box, a stepped cone, two sound waves) on a round button under the ring
    room(b, flush)?;
    let _ = (page_mode, VOL_Y);
    let vol = button(b, page, VOL, 0, 0, P_VOL_Y)?;
    s.vol = vol;
    // speaker: a rounded box and a smooth cone (one antialiased slice opening to the right)
    s.icons[4] = (bar_color(b, flush, vol, 10, 16, -17, 3, acc)?, false);
    s.icons[5] = (sector(b, flush, vol, 24, -20, 0, 312, 96, acc)?, true);
    for (i, (size, w)) in [(26, 4), (42, 4)].into_iter().enumerate() {
        room(b, flush)?;
        let a = b.create(Class::Arc, vol)?;
        b.size(a, size, size)?;
        b.align(a, Align::Center, 3, 0)?;
        b.angles(a, 0, 100, 310)?;
        b.value(a, 0, false)?;
        b.style(a, Prop::ArcWidth, 0, w)?;
        b.style(a, Prop::ArcRounded, 0, 1)?;
        b.style(a, Prop::ArcColor, 0, acc)?;
        b.style(a, Prop::ArcOpa, 0, 255)?;
        b.style(a, Prop::ArcOpa, stock::INDICATOR, 0)?;
        b.style(a, Prop::BgOpa, stock::KNOB, 0)?;
        b.flags(a, &[], &[Flag::Clickable, Flag::Scrollable])?;
        s.wave[i] = a;
    }

    // the heart that flashes in place of play / pause after a double tap on the cover
    room(b, flush)?;
    s.flash = heart_shape(b, flush, play, HEART_ON)?;
    for &o in &s.flash {
        b.flags(o, &[Flag::Hidden], &[])?;
    }

    extras(b, flush, page, &mut s, acc)?;
    room(b, flush)?;
    show_state(b, &s, m.playing)?;
    show_volume(b, &s, false, m.level, m.muted)?;
    b.flags(page, &[], &[Flag::Hidden])?; // everything is in place: show the player at once
    Ok(s)
}

/// The ring shows the volume (in white) instead of the song while this is on.
static mut VOL_ON: bool = false;
/// the song's place and the accent colour, to put back afterwards
static mut SONG_PERMILLE: i32 = 0;
static mut SONG_ACCENT: i32 = 0;

/// The volume button: lit, with "Vol 65%" in place of the clock, while the crown changes the volume; otherwise dark and
/// the clock. The sound wave of the speaker is off at volume 0 and when muted.
pub fn show_volume(b: &mut Batch, s: &Screen, on: bool, level: u8, muted: bool) -> Result<(), LvError> {
    let mut buf = [0u8; 8];
    b.text(s.vol_label, volume_text(level, &mut buf))?;
    if on {
        b.flags(s.title, &[Flag::Hidden], &[])?;
        b.flags(s.vol_label, &[], &[Flag::Hidden])?;
    } else {
        b.flags(s.vol_label, &[Flag::Hidden], &[])?;
        b.flags(s.title, &[], &[Flag::Hidden])?;
    }
    b.style(s.vol, Prop::BgOpa, 0, if on { 70 } else { 0 })?;
    let was = unsafe { *(&raw const VOL_ON) };
    unsafe { *(&raw mut VOL_ON) = on };
    if on {
        if !was {
            b.style(s.arc, Prop::ArcColor, stock::INDICATOR, WHITE)?;
        }
        draw_arc(b, s, if muted { 0 } else { level as i32 * 10 })?;
    } else if was {
        b.style(s.arc, Prop::ArcColor, stock::INDICATOR, unsafe { *(&raw const SONG_ACCENT) })?;
        draw_arc(b, s, unsafe { *(&raw const SONG_PERMILLE) })?;
    }
    // a soft level shows only the inner wave, no sound (0 or muted) none
    let silent = muted || level == 0;
    for (i, &w) in s.wave.iter().enumerate() {
        let show = !silent && (i == 0 || level >= 50);
        if show { b.flags(w, &[], &[Flag::Hidden])? } else { b.flags(w, &[Flag::Hidden], &[])? }
    }
    Ok(())
}

/// The pause bars while it plays, the play triangle while it is paused.
fn show_state(b: &mut Batch, s: &Screen, playing: bool) -> Result<(), LvError> {
    for &o in s.pause_bars.iter().filter(|o| **o != ROOT) {
        if playing { b.flags(o, &[], &[Flag::Hidden])? } else { b.flags(o, &[Flag::Hidden], &[])? }
    }
    for &o in s.play_bars.iter().filter(|o| **o != ROOT) {
        if playing { b.flags(o, &[Flag::Hidden], &[])? } else { b.flags(o, &[], &[Flag::Hidden])? }
    }
    Ok(())
}

/// The controls' colour: the song's hue at full brightness, 30 % towards white, so it matches the cover and still
/// stands out from the darker background behind the buttons.
pub fn accent(c: (u32, u32, u32)) -> i32 {
    let top = c.0.max(c.1).max(c.2).max(1);
    let f = |v: u32| {
        let full = v * 255 / top;
        full + (255 - full) * 77 / 256
    };
    to565(f(c.0), f(c.1), f(c.2))
}

/// Gives the buttons' shapes and the progress ring the accent colour.
fn tint(b: &mut Batch, flush: Flush, s: &Screen, c: i32) -> Result<(), LvError> {
    room(b, flush)?;
    unsafe { *(&raw mut SONG_ACCENT) = c };
    if !unsafe { *(&raw const VOL_ON) } {
        b.style(s.arc, Prop::ArcColor, stock::INDICATOR, c)?;
    }
    for &(o, arc) in s.icons.iter().filter(|i| i.0 != ROOT) {
        b.style(o, if arc { Prop::ArcColor } else { Prop::BgColor }, 0, c)?;
    }
    for &o in s.wave.iter().filter(|o| **o != ROOT) {
        b.style(o, Prop::ArcColor, 0, c)?;
    }
    for &(o, kind) in s.extra.iter().filter(|e| e.0 != ROOT) {
        room(b, flush)?;
        b.style(o, [Prop::BgColor, Prop::BorderColor, Prop::ArcColor][kind as usize], 0, c)?;
    }
    if s.repeat != ROOT {
        b.style(s.repeat, Prop::BgColor, 0, c)?;
    }
    room(b, flush)?;
    for &o in s.pause_bars.iter().chain(s.play_bars.iter()).filter(|o| **o != ROOT) {
        room(b, flush)?;
        b.style(o, Prop::BgColor, 0, c)?;
    }
    Ok(())
}

/// The ring takes the colour of the song's cover.
fn ring(b: &mut Batch, s: &Screen, m: &Model) -> Result<(), LvError> {
    // at most 40 short commands: they fit the batch of this frame
    tint(b, &mut |_| Ok(()), s, accent(glow_centre(m.quarters(m.now))))
}

/// The song, the artist and play or pause follow the model (the tint follows in `Glow::frame`).
pub fn show_now(b: &mut Batch, s: &Screen, m: &Model) -> Result<(), LvError> {
    b.text(s.title, m.title(m.now))?;
    if s.artist != ROOT {
        b.text(s.artist, m.artist(m.now))?;
    }
    show_state(b, s, m.playing)
}

/// The ring: how much of the song is done, 0..=100.
/// The ring's length in degrees for `permille` (0..=1000) of the song. An arc's value only has 100 steps, so the ring
/// is moved by its end angle instead, which has a step of one degree (3.3 times finer).
pub fn ring_degrees(permille: i32) -> i32 {
    permille.clamp(0, 1000) * (360 - 2 * RING_GAP) / 1000
}

pub fn show_progress(b: &mut Batch, s: &Screen, permille: i32) -> Result<(), LvError> {
    unsafe { *(&raw mut SONG_PERMILLE) = permille };
    if unsafe { *(&raw const VOL_ON) } {
        return Ok(());
    }
    draw_arc(b, s, permille)
}

fn draw_arc(b: &mut Batch, s: &Screen, permille: i32) -> Result<(), LvError> {
    let deg = ring_degrees(permille);
    if deg == 0 {
        return b.value(s.arc, 0, false);
    }
    b.angles(s.arc, 0, deg as u16, (270 + RING_GAP) as u16)?;
    b.value(s.arc, 100, false)
}

pub fn show_clock(b: &mut Batch, s: &Screen, text: &str) -> Result<(), LvError> {
    if s.clock == ROOT { return Ok(()); } // the player has no clock any more
    b.text(s.clock, text)
}

/// The cover picture on the player (it replaces the one on show), its corners rounded by four quarter rings in `colour`
/// (the glow's colour behind them).
pub fn show_art(b: &mut Batch, flush: Flush, s: &mut Screen, px: &'static [u16], w: usize, h: usize, colour: i32) -> Result<(), LvError> {
    if s.art_zone == ROOT {
        return Ok(());
    }
    hide_art(b, s)?;
    room(b, flush)?;
    // the place takes the picture's shape, in the middle of the square it would have had
    b.size(s.art_zone, w as i32, h as i32)?;
    b.align(s.art_zone, Align::TopMid, 0, ART_Y + ((ART_PX - h as i32) / 2) as i16)?;
    let img = b.image(s.art_zone)?;
    b.set_image(img, px, w as u16, h as u16)?;
    b.align(img, Align::Center, 0, 0)?;
    b.flags(img, &[], &[Flag::Clickable, Flag::Scrollable])?;
    s.art_img = img;
    s.art_corner_col = colour;
    let (cx, cy) = ((w as i32 / 2 - THUMB_R) as i16, (h as i32 / 2 - THUMB_R) as i16);
    for (k, &(x, y, from)) in [(-cx, -cy, 180), (cx, -cy, 270), (cx, cy, 0), (-cx, cy, 90)].iter().enumerate() {
        let a = sector(b, flush, s.art_zone, THUMB_R + THUMB_RING, x, y, from, 90, colour)?;
        room(b, flush)?;
        b.style(a, Prop::ArcWidth, 0, THUMB_RING)?;
        s.art_corners[k] = a;
    }
    Ok(())
}

/// The glow behind the player's cover changed colour: the cover's corners take it too (only when it differs).
pub fn art_corners_follow(b: &mut Batch, s: &mut Screen, colour: i32) -> Result<(), LvError> {
    if s.art_corner_col == colour {
        return Ok(());
    }
    for o in s.art_corners.iter().filter(|o| **o != ROOT) {
        b.style(*o, Prop::ArcColor, 0, colour)?;
    }
    s.art_corner_col = colour;
    Ok(())
}

/// Takes the cover picture off the player (its pixels are about to change).
pub fn hide_art(b: &mut Batch, s: &mut Screen) -> Result<(), LvError> {
    if s.art_img != ROOT {
        b.del(s.art_img)?;
        s.art_img = ROOT;
        // the place goes back to the square it is while no picture is on show
        b.size(s.art_zone, ART_PX, ART_PX)?;
        b.align(s.art_zone, Align::TopMid, 0, ART_Y)?;
    }
    for o in s.art_corners.iter_mut().filter(|o| **o != ROOT) {
        b.del(*o)?;
        *o = ROOT;
    }
    Ok(())
}

/// The heart in place of play / pause for a moment (red: saved, grey: taken off the saved songs), or play / pause back.
pub fn flash_heart(b: &mut Batch, s: &Screen, on: bool, saved: bool, playing: bool) -> Result<(), LvError> {
    if s.flash[0] == ROOT {
        return Ok(());
    }
    if on {
        for &o in s.pause_bars.iter().chain(s.play_bars.iter()).filter(|o| **o != ROOT) {
            b.flags(o, &[Flag::Hidden], &[])?;
        }
        let c = if saved { HEART_ON } else { HEART_OFF };
        for &o in &s.flash {
            b.style(o, Prop::BgColor, 0, c)?;
            b.style(o, Prop::ArcColor, 0, c)?;
            b.flags(o, &[], &[Flag::Hidden])?;
        }
        Ok(())
    } else {
        for &o in &s.flash {
            b.flags(o, &[Flag::Hidden], &[])?;
        }
        show_state(b, s, playing)
    }
}

/// The heart: red when the song is saved, grey when not, hidden when the phone has no saved songs (older app).
pub fn show_liked(b: &mut Batch, s: &Screen, liked: u8) -> Result<(), LvError> {
    if s.heart == ROOT { return Ok(()); }
    if liked == LIKED_UNKNOWN {
        return b.flags(s.heart, &[Flag::Hidden], &[]);
    }
    b.flags(s.heart, &[], &[Flag::Hidden])?;
    let c = if liked == LIKED_YES { HEART_ON } else { HEART_OFF };
    for &o in &s.heart_parts {
        if o == ROOT { continue; }
        // the lobes are plain objects (background), the point is an arc
        b.style(o, Prop::BgColor, 0, c)?;
        b.style(o, Prop::ArcColor, 0, c)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::boxed::Box;
    use wp2_core::lvcmd::{self, Table};

    struct Loader {
        t: Table,
        live_max: usize,
    }

    impl Loader {
        fn flush(&mut self, b: &mut Batch) -> Result<(), LvError> {
            if b.bytes().is_empty() {
                return Ok(());
            }
            assert_eq!(lvcmd::validate(b.bytes(), &self.t, 0b1111), Ok(()));
            for r in lvcmd::records(b.bytes()) {
                lvcmd::apply(&mut self.t, &r.unwrap());
            }
            let live = (1..=192u16).filter(|&h| self.t.class(h).is_some()).count();
            self.live_max = self.live_max.max(live);
            b.clear();
            Ok(())
        }
    }

    fn full_model(n: usize) -> Model {
        let mut m = Model::new();
        m.count = n as u8;
        for (i, t) in m.tracks.iter_mut().enumerate().take(n) {
            let title = std::format!("Song number {i} with a long title");
            let artist = "Some Artist & Friends";
            t.title[..title.len().min(40)].copy_from_slice(&title.as_bytes()[..title.len().min(40)]);
            t.tlen = title.len().min(40) as u8;
            t.artist[..artist.len()].copy_from_slice(artist.as_bytes());
            t.alen = artist.len() as u8;
            t.c1 = 0x7BEF;
            t.q = [0xF800, 0x07E0, 0x001F, 0xFFFF];
            t.has_q = i % 2 == 0;
        }
        m.now = 1;
        m.playing = true;
        m.dur = 200;
        m.pos = 20;
        m
    }

    /// How much the player costs to send (bytes the watch must create before it can show it).
    #[test]
    fn player_stays_light_and_is_shown_last() {
        let mut b = Batch::with_buf(Box::leak(Box::new([0; BUF])));
        let mut l = Loader { t: Table::new(), live_max: 0 };
        let m = full_model(10);
        theme(&mut b).unwrap();
        l.flush(&mut b).unwrap();
        let (mut batches, mut bytes) = (0usize, 0usize);
        let mut count = |b: &mut Batch| {
            batches += 1;
            bytes += b.bytes().len();
            l.flush(b)
        };
        let _s = player(&mut b, &mut count, &m, "11:34", false, true).unwrap();
        bytes += b.bytes().len();
        batches += 1;
        // The player is hidden until its last record, so these are the cost of one reveal: keep it from growing.
        // (15_500 until the round arrows and playlist icon: six more objects, about 500 bytes.)
        // (19_000 for the round field of background dots, about 100 small objects.)
        assert!(bytes < 19_000, "the player sends {bytes} bytes in {batches} batches");
    }

    #[test]
    fn another_list_keeps_the_tabs() {
        let mut b = Batch::with_buf(Box::leak(Box::new([0; BUF])));
        let mut l = Loader { t: Table::new(), live_max: 0 };
        let mut m = full_model(50);
        m.mode = MODE_MUSIC;
        theme(&mut b).unwrap();
        let mut s = menu(&mut b, &mut |b| l.flush(b), &m, false, 0).unwrap();
        l.flush(&mut b).unwrap();
        let tabs = s.tabs;
        for round in 0..4 {
            m.count = if round % 2 == 0 { 3 } else { 50 };
            assert!(keeps_tabs(&s, &m));
            let old = s;
            s = menu_over(&mut b, &mut |b| l.flush(b), &m, false, 0, Some(&old)).unwrap();
            l.flush(&mut b).unwrap(); // the loader model refuses stale or unknown handles
            assert_eq!(s.page, old.page);
            assert!(s.tabs == tabs);
        }
        leave(&mut b, &s).unwrap();
        l.flush(&mut b).unwrap();
    }

    #[test]
    fn every_screen_validates_and_leaving_frees_it() {
        let mut f = Batch::with_buf(Box::leak(Box::new([0; BUF])));
        fonts(&mut f).unwrap();
        assert_eq!(lvcmd::validate(f.bytes(), &Table::new(), 0), Ok(()));
        let mut b = Batch::with_buf(Box::leak(Box::new([0; BUF])));
        let mut l = Loader { t: Table::new(), live_max: 0 };
        let mut m = full_model(50);
        theme(&mut b).unwrap();
        let mut s = wait(&mut b, &mut |b| l.flush(b), MODE_MUSIC, false, false, 0x03, false).unwrap();
        l.flush(&mut b).unwrap();
        let first = s.page;
        for round in 0..2 {
            leave(&mut b, &s).unwrap();
            s = menu(&mut b, &mut |b| l.flush(b), &m, round == 1, 0).unwrap();
            l.flush(&mut b).unwrap();
            assert_eq!(s.page, first, "the menu reuses the freed handles (round {round})");
            assert_eq!(s.back, ROOT);
            
            l.flush(&mut b).unwrap();
            leave(&mut b, &s).unwrap();
            s = player(&mut b, &mut |b| l.flush(b), &m, "11:34", round == 1, true).unwrap();
            assert_eq!(s.back, ROOT, "the player has no back arrow: long press goes back");
            assert!(s.art_zone != ROOT && s.flash[0] != ROOT && s.seek_left != ROOT && s.seek_right != ROOT);
            for liked in [LIKED_YES, LIKED_NO, LIKED_UNKNOWN] {
                show_liked(&mut b, &s, liked).unwrap();
            }
            l.flush(&mut b).unwrap();
            m.playing = !m.playing;
            show_now(&mut b, &s, &m).unwrap();
            show_progress(&mut b, &s, 330).unwrap();
            show_clock(&mut b, &s, "11:35").unwrap();
            show_volume(&mut b, &s, true, 65, false).unwrap();
            show_volume(&mut b, &s, false, 0, true).unwrap();
            l.flush(&mut b).unwrap();
        }
        std::println!("most live objects: {}", l.live_max);
        assert!(l.live_max < 192);
    }

    #[test]
    fn square_and_wide_pictures_validate_and_come_off() {
        let mut b = Batch::with_buf(Box::leak(Box::new([0; BUF])));
        let mut l = Loader { t: Table::new(), live_max: 0 };
        let m = full_model(50);
        theme(&mut b).unwrap();
        let mut s = menu(&mut b, &mut |b| l.flush(b), &m, false, 0).unwrap();
        l.flush(&mut b).unwrap();
        let mut t = thumb::Thumbs::new();
        // the most squares a 50 song list allows, in a square and then a 16:9 picture
        let n = thumb::budget(50);
        for (idx, edge) in [(0u8, thumb::EDGE), (1u8, thumb::WIDE)] {
            t.begin(idx);
            for start in 0..n {
                let msg = [b'I', idx, edge, start as u8, 0, 1, n as u8, (start % 40) as u8, (start % 30) as u8, 4, 4, 1, 0];
                t.apply(&msg);
            }
            show_pulse(&mut b, &mut |b| l.flush(b), &mut s, 0).unwrap();
            show_thumb(&mut b, &mut |b| l.flush(b), &mut s, 0, t.ready(idx).unwrap()).unwrap();
            hide_pulse(&mut b, &mut s).unwrap();
            l.flush(&mut b).unwrap();
            assert!(s.thumb != ROOT);
            hide_thumb(&mut b, &mut s).unwrap();
            l.flush(&mut b).unwrap();
        }
        assert!(l.live_max < 192);
    }

    #[test]
    fn start_screen_and_waiting_texts_validate() {
        let mut b = Batch::with_buf(Box::leak(Box::new([0; BUF])));
        let mut l = Loader { t: Table::new(), live_max: 0 };
        theme(&mut b).unwrap();
        let mut s = home(&mut b, &mut |b| l.flush(b), 0x03, 0, false, false).unwrap();
        l.flush(&mut b).unwrap();
        assert_eq!(s.kind, Kind::Home);
        assert_eq!(s.tab_count, 3);
        assert_eq!(&s.tab_modes[..3], &[MODE_MUSIC, MODE_PODCAST, MODE_PLAYLIST]);
        for obsolete in ["Your music", "Your shows", "Current media", "Your shortcuts"] {
            assert!(
                !b.bytes().windows(obsolete.len()).any(|window| window == obsolete.as_bytes()),
                "redundant home subtitle still present: {obsolete}"
            );
        }
        leave(&mut b, &s).unwrap();
        // Control media leads the tabs when a media session is active.
        s = home(&mut b, &mut |b| l.flush(b), 0x09, 0, true, true).unwrap();
        assert_eq!(s.tab_count, 3);
        assert_eq!(&s.tab_modes[..2], &[MODE_EXTERNAL, MODE_MUSIC]);
        l.flush(&mut b).unwrap();
        for (mode, empty) in [(MODE_MUSIC, false), (MODE_PODCAST, false), (MODE_PODCAST, true), (MODE_MUSIC, true)] {
            leave(&mut b, &s).unwrap();
            s = wait(&mut b, &mut |b| l.flush(b), mode, empty, false, 0x03, true).unwrap();
            assert_eq!(s.back, ROOT);
            l.flush(&mut b).unwrap();
        }
        leave(&mut b, &s).unwrap();
        s = wait(&mut b, &mut |b| l.flush(b), MODE_MUSIC, false, true, 0x03, false).unwrap();
        assert_eq!(s.back, ROOT);
        l.flush(&mut b).unwrap();
        leave(&mut b, &s).unwrap();
        l.flush(&mut b).unwrap();
    }

    #[test]
    fn player_without_a_song_and_a_short_list() {
        let mut b = Batch::with_buf(Box::leak(Box::new([0; BUF])));
        let mut l = Loader { t: Table::new(), live_max: 0 };
        theme(&mut b).unwrap();
        let mut m = full_model(0);
        let s = player(&mut b, &mut |b| l.flush(b), &m, "00:00", true, true).unwrap();
        assert_eq!(s.back, ROOT);
        l.flush(&mut b).unwrap();
        assert!(dots().count() <= BLOBS);
        paint_glow(&mut b, &s, (235, 70, 108), 256).unwrap();
        assert!(b.bytes().len() <= BUF);
        l.flush(&mut b).unwrap();
        show_now(&mut b, &s, &m).unwrap();
        l.flush(&mut b).unwrap();
        leave(&mut b, &s).unwrap();
        l.flush(&mut b).unwrap();
        for n in [0, 1, 3] {
            m = full_model(n);
            let s = menu(&mut b, &mut |b| l.flush(b), &m, n == 1, 0).unwrap();
            l.flush(&mut b).unwrap();
            leave(&mut b, &s).unwrap();
            l.flush(&mut b).unwrap();
        }
    }

    #[test]
    fn focus_event_index_maps_to_the_logical_row_after_rotation() {
        assert_eq!(focused_anchor(0, 0, 4), Some(0));
        assert_eq!(focused_anchor(0, 2, 4), Some(2));
        assert_eq!(focused_anchor(2, 0, 4), Some(2));
        assert_eq!(focused_anchor(2, 1, 4), Some(3));
        assert_eq!(focused_anchor(2, 2, 4), Some(0));
        assert_eq!(focused_anchor(3, 2, 4), Some(1));
        assert_eq!(focused_anchor(0, -1, 4), None);
        assert_eq!(focused_anchor(0, 4, 4), None);
        assert_eq!(focused_anchor(3, 7, 4), None);
        assert_eq!(focused_anchor(0, 0, 0), None);
    }

    #[test]
    fn page_menu_rotates_back_and_tracks_without_losing_track_indices() {
        let mut b = Batch::with_buf(Box::leak(Box::new([0; BUF])));
        let mut l = Loader { t: Table::new(), live_max: 0 };
        theme(&mut b).unwrap();
        let mut m = full_model(3);
        m.home_flags = 0x13;
        let s0 = menu(&mut b, &mut |b| l.flush(b), &m, true, 0).unwrap();
        assert_eq!(s0.back, ROOT);
        assert!(s0.dice != ROOT && s0.tab_count >= 1 && s0.tabs[0] != ROOT);
        assert_eq!(&s0.row_indices[..3], &[0, 1, 2]);
        leave(&mut b, &s0).unwrap();
        l.flush(&mut b).unwrap();
        let s2 = menu(&mut b, &mut |b| l.flush(b), &m, true, 2).unwrap();
        assert_eq!(s2.back, ROOT);
        assert_eq!(&s2.row_indices[..3], &[1, 2, 0]);
        leave(&mut b, &s2).unwrap();
        l.flush(&mut b).unwrap();
        let regular = menu(&mut b, &mut |b| l.flush(b), &m, false, 2).unwrap();
        assert_eq!(&regular.row_indices[..3], &[2, 0, 1]);
        l.flush(&mut b).unwrap();
    }

    #[test]
    fn vivid_pushes_colours_away_from_grey() {
        assert_eq!(vivid(0xFFFF), 0xFFFF);
        assert_eq!(vivid(0x0000), 0x0000);
        assert_eq!(vivid(0xF800), 0xF800);
        // a dull orange: red goes up, blue goes down
        let dull = (20u16 << 11) | (32 << 5) | 14;
        let v = vivid(dull);
        let (r0, _, b0) = channels(dull);
        let (r1, _, b1) = channels(v);
        assert!(r1 > r0 && b1 < b0);
        // the glow is a real colour, not darker than the old one
        assert!(glow(dull) > 0);
    }

    #[test]
    fn dots_never_grow_going_out() {
        assert!(dots().count() <= BLOBS);
        for w in LAYERS.windows(2) {
            assert!(w[1].0 > w[0].0 && w[1].2 <= w[0].2 && w[1].3 <= w[0].3);
        }
    }

    #[test]
    fn the_glow_takes_the_covers_colour() {
        let c = glow_centre([0x8410u16; 4]); // grey
        assert!(c.0.abs_diff(c.1) < 8 && c.0 > 100 && c.0 <= GLOW_MAX);
        let red = glow_centre([0xF800; 4]);
        assert!(red.0 > red.1 * 4 && red.0 <= GLOW_MAX);
    }

    #[test]
    fn rings_come_from_the_middle_and_leave_from_the_outside() {
        let n = LAYERS.len();
        assert!((0..n).all(|k| shown(k, 0) == 0 && shown(k, 256) == 256));
        for level in 0..=256 {
            assert!((1..n).all(|k| shown(k, level) <= shown(k - 1, level)));
        }
    }

    #[test]
    fn the_queue_list_fits_and_matches_songs_by_name() {
        let m = full_model(3);
        let title = m.tracks[2].title();
        assert_eq!(queued_song(&m, title).map(|i| m.tracks[i].title()), Some(title));
        let mut b = Batch::with_buf(Box::leak(Box::new([0; BUF])));
        let mut l = Loader { t: Table::new(), live_max: 0 };
        theme(&mut b).unwrap();
        let mut rows = [ROOT; 8];
        let names = [title, "not in this list", title, title, title, title, title];
        let s = queue(&mut b, &mut |b| l.flush(b), &m, &names, &mut rows).unwrap();
        l.flush(&mut b).unwrap();
        assert!(rows[..QUEUE_ROWS].iter().all(|r| *r != ROOT) && rows[QUEUE_ROWS] == ROOT);
        assert!(s.row_count >= 4);
        leave(&mut b, &s).unwrap();
        l.flush(&mut b).unwrap();
    }

    #[test]
    fn print_dots() {
        extern crate std;
        for (layer, x, y, size) in dots() {
            std::println!("DOT {x} {y} {size} {}", LAYERS[layer].3);
        }
    }

    #[test]
    fn a_real_picture_validates_sharpens_and_comes_off() {
        static PX: [u16; 128 * 72] = [0; 128 * 72];
        let mut b = Batch::with_buf(Box::leak(Box::new([0; BUF])));
        let mut l = Loader { t: Table::new(), live_max: 0 };
        let m = full_model(50);
        theme(&mut b).unwrap();
        let mut s = menu(&mut b, &mut |b| l.flush(b), &m, false, 0).unwrap();
        l.flush(&mut b).unwrap();
        for (w, h) in [(88, 100), (128, 72), (88, 88)] {
            show_pulse(&mut b, &mut |b| l.flush(b), &mut s, 0).unwrap();
            show_photo(&mut b, &mut |b| l.flush(b), &mut s, 0, &PX[..w * h], w, h).unwrap();
            hide_pulse(&mut b, &mut s).unwrap();
            l.flush(&mut b).unwrap();
            assert!(s.thumb != ROOT && s.thumb_image != ROOT);
            hide_thumb(&mut b, &mut s).unwrap();
            l.flush(&mut b).unwrap();
            assert!(s.thumb == ROOT && s.thumb_image == ROOT);
        }
        assert!(l.live_max < 192);
    }

    #[test]
    fn the_players_cover_comes_and_goes_and_the_heart_flashes() {
        static PX: [u16; 112 * 112] = [0; 112 * 112];
        let mut b = Batch::with_buf(Box::leak(Box::new([0; BUF])));
        let mut l = Loader { t: Table::new(), live_max: 0 };
        let m = full_model(3);
        theme(&mut b).unwrap();
        let mut s = player(&mut b, &mut |b| l.flush(b), &m, "10:00", false, true).unwrap();
        l.flush(&mut b).unwrap();
        for _ in 0..2 {
            show_art(&mut b, &mut |b| l.flush(b), &mut s, &PX, 112, 112, 0x1234).unwrap();
            l.flush(&mut b).unwrap();
            assert!(s.art_img != ROOT);
        }
        for (w, h) in [(144usize, 80usize), (64, 112)] {
            show_art(&mut b, &mut |b| l.flush(b), &mut s, &PX, w, h, 0x1234).unwrap();
            l.flush(&mut b).unwrap();
        }
        flash_heart(&mut b, &s, true, true, true).unwrap();
        flash_heart(&mut b, &s, false, false, true).unwrap();
        l.flush(&mut b).unwrap();
        hide_art(&mut b, &mut s).unwrap();
        l.flush(&mut b).unwrap();
        assert!(s.art_img == ROOT && l.live_max < 192);
    }

    #[test]
    fn the_light_waits_rises_and_changes_with_the_song() {
        let mut b = Batch::with_buf(Box::leak(Box::new([0; BUF])));
        let mut l = Loader { t: Table::new(), live_max: 0 };
        let mut m = full_model(3);
        m.now = 0;
        for t in m.tracks.iter_mut() {
            t.has_q = false;
        }
        theme(&mut b).unwrap();
        let s = player(&mut b, &mut |b| l.flush(b), &m, "10:00", false, true).unwrap();
        l.flush(&mut b).unwrap();
        let mut g = Glow::new();
        g.start(1000);
        // no colours yet: it stays dark
        g.frame(&mut b, &s, &m, 1100, false).unwrap();
        assert!(matches!(g.light, Light::Waiting(_)) && b.bytes().is_empty());
        m.apply(&[b'Q', 0, 1, 0, 0xF8, 0, 0xF8, 0, 0xF8, 0, 0xF8]);
        let mut now = 1120;
        while g.light != Light::On {
            g.frame(&mut b, &s, &m, now, false).unwrap();
            l.flush(&mut b).unwrap();
            now += 40;
            assert!(now < 2600);
        }
        assert_eq!(g.level, 256);
        // another song of another colour: down, then up in the new colour
        m.apply(&[b'Q', 1, 1, 0x1F, 0, 0x1F, 0, 0x1F, 0, 0x1F, 0]);
        m.now = 1;
        g.frame(&mut b, &s, &m, now, false).unwrap();
        assert!(matches!(g.light, Light::Falling(..)));
        let end = now + 2400;
        while now < end {
            now += 40;
            g.frame(&mut b, &s, &m, now, false).unwrap();
            l.flush(&mut b).unwrap();
        }
        assert_eq!(g.light, Light::On);
        assert_eq!(g.centre, glow_centre([0x001F; 4]));
        // another song of the same colour: the rings still leave and come back
        m.apply(&[b'Q', 2, 1, 0x1F, 0, 0x1F, 0, 0x1F, 0, 0x1F, 0]);
        m.now = 2;
        g.frame(&mut b, &s, &m, now, false).unwrap();
        assert!(matches!(g.light, Light::Falling(..)));
        // a song whose colours never come still gets the light, after the wait
        m.now = 2;
        g.start(now);
        let end = now + 2400;
        while now < end {
            now += 40;
            g.frame(&mut b, &s, &m, now, false).unwrap();
            l.flush(&mut b).unwrap();
        }
        assert_eq!(g.light, Light::On);
    }

    #[test]
    fn colours_and_clock() {
        // the ring is lighter than the tint, the tint darker than the cover
        let c = 0xF800u16; // pure red
        assert!(background(c) < c as i32);
        assert_eq!(shade(0xFFFF, 0), 0);
        assert_eq!(lighten(0x0000, 256), 0xFFFF);
        let mut buf = [0u8; 5];
        assert_eq!(clock_text(7, 5, &mut buf), "07:05");
        assert_eq!(clock_text(23, 59, &mut buf), "23:59");
    }
}
