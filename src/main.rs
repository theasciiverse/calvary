mod audio;
mod campaign;
mod balance;
mod chase;
mod debris;
mod cmap;
mod editor;
mod film;
mod game;
mod input;
mod level;
mod render;
mod rules;
mod models;
mod mosaic;
mod picture;
mod settings;
mod sprites;
mod tank;
mod terrain;
mod title;
mod world;

use game::{Game, DT, LEVELS};
use input::Input;
use ratatui::crossterm::event::{
    self, DisableMouseCapture, EnableMouseCapture, Event, KeyboardEnhancementFlags, MouseButton, MouseEventKind, PopKeyboardEnhancementFlags,
    PushKeyboardEnhancementFlags,
};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::supports_keyboard_enhancement;
use ratatui::DefaultTerminal;
use std::io;
use std::time::{Duration, Instant};

const SNAPSHOT_EVERY: Duration = Duration::from_millis(500);

fn main() -> io::Result<()> {
    // Session logging: RUST_LOG=debug calvary 2>calvary.log
    env_logger::init();
    let arg = std::env::args().nth(1);
    if arg.as_deref() == Some("--info") {
        print_info();
        return Ok(());
    }
    let args: Vec<String> = std::env::args().skip(1).collect();
    // the picture mode: as saved, or `--picture half|quadrant|sextant|octant|mosaic`
    // for this run only
    picture::load();
    settings::load();
    // `--speed normal|fast|faster`: the game speed for this run only
    if let Some(i) = args.iter().position(|a| a == "--speed") {
        match args.get(i + 1).and_then(|v| settings::Speed::parse(v)) {
            Some(s) => settings::set_speed(s),
            None => {
                eprintln!("usage: calvary --speed {}", settings::SPEEDS.map(|s| s.name()).join("|"));
                std::process::exit(2);
            }
        }
    }
    if let Some(i) = args.iter().position(|a| a == "--picture") {
        match args.get(i + 1).and_then(|v| picture::Picture::parse(v)) {
            Some(p) => picture::set(p),
            None => {
                eprintln!("usage: calvary --picture {}", picture::ALL.map(|p| p.name()).join("|"));
                std::process::exit(2);
            }
        }
    }
    // `--export NAME OUT.cmap`: write a bundled level in Calvary's own format
    if let Some(i) = args.iter().position(|a| a == "--export") {
        let (Some(name), Some(out)) = (args.get(i + 1), args.get(i + 2)) else {
            eprintln!("usage: calvary --export LEVEL OUT.cmap   (levels: {})", LEVELS.iter().map(|l| l.name).collect::<Vec<_>>().join(", "));
            std::process::exit(2);
        };
        let src = LEVELS.iter().find(|l| l.name == name).ok_or_else(|| io::Error::other(format!("no bundled level {name}")))?;
        let level = level::Level::parse(src.data).map_err(io::Error::other)?;
        let text = cmap::export(&level, src.name, Some(audio::track_for_level(src.name)), terrain::tile_name_for).map_err(io::Error::other)?;
        std::fs::write(out, text)?;
        println!("{name} -> {out}");
        return Ok(());
    }
    // `--edit MAP.cmap` or `--new NAME WxH TILE [PATH]`: the map editor
    let edit = if let Some(i) = args.iter().position(|a| a == "--edit") {
        let path = args.get(i + 1).ok_or_else(|| io::Error::other("usage: calvary --edit MAP.cmap"))?;
        let (level, name, music) = cmap::parse(&std::fs::read_to_string(path)?).map_err(|e| io::Error::other(format!("{path}: {e}")))?;
        Some(editor::Editor::new(path, level, name, music))
    } else if let Some(i) = args.iter().position(|a| a == "--new") {
        let usage = || io::Error::other("usage: calvary --new NAME WxH TILE [PATH]   e.g. --new delphi 120x120 grassfull");
        let name = args.get(i + 1).ok_or_else(usage)?;
        let (w, h) = args.get(i + 2).and_then(|d| d.split_once('x')).and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).ok_or_else(usage)?;
        let tile = args.get(i + 3).ok_or_else(usage)?;
        let path = args.get(i + 4).cloned().unwrap_or_else(|| format!("maps/{name}.cmap"));
        if std::path::Path::new(&path).exists() {
            return Err(io::Error::other(format!("{path} exists; open it with --edit")));
        }
        if !(4..=1000).contains(&w) || !(4..=1000).contains(&h) {
            return Err(io::Error::other("a map is 4 to 1000 cells wide and high"));
        }
        if !terrain::tile_names().iter().any(|n| n == tile) {
            return Err(io::Error::other(format!("no tile called {tile}; try grassfull, snow1, seawaterfull2")));
        }
        Some(editor::Editor::new(&path, editor::Editor::blank(w, h, tile), name.clone(), None))
    } else {
        None
    };
    if let Some(mut ed) = edit {
        // F5 in the editor plays the map: the battle needs sound and input
        // like any other, so both are opened up front
        let mut audio = audio::Audio::new(args.iter().any(|a| a == "--mute"));
        let (mut terminal, mut input) = open_terminal()?;
        let result = loop {
            match editor::run(&mut terminal, ed) {
                Ok(editor::Exit::Quit) => break Ok(()),
                Ok(editor::Exit::Play(back, at)) => {
                    log::info!("editor: test-play, supertank at {at:?}");
                    let r = run(&mut terminal, &mut audio, &mut input, 0, Some(back.map_for_play()), at, Mode::TestPlay);
                    audio.stop_music();
                    input.quit = false;
                    input.escape = false;
                    if let Err(e) = r {
                        break Err(e);
                    }
                    // even Ctrl+C only ends the test-play: the editor may
                    // hold unsaved work
                    input.exit_app = false;
                    ed = *back;
                }
                Err(e) => break Err(e),
            }
        };
        close_terminal();
        return result;
    }
    // `--film FILE`: watch a recorded film
    if let Some(i) = args.iter().position(|a| a == "--film") {
        let path = args.get(i + 1).ok_or_else(|| io::Error::other("usage: calvary --film FILE.cfilm"))?;
        let film = film::Film::parse(&std::fs::read(path)?).map_err(|e| io::Error::other(format!("{path}: {e}")))?;
        let mut terminal = ratatui::init();
        let result = watch_film(&mut terminal, &film);
        ratatui::restore();
        return result;
    }
    // a .cmap path plays that map
    let map = match args.iter().find(|a| a.ends_with(".cmap")) {
        Some(path) => {
            let text = std::fs::read_to_string(path)?;
            Some(cmap::parse(&text).map_err(|e| io::Error::other(format!("{path}: {e}")))?)
        }
        None => None,
    };
    let start = args.iter().find_map(|a| LEVELS.iter().position(|l| l.name == *a)).unwrap_or(0);
    // developer aid: `--at X,Y` starts the supertank at a map position
    let at = args.iter().position(|a| a == "--at").and_then(|i| args.get(i + 1)).and_then(|v| {
        let (x, y) = v.split_once(',')?;
        Some((x.parse::<f32>().ok()?, y.parse::<f32>().ok()?))
    });
    // open audio before the alternate screen, so any ALSA chatter lands above it
    let mut audio = audio::Audio::new(args.iter().any(|a| a == "--mute"));
    log::info!("audio available {} muted {}", audio.available(), audio.muted);
    let (mut terminal, mut input) = open_terminal()?;
    // a level, map or position on the command line starts that battle
    // directly; otherwise the title, and back to it after each battle
    let direct = map.is_some() || at.is_some() || args.iter().any(|a| LEVELS.iter().any(|l| l.name == *a));
    let result = if direct {
        run(&mut terminal, &mut audio, &mut input, start, map, at, Mode::Battle).map(|_| ())
    } else {
        let mut first = !args.iter().any(|a| a == "--no-intro");
        let mut credits = false;
        loop {
            let from = if credits { title::Start::Credits } else if first { title::Start::Opening } else { title::Start::Title };
            let choice = title::run(&mut terminal, &mut audio, &mut input, from);
            first = false;
            credits = false;
            let r = match choice {
                Ok(title::Choice::Campaign(i)) => play_campaign(&mut terminal, &mut audio, &mut input, i).map(|done| credits = done),
                Ok(title::Choice::Level(i)) => run(&mut terminal, &mut audio, &mut input, i, None, None, Mode::Battle).map(|_| ()),
                Ok(title::Choice::Map(path)) => match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| cmap::parse(&t)) {
                    Ok(m) => run(&mut terminal, &mut audio, &mut input, 0, Some(m), None, Mode::Battle).map(|_| ()),
                    // a map that does not read is no reason to leave
                    Err(e) => notice(&mut terminal, &format!("{path} cannot be played: {e}")),
                },
                Ok(title::Choice::Quit) => break Ok(()),
                Err(e) => break Err(e),
            };
            if r.is_err() || input.exit_app {
                break r;
            }
            input.quit = false;
            input.escape = false;
        }
    };
    close_terminal();
    result
}

/// Whether the terminal took the kitty keyboard flags, for putting it back.
static KITTY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The screen, exact keys where the terminal has them, the mouse and the pad.
/// A panic puts all of it back too, so the shell gets a sane terminal and
/// the message.
fn open_terminal() -> io::Result<(DefaultTerminal, Input)> {
    let terminal = ratatui::init();
    let kitty = supports_keyboard_enhancement().unwrap_or(false);
    if kitty {
        // (the alternate keys carry what Shift makes of a key on the
        // player's own layout: without them `?` and `_` never arrive)
        let flags = KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES
            | KeyboardEnhancementFlags::REPORT_EVENT_TYPES
            | KeyboardEnhancementFlags::REPORT_ALTERNATE_KEYS
            | KeyboardEnhancementFlags::REPORT_ALL_KEYS_AS_ESCAPE_CODES;
        execute!(io::stdout(), PushKeyboardEnhancementFlags(flags))?;
        KITTY.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    log::info!("start kitty_keyboard={kitty}");
    // clicks switch routes at junctions, like the original's strategy mode
    execute!(io::stdout(), EnableMouseCapture)?;
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        release_terminal();
        hook(info);
    }));
    // (the Windows console always says when a key is let go)
    let mut input = Input::new(kitty || cfg!(windows));
    input.open_pad();
    Ok((terminal, input))
}

fn release_terminal() {
    let _ = execute!(io::stdout(), DisableMouseCapture);
    if KITTY.swap(false, std::sync::atomic::Ordering::Relaxed) {
        let _ = execute!(io::stdout(), PopKeyboardEnhancementFlags);
    }
}

fn close_terminal() {
    release_terminal();
    ratatui::restore();
}

/// One message on an empty screen, until a key or click.
fn notice(terminal: &mut DefaultTerminal, text: &str) -> io::Result<()> {
    use ratatui::widgets::{Paragraph, Wrap};
    loop {
        terminal.draw(|f| f.render_widget(Paragraph::new(format!("{text}\n\nAny key: back to the title")).wrap(Wrap { trim: false }), f.area()))?;
        match event::read()? {
            Event::Key(k) if k.kind == event::KeyEventKind::Press && !matches!(k.code, event::KeyCode::Modifier(_)) => return Ok(()),
            Event::Mouse(m) if matches!(m.kind, MouseEventKind::Down(_)) => return Ok(()),
            _ => {}
        }
    }
}

/// The campaign from mission `index`: briefing, battle, the result screen,
/// then the next mission or another try, until the player backs out. After
/// the last mission is won, the epilogue; `Ok(true)` then, for the credits.
fn play_campaign(terminal: &mut DefaultTerminal, audio: &mut audio::Audio, input: &mut Input, mut index: usize) -> io::Result<bool> {
    loop {
        if campaign::briefing(terminal, audio, input, index)? == campaign::Pick::Back || input.exit_app {
            return Ok(false);
        }
        loop {
            let m = &campaign::MISSIONS[index];
            log::info!("campaign: mission {} {}", m.number, m.title);
            let map = campaign::map(m).map_err(io::Error::other)?;
            let (outcome, verdict) = run(terminal, audio, input, 0, Some(map), None, Mode::Campaign(m.objective))?;
            input.quit = false;
            input.escape = false;
            let won = outcome == world::Outcome::Won;
            // before anything else: a won mission counts even when the player
            // leaves with Ctrl+C
            if won {
                campaign::unlock_after(index);
            }
            if outcome == world::Outcome::Playing || input.exit_app {
                // left mid-battle
                return Ok(false);
            }
            audio.play_music(if won { "Splash_Screen_Opus.mp3" } else { "Norway_Nephelim_Battle.mp3" });
            if campaign::result(terminal, input, index, won, &verdict)? == campaign::Pick::Back || input.exit_app {
                return Ok(false);
            }
            if won && index + 1 == campaign::MISSIONS.len() {
                campaign::epilogue(terminal, audio, input)?;
                return Ok(!input.exit_app);
            }
            if won {
                index += 1;
                break;
            }
        }
    }
}

/// How a battle was started.
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    /// From the title or the command line.
    Battle,
    /// With the mission's objective.
    Campaign(&'static str),
    /// From the map editor (F5): back to it on Esc.
    TestPlay,
}

/// One battle. Returns how it ended (`Playing` when left before the end) and
/// why. In the campaign and a test-play the level keys are off; in the
/// campaign a decided battle ends on its own a few seconds later.
fn run(
    terminal: &mut DefaultTerminal,
    audio: &mut audio::Audio,
    input: &mut Input,
    start: usize,
    mut map: Option<(level::Level, String, Option<String>)>,
    at: Option<(f32, f32)>,
    mode: Mode,
) -> io::Result<(world::Outcome, String)> {
    let campaign = matches!(mode, Mode::Campaign(_));
    input.reset();
    let mut game = match &map {
        Some((level, name, music)) => {
            audio.play_music(music.as_deref().unwrap_or(audio::track_for_level(name)));
            Game::from_level(name, level)
        }
        None => {
            audio.play_music(audio::track_for_level(LEVELS[start].name));
            Game::new(start).map_err(io::Error::other)?
        }
    };
    if let Some((x, y)) = at {
        game.tank.x = x;
        game.tank.y = y;
    }
    game.campaign = campaign;
    if let Mode::Campaign(objective) = mode {
        game.objective = Some(objective);
    }
    // the briefing has said what to do, or the map maker knows the keys;
    // the help window stays for F1
    if mode != Mode::Battle {
        game.help = false;
    }
    let mut decided: Option<Instant> = None;
    // F12 records a film of the battle (see `film.rs`)
    let mut recorder: Option<film::Recorder> = None;
    let save_film = |rec: film::Recorder, map: Option<&str>, game: &mut Game| {
        let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let name = match map {
            Some(name) => name.to_string(),
            None => LEVELS[game.level_index].name.to_string(),
        };
        let path = std::path::PathBuf::from(format!("films/{name}-{secs}.cfilm"));
        match rec.save(&path) {
            Ok(()) => {
                log::info!("film saved {} ({} ticks)", path.display(), rec.ticks);
                game.world.say(format!("Film saved: {} ({:.0} s)", path.display(), rec.ticks as f32 * DT));
            }
            Err(e) => {
                log::warn!("film not saved: {e}");
                game.world.say(format!("Film not saved: {e}"));
            }
        }
    };
    let every: u32 = std::env::var("CALVARY_DRAW_EVERY").ok().and_then(|n| n.parse().ok()).unwrap_or(1).max(1);
    if every > 1 {
        game.help = false; // nor does a recording open on the controls
    }
    let mut frame = 0u32;
    let tick = Duration::from_secs_f32(DT);
    let mut next = Instant::now() + tick;
    let mut next_snapshot = Instant::now();
    while !input.quit {
        if campaign && game.world.outcome != world::Outcome::Playing {
            let at = *decided.get_or_insert_with(Instant::now);
            if at.elapsed() > Duration::from_secs(5) {
                break;
            }
        }
        render::follow_camera(&mut game, terminal.size()?.into());
        input.build_slots = game.build_slots();
        input.poll_pad();
        input.menu_moves = 0;
        mouse_aim(&mut game, input, terminal.size()?.into());
        game.pad = input.pad_name.clone().map(|n| (n, input.build_cursor));
        // recordings draw fewer frames, to keep the file small
        frame += 1;
        if frame.is_multiple_of(every) {
            terminal.draw(|f| render::draw(f, &game))?;
        }
        if event::poll(next.saturating_duration_since(Instant::now()))? {
            loop {
                match event::read()? {
                    // while the help is open, the arrows and pages scroll it
                    // (and never reach the gears)
                    Event::Key(k) if game.help && matches!(k.code, event::KeyCode::Up | event::KeyCode::Down | event::KeyCode::PageUp | event::KeyCode::PageDown | event::KeyCode::Home | event::KeyCode::End) => {
                        log::debug!("key {:?} (help)", k);
                        if k.kind != event::KeyEventKind::Release {
                            let s = game.help_scroll as i32;
                            let s = match k.code {
                                event::KeyCode::Up => s - 1,
                                event::KeyCode::Down => s + 1,
                                event::KeyCode::PageUp => s - 10,
                                event::KeyCode::PageDown => s + 10,
                                event::KeyCode::Home => 0,
                                _ => i32::MAX,
                            };
                            let size: ratatui::layout::Rect = terminal.size()?.into();
                            game.help_scroll = s.clamp(0, render::help_max_scroll(size) as i32) as u16;
                        }
                    }
                    Event::Key(k) => {
                        log::debug!("key {:?}", k);
                        input.on_key(k, Instant::now());
                    }
                    Event::Mouse(m) if game.help => {
                        let d = match m.kind {
                            MouseEventKind::ScrollUp => -3,
                            MouseEventKind::ScrollDown => 3,
                            _ => 0,
                        };
                        let size: ratatui::layout::Rect = terminal.size()?.into();
                        game.help_scroll = (game.help_scroll as i32 + d).clamp(0, render::help_max_scroll(size) as i32) as u16;
                    }
                    Event::Mouse(m) => {
                        let size: ratatui::layout::Rect = terminal.size()?.into();
                        on_mouse(&mut game, input, size, m);
                    }
                    _ => {}
                }
                if !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }
        if std::mem::take(&mut input.toggle_help) {
            game.help = !game.help;
            // a button let go while the help is up goes unseen
            (input.mouse_main, input.mouse_chain, game.drag) = (false, false, None);
            log::info!("help {}", game.help);
        }
        if std::mem::take(&mut input.escape) {
            if game.help {
                game.help = false;
                log::info!("help false");
            } else {
                input.quit = true;
            }
        }
        if mode != Mode::Battle {
            input.level_step = 0;
        }
        if std::mem::take(&mut input.toggle_lock) && !game.help {
            game.toggle_lock();
        }
        // with the help window open, the pad's A or B closes it (Start toggles it)
        if game.help && input.pad_name.is_some() && (input.build.is_some() || input.switch_route) {
            input.build = None;
            input.switch_route = false;
            game.help = false;
            log::info!("help false (pad)");
        }
        if std::mem::take(&mut input.switch_route) && !game.help {
            let (x, y) = (game.tank.x, game.tank.y);
            if game.world.switch_junction(x, y, 12.0).is_none() {
                game.world.say("No junction within 12 cells of the supertank");
            }
        }
        if let Some(k) = input.unit_key.take() {
            if !game.help {
                match k {
                    'u' => game.select_near_tank(12.0),
                    ',' => game.cycle_selection(-1),
                    '.' => game.cycle_selection(1),
                    'g' => game.rally(),
                    'x' => game.command(world::Command::Hold),
                    'r' => game.command(world::Command::Resume),
                    'z' => {
                        game.selected.clear();
                        game.world.say("Selection cleared");
                    }
                    'p' => {
                        game.select_near_tank(12.0);
                        if !game.selected.is_empty() {
                            game.rally();
                        }
                    }
                    _ => {}
                }
            }
        }
        game.prune_selection();
        if let Some(slot) = input.build.take() {
            if !game.help {
                game.order(slot);
            }
        }
        if input.zoom_step != 0 {
            game.zoom_by(std::mem::take(&mut input.zoom_step));
        }
        if std::mem::take(&mut input.cycle_view) {
            game.cycle_view();
        }
        if std::mem::take(&mut input.toggle_view) {
            game.toggle_view();
        }
        if input.level_step != 0 {
            let n = LEVELS.len() as i32;
            let i = (game.level_index as i32 + std::mem::take(&mut input.level_step)).rem_euclid(n) as usize;
            if let Some(rec) = recorder.take() {
                save_film(rec, map.as_ref().map(|m| m.1.as_str()), &mut game);
            }
            let (view, help, zoom) = (game.view, game.help, game.zoom);
            game = Game::new(i).map_err(io::Error::other)?;
            map = None;
            audio.play_music(audio::track_for_level(LEVELS[i].name));
            game.view = view;
            game.help = help;
            game.zoom = zoom;
        }
        let now = Instant::now();
        // the game speed shortens the tick (F3 or the title's Speed entry)
        let tick = Duration::from_secs_f32(DT / settings::speed().factor());
        game.turret_camera = settings::turret_camera();
        let mut steps = 0;
        while now >= next && steps < 5 {
            let controls = input.controls(now);
            if !game.help {
                game.update(&controls);
                if let Some(rec) = recorder.as_mut() {
                    rec.capture(&game);
                }
            }
            next += tick;
            steps += 1;
        }
        if steps == 5 {
            next = now + tick;
        }
        if std::mem::take(&mut input.next_track) {
            audio.next_track();
            game.world.say(format!("Music: {}", audio.track_name().replace('_', " ")));
        }
        if std::mem::take(&mut input.toggle_film) {
            match recorder.take() {
                Some(rec) => save_film(rec, map.as_ref().map(|m| m.1.as_str()), &mut game),
                None => {
                    let cmap = map.as_ref().and_then(|(level, name, music)| cmap::export(level, name, music.as_deref(), terrain::tile_name_for).ok());
                    recorder = Some(film::Recorder::new(&game, cmap.as_deref()));
                    game.world.say("Recording a film (F12 stops)");
                    log::info!("film recording started");
                }
            }
            game.recording = recorder.is_some();
        }
        if std::mem::take(&mut input.toggle_camera) {
            let on = !settings::turret_camera();
            settings::choose_turret_camera(on);
            game.world.say(if on { "Follow camera: after the turret" } else { "Follow camera: after the hull" });
        }
        if std::mem::take(&mut input.cycle_speed) {
            let s = settings::speed().next();
            settings::choose_speed(s);
            game.world.say(format!("Speed: {}", s.label()));
        }
        if std::mem::take(&mut input.cycle_picture) {
            let p = picture::current().next();
            picture::choose(p);
            game.world.say(format!("Picture: {}", p.label()));
        }
        if std::mem::take(&mut input.toggle_sound) {
            let was = audio.muted;
            audio.toggle_mute();
            game.world.say(if !audio.muted { "Sound on" } else if was { "No sound device" } else { "Sound off" });
        }
        let (lx, ly) = (game.tank.x, game.tank.y);
        for s in std::mem::take(&mut game.world.sounds) {
            match s.at {
                Some((x, y)) => audio.play_at(s.name, x, y, lx, ly, s.volume),
                None => audio.play(s.name, s.volume),
            }
        }
        if now >= next_snapshot {
            let t = &game.tank;
            log::debug!(
                "snapshot time={:.1} game_speed={} view={:?} pos=({:.2},{:.2}) hdg={:.2} turret={:.2} gear={} speed={:.2} blocked={} shots={} particles={}",
                game.time, settings::speed().name(), game.view, t.x, t.y, t.heading, t.turret, t.gear_label(), t.speed, t.blocked, game.shots.len(), game.particles.len()
            );
            next_snapshot = now + SNAPSHOT_EVERY;
        }
    }
    // leaving the battle ends a recording too
    if let Some(rec) = recorder.take() {
        save_film(rec, map.as_ref().map(|m| m.1.as_str()), &mut game);
    }
    Ok((game.world.outcome, game.world.verdict.clone()))
}

/// Play a film full screen in the follow view, looping; any key ends it.
fn watch_film(terminal: &mut DefaultTerminal, film: &film::Film) -> io::Result<()> {
    let mut game = film.stage().map_err(io::Error::other)?;
    let tick = Duration::from_secs_f32(DT);
    let mut next = Instant::now();
    let mut i = 0;
    loop {
        let now = Instant::now();
        while now >= next {
            if i == film.len() {
                game = film.stage().map_err(io::Error::other)?;
                i = 0;
            }
            film.apply(i, &mut game);
            i += 1;
            next += tick;
        }
        terminal.draw(|f| {
            let area = f.area();
            chase::draw(f.buffer_mut(), area, &game);
        })?;
        if event::poll(next.saturating_duration_since(Instant::now()))? {
            if let Event::Key(k) = event::read()? {
                if k.kind == event::KeyEventKind::Press {
                    return Ok(());
                }
            }
        }
    }
}

/// Mouse, after the original's action mode (manual 3.3): the turret follows
/// the pointer in the tactical view; left button fires the main gun, unless
/// it is on one of your units (select) or a junction (switch); left drag
/// box-selects; right button commands the selection (go there, or attack
/// what is under it), or fires the machine gun when nothing is selected.
/// On the strategy map the mouse only selects and commands.
fn on_mouse(game: &mut Game, input: &mut Input, size: ratatui::layout::Rect, m: event::MouseEvent) {
    let here = (m.column, m.row);
    let tactical = game.view == game::View::Tactical;
    // the mouse aims and fires in both driving views
    let perspective = matches!(game.view, game::View::Chase | game::View::First);
    let aiming = tactical || perspective;
    input.mouse_at = Some(here);
    match m.kind {
        MouseEventKind::Moved => {
            if aiming {
                input.mouse_aiming = true;
            }
        }
        MouseEventKind::Down(MouseButton::Left) if perspective => {
            // follow mode and first person: no selecting by click, the left button only fires
            input.mouse_aiming = true;
            input.mouse_main = true;
        }
        MouseEventKind::Down(MouseButton::Left) => {
            game.drag = Some((here, here));
            if !tactical {
                return;
            }
            input.mouse_aiming = true;
            let Some((x, y, _)) = render::screen_to_map(game, size, here.0, here.1) else { return };
            if let Some(u) = game.world.player_unit_at(x, y, 0.8) {
                game.select(vec![u]);
            } else if game.world.switch_junction(x, y, 0.8).is_none() {
                input.mouse_main = true;
            }
        }
        MouseEventKind::Drag(MouseButton::Left) => {
            if let Some((start, _)) = game.drag {
                game.drag = Some((start, here));
                // a drag is a box selection, not a burst of fire
                if start.0.abs_diff(here.0) >= 2 || start.1.abs_diff(here.1) >= 1 {
                    input.mouse_main = false;
                }
            }
        }
        MouseEventKind::Up(MouseButton::Left) => {
            input.mouse_main = false;
            let Some((start, _)) = game.drag.take() else { return };
            let moved = start.0.abs_diff(here.0) >= 2 || start.1.abs_diff(here.1) >= 1;
            if moved {
                let a = render::screen_to_map(game, size, start.0, start.1);
                let b = render::screen_to_map(game, size, here.0, here.1);
                if let (Some(a), Some(b)) = (a, b) {
                    let units = game.world.player_units_in((a.0, a.1), (b.0, b.1));
                    if units.is_empty() {
                        game.selected.clear();
                    }
                    game.select(units);
                }
                return;
            }
            if tactical {
                return;
            }
            // strategy map: a click selects, switches a junction or clears
            let Some((x, y, reach)) = render::screen_to_map(game, size, here.0, here.1) else { return };
            if let Some(u) = game.world.player_unit_at(x, y, reach.max(0.8)) {
                game.select(vec![u]);
            } else if (game.world.fogged(x, y) || game.world.switch_junction(x, y, reach).is_none()) && !game.selected.is_empty() {
                game.selected.clear();
                game.world.say("Selection cleared");
            }
        }
        MouseEventKind::Down(MouseButton::Right) => {
            if game.selected.is_empty() || perspective {
                if aiming {
                    input.mouse_chain = true;
                }
                return;
            }
            let Some((x, y, reach)) = render::screen_to_map(game, size, here.0, here.1) else { return };
            match game.world.enemy_at(x, y, reach.max(0.6), game.view == game::View::Strategy) {
                Some(t) => game.command(world::Command::Attack(t)),
                None => game.command(world::Command::Move(x, y)),
            }
        }
        MouseEventKind::Up(MouseButton::Right) => input.mouse_chain = false,
        // the wheel zooms the tactical view
        MouseEventKind::ScrollUp => game.zoom_by(1),
        MouseEventKind::ScrollDown => game.zoom_by(-1),
        _ => {}
    }
}

/// Turn the pointer into a turret aim (angle and distance from the tank) and
/// a crosshair, while the mouse is aiming in the tactical view.
fn mouse_aim(game: &mut Game, input: &mut Input, size: ratatui::layout::Rect) {
    game.crosshair = None;
    input.mouse_aim = None;
    if !input.mouse_aiming || game.help {
        return;
    }
    let Some(pos) = input.mouse_at else { return };
    if game.view == game::View::First || (game.view == game::View::Chase && game.turret_camera) {
        // first person (and follow mode with the camera after the
        // turret): the camera turns with the turret, so the pointer
        // steers it like a stick, faster the further it is from the middle,
        // and the shell lands on the ground under it
        let (map, _) = render::split(size);
        if pos.1 >= map.y + map.height {
            return;
        }
        let (angle, ground) = chase::pick(game, map, pos.0, pos.1);
        let off = (angle - game.tank.aim() + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        let turn = if off.abs() < 0.03 { 0.0 } else { off * 0.08 };
        let range = ground.map_or(f32::MAX, |(x, y)| (x - game.tank.x).hypot(y - game.tank.y).max(0.6));
        input.mouse_aim = Some((game.tank.aim() + turn, range));
        game.crosshair = Some(pos);
        return;
    }
    if game.view == game::View::Chase {
        // follow mode: the ground under the pointer, or along it into the sky
        let (map, _) = render::split(size);
        if pos.1 >= map.y + map.height {
            return;
        }
        let (angle, ground) = chase::pick(game, map, pos.0, pos.1);
        input.mouse_aim = Some(match ground {
            Some((x, y)) => {
                let (dx, dy) = (x - game.tank.x, y - game.tank.y);
                if dx.hypot(dy) < 0.6 {
                    return;
                }
                (dy.atan2(dx), dx.hypot(dy))
            }
            None => (angle, f32::MAX),
        });
        game.crosshair = Some(pos);
        return;
    }
    if game.view != game::View::Tactical {
        return;
    }
    let Some((x, y, _)) = render::screen_to_map(game, size, pos.0, pos.1) else { return };
    let (dx, dy) = (x - game.tank.x, y - game.tank.y);
    if dx.hypot(dy) < 0.6 {
        return;
    }
    input.mouse_aim = Some((dy.atan2(dx), dx.hypot(dy)));
    game.crosshair = Some(pos);
}

/// `calvary --info`: what the level reader sees in each bundled level.
fn print_info() {
    for src in LEVELS {
        match level::Level::parse(src.data) {
            Ok(l) => {
                let (lo, hi) = (l.vert_heights.iter().min().unwrap(), l.vert_heights.iter().max().unwrap());
                let mut used: Vec<u16> = l.cell_tiles.clone();
                used.sort_unstable();
                used.dedup();
                println!(
                    "{}: {}x{} cells, height {}..{}, {} tile types ({} used), {} object types",
                    src.name,
                    l.width,
                    l.height,
                    lo,
                    hi,
                    l.tiles.iter().filter(|t| !t.name.is_empty() || t.checksum != 0).count(),
                    used.len(),
                    l.object_types.len()
                );
            }
            Err(e) => println!("{}: {e}", src.name),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::crossterm::event::{KeyModifiers, MouseEvent};
    use ratatui::layout::Rect;

    fn mouse(kind: MouseEventKind, at: (u16, u16)) -> MouseEvent {
        MouseEvent { kind, column: at.0, row: at.1, modifiers: KeyModifiers::NONE }
    }

    #[test]
    fn the_follow_camera_can_swing_after_the_turret() {
        let size = Rect::new(0, 0, 160, 45);
        let mut game = Game::new(0).unwrap();
        game.help = false;
        game.cycle_view();
        let turn = crate::tank::Controls { turret: 1.0, ..Default::default() };
        let off = |g: &Game, a: f32| ((a - g.chase_heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI).abs();
        // after the hull (the default), a turned turret leaves the camera be
        for _ in 0..60 {
            game.update(&turn);
        }
        assert!(off(&game, game.tank.heading) < 0.05 && off(&game, game.tank.aim()) > 0.5, "turret {}", game.tank.turret);
        // after the turret, the camera comes round to the gun
        game.turret_camera = true;
        for _ in 0..90 {
            game.update(&crate::tank::Controls::default());
        }
        assert!(off(&game, game.tank.aim()) < 0.05, "camera {} aim {}", game.chase_heading, game.tank.aim());
        // and the pointer steers the turret like a stick, a little at a time
        let mut input = Input::new(false);
        on_mouse(&mut game, &mut input, size, mouse(MouseEventKind::Moved, (150, 34)));
        mouse_aim(&mut game, &mut input, size);
        let (angle, _) = input.mouse_aim.expect("aiming");
        let step = (angle - game.tank.aim() + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        assert!(step > 0.0 && step < 0.1, "a stick's step, not a jump: {step}");
    }

    #[test]
    fn mouse_aims_and_fires_in_follow_mode() {
        let size = Rect::new(0, 0, 160, 45);
        let mut game = Game::new(0).unwrap();
        game.help = false;
        game.cycle_view();
        assert_eq!(game.view, game::View::Chase);
        let mut input = Input::new(false);
        // a point right of centre, on the ground below the horizon
        let at = (120, 34);
        on_mouse(&mut game, &mut input, size, mouse(MouseEventKind::Moved, at));
        mouse_aim(&mut game, &mut input, size);
        let (angle, _) = input.mouse_aim.expect("aiming in follow mode");
        // right of centre turns the aim clockwise of the hull (toward +y of heading)
        let rel = (angle - game.chase_heading + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        assert!(rel > 0.05, "aim {rel} should be right of the hull");
        assert_eq!(game.crosshair, Some(at));
        on_mouse(&mut game, &mut input, size, mouse(MouseEventKind::Down(MouseButton::Left), at));
        assert!(input.controls(std::time::Instant::now()).fire_main);
        on_mouse(&mut game, &mut input, size, mouse(MouseEventKind::Up(MouseButton::Left), at));
        // even with units selected, the right button is the machine gun here
        game.selected = vec![0];
        on_mouse(&mut game, &mut input, size, mouse(MouseEventKind::Down(MouseButton::Right), at));
        assert!(input.controls(std::time::Instant::now()).fire_chain);
    }

    #[test]
    fn mouse_steers_the_turret_in_first_person() {
        let size = Rect::new(0, 0, 160, 45);
        let mut game = Game::new(0).unwrap();
        game.help = false;
        game.cycle_view();
        game.cycle_view();
        assert_eq!(game.view, game::View::First);
        let mut input = Input::new(false);
        let (map, _) = render::split(size);
        let middle = map.x + map.width / 2;
        let aim = game.tank.aim();
        let rel = |a: f32| (a - aim + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
        // in the middle the turret holds still
        on_mouse(&mut game, &mut input, size, mouse(MouseEventKind::Moved, (middle, 34)));
        mouse_aim(&mut game, &mut input, size);
        assert!(rel(input.mouse_aim.expect("aiming").0).abs() < 1e-4);
        // right of the middle it turns right, further out faster
        on_mouse(&mut game, &mut input, size, mouse(MouseEventKind::Moved, (middle + 20, 34)));
        mouse_aim(&mut game, &mut input, size);
        let near = rel(input.mouse_aim.unwrap().0);
        on_mouse(&mut game, &mut input, size, mouse(MouseEventKind::Moved, (middle + 60, 34)));
        mouse_aim(&mut game, &mut input, size);
        let far = rel(input.mouse_aim.unwrap().0);
        assert!(near > 0.0 && far > near, "{near} {far}");
        on_mouse(&mut game, &mut input, size, mouse(MouseEventKind::Down(MouseButton::Left), (middle + 60, 34)));
        assert!(input.controls(std::time::Instant::now()).fire_main);
    }

    #[test]
    fn mouse_aims_fires_and_selects() {
        let size = Rect::new(0, 0, 160, 45);
        let mut game = Game::new(0).unwrap();
        game.help = false;
        let mut input = Input::new(false);
        render::follow_camera(&mut game, size);
        let (map, _) = render::split(size);
        // a point 6 cells east of the tank
        let (tx, ty) = (game.tank.x, game.tank.y);
        let east = render::map_to_screen(&game, map, tx + 6.0, ty).unwrap();

        on_mouse(&mut game, &mut input, size, mouse(MouseEventKind::Moved, east));
        mouse_aim(&mut game, &mut input, size);
        let (angle, range) = input.mouse_aim.expect("aiming");
        assert!(angle.abs() < 0.2, "aim east, got {angle}");
        assert!((range - 6.0).abs() < 1.0, "range {range}");
        let c = input.controls(std::time::Instant::now());
        assert!(c.aim.is_some() && c.aim_range.is_some());

        on_mouse(&mut game, &mut input, size, mouse(MouseEventKind::Down(MouseButton::Left), east));
        assert!(input.controls(std::time::Instant::now()).fire_main, "left button fires on open ground");
        on_mouse(&mut game, &mut input, size, mouse(MouseEventKind::Up(MouseButton::Left), east));
        assert!(!input.controls(std::time::Instant::now()).fire_main);

        on_mouse(&mut game, &mut input, size, mouse(MouseEventKind::Down(MouseButton::Right), east));
        assert!(input.controls(std::time::Instant::now()).fire_chain, "right button: machine gun with nothing selected");
        on_mouse(&mut game, &mut input, size, mouse(MouseEventKind::Up(MouseButton::Right), east));

        // a unit of ours under the pointer is selected, not shot
        game.world.order(world::Team::Player, "peon_tank");
        game.world.step(1.0 / 30.0);
        let u = game.world.entities.iter().rposition(|e| e.kind == "peon_tank").unwrap();
        game.world.entities[u].x = tx + 6.0;
        game.world.entities[u].y = ty;
        on_mouse(&mut game, &mut input, size, mouse(MouseEventKind::Down(MouseButton::Left), east));
        assert!(!input.controls(std::time::Instant::now()).fire_main);
        assert_eq!(game.selected, vec![u]);

        // the wheel zooms
        let z = game.zoom;
        on_mouse(&mut game, &mut input, size, mouse(MouseEventKind::ScrollUp, east));
        assert_eq!(game.zoom, z + 1);
        on_mouse(&mut game, &mut input, size, mouse(MouseEventKind::ScrollDown, east));
        assert_eq!(game.zoom, z);
    }
}
