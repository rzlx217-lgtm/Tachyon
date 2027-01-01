//! The quest book without the game: writes what it would draw as JSON, for
//! `tachyon/art/quest_book_preview.py` to paint.
//!
//! `cargo run -p horizon-quests --example book_preview -- <pack folder> <chapter id> <out.json> [<w>x<h> [<ticks>]]`
//!
//! The pack folder holds `quests.json` and `chapters/`. Progress is made up:
//! about the first third of the chapter is done, with one quest in progress
//! and one whose rewards wait.
use horizon_quests::{
    hq_book::{self as ui, Action, BookView, Draw, Scene, Screen},
    hq_logic::{Book, QuestState},
    hq_model::Progress,
    hq_validate::load_dir,
};
use serde_json::{Value, json};
use std::path::Path;

const PLAYER: &str = "steve";

/// The game's font, in GUI pixels.
fn measure(text: &str) -> f32 {
    let width = |c: char| match c {
        'i' | '!' | '\'' | ',' | '.' | ':' | ';' | '|' => 2.0,
        'l' | '`' => 3.0,
        't' | 'I' | ' ' | '(' | ')' | '[' | ']' | '{' | '}' | '*' | '"' => 4.0,
        'f' | 'k' | '<' | '>' => 5.0,
        '@' | '~' => 7.0,
        _ => 6.0,
    };
    text.chars().map(width).sum()
}

fn made_up(book: &Book, chapter: usize) -> Progress {
    let mut progress = Progress::default();
    let nodes: Vec<usize> = book.chapter_nodes(chapter).collect();
    let mut left = nodes.len() / 3;
    // Quest by quest as they open, so the finished ones hang together.
    while left > 0 {
        let statuses = book.statuses(&progress, PLAYER);
        let Some(&n) = nodes.iter().find(|&&n| {
            statuses[n].state == QuestState::Available
                && !progress.is_completed(&book.nodes()[n].id)
        }) else {
            break;
        };
        progress.completed.insert(book.nodes()[n].id.clone(), 1);
        left -= 1;
        let rewards = book.quest(n).rewards.len();
        for r in (0..rewards).filter(|_| left > 0) {
            let claimed = progress.claimed.entry(book.reward_id(n, r)).or_default();
            claimed.insert(PLAYER.to_owned());
        }
    }
    let statuses = book.statuses(&progress, PLAYER);
    let counted = |n: usize| {
        let tasks = &book.quest(n).tasks;
        tasks.iter().position(|task| task.kind.goal() > 1)
    };
    let open = nodes.iter().find_map(|&n| {
        counted(n)
            .filter(|_| statuses[n].state == QuestState::Available)
            .map(|t| (n, t))
    });
    if let Some((n, t)) = open {
        let goal = book.quest(n).tasks[t].kind.goal();
        progress.started.insert(book.nodes()[n].id.clone(), 1);
        progress
            .tasks
            .insert(book.task_id(n, t), (goal * 2 / 3).max(1));
    }
    progress
}

fn draws(list: &[Draw]) -> Vec<Value> {
    list.iter()
        .map(|draw| match draw {
            Draw::Fill { rect, colour } => json!({ "fill": rect, "c": colour }),
            Draw::Quad { corners, colour } => json!({ "quad": corners, "c": colour }),
            Draw::Text {
                text,
                at,
                colour,
                shadow,
            } => {
                json!({ "text": text, "at": at, "c": colour, "shadow": shadow })
            }
            Draw::Item { item, at, size } => json!({ "item": item, "at": at, "size": size }),
            Draw::Sprite { name, src, dst, .. } => {
                json!({ "sprite": name, "src": src, "dst": dst })
            }
        })
        .collect()
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [pack, chapter, out, rest @ ..] = args.as_slice() else {
        return Err(
            "book_preview <pack folder> <chapter id> <out.json> [<w>x<h> [<ticks>]]".to_owned(),
        );
    };
    let size = rest.first().and_then(|size| size.split_once('x'));
    let (w, h) = match size {
        Some((w, h)) => (
            w.parse().map_err(|_| "a bad width")?,
            h.parse().map_err(|_| "a bad height")?,
        ),
        None => (640.0, 360.0),
    };
    let loaded = load_dir(Path::new(pack));
    let book = Book::new(loaded.file);
    let c = (book.file().chapters.iter())
        .position(|found| found.id == *chapter)
        .ok_or("no such chapter")?;
    let progress = made_up(&book, c);
    let screen = |mouse: [f32; 2]| Screen {
        book: &book,
        progress: &progress,
        player: PLAYER,
        rect: [0.0, 0.0, w, h],
        mouse,
        measure: &measure,
    };
    let away = screen([-100.0, -100.0]);
    let mut view = BookView::default();
    view.open(&away);
    view.show_chapter(&away, c);
    view.clock = match rest.get(1) {
        Some(ticks) => ticks.parse().map_err(|_| "a bad number of ticks")?,
        None => 30,
    };
    let middle = |scene: &Scene, wanted: &dyn Fn(&Action) -> bool| {
        (scene.zones.iter().rev())
            .find(|(_, action)| wanted(action))
            .map(|([x, y, w, h], _)| [x + w / 2.0, y + h / 2.0])
    };
    let statuses = book.statuses(&progress, PLAYER);
    let in_state = |state: QuestState| {
        let mut nodes = book.chapter_nodes(c);
        nodes.find(|&n| statuses[n].state == state)
    };
    let shown = in_state(QuestState::InProgress)
        .or(in_state(QuestState::Available))
        .or(in_state(QuestState::Done))
        .ok_or("an empty chapter")?;

    let canvas = view.scene(&away);
    let over_quest = middle(&canvas, &|a| *a == Action::Quest(shown)).unwrap_or_default();
    let hover = view.scene(&screen(over_quest));
    let window = |n: usize| {
        let mut view = view.clone();
        view.selected = Some(n);
        let plain = view.scene(&away);
        let id = book.task_id(n, 0);
        // On the first thing of the window that does something to a task.
        let task = middle(&plain, &|a| {
            matches!(a, Action::ShowRecipe(_))
                || matches!(a, Action::Check(t) | Action::Submit(t) if *t == id)
        });
        (plain, view.scene(&screen(task.unwrap_or_default())))
    };
    let (open, tip) = window(shown);
    let waiting = in_state(QuestState::RewardsWaiting).map(|n| window(n).0);
    let locked = in_state(QuestState::Locked).map(|n| window(n).0);
    let mut listed = view.clone();
    listed.sidebar_open = true;
    let list = listed.scene(&screen([40.0, h / 2.0]));
    let mut editing = view.clone();
    (editing.editor, editing.editing) = (true, true);
    editing.selected = Some(shown);
    let edit = editing.scene(&away);
    let quest = &book.nodes()[shown].id;
    let hud = ui::tracked_draws(&book, &progress, PLAYER, quest, [6.0, 6.0], &measure);

    let mut scenes = json!({
        "canvas": draws(&canvas.draws),
        "hover": draws(&hover.draws),
        "window": draws(&open.draws),
        "window_tip": draws(&tip.draws),
        "list": draws(&list.draws),
        "edit": draws(&edit.draws),
        "hud": draws(&hud),
    });
    for (name, scene) in [("window_done", waiting), ("window_locked", locked)] {
        if let Some(scene) = scene {
            scenes[name] = json!(draws(&scene.draws));
        }
    }
    let file = json!({ "size": [w, h], "scenes": scenes });
    std::fs::write(out, file.to_string()).map_err(|e| format!("{out}: {e}"))
}
