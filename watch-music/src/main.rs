//! Watch Music: the phone's Music, Podcasts, or Custom actions on the watch, in the stock look (ui-gallery widgets).
//! A dynamic start screen shows only categories with saved entries; songs and shows are a focus list, and a tap opens
//! the media-control player. Custom actions run on the phone, and Return to controls opens the active media session.
//! In the player the volume button turns the crown into a volume control for 30 seconds. The message formats are
//! listed at the top of model.rs.
#![cfg_attr(any(target_os = "none", wp2_sim), no_main, cfg_attr(target_os = "none", no_std))]

#[cfg_attr(not(any(target_os = "none", wp2_sim)), allow(dead_code))]
mod model;
#[cfg_attr(not(any(target_os = "none", wp2_sim)), allow(dead_code))]
mod photo;
#[cfg_attr(not(any(target_os = "none", wp2_sim)), allow(dead_code))]
mod thumb;
#[cfg(test)]
mod photo_vectors;
#[cfg_attr(not(any(target_os = "none", wp2_sim)), allow(dead_code))]
mod screens;

#[cfg(not(any(target_os = "none", wp2_sim)))]
fn main() {}

#[cfg(any(target_os = "none", wp2_sim))]
mod device {
    /// how long the ring takes to sweep up
    const SWEEP_MS: u32 = 1400;
    use crate::model::*;
    use crate::photo::{self, Photos, Status};
    use crate::screens::{self, Kind, Screen};
    use cmf_wp2_app::lv::{Batch, FOCUSED, Lv, LvError, ROOT};
    use cmf_wp2_app::{Api, BUTTON, CROWN, LV, MESSAGE, MSG_MAX, PAUSE, RESUME};
    use cmf_wp2_ui::haptic::{Motor, Pattern};

    cmf_wp2_app::entry!(main);
    cmf_wp2_app::app_icon!();
    cmf_wp2_app::app_features!(cmf_wp2_app::PAGE);

    const CLICKED: i16 = 7;
    const LONG_PRESSED: i16 = 5;
    /// two taps on the same half of the player within this time = a double tap (seek)
    const DOUBLE_TAP_MS: u32 = 350;
    /// how long the heart shows in place of play / pause after the cover is double tapped
    const FLASH_MS: u32 = 1_100;
    /// how far a double tap seeks
    const SEEK_S: i32 = 5;
    /// after a long press (back), the tap that LVGL still sends on release is ignored for this long
    const LONG_GUARD_MS: u32 = 900;
    /// how soon the hello is sent again while the phone has not answered; each try waits twice as long, up to the max
    /// (a steady 0.4 s flood made the phone answer every copy, and every answer rebuilt the screen)
    const HELLO_MS: u32 = 400;
    const HELLO_MAX_MS: u32 = 2000;
    /// the phone can open or close a screen by itself (a lone category, the media controls) at most this often
    const AUTO_GAP_MS: u32 = 4000;
    /// how long a start or waiting page stays blank before it tells the person it is waiting for the phone
    const SAY_MS: u32 = 2500;
    /// how long a restore may take before the watch asks the phone for it again
    const RESUME_MS: u32 = 2500;
    /// taps on the start screen's rows are ignored this long after it appears
    const TAP_GUARD_MS: u32 = 600;
    /// the player looks at the clock this often while the song is paused
    const IDLE_MS: u32 = 5000;
    /// the volume stays on the crown this long after the last touch or turn
    /// the soft tick of a list scroll
    const SOFT: Pattern = Pattern::new(&[(170, 14), (0, 0)]);
    /// at most one scroll tick this often, and none for this long after the screen or the phone changed something
    const TICK_GAP_MS: u32 = 220;
    const QUIET_MS: u32 = 900;
    const VOL_MS: u32 = 1_000;
    /// the tide is drawn as fast as the watch can, but not more often than this
    const TIDE_MS: u32 = 25;
    /// how often the progress ring is brought up to date while a song plays
    const RING_STEP_MS: u32 = 120;
    /// once the light is on and still, it only looks for a new song's colours this often
    const LIGHT_IDLE_MS: u32 = 400;
    /// the volume goes to the phone at most this often while the crown turns (the last value is always sent)
    const VOL_GAP_MS: u32 = 120;
    /// A burst of native FOCUSED events is settled before its logical anchor is committed. Fast page swipes can
    /// enqueue several intermediate centre rows; only the final stable row is retained.
    const FOCUS_SETTLE_MS: u32 = 100;
    /// Focus events queued by the screen being replaced must not be applied to the newly-created list (LVGL handles
    /// are reused by the batch allocator).
    const FOCUS_REBUILD_GUARD_MS: u32 = 80;

    /// The list has to rest on a song this long before its cover picture is asked for (scrolling past asks for nothing).
    const THUMB_DELAY_MS: u32 = 10;
    /// A picture that has not come after this long is asked for again.
    const THUMB_RETRY_MS: u32 = 1200; // a lost piece used to leave the pulse up for 4 s
    /// While a cover loads, a rounded square pulses in its place: one full fade in and out takes this long,
    /// redrawn this often.
    const PULSE_PERIOD_MS: u32 = 1600;
    const PULSE_MS: u32 = 100;
    /// A crown click on the list takes the picture off at once, and no picture comes back for this long after the
    /// last click (the list's own "new centre row" report arrives later than the crown event).
    const CROWN_HOLD_MS: u32 = 250;

    static mut MODEL: Model = Model::new();
    /// Messages waiting for room in the phone link's outbox (see `App::send`).
    struct Held {
        n: u8,
        len: [u8; 4],
        buf: [[u8; 12]; 4],
    }

    impl Held {
        const fn new() -> Held {
            Held { n: 0, len: [0; 4], buf: [[0; 12]; 4] }
        }
    }

    static mut STORE: [u8; 2560] = [0; 2560];
    static mut PHOTOS: Photos = Photos::new();
    static mut ART: photo::Art = photo::Art::new();
    static mut PHOTO_WORK: photo::Work = photo::Work::new();
    /// The pixels of the real picture on show; an LVGL image draws them in place.
    static mut PHOTO_PX: [u16; photo::PIXELS] = [0; photo::PIXELS];

    fn after(now: u32, t: u32) -> bool {
        (now.wrapping_sub(t) as i32) >= 0
    }

    #[allow(dead_code)]
    struct App {
        api: &'static Api,
        lv: Lv,
        b: Batch,
        s: Screen,
        motor: Motor,
        m: &'static mut Model,
        /// when the phone's progress (`pos`) was received
        prog_at: u32,
        /// what the ring and the clock show now (so nothing is sent to the screen when they did not change)
        last_pct: i32,
        /// the ring's opening sweep: 0 done, 1 waiting for the glow, 2 running since `sweep_at`
        sweep: u8,
        sweep_at: u32,
        sweep_ms: u32,
        last_min: u16,
        /// true when this app instance is running as a page beside the watch face
        page: bool,
        /// the phone has answered the last hello (no more hellos until PAUSE or a new choice)
        heard: bool,
        /// the tide of the player background: asleep while the page is paused, next frame's time
        paused: bool,
        tide_next: u32,
        /// the light of the player background
        glow: screens::Glow,
        next_hello: u32,
        /// messages the phone link could not take yet (its outbox holds only 4), sent again as soon as it can
        held: core::cell::RefCell<Held>,
        /// identifies one logical hello exchange; retries keep this ID, a new exchange gets a new ID
        hello_id: u32,
        /// when to ask again for a restore that has not arrived (0 = none pending)
        resume_at: u32,
        /// a tap on a start-screen row is ignored until then (a second tap on Back must not land on a row)
        tap_guard: u32,
        /// the phone has answered the last start-screen hello with its catalog
        got_catalog: bool,
        /// the volume is on the crown until this time (`None`: it is not)
        vol_until: Option<u32>,
        quiet_until: u32,
        last_tick: u32,
        /// checksum of the list last written to flash (0: none yet this run)
        saved_sum: u32,
        /// a crown turn has not been sent to the phone yet
        vol_dirty: bool,
        vol_sent_at: u32,
        /// the last crown turn: the phone's echo of our own change is ignored for a moment
        vol_local_at: u32,
        /// logical row currently centred in Home/Menu; page mode includes Back as index 0
        menu_anchor: usize,
        /// The latest valid native FOCUSED row, committed only after a short quiet period so fast swipes settle cleanly.
        pending_focus_row: i16,
        pending_focus_handle: u16,
        pending_focus_at: u32,
        /// Do not accept native FOCUSED events immediately after rebuilding a page; queued events can belong to its predecessor.
        focus_accept_at: u32,
        /// true only until the first phone response on a fresh app launch. This lets the phone restore
        /// a Watch Music song/podcast without confusing a deliberate return to Home with a relaunch.
        fresh_launch: bool,
        /// A phone-restored Music/Podcast row; open its track-specific player after the list arrives.
        resume_player: Option<u8>,
        /// RESUME started a new player-page handshake; the phone may restore a different live row.
        resume_request_pending: bool,
        /// true only until the first category catalog is received for a fresh app launch
        auto_pick_pending: bool,
        /// when the phone last moved the watch to another screen by itself (`None`: not yet)
        auto_at: Option<u32>,
        /// how many hellos went out since the last answer (the gap between them grows)
        hello_tries: u8,
        /// what the screen on show was built from: the category flags, the list, and whether Wait said "nothing"
        home_built: u8,
        menu_fp: u32,
        wait_empty: bool,
        /// the half of the player tapped last (its handle) and when, for the double tap
        last_tap_zone: u16,
        last_tap_at: u32,
        /// taps are ignored until this time after a long press went back
        long_guard: u32,
        repeating: bool,
        /// inside one playlist (its songs), not the list of playlists
        inside: bool,
        /// a playlist was tapped and its songs have not arrived yet: the rows on screen are still playlists
        entering: bool,
        /// the song menu: its page, play next, delete, back (handles), and the song
        popup: [cmf_wp2_app::lv::Obj; 4],
        popup_song: u8,
        up_rows: [cmf_wp2_app::lv::Obj; 8],
        /// the queued names on show, and which row the list rests on
        up_names: [[u8; 48]; screens::QUEUE_ROWS],
        up_lens: [u8; screens::QUEUE_ROWS],
        up_count: u8,
        up_focus: u8,
        /// the real pictures held (compressed), and the unpacker's working memory
        photos: &'static mut Photos,
        /// the player's big picture, which song is drawn, when it is asked for again, and when the heart flash ends
        art: &'static mut photo::Art,
        art_drawn: u8,
        art_ver: u8,
        ext_sig: u32,
        art_retry_at: u32,
        /// how often the phone said "no cover" for song `art_miss_idx` (it is asked again a few times: the phone may
        /// simply not have had the picture yet)
        art_misses: u8,
        art_miss_idx: u8,
        flash_until: u32,
        /// Back from the list leaves the app (there is no start screen); from the controls it goes to the last list
        quit: bool,
        /// the start / waiting page may say "waiting for your phone" now, and when it will
        say: bool,
        say_at: u32,
        /// the tabs the screen on show was built with (a tab that is new is added by a rebuild, never taken away)
        tabs_built: u8,
        /// the dice's random numbers
        rng: u32,
        /// The loader refused a real picture (an old App Loader): no covers are asked for from then on.
        blocks: bool,
        work: &'static mut photo::Work,
        /// of the real picture on show: how many bytes and pixel groups are drawn, and which version it is
        drawn_version: (u16, bool),
        /// the list the pictures belong to (its fingerprint); another list empties them
        thumbs_fp: u32,
        /// the song the list is resting on (`NONE`: none, or still scrolling)
        thumb_want: u8,
        /// when its picture is asked for (0: not waiting to ask), and when a picture that has not come is asked for again
        thumb_ask_at: u32,
        thumb_retry_at: u32,
        /// no cover picture (or pulse) until this time: the crown is turning the list (0: no hold)
        crown_hold_until: u32,
        /// when the pulse on show started, and when it is redrawn next
        pulse_start: u32,
        pulse_next: u32,
    }

    impl App {
        fn flush(&mut self) -> Result<(), LvError> {
            self.b.submit(&self.lv)
        }

        fn clock(&self, buf: &mut [u8; 5]) -> u16 {
            match self.api.time() {
                Some(t) => {
                    screens::clock_text(t.hour, t.minute, buf);
                    t.hour as u16 * 60 + t.minute as u16
                }
                None => {
                    *buf = *b"--:--";
                    u16::MAX
                }
            }
        }

        /// Replaces the screen by the one of `kind`, built from the model.
        fn go(&mut self, kind: Kind) {
            if kind == Kind::Wait && self.s.kind == Kind::Menu && !self.m.empty {
                return;
            }
            if kind == Kind::Player && self.s.kind != Kind::Player {
                (self.sweep, self.sweep_at) = (1, self.api.now());
            }
            self.close_popup();
            self.vol_flush(true);
            self.vol_until = None;
            // `Batch` reuses freed LVGL handles. A FOCUSED event from the old screen can therefore carry the same
            // handle as the new one. Clear the pending row and briefly reject queued focus events after each rebuild.
            self.pending_focus_row = -1;
            self.pending_focus_handle = 0;
            self.focus_accept_at = self.api.now().wrapping_add(FOCUS_REBUILD_GUARD_MS);
            if kind == Kind::Home {
                self.tap_guard = self.api.now().wrapping_add(TAP_GUARD_MS);
            }
            self.quiet_until = self.api.now().wrapping_add(QUIET_MS);
            let mut clock = [0u8; 5];
            let min = self.clock(&mut clock);
            // a start or waiting page stays blank for a moment: most of the time the phone answers first
            if self.s.kind != kind {
                self.say = false;
                self.say_at = self.api.now().wrapping_add(SAY_MS);
            }
            let say = self.say;
            let nothing = self.got_catalog && self.m.home_flags & 0x0B == 0;
            // A screen that fails half-way (a full batch, no memory) used to leave `s` pointing at the screen just
            // deleted, and nothing ever rebuilt it. Now the batch and `s` are cleared and the build runs once more.
            for attempt in 0..2 {
            let App { b, lv, s, m, page, menu_anchor, up_names, up_lens, up_count, up_rows, .. } = self;
            let mut flush = |b: &mut Batch| b.submit(lv);
            let text = core::str::from_utf8(&clock).unwrap_or("");
            // one list after another: the tabs stay on screen
            let old = *s;
            let keep = kind == Kind::Menu && screens::keeps_tabs(&old, m);
            let gone = if keep { Ok(()) } else { screens::leave(b, s) };
            let r = gone.and_then(|_| match kind {
                Kind::Wait => screens::wait(b, &mut flush, m.mode, m.empty, *page, m.tab_flags(), say),
                Kind::Home => screens::home(b, &mut flush, m.tab_flags(), *menu_anchor, say, nothing),
                Kind::Menu => {
                    // The list always starts in its natural order (Back, then the songs from the first). Starting it
                    // at the row last chosen put every row before it, and the Back arrow, at the end of the list.
                    *menu_anchor = 0;
                    screens::menu_over(b, &mut flush, m, *page, 0, keep.then_some(&old))
                }
                Kind::Queue => {
                    let mut names = [""; screens::QUEUE_ROWS];
                    for k in 0..*up_count as usize {
                        names[k] = core::str::from_utf8(&up_names[k][..up_lens[k] as usize]).unwrap_or("");
                    }
                    screens::queue(b, &mut flush, m, &names[..*up_count as usize], up_rows)
                }
                Kind::Player => screens::player(b, &mut flush, m, text, *page, is_list_mode(m.mode)),
            });
            if let Ok(next) = r {
                *s = next;
                let _ = self.flush();
                break;
            }
            if attempt == 0 {
                self.b.clear();
                // the kept list is half replaced: remove what is left of it before building afresh
                if keep && screens::leave(&mut self.b, &old).is_ok() {
                    let _ = self.flush();
                }
                self.b.clear();
                self.s = Screen::empty();
            }
            }
            self.home_built = self.m.home_flags & 0x2F;
            self.tabs_built = self.m.tab_flags() & 0x2F;
            self.menu_fp = self.m.fingerprint();
            self.wait_empty = self.m.empty;
            // the new screen has no cover picture; another list means other songs' pictures
            self.thumb_want = NONE;
            self.thumb_ask_at = 0;
            self.thumb_retry_at = 0;
            self.art_drawn = NONE;
            self.ext_sig = 0;
            self.art_retry_at = 0;
            self.flash_until = 0;
            if kind == Kind::Menu && self.thumbs_fp != self.menu_fp {
                self.photos.clear();
                self.thumbs_fp = self.menu_fp;
            }
            if kind == Kind::Player {
                self.glow.start(self.api.now());
                self.tide_next = self.api.now();
                self.last_min = min;
                self.refresh(true);
            }
            self.show_extras();
        }

        fn since(&self) -> u32 {
            self.api.now().wrapping_sub(self.prog_at)
        }

        /// The ring (when its percent changed) and the clock (when the minute changed), in one batch.
        fn refresh(&mut self, force: bool) {
            if self.s.kind != Kind::Player {
                return;
            }
            let mut dirty = false;
            // tenths of a percent from the milliseconds played, so the ring moves in small steps
            let ms = self.m.elapsed_ms(self.since());
            let mut pct = if self.m.dur == 0 { 0 } else { (ms / self.m.dur as u32).min(1000) as i32 };
            // the ring stays empty until the glow has grown, then sweeps up to where the song is
            if self.sweep == 1 {
                let waited = self.api.now().wrapping_sub(self.sweep_at);
                let cover = if self.m.mode == MODE_EXTERNAL { photo::EXTERNAL } else { self.m.now };
                let ready = self.glow.light == screens::Light::On && self.art_drawn == cover;
                if self.m.dur > 0 && (ready || waited > 3000) {
                    (self.sweep, self.sweep_at, self.sweep_ms) = (2, self.api.now(), 0);
                }
                pct = 0;
            } else if self.sweep == 2 {
                let now = self.api.now();
                self.sweep_ms += now.wrapping_sub(self.sweep_at).min(35);
                self.sweep_at = now;
                let t = self.sweep_ms * 256 / SWEEP_MS;
                if t >= 256 {
                    self.sweep = 0;
                } else {
                    let left = (256 - t) as i32;
                    pct = pct * (65536 - left * left) / 65536; // fast at first, easing to a stop
                }
            }
            if force || (screens::ring_degrees(pct) != self.last_pct && self.m.dur > 0) {
                self.last_pct = screens::ring_degrees(pct);
                dirty |= screens::show_progress(&mut self.b, &self.s, pct).is_ok();
            }
            let mut clock = [0u8; 5];
            let min = self.clock(&mut clock);
            if min != self.last_min {
                self.last_min = min;
                let text = core::str::from_utf8(&clock).unwrap_or("");
                dirty |= screens::show_clock(&mut self.b, &self.s, text).is_ok();
            }
            if dirty {
                let _ = self.flush();
            }
        }

        /// The song, the artist, play / pause and the tint, after the model changed.
        fn redraw_now(&mut self) {
            let _ = screens::show_now(&mut self.b, &self.s, self.m);
            let _ = self.flush();
        }

        /// Queues a message for the phone. When its outbox is full (-11) the message is kept, in order, and `pump`
        /// sends it a moment later, so a tap is never lost; before, it was dropped without a word.
        fn send(&self, data: &[u8]) {
            let mut h = self.held.borrow_mut();
            if h.n == 0 && self.api.send(data) != -11 {
                return;
            }
            if data.len() > h.buf[0].len() {
                return;
            }
            if h.n as usize == h.buf.len() {
                // full: the oldest goes, the newest is what the person just did
                h.buf.copy_within(1.., 0);
                h.len.copy_within(1.., 0);
                h.n -= 1;
            }
            let k = h.n as usize;
            h.buf[k][..data.len()].copy_from_slice(data);
            h.len[k] = data.len() as u8;
            h.n += 1;
        }

        /// Sends what `send` had to keep, oldest first, until the outbox is full again.
        fn pump(&self) {
            let mut h = self.held.borrow_mut();
            while h.n > 0 {
                let len = h.len[0] as usize;
                let r = self.api.send(&h.buf[0][..len]);
                if r == -11 {
                    return;
                }
                h.buf.copy_within(1.., 0);
                h.len.copy_within(1.., 0);
                h.n -= 1;
            }
        }

        /// Tells the phone what the watch shows (count and version of its list, and the mode). The fifth byte marks
        /// only the first, untouched hello after a cold launch; the sixth marks a paused track-specific player page.
        /// These let the phone restore the last watch-selected song/show instead of opening a generic media controller.
        /// Repeated until the phone answers.
        fn hello(&mut self) {
            let player_resume = self.s.kind == Kind::Player
                && is_list_mode(self.m.mode)
                && self.m.now != NONE;
            let id = self.hello_id.to_le_bytes();
            self.send(&[b'r', self.repeating as u8]);
            self.send(&[
                b'h', self.m.count, self.m.version, self.m.mode,
                if self.fresh_launch { 1 } else { 0 },
                if player_resume { 1 } else { 0 },
                id[0], id[1], id[2], id[3],
            ]);
            self.heard = false;
            let gap = (HELLO_MS << self.hello_tries.min(3)).min(HELLO_MAX_MS);
            self.hello_tries = self.hello_tries.saturating_add(1);
            self.next_hello = self.api.now().wrapping_add(gap);
        }

        /// A new question to the phone (not a retry): the gaps start short again.
        fn hello_now(&mut self) {
            // A new question is a new exchange. All retries inside hello() retain this ID so the phone can
            // collapse the queued copies into one response instead of replaying a complete restoration.
            self.hello_id = self.hello_id.wrapping_add(1);
            if self.hello_id == 0 { self.hello_id = 1; }
            self.hello_tries = 0;
            self.hello();
        }

        /// The start screen's choice: the list of that mode, the saved one at once for music.
        fn pick(&mut self, mode: u8) {
            self.fresh_launch = false;
            self.resume_player = None;
            self.auto_pick_pending = false;
            self.menu_anchor = 0;
            self.m.pick(mode);
            if (mode == MODE_MUSIC || mode == MODE_PODCAST) && self.m.pref_last != mode {
                self.m.pref_last = mode;
                self.save_pref();
            }
            if mode == MODE_MUSIC {
                let buf = unsafe { &mut *&raw mut STORE };
                let n = self.api.load(buf);
                if n > 0 {
                    self.m.load(&buf[..n as usize]);
                }
            }
            self.go(if self.m.count > 0 { Kind::Menu } else { Kind::Wait });
            self.hello_now();
        }

        /// The rows before the songs in the page's list: the dice (none outside the page).
        fn head(&self) -> usize {
            if self.page { 1 } else { 0 }
        }

        /// Back leaves the app: there is no start screen, the tabs on top choose what shows.
        fn home(&mut self) {
            // A deliberate Back should show the selector even if only one category exists; it must not trigger
            // the cold-launch resume path on the next hello.
            self.fresh_launch = false;
            self.resume_player = None;
            self.auto_pick_pending = false;
            self.menu_anchor = 0;
            self.m.pick(MODE_NONE);
            self.got_catalog = false;
            self.hello_now();
            self.quit = true;
        }

        /// Back / long press on the controls of the phone's active media: go to the list you were in (the last one,
        /// else the first the phone has), or to the start screen where a list is chosen. It never quits the app.
        fn leave_controls(&mut self) {
            let f = self.m.home_flags | self.m.pref_flags;
            let has = |mode: u8| match mode {
                MODE_MUSIC | MODE_PLAYLIST => f & 0x01 != 0,
                MODE_PODCAST => f & 0x02 != 0,
                MODE_CUSTOM => f & 0x04 != 0,
                MODE_HISTORY => f & 0x20 != 0,
                _ => false,
            };
            let last = self.m.pref_last;
            let target = if has(last) {
                last
            } else {
                [MODE_MUSIC, MODE_PODCAST, MODE_CUSTOM, MODE_HISTORY].into_iter().find(|&m| has(m)).unwrap_or(MODE_NONE)
            };
            if target != MODE_NONE {
                self.pick(target);
            } else {
                self.fresh_launch = false;
                self.resume_player = None;
                self.auto_pick_pending = false;
                self.m.pick(MODE_NONE);
                self.go(Kind::Home);
                self.hello_now();
            }
        }

        /// Writes the remembered tabs into the saved blob (next to the songs, which stay as they were).
        fn save_pref(&mut self) {
            let buf = unsafe { &mut *&raw mut STORE };
            let n = (self.api.load(buf).max(0) as usize).min(buf.len());
            let n = if Model::blob_end(&buf[..n]).is_some() {
                n
            } else {
                buf[..5].copy_from_slice(b"WM\x04\x00\x00");
                5
            };
            let n = Model::put_trailer(buf, n, self.m.pref_flags, self.m.pref_last);
            self.saved_sum = 0;
            self.api.save(&buf[..n]);
        }

        /// The phone sent the set of categories with real content.
        /// The same set again changes nothing on screen, so nothing is rebuilt: a rebuild throws the list back to the
        /// top, blanks the icons for a moment and moves the Back arrow (that was the twitching). The phone moves the
        /// watch by itself only until the first choice, and not more often than `AUTO_GAP_MS`; the controls stay open
        /// while they are open, because the media session comes and goes with every pause (that was the flicker).
        fn home_catalog(&mut self, refreshed: bool) {
            self.got_catalog = true;
            let flags = self.m.home_flags;
            let shown = flags & 0x2F;
            let seen = self.m.pref_flags | (flags & 0x2B);
            if seen != self.m.pref_flags {
                self.m.pref_flags = seen;
                self.save_pref();
            }
            let now = self.api.now();
            let calm = self.auto_at.map_or(true, |t| now.wrapping_sub(t) >= AUTO_GAP_MS);
            if self.s.kind == Kind::Home {
                // Cold launch while something plays: straight to its controls, no start screen in between.
                if flags & 0x10 != 0 && !refreshed && flags & 0x08 != 0 && calm {
                    self.auto_pick_pending = false;
                    self.auto_at = Some(now);
                    self.return_to_controls();
                    return;
                }
                if shown == self.home_built {
                    return;
                }
                self.menu_anchor = 0;
                if refreshed {
                    self.auto_pick_pending = true;
                }
                if self.auto_pick_pending && calm {
                    let mut only = MODE_NONE;
                    let mut count = 0usize;
                    // no start screen: the first thing the phone has opens (Music before Podcasts)
                    for (mode, bit) in [(MODE_MUSIC, 0x01), (MODE_PODCAST, 0x02)] {
                        if flags & bit != 0 {
                            if count == 0 { only = mode; }
                            count += 1;
                        }
                    }
                    if count >= 1 {
                        self.auto_at = Some(now);
                        self.pick(only);
                        return;
                    }
                    if count == 0 && flags & 0x08 != 0 {
                        self.auto_pick_pending = false;
                        self.auto_at = Some(now);
                        self.return_to_controls();
                        return;
                    }
                }
                self.go(Kind::Home);
                return;
            }
            let available = match self.m.mode {
                MODE_MUSIC => flags & 0x01 != 0,
                MODE_PODCAST => flags & 0x02 != 0,
                MODE_CUSTOM => flags & 0x04 != 0,
                MODE_HISTORY => flags & 0x20 != 0,
                // The controls stay while they are open. Back leaves them.
                MODE_EXTERNAL => true,
                _ => true,
            };
            if !available {
                self.m.pick(MODE_NONE);
                self.menu_anchor = 0;
                // Home stays: no automatic jump into another screen from here.
                self.auto_pick_pending = false;
                self.go(Kind::Home);
                self.hello_now();
            } else if matches!(self.s.kind, Kind::Menu | Kind::Wait) && shown & !self.tabs_built != 0 {
                // a tab the screen was built without: add it (one rebuild; a tab is never taken away, because the
                // media session comes and goes with every pause)
                let kind = self.s.kind;
                self.go(kind);
            }
        }

        /// Opens the controls for whatever media session Android currently considers active.
        /// The phone returns the live title, artist, state and progress; this is not a playlist pick.
        fn return_to_controls(&mut self) {
            self.fresh_launch = false;
            self.resume_player = None;
            self.m.pick(MODE_EXTERNAL);
            self.m.count = 1;
            self.m.now = 0;
            self.m.playing = false;
            self.m.pos = 0;
            self.m.dur = 0;
            self.go(Kind::Player);
            // Mode 2 uses the existing hello/retry handshake, so a dropped request is retried.
            self.hello_now();
        }

        // ---- the volume on the crown ----

        /// Sends the last crown turn to the phone (now, or when the gap since the last send has passed).
        fn vol_flush(&mut self, force: bool) {
            if !self.vol_dirty {
                return;
            }
            let now = self.api.now();
            if force || now.wrapping_sub(self.vol_sent_at) >= VOL_GAP_MS {
                self.send(&[b'v', self.m.level]);
                self.vol_sent_at = now;
                self.vol_dirty = false;
            }
        }

        /// The button, the "Vol 65%" text and the sound wave follow the state.
        fn vol_show(&mut self) {
            let on = self.vol_until.is_some();
            let _ = screens::show_volume(&mut self.b, &self.s, on, self.m.level, self.m.muted);
            let _ = self.flush();
        }

        /// A press on the volume button: the crown is the volume for 30 s, or it is not any more.
        fn vol_toggle(&mut self) {
            if self.vol_until.is_some() {
                self.vol_flush(true);
                self.vol_until = None;
            } else {
                self.vol_until = Some(self.api.now().wrapping_add(VOL_MS));
            }
            self.vol_show();
        }

        /// One crown click while the volume is on.
        fn crown(&mut self, delta: i16) {
            if delta != 0 { self.fresh_launch = false; }
            if delta != 0 && self.s.kind == Kind::Menu {
                self.crown_scroll();
                return;
            }
            if self.s.kind != Kind::Player || self.vol_until.is_none() || delta == 0 {
                return;
            }
            let now = self.api.now();
            self.vol_until = Some(now.wrapping_add(VOL_MS));
            self.vol_local_at = now;
            let level = step_volume(self.m.level, delta);
            if level != self.m.level {
                self.m.level = level;
                self.vol_dirty = true;
                self.vol_flush(false);
            }
            self.vol_show();
        }

        /// The crown is scrolling the list: the picture and the pulse go at once, before the list starts to move
        /// (each picture is many small objects that would otherwise have to move with the row), and stay away
        /// until the crown has been still for a moment.
        fn crown_scroll(&mut self) {
            let now = self.api.now();
            self.crown_hold_until = now.wrapping_add(CROWN_HOLD_MS) | 1;
            if self.s.thumb == ROOT && self.s.pulse == ROOT {
                return;
            }
            let App { b, s, .. } = self;
            let a = screens::hide_thumb(b, s);
            let p = screens::hide_pulse(b, s);
            if a.is_ok() || p.is_ok() {
                let _ = self.flush();
            }
        }

        fn crown_holding(&self) -> bool {
            self.crown_hold_until != 0 && !after(self.api.now(), self.crown_hold_until)
        }

        /// Every turn of the loop: a held-back volume goes out, and the 30 s end.
        fn vol_tick(&mut self) {
            self.vol_flush(false);
            if let Some(t) = self.vol_until {
                if after(self.api.now(), t) {
                    self.vol_flush(true);
                    self.vol_until = None;
                    self.vol_show();
                }
            }
        }

        /// How long the loop may sleep for the volume (the end of the 30 s, a held-back send).
        fn vol_wait(&self) -> Option<u32> {
            let now = self.api.now();
            let mut w = self.vol_until.map(|t| (t.wrapping_sub(now) as i32).max(0) as u32);
            if self.vol_dirty {
                let d = VOL_GAP_MS.saturating_sub(now.wrapping_sub(self.vol_sent_at));
                w = Some(w.map_or(d, |x| x.min(d)));
            }
            w
        }

        fn save(&mut self) {
            let buf = unsafe { &mut *&raw mut STORE };
            let n = self.m.save(buf);
            // The phone sends the same list after every hello. Writing it again is a flash write that stalls the
            // loop (and scrolling with it) for nothing, so an identical list is not saved twice.
            let sum = buf[..n].iter().fold(0x811c_9dc5u32, |h, &x| (h ^ x as u32).wrapping_mul(0x0100_0193)) | 1;
            if sum == self.saved_sum {
                return;
            }
            self.saved_sum = sum;
            self.api.save(&buf[..n]);
        }

        /// One phone message.
        /// A scroll tick for a new centre row: soft, sparse, and never while nothing is being scrolled.
        /// `focus_obj` must be the current focus-page handle. The SDK reports the index in the rendered child order;
        /// the current screen's list_anchor converts that order back to the stable logical row.
        fn focus_tick(&mut self, focus_obj: u16, focused_row: i16) {
            if self.s.kind == Kind::Queue {
                if focus_obj == self.s.page.0 && focused_row >= 0 {
                    self.up_focus = focused_row.min(screens::QUEUE_ROWS as i16) as u8;
                }
                return;
            }
            if !matches!(self.s.kind, Kind::Home | Kind::Menu)
                || focus_obj != self.s.page.0
                || !after(self.api.now(), self.focus_accept_at)
            {
                return;
            }
            let total = match self.s.kind {
                Kind::Home => self.s.home_count as usize,
                Kind::Menu => self.m.count as usize + self.head(),
                _ => 0,
            };
            // Do not modulo an invalid/stale index into a valid row. That was able to turn an old list's last row
            // into the new list's first/last choice after a fast swipe or a page rebuild.
            let Some(anchor) = screens::focused_anchor(self.s.list_anchor, focused_row, total) else {
                return;
            };
            // the rows coming into view get their texts at once, while the list still moves
            if self.s.kind == Kind::Menu {
                // A real move: take the cover picture (and pulse) off FIRST. The picture is ~100 objects; while it
                // was still there the new rows' texts could not be created (the watch's object limit) and those
                // songs showed up blank until a later scroll event.
                if anchor != self.menu_anchor || self.pending_focus_row >= 0 {
                    let App { b, s, .. } = self;
                    let had = s.thumb != ROOT || s.pulse != ROOT;
                    let _ = screens::hide_thumb(b, s);
                    let _ = screens::hide_pulse(b, s);
                    if had {
                        let _ = self.flush();
                    }
                }
                let slot = if self.page { anchor.saturating_sub(self.head()) } else { anchor };
                let App { b, lv, s, m, .. } = self;
                let mut flush = |b: &mut Batch| b.submit(lv);
                if let Ok(true) = screens::labels_around(b, &mut flush, s, m, slot) {
                    let _ = self.flush();
                }
            }
            // A changed centre row is a real user navigation action; do not let a delayed cold-launch
            // restore replace a menu the user has already started browsing.
            if anchor != self.menu_anchor {
                self.fresh_launch = false;
            }
            let now = self.api.now();
            // The list announcing the row it already rests on (as it may when a row gets a cover picture) is not a
            // scroll: it must not take the picture off again.
            if anchor != self.menu_anchor || self.pending_focus_row >= 0 {
                self.pending_focus_row = focused_row;
                self.pending_focus_handle = focus_obj;
                self.pending_focus_at = now;
            }
            if !after(now, self.quiet_until) || now.wrapping_sub(self.last_tick) < TICK_GAP_MS {
                return;
            }
            self.last_tick = now;
            self.motor.play(SOFT);
        }

        /// Commit the last valid native focus event after the on-watch scroll has settled.
        fn commit_focus(&mut self, force: bool) {
            if self.pending_focus_row < 0 {
                return;
            }
            let now = self.api.now();
            if !force && now.wrapping_sub(self.pending_focus_at) < FOCUS_SETTLE_MS {
                return;
            }
            let total = match self.s.kind {
                Kind::Home => self.s.home_count as usize,
                Kind::Menu => self.m.count as usize + self.head(),
                _ => 0,
            };
            if self.pending_focus_handle == self.s.page.0 {
                if let Some(anchor) = screens::focused_anchor(self.s.list_anchor, self.pending_focus_row, total) {
                    self.menu_anchor = anchor;
                }
            }
            self.pending_focus_row = -1;
            self.pending_focus_handle = 0;
        }

        /// The song of the row the Music / Podcast list rests on: not while it still scrolls, not Back, not Custom.
        fn focused_track(&self) -> Option<u8> {
            if self.s.kind == Kind::Queue && !self.blocks {
                let row = *self.up_rows.get(self.up_focus as usize)?;
                let n = self.s.row_count as usize;
                return (0..n).find(|&k| self.s.rows[k] == row).map(|k| self.s.row_indices[k]);
            }
            if self.s.kind != Kind::Menu
                || self.blocks
                // the list of playlists has no pictures; the songs inside one do
                || self.m.playlist_list()
                || self.pending_focus_row >= 0
                || self.crown_holding()
                || !is_list_mode(self.m.mode)
                || self.m.mode == MODE_HISTORY
            {
                return None;
            }
            let total = self.m.count as usize + self.head();
            if total == 0 {
                return None;
            }
            let logical = self.menu_anchor % total;
            let idx = if self.page {
                if logical < self.head() {
                    return None;
                }
                logical - self.head()
            } else {
                logical
            };
            if idx < self.m.count as usize { Some(idx as u8) } else { None }
        }

        /// The cover picture of the song the list rests on: taken off a row the list has left, asked for from the
        /// phone a moment after the list stopped (so scrolling past songs asks for nothing), drawn once it is here.
        fn thumb_tick(&mut self) {
            if self.crown_hold_until != 0 && !self.crown_holding() {
                self.crown_hold_until = 0;
            }
            self.thumb_logic();
            self.pulse_sync();
        }

        /// The pulsing square: on show while the cover of the row the list rests on is being fetched, gone the moment
        /// the list moves, the picture arrives, or the song turns out to have no cover.
        fn pulse_sync(&mut self) {
            let now = self.api.now();
            let mut desired: Option<usize> = None;
            if self.s.thumb == ROOT {
                if let Some(idx) = self.focused_track() {
                    if matches!(self.picture_status(idx), Status::Unknown | Status::Waiting) {
                        let count = self.s.row_count as usize;
                        desired = (0..count).find(|&k| self.s.row_indices[k] == idx);
                    }
                }
            }
            if self.s.pulse != ROOT && desired != Some(self.s.pulse_slot as usize) {
                let App { b, s, .. } = self;
                if screens::hide_pulse(b, s).is_ok() {
                    let _ = self.flush();
                }
            }
            if let Some(slot) = desired {
                if self.s.pulse == ROOT {
                    let App { b, lv, s, .. } = self;
                    let mut flush = |b: &mut Batch| b.submit(lv);
                    if screens::show_pulse(b, &mut flush, s, slot).is_err() {
                        let _ = screens::hide_pulse(b, s);
                    }
                    let _ = self.flush();
                    self.pulse_start = now;
                    self.pulse_next = now.wrapping_add(PULSE_MS);
                    return;
                }
            }
            if self.s.pulse != ROOT && after(now, self.pulse_next) {
                // a triangle wave: brighter for half the period, then dimmer (starts dim)
                let half = PULSE_PERIOD_MS / 2;
                let phase = now.wrapping_sub(self.pulse_start) % PULSE_PERIOD_MS;
                let tri = if phase < half { phase } else { PULSE_PERIOD_MS - phase };
                let span = (screens::PULSE_OPA_MAX - screens::PULSE_OPA_MIN) as u32;
                let opa = screens::PULSE_OPA_MIN + (span * tri / half) as i32;
                if screens::pulse_level(&mut self.b, &self.s, opa).is_ok() {
                    let _ = self.flush();
                }
                self.pulse_next = now.wrapping_add(PULSE_MS);
            }
        }

        fn thumb_logic(&mut self) {
            let now = self.api.now();
            let want = self.focused_track();
            if self.s.thumb != ROOT {
                let shown = self.s.row_indices[self.s.thumb_slot as usize];
                if want != Some(shown) {
                    let App { b, s, .. } = self;
                    if screens::hide_thumb(b, s).is_ok() {
                        let _ = self.flush();
                    }
                }
            }
            let Some(idx) = want else {
                self.thumb_want = NONE;
                self.thumb_ask_at = 0;
                self.thumb_retry_at = 0;
                return;
            };
            if self.thumb_want != idx {
                // a picture left half-way keeps what arrived (its preview shows at once) and is asked for again
                self.thumb_want = idx;
                self.thumb_ask_at = now.wrapping_add(THUMB_DELAY_MS);
                self.thumb_retry_at = 0;
            }
            match self.picture_status(idx) {
                Status::NoCover => {
                    self.thumb_ask_at = 0;
                    return;
                }
                // in RAM already: no wait
                Status::Ready => self.thumb_ask_at = 0,
                st => {
                    let due = (self.thumb_ask_at != 0 && after(now, self.thumb_ask_at))
                        || (st == Status::Waiting && self.thumb_retry_at != 0 && after(now, self.thumb_retry_at));
                    if due {
                        self.photos.begin(idx);
                        self.send(&photo::request(idx));
                        self.thumb_ask_at = 0;
                        self.thumb_retry_at = now.wrapping_add(THUMB_RETRY_MS);
                    }
                }
            }
            self.photo_update(idx);
        }

        fn picture_status(&self, idx: u8) -> Status {
            self.photos.status(idx)
        }

        fn rows_on_screen(&self) -> usize {
            self.m.count as usize + self.head()
        }

        /// Draws what has arrived of song `idx`'s real picture: first the soft preview, then it sharpens in place.
        /// Puts the picture on its row once all of it is here, so it appears whole.
        fn photo_update(&mut self, idx: u8) {
            if self.photos.status(idx) != Status::Ready {
                return;
            }
            let Some(held) = self.photos.held(idx) else { return };
            let version = (held.q, held.wide);
            if self.s.thumb != ROOT {
                if version == self.drawn_version {
                    return;
                }
                // the cover changed under the one on show: take it off before its pixels are written again
                let App { b, s, .. } = self;
                if screens::hide_thumb(b, s).is_err() || self.flush().is_err() {
                    return;
                }
            }
            let count = self.s.row_count as usize;
            let Some(slot) = (0..count).find(|&k| self.s.row_indices[k] == idx) else { return };
            let Some(held) = self.photos.held(idx) else { return };
            // SAFETY: the only mutable use of the buffer, and no picture is on show
            let px = unsafe { &mut *&raw mut PHOTO_PX };
            if photo::draw(self.work, held.wide as u8, held.q, held.data, 0, px).is_none() {
                return;
            }
            self.drawn_version = version;
            let (w, h) = photo::size(version.1 as u8);
            // SAFETY: the buffer lives as long as the app
            let px: &'static [u16] = unsafe { core::slice::from_raw_parts((&raw const PHOTO_PX).cast::<u16>(), w * h) };
            self.photo_show(slot, px, w, h);
        }

        fn photo_show(&mut self, slot: usize, px: &'static [u16], w: usize, h: usize) {
            // the picture needs the row's texts in place, so that they move aside for it
            {
                let App { b, lv, s, m, .. } = self;
                let mut flush = |b: &mut Batch| b.submit(lv);
                if screens::prepare_row(b, &mut flush, s, m, slot).is_err() {
                    return;
                }
            }
            // what is already waiting goes out first, so a refusal below can only be about the picture
            let _ = self.flush();
            let drawn = {
                let App { b, lv, s, .. } = self;
                let mut flush = |b: &mut Batch| b.submit(lv);
                screens::show_photo(b, &mut flush, s, slot, px, w, h)
            };
            if drawn.and_then(|_| self.flush()).is_ok() {
                let _ = screens::hide_pulse(&mut self.b, &mut self.s);
            } else {
                // Refused: an older App Loader cannot draw pictures, and has taken none of this batch. Forget the
                // objects here as well, without sending anything, and stop asking for covers.
                let _ = screens::hide_thumb(&mut self.b, &mut self.s);
                let _ = screens::hide_pulse(&mut self.b, &mut self.s);
                self.b.clear();
                self.blocks = true;
                self.photos.clear();
                self.thumb_want = NONE;
                self.thumb_ask_at = 0;
                self.thumb_retry_at = 0;
            }
            let _ = self.flush();
        }

        fn thumb_wait(&self) -> Option<u32> {
            let now = self.api.now();
            let left = |at: u32| if after(now, at) { 1 } else { at.wrapping_sub(now) };
            let mut extra: Option<u32> = None;
            if self.s.pulse != ROOT {
                extra = Some(left(self.pulse_next));
            }
            if self.crown_hold_until != 0 {
                let w = left(self.crown_hold_until);
                extra = Some(extra.map_or(w, |x| x.min(w)));
            }
            let base = self.thumb_wait_fetch();
            match (base, extra) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            }
        }

        fn thumb_wait_fetch(&self) -> Option<u32> {
            if self.thumb_want == NONE {
                return None;
            }
            let at = match self.picture_status(self.thumb_want) {
                Status::Unknown => self.thumb_ask_at,
                Status::Waiting if self.thumb_ask_at != 0 => self.thumb_ask_at,
                Status::Waiting => self.thumb_retry_at,
                _ => 0,
            };
            if at == 0 {
                return None;
            }
            let now = self.api.now();
            Some(if after(now, at) { 1 } else { at.wrapping_sub(now) })
        }

        fn phone(&mut self, msg: &[u8]) {
            if msg.is_empty() { return; }
            if msg[0] == b'u' && msg.len() >= 3 {
                // `u count index name`, one message per queued song
                let name = core::str::from_utf8(&msg[3..]).unwrap_or("");
                self.show_next(msg[1] as usize, msg[2] as usize, name);
                return;
            }
            if msg[0] == b'y' {
                // SAFETY: the app has one thread
                let home = unsafe { &mut *&raw mut screens::HOME_NAME };
                home.1 = (msg.len() - 1).min(home.0.len());
                home.0[..home.1].copy_from_slice(&msg[1..1 + home.1]);
                if self.s.kind == Kind::Menu && self.s.tab_label != cmf_wp2_app::lv::ROOT && self.m.mode == MODE_MUSIC {
                    let App { b, lv, s, .. } = self;
                    let mut flush = |b: &mut Batch| b.submit(lv);
                    if screens::rename_tab(b, &mut flush, s, MODE_MUSIC).is_ok() {
                        let _ = self.flush();
                    }
                }
                return;
            }
            // A piece of a cover picture. While pieces keep coming, the picture is not asked for again.
            // A piece of a block picture. thumb_tick draws it once all of it is here.
            if msg[0] == b'I' {
                return;
            }
            if msg[0] == b'P' {
                if msg.len() > 2 && (2..=4).contains(&msg[2]) {
                    self.art.apply(msg);
                    return;
                }
                if self.photos.apply(msg) && msg[1] == self.thumb_want {
                    self.thumb_retry_at = self.api.now().wrapping_add(THUMB_RETRY_MS);
                }
                return;
            }
            // `E`: what plays on the phone is not what this screen shows (or something started to play while the
            // start screen was up): open its controls. A list the person is looking through stays.
            if msg[0] == b'E' {
                let on_track = self.s.kind == Kind::Player
                    && is_list_mode(self.m.mode);
                if on_track || self.s.kind == Kind::Home {
                    self.resume_at = 0;
                    self.return_to_controls();
                }
                return;
            }
            // `A`: the phone does not know which screen this is (it restarted, or the link dropped): tell it.
            if msg[0] == b'A' {
                self.resume_request_pending = self.s.kind == Kind::Player;
                self.hello_now();
                return;
            }
            // Capture this before clearing it: W is allowed once for a cold launch, but a late W must not
            // pull the user back into Player after they deliberately pressed Back to the list or Home.
            let cold_launch = self.fresh_launch;
            if msg.first() != Some(&b'W') { self.resume_request_pending = false; }
            self.fresh_launch = false;
            // `W mode index playing`: restore the exact Music/Podcast selection that was last opened
            // from this watch. The phone sends the matching list, title, progress and cover colours next.
            if msg.first() == Some(&b'W') && msg.len() >= 4 {
                let mode = msg[1];
                let index = msg[2];
                if is_list_mode(mode) && (index as usize) < MAX_TRACKS {
                    let same_pending = self.resume_player == Some(index)
                        && self.m.mode == mode && self.m.now == index;
                    let same_player = self.s.kind == Kind::Player
                        && self.m.mode == mode && self.m.now == index;
                    let page_resume = self.resume_request_pending
                        && self.s.kind == Kind::Player && self.m.mode == mode;

                    // A duplicate restore must never rebuild the same player. A new page-resume exchange may
                    // legitimately select a different row if the podcast/music session advanced while hidden.
                    if same_pending || same_player {
                        self.resume_request_pending = false;
                        let playing = msg[3] != 0;
                        if self.m.playing != playing {
                            self.m.playing = playing;
                            self.prog_at = self.api.now();
                            if same_player { self.redraw_now(); }
                        }
                        return;
                    }
                    if !cold_launch && !page_resume {
                        return; // stale W from a previous launch/restore after the user navigated away
                    }

                    self.resume_request_pending = false;
                    self.resume_player = Some(index);
                    self.auto_pick_pending = false;
                    self.menu_anchor = 0;
                    self.m.pick(mode);
                    self.m.now = index;
                    self.m.playing = msg[3] != 0;
                    // if the rest of it never arrives, ask again instead of waiting for ever
                    self.resume_at = self.api.now().wrapping_add(RESUME_MS);
                }
                return;
            }
            // A live-media update that was already on its way when the user pressed Back must not pull the
            // model back into Control media (it only counts while that mode is the one being shown).
            if msg.first() == Some(&b'X') && self.m.mode != MODE_EXTERNAL {
                return;
            }
            let refreshed = msg.first() == Some(&b'R');
            let level = self.m.level;
            self.quiet_until = self.api.now().wrapping_add(QUIET_MS);
            let fx = self.m.apply(msg);
            self.media_icon();
            if fx.home {
                self.home_catalog(refreshed);
                return;
            }
            // the phone's echo of a volume we just set by the crown: the crown is ahead of it
            let local = self.api.now().wrapping_sub(self.vol_local_at) < 1500;
            if msg.first() == Some(&b'V') && self.vol_until.is_some() && (local || self.vol_dirty) {
                self.m.level = level;
            }
            // only the music list is kept on the watch; the podcasts come from the phone every time
            if fx.saved && self.m.mode == MODE_MUSIC {
                self.m.fix_order();
                self.save();
            }
            // The restored player opens as soon as its own row has arrived, not after the whole list.
            if let Some(index) = self.resume_player {
                if index < self.m.count && self.m.tracks[index as usize].tlen > 0 && !fx.saved {
                    self.resume_player = None;
                    self.resume_at = 0;
                    self.m.now = index;
                    self.go(Kind::Player);
                }
            }
            if fx.list && self.entering {
                self.entering = false;
                self.m.open_playlist = true;
            }
            // another list arrived: the play-next rows point into the old one
            if fx.list && self.s.kind == Kind::Queue {
                self.go(Kind::Player);
            }
            if fx.list && self.m.count > 0 && fx.saved {
                self.resume_at = 0;
                if let Some(index) = self.resume_player.take() {
                    if index < self.m.count {
                        // Open the track-specific player, not the generic active-session controller. K/Q cover
                        // colours and G progress continue arriving afterwards and update its matching background.
                        self.m.now = index;
                        self.go(Kind::Player);
                    } else if matches!(self.s.kind, Kind::Home | Kind::Wait | Kind::Menu) {
                        self.go(Kind::Menu);
                    }
                } else if self.s.kind == Kind::Wait
                    || (self.s.kind == Kind::Menu && self.m.fingerprint() != self.menu_fp)
                {
                    // The phone sends the whole list again after every hello; the same list is not rebuilt.
                    self.go(Kind::Menu);
                }
            }
            if fx.list && self.m.count == 0 && self.m.empty && self.s.kind == Kind::Wait && !self.wait_empty {
                self.go(Kind::Wait); // the same screen again, now saying that there is nothing to show
            }
            if msg.first() == Some(&b'V') && self.vol_until.is_some() && self.s.kind == Kind::Player {
                self.vol_show();
            }
            if fx.colours {
                match self.s.kind {
                    Kind::Menu => {
                        let App { b, lv, s, m, .. } = self;
                        let mut flush = |b: &mut Batch| b.submit(lv);
                        // restyle only the rows whose colour changed, and send nothing when none did
                        if let Ok(true) = screens::recolour(b, &mut flush, s, m) {
                            let _ = self.flush();
                        }
                    }
                    // the next frame of the glow takes them
                    Kind::Queue => {
                        let App { b, lv, s, m, .. } = self;
                        let mut flush = |b: &mut Batch| b.submit(lv);
                        if let Ok(true) = screens::recolour(b, &mut flush, s, m) {
                            let _ = self.flush();
                        }
                    }
                    Kind::Player | Kind::Wait | Kind::Home => {}
                }
            }
            if self.s.kind == Kind::Player && fx.now {
                self.redraw_now();
            }
            if self.s.kind == Kind::Player && fx.liked {
                let _ = screens::show_liked(&mut self.b, &self.s, self.m.liked);
                let _ = self.flush();
            }
            if fx.progress {
                self.prog_at = self.api.now();
                self.refresh(true);
            }
            if fx.now && self.s.kind == Kind::Player {
                self.refresh(true);
            }
        }

        /// The bottom button's picture follows what the phone says.
        fn media_icon(&mut self) {
            if screens::show_media(&mut self.b, &mut self.s, self.m.playing).unwrap_or(false) {
                let _ = self.flush();
            }
        }

        fn open_popup(&mut self) -> Result<(), LvError> {
            use cmf_wp2_app::lv::{Align, Class, Ev, Flag, Prop, ROOT};
            let b = &mut self.b;
            let back = b.create(Class::Obj, ROOT)?;
            b.size(back, 466, 466)?;
            b.align(back, Align::Center, 0, 0)?;
            b.style(back, Prop::BgColor, 0, 0)?;
            b.style(back, Prop::BgOpa, 0, 255)?;
            b.style(back, Prop::BorderWidth, 0, 0)?;
            b.flags(back, &[], &[Flag::Scrollable])?;
            self.popup[0] = back;
            let t = &self.m.tracks[self.popup_song as usize];
            let first = if self.m.mode != MODE_PLAYLIST || self.inside {
                "Play next"
            } else if &t.artist[..t.alen as usize] == b"On home" {
                "Unpin from home"
            } else {
                "Pin to home"
            };
            for (k, text) in [first, "Delete", "Back"].into_iter().enumerate() {
                let o = b.create(Class::Obj, back)?;
                b.size(o, 300, 84)?;
                b.align(o, Align::Center, 0, (k as i16 - 1) * 100)?;
                b.style(o, Prop::BgColor, 0, 0x2124)?;
                b.style(o, Prop::BgOpa, 0, 255)?;
                b.style(o, Prop::Radius, 0, 42)?;
                b.style(o, Prop::BorderWidth, 0, 0)?;
                b.flags(o, &[Flag::Clickable], &[Flag::Scrollable])?;
                b.events(o, &[Ev::Clicked])?;
                let l = b.create(Class::Label, o)?;
                b.text(l, text)?;
                b.align(l, Align::Center, 0, 0)?;
                self.popup[k + 1] = o;
            }
            Ok(())
        }

        /// One queued name has arrived (`u count index name`); with the last one the play-next list opens.
        fn show_next(&mut self, count: usize, index: usize, name: &str) {
            if !matches!(self.s.kind, Kind::Player | Kind::Queue) {
                return;
            }
            if index < screens::QUEUE_ROWS {
                let mut n = name.len().min(self.up_names[index].len());
                while !name.is_char_boundary(n) {
                    n -= 1;
                }
                self.up_names[index][..n].copy_from_slice(&name.as_bytes()[..n]);
                self.up_lens[index] = n as u8;
            }
            let shown = count.min(screens::QUEUE_ROWS);
            if count == 0 || index + 1 == shown {
                (self.up_count, self.up_focus) = (shown as u8, 0);
                self.go(Kind::Queue);
            }
        }

        fn close_popup(&mut self) {
            if self.popup[0].0 != 0 {
                let _ = self.b.del(self.popup[0]);
                self.popup = [cmf_wp2_app::lv::ROOT; 4];
            }
        }

        /// Repeat gets a disc while it is on; the output button shows where the music plays.
        fn show_extras(&mut self) {
            use cmf_wp2_app::lv::{Flag, Prop};
            if self.s.kind != Kind::Player || self.s.repeat.0 == 0 {
                return;
            }
            let _ = self.b.style(self.s.repeat, Prop::BgOpa, 0, if self.repeating { 80 } else { 0 });
            let _ = self.flush();
        }

        /// Long press anywhere on the player: back, the same as the crown button.
        fn long_press(&mut self, h: u16) {
            if h == 0 {
                return;
            }
            if self.s.kind == Kind::Queue {
                self.long_guard = self.api.now().wrapping_add(LONG_GUARD_MS);
                self.motor.play(SOFT);
                match self.up_rows.iter().position(|r| r.0 == h) {
                    Some(k) => self.send(&[b'D', k as u8]), // the phone answers with the new queue
                    None => self.go(Kind::Player),
                }
                return;
            }
            if self.s.kind == Kind::Menu && self.popup[0].0 == 0 && self.m.mode != MODE_CUSTOM {
                if let Some(slot) = self.s.rows.iter().take(self.s.row_count as usize).position(|r| r.0 == h) {
                    self.long_guard = self.api.now().wrapping_add(LONG_GUARD_MS);
                    self.popup_song = self.s.row_indices[slot];
                    self.motor.play(SOFT);
                    if self.open_popup().is_ok() {
                        let _ = self.flush();
                    }
                    return;
                }
            }
            if self.s.kind != Kind::Player {
                let tabs = self.s.tabs.iter().zip(self.s.tab_modes).take(self.s.tab_count as usize);
                if tabs.into_iter().any(|(t, mode)| t.0 == h && mode == MODE_EXTERNAL) {
                    self.long_guard = self.api.now().wrapping_add(LONG_GUARD_MS);
                    self.motor.play(SOFT);
                    self.return_to_controls();
                }
                return;
            }
            self.fresh_launch = false;
            self.long_guard = self.api.now().wrapping_add(LONG_GUARD_MS);
            self.last_tap_zone = 0;
            self.motor.play(SOFT);
            if self.m.mode == MODE_EXTERNAL { self.leave_controls() } else { self.go(Kind::Menu) }
        }

        /// A double tap on the cover saves the song (or takes it off the saved ones): the heart shows in place of
        /// play / pause for a moment.
        fn art_tap(&mut self, h: u16) {
            let now = self.api.now();
            if self.last_tap_zone != h || now.wrapping_sub(self.last_tap_at) > DOUBLE_TAP_MS {
                self.last_tap_zone = h;
                self.last_tap_at = now;
                return;
            }
            self.last_tap_zone = 0;
            if self.m.toggle_liked() {
                self.motor.play(SOFT);
                self.send(b"l");
                let _ = screens::flash_heart(&mut self.b, &self.s, true, self.m.liked == LIKED_YES, self.m.playing);
                let _ = self.flush();
                self.flash_until = now.wrapping_add(FLASH_MS) | 1;
            }
        }

        /// The player's cover: asked for once the player is up, drawn when all of it is here; the heart flash ends.
        fn art_tick(&mut self) {
            if self.s.kind != Kind::Player {
                return;
            }
            let now = self.api.now();
            if self.flash_until != 0 && after(now, self.flash_until) {
                self.flash_until = 0;
                let _ = screens::flash_heart(&mut self.b, &self.s, false, false, self.m.playing);
                let _ = self.flush();
            }
            let external = self.m.mode == MODE_EXTERNAL;
            let idx = if external { photo::EXTERNAL } else { self.m.now };
            if self.blocks || idx == NONE || !(external || is_list_mode(self.m.mode)) {
                return;
            }
            if external {
                // another title / artist: the old picture goes and the phone is asked again
                let t = &self.m.tracks[0];
                let mut sig: u32 = 0x811C_9DC5;
                for &c in t.title[..t.tlen as usize].iter().chain(&[0u8]).chain(t.artist[..t.alen as usize].iter()) {
                    sig = (sig ^ c as u32).wrapping_mul(0x0100_0193);
                }
                if sig != self.ext_sig {
                    self.ext_sig = sig;
                    self.art.forget(idx);
                    self.art_retry_at = 0;
                    if self.art_drawn != NONE {
                        self.art_drawn = NONE;
                        if screens::hide_art(&mut self.b, &mut self.s).is_ok() {
                            let _ = self.flush();
                        }
                    }
                }
            }
            if self.art_drawn != NONE && self.art_drawn != idx {
                // another song: its cover comes
                self.art_drawn = NONE;
                if screens::hide_art(&mut self.b, &mut self.s).is_ok() {
                    let _ = self.flush();
                }
            }
            if self.art_miss_idx != idx {
                self.art_miss_idx = idx;
                self.art_misses = 0;
            }
            match self.art.status(idx) {
                Status::Unknown | Status::Waiting => {
                    if self.art_retry_at == 0 || after(now, self.art_retry_at) {
                        self.art.begin(idx);
                        self.send(&photo::art_request(idx));
                        self.art_retry_at = now.wrapping_add(THUMB_RETRY_MS) | 1;
                    }
                }
                // the picture comes first; its corners follow the glow's colour as the light rises behind it
                Status::Ready if self.art_drawn != idx || self.art_ver != self.art.ver => {
                    // the picture is taken off before its pixels are written again
                    if screens::hide_art(&mut self.b, &mut self.s).is_err() || self.flush().is_err() {
                        return;
                    }
                    let Some((kind, q, data)) = self.art.held(idx) else {
                        self.art.forget(idx);
                        self.art_retry_at = 0;
                        return;
                    };
                    // SAFETY: the only mutable use of the buffer, and no picture uses it now
                    let px = unsafe { &mut *&raw mut PHOTO_PX };
                    if photo::draw(self.work, kind, q, data, 0, px).is_none() {
                        // a picture that cannot be drawn is asked for again, not waited on for ever
                        self.art.forget(idx);
                        self.art_retry_at = 0;
                        return;
                    }
                    let (w, h) = photo::size(kind);
                    // SAFETY: the buffer lives as long as the app
                    let px: &'static [u16] = unsafe { core::slice::from_raw_parts((&raw const PHOTO_PX).cast::<u16>(), w * h) };
                    let shown = {
                        let App { b, lv, s, glow, .. } = self;
                        let mut flush = |b: &mut Batch| b.submit(lv);
                        screens::show_art(b, &mut flush, s, px, w, h, glow.corner_colour()).is_ok()
                    };
                    if shown && self.flush().is_ok() {
                        self.art_drawn = idx;
                        self.art_ver = self.art.ver;
                    }
                }
                Status::NoCover => {
                    if self.art_drawn != NONE {
                        self.art_drawn = NONE;
                        if screens::hide_art(&mut self.b, &mut self.s).is_ok() {
                            let _ = self.flush();
                        }
                    }
                    // "no cover" may only mean the phone did not have it yet: ask again, 3 s apart, three times
                    if self.art_misses < 3 && self.art_retry_at != 0 && after(now, self.art_retry_at.wrapping_add(1800)) {
                        self.art_misses += 1;
                        self.art.forget(idx);
                        self.art_retry_at = 0;
                    }
                }
                _ => {}
            }
        }

        /// A tap on the empty left / right half of the player: a second one soon after seeks -5 s / +5 s.
        fn zone_tap(&mut self, h: u16) {
            let now = self.api.now();
            if self.last_tap_zone == h && now.wrapping_sub(self.last_tap_at) <= DOUBLE_TAP_MS {
                self.last_tap_zone = 0;
                let delta = if h == self.s.seek_right.0 { SEEK_S } else { -SEEK_S };
                let elapsed = self.m.elapsed(self.since());
                if let Some((permille, target)) = self.m.seek_permille(elapsed, delta) {
                    self.motor.play(SOFT);
                    self.send(&[b'k', (permille & 0xFF) as u8, (permille >> 8) as u8]);
                    self.m.pos = target;
                    self.prog_at = now;
                    self.refresh(true);
                }
            } else {
                self.last_tap_zone = h;
                self.last_tap_at = now;
            }
        }

        fn click(&mut self, h: u16) {
            if self.s.kind == Kind::Queue {
                if after(self.api.now(), self.long_guard) && h != 0 {
                    self.motor.play(SOFT);
                    if let Some(k) = self.up_rows.iter().position(|r| r.0 == h) {
                        self.send(&[b'Q', k as u8]); // play this one now
                    }
                    self.go(Kind::Player);
                }
                return;
            }
            if self.s.kind == Kind::Player && h != 0 && h == self.s.queue.0 {
                self.motor.play(SOFT);
                self.send(b"u");
                return;
            }
            if self.popup[0].0 != 0 {
                if !after(self.api.now(), self.long_guard) {
                    return;
                }
                let index = self.popup_song;
                if h == self.popup[1].0 {
                    self.send(&[b'q', index]);
                } else if h == self.popup[2].0 {
                    self.send(&[b'x', index]);
                } else if h != self.popup[3].0 {
                    return;
                }
                self.motor.play(SOFT);
                self.close_popup();
                let _ = self.flush();
                return;
            }
            if self.s.kind == Kind::Player && h != 0 && h == self.s.repeat.0 {
                self.repeating = !self.repeating;
                self.motor.play(SOFT);
                self.send(&[b'r', self.repeating as u8]);
                self.show_extras();
                return;
            }
            if !after(self.api.now(), self.long_guard) {
                return; // the release of a long press
            }
            self.fresh_launch = false;
            // A page cannot rely on the watch's normal back action, so each inner screen owns a visible back target.
            if h != 0 && h == self.s.back.0 {
                self.motor.play(SOFT);
                match self.s.kind {
                    Kind::Player if self.m.mode == MODE_EXTERNAL => self.leave_controls(),
                    Kind::Player => self.go(Kind::Menu),
                    Kind::Menu | Kind::Wait => self.home(),
                    Kind::Queue => self.go(Kind::Player),
                    Kind::Home => {}
                }
                return;
            }
            if self.s.kind == Kind::Home {
                if !after(self.api.now(), self.tap_guard) {
                    return;
                }
                if let Some(slot) = self.s.rows.iter().take(self.s.home_count as usize).position(|r| r.0 == h) {
                    self.motor.play(SOFT);
                    match self.s.home_modes[slot] {
                        MODE_MUSIC => self.pick(MODE_MUSIC),
                        MODE_PODCAST => self.pick(MODE_PODCAST),
                        MODE_CUSTOM => self.pick(MODE_CUSTOM),
                        MODE_PLAYLIST => self.pick(MODE_PLAYLIST),
                        MODE_EXTERNAL => self.return_to_controls(),
                        _ => {}
                    }
                }
                return;
            }
            if self.s.kind == Kind::Menu {
                if let Some(k) = self.s.tabs.iter().take(self.s.tab_count as usize).position(|t| h != 0 && t.0 == h) {
                    let mode = self.s.tab_modes[k];
                    if mode == MODE_EXTERNAL {
                        // the bottom button: a tap plays or pauses (a long press opens the controls)
                        if after(self.api.now(), self.long_guard) {
                            self.motor.play(SOFT);
                            self.send(b"p");
                            self.m.playing = !self.m.playing;
                            self.media_icon();
                        }
                        return;
                    }
                    if mode != self.m.mode {
                        self.motor.play(SOFT);
                        self.inside = false;
                        self.m.open_playlist = false;
                        self.entering = false;
                        self.pick(mode);
                    }
                    if mode == MODE_PLAYLIST {
                        self.inside = false;
                        self.m.open_playlist = false;
                        self.entering = false;
                        self.send(&[b's', 255]);
                    }
                    return;
                }
                if h != 0 && h == self.s.dice.0 {
                    // the dice: a random song of the list (not the one already playing, when there is another)
                    let n = self.m.count as u32;
                    if n == 0 || self.m.mode == MODE_CUSTOM || self.m.mode == MODE_PLAYLIST {
                        return;
                    }
                    self.motor.play(SOFT);
                    self.rng = self.rng.wrapping_mul(1_664_525).wrapping_add(1_013_904_223) ^ self.api.now();
                    let mut index = ((self.rng >> 8) % n) as u8;
                    if n > 1 && index == self.m.now {
                        index = ((index as u32 + 1) % n) as u8;
                    }
                    self.send(&[b's', index]);
                    self.m.now = index;
                    self.m.playing = true;
                    self.m.pos = 0;
                    self.m.dur = 0;
                    self.prog_at = self.api.now();
                    self.go(Kind::Player);
                    return;
                }
                if let Some(slot) = self.s.rows.iter().take(self.s.row_count as usize).position(|r| r.0 == h) {
                    self.motor.play(SOFT);
                    let index = self.s.row_indices[slot];
                    self.send(&[b's', index]);
                    if self.m.mode == MODE_PLAYLIST {
                        // a playlist opens; a song in it plays and the list stays (the bottom button controls it)
                        if !self.inside {
                            self.inside = true;
                            self.entering = true;
                            self.menu_anchor = 0;
                        }
                        return;
                    }
                    if self.m.mode == MODE_CUSTOM {
                        // Custom entries execute their phone-side URL action; there is no media player screen.
                        return;
                    }
                    // The song/show that already plays: open its controls without restarting it.
                    if self.m.now != index {
                        self.m.now = index;
                        self.m.playing = true;
                        self.m.pos = 0;
                        self.m.dur = 0;
                        self.prog_at = self.api.now();
                    }
                    self.go(Kind::Player);
                }
                return;
            }
            if self.s.kind != Kind::Player || h == 0 {
                return;
            }
            if h == self.s.seek_left.0 || h == self.s.seek_right.0 {
                self.zone_tap(h);
                return;
            }
            if h == self.s.art_zone.0 {
                self.art_tap(h);
                return;
            }
            self.last_tap_zone = 0;
            if h == self.s.heart.0 {
                if self.m.toggle_liked() {
                    self.motor.play(SOFT);
                    self.send(b"l");
                    let _ = screens::show_liked(&mut self.b, &self.s, self.m.liked);
                    let _ = self.flush();
                }
            } else if h == self.s.vol.0 {
                self.motor.play(SOFT);
                self.vol_toggle();
            } else if h == self.s.play.0 {
                self.motor.play(SOFT);
                self.m.pos = self.m.elapsed(self.since()).min(u16::MAX as u32) as u16;
                self.prog_at = self.api.now();
                self.m.playing = !self.m.playing;
                self.send(b"p");
                self.redraw_now();
            } else if h == self.s.next.0 || h == self.s.prev.0 {
                self.motor.play(SOFT);
                let fwd = h == self.s.next.0;
                self.send(if fwd { b"n" } else { b"b" });
                if self.m.mode == MODE_PODCAST || self.m.mode == MODE_EXTERNAL {
                    // The phone plays the next/previous podcast episode or active system media item
                    // and sends fresh metadata when Android reports the new item.
                    return;
                }
                let c = self.m.count;
                if c > 0 && self.m.now != NONE {
                    self.m.now = if fwd { (self.m.now + 1) % c } else { (self.m.now + c - 1) % c };
                    self.m.playing = true;
                    self.m.pos = 0;
                    self.m.dur = 0;
                    self.prog_at = self.api.now();
                    self.redraw_now();
                    self.refresh(true);
                }
            }
        }
    }

    fn main(api: &'static Api) -> i32 {
        let Some(lv) = api.lv() else { return -95 }; // loader older than ABI 1.2
        let Some(mut b) = Batch::new() else { return -1 };
        let initial_hello_id = api.now().max(1);
        let mut app = App {
            api,
            lv,
            b,
            s: Screen::empty(),
            motor: Motor::new(api),
            m: unsafe { &mut *&raw mut MODEL },
            prog_at: api.now(),
            last_pct: -1,
            sweep: 0,
            sweep_at: 0,
            sweep_ms: 0,
            last_min: u16::MAX,
            page: api.on_page(),
            heard: false,
            paused: false,
            tide_next: api.now(),
            glow: screens::Glow::new(),
            next_hello: api.now(),
            held: core::cell::RefCell::new(Held::new()),
            hello_id: initial_hello_id,
            resume_at: 0,
            tap_guard: 0,
            got_catalog: false,
            vol_until: None,
            quiet_until: 0,
            last_tick: 0,
            saved_sum: 0,
            vol_dirty: false,
            vol_sent_at: api.now(),
            vol_local_at: api.now(),
            menu_anchor: 0,
            pending_focus_row: -1,
            pending_focus_handle: 0,
            pending_focus_at: api.now(),
            focus_accept_at: api.now(),
            fresh_launch: true,
            resume_player: None,
            resume_request_pending: false,
            auto_pick_pending: true,
            auto_at: None,
            hello_tries: 0,
            home_built: 0xFF,
            menu_fp: 0,
            wait_empty: false,
            last_tap_zone: 0,
            last_tap_at: 0,
            long_guard: 0,
            repeating: false,
            inside: false,
            entering: false,
            popup: [cmf_wp2_app::lv::ROOT; 4],
            popup_song: 0,
            up_rows: [cmf_wp2_app::lv::ROOT; 8],
            up_names: [[0; 48]; screens::QUEUE_ROWS],
            up_lens: [0; screens::QUEUE_ROWS],
            up_count: 0,
            up_focus: 0,
            thumbs_fp: 0,
            photos: unsafe { &mut *&raw mut PHOTOS },
            art: unsafe { &mut *&raw mut ART },
            art_drawn: NONE,
            art_ver: 0,
            ext_sig: 0,
            art_retry_at: 0,
            art_misses: 0,
            art_miss_idx: NONE,
            flash_until: 0,
            quit: false,
            say: false,
            say_at: 0,
            tabs_built: 0,
            rng: 0x9E37_79B9,
            blocks: false,
            work: unsafe { &mut *&raw mut PHOTO_WORK },
            drawn_version: (0, false),
            thumb_want: NONE,
            thumb_ask_at: 0,
            crown_hold_until: 0,
            pulse_start: 0,
            pulse_next: 0,
            thumb_retry_at: 0,
        };
        // A new app instance starts from Home even if the loader reuses the process and static allocation.
        // Reset field-by-field: constructing a temporary Model here would put the full 50-track table
        // (several KB) on the watch's small app stack and can reset the watch before the UI opens.
        app.m.reset();
        app.photos.clear();
        if screens::fonts(&mut app.b).and_then(|_| app.flush()).is_err() {
            return 1;
        }
        if screens::theme(&mut app.b).is_err() {
            return 2;
        }
        api.own_back(true);
        {
            // the tabs the phone offered last time: shown at once, before it has answered
            let buf = unsafe { &mut *&raw mut STORE };
            let n = (api.load(buf).max(0) as usize).min(buf.len());
            app.m.load_pref(&buf[..n]);
        }
        // The phone will return a dynamic category catalog; a single available category opens automatically.
        app.return_to_controls();
        let mut msg = [0u8; MSG_MAX];
        loop {
            let now = api.now();
            if !app.heard && after(now, app.next_hello) {
                app.hello();
            }
            if !app.say && matches!(app.s.kind, Kind::Home | Kind::Wait) && after(now, app.say_at) {
                app.say = true;
                let kind = app.s.kind;
                app.go(kind);
            }
            if app.resume_at != 0 && after(now, app.resume_at) {
                if app.resume_player.is_some() {
                    app.resume_at = now.wrapping_add(RESUME_MS);
                    app.hello();
                } else {
                    app.resume_at = 0;
                }
            }
            app.pump();
            app.motor.update();
            // wake for the motor, the next second of the song, the clock, the volume, or the next hello
            let mut wait = if app.heard { u32::MAX } else { app.next_hello.wrapping_sub(now).min(HELLO_MAX_MS) };
            if app.resume_at != 0 {
                wait = wait.min(app.resume_at.wrapping_sub(now).min(RESUME_MS));
            }
            if app.held.borrow().n != 0 {
                wait = wait.min(60); // the outbox was full: try again soon
            }
            if !app.say && matches!(app.s.kind, Kind::Home | Kind::Wait) {
                wait = wait.min(app.say_at.wrapping_sub(now).min(SAY_MS));
            }
            if app.s.kind == Kind::Player {
                wait = wait.min(if app.m.playing { RING_STEP_MS - app.since() % RING_STEP_MS } else { IDLE_MS });
            }
            if app.sweep != 0 && app.s.kind == Kind::Player {
                app.refresh(false);
                wait = wait.min(if app.sweep == 2 { 25 } else { 60 });
            }
            if let Some(w) = app.motor.wait() {
                wait = wait.min(w);
            }
            if app.s.kind == Kind::Player && !app.paused {
                wait = wait.min(app.tide_next.wrapping_sub(now).min(if app.glow.light == screens::Light::On { LIGHT_IDLE_MS } else { TIDE_MS }));
            }
            if let Some(w) = app.vol_wait() {
                wait = wait.min(w);
            }
            if app.pending_focus_row >= 0 {
                let elapsed = now.wrapping_sub(app.pending_focus_at);
                let remaining = FOCUS_SETTLE_MS.saturating_sub(elapsed);
                wait = wait.min(remaining.max(1));
            }
            if let Some(w) = app.thumb_wait() {
                wait = wait.min(w);
            }
            if app.quit {
                break;
            }
            let ev = api.event(wait.max(1));
            app.motor.update();
            app.refresh(false);
            app.vol_tick();
            app.art_tick();
            // the glow holds still while the ring sweeps: one thing moving at a time
            if app.s.kind == Kind::Player && !app.paused && app.sweep != 2 && after(api.now(), app.tide_next) {
                let t = api.now();
                // the glow comes after the cover: it waits while the cover is still on its way (but not for ever)
                let cover = if app.m.mode == MODE_EXTERNAL { photo::EXTERNAL } else { app.m.now };
                let hold = app.art_drawn != cover
                    && matches!(app.art.status(cover), Status::Unknown | Status::Waiting | Status::Ready)
                    && t.wrapping_sub(app.glow.born) < 3000;
                let framed = app.glow.frame(&mut app.b, &app.s, app.m, t, hold).is_ok();
                let corner = app.glow.corner_colour();
                let _ = screens::art_corners_follow(&mut app.b, &mut app.s, corner);
                if framed && !app.b.bytes().is_empty() {
                    let _ = app.flush();
                }
                app.tide_next = api.now().wrapping_add(if app.glow.light == screens::Light::On { LIGHT_IDLE_MS } else { TIDE_MS });
            }
            let Some(e) = ev else {
                app.commit_focus(false);
                app.thumb_tick();
                continue;
            };
            match e.kind {
                BUTTON => {
                    app.fresh_launch = false;
                    match app.s.kind {
                    Kind::Player if app.m.mode == MODE_EXTERNAL => app.leave_controls(),
                    Kind::Player => app.go(Kind::Menu),
                    Kind::Menu | Kind::Wait => app.home(),
                    Kind::Queue => app.go(Kind::Player),
                    Kind::Home => break,
                    }
                }
                PAUSE => {
                    app.paused = true;
                    app.motor.off();
                    // The loader rejects host messages while paused. Do not keep asking the phone (and
                    // accumulating stale replies); RESUME starts one fresh, identified exchange instead.
                    app.heard = true;
                    app.hello_tries = 0;
                    app.resume_at = 0;
                    app.resume_request_pending = false;
                }
                RESUME => {
                    app.paused = false;
                    app.tide_next = api.now();
                    app.hello_id = app.hello_id.wrapping_add(1);
                    if app.hello_id == 0 { app.hello_id = 1; }
                    app.resume_request_pending = app.s.kind == Kind::Player;
                    app.heard = false;
                    app.hello_tries = 0;
                    app.next_hello = api.now();
                }
                CROWN => app.crown(e.delta),
                LV => {
                    let h = e.x as u16;
                    match e.y {
                        CLICKED => app.click(h),
                        LONG_PRESSED => app.long_press(h),
                        FOCUSED => app.focus_tick(e.x as u16, e.delta),
                        _ => {}
                    }
                }
                MESSAGE => {
                    app.heard = true;
                    app.hello_tries = 0;
                    // Keep fresh_launch set until phone() examines the first payload. Android sends W first
                    // for a saved player restore; phone() captures the cold-launch permission exactly once.
                    while let Some(m) = api.recv(&mut msg) {
                        app.phone(m);
                    }
                    // any message counts as an answer, except while the start screen still waits for its catalog:
                    // the phone has to hear the hello that tells it the watch left Control media
                    // (the same for a list still on its way: a lost hello was never asked again once any other message
                    // had come, which left the screen waiting until the app was restarted)
                    if (app.s.kind == Kind::Home && !app.got_catalog) || app.s.kind == Kind::Wait {
                        app.heard = false;
                    }
                }
                _ => {}
            }
            app.commit_focus(false);
            app.thumb_tick();
        }
        app.motor.off();
        0
    }
}
