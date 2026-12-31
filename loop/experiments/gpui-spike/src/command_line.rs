//! Single-line command line view: a focusable GPUI entity that receives typed characters
//! through `Window::handle_input` / `EntityInputHandler` (the DirectWrite + IME text path on
//! Windows), shapes and paints its own line, and routes Enter / editing keys through actions.

use std::ops::Range;

use gpui::{
    App, Bounds, Context, CursorStyle, ElementInputHandler, Entity, EntityInputHandler,
    EventEmitter, FocusHandle, KeyBinding, MouseButton, MouseDownEvent, Pixels, Point, Render,
    SharedString, ShapedLine, TextAlign, TextRun, UTF16Selection, UnderlineStyle, Window, actions,
    canvas, div, fill, point, prelude::*, px, size,
};

use crate::theme::{Theme, hex, hex_a};

/// Emitted when the user presses Enter on a non-empty command (or repeats the last one).
pub struct CommandSubmitted(pub String);

actions!(
    scarpa_command_line,
    [
        Submit,
        Backspace,
        Delete,
        Left,
        Right,
        Home,
        End,
        SelectAll,
        Paste,
        Cancel,
        HistoryPrev,
        HistoryNext,
    ]
);

pub const KEY_CONTEXT: &str = "ScarpaCommandLine";
pub const PLACEHOLDER: &str =
    "type HELP · LINE x1,y1 x2,y2 · CIRCLE x,y r · SELECT id · ZOOM E · GRID ON|OFF";

/// Register the command line's key bindings, scoped to its key context. Typed characters
/// take the separate text-input path (WM_CHAR -> `EntityInputHandler::replace_text_in_range`).
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("enter", Submit, Some(KEY_CONTEXT)),
        KeyBinding::new("backspace", Backspace, Some(KEY_CONTEXT)),
        KeyBinding::new("delete", Delete, Some(KEY_CONTEXT)),
        KeyBinding::new("left", Left, Some(KEY_CONTEXT)),
        KeyBinding::new("right", Right, Some(KEY_CONTEXT)),
        KeyBinding::new("home", Home, Some(KEY_CONTEXT)),
        KeyBinding::new("end", End, Some(KEY_CONTEXT)),
        KeyBinding::new("escape", Cancel, Some(KEY_CONTEXT)),
        KeyBinding::new("up", HistoryPrev, Some(KEY_CONTEXT)),
        KeyBinding::new("down", HistoryNext, Some(KEY_CONTEXT)),
        // gpui 0.3.0: `KeyBinding::new` rejects the `secondary-` alias (only the dynamic
        // `KeyBinding::load(..., cx)` resolves it), so the Windows shell spells `ctrl-`.
        KeyBinding::new("ctrl-a", SelectAll, Some(KEY_CONTEXT)),
        KeyBinding::new("ctrl-v", Paste, Some(KEY_CONTEXT)),
    ]);
}

impl EventEmitter<CommandSubmitted> for CommandLine {}

pub struct CommandLine {
    focus_handle: FocusHandle,
    theme: Theme,
    pub text: String,
    selected_range: Range<usize>,
    marked_range: Option<Range<usize>>,
    pub history: Vec<String>,
    history_cursor: Option<usize>,
    draft: String,
    last_layout: Option<ShapedLine>,
    last_bounds: Option<Bounds<Pixels>>,
}

fn single_line(s: &str) -> String {
    s.chars()
        .map(|c| if c == '\n' || c == '\r' || c == '\t' { ' ' } else { c })
        .collect()
}

impl CommandLine {
    pub fn new(theme: Theme, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            theme,
            text: String::new(),
            selected_range: 0..0,
            marked_range: None,
            history: Vec::new(),
            history_cursor: None,
            draft: String::new(),
            last_layout: None,
            last_bounds: None,
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus_handle
    }

    fn cursor_offset(&self) -> usize {
        self.selected_range.end.min(self.text.len())
    }

    fn set_text(&mut self, text: String, window: &Window, cx: &mut Context<Self>) {
        self.text = text;
        self.selected_range = self.text.len()..self.text.len();
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        let offset = offset.min(self.text.len());
        self.selected_range = offset..offset;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn previous_boundary(&self, offset: usize) -> usize {
        self.text[..offset.min(self.text.len())]
            .char_indices()
            .next_back()
            .map(|(i, _)| i)
            .unwrap_or(0)
    }

    fn next_boundary(&self, offset: usize) -> usize {
        let offset = offset.min(self.text.len());
        self.text[offset..]
            .char_indices()
            .nth(1)
            .map(|(i, _)| offset + i)
            .unwrap_or(self.text.len())
    }

    fn on_mouse_down(&mut self, _: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn submit(&mut self, _: &Submit, window: &mut Window, cx: &mut Context<Self>) {
        let raw = self.text.trim().to_string();
        // AutoCAD habit: Enter on an empty line repeats the last command; otherwise submit.
        let to_run = if raw.is_empty() {
            self.history.last().cloned()
        } else {
            if self.history.last().map(String::as_str) != Some(raw.as_str()) {
                self.history.push(raw.clone());
            }
            Some(raw)
        };
        self.text.clear();
        self.selected_range = 0..0;
        self.marked_range = None;
        self.history_cursor = None;
        self.draft.clear();
        window.notify_text_input_changed(&self.focus_handle);
        if let Some(cmd) = to_run {
            cx.emit(CommandSubmitted(cmd));
        }
        cx.notify();
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let cursor = self.cursor_offset();
            let prev = self.previous_boundary(cursor);
            if prev == cursor {
                return;
            }
            self.selected_range = prev..cursor;
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            let cursor = self.cursor_offset();
            let next = self.next_boundary(cursor);
            if next == cursor {
                return;
            }
            self.selected_range = cursor..next;
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        let offset = if self.selected_range.is_empty() {
            self.previous_boundary(self.cursor_offset())
        } else {
            self.selected_range.start
        };
        self.move_to(offset, window, cx);
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        let offset = if self.selected_range.is_empty() {
            self.next_boundary(self.cursor_offset())
        } else {
            self.selected_range.end
        };
        self.move_to(offset, window, cx);
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        let len = self.text.len();
        self.move_to(len, window, cx);
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.selected_range = 0..self.text.len();
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            self.replace_text_in_range(None, &single_line(&text), window, cx);
        }
    }

    fn cancel(&mut self, _: &Cancel, window: &mut Window, cx: &mut Context<Self>) {
        self.text.clear();
        self.selected_range = 0..0;
        self.marked_range = None;
        self.history_cursor = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn history_prev(&mut self, _: &HistoryPrev, window: &mut Window, cx: &mut Context<Self>) {
        if self.history.is_empty() {
            return;
        }
        match self.history_cursor {
            None => {
                self.draft = self.text.clone();
                self.history_cursor = Some(self.history.len() - 1);
            }
            Some(0) => {}
            Some(i) => self.history_cursor = Some(i - 1),
        }
        if let Some(i) = self.history_cursor {
            let text = self.history[i].clone();
            self.set_text(text, window, cx);
        }
    }

    fn history_next(&mut self, _: &HistoryNext, window: &mut Window, cx: &mut Context<Self>) {
        match self.history_cursor {
            None => {}
            Some(i) if i + 1 < self.history.len() => {
                self.history_cursor = Some(i + 1);
                let text = self.history[i + 1].clone();
                self.set_text(text, window, cx);
            }
            Some(_) => {
                self.history_cursor = None;
                let draft = self.draft.clone();
                self.set_text(draft, window, cx);
            }
        }
    }

    // ---- UTF-16 (Windows / IME ranges) <-> UTF-8 byte offsets ----

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8 = 0;
        let mut utf16 = 0;
        for ch in self.text.chars() {
            if utf16 >= offset {
                break;
            }
            utf16 += ch.len_utf16();
            utf8 += ch.len_utf8();
        }
        utf8
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf8 = 0;
        let mut utf16 = 0;
        for ch in self.text.chars() {
            if utf8 >= offset {
                break;
            }
            utf8 += ch.len_utf8();
            utf16 += ch.len_utf16();
        }
        utf16
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range.start)..self.offset_from_utf16(range.end)
    }
}

impl EntityInputHandler for CommandLine {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        let range = range.start.min(self.text.len())..range.end.min(self.text.len());
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.text[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: false,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range.as_ref().map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());
        let start = range.start.min(self.text.len());
        let end = range.end.min(self.text.len()).max(start);
        let clean = single_line(new_text);
        self.text.replace_range(start..end, &clean);
        let cursor = start + clean.len();
        self.selected_range = cursor..cursor;
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());
        let start = range.start.min(self.text.len());
        let end = range.end.min(self.text.len()).max(start);
        let clean = single_line(new_text);
        self.text.replace_range(start..end, &clean);
        if clean.is_empty() {
            self.marked_range = None;
        } else {
            self.marked_range = Some(start..start + clean.len());
        }
        let start_utf16 = self.offset_to_utf16(start);
        let inserted_utf16 = clean.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|sel| {
                let s = start_utf16 + sel.start.min(inserted_utf16);
                let e = start_utf16 + sel.end.min(inserted_utf16);
                self.range_from_utf16(&(s..e))
            })
            .unwrap_or_else(|| {
                let cursor = start + clean.len();
                cursor..cursor
            });
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let last_layout = self.last_layout.as_ref()?;
        if last_layout.text.as_ref() != self.text.as_str() {
            return None;
        }
        let range = self.range_from_utf16(&range_utf16);
        let len = self.text.len();
        let x0 = last_layout.x_for_index(range.start.min(len));
        let x1 = last_layout.x_for_index(range.end.min(len));
        Some(Bounds::from_corners(
            point(bounds.left() + x0, bounds.top()),
            point(bounds.left() + x1, bounds.bottom()),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let line_point = self.last_bounds?.localize(&position)?;
        let last_layout = self.last_layout.as_ref()?;
        if last_layout.text.as_ref() != self.text.as_str() {
            return None;
        }
        let utf8_index = last_layout.closest_index_for_x(line_point.x).min(self.text.len());
        Some(self.offset_to_utf16(utf8_index))
    }
}

struct LinePrepaint {
    line: ShapedLine,
    cursor_x: Pixels,
    selection: Option<(Pixels, Pixels)>,
}

fn prepaint_line(
    entity: &Entity<CommandLine>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) -> LinePrepaint {
    let cmd = entity.read(cx);
    let theme = cmd.theme;
    let text = cmd.text.clone();
    let placeholder = text.is_empty();
    let marked_range = cmd.marked_range.clone();
    let selected_range = cmd.selected_range.clone();
    let cursor = cmd.cursor_offset();

    let display: SharedString = if placeholder { PLACEHOLDER.into() } else { text.clone().into() };
    let style = window.text_style();
    let base_color = if placeholder { hex_a(theme.ink_muted, 0.65) } else { style.color };
    let base_run = TextRun {
        len: display.len(),
        font: style.font(),
        color: base_color,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let runs = match marked_range {
        Some(m) if !placeholder && m.end <= display.len() && m.start <= m.end => {
            let underline = UnderlineStyle { color: Some(base_run.color), thickness: px(1.0), wavy: false };
            vec![
                TextRun { len: m.start, ..base_run.clone() },
                TextRun { len: m.end - m.start, underline: Some(underline), ..base_run.clone() },
                TextRun { len: display.len() - m.end, ..base_run },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect()
        }
        _ => vec![base_run],
    };

    let font_size = style.font_size.to_pixels(window.rem_size());
    let line = window.text_system().shape_line(display, font_size, &runs, None);
    let cursor_x = if placeholder { px(0.0) } else { line.x_for_index(cursor.min(text.len())) };
    let selection = if !placeholder && !selected_range.is_empty() {
        let len = text.len();
        Some((
            line.x_for_index(selected_range.start.min(len)),
            line.x_for_index(selected_range.end.min(len)),
        ))
    } else {
        None
    };

    entity.update(cx, |cmd, _| {
        cmd.last_layout = Some(line.clone());
        cmd.last_bounds = Some(bounds);
    });

    LinePrepaint { line, cursor_x, selection }
}

fn paint_line(
    entity: &Entity<CommandLine>,
    bounds: Bounds<Pixels>,
    prepaint: LinePrepaint,
    window: &mut Window,
    cx: &mut App,
) {
    let theme = entity.read(cx).theme;
    let focus_handle = entity.read(cx).focus_handle.clone();
    window.handle_input(
        &focus_handle,
        ElementInputHandler::new(bounds, entity.clone()),
        cx,
    );
    if let Some((x0, x1)) = prepaint.selection {
        window.paint_quad(fill(
            Bounds::from_corners(
                point(bounds.left() + x0, bounds.top() + px(2.0)),
                point(bounds.left() + x1, bounds.bottom() - px(2.0)),
            ),
            hex_a(theme.primary, 0.35),
        ));
    }
    let _ = prepaint.line.paint(
        bounds.origin,
        window.line_height(),
        TextAlign::Left,
        None,
        window,
        cx,
    );
    if focus_handle.is_focused(window) {
        let height = bounds.bottom() - bounds.top() - px(6.0);
        window.paint_quad(fill(
            Bounds::new(
                point(bounds.left() + prepaint.cursor_x, bounds.top() + px(3.0)),
                size(px(1.5), height.max(px(1.0))),
            ),
            hex(theme.primary),
        ));
    }
}

impl Render for CommandLine {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme;
        let entity = cx.entity();
        let prepaint_entity = entity.clone();
        div()
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus_handle)
            .cursor(CursorStyle::IBeam)
            .on_action(cx.listener(Self::submit))
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cancel))
            .on_action(cx.listener(Self::history_prev))
            .on_action(cx.listener(Self::history_next))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .flex()
            .items_center()
            .w_full()
            .h(px(28.0))
            .font_family("IBM Plex Mono")
            .text_size(px(13.0))
            .line_height(px(20.0))
            .text_color(hex(theme.ink))
            .child(div().text_color(hex(theme.accent)).child("Command:"))
            .child(div().w(px(8.0)))
            .child(
                canvas(
                    move |bounds, window, cx| prepaint_line(&prepaint_entity, bounds, window, cx),
                    move |bounds, prepaint, window, cx| paint_line(&entity, bounds, prepaint, window, cx),
                )
                .flex_1()
                .h_full(),
            )
    }
}
